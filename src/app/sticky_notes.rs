//! Vector sticky-note & stationery renderer for right-margin annotation cards.
//!
//! Renders 4 orthogonal, freely combinable dimensions at pure 1:1 PDF page zoom:
//! - `NotePaperStyle`: Flat / FoldedCorner / BinderHoles (holes only, no wires) / TornEdge / Stacked
//! - `NotePatternStyle`: Blank / Grid / Dots / Ruled / DashedFrame / TopPerforated / Linen
//! - `NoteFastenerStyle`: None / CornerTape / TopTape / Staple / SidePaperclip / Pushpin
//! - `NoteEmbellishmentStyle`: None / Badge / Stamp (auto-shifts left when FoldedCorner is active)
//!
//! Zero heavy UI outer borders; dark mode uses low-glare "Black Cardstock Journal" tones.

use crate::annotations::AnnoColor;
use crate::settings::{
    MarginNoteStyle, NoteEmbellishmentStyle, NoteFastenerStyle, NotePaperStyle, NotePatternStyle,
};
use crate::theme::{lerp_color, with_alpha_factor};
use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub(crate) struct StickyNoteInsets {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StickyNotePalette {
    pub paper_fill: Color32,
    pub paper_hover: Color32,
    pub paper_back: Color32,
    pub fold_flap: Color32,
    pub ink_primary: Color32,
    pub ink_secondary: Color32,
    pub tag_bg: Color32,
    pub accent_ink: Color32,
    pub pattern_ink: Color32,
    pub shadow_col: Color32,
    pub metal_body: Color32,
    pub metal_hi: Color32,
    pub metal_shadow: Color32,
}

pub(crate) fn sticky_note_palette(color: AnnoColor, ext_is_dark: bool) -> StickyNotePalette {
    let base = color.note_bg_for(ext_is_dark);
    let accent = color.note_ink_accent(ext_is_dark);
    if ext_is_dark {
        StickyNotePalette {
            paper_fill: base,
            paper_hover: lerp_color(base, Color32::WHITE, 0.055),
            paper_back: lerp_color(base, Color32::BLACK, 0.24),
            fold_flap: lerp_color(base, Color32::WHITE, 0.14),
            ink_primary: Color32::from_rgb(235, 230, 220),
            ink_secondary: Color32::from_rgb(174, 169, 159),
            tag_bg: lerp_color(base, Color32::WHITE, 0.09),
            accent_ink: accent,
            pattern_ink: with_alpha_factor(accent, 0.24),
            shadow_col: Color32::from_rgba_unmultiplied(0, 0, 0, 72),
            metal_body: Color32::from_rgb(186, 178, 162),
            metal_hi: Color32::from_rgb(232, 226, 214),
            metal_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        }
    } else {
        StickyNotePalette {
            paper_fill: base,
            paper_hover: lerp_color(base, color.swatch(), 0.075),
            paper_back: lerp_color(base, Color32::from_rgb(148, 134, 112), 0.14),
            fold_flap: lerp_color(base, color.stroke(), 0.17),
            ink_primary: Color32::from_rgb(38, 36, 34),
            ink_secondary: Color32::from_rgb(108, 104, 98),
            tag_bg: lerp_color(base, Color32::BLACK, 0.055),
            accent_ink: accent,
            pattern_ink: with_alpha_factor(accent, 0.20),
            shadow_col: Color32::from_rgba_unmultiplied(46, 40, 30, 20),
            metal_body: Color32::from_rgb(154, 158, 164),
            metal_hi: Color32::from_rgb(236, 239, 244),
            metal_shadow: Color32::from_rgba_unmultiplied(30, 28, 24, 52),
        }
    }
}

pub(crate) fn sticky_note_insets(style: MarginNoteStyle, zoom: f32) -> StickyNoteInsets {
    let z = zoom.max(0.05);
    let mut left = 9.0 * z;
    let mut right = 9.0 * z;
    let mut top = 7.0 * z;
    let mut bottom = 7.0 * z;

    if style.paper == NotePaperStyle::BinderHoles {
        left += 11.0 * z;
    }
    if style.fastener == NoteFastenerStyle::SidePaperclip {
        right += 13.5 * z;
    } else if style.embellishment != NoteEmbellishmentStyle::None {
        right += 6.0 * z;
    }
    if style.pattern == NotePatternStyle::TopPerforated {
        top += 4.5 * z;
    }
    if style.paper == NotePaperStyle::TornEdge {
        bottom += 4.0 * z;
    }
    if style.pattern == NotePatternStyle::DashedFrame {
        left += 2.0 * z;
        right += 2.0 * z;
        top += 2.0 * z;
        bottom += 2.0 * z;
    }

    StickyNoteInsets {
        left,
        right,
        top,
        bottom,
    }
}

fn torn_bottom_edge_pts(rect: Rect, zoom: f32, seed: u64) -> Vec<Pos2> {
    let z = zoom.max(0.05);
    let amp = (2.1 * z).min(rect.height() * 0.14);
    let base_y = rect.bottom() - amp * 0.5;
    let steps = ((rect.width() / (4.4 * z)).round() as usize).clamp(10, 44);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = rect.left() + rect.width() * t;
        let h = ((seed.wrapping_mul(2654435761) ^ (i as u64).wrapping_mul(2246822519)) % 1000)
            as f32
            / 1000.0;
        let wave = ((i as f32 * 1.7 + (seed % 17) as f32).sin() * 0.5 + 0.5) * 0.55 + h * 0.45;
        let dy = (wave - 0.5) * 2.0 * amp;
        pts.push(Pos2::new(x, (base_y + dy).min(rect.bottom())));
    }
    pts
}

