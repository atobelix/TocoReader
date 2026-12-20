//! Background document workers for non-PDF formats (CBZ, Image, EPUB, Markdown, PlainText)
//! and unified Recent Files cover extraction.

use crate::annotations::NormRect;
use crate::flow_doc::epub::{extract_epub_cover_bytes, parse_epub_bytes};
use crate::flow_doc::markdown::{
    decode_text_bytes_with_override, parse_markdown, parse_plain_text,
};
use crate::flow_doc::FlowDocument;
use crate::formats::{
    decode_raster_image, natural_cmp, prepare_page_image_for_canvas, probe_image_dimensions,
    DocumentKind, ZipArchive,
};
use crate::pdf_engine::{
    DocWorkerCmd, DocumentMeta, EngineEvent, PageText, RenderKind, RenderedBitmap,
};
use crate::settings::PaperTone;
use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

const MAX_IMAGE_PIXELS: u64 = 64 * 1024 * 1024;
const TARGET_LOGICAL_WIDTH_PT: f32 = 612.0;

/// Zero-copy mmap backing for large archives/images (transparently falls back to Vec<u8> if mmap fails).
enum MappedOrOwned {
    Mmap(memmap2::Mmap),
    Owned(Vec<u8>),
}

impl MappedOrOwned {
    fn open(path: &Path) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        match unsafe { memmap2::Mmap::map(&file) } {
            Ok(mm) => Ok(Self::Mmap(mm)),
            Err(_) => std::fs::read(path).map(Self::Owned),
        }
    }

    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Mmap(m) => m,
            Self::Owned(v) => v,
        }
    }
}

/// Generate a cover thumbnail for non-PDF documents (CBZ, Image, EPUB).
pub(crate) fn render_non_pdf_cover(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let kind = DocumentKind::from_path(path)?;
    let raw_img_bytes = match kind {
        DocumentKind::Image => MappedOrOwned::open(path).ok()?.as_slice().to_vec(),
        DocumentKind::Cbz => {
            let backing = MappedOrOwned::open(path).ok()?;
            let data = backing.as_slice();
            let zip = ZipArchive::parse(data).ok()?;
            let mut img_indices: Vec<(String, usize)> = zip
                .entries()
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    !e.name.starts_with("__MACOSX/") && DocumentKind::is_image_name(&e.name)
                })
                .map(|(i, e)| (e.name.clone(), i))
                .collect();
            img_indices.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            let first_idx = img_indices.first()?.1;
            zip.read_by_index(data, first_idx).ok()?
        }
        DocumentKind::Epub => {
            let backing = MappedOrOwned::open(path).ok()?;
            extract_epub_cover_bytes(backing.as_slice())?
        }
        DocumentKind::Pdf | DocumentKind::Markdown | DocumentKind::PlainText => return None,
    };

    let decoded = decode_raster_image(&raw_img_bytes, MAX_IMAGE_PIXELS).ok()?;
    let (w, h, rgba, _) =
        prepare_page_image_for_canvas(decoded, 300, PaperTone::PureWhite, true);
    if w > 0 && h > 0 {
        Some((w, h, rgba))
    } else {
        None
    }
}

