use crate::theme::{lerp_color, with_alpha_factor, ThemePalette, BUTTON_SIZE, CONTROL_RADIUS, ICON_SIZE};
pub use crate::icon_anim::{
    paint_category_icon_animated, paint_icon_animated, set_reduced_motion, IconVisualState,
};
use eframe::egui::{
    self, Color32, ColorImage, Id, Pos2, Rect, Response, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use hayro::kurbo::{Affine, BezPath, Cap, Circle, Join, Rect as KRect, RoundedRect, Shape, Stroke as KStroke};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
use std::collections::HashMap;

// Each role names exactly one SVG. Missing assets fail at compile time.
macro_rules! icon_set {
    ($($name:ident),+ $(,)?) => {
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon { $($name),+ }

        impl Icon {
            fn svg_source(self) -> &'static str {
                match self {
                    $(Self::$name => include_str!(concat!("../assets/icons/", stringify!($name), ".svg")),)+
                }
            }

            #[cfg(test)]
            const ALL: &'static [Icon] = &[$(Self::$name),+];
        }
    };
}

icon_set! {
    BrandMark, Open, Plus, Sidebar, SinglePage, TwoPage, Pages, Outline, Annotations, Search,
    Settings, Prev, Next, ZoomOut, ZoomIn, FitWidth, FitPage, RotateCcw, RotateCw, MarkupToggle,
    Highlight, Underline, Strikeout, RectBox, Pen, Signature, Note, Eraser, Undo, Redo, Copy,
    Comment, Export, Print, FolderOpen, Info, Trash, Save, Close, ChevronRight, ChevronDown,
    Reading, Palette, Keyboard, More, Bookmark, Crop, Snapshot, SplitView, TypeText, Lock,
    ColFolder, ColBook, ColPaper, ColStar, ColFlask, ColCode, ColGlobe, ColBriefcase,
    ColArchive, ColTag, Pin, Menu, Sun, Moon, Fullscreen, ExitFullscreen, WinMinimize,
    WinMaximize, WinRestore, WinClose,
    Document, NewTab, ReopenTab, CloseOtherTabs, NewCategory, Categorize, Uncategorize,
    RemoveCategory, EditCategory, ImportPdf, InsertPages, ExtractPages, AddLibrary,
    RemoveLibrary, NewTag, AddBookmark, RemoveBookmark, SidebarCollapse, PagesActive, FindClose,
    ResultsExpand, ResultsCollapse, Pinned, Unpin, MarkupActive, ExitSnapshot, CloseSplit,
    RestoreMargins, MoveUp, MoveDown, ChevronUp, Back, JumpToPage, Library, Recent, NoteWall,
    FoldAll, UnfoldAll, Sort, SaveNotes, ExportNotes, SaveCard, CopyCard, SavePdfAs, EmbedPdf,
    NewNote, NewComment, PasteImage, Rename, Link, CopyLink, FileAssociation, RemoveRecent,
    PageTools, ActualSize, Locate, NewAndAssign,
    AnnotationsActive, BookmarkActive, Filter, FilterActive, LibraryActive, NoteWallActive,
    RecentActive, SortCount, SortName, SortRecent, Update,
}

impl Icon {
    // Toolbar toggles show current state. Menu rows name the action a click performs.
    pub fn pin_state(pinned: bool) -> Self {
        if pinned { Self::Pinned } else { Self::Pin }
    }

    pub fn pin_action(pinned: bool) -> Self {
        if pinned { Self::Unpin } else { Self::Pin }
    }

    pub fn bookmark_action(saved: bool) -> Self {
        if saved { Self::RemoveBookmark } else { Self::AddBookmark }
    }

    pub fn crop_action(cropped: bool) -> Self {
        if cropped { Self::RestoreMargins } else { Self::Crop }
    }

    pub fn split_action(open: bool) -> Self {
        if open { Self::CloseSplit } else { Self::SplitView }
    }

    pub fn find_action(open: bool) -> Self {
        if open { Self::FindClose } else { Self::Search }
    }

