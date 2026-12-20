//! Stateless custom egui painting & geometry helpers shared across app submodules.
use super::*;

/// Sample a smooth cubic Bézier segment from `p0` to `p3`.
pub(super) fn sample_cubic(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, steps: usize, include_first: bool) -> Vec<Pos2> {
    let start = if include_first { 0 } else { 1 };
    let mut out = Vec::with_capacity(steps + 1);
    for i in start..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x = u * u * u * p0.x
            + 3.0 * u * u * t * p1.x
            + 3.0 * u * t * t * p2.x
            + t * t * t * p3.x;
        let y = u * u * u * p0.y
            + 3.0 * u * u * t * p1.y
            + 3.0 * u * t * t * p2.y
            + t * t * t * p3.y;
        out.push(Pos2::new(x, y));
    }
    out
}

/// Paint a crisp, Plinth-inspired minimalist active tab with clean 7px top corners and
/// a whisper-subtle continuous baseline merging seamlessly into the toolbar surface below.
pub(super) fn paint_active_tab(
    painter: &egui::Painter,
    full_rect: Rect,
    tab_rect: Rect,
    pal: &ThemePalette,
) {
    let xl = tab_rect.left().round() + 0.5;
    let xr = tab_rect.right().round() - 0.5;
    let yt = (tab_rect.top() + 1.0).round() + 0.5;
    let yb = full_rect.bottom().round() - 0.5;
    let yb_fill = full_rect.bottom() + 1.0;

    let r_top = 7.0f32.min((xr - xl) * 0.25);
    let r_u = r_top.round() as u8;
    let fill_rect = Rect::from_min_max(Pos2::new(xl, yt), Pos2::new(xr, yb_fill));
    painter.rect_filled(
        fill_rect,
        CornerRadius {
            nw: r_u,
            ne: r_u,
            sw: 0,
            se: 0,
        },
        pal.bg_surface,
    );

    // Whisper-subtle continuous top + side contour connecting cleanly into the baseline
    let steps = 8usize;
    let k = 0.55f32;
    let top_left = sample_cubic(
        Pos2::new(xl, yt + r_top),
        Pos2::new(xl, yt + r_top * (1.0 - k)),
        Pos2::new(xl + r_top * (1.0 - k), yt),
        Pos2::new(xl + r_top, yt),
        steps,
        true,
    );
    let top_right = sample_cubic(
        Pos2::new(xr - r_top, yt),
        Pos2::new(xr - r_top * (1.0 - k), yt),
        Pos2::new(xr, yt + r_top * (1.0 - k)),
        Pos2::new(xr, yt + r_top),
        steps,
        true,
    );
    let mut contour = Vec::with_capacity(steps * 2 + 6);
    contour.push(Pos2::new(full_rect.left(), yb));
    contour.push(Pos2::new(xl, yb));
    contour.extend_from_slice(&top_left);
    contour.extend_from_slice(&top_right);
    contour.push(Pos2::new(xr, yb));
    contour.push(Pos2::new(full_rect.right(), yb));
    painter.line(contour, Stroke::new(0.85, pal.line_tab));
}

/// Crisp, pixel-aligned single-line input whose text & caret stay strictly vertically centered.
pub(super) fn centered_singleline_input(
    ui: &mut Ui,
    pal: &ThemePalette,
    text: &mut String,
    size: Vec2,
    center_x: bool,
    hint: &str,
    id: Id,
) -> egui::Response {
    centered_singleline_input_with_font(ui, pal, text, size, center_x, hint, id, body())
}

/// Same as `centered_singleline_input`, allowing a dedicated font (e.g. `tabular_body()` for page numbers).
pub(super) fn centered_singleline_input_with_font(
    ui: &mut Ui,
    pal: &ThemePalette,
    text: &mut String,
    size: Vec2,
    center_x: bool,
    hint: &str,
    id: Id,
    font: FontId,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CONTROL_RADIUS, pal.bg_input);

    let pad_x = if center_x { 3.0 } else { 8.0 };
    let inner_h = 20.0f32.min(size.y - 2.0);
    let inner_top = (rect.center().y - inner_h * 0.5).round();
    let inner_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad_x, inner_top),
        Vec2::new((size.x - pad_x * 2.0).max(8.0), inner_h),
    );

    let mut edit = TextEdit::singleline(text)
        .id(id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .vertical_align(Align::Center)
        .text_color(pal.ink_primary)
        .font(font);
    if center_x {
        edit = edit.horizontal_align(Align::Center);
    }
    if !hint.is_empty() {
        edit = edit.hint_text(hint);
    }

    let resp = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| ui.add_sized(inner_rect.size(), edit),
        )
        .inner;

    let focus_t = ui.ctx().animate_bool_with_time(id.with("foc"), resp.has_focus(), 0.12);
    if focus_t > 0.01 {
        ui.painter().rect_stroke(
            rect,
            CONTROL_RADIUS,
            Stroke::new(1.2, with_alpha_factor(pal.brand_accent, 0.65 * focus_t)),
            StrokeKind::Inside,
        );
    }
    resp
}

pub(super) fn paint_paper_edge(painter: &egui::Painter, rect: Rect, pal: &ThemePalette) {
    painter.add(pal.page_shadow.as_shape(rect, CornerRadius::ZERO));
    painter.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, pal.line_hair), StrokeKind::Outside);
}

