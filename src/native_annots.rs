//! Native PDF annotation parser & PDF text string decoder.
//!
//! Reads standard PDF annotations written by external readers (Adobe Acrobat, Edge, Chrome,
//! Foxit, Preview, PDF.js, and TocoReader's own exported PDFs) into TocoReader's editable `Annotation`
//! model so users can view, edit, comment, re-color, delete, and cleanly re-export them.

use crate::annotations::{AnnoColor, Annotation, AnnotationKind, NormRect};
use hayro::hayro_interpret::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, ObjectIdentifier, String as PdfString,
};
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::hayro_interpret::TransformExt;
use hayro::kurbo::Point;

/// Decode a PDF text string supporting UTF-16BE (`FE FF`), UTF-16LE (`FF FE`),
/// UTF-8 (`EF BB BF` or valid UTF-8), and ISO 32000-1 Annex D `PDFDocEncoding`.
pub fn decode_pdf_text_string(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    bytes.iter().map(|&b| pdf_doc_encoding_char(b)).collect()
}

fn pdf_doc_encoding_char(b: u8) -> char {
    match b {
        0x80 => '\u{2022}',
        0x81 => '\u{2020}',
        0x82 => '\u{2021}',
        0x83 => '\u{2026}',
        0x84 => '\u{2014}',
        0x85 => '\u{2013}',
        0x86 => '\u{0192}',
        0x87 => '\u{2044}',
        0x88 => '\u{2039}',
        0x89 => '\u{203A}',
        0x8A => '\u{2212}',
        0x8B => '\u{2030}',
        0x8C => '\u{201E}',
        0x8D => '\u{201C}',
        0x8E => '\u{201D}',
        0x8F => '\u{2018}',
        0x90 => '\u{2019}',
        0x91 => '\u{201A}',
        0x92 => '\u{2122}',
        0x93 => '\u{FB01}',
        0x94 => '\u{FB02}',
        0x95 => '\u{0141}',
        0x96 => '\u{0152}',
        0x97 => '\u{0160}',
        0x98 => '\u{0178}',
        0x99 => '\u{017D}',
        0x9A => '\u{0131}',
        0x9B => '\u{0142}',
        0x9C => '\u{0153}',
        0x9D => '\u{0161}',
        0x9E => '\u{017E}',
        0xA0 => '\u{20AC}',
        other => other as char,
    }
}