/// Draw a 100% convex-safe torn-bottom paper shape (top rectangle + per-segment convex quads).
fn paint_torn_paper(
    painter: &Painter,
    rect: Rect,
    zoom: f32,
    seed: u64,
    offset: Vec2,
    fill: Color32,
) {
    let z = zoom.max(0.05);
    let amp = (2.1 * z).min(rect.height() * 0.14);
    let split_y = (rect.bottom() - amp * 1.55).max(rect.top());
    let top_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right(), split_y)).translate(offset);
    if top_rect.height() > 0.0 {
        painter.rect_filled(top_rect, CornerRadius::ZERO, fill);
    }
    let edge = torn_bottom_edge_pts(rect, z, seed);
    for win in edge.windows(2) {
        let a = win[0] + offset;
        let b = win[1] + offset;
        let quad = vec![
            Pos2::new(a.x, split_y + offset.y),
            Pos2::new(b.x, split_y + offset.y),
            b,
            a,
        ];
        painter.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
    }
}

fn torn_outline_polygon(rect: Rect, zoom: f32, seed: u64) -> Vec<Pos2> {
    let edge = torn_bottom_edge_pts(rect, zoom, seed);
    let mut pts = Vec::with_capacity(edge.len() + 2);
    pts.push(rect.left_top());
    pts.push(rect.right_top());
    for pt in edge.into_iter().rev() {
        pts.push(pt);
    }
    pts
}

fn folded_corner_polygon(rect: Rect, fold: f32) -> Vec<Pos2> {
    vec![
        rect.left_top(),
        rect.right_top(),
        Pos2::new(rect.right(), rect.bottom() - fold),
        Pos2::new(rect.right() - fold, rect.bottom()),
        rect.left_bottom(),
    ]
}

fn paint_dashed_segment(
    painter: &Painter,
    a: Pos2,
    b: Pos2,
    dash: f32,
    gap: f32,
    stroke: Stroke,
) {
    let delta = b - a;
    let len = delta.length();
    if len <= 0.5 || dash <= 0.2 {
        return;
    }
    let dir = delta / len;
    let step = (dash + gap).max(0.5);
    let mut d = 0.0f32;
    while d < len {
        let end = (d + dash).min(len);
        painter.line_segment([a + dir * d, a + dir * end], stroke);
        d += step;
    }
}

fn rotate_pt(center: Pos2, dx: f32, dy: f32, cos_a: f32, sin_a: f32) -> Pos2 {
    Pos2::new(
        center.x + dx * cos_a - dy * sin_a,
        center.y + dx * sin_a + dy * cos_a,
    )
}

fn paint_washi_strip(
    painter: &Painter,
    center: Pos2,
    width: f32,
    height: f32,
    angle_rad: f32,
    fill: Color32,
    stripe_col: Color32,
    zoom: f32,
) {
    let (sin_a, cos_a) = angle_rad.sin_cos();
    let hw = width * 0.5;
    let hh = height * 0.5;
    let tooth_dx = (1.3 * zoom).min(hw * 0.14);
    let core_hw = (hw - tooth_dx).max(1.0);

    // Convex core body
    let core = vec![
        rotate_pt(center, -core_hw, -hh, cos_a, sin_a),
        rotate_pt(center, core_hw, -hh, cos_a, sin_a),
        rotate_pt(center, core_hw, hh, cos_a, sin_a),
        rotate_pt(center, -core_hw, hh, cos_a, sin_a),
    ];
    painter.add(Shape::convex_polygon(core, fill, Stroke::NONE));

    // Convex serrated washi end triangles on both left & right edges
    let teeth = 3usize;
    let tooth_h = height / teeth as f32;
    for i in 0..teeth {
        let y0 = -hh + i as f32 * tooth_h;
        let ym = y0 + tooth_h * 0.5;
        let y1 = y0 + tooth_h;
        // Right tooth
        painter.add(Shape::convex_polygon(
            vec![
                rotate_pt(center, core_hw, y0, cos_a, sin_a),
                rotate_pt(center, hw, ym, cos_a, sin_a),
                rotate_pt(center, core_hw, y1, cos_a, sin_a),
            ],
            fill,
            Stroke::NONE,
        ));
        // Left tooth
        painter.add(Shape::convex_polygon(
            vec![
                rotate_pt(center, -core_hw, y0, cos_a, sin_a),
                rotate_pt(center, -hw, ym, cos_a, sin_a),
                rotate_pt(center, -core_hw, y1, cos_a, sin_a),
            ],
            fill,
            Stroke::NONE,
        ));
    }

    // Delicate translucent diagonal stripe texture inside washi tape
    let stripe_stroke = Stroke::new((0.65 * zoom).max(0.4), stripe_col);
    let step = (4.0 * zoom).max(2.0);
    let mut x = -hw + step;
    while x < hw - step * 0.4 {
        let p0 = rotate_pt(center, x - hh * 0.45, -hh * 0.85, cos_a, sin_a);
        let p1 = rotate_pt(center, x + hh * 0.45, hh * 0.85, cos_a, sin_a);
        painter.line_segment([p0, p1], stripe_stroke);
        x += step;
    }
}