/// Worker loop for fixed-layout image documents: standalone images (`PNG/JPG/WebP/...`)
/// and comic/image archives (`CBZ`). Reuses the exact same `RenderPage` / `RenderedBitmap`
/// contract as PDF so zoom, two-page spread, thumbnails, margins, and markup work identically.
pub(crate) fn cbz_or_image_worker_loop(
    doc_id: u64,
    kind: DocumentKind,
    path: PathBuf,
    display_name: String,
    cmd_rx: Receiver<DocWorkerCmd>,
    evt_tx: Sender<EngineEvent>,
    repaint_ctx: egui::Context,
) {
    let backing = match MappedOrOwned::open(&path) {
        Ok(b) => b,
        Err(e) => {
            let _ = evt_tx.send(EngineEvent::LoadFailed {
                doc_id,
                error: format!("IO_ERROR: {e}"),
            });
            repaint_ctx.request_repaint();
            return;
        }
    };
    let data = backing.as_slice();
    let file_size = data.len() as u64;

    enum ImageSource {
        Single,
        Cbz {
            zip: ZipArchive,
            page_entries: Vec<usize>,
        },
    }

    let (source, page_sizes) = match kind {
        DocumentKind::Image => {
            let Some((pw, ph)) = probe_image_dimensions(data) else {
                let _ = evt_tx.send(EngineEvent::LoadFailed {
                    doc_id,
                    error: "PARSE_ERROR: Unsupported or corrupted image file".into(),
                });
                repaint_ctx.request_repaint();
                return;
            };
            let logical_h = (TARGET_LOGICAL_WIDTH_PT * (ph as f32 / pw.max(1) as f32))
                .clamp(120.0, 4000.0);
            (ImageSource::Single, vec![[TARGET_LOGICAL_WIDTH_PT, logical_h]])
        }
        DocumentKind::Cbz => {
            let zip = match ZipArchive::parse(data) {
                Ok(z) => z,
                Err(e) => {
                    let _ = evt_tx.send(EngineEvent::LoadFailed {
                        doc_id,
                        error: format!("PARSE_ERROR: {e}"),
                    });
                    repaint_ctx.request_repaint();
                    return;
                }
            };
            let mut entries: Vec<(String, usize)> = zip
                .entries()
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    !e.name.starts_with("__MACOSX/") && DocumentKind::is_image_name(&e.name)
                })
                .map(|(i, e)| (e.name.clone(), i))
                .collect();
            entries.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            if entries.is_empty() {
                let _ = evt_tx.send(EngineEvent::LoadFailed {
                    doc_id,
                    error: "PARSE_ERROR: Archive contains no readable images".into(),
                });
                repaint_ctx.request_repaint();
                return;
            }
            let page_entries: Vec<usize> = entries.into_iter().map(|(_, i)| i).collect();
            // Fast header-only dimension probe (first 64 KiB per image) across ALL pages so
            // wide double-page spreads beyond page 24 never jump in aspect ratio!
            let mut sizes = Vec::with_capacity(page_entries.len());
            let mut default_h = 860.0f32;
            for (idx, &zi) in page_entries.iter().enumerate() {
                let h = if let Ok(hdr) = zip.read_prefix_by_index(data, zi, 64 * 1024)
                    && let Some((pw, ph)) = probe_image_dimensions(&hdr)
                {
                    let lh = (TARGET_LOGICAL_WIDTH_PT * (ph as f32 / pw.max(1) as f32))
                        .clamp(120.0, 4000.0);
                    if idx == 0 {
                        default_h = lh;
                    }
                    lh
                } else {
                    default_h
                };
                sizes.push([TARGET_LOGICAL_WIDTH_PT, h]);
            }
            (ImageSource::Cbz { zip, page_entries }, sizes)
        }
        _ => return,
    };

    let page_count = page_sizes.len();
    let format_tag = if kind == DocumentKind::Cbz {
        "CBZ".to_owned()
    } else {
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_uppercase())
            .unwrap_or_else(|| "IMAGE".to_owned())
    };
    let _ = evt_tx.send(EngineEvent::Loaded(DocumentMeta {
        doc_id,
        kind,
        path: Some(path),
        display_name,
        page_sizes,
        outlines: Vec::new(),
        page_links: vec![Vec::new(); page_count],
        file_size,
        pdf_version: format_tag,
        title: None,
        author: None,
        creator: None,
    }));
    repaint_ctx.request_repaint();

    // Decoded RGBA LRU cache (up to 2 full-resolution pages) so zooming/panning a 20MP PNG/JPG
    // crops directly from RAM in <2ms instead of re-decoding the entire compressed file every frame!
    let mut decoded_cache: HashMap<usize, std::sync::Arc<crate::formats::DecodedImage>> =
        HashMap::new();
    let mut decoded_order: VecDeque<usize> = VecDeque::new();
    let mut get_decoded_page =
        |page_idx: usize| -> Option<std::sync::Arc<crate::formats::DecodedImage>> {
            if let Some(hit) = decoded_cache.get(&page_idx) {
                return Some(hit.clone());
            }
            let decoded = match &source {
                ImageSource::Single => decode_raster_image(data, MAX_IMAGE_PIXELS).ok()?,
                ImageSource::Cbz { zip, page_entries } => {
                    let &zi = page_entries.get(page_idx)?;
                    let bytes = zip.read_by_index(data, zi).ok()?;
                    decode_raster_image(&bytes, MAX_IMAGE_PIXELS).ok()?
                }
            };
            let arc = std::sync::Arc::new(decoded);
            if decoded_cache.len() >= 2
                && let Some(old) = decoded_order.pop_front()
            {
                decoded_cache.remove(&old);
            }
            decoded_cache.insert(page_idx, arc.clone());
            decoded_order.push_back(page_idx);
            Some(arc)
        };

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            DocWorkerCmd::Shutdown => break,
            DocWorkerCmd::Render {
                page,
                kind: rkind,
                paper_tone,
                keep_raw_preview,
            } => {
                let Some(decoded) = get_decoded_page(page) else {
                    continue;
                };
                let full_w = decoded.width;
                let full_h = decoded.height;
                let (w, h, rgba, edges, norm_rect_out) = match rkind {
                    RenderKind::Thumb => {
                        let (w, h, rgba, edges) = prepare_page_image_for_canvas(
                            (*decoded).clone(),
                            300,
                            PaperTone::PureWhite,
                            true,
                        );
                        (w, h, rgba, edges, None)
                    }
                    RenderKind::BasePage { .. } => {
                        let (w, h, rgba, edges) = prepare_page_image_for_canvas(
                            (*decoded).clone(),
                            1600,
                            paper_tone,
                            true,
                        );
                        (w, h, rgba, edges, None)
                    }
                    RenderKind::ViewportRegion { norm_rect, .. } => {
                        // Crop directly from cached full-resolution RGBA buffer (zero re-decode!)
                        let x0 = ((norm_rect.x0 * full_w as f32).floor() as usize)
                            .min(full_w.saturating_sub(1));
                        let y0 = ((norm_rect.y0 * full_h as f32).floor() as usize)
                            .min(full_h.saturating_sub(1));
                        let x1 = ((norm_rect.x1 * full_w as f32).ceil() as usize)
                            .clamp(x0 + 1, full_w);
                        let y1 = ((norm_rect.y1 * full_h as f32).ceil() as usize)
                            .clamp(y0 + 1, full_h);
                        let cw = x1 - x0;
                        let ch = y1 - y0;
                        let mut cropped = Vec::with_capacity(cw * ch * 4);
                        for row in y0..y1 {
                            let start = (row * full_w + x0) * 4;
                            cropped.extend_from_slice(&decoded.rgba_unpremul[start..start + cw * 4]);
                        }
                        let sub = crate::formats::DecodedImage {
                            width: cw,
                            height: ch,
                            rgba_unpremul: cropped,
                        };
                        let (w, h, rgba, edges) =
                            prepare_page_image_for_canvas(sub, 2200, paper_tone, true);
                        (w, h, rgba, edges, Some(norm_rect))
                    }
                };
                if w == 0 || h == 0 {
                    continue;
                }
                let raw_preview = if keep_raw_preview && paper_tone == PaperTone::PureWhite {
                    Some(rgba.clone())
                } else {
                    None
                };
                let _ = norm_rect_out;
                let _ = evt_tx.send(EngineEvent::PageRendered(RenderedBitmap {
                    doc_id,
                    page,
                    kind: rkind,
                    width: w,
                    height: h,
                    rgba_premul: rgba,
                    applied_tone: if matches!(rkind, RenderKind::Thumb) {
                        PaperTone::PureWhite
                    } else {
                        paper_tone
                    },
                    raw_preview_rgba: raw_preview,
                    edge_bg_colors: edges,
                    image_rects: vec![NormRect {
                        x0: 0.0,
                        y0: 0.0,
                        x1: 1.0,
                        y1: 1.0,
                    }],
                    image_rects_known: true,
                    content_crop: None,
                }));
                repaint_ctx.request_repaint();
            }
            DocWorkerCmd::RenderSnapshot {
                page, norm_rect, ..
            } => {
                let Some(decoded) = get_decoded_page(page) else {
                    continue;
                };
                let fw = decoded.width;
                let fh = decoded.height;
                let x0 = ((norm_rect.x0 * fw as f32).floor() as usize).min(fw.saturating_sub(1));
                let y0 = ((norm_rect.y0 * fh as f32).floor() as usize).min(fh.saturating_sub(1));
                let x1 = ((norm_rect.x1 * fw as f32).ceil() as usize).clamp(x0 + 1, fw);
                let y1 = ((norm_rect.y1 * fh as f32).ceil() as usize).clamp(y0 + 1, fh);
                let cw = x1 - x0;
                let ch = y1 - y0;
                let mut cropped = Vec::with_capacity(cw * ch * 4);
                for row in y0..y1 {
                    let start = (row * fw + x0) * 4;
                    cropped.extend_from_slice(&decoded.rgba_unpremul[start..start + cw * 4]);
                }
                let sub = crate::formats::DecodedImage {
                    width: cw,
                    height: ch,
                    rgba_unpremul: cropped,
                };
                let (w, h, rgba, _) =
                    prepare_page_image_for_canvas(sub, 3000, PaperTone::PureWhite, true);
                let _ = evt_tx.send(EngineEvent::SnapshotReady {
                    doc_id,
                    width: w,
                    height: h,
                    rgba_premul: rgba,
                });
                repaint_ctx.request_repaint();
            }
            DocWorkerCmd::ExtractPageText { page } => {
                // Image-only page -> mark as scanned image cleanly so UI knows text isn't selectable
                let _ = evt_tx.send(EngineEvent::PageTextReady {
                    doc_id,
                    page,
                    text: PageText::from_raw_glyphs(Vec::new(), true),
                });
                repaint_ctx.request_repaint();
            }
            _ => {}
        }
    }
}