    pub fn snapshot_action(active: bool) -> Self {
        if active { Self::ExitSnapshot } else { Self::Snapshot }
    }

    /// True for icons that carry a solid filled silhouette in their active/selected state.
    pub fn is_filled_active(self) -> bool {
        matches!(
            self,
            Self::AnnotationsActive
                | Self::BookmarkActive
                | Self::FilterActive
                | Self::LibraryActive
                | Self::MarkupActive
                | Self::NoteWallActive
                | Self::PagesActive
                | Self::Pinned
                | Self::RecentActive
                | Self::SidebarCollapse
        )
    }
}

/// Optically balance solid/filled icons so their visual weight matches outline icons:
/// - In Light mode (dark ink): soften heavy jet-black (~#141414) to calm charcoal (~70% ink weight).
/// - In Dark mode (light ink): slightly temper brightness (~86% weight) for effortless calm contrast.
/// - Chromatic accents (e.g. blue/amber) stay crisp and vibrant.
pub(crate) fn optical_filled_tint(color: Color32, fill_weight: f32) -> Color32 {
    let w = fill_weight.clamp(0.0, 1.0);
    if w <= 0.001 {
        return color;
    }
    let r = color.r();
    let g = color.g();
    let b = color.b();
    let sat = r.max(g).max(b) - r.min(g).min(b);
    if sat > 18 {
        return color;
    }
    let luma = (r as u16 * 30 + g as u16 * 59 + b as u16 * 11) / 100;
    let factor = if luma < 128 {
        1.0 - 0.34 * w
    } else {
        1.0 - 0.14 * w
    };
    with_alpha_factor(color, factor)
}

#[derive(Clone, Default)]
struct IconTextureCache {
    textures: HashMap<(Icon, u16), TextureHandle>,
}

/// Snap a logical icon rect to exact integer physical pixels so every texel maps 1:1
/// to a physical screen pixel (eliminates GPU downsampling aliasing and subpixel bilinear blur).
pub(crate) fn snap_icon_rect(rect: Rect, ppp: f32) -> (Rect, u16) {
    let ppp = ppp.max(0.5);
    let phys = (rect.width().max(rect.height()) * ppp)
        .round()
        .clamp(10.0, 256.0) as u16;
    let snapped_size = phys as f32 / ppp;
    let min_x = ((rect.center().x - snapped_size * 0.5) * ppp).round() / ppp;
    let min_y = ((rect.center().y - snapped_size * 0.5) * ppp).round() / ppp;
    (
        Rect::from_min_size(Pos2::new(min_x, min_y), Vec2::splat(snapped_size)),
        phys,
    )
}

pub(crate) fn downsample_white_mask(pixmap: &Pixmap, dst_size: u16, ss: u16) -> ColorImage {
    let dst = dst_size as usize;
    let s = ss as usize;
    let hi = dst * s;
    let data = pixmap.data();
    let denom = (s * s) as f32;
    let mut rgba = Vec::with_capacity(dst * dst * 4);
    for y in 0..dst {
        for x in 0..dst {
            let mut sum = 0u32;
            for dy in 0..s {
                let row = (y * s + dy) * hi + x * s;
                for dx in 0..s {
                    sum += data[row + dx].a as u32;
                }
            }
            let a = (sum as f32 / denom).round().clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[a, a, a, a]);
        }
    }
    ColorImage::from_rgba_premultiplied([dst, dst], &rgba)
}