fn paint_micro_badge(
    painter: &Painter,
    center: Pos2,
    r: f32,
    color: AnnoColor,
    ink: Color32,
    zoom: f32,
) {
    let sw = (0.95 * zoom).max(0.5);
    let stroke = Stroke::new(sw, ink);
    match color {
        AnnoColor::Amber => {
            // 4-point sparkle star drawn from 4 convex triangles + crisp closed outline
            let mut outline = Vec::with_capacity(8);
            for i in 0..8 {
                let a = i as f32 * (PI * 0.25) - PI * 0.5;
                let rad = if i % 2 == 0 { r } else { r * 0.34 };
                outline.push(Pos2::new(center.x + a.cos() * rad, center.y + a.sin() * rad));
            }
            let fill = with_alpha_factor(ink, 0.32);
            for i in 0..8 {
                painter.add(Shape::convex_polygon(
                    vec![center, outline[i], outline[(i + 1) % 8]],
                    fill,
                    Stroke::NONE,
                ));
            }
            painter.add(Shape::closed_line(outline, stroke));
        }
        AnnoColor::Sage => {
            // Botanical leaf + gentle midrib
            let pts = vec![
                Pos2::new(center.x - r * 0.85, center.y + r * 0.65),
                Pos2::new(center.x - r * 0.55, center.y - r * 0.45),
                Pos2::new(center.x + r * 0.85, center.y - r * 0.75),
                Pos2::new(center.x + r * 0.55, center.y + r * 0.45),
            ];
            painter.add(Shape::convex_polygon(
                pts,
                with_alpha_factor(ink, 0.25),
                stroke,
            ));
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.85, center.y + r * 0.65),
                    Pos2::new(center.x + r * 0.60, center.y - r * 0.52),
                ],
                stroke,
            );
        }
        AnnoColor::Sky => {
            // Minimal fluffy cloud silhouette
            let fill = with_alpha_factor(ink, 0.36);
            painter.circle_filled(Pos2::new(center.x - r * 0.42, center.y + r * 0.14), r * 0.42, fill);
            painter.circle_filled(Pos2::new(center.x + r * 0.04, center.y - r * 0.14), r * 0.50, fill);
            painter.circle_filled(Pos2::new(center.x + r * 0.50, center.y + r * 0.16), r * 0.38, fill);
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r * 0.42, center.y + r * 0.08),
                    Pos2::new(center.x + r * 0.50, center.y + r * 0.54),
                ),
                CornerRadius::ZERO,
                fill,
            );
        }
        AnnoColor::Rose => {
            // 5-petal sakura blossom
            let petal_fill = with_alpha_factor(ink, 0.30);
            for i in 0..5 {
                let a = i as f32 * (TAU / 5.0) - PI * 0.5;
                let pc = Pos2::new(
                    center.x + a.cos() * r * 0.50,
                    center.y + a.sin() * r * 0.50,
                );
                painter.circle_filled(pc, r * 0.36, petal_fill);
                painter.circle_stroke(pc, r * 0.36, Stroke::new(sw * 0.7, ink));
            }
            painter.circle_filled(center, r * 0.20, ink);
        }
        AnnoColor::Lavender => {
            // Crescent moon + micro star dot
            let mut outer = Vec::with_capacity(14);
            for i in 0..14 {
                let t = i as f32 / 13.0;
                let a = -0.75 + t * 4.55;
                outer.push(Pos2::new(center.x + a.cos() * r * 0.85, center.y + a.sin() * r * 0.85));
            }
            painter.line(outer, Stroke::new(sw * 1.4, ink));
            painter.circle_filled(
                Pos2::new(center.x + r * 0.45, center.y - r * 0.35),
                (r * 0.18).max(0.8),
                ink,
            );
        }
    }
}

fn paint_micro_stamp(
    painter: &Painter,
    center: Pos2,
    r: f32,
    color: AnnoColor,
    ink: Color32,
    zoom: f32,
) {
    let sw = (0.8 * zoom).max(0.45);
    let ring = Stroke::new(sw, with_alpha_factor(ink, 0.62));
    let inner_ring = Stroke::new(sw * 0.7, with_alpha_factor(ink, 0.44));
    match color {
        AnnoColor::Amber | AnnoColor::Lavender => {
            // Circular postal journal stamp with inner ring + mini star/moon
            painter.circle_stroke(center, r, ring);
            painter.circle_stroke(center, r * 0.74, inner_ring);
            paint_micro_badge(painter, center, r * 0.48, color, with_alpha_factor(ink, 0.72), zoom);
        }
        _ => {
            // Gently tilted square stationery chop stamp
            let angle = -0.14f32;
            let (sin_a, cos_a) = angle.sin_cos();
            let h = r * 0.92;
            let quad = |s: f32| -> Vec<Pos2> {
                vec![
                    rotate_pt(center, -s, -s, cos_a, sin_a),
                    rotate_pt(center, s, -s, cos_a, sin_a),
                    rotate_pt(center, s, s, cos_a, sin_a),
                    rotate_pt(center, -s, s, cos_a, sin_a),
                ]
            };
            painter.add(Shape::closed_line(quad(h), ring));
            painter.add(Shape::closed_line(quad(h * 0.76), inner_ring));
            paint_micro_badge(painter, center, r * 0.46, color, with_alpha_factor(ink, 0.72), zoom);
        }
    }
}

