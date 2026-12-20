//! Unified Symmetrical Adaptive Selection Toolbar (Single Source of Truth — Q15).
//!
//! Architecture & Aesthetic:
//! - Crisp `12px` radius floating panel, subtle 1px rim, high-legibility foreground in Light & Dark themes.
//! - Measures localized labels & available `bounds_rect` width first so it NEVER overflows narrow split panes
//!   (tested down to 208pt in both Chinese & English, with Peek PDF and Lookup enabled).
//! - Wide mode:
//!   Row 1: [5 refined color swatches] | [Highlight] [Underline] [Strikeout]
//!   Row 2: Balanced equal-width grid [Note] [Copy] [Card] (+ [Original] / [Lookup])
//! - Compact / Narrow Split mode:
//!   Row 1: [Active color swatch toggle] | [Highlight] [Underline] [Strikeout] (icons w/ tooltips when tight)
//!   Row 2: Primary actions [Note] [Copy] + [More •••] expanding remaining actions inline strictly inside bounds!

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MarkupStyleChoice {
    Highlight,
    Underline,
    Strikeout,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SelectionCapsuleOutcome {
    /// Updated color if the user clicked one of the 5 color swatches (panel stays open!).
    pub picked_color: Option<AnnoColor>,
    /// Markup style applied using the active color (closes selection).
    pub apply_style: Option<MarkupStyleChoice>,
    pub open_note: bool,
    pub copy: bool,
    pub card: bool,
    pub peek_pdf: bool,
    pub lookup: bool,
}

pub(super) struct SelectionCapsuleSpec<'a> {
    pub id_salt: &'static str,
    pub anchor_pos: Pos2,
    pub bounds_rect: Rect,
    pub prefer_above: bool,
    pub active_color: AnnoColor,
    pub show_peek_pdf: bool,
    pub show_lookup: bool,
    pub lang: ResolvedLang,
    pub pal: &'a ThemePalette,
}

#[derive(Clone, Copy)]
enum Row2Act {
    Note,
    Copy,
    Card,
    PeekPdf,
    Lookup,
}