/// Draw crisp custom open-palm (🤚) or clenched-fist (✊) grab cursor directly at pointer position.
pub(super) fn paint_hand_cursor(painter: &egui::Painter, pos: Pos2, closed: bool) {
    let fill = Color32::from_gray(252);
    let outline = Stroke::new(1.25, Color32::from_gray(30));
    let crease = Stroke::new(1.0, Color32::from_gray(64));

    if !closed {
        // Open palm 🤚 (5 upright fingers + palm silhouette, centered around cursor)
        let pts: Vec<Pos2> = [
            (-5.0, 2.0),
            (-8.5, -1.5),
            (-7.0, -3.5),
            (-4.2, -1.0),
            (-4.5, -8.0),
            (-2.5, -8.5),
            (-2.0, -2.5),
            (-1.5, -9.8),
            (0.8, -9.8),
            (1.0, -2.5),
            (1.8, -9.0),
            (4.0, -8.5),
            (3.6, -2.2),
            (4.6, -6.5),
            (6.5, -5.8),
            (6.0, 3.0),
            (4.0, 7.8),
            (-3.2, 7.8),
            (-5.0, 2.0),
        ]
        .iter()
        .map(|&(dx, dy)| Pos2::new(pos.x + dx, pos.y + dy))
        .collect();
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(pos.x - 4.8, pos.y - 2.0),
                Pos2::new(pos.x + 5.8, pos.y - 2.0),
                Pos2::new(pos.x + 5.8, pos.y + 3.2),
                Pos2::new(pos.x + 3.8, pos.y + 7.6),
                Pos2::new(pos.x - 3.2, pos.y + 7.6),
            ],
            fill,
            Stroke::NONE,
        ));
        // Fill individual fingers cleanly so non-convex gaps remain crisp
        for &(x0, y0, x1, y1) in &[
            (-4.4, -8.2, -2.1, -1.5),
            (-1.4, -9.6, 0.9, -1.5),
            (1.6, -8.8, 3.8, -1.5),
            (4.4, -6.2, 6.2, -1.0),
        ] {
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(pos.x + x0, pos.y + y0), Pos2::new(pos.x + x1, pos.y + y1)),
                MICRO_RADIUS,
                fill,
            );
        }
        // Thumb fill
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(pos.x - 8.2, pos.y - 1.5),
                Pos2::new(pos.x - 6.8, pos.y - 3.3),
                Pos2::new(pos.x - 4.0, pos.y - 0.6),
                Pos2::new(pos.x - 4.8, pos.y + 2.5),
            ],
            fill,
            Stroke::NONE,
        ));
        painter.line(pts, outline);
    } else {
        // Closed clenched fist ✊ while dragging
        let fist_rect = Rect::from_min_max(
            Pos2::new(pos.x - 6.2, pos.y - 4.8),
            Pos2::new(pos.x + 6.2, pos.y + 5.8),
        );
        painter.rect_filled(fist_rect, MICRO_RADIUS, fill);
        painter.rect_stroke(fist_rect, MICRO_RADIUS, outline, StrokeKind::Middle);
        // Curled knuckle creases
        for &kx in &[-2.8, 0.2, 3.2] {
            painter.line_segment(
                [Pos2::new(pos.x + kx, pos.y - 4.6), Pos2::new(pos.x + kx, pos.y - 0.2)],
                crease,
            );
        }
        // Tucked thumb along left-bottom
        painter.line_segment(
            [Pos2::new(pos.x - 6.0, pos.y + 0.8), Pos2::new(pos.x - 1.6, pos.y + 1.8)],
            crease,
        );
    }
}

/// Web/Chromium-style middle-click auto-scroll anchor badge + dynamic directional arrow cursor.
pub(super) fn paint_autoscroll_overlay(
    painter: &egui::Painter,
    anchor: Pos2,
    hover_pos: Option<Pos2>,
    pal: &ThemePalette,
) {
    // Anchor compass disc (subtle semi-opaque circle + center dot + 4 directional ticks)
    let disc_bg = pal.bg_popover.gamma_multiply(0.92);
    painter.circle_filled(anchor, 13.0, disc_bg);
    painter.circle_stroke(anchor, 13.0, Stroke::new(1.0, pal.line_strong));
    painter.circle_filled(anchor, 2.0, pal.ink_primary);
    let tick = Stroke::new(1.15, pal.ink_secondary);
    painter.line(
        vec![
            Pos2::new(anchor.x - 3.0, anchor.y - 5.5),
            Pos2::new(anchor.x, anchor.y - 8.8),
            Pos2::new(anchor.x + 3.0, anchor.y - 5.5),
        ],
        tick,
    );
    painter.line(
        vec![
            Pos2::new(anchor.x - 3.0, anchor.y + 5.5),
            Pos2::new(anchor.x, anchor.y + 8.8),
            Pos2::new(anchor.x + 3.0, anchor.y + 5.5),
        ],
        tick,
    );
    painter.line(
        vec![
            Pos2::new(anchor.x - 5.5, anchor.y - 3.0),
            Pos2::new(anchor.x - 8.8, anchor.y),
            Pos2::new(anchor.x - 5.5, anchor.y + 3.0),
        ],
        tick,
    );
    painter.line(
        vec![
            Pos2::new(anchor.x + 5.5, anchor.y - 3.0),
            Pos2::new(anchor.x + 8.8, anchor.y),
            Pos2::new(anchor.x + 5.5, anchor.y + 3.0),
        ],
        tick,
    );

    // Dynamic Web-style directional arrow right at mouse cursor
    let Some(cur) = hover_pos else {
        return;
    };
    let diff = cur - anchor;
    let dist = diff.length();
    let fill = Color32::WHITE;
    let outline = Stroke::new(1.25, Color32::from_gray(26));

    if dist <= 10.0 {
        // Inside deadzone: crisp centered dot ring
        painter.circle_filled(cur, 3.5, fill);
        painter.circle_stroke(cur, 3.5, outline);
    } else {
        // Point triangular arrow cleanly along movement angle (8-way snapped like Chrome Web auto-scroll)
        let angle = diff.y.atan2(diff.x);
        let snapped = (angle / (std::f32::consts::FRAC_PI_4)).round() * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(snapped.cos(), snapped.sin());
        let perp = Vec2::new(-dir.y, dir.x);

        let tip = cur + dir * 9.0;
        let left_wing = cur - dir * 2.5 + perp * 6.0;
        let right_wing = cur - dir * 2.5 - perp * 6.0;
        let tail = cur - dir * 7.5;

        painter.add(egui::Shape::convex_polygon(
            vec![tip, left_wing, right_wing],
            fill,
            outline,
        ));
        painter.circle_filled(tail, 2.2, fill);
        painter.circle_stroke(tail, 2.2, outline);
    }
}

pub(super) fn dialog_button(ui: &mut Ui, pal: &ThemePalette, label: &str, primary: bool, width: f32) -> bool {
    dialog_button_with_icon(ui, pal, None, label, primary, width)
}

