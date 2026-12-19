//! Paper studio controls. Surfaces, spacing and one small check mark communicate selection.
use super::*;

fn icon(ui: &mut Ui, p: &ThemePalette, i: Icon, label: &str) -> bool {
    icon_button_sized(ui, p, i, Vec2::splat(28.), 15., false, true, label).clicked()
}
fn small(ui: &mut Ui, p: &ThemePalette, text: &str) {
    ui.label(RichText::new(text).font(caption()).color(p.ink_secondary));
}
fn button(ui: &mut Ui, p: &ThemePalette, text: &str, w: f32, primary: bool) -> bool {
    let (r, a) = ui.allocate_exact_size(Vec2::new(w, 36.), Sense::click());
    let bg = if primary {
        p.brand_accent
    } else {
        p.bg_settings_control
    };
    let fg = if primary { p.on_accent } else { p.ink_primary };
    let radius = 18.; // Full concentric capsule pill
    ui.painter().rect_filled(
        r,
        radius,
        if a.hovered() {
            lerp_color(bg, fg, 0.08)
        } else {
            bg
        },
    );
    if !primary {
        ui.painter().rect_stroke(
            r,
            radius,
            Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_strong),
            StrokeKind::Inside,
        );
    }
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, body(), fg);
    a.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn row(ui: &mut Ui, p: &ThemePalette, label: &str, value: &str) -> bool {
    let (r, a) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.), Sense::click());
    if a.hovered() {
        ui.painter().rect_filled(r, CONTROL_RADIUS, p.hover_gray);
    }
    let y = r.center().y;
    ui.painter().text(
        Pos2::new(r.left() + 6., y),
        Align2::LEFT_CENTER,
        label,
        body(),
        p.ink_primary,
    );
    ui.painter().text(
        Pos2::new(r.right() - 26., y),
        Align2::RIGHT_CENTER,
        value,
        caption(),
        p.ink_muted,
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(r.right() - 11., y), Vec2::splat(12.)),
        Icon::ChevronRight,
        p.ink_muted,
    );
    a.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn row_popover(
    ui: &mut Ui,
    p: &ThemePalette,
    label: &str,
    value: &str,
    open: bool,
) -> (Rect, bool) {
    let (r, a) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(
        a.id.with("row_hov"),
        a.hovered() && !open,
        motion_duration(ui.ctx(), 0.10),
    );
    if open {
        ui.painter().rect_filled(r, CONTROL_RADIUS, p.active_gray);
    } else if hov > 0.01 {
        ui.painter()
            .rect_filled(r, CONTROL_RADIUS, with_alpha_factor(p.hover_gray, hov));
    }
    let y = r.center().y;
    ui.painter().text(
        Pos2::new(r.left() + 6., y),
        Align2::LEFT_CENTER,
        label,
        body(),
        p.ink_primary,
    );
    ui.painter().text(
        Pos2::new(r.right() - 26., y),
        Align2::RIGHT_CENTER,
        value,
        caption(),
        if open { p.ink_primary } else { p.ink_muted },
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(r.right() - 11., y), Vec2::splat(12.)),
        if open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        if open { p.ink_primary } else { p.ink_muted },
    );
    (r, a.on_hover_cursor(CursorIcon::PointingHand).clicked())
}
fn image(ui: &Ui, tex: &TextureHandle, rect: Rect, rounded: bool) {
    let t = tex.size_vec2();
    let size = t * (rect.width() / t.x).min(rect.height() / t.y);
    let r = Rect::from_center_size(rect.center(), size);
    let mut img = egui::Image::new(tex).fit_to_exact_size(size);
    if rounded {
        img = img.corner_radius(7.);
    }
    img.paint_at(ui, r);
}
fn child(ui: &mut Ui, r: Rect) -> Ui {
    let mut n = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    n.set_clip_rect(r.intersect(ui.clip_rect()));
    n
}
fn field(ui: &mut Ui, p: &ThemePalette, label: &str, s: &mut String, limit: usize, lines: usize) {
    small(ui, p, label);
    let edit = if lines > 1 {
        TextEdit::multiline(s)
    } else {
        TextEdit::singleline(s)
    };
    ui.add(
        edit.id_salt(label)
            .desired_width(ui.available_width())
            .desired_rows(lines)
            .char_limit(limit)
            .font(body())
            .text_color(p.ink_primary)
            .frame(
                Frame::NONE
                    .fill(p.bg_input)
                    .inner_margin(Margin::symmetric(10, 7))
                    .corner_radius(9.),
            ),
    );
}
fn toggle(ui: &mut Ui, p: &ThemePalette, label: &str, on: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 25.), Sense::click());
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *on = !*on;
    }
    ui.painter().text(
        r.left_center() + Vec2::new(5., 0.),
        Align2::LEFT_CENTER,
        label,
        body(),
        p.ink_primary,
    );
    let t = r.right_center() - Vec2::new(21., 0.);
    ui.painter().rect_filled(
        Rect::from_center_size(t, Vec2::new(31., 18.)),
        9.,
        if *on { p.brand_accent } else { p.bg_switch_off },
    );
    ui.painter().circle_filled(
        t + Vec2::new(if *on { 6.5 } else { -6.5 }, 0.),
        6.5,
        Color32::WHITE,
    );
}
fn slider(ui: &mut Ui, p: &ThemePalette, name: &str, v: &mut u16, min: u16, max: u16) {
    ui.horizontal(|ui| {
        small(ui, p, name);
        let (r, resp) = ui.allocate_exact_size(
            Vec2::new((ui.available_width() - 50.).max(80.), 23.),
            Sense::click_and_drag(),
        );
        if let Some(pos) = resp.interact_pointer_pos() {
            *v = (min as f32 + (max - min) as f32 * ((pos.x - r.left()) / r.width()).clamp(0., 1.))
                .round() as u16
        }
        let y = r.center().y;
        let at = r.left() + r.width() * v.saturating_sub(min) as f32 / (max - min) as f32;
        ui.painter().line_segment(
            [r.left_center(), r.right_center()],
            Stroke::new(3., p.active_gray),
        );
        ui.painter().line_segment(
            [r.left_center(), Pos2::new(at, y)],
            Stroke::new(3., p.accent_ink),
        );
        ui.painter()
            .circle_filled(Pos2::new(at, y), 5., p.accent_ink);
        small(ui, p, &format!("{v}%"));
    });
}
impl Editor {
    pub(super) fn ui(&mut self, ctx: &egui::Context, p: &ThemePalette, shelf: &mut Shelf) {
        let screen = ctx.content_rect().size();
        let target_outer = if self.expanded {
            screen - Vec2::splat(18.)
        } else {
            (screen - Vec2::splat(32.)).min(Vec2::new(1056., 686.))
        };
        let expand_t = ctx.animate_bool_with_time(
            Id::new("paper_studio_expand_t"),
            self.expanded,
            motion_duration(ctx, 0.15),
        );
        let compact_outer = (screen - Vec2::splat(32.)).min(Vec2::new(1056., 686.));
        let full_outer = screen - Vec2::splat(18.);
        let outer = if (expand_t - if self.expanded { 1.0 } else { 0.0 }).abs() < 0.002 {
            target_outer
        } else {
            let e = ease_out_cubic(expand_t);
            compact_outer + (full_outer - compact_outer) * e
        };
        let pad = if outer.x < 850. { 14. } else { 21. };
        let dim = outer - Vec2::splat(pad * 2.);
        let mut undo = false;
        let response = egui::Modal::new(Id::new("paper-studio"))
            .backdrop_color(p.modal_backdrop)
            .frame(
                Frame::NONE
                    .fill(p.bg_popover)
                    .corner_radius(24.)
                    .shadow(p.popover_shadow)
                    .inner_margin(Margin::same(pad as i8)),
            )
            .show(ctx, |ui| {
                ui.set_min_size(dim);
                ui.set_max_size(dim);
                ui.style_mut().visuals.selection.bg_fill = p.selection_fill;
                ui.style_mut().visuals.override_text_color = Some(p.ink_primary);
                ui.spacing_mut().item_spacing = Vec2::new(6., 6.);
                let is_en = self.is_en();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if is_en { "Export Excerpt Card" } else { "导出摘录卡片" })
                            .font(heading(17.))
                            .color(p.ink_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon(
                            ui,
                            p,
                            if self.expanded {
                                Icon::ExitFullscreen
                            } else {
                                Icon::Close
                            },
                            if self.expanded {
                                if is_en { "Exit full preview" } else { "退出大图" }
                            } else if is_en {
                                "Close"
                            } else {
                                "关闭"
                            },
                        ) {
                            if self.expanded {
                                self.expanded = false
                            } else if !self.saving {
                                self.close = true
                            }
                        }
                        if !self.expanded {
                            if icon(
                                ui,
                                p,
                                Icon::RotateCcw,
                                if is_en { "Reset style (keep text)" } else { "恢复默认样式，保留文字" },
                            ) {
                                self.d.look = Design::sample(pack()).look;
                                let msg = self.tr("已恢复默认样式", "Style reset to default").to_owned();
                                self.say(msg);
                            }
                            if icon_button_sized(
                                ui,
                                p,
                                Icon::Undo,
                                Vec2::splat(28.),
                                15.,
                                false,
                                !self.undo.is_empty(),
                                if is_en { "Undo" } else { "撤销" },
                            )
                            .clicked()
                            {
                                undo = true;
                            }
                        }
                    });
                });
                ui.add_space(if dim.y > 500. { 8. } else { 3. });
                let rect = ui.available_rect_before_wrap();
                let right_w = (rect.width() * 0.36).clamp(296., 354.);
                let mut stage = rect;
                if !self.expanded {
                    let right =
                        Rect::from_min_max(Pos2::new(rect.right() - right_w, rect.top()), rect.max);
                    stage.max.x = right.min.x - pad;
                    self.inspector(&mut child(ui, right), p, shelf);
                }
                self.preview_panel(&mut child(ui, stage), p);
            });
        if self.save_menu_open {
            self.show_save_popover(ctx, p, shelf);
        } else {
            reset_entrance(ctx, Id::new("paper_save_pop_enter"));
        }
        if self.font_menu_open {
            self.show_font_popover(ctx, p);
        } else {
            reset_entrance(ctx, Id::new("paper_font_pop_enter"));
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.back();
        } else if response.backdrop_response.clicked() {
            if self.font_menu_open {
                self.font_menu_open = false;
            } else if self.save_menu_open {
                self.save_menu_open = false;
            } else if self.expanded {
                self.expanded = false;
            } else if !self.saving {
                self.close = true;
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.save()
        }
        if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Z))
        {
            undo = true;
        }
        if undo && let Some(prev) = self.undo.pop() {
            self.d = prev;
        }
        if self.d != self.baseline {
            // Allocation-free on idle frames, including documents containing large inline avatars.
            let before = std::mem::replace(&mut self.baseline, self.d.clone());
            let now = Instant::now();
            let group = ctx.input(|i| i.pointer.primary_down()) || ctx.egui_wants_keyboard_input();
            if !undo
                && (self.undo.is_empty()
                    || !group
                    || now.duration_since(self.last_edit) > Duration::from_millis(450))
            {
                if self.undo.len() >= 24 {
                    self.undo.remove(0);
                }
                self.undo.push(before);
            }
            self.last_edit = now;
            self.changed(ctx);
        }
    }
    fn preview_panel(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let is_en = self.is_en();
        let rect = ui.available_rect_before_wrap();
        let stage = Rect::from_min_max(rect.min, rect.max - Vec2::new(0., 44.));
        ui.painter().rect_filled(stage, 15., p.bg_canvas);
        let top = Rect::from_min_size(
            stage.min + Vec2::splat(10.),
            Vec2::new(stage.width() - 20., 30.),
        );
        child(ui, top).horizontal(|ui| {
            // Smooth sliding segmented pill for Horizontal / Vertical orientation
            let seg_w = if is_en { 148.0 } else { 112.0 };
            let (track_r, _) = ui.allocate_exact_size(Vec2::new(seg_w, 28.0), Sense::hover());
            let half_w = (track_r.width() - 4.0) * 0.5;
            let left_r = Rect::from_min_size(
                track_r.min + Vec2::new(2.0, 2.0),
                Vec2::new(half_w, track_r.height() - 4.0),
            );
            let right_r = Rect::from_min_size(
                Pos2::new(left_r.right(), left_r.top()),
                Vec2::new(half_w, left_r.height()),
            );
            let l_resp = ui
                .interact(left_r, Id::new("paper_orient_h"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let r_resp = ui
                .interact(right_r, Id::new("paper_orient_v"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if l_resp.clicked() && self.d.look.vertical {
                self.d.look.vertical = false;
                self.zoom = 1.;
            }
            if r_resp.clicked() && !self.d.look.vertical {
                self.d.look.vertical = true;
                self.zoom = 1.;
            }
            let slide_t = ui.ctx().animate_bool_with_time(
                Id::new("paper_orient_slide"),
                self.d.look.vertical,
                motion_duration(ui.ctx(), 0.14),
            );
            let thumb_x = left_r.left() + (right_r.left() - left_r.left()) * slide_t;
            let thumb_r = Rect::from_min_size(Pos2::new(thumb_x, left_r.top()), left_r.size());
            let pr = ui.painter();
            pr.rect_filled(track_r, 14.0, p.bg_input);
            pr.rect_filled(thumb_r, 12.0, p.bg_popover);
            pr.rect_stroke(
                thumb_r,
                12.0,
                Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_hair),
                StrokeKind::Inside,
            );
            pr.text(
                left_r.center(),
                Align2::CENTER_CENTER,
                if is_en { "Wide" } else { "横版" },
                caption(),
                if !self.d.look.vertical {
                    p.ink_primary
                } else {
                    p.ink_secondary
                },
            );
            pr.text(
                right_r.center(),
                Align2::CENTER_CENTER,
                if is_en { "Tall" } else { "竖版" },
                caption(),
                if self.d.look.vertical {
                    p.ink_primary
                } else {
                    p.ink_secondary
                },
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(
                    ui,
                    p,
                    if self.expanded {
                        Icon::ExitFullscreen
                    } else {
                        Icon::Fullscreen
                    },
                    if is_en { "Toggle full preview" } else { "放大查看" },
                ) {
                    self.expanded = !self.expanded;
                }
            });
        });
        let issues = self.d.look.issues();
        let warning = !issues.is_empty() && self.ignored.as_ref() != Some(&self.d.look.colors);
        let space = Rect::from_min_max(
            stage.min + Vec2::new(23., 47.),
            stage.max - Vec2::new(23., if warning { 54. } else { 33. }),
        );
        // Natural Ctrl+Wheel zoom directly over the card preview stage
        let pointer_in_stage = ui
            .ctx()
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pos| stage.contains(pos));
        if pointer_in_stage {
            let (ctrl_scroll_y, pinch) = ui.ctx().input(|i| {
                let s = if i.modifiers.ctrl || i.modifiers.command {
                    i.smooth_scroll_delta.y
                } else {
                    0.0
                };
                (s, i.zoom_delta())
            });
            if ctrl_scroll_y.abs() > 0.5 {
                let step = if ctrl_scroll_y > 0.0 { 0.25 } else { -0.25 };
                self.zoom = (self.zoom + step).clamp(0.5, 4.0);
            } else if (pinch - 1.0).abs() > 0.01 {
                self.zoom = (self.zoom * pinch).clamp(0.5, 4.0);
            }
        }
        let zoom_dur = motion_duration(ui.ctx(), 0.13);
        let disp_zoom = ui
            .ctx()
            .animate_value_with_time(Id::new("paper_preview_zoom"), self.zoom, zoom_dur);
        self.display_zoom = disp_zoom;
        if let Some((tex, _)) = &self.preview {
            let t = tex.size_vec2();
            let fit = (space.width() / t.x).min(space.height() / t.y);
            let size = t * fit * disp_zoom;
            let mut view = child(ui, space);
            if disp_zoom <= 1.001 && self.zoom <= 1. {
                let r = Rect::from_center_size(space.center(), size);
                let shadow = egui::epaint::Shadow {
                    offset: [0, 5],
                    blur: 19,
                    spread: 0,
                    color: Color32::from_black_alpha(if p.dark { 65 } else { 26 }),
                };
                view.painter().add(shadow.as_shape(r, CornerRadius::ZERO));
                image(&view, tex, r, false);
                if view
                    .interact(r, Id::new("paper-detail"), Sense::click())
                    .on_hover_cursor(if self.expanded {
                        CursorIcon::ZoomOut
                    } else {
                        CursorIcon::ZoomIn
                    })
                    .clicked()
                {
                    self.expanded = !self.expanded;
                }
            } else {
                ScrollArea::both()
                    .id_salt("paper-zoom")
                    .show(&mut view, |ui| {
                        let (r, _) = ui.allocate_exact_size(size.max(space.size()), Sense::hover());
                        image(ui, tex, Rect::from_center_size(r.center(), size), false);
                    });
            }
        } else {
            ui.painter().text(
                space.center(),
                Align2::CENTER_CENTER,
                if is_en { "Preparing paper…" } else { "正在准备纸张…" },
                body(),
                p.ink_muted,
            );
        }
        if warning {
            let (i, r, _) = issues[0];
            let bar = Rect::from_center_size(
                stage.center_bottom() - Vec2::new(0., 26.),
                Vec2::new((stage.width() - 16.).min(305.), 34.),
            );
            ui.painter().rect_filled(bar, 14., p.bg_popover);
            child(ui, bar.shrink2(Vec2::new(8., 2.))).horizontal_centered(|ui| {
                let low_msg = if is_en {
                    format!(
                        "Low {} contrast  {r:.2}:1",
                        ["paper", "text", "ink", "accent"][i]
                    )
                } else {
                    format!("{}对比偏低  {r:.2}∶1", ["纸张", "文字", "墨色", "点色"][i])
                };
                small(ui, p, &low_msg);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(
                        ui,
                        p,
                        Icon::Close,
                        if is_en { "Dismiss for these colors" } else { "这组颜色不再提醒" },
                    ) {
                        self.ignored = Some(self.d.look.colors.clone());
                    }
                    if tab_button(ui, p, if is_en { "Auto Fix" } else { "一键调整" }, false)
                        .clicked()
                    {
                        self.d.look.fix();
                        let msg = self
                            .tr("已调整墨色，可撤销", "Ink contrast adjusted (undoable)")
                            .to_owned();
                        self.say(msg);
                    }
                });
            });
        }
        // Bottom bar aligned identically with the right column's 36px action buttons (exact vertical center!)
        let bottom = Rect::from_min_size(
            rect.left_bottom() - Vec2::new(0., 36.),
            Vec2::new(rect.width(), 36.),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(bottom)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                if let Some((_, b)) = &self.preview {
                    ui.label(
                        RichText::new(format!("{} × {} px", b.width, b.height))
                            .font(tabular_caption())
                            .color(p.ink_muted),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    if icon(ui, p, Icon::ZoomIn, if is_en { "Zoom in" } else { "放大" }) {
                        self.zoom = (self.zoom + 0.25).min(4.);
                    }
                    if tab_button(ui, p, &format!("{:.0}%", self.zoom * 100.), false).clicked() {
                        self.zoom = 1.;
                    }
                    if icon(ui, p, Icon::ZoomOut, if is_en { "Zoom out" } else { "缩小" }) {
                        self.zoom = (self.zoom - 0.25).max(0.5);
                    }
                });
            },
        );
        if let Some((s, until)) = &self.notice
            && *until > Instant::now()
        {
            ui.ctx()
                .request_repaint_after(until.saturating_duration_since(Instant::now()));
            let txt = truncate_to_width(ui.painter(), s, &caption(), stage.width() - 42.);
            let gal = ui.painter().layout_no_wrap(txt, caption(), p.bg_popover);
            let r = Rect::from_center_size(
                stage.center_top() + Vec2::new(0., 66.),
                gal.size() + Vec2::new(28., 16.),
            );
            ui.painter().rect_filled(r, 16., p.ink_primary);
            ui.painter()
                .galley(r.center() - gal.size() * 0.5, gal, p.bg_popover);
        }
    }
    fn inspector(&mut self, ui: &mut Ui, p: &ThemePalette, _shelf: &mut Shelf) {
        let is_en = self.is_en();
        let all = ui.available_rect_before_wrap();
        let tab_width = (all.width() - 12.) * 0.25;
        ui.spacing_mut().item_spacing = Vec2::new(4., 6.);
        // Clean hairline underline navigation with a smoothly gliding blue indicator bar
        let mut active_center_x = all.left() + tab_width * 0.5;
        let mut active_bar_w = 38.0f32;
        let mut active_bottom = all.top() + 32.0;
        let nav_bar = ui.horizontal(|ui| {
            for (idx, (tab, zh, en)) in [
                (Tab::Styles, "样式", "Style"),
                (Tab::Layout, "版式", "Layout"),
                (Tab::Art, "装饰", "Art"),
                (Tab::Content, "内容", "Content"),
            ]
            .into_iter()
            .enumerate()
            {
                let label = if is_en { en } else { zh };
                let (r, a) = ui.allocate_exact_size(Vec2::new(tab_width, 32.), Sense::click());
                let active = self.tab == tab;
                let ink_t = ui.ctx().animate_bool_with_time(
                    Id::new(("paper_nav_ink", idx)),
                    active || a.hovered(),
                    motion_duration(ui.ctx(), 0.11),
                );
                let text_col = if active {
                    lerp_color(p.ink_secondary, p.ink_primary, ink_t.max(0.85))
                } else {
                    lerp_color(p.ink_secondary, p.ink_primary, ink_t * 0.65)
                };
                let galley = ui
                    .painter()
                    .layout_no_wrap(label.to_owned(), body(), text_col);
                let text_w = galley.size().x;
                ui.painter().galley(
                    r.center() - galley.size() * 0.5 - Vec2::new(0., 1.0),
                    galley,
                    text_col,
                );
                if active {
                    active_center_x = r.center().x;
                    active_bar_w = (text_w + 14.0).clamp(32.0, r.width() - 8.0);
                    active_bottom = r.bottom();
                }
                if a.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.tab = tab;
                    self.list = List::Home;
                    self.font_menu_open = false;
                    self.save_menu_open = false;
                    self.filter.clear();
                }
            }
        });
        let nav_y = nav_bar.response.rect.bottom();
        ui.painter().line_segment(
            [Pos2::new(all.left(), nav_y), Pos2::new(all.right(), nav_y)],
            Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_hair),
        );
        let nav_dur = motion_duration(ui.ctx(), 0.15);
        let rel_cx = ui.ctx().animate_value_with_time(
            Id::new("paper_nav_bar_cx"),
            active_center_x - all.left(),
            nav_dur,
        );
        let anim_bar_w = ui.ctx().animate_value_with_time(
            Id::new("paper_nav_bar_w"),
            active_bar_w,
            nav_dur,
        );
        let bar = Rect::from_center_size(
            Pos2::new(all.left() + rel_cx, active_bottom - 1.5),
            Vec2::new(anim_bar_w, 2.4),
        );
        ui.painter().rect_filled(bar, 1.2, p.brand_accent);
        if self.list != List::Home {
            let show_alt = ui.ctx().input(|i| i.modifiers.alt);
            let sub_title = match self.list {
                List::Styles => if is_en { "All Styles" } else { "所有样式" },
                List::Palette => if is_en { "Palette" } else { "配色" },
                List::Paper => if is_en { "Paper" } else { "纸张" },
                List::Favorite => if is_en { "Saved Styles" } else { "收藏样式" },
                List::Settings => if is_en { "Paper & Ink" } else { "纸墨微调" },
                List::Edges => if is_en { "Binding" } else { "装订" },
                _ => "",
            };
            ui.horizontal(|ui| {
                // Single unified blue `← 返回` control (icon + label tightly bound)
                let back_txt = if is_en { "Back" } else { "返回" };
                let g = ui
                    .painter()
                    .layout_no_wrap(back_txt.to_owned(), body(), p.accent_ink);
                let btn_w = 14.0 + 4.0 + g.size().x + 14.0;
                let (br, bresp) = ui.allocate_exact_size(Vec2::new(btn_w, 28.0), Sense::click());
                let back_tip = if show_alt {
                    if is_en { "Back · Esc" } else { "返回上一级 · Esc" }
                } else {
                    ""
                };
                if bresp.hovered() {
                    ui.painter()
                        .rect_filled(br, CONTROL_RADIUS, p.brand_accent_soft);
                }
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(
                        Pos2::new(br.left() + 13.0, br.center().y),
                        Vec2::splat(14.0),
                    ),
                    Icon::Back,
                    p.accent_ink,
                );
                ui.painter().galley(
                    Pos2::new(br.left() + 24.0, br.center().y - g.size().y * 0.5),
                    g,
                    p.accent_ink,
                );
                let mut bresp = bresp.on_hover_cursor(CursorIcon::PointingHand);
                if !back_tip.is_empty() {
                    bresp = bresp.on_hover_text(back_tip);
                }
                if bresp.clicked() {
                    self.back();
                }

                ui.add_space(4.0);
                ui.label(RichText::new("·").font(caption()).color(p.ink_muted));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(sub_title)
                        .font(body())
                        .color(p.ink_primary),
                );
            });
        } else if self.tab == Tab::Art || self.tab == Tab::Layout {
            let all_label = if is_en { "All" } else { "全部" };
            let mut groups = vec!["全部"];
            if self.tab == Tab::Art {
                for a in &pack().ornaments {
                    if !groups.contains(&a.group.as_str()) {
                        groups.push(&a.group)
                    }
                }
            } else {
                for l in &pack().layouts {
                    if !groups.contains(&l.group.as_str()) {
                        groups.push(&l.group)
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(1., 2.);
                for group in groups {
                    let disp = if group == "全部" { all_label } else { group };
                    if tab_button(
                        ui,
                        p,
                        disp,
                        self.filter == group || (group == "全部" && self.filter.is_empty()),
                    )
                    .clicked()
                    {
                        self.filter = group.into();
                    }
                }
            });
        }
        let mut body_area = ui.available_rect_before_wrap();
        body_area.max.y -= 48.;
        let mut right = child(ui, body_area);
        ScrollArea::vertical()
            .id_salt(("paper-tabs", self.tab, self.list, self.filter.clone()))
            .auto_shrink([false, false])
            .show(&mut right, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7., 7.);
                ui.set_width((body_area.width() - 11.).max(210.));
                match self.list {
                    List::Home => match self.tab {
                        Tab::Styles => self.styles(ui, p),
                        Tab::Layout => self.grid(ui, p, "layout"),
                        Tab::Art => self.grid(ui, p, "art"),
                        Tab::Content => self.content_panel(ui, p),
                    },
                    List::Styles => self.grid(ui, p, "style"),
                    List::Palette => self.palette_panel(ui, p),
                    List::Paper => self.grid(ui, p, "paper"),
                    List::Favorite => {
                        if self.favorites.is_empty() {
                            small(
                                ui,
                                p,
                                if is_en { "No saved styles" } else { "还没有收藏样式" },
                            );
                        }
                        for (name, look) in &self.favorites {
                            let dir = if look.vertical {
                                if is_en { "Tall" } else { "竖版" }
                            } else if is_en {
                                "Wide"
                            } else {
                                "横版"
                            };
                            if row(ui, p, name, dir) {
                                self.d.look = look.clone();
                            }
                        }
                    }
                    List::Settings => {
                        let l = &mut self.d.look;
                        for (zh, en, v, min, max) in [
                            ("字号", "Size", &mut l.size, 65, 135),
                            ("装饰", "Art", &mut l.ornament, 50, 110),
                            ("纹理", "Grain", &mut l.grain, 0, 155),
                            ("纤维", "Fibers", &mut l.fibers, 0, 180),
                            ("磨损", "Wear", &mut l.wear, 0, 190),
                        ] {
                            slider(ui, p, if is_en { en } else { zh }, v, min, max);
                        }
                        toggle(
                            ui,
                            p,
                            if is_en { "Two-tone ink" } else { "双色印刷" },
                            &mut l.spot,
                        );
                        if row(
                            ui,
                            p,
                            if is_en { "Shuffle paper grain" } else { "更换纸纹位置" },
                            "",
                        ) {
                            l.seed = l.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        }
                        if row(
                            ui,
                            p,
                            if is_en { "Binding" } else { "装订" },
                            edge(&l.edge, is_en),
                        ) {
                            self.list = List::Edges;
                        }
                    }
                    List::Edges => {
                        for k in ["plain", "rule", "thread", "slip"] {
                            if row(
                                ui,
                                p,
                                edge(k, is_en),
                                if self.d.look.edge == k {
                                    if is_en { "Active" } else { "使用中" }
                                } else {
                                    ""
                                },
                            ) {
                                self.d.look.edge = k.into();
                            }
                        }
                    }
                }
            });
        let r = Rect::from_min_size(
            all.left_bottom() - Vec2::new(0., 36.),
            Vec2::new(all.width(), 36.),
        );
        child(ui, r).horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            // Icon-only collection popover button on the left of Copy Image (36x36 capsule circle)
            let (bm_r, bm_a) = ui.allocate_exact_size(Vec2::splat(36.), Sense::click());
            self.save_menu_trigger = bm_r;
            let bm_bg = if self.save_menu_open {
                p.active_gray
            } else if bm_a.hovered() {
                lerp_color(p.bg_settings_control, p.ink_primary, 0.08)
            } else {
                p.bg_settings_control
            };
            ui.painter().rect_filled(bm_r, 18., bm_bg);
            ui.painter().rect_stroke(
                bm_r,
                18.,
                Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_strong),
                StrokeKind::Inside,
            );
            paint_icon(
                ui.painter(),
                Rect::from_center_size(bm_r.center(), Vec2::splat(16.)),
                Icon::Bookmark,
                if self.save_menu_open || bm_a.hovered() {
                    p.ink_primary
                } else {
                    p.ink_secondary
                },
            );
            if bm_a
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(if is_en { "Collections" } else { "收藏" })
                .clicked()
            {
                self.save_menu_open = !self.save_menu_open;
                if self.save_menu_open {
                    self.font_menu_open = false;
                }
            }

            let w = (r.width() - 36. - 12.) * 0.5;
            if button(ui, p, if is_en { "Copy Image" } else { "复制图片" }, w, false) {
                self.copy();
            }
            if button(
                ui,
                p,
                if self.saving {
                    if is_en { "Saving…" } else { "处理中…" }
                } else if is_en {
                    "Save PNG"
                } else {
                    "保存 PNG"
                },
                w,
                true,
            ) {
                self.save();
            }
        });
    }
    fn show_save_popover(&mut self, ctx: &egui::Context, p: &ThemePalette, shelf: &Shelf) {
        let is_en = self.is_en();
        let screen = ctx.content_rect();
        let menu_w = if is_en { 204.0 } else { 184.0 };
        let anchor_left = self
            .save_menu_trigger
            .left()
            .clamp(8.0, (screen.right() - menu_w - 8.0).max(8.0));
        let anchor_bottom = (self.save_menu_trigger.top() - 8.0).max(160.0);
        let mut close_pop = false;

        let enter = entrance_progress(ctx, Id::new("paper_save_pop_enter"), 0.11);
        let y_shift = (1.0 - enter) * 5.0;
        let resp = egui::Area::new(Id::new("paper_save_popover"))
            .order(Order::Tooltip)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(Pos2::new(anchor_left, anchor_bottom + y_shift))
            .show(ctx, |ui| {
                ui.multiply_opacity(enter);
                Frame::NONE
                    .fill(p.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, p.dropdown_border))
                    .shadow(p.popover_shadow)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 16.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        if menu_row(
                            ui,
                            p,
                            Icon::Bookmark,
                            if is_en { "Save Card" } else { "收藏当前卡片" },
                            "",
                        ) {
                            if !self.saving {
                                self.saving = self
                                    .tx
                                    .send(Work::Collect(Box::new(self.d.clone()), false))
                                    .is_ok();
                            }
                            close_pop = true;
                        }
                        if menu_row(
                            ui,
                            p,
                            Icon::Palette,
                            if is_en { "Save Style" } else { "只收藏样式" },
                            "",
                        ) {
                            if !self.saving {
                                self.saving = self
                                    .tx
                                    .send(Work::Collect(Box::new(self.d.clone()), true))
                                    .is_ok();
                            }
                            close_pop = true;
                        }
                        hairline_h(ui, p);
                        if menu_row(
                            ui,
                            p,
                            Icon::ColStar,
                            if is_en { "Saved Styles" } else { "应用收藏样式" },
                            "",
                        ) {
                            self.favorites = shelf.styles();
                            self.list = List::Favorite;
                            close_pop = true;
                        }
                        if menu_row(
                            ui,
                            p,
                            Icon::NoteWall,
                            if is_en { "Open Notes" } else { "前往便签墙" },
                            "",
                        ) {
                            if !self.saving {
                                self.wall = true;
                            }
                            close_pop = true;
                        }
                    });
            });

        if close_pop {
            self.save_menu_open = false;
        } else if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) && !self.save_menu_trigger.contains(ptr) {
                self.save_menu_open = false;
            }
        }
    }
    fn show_font_popover(&mut self, ctx: &egui::Context, p: &ThemePalette) {
        let is_en = self.is_en();
        let screen = ctx.content_rect();
        let menu_w = (self.font_menu_trigger.width().clamp(184.0, 240.0))
            .min((screen.width() - 16.0).max(160.0));
        let anchor_right = self
            .font_menu_trigger
            .right()
            .clamp(menu_w + 8.0, (screen.right() - 8.0).max(menu_w + 8.0));
        // Open upwards cleanly if close to the bottom of the modal, otherwise drop down cleanly
        let open_up = self.font_menu_trigger.bottom() + 150.0 > screen.bottom();
        let enter = entrance_progress(ctx, Id::new("paper_font_pop_enter"), 0.11);
        let (pivot, anchor_pos) = if open_up {
            let y = (self.font_menu_trigger.top() - 6.0).max(160.0) + (1.0 - enter) * 5.0;
            (Align2::RIGHT_BOTTOM, Pos2::new(anchor_right, y))
        } else {
            let y = self.font_menu_trigger.bottom() + 6.0 - (1.0 - enter) * 5.0;
            (Align2::RIGHT_TOP, Pos2::new(anchor_right, y))
        };
        let mut close_pop = false;

        let resp = egui::Area::new(Id::new("paper_font_popover"))
            .order(Order::Tooltip)
            .pivot(pivot)
            .fixed_pos(anchor_pos)
            .show(ctx, |ui| {
                ui.multiply_opacity(enter);
                Frame::NONE
                    .fill(p.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, p.dropdown_border))
                    .shadow(p.popover_shadow)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 16.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        for f in &pack().fonts {
                            let id = f.web_family.as_ref().unwrap_or(&f.id);
                            if menu_row_option(ui, p, None, &f.name, id == &self.d.look.face) {
                                self.d.look.face = id.clone();
                                close_pop = true;
                            }
                        }
                        for (k, zh, en) in [
                            ("serif", "系统宋体", "System Serif"),
                            ("sans", "黑体", "Sans-serif"),
                        ] {
                            let lbl = if is_en { en } else { zh };
                            if menu_row_option(ui, p, None, lbl, k == self.d.look.face) {
                                self.d.look.face = k.into();
                                close_pop = true;
                            }
                        }
                    });
            });

        if close_pop {
            self.font_menu_open = false;
        } else if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) && !self.font_menu_trigger.contains(ptr) {
                self.font_menu_open = false;
            }
        }
    }
    fn styles(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let is_en = self.is_en();
        let data = pack();
        let all_styles_lbl = if is_en {
            format!("All {}", data.styles.len())
        } else {
            format!("全部 {}", data.styles.len())
        };
        if row(
            ui,
            p,
            if is_en { "Featured" } else { "精选样式" },
            &all_styles_lbl,
        ) {
            self.list = List::Styles;
        }
        self.grid(ui, p, "featured");
        let title = data
            .palettes
            .iter()
            .find(|v| Some(&v.id) == self.d.look.palette.as_ref())
            .map_or(if is_en { "Custom" } else { "自定义" }, |v| v.name.as_str());
        if row(ui, p, if is_en { "Palette" } else { "配色" }, title) {
            self.list = List::Palette;
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 42.) / 7.;
            for col in data.palettes.iter().take(7) {
                let (r, a) = ui.allocate_exact_size(Vec2::new(w, 23.), Sense::click());
                palette_strip(ui, r, col);
                if a.on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(&col.name)
                    .clicked()
                {
                    self.d.look.palette(col);
                }
            }
        });
        let paper = data
            .papers
            .iter()
            .find(|t| t.id == self.d.look.paper)
            .map_or("", |t| t.name.as_str());
        if row(ui, p, if is_en { "Paper" } else { "纸张" }, paper) {
            self.list = List::Paper;
        }
        let font = match self.d.look.face.as_str() {
            "serif" => if is_en { "System Serif" } else { "系统宋体" },
            "sans" => if is_en { "Sans-serif" } else { "黑体" },
            k => data
                .fonts
                .iter()
                .find(|f| f.web_family.as_deref() == Some(k))
                .map_or(if is_en { "Serif" } else { "宋体" }, |f| f.name.as_str()),
        };
        let (font_r, font_clicked) = row_popover(
            ui,
            p,
            if is_en { "Font" } else { "字体" },
            font,
            self.font_menu_open,
        );
        self.font_menu_trigger = font_r;
        if font_clicked {
            self.font_menu_open = !self.font_menu_open;
            if self.font_menu_open {
                self.save_menu_open = false;
            }
        }
        if row(
            ui,
            p,
            if self.is_en() { "Paper & Ink" } else { "纸墨微调" },
            "",
        ) {
            self.list = List::Settings;
        }
    }
    fn palette_panel(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let is_en = self.is_en();
        ui.horizontal(|ui| {
            let inks = self.d.look.inks();
            let names = if is_en {
                ["Paper", "Text", "Ink", "Accent"]
            } else {
                ["底色", "文字", "墨色", "点色"]
            };
            for (i, label) in names.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(54.);
                    let mut rgb = inks[i];
                    ui.spacing_mut().interact_size = Vec2::new(49., 28.);
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        self.d.look.colors[i] = hex(rgb);
                        self.d.look.style = None;
                        self.d.look.palette = None;
                    }
                    small(ui, p, label);
                });
            }
        });
        for group in pack().palettes.chunks(3) {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 14.) / 3.;
                for v in group {
                    let (r, a) = ui.allocate_exact_size(Vec2::new(w, 54.), Sense::click());
                    let bar = Rect::from_min_size(r.min, Vec2::new(w, 32.));
                    palette_strip(ui, bar, v);
                    let sel = Some(&v.id) == self.d.look.palette.as_ref();
                    ui.painter().text(
                        r.center_bottom(),
                        Align2::CENTER_BOTTOM,
                        &v.name,
                        caption(),
                        if sel { p.accent_ink } else { p.ink_secondary },
                    );
                    if a.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.d.look.palette(v);
                    }
                }
            });
        }
    }
    fn grid(&mut self, ui: &mut Ui, p: &ThemePalette, kind: &str) {
        let data = pack();
        let vertical = self.d.look.vertical;
        let compact = matches!(kind, "art" | "paper");
        let featured = kind == "featured";
        let pass = |s: &str| self.filter.is_empty() || self.filter == "全部" || self.filter == s;
        let items: Vec<(&str, &str, bool)> = match kind {
            "layout" => data
                .layouts
                .iter()
                .filter(|l| pass(&l.group))
                .map(|l| {
                    (
                        l.id.as_str(),
                        if vertical {
                            l.vertical_name.as_str()
                        } else {
                            l.name.as_str()
                        },
                        l.id == self.d.look.frame,
                    )
                })
                .collect(),
            "art" => data
                .ornaments
                .iter()
                .filter(|l| pass(&l.group))
                .map(|l| (l.id.as_str(), l.name.as_str(), l.id == self.d.look.art))
                .collect(),
            "paper" => data
                .papers
                .iter()
                .map(|l| (l.id.as_str(), l.name.as_str(), l.id == self.d.look.paper))
                .collect(),
            "featured" => data
                .manifest
                .featured
                .iter()
                .map(|id| (id.as_str(), "", Some(id) == self.d.look.style.as_ref()))
                .collect(),
            _ => data
                .styles
                .iter()
                .map(|s| {
                    let l = data.layouts.iter().find(|l| l.id == s.layout).unwrap();
                    (
                        s.id.as_str(),
                        if vertical {
                            l.vertical_name.as_str()
                        } else {
                            l.name.as_str()
                        },
                        Some(&s.id) == self.d.look.style.as_ref(),
                    )
                })
                .collect(),
        };
        let count: usize = if compact || vertical || featured || kind == "style" {
            3
        } else {
            2
        };
        let w = ((ui.available_width() - (count - 1) as f32 * 7.) / count as f32).floor();
        let h = if compact {
            49.
        } else if vertical {
            if featured { 74. } else { 126. }
        } else {
            w * 0.5
        };
        for chunk in items.chunks(count) {
            ui.horizontal(|ui| {
                for &(id, title, selected) in chunk {
                    let (full, a) = ui.allocate_exact_size(
                        Vec2::new(w, h + if featured { 0. } else { 23. }),
                        Sense::click(),
                    );
                    if !ui.is_rect_visible(full) {
                        continue;
                    }
                    let r = Rect::from_min_size(full.min, Vec2::new(w, h));
                    let key = match kind {
                        "art" => format!("art/{id}/{:?}/{}", self.d.look.colors, self.d.look.spot),
                        "paper" => format!("paper/{id}"),
                        "layout" => format!("layout/{vertical}/{id}/{:?}", self.d.look.colors),
                        _ => format!("style/{vertical}/{id}"),
                    };
                    let mut look = Look::default();
                    match kind {
                        "art" => {
                            look.art = id.into();
                            look.colors = self.d.look.colors.clone();
                            look.spot = self.d.look.spot;
                        }
                        "paper" => look.paper = id.into(),
                        "layout" => {
                            look.vertical = vertical;
                            look.colors = self.d.look.colors.clone();
                            look.layout(data.layouts.iter().find(|v| v.id == id).unwrap());
                        }
                        _ => {
                            look.apply(data, id);
                            look.vertical = vertical;
                        }
                    }
                    let paper = if kind == "art" {
                        color(&look.colors[0])
                    } else if vertical && !compact {
                        p.bg_subtle
                    } else {
                        color(&look.colors[0])
                    };
                    ui.painter().rect_filled(
                        r,
                        7.,
                        if a.hovered() {
                            lerp_color(paper, p.ink_muted, 0.1)
                        } else {
                            paper
                        },
                    );
                    if let Some(t) = self.thumbs.get(&key) {
                        image(
                            ui,
                            t,
                            r.shrink(if kind == "art" {
                                7.
                            } else if vertical && !compact {
                                3.
                            } else {
                                0.
                            }),
                            kind != "art" && (!vertical || compact),
                        );
                    } else if !self.thumb_busy
                        && !self.saving
                        && !self.busy
                        && self.drawn == self.id
                    {
                        self.thumb_busy = self.tx.send(Work::Thumb(key, Box::new(look))).is_ok();
                    }
                    if selected {
                        let center = r.right_top() + Vec2::new(-10., 10.);
                        ui.painter().circle_filled(center, 7.3, p.brand_accent);
                        paint_thin_checkmark(ui.painter(), center, p.on_accent);
                    }
                    if !featured {
                        let label = truncate_to_width(ui.painter(), title, &caption(), w - 1.);
                        ui.painter().text(
                            full.center_bottom(),
                            Align2::CENTER_BOTTOM,
                            label,
                            caption(),
                            if selected {
                                p.accent_ink
                            } else {
                                p.ink_secondary
                            },
                        );
                    }
                    if a.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        let l = &mut self.d.look;
                        match kind {
                            "art" => {
                                // Click an already-selected ornament again to toggle it off cleanly!
                                if l.art == id {
                                    l.art = "none".into();
                                } else {
                                    l.art = id.into();
                                }
                                l.pin_art = true;
                                l.style = None;
                            }
                            "paper" => {
                                l.paper = id.into();
                                l.style = None;
                            }
                            "layout" => {
                                if let Some(lay) = data.layouts.iter().find(|v| v.id == id) {
                                    l.layout(lay);
                                }
                            }
                            _ => l.apply(data, id),
                        }
                    }
                }
            });
        }
    }
    fn content_panel(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let is_en = self.is_en();
        let d = &mut self.d;
        field(ui, p, if is_en { "Quote" } else { "摘录" }, &mut d.body, 20000, 4);
        field(ui, p, if is_en { "Note" } else { "笔记" }, &mut d.note, 12000, 3);
        field(ui, p, if is_en { "Author" } else { "作者" }, &mut d.author, 48, 1);
        field(ui, p, if is_en { "Title" } else { "书名" }, &mut d.book, 96, 1);
        field(ui, p, if is_en { "Page & Source" } else { "页码与出处" }, &mut d.by, 56, 1);
        field(ui, p, if is_en { "Tags" } else { "标签" }, &mut d.tags, 100, 1);
        field(ui, p, if is_en { "Username" } else { "用户名" }, &mut d.username, 24, 1);
        let mut error = false;
        ui.horizontal(|ui| {
            if tab_button(
                ui,
                p,
                if is_en { "Choose Avatar" } else { "选择头像" },
                false,
            )
            .clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter(
                        if is_en { "Images" } else { "图片" },
                        &["png", "jpg", "jpeg", "webp"],
                    )
                    .pick_file()
            {
                match load_picture(&f) {
                    Ok(v) => d.avatar = v,
                    Err(_) => error = true,
                }
            }
            if !d.avatar.is_empty()
                && tab_button(ui, p, if is_en { "Clear" } else { "清除" }, false).clicked()
            {
                d.avatar.clear();
            }
        });
        for (zh, en, flag) in [
            ("摘录", "Quote", &mut d.show_quote),
            ("笔记", "Note", &mut d.show_note),
            ("出处", "Source", &mut d.show_source),
            ("标签", "Tags", &mut d.show_tags),
            ("署名", "Signature", &mut d.show_identity),
            ("TocoReader 标记", "TocoReader mark", &mut d.show_brand),
        ] {
            toggle(ui, p, if is_en { en } else { zh }, flag);
        }
        if d.show_brand {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                for (style, zh, en) in [
                    (BrandStyle::Full, "图文", "Icon + Text"),
                    (BrandStyle::Icon, "仅图标", "Icon Only"),
                    (BrandStyle::Text, "仅文字", "Text Only"),
                ] {
                    if tab_button(ui, p, if is_en { en } else { zh }, d.brand_style == style)
                        .clicked()
                    {
                        d.brand_style = style;
                    }
                }
            });
        }
        if error {
            let msg = self
                .tr(
                    "无法读取图片，请使用小于 20 MB 的图片",
                    "Failed to load image (must be under 20 MB)",
                )
                .to_owned();
            self.say(msg);
        }
        if row(ui, p, if is_en { "Import Preset" } else { "导入参数" }, "JSON") {
            self.parameters(true);
        }
        if row(ui, p, if is_en { "Save Preset" } else { "保存参数" }, "JSON") {
            self.parameters(false);
        }
    }
}
fn edge(k: &str, is_en: bool) -> &'static str {
    match (k, is_en) {
        ("rule", true) => "Ruled",
        ("rule", false) => "细线",
        ("thread", true) => "Stitched",
        ("thread", false) => "线装",
        ("slip", true) => "Spine",
        ("slip", false) => "书脊",
        (_, true) => "Plain",
        (_, false) => "素面",
    }
}
fn color(raw: &str) -> Color32 {
    let rgb = u32::from_str_radix(raw.trim_start_matches('#'), 16).unwrap_or_default();
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
fn palette_strip(ui: &Ui, r: Rect, c: &tocoreader_card_pack::Palette) {
    ui.painter().rect_filled(r, 7., color(&c.paper));
    let size = (r.width() / 9.).clamp(2.6, 5.3);
    for (i, k) in [&c.text, &c.ink, &c.accent].iter().enumerate() {
        ui.painter().circle_filled(
            r.center() + Vec2::new((i as f32 - 1.) * size * 2.2, 0.),
            size,
            color(k),
        );
    }
}
