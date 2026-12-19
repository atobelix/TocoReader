use crate::annotations::NormRect;
use crate::settings::{AppTheme, PaperTone};
use eframe::egui::style::{ScrollAnimation, ScrollStyle};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Shadow, Stroke,
    Theme, ThemePreference, Visuals,
};
use std::sync::Arc;

pub const TITLEBAR_HEIGHT: f32 = 40.0;
pub const TOOLBAR_HEIGHT: f32 = 48.0;
pub const SIDEBAR_WIDTH: f32 = 256.0;

pub const BUTTON_SIZE: f32 = 32.0;
pub const ICON_SIZE: f32 = 18.0;
/// Unified 6-tier design radius token system (strictly concentric, zero arbitrary magic numbers):
/// - `MICRO_RADIUS` (4px): Mini paper previews, text highlight/selection rects, tiny chips & close dots
/// - `CONTROL_RADIUS` (10px): Toolbar/sidebar buttons, inputs, and interactive cards
/// - `POPOVER_ITEM_RADIUS` (12px): Concentric inner rows inside 20px popovers & 26px modals
/// - `PILL_RADIUS` (18px): Full-pill modal action buttons, dropdown pills & floating toasts
/// - `POPOVER_RADIUS` (20px): Popovers, dropdown menus, floating bars, and cover cards
/// - `MODAL_RADIUS` (26px): Modal dialog shells (Category Editor, Global Search, Settings, Prompts)
pub const MICRO_RADIUS: CornerRadius = CornerRadius::same(4);
pub const CONTROL_RADIUS: CornerRadius = CornerRadius::same(10);
pub const POPOVER_ITEM_RADIUS: CornerRadius = CornerRadius::same(12);
pub const POPOVER_RADIUS: CornerRadius = CornerRadius::same(20);
pub const MODAL_RADIUS: CornerRadius = CornerRadius::same(26);
pub const PILL_RADIUS: CornerRadius = CornerRadius::same(18);
pub const HAIRLINE_WIDTH: f32 = 0.6;
pub const GAP: f32 = 4.0;

pub fn heading(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("TocoReader Heading".into()))
}

pub fn body() -> egui::FontId {
    egui::FontId::proportional(14.0)
}

pub fn caption() -> egui::FontId {
    egui::FontId::proportional(12.0)
}

/// Dedicated tabular-numeral sans font family (proportional UI aesthetic + strictly fixed-width digits 0-9)
/// so page counters, zoom percentages, search hit counts, and outline/bookmark page numbers NEVER jitter.
pub fn tabular(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("TocoReader Tabular".into()))
}

pub fn tabular_body() -> egui::FontId {
    tabular(14.0)
}

pub fn tabular_caption() -> egui::FontId {
    tabular(12.0)
}

/// Clean proportional sans font (`Noto Sans`) for keyboard shortcuts & metadata tags (never coding monospace).
pub fn shortcut_font() -> egui::FontId {
    egui::FontId::proportional(11.5)
}

/// Descriptor for an editorial font family selectable in Reading Mode (`Aa`).
#[derive(Clone, Debug)]
pub struct ReadingFontChoice {
    pub id: String,
    pub label_zh: String,
    pub label_en: String,
}

static READING_FONTS: std::sync::OnceLock<Vec<ReadingFontChoice>> = std::sync::OnceLock::new();

pub fn available_reading_fonts() -> &'static [ReadingFontChoice] {
    READING_FONTS.get().map(Vec::as_slice).unwrap_or(&[])
}

/// Editorial font helper for Reading Mode (supports custom named family, serif, or sans).
#[allow(dead_code)]
pub fn reading_font(size: f32, serif: bool, bold: bool) -> egui::FontId {
    reading_font_named(size, if serif { "serif" } else { "sans" }, bold)
}

pub fn reading_font_named(size: f32, family_id: &str, bold: bool) -> egui::FontId {
    match family_id {
        "" | "sans" => {
            if bold {
                heading(size)
            } else {
                egui::FontId::proportional(size)
            }
        }
        "serif" => egui::FontId::new(size, FontFamily::Name("TocoReader Serif".into())),
        "mono" => egui::FontId::monospace(size),
        custom => {
            if available_reading_fonts().iter().any(|f| f.id == custom) {
                egui::FontId::new(size, FontFamily::Name(format!("TocoRead:{custom}").into()))
            } else if bold {
                heading(size)
            } else {
                egui::FontId::proportional(size)
            }
        }
    }
}

pub const MIN_ZOOM: f32 = 0.15;
pub const MAX_ZOOM: f32 = 20.0; // 2000% vector-sharp zoom via viewport region rendering

pub const WIN_CLOSE_HOVER: Color32 = Color32::from_rgb(220, 66, 74);
pub const SEARCH_MATCH_FILL: Color32 = Color32::from_rgba_premultiplied(88, 71, 26, 92);
pub const SEARCH_CURRENT_FILL: Color32 = Color32::from_rgba_premultiplied(129, 69, 19, 138);

