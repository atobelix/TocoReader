use crate::annotations::{Annotation, NormRect};
use crate::cover_cache::CoverCache;
use crate::doc_workers;
use crate::flow_doc::pdf_reflow::{reflow_pdf_page, GlyphStyle, PdfPageLayout};
use crate::flow_doc::{FlowBlock, FlowDocument};
use crate::formats::DocumentKind;
use crate::native_annots::{decode_pdf_text_string, parse_page_native_annotations};
use crate::settings::PaperTone;
use crate::theme::{apply_paper_tone_pixels_smart, sample_edge_bg_colors};
use eframe::egui::{self, Color32};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, String as PdfString,
};
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::hayro_interpret::hayro_syntax::{LoadPdfError, Pdf, PdfData};
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, TransformExt,
};
use hayro::kurbo::{Affine, BezPath, Point, Rect as KRect, Shape};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Load a PDF file via OS memory-mapping (`memmap2::Mmap`) so large PDFs are paged in on demand
/// without copying the entire file into heap memory. Falls back cleanly to `std::fs::read` on
/// empty files or filesystems that disallow mapping.
pub fn load_pdf_data_from_path(path: &Path) -> std::io::Result<(PdfData, u64)> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
        opts.share_mode(0x7);
    }
    let file = opts.open(path)?;
    let len = file.metadata()?.len();
    if len == 0 {
        return Ok((PdfData::from(Vec::new()), 0));
    }
    // SAFETY: The mapped file is treated strictly as read-only bytes inside `PdfData`.
    // If mapping fails (e.g. special/network device), we fall back safely to heap read.
    match unsafe { memmap2::Mmap::map(&file) } {
        Ok(mmap) => Ok((PdfData::from(Arc::new(mmap)), len)),
        Err(_) => {
            let bytes = std::fs::read(path)?;
            let sz = bytes.len() as u64;
            Ok((PdfData::from(bytes), sz))
        }
    }
}

#[derive(Clone, Debug)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<usize>,
    pub y_norm: Option<f32>,
    pub children: Vec<OutlineItem>,
}

/// Compact glyph entry backed by `PageText::glyph_text_buf` (zero per-glyph heap allocation).
#[derive(Clone, Copy, Debug)]
pub struct GlyphBox {
    pub text_start: u32,
    pub text_len: u16,
    pub rect: NormRect,
}

#[derive(Clone, Debug, Default)]
pub struct PageText {
    pub glyph_text_buf: String,
    pub glyphs: Vec<GlyphBox>,
    pub full_text: String,
    pub char_to_glyph: Vec<(u32, u32, Option<u32>)>,
    /// Precomputed lowercase text + byte-offset mapping into `full_text` for O(matches * log N) search.
    lower_text: String,
    lower_byte_to_orig: Vec<u32>,
    /// True when the page has no selectable text glyphs but contains a large full-page raster scan.
    pub is_scanned_image: bool,
    /// Fast content hash of `full_text` so open-tab search caches invalidate immediately on text change (A38).
    pub text_hash: u64,
}

impl PageText {
    pub fn from_raw_glyphs(raw: Vec<(String, NormRect)>, has_large_image: bool) -> Self {
        let mut glyph_text_buf = String::with_capacity(raw.len() * 2);
        let mut glyphs = Vec::with_capacity(raw.len());
        for (text, rect) in raw {
            if text.is_empty() {
                continue;
            }
            let start = glyph_text_buf.len() as u32;
            let len = text.len().min(u16::MAX as usize) as u16;
            glyph_text_buf.push_str(&text[..len as usize]);
            glyphs.push(GlyphBox {
                text_start: start,
                text_len: len,
                rect,
            });
        }

        let mut full_text = String::with_capacity(glyph_text_buf.len() + glyphs.len() / 6);
        let mut char_to_glyph: Vec<(u32, u32, Option<u32>)> = Vec::with_capacity(glyphs.len());
        let mut prev_rect: Option<NormRect> = None;

        for (idx, g) in glyphs.iter().enumerate() {
            let g_text = &glyph_text_buf[g.text_start as usize..(g.text_start as usize + g.text_len as usize)];
            if let Some(pr) = prev_rect {
                let same_line =
                    (g.rect.y0 - pr.y0).abs() < (pr.height().max(g.rect.height()) * 0.65).max(0.008);
                if !same_line {
                    let b0 = full_text.len() as u32;
                    full_text.push('\n');
                    char_to_glyph.push((b0, full_text.len() as u32, None));
                } else {
                    let gap = g.rect.x0 - pr.x1;
                    let char_w = pr.width().max(g.rect.width()).max(0.004);
                    if gap > char_w * 0.35 && !full_text.ends_with(' ') && !g_text.starts_with(' ') {
                        let b0 = full_text.len() as u32;
                        full_text.push(' ');
                        char_to_glyph.push((b0, full_text.len() as u32, None));
                    }
                }
            }
            let b0 = full_text.len() as u32;
            full_text.push_str(g_text);
            char_to_glyph.push((b0, full_text.len() as u32, Some(idx as u32)));
            prev_rect = Some(g.rect);
        }

        let mut lower_text = String::with_capacity(full_text.len());
        let mut lower_byte_to_orig: Vec<u32> = Vec::with_capacity(full_text.len());
        for (orig_b, ch) in full_text.char_indices() {
            for lc in ch.to_lowercase() {
                let mut buf = [0u8; 4];
                let enc = lc.encode_utf8(&mut buf);
                lower_text.push_str(enc);
                for _ in 0..enc.len() {
                    lower_byte_to_orig.push(orig_b as u32);
                }
            }
        }

        let is_scanned_image = glyphs.is_empty() && has_large_image;
        let text_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            full_text.hash(&mut h);
            h.finish()
        };
        Self {
            glyph_text_buf,
            glyphs,
            full_text,
            char_to_glyph,
            lower_text,
            lower_byte_to_orig,
            is_scanned_image,
            text_hash,
        }
    }

    #[inline]
    pub fn glyph_text(&self, g: &GlyphBox) -> &str {
        let s = g.text_start as usize;
        let e = (s + g.text_len as usize).min(self.glyph_text_buf.len());
        &self.glyph_text_buf[s..e]
    }

    pub fn slice_text_and_rects(
        &self,
        start_glyph: usize,
        end_glyph: usize,
    ) -> (String, Vec<NormRect>) {
        if self.glyphs.is_empty() {
            return (String::new(), Vec::new());
        }
        let lo = start_glyph.min(end_glyph).min(self.glyphs.len() - 1);
        let hi = start_glyph.max(end_glyph).min(self.glyphs.len() - 1);

        let mut text = String::new();
        let mut prev_rect: Option<NormRect> = None;
        let mut line_rects: Vec<NormRect> = Vec::new();

        for g in &self.glyphs[lo..=hi] {
            let g_text = self.glyph_text(g);
            if let Some(pr) = prev_rect {
                let line_h = pr.height().max(g.rect.height()).max(0.008);
                let same_line = (g.rect.y0 - pr.y0).abs() < line_h * 0.65;
                let gap = g.rect.x0 - pr.x1;
                // Break rect run across column jumps or backward wraps so multi-column PDFs never bridge empty space.
                let jumped_col = gap < -line_h * 1.5 || gap > line_h * 3.8;
                if !same_line || jumped_col {
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                    line_rects.push(g.rect);
                } else {
                    let char_w = pr.width().max(g.rect.width()).max(0.004);
                    if gap > char_w * 0.35 && !text.ends_with(' ') && !g_text.starts_with(' ') {
                        text.push(' ');
                    }
                    if let Some(last) = line_rects.last_mut() {
                        *last = last.union(g.rect);
                    } else {
                        line_rects.push(g.rect);
                    }
                }
            } else {
                line_rects.push(g.rect);
            }
            text.push_str(g_text);
            prev_rect = Some(g.rect);
        }

        merge_overlapping_line_rects(&mut line_rects);
        (text, line_rects)
    }

    pub fn hit_test_glyph(&self, pt: [f32; 2]) -> Option<usize> {
        if self.glyphs.is_empty() {
            return None;
        }
        for (idx, g) in self.glyphs.iter().enumerate() {
            if g.rect.contains_expanded(pt, 0.004) {
                return Some(idx);
            }
        }
        let mut best: Option<(usize, f32)> = None;
        for (idx, g) in self.glyphs.iter().enumerate() {
            let cx = (g.rect.x0 + g.rect.x1) * 0.5;
            let cy = (g.rect.y0 + g.rect.y1) * 0.5;
            let dx = pt[0] - cx;
            let dy = (pt[1] - cy) * 2.2;
            let d2 = dx * dx + dy * dy;
            if d2 < 0.0035 && best.is_none_or(|(_, bd)| d2 < bd) {
                best = Some((idx, d2));
            }
        }
        best.map(|(idx, _)| idx)
    }

    pub fn word_bounds(&self, idx: usize) -> (usize, usize) {
        if self.glyphs.is_empty() || idx >= self.glyphs.len() {
            return (0, 0);
        }
        let is_word = |s: &str| s.chars().any(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if !is_word(self.glyph_text(&self.glyphs[idx])) {
            return (idx, idx);
        }
        let mut lo = idx;
        while lo > 0 {
            let prev = &self.glyphs[lo - 1];
            let cur = &self.glyphs[lo];
            let same_line =
                (cur.rect.y0 - prev.rect.y0).abs() < (cur.rect.height().max(0.01) * 0.7);
            let gap = cur.rect.x0 - prev.rect.x1;
            let close = gap < cur.rect.width().max(prev.rect.width()).max(0.005) * 0.4;
            if same_line && close && is_word(self.glyph_text(prev)) {
                lo -= 1;
            } else {
                break;
            }
        }
        let mut hi = idx;
        while hi + 1 < self.glyphs.len() {
            let cur = &self.glyphs[hi];
            let next = &self.glyphs[hi + 1];
            let same_line =
                (next.rect.y0 - cur.rect.y0).abs() < (cur.rect.height().max(0.01) * 0.7);
            let gap = next.rect.x0 - cur.rect.x1;
            let close = gap < cur.rect.width().max(next.rect.width()).max(0.005) * 0.4;
            if same_line && close && is_word(self.glyph_text(next)) {
                hi += 1;
            } else {
                break;
            }
        }
        (lo, hi)
    }

    /// Normalized full-text search sharing the EXACT same normalization kernel as closed-book search (A39):
    /// matches fullwidth/halfwidth ASCII, CJK spaces, soft hyphens, zero-width chars, and smart punctuation!
    pub fn search(&self, query_lower: &str) -> Vec<(String, Vec<NormRect>)> {
        if query_lower.is_empty() || self.full_text.is_empty() {
            return Vec::new();
        }
        let matches = crate::locator::find_normalized_matches_limited(
            &self.full_text,
            query_lower,
            Some(120),
        );
        if matches.is_empty() {
            return Vec::new();
        }
        let char_bytes: Vec<usize> = self
            .full_text
            .char_indices()
            .map(|(b, _)| b)
            .chain(std::iter::once(self.full_text.len()))
            .collect();
        let total_chars = char_bytes.len().saturating_sub(1);
        let mut results = Vec::with_capacity(matches.len());
        for (c0, c1) in matches {
            let o_start = char_bytes[c0.min(total_chars)];
            let o_end = char_bytes[c1.min(total_chars)];

            // Binary search the first span whose end byte exceeds `o_start` -> O(log N)
            let start_idx = self
                .char_to_glyph
                .partition_point(|&(_, b1, _)| (b1 as usize) <= o_start);
            let mut lo_g: Option<usize> = None;
            let mut hi_g: Option<usize> = None;
            for &(b0, b1, g_opt) in &self.char_to_glyph[start_idx..] {
                if (b0 as usize) >= o_end {
                    break;
                }
                if (b1 as usize) > o_start
                    && let Some(gi) = g_opt
                {
                    let gi = gi as usize;
                    lo_g = Some(lo_g.map_or(gi, |cur| cur.min(gi)));
                    hi_g = Some(hi_g.map_or(gi, |cur| cur.max(gi)));
                }
            }

            if let (Some(lo), Some(hi)) = (lo_g, hi_g) {
                let (_, rects) = self.slice_text_and_rects(lo, hi);
                let snippet = build_snippet(&self.full_text, o_start, o_end);
                results.push((snippet, rects));
            }
        }
        results
    }

    /// Advanced in-document search supporting Case-Sensitive (`Aa`), Whole Word (`W`),
    /// and regular expressions (`.*` via `regex-lite`).
    pub fn search_with_options(
        &self,
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
        use_regex: bool,
    ) -> Vec<(String, Vec<NormRect>)> {
        if query.is_empty() || self.full_text.is_empty() {
            return Vec::new();
        }
        if !case_sensitive && !whole_word && !use_regex {
            return self.search(&query.to_lowercase());
        }
        let pattern = if use_regex {
            let base = if whole_word {
                format!(r"\b(?:{query})\b")
            } else {
                query.to_owned()
            };
            if case_sensitive {
                base
            } else {
                format!("(?i){base}")
            }
        } else {
            let escaped = regex_lite::escape(query);
            let base = if whole_word {
                format!(r"\b{escaped}\b")
            } else {
                escaped
            };
            if case_sensitive {
                base
            } else {
                format!("(?i){base}")
            }
        };
        let Ok(re) = regex_lite::Regex::new(&pattern) else {
            return Vec::new();
        };
        let mut results = Vec::new();
        for m in re.find_iter(&self.full_text) {
            let o_start = m.start();
            let o_end = m.end();
            if o_start >= o_end {
                continue;
            }
            let start_idx = self
                .char_to_glyph
                .partition_point(|&(_, b1, _)| (b1 as usize) <= o_start);
            let mut lo_g: Option<usize> = None;
            let mut hi_g: Option<usize> = None;
            for &(b0, b1, g_opt) in &self.char_to_glyph[start_idx..] {
                if (b0 as usize) >= o_end {
                    break;
                }
                if (b1 as usize) > o_start
                    && let Some(gi) = g_opt
                {
                    let gi = gi as usize;
                    lo_g = Some(lo_g.map_or(gi, |cur| cur.min(gi)));
                    hi_g = Some(hi_g.map_or(gi, |cur| cur.max(gi)));
                }
            }
            if let (Some(lo), Some(hi)) = (lo_g, hi_g) {
                let (_, rects) = self.slice_text_and_rects(lo, hi);
                let snippet = build_snippet(&self.full_text, o_start, o_end);
                results.push((snippet, rects));
                if results.len() >= 120 {
                    break;
                }
            }
        }
        results
    }
}

