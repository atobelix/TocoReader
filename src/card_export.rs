//! High-resolution 2x editorial Excerpt Card renderer.
//!
//! Renders a clean, cohesive single-plane (or gallery-framed) editorial card using bundled
//! Noto Sans / Noto Sans SC typography and software-rasterizes the tessellated meshes into a
//! crisp 2x RGBA bitmap ready for live preview, clipboard copy, or PNG export.

use crate::annotations::{smart_clean_copied_text, AnnoColor};
use crate::app::sticky_notes::{
    layout_sticky_markdown, paint_sticky_checkbox, sticky_note_palette,
};
use crate::i18n::ResolvedLang;
use crate::icons::{paint_icon, Icon};
use crate::settings::MarginNoteStyle;
use crate::theme::{
    caption, configure_fonts, tabular_caption, with_alpha_factor, HAIRLINE_WIDTH, MICRO_RADIUS,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, ImageData, Pos2, Rect, Stroke, TextureId, Vec2,
};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardTheme {
    /// Crisp pure white single-surface editorial card (clean neutral default).
    PureWhite,
    /// Subtle warm ivory book-paper surface (single clean plane, no outer mat).
    EditorialPaper,
    /// Deep neutral obsidian night card with soft alabaster typography.
    ObsidianNight,
    /// Ultra-soft pastel stationery wash harmonizing with the annotation color.
    TintedPaper,
}

