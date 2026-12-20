//! Top window chrome, curved tabs, dropdowns, workspace sidebar, resize handles, and document nav drawer.
use super::*;

impl TocoReaderApp {
    /// Window title bar with curved active tab (shifts right smoothly with the Notion-style sidebar!),
    /// always-on-top Pin button, ☰ common actions menu (containing Settings), and native Win 3 buttons.
    pub(super) fn show_titlebar_and_tabs(&mut self, ui: &mut Ui, pal: &ThemePalette, sidebar_w: f32) {
        let bar_frame = Frame::NONE.fill(pal.bg_titlebar).inner_margin(Margin::ZERO);
        egui::Panel::top("tocoreader_titlebar")
            .exact_size(TITLEBAR_HEIGHT)
            .frame(bar_frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                let full_rect = ui.max_rect();
                self.paint_titlebar_in_rect(ui, pal, sidebar_w, full_rect);
            });
    }

    /// Unified auto-immersive floating top chrome (Titlebar + Top-Left Controls + Tabs + Reader Bar)
    /// rendered inside ONE single `.constrain(false)` Area clipped strictly to `screen`:
    /// - Document stays permanently at 100% window height (zero layout jump)
    /// - Smooth 160ms glide in/out from `y = -total_h` to `y = 0` with zero clipping glitches
    /// - Top-left `[Logo | Sidebar | ← | → | Search]` and tabs live in the exact same coordinate space.
    pub(super) fn show_auto_immersive_top_chrome(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        sidebar_w: f32,
    ) {
        let screen = ctx.content_rect();
        let reader_h = self.reader_bar_height();
        let total_h = TITLEBAR_HEIGHT + reader_h;
        let keep_open = self.toolbar_dropdown.is_some()
            || self.context_menu.is_some()
            || self.doc_find_open
            || self.global_search_open
            || self.settings_open
            || self.sidebar_open
            || self.doc_nav_panel.is_some()
            || self.has_blocking_overlay()
            || ctx.input(|i| i.modifiers.alt);
        let pointer_y = ctx
            .input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()))
            .map(|p| p.y);
        let now = ctx.input(|i| i.time);
        let in_grace = now < self.immersive_peek_until;

        if in_grace {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
            self.immersive_peek = true;
        } else if keep_open || pointer_y.is_some_and(|y| y <= 20.0) {
            self.immersive_peek = true;
        } else if self.immersive_peek && pointer_y.is_some_and(|y| y > total_h + 36.0) {
            self.immersive_peek = false;
        }

        let anim_dur = motion_duration(ctx, 0.16);
        let reveal_t = ctx.animate_bool_with_time(
            Id::new("auto_immersive_chrome_t"),
            self.immersive_peek,
            anim_dur,
        );
        if reveal_t > 0.002 && reveal_t < 0.998 {
            ctx.request_repaint();
        }
        let ease = ease_out_cubic(reveal_t);

        if ease <= 0.01 {
            // Whisper-quiet top-center handle pill + 18px hover reveal strip
            egui::Area::new(Id::new("auto_immersive_top_grip"))
                .constrain(false)
                .order(Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (strip, sresp) = ui.allocate_exact_size(
                        Vec2::new(screen.width(), 18.0),
                        Sense::hover(),
                    );
                    if sresp.hovered() {
                        self.immersive_peek = true;
                        ctx.request_repaint();
                    }
                    let grip = Rect::from_center_size(
                        Pos2::new(strip.center().x.round(), 5.5),
                        Vec2::new(42.0, 3.0),
                    );
                    ui.painter().rect_filled(
                        grip,
                        MICRO_RADIUS,
                        with_alpha_factor(pal.ink_muted, 0.22),
                    );
                });
            return;
        }

        let slide_y = (screen.top() - total_h * (1.0 - ease)).round();
        let full_w = screen.width().max(240.0);
        let right_w = (full_w - sidebar_w).max(200.0);

        egui::Area::new(Id::new("auto_immersive_top_chrome"))
            .constrain(false)
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(screen.left(), slide_y))
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                ui.multiply_opacity(ease.clamp(0.05, 1.0));
                Frame::NONE
                    .fill(pal.bg_titlebar)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal.dark { 96 } else { 28 }),
                    })
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.set_width(full_w);
                        ui.set_min_height(total_h);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // Allocate the entire header block ONCE up front so child `scope_builder`
                        // layouts can NEVER mutate `ui.cursor()` and pull Row 2 upward over Row 1!
                        let (full_bar, _) = ui.allocate_exact_size(
                            Vec2::new(full_w, total_h),
                            Sense::hover(),
                        );
                        let tb_full = Rect::from_min_size(
                            full_bar.min,
                            Vec2::new(full_w, TITLEBAR_HEIGHT),
                        );
                        let tb_right = Rect::from_min_max(
                            Pos2::new(tb_full.left() + sidebar_w, tb_full.top()),
                            tb_full.max,
                        );
                        ui.painter()
                            .rect_filled(tb_full, CornerRadius::ZERO, pal.bg_titlebar);
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .id_salt("immersive_tb_inner")
                                .max_rect(tb_right)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| self.paint_titlebar_in_rect(ui, pal, sidebar_w, tb_right),
                        );
                        // Paint top-left [BrandMark | Sidebar | ← | → | Search] in the exact same Area
                        self.show_top_left_chrome(ui, pal, sidebar_w, tb_full.top());

                        // Row 2: Reader bar strictly below the 40px titlebar (`y = tb_full.bottom()..`)
                        if reader_h > 0.5 {
                            let rb_right = Rect::from_min_size(
                                Pos2::new(full_bar.left() + sidebar_w, tb_full.bottom()),
                                Vec2::new(right_w, reader_h),
                            );
                            ui.painter()
                                .rect_filled(rb_right, CornerRadius::ZERO, pal.bg_surface);
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .id_salt("immersive_rb_inner")
                                    .max_rect(rb_right)
                                    .layout(Layout::top_down(Align::Min)),
                                |ui| self.paint_reader_bar_in_rect(ui, pal, rb_right),
                            );
                        }
                        // Crisp bottom hairline separating floating chrome from book paper
                        let by = full_bar.bottom().round() - 0.5;
                        ui.painter().line_segment(
                            [Pos2::new(full_bar.left(), by), Pos2::new(full_bar.right(), by)],
                            Stroke::new(1.0, pal.line_hair),
                        );
                    });
            });
    }

    pub(super) fn paint_titlebar_in_rect(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        sidebar_w: f32,
        full_rect: Rect,
    ) {
        let t = self.tr();
        let is_maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        {
                let win_btn_w = 46.0;
                let win_controls_w = win_btn_w * 3.0;
                let util_btn_w = 36.0;
                let show_titlebar_update = self.updater.status.should_show_badge(
                    self.settings.skipped_update_version.as_deref(),
                );
                let util_controls_w =
                    util_btn_w * if show_titlebar_update { 3.0 } else { 2.0 } + 4.0;
                let win_x0 = full_rect.right() - win_controls_w;
                let util_x0 = win_x0 - util_controls_w;

                // Reserve space for persistent top-left [Logo + Sidebar + ← + → + Global Search]
                // (drawn permanently in `show_top_left_chrome` so it NEVER flickers during animation!)
                let left_inset = (176.0 - sidebar_w).max(10.0);
                let tabs_left = full_rect.left() + left_inset;
                let plus_w = 34.0;
                let max_tabs_area_w = (util_x0 - tabs_left - plus_w - 36.0).max(0.0);

                let mut switch_to: Option<usize> = None;
                let mut close_idx: Option<usize> = None;
                let mut tab_ctx_menu: Option<(Pos2, usize)> = None;
                let mut swap_tabs: Option<(usize, usize)> = None;
                let mut cursor_x = tabs_left;

                let (visible, tab_w) = reader::tab_window(
                    max_tabs_area_w, self.tabs.len(), self.active_tab, &mut self.first_visible_tab,
                );
                let first = self.first_visible_tab;
                let tab_dur = motion_duration(ui.ctx(), 0.14);
                let mut tab_rects = Vec::with_capacity(visible);
                let mut anim_rects = Vec::with_capacity(visible);
                for slot in 0..visible {
                    let idx = first + slot;
                    let doc_id = self.tabs[idx].doc_id;
                    let target_rel_x = cursor_x - tabs_left;
                    let target_r = Rect::from_min_max(
                        Pos2::new(cursor_x, full_rect.top() + 5.0),
                        Pos2::new(cursor_x + tab_w, full_rect.bottom()),
                    );
                    let anim_rel_x = ui.ctx().animate_value_with_time(
                        Id::new(("tab_rel_x", doc_id)),
                        target_rel_x,
                        tab_dur,
                    );
                    let anim_w = ui.ctx().animate_value_with_time(
                        Id::new(("tab_w_anim", doc_id)),
                        tab_w,
                        tab_dur,
                    );
                    self.last_tab_rel_rects.insert(doc_id, (anim_rel_x, anim_w));
                    tab_rects.push(target_r);
                    anim_rects.push(Rect::from_min_max(
                        Pos2::new(tabs_left + anim_rel_x, full_rect.top() + 5.0),
                        Pos2::new(tabs_left + anim_rel_x + anim_w, full_rect.bottom()),
                    ));
                    cursor_x += tab_w + reader::TAB_GAP;
                }

                // Visual-only closing-tab ghost fold-out (silky 110ms shrink & fade behind active tab)
                if let Some((g_rel_x, g_w, ref g_title, ref mut started_at)) = self.closing_tab_ghost
                {
                    let now = ui.ctx().input(|i| i.time);
                    if crate::icon_anim::is_reduced_motion(ui.ctx()) || now <= 0.0 {
                        self.closing_tab_ghost = None;
                    } else {
                        if *started_at < 0.0 {
                            *started_at = now;
                        }
                        let t = ((now - *started_at).max(0.0) as f32 / 0.11).clamp(0.0, 1.0);
                        if t >= 1.0 {
                            self.closing_tab_ghost = None;
                        } else {
                            let ease = 1.0 - ease_out_cubic(t);
                            let gw = (g_w * (0.35 + 0.65 * ease)).max(16.0);
                            let gr = Rect::from_min_max(
                                Pos2::new(tabs_left + g_rel_x, full_rect.top() + 6.0),
                                Pos2::new(tabs_left + g_rel_x + gw, full_rect.bottom() - 4.0),
                            );
                            ui.painter().rect_filled(
                                gr,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, ease * 0.7),
                            );
                            let disp = truncate_to_width(
                                ui.painter(),
                                g_title,
                                &body(),
                                (gw - 20.0).max(8.0),
                            );
                            ui.painter().text(
                                Pos2::new(gr.left() + 12.0, gr.center().y),
                                Align2::LEFT_CENTER,
                                disp,
                                body(),
                                with_alpha_factor(pal.ink_secondary, ease * 0.75),
                            );
                            ui.ctx().request_repaint();
                        }
                    }
                }

                if let Some(&active_rect) = tab_rects.get(self.active_tab.saturating_sub(first)) {
                    let anim_rel_x = ui.ctx().animate_value_with_time(
                        Id::new("active_tab_rel_x"),
                        active_rect.left() - tabs_left,
                        tab_dur,
                    );
                    let anim_w = ui.ctx().animate_value_with_time(
                        Id::new("active_tab_w"),
                        active_rect.width(),
                        tab_dur,
                    );
                    let drawn_active = Rect::from_min_max(
                        Pos2::new(tabs_left + anim_rel_x, active_rect.top()),
                        Pos2::new(tabs_left + anim_rel_x + anim_w, active_rect.bottom()),
                    );
                    paint_active_tab(ui.painter(), full_rect, drawn_active, pal);
                } else {
                    let by = full_rect.bottom().round() - 0.5;
                    ui.painter().line_segment(
                        [
                            Pos2::new(full_rect.left(), by),
                            Pos2::new(full_rect.right(), by),
                        ],
                        Stroke::new(1.0, pal.line_tab),
                    );
                }

                if !tab_rects.is_empty() {
                    for (slot, (&tab_rect, &draw_rect)) in
                        tab_rects.iter().zip(anim_rects.iter()).enumerate()
                    {
                        let idx = first + slot;
                        let title_font = body();
                        let tab = &self.tabs[idx];
                        let is_active = idx == self.active_tab;
                        let enter = entrance_progress(
                            ui.ctx(),
                            Id::new(("tab_enter", tab.doc_id)),
                            0.13,
                        );
                        let y_off = (1.0 - enter) * 2.5;

                        let close_rect = Rect::from_center_size(
                            Pos2::new(draw_rect.right() - 16.0, draw_rect.center().y + y_off),
                            Vec2::splat(22.0),
                        );

                        // CRITICAL: interact tab_body FIRST, and close_btn SECOND so close_btn ALWAYS wins hit-testing!
                        let tab_resp = ui.interact(
                            tab_rect,
                            Id::new(("tab_body", tab.doc_id)),
                            Sense::click_and_drag(),
                        );
                        // Drag tab horizontally to reorder smoothly
                        if tab_resp.dragged_by(PointerButton::Primary)
                            && let Some(ptr) = ui.ctx().input(|i| i.pointer.interact_pos())
                        {
                            if slot > 0 && ptr.x < tab_rects[slot - 1].center().x {
                                swap_tabs = Some((idx, idx - 1));
                            } else if slot + 1 < tab_rects.len()
                                && ptr.x > tab_rects[slot + 1].center().x
                            {
                                swap_tabs = Some((idx, idx + 1));
                            }
                        }
                        let close_resp = ui
                            .interact(close_rect, Id::new(("tab_close", tab.doc_id)), Sense::click())
                            .on_hover_text(t.close_tab);

                        let hovered = tab_resp.hovered() || close_resp.hovered();
                        let hov_t = ui.ctx().animate_bool_with_time(
                            Id::new(("tab_hov_anim", tab.doc_id)),
                            hovered && !is_active,
                            motion_duration(ui.ctx(), 0.12),
                        );
                        let p = ui.painter();

                        if !is_active {
                            if hov_t > 0.01 {
                                let hover_rect = Rect::from_min_max(
                                    Pos2::new(draw_rect.left(), draw_rect.top() + 1.0),
                                    Pos2::new(draw_rect.right(), draw_rect.bottom() - 4.0),
                                );
                                p.rect_filled(
                                    hover_rect,
                                    CONTROL_RADIUS,
                                    with_alpha_factor(pal.hover_gray, hov_t),
                                );
                            }
                            // Subtle vertical separator between two adjacent inactive tabs
                            if slot + 1 < tab_rects.len() && idx + 1 != self.active_tab {
                                let sx = (draw_rect.right() + reader::TAB_GAP * 0.5).round() + 0.5;
                                p.line_segment(
                                    [
                                        Pos2::new(sx, draw_rect.top() + 9.0),
                                        Pos2::new(sx, draw_rect.bottom() - 9.0),
                                    ],
                                    Stroke::new(1.0, pal.line_hair),
                                );
                            }
                        }

                        let cy = draw_rect.center().y + y_off;
                        let text_left = if tab.is_note_wall {
                            let ir = Rect::from_center_size(
                                Pos2::new(draw_rect.left() + 17.0, cy),
                                Vec2::splat(15.0),
                            );
                            let tint = with_alpha_factor(
                                if is_active { pal.ink_primary } else { pal.ink_secondary },
                                enter,
                            );
                            if is_active {
                                paint_icon_solid(p, ir, Icon::NoteWall, tint);
                            } else {
                                paint_icon(p, ir, Icon::NoteWall, tint);
                            }
                            draw_rect.left() + 29.0
                        } else if tab.is_recent {
                            let ir = Rect::from_center_size(
                                Pos2::new(draw_rect.left() + 17.0, cy),
                                Vec2::splat(15.0),
                            );
                            let tint = with_alpha_factor(
                                if is_active { pal.ink_primary } else { pal.ink_secondary },
                                enter,
                            );
                            if is_active {
                                paint_icon_solid(p, ir, Icon::Recent, tint);
                            } else {
                                paint_icon(p, ir, Icon::Recent, tint);
                            }
                            draw_rect.left() + 29.0
                        } else if tab.has_session_edits() {
                            p.circle_filled(
                                Pos2::new(draw_rect.left() + 13.0, cy),
                                2.8,
                                with_alpha_factor(pal.accent_ink, enter),
                            );
                            draw_rect.left() + 21.0
                        } else {
                            draw_rect.left() + 13.0
                        };

                        let text_max_w = (close_rect.left() - text_left - 4.0).max(20.0);
                        let label =
                            truncate_to_width(p, tab.display_name(), &title_font, text_max_w);
                        let active_t = ui.ctx().animate_bool_with_time(
                            Id::new(("tab_act_ink", tab.doc_id)),
                            is_active,
                            motion_duration(ui.ctx(), 0.12),
                        );
                        let base_ink = lerp_color(
                            lerp_color(pal.ink_secondary, pal.ink_primary, hov_t * 0.75),
                            pal.ink_primary,
                            active_t,
                        );
                        p.text(
                            Pos2::new(text_left, cy),
                            Align2::LEFT_CENTER,
                            &label,
                            title_font.clone(),
                            with_alpha_factor(base_ink, enter),
                        );

                        if label != tab.display_name() {
                            tab_resp.clone().on_hover_text(tab.display_name());
                        }
                        if is_active || hovered {
                            let c_hov = ui.ctx().animate_bool_with_time(
                                Id::new(("tab_c_hov", tab.doc_id)),
                                close_resp.hovered(),
                                0.10,
                            );
                            if close_resp.is_pointer_button_down_on() {
                                p.rect_filled(close_rect, MICRO_RADIUS, pal.active_gray);
                            } else if c_hov > 0.01 {
                                p.rect_filled(
                                    close_rect,
                                    MICRO_RADIUS,
                                    with_alpha_factor(pal.hover_gray, c_hov),
                                );
                            }
                            paint_icon(
                                p,
                                Rect::from_center_size(close_rect.center(), Vec2::splat(16.0)),
                                Icon::Close,
                                lerp_color(pal.ink_secondary, pal.ink_primary, c_hov),
                            );
                        }

                        if close_resp.clicked() || tab_resp.clicked_by(PointerButton::Middle) {
                            close_idx = Some(idx);
                        } else if tab_resp.secondary_clicked() {
                            if let Some(pos) = tab_resp.interact_pointer_pos() {
                                tab_ctx_menu = Some((pos, idx));
                            }
                        } else if tab_resp.clicked() {
                            switch_to = Some(idx);
                        }
                    }
                } else {
                    ui.painter().text(
                        Pos2::new(tabs_left + 2.0, full_rect.center().y),
                        Align2::LEFT_CENTER,
                        "TocoReader",
                        body(),
                        pal.ink_secondary,
                    );
                    cursor_x = tabs_left + 72.0;
                }

                if visible < self.tabs.len() {
                    let r = Rect::from_center_size(
                        Pos2::new(cursor_x + 16.0, full_rect.center().y), Vec2::splat(28.0),
                    );
                    let resp = ui.interact(r, Id::new("list_all_tabs"), Sense::click())
                        .on_hover_text(t.all_open_tabs);
                    let open = matches!(self.toolbar_dropdown, Some(ToolbarDropdown::TabList { .. }));
                    if resp.hovered() || open {
                        ui.painter().rect_filled(r, CONTROL_RADIUS, if open {
                            pal.active_gray
                        } else {
                            pal.hover_gray
                        });
                    }
                    paint_icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.0)),
                        if open { Icon::ChevronUp } else { Icon::ChevronDown }, if open { pal.ink_primary } else { pal.ink_secondary });
                    if resp.clicked() {
                        self.toolbar_dropdown = (!open).then_some(ToolbarDropdown::TabList {
                            pos: Pos2::new(r.right(), full_rect.bottom() + 4.0), trigger: r,
                        });
                    }
                    cursor_x += reader::LIST_WIDTH;
                } else if matches!(self.toolbar_dropdown, Some(ToolbarDropdown::TabList { .. })) {
                    self.toolbar_dropdown = None;
                }

                let anim_cursor_rel = ui.ctx().animate_value_with_time(
                    Id::new("titlebar_plus_rel_x"),
                    cursor_x - tabs_left,
                    tab_dur,
                );
                let plus_rect = Rect::from_center_size(
                    Pos2::new(tabs_left + anim_cursor_rel + 17.0, full_rect.center().y + 1.0),
                    Vec2::splat(28.0),
                );
                let plus_resp = ui
                    .interact(plus_rect, Id::new("titlebar_add_tab"), Sense::click())
                    .on_hover_text(t.open_new_tab);
                let plus_hov = ui.ctx().animate_bool_with_time(
                    Id::new("titlebar_add_hov"),
                    plus_resp.hovered(),
                    0.11,
                );
                if plus_resp.is_pointer_button_down_on() {
                    ui.painter()
                        .rect_filled(plus_rect, CONTROL_RADIUS, pal.active_gray);
                } else if plus_hov > 0.01 {
                    ui.painter().rect_filled(
                        plus_rect,
                        CONTROL_RADIUS,
                        with_alpha_factor(pal.hover_gray, plus_hov),
                    );
                }
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(plus_rect.center(), Vec2::splat(15.0)),
                    Icon::Plus,
                    lerp_color(pal.ink_secondary, pal.ink_primary, plus_hov),
                );
                if plus_resp.clicked() {
                    self.open_blank_tab();
                }

                // Empty drag area
                let drag_rect = Rect::from_min_max(
                    Pos2::new(plus_rect.right() + 4.0, full_rect.top()),
                    Pos2::new(util_x0, full_rect.bottom() - 1.0),
                );
                if drag_rect.width() > 4.0 {
                    let drag_resp = ui.interact(
                        drag_rect,
                        Id::new("titlebar_drag_region"),
                        Sense::click_and_drag(),
                    );
                    if drag_resp.double_clicked() {
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                    } else if drag_resp.drag_started_by(PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }

                // Update badge (left of Pin when a new version is available) + Pin + Hamburger Menu (☰)
                {
                    let is_en = self.lang() == ResolvedLang::EnUs;
                    let mut util_cursor = util_x0;
                    if show_titlebar_update {
                        let upd_rect = Rect::from_center_size(
                            Pos2::new(util_cursor + util_btn_w * 0.5, full_rect.center().y),
                            Vec2::splat(28.0),
                        );
                        util_cursor += util_btn_w;
                        let upd_tip = match &self.updater.status {
                            crate::updater::UpdateStatus::Available(r) => {
                                if is_en {
                                    format!("Update available: v{}", r.version)
                                } else {
                                    format!("发现新版本 v{}", r.version)
                                }
                            }
                            crate::updater::UpdateStatus::Downloading {
                                downloaded,
                                total,
                                ..
                            } => {
                                let pct = if *total > 0 {
                                    ((*downloaded as f32 / *total as f32) * 100.0).round() as u32
                                } else {
                                    0
                                };
                                if is_en {
                                    format!("Downloading update ({pct}%)")
                                } else {
                                    format!("正在下载更新 ({pct}%)")
                                }
                            }
                            crate::updater::UpdateStatus::ReadyToInstall { release, .. } => {
                                if is_en {
                                    format!("Ready to install v{}", release.version)
                                } else {
                                    format!("v{} 已就绪，点击安装", release.version)
                                }
                            }
                            _ => {
                                if is_en {
                                    "Software Update".into()
                                } else {
                                    "软件更新".into()
                                }
                            }
                        };
                        let uresp = ui
                            .interact(upd_rect, Id::new("titlebar_update_btn"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(upd_tip);
                        let uhov = ui.ctx().animate_bool_with_time(
                            Id::new("titlebar_update_hov"),
                            uresp.hovered(),
                            0.10,
                        );
                        if self.updater.modal_open || uresp.is_pointer_button_down_on() {
                            ui.painter()
                                .rect_filled(upd_rect, CONTROL_RADIUS, pal.active_gray);
                        } else if uhov > 0.01 {
                            ui.painter().rect_filled(
                                upd_rect,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, uhov),
                            );
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(upd_rect.center(), Vec2::splat(16.0)),
                            Icon::Update,
                            lerp_color(pal.ink_secondary, pal.ink_primary, uhov),
                        );
                        let dot_c = Pos2::new(upd_rect.right() - 6.0, upd_rect.top() + 6.0);
                        let dot_col = match self.updater.status {
                            crate::updater::UpdateStatus::ReadyToInstall { .. } => {
                                if pal.dark {
                                    Color32::from_rgb(88, 202, 138)
                                } else {
                                    Color32::from_rgb(38, 166, 91)
                                }
                            }
                            _ => pal.brand_accent,
                        };
                        ui.painter().circle_filled(dot_c, 3.0, dot_col);
                        if uresp.clicked() {
                            self.updater.modal_open = true;
                            self.footer_menu_open = false;
                            self.toolbar_dropdown = None;
                            self.library_menu = None;
                        }
                    }

                    let pin_rect = Rect::from_center_size(
                        Pos2::new(util_cursor + util_btn_w * 0.5, full_rect.center().y),
                        Vec2::splat(28.0),
                    );
                    let pin_resp = ui
                        .interact(pin_rect, Id::new("titlebar_pin_btn"), Sense::click())
                        .on_hover_text(if self.always_on_top {
                            t.unpin_window
                        } else {
                            t.pin_window
                        });
                    let pin_hov = ui.ctx().animate_bool_with_time(
                        Id::new("titlebar_pin_hov"),
                        pin_resp.hovered(),
                        0.10,
                    );
                    if self.always_on_top {
                        ui.painter()
                            .rect_filled(pin_rect, CONTROL_RADIUS, pal.active_gray);
                    } else if pin_hov > 0.01 {
                        ui.painter().rect_filled(
                            pin_rect,
                            CONTROL_RADIUS,
                            with_alpha_factor(pal.hover_gray, pin_hov),
                        );
                    }
                    paint_icon_animated(
                        ui.painter(),
                        Rect::from_center_size(pin_rect.center(), Vec2::splat(16.0)),
                        Id::new("titlebar_pin_ico"),
                        Icon::Pin,
                        IconVisualState {
                            active: self.always_on_top,
                            hovered: pin_resp.hovered(),
                            down: pin_resp.is_pointer_button_down_on(),
                            value: None,
                        },
                        if self.always_on_top {
                            pal.ink_primary
                        } else {
                            lerp_color(pal.ink_secondary, pal.ink_primary, pin_hov)
                        },
                    );
                    if pin_resp.clicked() {
                        let ctx = ui.ctx().clone();
                        self.toggle_always_on_top(&ctx);
                    }

                    let menu_open = matches!(self.toolbar_dropdown, Some(ToolbarDropdown::MainMenu { .. }));
                    let menu_rect = Rect::from_center_size(
                        Pos2::new(util_cursor + util_btn_w * 1.5, full_rect.center().y),
                        Vec2::splat(28.0),
                    );
                    let menu_resp = ui
                        .interact(menu_rect, Id::new("titlebar_menu_btn"), Sense::click())
                        .on_hover_text(t.common_actions);
                    let menu_hov = ui.ctx().animate_bool_with_time(
                        Id::new("titlebar_menu_hov"),
                        menu_resp.hovered(),
                        0.10,
                    );
                    if menu_open {
                        ui.painter()
                            .rect_filled(menu_rect, CONTROL_RADIUS, pal.active_gray);
                    } else if menu_hov > 0.01 {
                        ui.painter().rect_filled(
                            menu_rect,
                            CONTROL_RADIUS,
                            with_alpha_factor(pal.hover_gray, menu_hov),
                        );
                    }
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(menu_rect.center(), Vec2::splat(16.0)),
                        Icon::Menu,
                        if menu_open {
                            pal.ink_primary
                        } else {
                            lerp_color(pal.ink_secondary, pal.ink_primary, menu_hov)
                        },
                    );
                    if menu_resp.clicked() {
                        self.toolbar_dropdown = if menu_open {
                            None
                        } else {
                            Some(ToolbarDropdown::MainMenu {
                                pos: Pos2::new(menu_rect.right(), full_rect.bottom() + 4.0),
                                trigger: menu_rect,
                            })
                        };
                    }
                }

                // Standard Windows 3 buttons
                let win_buttons = [
                    (0, Icon::WinMinimize, t.minimize, false),
                    (
                        1,
                        if is_maximized {
                            Icon::WinRestore
                        } else {
                            Icon::WinMaximize
                        },
                        if is_maximized { t.restore } else { t.maximize },
                        false,
                    ),
                    (2, Icon::WinClose, t.close, true),
                ];

                for (i, icon, tip, is_close) in win_buttons {
                    let btn_rect = Rect::from_min_size(
                        Pos2::new(win_x0 + i as f32 * win_btn_w, full_rect.top()),
                        Vec2::new(win_btn_w, TITLEBAR_HEIGHT - 1.0),
                    );
                    let resp = ui
                        .interact(btn_rect, Id::new(("win_cap_btn", i)), Sense::click())
                        .on_hover_text(tip);
                    let hov = ui.ctx().animate_bool_with_time(
                        Id::new(("win_cap_hov", i)),
                        resp.hovered(),
                        0.10,
                    );
                    let p = ui.painter();
                    if resp.is_pointer_button_down_on() {
                        let bg = if is_close {
                            WIN_CLOSE_HOVER
                        } else {
                            pal.active_gray
                        };
                        p.rect_filled(btn_rect, CornerRadius::ZERO, bg);
                    } else if hov > 0.01 {
                        let bg = if is_close {
                            with_alpha_factor(WIN_CLOSE_HOVER, hov)
                        } else {
                            with_alpha_factor(pal.hover_gray, hov)
                        };
                        p.rect_filled(btn_rect, CornerRadius::ZERO, bg);
                    }
                    let ink = if is_close && (resp.hovered() || resp.is_pointer_button_down_on()) {
                        Color32::WHITE
                    } else {
                        lerp_color(pal.ink_secondary, pal.ink_primary, hov)
                    };
                    paint_icon(
                        p,
                        Rect::from_center_size(btn_rect.center(), Vec2::splat(11.5)),
                        icon,
                        ink,
                    );
                    if resp.clicked() {
                        match i {
                            0 => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                            1 => ui
                                .ctx()
                                .send_viewport_cmd(ViewportCommand::Maximized(!is_maximized)),
                            _ => {
                                let ctx = ui.ctx().clone();
                                self.request_close_window(&ctx);
                            }
                        }
                    }
                }

                if let Some((a, b)) = swap_tabs
                    && a < self.tabs.len()
                    && b < self.tabs.len()
                {
                    self.tabs.swap(a, b);
                    if self.active_tab == a {
                        self.active_tab = b;
                    } else if self.active_tab == b {
                        self.active_tab = a;
                    }
                    if let Some(sp) = &mut self.split_pane {
                        if sp.tab_idx == a {
                            sp.tab_idx = b;
                        } else if sp.tab_idx == b {
                            sp.tab_idx = a;
                        }
                    }
                } else if let Some(idx) = close_idx {
                    self.request_close_tab(idx);
                } else if let Some((pos, idx)) = tab_ctx_menu {
                    self.context_menu = Some(ContextMenuKind::Tab {
                        screen_pos: pos,
                        tab_index: idx,
                    });
                    self.context_submenu = None;
                } else if let Some(idx) = switch_to {
                    self.switch_to_tab(idx);
                }
        }
    }

    pub(super) fn show_toolbar_dropdown(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(kind) = self.toolbar_dropdown else {
            return;
        };
        let mut close_dd = false;

        let content = ctx.content_rect();
        let trigger_rect = kind.trigger_rect();
        let (pos, width) = match kind {
            ToolbarDropdown::Color { pos: p, .. } => (
                Pos2::new((p.x - 76.0).clamp(8.0, (content.right() - 160.0).max(8.0)), p.y),
                152.0,
            ),
            ToolbarDropdown::StrokeWidth { pos: p, .. } => {
                let w = 188.0;
                (
                    Pos2::new((p.x - w * 0.5).clamp(8.0, (content.right() - w - 8.0).max(8.0)), p.y),
                    w,
                )
            }
            ToolbarDropdown::LibrarySort { pos: p, .. }
            | ToolbarDropdown::RecentSort { pos: p, .. } => {
                let w = 168.0;
                (
                    Pos2::new(p.x.clamp(8.0, (content.right() - w - 8.0).max(8.0)), p.y),
                    w,
                )
            }
            ToolbarDropdown::Categorize { pos: p, .. }
            | ToolbarDropdown::DocMore { pos: p, .. }
            | ToolbarDropdown::MainMenu { pos: p, .. }
            | ToolbarDropdown::View { pos: p, .. }
            | ToolbarDropdown::TabList { pos: p, .. }
            | ToolbarDropdown::MarkupOverflow { pos: p, .. } => {
                let is_en = self.lang() == ResolvedLang::EnUs;
                let w = match kind {
                    ToolbarDropdown::TabList { .. } => 316.0,
                    ToolbarDropdown::View { .. } => if is_en { 236.0 } else { 196.0 },
                    ToolbarDropdown::Categorize { .. } => if is_en { 244.0 } else { 216.0 },
                    ToolbarDropdown::MarkupOverflow { .. } => if is_en { 210.0 } else { 196.0 },
                    _ => if is_en { 304.0 } else { 288.0 },
                };
                (Pos2::new((p.x - w).clamp(8.0, (content.right() - w - 8.0).max(8.0)), p.y), w)
            }
        };

        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let has_doc = self.current_tab().is_some_and(|t| t.meta.is_some());
        let has_path = self
            .current_tab()
            .and_then(|t| t.meta.as_ref())
            .is_some_and(|m| m.path.is_some());
        let has_annos = self
            .current_tab()
            .is_some_and(|t| t.annotations.has_exportable_markdown_content());
        let has_embeddable_changes = self.current_tab().is_some_and(|t| {
            !t.annotations.items.is_empty() || !t.annotations.dismissed_native_objs.is_empty()
        });
        let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));

        if !has_doc
            && !matches!(
                kind,
                ToolbarDropdown::MainMenu { .. }
                    | ToolbarDropdown::TabList { .. }
                    | ToolbarDropdown::LibrarySort { .. }
                    | ToolbarDropdown::RecentSort { .. }
            )
        {
            self.toolbar_dropdown = None;
            return;
        }
        let menu_id = Id::new(("tocoreader_tb_dropdown", std::mem::discriminant(&kind)));
        // Adaptive flip upward if below-space is severely constrained (e.g. compact window)
        let avail_below = (content.bottom() - trigger_rect.bottom() - 18.0).max(0.0);
        let avail_above = (trigger_rect.top() - content.top() - 18.0).max(0.0);
        let est_h = match kind {
            ToolbarDropdown::Color { .. } => 210.0,
            ToolbarDropdown::StrokeWidth { .. } => 140.0,
            ToolbarDropdown::LibrarySort { .. } => 136.0,
            ToolbarDropdown::RecentSort { .. } => 96.0,
            ToolbarDropdown::MarkupOverflow { .. } => 148.0,
            ToolbarDropdown::MainMenu { .. } => 220.0,
            ToolbarDropdown::View { .. } => 348.0,
            ToolbarDropdown::Categorize { .. } => 260.0,
            ToolbarDropdown::TabList { .. } => 320.0,
            ToolbarDropdown::DocMore { .. } => 420.0,
        };
        let open_upward = est_h > avail_below && avail_above > avail_below;
        let max_h = if open_upward {
            avail_above.max(140.0)
        } else {
            avail_below.max(140.0)
        };
        let final_pos = if open_upward {
            let h = est_h.min(max_h);
            Pos2::new(pos.x, (trigger_rect.top() - 6.0 - h).max(content.top() + 8.0))
        } else {
            pos
        };
        let resp = egui::Area::new(menu_id)
            .order(Order::Foreground)
            .fixed_pos(final_pos)
            .show(ctx, |ui| {
                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                let pad = 8i8;
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(pad))
                    .show(ui, |ui| {
                        ui.set_width(width - pad as f32 * 2.0);
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                        let inner_max_h = (max_h - pad as f32 * 2.0).max(120.0);
                        ScrollArea::vertical()
                            .id_salt(("actions", std::mem::discriminant(&kind)))
                            .min_scrolled_height(inner_max_h)
                            .max_height(inner_max_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| match kind {
                            ToolbarDropdown::View { .. } => close_dd = self.view_options(ui, pal),
                            ToolbarDropdown::TabList { .. } => close_dd = self.tab_list(ui, pal),
                            ToolbarDropdown::LibrarySort { .. } => {
                                for (mode, ico) in [
                                    (LibrarySortMode::Default, Icon::Sort),
                                    (LibrarySortMode::NameAsc, Icon::SortName),
                                    (LibrarySortMode::FileCountDesc, Icon::SortCount),
                                ] {
                                    let active = self.library_sort == mode;
                                    if menu_row_option(ui, pal, Some(ico), mode.label_for(lang), active) {
                                        self.library_sort = mode;
                                        close_dd = true;
                                    }
                                }
                            }
                            ToolbarDropdown::RecentSort { .. } => {
                                for (by_name, ico, lbl) in [
                                    (false, Icon::SortRecent, t.sort_by_recent),
                                    (true, Icon::SortName, t.sort_by_name),
                                ] {
                                    let active = self.recent_sort_by_name == by_name;
                                    if menu_row_option(ui, pal, Some(ico), lbl, active) {
                                        self.recent_sort_by_name = by_name;
                                        close_dd = true;
                                    }
                                }
                            }
                            ToolbarDropdown::Color { .. } => {
                                for color in AnnoColor::ALL {
                                    let active = self.anno_color == color;
                                    let avail_w = ui.available_width();
                                    let (r, r_resp) = ui.allocate_exact_size(
                                        Vec2::new(avail_w, 36.0),
                                        Sense::click(),
                                    );
                                    let hov = ui.ctx().animate_bool_with_time(
                                        Id::new(("dd_col", color as u8)),
                                        r_resp.hovered(),
                                        0.09,
                                    );
                                    let p = ui.painter();
                                    if r_resp.is_pointer_button_down_on() {
                                        p.rect_filled(r, POPOVER_ITEM_RADIUS, pal.active_gray);
                                    } else if hov > 0.01 {
                                        p.rect_filled(
                                            r,
                                            POPOVER_ITEM_RADIUS,
                                            with_alpha_factor(pal.hover_gray, hov),
                                        );
                                    }
                                    let dot = Pos2::new(r.left() + 16.0, r.center().y);
                                    p.circle_filled(dot, 6.0, color.swatch());
                                    p.text(
                                        Pos2::new(r.left() + 34.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        color.name_for(lang),
                                        body(),
                                        pal.ink_primary,
                                    );
                                    if active {
                                        paint_thin_checkmark(
                                            p,
                                            Pos2::new(r.right() - 14.0, r.center().y),
                                            pal.accent_ink,
                                        );
                                    }
                                    if r_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.anno_color = color;
                                        close_dd = true;
                                    }
                                }
                            }
                            ToolbarDropdown::StrokeWidth { .. } => {
                                for (idx, (w, label)) in [
                                    (1.0f32, t.stroke_thin),
                                    (2.0f32, t.stroke_standard),
                                    (3.5f32, t.stroke_thick),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    let active = (self.stroke_width - w).abs() < 0.45;
                                    let avail_w = ui.available_width();
                                    let (r, r_resp) = ui.allocate_exact_size(
                                        Vec2::new(avail_w, 36.0),
                                        Sense::click(),
                                    );
                                    let hov = ui.ctx().animate_bool_with_time(
                                        Id::new(("dd_sw", idx)),
                                        r_resp.hovered(),
                                        0.09,
                                    );
                                    let p = ui.painter();
                                    if r_resp.is_pointer_button_down_on() {
                                        p.rect_filled(r, POPOVER_ITEM_RADIUS, pal.active_gray);
                                    } else if hov > 0.01 {
                                        p.rect_filled(
                                            r,
                                            POPOVER_ITEM_RADIUS,
                                            with_alpha_factor(pal.hover_gray, hov),
                                        );
                                    }
                                    p.line_segment(
                                        [
                                            Pos2::new(r.left() + 12.0, r.center().y),
                                            Pos2::new(r.left() + 34.0, r.center().y),
                                        ],
                                        Stroke::new(w, pal.ink_primary),
                                    );
                                    p.text(
                                        Pos2::new(r.left() + 46.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        body(),
                                        pal.ink_primary,
                                    );
                                    if active {
                                        paint_thin_checkmark(
                                            p,
                                            Pos2::new(r.right() - 14.0, r.center().y),
                                            pal.accent_ink,
                                        );
                                    }
                                    if r_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.stroke_width = w;
                                        close_dd = true;
                                    }
                                }
                            }
                            ToolbarDropdown::Categorize { .. } => {
                                let cur_path = self
                                    .current_tab()
                                    .and_then(|t| t.meta.as_ref())
                                    .and_then(|m| m.path.clone());
                                if let Some(path) = cur_path {
                                    let cols = self.settings.collections.clone();
                                    let in_any_col = cols.iter().any(|c| c.files.contains(&path));
                                    for c in &cols {
                                        let in_col = c.files.contains(&path);
                                        if menu_row_cat(
                                            ui,
                                            pal,
                                            c.resolved_icon_key(),
                                            c.resolved_color(pal.dark),
                                            &c.name,
                                            in_col,
                                        ) {
                                            self.settings
                                                .assign_file_to_collection(path.clone(), Some(&c.id));
                                            let msg = if is_en {
                                                format!("{} \"{}\"", t.categorized_toast_prefix, c.name)
                                            } else {
                                                format!("{}「{}」", t.categorized_toast_prefix, c.name)
                                            };
                                            self.show_toast(ctx, msg);
                                            close_dd = true;
                                        }
                                    }
                                    if !cols.is_empty() {
                                        hairline_h(ui, pal);
                                    }
                                    if menu_row(ui, pal, Icon::NewAndAssign, t.new_category_and_assign, "") {
                                        self.open_new_collection_dialog(Some(path.clone()));
                                        close_dd = true;
                                    }
                                    let is_pinned = self.settings.is_file_pinned(&path);
                                    if menu_row(
                                        ui,
                                        pal,
                                        Icon::pin_action(is_pinned),
                                        if is_pinned {
                                            t.unpin_doc
                                        } else {
                                            t.pin_to_library
                                        },
                                        "",
                                    ) {
                                        self.settings.toggle_pin_file(path.clone());
                                        close_dd = true;
                                    }
                                    if in_any_col
                                        && menu_row(ui, pal, Icon::Uncategorize, t.remove_from_category, "")
                                    {
                                        self.settings.assign_file_to_collection(path, None);
                                        self.show_toast(ctx, t.moved_to_uncategorized_toast);
                                        close_dd = true;
                                    }
                                } else {
                                    close_dd = true;
                                }
                            }
                            ToolbarDropdown::DocMore { .. } => {
                                let doc_kind = self
                                    .current_tab()
                                    .and_then(|tb| tb.meta.as_ref().map(|m| m.kind))
                                    .unwrap_or(DocumentKind::Pdf);
                                let in_reading = self.current_tab().is_some_and(|tb| tb.reading_mode);
                                let bookmarked = self.current_tab().is_some_and(|t| {
                                    t.annotations.has_bookmark_on_page(t.current_page)
                                });
                                if has_doc
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::bookmark_action(bookmarked),
                                        if bookmarked {
                                            t.remove_page_bookmark
                                        } else {
                                            t.add_page_bookmark
                                        },
                                        "Ctrl+D",
                                    )
                                {
                                    self.toggle_page_bookmark(ctx);
                                    close_dd = true;
                                }
                                if has_path {
                                    if menu_row(ui, pal, Icon::SaveNotes, t.save_annotations, "Ctrl+S") {
                                        let idx = self.active_tab;
                                        self.save_tab_explicit(ctx, idx);
                                        close_dd = true;
                                    }
                                    if doc_kind.supports_pdf_ops()
                                        && menu_row(ui, pal, Icon::Print, t.print, "Ctrl+P")
                                    {
                                        self.print_current_doc(ctx);
                                        close_dd = true;
                                    }
                                    hairline_h(ui, pal);
                                } else {
                                    hairline_h(ui, pal);
                                }
                                let is_crop = self.current_tab().is_some_and(|t| t.crop_margins);
                                let is_split = self.split_pane.is_some();
                                let is_snap = self.tool == ToolMode::Snapshot;
                                if has_doc
                                    && doc_kind.is_fixed_layout()
                                    && !in_reading
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::snapshot_action(is_snap),
                                        if is_snap {
                                            t.exit_snapshot
                                        } else {
                                            t.hd_snapshot
                                        },
                                        "Ctrl+Shift+S",
                                    )
                                {
                                    self.tool = if is_snap {
                                        ToolMode::Select
                                    } else {
                                        self.show_toast(ctx, t.toast_snapshot_prompt);
                                        ToolMode::Snapshot
                                    };
                                    close_dd = true;
                                }
                                if has_doc
                                    && doc_kind.is_fixed_layout()
                                    && !in_reading
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::crop_action(is_crop),
                                        if is_crop {
                                            t.restore_margins
                                        } else {
                                            t.auto_crop_margins
                                        },
                                        "Ctrl+M",
                                    )
                                {
                                    let vp = self.last_viewport_size;
                                    if let Some(tab) = self.current_tab_mut() {
                                        tab.crop_margins = !tab.crop_margins;
                                        tab.recompute_fit_zoom(vp);
                                    }
                                    close_dd = true;
                                }
                                if has_doc
                                    && doc_kind.is_fixed_layout()
                                    && !in_reading
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::split_action(is_split),
                                        if is_split {
                                            t.close_split_view
                                        } else {
                                            t.split_view
                                        },
                                        "Ctrl+\\",
                                    )
                                {
                                    self.toggle_split_view(ctx);
                                    close_dd = true;
                                }
                                hairline_h(ui, pal);
                                if has_path
                                    && doc_kind.supports_pdf_ops()
                                    && has_embeddable_changes
                                    && menu_row(ui, pal, Icon::EmbedPdf, t.embed_annotations_in_pdf, "")
                                {
                                    self.embed_annotations_in_current_pdf(ctx);
                                    close_dd = true;
                                }
                                if has_path
                                    && doc_kind.supports_pdf_ops()
                                    && menu_row(ui, pal, Icon::SavePdfAs, t.export_annotated_pdf, "")
                                {
                                    self.export_current_annotated_pdf(ctx);
                                    close_dd = true;
                                }
                                if has_doc
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::ExportNotes,
                                        if has_annos {
                                            if is_en {
                                                "Export Personal Notes…"
                                            } else {
                                                "导出个人笔记 (带回链)…"
                                            }
                                        } else {
                                            t.export_notes_empty
                                        },
                                        "",
                                    )
                                {
                                    self.export_current_annotations_md(ctx, false);
                                    close_dd = true;
                                }
                                if has_doc
                                    && has_annos
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::Export,
                                        if is_en {
                                            "Export Shareable Notes…"
                                        } else {
                                            "导出分享版笔记 (无路径)…"
                                        },
                                        "",
                                    )
                                {
                                    self.export_current_annotations_md(ctx, true);
                                    close_dd = true;
                                }
                                if has_path
                                    && matches!(
                                        doc_kind,
                                        DocumentKind::Markdown | DocumentKind::PlainText
                                    )
                                {
                                    hairline_h(ui, pal);
                                    let enc_open_id = Id::new("docmore_enc_open");
                                    let mut enc_open: bool =
                                        ctx.data(|d| d.get_temp(enc_open_id)).unwrap_or(false);
                                    let cur_enc = self
                                        .current_tab()
                                        .and_then(|tb| tb.meta.as_ref()?.path.as_ref())
                                        .map(|p| self.settings.encoding_for_path(p))
                                        .unwrap_or_default();
                                    let enc_hdr = if is_en {
                                        format!("Text Encoding: {}", cur_enc.label(true))
                                    } else {
                                        format!("文字编码：{}", cur_enc.label(false))
                                    };
                                    if menu_row(
                                        ui,
                                        pal,
                                        Icon::TypeText,
                                        &enc_hdr,
                                        if enc_open { "▴" } else { "▾" },
                                    ) {
                                        enc_open = !enc_open;
                                        ctx.data_mut(|d| d.insert_temp(enc_open_id, enc_open));
                                    }
                                    if enc_open {
                                        for choice in crate::flow_doc::markdown::TextEncodingChoice::ALL {
                                            if menu_row_option(
                                                ui,
                                                pal,
                                                None,
                                                choice.label(is_en),
                                                cur_enc == choice,
                                            ) {
                                                self.reopen_tab_with_encoding(ctx, choice);
                                                ctx.data_mut(|d| d.insert_temp(enc_open_id, false));
                                                close_dd = true;
                                            }
                                        }
                                    }
                                }
                                if has_path {
                                    hairline_h(ui, pal);
                                    if menu_row(ui, pal, Icon::FolderOpen, t.reveal_in_explorer, "") {
                                        self.reveal_tab_file(ctx, self.active_tab);
                                        close_dd = true;
                                    }
                                    if menu_row(ui, pal, Icon::Copy, t.copy_file_path, "") {
                                        if let Some(p) = self
                                            .current_tab()
                                            .and_then(|t| t.meta.as_ref())
                                            .and_then(|m| m.path.clone())
                                        {
                                            ctx.copy_text(p.to_string_lossy().to_string());
                                            self.show_toast(ctx, t.toast_copied_path);
                                        }
                                        close_dd = true;
                                    }
                                }
                                hairline_h(ui, pal);
                                if has_doc && menu_row(ui, pal, Icon::Info, t.doc_properties, "Ctrl+I") {
                                    self.properties_open = true;
                                    close_dd = true;
                                }
                                if has_path
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::ColArchive,
                                        if is_en { "Notes & Backups…" } else { "批注与备份…" },
                                        "",
                                    )
                                {
                                    self.backup_modal_open = true;
                                    close_dd = true;
                                }
                            }
                            // Strict single-exit navigation: ☰ MainMenu owns ONLY global / app-level actions
                            // (all current-document actions live exclusively in toolbar ••• DocMore).
                            ToolbarDropdown::MainMenu { .. } => {
                                if menu_row(ui, pal, Icon::Open, t.open_file, "Ctrl+O") {
                                    self.open_files_dialog();
                                    close_dd = true;
                                }
                                if !self.closed_tabs_history.is_empty()
                                    && menu_row(
                                        ui,
                                        pal,
                                        Icon::ReopenTab,
                                        t.reopen_closed_tab,
                                        "Ctrl+Shift+T",
                                    )
                                {
                                    self.reopen_closed_tab(ctx);
                                    close_dd = true;
                                }
                                hairline_h(ui, pal);
                                let theme_icon = if pal.dark { Icon::Sun } else { Icon::Moon };
                                let theme_lbl = if pal.dark {
                                    t.switch_to_light
                                } else {
                                    t.switch_to_dark
                                };
                                if menu_row(ui, pal, theme_icon, theme_lbl, "") {
                                    self.toggle_theme_action(ctx);
                                    close_dd = true;
                                }
                                if menu_row(
                                    ui,
                                    pal,
                                    if is_fs {
                                        Icon::ExitFullscreen
                                    } else {
                                        Icon::Fullscreen
                                    },
                                    if is_fs { t.exit_fullscreen } else { t.fullscreen_reading },
                                    "F11",
                                ) {
                                    self.toggle_fullscreen(ctx);
                                    close_dd = true;
                                }
                                hairline_h(ui, pal);
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::ColArchive,
                                    if is_en { "Notes & Library Backup…" } else { "批注与整库备份…" },
                                    "",
                                ) {
                                    self.backup_modal_open = true;
                                    close_dd = true;
                                }
                                if menu_row(ui, pal, Icon::Settings, t.settings, "Ctrl+,") {
                                    self.settings_open = true;
                                    close_dd = true;
                                }
                            }
                            ToolbarDropdown::MarkupOverflow { .. } => {
                                let (can_undo, can_redo) = self
                                    .current_tab()
                                    .map(|tb| (tb.annotations.can_undo(), tb.annotations.can_redo()))
                                    .unwrap_or((false, false));
                                let auto_save = self.settings.auto_save_annotations;
                                let undo_lbl = if is_en { "Undo" } else { "撤销" };
                                let redo_lbl = if is_en { "Redo" } else { "重做" };
                                if can_undo
                                    && menu_row(ui, pal, Icon::Undo, undo_lbl, "Ctrl+Z")
                                    && let Some(tab) = self.current_tab_mut()
                                    && tab.annotations.undo()
                                {
                                    let exists = |id: Option<u64>, items: &[Annotation]| {
                                        id.filter(|&i| items.iter().any(|a| a.id == i))
                                    };
                                    tab.selected_anno_id =
                                        exists(tab.selected_anno_id, &tab.annotations.items);
                                    tab.editing_freetext_id =
                                        exists(tab.editing_freetext_id, &tab.annotations.items);
                                    tab.open_note_id =
                                        exists(tab.open_note_id, &tab.annotations.items);
                                    tab.creating_comment_id =
                                        exists(tab.creating_comment_id, &tab.annotations.items);
                                    tab.expanded_margin_anno_id =
                                        exists(tab.expanded_margin_anno_id, &tab.annotations.items);
                                    tab.auto_save(auto_save);
                                    close_dd = true;
                                }
                                if can_redo
                                    && menu_row(ui, pal, Icon::Redo, redo_lbl, "Ctrl+Y")
                                    && let Some(tab) = self.current_tab_mut()
                                    && tab.annotations.redo()
                                {
                                    tab.auto_save(auto_save);
                                    close_dd = true;
                                }
                                if can_undo || can_redo {
                                    hairline_h(ui, pal);
                                }
                                if menu_row(ui, pal, Icon::Signature, t.tool_signature, "") {
                                    self.open_signature_modal();
                                    close_dd = true;
                                }
                            }
                        });
                    });
            });

        if close_dd {
            self.toolbar_dropdown = None;
        } else if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) && !trigger_rect.contains(ptr) {
                self.toolbar_dropdown = None;
            }
        }
    }

    /// Permanent flicker-free top-left chrome rendered ONCE directly inside the root `ui` after
    /// all panels (deterministic z-order above both sidebar and titlebar, strictly underneath all
    /// modals/popovers, and NEVER swaps owner panel during open/close animations):
    /// `[BrandMark]` `[Sidebar]` `[Back]` `[Forward]` ... `[Global Search]` (glides to sidebar right edge when expanded).
    pub(super) fn show_top_left_chrome(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        sidebar_w: f32,
        y_offset: f32,
    ) {
        let search_cx = (sidebar_w - 22.0).max(148.0);
        let area_w = (search_cx + 22.0).min(ui.ctx().content_rect().width());
        let rect = Rect::from_min_size(Pos2::new(0.0, y_offset), Vec2::new(area_w, TITLEBAR_HEIGHT));

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("tocoreader_top_left_chrome")
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                let p = ui.painter();

                // 1) Official brand mark (Black in Light mode, White in Dark mode)
                let logo_c = Pos2::new(20.0, rect.center().y);
                paint_icon(
                    p,
                    Rect::from_center_size(logo_c, Vec2::splat(20.0)),
                    Icon::BrandMark,
                    if pal.dark {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(20)
                    },
                );

                let sidebar_cue_until = self.sidebar_cue_until;
                let paint_chrome_btn = |ui: &mut Ui,
                                        id: &str,
                                        cx: f32,
                                        icon: Icon,
                                        icon_sz: f32,
                                        active: bool,
                                        enabled: bool,
                                        tip: &str|
                 -> bool {
                    let br =
                        Rect::from_center_size(Pos2::new(cx, rect.center().y), Vec2::splat(28.0));
                    let resp = ui.interact(
                        br,
                        Id::new(id),
                        if enabled { Sense::click() } else { Sense::hover() },
                    );
                    let hov = ui.ctx().animate_bool_with_time(
                        Id::new((id, "hov")),
                        enabled && resp.hovered() && !active,
                        0.10,
                    );
                    let p = ui.painter();
                    if active || (enabled && resp.is_pointer_button_down_on()) {
                        p.rect_filled(br, CONTROL_RADIUS, pal.active_gray);
                    } else if hov > 0.01 {
                        p.rect_filled(br, CONTROL_RADIUS, with_alpha_factor(pal.hover_gray, hov));
                    }
                    if id == "chrome_sidebar" && !active {
                        let now_t = ui.input(|i| i.time);
                        if now_t < sidebar_cue_until {
                            let rem =
                                ((sidebar_cue_until - now_t) / 1.2).clamp(0.0, 1.0) as f32;
                            let pulse = (rem * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                            p.rect_stroke(
                                br,
                                CONTROL_RADIUS,
                                Stroke::new(1.25, with_alpha_factor(pal.brand_accent, 0.55 * pulse)),
                                StrokeKind::Inside,
                            );
                            ui.ctx().request_repaint();
                        }
                    }
                    let ink = if !enabled {
                        with_alpha_factor(pal.ink_secondary, 0.36)
                    } else if active {
                        pal.ink_primary
                    } else {
                        lerp_color(pal.ink_secondary, pal.ink_primary, hov)
                    };
                    paint_icon_animated(
                        p,
                        Rect::from_center_size(br.center(), Vec2::splat(icon_sz)),
                        Id::new((id, "ico")),
                        icon,
                        IconVisualState {
                            active,
                            hovered: enabled && resp.hovered(),
                            down: enabled && resp.is_pointer_button_down_on(),
                            value: None,
                        },
                        ink,
                    );
                    if enabled {
                        resp.on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                    } else {
                        resp.on_hover_text(tip);
                        false
                    }
                };

                // 2) Button 1: Sidebar toggle
                let t = self.tr();
                let sb_active = self.sidebar_open && !self.sidebar_drag_collapsed;
                if paint_chrome_btn(
                    ui,
                    "notion_sidebar_toggle",
                    54.0,
                    if sb_active { Icon::SidebarCollapse } else { Icon::Sidebar },
                    17.5,
                    sb_active,
                    true,
                    if sb_active {
                        t.sidebar_collapse
                    } else {
                        t.sidebar_expand
                    },
                ) {
                    self.sidebar_open = !self.sidebar_open;
                    self.sidebar_drag_collapsed = false;
                    if self.sidebar_open {
                        // On desktop wide screens (>= 1240px), Library & Document Outline coexist cleanly!
                        if ui.ctx().content_rect().width() < 1240.0 {
                            self.doc_nav_panel = None;
                        }
                        if !matches!(
                            self.sidebar_tab,
                            SidebarTab::Library | SidebarTab::Recent | SidebarTab::NoteWall
                        ) {
                            self.sidebar_tab = SidebarTab::Library;
                        }
                    }
                }

                // 3) Button 2 & 3: Reading history Back & Forward arrows (always visible)
                let can_back = self
                    .current_tab()
                    .is_some_and(|t| !t.nav_back.is_empty());
                let can_fwd = self
                    .current_tab()
                    .is_some_and(|t| !t.nav_forward.is_empty());
                if paint_chrome_btn(
                    ui,
                    "top_nav_back",
                    86.0,
                    Icon::Prev,
                    16.0,
                    false,
                    can_back,
                    t.nav_back_tip,
                ) && let Some(tab) = self.current_tab_mut()
                {
                    tab.navigate_back();
                }
                if paint_chrome_btn(
                    ui,
                    "top_nav_forward",
                    116.0,
                    Icon::Next,
                    16.0,
                    false,
                    can_fwd,
                    t.nav_forward_tip,
                ) && let Some(tab) = self.current_tab_mut()
                {
                    tab.navigate_forward();
                }

                // 4) Button 4: Global Search
                if paint_chrome_btn(
                    ui,
                    "top_global_search",
                    search_cx,
                    Icon::find_action(self.global_search_open),
                    16.5,
                    self.global_search_open,
                    true,
                    if self.global_search_open { t.close_search_tip } else { t.global_search_tip },
                ) {
                    if self.global_search_open {
                        self.global_search_open = false;
                    } else {
                        self.open_global_search();
                    }
                }
            },
        );
    }

    /// Dedicated flicker-free resize handles rendered directly inside the root `ui` right after
    /// all panels so nothing inside panels can steal hover/drag, while remaining strictly below modals.
    pub(super) fn show_panel_resize_handles(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        sidebar_w: f32,
        doc_nav_edge: Option<(f32, f32, f32)>,
    ) {
        let ctx = ui.ctx().clone();
        let cr = ctx.content_rect();

        // 1) Macro Workspace Sidebar resize handle
        if sidebar_w > 24.0 {
            let rx = sidebar_w.round() - 0.5;
            let handle_r = Rect::from_min_max(
                Pos2::new(rx - 4.0, cr.top()),
                Pos2::new(rx + 4.0, cr.bottom()),
            );
            let hresp = ui.interact(handle_r, Id::new("tocoreader_sb_resize_handle"), Sense::drag());
            if hresp.hovered() || self.sidebar_resizing {
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if hresp.drag_started_by(PointerButton::Primary) {
                self.sidebar_resizing = true;
                self.sidebar_drag_collapsed = false;
            }
            let res_t = ctx.animate_bool_with_time(
                Id::new("sidebar_resize_glow"),
                hresp.hovered() || self.sidebar_resizing,
                0.12,
            );
            if res_t > 0.01 {
                paint_tapered_divider(
                    ui.painter().with_clip_rect(cr),
                    rx,
                    cr.top() + 8.0,
                    cr.bottom() - 8.0,
                    pal,
                    res_t,
                    self.sidebar_resizing,
                );
            }
        }

        // 2) Document Inspector Drawer resize handle
        if let Some((rx, y0, y1)) = doc_nav_edge {
            let handle_r = Rect::from_min_max(Pos2::new(rx - 4.0, y0), Pos2::new(rx + 4.0, y1));
            let hresp = ui.interact(handle_r, Id::new("tocoreader_dn_resize_handle"), Sense::drag());
            if hresp.hovered() || self.doc_nav_resizing {
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if hresp.drag_started_by(PointerButton::Primary) {
                self.doc_nav_resizing = true;
                self.doc_nav_drag_collapsed = false;
            }
            let res_t = ctx.animate_bool_with_time(
                Id::new("doc_nav_resize_glow"),
                hresp.hovered() || self.doc_nav_resizing,
                0.12,
            );
            if res_t > 0.01 {
                paint_tapered_divider(
                    ui.painter().with_clip_rect(cr),
                    rx,
                    y0 + 8.0,
                    y1 - 8.0,
                    pal,
                    res_t,
                    self.doc_nav_resizing,
                );
            }
        }
    }

    /// Notion-style full-height left macro workspace sidebar (`资料库` + `最近打开`):
    /// - `.resizable(false)` disables egui's built-in black separator & drag capture
    /// - Smoothly resizable via `show_panel_resize_handles` (drag < 132px collapses live; drag >= 144px before release re-expands)
    /// - Top 2-tab switcher uses active-only text labels (no redundant heading below)
    /// - Compact contextual toolbar row for create folder / open file / fold-unfold / sort dropdown
    pub(super) fn show_sidebar_drawer(&mut self, ui: &mut Ui, pal: &ThemePalette) -> f32 {
        let ctx = ui.ctx().clone();
        // Maintain live drag-resize even if currently drag-collapsed to 0px!
        if self.sidebar_resizing {
            let primary_down = ctx.input(|i| i.pointer.primary_down());
            if !primary_down {
                self.sidebar_resizing = false;
                if self.sidebar_drag_collapsed {
                    self.sidebar_open = false;
                    self.sidebar_drag_collapsed = false;
                }
            } else if let Some(ptr) = ctx.input(|i| i.pointer.interact_pos()) {
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                let max_w = (ctx.content_rect().width() * 0.42).clamp(240.0, 420.0);
                if self.sidebar_drag_collapsed {
                    if ptr.x >= 144.0 {
                        self.sidebar_drag_collapsed = false;
                        self.sidebar_width = ptr.x.clamp(196.0, max_w);
                    }
                } else if ptr.x < 132.0 {
                    self.sidebar_drag_collapsed = true;
                } else {
                    self.sidebar_width = ptr.x.clamp(196.0, max_w);
                }
            }
        }

        let should_open = self.sidebar_open && !self.sidebar_drag_collapsed;
        let anim_t = if self.sidebar_resizing {
            if should_open { 1.0 } else { 0.0 }
        } else {
            ctx.animate_bool_with_time(Id::new("sidebar_drawer_anim"), should_open, 0.16)
        };
        if anim_t <= 0.005 {
            if self.sidebar_resizing && self.sidebar_drag_collapsed {
                let cr = ctx.content_rect();
                paint_tapered_divider(
                    ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("sb_res_cue"))),
                    2.0,
                    cr.top() + 8.0,
                    cr.bottom() - 8.0,
                    pal,
                    1.0,
                    true,
                );
            }
            return 0.0;
        }
        let ease = ease_out_cubic(anim_t);
        let target_w = self.sidebar_width.clamp(196.0, 420.0);
        let drawer_w = (target_w * ease).max(1.0);
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        let side_frame = Frame::NONE.fill(pal.bg_sidebar).inner_margin(Margin::ZERO);

        egui::Panel::left("tocoreader_sidebar")
            .resizable(false)
            .exact_size(drawer_w)
            .frame(side_frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                let full_rect = ui.max_rect();
                let rx = full_rect.right().round() - 0.5;
                ui.painter().line_segment(
                    [Pos2::new(rx, full_rect.top()), Pos2::new(rx, full_rect.bottom())],
                    Stroke::new(0.75, pal.line_hair),
                );

                if drawer_w < 2.0 {
                    return;
                }

                let footer_h = 48.0;
                let body_h = (full_rect.height() - footer_h).max(80.0);
                let pinned_body = Rect::from_min_size(full_rect.min, Vec2::new(target_w, body_h));

                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(pinned_body)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_clip_rect(Rect::from_min_size(
                            full_rect.min,
                            Vec2::new(drawer_w, body_h),
                        ));
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // 1) Top 40px header row (blank spacer behind permanent `show_top_left_chrome`, drag area between > and Search)
                        let (h_rect, _) = ui.allocate_exact_size(
                            Vec2::new(target_w, TITLEBAR_HEIGHT),
                            Sense::hover(),
                        );
                        let drag_r = Rect::from_min_max(
                            Pos2::new(h_rect.left() + 134.0, h_rect.top()),
                            Pos2::new((h_rect.right() - 40.0).max(h_rect.left() + 134.0), h_rect.bottom()),
                        );
                        if drag_r.width() > 6.0 {
                            let drag_resp = ui.interact(
                                drag_r,
                                Id::new("sidebar_top_drag"),
                                Sense::click_and_drag(),
                            );
                            if drag_resp.double_clicked() {
                                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(
                                    !is_maximized,
                                ));
                            } else if drag_resp.drag_started_by(PointerButton::Primary) {
                                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                        }

                        // 2) Clean vertical 3-item primary navigation: Open File / Recent / Note Wall
                        ui.add_space(6.0);
                        let lang = self.lang();
                        let t = strings(lang);
                        let is_en = lang == ResolvedLang::EnUs;
                        let nav_items: [(usize, Icon, &str, bool); 3] = [
                            (0, Icon::Open, t.open_file, false),
                            (1, Icon::Recent, t.recent, self.on_recent_tab()),
                            (2, Icon::NoteWall, t.note_wall, self.on_note_wall()),
                        ];
                        for (idx, icon, label, active) in nav_items {
                            let (row_r, _) = ui.allocate_exact_size(
                                Vec2::new(target_w, 34.0),
                                Sense::hover(),
                            );
                            let br = row_r.shrink2(Vec2::new(10.0, 1.0));
                            let resp = ui
                                .interact(br, Id::new(("sb_vnav", idx)), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let hov = ui.ctx().animate_bool_with_time(
                                Id::new(("sb_vnav_hov", idx)),
                                resp.hovered() && !active,
                                0.10,
                            );
                            if active {
                                ui.painter()
                                    .rect_filled(br, CONTROL_RADIUS, pal.active_gray);
                            } else if hov > 0.01 {
                                ui.painter().rect_filled(
                                    br,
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
                                Rect::from_center_size(
                                    Pos2::new(br.left() + 18.0, br.center().y),
                                    Vec2::splat(16.5),
                                ),
                                Id::new(("sb_vnav_ico", idx)),
                                icon,
                                IconVisualState {
                                    active,
                                    hovered: resp.hovered(),
                                    down: resp.is_pointer_button_down_on(),
                                    value: None,
                                },
                                ink,
                            );
                            ui.painter().text(
                                Pos2::new(br.left() + 36.0, br.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                body(),
                                ink,
                            );
                            if resp.clicked() {
                                match idx {
                                    0 => self.open_files_dialog(),
                                    1 => self.open_recent_tab(),
                                    2 => self.open_note_wall_tab(),
                                    _ => {}
                                }
                            }
                        }

                        // Subtle divider right beneath primary vertical navigation
                        ui.add_space(6.0);
                        {
                            let (dr, _) = ui.allocate_exact_size(Vec2::new(target_w, 1.0), Sense::hover());
                            let y = dr.center().y.round() + 0.5;
                            ui.painter().line_segment(
                                [Pos2::new(dr.left() + 12.0, y), Pos2::new(dr.right() - 12.0, y)],
                                Stroke::new(0.75, pal.line_hair),
                            );
                        }

                        // 3) Centered 3-button Library quick action bar (New Category / Fold-Unfold / Sort)
                        ui.add_space(5.0);
                        let (act_r, _) = ui.allocate_exact_size(
                            Vec2::new(target_w, 34.0),
                            Sense::hover(),
                        );
                        let act_gap: f32 = 10.0;
                        let act_total_w: f32 = 3.0 * 26.0 + 2.0 * act_gap;
                        let centered_act_r = Rect::from_center_size(
                            act_r.center(),
                            Vec2::new(act_total_w.min(target_w - 16.0), 30.0),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(centered_act_r)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = act_gap;
                                // 1) New folder / category
                                if sidebar_mini_button(
                                    ui,
                                    pal,
                                    "lib_act_new",
                                    Icon::NewCategory,
                                    false,
                                    t.new_category,
                                )
                                .clicked()
                                {
                                    self.open_new_collection_dialog(None);
                                }
                                // 2) Fold / Unfold all folders
                                let all_collapsed = !self.settings.collections.is_empty()
                                    && self.settings.collections.iter().all(|c| {
                                        self.collapsed_collections.contains(&c.id)
                                    });
                                if sidebar_mini_button(
                                    ui,
                                    pal,
                                    "lib_act_fold",
                                    if all_collapsed { Icon::UnfoldAll } else { Icon::FoldAll },
                                    false,
                                    if all_collapsed {
                                        t.unfold_all_categories
                                    } else {
                                        t.fold_all_categories
                                    },
                                )
                                .clicked()
                                {
                                    if all_collapsed {
                                        self.collapsed_collections.clear();
                                    } else {
                                        for c in &self.settings.collections {
                                            self.collapsed_collections.insert(c.id.clone());
                                        }
                                    }
                                }
                                // 3) Sort dropdown menu
                                let sort_open = matches!(
                                    self.toolbar_dropdown,
                                    Some(ToolbarDropdown::LibrarySort { .. })
                                );
                                let sort_tip = if is_en {
                                    format!("Sort: {}", self.library_sort.label_for(lang))
                                } else {
                                    format!("排序方式：{}", self.library_sort.label_for(lang))
                                };
                                let sresp = sidebar_mini_button(
                                    ui,
                                    pal,
                                    "lib_act_sort",
                                    Icon::Sort,
                                    sort_open
                                        || self.library_sort != LibrarySortMode::Default,
                                    &sort_tip,
                                );
                                if sresp.clicked() {
                                    self.toolbar_dropdown = (!sort_open).then_some(
                                        ToolbarDropdown::LibrarySort {
                                            pos: Pos2::new(
                                                sresp.rect.left(),
                                                sresp.rect.bottom() + 6.0,
                                            ),
                                            trigger: sresp.rect,
                                        },
                                    );
                                }
                            },
                        );

                        ui.add_space(4.0);

                        // 4) Curated Library body
                        Frame::NONE
                            .inner_margin(Margin {
                                left: 10,
                                right: 10,
                                top: 2,
                                bottom: 8,
                            })
                            .show(ui, |ui| {
                                ui.set_width((target_w - 20.0).max(80.0));
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                self.show_library_panel(ui, pal);
                            });
                    },
                );

                // 5) Clean bottom-left footer: [Settings primary button] + [Expand menu chevron] (no duplicate brand logo!)
                let footer_rect = Rect::from_min_size(
                    Pos2::new(full_rect.left(), full_rect.bottom() - footer_h),
                    Vec2::new(target_w, footer_h),
                );
                let fy = footer_rect.top().round() + 0.5;
                ui.painter().line_segment(
                    [
                        Pos2::new(full_rect.left() + 10.0, fy),
                        Pos2::new(full_rect.right() - 10.0, fy),
                    ],
                    Stroke::new(0.75, pal.line_hair),
                );
                let clip_footer = Rect::from_min_size(
                    Pos2::new(full_rect.left(), full_rect.bottom() - footer_h),
                    Vec2::new(drawer_w, footer_h),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(footer_rect.shrink2(Vec2::new(8.0, 6.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.set_clip_rect(clip_footer);
                        let row_rect = ui.max_rect();
                        let t = self.tr();
                        let is_en = self.lang() == ResolvedLang::EnUs;
                        let chevron_w = 32.0;

                        // Left primary button: Settings icon + "设置" / "Settings" -> opens Settings directly
                        let set_btn_r = Rect::from_min_max(
                            row_rect.min,
                            Pos2::new(
                                (row_rect.right() - chevron_w - 4.0)
                                    .max(row_rect.left() + 40.0),
                                row_rect.bottom(),
                            ),
                        );
                        let sresp = ui
                            .interact(set_btn_r, Id::new("sb_footer_settings_btn"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let shov = ui.ctx().animate_bool_with_time(
                            Id::new("sb_footer_settings_hov"),
                            sresp.hovered(),
                            0.10,
                        );
                        if self.settings_open || sresp.is_pointer_button_down_on() {
                            ui.painter().rect_filled(
                                set_btn_r,
                                CONTROL_RADIUS,
                                pal.active_gray,
                            );
                        } else if shov > 0.01 {
                            ui.painter().rect_filled(
                                set_btn_r,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, shov),
                            );
                        }
                        paint_icon_animated(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(set_btn_r.left() + 18.0, set_btn_r.center().y),
                                Vec2::splat(16.0),
                            ),
                            Id::new("sb_footer_settings_ico"),
                            Icon::Settings,
                            IconVisualState {
                                active: self.settings_open,
                                hovered: sresp.hovered(),
                                down: sresp.is_pointer_button_down_on(),
                                value: None,
                            },
                            lerp_color(pal.ink_secondary, pal.ink_primary, shov),
                        );
                        ui.painter().text(
                            Pos2::new(set_btn_r.left() + 36.0, set_btn_r.center().y),
                            Align2::LEFT_CENTER,
                            t.settings,
                            body(),
                            pal.ink_primary,
                        );
                        if sresp.clicked() {
                            self.settings_open = true;
                            self.footer_menu_open = false;
                            self.toolbar_dropdown = None;
                            self.library_menu = None;
                        }

                        // Right independent expand chevron: opens footer menu (Theme / Update / Help & Feedback / Shortcuts)
                        let chev_r = Rect::from_center_size(
                            Pos2::new(row_rect.right() - chevron_w * 0.5, row_rect.center().y),
                            Vec2::splat(30.0),
                        );
                        let mresp = ui
                            .interact(chev_r, Id::new("sb_footer_menu_btn"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if is_en { "More options" } else { "更多选项" });
                        let mhov = ui.ctx().animate_bool_with_time(
                            Id::new("sb_footer_menu_hov"),
                            mresp.hovered() && !self.footer_menu_open,
                            0.10,
                        );
                        if self.footer_menu_open || mresp.is_pointer_button_down_on() {
                            ui.painter()
                                .rect_filled(chev_r, CONTROL_RADIUS, pal.active_gray);
                        } else if mhov > 0.01 {
                            ui.painter().rect_filled(
                                chev_r,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, mhov),
                            );
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(chev_r.center(), Vec2::splat(14.0)),
                            if self.footer_menu_open {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronUp
                            },
                            lerp_color(pal.ink_secondary, pal.ink_primary, mhov),
                        );
                        if mresp.clicked() {
                            self.footer_menu_open = !self.footer_menu_open;
                            self.footer_menu_trigger = chev_r;
                            self.toolbar_dropdown = None;
                            self.library_menu = None;
                        }
                    },
                );
            });

        drawer_w
    }

    /// Clean macro Recent Files list inside the left workspace sidebar.
    #[allow(dead_code)]
    pub(super) fn show_recent_sidebar_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let mut files = self.settings.recent_files.clone();
        if self.recent_sort_by_name {
            files.sort_by(|a, b| {
                self.settings
                    .display_label_for_path(a)
                    .to_lowercase()
                    .cmp(&self.settings.display_label_for_path(b).to_lowercase())
            });
        }
        let t = self.tr();
        if files.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 110.0) * 0.36).max(32.0));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t.no_recent_title).font(body()).color(pal.ink_secondary));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.no_recent_hint)
                        .font(caption())
                        .color(pal.ink_muted),
                );
            });
            return;
        }

        let active_path: Option<PathBuf> = self
            .current_tab()
            .and_then(|t| t.meta.as_ref())
            .and_then(|m| m.path.clone());
        let cur_menu = self.library_menu.clone();
        let mut open_req: Option<PathBuf> = None;
        let mut menu_req: Option<Option<LibraryMenuKind>> = None;

        ScrollArea::vertical()
            .id_salt("sidebar_recent_scroll")
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for path in &files {
                    let w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
                    let more_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 14.0, rect.center().y),
                        Vec2::splat(22.0),
                    );
                    let more_resp = ui
                        .interact(more_rect, Id::new(("rec_sb_more", path)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(t.categorize_and_more);
                    let menu_open_here = matches!(
                        &cur_menu,
                        Some(LibraryMenuKind::RecentCard { path: mp, .. }) if mp == path
                    );
                    let is_reading = active_path.as_ref() == Some(path);
                    let hovered = resp.hovered() || more_resp.hovered() || menu_open_here;
                    let hov = ui.ctx().animate_bool_with_time(
                        Id::new(("rec_sb_hov", path)),
                        hovered,
                        0.10,
                    );
                    let p = ui.painter();
                    if is_reading || menu_open_here {
                        p.rect_filled(rect, CONTROL_RADIUS, pal.active_gray);
                    } else if hov > 0.01 {
                        p.rect_filled(
                            rect,
                            CONTROL_RADIUS,
                            with_alpha_factor(pal.hover_gray, hov),
                        );
                    }

                    // Show category icon if categorized, otherwise crisp document icon
                    if let Some(col) = self.settings.collection_for_path(path) {
                        paint_category_icon(
                            p,
                            Rect::from_center_size(
                                Pos2::new(rect.left() + 15.0, rect.center().y),
                                Vec2::splat(15.0),
                            ),
                            col.resolved_icon_key(),
                            1.85,
                            col.resolved_color(pal.dark),
                        );
                    } else {
                        paint_icon(
                            p,
                            Rect::from_center_size(
                                Pos2::new(rect.left() + 15.0, rect.center().y),
                                Vec2::splat(15.0),
                            ),
                            Icon::Document,
                            if is_reading { pal.ink_primary } else { pal.ink_muted },
                        );
                    }

                    let label = self.settings.display_label_for_path(path);
                    let right_pad = if hovered { 28.0 } else { 10.0 };
                    let disp = truncate_to_width(
                        p,
                        &label,
                        &body(),
                        (rect.width() - 30.0 - right_pad).max(20.0),
                    );
                    p.text(
                        Pos2::new(rect.left() + 30.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        disp,
                        body(),
                        if is_reading || menu_open_here {
                            pal.ink_primary
                        } else {
                            lerp_color(pal.ink_secondary, pal.ink_primary, 0.45 + hov * 0.55)
                        },
                    );
                    if hovered {
                        paint_icon(
                            p,
                            Rect::from_center_size(more_rect.center(), Vec2::splat(14.0)),
                            Icon::More,
                            if more_resp.hovered() || menu_open_here {
                                pal.ink_primary
                            } else {
                                pal.ink_muted
                            },
                        );
                    }
                    if more_resp.clicked() {
                        if menu_open_here {
                            menu_req = Some(None);
                        } else {
                            menu_req = Some(Some(LibraryMenuKind::RecentCard {
                                path: path.clone(),
                                pos: Pos2::new(more_rect.right() + 6.0, more_rect.top()),
                                trigger: more_rect,
                                show_move_submenu: false,
                            }));
                        }
                    } else if resp.secondary_clicked() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            menu_req = Some(Some(LibraryMenuKind::RecentCard {
                                path: path.clone(),
                                pos,
                                trigger: Rect::NOTHING,
                                show_move_submenu: false,
                            }));
                        }
                    } else if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        open_req = Some(path.clone());
                    }
                }
            });

        if let Some(req) = menu_req {
            self.library_menu = req;
        }
        if let Some(p) = open_req {
            self.open_file_path(p);
        }
    }

    /// Clean upward popover anchored right-aligned directly above the bottom-left footer chevron
    /// with a crisp 8px gap above the footer divider line (never touching or overhanging).
    pub(super) fn show_sidebar_footer_menu(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.footer_menu_open || !self.sidebar_open {
            self.footer_menu_open = false;
            reset_entrance(ctx, Id::new("sb_footer_pop_enter"));
            return;
        }
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let min_w = if is_en { 216.0 } else { 188.0 };
        let max_w = if is_en { 244.0 } else { 228.0 };
        let avail_sb_w = self.footer_menu_trigger.right() - 8.0;
        let menu_w = avail_sb_w.clamp(min_w, max_w).min((screen.width() - 16.0).max(160.0));
        let anchor_right = self
            .footer_menu_trigger
            .right()
            .clamp(menu_w + 8.0, (screen.right() - 8.0).max(menu_w + 8.0));
        // `footer_menu_trigger` sits 8px below the footer divider line -> `- 16.0` gives a clean 8px gap above it.
        let anchor_bottom = (self.footer_menu_trigger.top() - 16.0).max(180.0);
        let enter = entrance_progress(ctx, Id::new("sb_footer_pop_enter"), 0.11);
        let y_shift = (1.0 - enter) * 5.0;

        let mut close_menu = false;
        let mut do_toggle_theme = false;
        let mut do_check_updates = false;
        let resp = egui::Area::new(Id::new("tocoreader_sb_footer_popover"))
            .order(Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(Pos2::new(anchor_right, anchor_bottom + y_shift))
            .show(ctx, |ui| {
                ui.multiply_opacity(enter);
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 16.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                        let theme_icon = if pal.dark { Icon::Sun } else { Icon::Moon };
                        let theme_lbl = if pal.dark {
                            t.switch_to_light
                        } else {
                            t.switch_to_dark
                        };
                        if menu_row(ui, pal, theme_icon, theme_lbl, "") {
                            do_toggle_theme = true;
                            close_menu = true;
                        }
                        if menu_row(
                            ui,
                            pal,
                            Icon::Update,
                            if is_en { "Check for Updates" } else { "检查更新" },
                            "",
                        ) {
                            do_check_updates = true;
                            close_menu = true;
                        }
                        if menu_row(
                            ui,
                            pal,
                            Icon::Info,
                            if is_en { "Feedback" } else { "反馈" },
                            "",
                        ) {
                            self.feedback.open_compose();
                            close_menu = true;
                        }

                        hairline_h(ui, pal);

                        if menu_row(ui, pal, Icon::Keyboard, t.shortcuts, "") {
                            self.settings_section = SettingsSection::Shortcuts;
                            self.settings_open = true;
                            close_menu = true;
                        }
                    });
            });

        if do_toggle_theme {
            self.toggle_theme_action(ctx);
        }
        if do_check_updates {
            self.updater.modal_open = true;
            if self.updater.status.release().is_none() {
                self.updater.start_check(ctx, true);
            }
        }
        if close_menu {
            self.footer_menu_open = false;
        } else if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) && !self.footer_menu_trigger.contains(ptr) {
                self.footer_menu_open = false;
            }
        }
    }

    /// Unified 4-in-1 Document Navigation & Inspector drawer (`页面` / `目录` / `书签` / `标注`):
    /// Opened from top-left of `reader_bar`, resizable via `show_panel_resize_handles`,
    /// centered active-only-text header with zero redundant close button.
    pub(super) fn show_doc_nav_drawer(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
    ) -> Option<(f32, f32, f32)> {
        let ctx = ui.ctx().clone();
        let has_doc = self
            .current_tab()
            .is_some_and(|t| !t.is_blank && t.meta.is_some());

        if self.doc_nav_resizing {
            let primary_down = ctx.input(|i| i.pointer.primary_down());
            if !primary_down {
                self.doc_nav_resizing = false;
                if self.doc_nav_drag_collapsed {
                    self.doc_nav_panel = None;
                    self.doc_nav_drag_collapsed = false;
                }
            } else if let Some(ptr) = ctx.input(|i| i.pointer.interact_pos()) {
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                let origin_x = ui.max_rect().left();
                let rel_w = ptr.x - origin_x;
                let max_w = (ctx.content_rect().width() * 0.42).clamp(240.0, 420.0);
                if self.doc_nav_drag_collapsed {
                    if rel_w >= 144.0 {
                        self.doc_nav_drag_collapsed = false;
                        self.doc_nav_width = rel_w.clamp(212.0, max_w);
                    }
                } else if rel_w < 132.0 {
                    self.doc_nav_drag_collapsed = true;
                } else {
                    self.doc_nav_width = rel_w.clamp(212.0, max_w);
                }
            }
        }

        let active_panel = if has_doc && !self.doc_nav_drag_collapsed {
            self.doc_nav_panel
        } else {
            None
        };
        let anim_t = if self.doc_nav_resizing {
            if active_panel.is_some() { 1.0 } else { 0.0 }
        } else {
            ctx.animate_bool_with_time(
                Id::new("doc_nav_drawer_anim"),
                active_panel.is_some(),
                0.15,
            )
        };
        if anim_t <= 0.005 {
            if self.doc_nav_resizing && self.doc_nav_drag_collapsed {
                let r = ui.max_rect();
                paint_tapered_divider(
                    ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("dn_res_cue"))),
                    r.left() + 2.0,
                    r.top() + 8.0,
                    r.bottom() - 8.0,
                    pal,
                    1.0,
                    true,
                );
            }
            return None;
        }
        let ease = ease_out_cubic(anim_t);
        let target_w = self.doc_nav_width.clamp(212.0, 420.0);
        let drawer_w = (target_w * ease).max(1.0);
        let panel_kind = active_panel.or(self.doc_nav_panel)?;

        let mut edge_out = None;
        egui::Panel::left("tocoreader_doc_nav")
            .resizable(false)
            .exact_size(drawer_w)
            .frame(Frame::NONE.fill(pal.bg_sidebar).inner_margin(Margin::ZERO))
            .show_separator_line(false)
            .show(ui, |ui| {
                let full_rect = ui.max_rect();
                let rx = full_rect.right().round() - 0.5;
                ui.painter().line_segment(
                    [Pos2::new(rx, full_rect.top()), Pos2::new(rx, full_rect.bottom())],
                    Stroke::new(0.75, pal.line_hair),
                );
                if drawer_w > 24.0 {
                    edge_out = Some((rx, full_rect.top(), full_rect.bottom()));
                }
                if drawer_w < 2.0 {
                    return;
                }

                let pinned = Rect::from_min_size(full_rect.min, Vec2::new(target_w, full_rect.height()));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(pinned)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_clip_rect(full_rect);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // Centered 4-tab active-only-text header: [页面] [目录] [书签] [标注] (zero clutter!)
                        let (hr, _) =
                            ui.allocate_exact_size(Vec2::new(target_w, 42.0), Sense::hover());
                        let t = self.tr();
                        let tabs: [(DocNavPanel, Icon, &str); 4] = [
                            (DocNavPanel::Pages, Icon::Pages, t.pages),
                            (DocNavPanel::Outline, Icon::Outline, t.outline),
                            (DocNavPanel::Bookmarks, Icon::Bookmark, t.bookmarks),
                            (DocNavPanel::Annotations, Icon::Annotations, t.annotations),
                        ];
                        let font = body();
                        let nav_dur = motion_duration(ui.ctx(), 0.14);
                        let mut widths: Vec<(f32, f32)> = Vec::with_capacity(tabs.len());
                        for (idx, &(kind, _, label)) in tabs.iter().enumerate() {
                            let tw = ui
                                .painter()
                                .layout_no_wrap(label.to_owned(), font.clone(), pal.ink_primary)
                                .size()
                                .x;
                            let exp_t = ui.ctx().animate_bool_with_time(
                                Id::new(("doc_nav_tab_exp", idx)),
                                panel_kind == kind,
                                nav_dur,
                            );
                            let target_w = 30.0 + ((tw + 36.0).ceil() - 30.0) * ease_out_cubic(exp_t);
                            widths.push((target_w, exp_t));
                        }
                        let gap = 5.0;
                        let total_tabs_w: f32 =
                            widths.iter().map(|(w, _)| *w).sum::<f32>() + gap * (tabs.len() as f32 - 1.0);
                        let mut cx = (hr.center().x - total_tabs_w * 0.5).round();
                        for (idx, ((kind, icon, label), (w, exp_t))) in
                            tabs.into_iter().zip(widths.into_iter()).enumerate()
                        {
                            let active = panel_kind == kind;
                            let br = Rect::from_min_size(
                                Pos2::new(cx, hr.center().y - 14.0),
                                Vec2::new(w, 28.0),
                            );
                            cx += w + gap;
                            let resp = ui
                                .interact(br, Id::new(("doc_nav_tab", idx)), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let resp = if active { resp } else { resp.on_hover_text(label) };
                            let hov = ui.ctx().animate_bool_with_time(
                                Id::new(("doc_nav_tab_hov", idx)),
                                resp.hovered() && !active,
                                motion_duration(ui.ctx(), 0.10),
                            );
                            if exp_t > 0.01 {
                                ui.painter().rect_filled(
                                    br,
                                    CONTROL_RADIUS,
                                    with_alpha_factor(pal.active_gray, exp_t),
                                );
                            }
                            if !active && hov > 0.01 {
                                ui.painter().rect_filled(
                                    br,
                                    CONTROL_RADIUS,
                                    with_alpha_factor(pal.hover_gray, hov),
                                );
                            }
                            let ink = lerp_color(
                                lerp_color(pal.ink_secondary, pal.ink_primary, hov),
                                pal.ink_primary,
                                exp_t,
                            );
                            let ic = Pos2::new(
                                br.center().x + (br.left() + 15.0 - br.center().x) * ease_out_cubic(exp_t),
                                br.center().y,
                            );
                            paint_icon_animated(
                                ui.painter(),
                                Rect::from_center_size(ic, Vec2::splat(15.5)),
                                Id::new(("doc_nav_ico", idx)),
                                icon,
                                IconVisualState {
                                    active,
                                    hovered: resp.hovered(),
                                    down: resp.is_pointer_button_down_on(),
                                    value: None,
                                },
                                ink,
                            );
                            if exp_t > 0.15 {
                                let text_alpha = ((exp_t - 0.15) / 0.85).clamp(0.0, 1.0);
                                ui.painter().text(
                                    Pos2::new(br.left() + 29.0, br.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    font.clone(),
                                    with_alpha_factor(ink, text_alpha),
                                );
                            }
                            if resp.clicked() {
                                self.doc_nav_panel = Some(kind);
                                self.last_doc_nav_panel = kind;
                            }
                        }

                        Frame::NONE
                            .inner_margin(Margin {
                                left: 10,
                                right: 10,
                                top: 2,
                                bottom: 10,
                            })
                            .show(ui, |ui| {
                                ui.set_width((target_w - 20.0).max(80.0));
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                match panel_kind {
                                    DocNavPanel::Pages => self.show_pages_panel(ui, pal),
                                    DocNavPanel::Outline => self.show_outline_panel(ui, pal),
                                    DocNavPanel::Bookmarks => self.show_bookmarks_panel(ui, pal),
                                    DocNavPanel::Annotations => self.show_annotations_panel(ui, pal),
                                }
                            });
                    },
                );
            });
        edge_out
    }
}