/// Surfaces remain pure neutral grayscale (R==G==B) for calm visual clarity,
/// while interactive accents (switches, checkmarks, active selections, badges)
/// carry a refined, understated modern blue hue.
#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub dark: bool,
    /// Window background behind the tabs.
    pub bg_titlebar: Color32,
    /// Active tab, reading controls and navigation rail.
    pub bg_surface: Color32,
    /// Left expandable sidebar drawer.
    pub bg_sidebar: Color32,
    /// Settings left navigation column.
    pub bg_modal_nav: Color32,
    /// Soft recessed tonal pill: inputs, segmented tracks, inactive badges.
    pub bg_subtle: Color32,
    /// Card tonal fill inside sidebars, modals & new-tab cards.
    pub bg_card: Color32,
    /// Deep serene reading canvas background.
    pub bg_canvas: Color32,
    /// Input field tonal fill (no border unless focused).
    pub bg_input: Color32,
    /// Floating modal / card popover surface.
    pub bg_popover: Color32,
    /// Elevated expanded menu / dropdown surface (brightest chrome tier in Dark mode for clear separation).
    pub bg_dropdown: Color32,
    /// Keep the original surface values for the home and settings controls.
    pub bg_home_action: Color32,
    #[allow(dead_code)]
    pub bg_search: Color32,
    #[allow(dead_code)]
    pub bg_settings_search: Color32,
    #[allow(dead_code)]
    pub bg_settings_control: Color32,
    pub bg_settings_selected: Color32,
    pub bg_switch_off: Color32,

    /// Temporary interaction feedback.
    pub hover_gray: Color32,
    pub active_gray: Color32,

    /// Separators and window edges.
    pub line_hair: Color32,
    pub line_tab: Color32,
    pub line_strong: Color32,
    /// Subtle darker border for elevated dropdowns & expanded popovers so panels read as floating rather than recessed.
    pub dropdown_border: Color32,
    pub line_window: Color32,

    pub ink_primary: Color32,
    pub ink_secondary: Color32,
    pub ink_muted: Color32,
    pub accent_ink: Color32,
    pub brand_accent: Color32,
    pub brand_accent_soft: Color32,
    /// Muted inactive blue fill/text for disabled primary action pills (e.g. Create before naming).
    pub brand_accent_disabled_bg: Color32,
    pub brand_accent_disabled_fg: Color32,
    /// Mid-gray so the selection stays visible on either light or inverted paper.
    pub selection_fill: Color32,

    pub scroll_track: Color32,
    pub scroll_thumb: Color32,
    pub scroll_thumb_hover: Color32,
    pub scroll_thumb_active: Color32,

    pub modal_backdrop: Color32,
    pub popover_shadow: Shadow,
    pub page_shadow: Shadow,
    pub on_accent: Color32,
}

