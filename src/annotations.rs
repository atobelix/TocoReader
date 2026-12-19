use crate::i18n::{strings, ResolvedLang};
use eframe::egui::{Color32, Pos2, Rect};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Normalized rectangle in `[0.0, 1.0]` unrotated page space (top-left origin).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct NormRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl NormRect {
    pub fn from_two_points(a: [f32; 2], b: [f32; 2]) -> Self {
        Self {
            x0: a[0].min(b[0]).clamp(0.0, 1.0),
            y0: a[1].min(b[1]).clamp(0.0, 1.0),
            x1: a[0].max(b[0]).clamp(0.0, 1.0),
            y1: a[1].max(b[1]).clamp(0.0, 1.0),
        }
    }

    pub fn width(self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }

    pub fn contains_expanded(self, pt: [f32; 2], tol: f32) -> bool {
        pt[0] >= self.x0 - tol
            && pt[0] <= self.x1 + tol
            && pt[1] >= self.y0 - tol
            && pt[1] <= self.y1 + tol
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    pub fn to_screen_rect(self, page_rect: Rect, rotation_quarters: u8) -> Rect {
        let p0 = norm_to_screen([self.x0, self.y0], page_rect, rotation_quarters);
        let p1 = norm_to_screen([self.x1, self.y1], page_rect, rotation_quarters);
        Rect::from_two_pos(p0, p1)
    }
}

/// Map normalized `[0..1]` unrotated page point into current screen `page_rect` under `rotation_quarters` (0..3 CW).
pub fn norm_to_screen(pt: [f32; 2], page_rect: Rect, rotation_quarters: u8) -> Pos2 {
    let (rx, ry) = match rotation_quarters % 4 {
        0 => (pt[0], pt[1]),
        1 => (1.0 - pt[1], pt[0]),
        2 => (1.0 - pt[0], 1.0 - pt[1]),
        _ => (pt[1], 1.0 - pt[0]),
    };
    Pos2::new(
        page_rect.left() + rx * page_rect.width(),
        page_rect.top() + ry * page_rect.height(),
    )
}

/// Inverse mapping from screen position inside `page_rect` back into unrotated `[0..1]` page space.
pub fn screen_to_norm(pos: Pos2, page_rect: Rect, rotation_quarters: u8) -> [f32; 2] {
    let rx = ((pos.x - page_rect.left()) / page_rect.width().max(1.0)).clamp(0.0, 1.0);
    let ry = ((pos.y - page_rect.top()) / page_rect.height().max(1.0)).clamp(0.0, 1.0);
    match rotation_quarters % 4 {
        0 => [rx, ry],
        1 => [ry, 1.0 - rx],
        2 => [1.0 - rx, 1.0 - ry],
        _ => [1.0 - ry, rx],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnnoColor {
    Amber,
    Sage,
    Sky,
    Rose,
    Lavender,
}

impl AnnoColor {
    pub const ALL: [Self; 5] = [
        Self::Amber,
        Self::Sage,
        Self::Sky,
        Self::Rose,
        Self::Lavender,
    ];

    pub fn name(self) -> &'static str {
        self.name_for(ResolvedLang::ZhCn)
    }

    pub fn name_for(self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self {
            Self::Amber => t.color_amber,
            Self::Sage => t.color_sage,
            Self::Sky => t.color_sky,
            Self::Rose => t.color_rose,
            Self::Lavender => t.color_lavender,
        }
    }

    pub fn swatch(self) -> Color32 {
        match self {
            Self::Amber => Color32::from_rgb(245, 198, 56),
            Self::Sage => Color32::from_rgb(76, 192, 134),
            Self::Sky => Color32::from_rgb(66, 158, 238),
            Self::Rose => Color32::from_rgb(236, 98, 124),
            Self::Lavender => Color32::from_rgb(154, 120, 232),
        }
    }

    /// Map an arbitrary PDF `/C [r g b]` color (0.0..=1.0) to the nearest TocoReader palette color.
    pub fn from_rgb_f32(r: f32, g: f32, b: f32) -> Self {
        let tr = (r.clamp(0.0, 1.0) * 255.0) as i32;
        let tg = (g.clamp(0.0, 1.0) * 255.0) as i32;
        let tb = (b.clamp(0.0, 1.0) * 255.0) as i32;
        Self::ALL
            .into_iter()
            .min_by_key(|&c| {
                let s = c.swatch();
                let dr = tr - s.r() as i32;
                let dg = tg - s.g() as i32;
                let db = tb - s.b() as i32;
                // Perceptual redmean-weighted squared distance
                2 * dr * dr + 4 * dg * dg + 3 * db * db
            })
            .unwrap_or(Self::Amber)
    }

    pub fn highlight_fill(self) -> Color32 {
        match self {
            Self::Amber => Color32::from_rgba_unmultiplied(255, 214, 64, 86),
            Self::Sage => Color32::from_rgba_unmultiplied(84, 212, 146, 74),
            Self::Sky => Color32::from_rgba_unmultiplied(82, 174, 250, 72),
            Self::Rose => Color32::from_rgba_unmultiplied(248, 114, 142, 72),
            Self::Lavender => Color32::from_rgba_unmultiplied(168, 136, 246, 72),
        }
    }

    /// Multiply RGB tint for under-text highlight compositing on light paper (keeps black text 100% pure black).
    pub fn highlight_multiply_rgb(self) -> [u8; 3] {
        match self {
            Self::Amber => [255, 232, 128],
            Self::Sage => [170, 238, 198],
            Self::Sky => [172, 218, 255],
            Self::Rose => [255, 186, 200],
            Self::Lavender => [214, 196, 255],
        }
    }

    /// Under-text highlight paper color for NightInvert dark paper (keeps bright text 100% crisp white).
    pub fn highlight_dark_paper_rgb(self) -> [u8; 3] {
        match self {
            Self::Amber => [124, 96, 30],
            Self::Sage => [32, 96, 66],
            Self::Sky => [32, 78, 132],
            Self::Rose => [124, 46, 66],
            Self::Lavender => [80, 58, 128],
        }
    }

    pub fn stroke(self) -> Color32 {
        match self {
            Self::Amber => Color32::from_rgb(214, 148, 12),
            Self::Sage => Color32::from_rgb(32, 164, 96),
            Self::Sky => Color32::from_rgb(28, 130, 218),
            Self::Rose => Color32::from_rgb(220, 58, 92),
            Self::Lavender => Color32::from_rgb(130, 92, 214),
        }
    }

    pub fn note_bg(self) -> Color32 {
        match self {
            Self::Amber => Color32::from_rgb(255, 250, 228),
            Self::Sage => Color32::from_rgb(237, 248, 240),
            Self::Sky => Color32::from_rgb(238, 246, 255),
            Self::Rose => Color32::from_rgb(254, 241, 244),
            Self::Lavender => Color32::from_rgb(245, 241, 255),
        }
    }

    /// Refined "Black Cardstock Journal" palette for dark paper (zero negative-film glare).
    pub fn note_bg_for(self, is_dark: bool) -> Color32 {
        if !is_dark {
            return self.note_bg();
        }
        match self {
            Self::Amber => Color32::from_rgb(46, 42, 31),
            Self::Sage => Color32::from_rgb(31, 44, 37),
            Self::Sky => Color32::from_rgb(30, 40, 51),
            Self::Rose => Color32::from_rgb(49, 34, 39),
            Self::Lavender => Color32::from_rgb(40, 35, 51),
        }
    }

    /// Soft tinted stationery ink for grids, stitched borders, badges, and stamps.
    pub fn note_ink_accent(self, is_dark: bool) -> Color32 {
        if !is_dark {
            return self.stroke();
        }
        match self {
            Self::Amber => Color32::from_rgb(218, 184, 108),
            Self::Sage => Color32::from_rgb(122, 196, 152),
            Self::Sky => Color32::from_rgb(120, 178, 228),
            Self::Rose => Color32::from_rgb(224, 134, 154),
            Self::Lavender => Color32::from_rgb(176, 152, 232),
        }
    }
}

fn default_stroke_w() -> f32 {
    2.0
}

fn default_markup_stroke_w() -> f32 {
    2.0
}

fn default_font_size() -> f32 {
    13.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserBookmark {
    pub id: u64,
    pub page: usize,
    #[serde(default)]
    pub y_norm: f32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnnotationKind {
    Highlight {
        rects: Vec<NormRect>,
        text: String,
    },
    Underline {
        rects: Vec<NormRect>,
        text: String,
        #[serde(default = "default_markup_stroke_w")]
        width: f32,
    },
    Strikeout {
        rects: Vec<NormRect>,
        text: String,
        #[serde(default = "default_markup_stroke_w")]
        width: f32,
    },
    RectBox {
        rect: NormRect,
        #[serde(default = "default_stroke_w")]
        width: f32,
    },
    Freehand {
        points: Vec<[f32; 2]>,
        #[serde(default = "default_stroke_w")]
        width: f32,
    },
    Note {
        pos: [f32; 2],
        content: String,
    },
    FreeText {
        pos: [f32; 2],
        content: String,
        #[serde(default = "default_font_size")]
        font_size: f32,
    },
    Signature {
        rect: NormRect,
        #[serde(default)]
        strokes: Vec<Vec<[f32; 2]>>,
        #[serde(default = "default_sig_ink_rgb")]
        ink_rgb: [u8; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_asset: Option<String>,
    },
}

fn default_sig_ink_rgb() -> [u8; 3] {
    [20, 20, 20]
}

/// Exact character span inside a `FlowDocument` for 100% accurate Reading Mode anchoring
/// (eliminates false cross-paragraph bleeding on EPUB/Markdown/TXT/PDF Reading Mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowSpan {
    pub start_block: usize,
    pub start_char: usize,
    pub end_block: usize,
    pub end_char: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: u64,
    pub page: usize,
    pub color: AnnoColor,
    pub kind: AnnotationKind,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Attached local PNG filenames (e.g. pasted figures/formulas stored in `<pdf>.tocoreader_assets/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    /// Original PDF indirect object `(obj_num, gen_num)` when imported from native PDF `/Annots`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_obj: Option<(u32, u16)>,
    /// Exact character-range span when created inside Reading Mode (`FlowDocument`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_span: Option<FlowSpan>,
}

impl Annotation {
    #[allow(dead_code)]
    pub fn category_tag(&self) -> &'static str {
        self.category_tag_for(ResolvedLang::ZhCn)
    }

    pub fn category_tag_for(&self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self.kind {
            AnnotationKind::Highlight { .. } => t.tool_highlight,
            AnnotationKind::Underline { .. } => t.tool_underline,
            AnnotationKind::Strikeout { .. } => t.tool_strikeout,
            AnnotationKind::RectBox { .. } => t.tool_rect,
            AnnotationKind::Freehand { .. } => t.tool_pen,
            AnnotationKind::Note { .. } => t.tool_note,
            AnnotationKind::FreeText { .. } => t.tool_freetext,
            AnnotationKind::Signature { .. } => t.tool_signature,
        }
    }

    pub fn summary(&self) -> String {
        self.summary_for(ResolvedLang::ZhCn)
    }

    pub fn summary_for(&self, lang: ResolvedLang) -> String {
        let is_en = lang == ResolvedLang::EnUs;
        let primary = match &self.kind {
            AnnotationKind::Highlight { text, .. } => {
                if text.trim().is_empty() {
                    if is_en { "Highlighted area" } else { "高亮区域" }.to_owned()
                } else {
                    clean_single_line(text)
                }
            }
            AnnotationKind::Underline { text, .. } => {
                if text.trim().is_empty() {
                    if is_en { "Underlined text" } else { "下划线标注" }.to_owned()
                } else {
                    clean_single_line(text)
                }
            }
            AnnotationKind::Strikeout { text, .. } => {
                if text.trim().is_empty() {
                    if is_en { "Strikethrough" } else { "删除线标注" }.to_owned()
                } else {
                    clean_single_line(text)
                }
            }
            AnnotationKind::RectBox { .. } => {
                if is_en { "Rectangle box" } else { "矩形框选" }.to_owned()
            }
            AnnotationKind::Freehand { .. } => {
                if is_en { "Freehand stroke" } else { "手绘线条" }.to_owned()
            }
            AnnotationKind::Note { content, .. } => {
                if content.trim().is_empty() {
                    if is_en { "Empty note" } else { "空白便签" }.to_owned()
                } else {
                    clean_single_line(content)
                }
            }
            AnnotationKind::FreeText { content, .. } => {
                if content.trim().is_empty() {
                    if is_en { "Empty text" } else { "空白文字" }.to_owned()
                } else {
                    clean_single_line(content)
                }
            }
            AnnotationKind::Signature { .. } => {
                if is_en { "Signature" } else { "电子签名" }.to_owned()
            }
        };
        if !self.comment.trim().is_empty()
            && !matches!(
                self.kind,
                AnnotationKind::Note { .. } | AnnotationKind::FreeText { .. }
            )
        {
            format!("{} · {}", clean_single_line(&self.comment), primary)
        } else {
            primary
        }
    }

    pub fn has_comment(&self) -> bool {
        !self.comment.trim().is_empty()
    }

    pub fn has_margin_content(&self) -> bool {
        self.has_comment() || !self.tags.is_empty() || !self.images.is_empty()
    }

    pub fn anchor_norm(&self) -> [f32; 2] {
        match &self.kind {
            AnnotationKind::Highlight { rects, .. }
            | AnnotationKind::Underline { rects, .. }
            | AnnotationKind::Strikeout { rects, .. } => rects
                .first()
                .map(|r| [(r.x0 + r.x1) * 0.5, r.y0])
                .unwrap_or([0.5, 0.5]),
            AnnotationKind::RectBox { rect, .. } => [(rect.x0 + rect.x1) * 0.5, rect.y0],
            AnnotationKind::Freehand { points, .. } => {
                if points.is_empty() {
                    [0.5, 0.5]
                } else {
                    let mut min_y = f32::INFINITY;
                    let mut sum_x = 0.0;
                    for p in points {
                        sum_x += p[0];
                        min_y = min_y.min(p[1]);
                    }
                    [sum_x / points.len() as f32, min_y]
                }
            }
            AnnotationKind::Note { pos, .. } | AnnotationKind::FreeText { pos, .. } => *pos,
            AnnotationKind::Signature { rect, .. } => [(rect.x0 + rect.x1) * 0.5, rect.y0],
        }
    }

    pub fn comment_badge_norm(&self) -> Option<[f32; 2]> {
        if !self.has_margin_content()
            || matches!(
                self.kind,
                AnnotationKind::Note { .. } | AnnotationKind::FreeText { .. }
            )
        {
            return None;
        }
        match &self.kind {
            AnnotationKind::Highlight { rects, .. }
            | AnnotationKind::Underline { rects, .. }
            | AnnotationKind::Strikeout { rects, .. } => rects.first().map(|r| [r.x1, r.y0]),
            AnnotationKind::RectBox { rect, .. } => Some([rect.x1, rect.y0]),
            AnnotationKind::Freehand { points, .. } => points.first().copied(),
            AnnotationKind::Note { .. }
            | AnnotationKind::FreeText { .. }
            | AnnotationKind::Signature { .. } => None,
        }
    }

    pub fn hit_test(&self, pt: [f32; 2], tol: f32) -> bool {
        match &self.kind {
            AnnotationKind::Highlight { rects, .. }
            | AnnotationKind::Underline { rects, .. }
            | AnnotationKind::Strikeout { rects, .. } => {
                rects.iter().any(|r| r.contains_expanded(pt, tol))
            }
            AnnotationKind::RectBox { rect, .. } => {
                let on_h = (pt[0] >= rect.x0 - tol && pt[0] <= rect.x1 + tol)
                    && ((pt[1] - rect.y0).abs() <= tol || (pt[1] - rect.y1).abs() <= tol);
                let on_v = (pt[1] >= rect.y0 - tol && pt[1] <= rect.y1 + tol)
                    && ((pt[0] - rect.x0).abs() <= tol || (pt[0] - rect.x1).abs() <= tol);
                on_h || on_v
            }
            AnnotationKind::Freehand { points, .. } => points
                .windows(2)
                .any(|w| point_to_segment_dist(pt, w[0], w[1]) <= tol.max(0.012)),
            AnnotationKind::Note { pos, .. } => {
                (pt[0] - pos[0]).abs() <= 0.025 && (pt[1] - pos[1]).abs() <= 0.025
            }
            AnnotationKind::FreeText {
                pos,
                content,
                font_size,
            } => {
                let scale = (*font_size / 13.0).clamp(0.65, 2.8);
                let max_line_chars = content
                    .lines()
                    .map(|l| {
                        l.chars()
                            .map(|c| if c.is_ascii() { 0.62 } else { 1.15 })
                            .sum::<f32>()
                    })
                    .fold(4.0f32, f32::max);
                let est_w = (max_line_chars * 0.014 * scale).clamp(0.06, 0.72);
                let lines = content.lines().count().max(1) as f32;
                let est_h = (lines * 0.024 * scale).clamp(0.026, 0.45);
                pt[0] >= pos[0] - 0.012
                    && pt[0] <= pos[0] + est_w + 0.022
                    && pt[1] >= pos[1] - 0.012
                    && pt[1] <= pos[1] + est_h + 0.016
            }
            AnnotationKind::Signature { rect, .. } => rect.contains_expanded(pt, tol.max(0.008)),
        }
    }

    pub fn is_movable(&self) -> bool {
        matches!(
            self.kind,
            AnnotationKind::Signature { .. }
                | AnnotationKind::FreeText { .. }
                | AnnotationKind::Note { .. }
                | AnnotationKind::RectBox { .. }
                | AnnotationKind::Freehand { .. }
        )
    }

    /// Bottom-right resize handle position in normalized page space for resizable annotations.
    pub fn resize_handle_norm(&self) -> Option<[f32; 2]> {
        match &self.kind {
            AnnotationKind::Signature { rect, .. } | AnnotationKind::RectBox { rect, .. } => {
                Some([rect.x1, rect.y1])
            }
            _ => None,
        }
    }
}

/// Clean PDF-extracted text for effortless pasting:
/// joins hyphenated line-wraps (`geo-\nrectified` -> `georectified`) and mid-paragraph soft line
/// breaks (inserting spaces between Latin words and joining CJK seamlessly), while preserving true paragraphs.
pub fn smart_clean_copied_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    if lines.len() <= 1 {
        return normalized;
    }

    let is_cjk = |c: char| -> bool {
        matches!(
            c as u32,
            0x4E00..=0x9FFF
                | 0x3400..=0x4DBF
                | 0x3000..=0x303F
                | 0xFF00..=0xFFEF
                | 0x3040..=0x30FF
                | 0xAC00..=0xD7AF
        )
    };

    let mut out = String::with_capacity(normalized.len());
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !out.is_empty() && !out.ends_with("\n\n") {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push('\n');
            }
            continue;
        }
        if out.is_empty() || out.ends_with('\n') {
            out.push_str(trimmed);
            continue;
        }

        let prev_char = out.chars().last().unwrap_or(' ');
        let next_char = trimmed.chars().next().unwrap_or(' ');

        // De-hyphenate wrapped English/Latin words like `geo-\nrectified`
        if (prev_char == '-' || prev_char == '\u{00AD}')
            && next_char.is_ascii_lowercase()
            && out
                .chars()
                .rev()
                .nth(1)
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            out.pop();
            out.push_str(trimmed);
            continue;
        }

        // Preserve explicit bullet/numbered list breaks
        let looks_like_list = trimmed.starts_with("- ")
            || trimmed.starts_with("• ")
            || trimmed.starts_with("* ")
            || (trimmed.chars().next().is_some_and(|c| c.is_ascii_digit())
                && trimmed.chars().nth(1).is_some_and(|c| c == '.' || c == ')'));
        if looks_like_list && i > 0 {
            out.push('\n');
            out.push_str(trimmed);
            continue;
        }

        // Join CJK seamlessly without extra spaces; join Latin words with a single space
        if is_cjk(prev_char) && is_cjk(next_char) {
            out.push_str(trimmed);
        } else if prev_char.is_whitespace() {
            out.push_str(trimmed);
        } else {
            out.push(' ');
            out.push_str(trimmed);
        }
    }
    out
}

fn clean_single_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn point_to_segment_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-8 {
        return ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt();
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len_sq).clamp(0.0, 1.0);
    let px = a[0] + t * dx;
    let py = a[1] + t * dy;
    ((p[0] - px).powi(2) + (p[1] - py).powi(2)).sqrt()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PersistedFile {
    version: u32,
    next_id: u64,
    items: Vec<Annotation>,
    #[serde(default)]
    bookmarks: Vec<UserBookmark>,
    #[serde(default)]
    dismissed_native_objs: Vec<(u32, u16)>,
    #[serde(default)]
    content_fingerprint: Option<String>,
}

/// Fast, deterministic PDF content fingerprint (file size + head 64KB + tail 64KB -> 32-char SHA-256 prefix)
/// so sidecar notes automatically follow moved or renamed PDFs without touching the original file.
pub fn compute_pdf_fingerprint(pdf_path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(pdf_path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    const CHUNK: usize = 65_536;
    let mut buf = Vec::with_capacity(8 + (len as usize).min(CHUNK * 2));
    buf.extend_from_slice(&len.to_le_bytes());

    let head_len = (len as usize).min(CHUNK);
    let mut head = vec![0u8; head_len];
    file.read_exact(&mut head).ok()?;
    buf.extend_from_slice(&head);

    if len as usize > CHUNK {
        let tail_len = (len as usize - CHUNK).min(CHUNK);
        file.seek(SeekFrom::End(-(tail_len as i64))).ok()?;
        let mut tail = vec![0u8; tail_len];
        file.read_exact(&mut tail).ok()?;
        buf.extend_from_slice(&tail);
    }

    let digest = crate::pdf_crypto::sha256(&buf);
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Some(hex)
}

fn note_assets_mirror_dir() -> Option<PathBuf> {
    Some(crate::paths::note_assets_dir())
}

pub fn note_assets_sidecar_dir(pdf_path: &Path) -> PathBuf {
    crate::paths::note_assets_sidecar_for(pdf_path)
}

/// Save a pasted RGBA image as a compressed PNG in both the sibling `<pdf>.tocoreader_assets/`
/// directory and the central `TocoReader/note_assets/` mirror so moved PDFs never lose pasted figures.
pub fn save_note_image_asset(
    pdf_path: Option<&Path>,
    width: usize,
    height: usize,
    rgba: &[u8],
) -> Result<String, String> {
    let digest = crate::pdf_crypto::sha256(rgba);
    let mut name = String::from("img_");
    for b in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut name, "{b:02x}");
    }
    name.push_str(".png");

    let mut wrote_any = false;
    if let Some(p) = pdf_path {
        let dst = note_assets_sidecar_dir(p).join(&name);
        crate::sys_integration::save_rgba_as_png(&dst, width, height, rgba)?;
        wrote_any = true;
    }
    if let Some(mirror_dir) = note_assets_mirror_dir() {
        let dst = mirror_dir.join(&name);
        if crate::sys_integration::save_rgba_as_png(&dst, width, height, rgba).is_ok() {
            wrote_any = true;
        }
    }
    if wrote_any {
        Ok(name)
    } else {
        Err("Failed to write note image cache".into())
    }
}

/// Resolve an attached note image file path (checks sibling `.tocoreader_assets/` first, then AppData mirror).
pub fn resolve_note_image_path(pdf_path: Option<&Path>, filename: &str) -> Option<PathBuf> {
    if let Some(p) = pdf_path {
        let local = note_assets_sidecar_dir(p).join(filename);
        if local.exists() {
            return Some(local);
        }
    }
    let mirror = note_assets_mirror_dir()?.join(filename);
    mirror.exists().then_some(mirror)
}

/// Toggle a markdown task checkbox (`- [ ] ` <-> `- [x] `) on line `line_idx` of `text`.
pub fn toggle_checkbox_on_line(text: &str, line_idx: usize) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = lines.get_mut(line_idx)?;
    let trimmed_start = line.trim_start();
    let indent_len = line.len() - trimmed_start.len();
    let indent = &line[..indent_len];
    if let Some(rest) = trimmed_start.strip_prefix("- [ ] ") {
        *line = format!("{indent}- [x] {rest}");
    } else if let Some(rest) = trimmed_start
        .strip_prefix("- [x] ")
        .or_else(|| trimmed_start.strip_prefix("- [X] "))
    {
        *line = format!("{indent}- [ ] {rest}");
    } else {
        return None;
    }
    Some(lines.join("\n"))
}

fn note_index_dir() -> Option<PathBuf> {
    Some(crate::paths::note_index_dir())
}

fn write_text_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = path.with_file_name(format!(
        ".{}.tmp_{}_{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sidecar"),
        std::process::id(),
        stamp
    ));
    let mut file = std::fs::File::create(&tmp)?;
    let write_res = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        // Windows rename onto an existing read-only/locked file can fail; attempt replace fallback cleanly
        if std::fs::copy(&tmp, path).is_ok() {
            let _ = std::fs::remove_file(&tmp);
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[derive(Default)]
pub struct AnnotationStore {
    pub items: Vec<Annotation>,
    pub bookmarks: Vec<UserBookmark>,
    /// Native PDF annotation object IDs explicitly deleted by the user (prevents ghost re-import & omits on export).
    pub dismissed_native_objs: Vec<(u32, u16)>,
    next_id: u64,
    undo_stack: Vec<(Vec<Annotation>, Vec<(u32, u16)>)>,
    redo_stack: Vec<(Vec<Annotation>, Vec<(u32, u16)>)>,
    /// Coalesces continuous typing on a single annotation into one clean undo step.
    active_text_undo_target: Option<u64>,
    pub dirty: bool,
    pub revision: u64,
    /// Per-page highlight revision counters so editing one page never invalidates textures of other pages.
    page_revisions: HashMap<usize, u64>,
    /// Non-zero when annotations/bookmarks were automatically recovered by content fingerprint after move/rename.
    pub recovered_from_fingerprint: usize,
}

impl AnnotationStore {
    pub fn page_revision(&self, page: usize) -> u64 {
        self.page_revisions.get(&page).copied().unwrap_or(0)
    }

    pub fn bump_page_revision(&mut self, page: usize) {
        self.revision = self.revision.wrapping_add(1);
        let entry = self.page_revisions.entry(page).or_insert(0);
        *entry = entry.wrapping_add(1);
    }

    pub fn bump_all_page_revisions(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        let rev = self.revision;
        for v in self.page_revisions.values_mut() {
            *v = rev;
        }
        let mut seen = std::collections::HashSet::new();
        for a in &self.items {
            if seen.insert(a.page) {
                self.page_revisions.insert(a.page, rev);
            }
        }
    }

    pub fn reset_text_undo_coalescing(&mut self) {
        self.active_text_undo_target = None;
    }

    pub fn sidecar_path(pdf_path: &Path) -> PathBuf {
        crate::paths::sidecar_for(pdf_path)
    }

    fn parse_persisted_json(text: &str) -> Option<Self> {
        let data = serde_json::from_str::<PersistedFile>(text.trim_start_matches('\u{feff}')).ok()?;
        let max_anno = data.items.iter().map(|a| a.id).max().unwrap_or(0);
        let max_bm = data.bookmarks.iter().map(|b| b.id).max().unwrap_or(0);
        let max_id = max_anno.max(max_bm);
        let mut page_revisions = HashMap::new();
        for a in &data.items {
            page_revisions.insert(a.page, 1);
        }
        Some(Self {
            items: data.items,
            bookmarks: data.bookmarks,
            dismissed_native_objs: data.dismissed_native_objs,
            next_id: data.next_id.max(max_id + 1).max(1),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_text_undo_target: None,
            dirty: false,
            revision: 1,
            page_revisions,
            recovered_from_fingerprint: 0,
        })
    }

    pub fn load_for_pdf(pdf_path: &Path) -> Self {
        let sidecar = Self::sidecar_path(pdf_path);
        if let Ok(text) = std::fs::read_to_string(&sidecar)
            && let Some(store) = Self::parse_persisted_json(&text)
        {
            return store;
        }
        // Fallback: recover sidecar automatically by PDF content fingerprint if the file was moved or renamed!
        if let Some(fp) = compute_pdf_fingerprint(pdf_path)
            && let Some(dir) = note_index_dir()
        {
            let mirror = dir.join(format!("{fp}.json"));
            if let Ok(text) = std::fs::read_to_string(&mirror)
                && let Some(mut store) = Self::parse_persisted_json(&text)
            {
                let recovered = store.items.len() + store.bookmarks.len();
                if recovered > 0 {
                    store.recovered_from_fingerprint = recovered;
                    let _ = store.save_for_pdf(pdf_path);
                    return store;
                }
            }
        }
        Self {
            next_id: 1,
            ..Self::default()
        }
    }

    /// Merge native PDF annotations parsed from the PDF's `/Annots` without marking the session dirty.
    /// Returns `true` if any new native annotations were added.
    pub fn merge_native_annotations(
        &mut self,
        incoming: Vec<Annotation>,
        initial_snapshot: &mut Vec<Annotation>,
    ) -> bool {
        let mut added = false;
        let mut touched_pages = Vec::new();
        for mut anno in incoming {
            let Some(oid) = anno.native_obj else {
                continue;
            };
            if self.dismissed_native_objs.contains(&oid) {
                continue;
            }
            if self.items.iter().any(|a| a.native_obj == Some(oid)) {
                continue;
            }
            let id = self.next_id.max(1);
            self.next_id = id + 1;
            anno.id = id;
            let page = anno.page;
            initial_snapshot.push(anno.clone());
            self.items.push(anno);
            touched_pages.push(page);
            added = true;
        }
        if added {
            for page in touched_pages {
                self.bump_page_revision(page);
            }
        }
        added
    }

    /// Backfill freshly assigned PDF indirect object IDs after an in-place annotation embed so
    /// reloading the modified PDF recognizes every annotation as already tracked (zero duplicates).
    pub fn apply_embedded_native_objs(&mut self, mapping: &[(u64, (u32, u16))]) {
        let map: HashMap<u64, (u32, u16)> = mapping.iter().copied().collect();
        for item in &mut self.items {
            if let Some(&oid) = map.get(&item.id) {
                item.native_obj = Some(oid);
            }
        }
        self.dismissed_native_objs.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.active_text_undo_target = None;
    }

    pub fn save_for_pdf(&mut self, pdf_path: &Path) -> Result<(), String> {
        let sidecar = Self::sidecar_path(pdf_path);
        let fp = compute_pdf_fingerprint(pdf_path);
        let mirror = fp
            .as_deref()
            .and_then(|hash| note_index_dir().map(|d| d.join(format!("{hash}.json"))));

        if self.items.is_empty()
            && self.bookmarks.is_empty()
            && self.dismissed_native_objs.is_empty()
        {
            if sidecar.exists() {
                let _ = std::fs::remove_file(&sidecar);
            }
            if let Some(m) = mirror
                && m.exists()
            {
                let _ = std::fs::remove_file(&m);
            }
            self.dirty = false;
            return Ok(());
        }
        let payload = PersistedFile {
            version: 5,
            next_id: self.next_id,
            items: self.items.clone(),
            bookmarks: self.bookmarks.clone(),
            dismissed_native_objs: self.dismissed_native_objs.clone(),
            content_fingerprint: fp,
        };
        let json = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
        write_text_atomic(&sidecar, json.as_bytes()).map_err(|e| e.to_string())?;
        if let Some(m) = mirror {
            if let Some(parent) = m.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = write_text_atomic(&m, json.as_bytes());
        }
        self.dirty = false;
        Ok(())
    }

    pub fn add_bookmark(&mut self, page: usize, y_norm: f32, label: String) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.bookmarks.push(UserBookmark {
            id,
            page,
            y_norm: y_norm.clamp(0.0, 1.0),
            label,
        });
        self.bookmarks.sort_by_key(|b| (b.page, b.id));
        id
    }

    pub fn remove_bookmark(&mut self, id: u64) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|b| b.id == id) {
            self.bookmarks.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn rename_bookmark(&mut self, id: u64, new_label: String) {
        if let Some(bm) = self.bookmarks.iter_mut().find(|b| b.id == id)
            && bm.label != new_label
        {
            bm.label = new_label;
        }
    }

    pub fn has_bookmark_on_page(&self, page: usize) -> bool {
        self.bookmarks.iter().any(|b| b.page == page)
    }

    pub fn toggle_page_bookmark(&mut self, page: usize, y_norm: f32, default_label: String) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|b| b.page == page) {
            self.bookmarks.remove(pos);
            false
        } else {
            self.add_bookmark(page, y_norm, default_label);
            true
        }
    }

    pub fn restore_items_and_persist(&mut self, items: Vec<Annotation>, pdf_path: Option<&Path>) {
        self.items = items;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.active_text_undo_target = None;
        self.dirty = false;
        self.bump_all_page_revisions();
        if let Some(p) = pdf_path {
            let _ = self.save_for_pdf(p);
        }
    }

    fn push_undo(&mut self) {
        self.active_text_undo_target = None;
        self.undo_stack
            .push((self.items.clone(), self.dismissed_native_objs.clone()));
        if self.undo_stack.len() > 80 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Capture current state before a continuous drag (move / resize) so the entire drag
    /// commits as a single crisp undo step on pointer release.
    pub fn snapshot_state(&self) -> (Vec<Annotation>, Vec<(u32, u16)>) {
        (self.items.clone(), self.dismissed_native_objs.clone())
    }

    pub fn commit_undo_snapshot(&mut self, snapshot: (Vec<Annotation>, Vec<(u32, u16)>)) {
        self.active_text_undo_target = None;
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > 80 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.dirty = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Translate any movable annotation (`Signature`, `FreeText`, `Note`, `RectBox`, `Freehand`)
    /// by `(dx, dy)` in normalized page coordinates while keeping it cleanly inside page bounds.
    pub fn translate_annotation(&mut self, id: u64, dx: f32, dy: f32) -> bool {
        let Some(item) = self.items.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        match &mut item.kind {
            AnnotationKind::Signature { rect, .. } | AnnotationKind::RectBox { rect, .. } => {
                let w = rect.width();
                let h = rect.height();
                let nx0 = (rect.x0 + dx).clamp(0.005, (0.995 - w).max(0.005));
                let ny0 = (rect.y0 + dy).clamp(0.005, (0.995 - h).max(0.005));
                rect.x0 = nx0;
                rect.y0 = ny0;
                rect.x1 = (nx0 + w).min(0.995);
                rect.y1 = (ny0 + h).min(0.995);
                self.dirty = true;
                true
            }
            AnnotationKind::FreeText { pos, .. } | AnnotationKind::Note { pos, .. } => {
                pos[0] = (pos[0] + dx).clamp(0.01, 0.96);
                pos[1] = (pos[1] + dy).clamp(0.01, 0.96);
                self.dirty = true;
                true
            }
            AnnotationKind::Freehand { points, .. } => {
                if points.is_empty() {
                    return false;
                }
                let mut min_x = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                let mut min_y = f32::INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                for p in points.iter() {
                    min_x = min_x.min(p[0]);
                    max_x = max_x.max(p[0]);
                    min_y = min_y.min(p[1]);
                    max_y = max_y.max(p[1]);
                }
                let cdx = dx.clamp(0.005 - min_x, 0.995 - max_x);
                let cdy = dy.clamp(0.005 - min_y, 0.995 - max_y);
                for p in points.iter_mut() {
                    p[0] = (p[0] + cdx).clamp(0.005, 0.995);
                    p[1] = (p[1] + cdy).clamp(0.005, 0.995);
                }
                self.dirty = true;
                true
            }
            _ => false,
        }
    }

    pub fn resize_annotation_rect(&mut self, id: u64, new_rect: NormRect) -> bool {
        let Some(item) = self.items.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        match &mut item.kind {
            AnnotationKind::Signature { rect, .. } | AnnotationKind::RectBox { rect, .. } => {
                if *rect != new_rect {
                    *rect = new_rect;
                    self.dirty = true;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub fn set_freetext_font_size(&mut self, id: u64, delta: f32) -> bool {
        let Some(cur) = self.items.iter().find_map(|a| {
            if a.id == id
                && let AnnotationKind::FreeText { font_size, .. } = a.kind
            {
                Some(font_size)
            } else {
                None
            }
        }) else {
            return false;
        };
        let next = (cur + delta).clamp(8.0, 36.0);
        if (next - cur).abs() < 0.05 {
            return false;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id)
            && let AnnotationKind::FreeText { font_size, .. } = &mut item.kind
        {
            *font_size = next;
        }
        self.dirty = true;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn set_signature_ink(&mut self, id: u64, new_rgb: [u8; 3]) -> bool {
        let Some(cur) = self.items.iter().find_map(|a| {
            if a.id == id
                && let AnnotationKind::Signature { ink_rgb, .. } = a.kind
            {
                Some(ink_rgb)
            } else {
                None
            }
        }) else {
            return false;
        };
        if cur == new_rgb {
            return false;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id)
            && let AnnotationKind::Signature { ink_rgb, .. } = &mut item.kind
        {
            *ink_rgb = new_rgb;
        }
        self.dirty = true;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn add(&mut self, page: usize, color: AnnoColor, kind: AnnotationKind) -> u64 {
        self.push_undo();
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let is_hl = matches!(kind, AnnotationKind::Highlight { .. });
        self.items.push(Annotation {
            id,
            page,
            color,
            kind,
            comment: String::new(),
            tags: Vec::new(),
            images: Vec::new(),
            native_obj: None,
            flow_span: None,
        });
        self.dirty = true;
        if is_hl {
            self.bump_page_revision(page);
        } else {
            self.revision = self.revision.wrapping_add(1);
        }
        id
    }

    pub fn set_flow_span(&mut self, id: u64, span: FlowSpan) {
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            item.flow_span = Some(span);
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn remove_by_id(&mut self, id: u64) -> bool {
        if let Some(pos) = self.items.iter().position(|a| a.id == id) {
            self.push_undo();
            let removed = self.items.remove(pos);
            let page = removed.page;
            let is_hl = matches!(removed.kind, AnnotationKind::Highlight { .. });
            if let Some(oid) = removed.native_obj
                && !self.dismissed_native_objs.contains(&oid)
            {
                self.dismissed_native_objs.push(oid);
            }
            self.dirty = true;
            if is_hl {
                self.bump_page_revision(page);
            } else {
                self.revision = self.revision.wrapping_add(1);
            }
            true
        } else {
            false
        }
    }

    pub fn set_color(&mut self, id: u64, color: AnnoColor) -> bool {
        let Some((page, is_hl, cur_color)) = self.items.iter().find(|a| a.id == id).map(|a| {
            (
                a.page,
                matches!(a.kind, AnnotationKind::Highlight { .. }),
                a.color,
            )
        }) else {
            return false;
        };
        if cur_color == color {
            return false;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            item.color = color;
        }
        self.dirty = true;
        if is_hl {
            self.bump_page_revision(page);
        } else {
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    pub fn hit_test_top(&self, page: usize, pt: [f32; 2], tol: f32) -> Option<u64> {
        self.items
            .iter()
            .rev()
            .find(|a| a.page == page && a.hit_test(pt, tol))
            .map(|a| a.id)
    }

    pub fn update_note_content(&mut self, id: u64, new_content: String) {
        let changed = self.items.iter().find(|a| a.id == id).is_some_and(|item| {
            matches!(
                &item.kind,
                AnnotationKind::Note { content, .. } | AnnotationKind::FreeText { content, .. }
                    if *content != new_content
            )
        });
        if !changed {
            return;
        }
        if self.active_text_undo_target != Some(id) {
            self.push_undo();
            self.active_text_undo_target = Some(id);
        }
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            match &mut item.kind {
                AnnotationKind::Note { content, .. } | AnnotationKind::FreeText { content, .. } => {
                    *content = new_content;
                    self.dirty = true;
                    self.revision = self.revision.wrapping_add(1);
                }
                _ => {}
            }
        }
    }

    pub fn update_comment(&mut self, id: u64, new_comment: String) {
        let changed = self
            .items
            .iter()
            .find(|a| a.id == id)
            .is_some_and(|item| item.comment != new_comment);
        if !changed {
            return;
        }
        if self.active_text_undo_target != Some(id) {
            self.push_undo();
            self.active_text_undo_target = Some(id);
        }
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            item.comment = new_comment;
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn add_image(&mut self, id: u64, filename: String) -> bool {
        let needs_add = self
            .items
            .iter()
            .find(|a| a.id == id)
            .is_some_and(|item| !item.images.contains(&filename));
        if !needs_add {
            return false;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            item.images.push(filename);
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }

    pub fn remove_image(&mut self, id: u64, filename: &str) -> bool {
        let has_img = self
            .items
            .iter()
            .find(|a| a.id == id)
            .is_some_and(|item| item.images.iter().any(|f| f == filename));
        if !has_img {
            return false;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id)
            && let Some(pos) = item.images.iter().position(|f| f == filename)
        {
            item.images.remove(pos);
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }

    pub fn toggle_checkbox(&mut self, id: u64, line_idx: usize) -> bool {
        let preview = self.items.iter().find(|a| a.id == id).and_then(|item| {
            match &item.kind {
                AnnotationKind::Note { content, .. } => {
                    toggle_checkbox_on_line(content, line_idx).map(|s| (true, s))
                }
                _ => toggle_checkbox_on_line(&item.comment, line_idx).map(|s| (false, s)),
            }
        });
        let Some((is_note, next)) = preview else {
            return false;
        };
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            if is_note {
                if let AnnotationKind::Note { content, .. } = &mut item.kind {
                    *content = next;
                }
            } else {
                item.comment = next;
            }
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }

    /// Remap annotation & bookmark page indices after deleting/reordering/inserting PDF pages.
    /// `old_to_new[old_page]` gives `Some(new_page)` if kept, or `None` if that page was deleted.
    pub fn remap_pages(&mut self, old_to_new: &[Option<usize>]) {
        self.items.retain_mut(|a| {
            if let Some(Some(np)) = old_to_new.get(a.page).copied() {
                a.page = np;
                true
            } else {
                false
            }
        });
        self.bookmarks.retain_mut(|b| {
            if let Some(Some(np)) = old_to_new.get(b.page).copied() {
                b.page = np;
                true
            } else {
                false
            }
        });
        self.bookmarks.sort_by_key(|b| (b.page, b.id));
        self.dirty = true;
        self.bump_all_page_revisions();
    }

    pub fn toggle_tag(&mut self, id: u64, tag: &str) {
        let clean = tag.trim().trim_start_matches('#').trim();
        if clean.is_empty() || !self.items.iter().any(|a| a.id == id) {
            return;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            if let Some(pos) = item.tags.iter().position(|t| t == clean) {
                item.tags.remove(pos);
            } else {
                item.tags.push(clean.to_owned());
            }
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn add_tag(&mut self, id: u64, tag: &str) {
        let clean = tag.trim().trim_start_matches('#').trim();
        if clean.is_empty() {
            return;
        }
        let needs_add = self
            .items
            .iter()
            .find(|a| a.id == id)
            .is_some_and(|item| !item.tags.iter().any(|t| t == clean));
        if !needs_add {
            return;
        }
        self.push_undo();
        if let Some(item) = self.items.iter_mut().find(|a| a.id == id) {
            item.tags.push(clean.to_owned());
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn all_tags(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for item in &self.items {
            for t in &item.tags {
                if !out.contains(t) {
                    out.push(t.clone());
                }
            }
        }
        out
    }

    pub fn undo(&mut self) -> bool {
        if let Some((prev_items, prev_dismissed)) = self.undo_stack.pop() {
            self.active_text_undo_target = None;
            let cur_items = std::mem::replace(&mut self.items, prev_items);
            let cur_dismissed =
                std::mem::replace(&mut self.dismissed_native_objs, prev_dismissed);
            let mut touched: std::collections::HashSet<usize> = std::collections::HashSet::new();
            for a in cur_items.iter().chain(self.items.iter()) {
                if matches!(a.kind, AnnotationKind::Highlight { .. }) {
                    touched.insert(a.page);
                }
            }
            self.redo_stack.push((cur_items, cur_dismissed));
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
            for p in touched {
                self.bump_page_revision(p);
            }
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some((next_items, next_dismissed)) = self.redo_stack.pop() {
            self.active_text_undo_target = None;
            let cur_items = std::mem::replace(&mut self.items, next_items);
            let cur_dismissed =
                std::mem::replace(&mut self.dismissed_native_objs, next_dismissed);
            let mut touched: std::collections::HashSet<usize> = std::collections::HashSet::new();
            for a in cur_items.iter().chain(self.items.iter()) {
                if matches!(a.kind, AnnotationKind::Highlight { .. }) {
                    touched.insert(a.page);
                }
            }
            self.undo_stack.push((cur_items, cur_dismissed));
            self.dirty = true;
            self.revision = self.revision.wrapping_add(1);
            for p in touched {
                self.bump_page_revision(p);
            }
            true
        } else {
            false
        }
    }

    #[allow(dead_code)]
    pub fn export_markdown_for(&self, doc_name: &str, lang: ResolvedLang) -> String {
        self.export_markdown_with_source(doc_name, None, lang)
    }

    /// Rich knowledge-base Markdown export: preserves multiline paragraphs, lists, and formulas,
    /// exports attached image links, bookmarks, and Obsidian/Zotero-friendly page backlinks.
    pub fn export_markdown_with_source(
        &self,
        doc_name: &str,
        doc_path: Option<&Path>,
        lang: ResolvedLang,
    ) -> String {
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let mut sorted = self.items.clone();
        sorted.sort_by_key(|a| (a.page, a.id));

        let mut md = format!("# {} — {}\n\n", doc_name, t.md_notes_heading_suffix);
        if let Some(p) = doc_path {
            let lbl = if is_en { "Source" } else { "来源" };
            md.push_str(&format!("> {lbl}: `{}`\n\n", p.display()));
        }

        // Export Bookmarks section when present
        if !self.bookmarks.is_empty() {
            let bm_hdr = if is_en { "Bookmarks" } else { "书签目录" };
            md.push_str(&format!("## {bm_hdr}\n\n"));
            let mut bms = self.bookmarks.clone();
            bms.sort_by_key(|b| (b.page, b.id));
            for bm in &bms {
                let pg_str = if is_en {
                    format!("Page {}", bm.page + 1)
                } else {
                    format!("第 {} 页", bm.page + 1)
                };
                md.push_str(&format!("- **{pg_str}** — {}\n", bm.label.trim()));
            }
            md.push('\n');
        }

        let mut cur_page: Option<usize> = None;
        for item in &sorted {
            if cur_page != Some(item.page) {
                cur_page = Some(item.page);
                let page_anchor = doc_path
                    .map(|p| {
                        let clean = p.to_string_lossy().replace('\\', "/");
                        format!("  <!-- tocoreader://{clean}#page={} -->", item.page + 1)
                    })
                    .unwrap_or_default();
                if is_en {
                    md.push_str(&format!("## Page {}{page_anchor}\n\n", item.page + 1));
                } else {
                    md.push_str(&format!("## 第 {} 页{page_anchor}\n\n", item.page + 1));
                }
            }
            let tag = item.category_tag_for(lang);
            let cname = item.color.name_for(lang);
            match &item.kind {
                AnnotationKind::Highlight { text, .. }
                | AnnotationKind::Underline { text, .. }
                | AnnotationKind::Strikeout { text, .. } => {
                    md.push_str(&format!("### [{tag} · {cname}]\n\n"));
                    if !text.trim().is_empty() {
                        for line in text.trim().lines() {
                            md.push_str(&format!("> {}\n", line.trim_end()));
                        }
                        md.push('\n');
                    }
                    if !item.comment.trim().is_empty() {
                        md.push_str(item.comment.trim());
                        md.push_str("\n\n");
                    }
                }
                AnnotationKind::Note { content, .. }
                | AnnotationKind::FreeText { content, .. } => {
                    md.push_str(&format!("### [{tag} · {cname}]\n\n"));
                    if !content.trim().is_empty() {
                        md.push_str(content.trim());
                        md.push_str("\n\n");
                    }
                }
                AnnotationKind::RectBox { .. }
                | AnnotationKind::Freehand { .. }
                | AnnotationKind::Signature { .. } => {
                    md.push_str(&format!("### [{tag} · {cname}]\n\n"));
                    if !item.comment.trim().is_empty() {
                        md.push_str(item.comment.trim());
                        md.push_str("\n\n");
                    }
                }
            }
            if !item.tags.is_empty() {
                let tag_str = item
                    .tags
                    .iter()
                    .map(|tg| format!("#{tg}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                md.push_str(&format!("{tag_str}\n\n"));
            }
            if !item.images.is_empty() {
                for img in &item.images {
                    let link = doc_path
                        .and_then(|p| resolve_note_image_path(Some(p), img))
                        .map(|abs| abs.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|| img.clone());
                    md.push_str(&format!("![{img}]({link})\n\n"));
                }
            }
        }
        md
    }
}