fn build_snippet(full: &str, start_b: usize, end_b: usize) -> String {
    let chars: Vec<(usize, char)> = full.char_indices().collect();
    let start_ci = chars.partition_point(|&(b, _)| b < start_b);
    let end_ci = chars.partition_point(|&(b, _)| b < end_b);
    let from = start_ci.saturating_sub(18);
    let to = (end_ci + 28).min(chars.len());
    let mut s = String::new();
    if from > 0 {
        s.push('…');
    }
    for &(_, ch) in &chars[from..to] {
        if ch == '\n' || ch == '\r' || ch == '\t' {
            s.push(' ');
        } else {
            s.push(ch);
        }
    }
    if to < chars.len() {
        s.push('…');
    }
    s
}

#[derive(Clone, Debug)]
pub enum LinkTarget {
    Page {
        page: usize,
        x_norm: Option<f32>,
        y_norm: Option<f32>,
    },
    Uri(String),
}

#[derive(Clone, Debug)]
pub struct PdfLink {
    pub rect: NormRect,
    pub target: LinkTarget,
}

#[derive(Clone, Debug)]
pub struct DocumentMeta {
    pub doc_id: u64,
    pub kind: DocumentKind,
    pub path: Option<PathBuf>,
    pub display_name: String,
    pub page_sizes: Vec<[f32; 2]>,
    pub outlines: Vec<OutlineItem>,
    pub page_links: Vec<Vec<PdfLink>>,
    pub file_size: u64,
    pub pdf_version: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub creator: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderKind {
    Thumb,
    BasePage { scale_milli: u32 },
    ViewportRegion {
        scale_milli: u32,
        /// Exact crop origin & dimensions in full-page physical pixels at `scale_milli / 1000.0`.
        crop_x: u32,
        crop_y: u32,
        crop_w: u16,
        crop_h: u16,
        /// Exact normalized bounds `[x0, y0, x1, y1]` in unrotated page space matching `(crop_x..crop_x+crop_w)`.
        norm_rect: NormRect,
    },
}

pub struct RenderedBitmap {
    pub doc_id: u64,
    pub page: usize,
    pub kind: RenderKind,
    pub width: usize,
    pub height: usize,
    /// Already paper-tone-mapped RGBA premultiplied pixels (computed off the UI thread!).
    pub rgba_premul: Vec<u8>,
    /// Paper tone that was applied to `rgba_premul`.
    pub applied_tone: PaperTone,
    /// Optional un-toned raw RGBA copy (only populated when first-time theme preview may need it).
    pub raw_preview_rgba: Option<Vec<u8>>,
    /// Median sampled background colors along the 4 unrotated page edges: `[Right, Bottom, Left, Top]`.
    pub edge_bg_colors: [Color32; 4],
    pub image_rects: Vec<NormRect>,
    /// True iff `image_rects` was actively computed.
    pub image_rects_known: bool,
    /// Detected non-white content bounds on `BasePage` renders for Auto Crop White Margins.
    pub content_crop: Option<NormRect>,
}

pub enum EngineCommand {
    LoadFile {
        doc_id: u64,
        path: PathBuf,
        password: Option<String>,
    },
    LoadBytes {
        doc_id: u64,
        name: String,
        bytes: Vec<u8>,
    },
    CloseDoc {
        doc_id: u64,
    },
    RenderPage {
        doc_id: u64,
        page: usize,
        kind: RenderKind,
        paper_tone: PaperTone,
        keep_raw_preview: bool,
    },
    RenderSnapshot {
        doc_id: u64,
        page: usize,
        norm_rect: NormRect,
        scale: f32,
    },
    RenderLinkPreview {
        doc_id: u64,
        preview_id: u64,
        page: usize,
        custom_rect: Option<NormRect>,
        x_norm: Option<f32>,
        y_norm: f32,
        hint_text: Option<String>,
        viewport_aspect: f32,
        target_px_w: u16,
        target_px_h: u16,
        paper_tone: PaperTone,
    },
    EnsurePageMeta {
        doc_id: u64,
        page: usize,
    },
    ExtractPageText {
        doc_id: u64,
        page: usize,
    },
    ExtractAllText {
        doc_id: u64,
    },
    /// Reflow a PDF page on demand into lossless hybrid `FlowBlock`s for Reading Mode.
    ReflowPdfPage {
        doc_id: u64,
        page: usize,
    },
    /// Render a lossless high-DPI visual slice (figure, equation, ruled table, scanned page) for Reading Mode.
    RenderFlowSlice {
        doc_id: u64,
        slice_id: String,
        page: usize,
        norm_rect: NormRect,
        target_w_px: u16,
        paper_tone: PaperTone,
    },
    RenderRecentCover {
        path: PathBuf,
    },
}

pub enum EngineEvent {
    Loaded(DocumentMeta),
    /// Emitted once for natively reflowable documents (`EPUB`, `Markdown`, `PlainText`).
    FlowDocumentReady {
        doc_id: u64,
        doc: Box<FlowDocument>,
    },
    /// Emitted on demand as PDF pages are reflowed into lossless Reading Mode blocks.
    PdfReflowPageReady {
        doc_id: u64,
        page: usize,
        blocks: Vec<FlowBlock>,
    },
    /// High-DPI visual slice rendered by `hayro` for a figure/equation/table inside PDF Reading Mode.
    FlowSliceReady {
        doc_id: u64,
        slice_id: String,
        width: usize,
        height: usize,
        rgba_premul: Vec<u8>,
        applied_tone: PaperTone,
    },
    PasswordRequired {
        doc_id: u64,
        path: PathBuf,
        wrong_password: bool,
    },
    LoadFailed {
        doc_id: u64,
        error: String,
    },
    PageRendered(RenderedBitmap),
    SnapshotReady {
        #[allow(dead_code)]
        doc_id: u64,
        width: usize,
        height: usize,
        rgba_premul: Vec<u8>,
    },
    LinkPreviewReady {
        doc_id: u64,
        preview_id: u64,
        page: usize,
        rendered_rect: NormRect,
        column_x_bounds: [f32; 2],
        focus_y_norm: f32,
        width: usize,
        height: usize,
        rgba_premul: Vec<u8>,
    },
    PageLinksReady {
        doc_id: u64,
        page: usize,
        links: Vec<PdfLink>,
    },
    PageNativeAnnotsReady {
        doc_id: u64,
        #[allow(dead_code)]
        page: usize,
        annotations: Vec<Annotation>,
    },
    PageTextReady {
        doc_id: u64,
        page: usize,
        text: PageText,
    },
    RecentCoverReady {
        path: PathBuf,
        width: usize,
        height: usize,
        rgba_premul: Vec<u8>,
    },
}

pub(crate) enum DocWorkerCmd {
    Render {
        page: usize,
        kind: RenderKind,
        paper_tone: PaperTone,
        keep_raw_preview: bool,
    },
    RenderSnapshot {
        page: usize,
        norm_rect: NormRect,
        scale: f32,
    },
    RenderLinkPreview {
        preview_id: u64,
        page: usize,
        custom_rect: Option<NormRect>,
        x_norm: Option<f32>,
        y_norm: f32,
        hint_text: Option<String>,
        viewport_aspect: f32,
        target_px_w: u16,
        target_px_h: u16,
        paper_tone: PaperTone,
    },
    EnsurePageMeta {
        page: usize,
    },
    ExtractPageText {
        page: usize,
    },
    ExtractAllText,
    ReflowPdfPage {
        page: usize,
    },
    RenderFlowSlice {
        slice_id: String,
        page: usize,
        norm_rect: NormRect,
        target_w_px: u16,
        paper_tone: PaperTone,
    },
    Shutdown,
}

/// Opaque handle returned by `PdfEngine::take_doc_worker` so callers can shut down and join a
/// document worker thread (releasing its OS memory-map handle) on a background I/O thread without
/// ever blocking the UI thread.
pub struct DocWorkerStopHandle {
    tx: Sender<DocWorkerCmd>,
    handle: Option<thread::JoinHandle<()>>,
}

impl DocWorkerStopHandle {
    pub fn stop_and_wait(self) {
        let _ = self.tx.send(DocWorkerCmd::Shutdown);
        drop(self.tx);
        if let Some(h) = self.handle {
            let _ = h.join();
        }
    }
}

/// High-performance multi-document PDF engine.
/// Spawns a dedicated worker thread per open PDF so `Pdf`, `RenderCache`, and `vello_cpu::Resources`
/// remain permanently cached across frames/zooms, plus a single reusable background cover worker
/// backed by persistent disk cache (`CoverCache`).
pub struct PdfEngine {
    doc_workers: HashMap<u64, (Sender<DocWorkerCmd>, Option<thread::JoinHandle<()>>)>,
    cover_tx: Sender<PathBuf>,
    evt_tx: Sender<EngineEvent>,
    evt_rx: Receiver<EngineEvent>,
    repaint_ctx: egui::Context,
}

impl PdfEngine {
    pub fn spawn(repaint_ctx: egui::Context) -> Self {
        let (evt_tx, evt_rx) = mpsc::channel::<EngineEvent>();
        let (cover_tx, cover_rx) = mpsc::channel::<PathBuf>();
        let cover_evt_tx = evt_tx.clone();
        let cover_repaint = repaint_ctx.clone();
        let _ = thread::Builder::new()
            .name("tocoreader-cover-worker".to_owned())
            .spawn(move || cover_worker_loop(cover_rx, cover_evt_tx, cover_repaint));

        Self {
            doc_workers: HashMap::new(),
            cover_tx,
            evt_tx,
            evt_rx,
            repaint_ctx,
        }
    }

    pub fn send(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::LoadFile {
                doc_id,
                path,
                password,
            } => {
                let display_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "document.pdf".to_owned());
                self.spawn_doc_worker(doc_id, DocSource::File(path, display_name, password));
            }
            EngineCommand::LoadBytes {
                doc_id,
                name,
                bytes,
            } => {
                self.spawn_doc_worker(doc_id, DocSource::Bytes(name, bytes));
            }
            EngineCommand::CloseDoc { doc_id } => {
                if let Some((tx, _handle)) = self.doc_workers.remove(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::Shutdown);
                }
            }
            EngineCommand::RenderPage {
                doc_id,
                page,
                kind,
                paper_tone,
                keep_raw_preview,
            } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::Render {
                        page,
                        kind,
                        paper_tone,
                        keep_raw_preview,
                    });
                }
            }
            EngineCommand::RenderSnapshot {
                doc_id,
                page,
                norm_rect,
                scale,
            } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::RenderSnapshot {
                        page,
                        norm_rect,
                        scale,
                    });
                }
            }
            EngineCommand::RenderLinkPreview {
                doc_id,
                preview_id,
                page,
                custom_rect,
                x_norm,
                y_norm,
                hint_text,
                viewport_aspect,
                target_px_w,
                target_px_h,
                paper_tone,
            } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::RenderLinkPreview {
                        preview_id,
                        page,
                        custom_rect,
                        x_norm,
                        y_norm,
                        hint_text,
                        viewport_aspect,
                        target_px_w,
                        target_px_h,
                        paper_tone,
                    });
                }
            }
            EngineCommand::EnsurePageMeta { doc_id, page } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::EnsurePageMeta { page });
                }
            }
            EngineCommand::ExtractPageText { doc_id, page } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::ExtractPageText { page });
                }
            }
            EngineCommand::ExtractAllText { doc_id } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::ExtractAllText);
                }
            }
            EngineCommand::ReflowPdfPage { doc_id, page } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::ReflowPdfPage { page });
                }
            }
            EngineCommand::RenderFlowSlice {
                doc_id,
                slice_id,
                page,
                norm_rect,
                target_w_px,
                paper_tone,
            } => {
                if let Some((tx, _)) = self.doc_workers.get(&doc_id) {
                    let _ = tx.send(DocWorkerCmd::RenderFlowSlice {
                        slice_id,
                        page,
                        norm_rect,
                        target_w_px,
                        paper_tone,
                    });
                }
            }
            EngineCommand::RenderRecentCover { path } => {
                let _ = self.cover_tx.send(path);
            }
        }
    }

    /// Detach a document's worker thread so a background file-operation thread can stop & join it
    /// (releasing Windows memory-map handles) without stalling the UI thread.
    pub fn take_doc_worker(&mut self, doc_id: u64) -> Option<DocWorkerStopHandle> {
        self.doc_workers
            .remove(&doc_id)
            .map(|(tx, handle)| DocWorkerStopHandle { tx, handle })
    }

    /// Synchronously stop a document's worker thread and wait for its memory-mapped file handle
    /// to drop so Windows allows safe atomic in-place PDF replacement.
    #[allow(dead_code)]
    pub fn close_doc_sync(&mut self, doc_id: u64) {
        if let Some(h) = self.take_doc_worker(doc_id) {
            h.stop_and_wait();
        }
    }
    fn spawn_doc_worker(&mut self, doc_id: u64, source: DocSource) {
        if let Some((old_tx, _)) = self.doc_workers.remove(&doc_id) {
            let _ = old_tx.send(DocWorkerCmd::Shutdown);
        }
        let (tx, rx) = mpsc::channel::<DocWorkerCmd>();
        let evt_tx = self.evt_tx.clone();
        let repaint_ctx = self.repaint_ctx.clone();

        let handle = thread::Builder::new()
            .name(format!("tocoreader-doc-{doc_id}"))
            .spawn(move || match source {
                DocSource::File(path, display_name, password) => {
                    match DocumentKind::from_path(&path).unwrap_or(DocumentKind::Pdf) {
                        DocumentKind::Pdf => doc_worker_loop(
                            doc_id,
                            DocSource::File(path, display_name, password),
                            rx,
                            evt_tx,
                            repaint_ctx,
                        ),
                        kind @ (DocumentKind::Cbz | DocumentKind::Image) => {
                            doc_workers::cbz_or_image_worker_loop(
                                doc_id,
                                kind,
                                path,
                                display_name,
                                rx,
                                evt_tx,
                                repaint_ctx,
                            );
                        }
                        kind @ (DocumentKind::Epub
                        | DocumentKind::Markdown
                        | DocumentKind::PlainText) => {
                            doc_workers::flow_doc_worker_loop(
                                doc_id,
                                kind,
                                path,
                                display_name,
                                rx,
                                evt_tx,
                                repaint_ctx,
                            );
                        }
                    }
                }
                DocSource::Bytes(name, bytes) => {
                    doc_worker_loop(doc_id, DocSource::Bytes(name, bytes), rx, evt_tx, repaint_ctx);
                }
            })
            .ok();
        self.doc_workers.insert(doc_id, (tx, handle));
    }

    pub fn poll_events(&self) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.evt_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