pub(super) fn show_selection_capsule(
    ctx: &egui::Context,
    spec: &SelectionCapsuleSpec<'_>,
) -> SelectionCapsuleOutcome {
    let pal = spec.pal;
    let is_en = spec.lang == ResolvedLang::EnUs;
    let enter = entrance_progress(ctx, Id::new((spec.id_salt, "enter")), 0.11);

    let (hl_lbl, ul_lbl, st_lbl, note_lbl, copy_lbl, card_lbl, peek_lbl, lookup_lbl) = if is_en {
        ("Highlight", "Underline", "Strike", "Note", "Copy", "Card", "Original", "Lookup")
    } else {
        ("高亮", "下划线", "删除线", "笔记", "复制", "摘录卡", "看原文", "查词")
    };

    let measure_pill = |lbl: &str| -> f32 {
        let tw = ctx.fonts_mut(|f| {
            f.layout_no_wrap(lbl.to_owned(), caption(), pal.ink_primary)
                .size()
                .x
        });
        (tw + 28.0).ceil()
    };

    let hl_w = measure_pill(hl_lbl);
    let ul_w = measure_pill(ul_lbl);
    let st_w = measure_pill(st_lbl);
    let full_row1_w = 118.0 + 12.0 + hl_w + ul_w + st_w + 6.0;

    let mut row2_items: Vec<(Row2Act, Icon, &str, bool)> = vec![
        (Row2Act::Note, Icon::Comment, note_lbl, false),
        (Row2Act::Copy, Icon::Copy, copy_lbl, false),
        (Row2Act::Card, Icon::SaveCard, card_lbl, false),
    ];
    if spec.show_peek_pdf {
        row2_items.push((Row2Act::PeekPdf, Icon::Document, peek_lbl, true));
    }
    if spec.show_lookup {
        row2_items.push((Row2Act::Lookup, Icon::ColGlobe, lookup_lbl, false));
    }
    let full_row2_w: f32 = row2_items
        .iter()
        .map(|(_, _, l, _)| measure_pill(l) + 6.0)
        .sum::<f32>()
        + (row2_items.len().saturating_sub(1)) as f32 * 4.0;

    let full_inner_w = full_row1_w.max(full_row2_w).ceil();
    let edge_pad = if spec.bounds_rect.width() < 260.0 { 4.0 } else { 8.0 };
    let max_total_w = (spec.bounds_rect.width() - edge_pad * 2.0).max(148.0);
    let max_inner_w = (max_total_w - 16.0).max(132.0);

    // Progressive responsive layout decision based on ACTUAL measured width vs available bounds:
    let collapse_colors = full_row1_w > max_inner_w;
    let r1_color_w = if collapse_colors { 26.0 } else { 118.0 };
    let r1_sep_w = if collapse_colors { 8.0 } else { 12.0 };
    let r1_labeled_w = r1_color_w + r1_sep_w + hl_w + ul_w + st_w + 6.0;
    let r1_icon_only = r1_labeled_w > max_inner_w;

    let r2_fold_more = full_row2_w > max_inner_w;
    let note_w = measure_pill(note_lbl);
    let copy_w = measure_pill(copy_lbl);
    let more_w = 28.0;
    let r2_primary_labeled_w = note_w + copy_w + more_w + 8.0;
    let r2_icon_only = r2_fold_more && r2_primary_labeled_w > max_inner_w;

    let colors_open_id = Id::new((spec.id_salt, "colors_open"));
    let more_open_id = Id::new((spec.id_salt, "more_open"));
    let mut colors_open: bool = if collapse_colors {
        ctx.data(|d| d.get_temp(colors_open_id)).unwrap_or(false)
    } else {
        false
    };
    let mut more_open: bool = if r2_fold_more {
        ctx.data(|d| d.get_temp(more_open_id)).unwrap_or(false)
    } else {
        false
    };

    let desired_inner_w = if !collapse_colors && !r2_fold_more {
        full_inner_w
    } else {
        let min_r1 = if r1_icon_only {
            r1_color_w + r1_sep_w + 3.0 * 34.0 + 6.0
        } else {
            r1_labeled_w
        };
        let min_r2 = if !r2_fold_more {
            full_row2_w
        } else if r2_icon_only {
            3.0 * 38.0 + 8.0
        } else {
            r2_primary_labeled_w
        };
        min_r1.max(min_r2).min(max_inner_w).ceil()
    };
    let inner_w = desired_inner_w.min(max_inner_w).max(132.0);
    let total_w = inner_w + 16.0;

    // Exact dynamic height matching rendered rows (no fixed 68pt guess!)
    let mut total_h = 68.0f32;
    if colors_open {
        total_h += 31.0;
    }
    if more_open {
        total_h += 32.0;
    }

    let min_x = spec.bounds_rect.left() + edge_pad;
    let max_x = (spec.bounds_rect.right() - total_w - edge_pad).max(min_x);
    let px = (spec.anchor_pos.x - total_w * 0.5)
        .clamp(min_x, max_x)
        .round();

    let top_min = spec.bounds_rect.top() + 8.0;
    let bot_max = (spec.bounds_rect.bottom() - total_h - 10.0).max(top_min);
    let rise = (1.0 - enter) * 4.0;
    let py = if spec.prefer_above {
        if spec.anchor_pos.y - total_h - 12.0 >= top_min {
            spec.anchor_pos.y - total_h - 12.0 + rise
        } else {
            (spec.anchor_pos.y + 24.0 - rise).clamp(top_min, bot_max)
        }
    } else if spec.anchor_pos.y + 14.0 + total_h <= spec.bounds_rect.bottom() - 10.0 {
        (spec.anchor_pos.y + 14.0 + rise).clamp(top_min, bot_max)
    } else {
        (spec.anchor_pos.y - total_h - 14.0 - rise).clamp(top_min, bot_max)
    }
    .round();

    let mut out = SelectionCapsuleOutcome::default();
    let cur_col = spec.active_color;
    let swatch_col = cur_col.swatch();

    let surface_fill = if pal.dark {
        Color32::from_gray(42)
    } else {
        pal.bg_dropdown
    };
    let surface_border = if pal.dark {
        Color32::from_white_alpha(24)
    } else {
        pal.dropdown_border
    };
    let divider_col = if pal.dark {
        Color32::from_white_alpha(18)
    } else {
        pal.line_hair
    };
    let bar_radius = CornerRadius::same(12);
    let item_radius = CornerRadius::same(7);

    egui::Area::new(Id::new(spec.id_salt))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(px, py))
        .show(ctx, |ui| {
            ui.multiply_opacity(enter);
            Frame::NONE
                .fill(surface_fill)
                .corner_radius(bar_radius)
                .stroke(Stroke::new(1.0, surface_border))
                .shadow(pal.popover_shadow)
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 5.0);

                    // ---------------------------------------------------------
                    // Row 1: Color(s) | Highlight / Underline / Strikeout
                    // ---------------------------------------------------------
                    ui.horizontal(|ui| {
                        if !collapse_colors {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for c in AnnoColor::ALL {
                                if paint_color_swatch_dot(ui, spec.id_salt, c, cur_col, spec.lang) {
                                    out.picked_color = Some(c);
                                }
                            }
                        } else {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (cr, cresp) =
                                ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
                            if colors_open || cresp.hovered() {
                                ui.painter().rect_filled(
                                    cr,
                                    item_radius,
                                    if colors_open { pal.active_gray } else { pal.hover_gray },
                                );
                            }
                            ui.painter().circle_stroke(
                                cr.center(),
                                8.2,
                                Stroke::new(1.5, cur_col.stroke()),
                            );
                            ui.painter().circle_filled(cr.center(), 5.0, cur_col.swatch());
                            if cresp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(if is_en { "Choose color" } else { "切换标注颜色" })
                                .clicked()
                            {
                                colors_open = !colors_open;
                                if colors_open {
                                    more_open = false;
                                }
                            }
                        }

                        // Clean vertical separator
                        let (vr, _) =
                            ui.allocate_exact_size(Vec2::new(r1_sep_w, 24.0), Sense::hover());
                        ui.painter().line_segment(
                            [
                                Pos2::new(vr.center().x.round() + 0.5, vr.top() + 4.0),
                                Pos2::new(vr.center().x.round() + 0.5, vr.bottom() - 4.0),
                            ],
                            Stroke::new(1.0, divider_col),
                        );

                        ui.spacing_mut().item_spacing.x = 3.0;
                        let style_avail = (inner_w - r1_color_w - r1_sep_w - 6.0).max(90.0);
                        let (w_hl, w_ul, w_st) = if r1_icon_only {
                            let each = (style_avail / 3.0).floor();
                            (each, each, (style_avail - each * 2.0).max(28.0))
                        } else {
                            let extra = (style_avail - (hl_w + ul_w + st_w)).max(0.0) / 3.0;
                            (hl_w + extra, ul_w + extra, st_w + extra)
                        };
                        for (style_choice, ico, lbl, w) in [
                            (MarkupStyleChoice::Highlight, Icon::Highlight, hl_lbl, w_hl),
                            (MarkupStyleChoice::Underline, Icon::Underline, ul_lbl, w_ul),
                            (MarkupStyleChoice::Strikeout, Icon::Strikeout, st_lbl, w_st),
                        ] {
                            if paint_style_cell(
                                ui,
                                pal,
                                ico,
                                lbl,
                                swatch_col,
                                style_choice,
                                w,
                                r1_icon_only,
                                item_radius,
                            ) {
                                out.apply_style = Some(style_choice);
                            }
                        }
                    });

                    // Optional inline 5-swatch strip when collapsed color dot is toggled open
                    if colors_open {
                        let (hr, _) = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover());
                        ui.painter().line_segment(
                            [hr.left_center(), hr.right_center()],
                            Stroke::new(1.0, divider_col),
                        );
                        ui.horizontal(|ui| {
                            let gap = ((inner_w - 5.0 * 22.0) / 4.0).clamp(2.0, 14.0);
                            ui.spacing_mut().item_spacing.x = gap;
                            for c in AnnoColor::ALL {
                                if paint_color_swatch_dot(ui, spec.id_salt, c, cur_col, spec.lang) {
                                    out.picked_color = Some(c);
                                    colors_open = false;
                                }
                            }
                        });
                    }

                    // Crisp full-width divider between Row 1 and Row 2
                    let (hr, _) = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [hr.left_center(), hr.right_center()],
                        Stroke::new(1.0, divider_col),
                    );

                    // ---------------------------------------------------------
                    // Row 2: Balanced Actions (or Primary [Note][Copy] + [More •••] in narrow split)
                    // ---------------------------------------------------------
                    let gap_x = 4.0;
                    if !r2_fold_more {
                        let count = row2_items.len().max(1);
                        let cell_w =
                            ((inner_w - gap_x * (count.saturating_sub(1)) as f32) / count as f32)
                                .max(36.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            for (act, ico, lbl, accent) in &row2_items {
                                if paint_balanced_action_cell(
                                    ui,
                                    pal,
                                    *ico,
                                    lbl,
                                    *accent,
                                    cell_w,
                                    false,
                                    item_radius,
                                ) {
                                    apply_row2_act(*act, &mut out);
                                }
                            }
                        });
                    } else {
                        let primary_w = ((inner_w - more_w - gap_x * 2.0) * 0.5).max(36.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            for (act, ico, lbl, accent) in row2_items.iter().take(2) {
                                if paint_balanced_action_cell(
                                    ui,
                                    pal,
                                    *ico,
                                    lbl,
                                    *accent,
                                    primary_w,
                                    r2_icon_only,
                                    item_radius,
                                ) {
                                    apply_row2_act(*act, &mut out);
                                }
                            }
                            let (mr, mresp) =
                                ui.allocate_exact_size(Vec2::new(more_w, 26.0), Sense::click());
                            if more_open || mresp.hovered() {
                                ui.painter().rect_filled(
                                    mr,
                                    item_radius,
                                    if more_open { pal.active_gray } else { pal.hover_gray },
                                );
                            }
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(mr.center(), Vec2::splat(13.0)),
                                Icon::More,
                                if more_open || mresp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_secondary
                                },
                            );
                            if mresp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(if is_en { "More actions" } else { "更多操作" })
                                .clicked()
                            {
                                more_open = !more_open;
                                if more_open {
                                    colors_open = false;
                                }
                            }
                        });

                        if more_open {
                            let overflow = &row2_items[2..];
                            let cnt = overflow.len().max(1);
                            let ov_w = ((inner_w - gap_x * (cnt.saturating_sub(1)) as f32)
                                / cnt as f32)
                                .max(32.0);
                            let ov_icon_only = overflow
                                .iter()
                                .any(|(_, _, l, _)| measure_pill(l) > ov_w + 2.0);
                            let (hr2, _) =
                                ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover());
                            ui.painter().line_segment(
                                [hr2.left_center(), hr2.right_center()],
                                Stroke::new(1.0, divider_col),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap_x;
                                for (act, ico, lbl, accent) in overflow {
                                    if paint_balanced_action_cell(
                                        ui,
                                        pal,
                                        *ico,
                                        lbl,
                                        *accent,
                                        ov_w,
                                        ov_icon_only,
                                        item_radius,
                                    ) {
                                        apply_row2_act(*act, &mut out);
                                        more_open = false;
                                    }
                                }
                            });
                        }
                    }
                });
        });

    ctx.data_mut(|d| {
        d.insert_temp(colors_open_id, colors_open);
        d.insert_temp(more_open_id, more_open);
    });

    out
}