/// Paint paper silhouette, subtle tactile lift, inner stationery print, binder holes,
/// folded corner flap, and bottom-right corner embellishment (BEFORE text/editor widgets).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_sticky_note_backdrop(
    painter: &Painter,
    rect: Rect,
    anno_id: u64,
    color: AnnoColor,
    style: MarginNoteStyle,
    zoom: f32,
    ext_bg: Color32,
    ext_is_dark: bool,
    hov: f32,
    is_active: bool,
    is_expanded: bool,
    line_height: f32,
) {
    let z = zoom.max(0.05);
    let np = sticky_note_palette(color, ext_is_dark);
    let fill = if is_expanded {
        np.paper_fill
    } else {
        lerp_color(np.paper_fill, np.paper_hover, (hov * 0.85).max(if is_active { 0.45 } else { 0.0 }))
    };

    // 0a) Stacked second sheet underneath (slightly shifted down-right)
    if style.paper == NotePaperStyle::Stacked {
        let shift = Vec2::new(2.8 * z, 2.8 * z);
        let back_rect = rect.translate(shift);
        painter.rect_filled(back_rect, CornerRadius::ZERO, np.paper_back);
    }

    // 0b) Back layer of SidePaperclip (outer wire bend tucked behind the paper's right edge)
    if style.fastener == NoteFastenerStyle::SidePaperclip {
        let cy = (rect.top() + 9.5 * z).min(rect.center().y);
        let back_w = 5.5 * z;
        let back_h = 3.2 * z;
        let wire_sw = (1.25 * z).max(0.65);
        let pts = vec![
            Pos2::new(rect.right() - 0.5 * z, cy - back_h),
            Pos2::new(rect.right() + back_w * 0.78, cy - back_h),
            Pos2::new(rect.right() + back_w, cy - back_h * 0.45),
            Pos2::new(rect.right() + back_w, cy + back_h * 0.45),
            Pos2::new(rect.right() + back_w * 0.78, cy + back_h),
            Pos2::new(rect.right() - 0.5 * z, cy + back_h),
        ];
        painter.line(pts, Stroke::new(wire_sw, np.metal_body));
    }

    // 0c) Whisper-soft paper-lift edge shadow (tactile paper presence, NEVER darkens on click!)
    let sh_off = Vec2::new(0.8 * z, 1.4 * z);
    let fold_sz = (10.5 * z).min(rect.height() * 0.34).min(rect.width() * 0.16);
    match style.paper {
        NotePaperStyle::FoldedCorner => {
            let sh_pts: Vec<Pos2> = folded_corner_polygon(rect, fold_sz)
                .into_iter()
                .map(|pt| pt + sh_off)
                .collect();
            painter.add(Shape::convex_polygon(sh_pts, np.shadow_col, Stroke::NONE));
        }
        NotePaperStyle::TornEdge => {
            paint_torn_paper(painter, rect, z, anno_id, Vec2::new(0.5 * z, 1.1 * z), np.shadow_col);
        }
        _ => {
            painter.rect_filled(rect.translate(sh_off), CornerRadius::ZERO, np.shadow_col);
        }
    }

    // 1) Main paper body (ZERO rigid UI border stroke!)
    match style.paper {
        NotePaperStyle::FoldedCorner => {
            let poly = folded_corner_polygon(rect, fold_sz);
            painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
        }
        NotePaperStyle::TornEdge => {
            paint_torn_paper(painter, rect, z, anno_id, Vec2::ZERO, fill);
        }
        _ => {
            painter.rect_filled(rect, CornerRadius::ZERO, fill);
        }
    }

    // 2) Inner print patterns clipped strictly to paper body
    let clip_rect = if style.paper == NotePaperStyle::TornEdge {
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - 2.6 * z))
    } else {
        rect
    };
    let cp = painter.with_clip_rect(clip_rect);
    let insets = sticky_note_insets(style, z);
    match style.pattern {
        NotePatternStyle::Blank => {}
        NotePatternStyle::Grid => {
            let step = (11.5 * z).max(3.0);
            let st = Stroke::new((0.55 * z).max(0.4), np.pattern_ink);
            let mut x = rect.left() + step;
            while x < rect.right() - 1.0 {
                cp.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], st);
                x += step;
            }
            let mut y = rect.top() + step;
            while y < rect.bottom() - 1.0 {
                cp.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], st);
                y += step;
            }
        }
        NotePatternStyle::Dots => {
            let step = (9.5 * z).max(3.5);
            let dr = (0.72 * z).max(0.45);
            let col = with_alpha_factor(np.accent_ink, if ext_is_dark { 0.30 } else { 0.25 });
            let mut y = rect.top() + step * 0.75;
            while y < rect.bottom() - 2.0 * z {
                let mut x = rect.left() + step * 0.75;
                while x < rect.right() - 2.0 * z {
                    cp.circle_filled(Pos2::new(x, y), dr, col);
                    x += step;
                }
                y += step;
            }
        }
        NotePatternStyle::Ruled => {
            // Strictly aligned to text line height so every line sits cleanly on a rule!
            let lh = line_height.max(8.0 * z);
            let st = Stroke::new((0.6 * z).max(0.4), np.pattern_ink);
            let x0 = rect.left() + insets.left * 0.72;
            let x1 = rect.right() - 5.0 * z;
            let mut y = rect.top() + insets.top + lh * 0.94;
            while y < rect.bottom() - 3.0 * z {
                cp.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], st);
                y += lh;
            }
        }
        NotePatternStyle::DashedFrame => {
            // Paper-serving stitched inner dashed frame
            let ins = 3.2 * z;
            let fr = rect.shrink(ins);
            if fr.width() > 6.0 && fr.height() > 6.0 {
                let st = Stroke::new(
                    (0.85 * z).max(0.5),
                    with_alpha_factor(np.accent_ink, if ext_is_dark { 0.45 } else { 0.42 }),
                );
                let dash = 4.2 * z;
                let gap = 2.8 * z;
                let br_x = if style.paper == NotePaperStyle::FoldedCorner {
                    (fr.right() - fold_sz * 0.85).max(fr.left())
                } else {
                    fr.right()
                };
                let br_y = if style.paper == NotePaperStyle::FoldedCorner {
                    (fr.bottom() - fold_sz * 0.85).max(fr.top())
                } else {
                    fr.bottom()
                };
                paint_dashed_segment(&cp, fr.left_top(), fr.right_top(), dash, gap, st);
                paint_dashed_segment(&cp, fr.right_top(), Pos2::new(fr.right(), br_y), dash, gap, st);
                paint_dashed_segment(&cp, Pos2::new(br_x, fr.bottom()), fr.left_bottom(), dash, gap, st);
                paint_dashed_segment(&cp, fr.left_bottom(), fr.left_top(), dash, gap, st);
            }
        }
        NotePatternStyle::TopPerforated => {
            let y = rect.top() + 5.8 * z;
            let st = Stroke::new(
                (0.8 * z).max(0.5),
                with_alpha_factor(np.accent_ink, if ext_is_dark { 0.42 } else { 0.36 }),
            );
            paint_dashed_segment(
                &cp,
                Pos2::new(rect.left() + 4.0 * z, y),
                Pos2::new(rect.right() - 4.0 * z, y),
                3.6 * z,
                2.6 * z,
                st,
            );
        }
        NotePatternStyle::Linen => {
            // Ultra-subtle tactile cotton/linen weave lines
            let step = (5.5 * z).max(2.5);
            let weave = if ext_is_dark {
                Color32::from_rgba_unmultiplied(255, 250, 240, 9)
            } else {
                Color32::from_rgba_unmultiplied(92, 80, 62, 11)
            };
            let st = Stroke::new((0.5 * z).max(0.35), weave);
            let mut y = rect.top() + step * 0.5;
            while y < rect.bottom() {
                cp.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], st);
                y += step;
            }
            let mut x = rect.left() + step * 0.5;
            while x < rect.right() {
                cp.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], st);
                x += step * 1.4;
            }
        }
    }

    // 3a) BinderHoles: crisp punched circular holes along left edge (holes ONLY — zero wires!)
    if style.paper == NotePaperStyle::BinderHoles {
        let hole_x = rect.left() + 7.2 * z;
        let hole_r = (2.3 * z).max(1.0);
        let spacing = (13.0 * z).max(hole_r * 3.0);
        let rim_col = if ext_is_dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(60, 52, 40, 42)
        };
        let mut y = rect.top() + 9.0 * z;
        while y <= rect.bottom() - 6.5 * z {
            let hc = Pos2::new(hole_x, y);
            painter.circle_filled(hc, hole_r, ext_bg);
            painter.circle_stroke(hc, hole_r, Stroke::new((0.65 * z).max(0.4), rim_col));
            y += spacing;
        }
    }

    // 3b) FoldedCorner triangular crease flap
    if style.paper == NotePaperStyle::FoldedCorner {
        let p_top = Pos2::new(rect.right(), rect.bottom() - fold_sz);
        let p_bot = Pos2::new(rect.right() - fold_sz, rect.bottom());
        let p_in = Pos2::new(rect.right() - fold_sz, rect.bottom() - fold_sz);
        // Tiny crease shadow under the flap
        painter.add(Shape::convex_polygon(
            vec![
                p_top,
                Pos2::new(p_in.x - 1.2 * z, p_in.y + 1.0 * z),
                p_bot,
            ],
            np.shadow_col,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(vec![p_top, p_bot, p_in], np.fold_flap, Stroke::NONE));
    }

    // 3c) Delicate focus cue ONLY when expanded (paper-serving subtle hairline, never a heavy UI frame)
    if is_expanded && style.pattern != NotePatternStyle::DashedFrame {
        let focus_stroke = Stroke::new(
            (0.85 * z).max(0.5),
            with_alpha_factor(np.accent_ink, if ext_is_dark { 0.42 } else { 0.36 }),
        );
        match style.paper {
            NotePaperStyle::FoldedCorner => {
                painter.add(Shape::closed_line(
                    folded_corner_polygon(rect, fold_sz),
                    focus_stroke,
                ));
            }
            NotePaperStyle::TornEdge => {
                painter.add(Shape::closed_line(
                    torn_outline_polygon(rect, z, anno_id),
                    focus_stroke,
                ));
            }
            _ => {
                painter.rect_stroke(rect, CornerRadius::ZERO, focus_stroke, eframe::egui::StrokeKind::Inside);
            }
        }
    }

    // 4) Bottom-right corner embellishments (auto-shift left when FoldedCorner or short SidePaperclip is active!)
    if style.embellishment != NoteEmbellishmentStyle::None && rect.height() >= 18.0 * z {
        let mut shift_x = if style.paper == NotePaperStyle::FoldedCorner {
            fold_sz + 3.5 * z
        } else {
            0.0
        };
        if style.fastener == NoteFastenerStyle::SidePaperclip && rect.height() < 36.0 * z {
            shift_x = shift_x.max(13.5 * z);
        }
        let shift_y = if style.paper == NotePaperStyle::TornEdge {
            3.5 * z
        } else {
            0.0
        };
        let r = match style.embellishment {
            NoteEmbellishmentStyle::Badge => 5.2 * z,
            NoteEmbellishmentStyle::Stamp => 6.8 * z,
            NoteEmbellishmentStyle::None => 0.0,
        };
        let cx = rect.right() - 7.5 * z - shift_x - r * 0.35;
        let cy = rect.bottom() - 6.8 * z - shift_y - r * 0.25;
        let center = Pos2::new(cx, cy);
        let emb_ink = with_alpha_factor(np.accent_ink, if ext_is_dark { 0.56 } else { 0.46 });
        match style.embellishment {
            NoteEmbellishmentStyle::Badge => {
                paint_micro_badge(painter, center, r, color, emb_ink, z);
            }
            NoteEmbellishmentStyle::Stamp => {
                paint_micro_stamp(painter, center, r, color, emb_ink, z);
            }
            NoteEmbellishmentStyle::None => {}
        }
    }
}