/// Single reusable background worker for recent-file cover thumbnails.
/// Checks `CoverCache` (path + size + exact mtime) before opening any PDF,
/// and uses memory-mapped I/O (`load_pdf_data_from_path`) + reused `vello_cpu::Resources` on cache misses.
fn cover_worker_loop(
    rx: Receiver<PathBuf>,
    evt_tx: Sender<EngineEvent>,
    repaint_ctx: egui::Context,
) {
    let cover_cache = CoverCache::default_location();
    let interp_settings = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    let mut resources = Resources::default();
    let mut pending: VecDeque<PathBuf> = VecDeque::new();
    let mut queued_set: HashSet<PathBuf> = HashSet::new();

    loop {
        if pending.is_empty() {
            match rx.recv() {
                Ok(p) => {
                    if queued_set.insert(p.clone()) {
                        pending.push_back(p);
                    }
                }
                Err(_) => break,
            }
        }
        while let Ok(p) = rx.try_recv() {
            if queued_set.insert(p.clone()) {
                pending.push_back(p);
            }
        }
        let Some(path) = pending.pop_front() else {
            continue;
        };
        queued_set.remove(&path);

        // 1) Fast disk cache hit (strict canonical path + byte length + exact mtime validation)
        if let Some(ref cc) = cover_cache
            && let Some(hit) = cc.load(&path)
        {
            let _ = evt_tx.send(EngineEvent::RecentCoverReady {
                path,
                width: hit.width,
                height: hit.height,
                rgba_premul: hit.rgba_premul,
            });
            repaint_ctx.request_repaint();
            continue;
        }

        // 2) Cache miss: non-PDF formats (CBZ / Image / EPUB) or memory-mapped PDF page 0 cover
        if DocumentKind::from_path(&path).is_some_and(|k| k != DocumentKind::Pdf) {
            if let Some((width, height, rgba_premul)) = doc_workers::render_non_pdf_cover(&path) {
                if let Some(ref cc) = cover_cache {
                    cc.store(&path, width, height, &rgba_premul);
                }
                let _ = evt_tx.send(EngineEvent::RecentCoverReady {
                    path,
                    width,
                    height,
                    rgba_premul,
                });
                repaint_ctx.request_repaint();
            }
            continue;
        }
        let Ok((data, _)) = load_pdf_data_from_path(&path) else {
            continue;
        };
        let Ok(pdf) = Pdf::new(data) else {
            continue;
        };
        let Some(page) = pdf.pages().first() else {
            continue;
        };
        let cache = RenderCache::new();
        let bmp = rasterize_job(
            0,
            0,
            page,
            RenderKind::Thumb,
            &cache,
            &interp_settings,
            &render_settings,
            &mut resources,
            Vec::new(),
            false,
            PaperTone::PureWhite,
            false,
        );
        if let Some(ref cc) = cover_cache {
            cc.store(&path, bmp.width, bmp.height, &bmp.rgba_premul);
        }
        let _ = evt_tx.send(EngineEvent::RecentCoverReady {
            path,
            width: bmp.width,
            height: bmp.height,
            rgba_premul: bmp.rgba_premul,
        });
        repaint_ctx.request_repaint();
    }
}

enum DocSource {
    File(PathBuf, String, Option<String>),
    Bytes(String, Vec<u8>),
}