/// Extract all editable native markup/note/shape/ink/freetext annotations from a single PDF page.
pub fn parse_page_native_annotations(page: &Page<'_>, page_idx: usize) -> Vec<Annotation> {
    let Some(annots) = page.raw().get::<Array<'_>>(b"Annots") else {
        return Vec::new();
    };
    let (pw, ph) = page.render_dimensions();
    let pw = pw.max(1.0) as f64;
    let ph = ph.max(1.0) as f64;
    let tf = page.initial_transform(true).to_kurbo();
    let xref = page.xref();

    let pdf_pt_to_norm = |x: f64, y: f64| -> [f32; 2] {
        let p = tf * Point::new(x, y);
        [
            (p.x / pw).clamp(0.0, 1.0) as f32,
            (p.y / ph).clamp(0.0, 1.0) as f32,
        ]
    };

    let pdf_rect_to_norm = |nums: &[f64]| -> Option<NormRect> {
        if nums.len() < 4 || !nums[..4].iter().all(|v| v.is_finite()) {
            return None;
        }
        let corners = [
            pdf_pt_to_norm(nums[0], nums[1]),
            pdf_pt_to_norm(nums[2], nums[1]),
            pdf_pt_to_norm(nums[0], nums[3]),
            pdf_pt_to_norm(nums[2], nums[3]),
        ];
        let x0 = corners.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min);
        let y0 = corners.iter().map(|c| c[1]).fold(f32::INFINITY, f32::min);
        let x1 = corners.iter().map(|c| c[0]).fold(f32::NEG_INFINITY, f32::max);
        let y1 = corners.iter().map(|c| c[1]).fold(f32::NEG_INFINITY, f32::max);
        Some(NormRect { x0, y0, x1, y1 })
    };

    let mut out = Vec::new();
    let mut inline_seq: u32 = 1;

    for raw_item in annots.raw_iter().take(4096) {
        let (obj_id_pair, dict): ((u32, u16), Dict<'_>) = match raw_item {
            MaybeRef::Ref(r) => {
                let oid: ObjectIdentifier = r.into();
                let Some(d) = xref.get::<Dict<'_>>(oid) else {
                    continue;
                };
                ((r.obj_number, r.gen_number as u16), d)
            }
            MaybeRef::NotRef(obj) => {
                let Some(d) = obj.into_dict() else {
                    continue;
                };
                // Synthetic stable negative-space key for inline annotation dicts on this page.
                let synth = (0x8000_0000u32 | ((page_idx as u32) << 12) | inline_seq, 0u16);
                inline_seq = inline_seq.saturating_add(1);
                (synth, d)
            }
        };

        let Some(subtype) = dict.get::<Name<'_>>(b"Subtype") else {
            continue;
        };
        let subtype_bytes = subtype.as_ref();

        // Skip non-markup interactive/structural annotations (Link, Popup, Widget, etc.)
        if !matches!(
            subtype_bytes,
            b"Highlight" | b"Underline" | b"StrikeOut" | b"Square" | b"Ink" | b"Text" | b"FreeText"
        ) {
            continue;
        }

        // Skip hidden annotations (bit 2 = Hidden = 2)
        if let Some(flags) = dict.get::<i64>(b"F")
            && (flags & 2) != 0
        {
            continue;
        }

        let color = parse_annot_color(&dict);
        let contents = dict
            .get::<PdfString<'_>>(b"Contents")
            .map(|s| decode_pdf_text_string(s.as_bytes()))
            .unwrap_or_default();
        let rect_nums: Vec<f64> = dict
            .get::<Array<'_>>(b"Rect")
            .map(|a| a.iter::<f64>().collect())
            .unwrap_or_default();
        let rect_norm = pdf_rect_to_norm(&rect_nums);

        let stroke_w = parse_border_width(&dict).unwrap_or(2.0).clamp(0.8, 6.0);

        match subtype_bytes {
            b"Highlight" | b"Underline" | b"StrikeOut" => {
                let mut rects = parse_quad_points(&dict, &pdf_pt_to_norm);
                if rects.is_empty()
                    && let Some(r) = rect_norm
                    && r.width() > 0.001
                    && r.height() > 0.001
                {
                    rects.push(r);
                }
                if rects.is_empty() {
                    continue;
                }
                let bs_w = dict
                    .get::<Dict<'_>>(b"BS")
                    .and_then(|bs| bs.get::<f32>(b"W"))
                    .unwrap_or(2.0)
                    .clamp(0.8, 6.0);
                let kind = match subtype_bytes {
                    b"Highlight" => AnnotationKind::Highlight {
                        rects,
                        text: String::new(),
                    },
                    b"Underline" => AnnotationKind::Underline {
                        rects,
                        text: String::new(),
                        width: bs_w,
                    },
                    _ => AnnotationKind::Strikeout {
                        rects,
                        text: String::new(),
                        width: bs_w,
                    },
                };
                out.push(Annotation {
                    id: 0,
                    record_uid: String::new(),
                    page: page_idx,
                    color,
                    kind,
                    comment: contents,
                    tags: Vec::new(),
                    images: Vec::new(),
                    native_obj: Some(obj_id_pair),
                    flow_span: None,
                    source_range: None,
                });
            }
            b"Square" => {
                let Some(rect) = rect_norm else {
                    continue;
                };
                if rect.width() <= 0.002 || rect.height() <= 0.002 {
                    continue;
                }
                out.push(Annotation {
                    id: 0,
                    record_uid: String::new(),
                    page: page_idx,
                    color,
                    kind: AnnotationKind::RectBox {
                        rect,
                        width: stroke_w,
                    },
                    comment: contents,
                    tags: Vec::new(),
                    images: Vec::new(),
                    native_obj: Some(obj_id_pair),
                    flow_span: None,
                    source_range: None,
                });
            }
            b"Ink" => {
                let Some(ink_list) = dict.get::<Array<'_>>(b"InkList") else {
                    continue;
                };
                let mut merged_points: Vec<[f32; 2]> = Vec::new();
                for stroke_arr in ink_list.iter::<Array<'_>>() {
                    let coords: Vec<f64> = stroke_arr.iter::<f64>().collect();
                    for pair in coords.chunks_exact(2) {
                        merged_points.push(pdf_pt_to_norm(pair[0], pair[1]));
                    }
                }
                if merged_points.len() < 2 {
                    continue;
                }
                out.push(Annotation {
                    id: 0,
                    record_uid: String::new(),
                    page: page_idx,
                    color,
                    kind: AnnotationKind::Freehand {
                        points: merged_points,
                        width: stroke_w,
                    },
                    comment: contents,
                    tags: Vec::new(),
                    images: Vec::new(),
                    native_obj: Some(obj_id_pair),
                    flow_span: None,
                    source_range: None,
                });
            }
            b"Text" => {
                let Some(rect) = rect_norm else {
                    continue;
                };
                let pos = [(rect.x0 + rect.x1) * 0.5, (rect.y0 + rect.y1) * 0.5];
                out.push(Annotation {
                    id: 0,
                    record_uid: String::new(),
                    page: page_idx,
                    color,
                    kind: AnnotationKind::Note {
                        pos,
                        content: contents,
                    },
                    comment: String::new(),
                    tags: Vec::new(),
                    images: Vec::new(),
                    native_obj: Some(obj_id_pair),
                    flow_span: None,
                    source_range: None,
                });
            }
            b"FreeText" => {
                let Some(rect) = rect_norm else {
                    continue;
                };
                let (da_size, da_color) = dict
                    .get::<PdfString<'_>>(b"DA")
                    .map(|s| parse_default_appearance(&decode_pdf_text_string(s.as_bytes())))
                    .unwrap_or((None, None));
                let font_size = da_size.unwrap_or(13.0).clamp(8.0, 48.0);
                let final_color = da_color.unwrap_or(color);
                out.push(Annotation {
                    id: 0,
                    record_uid: String::new(),
                    page: page_idx,
                    color: final_color,
                    kind: AnnotationKind::FreeText {
                        pos: [rect.x0, rect.y0],
                        content: contents,
                        font_size,
                    },
                    comment: String::new(),
                    tags: Vec::new(),
                    images: Vec::new(),
                    native_obj: Some(obj_id_pair),
                    flow_span: None,
                    source_range: None,
                });
            }
            _ => {}
        }
    }

    out
}