fn get_or_load_icon_texture(ctx: &egui::Context, icon: Icon, phys_px: u16) -> TextureHandle {
    let key = (icon, phys_px);
    if let Some(tex) = ctx.data_mut(|d| {
        d.get_temp::<IconTextureCache>(Id::new("tocoreader_icon_tex_cache"))
            .and_then(|c| c.textures.get(&key).cloned())
    }) {
        return tex;
    }

    let image = if icon == Icon::BrandMark {
        rasterize_brand_mark(phys_px)
    } else {
        rasterize_svg_icon(icon.svg_source(), phys_px)
    };
    let tex = ctx.load_texture(
        format!("tocoreader_icon_{icon:?}_{phys_px}"),
        image,
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<IconTextureCache>(Id::new("tocoreader_icon_tex_cache"));
        if cache.textures.len() > 512 {
            cache.textures.clear();
        }
        cache.textures.insert(key, tex.clone());
    });
    tex
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let needle = name.as_bytes();
    let mut i = 0;
    while i + needle.len() + 2 <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle
            && (i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'<')
        {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    let start = j + 1;
                    let mut end = start;
                    while end < bytes.len() && bytes[end] != quote {
                        end += 1;
                    }
                    if end <= bytes.len() {
                        return Some(&tag[start..end]);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn attr_f64(tag: &str, name: &str) -> Option<f64> {
    attr_value(tag, name)?.trim().parse::<f64>().ok()
}

fn parse_group_transform(tag: &str) -> Affine {
    let Some(tf) = attr_value(tag, "transform") else {
        return Affine::IDENTITY;
    };
    let mut out = Affine::IDENTITY;
    if let Some(pos) = tf.find("translate(") {
        let rest = &tf[pos + 10..];
        if let Some(end) = rest.find(')') {
            let nums: Vec<f64> = rest[..end]
                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            let tx = nums.first().copied().unwrap_or(0.0);
            let ty = nums.get(1).copied().unwrap_or(0.0);
            out *= Affine::translate((tx, ty));
        }
    }
    if let Some(pos) = tf.find("scale(") {
        let rest = &tf[pos + 6..];
        if let Some(end) = rest.find(')') {
            let nums: Vec<f64> = rest[..end]
                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            let sx = nums.first().copied().unwrap_or(1.0);
            let sy = nums.get(1).copied().unwrap_or(sx);
            out *= Affine::scale_non_uniform(sx, sy);
        }
    }
    out
}

fn rasterize_svg_icon(svg: &str, size_px: u16) -> ColorImage {
    let ss: u16 = if size_px <= 48 { 4 } else { 2 };
    let hi = size_px.saturating_mul(ss);
    let scale = hi as f64 / 24.0;
    let base_tf = Affine::scale(scale);
    let mut group_stack: Vec<Affine> = vec![Affine::IDENTITY];

    let mut ctx = RenderContext::new(hi, hi);
    ctx.set_paint(WHITE);
    let stroke_width = svg.split_once('>').and_then(|(tag, _)| attr_f64(tag, "stroke-width"));
    let stroke = KStroke::new(stroke_width.unwrap_or(1.85))
        .with_caps(Cap::Round)
        .with_join(Join::Round);
    ctx.set_stroke(stroke);

    let mut cursor = svg;
    while let Some(lt) = cursor.find('<') {
        cursor = &cursor[lt + 1..];
        let Some(gt) = cursor.find('>') else {
            break;
        };
        let raw_tag = cursor[..gt].trim();
        cursor = &cursor[gt + 1..];

        if raw_tag.starts_with('/') {
            if raw_tag.starts_with("/g") && group_stack.len() > 1 {
                group_stack.pop();
            }
            continue;
        }

        let self_closing = raw_tag.ends_with('/');
        let tag = raw_tag.trim_end_matches('/').trim();
        let tag_name = tag.split_whitespace().next().unwrap_or("");
        let cur_tf = base_tf * *group_stack.last().unwrap_or(&Affine::IDENTITY);

        match tag_name {
            "g" => {
                let g_tf = parse_group_transform(tag);
                let combined = *group_stack.last().unwrap_or(&Affine::IDENTITY) * g_tf;
                if !self_closing {
                    group_stack.push(combined);
                }
            }
            "path" => {
                if let Some(d) = attr_value(tag, "d")
                    && let Ok(path) = BezPath::from_svg(d)
                {
                    ctx.set_transform(cur_tf);
                    if attr_value(tag, "fill").is_some_and(|f| f != "none") {
                        ctx.fill_path(&path);
                    }
                    if attr_value(tag, "stroke").is_none_or(|s| s != "none") {
                        ctx.stroke_path(&path);
                    }
                }
            }
            "rect" => {
                let x = attr_f64(tag, "x").unwrap_or(0.0);
                let y = attr_f64(tag, "y").unwrap_or(0.0);
                let w = attr_f64(tag, "width").unwrap_or(0.0);
                let h = attr_f64(tag, "height").unwrap_or(0.0);
                let rx = attr_f64(tag, "rx").unwrap_or(0.0);
                let path = if rx > 0.0 {
                    RoundedRect::from_rect(KRect::new(x, y, x + w, y + h), rx).to_path(0.05)
                } else {
                    KRect::new(x, y, x + w, y + h).to_path(0.05)
                };
                ctx.set_transform(cur_tf);
                if attr_value(tag, "fill").is_some_and(|f| f != "none") {
                    ctx.fill_path(&path);
                }
                if attr_value(tag, "stroke").is_none_or(|s| s != "none") {
                    ctx.stroke_path(&path);
                }
            }
            "circle" => {
                let cx = attr_f64(tag, "cx").unwrap_or(0.0);
                let cy = attr_f64(tag, "cy").unwrap_or(0.0);
                let r = attr_f64(tag, "r").unwrap_or(0.0);
                let path = Circle::new((cx, cy), r).to_path(0.05);
                ctx.set_transform(cur_tf);
                let filled = attr_value(tag, "fill").is_some_and(|f| f != "none");
                let stroked = attr_value(tag, "stroke").is_none_or(|s| s != "none");
                if filled {
                    ctx.fill_path(&path);
                }
                if stroked {
                    ctx.stroke_path(&path);
                }
            }
            _ => {}
        }
    }

    ctx.flush();
    let mut pixmap = Pixmap::new(hi, hi);
    let mut resources = Resources::default();
    ctx.render(&mut pixmap, &mut resources);
    downsample_white_mask(&pixmap, size_px, ss)
}

/// Strip trailing keyboard shortcut hints like `(Ctrl+O)`, `（Ctrl+F）`, or `· Esc` from tooltips
/// unless the user is actively holding `Alt` to peek shortcuts.
pub fn strip_shortcut_when_no_alt(ctx: &egui::Context, tip: &str) -> String {
    if tip.is_empty() || ctx.input(|i| i.modifiers.alt) {
        return tip.to_owned();
    }
    let looks_like_shortcut = |s: &str| {
        let u = s.trim();
        u.contains("Ctrl")
            || u.contains("Alt")
            || u.contains("Shift")
            || u.contains("Cmd")
            || u.contains("Esc")
            || u.contains("F11")
            || u.contains("Enter")
            || u == "H"
            || u == "V"
    };
    let mut out = tip.trim().to_owned();
    for (open, close) in [('(', ')'), ('（', '）')] {
        if out.ends_with(close)
            && let Some(idx) = out.rfind(open)
        {
            let inner = &out[idx + open.len_utf8()..out.len() - close.len_utf8()];
            if looks_like_shortcut(inner) {
                out.truncate(idx);
                out = out.trim_end().to_owned();
            }
        }
    }
    if let Some(idx) = out.rfind(" · ") {
        let tail = &out[idx + " · ".len()..];
        if looks_like_shortcut(tail) {
            out.truncate(idx);
            out = out.trim_end().to_owned();
        }
    }
    out
}

/// Render a modern rounded icon-only toolbar button with smooth grayscale hover/active animation.
pub fn icon_button(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Icon,
    active: bool,
    enabled: bool,
    tooltip: &str,
) -> Response {
    icon_button_sized(ui, pal, icon, Vec2::splat(BUTTON_SIZE), ICON_SIZE, active, enabled, tooltip)
}

#[allow(clippy::too_many_arguments)]
pub fn icon_button_sized(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Icon,
    size: Vec2,
    icon_size: f32,
    active: bool,
    enabled: bool,
    tooltip: &str,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("hov"), enabled && response.hovered(), 0.11);
        if active && enabled {
            painter.rect_filled(rect, CONTROL_RADIUS, pal.active_gray);
        }
        if enabled && response.is_pointer_button_down_on() {
            painter.rect_filled(rect, CONTROL_RADIUS, pal.active_gray);
        } else if hover_t > 0.01 && !active {
            painter.rect_filled(rect, CONTROL_RADIUS, with_alpha_factor(pal.hover_gray, hover_t));
        }

        let ink = if !enabled {
            with_alpha_factor(pal.ink_secondary, 0.42)
        } else if active {
            pal.ink_primary
        } else {
            lerp_color(pal.ink_secondary, pal.ink_primary, hover_t)
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
        paint_icon_animated(
            painter,
            icon_rect,
            response.id,
            icon,
            IconVisualState {
                active,
                hovered: enabled && response.hovered(),
                down: enabled && response.is_pointer_button_down_on(),
                value: None,
            },
            ink,
        );
    }

    if enabled && !tooltip.is_empty() {
        let clean = strip_shortcut_when_no_alt(ui.ctx(), tooltip);
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(clean)
    } else {
        response
    }
}

/// Keep the separator narrow enough for the compact reading controls.
pub fn subtle_v_sep(ui: &mut Ui, pal: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 18.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let x = rect.center().x.round() + 0.5;
        ui.painter().line_segment(
            [Pos2::new(x, rect.top() + 1.0), Pos2::new(x, rect.bottom() - 1.0)],
            Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair),
        );
    }
}