impl ThemePalette {
    pub fn for_theme(theme: AppTheme) -> Self {
        match theme {
            AppTheme::Light => Self {
                dark: false,
                bg_titlebar: Color32::from_gray(243),
                bg_surface: Color32::from_gray(255),
                bg_sidebar: Color32::from_gray(247),
                bg_modal_nav: Color32::from_gray(247),
                bg_subtle: Color32::from_gray(240),
                bg_card: Color32::from_gray(247),
                bg_canvas: Color32::from_gray(247),
                bg_input: Color32::from_gray(243),
                bg_popover: Color32::from_gray(255),
                bg_dropdown: Color32::from_gray(255),
                bg_home_action: Color32::from_gray(243),
                bg_search: Color32::from_gray(255),
                bg_settings_search: Color32::from_gray(255),
                bg_settings_control: Color32::from_gray(255),
                bg_settings_selected: Color32::from_gray(236),
                bg_switch_off: Color32::from_gray(224),

                hover_gray: Color32::from_black_alpha(8),
                active_gray: Color32::from_black_alpha(12),

                line_hair: Color32::from_black_alpha(6),
                line_tab: Color32::from_black_alpha(9),
                line_strong: Color32::from_black_alpha(16),
                dropdown_border: Color32::from_black_alpha(16),
                line_window: Color32::from_gray(228),

                ink_primary: Color32::from_gray(20),
                ink_secondary: Color32::from_gray(104),
                ink_muted: Color32::from_gray(146),
                accent_ink: Color32::from_rgb(34, 104, 218),
                brand_accent: Color32::from_rgb(37, 114, 232),
                brand_accent_soft: Color32::from_rgba_unmultiplied(37, 114, 232, 22),
                brand_accent_disabled_bg: Color32::from_rgb(214, 231, 250),
                brand_accent_disabled_fg: Color32::from_rgb(104, 152, 212),
                selection_fill: Color32::from_rgba_unmultiplied(45, 132, 232, 58),

                scroll_track: Color32::from_gray(247),
                scroll_thumb: Color32::from_black_alpha(52),
                scroll_thumb_hover: Color32::from_black_alpha(84),
                scroll_thumb_active: Color32::from_black_alpha(116),

                modal_backdrop: Color32::from_black_alpha(42),
                on_accent: Color32::WHITE,
                popover_shadow: Shadow {
                    offset: [0, 6],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_black_alpha(10),
                },
                page_shadow: Shadow {
                    offset: [0, 2],
                    blur: 6,
                    spread: 0,
                    color: Color32::from_black_alpha(12),
                },
            },
            AppTheme::Dark => Self {
                dark: true,
                // Breathable lifted dark chrome & expanded panels above 95% dark canvas (#0D0D0D) & 91% dark paper (#171717)
                bg_titlebar: Color32::from_gray(30),
                bg_surface: Color32::from_gray(44),
                bg_sidebar: Color32::from_gray(45),
                bg_modal_nav: Color32::from_gray(44),
                bg_subtle: Color32::from_gray(64),
                bg_card: Color32::from_gray(56),
                bg_canvas: Color32::from_gray(13),
                bg_input: Color32::from_gray(60),
                bg_popover: Color32::from_gray(54),
                bg_dropdown: Color32::from_gray(72),
                bg_home_action: Color32::from_gray(58),
                bg_search: Color32::from_gray(56),
                bg_settings_search: Color32::from_gray(56),
                bg_settings_control: Color32::from_gray(60),
                bg_settings_selected: Color32::from_gray(60),
                bg_switch_off: Color32::from_gray(72),

                hover_gray: Color32::from_white_alpha(10),
                active_gray: Color32::from_white_alpha(15),

                line_hair: Color32::from_white_alpha(8),
                line_tab: Color32::from_white_alpha(11),
                line_strong: Color32::from_white_alpha(18),
                dropdown_border: Color32::from_gray(62),
                line_window: Color32::from_gray(54),

                ink_primary: Color32::from_gray(248),
                ink_secondary: Color32::from_gray(174),
                ink_muted: Color32::from_gray(128),
                accent_ink: Color32::from_rgb(104, 168, 255),
                brand_accent: Color32::from_rgb(76, 148, 250),
                brand_accent_soft: Color32::from_rgba_unmultiplied(76, 148, 250, 34),
                brand_accent_disabled_bg: Color32::from_rgb(38, 66, 102),
                brand_accent_disabled_fg: Color32::from_rgb(122, 166, 224),
                selection_fill: Color32::from_rgba_unmultiplied(76, 148, 250, 82),

                scroll_track: Color32::from_gray(13),
                scroll_thumb: Color32::from_white_alpha(61),
                scroll_thumb_hover: Color32::from_white_alpha(99),
                scroll_thumb_active: Color32::from_white_alpha(140),

                modal_backdrop: Color32::from_black_alpha(132),
                on_accent: Color32::WHITE,
                popover_shadow: Shadow {
                    offset: [0, 8],
                    blur: 30,
                    spread: 0,
                    color: Color32::from_black_alpha(38),
                },
                page_shadow: Shadow {
                    offset: [0, 2],
                    blur: 6,
                    spread: 0,
                    color: Color32::from_black_alpha(44),
                },
            },
        }
    }
}

/// Smooth cubic ease-out curve for micro-animations.
pub fn ease_out_cubic(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    1.0 - (1.0 - c).powi(3)
}

/// Scale alpha of any `Color32` smoothly without premultiplication overflow.
pub fn with_alpha_factor(color: Color32, factor: f32) -> Color32 {
    color.gamma_multiply(factor.clamp(0.0, 1.0))
}

/// Linearly blend two `Color32` values by `t` in `[0.0, 1.0]`.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn page_paper_fill(tone: PaperTone) -> Color32 {
    match tone {
        PaperTone::PureWhite => Color32::from_rgb(255, 255, 255),
        PaperTone::WarmPaper => Color32::from_rgb(250, 246, 238),
        PaperTone::SoftGray => Color32::from_rgb(245, 245, 245),
        // 91% dark paper background (#171717) sitting cleanly above 95% dark canvas (#0D0D0D)
        PaperTone::NightInvert => Color32::from_rgb(23, 23, 23),
    }
}

fn dark_achromatic_lut() -> &'static [u8; 256] {
    static LUT: std::sync::OnceLock<[u8; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [23u8; 256];
        for (inv, slot) in table.iter_mut().enumerate() {
            if inv == 0 {
                *slot = 23;
            } else {
                // Smooth fringe-controlled curve: keeps low-coverage AA edges tight (zero fuzzy halo/"毛边感")
                // while lifting mid-to-solid strokes brightly and crisply up to #F6F6F6 on #171717.
                let x = inv as f32 / 255.0;
                let fringe = (x / 0.14).clamp(0.0, 1.0);
                let toe = fringe * fringe * (3.0 - 2.0 * fringe);
                let lifted = x.powf(0.74);
                let t = x * (1.0 - toe) + lifted * toe;
                *slot = (23.0 + t * 223.0).round().clamp(23.0, 246.0) as u8;
            }
        }
        table
    })
}