/// Paint foreground physical fasteners ON TOP of paper edges (after text/widgets).
pub(crate) fn paint_sticky_note_foreground(
    painter: &Painter,
    rect: Rect,
    color: AnnoColor,
    style: MarginNoteStyle,
    zoom: f32,
    ext_is_dark: bool,
) {
    let z = zoom.max(0.05);
    let np = sticky_note_palette(color, ext_is_dark);

    match style.fastener {
        NoteFastenerStyle::None => {}
        NoteFastenerStyle::CornerTape => {
            // Diagonal translucent washi tape across top-right corner (never protrudes vertically!)
            let tape_fill = with_alpha_factor(
                if ext_is_dark {
                    lerp_color(color.swatch(), Color32::WHITE, 0.18)
                } else {
                    color.swatch()
                },
                if ext_is_dark { 0.34 } else { 0.32 },
            );
            let stripe_col = if ext_is_dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 26)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 78)
            };
            let center = Pos2::new(rect.right() - 7.5 * z, rect.top() + 6.5 * z);
            paint_washi_strip(
                painter,
                center,
                22.0 * z,
                6.8 * z,
                0.72, // ~41 deg diagonal
                tape_fill,
                stripe_col,
                z,
            );
        }
        NoteFastenerStyle::TopTape => {
            // Short horizontal translucent washi tape centered on top edge
            let tape_fill = with_alpha_factor(
                if ext_is_dark {
                    lerp_color(color.swatch(), Color32::WHITE, 0.15)
                } else {
                    color.swatch()
                },
                if ext_is_dark { 0.34 } else { 0.30 },
            );
            let stripe_col = if ext_is_dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 24)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 74)
            };
            let center = Pos2::new(rect.center().x, rect.top() + 1.2 * z);
            paint_washi_strip(
                painter,
                center,
                32.0 * z,
                7.2 * z,
                -0.025,
                tape_fill,
                stripe_col,
                z,
            );
        }
        NoteFastenerStyle::Staple => {
            // Top-left angled metallic staple (-32 deg) with dual puncture pinholes, shadow & brushed highlight
            let left_bias = if style.paper == NotePaperStyle::BinderHoles {
                19.5 * z
            } else {
                10.5 * z
            };
            let c = Pos2::new(rect.left() + left_bias, rect.top() + 6.5 * z);
            let angle = -0.56f32;
            let (sin_a, cos_a) = angle.sin_cos();
            let half_len = 6.2 * z;
            let p0 = rotate_pt(c, -half_len, 0.0, cos_a, sin_a);
            let p1 = rotate_pt(c, half_len, 0.0, cos_a, sin_a);

            // Puncture pinholes at both ends of the staple wire
            let hole_r = (1.05 * z).max(0.6);
            let hole_col = if ext_is_dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 170)
            } else {
                Color32::from_rgba_unmultiplied(45, 38, 30, 115)
            };
            painter.circle_filled(p0, hole_r, hole_col);
            painter.circle_filled(p1, hole_r, hole_col);

            // Cast shadow offset slightly down-right
            let sh = Vec2::new(0.6 * z, 1.1 * z);
            painter.line_segment(
                [p0 + sh, p1 + sh],
                Stroke::new((2.1 * z).max(1.0), np.metal_shadow),
            );
            // Main brushed metallic wire body
            painter.line_segment([p0, p1], Stroke::new((1.85 * z).max(0.95), np.metal_body));
            // Crisp specular highlight stripe on upper side
            let hi_off = Vec2::new(-0.3 * z, -0.45 * z);
            painter.line_segment(
                [p0 + hi_off, p1 + hi_off],
                Stroke::new((0.65 * z).max(0.4), np.metal_hi),
            );
        }
        NoteFastenerStyle::SidePaperclip => {
            // Right-edge horizontal double-layer paperclip (front nested loop hugging right edge,
            // strictly clear of text because sticky_note_insets reserves right padding!)
            let cy = (rect.top() + 9.5 * z).min(rect.center().y);
            let wire_sw = (1.25 * z).max(0.65);
            let hi_sw = (0.5 * z).max(0.35);
            let sh = Vec2::new(0.4 * z, 0.9 * z);

            let x_edge = rect.right() + 0.6 * z;
            let x_outer_l = rect.right() - 12.2 * z;
            let x_inner_r = rect.right() - 3.6 * z;
            let x_inner_l = rect.right() - 9.4 * z;
            let r_out = 3.2 * z;
            let r_in = 1.65 * z;

            // Continuous nested horizontal paperclip front wire path
            let pts = vec![
                Pos2::new(x_edge, cy - r_out),
                Pos2::new(x_outer_l + r_out * 0.65, cy - r_out),
                Pos2::new(x_outer_l, cy - r_out * 0.45),
                Pos2::new(x_outer_l, cy + r_out * 0.45),
                Pos2::new(x_outer_l + r_out * 0.65, cy + r_out),
                Pos2::new(x_inner_r, cy + r_out),
                Pos2::new(x_inner_r + r_in * 0.55, cy + r_in * 0.95),
                Pos2::new(x_inner_r + r_in * 0.55, cy - r_in * 0.25),
                Pos2::new(x_inner_r, cy - r_in),
                Pos2::new(x_inner_l, cy - r_in),
            ];
            let sh_pts: Vec<Pos2> = pts.iter().map(|&pt| pt + sh).collect();
            painter.line(sh_pts, Stroke::new(wire_sw * 1.15, np.metal_shadow));
            painter.line(pts.clone(), Stroke::new(wire_sw, np.metal_body));
            let hi_pts: Vec<Pos2> = pts
                .into_iter()
                .map(|pt| pt + Vec2::new(0.0, -0.35 * z))
                .collect();
            painter.line(hi_pts, Stroke::new(hi_sw, with_alpha_factor(np.metal_hi, 0.72)));
        }
        NoteFastenerStyle::Pushpin => {
            // Glossy enamel pushpin near top-right/top-center with cast shadow & white specular glint
            let c = Pos2::new(rect.center().x, rect.top() + 5.0 * z);
            let r = (4.1 * z).max(1.8);
            // Soft cast shadow down-right
            painter.circle_filled(c + Vec2::new(1.2 * z, 1.8 * z), r * 0.96, np.metal_shadow);
            // Tiny metallic pin neck
            painter.line_segment(
                [c + Vec2::new(0.5 * z, 0.7 * z), c + Vec2::new(1.5 * z, 2.3 * z)],
                Stroke::new((0.95 * z).max(0.5), np.metal_body),
            );
            // Enamel head (color-matched to annotation)
            let head_col = if ext_is_dark {
                lerp_color(color.swatch(), Color32::WHITE, 0.14)
            } else {
                color.swatch()
            };
            painter.circle_filled(c, r, head_col);
            painter.circle_stroke(
                c,
                r,
                Stroke::new((0.65 * z).max(0.4), with_alpha_factor(color.stroke(), 0.55)),
            );
            // Glossy specular highlight dot
            painter.circle_filled(
                c + Vec2::new(-r * 0.32, -r * 0.32),
                (r * 0.28).max(0.6),
                Color32::from_rgba_unmultiplied(255, 255, 255, 200),
            );
        }
    }
}

