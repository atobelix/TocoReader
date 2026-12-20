//! Main PDF canvas, split-pane view, page pointer/text interaction, and inline annotation popovers.
use super::*;

impl TocoReaderApp {
    pub(super) fn show_canvas(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let tone = self.settings.paper_tone;
        let is_new_tab = self.tabs.is_empty() || self.tabs[self.active_tab].is_blank;
        // Home shares the active tab's surface. Documents sit on a recessed canvas.
        let canvas_bg = if is_new_tab {
            pal.bg_surface
        } else {
            pal.bg_canvas
        };
        let canvas_frame = Frame::NONE.fill(canvas_bg).inner_margin(Margin::ZERO);

        egui::CentralPanel::default().frame(canvas_frame).show(ui, |ui| {
            let avail = ui.available_size();
            if (avail - self.last_viewport_size).length() > 1.0 {
                self.last_viewport_size = avail;
            }
            if let Some(tab) = self.current_tab_mut()
                && (avail - tab.fit_viewport).length() > 1.0
            {
                tab.fit_viewport = avail;
                if tab.fit_mode != FitMode::Custom {
                    let retain = !tab.last_page_rects.is_empty()
                        && tab.pending_scroll_offset.is_none() && tab.pending_scroll_target.is_none()
                        && tab.pending_scroll_to_page.is_none() && tab.pending_zoom_anchor.is_none();
                    let anchor = tab.current_view_center_y_norm();
                    let zoom = tab.zoom;
                    tab.recompute_fit_zoom(avail);
                    if retain && (zoom - tab.zoom).abs() > 0.0005 {
                        tab.jump_to_target(tab.current_page, anchor);
                    }
                }
            }

            let (dt, now_time) = ui.ctx().input(|i| (i.stable_dt, i.time));
            let reduced_motion = self.settings.reduce_motion;
            if let Some(tab) = self.current_tab_mut()
                && tab.tick_smooth_zoom(dt, now_time, reduced_motion)
            {
                ui.ctx().request_repaint();
            }

            if is_new_tab {
                self.show_welcome_state(ui, pal);
                return;
            }

            let tab_has_meta = self.tabs[self.active_tab].meta.is_some();
            if !tab_has_meta {
                if let Some(err) = self.tabs[self.active_tab].load_error.clone() {
                    let pending_p = self.tabs[self.active_tab].pending_path.clone();
                    let friendly = self.format_load_error(&err, pending_p.as_deref());
                    let is_en = self.lang() == ResolvedLang::EnUs;
                    let doc_title = self.tabs[self.active_tab].display_name().to_owned();
                    let mut do_retry = false;
                    let mut do_copy_err = false;
                    ui.vertical_centered(|ui| {
                        let avail_h = ui.available_height();
                        ui.add_space((avail_h * 0.34).max(40.0));
                        ui.label(
                            RichText::new(&doc_title)
                                .font(heading(16.0))
                                .color(pal.ink_primary),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(&friendly)
                                .font(body())
                                .color(Color32::from_rgb(200, 60, 60)),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let btn_w = if pending_p.is_some() { 236.0 } else { 124.0 };
                            ui.add_space(((ui.available_width() - btn_w) * 0.5).max(0.0));
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if pending_p.is_some()
                                && dialog_button(
                                    ui,
                                    pal,
                                    if is_en { "Retry" } else { "重试" },
                                    true,
                                    104.0,
                                )
                            {
                                do_retry = true;
                            }
                            if dialog_button(
                                ui,
                                pal,
                                if is_en { "Copy Details" } else { "复制详情" },
                                false,
                                122.0,
                            ) {
                                do_copy_err = true;
                            }
                        });
                    });
                    if do_copy_err {
                        ui.ctx().copy_text(format!("{doc_title}\n{friendly}\n{err}"));
                        self.show_toast(
                            ui.ctx(),
                            if is_en { "Copied error details" } else { "已复制错误详情" },
                        );
                    }
                    if do_retry && let Some(p) = pending_p {
                        let doc_id = self.tabs[self.active_tab].doc_id;
                        let pw = self.tabs[self.active_tab].password.clone();
                        self.tabs[self.active_tab].load_error = None;
                        self.engine.send(EngineCommand::LoadFile {
                            doc_id,
                            path: p,
                            password: pw,
                        });
                    }
                }
                return;
            }

            let space_down =
                !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_down(Key::Space));
            let middle_down = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
            let middle_pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Middle));
            let middle_released = ui.input(|i| i.pointer.button_released(PointerButton::Middle));
            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
            let secondary_pressed = ui.input(|i| i.pointer.secondary_pressed());
            let hover_pos = ui.input(|i| i.pointer.hover_pos());
            let pointer_delta = ui.input(|i| i.pointer.delta());
            let canvas_outer_rect = ui.available_rect_before_wrap();
            let pointer_in_canvas = hover_pos.is_some_and(|p| canvas_outer_rect.contains(p));

            // Middle-click auto-scroll state machine + middle-drag grab-pan
            if self.autoscroll_anchor.is_some()
                && (primary_pressed || secondary_pressed || middle_pressed)
            {
                self.autoscroll_anchor = None;
                self.middle_press_origin = None;
                self.middle_is_dragging = false;
            } else {
                if middle_pressed && pointer_in_canvas {
                    self.middle_press_origin = hover_pos;
                    self.middle_is_dragging = false;
                }
                if middle_down
                    && let (Some(orig), Some(cur)) = (self.middle_press_origin, hover_pos)
                    && (cur - orig).length() > 6.0
                {
                    self.middle_is_dragging = true;
                }
                if middle_released {
                    if let Some(orig) = self.middle_press_origin.take()
                        && !self.middle_is_dragging
                        && canvas_outer_rect.contains(orig)
                    {
                        self.autoscroll_anchor = Some(orig);
                    }
                    self.middle_is_dragging = false;
                }
            }

            // Reset long-press pan when left mouse released
            if !ui.input(|i| i.pointer.primary_down()) {
                self.blank_longpress = None;
                self.longpress_panning = false;
            }

            let effective_pan = space_down || self.middle_is_dragging || self.longpress_panning;

            // Space/Middle/LongPress hand cursor & Web-style middle-click auto-scroll cursor!
            let is_grabbing_hand = self.middle_is_dragging
                || self.longpress_panning
                || (space_down && ui.input(|i| i.pointer.primary_down()));
            let is_open_hand = space_down && !is_grabbing_hand;

            if pointer_in_canvas {
                if self.autoscroll_anchor.is_some()
                    || is_grabbing_hand
                    || is_open_hand
                {
                    // Hide OS cursor so we can render crisp 🤚 / ✊ or Web-style auto-scroll arrow.
                    ui.ctx().set_cursor_icon(CursorIcon::None);
                }
            }

            let ppp = ui.ctx().pixels_per_point();
            let page_gap = self.settings.page_gap.pixels();
            let top_pad = 22.0;
            let spread_gutter = 14.0;

            let doc_id = self.tabs[self.active_tab].doc_id;
            let page_count = self.tabs[self.active_tab].page_count();
            let zoom = self.tabs[self.active_tab].zoom;
            let rotation = self.tabs[self.active_tab].rotation_quarters;
            let layout_mode = self.tabs[self.active_tab].layout_mode;
            let cover_alone = self.settings.cover_page_alone;
            let has_margin_ext = self.tabs[self.active_tab].has_margin_annotations();
            let (margin_gutter, margin_card_w, margin_ext_w) = if has_margin_ext {
                margin_metrics(zoom)
            } else {
                (0.0, 0.0, 0.0)
            };

            let mut page_rects_rel: Vec<(usize, Pos2, Vec2, bool)> = Vec::with_capacity(page_count);
            let mut page_y_lookup: Vec<f32> = vec![0.0; page_count];
            let mut max_row_w = 0.0f32;
            let mut acc_y = top_pad;

            match layout_mode {
                PageLayoutMode::SingleContinuous => {
                    for i in 0..page_count {
                        let sz = self.tabs[self.active_tab].page_display_size(i) * zoom;
                        max_row_w = max_row_w.max(sz.x + margin_ext_w);
                        page_y_lookup[i] = acc_y;
                        page_rects_rel.push((i, Pos2::new(0.0, acc_y), sz, true));
                        acc_y += sz.y + page_gap;
                    }
                }
                PageLayoutMode::TwoPageSpread => {
                    let mut i = 0;
                    if cover_alone && page_count > 1 {
                        let sz0 = self.tabs[self.active_tab].page_display_size(0) * zoom;
                        max_row_w = max_row_w.max(sz0.x + margin_ext_w);
                        page_y_lookup[0] = acc_y;
                        page_rects_rel.push((0, Pos2::new(-sz0.x * 0.5, acc_y), sz0, true));
                        acc_y += sz0.y + page_gap;
                        i = 1;
                    }
                    while i < page_count {
                        let sz_l = self.tabs[self.active_tab].page_display_size(i) * zoom;
                        if i + 1 < page_count {
                            let sz_r = self.tabs[self.active_tab].page_display_size(i + 1) * zoom;
                            let row_w = sz_l.x + spread_gutter + sz_r.x;
                            let row_h = sz_l.y.max(sz_r.y);
                            max_row_w = max_row_w.max(row_w + margin_ext_w);
                            page_y_lookup[i] = acc_y;
                            page_y_lookup[i + 1] = acc_y;
                            page_rects_rel.push((i, Pos2::new(-row_w * 0.5, acc_y), sz_l, false));
                            page_rects_rel.push((
                                i + 1,
                                Pos2::new(-row_w * 0.5 + sz_l.x + spread_gutter, acc_y),
                                sz_r,
                                true,
                            ));
                            acc_y += row_h + page_gap;
                            i += 2;
                        } else {
                            max_row_w = max_row_w.max(sz_l.x + margin_ext_w);
                            page_y_lookup[i] = acc_y;
                            page_rects_rel.push((i, Pos2::new(-sz_l.x * 0.5, acc_y), sz_l, true));
                            acc_y += sz_l.y + page_gap;
                            i += 1;
                        }
                    }
                }
            }

            let mut visible_center_page: Option<(usize, f32)> = None;
            let mut note_anchor_screen: Option<(u64, Pos2, AnnoColor, String)> = None;
            let mut freetext_anchor_screen: Option<(u64, Pos2, AnnoColor, String)> = None;
            let mut selection_toolbar_anchor: Option<Pos2> = None;
            let mut selected_anno_anchor: Option<(u64, Pos2, AnnoColor, String)> = None;
            let mut comment_anchor_screen: Option<(u64, Pos2, AnnoColor, String)> = None;
            let mut base_render_requests: Vec<(usize, u32)> = Vec::new();
            let mut region_render_requests: Vec<(usize, RenderKind)> = Vec::new();
            let mut text_requests: Vec<usize> = Vec::new();
            let mut new_page_rects: Vec<(usize, Rect)> = Vec::new();
            let mut visible_full_pages: Vec<(usize, Rect, Rect, bool, Color32)> = Vec::new();
            let mut any_anno_animating = false;
            let now_time = ui.input(|i| i.time);

            // Compute exact axis overflow so scrollbars ONLY appear when that axis actually scrolls!
            let h_pad = if zoom > 1.25 { 84.0 } else { 52.0 };
            let raw_total_h = acc_y + 28.0;
            let raw_total_w = max_row_w + h_pad;
            let needs_v = raw_total_h > avail.y + 1.0;
            let view_w_est = if needs_v {
                (avail.x - 14.0).max(200.0)
            } else {
                avail.x.max(200.0)
            };
            let needs_h = raw_total_w > view_w_est + 1.0;
            let view_h = if needs_h {
                (avail.y - 14.0).max(200.0)
            } else {
                avail.y.max(200.0)
            };
            let needs_v = raw_total_h > view_h + 1.0;
            let view_w = if needs_v {
                (avail.x - 14.0).max(200.0)
            } else {
                avail.x.max(200.0)
            };
            let content_w = if needs_h { raw_total_w } else { view_w };
            let total_h = if needs_v { raw_total_h } else { view_h };
            let center_x_rel = content_w * 0.5;
            // Vertically center single-page / short documents (e.g. standalone images or zoomed-out pages)
            // when all pages fit completely inside the viewport!
            if !needs_v && !page_rects_rel.is_empty() {
                let used_h = (acc_y - page_gap - top_pad).max(0.0);
                let extra_y = ((view_h - used_h) * 0.5 - top_pad).max(0.0).round();
                if extra_y > 0.5 {
                    for (_, pos, _, _) in &mut page_rects_rel {
                        pos.y += extra_y;
                    }
                    for py in &mut page_y_lookup {
                        *py += extra_y;
                    }
                }
            }

            // Zero-damping 1:1 mouse wheel scrolling: read raw wheel events and bypass egui's exponential smoothing.
            // Strictly yield wheel events whenever ANY modal/popover/note-wall/find-list is open or hovered!
            let pointer_over_find = hover_pos.is_some_and(|p| self.doc_find_rect.contains(p));
            let pointer_over_preview = hover_pos.is_some_and(|p| self.is_pointer_over_link_preview(p));
            let mut direct_wheel_delta = Vec2::ZERO;
            if pointer_in_canvas
                && !pointer_over_find
                && !pointer_over_preview
                && !self.has_blocking_overlay()
            {
                ui.ctx().input(|i| {
                    for ev in &i.events {
                        if let Event::MouseWheel {
                            unit,
                            delta,
                            modifiers,
                            ..
                        } = ev
                            && !(modifiers.ctrl || modifiers.command)
                        {
                            let mult = match unit {
                                MouseWheelUnit::Point => 1.0,
                                MouseWheelUnit::Line => 46.0,
                                MouseWheelUnit::Page => view_h * 0.85,
                            };
                            let mut d = *delta * mult;
                            if modifiers.shift {
                                d = Vec2::new(d.x + d.y, 0.0);
                            }
                            direct_wheel_delta += d;
                        }
                    }
                });
                ui.ctx().input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }

            let mut scroll = ScrollArea::both()
                .id_salt(("pdf_canvas_scroll", doc_id))
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .animated(false)
                .auto_shrink([false, false]);

            // Resolve true sub-pixel cursor-anchored zoom, centered target jump, or page top jump!
            if let Some(target_off) = self.tabs[self.active_tab].pending_scroll_offset.take() {
                scroll = scroll.scroll_offset(target_off);
            } else if let Some((t_page, y_norm)) =
                self.tabs[self.active_tab].pending_scroll_target.take()
            {
                if let Some(&(_, rel_pos, sz, _)) = page_rects_rel
                    .iter()
                    .find(|(idx, _, _, _)| *idx == t_page)
                {
                    let max_sy = (total_h - view_h).max(0.0);
                    let target_y = rel_pos.y + y_norm.clamp(0.0, 1.0) * sz.y;
                    // Scroll squarely to the vertical center of the viewport!
                    let desired_sy = (target_y - view_h * 0.5).clamp(0.0, max_sy);
                    scroll = scroll.vertical_scroll_offset(desired_sy);
                }
            } else if let Some(anchor) = self.tabs[self.active_tab].pending_zoom_anchor.take() {
                if let Some(&(_, rel_pos, sz, _)) = page_rects_rel
                    .iter()
                    .find(|(idx, _, _, _)| *idx == anchor.page_idx)
                {
                    let px_rel = match layout_mode {
                        PageLayoutMode::SingleContinuous => center_x_rel - (sz.x + margin_ext_w) * 0.5,
                        PageLayoutMode::TwoPageSpread => center_x_rel + rel_pos.x - margin_ext_w * 0.5,
                    };
                    let py_rel = rel_pos.y;
                    let target_content_x = px_rel + anchor.norm_x * sz.x;
                    let target_content_y = py_rel + anchor.norm_y * sz.y;
                    let max_sx = (content_w - view_w).max(0.0);
                    let max_sy = (total_h - view_h).max(0.0);
                    let target_off = Vec2::new(
                        (target_content_x - anchor.cursor_in_view.x).clamp(0.0, max_sx),
                        (target_content_y - anchor.cursor_in_view.y).clamp(0.0, max_sy),
                    );
                    scroll = scroll.scroll_offset(target_off);
                }
            } else if let Some(target_page) =
                self.tabs[self.active_tab].pending_scroll_to_page.take()
                && let Some(&y_off) = page_y_lookup.get(target_page)
            {
                scroll = scroll.vertical_scroll_offset((y_off - 14.0).max(0.0));
            }

            let scroll_out = scroll.show(ui, |ui| {
                        // Instant, zero-damping wheel scroll
                        if direct_wheel_delta != Vec2::ZERO {
                            ui.scroll_with_delta_animation(
                                direct_wheel_delta,
                                ScrollAnimation::none(),
                            );
                        }

                        // Continuous middle-click auto-scroll velocity proportional to pointer distance
                        if let (Some(anchor), Some(cur)) = (self.autoscroll_anchor, hover_pos) {
                            let diff = cur - anchor;
                            let dt = ui.input(|i| i.stable_dt).clamp(0.004, 0.05);
                            let calc_speed = |d: f32| -> f32 {
                                let mag = d.abs();
                                if mag <= 10.0 {
                                    0.0
                                } else {
                                    let norm = (mag - 10.0) / 140.0;
                                    d.signum() * (norm * 420.0 + norm * norm * 960.0)
                                }
                            };
                            let vx = calc_speed(diff.x);
                            let vy = calc_speed(diff.y);
                            if vx.abs() > 0.1 || vy.abs() > 0.1 {
                                ui.scroll_with_delta_animation(
                                    Vec2::new(-vx * dt, -vy * dt),
                                    ScrollAnimation::none(),
                                );
                            }
                            ui.ctx().request_repaint();
                        }

                        // Grab-pan scrolling (Space+drag, Middle-drag, Long-press drag)
                        if effective_pan
                            && (self.middle_is_dragging
                                || self.longpress_panning
                                || ui.input(|i| i.pointer.primary_down()))
                            && pointer_delta != Vec2::ZERO
                        {
                            ui.scroll_with_delta_animation(pointer_delta, ScrollAnimation::none());
                        }

                        let viewport_rect = ui.clip_rect();
                        let view_center_y = viewport_rect.center().y;

                        // Allocate canvas rect with Sense::click() only so it NEVER steals hover/drag from page_resp!
                        let (canvas_rect, bg_resp) =
                            ui.allocate_exact_size(Vec2::new(content_w, total_h), Sense::click());

                        if bg_resp.secondary_clicked()
                            && let Some(pos) = bg_resp.interact_pointer_pos()
                        {
                            self.context_menu = Some(ContextMenuKind::Canvas { screen_pos: pos });
                            self.context_submenu = None;
                        } else if bg_resp.clicked() {
                            self.context_menu = None;
                            self.context_submenu = None;
                            let tab = &mut self.tabs[self.active_tab];
                            tab.selection = None;
                            tab.selected_anno_id = None;
                            tab.creating_comment_id = None;
                            tab.expanded_margin_anno_id = None;
                            tab.tag_input_buf.clear();
                            tab.open_note_id = None;
                        }

                        let center_x = canvas_rect.left() + center_x_rel;
                        let paper_fill = page_paper_fill(tone);
                        let snap_px = |v: f32| (v * ppp).round() / ppp;

                        for &(page_idx, rel_pos, sz, extends_right) in &page_rects_rel {
                            let px = snap_px(match layout_mode {
                                PageLayoutMode::SingleContinuous => center_x - (sz.x + margin_ext_w) * 0.5,
                                PageLayoutMode::TwoPageSpread => center_x + rel_pos.x - margin_ext_w * 0.5,
                            });
                            let py = snap_px(canvas_rect.top() + rel_pos.y);
                            let vis_page_rect = Rect::from_min_size(Pos2::new(px, py), sz);
                            let page_has_ext = has_margin_ext && extends_right && margin_ext_w > 1.0;
                            let sheet_rect = if page_has_ext {
                                Rect::from_min_max(
                                    vis_page_rect.min,
                                    Pos2::new(snap_px(vis_page_rect.right() + margin_ext_w), vis_page_rect.bottom()),
                                )
                            } else {
                                vis_page_rect
                            };

                            let expanded_view = viewport_rect.expand(sz.y.min(600.0) * 0.75 + 120.0);
                            if !sheet_rect.intersects(expanded_view) {
                                continue;
                            }
                            new_page_rects.push((page_idx, vis_page_rect));

                            // Sample true right-edge PDF background color (already tone-mapped!) so the
                            // extended annotation margin blends seamlessly as part of the page paper!
                            let edge_idx = (4 - (rotation as usize % 4)) % 4;
                            let ext_bg = self.tabs[self.active_tab]
                                .page_textures
                                .get(&page_idx)
                                .map(|c| c.edge_bg_colors[edge_idx])
                                .unwrap_or(paper_fill);

                            // Compute virtual uncropped full page rect so cropping white margins keeps
                            // 100% exact coordinates for text, links, annotations, and 2000% regions!
                            let crop_r = self.tabs[self.active_tab].effective_crop(page_idx);
                            let page_rect = if self.tabs[self.active_tab].crop_margins {
                                let (cx0, cy0, cw, ch) = match rotation % 4 {
                                    0 => (crop_r.x0, crop_r.y0, crop_r.width(), crop_r.height()),
                                    1 => (1.0 - crop_r.y1, crop_r.x0, crop_r.height(), crop_r.width()),
                                    2 => (1.0 - crop_r.x1, 1.0 - crop_r.y1, crop_r.width(), crop_r.height()),
                                    _ => (crop_r.y0, 1.0 - crop_r.x1, crop_r.height(), crop_r.width()),
                                };
                                let full_w = vis_page_rect.width() / cw.max(0.2);
                                let full_h = vis_page_rect.height() / ch.max(0.2);
                                Rect::from_min_size(
                                    Pos2::new(
                                        vis_page_rect.left() - cx0 * full_w,
                                        vis_page_rect.top() - cy0 * full_h,
                                    ),
                                    Vec2::new(full_w, full_h),
                                )
                            } else {
                                vis_page_rect
                            };
                            visible_full_pages.push((page_idx, vis_page_rect, page_rect, page_has_ext, ext_bg));

                            let dist = (vis_page_rect.center().y - view_center_y).abs();
                            if visible_center_page.is_none_or(|(_, best)| dist < best) {
                                visible_center_page = Some((page_idx, dist));
                            }

                            // 1) Fast full-page fallback raster (rendered once per page for instant scroll continuity)
                            {
                                let tab = &mut self.tabs[self.active_tab];
                                if !tab.page_textures.contains_key(&page_idx)
                                    && tab.requested_base.insert(page_idx)
                                {
                                    let base_scale = (1.35 * ppp).clamp(0.8, 2.0);
                                    base_render_requests.push((page_idx, (base_scale * 1000.0) as u32));
                                }
                                if !tab.page_texts.contains_key(&page_idx)
                                    && tab.requested_texts.insert(page_idx)
                                {
                                    text_requests.push(page_idx);
                                }
                            }

                            // 2) Exact 1:1 physical-pixel viewport region render (vector-sharp up to 2000% zoom!)
                            let vis_strict = vis_page_rect.intersect(viewport_rect);
                            if vis_strict.is_positive() {
                                let raw_sz = self.tabs[self.active_tab].page_raw_size(page_idx);
                                let scale_milli =
                                    ((zoom * ppp * 1000.0).round() as u32).clamp(150, 64000);
                                let full_phys_w = ((raw_sz.x as f64) * (scale_milli as f64 / 1000.0))
                                    .round()
                                    .max(1.0) as u32;
                                let full_phys_h = ((raw_sz.y as f64) * (scale_milli as f64 / 1000.0))
                                    .round()
                                    .max(1.0) as u32;

                                let sc0 = screen_to_norm(vis_strict.left_top(), page_rect, rotation);
                                let sc1 =
                                    screen_to_norm(vis_strict.right_bottom(), page_rect, rotation);
                                let s_nx0 = sc0[0].min(sc1[0]).clamp(0.0, 1.0);
                                let s_ny0 = sc0[1].min(sc1[1]).clamp(0.0, 1.0);
                                let s_nx1 = sc0[0].max(sc1[0]).clamp(0.0, 1.0);
                                let s_ny1 = sc0[1].max(sc1[1]).clamp(0.0, 1.0);

                                let tab = &mut self.tabs[self.active_tab];
                                let region_covers = tab.region_textures.get(&page_idx).is_some_and(|c| {
                                    let scale_diff =
                                        (c.scale_milli as i32 - scale_milli as i32).abs();
                                    let scale_ok = scale_diff <= (scale_milli as i32 / 120).max(2);
                                    let eps = 0.002;
                                    scale_ok
                                        && c.norm_rect.x0 <= s_nx0 + eps
                                        && c.norm_rect.y0 <= s_ny0 + eps
                                        && c.norm_rect.x1 >= s_nx1 - eps
                                        && c.norm_rect.y1 >= s_ny1 - eps
                                });

                                if !region_covers {
                                    // Debounce heavy 2560x2560 ViewportRegion renders while actively scrolling or zooming:
                                    // keep BasePage smooth at 60fps during motion, then dispatch crisp 1:1 pixels 95ms after idle.
                                    let now_t = ui.ctx().input(|i| i.time);
                                    let motion_active = (now_t - tab.last_scroll_activity_time) < 0.095
                                        || (now_t - tab.last_zoom_activity_time) < 0.095;
                                    if motion_active {
                                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                                    } else {
                                        // Overscan by 120 logical px so micro-scrolls remain razor sharp immediately
                                        let vis_over = vis_page_rect.intersect(viewport_rect.expand(120.0));
                                        let oc0 =
                                            screen_to_norm(vis_over.left_top(), page_rect, rotation);
                                        let oc1 =
                                            screen_to_norm(vis_over.right_bottom(), page_rect, rotation);
                                        let o_nx0 = oc0[0].min(oc1[0]).clamp(0.0, 1.0);
                                        let o_ny0 = oc0[1].min(oc1[1]).clamp(0.0, 1.0);
                                        let o_nx1 = oc0[0].max(oc1[0]).clamp(0.0, 1.0);
                                        let o_ny1 = oc0[1].max(oc1[1]).clamp(0.0, 1.0);

                                        let mut x0 = (o_nx0 as f64 * full_phys_w as f64)
                                            .floor()
                                            .clamp(0.0, (full_phys_w - 1) as f64)
                                            as u32;
                                        let mut y0 = (o_ny0 as f64 * full_phys_h as f64)
                                            .floor()
                                            .clamp(0.0, (full_phys_h - 1) as f64)
                                            as u32;
                                        let mut x1 = (o_nx1 as f64 * full_phys_w as f64)
                                            .ceil()
                                            .clamp((x0 + 1) as f64, full_phys_w as f64)
                                            as u32;
                                        let mut y1 = (o_ny1 as f64 * full_phys_h as f64)
                                            .ceil()
                                            .clamp((y0 + 1) as f64, full_phys_h as f64)
                                            as u32;

                                        const MAX_CROP_SIDE: u32 = 2560;
                                        if x1 - x0 > MAX_CROP_SIDE {
                                            let cx = (x0 + x1) / 2;
                                            x0 = cx.saturating_sub(MAX_CROP_SIDE / 2);
                                            x1 = (x0 + MAX_CROP_SIDE).min(full_phys_w);
                                        }
                                        if y1 - y0 > MAX_CROP_SIDE {
                                            let cy = (y0 + y1) / 2;
                                            y0 = cy.saturating_sub(MAX_CROP_SIDE / 2);
                                            y1 = (y0 + MAX_CROP_SIDE).min(full_phys_h);
                                        }
                                        let crop_w = (x1 - x0).max(1) as u16;
                                        let crop_h = (y1 - y0).max(1) as u16;
                                        let req_key = (scale_milli, x0, y0, crop_w, crop_h);

                                        if tab.requested_regions.get(&page_idx) != Some(&req_key) {
                                            tab.requested_regions.insert(page_idx, req_key);
                                            let norm_rect = NormRect {
                                                x0: x0 as f32 / full_phys_w as f32,
                                                y0: y0 as f32 / full_phys_h as f32,
                                                x1: x1 as f32 / full_phys_w as f32,
                                                y1: y1 as f32 / full_phys_h as f32,
                                            };
                                            region_render_requests.push((
                                                page_idx,
                                                RenderKind::ViewportRegion {
                                                    scale_milli,
                                                    crop_x: x0,
                                                    crop_y: y0,
                                                    crop_w,
                                                    crop_h,
                                                    norm_rect,
                                                },
                                            ));
                                        }
                                    }
                                }
                            }

                            let page_resp = ui.interact(
                                vis_page_rect,
                                Id::new(("pdf_page_hit", doc_id, page_idx)),
                                Sense::click_and_drag(),
                            );

                            // Draw the paper edge around the full extended sheet (PDF page + matched-background margin!)
                            paint_paper_edge(ui.painter(), sheet_rect, pal);
                            if page_has_ext {
                                let ext_rect = Rect::from_min_max(
                                    Pos2::new(vis_page_rect.right(), vis_page_rect.top()),
                                    sheet_rect.max,
                                );
                                let ext_clip = ext_rect.intersect(viewport_rect);
                                if ext_clip.is_positive() {
                                    let ep = ui.painter().with_clip_rect(ext_clip);
                                    ep.rect_filled(ext_rect, CornerRadius::ZERO, ext_bg);
                                    // Whisper-thin tonal seam dividing original PDF text edge from extended margin
                                    let ext_luma = ext_bg.r() as u32 * 299
                                        + ext_bg.g() as u32 * 587
                                        + ext_bg.b() as u32 * 114;
                                    let seam_col = if ext_luma < 128_000 {
                                        lerp_color(ext_bg, Color32::WHITE, 0.08)
                                    } else {
                                        lerp_color(ext_bg, Color32::BLACK, 0.06)
                                    };
                                    let sx = vis_page_rect.right().round() + 0.5;
                                    ep.line_segment(
                                        [Pos2::new(sx, ext_rect.top()), Pos2::new(sx, ext_rect.bottom())],
                                        Stroke::new(1.0, seam_col),
                                    );
                                }
                            }
                            let page_clip = vis_page_rect.intersect(viewport_rect);
                            let painter = ui.painter().with_clip_rect(page_clip);
                            painter.rect_filled(vis_page_rect, CornerRadius::ZERO, paper_fill);

                            let has_page_tex;
                            {
                                let tab = &mut self.tabs[self.active_tab];
                                let hl_rev = tab.annotations.page_revision(page_idx);
                                let annos_ref = &tab.annotations.items;
                                let mut drew_tex = false;
                                if let Some(cached) = tab.page_textures.get_mut(&page_idx) {
                                    if cached.applied_hl_rev != hl_rev {
                                        let full_norm = NormRect {
                                            x0: 0.0,
                                            y0: 0.0,
                                            x1: 1.0,
                                            y1: 1.0,
                                        };
                                        let comp = composite_highlights_into_rgba(
                                            &cached.clean_rgba,
                                            cached.width,
                                            cached.height,
                                            full_norm,
                                            page_idx,
                                            annos_ref,
                                            tone,
                                        );
                                        let pixels = comp.as_deref().unwrap_or(&cached.clean_rgba);
                                        cached.texture.set(
                                            ColorImage::from_rgba_premultiplied(
                                                [cached.width, cached.height],
                                                pixels,
                                            ),
                                            TextureOptions::LINEAR,
                                        );
                                        cached.applied_hl_rev = hl_rev;
                                    }
                                    cached.last_used_frame = self.frame_counter;
                                    paint_rotated_texture(
                                        &painter,
                                        cached.texture.id(),
                                        page_rect,
                                        rotation,
                                    );
                                    drew_tex = true;
                                }
                                if let Some(reg) = tab.region_textures.get_mut(&page_idx) {
                                    if reg.applied_hl_rev != hl_rev {
                                        let comp = composite_highlights_into_rgba(
                                            &reg.clean_rgba,
                                            reg.width,
                                            reg.height,
                                            reg.norm_rect,
                                            page_idx,
                                            annos_ref,
                                            tone,
                                        );
                                        let pixels = comp.as_deref().unwrap_or(&reg.clean_rgba);
                                        reg.texture.set(
                                            ColorImage::from_rgba_premultiplied(
                                                [reg.width, reg.height],
                                                pixels,
                                            ),
                                            TextureOptions::LINEAR,
                                        );
                                        reg.applied_hl_rev = hl_rev;
                                    }
                                    reg.last_used_frame = self.frame_counter;
                                    let reg_rect = reg.norm_rect.to_screen_rect(page_rect, rotation);
                                    let clipped = reg_rect.intersect(page_rect);
                                    if clipped.is_positive() {
                                        paint_rotated_texture(
                                            &painter,
                                            reg.texture.id(),
                                            reg_rect,
                                            rotation,
                                        );
                                        drew_tex = true;
                                    }
                                }
                                has_page_tex = drew_tex;
                            }

                            self.paint_page_annotations_and_overlays(
                                ui,
                                &painter,
                                canvas_annotations::PageOverlayCtx {
                                    page_idx,
                                    page_rect,
                                    rotation,
                                    zoom,
                                    pal,
                                    now_time,
                                    hover_pos,
                                    has_page_tex,
                                },
                                canvas_annotations::PageOverlayOut {
                                    any_anno_animating: &mut any_anno_animating,
                                    note_anchor_screen: &mut note_anchor_screen,
                                    freetext_anchor_screen: &mut freetext_anchor_screen,
                                    selection_toolbar_anchor: &mut selection_toolbar_anchor,
                                    selected_anno_anchor: &mut selected_anno_anchor,
                                    comment_anchor_screen: &mut comment_anchor_screen,
                                },
                            );

                            self.handle_page_interaction(
                                ui,
                                page_idx,
                                page_rect,
                                &page_resp,
                                effective_pan,
                            );
                        }

                        self.show_canvas_margin_column(
                            ui,
                            canvas_margin::MarginColumnParams {
                                pal,
                                visible_full_pages: &visible_full_pages,
                                doc_id,
                                zoom,
                                rotation,
                                has_margin_ext,
                                margin_gutter,
                                margin_card_w,
                            },
                        );

                        // Cross-page text selection & text-markup drag update + release handling
                        let primary_down_now = ui.input(|i| i.pointer.primary_down());
                        let live_ptr = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
                        let active_text_drag = match &self.tabs[self.active_tab].active_drag {
                            Some(ActiveDrag::TextSelect { page, anchor }) => Some((*page, *anchor, None)),
                            Some(ActiveDrag::MarkupText { page, anchor, mode }) => {
                                Some((*page, *anchor, Some(*mode)))
                            }
                            _ => None,
                        };
                        if let Some((anchor_page, anchor_gi, markup_mode)) = active_text_drag {
                            if primary_down_now {
                                if let Some(ptr) = live_ptr
                                    && !visible_full_pages.is_empty()
                                {
                                    // Find the page containing the pointer, or nearest visible page by vertical distance (handles page gaps!)
                                    let target = visible_full_pages
                                        .iter()
                                        .find(|&&(_, vis_r, _, _, _)| vis_r.contains(ptr))
                                        .copied()
                                        .or_else(|| {
                                            visible_full_pages
                                                .iter()
                                                .min_by(|a, b| {
                                                    let da = if ptr.y < a.1.top() {
                                                        a.1.top() - ptr.y
                                                    } else if ptr.y > a.1.bottom() {
                                                        ptr.y - a.1.bottom()
                                                    } else {
                                                        0.0
                                                    };
                                                    let db = if ptr.y < b.1.top() {
                                                        b.1.top() - ptr.y
                                                    } else if ptr.y > b.1.bottom() {
                                                        ptr.y - b.1.bottom()
                                                    } else {
                                                        0.0
                                                    };
                                                    da.partial_cmp(&db)
                                                        .unwrap_or(std::cmp::Ordering::Equal)
                                                })
                                                .copied()
                                        });

                                    if let Some((cur_page, _, cur_full_rect, _, _)) = target {
                                        let cur_pt = screen_to_norm(ptr, cur_full_rect, rotation);
                                        let cur_pt_clamped =
                                            [cur_pt[0].clamp(0.0, 1.0), cur_pt[1].clamp(0.0, 1.0)];
                                        let lo_p = anchor_page.min(cur_page);
                                        let hi_p = anchor_page.max(cur_page);
                                        let tab = &mut self.tabs[self.active_tab];
                                        for p_i in lo_p..=hi_p {
                                            if !tab.page_texts.contains_key(&p_i)
                                                && tab.requested_texts.insert(p_i)
                                            {
                                                text_requests.push(p_i);
                                            }
                                        }

                                        if let Some(cur_ptext) = tab.page_texts.get(&cur_page)
                                            && let Some(cur_gi) =
                                                cur_ptext.hit_test_glyph(cur_pt_clamped)
                                        {
                                            let mut segments = Vec::new();
                                            if cur_page == anchor_page {
                                                let (text, rects) =
                                                    cur_ptext.slice_text_and_rects(anchor_gi, cur_gi);
                                                if !rects.is_empty() {
                                                    segments.push(SelectionSegment {
                                                        page: anchor_page,
                                                        text,
                                                        rects,
                                                    });
                                                }
                                            } else {
                                                let forward = cur_page > anchor_page;
                                                for p_i in lo_p..=hi_p {
                                                    let Some(pt) = tab.page_texts.get(&p_i) else {
                                                        continue;
                                                    };
                                                    if pt.glyphs.is_empty() {
                                                        continue;
                                                    }
                                                    let last = pt.glyphs.len() - 1;
                                                    let (g0, g1) = if p_i == anchor_page {
                                                        if forward {
                                                            (anchor_gi.min(last), last)
                                                        } else {
                                                            (0, anchor_gi.min(last))
                                                        }
                                                    } else if p_i == cur_page {
                                                        if forward {
                                                            (0, cur_gi.min(last))
                                                        } else {
                                                            (cur_gi.min(last), last)
                                                        }
                                                    } else {
                                                        (0, last)
                                                    };
                                                    let (text, rects) = pt.slice_text_and_rects(g0, g1);
                                                    if !rects.is_empty() {
                                                        segments.push(SelectionSegment {
                                                            page: p_i,
                                                            text,
                                                            rects,
                                                        });
                                                    }
                                                }
                                            }
                                            if !segments.is_empty() {
                                                tab.selection = Some(TextSelection {
                                                    segments,
                                                    release_page: cur_page,
                                                    release_norm: cur_pt_clamped,
                                                });
                                            }
                                        }
                                    }
                                }
                            } else {
                                // Finalize cross-page drag globally even if pointer released on another page or in a gap!
                                let color = self.anno_color;
                                let width = self.stroke_width;
                                let auto_save = self.settings.auto_save_annotations;
                                let tab = &mut self.tabs[self.active_tab];
                                tab.active_drag = None;
                                if let Some(mode) = markup_mode
                                    && let Some(sel) = tab.selection.take()
                                    && !sel.is_empty()
                                {
                                    for seg in sel.segments {
                                        if seg.rects.is_empty() {
                                            continue;
                                        }
                                        let kind = match mode {
                                            TextMarkupMode::Highlight => AnnotationKind::Highlight {
                                                rects: seg.rects,
                                                text: seg.text,
                                            },
                                            TextMarkupMode::Underline => AnnotationKind::Underline {
                                                rects: seg.rects,
                                                text: seg.text,
                                                width,
                                            },
                                            TextMarkupMode::Strikeout => AnnotationKind::Strikeout {
                                                rects: seg.rects,
                                                text: seg.text,
                                                width,
                                            },
                                        };
                                        let nid = tab.annotations.add(seg.page, color, kind);
                                        tab.anno_created_times.insert(nid, now_time);
                                    }
                                    tab.auto_save(auto_save);
                                }
                            }
                        }
                    });

            if any_anno_animating {
                ui.ctx().request_repaint();
            }

            // Disarm Signature placement tool cleanly on ANY click outside a PDF page (blank canvas, chrome, etc.)
            // or middle-click, so the stamp ghost never sticks stubbornly to the cursor!
            if self.tool == ToolMode::Signature {
                let any_cancel = middle_pressed
                    || (primary_pressed
                        && hover_pos.is_some_and(|hp| {
                            !new_page_rects.iter().any(|(_, pr)| pr.contains(hp))
                        }));
                if any_cancel {
                    self.tool = ToolMode::Select;
                }
            }

            // Save exact screen-space page rectangles, inner rect & detect scrolling for floating page badge
            let prev_scroll_y = self.tabs[self.active_tab].last_scroll_offset.y;
            let (show_scroll_badge, scroll_badge_alpha) = {
                let tab = &mut self.tabs[self.active_tab];
                // Only show the transient page number when scrubbing through a document.
                let signed_dy = scroll_out.state.offset.y - tab.last_scroll_offset.y;
                let delta = signed_dy.abs();
                let scrubbing = ui.input(|i| i.pointer.primary_down() &&
                    i.pointer.hover_pos().is_some_and(|p| p.x >= scroll_out.inner_rect.right() - 6.0));
                if direct_wheel_delta != Vec2::ZERO || scrubbing || is_grabbing_hand {
                    tab.sticky_zoom_anchor = None;
                }
                if delta > 2.0 && (direct_wheel_delta != Vec2::ZERO || scrubbing || is_grabbing_hand) {
                    tab.observe_return_prompt_activity(signed_dy, 0, now_time);
                }
                if delta > scroll_out.inner_rect.height() * 0.65 || (scrubbing && delta > 1.5) {
                    tab.last_scroll_activity_time = now_time;
                }
                tab.last_scroll_offset = scroll_out.state.offset;
                tab.last_canvas_inner_rect = scroll_out.inner_rect;
                tab.last_page_rects = new_page_rects;
                let elapsed = (now_time - tab.last_scroll_activity_time) as f32;
                if elapsed < 0.95 && page_count > 1 && needs_v {
                    let alpha = if elapsed < 0.65 {
                        1.0
                    } else {
                        ((0.95 - elapsed) / 0.30).clamp(0.0, 1.0)
                    };
                    (true, alpha)
                } else {
                    (false, 0.0)
                }
            };
            let user_scrolled_down = pointer_in_canvas
                && ui.input(|i| {
                    !i.modifiers.ctrl && !i.modifiers.command && i.smooth_scroll_delta.y < -4.0
                });
            if user_scrolled_down
                && scroll_out.state.offset.y > prev_scroll_y + 12.0
                && scroll_out.state.offset.y > 60.0
            {
                let ctx = ui.ctx().clone();
                self.maybe_engage_auto_immersive(&ctx);
            }

            if show_scroll_badge && scroll_badge_alpha > 0.02 {
                let cur_p = self.tabs[self.active_tab].current_page + 1;
                let max_sy = (total_h - view_h).max(1.0);
                let frac = (scroll_out.state.offset.y / max_sy).clamp(0.0, 1.0);
                let pill_y = scroll_out.inner_rect.top()
                    + 22.0
                    + frac * (scroll_out.inner_rect.height() - 44.0).max(0.0);
                let label = format!("{cur_p} / {page_count}");
                let font = caption();
                let dp = ui.painter();
                let tw = dp
                    .layout_no_wrap(label.clone(), font.clone(), pal.ink_primary)
                    .size()
                    .x;
                let pw = (tw + 18.0).max(46.0);
                let pill_rect = Rect::from_center_size(
                    Pos2::new(scroll_out.inner_rect.right() - pw * 0.5 - 12.0, pill_y),
                    Vec2::new(pw, 24.0),
                );
                dp.rect_filled(
                    pill_rect,
                    POPOVER_ITEM_RADIUS,
                    with_alpha_factor(pal.bg_popover, scroll_badge_alpha * 0.95),
                );
                dp.rect_stroke(
                    pill_rect,
                    POPOVER_ITEM_RADIUS,
                    Stroke::new(1.0, with_alpha_factor(pal.line_hair, scroll_badge_alpha)),
                    StrokeKind::Inside,
                );
                dp.text(
                    pill_rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    with_alpha_factor(pal.ink_primary, scroll_badge_alpha),
                );
                ui.ctx().request_repaint();
            }

            // Draw Web-style auto-scroll compass + directional cursor, or crisp 🤚/✊ hand cursor
            if let Some(anchor) = self.autoscroll_anchor {
                let dp = ui.ctx().debug_painter();
                paint_autoscroll_overlay(&dp, anchor, hover_pos, pal);
            } else if pointer_in_canvas
                && let Some(hp) = hover_pos
                && (is_grabbing_hand || is_open_hand)
            {
                let dp = ui.ctx().debug_painter();
                paint_hand_cursor(&dp, hp, is_grabbing_hand);
            }

            let keep_raw_preview =
                !self.settings.theme_sync_prompted || self.theme_sync_modal.is_some();
            for (page, scale_milli) in base_render_requests {
                self.engine.send(EngineCommand::RenderPage {
                    doc_id,
                    page,
                    kind: RenderKind::BasePage { scale_milli },
                    paper_tone: tone,
                    keep_raw_preview,
                });
            }
            for (page, kind) in region_render_requests {
                self.engine.send(EngineCommand::RenderPage {
                    doc_id,
                    page,
                    kind,
                    paper_tone: tone,
                    keep_raw_preview: false,
                });
            }
            // Prioritize visible page metadata (links + native annotations) if user jumped directly here
            let mut meta_reqs = Vec::new();
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                for &(page_idx, _) in &tab.last_page_rects {
                    if tab.requested_meta_pages.insert(page_idx) {
                        meta_reqs.push(page_idx);
                    }
                }
            }
            for page in meta_reqs {
                self.engine.send(EngineCommand::EnsurePageMeta { doc_id, page });
            }
            for page in text_requests {
                self.engine
                    .send(EngineCommand::ExtractPageText { doc_id, page });
            }

            if let Some((best_page, _)) = visible_center_page
                && !ui.ctx().egui_wants_keyboard_input()
            {
                let tab = &mut self.tabs[self.active_tab];
                if best_page != tab.current_page {
                    tab.current_page = best_page;
                    tab.page_input = (best_page + 1).to_string();
                }
            }

            // Floating selection quick-markup bar (shown ONLY after drag release!)
            if self.settings.show_selection_popover
                && let Some(anchor) = selection_toolbar_anchor
                && let Some(sel) = self.tabs[self.active_tab].selection.clone()
            {
                self.show_selection_popover(ui.ctx(), pal, anchor, sel);
            }

            // Floating in-hand comment card (clamped strictly inside visible canvas — never lost!)
            if let Some((anno_id, anchor, color, comment)) = comment_anchor_screen {
                self.show_comment_popover(ui.ctx(), pal, canvas_outer_rect, anno_id, anchor, color, comment);
            } else if let Some((anno_id, anchor, color, comment)) = selected_anno_anchor {
                // Floating annotation inspector when clicking an existing highlight
                self.show_annotation_inspector(ui.ctx(), pal, anno_id, anchor, color, comment);
            }

            if let Some((note_id, screen_pos, note_color, note_text)) = note_anchor_screen {
                self.show_note_popup(ui.ctx(), pal, note_id, screen_pos, note_color, note_text);
            }
            if let Some((ft_id, screen_pos, ft_color, ft_text)) = freetext_anchor_screen {
                self.show_freetext_popup(ui.ctx(), pal, ft_id, screen_pos, ft_color, ft_text);
            }

            // Unified restrained Jump-Return / Back-to-Reading floating pill (single source of truth!)
            let ctx = ui.ctx().clone();
            self.show_return_origin_pill(&ctx, pal, canvas_outer_rect, false);
        });
    }

}