fn doc_worker_loop(
    doc_id: u64,
    source: DocSource,
    cmd_rx: Receiver<DocWorkerCmd>,
    evt_tx: Sender<EngineEvent>,
    repaint_ctx: egui::Context,
) {
    let (path, display_name, password, data, file_size) = match source {
        DocSource::File(p, name, pw) => match load_pdf_data_from_path(&p) {
            Ok((d, sz)) => (Some(p), name, pw, d, sz),
            Err(e) => {
                crate::logger::log_error("pdf_io", &format!("Failed to read '{}': {e}", p.display()));
                let _ = evt_tx.send(EngineEvent::LoadFailed {
                    doc_id,
                    error: format!("IO_ERROR: {e}"),
                });
                repaint_ctx.request_repaint();
                return;
            }
        },
        DocSource::Bytes(name, b) => {
            let sz = b.len() as u64;
            (None, name, None, PdfData::from(b), sz)
        }
    };

    let had_password = password.as_deref().is_some_and(|s| !s.is_empty());
    let pdf_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match password.as_deref() {
        Some(pw) if !pw.is_empty() => Pdf::new_with_password(data, pw),
        _ => Pdf::new(data),
    }));
    let pdf_res = match pdf_res {
        Ok(r) => r,
        Err(_) => {
            let label = path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| display_name.clone());
            crate::logger::log_error("pdf_parse", &format!("Panic while parsing '{label}'"));
            let _ = evt_tx.send(EngineEvent::LoadFailed {
                doc_id,
                error: "PARSE_ERROR: Malformed PDF structure".into(),
            });
            repaint_ctx.request_repaint();
            return;
        }
    };
    let pdf = match pdf_res {
        Ok(pdf) => pdf,
        Err(LoadPdfError::Decryption(_)) => {
            if let Some(p) = path {
                let _ = evt_tx.send(EngineEvent::PasswordRequired {
                    doc_id,
                    path: p,
                    wrong_password: had_password,
                });
            } else {
                crate::logger::log_warn("pdf_decrypt", "In-memory PDF requires password");
                let _ = evt_tx.send(EngineEvent::LoadFailed {
                    doc_id,
                    error: "ENCRYPTED_MEMORY".into(),
                });
            }
            repaint_ctx.request_repaint();
            return;
        }
        Err(e) => {
            let label = path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| display_name.clone());
            crate::logger::log_error("pdf_parse", &format!("Failed to parse '{label}': {e}"));
            let _ = evt_tx.send(EngineEvent::LoadFailed {
                doc_id,
                error: format!("PARSE_ERROR: {e}"),
            });
            repaint_ctx.request_repaint();
            return;
        }
    };

    let page_sizes: Vec<[f32; 2]> = pdf
        .pages()
        .iter()
        .map(|p| {
            let (w, h) = p.render_dimensions();
            let sw = if w.is_finite() { w.clamp(1.0, 200_000.0) } else { 612.0 };
            let sh = if h.is_finite() { h.clamp(1.0, 200_000.0) } else { 792.0 };
            [sw, sh]
        })
        .collect();
    let page_count = page_sizes.len();
    if page_count == 0 {
        let _ = evt_tx.send(EngineEvent::LoadFailed {
            doc_id,
            error: "PARSE_ERROR: Document contains no pages".into(),
        });
        repaint_ctx.request_repaint();
        return;
    }
    let has_outlines = pdf
        .xref()
        .get::<Dict<'_>>(pdf.xref().root_id())
        .and_then(|c| c.get::<Dict<'_>>(b"Outlines"))
        .is_some();
    let mut link_index: Option<LinkIndex> = if has_outlines {
        Some(LinkIndex::build(&pdf))
    } else {
        None
    };
    let outlines = match link_index.as_ref() {
        Some(idx) => parse_outlines_with_index(&pdf, idx),
        None => Vec::new(),
    };
    let pdf_version = format!("{:?}", pdf.version()).replace("Pdf", "PDF ");
    let meta_info = pdf.metadata();
    let title = meta_info
        .title
        .as_deref()
        .map(decode_pdf_text_string)
        .filter(|s| !s.trim().is_empty());
    let author = meta_info
        .author
        .as_deref()
        .map(decode_pdf_text_string)
        .filter(|s| !s.trim().is_empty());
    let creator = meta_info
        .creator
        .as_deref()
        .map(decode_pdf_text_string)
        .filter(|s| !s.trim().is_empty());

    // Non-blocking first screen: emit `Loaded` immediately WITHOUT scanning links or extracting text across all pages!
    let _ = evt_tx.send(EngineEvent::Loaded(DocumentMeta {
        doc_id,
        kind: DocumentKind::Pdf,
        path,
        display_name,
        page_sizes,
        outlines,
        page_links: vec![Vec::new(); page_count],
        file_size,
        pdf_version,
        title,
        author,
        creator,
    }));
    repaint_ctx.request_repaint();

    // Persistent caches live on this thread's stack for the entire lifetime of the tab.
    let render_cache = RenderCache::new();
    let interp_cache = InterpreterCache::new();
    let interp_settings = InterpreterSettings::default();
    let render_settings = RenderSettings {
        force_image_interpolation: false,
        aliasing_threshold: None,
        hinting: true,
        glyph_caching: true,
    };
    let mut vello_resources = Resources::default();

    struct LinkPreviewJob {
        preview_id: u64,
        page: usize,
        custom_rect: Option<NormRect>,
        x_norm: Option<f32>,
        y_norm: f32,
        hint_text: Option<String>,
        viewport_aspect: f32,
        target_px_w: u16,
        target_px_h: u16,
        paper_tone: PaperTone,
    }

    struct FlowSliceJob {
        slice_id: String,
        page: usize,
        norm_rect: NormRect,
        target_w_px: u16,
        paper_tone: PaperTone,
    }

    #[derive(Default)]
    struct WorkerQueues {
        snapshot: VecDeque<(usize, NormRect, f32)>,
        link_preview: VecDeque<LinkPreviewJob>,
        flow_slices: VecDeque<FlowSliceJob>,
        region: VecDeque<(usize, RenderKind, PaperTone, bool)>,
        base: VecDeque<(usize, RenderKind, PaperTone, bool)>,
        /// Visible-priority LIFO queue: scrolling to page 300 renders page 300 immediately ahead of 1..299.
        thumb: VecDeque<(usize, RenderKind)>,
        reflow: VecDeque<usize>,
        priority_meta: VecDeque<usize>,
        text: VecDeque<usize>,
        meta_done: HashSet<usize>,
        extracted: HashSet<usize>,
        reflowed: HashSet<usize>,
    }

    impl WorkerQueues {
        fn is_empty(&self) -> bool {
            self.snapshot.is_empty()
                && self.link_preview.is_empty()
                && self.flow_slices.is_empty()
                && self.region.is_empty()
                && self.base.is_empty()
                && self.thumb.is_empty()
                && self.reflow.is_empty()
                && self.priority_meta.is_empty()
                && self.text.is_empty()
        }

        fn enqueue(&mut self, cmd: DocWorkerCmd, page_count: usize) -> bool {
            match cmd {
                DocWorkerCmd::Shutdown => return false,
                DocWorkerCmd::RenderSnapshot {
                    page,
                    norm_rect,
                    scale,
                } => {
                    self.snapshot.push_back((page, norm_rect, scale));
                }
                DocWorkerCmd::RenderLinkPreview {
                    preview_id,
                    page,
                    custom_rect,
                    x_norm,
                    y_norm,
                    hint_text,
                    viewport_aspect,
                    target_px_w,
                    target_px_h,
                    paper_tone,
                } => {
                    if page < page_count {
                        // Latest request for the same preview supersedes older pending pan/zoom frames
                        self.link_preview.retain(|j| j.preview_id != preview_id);
                        self.link_preview.push_back(LinkPreviewJob {
                            preview_id,
                            page,
                            custom_rect,
                            x_norm: x_norm.map(|x| x.clamp(0.0, 0.98)),
                            y_norm: y_norm.clamp(0.0, 0.98),
                            hint_text,
                            viewport_aspect: viewport_aspect.clamp(0.5, 4.0),
                            target_px_w: target_px_w.clamp(120, 1600),
                            target_px_h: target_px_h.clamp(80, 1200),
                            paper_tone,
                        });
                    }
                }
                DocWorkerCmd::Render {
                    page,
                    kind,
                    paper_tone,
                    keep_raw_preview,
                } => match kind {
                    RenderKind::ViewportRegion { .. } => {
                        self.region.retain(|(p, _, _, _)| *p != page);
                        self.region
                            .push_back((page, kind, paper_tone, keep_raw_preview));
                        if !self.meta_done.contains(&page) && !self.priority_meta.contains(&page) {
                            self.priority_meta.push_back(page);
                        }
                    }
                    RenderKind::BasePage { .. } => {
                        self.base.retain(|(p, _, _, _)| *p != page);
                        self.base
                            .push_back((page, kind, paper_tone, keep_raw_preview));
                        if !self.meta_done.contains(&page) && !self.priority_meta.contains(&page) {
                            self.priority_meta.push_back(page);
                        }
                    }
                    RenderKind::Thumb => {
                        // Move visible page to back so pop_back() always renders the latest visible strip first
                        self.thumb.retain(|(p, _)| *p != page);
                        self.thumb.push_back((page, kind));
                        if self.thumb.len() > 64 {
                            self.thumb.pop_front();
                        }
                    }
                },
                DocWorkerCmd::EnsurePageMeta { page } => {
                    if page < page_count
                        && !self.meta_done.contains(&page)
                        && !self.priority_meta.contains(&page)
                    {
                        self.priority_meta.push_front(page);
                    }
                }
                DocWorkerCmd::ExtractPageText { page } => {
                    if page < page_count
                        && !self.extracted.contains(&page)
                        && !self.text.contains(&page)
                    {
                        self.text.push_front(page);
                    }
                }
                DocWorkerCmd::ExtractAllText => {
                    for page in 0..page_count {
                        if !self.extracted.contains(&page) && !self.text.contains(&page) {
                            self.text.push_back(page);
                        }
                    }
                }
                DocWorkerCmd::ReflowPdfPage { page } => {
                    if page < page_count
                        && !self.reflowed.contains(&page)
                        && !self.reflow.contains(&page)
                    {
                        self.reflow.push_back(page);
                    }
                }
                DocWorkerCmd::RenderFlowSlice {
                    slice_id,
                    page,
                    norm_rect,
                    target_w_px,
                    paper_tone,
                } => {
                    if page < page_count {
                        self.flow_slices.retain(|j| j.slice_id != slice_id);
                        self.flow_slices.push_back(FlowSliceJob {
                            slice_id,
                            page,
                            norm_rect,
                            target_w_px: target_w_px.clamp(120, 2200),
                            paper_tone,
                        });
                    }
                }
            }
            true
        }
    }

    let mut queues = WorkerQueues::default();
    let mut image_rects_cache: HashMap<usize, Vec<NormRect>> = HashMap::new();
    // Single-pass layout cache shared between text extraction, link preview framing, and PDF Reading Mode reflow
    let mut layout_cache: HashMap<usize, PdfPageLayout> = HashMap::new();

    // Brief grace window right after `Loaded` so the UI's first-screen `RenderPage` arrives first.
    if let Ok(first_cmd) = cmd_rx.recv_timeout(Duration::from_millis(35)) {
        if !queues.enqueue(first_cmd, page_count) {
            return;
        }
    }

    loop {
        if queues.is_empty() {
            match cmd_rx.recv() {
                Ok(cmd) => {
                    if !queues.enqueue(cmd, page_count) {
                        break;
                    }
                }
                Err(_) => break,
            }
        }

        // Drain all newest UI commands before executing any step so rapid zoom/scroll stays instant.
        while let Ok(cmd) = cmd_rx.try_recv() {
            if !queues.enqueue(cmd, page_count) {
                return;
            }
        }

        // Priority 0: User-requested HD region snapshot to clipboard
        if let Some((page_idx, norm_rect, scale)) = queues.snapshot.pop_front() {
            if let Some(page) = pdf.pages().get(page_idx) {
                let (pw, ph) = page.render_dimensions();
                let pw = pw.max(1.0);
                let ph = ph.max(1.0);
                let rw = (norm_rect.width() * pw).max(1.0);
                let rh = (norm_rect.height() * ph).max(1.0);
                let eff_scale = scale.clamp(1.0, 4.0).min(3000.0 / rw.max(rh));
                let full_w = pw * eff_scale;
                let full_h = ph * eff_scale;
                let crop_x = (norm_rect.x0 * full_w).floor().max(0.0) as u32;
                let crop_y = (norm_rect.y0 * full_h).floor().max(0.0) as u32;
                let crop_w = ((norm_rect.width() * full_w).ceil() as u16).clamp(1, 3200);
                let crop_h = ((norm_rect.height() * full_h).ceil() as u16).clamp(1, 3200);
                let bmp = rasterize_job(
                    doc_id,
                    page_idx,
                    page,
                    RenderKind::ViewportRegion {
                        scale_milli: (eff_scale * 1000.0).round() as u32,
                        crop_x,
                        crop_y,
                        crop_w,
                        crop_h,
                        norm_rect,
                    },
                    &render_cache,
                    &interp_settings,
                    &render_settings,
                    &mut vello_resources,
                    Vec::new(),
                    false,
                    PaperTone::PureWhite,
                    false,
                );
                let _ = evt_tx.send(EngineEvent::SnapshotReady {
                    doc_id,
                    width: bmp.width,
                    height: bmp.height,
                    rgba_premul: bmp.rgba_premul,
                });
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 0.5: Interactive citation / figure mini-viewer (smart column framing + HiDPI viewport render)
        if let Some(job) = queues.link_preview.pop_back() {
            let page_idx = job.page;
            if let Some(page) = pdf.pages().get(page_idx) {
                let (pw, ph) = page.render_dimensions();
                let pw = pw.max(1.0);
                let ph = ph.max(1.0);

                let (norm_rect, column_x_bounds, focus_y_norm) = if let Some(cr) = job.custom_rect {
                    let clamped = NormRect {
                        x0: cr.x0.clamp(0.0, 0.98),
                        y0: cr.y0.clamp(0.0, 0.98),
                        x1: cr.x1.clamp((cr.x0 + 0.02).min(1.0), 1.0),
                        y1: cr.y1.clamp((cr.y0 + 0.02).min(1.0), 1.0),
                    };
                    (clamped, [clamped.x0, clamped.x1], job.y_norm)
                } else {
                    if !layout_cache.contains_key(&page_idx) {
                        let layout = extract_page_layout_cached(page, &interp_settings, &interp_cache);
                        image_rects_cache
                            .entry(page_idx)
                            .or_insert_with(|| layout.image_rects.clone());
                        if layout_cache.len() >= 16 {
                            layout_cache.clear();
                        }
                        layout_cache.insert(page_idx, layout);
                    }
                    let pt = &layout_cache[&page_idx].page_text;
                    compute_smart_link_preview_frame(
                        pt,
                        pw,
                        ph,
                        job.x_norm,
                        job.y_norm,
                        job.hint_text.as_deref(),
                        job.viewport_aspect,
                    )
                };

                let rw_pt = (norm_rect.width() * pw).max(1.0);
                let rh_pt = (norm_rect.height() * ph).max(1.0);
                let sx = job.target_px_w as f32 / rw_pt;
                let sy = job.target_px_h as f32 / rh_pt;
                let eff_scale = sx.min(sy).clamp(0.5, 16.0);
                let full_w = pw * eff_scale;
                let full_h = ph * eff_scale;
                let crop_x = (norm_rect.x0 * full_w).floor().max(0.0) as u32;
                let crop_y = (norm_rect.y0 * full_h).floor().max(0.0) as u32;
                let crop_w = ((norm_rect.width() * full_w).ceil() as u16).clamp(1, 1600);
                let crop_h = ((norm_rect.height() * full_h).ceil() as u16).clamp(1, 1200);
                let actual_norm = NormRect {
                    x0: (crop_x as f32 / full_w.max(1.0)).clamp(0.0, 1.0),
                    y0: (crop_y as f32 / full_h.max(1.0)).clamp(0.0, 1.0),
                    x1: ((crop_x as f32 + crop_w as f32) / full_w.max(1.0)).clamp(0.0, 1.0),
                    y1: ((crop_y as f32 + crop_h as f32) / full_h.max(1.0)).clamp(0.0, 1.0),
                };
                let (img_rects, known) = if job.paper_tone == PaperTone::NightInvert {
                    let rects = image_rects_cache
                        .entry(page_idx)
                        .or_insert_with(|| {
                            extract_page_image_rects_cached(page, &interp_settings, &interp_cache)
                        })
                        .clone();
                    (rects, true)
                } else {
                    (Vec::new(), false)
                };
                let bmp = rasterize_job(
                    doc_id,
                    page_idx,
                    page,
                    RenderKind::ViewportRegion {
                        scale_milli: (eff_scale * 1000.0).round() as u32,
                        crop_x,
                        crop_y,
                        crop_w,
                        crop_h,
                        norm_rect: actual_norm,
                    },
                    &render_cache,
                    &interp_settings,
                    &render_settings,
                    &mut vello_resources,
                    img_rects,
                    known,
                    job.paper_tone,
                    false,
                );
                let _ = evt_tx.send(EngineEvent::LinkPreviewReady {
                    doc_id,
                    preview_id: job.preview_id,
                    page: page_idx,
                    rendered_rect: actual_norm,
                    column_x_bounds,
                    focus_y_norm,
                    width: bmp.width,
                    height: bmp.height,
                    rgba_premul: bmp.rgba_premul,
                });
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 0.75: Lossless high-DPI figure / equation / table slices for PDF Reading Mode
        if let Some(job) = queues.flow_slices.pop_back() {
            if let Some(page) = pdf.pages().get(job.page) {
                let (pw, ph) = page.render_dimensions();
                let pw = pw.max(1.0);
                let ph = ph.max(1.0);
                let nr = NormRect {
                    x0: job.norm_rect.x0.clamp(0.0, 0.98),
                    y0: job.norm_rect.y0.clamp(0.0, 0.98),
                    x1: job.norm_rect.x1.clamp((job.norm_rect.x0 + 0.02).min(1.0), 1.0),
                    y1: job.norm_rect.y1.clamp((job.norm_rect.y0 + 0.02).min(1.0), 1.0),
                };
                let rw_pt = (nr.width() * pw).max(1.0);
                let rh_pt = (nr.height() * ph).max(1.0);
                let eff_scale = (job.target_w_px as f32 / rw_pt)
                    .min(2000.0 / rh_pt)
                    .clamp(0.5, 6.0);
                let full_w = pw * eff_scale;
                let full_h = ph * eff_scale;
                let crop_x = (nr.x0 * full_w).floor().max(0.0) as u32;
                let crop_y = (nr.y0 * full_h).floor().max(0.0) as u32;
                let crop_w = ((nr.width() * full_w).ceil() as u16).clamp(1, 2200);
                let crop_h = ((nr.height() * full_h).ceil() as u16).clamp(1, 2200);
                let (img_rects, known) = if job.paper_tone == PaperTone::NightInvert {
                    let rects = image_rects_cache
                        .entry(job.page)
                        .or_insert_with(|| {
                            extract_page_image_rects_cached(page, &interp_settings, &interp_cache)
                        })
                        .clone();
                    (rects, true)
                } else {
                    (Vec::new(), false)
                };
                let bmp = rasterize_job(
                    doc_id,
                    job.page,
                    page,
                    RenderKind::ViewportRegion {
                        scale_milli: (eff_scale * 1000.0).round() as u32,
                        crop_x,
                        crop_y,
                        crop_w,
                        crop_h,
                        norm_rect: nr,
                    },
                    &render_cache,
                    &interp_settings,
                    &render_settings,
                    &mut vello_resources,
                    img_rects,
                    known,
                    job.paper_tone,
                    false,
                );
                let _ = evt_tx.send(EngineEvent::FlowSliceReady {
                    doc_id,
                    slice_id: job.slice_id,
                    width: bmp.width,
                    height: bmp.height,
                    rgba_premul: bmp.rgba_premul,
                    applied_tone: bmp.applied_tone,
                });
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 1: Exact 1:1 physical-pixel viewport region (most recent first, tone-mapped off UI thread)
        if let Some((page_idx, kind, paper_tone, keep_raw_preview)) = queues.region.pop_back() {
            if let Some(page) = pdf.pages().get(page_idx) {
                let need_rects = paper_tone == PaperTone::NightInvert || keep_raw_preview;
                let (img_rects, known) = if need_rects {
                    let rects = image_rects_cache
                        .entry(page_idx)
                        .or_insert_with(|| {
                            extract_page_image_rects_cached(page, &interp_settings, &interp_cache)
                        })
                        .clone();
                    (rects, true)
                } else {
                    (Vec::new(), false)
                };
                let bmp = rasterize_job(
                    doc_id,
                    page_idx,
                    page,
                    kind,
                    &render_cache,
                    &interp_settings,
                    &render_settings,
                    &mut vello_resources,
                    img_rects,
                    known,
                    paper_tone,
                    keep_raw_preview,
                );
                let _ = evt_tx.send(EngineEvent::PageRendered(bmp));
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 2: Base full-page raster for instant overview / fast scrolling
        if let Some((page_idx, kind, paper_tone, keep_raw_preview)) = queues.base.pop_back() {
            if let Some(page) = pdf.pages().get(page_idx) {
                let need_rects = paper_tone == PaperTone::NightInvert || keep_raw_preview;
                let (img_rects, known) = if need_rects {
                    let rects = image_rects_cache
                        .entry(page_idx)
                        .or_insert_with(|| {
                            extract_page_image_rects_cached(page, &interp_settings, &interp_cache)
                        })
                        .clone();
                    (rects, true)
                } else {
                    (Vec::new(), false)
                };
                let bmp = rasterize_job(
                    doc_id,
                    page_idx,
                    page,
                    kind,
                    &render_cache,
                    &interp_settings,
                    &render_settings,
                    &mut vello_resources,
                    img_rects,
                    known,
                    paper_tone,
                    keep_raw_preview,
                );
                let _ = evt_tx.send(EngineEvent::PageRendered(bmp));
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 3: Visible-priority thumbnails (LIFO: most recently visible strip renders first!)
        if let Some((page_idx, kind)) = queues.thumb.pop_back() {
            if let Some(page) = pdf.pages().get(page_idx) {
                let bmp = rasterize_job(
                    doc_id,
                    page_idx,
                    page,
                    kind,
                    &render_cache,
                    &interp_settings,
                    &render_settings,
                    &mut vello_resources,
                    Vec::new(),
                    false,
                    PaperTone::PureWhite,
                    false,
                );
                let _ = evt_tx.send(EngineEvent::PageRendered(bmp));
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 3.5: On-demand PDF Reading Mode lossless hybrid reflow (also emits `PageTextReady` if not yet sent)
        if let Some(page_idx) = queues.reflow.pop_front() {
            if queues.reflowed.insert(page_idx)
                && let Some(page) = pdf.pages().get(page_idx)
            {
                let (pw, ph) = page.render_dimensions();
                if !layout_cache.contains_key(&page_idx) {
                    let layout = extract_page_layout_cached(page, &interp_settings, &interp_cache);
                    image_rects_cache
                        .entry(page_idx)
                        .or_insert_with(|| layout.image_rects.clone());
                    if layout_cache.len() >= 16 {
                        layout_cache.clear();
                    }
                    layout_cache.insert(page_idx, layout);
                }
                let layout = &layout_cache[&page_idx];
                if queues.extracted.insert(page_idx) {
                    let _ = evt_tx.send(EngineEvent::PageTextReady {
                        doc_id,
                        page: page_idx,
                        text: layout.page_text.clone(),
                    });
                }
                let blocks = reflow_pdf_page(
                    page_idx,
                    pw.max(1.0),
                    ph.max(1.0),
                    layout,
                    page_count > 1,
                );
                let _ = evt_tx.send(EngineEvent::PdfReflowPageReady {
                    doc_id,
                    page: page_idx,
                    blocks,
                });
                repaint_ctx.request_repaint();
            }
            continue;
        }

        // Priority 4: On-demand visible-page links + native annotations
        if let Some(page_idx) = queues.priority_meta.pop_front() {
            if queues.meta_done.insert(page_idx)
                && let Some(page) = pdf.pages().get(page_idx)
            {
                let idx = link_index.get_or_insert_with(|| LinkIndex::build(&pdf));
                let links = idx.parse_page_links(page);
                let mut sent_any = false;
                if !links.is_empty() {
                    let _ = evt_tx.send(EngineEvent::PageLinksReady {
                        doc_id,
                        page: page_idx,
                        links,
                    });
                    sent_any = true;
                }
                let native_annots = parse_page_native_annotations(page, page_idx);
                if !native_annots.is_empty() {
                    let _ = evt_tx.send(EngineEvent::PageNativeAnnotsReady {
                        doc_id,
                        page: page_idx,
                        annotations: native_annots,
                    });
                    sent_any = true;
                }
                if sent_any {
                    repaint_ctx.request_repaint();
                }
            }
            continue;
        }

        // Priority 5: Lazy / on-demand text extraction (visible pages & user-triggered Ctrl+F/Ctrl+K).
        // Single-pass extraction reuses `interp_cache` and populates both `image_rects_cache` and `layout_cache`!
        if let Some(page_idx) = queues.text.pop_front() {
            if queues.extracted.insert(page_idx)
                && let Some(page) = pdf.pages().get(page_idx)
            {
                let layout = extract_page_layout_cached(page, &interp_settings, &interp_cache);
                image_rects_cache
                    .entry(page_idx)
                    .or_insert_with(|| layout.image_rects.clone());
                let text = layout.page_text.clone();
                if layout_cache.len() >= 16 {
                    layout_cache.clear();
                }
                layout_cache.insert(page_idx, layout);
                let _ = evt_tx.send(EngineEvent::PageTextReady {
                    doc_id,
                    page: page_idx,
                    text,
                });
                repaint_ctx.request_repaint();
            }
            continue;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rasterize_job<'a>(
    doc_id: u64,
    page_idx: usize,
    page: &'a Page<'a>,
    kind: RenderKind,
    cache: &RenderCache<'a>,
    interp_settings: &InterpreterSettings,
    render_settings: &RenderSettings,
    resources: &mut Resources,
    image_rects: Vec<NormRect>,
    image_rects_known: bool,
    paper_tone: PaperTone,
    keep_raw_preview: bool,
) -> RenderedBitmap {
    let (raw_w, raw_h) = page.render_dimensions();
    let page_w = if raw_w.is_finite() { raw_w.clamp(1.0, 200_000.0) } else { 612.0 };
    let page_h = if raw_h.is_finite() { raw_h.clamp(1.0, 200_000.0) } else { 792.0 };

    // Strictly enforce maximum raster bounds so gigantic scanned engineering drawings
    // (e.g. 24000x18000 pt MediaBox) NEVER bypass max_side or explode memory.
    let (target_w, target_h, transform) = match kind {
        RenderKind::Thumb => {
            const MAX_THUMB_SIDE: f32 = 300.0;
            let scale = (MAX_THUMB_SIDE / page_w.max(page_h)).clamp(1e-4, 0.8);
            let w = ((page_w * scale).round() as u32).clamp(1, MAX_THUMB_SIDE as u32) as u16;
            let h = ((page_h * scale).round() as u32).clamp(1, MAX_THUMB_SIDE as u32) as u16;
            let tf = Affine::scale(scale as f64) * page.initial_transform(true).to_kurbo();
            (w, h, tf)
        }
        RenderKind::BasePage { scale_milli } => {
            const MAX_BASE_SIDE: f32 = 1200.0;
            let req = (scale_milli as f32 / 1000.0).clamp(0.15, 2.0);
            let scale = req.min(MAX_BASE_SIDE / page_w.max(page_h)).max(1e-4);
            let w = ((page_w * scale).round() as u32).clamp(1, MAX_BASE_SIDE as u32) as u16;
            let h = ((page_h * scale).round() as u32).clamp(1, MAX_BASE_SIDE as u32) as u16;
            let tf = Affine::scale(scale as f64) * page.initial_transform(true).to_kurbo();
            (w, h, tf)
        }
        RenderKind::ViewportRegion {
            scale_milli,
            crop_x,
            crop_y,
            crop_w,
            crop_h,
            ..
        } => {
            let scale = (scale_milli as f64 / 1000.0).clamp(1e-4, 64.0);
            let mut w = crop_w.clamp(1, 3840) as u32;
            let mut h = crop_h.clamp(1, 3840) as u32;
            const MAX_REGION_PIXELS: u64 = 3840 * 2400;
            if (w as u64) * (h as u64) > MAX_REGION_PIXELS {
                let s = (MAX_REGION_PIXELS as f64 / ((w as f64) * (h as f64))).sqrt();
                w = ((w as f64 * s).floor() as u32).max(1);
                h = ((h as f64 * s).floor() as u32).max(1);
            }
            let tf = Affine::translate((-(crop_x as f64), -(crop_y as f64)))
                * Affine::scale(scale)
                * page.initial_transform(true).to_kurbo();
            (w as u16, h as u16, tf)
        }
    };

    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut ctx = RenderContext::new(target_w, target_h);
        hayro::render_into(page, cache, interp_settings, render_settings, &mut ctx, transform);
        ctx.flush();

        let mut pixmap = Pixmap::new(ctx.width(), ctx.height());
        ctx.render_with(
            &mut pixmap,
            resources,
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        pixmap
    }));

    let (width, height, mut rgba_premul) = match rendered {
        Ok(pixmap) => {
            let w = pixmap.width() as usize;
            let h = pixmap.height() as usize;
            let data = pixmap.data();
            let mut buf = Vec::with_capacity(data.len() * 4);
            for px in data {
                buf.extend_from_slice(&[px.r, px.g, px.b, px.a]);
            }
            (w, h, buf)
        }
        Err(_) => {
            crate::logger::log_error(
                "pdf_render",
                &format!("Recovered from panic while rasterizing doc={doc_id} page={page_idx}"),
            );
            let w = target_w as usize;
            let h = target_h as usize;
            (w, h, vec![255u8; w * h * 4])
        }
    };

    // Detect content crop bounds on raw white paper BEFORE dark-mode tone mapping!
    let content_crop = if matches!(kind, RenderKind::BasePage { .. }) {
        detect_content_crop_bounds(&rgba_premul, width, height)
    } else {
        None
    };

    let raw_preview_rgba = if keep_raw_preview && matches!(kind, RenderKind::BasePage { .. }) {
        Some(rgba_premul.clone())
    } else {
        None
    };

    let tex_norm = match kind {
        RenderKind::ViewportRegion { norm_rect, .. } => norm_rect,
        _ => NormRect {
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
        },
    };
    apply_paper_tone_pixels_smart(
        &mut rgba_premul,
        width,
        height,
        tex_norm,
        &image_rects,
        paper_tone,
    );

    let edge_bg_colors = if matches!(kind, RenderKind::BasePage { .. }) {
        sample_edge_bg_colors(&rgba_premul, width, height)
    } else {
        [Color32::WHITE; 4]
    };

    RenderedBitmap {
        doc_id,
        page: page_idx,
        kind,
        width,
        height,
        rgba_premul,
        applied_tone: paper_tone,
        raw_preview_rgba,
        edge_bg_colors,
        image_rects,
        image_rects_known,
        content_crop,
    }
}
/// Detect tight non-white content bounds on a rendered page for Auto Crop White Margins.
fn detect_content_crop_bounds(rgba: &[u8], w: usize, h: usize) -> Option<NormRect> {
    if w < 16 || h < 16 || rgba.len() != w * h * 4 {
        return None;
    }
    let step = ((w.max(h)) / 360).max(1);
    let mut min_x = w;
    let mut max_x = 0usize;
    let mut min_y = h;
    let mut max_y = 0usize;

    let mut y = 0;
    while y < h {
        let row = y * w;
        let mut x = 0;
        while x < w {
            let i = (row + x) * 4;
            if rgba[i] < 246 || rgba[i + 1] < 246 || rgba[i + 2] < 246 {
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }
            x += step;
        }
        y += step;
    }

    if min_x >= max_x || min_y >= max_y {
        return None;
    }

    let pad_x = 0.024f32;
    let pad_y = 0.020f32;
    let x0 = (min_x as f32 / w as f32 - pad_x).clamp(0.0, 0.42);
    let y0 = (min_y as f32 / h as f32 - pad_y).clamp(0.0, 0.42);
    let x1 = (max_x as f32 / w as f32 + pad_x).clamp(x0 + 0.25, 1.0);
    let y1 = (max_y as f32 / h as f32 + pad_y).clamp(y0 + 0.25, 1.0);

    Some(NormRect { x0, y0, x1, y1 })
}

/// Fast zero-decode collector that locates embedded raster images (`Image::Raster`) on a page so
/// semantic dark mode preserves original photo/figure colors instead of inverting them.
fn extract_page_image_rects_cached<'a>(
    page: &'a Page<'a>,
    settings: &InterpreterSettings,
    cache: &InterpreterCache<'a>,
) -> Vec<NormRect> {
    let (page_w, page_h) = page.render_dimensions();
    let page_w = page_w.max(1.0) as f64;
    let page_h = page_h.max(1.0) as f64;

    let initial = page.initial_transform(true).to_kurbo();
    let target = KRect::new(0.0, 0.0, page_w, page_h);
    let mut ctx = Context::new(initial, target, cache, page.xref(), settings.clone());
    let mut device = ImageRectCollector {
        page_w,
        page_h,
        rects: Vec::new(),
    };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        interpret_page(page, &mut ctx, &mut device);
    }));
    device.rects
}

#[allow(dead_code)]
pub fn extract_page_image_rects(page: &Page<'_>, settings: &InterpreterSettings) -> Vec<NormRect> {
    let cache = InterpreterCache::new();
    extract_page_image_rects_cached(page, settings, &cache)
}

struct ImageRectCollector {
    page_w: f64,
    page_h: f64,
    rects: Vec<NormRect>,
}

impl<'a> Device<'a> for ImageRectCollector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        if self.rects.len() >= 256 {
            return;
        }
        if let Some(nr) = raster_image_norm_rect(&image, &props, self.page_w, self.page_h)
            && nr.width() > 0.01
            && nr.height() > 0.01
        {
            self.rects.push(nr);
        }
    }
}

#[inline]
fn raster_image_norm_rect<'a>(
    image: &Image<'a, '_>,
    props: &ImageDrawProps<'a>,
    page_w: f64,
    page_h: f64,
) -> Option<NormRect> {
    let Image::Raster(r) = image else {
        return None;
    };
    let iw = r.width() as f64;
    let ih = r.height() as f64;
    if iw <= 1.0 || ih <= 1.0 {
        return None;
    }
    let tf = props.transform;
    let corners = [
        tf * Point::new(0.0, 0.0),
        tf * Point::new(iw, 0.0),
        tf * Point::new(0.0, ih),
        tf * Point::new(iw, ih),
    ];
    if !corners.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return None;
    }
    let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    Some(NormRect {
        x0: (min_x / page_w).clamp(0.0, 1.0) as f32,
        y0: (min_y / page_h).clamp(0.0, 1.0) as f32,
        x1: (max_x / page_w).clamp(0.0, 1.0) as f32,
        y1: (max_y / page_h).clamp(0.0, 1.0) as f32,
    })
}

/// Single-pass page interpretation reusing a shared `InterpreterCache`: extracts compact
/// `PageText`, per-glyph `GlyphStyle` (size/bold/italic), embedded raster `image_rects`,
/// and non-background `vector_rects` together for both normal reading and lossless hybrid Reading Mode.
pub(crate) fn extract_page_layout_cached<'a>(
    page: &'a Page<'a>,
    settings: &InterpreterSettings,
    cache: &InterpreterCache<'a>,
) -> PdfPageLayout {
    let (page_w, page_h) = page.render_dimensions();
    let page_w = page_w.max(1.0) as f64;
    let page_h = page_h.max(1.0) as f64;

    let initial = page.initial_transform(true).to_kurbo();
    let target = KRect::new(0.0, 0.0, page_w, page_h);
    let mut ctx = Context::new(initial, target, cache, page.xref(), settings.clone());
    let mut device = TextAndImageExtractorDevice {
        page_w,
        page_h,
        glyphs: Vec::new(),
        image_rects: Vec::new(),
        vector_rects: Vec::new(),
        has_large_image: false,
    };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        interpret_page(page, &mut ctx, &mut device);
    }));

    // Deduplicate faux-bold / double-struck glyphs (common in Word/WPS Chinese PDF headings)
    // and mark them `bold = true` for Reading Mode heading/emphasis fidelity!
    let mut deduped: Vec<(String, NormRect, GlyphStyle)> = Vec::with_capacity(device.glyphs.len());
    for (text, rect, style) in device.glyphs {
        if text.is_empty() {
            continue;
        }
        let mut merged_dup = false;
        let check_from = deduped.len().saturating_sub(64);
        for (prev_text, prev_rect, prev_style) in deduped[check_from..].iter_mut().rev() {
            if *prev_text == text && rects_faux_bold_overlap(*prev_rect, rect) {
                *prev_rect = prev_rect.union(rect);
                prev_style.bold = true;
                merged_dup = true;
                break;
            }
        }
        if !merged_dup {
            deduped.push((text, rect, style));
        }
    }

    let mut raw_glyphs = Vec::with_capacity(deduped.len());
    let mut glyph_styles = Vec::with_capacity(deduped.len());
    for (t, r, s) in deduped {
        raw_glyphs.push((t, r));
        glyph_styles.push(s);
    }

    let page_text = PageText::from_raw_glyphs(raw_glyphs, device.has_large_image);
    PdfPageLayout {
        page_text,
        glyph_styles,
        image_rects: device.image_rects,
        vector_rects: device.vector_rects,
    }
}