/// Convert RGB in `[0.0, 1.0]` -> HSL `(h in 0..6, s, l)` and back, preserving authentic hue while
/// mapping black/white cleanly for dark mode (91% dark paper `#171717` + bright crisp `#FAFAFA` text).
#[inline]
fn smart_dark_pixel(r8: u8, g8: u8, b8: u8) -> [u8; 3] {
    let max8 = r8.max(g8).max(b8);
    let min8 = r8.min(g8).min(b8);
    let chroma8 = max8 - min8;

    // Fast path for achromatic text/paper/gray vectors (~95% of PDF pixels)
    if chroma8 <= 5 {
        let avg = ((r8 as u16 + g8 as u16 + b8 as u16) / 3) as usize;
        let v = dark_achromatic_lut()[255 - avg];
        return [v, v, v];
    }

    let r = r8 as f32 / 255.0;
    let g = g8 as f32 / 255.0;
    let b = b8 as f32 / 255.0;
    let max_c = max8 as f32 / 255.0;
    let min_c = min8 as f32 / 255.0;
    let d = (max_c - min_c).max(1e-6);
    let l = 0.5 * (max_c + min_c);
    let s = if l > 0.5 {
        d / (2.0 - max_c - min_c).max(1e-6)
    } else {
        d / (max_c + min_c).max(1e-6)
    };

    let h = if (max_c - r).abs() < 1e-6 {
        let mut hh = (g - b) / d;
        if g < b {
            hh += 6.0;
        }
        hh
    } else if (max_c - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };

    // Invert lightness into [0.090 (#171717), 0.96 (#F5F5F5)] while keeping authentic hue!
    let l_inv = 0.090 + (1.0 - l).powf(0.75) * (0.96 - 0.090);

    // Lift low-contrast colored text/links cleanly above #171717 paper
    let fg_weight = if l < 0.86 {
        ((d - 0.10) / 0.22).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let l_new = l_inv.max(0.090 + fg_weight * (0.64 - 0.090)).clamp(0.090, 0.96);
    let s_new = (s * 0.92).clamp(0.0, 0.94);

    // HSL -> RGB
    let c = (1.0 - (2.0 * l_new - 1.0).abs()) * s_new;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = l_new - c * 0.5;
    let (rr, gg, bb) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((rr + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((gg + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((bb + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Semantic smart paper-tone pipeline:
/// - Light/Warm/SoftGray: clean paper tinting
/// - NightInvert (Smart Dark Mode): preserves embedded raster images/photos in their true colors,
///   inverts black/white text cleanly to `#E4E4E4` on `#222222`, and preserves chromatic hue & contrast
///   for colored links, headings, and vector graphics.
pub fn apply_paper_tone_pixels_smart(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    tex_norm: NormRect,
    image_rects: &[NormRect],
    tone: PaperTone,
) {
    match tone {
        PaperTone::PureWhite => {}
        PaperTone::WarmPaper => {
            for px in rgba.chunks_exact_mut(4) {
                px[0] = ((px[0] as u16 * 250) / 255) as u8;
                px[1] = ((px[1] as u16 * 246) / 255) as u8;
                px[2] = ((px[2] as u16 * 238) / 255) as u8;
            }
        }
        PaperTone::SoftGray => {
            for px in rgba.chunks_exact_mut(4) {
                px[0] = ((px[0] as u16 * 245) / 255) as u8;
                px[1] = ((px[1] as u16 * 245) / 255) as u8;
                px[2] = ((px[2] as u16 * 245) / 255) as u8;
            }
        }
        PaperTone::NightInvert => {
            if w == 0 || h == 0 || rgba.len() != w * h * 4 {
                return;
            }
            let span_x = (tex_norm.x1 - tex_norm.x0).max(1e-6);
            let span_y = (tex_norm.y1 - tex_norm.y0).max(1e-6);

            // Inspect each embedded raster image box: preserve true photographs & colorful figures
            // in original colors, while blending white-background logos / monochrome diagrams seamlessly
            // into dark paper (so white-box journal mastheads & formulas never leave harsh white rectangles).
            let mut preserve_boxes: Vec<(usize, usize, usize, usize)> = Vec::new();
            for &r in image_rects {
                if r.width() * r.height() >= 0.82 {
                    continue;
                }
                if r.x1 <= tex_norm.x0
                    || r.x0 >= tex_norm.x1
                    || r.y1 <= tex_norm.y0
                    || r.y0 >= tex_norm.y1
                {
                    continue;
                }
                let x0 = (((r.x0 - tex_norm.x0) / span_x) * w as f32)
                    .floor()
                    .clamp(0.0, w as f32) as usize;
                let x1 = (((r.x1 - tex_norm.x0) / span_x) * w as f32)
                    .ceil()
                    .clamp(0.0, w as f32) as usize;
                let y0 = (((r.y0 - tex_norm.y0) / span_y) * h as f32)
                    .floor()
                    .clamp(0.0, h as f32) as usize;
                let y1 = (((r.y1 - tex_norm.y0) / span_y) * h as f32)
                    .ceil()
                    .clamp(0.0, h as f32) as usize;
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }

                // Sample border & interior quickly to distinguish photos/figures from white-bg text logos
                let bw = x1 - x0;
                let bh = y1 - y0;
                let step_x = (bw / 32).max(1);
                let step_y = (bh / 32).max(1);
                let mut border_total = 0u32;
                let mut border_white = 0u32;
                let mut total_samp = 0u32;
                let mut colorful_samp = 0u32;
                let mut white_samp = 0u32;

                let mut y = y0;
                while y < y1 {
                    let is_y_edge = y < y0 + 2 || y + 2 >= y1;
                    let row = y * w;
                    let mut x = x0;
                    while x < x1 {
                        let idx = (row + x) * 4;
                        let cr = rgba[idx];
                        let cg = rgba[idx + 1];
                        let cb = rgba[idx + 2];
                        let is_white = cr > 244 && cg > 244 && cb > 244;
                        let chroma = cr.max(cg).max(cb) - cr.min(cg).min(cb);

                        total_samp += 1;
                        if is_white {
                            white_samp += 1;
                        }
                        if chroma > 28 {
                            colorful_samp += 1;
                        }
                        if is_y_edge || x < x0 + 2 || x + 2 >= x1 {
                            border_total += 1;
                            if is_white {
                                border_white += 1;
                            }
                        }
                        x += step_x;
                    }
                    y += step_y;
                }

                let border_white_ratio = if border_total > 0 {
                    border_white as f32 / border_total as f32
                } else {
                    0.0
                };
                let colorful_ratio = if total_samp > 0 {
                    colorful_samp as f32 / total_samp as f32
                } else {
                    0.0
                };
                let white_ratio = if total_samp > 0 {
                    white_samp as f32 / total_samp as f32
                } else {
                    0.0
                };

                // White-background text logos / tightly-cropped mastheads / monochrome diagrams -> adapt cleanly
                // into dark paper (preserving hue of any colored letters/accents);
                // Real photographs, satellite maps, and rich colorful figures -> preserve 100% original colors.
                let is_white_bg_logo = (white_ratio > 0.26 && colorful_ratio < 0.22)
                    || (border_white_ratio > 0.50 && white_ratio > 0.38 && colorful_ratio < 0.32);
                if !is_white_bg_logo {
                    preserve_boxes.push((x0, y0, x1, y1));
                }
            }

            if preserve_boxes.is_empty() {
                for px in rgba.chunks_exact_mut(4) {
                    let [nr, ng, nb] = smart_dark_pixel(px[0], px[1], px[2]);
                    px[0] = nr;
                    px[1] = ng;
                    px[2] = nb;
                }
            } else {
                // Scanline interval skipping: sort & merge active photo X-intervals per row so every
                // non-photo run transforms in a tight contiguous loop with zero per-pixel box scans.
                let mut row_spans: Vec<(usize, usize)> = Vec::with_capacity(preserve_boxes.len());
                for y in 0..h {
                    row_spans.clear();
                    for &(x0, y0, x1, y1) in &preserve_boxes {
                        if y >= y0 && y < y1 {
                            row_spans.push((x0, x1));
                        }
                    }
                    let row_start = y * w * 4;
                    if row_spans.is_empty() {
                        let row_slice = &mut rgba[row_start..row_start + w * 4];
                        for px in row_slice.chunks_exact_mut(4) {
                            let [nr, ng, nb] = smart_dark_pixel(px[0], px[1], px[2]);
                            px[0] = nr;
                            px[1] = ng;
                            px[2] = nb;
                        }
                        continue;
                    }
                    row_spans.sort_unstable_by_key(|&(x0, _)| x0);
                    let mut cursor = 0usize;
                    for (sx0, sx1) in row_spans.iter().copied() {
                        let seg_end = sx0.min(w);
                        if seg_end > cursor {
                            let seg = &mut rgba[row_start + cursor * 4..row_start + seg_end * 4];
                            for px in seg.chunks_exact_mut(4) {
                                let [nr, ng, nb] = smart_dark_pixel(px[0], px[1], px[2]);
                                px[0] = nr;
                                px[1] = ng;
                                px[2] = nb;
                            }
                        }
                        cursor = cursor.max(sx1.min(w));
                    }
                    if cursor < w {
                        let seg = &mut rgba[row_start + cursor * 4..row_start + w * 4];
                        for px in seg.chunks_exact_mut(4) {
                            let [nr, ng, nb] = smart_dark_pixel(px[0], px[1], px[2]);
                            px[0] = nr;
                            px[1] = ng;
                            px[2] = nb;
                        }
                    }
                }
            }
        }
    }
}

/// Sample median RGB background colors along the 4 edges of a rendered page bitmap:
/// returns `[Right, Bottom, Left, Top]`. Median filtering rejects stray glyphs/borders cleanly.
pub fn sample_edge_bg_colors(rgba: &[u8], width: usize, height: usize) -> [Color32; 4] {
    let fallback = Color32::WHITE;
    if width < 4 || height < 4 || rgba.len() < width * height * 4 {
        return [fallback; 4];
    }
    let median_channel = |mut vals: Vec<u8>| -> u8 {
        if vals.is_empty() {
            return 255;
        }
        vals.sort_unstable();
        vals[vals.len() / 2]
    };
    let sample_strip = |coords: Vec<(usize, usize)>| -> Color32 {
        let mut rs = Vec::with_capacity(coords.len());
        let mut gs = Vec::with_capacity(coords.len());
        let mut bs = Vec::with_capacity(coords.len());
        for (x, y) in coords {
            let idx = (y * width + x) * 4;
            if rgba[idx + 3] > 200 {
                rs.push(rgba[idx]);
                gs.push(rgba[idx + 1]);
                bs.push(rgba[idx + 2]);
            }
        }
        if rs.is_empty() {
            fallback
        } else {
            Color32::from_rgb(median_channel(rs), median_channel(gs), median_channel(bs))
        }
    };

    const SAMPLES: usize = 32;
    let inset_x = (width / 80).clamp(2, 6).min(width - 1);
    let inset_y = (height / 80).clamp(2, 6).min(height - 1);

    let mut right_pts = Vec::with_capacity(SAMPLES);
    let mut left_pts = Vec::with_capacity(SAMPLES);
    let mut top_pts = Vec::with_capacity(SAMPLES);
    let mut bottom_pts = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        let frac = (i as f32 + 0.5) / SAMPLES as f32;
        let sy = ((height as f32 * (0.06 + 0.88 * frac)) as usize).min(height - 1);
        let sx = ((width as f32 * (0.06 + 0.88 * frac)) as usize).min(width - 1);
        right_pts.push((width - 1 - inset_x, sy));
        left_pts.push((inset_x, sy));
        top_pts.push((sx, inset_y));
        bottom_pts.push((sx, height - 1 - inset_y));
    }

    [
        sample_strip(right_pts),
        sample_strip(bottom_pts),
        sample_strip(left_pts),
        sample_strip(top_pts),
    ]
}

// Embedded SIL OFL 1.1 open-source fonts (primary cross-machine typography):
// - Noto Sans Regular & Bold: crisp Latin sans with native fixed-width tabular numerals (0-9 = 1128u)
// - Noto Sans SC Regular (subset OTF): clean, unhinted-friendly Simplified Chinese sans
// - JetBrains Mono Regular: crisp monospace strictly for keyboard shortcuts & hex codes
const BUNDLED_NOTO_SANS_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Regular.ttf");
const BUNDLED_NOTO_SANS_BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");
const BUNDLED_NOTO_SANS_SC_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSansSC-Regular.otf");
const BUNDLED_JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");

/// Configure deterministic cross-machine typography:
/// 1) Bundled SIL OFL open-source fonts are PRIMARY so every machine renders identically without jaggies.
/// 2) Dedicated `TocoReader Tabular` family ensures zero-jitter numeric counters while preserving proportional UI text.
/// 3) System fonts serve only as secondary fallback for rare scripts / extra symbols.
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "bundled_noto_sans".into(),
        Arc::new(FontData::from_static(BUNDLED_NOTO_SANS_REGULAR)),
    );
    fonts.font_data.insert(
        "bundled_noto_sans_bold".into(),
        Arc::new(FontData::from_static(BUNDLED_NOTO_SANS_BOLD)),
    );
    fonts.font_data.insert(
        "bundled_noto_sc".into(),
        Arc::new(FontData::from_static(BUNDLED_NOTO_SANS_SC_REGULAR)),
    );
    fonts.font_data.insert(
        "bundled_jb_mono".into(),
        Arc::new(FontData::from_static(BUNDLED_JETBRAINS_MONO)),
    );

    // Secondary OS fallback fonts for rare CJK Ext / symbols (never override bundled primary fonts)
    let system_fallbacks: &[(&str, &str)] = &[
        ("win_segoe_sym", r"C:\Windows\Fonts\seguisym.ttf"),
        ("win_msyh", r"C:\Windows\Fonts\msyh.ttc"),
        ("mac_pingfang", "/System/Library/Fonts/PingFang.ttc"),
        ("linux_noto_cjk", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        ("linux_dejavu", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
    ];
    let mut sys_installed = Vec::new();
    for (name, path) in system_fallbacks {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert((*name).to_owned(), Arc::new(FontData::from_owned(bytes)));
            sys_installed.push((*name).to_owned());
        }
    }

    // 1) Primary Proportional UI family: Noto Sans (Latin + tabular digits) -> Noto Sans SC (Chinese) -> OS/egui fallbacks
    let mut prop_chain = vec![
        "bundled_noto_sans".to_owned(),
        "bundled_noto_sc".to_owned(),
    ];
    prop_chain.extend(sys_installed.iter().cloned());
    if let Some(orig_prop) = fonts.families.get(&FontFamily::Proportional) {
        prop_chain.extend(orig_prop.iter().cloned());
    }
    fonts
        .families
        .insert(FontFamily::Proportional, prop_chain.clone());

    // 2) Dedicated Tabular Numerals family (`TocoReader Tabular`):
    //    Explicitly starts with Noto Sans Regular (verified 1128-unit fixed-width digits 0-9) + CJK fallback.
    let mut tabular_chain = vec![
        "bundled_noto_sans".to_owned(),
        "bundled_noto_sc".to_owned(),
    ];
    tabular_chain.extend(sys_installed.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("TocoReader Tabular".into()), tabular_chain);

    // 3) Heading family (`TocoReader Heading`): Noto Sans Bold -> Noto Sans SC -> Proportional chain
    let mut heading_chain = vec![
        "bundled_noto_sans_bold".to_owned(),
        "bundled_noto_sc".to_owned(),
    ];
    heading_chain.extend(prop_chain.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("TocoReader Heading".into()), heading_chain);

    // 4) Monospace family (shortcuts & hex inputs): JetBrains Mono -> Noto Sans SC -> original mono
    let mut mono_chain = vec![
        "bundled_jb_mono".to_owned(),
        "bundled_noto_sc".to_owned(),
    ];
    mono_chain.extend(sys_installed.iter().cloned());
    if let Some(orig_mono) = fonts.families.get(&FontFamily::Monospace) {
        mono_chain.extend(orig_mono.iter().cloned());
    }
    fonts.families.insert(FontFamily::Monospace, mono_chain);

    // 5) Editorial Serif family (`TocoReader Serif`) for Reading Mode: probes OS serif fonts cleanly
    let serif_candidates: &[(&str, &str)] = &[
        ("sys_georgia", r"C:\Windows\Fonts\georgia.ttf"),
        ("sys_simsun", r"C:\Windows\Fonts\simsun.ttc"),
        ("mac_songti", "/System/Library/Fonts/Supplemental/Songti.ttc"),
        ("mac_stsong", "/System/Library/Fonts/STSong.ttf"),
        ("linux_noto_serif_cjk", "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc"),
        ("linux_dejavu_serif", "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf"),
    ];
    let mut serif_chain = Vec::new();
    for (name, path) in serif_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert((*name).to_owned(), Arc::new(FontData::from_owned(bytes)));
            serif_chain.push((*name).to_owned());
        }
    }
    serif_chain.extend(prop_chain.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("TocoReader Serif".into()), serif_chain);

    // 6) Optional named Reading Mode editorial fonts (probed once from OS font dirs, zero binary bloat)
    let mut choices = vec![
        ReadingFontChoice {
            id: "sans".into(),
            label_zh: "默认黑体".into(),
            label_en: "Noto Sans".into(),
        },
        ReadingFontChoice {
            id: "serif".into(),
            label_zh: "系统宋体".into(),
            label_en: "System Serif".into(),
        },
    ];
    let local_app_fonts = std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("Microsoft").join("Windows").join("Fonts"));
    let extra_specs: &[(&str, &str, &str, &[&str])] = &[
        (
            "wenkai",
            "霞鹜文楷",
            "LXGW WenKai",
            &[
                r"C:\Windows\Fonts\LXGWWenKai-Regular.ttf",
                r"C:\Windows\Fonts\LXGWWenKaiGB-Regular.ttf",
                "/Library/Fonts/LXGWWenKai-Regular.ttf",
                "/usr/share/fonts/truetype/lxgw-wenkai/LXGWWenKai-Regular.ttf",
            ],
        ),
        (
            "kaiti",
            "楷体",
            "KaiTi",
            &[
                r"C:\Windows\Fonts\simkai.ttf",
                "/System/Library/Fonts/Supplemental/Kaiti.ttc",
                "/System/Library/Fonts/STKaiti.ttc",
            ],
        ),
        (
            "fangsong",
            "仿宋",
            "FangSong",
            &[
                r"C:\Windows\Fonts\simfang.ttf",
                "/System/Library/Fonts/Supplemental/FangSong.ttf",
            ],
        ),
        (
            "source_serif",
            "思源宋体",
            "Source Han Serif",
            &[
                r"C:\Windows\Fonts\SourceHanSerifCN-Regular.otf",
                r"C:\Windows\Fonts\NotoSerifCJKsc-Regular.otf",
                "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
            ],
        ),
    ];
    for &(id, zh, en, paths) in extra_specs {
        let mut loaded_bytes: Option<Vec<u8>> = None;
        for p in paths {
            if let Ok(b) = std::fs::read(p) {
                loaded_bytes = Some(b);
                break;
            }
        }
        // Also check per-user Windows fonts directory (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`)
        if loaded_bytes.is_none()
            && let Some(ref user_dir) = local_app_fonts
        {
            for p in paths {
                if let Some(fname) = std::path::Path::new(p).file_name()
                    && let Ok(b) = std::fs::read(user_dir.join(fname))
                {
                    loaded_bytes = Some(b);
                    break;
                }
            }
        }
        if let Some(bytes) = loaded_bytes {
            let key = format!("read_font_{id}");
            fonts
                .font_data
                .insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
            let mut chain = vec![key];
            chain.extend(prop_chain.iter().cloned());
            fonts
                .families
                .insert(FontFamily::Name(format!("TocoRead:{id}").into()), chain);
            choices.push(ReadingFontChoice {
                id: id.into(),
                label_zh: zh.into(),
                label_en: en.into(),
            });
        }
    }
    let _ = READING_FONTS.set(choices);

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, theme: AppTheme) {
    // Keep UI chrome & floating popovers at constant 1.0x scale; Ctrl+Plus/Minus/0 zoom the PDF only!
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.set_zoom_factor(1.0);
    let pal = ThemePalette::for_theme(theme);

    ctx.set_theme(if pal.dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    });

    let mut visuals = if pal.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.dark_mode = pal.dark;
    visuals.override_text_color = Some(pal.ink_primary);
    visuals.panel_fill = pal.bg_titlebar;
    visuals.window_fill = pal.bg_popover;
    visuals.extreme_bg_color = pal.scroll_track;
    visuals.faint_bg_color = pal.bg_subtle;
    visuals.text_edit_bg_color = Some(pal.bg_input);

    visuals.window_corner_radius = POPOVER_RADIUS;
    visuals.menu_corner_radius = POPOVER_RADIUS;
    visuals.window_shadow = pal.popover_shadow;
    visuals.popup_shadow = pal.popover_shadow;
    visuals.window_stroke = Stroke::new(1.0, pal.line_hair);

    visuals.widgets.noninteractive.corner_radius = MICRO_RADIUS;
    visuals.widgets.noninteractive.bg_fill = pal.bg_surface;
    visuals.widgets.noninteractive.weak_bg_fill = pal.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.ink_primary);

    visuals.widgets.inactive.corner_radius = MICRO_RADIUS;
    visuals.widgets.inactive.bg_fill = pal.scroll_thumb;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.ink_secondary);

    visuals.widgets.hovered.corner_radius = MICRO_RADIUS;
    visuals.widgets.hovered.bg_fill = pal.scroll_thumb_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.bg_subtle;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.ink_primary);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.corner_radius = MICRO_RADIUS;
    visuals.widgets.active.bg_fill = pal.scroll_thumb_active;
    visuals.widgets.active.weak_bg_fill = pal.bg_subtle;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.ink_primary);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.corner_radius = MICRO_RADIUS;
    visuals.widgets.open.bg_fill = pal.bg_subtle;
    visuals.widgets.open.weak_bg_fill = pal.bg_subtle;
    visuals.widgets.open.bg_stroke = Stroke::NONE;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, pal.ink_primary);

    visuals.hyperlink_color = pal.accent_ink;
    visuals.code_bg_color = pal.bg_subtle;
    visuals.text_cursor.stroke.color = pal.accent_ink;
    visuals.selection.bg_fill = pal.selection_fill;
    visuals.selection.stroke = Stroke::new(1.0, with_alpha_factor(pal.accent_ink, 0.72));
    // Crisp text rendering: tuned coverage gamma removes dark-mode bloom ("毛边感"),
    // and disabling subpixel binning keeps Latin + CJK glyphs sharp on integer pixels.
    visuals.text_options.color_transfer_function = if pal.dark {
        egui::epaint::FontColorTransferFunction::Gamma(0.76)
    } else {
        egui::epaint::FontColorTransferFunction::Gamma(0.90)
    };
    visuals.text_options.font_hinting = true;
    visuals.text_options.subpixel_binning = false;
    visuals.text_options.max_texture_side = 4096;
    visuals.button_frame = false;

    let mut scroll = ScrollStyle::solid();
    scroll.floating = false;
    scroll.bar_width = 7.0;
    scroll.handle_min_length = 34.0;
    scroll.bar_inner_margin = 2.0;
    scroll.bar_outer_margin = 4.0;
    scroll.foreground_color = false;
    scroll.content_margin = Margin::ZERO;
    // Completely disable egui's built-in scroll edge fade ("inner shadow")!
    scroll.fade.strength = 0.0;
    scroll.fade.size = 0.0;

    for target_theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(target_theme, |style| {
            style.visuals = visuals.clone();
            for (role, font) in [
                (egui::TextStyle::Body, body()),
                (egui::TextStyle::Button, body()),
                (egui::TextStyle::Small, caption()),
                (egui::TextStyle::Heading, heading(18.0)),
            ] {
                style.text_styles.insert(role, font);
            }
            style.spacing.item_spacing = egui::vec2(GAP, GAP);
            style.spacing.button_padding = egui::vec2(6.0, 4.0);
            style.spacing.window_margin = Margin::symmetric(9, 5);
            style.spacing.scroll = scroll;
            style.scroll_animation = ScrollAnimation::none();
            style.interaction.show_tooltips_only_when_still = false;
            style.interaction.tooltip_delay = 0.22;
            style.interaction.tooltip_grace_time = 0.20;
        });
    }
}