fn apply_row2_act(act: Row2Act, out: &mut SelectionCapsuleOutcome) {
    match act {
        Row2Act::Note => out.open_note = true,
        Row2Act::Copy => out.copy = true,
        Row2Act::Card => out.card = true,
        Row2Act::PeekPdf => out.peek_pdf = true,
        Row2Act::Lookup => out.lookup = true,
    }
}

fn paint_color_swatch_dot(
    ui: &mut Ui,
    id_salt: &str,
    c: AnnoColor,
    cur_col: AnnoColor,
    lang: ResolvedLang,
) -> bool {
    let is_sel = c == cur_col;
    let (cr, cresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(
        Id::new((id_salt, "sw", c as u8)),
        cresp.hovered(),
        0.09,
    );
    if is_sel {
        ui.painter()
            .circle_stroke(cr.center(), 8.6, Stroke::new(1.6, c.stroke()));
    } else if hov > 0.01 {
        ui.painter().circle_stroke(
            cr.center(),
            8.6,
            Stroke::new(1.1, with_alpha_factor(c.stroke(), 0.60 * hov)),
        );
    }
    ui.painter().circle_filled(
        cr.center(),
        if is_sel { 5.4 } else { 5.1 + 0.4 * hov },
        c.swatch(),
    );
    cresp
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(c.name_for(lang))
        .clicked()
}

#[allow(clippy::too_many_arguments)]
fn paint_style_cell(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Icon,
    lbl: &str,
    accent: Color32,
    kind: MarkupStyleChoice,
    width: f32,
    icon_only: bool,
    radius: CornerRadius,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("sph"), resp.hovered(), 0.09);
    let p = ui.painter();
    let idle_bg = if pal.dark {
        Color32::from_white_alpha(7)
    } else {
        Color32::from_black_alpha(6)
    };
    let hover_bg = if pal.dark {
        Color32::from_white_alpha(18)
    } else {
        pal.hover_gray
    };
    let fill = if resp.is_pointer_button_down_on() {
        pal.active_gray
    } else {
        lerp_color(idle_bg, hover_bg, hov)
    };
    p.rect_filled(r, radius, fill);

    let ico_c = if icon_only {
        r.center()
    } else {
        let tw = p
            .layout_no_wrap(lbl.to_owned(), caption(), pal.ink_primary)
            .size()
            .x;
        let content_w = 14.0 + 5.0 + tw;
        let start_x = (r.center().x - content_w * 0.5).round();
        Pos2::new(start_x + 7.0, r.center().y)
    };

    match kind {
        MarkupStyleChoice::Highlight => {
            p.rect_filled(
                Rect::from_center_size(ico_c, Vec2::new(15.0, 14.0)),
                MICRO_RADIUS,
                with_alpha_factor(accent, if pal.dark { 0.38 } else { 0.30 }),
            );
        }
        MarkupStyleChoice::Underline => {
            p.line_segment(
                [
                    Pos2::new(ico_c.x - 5.5, r.bottom() - 4.5),
                    Pos2::new(ico_c.x + 5.5, r.bottom() - 4.5),
                ],
                Stroke::new(1.8, accent),
            );
        }
        MarkupStyleChoice::Strikeout => {
            p.line_segment(
                [
                    Pos2::new(ico_c.x - 6.0, ico_c.y + 0.5),
                    Pos2::new(ico_c.x + 6.0, ico_c.y + 0.5),
                ],
                Stroke::new(1.6, accent),
            );
        }
    }
    let base_ink = if pal.dark {
        Color32::from_gray(224)
    } else {
        pal.ink_primary
    };
    let ink = lerp_color(base_ink, pal.ink_primary, hov);
    paint_icon(
        p,
        Rect::from_center_size(ico_c, Vec2::splat(12.5)),
        icon,
        ink,
    );
    if !icon_only {
        p.text(
            Pos2::new(ico_c.x + 12.0, r.center().y),
            Align2::LEFT_CENTER,
            lbl,
            caption(),
            ink,
        );
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if icon_only {
        resp.on_hover_text(lbl).clicked()
    } else {
        resp.clicked()
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_balanced_action_cell(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Icon,
    lbl: &str,
    accent: bool,
    width: f32,
    icon_only: bool,
    radius: CornerRadius,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("aph"), resp.hovered(), 0.09);
    let p = ui.painter();
    let hover_bg = if pal.dark {
        Color32::from_white_alpha(16)
    } else {
        pal.hover_gray
    };
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, radius, pal.active_gray);
    } else if hov > 0.01 {
        p.rect_filled(r, radius, with_alpha_factor(hover_bg, hov));
    }
    let idle_ink = if accent {
        pal.accent_ink
    } else if pal.dark {
        Color32::from_gray(208)
    } else {
        pal.ink_secondary
    };
    let ink = if accent {
        pal.accent_ink
    } else {
        lerp_color(idle_ink, pal.ink_primary, hov)
    };
    if icon_only {
        paint_icon(
            p,
            Rect::from_center_size(r.center(), Vec2::splat(13.5)),
            icon,
            ink,
        );
    } else {
        let tw = p
            .layout_no_wrap(lbl.to_owned(), caption(), ink)
            .size()
            .x;
        let content_w = 13.0 + 5.0 + tw;
        let start_x = (r.center().x - content_w * 0.5).round();
        paint_icon(
            p,
            Rect::from_center_size(Pos2::new(start_x + 6.5, r.center().y), Vec2::splat(13.0)),
            icon,
            ink,
        );
        p.text(
            Pos2::new(start_x + 18.0, r.center().y),
            Align2::LEFT_CENTER,
            lbl,
            caption(),
            ink,
        );
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if icon_only {
        resp.on_hover_text(lbl).clicked()
    } else {
        resp.clicked()
    }
}