#[allow(dead_code)]
pub fn extract_page_text(page: &Page<'_>, settings: &InterpreterSettings) -> PageText {
    let cache = InterpreterCache::new();
    extract_page_layout_cached(page, settings, &cache).page_text
}

fn rects_faux_bold_overlap(a: NormRect, b: NormRect) -> bool {
    let min_w = a.width().min(b.width()).max(0.001);
    let min_h = a.height().min(b.height()).max(0.002);
    let max_w = a.width().max(b.width()).max(0.002);
    let ov_x = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0);
    let ov_y = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
    let cx_diff = ((a.x0 + a.x1) * 0.5 - (b.x0 + b.x1) * 0.5).abs();
    ov_y >= min_h * 0.50 && ov_x >= min_w * 0.45 && cx_diff <= max_w * 0.45
}

fn merge_overlapping_line_rects(rects: &mut Vec<NormRect>) {
    let mut i = 0;
    while i < rects.len() {
        let mut merged_any = false;
        let mut j = i + 1;
        while j < rects.len() {
            let a = rects[i];
            let b = rects[j];
            let min_h = a.height().min(b.height()).max(0.002);
            let ov_y = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
            let h_overlap = a.x0 <= b.x1 + 0.002 && b.x0 <= a.x1 + 0.002;
            if ov_y >= min_h * 0.50 && h_overlap {
                rects[i] = a.union(b);
                rects.remove(j);
                merged_any = true;
            } else {
                j += 1;
            }
        }
        if !merged_any {
            i += 1;
        }
    }
}