/// Parsed visual layout for lightweight sticky-note Markdown (`**bold**`, `*italic*`, `- [ ]` / `- [x]`).
pub(crate) struct StickyMarkdownLine {
    pub galley: std::sync::Arc<eframe::egui::Galley>,
    pub checkbox: Option<(usize, bool)>,
    pub x_offset: f32,
}

pub(crate) struct StickyMarkdownLayout {
    pub lines: Vec<StickyMarkdownLine>,
    pub total_height: f32,
}

fn append_inline_markdown(
    job: &mut eframe::egui::text::LayoutJob,
    text: &str,
    font_sz: f32,
    line_height: f32,
    base_color: Color32,
    italic_color: Color32,
    strikethrough: bool,
) {
    use eframe::egui::{FontId, TextFormat};
    let strike = if strikethrough {
        Stroke::new((font_sz * 0.08).max(0.8), base_color)
    } else {
        Stroke::NONE
    };
    let make_fmt = |bold: bool, italic: bool| TextFormat {
        font_id: if bold {
            crate::theme::heading(font_sz)
        } else {
            FontId::proportional(font_sz)
        },
        color: if italic { italic_color } else { base_color },
        italics: italic,
        line_height: Some(line_height),
        strikethrough: strike,
        ..Default::default()
    };

    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut seg_start = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'*' {
            if let Some(end_rel) = text[i + 2..].find("**") {
                if i > seg_start {
                    job.append(&text[seg_start..i], 0.0, make_fmt(false, false));
                }
                let inner = &text[i + 2..i + 2 + end_rel];
                if !inner.is_empty() {
                    job.append(inner, 0.0, make_fmt(true, false));
                }
                i = i + 2 + end_rel + 2;
                seg_start = i;
                continue;
            }
        } else if bytes[i] == b'*' {
            if let Some(end_rel) = text[i + 1..].find('*')
                && end_rel > 0
            {
                if i > seg_start {
                    job.append(&text[seg_start..i], 0.0, make_fmt(false, false));
                }
                let inner = &text[i + 1..i + 1 + end_rel];
                job.append(inner, 0.0, make_fmt(false, true));
                i = i + 1 + end_rel + 1;
                seg_start = i;
                continue;
            }
        }
        i += 1;
    }
    if seg_start < text.len() {
        job.append(&text[seg_start..], 0.0, make_fmt(false, false));
    }
}