/// Worker loop for natively reflowable text/book formats (`EPUB`, `Markdown`, `PlainText`).
/// Parses the document off the UI thread into the unified `FlowDocument` and emits both
/// `DocumentMeta` and `FlowDocumentReady`, plus on-demand `PageText` for Global Search.
pub(crate) fn flow_doc_worker_loop(
    doc_id: u64,
    kind: DocumentKind,
    path: PathBuf,
    display_name: String,
    cmd_rx: Receiver<DocWorkerCmd>,
    evt_tx: Sender<EngineEvent>,
    repaint_ctx: egui::Context,
) {
    let backing = match MappedOrOwned::open(&path) {
        Ok(b) => b,
        Err(e) => {
            let _ = evt_tx.send(EngineEvent::LoadFailed {
                doc_id,
                error: format!("IO_ERROR: {e}"),
            });
            repaint_ctx.request_repaint();
            return;
        }
    };
    let bytes = backing.as_slice();
    let file_size = bytes.len() as u64;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());

    let enc_choice = crate::settings::AppSettings::load().encoding_for_path(&path);
    let parsed: Result<FlowDocument, String> = match kind {
        DocumentKind::Epub => parse_epub_bytes(bytes),
        DocumentKind::Markdown => {
            let text = decode_text_bytes_with_override(bytes, enc_choice);
            Ok(parse_markdown(&text, path.parent(), stem))
        }
        DocumentKind::PlainText => {
            let text = decode_text_bytes_with_override(bytes, enc_choice);
            Ok(parse_plain_text(&text, stem))
        }
        _ => Err("Unsupported flow document format".into()),
    };

    let flow_doc = match parsed {
        Ok(d) => d,
        Err(e) => {
            let _ = evt_tx.send(EngineEvent::LoadFailed {
                doc_id,
                error: format!("PARSE_ERROR: {e}"),
            });
            repaint_ctx.request_repaint();
            return;
        }
    };

    let page_count = flow_doc.page_count.max(1);
    let format_tag = match kind {
        DocumentKind::Epub => "EPUB",
        DocumentKind::Markdown => "Markdown",
        DocumentKind::PlainText => "TXT",
        _ => "FLOW",
    }
    .to_owned();

    // Single-pass O(blocks) grouping of plain text per chapter/section (eliminates O(pages * blocks) scan!)
    let mut page_plain_texts: Vec<String> = vec![String::new(); page_count];
    for blk in &flow_doc.blocks {
        let pg = blk.anchor().page;
        if pg >= page_count {
            continue;
        }
        let t = blk.plain_text();
        let tr = t.trim();
        if !tr.is_empty() {
            let slot = &mut page_plain_texts[pg];
            if !slot.is_empty() {
                slot.push('\n');
            }
            slot.push_str(tr);
        }
    }

    let _ = evt_tx.send(EngineEvent::Loaded(DocumentMeta {
        doc_id,
        kind,
        path: Some(path),
        display_name,
        page_sizes: vec![[612.0, 792.0]; page_count],
        outlines: flow_doc.outlines.clone(),
        page_links: vec![Vec::new(); page_count],
        file_size,
        pdf_version: format_tag,
        title: flow_doc.title.clone(),
        author: flow_doc.author.clone(),
        creator: None,
    }));
    let _ = evt_tx.send(EngineEvent::FlowDocumentReady {
        doc_id,
        doc: Box::new(flow_doc),
    });
    repaint_ctx.request_repaint();

    let mut extracted = HashSet::new();
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            DocWorkerCmd::Shutdown => break,
            DocWorkerCmd::ExtractPageText { page } => {
                if page < page_plain_texts.len() && extracted.insert(page) {
                    let pt = synthetic_page_text(&page_plain_texts[page]);
                    let _ = evt_tx.send(EngineEvent::PageTextReady {
                        doc_id,
                        page,
                        text: pt,
                    });
                    repaint_ctx.request_repaint();
                }
            }
            DocWorkerCmd::ExtractAllText => {
                for (page, txt) in page_plain_texts.iter().enumerate() {
                    if extracted.insert(page) {
                        let pt = synthetic_page_text(txt);
                        let _ = evt_tx.send(EngineEvent::PageTextReady {
                            doc_id,
                            page,
                            text: pt,
                        });
                    }
                }
                repaint_ctx.request_repaint();
            }
            _ => {}
        }
    }
}

fn synthetic_page_text(text: &str) -> PageText {
    if text.trim().is_empty() {
        return PageText::default();
    }
    // Emit one glyph box per line so `PageText::search` produces accurate snippets & relative y_norm
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let total = lines.len().max(1) as f32;
    let raw: Vec<(String, NormRect)> = lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let y0 = (i as f32 / total).clamp(0.0, 0.98);
            let y1 = ((i + 1) as f32 / total).clamp(y0 + 0.01, 1.0);
            (
                line.to_owned(),
                NormRect {
                    x0: 0.05,
                    y0,
                    x1: 0.95,
                    y1,
                },
            )
        })
        .collect();
    PageText::from_raw_glyphs(raw, false)
}