struct TextAndImageExtractorDevice {
    page_w: f64,
    page_h: f64,
    glyphs: Vec<(String, NormRect, GlyphStyle)>,
    image_rects: Vec<NormRect>,
    vector_rects: Vec<NormRect>,
    has_large_image: bool,
}

impl<'a> Device<'a> for TextAndImageExtractorDevice {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, _: &DrawMode) {
        if self.vector_rects.len() >= 512 {
            return;
        }
        let bb = path.bounding_box();
        if !bb.x0.is_finite() || !bb.y0.is_finite() || !bb.x1.is_finite() || !bb.y1.is_finite() {
            return;
        }
        let tf = props.transform;
        let corners = [
            tf * Point::new(bb.x0, bb.y0),
            tf * Point::new(bb.x1, bb.y0),
            tf * Point::new(bb.x0, bb.y1),
            tf * Point::new(bb.x1, bb.y1),
        ];
        if !corners.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
            return;
        }
        let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let max_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        let nr = NormRect {
            x0: (min_x / self.page_w).clamp(0.0, 1.0) as f32,
            y0: (min_y / self.page_h).clamp(0.0, 1.0) as f32,
            x1: (max_x / self.page_w).clamp(0.0, 1.0) as f32,
            y1: (max_y / self.page_h).clamp(0.0, 1.0) as f32,
        };
        let area = nr.width() * nr.height();
        if area < 0.88 && (nr.width() >= 0.008 || nr.height() >= 0.008) {
            self.vector_rects.push(nr);
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        if let Some(nr) = raster_image_norm_rect(&image, &props, self.page_w, self.page_h) {
            if nr.width() * nr.height() >= 0.35 {
                self.has_large_image = true;
            }
            if self.image_rects.len() < 256 && nr.width() > 0.01 && nr.height() > 0.01 {
                self.image_rects.push(nr);
            }
        }
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        draw_mode: &DrawMode,
    ) {
        const MAX_GLYPHS_PER_PAGE: usize = 60_000;
        if self.glyphs.len() >= MAX_GLYPHS_PER_PAGE {
            return;
        }
        let mode_bold = matches!(draw_mode, DrawMode::FillAndStroke(_, _));
        for pg in glyph_run.glyphs() {
            if self.glyphs.len() >= MAX_GLYPHS_PER_PAGE {
                break;
            }
            let unicode = match pg.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => {
                    let code = pg.char_code();
                    if (0x20..=0x7E).contains(&code) {
                        char::from_u32(code).map(|c| c.to_string()).unwrap_or_default()
                    } else {
                        String::new()
                    }
                }
            };
            if unicode.is_empty() || unicode.chars().all(|c| c == '\0') {
                continue;
            }

            let combined: Affine = props.transform * pg.transform();
            let coeffs = combined.as_coeffs();
            let scale_x = (coeffs[0] * coeffs[0] + coeffs[1] * coeffs[1]).sqrt();
            let scale_y = (coeffs[2] * coeffs[2] + coeffs[3] * coeffs[3]).sqrt();
            let font_size_pt = (scale_y * 1000.0).clamp(5.0, 96.0) as f32;
            // Detect 90°/270° vertical margin watermarks (e.g. Wiley/AGU/IEEE/arXiv download stamps)
            // and diagonal watermarks directly from the glyph baseline vector `(coeffs[0], coeffs[1])`.
            let rotated = scale_x > 1e-6 && coeffs[1].abs() > coeffs[0].abs() * 0.45;
            // Only classify upright horizontal text with oblique shear as italic — NEVER rotated text!
            let italic = !rotated && scale_y > 1e-6 && (coeffs[2].abs() / scale_y) > 0.14;
            let bbox_local = match &**pg {
                Glyph::Outline(og) => {
                    let adv = og.advance_width().unwrap_or(550.0) as f64;
                    let outline_bb = og.outline().bounding_box();
                    if outline_bb.width() > 1.0 && outline_bb.height() > 1.0 {
                        // Tight optical text metrics: hugs cap/x-height & baseline cleanly so
                        // strikeout cuts squarely through glyph optical center and underline sits crisply underneath.
                        let x0 = outline_bb.x0.min(0.0);
                        let x1 = outline_bb.x1.max(adv);
                        let y0 = outline_bb.y0.clamp(-220.0, -110.0);
                        let y1 = outline_bb.y1.clamp(680.0, 820.0);
                        KRect::new(x0, y0, x1, y1)
                    } else {
                        KRect::new(0.0, -140.0, adv.max(250.0), 740.0)
                    }
                }
                Glyph::Type3(t3) => {
                    let adv = t3.advance_width().unwrap_or(550.0) as f64;
                    KRect::new(0.0, -140.0, adv.max(250.0), 740.0)
                }
            };

            let corners = [
                combined * Point::new(bbox_local.x0, bbox_local.y0),
                combined * Point::new(bbox_local.x1, bbox_local.y0),
                combined * Point::new(bbox_local.x0, bbox_local.y1),
                combined * Point::new(bbox_local.x1, bbox_local.y1),
            ];
            if !corners.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
                continue;
            }
            let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let max_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
            let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            let max_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);

            let rect = NormRect {
                x0: (min_x / self.page_w).clamp(0.0, 1.0) as f32,
                y0: (min_y / self.page_h).clamp(0.0, 1.0) as f32,
                x1: (max_x / self.page_w).clamp(0.0, 1.0) as f32,
                y1: (max_y / self.page_h).clamp(0.0, 1.0) as f32,
            };

            if rect.width() > 0.0 || rect.height() > 0.0 {
                self.glyphs.push((
                    unicode,
                    rect,
                    GlyphStyle {
                        font_size_pt,
                        bold: mode_bold,
                        italic,
                        rotated,
                    },
                ));
            }
        }
    }
}

#[cfg(test)]
pub fn parse_outlines(pdf: &Pdf) -> Vec<OutlineItem> {
    let idx = LinkIndex::build(pdf);
    parse_outlines_with_index(pdf, &idx)
}

pub fn parse_outlines_with_index(pdf: &Pdf, link_index: &LinkIndex) -> Vec<OutlineItem> {
    let xref = pdf.xref();
    let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id()) else {
        return Vec::new();
    };
    let Some(outlines) = catalog.get::<Dict<'_>>(b"Outlines") else {
        return Vec::new();
    };

    let mut visited = HashSet::new();
    let Some(first) = outlines.get::<Dict<'_>>(b"First") else {
        return Vec::new();
    };
    let mut total_nodes = 0usize;
    collect_outline_siblings(first, link_index, &mut visited, &mut total_nodes, 0)
}

fn collect_outline_siblings<'a>(
    first: Dict<'a>,
    link_index: &LinkIndex,
    visited: &mut HashSet<ObjectIdentifier>,
    total_nodes: &mut usize,
    depth: usize,
) -> Vec<OutlineItem> {
    const MAX_OUTLINE_DEPTH: usize = 32;
    const MAX_OUTLINE_NODES: usize = 16_384;
    if depth > MAX_OUTLINE_DEPTH || *total_nodes >= MAX_OUTLINE_NODES {
        return Vec::new();
    }
    let mut items = Vec::new();
    let mut cursor = Some(first);
    while let Some(dict) = cursor {
        if *total_nodes >= MAX_OUTLINE_NODES {
            break;
        }
        if let Some(oid) = dict.obj_id()
            && !visited.insert(oid)
        {
            break;
        }
        *total_nodes += 1;

        // Leave missing /Title empty so UI displays localized fallback (zero hardcoded Chinese in engine)
        let title = dict
            .get::<PdfString<'_>>(b"Title")
            .map(|s| decode_pdf_text_string(s.as_bytes()))
            .unwrap_or_default();

        let (page, y_norm) = match resolve_link_target(
            &dict,
            &link_index.page_id_map,
            &link_index.page_geoms,
            &link_index.named_dests,
        ) {
            Some(LinkTarget::Page { page, y_norm, .. }) => (Some(page), y_norm),
            _ => (None, None),
        };
        let children = dict
            .get::<Dict<'_>>(b"First")
            .map(|child| {
                collect_outline_siblings(child, link_index, visited, total_nodes, depth + 1)
            })
            .unwrap_or_default();

        items.push(OutlineItem {
            title,
            page,
            y_norm,
            children,
        });

        cursor = dict.get::<Dict<'_>>(b"Next");
    }
    items
}

fn dest_array_to_page_xy(
    arr: &Array<'_>,
    page_id_map: &HashMap<ObjectIdentifier, usize>,
    page_geoms: &[(Affine, f64, f64)],
) -> Option<(usize, Option<f32>, Option<f32>)> {
    let items: Vec<MaybeRef<Object<'_>>> = arr.raw_iter().collect();
    let first = items.first()?;
    let page = match first {
        MaybeRef::Ref(r) => page_id_map.get(&(*r).into()).copied()?,
        MaybeRef::NotRef(Object::Number(n)) => n.as_i64().max(0) as usize,
        _ => return None,
    };
    let (tf, pw, ph) = page_geoms
        .get(page)
        .copied()
        .unwrap_or((Affine::IDENTITY, 612.0, 792.0));
    let pw = pw.max(1.0);
    let ph = ph.max(1.0);
    let mut x_norm: Option<f32> = None;
    let mut y_norm: Option<f32> = None;
    let num_at = |idx: usize| -> Option<f64> {
        match items.get(idx) {
            Some(MaybeRef::NotRef(Object::Number(n))) => Some(n.as_f64()),
            _ => None,
        }
    };
    if let Some(MaybeRef::NotRef(Object::Name(kind))) = items.get(1) {
        let (pdf_x, pdf_y) = match kind.as_ref() {
            b"XYZ" => (num_at(2), num_at(3)),
            b"FitH" | b"FitBH" => (None, num_at(2)),
            b"FitV" | b"FitBV" => (num_at(2), None),
            b"FitR" => {
                let l = num_at(2);
                let r = num_at(4);
                let t = num_at(5);
                let x = match (l, r) {
                    (Some(a), Some(b)) => Some((a + b) * 0.5),
                    (Some(a), None) => Some(a),
                    _ => None,
                };
                (x, t)
            }
            _ => (None, None),
        };
        if pdf_x.is_some() || pdf_y.is_some() {
            let pt = tf * Point::new(pdf_x.unwrap_or(0.0), pdf_y.unwrap_or(0.0));
            if pdf_x.is_some() {
                let xn = (pt.x / pw).clamp(0.0, 0.98) as f32;
                // Ignore trivial origin 0.0 left hints only when clearly unpositioned? Keep actual value;
                // smart column detector handles <= 0.02 cleanly.
                x_norm = Some(xn);
            }
            if pdf_y.is_some() {
                y_norm = Some((pt.y / ph).clamp(0.0, 0.96) as f32);
            }
        }
    }
    Some((page, x_norm, y_norm))
}

/// Document-level link & outline destination lookup table (direct + `/Dests` + `/Names /Dests`).
/// Built once per worker thread and shared by both `parse_outlines_with_index` and `parse_page_links`.
pub struct LinkIndex {
    page_id_map: HashMap<ObjectIdentifier, usize>,
    page_geoms: Vec<(Affine, f64, f64)>,
    named_dests: HashMap<String, (usize, Option<f32>, Option<f32>)>,
}