/// Lay out sticky-note text with restrained lightweight Markdown (`**bold**`, `*italic*`,
/// and clickable `- [ ]` / `- [x]` task checkboxes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_sticky_markdown(
    painter: &Painter,
    text: &str,
    max_width: f32,
    max_visual_rows: usize,
    font_sz: f32,
    line_height: f32,
    np: StickyNotePalette,
    zoom: f32,
) -> StickyMarkdownLayout {
    let mut lines_out = Vec::new();
    let mut total_h = 0.0f32;
    let mut rows_used = 0usize;
    let checkbox_indent = 13.5 * zoom.max(0.1);

    for (line_idx, raw_line) in text.lines().enumerate() {
        if rows_used >= max_visual_rows {
            break;
        }
        let trimmed = raw_line.trim_start();
        let (checkbox, content) = if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            (Some((line_idx, false)), rest)
        } else if let Some(rest) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            (Some((line_idx, true)), rest)
        } else {
            (None, raw_line)
        };

        let x_offset = if checkbox.is_some() { checkbox_indent } else { 0.0 };
        let avail_w = (max_width - x_offset).max(8.0);
        let remaining_rows = (max_visual_rows - rows_used).max(1);
        let checked = checkbox.is_some_and(|(_, c)| c);

        let mut job = eframe::egui::text::LayoutJob::default();
        job.wrap.max_width = avail_w;
        job.wrap.max_rows = remaining_rows;
        job.wrap.overflow_character = Some('…');
        let base_col = if checked { np.ink_secondary } else { np.ink_primary };
        let ital_col = if checked {
            np.ink_secondary
        } else {
            lerp_color(np.ink_primary, np.accent_ink, 0.45)
        };
        if content.trim().is_empty() {
            job.append(
                " ",
                0.0,
                eframe::egui::TextFormat {
                    font_id: eframe::egui::FontId::proportional(font_sz),
                    color: base_col,
                    line_height: Some(line_height),
                    ..Default::default()
                },
            );
        } else {
            append_inline_markdown(&mut job, content, font_sz, line_height, base_col, ital_col, checked);
        }
        let galley = painter.layout_job(job);
        let gh = galley.size().y.max(line_height);
        rows_used += galley.rows.len().max(1);
        total_h += gh;
        lines_out.push(StickyMarkdownLine {
            galley,
            checkbox,
            x_offset,
        });
    }

    StickyMarkdownLayout {
        lines: lines_out,
        total_height: total_h,
    }
}

/// Paint a crisp stationery checkbox aligned to the first line of a task item.
pub(crate) fn paint_sticky_checkbox(
    painter: &Painter,
    box_rect: Rect,
    checked: bool,
    np: StickyNotePalette,
    zoom: f32,
) {
    let sw = (0.95 * zoom).max(0.6);
    if checked {
        painter.rect_filled(box_rect, CornerRadius::same((1.5 * zoom).round().clamp(1.0, 4.0) as u8), np.accent_ink);
        let c = box_rect.center();
        let s = box_rect.width() * 0.28;
        painter.line(
            vec![
                Pos2::new(c.x - s, c.y + s * 0.1),
                Pos2::new(c.x - s * 0.2, c.y + s * 0.85),
                Pos2::new(c.x + s * 1.05, c.y - s * 0.75),
            ],
            Stroke::new((1.15 * zoom).max(0.7), Color32::WHITE),
        );
    } else {
        painter.rect_stroke(
            box_rect,
            CornerRadius::same((1.5 * zoom).round().clamp(1.0, 4.0) as u8),
            Stroke::new(sw, with_alpha_factor(np.accent_ink, 0.72)),
            eframe::egui::StrokeKind::Inside,
        );
    }
}