fn parse_quad_points(
    dict: &Dict<'_>,
    pdf_pt_to_norm: &impl Fn(f64, f64) -> [f32; 2],
) -> Vec<NormRect> {
    let Some(qp) = dict.get::<Array<'_>>(b"QuadPoints") else {
        return Vec::new();
    };
    let nums: Vec<f64> = qp.iter::<f64>().collect();
    let mut rects = Vec::new();
    for quad in nums.chunks_exact(8) {
        let pts = [
            pdf_pt_to_norm(quad[0], quad[1]),
            pdf_pt_to_norm(quad[2], quad[3]),
            pdf_pt_to_norm(quad[4], quad[5]),
            pdf_pt_to_norm(quad[6], quad[7]),
        ];
        let x0 = pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let y0 = pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let x1 = pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        let y1 = pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        let nr = NormRect { x0, y0, x1, y1 };
        if nr.width() > 0.001 && nr.height() > 0.001 {
            rects.push(nr);
        }
    }
    rects
}

fn parse_border_width(dict: &Dict<'_>) -> Option<f32> {
    if let Some(bs) = dict.get::<Dict<'_>>(b"BS")
        && let Some(w) = bs.get::<f64>(b"W")
    {
        return Some(w as f32);
    }
    if let Some(border) = dict.get::<Array<'_>>(b"Border") {
        let vals: Vec<f64> = border.iter::<f64>().collect();
        if vals.len() >= 3 {
            return Some(vals[2] as f32);
        }
    }
    None
}

fn parse_annot_color(dict: &Dict<'_>) -> AnnoColor {
    let Some(c_arr) = dict.get::<Array<'_>>(b"C") else {
        return AnnoColor::Amber;
    };
    let nums: Vec<f64> = c_arr.iter::<f64>().collect();
    match nums.len() {
        1 => {
            let g = nums[0].clamp(0.0, 1.0) as f32;
            AnnoColor::from_rgb_f32(g, g, g)
        }
        3 => AnnoColor::from_rgb_f32(
            nums[0].clamp(0.0, 1.0) as f32,
            nums[1].clamp(0.0, 1.0) as f32,
            nums[2].clamp(0.0, 1.0) as f32,
        ),
        4 => {
            // CMYK -> RGB approximation
            let (c, m, y, k) = (
                nums[0].clamp(0.0, 1.0) as f32,
                nums[1].clamp(0.0, 1.0) as f32,
                nums[2].clamp(0.0, 1.0) as f32,
                nums[3].clamp(0.0, 1.0) as f32,
            );
            let r = (1.0 - c) * (1.0 - k);
            let g = (1.0 - m) * (1.0 - k);
            let b = (1.0 - y) * (1.0 - k);
            AnnoColor::from_rgb_f32(r, g, b)
        }
        _ => AnnoColor::Amber,
    }
}

fn parse_default_appearance(da: &str) -> (Option<f32>, Option<AnnoColor>) {
    let toks: Vec<&str> = da.split_whitespace().collect();
    let mut font_size = None;
    let mut color = None;
    for (i, &tok) in toks.iter().enumerate() {
        if tok == "Tf" && i >= 1 {
            if let Ok(sz) = toks[i - 1].parse::<f32>()
                && sz > 1.0
            {
                font_size = Some(sz);
            }
        } else if tok == "rg" && i >= 3 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                toks[i - 3].parse::<f32>(),
                toks[i - 2].parse::<f32>(),
                toks[i - 1].parse::<f32>(),
            ) {
                color = Some(AnnoColor::from_rgb_f32(r, g, b));
            }
        }
    }
    (font_size, color)
}