impl LinkIndex {
    pub fn build(pdf: &Pdf) -> Self {
        let mut page_id_map: HashMap<ObjectIdentifier, usize> = HashMap::new();
        let mut page_geoms: Vec<(Affine, f64, f64)> = Vec::with_capacity(pdf.pages().len());
        for (idx, page) in pdf.pages().iter().enumerate() {
            if let Some(oid) = page.raw().obj_id() {
                page_id_map.insert(oid, idx);
            }
            let (pw, ph) = page.render_dimensions();
            page_geoms.push((
                page.initial_transform(true).to_kurbo(),
                pw.max(1.0) as f64,
                ph.max(1.0) as f64,
            ));
        }

        let mut named_dests: HashMap<String, (usize, Option<f32>, Option<f32>)> = HashMap::new();
        let xref = pdf.xref();
        if let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id()) {
            if let Some(dests_dict) = catalog.get::<Dict<'_>>(b"Dests") {
                for (k, _) in dests_dict.entries() {
                    let key_str = String::from_utf8_lossy(k.as_ref()).to_string();
                    if let Some(arr) = dests_dict.get::<Array<'_>>(k.as_ref()) {
                        if let Some(dest) = dest_array_to_page_xy(&arr, &page_id_map, &page_geoms) {
                            named_dests.insert(key_str, dest);
                        }
                    } else if let Some(d) = dests_dict.get::<Dict<'_>>(k.as_ref())
                        && let Some(arr) = d.get::<Array<'_>>(b"D")
                        && let Some(dest) = dest_array_to_page_xy(&arr, &page_id_map, &page_geoms)
                    {
                        named_dests.insert(key_str, dest);
                    }
                }
            }
            if let Some(names) = catalog.get::<Dict<'_>>(b"Names")
                && let Some(dests_tree) = names.get::<Dict<'_>>(b"Dests")
            {
                let mut visited = HashSet::new();
                collect_name_tree_dests(
                    &dests_tree,
                    &page_id_map,
                    &page_geoms,
                    &mut named_dests,
                    &mut visited,
                    0,
                );
            }
        }

        Self {
            page_id_map,
            page_geoms,
            named_dests,
        }
    }

    pub fn parse_page_links(&self, page: &Page<'_>) -> Vec<PdfLink> {
        let (pw, ph) = page.render_dimensions();
        let pw = pw.max(1.0) as f64;
        let ph = ph.max(1.0) as f64;
        let tf = page.initial_transform(true).to_kurbo();
        let mut links = Vec::new();

        if let Some(annots) = page.raw().get::<Array<'_>>(b"Annots") {
            for dict in annots.iter::<Dict<'_>>().take(4096) {
                let is_link = dict
                    .get::<Name<'_>>(b"Subtype")
                    .is_some_and(|n| n.as_ref() == b"Link");
                if !is_link {
                    continue;
                }
                let Some(rect_arr) = dict.get::<Array<'_>>(b"Rect") else {
                    continue;
                };
                let nums: Vec<f64> = rect_arr.iter::<f64>().take(4).collect();
                if nums.len() < 4 || !nums.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let corners = [
                    tf * Point::new(nums[0], nums[1]),
                    tf * Point::new(nums[2], nums[1]),
                    tf * Point::new(nums[0], nums[3]),
                    tf * Point::new(nums[2], nums[3]),
                ];
                let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
                let max_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
                let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
                let max_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
                let rect = NormRect {
                    x0: (min_x / pw).clamp(0.0, 1.0) as f32,
                    y0: (min_y / ph).clamp(0.0, 1.0) as f32,
                    x1: (max_x / pw).clamp(0.0, 1.0) as f32,
                    y1: (max_y / ph).clamp(0.0, 1.0) as f32,
                };
                if rect.width() <= 0.001 || rect.height() <= 0.001 {
                    continue;
                }

                if let Some(target) = resolve_link_target(
                    &dict,
                    &self.page_id_map,
                    &self.page_geoms,
                    &self.named_dests,
                ) {
                    links.push(PdfLink { rect, target });
                }
            }
        }
        links
    }
}

/// Extract all native PDF link annotations (`/Subtype /Link`) across all pages.
#[allow(dead_code)]
pub fn parse_all_page_links(pdf: &Pdf) -> Vec<Vec<PdfLink>> {
    let index = LinkIndex::build(pdf);
    pdf.pages()
        .iter()
        .map(|page| index.parse_page_links(page))
        .collect()
}

fn collect_name_tree_dests(
    node: &Dict<'_>,
    page_id_map: &HashMap<ObjectIdentifier, usize>,
    page_geoms: &[(Affine, f64, f64)],
    out: &mut HashMap<String, (usize, Option<f32>, Option<f32>)>,
    visited: &mut HashSet<ObjectIdentifier>,
    depth: usize,
) {
    if depth > 32 || out.len() >= 65_536 {
        return;
    }
    if let Some(oid) = node.obj_id()
        && !visited.insert(oid)
    {
        return;
    }
    if let Some(names_arr) = node.get::<Array<'_>>(b"Names") {
        let mut iter = names_arr.iter::<Object<'_>>();
        while let (Some(k_obj), Some(v_obj)) = (iter.next(), iter.next()) {
            let key = match k_obj {
                Object::String(s) => decode_pdf_text_string(s.as_bytes()),
                Object::Name(n) => String::from_utf8_lossy(n.as_ref()).to_string(),
                _ => continue,
            };
            let dest_opt = match v_obj {
                Object::Array(arr) => dest_array_to_page_xy(&arr, page_id_map, page_geoms),
                Object::Dict(d) => d
                    .get::<Array<'_>>(b"D")
                    .and_then(|arr| dest_array_to_page_xy(&arr, page_id_map, page_geoms)),
                _ => None,
            };
            if let Some(dest) = dest_opt {
                out.insert(key, dest);
            }
        }
    }
    if let Some(kids) = node.get::<Array<'_>>(b"Kids") {
        for kid in kids.iter::<Dict<'_>>() {
            collect_name_tree_dests(&kid, page_id_map, page_geoms, out, visited, depth + 1);
        }
    }
}

fn resolve_dest_object(
    dict: &Dict<'_>,
    key: &[u8],
    page_id_map: &HashMap<ObjectIdentifier, usize>,
    page_geoms: &[(Affine, f64, f64)],
    named_dests: &HashMap<String, (usize, Option<f32>, Option<f32>)>,
) -> Option<LinkTarget> {
    if let Some(arr) = dict.get::<Array<'_>>(key)
        && let Some((pg, x_norm, y_norm)) = dest_array_to_page_xy(&arr, page_id_map, page_geoms)
    {
        return Some(LinkTarget::Page {
            page: pg,
            x_norm,
            y_norm,
        });
    }
    if let Some(s) = dict.get::<PdfString<'_>>(key) {
        let name = decode_pdf_text_string(s.as_bytes());
        if let Some(&(pg, x_norm, y_norm)) = named_dests.get(&name) {
            return Some(LinkTarget::Page {
                page: pg,
                x_norm,
                y_norm,
            });
        }
    }
    if let Some(n) = dict.get::<Name<'_>>(key) {
        let name = String::from_utf8_lossy(n.as_ref()).to_string();
        if let Some(&(pg, x_norm, y_norm)) = named_dests.get(&name) {
            return Some(LinkTarget::Page {
                page: pg,
                x_norm,
                y_norm,
            });
        }
    }
    None
}