impl CardTheme {
    pub const ALL: [Self; 4] = [
        Self::PureWhite,
        Self::EditorialPaper,
        Self::ObsidianNight,
        Self::TintedPaper,
    ];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        match (self, lang) {
            (Self::PureWhite, ResolvedLang::EnUs) => "Pure White",
            (Self::PureWhite, ResolvedLang::ZhCn) => "纯白极简",
            (Self::EditorialPaper, ResolvedLang::EnUs) => "Warm Ivory",
            (Self::EditorialPaper, ResolvedLang::ZhCn) => "素雅暖纸",
            (Self::ObsidianNight, ResolvedLang::EnUs) => "Obsidian Night",
            (Self::ObsidianNight, ResolvedLang::ZhCn) => "暗夜黑卡",
            (Self::TintedPaper, ResolvedLang::EnUs) => "Soft Tint",
            (Self::TintedPaper, ResolvedLang::ZhCn) => "淡彩纸笺",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardWidthPreset {
    Compact,
    Standard,
    Wide,
}

impl CardWidthPreset {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Standard, Self::Wide];

    pub fn logical_width(self) -> f32 {
        match self {
            Self::Compact => 380.0,
            Self::Standard => 460.0,
            Self::Wide => 560.0,
        }
    }

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        match (self, lang) {
            (Self::Compact, ResolvedLang::EnUs) => "Compact",
            (Self::Compact, ResolvedLang::ZhCn) => "紧凑",
            (Self::Standard, ResolvedLang::EnUs) => "Standard",
            (Self::Standard, ResolvedLang::ZhCn) => "标准",
            (Self::Wide, ResolvedLang::EnUs) => "Wide",
            (Self::Wide, ResolvedLang::ZhCn) => "宽幅",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExcerptCardSpec {
    pub quote: String,
    pub note: String,
    pub tags: Vec<String>,
    pub doc_title: String,
    pub page_num: usize,
    pub color: AnnoColor,
    #[allow(dead_code)]
    pub style: MarginNoteStyle,
    pub dark_mode: bool,
    #[allow(dead_code)]
    pub lang: ResolvedLang,
    pub theme: CardTheme,
    pub width_preset: CardWidthPreset,
    pub show_quote: bool,
    pub show_note: bool,
    pub show_tags: bool,
    pub show_source: bool,
    pub show_brand: bool,
}

impl ExcerptCardSpec {
    pub fn with_defaults(
        quote: String,
        note: String,
        tags: Vec<String>,
        doc_title: String,
        page_num: usize,
        color: AnnoColor,
        style: MarginNoteStyle,
        dark_mode: bool,
        lang: ResolvedLang,
    ) -> Self {
        Self {
            quote,
            note,
            tags,
            doc_title,
            page_num,
            color,
            style,
            dark_mode,
            lang,
            theme: if dark_mode {
                CardTheme::ObsidianNight
            } else {
                CardTheme::PureWhite
            },
            width_preset: CardWidthPreset::Standard,
            show_quote: true,
            show_note: true,
            show_tags: true,
            show_source: true,
            show_brand: true,
        }
    }
}

struct AtlasTex {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}

fn apply_texture_delta(
    textures: &mut HashMap<TextureId, AtlasTex>,
    delta: &egui::TexturesDelta,
) {
    for (id, img_delta) in &delta.set {
        let (src_w, src_h, src_bytes): (usize, usize, Vec<u8>) = match &img_delta.image {
            ImageData::Color(ci) => {
                let mut buf = Vec::with_capacity(ci.pixels.len() * 4);
                for c in &ci.pixels {
                    buf.extend_from_slice(&c.to_array());
                }
                (ci.size[0], ci.size[1], buf)
            }
        };
        if let Some([ox, oy]) = img_delta.pos {
            if let Some(existing) = textures.get_mut(id) {
                for y in 0..src_h {
                    let dy = oy + y;
                    if dy >= existing.h {
                        break;
                    }
                    let row_w = src_w.min(existing.w.saturating_sub(ox));
                    let dst_off = (dy * existing.w + ox) * 4;
                    let src_off = y * src_w * 4;
                    existing.pixels[dst_off..dst_off + row_w * 4]
                        .copy_from_slice(&src_bytes[src_off..src_off + row_w * 4]);
                }
            }
        } else {
            textures.insert(
                *id,
                AtlasTex {
                    w: src_w,
                    h: src_h,
                    pixels: src_bytes,
                },
            );
        }
    }
    for id in &delta.free {
        textures.remove(id);
    }
}

#[inline]
fn sample_tex_premul(tex: &AtlasTex, u: f32, v: f32) -> [f32; 4] {
    if tex.w == 0 || tex.h == 0 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let fx = (u.clamp(0.0, 1.0) * (tex.w as f32) - 0.5).clamp(0.0, (tex.w - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * (tex.h as f32) - 0.5).clamp(0.0, (tex.h - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(tex.w - 1);
    let y1 = (y0 + 1).min(tex.h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let read = |x: usize, y: usize| -> [f32; 4] {
        let i = (y * tex.w + x) * 4;
        [
            tex.pixels[i] as f32 / 255.0,
            tex.pixels[i + 1] as f32 / 255.0,
            tex.pixels[i + 2] as f32 / 255.0,
            tex.pixels[i + 3] as f32 / 255.0,
        ]
    };
    let c00 = read(x0, y0);
    let c10 = read(x1, y0);
    let c01 = read(x0, y1);
    let c11 = read(x1, y1);
    let mut out = [0.0f32; 4];
    for ch in 0..4 {
        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        out[ch] = top + (bot - top) * ty;
    }
    out
}

fn rasterize_mesh(
    fb: &mut [u8],
    fb_w: usize,
    fb_h: usize,
    ppp: f32,
    clip_rect: Rect,
    mesh: &egui::epaint::Mesh,
    textures: &HashMap<TextureId, AtlasTex>,
) {
    let tex = textures.get(&mesh.texture_id);
    let cx0 = ((clip_rect.min.x * ppp).floor().max(0.0) as usize).min(fb_w);
    let cy0 = ((clip_rect.min.y * ppp).floor().max(0.0) as usize).min(fb_h);
    let cx1 = ((clip_rect.max.x * ppp).ceil().max(0.0) as usize).min(fb_w);
    let cy1 = ((clip_rect.max.y * ppp).ceil().max(0.0) as usize).min(fb_h);
    if cx0 >= cx1 || cy0 >= cy1 {
        return;
    }

    for tri in mesh.indices.chunks_exact(3) {
        let v0 = &mesh.vertices[tri[0] as usize];
        let v1 = &mesh.vertices[tri[1] as usize];
        let v2 = &mesh.vertices[tri[2] as usize];

        let x0 = v0.pos.x * ppp;
        let y0 = v0.pos.y * ppp;
        let x1 = v1.pos.x * ppp;
        let y1 = v1.pos.y * ppp;
        let x2 = v2.pos.x * ppp;
        let y2 = v2.pos.y * ppp;

        let min_x = (x0.min(x1).min(x2).floor().max(cx0 as f32) as usize).min(cx1);
        let max_x = (x0.max(x1).max(x2).ceil().min(cx1 as f32) as usize).max(min_x);
        let min_y = (y0.min(y1).min(y2).floor().max(cy0 as f32) as usize).min(cy1);
        let max_y = (y0.max(y1).max(y2).ceil().min(cy1 as f32) as usize).max(min_y);
        if min_x >= max_x || min_y >= max_y {
            continue;
        }

        let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
        if area.abs() < 1e-5 {
            continue;
        }
        let inv_area = 1.0 / area;

        let c0 = [
            v0.color.r() as f32 / 255.0,
            v0.color.g() as f32 / 255.0,
            v0.color.b() as f32 / 255.0,
            v0.color.a() as f32 / 255.0,
        ];
        let c1 = [
            v1.color.r() as f32 / 255.0,
            v1.color.g() as f32 / 255.0,
            v1.color.b() as f32 / 255.0,
            v1.color.a() as f32 / 255.0,
        ];
        let c2 = [
            v2.color.r() as f32 / 255.0,
            v2.color.g() as f32 / 255.0,
            v2.color.b() as f32 / 255.0,
            v2.color.a() as f32 / 255.0,
        ];
        let has_uv = tex.is_some()
            && (v0.uv != Pos2::ZERO || v1.uv != Pos2::ZERO || v2.uv != Pos2::ZERO);

        for py in min_y..max_y {
            let fy = py as f32 + 0.5;
            let row_off = py * fb_w;
            for px in min_x..max_x {
                let fx = px as f32 + 0.5;
                let w0 = ((x1 - fx) * (y2 - fy) - (y1 - fy) * (x2 - fx)) * inv_area;
                let w1 = ((x2 - fx) * (y0 - fy) - (y2 - fy) * (x0 - fx)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }

                let mut sr = c0[0] * w0 + c1[0] * w1 + c2[0] * w2;
                let mut sg = c0[1] * w0 + c1[1] * w1 + c2[1] * w2;
                let mut sb = c0[2] * w0 + c1[2] * w1 + c2[2] * w2;
                let mut sa = c0[3] * w0 + c1[3] * w1 + c2[3] * w2;

                if has_uv && let Some(t) = tex {
                    let u = v0.uv.x * w0 + v1.uv.x * w1 + v2.uv.x * w2;
                    let v = v0.uv.y * w0 + v1.uv.y * w1 + v2.uv.y * w2;
                    let tc = sample_tex_premul(t, u, v);
                    sr *= tc[0];
                    sg *= tc[1];
                    sb *= tc[2];
                    sa *= tc[3];
                }
                if sa <= 1e-4 {
                    continue;
                }

                let idx = (row_off + px) * 4;
                let inv_a = (1.0 - sa).max(0.0);
                let dr = fb[idx] as f32 / 255.0;
                let dg = fb[idx + 1] as f32 / 255.0;
                let db = fb[idx + 2] as f32 / 255.0;
                let da = fb[idx + 3] as f32 / 255.0;

                fb[idx] = ((sr + dr * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                fb[idx + 1] = ((sg + dg * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                fb[idx + 2] = ((sb + db * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                fb[idx + 3] = ((sa + da * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

/// Convert premultiplied RGBA8 buffer into straight (unpremultiplied) RGBA8 for PNG file export.
pub fn unpremultiply_rgba(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    for px in premul.chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(px);
        } else {
            let af = a as f32 / 255.0;
            out.push(((px[0] as f32 / af).min(255.0)).round() as u8);
            out.push(((px[1] as f32 / af).min(255.0)).round() as u8);
            out.push(((px[2] as f32 / af).min(255.0)).round() as u8);
            out.push(a);
        }
    }
    out
}

struct EditorialColors {
    sheet_bg: Color32,
    primary_ink: Color32,
    quote_ink: Color32,
    muted_ink: Color32,
    accent: Color32,
    hairline: Color32,
    tag_bg: Color32,
    tag_ink: Color32,
    is_dark: bool,
}

fn editorial_palette(theme: CardTheme, color: AnnoColor) -> EditorialColors {
    let pastel_tint = match color {
        AnnoColor::Amber => Color32::from_rgb(252, 248, 236),
        AnnoColor::Sage => Color32::from_rgb(240, 248, 242),
        AnnoColor::Sky => Color32::from_rgb(240, 246, 254),
        AnnoColor::Rose => Color32::from_rgb(252, 242, 245),
        AnnoColor::Lavender => Color32::from_rgb(246, 243, 252),
    };
    match theme {
        CardTheme::PureWhite => EditorialColors {
            sheet_bg: Color32::WHITE,
            primary_ink: Color32::from_rgb(24, 24, 27),
            quote_ink: Color32::from_rgb(74, 74, 82),
            muted_ink: Color32::from_rgb(142, 142, 150),
            accent: color.note_ink_accent(false),
            hairline: Color32::from_black_alpha(14),
            tag_bg: Color32::from_black_alpha(10),
            tag_ink: Color32::from_rgb(86, 86, 94),
            is_dark: false,
        },
        CardTheme::EditorialPaper => EditorialColors {
            sheet_bg: Color32::from_rgb(250, 249, 246),
            primary_ink: Color32::from_rgb(36, 35, 32),
            quote_ink: Color32::from_rgb(84, 81, 74),
            muted_ink: Color32::from_rgb(142, 138, 130),
            accent: color.note_ink_accent(false),
            hairline: Color32::from_black_alpha(15),
            tag_bg: Color32::from_black_alpha(11),
            tag_ink: Color32::from_rgb(88, 84, 76),
            is_dark: false,
        },
        CardTheme::ObsidianNight => EditorialColors {
            sheet_bg: Color32::from_rgb(26, 26, 29),
            primary_ink: Color32::from_rgb(236, 236, 233),
            quote_ink: Color32::from_rgb(180, 180, 184),
            muted_ink: Color32::from_rgb(126, 126, 132),
            accent: color.note_ink_accent(true),
            hairline: Color32::from_white_alpha(18),
            tag_bg: Color32::from_white_alpha(14),
            tag_ink: Color32::from_rgb(184, 184, 190),
            is_dark: true,
        },
        CardTheme::TintedPaper => EditorialColors {
            sheet_bg: pastel_tint,
            primary_ink: Color32::from_rgb(30, 29, 26),
            quote_ink: Color32::from_rgb(74, 71, 66),
            muted_ink: Color32::from_rgb(128, 124, 118),
            accent: color.note_ink_accent(false),
            hairline: Color32::from_black_alpha(15),
            tag_bg: Color32::from_black_alpha(12),
            tag_ink: Color32::from_rgb(78, 75, 68),
            is_dark: false,
        },
    }
}

/// Render a crisp 2x HD single-surface editorial excerpt card as premultiplied RGBA8.
/// Zero outer mat background and zero baked-in drop shadow: pure, cohesive card typography.
pub fn render_excerpt_card_rgba(spec: &ExcerptCardSpec) -> Result<(usize, usize, Vec<u8>), String> {
    let ctx = egui::Context::default();
    configure_fonts(&ctx);

    let logical_w = spec.width_preset.logical_width();
    let ppp = 2.0f32;
    let mut measured_h = 280.0f32;
    let mut textures: HashMap<TextureId, AtlasTex> = HashMap::new();

    // Clean PDF hard-wrap artifacts so quotes read smoothly as refined editorial prose
    let cleaned_quote = smart_clean_copied_text(spec.quote.trim());

    let draw_card = |ui: &mut egui::Ui, spec: &ExcerptCardSpec, out_h: &mut f32| {
        let p = ui.painter();
        let ec = editorial_palette(spec.theme, spec.color);

        let pad_x = 32.0f32;
        let pad_top = 28.0f32;
        let pad_bottom = 26.0f32;
        let content_w = (logical_w - pad_x * 2.0).max(160.0);

        let quote_text = if spec.show_quote {
            cleaned_quote.as_str()
        } else {
            ""
        };
        let note_text = if spec.show_note {
            spec.note.trim()
        } else {
            ""
        };
        let has_quote = !quote_text.is_empty();
        let has_note = !note_text.is_empty();
        let has_tags = spec.show_tags && !spec.tags.is_empty();
        let has_footer = spec.show_brand || spec.show_source;

        // Typographic hierarchy:
        // - When BOTH quote & note exist: quote is calm secondary editorial excerpt (13.5pt),
        //   note is prominent primary voice (14.5pt) separated by clean whitespace + subtle divider.
        // - When ONLY quote exists: quote becomes the hero primary voice (15pt).
        let quote_font_sz = if has_note { 13.5 } else { 15.0 };
        let quote_lh = quote_font_sz * 1.58;
        let quote_col = if has_note {
            ec.quote_ink
        } else {
            ec.primary_ink
        };
        let quote_indent = 14.0f32;

        let quote_galley = if has_quote {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = (content_w - quote_indent).max(80.0);
            job.wrap.max_rows = 24;
            job.wrap.overflow_character = Some('…');
            job.append(
                quote_text,
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(quote_font_sz),
                    color: quote_col,
                    line_height: Some(quote_lh),
                    ..Default::default()
                },
            );
            Some(p.layout_job(job))
        } else {
            None
        };

        let note_font_sz = 14.5f32;
        let note_lh = note_font_sz * 1.56;
        let mut note_palette = sticky_note_palette(spec.color, ec.is_dark);
        note_palette.paper_fill = ec.sheet_bg;
        note_palette.paper_hover = ec.sheet_bg;
        note_palette.accent_ink = ec.accent;
        note_palette.ink_primary = ec.primary_ink;
        note_palette.ink_secondary = ec.quote_ink;
        note_palette.tag_bg = ec.tag_bg;
        let note_md = if has_note {
            Some(layout_sticky_markdown(
                p,
                note_text,
                content_w,
                24,
                note_font_sz,
                note_lh,
                note_palette,
                1.18,
            ))
        } else {
            None
        };

        // Compute exact vertical rhythm
        let mut inner_h = 0.0f32;
        if let Some(ref qg) = quote_galley {
            inner_h += qg.size().y;
            if note_md.is_some() {
                inner_h += 24.0; // generous breathing divider space between quote & note
            }
        }
        if let Some(ref md) = note_md {
            inner_h += md.total_height;
        }
        if !has_quote && !has_note {
            inner_h += 32.0;
        }
        if has_tags {
            inner_h += 14.0 + 22.0;
        }
        if has_footer {
            inner_h += 22.0 + 18.0;
        }

        let total_h = (pad_top + pad_bottom + inner_h)
            .ceil()
            .max(140.0);
        *out_h = total_h;

        let sheet_r = Rect::from_min_size(Pos2::ZERO, Vec2::new(logical_w, total_h));
        p.rect_filled(sheet_r, CornerRadius::ZERO, ec.sheet_bg);

        let x0 = sheet_r.left() + pad_x;
        let mut y = sheet_r.top() + pad_top;

        // 1) Quote excerpt with refined thin vertical accent bar (directly on unified sheet)
        if let Some(qg) = quote_galley {
            let qh = qg.size().y;
            let bar_r = Rect::from_min_size(
                Pos2::new(x0, y + 3.0),
                Vec2::new(2.5, (qh - 6.0).max(10.0)),
            );
            p.rect_filled(
                bar_r,
                MICRO_RADIUS,
                with_alpha_factor(ec.accent, if ec.is_dark { 0.85 } else { 0.78 }),
            );
            p.galley(Pos2::new(x0 + quote_indent, y), qg, quote_col);
            y += qh;

            if note_md.is_some() {
                let div_y = (y + 12.0).round() + 0.5;
                p.line_segment(
                    [Pos2::new(x0, div_y), Pos2::new(x0 + content_w, div_y)],
                    Stroke::new(HAIRLINE_WIDTH, ec.hairline),
                );
                y += 24.0;
            }
        }

        // 2) Note body (rendered directly on the SAME unified paper surface — zero nested box!)
        if let Some(md) = note_md {
            let cb_sz = 11.5f32;
            for line in md.lines {
                let lh = line.galley.size().y.max(note_lh);
                if let Some((_, checked)) = line.checkbox {
                    let cb_r = Rect::from_center_size(
                        Pos2::new(x0 + cb_sz * 0.55, y + note_lh * 0.46),
                        Vec2::splat(cb_sz),
                    );
                    paint_sticky_checkbox(p, cb_r, checked, note_palette, 1.12);
                }
                p.galley(
                    Pos2::new(x0 + line.x_offset, y),
                    line.galley,
                    ec.primary_ink,
                );
                y += lh;
            }
        }

        // 3) Quiet inline tag pills
        if has_tags {
            y += 14.0;
            let mut tx = x0;
            let tag_font = caption();
            for tg in spec.tags.iter().take(6) {
                let lbl = format!("#{tg}");
                let tw = p
                    .layout_no_wrap(lbl.clone(), tag_font.clone(), ec.tag_ink)
                    .size()
                    .x;
                let bw = tw + 14.0;
                if tx + bw > x0 + content_w {
                    break;
                }
                let tr = Rect::from_min_size(Pos2::new(tx, y), Vec2::new(bw, 22.0));
                p.rect_filled(tr, MICRO_RADIUS, ec.tag_bg);
                p.text(
                    tr.center(),
                    Align2::CENTER_CENTER,
                    lbl,
                    tag_font.clone(),
                    ec.tag_ink,
                );
                tx += bw + 6.0;
            }
            y += 22.0;
        }

        // 4) Restrained editorial colophon footer
        if has_footer {
            let div_y = (y + 12.0).round() + 0.5;
            p.line_segment(
                [Pos2::new(x0, div_y), Pos2::new(x0 + content_w, div_y)],
                Stroke::new(HAIRLINE_WIDTH, ec.hairline),
            );
            let fy = y + 28.0;
            if spec.show_brand {
                paint_icon(
                    p,
                    Rect::from_center_size(Pos2::new(x0 + 6.5, fy), Vec2::splat(12.5)),
                    Icon::BrandMark,
                    ec.muted_ink,
                );
                p.text(
                    Pos2::new(x0 + 18.0, fy),
                    Align2::LEFT_CENTER,
                    "TocoReader",
                    caption(),
                    ec.muted_ink,
                );
            }
            if spec.show_source {
                let clean_title = spec
                    .doc_title
                    .trim_end_matches(".pdf")
                    .trim_end_matches(".PDF");
                let meta_str = format!("{clean_title} · P.{}", spec.page_num + 1);
                let reserve = if spec.show_brand { 96.0 } else { 0.0 };
                let max_meta_w = (content_w - reserve).max(60.0);
                let meta_shown = crate::settings_ui::truncate_to_width(
                    p,
                    &meta_str,
                    &tabular_caption(),
                    max_meta_w,
                );
                let (pos, align) = if spec.show_brand {
                    (Pos2::new(x0 + content_w, fy), Align2::RIGHT_CENTER)
                } else {
                    (Pos2::new(x0, fy), Align2::LEFT_CENTER)
                };
                p.text(pos, align, meta_shown, tabular_caption(), ec.muted_ink);
            }
        }
    };

    // Pass 1: measure height & populate font atlas
    let raw1 = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(logical_w, 1600.0))),
        ..Default::default()
    };
    ctx.set_pixels_per_point(ppp);
    let out1 = ctx.run_ui(raw1, |ui| draw_card(ui, spec, &mut measured_h));
    apply_texture_delta(&mut textures, &out1.textures_delta);

    // Pass 2: render at exact measured height
    let final_h = measured_h.clamp(140.0, 2000.0);
    let raw2 = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(logical_w, final_h))),
        ..Default::default()
    };
    ctx.set_pixels_per_point(ppp);
    let mut dummy_h = final_h;
    let out2 = ctx.run_ui(raw2, |ui| draw_card(ui, spec, &mut dummy_h));
    apply_texture_delta(&mut textures, &out2.textures_delta);

    let clipped = ctx.tessellate(out2.shapes, ppp);
    let pix_w = (logical_w * ppp).round() as usize;
    let pix_h = (final_h * ppp).round() as usize;
    let mut fb = vec![0u8; pix_w * pix_h * 4];
    for cp in &clipped {
        if let egui::epaint::Primitive::Mesh(mesh) = &cp.primitive {
            rasterize_mesh(&mut fb, pix_w, pix_h, ppp, cp.clip_rect, mesh, &textures);
        }
    }
    Ok((pix_w, pix_h, fb))
}