/// Ultra-subtle horizontal spacing separator (used sparingly inside menus & card rows).
pub fn hairline_h(ui: &mut Ui, pal: &ThemePalette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 9.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let y = rect.center().y.round() + 0.5;
        ui.painter().line_segment(
            [Pos2::new(rect.left() + 8.0, y), Pos2::new(rect.right() - 8.0, y)],
            Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair),
        );
    }
}

/// Clean thin checkmark for dropdown/popover menus (drawn in decorative accent color).
pub fn paint_thin_checkmark(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.line(
        vec![
            Pos2::new(center.x - 5.0, center.y + 0.2),
            Pos2::new(center.x - 1.3, center.y + 3.8),
            Pos2::new(center.x + 5.4, center.y - 3.6),
        ],
        Stroke::new(1.6, color),
    );
}

/// TocoReader monochrome toucan master geometry (512×512 viewBox, subtle narrow beak slit).
const TOCO_PLUMAGE_PATH: &str = "M199 63C98 82 32 164 32 262C32 374 122 464 235 464C293 464 349 440 387 399Q391 394 384 396C370 400 355 402 339 402C308 402 287 394 247 377C148 335 88 284 88 216C88 162 125 117 174 100Q181 79 199 63Z";
const TOCO_BILL_PATH: &str = "M237 246C221 240 210 230 203 220C257 162 365 143 438 186C375 141 258 143 195 205C184 184 179 161 179 139C179 79 233 48 299 48C398 48 480 123 480 209C480 216 479 222 477 227Q476 231 472 228C451 209 406 197 368 197C313 197 265 218 237 246Z";
const TOCO_APP_ICON_PNG: &[u8] = include_bytes!("../assets/toco-color-128.png");