fn resolve_link_target(
    dict: &Dict<'_>,
    page_id_map: &HashMap<ObjectIdentifier, usize>,
    page_geoms: &[(Affine, f64, f64)],
    named_dests: &HashMap<String, (usize, Option<f32>, Option<f32>)>,
) -> Option<LinkTarget> {
    if let Some(t) = resolve_dest_object(dict, b"Dest", page_id_map, page_geoms, named_dests) {
        return Some(t);
    }
    if let Some(action) = dict.get::<Dict<'_>>(b"A") {
        if let Some(s) = action.get::<Name<'_>>(b"S") {
            match s.as_ref() {
                b"GoTo" => {
                    return resolve_dest_object(
                        &action,
                        b"D",
                        page_id_map,
                        page_geoms,
                        named_dests,
                    );
                }
                b"URI" => {
                    if let Some(uri) = action.get::<PdfString<'_>>(b"URI") {
                        let url = decode_pdf_text_string(uri.as_bytes());
                        if !url.trim().is_empty() {
                            return Some(LinkTarget::Uri(url));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// Automatically frame an internal citation / figure preview onto the exact target column
/// (supporting single-column, wide-margin academic layouts, and 2/3-column layouts) with the
/// cited item centered vertically in the mini-viewer viewport.
/// Returns `(view_rect, column_x_bounds, refined_focus_y)`.
pub(crate) fn compute_smart_link_preview_frame(
    page_text: &PageText,
    page_w: f32,
    page_h: f32,
    x_norm: Option<f32>,
    y_norm: f32,
    hint_text: Option<&str>,
    viewport_aspect: f32,
) -> (NormRect, [f32; 2], f32) {
    let pw = page_w.max(1.0);
    let ph = page_h.max(1.0);
    let aspect = viewport_aspect.clamp(0.5, 4.0);

    // 1) Collect glyphs around the vertical band of y_norm to detect column geometry cleanly
    let mut band_rects: Vec<NormRect> = Vec::new();
    for g in &page_text.glyphs {
        let cy = (g.rect.y0 + g.rect.y1) * 0.5;
        if cy >= (y_norm - 0.22).max(0.0) && cy <= (y_norm + 0.30).min(1.0) {
            band_rects.push(g.rect);
        }
    }
    if band_rects.len() < 12 {
        band_rects = page_text.glyphs.iter().map(|g| g.rect).collect();
    }

    // 2) Horizontal occupancy histogram (200 bins = 0.005 width each) to find real text columns
    let columns = detect_text_columns(&band_rects);

    // 3) Optionally match `hint_text` (e.g. "13", "[13]", "Fig. 2") to refine BOTH exact column & y
    let mut matched_col_x: Option<f32> = None;
    let mut focus_y = y_norm.clamp(0.0, 0.96);
    if let Some(hint) = hint_text.map(str::trim).filter(|s| !s.is_empty() && s.len() <= 24)
        && let Some((mx, my)) = find_citation_hint_anchor(page_text, hint, y_norm)
    {
        matched_col_x = Some(mx);
        focus_y = my;
    }

    // 4) Pick the target column: hint match > explicit PDF x_norm > closest column to y_norm
    let chosen_col: [f32; 2] = if columns.is_empty() {
        [0.04, 0.96]
    } else if columns.len() == 1 {
        columns[0]
    } else {
        let probe_x = matched_col_x.or_else(|| x_norm.filter(|&x| x > 0.02));
        if let Some(px) = probe_x {
            // Prefer the column containing px (with slight margin), else closest left edge
            columns
                .iter()
                .copied()
                .find(|&[c0, c1]| px >= c0 - 0.04 && px <= c1 + 0.03)
                .unwrap_or_else(|| {
                    columns
                        .iter()
                        .copied()
                        .min_by(|a, b| (a[0] - px).abs().total_cmp(&(b[0] - px).abs()))
                        .unwrap_or([0.04, 0.96])
                })
        } else {
            // Fallback: pick column with the glyph closest vertically to focus_y
            let mut best = columns[0];
            let mut best_d = f32::INFINITY;
            for &[c0, c1] in &columns {
                for r in &band_rects {
                    let cx = (r.x0 + r.x1) * 0.5;
                    if cx >= c0 && cx <= c1 {
                        let d = ((r.y0 + r.y1) * 0.5 - focus_y).abs();
                        if d < best_d {
                            best_d = d;
                            best = [c0, c1];
                        }
                    }
                }
            }
            best
        }
    };

    // 5) Frame tightly around the chosen column with balanced breathing padding
    let pad_x = 0.024f32;
    let col_x0 = (chosen_col[0] - pad_x).clamp(0.0, 0.90);
    let col_x1 = (chosen_col[1] + pad_x).clamp((col_x0 + 0.24).min(1.0), 1.0);
    let mut view_w = (col_x1 - col_x0).clamp(0.28, 0.96);
    let cx = ((col_x0 + col_x1) * 0.5).clamp(view_w * 0.5, 1.0 - view_w * 0.5);
    let mut x0 = (cx - view_w * 0.5).clamp(0.0, (1.0 - view_w).max(0.0));
    let mut x1 = (x0 + view_w).min(1.0);

    // Match the physical viewport aspect ratio cleanly so text never stretches or leaves awkward empty bands
    let mut view_h = ((view_w * pw) / (aspect * ph)).clamp(0.14, 0.72);
    // If view_h clamped at 0.72 on very tall viewports, expand view_w slightly to maintain aspect
    let target_w_from_h = (view_h * aspect * ph) / pw;
    if target_w_from_h > view_w + 0.01 && target_w_from_h <= 0.98 {
        view_w = target_w_from_h.min(0.98);
        x0 = (cx - view_w * 0.5).clamp(0.0, (1.0 - view_w).max(0.0));
        x1 = (x0 + view_w).min(1.0);
        view_h = ((view_w * pw) / (aspect * ph)).clamp(0.14, 0.96);
    }

    // Center the cited item vertically at the optical center (46% from top — slightly above exact
    // geometric midpoint so both the cited header/number AND its paragraph/figure below are centered!)
    let optical_anchor = (focus_y + 0.012).clamp(0.0, 0.98);
    let y0 = (optical_anchor - view_h * 0.46).clamp(0.0, (1.0 - view_h).max(0.0));
    let y1 = (y0 + view_h).min(1.0);

    (NormRect { x0, y0, x1, y1 }, [col_x0, col_x1], focus_y)
}

fn detect_text_columns(rects: &[NormRect]) -> Vec<[f32; 2]> {
    const BINS: usize = 200;
    if rects.is_empty() {
        return Vec::new();
    }
    let mut occ = [0u32; BINS];
    for r in rects {
        // Skip full-width decorative rules or extreme outlier spans
        if r.width() > 0.85 {
            continue;
        }
        let b0 = ((r.x0.clamp(0.0, 0.999) * BINS as f32).floor() as usize).min(BINS - 1);
        let b1 = ((r.x1.clamp(0.0, 1.0) * BINS as f32).ceil() as usize).min(BINS);
        for slot in &mut occ[b0..b1.max(b0 + 1).min(BINS)] {
            *slot = slot.saturating_add(1);
        }
    }
    let mut active = [false; BINS];
    for i in 0..BINS {
        active[i] = occ[i] > 0;
    }
    // Bridge normal intra-column word spaces (<= 4 bins = 2.0% of page width),
    // while preserving real multi-column gutters (>= 2.5% of page width)
    let mut i = 0;
    while i < BINS {
        if !active[i] {
            let start = i;
            while i < BINS && !active[i] {
                i += 1;
            }
            if start > 0 && i < BINS && (i - start) <= 4 {
                for slot in &mut active[start..i] {
                    *slot = true;
                }
            }
        } else {
            i += 1;
        }
    }

    let mut cols: Vec<[f32; 2]> = Vec::new();
    let mut idx = 0;
    while idx < BINS {
        if active[idx] {
            let s = idx;
            while idx < BINS && active[idx] {
                idx += 1;
            }
            let x0 = s as f32 / BINS as f32;
            let x1 = idx as f32 / BINS as f32;
            if x1 - x0 >= 0.14 {
                cols.push([x0, x1]);
            }
        } else {
            idx += 1;
        }
    }
    cols
}

fn find_citation_hint_anchor(
    page_text: &PageText,
    hint: &str,
    y_norm: f32,
) -> Option<(f32, f32)> {
    let digits_only: String = hint.chars().filter(|c| c.is_ascii_digit()).collect();
    let is_numeric_cite = !digits_only.is_empty()
        && hint
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '[' | ']' | '(' | ')' | '.' | ' '));

    let candidates: Vec<String> = if is_numeric_cite {
        vec![
            format!("[{digits_only}]"),
            format!("{digits_only}."),
            format!("({digits_only})"),
            format!("{digits_only} "),
        ]
    } else {
        vec![hint.to_lowercase()]
    };

    let mut best: Option<(f32, f32, f32)> = None; // (dist_y, x0, y_mid)
    for pat in &candidates {
        let pat_l = pat.to_lowercase();
        let mut cursor = 0usize;
        while let Some(rel) = page_text.lower_text[cursor..].find(&pat_l) {
            let b_start = cursor + rel;
            cursor = b_start + pat_l.len().max(1);
            // For numeric citations, require word/line boundary before the number (avoid matching "13" inside "2013")
            if is_numeric_cite && b_start > 0 {
                let prev = page_text.lower_text.as_bytes()[b_start - 1];
                if prev.is_ascii_alphanumeric() {
                    continue;
                }
            }
            let orig_b = page_text
                .lower_byte_to_orig
                .get(b_start)
                .copied()
                .unwrap_or(b_start as u32) as usize;
            let span_idx = page_text
                .char_to_glyph
                .partition_point(|&(_, b1, _)| (b1 as usize) <= orig_b);
            let gi_opt = page_text
                .char_to_glyph
                .get(span_idx..)
                .and_then(|sl| sl.iter().find_map(|&(_, _, g_opt)| g_opt.map(|i| i as usize)));
            if let Some(gi) = gi_opt
                && let Some(g) = page_text.glyphs.get(gi)
            {
                let gy = (g.rect.y0 + g.rect.y1) * 0.5;
                let dy = (gy - y_norm).abs();
                if dy <= 0.22 && best.is_none_or(|(bd, _, _)| dy < bd) {
                    best = Some((dy, g.rect.x0, gy));
                }
            }
        }
    }
    best.map(|(_, x, y)| (x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_pdf::build_demo_pdf;

    #[test]
    fn demo_pdf_renders_extracts_text_and_outlines() {
        let bytes = build_demo_pdf();
        let pdf = Pdf::new(bytes).expect("demo PDF must parse cleanly");
        assert_eq!(pdf.pages().len(), 3);

        let outlines = parse_outlines(&pdf);
        assert_eq!(outlines.len(), 3);
        assert_eq!(outlines[0].page, Some(0));
        assert_eq!(outlines[1].page, Some(1));
        assert_eq!(outlines[2].page, Some(2));

        let settings = InterpreterSettings::default();
        let p0_text = extract_page_text(&pdf.pages()[0], &settings);
        assert!(
            p0_text.full_text.contains("TocoReader"),
            "extracted text was: {}",
            p0_text.full_text
        );
        let hits = p0_text.search("hayro");
        assert!(!hits.is_empty(), "search should find hayro on page 1");

        let cache = RenderCache::new();
        let mut resources = Resources::default();
        let bmp = rasterize_job(
            1,
            0,
            &pdf.pages()[0],
            RenderKind::BasePage { scale_milli: 1000 },
            &cache,
            &settings,
            &RenderSettings::default(),
            &mut resources,
            Vec::new(),
            false,
            PaperTone::PureWhite,
            false,
        );
        assert!(bmp.width > 500 && bmp.height > 700);
        assert!(!bmp.image_rects_known);
        assert_eq!(bmp.applied_tone, PaperTone::PureWhite);
        assert_eq!(bmp.rgba_premul.len(), bmp.width * bmp.height * 4);

        // Verify NightInvert tone mapping executes directly inside rasterize_job on the worker thread
        let dark_bmp = rasterize_job(
            1,
            0,
            &pdf.pages()[0],
            RenderKind::BasePage { scale_milli: 1000 },
            &cache,
            &settings,
            &RenderSettings::default(),
            &mut resources,
            Vec::new(),
            true,
            PaperTone::NightInvert,
            true,
        );
        assert_eq!(dark_bmp.applied_tone, PaperTone::NightInvert);
        assert!(dark_bmp.raw_preview_rgba.is_some());
        // Dark paper edge should be near #171717 (23, 23, 23), not white (255, 255, 255)
        assert!(dark_bmp.edge_bg_colors[0].r() < 40);

        // Verify 1600% high-zoom viewport region rendering works crisply without giant allocations!
        let hi_bmp = rasterize_job(
            1,
            0,
            &pdf.pages()[0],
            RenderKind::ViewportRegion {
                scale_milli: 16000,
                crop_x: 100,
                crop_y: 100,
                crop_w: 512,
                crop_h: 512,
                norm_rect: NormRect {
                    x0: 0.01,
                    y0: 0.01,
                    x1: 0.1,
                    y1: 0.1,
                },
            },
            &cache,
            &settings,
            &RenderSettings::default(),
            &mut resources,
            Vec::new(),
            false,
            PaperTone::PureWhite,
            false,
        );
        assert_eq!(hi_bmp.width, 512);
        assert_eq!(hi_bmp.height, 512);
    }

    #[test]
    fn mmap_loader_and_async_worker_stay_lazy_until_search_requested() {
        let tmp = std::env::temp_dir().join(format!(
            "tocoreader_mmap_worker_test_{}.pdf",
            std::process::id()
        ));
        let demo = build_demo_pdf();
        std::fs::write(&tmp, &demo).unwrap();

        let (data, sz) = load_pdf_data_from_path(&tmp).expect("mmap load must succeed");
        assert_eq!(sz as usize, demo.len());
        let pdf = Pdf::new(data).expect("mmap PDF must parse cleanly");
        assert_eq!(pdf.pages().len(), 3);

        let ctx = egui::Context::default();
        let mut engine = PdfEngine::spawn(ctx);
        engine.send(EngineCommand::LoadFile {
            doc_id: 42,
            path: tmp.clone(),
            password: None,
        });

        let mut loaded = false;
        let mut rendered_p0 = false;
        let mut text_pages = HashSet::new();
        for _ in 0..40 {
            for ev in engine.poll_events() {
                match ev {
                    EngineEvent::Loaded(meta) => {
                        assert_eq!(meta.page_sizes.len(), 3);
                        loaded = true;
                        engine.send(EngineCommand::RenderPage {
                            doc_id: 42,
                            page: 0,
                            kind: RenderKind::BasePage { scale_milli: 1000 },
                            paper_tone: PaperTone::PureWhite,
                            keep_raw_preview: false,
                        });
                    }
                    EngineEvent::PageRendered(bmp) => {
                        if bmp.page == 0 {
                            assert!(!bmp.image_rects_known);
                            rendered_p0 = true;
                        }
                    }
                    EngineEvent::PageTextReady { page, .. } => {
                        text_pages.insert(page);
                    }
                    _ => {}
                }
            }
            if loaded && rendered_p0 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        // Opening a PDF must NOT eagerly extract full-book text before search/selection!
        thread::sleep(Duration::from_millis(80));
        for ev in engine.poll_events() {
            if let EngineEvent::PageTextReady { page, .. } = ev {
                text_pages.insert(page);
            }
        }
        assert!(loaded, "doc must emit Loaded");
        assert!(rendered_p0, "page 0 must render");
        assert!(
            text_pages.is_empty(),
            "worker must stay lazy and not extract full-book text before requested"
        );

        // Once search triggers ExtractAllText, all 3 pages index asynchronously
        engine.send(EngineCommand::ExtractAllText { doc_id: 42 });
        for _ in 0..80 {
            for ev in engine.poll_events() {
                if let EngineEvent::PageTextReady { page, .. } = ev {
                    text_pages.insert(page);
                }
            }
            if text_pages.len() == 3 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        engine.close_doc_sync(42);
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(
            text_pages.len(),
            3,
            "ExtractAllText must asynchronously index all 3 pages"
        );
    }

    #[test]
    fn outlines_resolve_named_destinations_from_names_tree() {
        // Minimal valid 2-page PDF with /Names -> /Dests and an outline using /A /GoTo /D (sec2)
        let mut pdf_bytes = Vec::new();
        let mut offsets = vec![0usize];
        pdf_bytes.extend_from_slice(b"%PDF-1.5\n");
        let objs: &[&[u8]] = &[
            b"<< /Type /Catalog /Pages 2 0 R /Names 5 0 R /Outlines 7 0 R >>",
            b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> >>",
            b"<< /Dests 6 0 R >>",
            b"<< /Names [(sec2) [4 0 R /XYZ 0 600 null]] >>",
            b"<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 >>",
            b"<< /Title (Chapter 2) /Parent 7 0 R /A << /S /GoTo /D (sec2) >> >>",
        ];
        for (i, body) in objs.iter().enumerate() {
            offsets.push(pdf_bytes.len());
            pdf_bytes.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            pdf_bytes.extend_from_slice(body);
            pdf_bytes.extend_from_slice(b"\nendobj\n");
        }
        let xref_off = pdf_bytes.len();
        pdf_bytes.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes(),
        );
        for &off in &offsets[1..] {
            pdf_bytes.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf_bytes.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_off}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );

        let pdf = Pdf::new(pdf_bytes).expect("named-dest PDF must parse");
        let outlines = parse_outlines(&pdf);
        assert_eq!(outlines.len(), 1);
        assert_eq!(outlines[0].title, "Chapter 2");
        assert_eq!(outlines[0].page, Some(1));
        assert!(outlines[0].y_norm.is_some_and(|y| (y - 0.25).abs() < 0.02));
    }

    #[test]
    fn smart_link_preview_frames_two_column_and_centers_citation() {
        // Synthesize a two-column reference page:
        // Left column: x in [0.06, 0.46]; Right column: x in [0.54, 0.94]
        let mut glyphs = Vec::new();
        for row in 0..20 {
            let y0 = 0.08 + row as f32 * 0.04;
            let y1 = y0 + 0.02;
            // Left column entries 1..20
            glyphs.push((
                format!("{}. Left ref author ", row + 1),
                NormRect {
                    x0: 0.07,
                    y0,
                    x1: 0.45,
                    y1,
                },
            ));
            // Right column entries 21..40
            glyphs.push((
                format!("{}. Right ref author ", row + 21),
                NormRect {
                    x0: 0.55,
                    y0,
                    x1: 0.93,
                    y1,
                },
            ));
        }
        let pt = PageText::from_raw_glyphs(glyphs, false);

        // Case A: Citation in RIGHT column (row 10 -> y ~ 0.49, entry "31.")
        let (vr, col, focus_y) = compute_smart_link_preview_frame(
            &pt,
            612.0,
            792.0,
            Some(0.55),
            0.49,
            Some("31"),
            1.65,
        );
        assert!(
            col[0] >= 0.50 && col[1] <= 0.98,
            "must lock onto right column, got col={col:?}"
        );
        assert!(
            vr.x0 >= 0.48 && vr.x1 <= 1.0,
            "viewport must frame right column tightly, got {vr:?}"
        );
        // Cited line must sit near optical vertical center (around 40%..55% of viewport height)
        let rel_y = (focus_y - vr.y0) / vr.height();
        assert!(
            (0.32..=0.58).contains(&rel_y),
            "cited entry must be vertically centered in preview, rel_y={rel_y}, vr={vr:?}"
        );

        // Case B: Wide-left-margin single-column reference page (like Nature/PNAS refs x in [0.30, 0.90])
        let mut single_glyphs = Vec::new();
        for row in 0..20 {
            let y0 = 0.10 + row as f32 * 0.038;
            single_glyphs.push((
                format!("{}. Hawker et al. FABDEM ", row + 1),
                NormRect {
                    x0: 0.30,
                    y0,
                    x1: 0.88,
                    y1: y0 + 0.018,
                },
            ));
        }
        let pt_single = PageText::from_raw_glyphs(single_glyphs, false);
        let (vr_s, col_s, _) = compute_smart_link_preview_frame(
            &pt_single,
            612.0,
            792.0,
            None,
            0.55,
            Some("13"),
            1.65,
        );
        assert!(
            col_s[0] >= 0.25 && vr_s.x0 >= 0.24,
            "must crop away empty left margin on single-column reference page, col={col_s:?}, vr={vr_s:?}"
        );
    }
}