/// Compact borderless pill button for banners, recovery cards, and inline actions
/// (replaces raw `egui::Button` / `small_button` to preserve TocoReader's neutral editorial design language).
pub(super) fn inline_pill_button(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    accent: bool,
) -> bool {
    let font = caption();
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.ink_primary)
        .size()
        .x;
    let w = (tw + 20.0).ceil().max(48.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("ipb"), resp.hovered(), 0.09);
    let (base_bg, hover_bg, ink) = if accent {
        (
            pal.brand_accent_soft,
            with_alpha_factor(pal.brand_accent, if pal.dark { 0.30 } else { 0.22 }),
            pal.accent_ink,
        )
    } else {
        (
            pal.bg_subtle,
            pal.hover_gray,
            lerp_color(pal.ink_secondary, pal.ink_primary, hov),
        )
    };
    let fill = if resp.is_pointer_button_down_on() {
        pal.active_gray
    } else {
        lerp_color(base_bg, hover_bg, hov)
    };
    ui.painter().rect_filled(r, CONTROL_RADIUS, fill);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, font, ink);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Compact danger-tinted inline pill button for explicit override / discard confirmations.
pub(super) fn inline_pill_button_danger(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
) -> bool {
    let font = caption();
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.ink_primary)
        .size()
        .x;
    let w = (tw + 20.0).ceil().max(52.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("ipbd"), resp.hovered(), 0.09);
    let danger = Color32::from_rgb(214, 68, 72);
    let fill = with_alpha_factor(
        danger,
        if resp.is_pointer_button_down_on() {
            0.24
        } else if pal.dark {
            0.14 + 0.08 * hov
        } else {
            0.09 + 0.07 * hov
        },
    );
    ui.painter().rect_filled(r, CONTROL_RADIUS, fill);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, font, danger);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn dialog_button_with_icon(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Option<Icon>,
    label: &str,
    primary: bool,
    width: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let bg = if primary { pal.brand_accent } else { pal.bg_input };
    let ink = if primary { pal.on_accent } else { pal.ink_primary };
    let mix = if resp.is_pointer_button_down_on() { 0.18 } else if resp.hovered() { 0.09 } else { 0.0 };
    ui.painter().rect_filled(r, PILL_RADIUS, lerp_color(bg, pal.ink_primary, mix));
    let mut center = r.center();
    if let Some(icon) = icon {
        let text_w = ui.painter().layout_no_wrap(label.into(), body(), ink).size().x;
        if text_w + 32.0 <= width {
            paint_icon(
                ui.painter(),
                Rect::from_center_size(center - Vec2::new(text_w * 0.5 + 3.0, 0.0), Vec2::splat(16.0)),
                icon,
                ink,
            );
            center.x += 11.0;
        }
    }
    ui.painter().text(center, Align2::CENTER_CENTER, label, body(), ink);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Render an analytically antialiased sleek vertical tapered resize divider:
/// 4-column ribbon mesh with zero-alpha outer feather edges (ZERO staircase jaggies!),
/// sleek 1.1px–1.7px core at the center fading gracefully narrower & dimmer toward both ends.
pub(super) fn paint_tapered_divider(
    painter: egui::Painter,
    x: f32,
    y0: f32,
    y1: f32,
    pal: &ThemePalette,
    intensity: f32,
    dragging: bool,
) {
    if y1 <= y0 + 8.0 || intensity <= 0.01 {
        return;
    }
    let steps: usize = 48;
    let peak_core_hw = if dragging { 0.42 } else { 0.25 };
    let end_core_hw = 0.03;
    let feather = 0.32;
    let base_rgb = if pal.dark { [214u8, 214, 214] } else { [186u8, 186, 186] };
    let peak_alpha = if dragging { 0.36 } else { 0.20 } * intensity.clamp(0.0, 1.0);

    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let y = y0 + (y1 - y0) * t;
        let bell = (std::f32::consts::PI * t).sin().max(0.0).powf(1.35);
        let hw = end_core_hw + (peak_core_hw - end_core_hw) * bell;
        let a = (255.0 * peak_alpha * bell).round().clamp(0.0, 255.0) as u8;
        let core_col = Color32::from_rgba_unmultiplied(base_rgb[0], base_rgb[1], base_rgb[2], a);
        let edge_col = Color32::TRANSPARENT;

        let xs = [x - hw - feather, x - hw, x + hw, x + hw + feather];
        let cols = [edge_col, core_col, core_col, edge_col];
        for (&vx, &vc) in xs.iter().zip(cols.iter()) {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(vx, y),
                uv: Pos2::ZERO,
                color: vc,
            });
        }
        if i > 0 {
            let p = ((i - 1) * 4) as u32;
            let c = (i * 4) as u32;
            for seg in 0..3u32 {
                mesh.indices.extend_from_slice(&[
                    p + seg,
                    p + seg + 1,
                    c + seg,
                    p + seg + 1,
                    c + seg + 1,
                    c + seg,
                ]);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn motion_duration(ctx: &egui::Context, secs: f32) -> f32 {
    if crate::icon_anim::is_reduced_motion(ctx) {
        0.0
    } else {
        secs
    }
}

/// Restrained one-shot entrance progress `[0.0 ..= 1.0]` for popovers and newly opened items.
/// Returns `1.0` immediately when `reduce_motion` is enabled or in static single-frame tests.
pub(super) fn entrance_progress(ctx: &egui::Context, id: Id, duration_secs: f32) -> f32 {
    if crate::icon_anim::is_reduced_motion(ctx) || duration_secs <= 0.0 {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    if now <= 0.0 {
        return 1.0;
    }
    let start: f64 = ctx.data_mut(|d| *d.get_temp_mut_or(id, now));
    let elapsed = (now - start).max(0.0) as f32;
    let t = (elapsed / duration_secs).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease_out_cubic(t)
}

pub(super) fn reset_entrance(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<f64>(id));
}

pub(super) fn strip_shortcut_when_no_alt(ctx: &egui::Context, tip: &str) -> String {
    crate::icons::strip_shortcut_when_no_alt(ctx, tip)
}

pub(super) fn sidebar_mini_button(
    ui: &mut Ui,
    pal: &ThemePalette,
    id: &str,
    icon: Icon,
    active: bool,
    tip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(Id::new((id, "hov")), resp.hovered() && !active, 0.10);
    if active || resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, CONTROL_RADIUS, pal.active_gray);
    } else if hov > 0.01 {
        ui.painter().rect_filled(
            rect,
            CONTROL_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    let ink = if active {
        pal.ink_primary
    } else {
        lerp_color(pal.ink_secondary, pal.ink_primary, hov)
    };
    paint_icon_animated(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        Id::new((id, "ico")),
        icon,
        IconVisualState {
            active,
            hovered: resp.hovered(),
            down: resp.is_pointer_button_down_on(),
            value: None,
        },
        ink,
    );
    let clean_tip = strip_shortcut_when_no_alt(ui.ctx(), tip);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(clean_tip)
}

pub(super) fn menu_row_option(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Option<Icon>,
    label: &str,
    selected: bool,
) -> bool {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 34.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("mrc"), resp.hovered(), 0.09);
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, POPOVER_ITEM_RADIUS, pal.active_gray);
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    if let Some(icon) = icon {
        paint_icon_animated(
            p,
            Rect::from_center_size(rect.left_center() + Vec2::new(16.0, 0.0), Vec2::splat(16.0)),
            resp.id,
            icon,
            IconVisualState {
                active: selected,
                hovered: resp.hovered(),
                down: resp.is_pointer_button_down_on(),
                value: None,
            },
            if selected || resp.hovered() { pal.ink_primary } else { pal.ink_secondary },
        );
    }
    p.text(
        Pos2::new(rect.left() + if icon.is_some() { 38.0 } else { 12.0 }, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    if selected {
        paint_thin_checkmark(
            p,
            Pos2::new(rect.right() - 14.0, rect.center().y),
            pal.accent_ink,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn menu_row(ui: &mut Ui, pal: &ThemePalette, icon: Icon, label: &str, shortcut: &str) -> bool {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("mh"), resp.hovered(), 0.09);
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, POPOVER_ITEM_RADIUS, pal.active_gray);
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    paint_icon_animated(
        p,
        Rect::from_center_size(
            Pos2::new(rect.left() + 16.0, rect.center().y),
            Vec2::splat(16.0),
        ),
        resp.id,
        icon,
        IconVisualState {
            active: false,
            hovered: resp.hovered(),
            down: resp.is_pointer_button_down_on(),
            value: None,
        },
        lerp_color(pal.ink_secondary, pal.ink_primary, hov),
    );
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    if !shortcut.is_empty() && ui.ctx().input(|i| i.modifiers.alt) {
        p.text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut,
            shortcut_font(),
            pal.ink_muted,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn menu_row_cat(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon_key: &str,
    icon_color: Color32,
    label: &str,
    selected: bool,
) -> bool {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 36.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("mhc"), resp.hovered(), 0.09);
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, POPOVER_ITEM_RADIUS, pal.active_gray);
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    paint_category_icon_animated(
        p,
        Rect::from_center_size(
            Pos2::new(rect.left() + 16.0, rect.center().y),
            Vec2::splat(16.5),
        ),
        resp.id,
        icon_key,
        1.85,
        IconVisualState {
            active: selected,
            hovered: resp.hovered(),
            down: resp.is_pointer_button_down_on(),
            value: None,
        },
        icon_color,
    );
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    if selected {
        paint_thin_checkmark(
            p,
            Pos2::new(rect.right() - 14.0, rect.center().y),
            pal.accent_ink,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn menu_row_danger(ui: &mut Ui, pal: &ThemePalette, icon: Icon, label: &str) -> bool {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("mhd"), resp.hovered(), 0.09);
    let p = ui.painter();
    let danger = if pal.dark {
        Color32::from_rgb(242, 102, 108)
    } else {
        Color32::from_rgb(212, 54, 62)
    };
    if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            Color32::from_rgba_unmultiplied(220, 66, 74, (24.0 * hov) as u8),
        );
    }
    paint_icon_animated(
        p,
        Rect::from_center_size(
            Pos2::new(rect.left() + 16.0, rect.center().y),
            Vec2::splat(16.0),
        ),
        resp.id,
        icon,
        IconVisualState {
            active: false,
            hovered: resp.hovered(),
            down: resp.is_pointer_button_down_on(),
            value: None,
        },
        danger,
    );
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        danger,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Cascading submenu trigger row with standard icon on left and subtle chevron on right,
/// strictly aligned to `menu_row` geometry (`left+16` icon center, `left+38` text, `POPOVER_ITEM_RADIUS`).
pub(super) fn menu_row_submenu(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Icon,
    label: &str,
    active: bool,
) -> egui::Response {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(
        resp.id.with("mhs"),
        resp.hovered() || active,
        0.09,
    );
    let p = ui.painter();
    if active {
        p.rect_filled(rect, POPOVER_ITEM_RADIUS, pal.hover_gray);
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    paint_icon_animated(
        p,
        Rect::from_center_size(
            Pos2::new(rect.left() + 16.0, rect.center().y),
            Vec2::splat(16.0),
        ),
        resp.id,
        icon,
        IconVisualState {
            active,
            hovered: resp.hovered(),
            down: resp.is_pointer_button_down_on(),
            value: None,
        },
        lerp_color(pal.ink_secondary, pal.ink_primary, hov),
    );
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    paint_icon(
        p,
        Rect::from_center_size(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Vec2::splat(12.0),
        ),
        Icon::ChevronRight,
        lerp_color(pal.ink_muted, pal.ink_secondary, hov),
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Cascading submenu trigger row displaying the active annotation color dot on the exact
/// `left+16` icon axis (aligning seamlessly with every standard `menu_row` below it).
pub(super) fn menu_row_color_submenu(
    ui: &mut Ui,
    pal: &ThemePalette,
    color: AnnoColor,
    label: &str,
    active: bool,
) -> egui::Response {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(
        resp.id.with("mhcs"),
        resp.hovered() || active,
        0.09,
    );
    let p = ui.painter();
    if active {
        p.rect_filled(rect, POPOVER_ITEM_RADIUS, pal.hover_gray);
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    let dot_c = Pos2::new(rect.left() + 16.0, rect.center().y);
    p.circle_filled(dot_c, 5.5, color.swatch());
    p.circle_stroke(dot_c, 5.5, Stroke::new(1.0, with_alpha_factor(color.stroke(), 0.45)));
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    paint_icon(
        p,
        Rect::from_center_size(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Vec2::splat(12.0),
        ),
        Icon::ChevronRight,
        lerp_color(pal.ink_muted, pal.ink_secondary, hov),
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Color option row inside a cascading color picker submenu (`left+16` dot + label + checkmark).
pub(super) fn menu_row_color_option(
    ui: &mut Ui,
    pal: &ThemePalette,
    color: AnnoColor,
    label: &str,
    selected: bool,
) -> bool {
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("mhco"), resp.hovered(), 0.09);
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, POPOVER_ITEM_RADIUS, pal.active_gray);
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    let dot_c = Pos2::new(rect.left() + 16.0, rect.center().y);
    p.circle_filled(dot_c, 5.5, color.swatch());
    p.circle_stroke(dot_c, 5.5, Stroke::new(1.0, with_alpha_factor(color.stroke(), 0.45)));
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    if selected {
        paint_thin_checkmark(
            p,
            Pos2::new(rect.right() - 14.0, rect.center().y),
            pal.accent_ink,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn hit_center_y(hit: &SearchHit) -> f32 {
    if hit.rects.is_empty() {
        return 0.5;
    }
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for r in &hit.rects {
        min_y = min_y.min(r.y0);
        max_y = max_y.max(r.y1);
    }
    ((min_y + max_y) * 0.5).clamp(0.0, 1.0)
}

pub(super) fn find_note_at(store: &AnnotationStore, page: usize, pt: [f32; 2]) -> Option<u64> {
    store
        .items
        .iter()
        .rev()
        .find(|a| {
            a.page == page
                && matches!(a.kind, AnnotationKind::Note { pos, .. } if (pos[0] - pt[0]).abs() <= 0.025 && (pos[1] - pt[1]).abs() <= 0.025)
        })
        .map(|a| a.id)
}

pub(super) fn paint_rotated_texture(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    rect: Rect,
    rotation_quarters: u8,
) {
    let mut mesh = egui::Mesh::with_texture(tex_id);
    let uvs = match rotation_quarters % 4 {
        0 => [
            Pos2::new(0.0, 0.0),
            Pos2::new(1.0, 0.0),
            Pos2::new(1.0, 1.0),
            Pos2::new(0.0, 1.0),
        ],
        1 => [
            Pos2::new(0.0, 1.0),
            Pos2::new(0.0, 0.0),
            Pos2::new(1.0, 0.0),
            Pos2::new(1.0, 1.0),
        ],
        2 => [
            Pos2::new(1.0, 1.0),
            Pos2::new(0.0, 1.0),
            Pos2::new(0.0, 0.0),
            Pos2::new(1.0, 0.0),
        ],
        _ => [
            Pos2::new(1.0, 0.0),
            Pos2::new(1.0, 1.0),
            Pos2::new(0.0, 1.0),
            Pos2::new(0.0, 0.0),
        ],
    };
    let positions = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    for (pos, uv) in positions.into_iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Composite text highlights directly underneath PDF glyphs using true Multiply (light paper)
/// or luminance-preserving under-ink tinting (NightInvert dark paper), so text stays 100% sharp
/// and never turns washed-out gray.
pub(super) fn composite_highlights_into_rgba(
    clean_rgba: &[u8],
    w: usize,
    h: usize,
    tex_norm: NormRect,
    page: usize,
    annos: &[Annotation],
    tone: PaperTone,
) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || clean_rgba.len() != w * h * 4 {
        return None;
    }
    let span_x = (tex_norm.x1 - tex_norm.x0).max(1e-6);
    let span_y = (tex_norm.y1 - tex_norm.y0).max(1e-6);

    let mut hits: Vec<(NormRect, AnnoColor)> = Vec::new();
    for anno in annos {
        if anno.page != page {
            continue;
        }
        if let AnnotationKind::Highlight { rects, .. } = &anno.kind {
            for &r in rects {
                if r.x1 >= tex_norm.x0
                    && r.x0 <= tex_norm.x1
                    && r.y1 >= tex_norm.y0
                    && r.y0 <= tex_norm.y1
                {
                    hits.push((r, anno.color));
                }
            }
        }
    }
    if hits.is_empty() {
        return None;
    }

    let mut out = clean_rgba.to_vec();
    let is_dark_paper = tone == PaperTone::NightInvert;

    for (r, color) in hits {
        let u0 = (r.x0 - tex_norm.x0) / span_x;
        let u1 = (r.x1 - tex_norm.x0) / span_x;
        let v0 = (r.y0 - tex_norm.y0) / span_y;
        let v1 = (r.y1 - tex_norm.y0) / span_y;

        let px0 = ((u0 * w as f32).floor() as isize - 2).clamp(0, w as isize) as usize;
        let px1 = ((u1 * w as f32).ceil() as isize + 2).clamp(0, w as isize) as usize;
        let py0 = ((v0 * h as f32).floor() as isize - 1).clamp(0, h as isize) as usize;
        let py1 = ((v1 * h as f32).ceil() as isize + 1).clamp(0, h as isize) as usize;
        if px0 >= px1 || py0 >= py1 {
            continue;
        }

        if is_dark_paper {
            let hl = color.highlight_dark_paper_rgb();
            let add_r = (hl[0] as f32 - 34.0).max(0.0);
            let add_g = (hl[1] as f32 - 34.0).max(0.0);
            let add_b = (hl[2] as f32 - 34.0).max(0.0);
            for y in py0..py1 {
                let row = y * w;
                for x in px0..px1 {
                    let idx = (row + x) * 4;
                    let cr = out[idx];
                    let cg = out[idx + 1];
                    let cb = out[idx + 2];
                    let lum = cr.max(cg).max(cb);
                    let ink_t = ((lum as f32 - 34.0) / 194.0).clamp(0.0, 1.0);
                    let paper_w = (1.0 - ink_t).powf(1.25);
                    out[idx] = (cr as f32 + add_r * paper_w).min(255.0) as u8;
                    out[idx + 1] = (cg as f32 + add_g * paper_w).min(255.0) as u8;
                    out[idx + 2] = (cb as f32 + add_b * paper_w).min(255.0) as u8;
                }
            }
        } else {
            let hl = color.highlight_multiply_rgb();
            for y in py0..py1 {
                let row = y * w;
                for x in px0..px1 {
                    let idx = (row + x) * 4;
                    out[idx] = ((out[idx] as u32 * hl[0] as u32) / 255) as u8;
                    out[idx + 1] = ((out[idx + 1] as u32 * hl[1] as u32) / 255) as u8;
                    out[idx + 2] = ((out[idx + 2] as u32 * hl[2] as u32) / 255) as u8;
                }
            }
        }
    }

    Some(out)
}

/// Format a filename into up to 2 centered lines while prioritizing the end of the filename
/// (strips `.pdf` suffix, wraps naturally into 2 lines when possible, or uses `…` at the start
/// of line 2 so both opening context and the distinguishing ending remain visible).
pub(super) fn layout_two_line_filename_end_priority(
    painter: &egui::Painter,
    raw_name: &str,
    font: &FontId,
    max_w: f32,
) -> (String, Option<String>) {
    let clean = raw_name
        .strip_suffix(".pdf")
        .or_else(|| raw_name.strip_suffix(".PDF"))
        .unwrap_or(raw_name);
    let measure = |s: &str| -> f32 {
        painter
            .layout_no_wrap(s.to_owned(), font.clone(), Color32::BLACK)
            .size()
            .x
    };
    if measure(clean) <= max_w {
        return (clean.to_owned(), None);
    }

    let chars: Vec<char> = clean.chars().collect();
    // Binary search longest prefix fitting line 1
    let mut lo = 1usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().collect();
        if measure(&cand) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let line1_raw: String = chars[..lo].iter().collect();
    let rest_raw: String = chars[lo..].iter().collect();
    if measure(&rest_raw) <= max_w {
        // Prefer breaking on a natural separator ('_', '-', ' ') if it avoids awkward 1-2 char orphans on line 2
        if chars.len() - lo <= 3 {
            let mut best_split = lo;
            for idx in (lo.saturating_sub(6).max(2)..=lo).rev() {
                let prev_ch = chars[idx - 1];
                if matches!(prev_ch, '_' | '-' | ' ' | '—' | '·') {
                    let candidate_tail: String = chars[idx..].iter().collect();
                    if measure(&candidate_tail) <= max_w {
                        best_split = idx;
                        break;
                    }
                }
            }
            if best_split != lo {
                return (
                    chars[..best_split].iter().collect(),
                    Some(chars[best_split..].iter().collect()),
                );
            }
        }
        return (line1_raw, Some(rest_raw));
    }
    let line1 = line1_raw;

    // Longer than 2 lines: keep line 1 prefix and preserve the longest tail on line 2 with leading "…"
    let ell_w = measure("…");
    let avail2 = (max_w - ell_w).max(12.0);
    let mut keep_tail = 1usize;
    let mut lo2 = 1usize;
    let mut hi2 = chars.len().saturating_sub(lo);
    while lo2 <= hi2 {
        let mid = (lo2 + hi2) / 2;
        let tail: String = chars[chars.len() - mid..].iter().collect();
        if measure(&tail) <= avail2 {
            keep_tail = mid;
            lo2 = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi2 = mid - 1;
        }
    }
    let tail_str: String = chars[chars.len().saturating_sub(keep_tail)..].iter().collect();
    (line1, Some(format!("…{tail_str}")))
}

/// Adapt physical signature ink color for dark paper (`NightInvert`) so ink black / fountain blue
/// remain crisp and legible on `#171717` dark pages while preserving authentic colors on PDF export.
pub(super) fn display_signature_ink(ink_rgb: [u8; 3], dark_surface: bool) -> Color32 {
    if !dark_surface {
        return Color32::from_rgb(ink_rgb[0], ink_rgb[1], ink_rgb[2]);
    }
    let luma = 0.299 * ink_rgb[0] as f32 + 0.587 * ink_rgb[1] as f32 + 0.114 * ink_rgb[2] as f32;
    if luma < 52.0 && (ink_rgb[0].abs_diff(ink_rgb[2]) < 18) {
        // Ink Black -> warm ivory on dark cardstock/paper
        Color32::from_rgb(234, 230, 222)
    } else if ink_rgb[2] > ink_rgb[0] + 40 {
        // Fountain Blue -> crisp luminous blue
        Color32::from_rgb(130, 182, 255)
    } else if ink_rgb[0] > ink_rgb[2] + 60 {
        // Seal Red -> luminous vermilion
        Color32::from_rgb(242, 118, 118)
    } else {
        Color32::from_rgb(
            ink_rgb[0].saturating_add(140),
            ink_rgb[1].saturating_add(140),
            ink_rgb[2].saturating_add(140),
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_annotation(
    painter: &egui::Painter,
    anno: &Annotation,
    page_rect: Rect,
    rotation_quarters: u8,
    zoom: f32,
    selected: bool,
    anim_t: f32,
    has_page_tex: bool,
    paper_is_dark: bool,
) {
    let t = anim_t.clamp(0.0, 1.0);
    let z = zoom.max(0.05);
    match &anno.kind {
        AnnotationKind::Highlight { rects, .. } => {
            // Highlights are composited underneath the PDF text inside the page bitmap via Multiply
            // so text stays 100% razor-sharp black (never washed-out gray).
            let n = rects.len().max(1);
            let hl_rad = (2.5 * z).round().clamp(1.0, 255.0) as u8;
            for (idx, r) in rects.iter().enumerate() {
                let sr = r
                    .to_screen_rect(page_rect, rotation_quarters)
                    .expand2(Vec2::new(1.2 * z, 0.8 * z));
                if !has_page_tex {
                    painter.rect_filled(sr, CornerRadius::same(hl_rad), anno.color.highlight_fill());
                }
                if t < 0.995 {
                    let seg_start = (idx as f32 / n as f32) * 0.40;
                    let seg_t = ((t - seg_start) / (1.0 - seg_start).max(0.01)).clamp(0.0, 1.0);
                    let fade = (1.0 - t).clamp(0.0, 1.0);
                    let p0 = Pos2::new(sr.left() + z, sr.bottom() - 0.5 * z);
                    let p1 = Pos2::new(sr.left() + (sr.width() - 2.0 * z).max(0.0) * seg_t, sr.bottom() - 0.5 * z);
                    painter.line_segment(
                        [p0, p1],
                        Stroke::new((1.5 * z).max(0.5), with_alpha_factor(anno.color.stroke(), fade * 0.9)),
                    );
                }
                if selected {
                    let p0 = Pos2::new(sr.left() + 1.5 * z, sr.bottom() - 0.5 * z);
                    let p1 = Pos2::new(sr.right() - 1.5 * z, sr.bottom() - 0.5 * z);
                    painter.line_segment(
                        [p0, p1],
                        Stroke::new((1.5 * z).max(0.5), with_alpha_factor(anno.color.stroke(), 0.9)),
                    );
                }
            }
        }
        AnnotationKind::Underline { rects, width, .. } => {
            // Standardized PDF point thickness scaled 1:1 with zoom
            let base_w = width.clamp(0.8, 6.0);
            let sw = ((if selected { base_w + 0.45 } else { base_w }) * z).max(0.5);
            let stroke = Stroke::new(sw, with_alpha_factor(anno.color.stroke(), 0.4 + 0.6 * t));
            for r in rects {
                let p0 = norm_to_screen([r.x0, r.y1], page_rect, rotation_quarters);
                let p1_full = norm_to_screen([r.x1, r.y1], page_rect, rotation_quarters);
                let p1 = Pos2::new(
                    p0.x + (p1_full.x - p0.x) * t,
                    p0.y + (p1_full.y - p0.y) * t,
                );
                painter.line_segment([p0, p1], stroke);
            }
        }
        AnnotationKind::Strikeout { rects, width, .. } => {
            let base_w = width.clamp(0.8, 6.0);
            let sw = ((if selected { base_w + 0.45 } else { base_w }) * z).max(0.5);
            let stroke = Stroke::new(sw, with_alpha_factor(anno.color.stroke(), 0.4 + 0.6 * t));
            for r in rects {
                let my = r.y0 + (r.y1 - r.y0) * 0.50;
                let p0 = norm_to_screen([r.x0, my], page_rect, rotation_quarters);
                let p1_full = norm_to_screen([r.x1, my], page_rect, rotation_quarters);
                let p1 = Pos2::new(
                    p0.x + (p1_full.x - p0.x) * t,
                    p0.y + (p1_full.y - p0.y) * t,
                );
                painter.line_segment([p0, p1], stroke);
            }
        }
        AnnotationKind::RectBox { rect, width } => {
            let sr = rect.to_screen_rect(page_rect, rotation_quarters);
            let fill = Color32::from_rgba_unmultiplied(
                anno.color.swatch().r(),
                anno.color.swatch().g(),
                anno.color.swatch().b(),
                ((if selected { 36.0 } else { 20.0 }) * t) as u8,
            );
            let sw = ((if selected { width + 0.6 } else { *width }) * z).max(0.5);
            let rad = (3.5 * z).round().clamp(1.0, 255.0) as u8;
            painter.rect_filled(sr, CornerRadius::same(rad), fill);
            painter.rect_stroke(
                sr,
                CornerRadius::same(rad),
                Stroke::new(sw, with_alpha_factor(anno.color.stroke(), t)),
                StrokeKind::Inside,
            );
            if selected {
                let handle_c = norm_to_screen([rect.x1, rect.y1], page_rect, rotation_quarters);
                let hr = (4.2 * z).clamp(3.2, 7.5);
                painter.circle_filled(handle_c, hr, Color32::WHITE);
                painter.circle_stroke(handle_c, hr, Stroke::new(1.5, Color32::from_rgb(37, 114, 232)));
            }
        }
        AnnotationKind::Freehand { points, width } => {
            if points.len() >= 2 {
                let pts: Vec<Pos2> = points
                    .iter()
                    .map(|&p| norm_to_screen(p, page_rect, rotation_quarters))
                    .collect();
                let sw = ((if selected { width + 0.6 } else { *width }) * z).max(0.5);
                painter.line(
                    pts.clone(),
                    Stroke::new(sw, with_alpha_factor(anno.color.stroke(), t)),
                );
                if selected {
                    let bb = Rect::from_points(&pts).expand(4.0 * z);
                    painter.rect_stroke(
                        bb,
                        MICRO_RADIUS,
                        Stroke::new(1.0, with_alpha_factor(Color32::from_rgb(37, 114, 232), 0.72)),
                        StrokeKind::Outside,
                    );
                }
            }
        }
        AnnotationKind::Note { pos, .. } => {
            let center = norm_to_screen(*pos, page_rect, rotation_quarters);
            let scale = (0.65 + 0.35 * t) * z;
            let radius = 8.5 * scale;
            painter.circle_filled(center, radius, with_alpha_factor(anno.color.swatch(), t));
            painter.circle_stroke(
                center,
                radius,
                Stroke::new((1.4 * z).max(0.5), with_alpha_factor(Color32::WHITE, 0.92 * t)),
            );
            let lw = 3.4 * scale;
            let ink = with_alpha_factor(Color32::WHITE, 0.95 * t);
            let line_w = (1.2 * z).max(0.5);
            painter.line_segment(
                [Pos2::new(center.x - lw, center.y - 1.5 * scale), Pos2::new(center.x + lw, center.y - 1.5 * scale)],
                Stroke::new(line_w, ink),
            );
            painter.line_segment(
                [Pos2::new(center.x - lw, center.y + 1.7 * scale), Pos2::new(center.x + lw * 0.55, center.y + 1.7 * scale)],
                Stroke::new(line_w, ink),
            );
        }
        AnnotationKind::FreeText {
            pos,
            content,
            font_size,
        } => {
            let sp = norm_to_screen(*pos, page_rect, rotation_quarters);
            let sz = (*font_size * z).max(1.0);
            if !content.trim().is_empty() {
                let text_col = if paper_is_dark {
                    anno.color.note_ink_accent(true)
                } else {
                    anno.color.stroke()
                };
                let galley = painter.layout(
                    content.clone(),
                    FontId::proportional(sz),
                    text_col,
                    (page_rect.right() - sp.x - 10.0 * z).max(12.0),
                );
                if selected {
                    let bg = Rect::from_min_size(sp, galley.size()).expand(4.0 * z);
                    painter.rect_filled(
                        bg,
                        MICRO_RADIUS,
                        Color32::from_rgba_unmultiplied(37, 114, 232, 16),
                    );
                    painter.rect_stroke(
                        bg,
                        MICRO_RADIUS,
                        Stroke::new(1.15, Color32::from_rgb(37, 114, 232)),
                        StrokeKind::Outside,
                    );
                }
                painter.galley(sp, galley, text_col);
            } else if selected {
                let placeholder_r = Rect::from_min_size(sp, Vec2::new(64.0 * z, sz + 6.0 * z));
                painter.rect_stroke(
                    placeholder_r,
                    MICRO_RADIUS,
                    Stroke::new(1.0, Color32::from_rgb(37, 114, 232)),
                    StrokeKind::Outside,
                );
            }
        }
        AnnotationKind::Signature {
            rect,
            strokes,
            ink_rgb,
            ..
        } => {
            let sr = rect.to_screen_rect(page_rect, rotation_quarters);
            let ink = with_alpha_factor(display_signature_ink(*ink_rgb, paper_is_dark), t);
            let sw = (1.85 * z).max(0.8);
            for stroke in strokes {
                if stroke.len() < 2 {
                    continue;
                }
                let pts: Vec<Pos2> = stroke
                    .iter()
                    .map(|&[sx, sy]| {
                        let nx = rect.x0 + sx * rect.width();
                        let ny = rect.y0 + sy * rect.height();
                        norm_to_screen([nx, ny], page_rect, rotation_quarters)
                    })
                    .collect();
                painter.line(pts, Stroke::new(sw, ink));
            }
            if selected {
                let sel_col = Color32::from_rgb(37, 114, 232);
                let box_r = sr.expand(3.0 * z);
                painter.rect_filled(
                    box_r,
                    MICRO_RADIUS,
                    Color32::from_rgba_unmultiplied(37, 114, 232, 14),
                );
                painter.rect_stroke(
                    box_r,
                    MICRO_RADIUS,
                    Stroke::new(1.15, sel_col),
                    StrokeKind::Outside,
                );
                // Bottom-right circular resize handle
                let handle_c = norm_to_screen([rect.x1, rect.y1], page_rect, rotation_quarters);
                let hr = (4.5 * z).clamp(3.5, 7.5);
                painter.circle_filled(handle_c, hr, Color32::WHITE);
                painter.circle_stroke(handle_c, hr, Stroke::new(1.5, sel_col));
            }
        }
    }

    if let Some(badge_pt) = anno.comment_badge_norm() {
        let sp = norm_to_screen(badge_pt, page_rect, rotation_quarters);
        let c = Pos2::new(sp.x + 4.8 * z, sp.y - 1.0 * z);
        let badge_r = if selected { 4.4 * z } else { 3.8 * z };
        if selected {
            painter.circle_stroke(
                c,
                badge_r + 1.8 * z,
                Stroke::new((1.1 * z).max(0.5), with_alpha_factor(anno.color.stroke(), 0.55)),
            );
        }
        painter.circle_filled(c, badge_r, anno.color.swatch());
        painter.circle_stroke(
            c,
            badge_r,
            Stroke::new((1.0 * z).max(0.5), Color32::WHITE),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_active_drag_preview(
    painter: &egui::Painter,
    drag: &ActiveDrag,
    page_idx: usize,
    page_rect: Rect,
    rotation_quarters: u8,
    zoom: f32,
    color: AnnoColor,
    stroke_width: f32,
) {
    let z = zoom.max(0.2);
    match drag {
        ActiveDrag::RectShape {
            page,
            start,
            current,
            kind,
        } if *page == page_idx => {
            let r = NormRect::from_two_points(*start, *current);
            let sr = r.to_screen_rect(page_rect, rotation_quarters);
            match kind {
                RectDragKind::RectBox => {
                    let fill = Color32::from_rgba_unmultiplied(
                        color.swatch().r(),
                        color.swatch().g(),
                        color.swatch().b(),
                        22,
                    );
                    painter.rect_filled(sr, MICRO_RADIUS, fill);
                    painter.rect_stroke(
                        sr,
                        MICRO_RADIUS,
                        Stroke::new((stroke_width * z).max(1.0), color.stroke()),
                        StrokeKind::Inside,
                    );
                }
                RectDragKind::FallbackHighlight => {
                    painter.rect_filled(sr, MICRO_RADIUS, color.highlight_fill());
                }
                RectDragKind::FallbackUnderline => {
                    let p0 = norm_to_screen([r.x0, r.y1], page_rect, rotation_quarters);
                    let p1 = norm_to_screen([r.x1, r.y1], page_rect, rotation_quarters);
                    painter.line_segment([p0, p1], Stroke::new((1.35 * z).max(0.9), color.stroke()));
                }
                RectDragKind::FallbackStrikeout => {
                    let my = r.y0 + (r.y1 - r.y0) * 0.50;
                    let p0 = norm_to_screen([r.x0, my], page_rect, rotation_quarters);
                    let p1 = norm_to_screen([r.x1, my], page_rect, rotation_quarters);
                    painter.line_segment([p0, p1], Stroke::new((1.2 * z).max(0.85), color.stroke()));
                }
                RectDragKind::Snapshot => {
                    painter.rect_filled(
                        sr,
                        CornerRadius::ZERO,
                        Color32::from_gray(128).gamma_multiply(0.22),
                    );
                    painter.rect_stroke(
                        sr,
                        CornerRadius::ZERO,
                        Stroke::new(1.4, Color32::from_gray(113)),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        ActiveDrag::Freehand { page, points } if *page == page_idx && points.len() >= 2 => {
            let pts: Vec<Pos2> = points
                .iter()
                .map(|&p| norm_to_screen(p, page_rect, rotation_quarters))
                .collect();
            painter.line(pts, Stroke::new((stroke_width * z).max(1.0), color.stroke()));
        }
        _ => {}
    }
}