fn render_brand_mark_pixmap(hi: u16) -> Pixmap {
    let s = hi as f64 / 512.0;
    let tf = Affine::scale(s);
    let mut ctx = RenderContext::new(hi, hi);
    ctx.set_paint(WHITE);
    ctx.set_transform(tf);
    if let Ok(plumage) = BezPath::from_svg(TOCO_PLUMAGE_PATH) {
        ctx.fill_path(&plumage);
    }
    ctx.fill_path(&Circle::new((147.0, 174.0), 17.0).to_path(0.1));
    if let Ok(bill) = BezPath::from_svg(TOCO_BILL_PATH) {
        ctx.fill_path(&bill);
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(hi, hi);
    let mut resources = Resources::default();
    ctx.render(&mut pixmap, &mut resources);
    pixmap
}

fn rasterize_brand_mark(size_px: u16) -> ColorImage {
    let ss: u16 = if size_px <= 64 { 4 } else { 2 };
    let hi = size_px.saturating_mul(ss);
    let pixmap = render_brand_mark_pixmap(hi);
    downsample_white_mask(&pixmap, size_px, ss)
}

/// Build the official colorful TocoReader window/taskbar icon directly from `assets/toco-color-128.png`.
pub fn build_app_window_icon() -> egui::IconData {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(TOCO_APP_ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    if let Ok(mut reader) = decoder.read_info() {
        let buf_len = reader.output_buffer_size().unwrap_or(128 * 128 * 4);
        let mut buf = vec![0u8; buf_len];
        if let Ok(info) = reader.next_frame(&mut buf) {
            let w = info.width;
            let h = info.height;
            let bytes = &buf[..info.buffer_size()];
            let rgba = match info.color_type {
                png::ColorType::Rgba => bytes.to_vec(),
                png::ColorType::Rgb => {
                    let mut out = Vec::with_capacity((w * h * 4) as usize);
                    for c in bytes.chunks_exact(3) {
                        out.extend_from_slice(&[c[0], c[1], c[2], 255]);
                    }
                    out
                }
                _ => vec![0u8; (w * h * 4) as usize],
            };
            return egui::IconData {
                rgba,
                width: w,
                height: h,
            };
        }
    }
    let pix = render_brand_mark_pixmap(128);
    let mut rgba = Vec::with_capacity(128 * 128 * 4);
    for px in pix.data() {
        rgba.extend_from_slice(&[px.r, px.g, px.b, px.a]);
    }
    egui::IconData {
        rgba,
        width: 128,
        height: 128,
    }
}

/// Encode the monochrome white `BrandMark` glyph at `size_px` as an RGBA8 PNG for card watermarking.
pub fn build_monochrome_brand_png(size_px: u16) -> Vec<u8> {
    let img = rasterize_brand_mark(size_px);
    let mut raw = Vec::with_capacity(img.pixels.len() * 4);
    for px in &img.pixels {
        raw.extend_from_slice(&[255, 255, 255, px.a()]);
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, size_px as u32, size_px as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    if let Ok(mut w) = enc.write_header() {
        let _ = w.write_image_data(&raw);
    }
    out
}

/// Paint an icon at exact 1:1 physical pixel resolution & snapped pixel alignment tinted with `color`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let ctx = painter.ctx();
    let (snapped, phys_px) = snap_icon_rect(rect, ctx.pixels_per_point());
    let tex = get_or_load_icon_texture(ctx, icon, phys_px);
    let tint = if icon.is_filled_active() {
        optical_filled_tint(color, 1.0)
    } else {
        color
    };
    painter.image(
        tex.id(),
        snapped,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
}

#[derive(Clone, Default)]
struct SvgPathCache {
    textures: HashMap<(String, u16, u16), TextureHandle>,
}

fn rasterize_path_d(path_d: &str, stroke_w: f64, size_px: u16) -> ColorImage {
    let ss: u16 = if size_px <= 48 { 4 } else { 2 };
    let hi = size_px.saturating_mul(ss);
    let scale = hi as f64 / 24.0;
    let mut ctx = RenderContext::new(hi, hi);
    ctx.set_paint(WHITE);
    ctx.set_stroke(
        KStroke::new(stroke_w)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
    );
    ctx.set_transform(Affine::scale(scale));
    if let Ok(path) = BezPath::from_svg(path_d) {
        ctx.stroke_path(&path);
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(hi, hi);
    let mut resources = Resources::default();
    ctx.render(&mut pixmap, &mut resources);
    downsample_white_mask(&pixmap, size_px, ss)
}

/// Paint any 24×24 SVG `d` path string (e.g. from `category_catalog`) at exact 1:1 physical pixel resolution.
pub fn paint_svg_path(
    painter: &egui::Painter,
    rect: Rect,
    cache_key: &str,
    path_d: &str,
    stroke_w: f32,
    color: Color32,
) {
    let ctx = painter.ctx();
    let (snapped, phys_px) = snap_icon_rect(rect, ctx.pixels_per_point());
    let stroke_bucket = (stroke_w * 20.0).round() as u16;
    let key = (cache_key.to_owned(), stroke_bucket, phys_px);
    let existing = ctx.data_mut(|d| {
        d.get_temp::<SvgPathCache>(Id::new("tocoreader_svg_path_cache"))
            .and_then(|c| c.textures.get(&key).cloned())
    });
    let tex = if let Some(t) = existing {
        t
    } else {
        let img = rasterize_path_d(path_d, stroke_w as f64, phys_px);
        let t = ctx.load_texture(
            format!("tocoreader_cat_icon_{cache_key}_{stroke_bucket}_{phys_px}"),
            img,
            TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<SvgPathCache>(Id::new("tocoreader_svg_path_cache"));
            if cache.textures.len() > 512 {
                cache.textures.clear();
            }
            cache.textures.insert(key, t.clone());
        });
        t
    };
    painter.image(
        tex.id(),
        snapped,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        color,
    );
}

pub fn paint_category_icon(
    painter: &egui::Painter,
    rect: Rect,
    icon_key: &str,
    stroke_w: f32,
    color: Color32,
) {
    let def = crate::category_catalog::find_icon(icon_key);
    paint_svg_path(painter, rect, def.key, def.path_d, stroke_w, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(icon: Icon, size: u16) -> Vec<u8> {
        let image = if icon == Icon::BrandMark {
            rasterize_brand_mark(size)
        } else {
            rasterize_svg_icon(icon.svg_source(), size)
        };
        image.pixels.iter().map(|p| p.a()).collect()
    }

    #[test]
    fn all_icons_render_in_the_app_at_toolbar_sizes() {
        for &icon in Icon::ALL {
            for tag in icon.svg_source().split("<path").skip(1) {
                let d = attr_value(tag.split('>').next().unwrap(), "d").unwrap();
                assert!(BezPath::from_svg(d).is_ok(), "invalid path in {icon:?}");
            }
            for size in [14, 16, 18, 24, 36] {
                let alpha = mask(icon, size);
                assert!(alpha.iter().any(|&a| a > 100), "empty {icon:?} at {size}");
            }
        }
    }

    #[test]
    fn related_commands_and_toggle_states_have_distinct_masks() {
        use Icon::*;
        let groups: &[&[Icon]] = &[
            &[Search, FindClose, ZoomIn, ZoomOut],
            &[Document, SinglePage, TwoPage, SplitView, CloseSplit, FitPage],
            &[Undo, Redo, RotateCcw, RotateCw, ReopenTab],
            &[Open, FolderOpen, NewCategory, NewAndAssign, Categorize, Uncategorize],
            &[NewTab, NewCategory, NewTag, NewNote, InsertPages, ImportPdf, AddLibrary],
            &[SaveNotes, SaveCard, CopyCard, ExportNotes, SavePdfAs, EmbedPdf, ExtractPages],
            &[Bookmark, AddBookmark, RemoveBookmark],
            &[Pin, Pinned, Unpin],
            &[MarkupToggle, MarkupActive],
            &[Pages, PagesActive],
            &[Sidebar, SidebarCollapse],
            &[Snapshot, ExitSnapshot],
            &[Crop, RestoreMargins],
            &[ResultsExpand, ResultsCollapse],
        ];
        for group in groups {
            let mut seen = std::collections::HashSet::new();
            for &icon in *group {
                assert!(seen.insert(mask(icon, 16)), "duplicate {icon:?} in {group:?}");
            }
        }
    }

    #[test]
    fn category_shapes_are_unique_and_stay_inside_the_grid() {
        let mut seen = std::collections::HashSet::new();
        for item in &crate::category_catalog::ICONS {
            let path = BezPath::from_svg(item.path_d).expect(item.key);
            let b = path.bounding_box();
            assert!(b.x0 >= 1. && b.y0 >= 1. && b.x1 <= 23. && b.y1 <= 23.,
                "clipped {} {b:?}", item.key);
            let image = rasterize_path_d(item.path_d, 1.85, 16);
            let alpha: Vec<_> = image.pixels.iter().map(|p| p.a()).collect();
            assert!(alpha.iter().any(|&a| a > 100), "empty {}", item.key);
            assert!(seen.insert(alpha), "duplicate {}", item.key);
        }
    }
}
