//! Floating in-canvas popovers, annotation inspector, and context menus.
use super::*;

impl TocoReaderApp {
    /// True inline FreeText canvas editing:
    /// - Single-click selects the text and shows the sleek top control pill (`show_annotation_inspector`).
    /// - Double-click (or newly placed FreeText) opens a frameless `TextEdit` DIRECTLY INSIDE the blue box
    ///   at the exact scaled font size & color, with the compact color/size pill floating above it!
    pub(super) fn show_freetext_popup(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        ft_id: u64,
        screen_pos: Pos2,
        cur_color: AnnoColor,
        mut text: String,
    ) {
        let content = ctx.content_rect();
        let top_min = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT + 8.0;
        let auto_save = self.settings.auto_save_annotations;
        let should_focus = self.tabs[self.active_tab].focus_freetext_id == Some(ft_id);
        let zoom = self.tabs[self.active_tab].zoom.max(0.2);
        let page_is_dark = self.effective_paper_tone_for_tab(&self.tabs[self.active_tab])
            == PaperTone::NightInvert;
        let font_sz = self.tabs[self.active_tab]
            .annotations
            .items
            .iter()
            .find_map(|a| {
                if a.id == ft_id
                    && let AnnotationKind::FreeText { font_size, .. } = a.kind
                {
                    Some(font_size)
                } else {
                    None
                }
            })
            .unwrap_or(13.0);
        let scaled_sz = (font_sz * zoom).clamp(9.0, 96.0);
        let text_col = if page_is_dark {
            cur_color.note_ink_accent(true)
        } else {
            cur_color.stroke()
        };
        let max_box_w = (content.right() - screen_pos.x - 16.0).clamp(110.0, 460.0);
        let est_w = {
            let measured = ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    if text.is_empty() {
                        "输入文字".to_owned()
                    } else {
                        text.lines()
                            .max_by_key(|l| l.len())
                            .unwrap_or("")
                            .to_owned()
                    },
                    FontId::proportional(scaled_sz),
                    text_col,
                )
                .size()
                .x
            });
            (measured + 28.0).clamp(92.0, max_box_w)
        };
        let pad_px = (4.0 * zoom).clamp(3.0, 8.0) as i8;
        let box_pos = Pos2::new(
            (screen_pos.x - pad_px as f32).clamp(8.0, (content.right() - 80.0).max(8.0)),
            (screen_pos.y - pad_px as f32).clamp(top_min, (content.bottom() - 36.0).max(top_min)),
        );

        let mut close = false;
        let mut delete = false;

        // 1) Direct inline TextEdit INSIDE the blue frame right on the PDF page!
        let inline_resp = egui::Area::new(Id::new(("freetext_inline_box", ft_id)))
            .order(Order::Foreground)
            .fixed_pos(box_pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(37, 114, 232, 16))
                    .corner_radius(MICRO_RADIUS)
                    .stroke(Stroke::new(1.25, Color32::from_rgb(37, 114, 232)))
                    .inner_margin(Margin::same(pad_px))
                    .show(ui, |ui| {
                        let resp = ui.add(
                            TextEdit::multiline(&mut text)
                                .id_salt(("freetext_edit", ft_id))
                                .desired_rows(1)
                                .desired_width(est_w)
                                .text_color(text_col)
                                .font(FontId::proportional(scaled_sz))
                                .frame(Frame::NONE)
                                .margin(Margin::ZERO)
                                .hint_text(
                                    RichText::new(self.tr().freetext_hint)
                                        .font(FontId::proportional(scaled_sz))
                                        .color(with_alpha_factor(text_col, 0.45)),
                                ),
                        );
                        if should_focus {
                            resp.request_focus();
                            self.tabs[self.active_tab].focus_freetext_id = None;
                        }
                        if resp.changed() {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.update_note_content(ft_id, text);
                            tab.auto_save(auto_save);
                        }
                    });
            });

        // 2) Compact top floating pill right above the blue box (Color + Font Size A- / pt / A+ + Delete)
        let bar_w = 228.0f32;
        let bar_h = 34.0f32;
        let bar_y = if box_pos.y - bar_h - 8.0 >= top_min {
            box_pos.y - bar_h - 8.0
        } else {
            (inline_resp.response.rect.bottom() + 8.0).min(content.bottom() - bar_h - 8.0)
        };
        let bar_pos = Pos2::new(
            (inline_resp.response.rect.center().x - bar_w * 0.5)
                .clamp(10.0, (content.right() - bar_w - 10.0).max(10.0)),
            bar_y,
        );
        let bar_resp = egui::Area::new(Id::new(("freetext_top_bar", ft_id)))
            .order(Order::Foreground)
            .fixed_pos(bar_pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for color in AnnoColor::ALL {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                if color == cur_color {
                                    ui.painter().circle_stroke(
                                        r.center(),
                                        7.8,
                                        Stroke::new(1.4, color.stroke()),
                                    );
                                }
                                ui.painter().circle_filled(r.center(), 5.0, color.swatch());
                                if resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    let tab = &mut self.tabs[self.active_tab];
                                    tab.annotations.set_color(ft_id, color);
                                    tab.auto_save(auto_save);
                                }
                            }
                            subtle_v_sep(ui, pal);
                            for (delta, lbl) in [(-2.0f32, "A-"), (2.0f32, "A+")] {
                                let (br, bresp) = ui.allocate_exact_size(
                                    Vec2::new(22.0, 22.0),
                                    Sense::click(),
                                );
                                let bresp = bresp.on_hover_cursor(CursorIcon::PointingHand);
                                if bresp.hovered() {
                                    ui.painter().rect_filled(br, MICRO_RADIUS, pal.hover_gray);
                                }
                                ui.painter().text(
                                    br.center(),
                                    Align2::CENTER_CENTER,
                                    lbl,
                                    caption(),
                                    pal.ink_primary,
                                );
                                if bresp.clicked() {
                                    let tab = &mut self.tabs[self.active_tab];
                                    if tab.annotations.set_freetext_font_size(ft_id, delta) {
                                        tab.auto_save(auto_save);
                                    }
                                }
                            }
                            ui.label(
                                RichText::new(format!("{}", font_sz.round() as i32))
                                    .font(tabular_caption())
                                    .color(pal.ink_muted),
                            );
                            subtle_v_sep(ui, pal);
                            let del_tip = self.tr().delete;
                            if icon_button_sized(
                                ui,
                                pal,
                                Icon::Trash,
                                Vec2::splat(22.0),
                                12.0,
                                false,
                                true,
                                del_tip,
                            )
                            .clicked()
                            {
                                delete = true;
                            }
                        });
                    });
            });

        // Click outside BOTH the inline blue box and the top pill cleanly commits editing!
        if !delete
            && !close
            && !should_focus
            && ctx.input(|i| i.pointer.any_pressed())
            && let Some(ptr) = ctx.input(|i| i.pointer.interact_pos())
            && !inline_resp.response.rect.contains(ptr)
            && !bar_resp.response.rect.contains(ptr)
        {
            close = true;
        }

        if delete {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(ft_id);
            tab.editing_freetext_id = None;
            tab.selected_anno_id = None;
            tab.auto_save(auto_save);
        } else if close {
            let tab = &mut self.tabs[self.active_tab];
            let is_empty = tab.annotations.items.iter().any(|a| {
                a.id == ft_id
                    && matches!(&a.kind, AnnotationKind::FreeText { content, .. } if content.trim().is_empty())
            });
            if is_empty {
                tab.annotations.remove_by_id(ft_id);
                tab.selected_anno_id = None;
            }
            tab.editing_freetext_id = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn show_comment_popover(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        canvas_rect: Rect,
        anno_id: u64,
        anchor: Pos2,
        cur_color: AnnoColor,
        mut comment_text: String,
    ) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;

        let card_w = 286.0;
        let card_h = 168.0;
        let pad = 12.0;
        let anim_t = ctx.animate_bool_with_time(Id::new(("comment_pop_anim", anno_id)), true, 0.14);
        let rise = (1.0 - ease_out_cubic(anim_t)) * 6.0;

        let min_x = canvas_rect.left() + pad;
        let max_x = (canvas_rect.right() - card_w - pad).max(min_x);
        let min_y = canvas_rect.top() + pad;
        let max_y = (canvas_rect.bottom() - card_h - pad).max(min_y);

        // Place right below the highlighted line (or flip above if near bottom), always clamped inside viewport
        let pref_y = if anchor.y + 18.0 + card_h <= canvas_rect.bottom() - pad {
            anchor.y + 18.0 + rise
        } else {
            anchor.y - card_h - 14.0 - rise
        };
        let pos = Pos2::new(
            (anchor.x - card_w * 0.35).clamp(min_x, max_x).round(),
            pref_y.clamp(min_y, max_y).round(),
        );

        let auto_save = self.settings.auto_save_annotations;
        let should_focus = self.tabs[self.active_tab].focus_comment_id == Some(anno_id);
        let mut close_card = false;
        let mut delete_anno = false;

        // Collect existing attached tags & live autocomplete suggestions (ZERO hardcoded preset tags!)
        let cur_tags: Vec<String> = self.tabs[self.active_tab]
            .annotations
            .items
            .iter()
            .find(|a| a.id == anno_id)
            .map(|a| a.tags.clone())
            .unwrap_or_default();
        let tag_query = self.tabs[self.active_tab].tag_input_buf.clone();
        let tag_suggestions = self.collect_tag_suggestions(&cur_tags, &tag_query);

        // Panel 1: Initial creation floating popover (auto-saves automatically; NO redundant "Done" button!)
        egui::Area::new(Id::new(("comment_popover", anno_id)))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        let inner_w = card_w - 24.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        // Header row: 5 color dots + Trash + Close (clean, restrained)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for color in AnnoColor::ALL {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                if color == cur_color {
                                    ui.painter().circle_stroke(
                                        r.center(),
                                        8.0,
                                        Stroke::new(1.4, color.stroke()),
                                    );
                                }
                                ui.painter()
                                    .circle_filled(r.center(), 5.0, color.swatch());
                                if resp.on_hover_text(color.name_for(lang)).clicked() {
                                    let tab = &mut self.tabs[self.active_tab];
                                    tab.annotations.set_color(anno_id, color);
                                    tab.auto_save(auto_save);
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(24.0),
                                    12.0,
                                    false,
                                    true,
                                    t.close,
                                )
                                .clicked()
                                {
                                    close_card = true;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Trash,
                                    Vec2::splat(24.0),
                                    13.0,
                                    false,
                                    true,
                                    t.delete_annotation,
                                )
                                .clicked()
                                {
                                    delete_anno = true;
                                }
                            });
                        });

                        let resp = ui.add(
                            TextEdit::multiline(&mut comment_text)
                                .id_salt(("inhand_comment", anno_id))
                                .desired_rows(3)
                                .desired_width(inner_w)
                                .text_color(pal.ink_primary)
                                .font(body())
                                .frame(Frame::NONE)
                                .hint_text(t.comment_hint),
                        );
                        if should_focus {
                            resp.request_focus();
                            self.tabs[self.active_tab].focus_comment_id = None;
                        }
                        if resp.changed() {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.update_comment(anno_id, comment_text);
                            tab.auto_save(auto_save);
                        }

                        // Attached tags row (strictly ONLY user's own tags — completely empty when none!)
                        if !cur_tags.is_empty() {
                            hairline_h(ui, pal);
                            let mut remove_tag: Option<String> = None;
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                for tg in &cur_tags {
                                    let lbl = format!("#{tg}");
                                    let font = caption();
                                    let tw = ui
                                        .painter()
                                        .layout_no_wrap(lbl.clone(), font.clone(), pal.accent_ink)
                                        .size()
                                        .x;
                                    let (r, tr) = ui.allocate_exact_size(
                                        Vec2::new(tw + 22.0, 21.0),
                                        Sense::click(),
                                    );
                                    let bg = if tr.hovered() {
                                        pal.hover_gray
                                    } else {
                                        pal.brand_accent_soft
                                    };
                                    ui.painter().rect_filled(r, CONTROL_RADIUS, bg);
                                    ui.painter().text(
                                        Pos2::new(r.left() + 7.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        lbl,
                                        font,
                                        pal.accent_ink,
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            Pos2::new(r.right() - 10.0, r.center().y),
                                            Vec2::splat(9.5),
                                        ),
                                        Icon::Close,
                                        if tr.hovered() {
                                            pal.ink_primary
                                        } else {
                                            with_alpha_factor(pal.accent_ink, 0.65)
                                        },
                                    );
                                    let rm_tip = if is_en { "Click to remove tag" } else { "点击移除标签" };
                                    if tr
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(rm_tip)
                                        .clicked()
                                    {
                                        remove_tag = Some(tg.clone());
                                    }
                                }
                            });
                            if let Some(tg) = remove_tag {
                                let tab = &mut self.tabs[self.active_tab];
                                tab.annotations.toggle_tag(anno_id, &tg);
                                tab.auto_save(auto_save);
                            }
                        }

                        // Tag input + live autocomplete suggestions
                        if cur_tags.is_empty() {
                            hairline_h(ui, pal);
                        }
                        let tag_edit = centered_singleline_input(
                            ui,
                            pal,
                            &mut self.tabs[self.active_tab].tag_input_buf,
                            Vec2::new(inner_w, 26.0),
                            false,
                            t.add_tag_hint,
                            Id::new(("anno_tag_inp", anno_id)),
                        );

                        let typed_clean = self.tabs[self.active_tab]
                            .tag_input_buf
                            .trim()
                            .trim_start_matches('#')
                            .to_owned();
                        let exact_exists_in_cur = !typed_clean.is_empty()
                            && cur_tags.iter().any(|c| c.eq_ignore_ascii_case(&typed_clean));
                        let exact_in_sugg = !typed_clean.is_empty()
                            && tag_suggestions
                                .iter()
                                .any(|s| s.eq_ignore_ascii_case(&typed_clean));

                        let mut picked_tag: Option<String> = None;

                        if (tag_edit.has_focus() || tag_edit.lost_focus())
                            && ui.input(|i| i.key_pressed(Key::Enter))
                            && !typed_clean.is_empty()
                        {
                            if exact_in_sugg || tag_suggestions.is_empty() {
                                picked_tag = Some(typed_clean.clone());
                            } else {
                                let top = &tag_suggestions[0];
                                if top.to_lowercase().starts_with(&typed_clean.to_lowercase()) {
                                    picked_tag = Some(top.clone());
                                } else {
                                    picked_tag = Some(typed_clean.clone());
                                }
                            }
                            tag_edit.request_focus();
                        }

                        let show_sugg = (tag_edit.has_focus() || !typed_clean.is_empty())
                            && (!tag_suggestions.is_empty()
                                || (!typed_clean.is_empty() && !exact_exists_in_cur));
                        if show_sugg {
                            Frame::NONE
                                .fill(pal.bg_subtle)
                                .corner_radius(CONTROL_RADIUS)
                                .stroke(Stroke::new(1.0, pal.line_hair))
                                .inner_margin(Margin::same(4))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 8.0).max(80.0));
                                    ui.spacing_mut().item_spacing.y = 2.0;

                                    for (si, cand) in tag_suggestions.iter().enumerate() {
                                        let w = ui.available_width();
                                        let (sr, sresp) = ui.allocate_exact_size(
                                            Vec2::new(w, 24.0),
                                            Sense::click(),
                                        );
                                        if sresp.hovered() || (si == 0 && !typed_clean.is_empty()) {
                                            ui.painter().rect_filled(
                                                sr,
                                                CONTROL_RADIUS,
                                                if sresp.hovered() {
                                                    pal.active_gray
                                                } else {
                                                    pal.hover_gray
                                                },
                                            );
                                        }
                                        ui.painter().text(
                                            Pos2::new(sr.left() + 8.0, sr.center().y),
                                            Align2::LEFT_CENTER,
                                            format!("#{cand}"),
                                            caption(),
                                            pal.ink_primary,
                                        );
                                        if sresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                            picked_tag = Some(cand.clone());
                                        }
                                    }

                                    if !typed_clean.is_empty()
                                        && !exact_exists_in_cur
                                        && !exact_in_sugg
                                    {
                                        let w = ui.available_width();
                                        let (cr, cresp) = ui.allocate_exact_size(
                                            Vec2::new(w, 24.0),
                                            Sense::click(),
                                        );
                                        if cresp.hovered() {
                                            ui.painter().rect_filled(
                                                cr,
                                                CONTROL_RADIUS,
                                                pal.hover_gray,
                                            );
                                        }
                                        let create_lbl = if is_en {
                                            format!("Create #{typed_clean}")
                                        } else {
                                            format!("新建标签 #{typed_clean}")
                                        };
                                        paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(cr.left_center() + Vec2::new(14.0, 0.0), Vec2::splat(15.0)),
                                            Icon::NewTag,
                                            pal.accent_ink,
                                        );
                                        ui.painter().text(
                                            Pos2::new(cr.left() + 26.0, cr.center().y),
                                            Align2::LEFT_CENTER,
                                            create_lbl,
                                            caption(),
                                            pal.accent_ink,
                                        );
                                        if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                            picked_tag = Some(typed_clean.clone());
                                        }
                                    }
                                });
                        }

                        if let Some(tag_to_add) = picked_tag {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.add_tag(anno_id, &tag_to_add);
                            tab.tag_input_buf.clear();
                            tab.auto_save(auto_save);
                        }
                    });
            });

        if delete_anno {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(anno_id);
            tab.selected_anno_id = None;
            tab.creating_comment_id = None;
            tab.expanded_margin_anno_id = None;
            tab.tag_input_buf.clear();
            tab.auto_save(auto_save);
        } else if close_card {
            let vp = self.last_viewport_size;
            let tab = &mut self.tabs[self.active_tab];
            tab.creating_comment_id = None;
            tab.tag_input_buf.clear();
            if tab.has_margin_annotations() {
                tab.recompute_fit_zoom(vp);
            }
        }
    }

    pub(super) fn show_selection_popover(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        anchor: Pos2,
        sel: TextSelection,
    ) {
        let lang = self.lang();
        let is_en = lang == ResolvedLang::EnUs;
        let content = ctx.content_rect();
        let top_min = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT + 8.0;
        let has_lookup = !self.settings.selection_lookup_url.trim().is_empty();
        let tray_open = self.sel_bar_palette_open;
        let tray_t = ctx.animate_bool_with_time(
            Id::new("pdf_sel_tray_anim"),
            tray_open,
            motion_duration(ctx, 0.12),
        );
        if tray_t > 0.002 && tray_t < 0.998 {
            ctx.request_repaint();
        }
        let bar_w = if is_en { 416.0 } else { 366.0 } + if has_lookup { 56.0 } else { 0.0 };
        let bar_h = 40.0 + if tray_open { 38.0 } else { 0.0 };
        let now = ctx.input(|i| i.time);
        let width = self.stroke_width;
        let pop_t = ctx.animate_bool_with_time(Id::new("sel_popover_anim"), true, 0.12);
        let rise = (1.0 - ease_out_cubic(pop_t)) * 5.0;

        let y = if anchor.y + 14.0 + bar_h <= content.bottom() - 12.0 {
            anchor.y + 14.0 + rise
        } else {
            (anchor.y - bar_h - 14.0 - rise).max(top_min)
        };
        let bar_pos = Pos2::new(
            (anchor.x - bar_w * 0.5).clamp(10.0, (content.right() - bar_w - 10.0).max(10.0)),
            y.max(top_min),
        );
        let auto_save = self.settings.auto_save_annotations;
        let active_col = self.anno_color;

        let mut apply_hl: Option<AnnoColor> = None;
        let mut apply_ul = false;
        let mut apply_st = false;
        let mut apply_note = false;
        let mut apply_copy = false;
        let mut apply_card = false;
        let mut apply_lookup = false;

        egui::Area::new(Id::new("selection_floating_bar"))
            .order(Order::Foreground)
            .fixed_pos(bar_pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 5.0);

                        // Row 1: Unified Horizontal Action Capsule (Icon + Label, 1 active color + 1 default underline)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;

                            if reading_mode::sel_color_pill(
                                ui,
                                pal,
                                active_col.swatch(),
                                if is_en { "Highlight" } else { "高亮" },
                            ) {
                                apply_hl = Some(active_col);
                            }
                            let (chev_r, chev_resp) =
                                ui.allocate_exact_size(Vec2::new(20.0, 28.0), Sense::click());
                            if tray_open || chev_resp.hovered() {
                                ui.painter().rect_filled(
                                    chev_r,
                                    CONTROL_RADIUS,
                                    if tray_open { pal.active_gray } else { pal.hover_gray },
                                );
                            }
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(chev_r.center(), Vec2::splat(11.0)),
                                if tray_open { Icon::ChevronUp } else { Icon::ChevronDown },
                                if tray_open || chev_resp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_muted
                                },
                            );
                            if chev_resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(if is_en {
                                    "Colors & styles"
                                } else {
                                    "展开更多颜色与样式"
                                })
                                .clicked()
                            {
                                self.sel_bar_palette_open = !self.sel_bar_palette_open;
                            }

                            subtle_v_sep(ui, pal);

                            if reading_mode::sel_action_pill(
                                ui,
                                pal,
                                Icon::Underline,
                                if is_en { "Underline" } else { "划线" },
                            ) {
                                apply_ul = true;
                            }
                            if reading_mode::sel_action_pill(
                                ui,
                                pal,
                                Icon::NewComment,
                                if is_en { "Note" } else { "笔记" },
                            ) {
                                apply_note = true;
                            }
                            if reading_mode::sel_action_pill(
                                ui,
                                pal,
                                Icon::Copy,
                                if is_en { "Copy" } else { "复制" },
                            ) {
                                apply_copy = true;
                            }
                            if reading_mode::sel_action_pill(
                                ui,
                                pal,
                                Icon::SaveCard,
                                if is_en { "Card" } else { "卡片" },
                            ) {
                                apply_card = true;
                            }
                            if has_lookup
                                && reading_mode::sel_action_pill(
                                    ui,
                                    pal,
                                    Icon::ColGlobe,
                                    if is_en { "Lookup" } else { "查词" },
                                )
                            {
                                apply_lookup = true;
                            }
                        });

                        // Row 2: Expandable Horizontal Color & Style Tray
                        if tray_t > 0.04 {
                            ui.scope(|ui| {
                                ui.multiply_opacity(tray_t);
                                hairline_h(ui, pal);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for color in AnnoColor::ALL {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::splat(24.0),
                                            Sense::click(),
                                        );
                                        if color == active_col || resp.hovered() {
                                            ui.painter().circle_stroke(
                                                rect.center(),
                                                9.2,
                                                Stroke::new(
                                                    if color == active_col { 1.6 } else { 1.2 },
                                                    color.stroke(),
                                                ),
                                            );
                                        }
                                        ui.painter()
                                            .circle_filled(rect.center(), 6.2, color.swatch());
                                        if resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(color.name_for(lang))
                                            .clicked()
                                        {
                                            apply_hl = Some(color);
                                        }
                                    }
                                    subtle_v_sep(ui, pal);
                                    if reading_mode::sel_action_pill(
                                        ui,
                                        pal,
                                        Icon::Highlight,
                                        if is_en { "Highlight" } else { "高亮" },
                                    ) {
                                        apply_hl = Some(active_col);
                                    }
                                    if reading_mode::sel_action_pill(
                                        ui,
                                        pal,
                                        Icon::Underline,
                                        if is_en { "Underline" } else { "下划线" },
                                    ) {
                                        apply_ul = true;
                                    }
                                    if reading_mode::sel_action_pill(
                                        ui,
                                        pal,
                                        Icon::Strikeout,
                                        if is_en { "Strike" } else { "删除线" },
                                    ) {
                                        apply_st = true;
                                    }
                                });
                            });
                        }
                    });
            });

        if let Some(color) = apply_hl {
            self.anno_color = color;
            let tab = &mut self.tabs[self.active_tab];
            for seg in &sel.segments {
                if seg.rects.is_empty() {
                    continue;
                }
                let nid = tab.annotations.add(
                    seg.page,
                    color,
                    AnnotationKind::Highlight {
                        rects: seg.rects.clone(),
                        text: seg.text.clone(),
                    },
                );
                tab.anno_created_times.insert(nid, now);
            }
            tab.auto_save(auto_save);
            tab.selection = None;
            self.sel_bar_palette_open = false;
        } else if apply_ul {
            let tab = &mut self.tabs[self.active_tab];
            for seg in &sel.segments {
                if seg.rects.is_empty() {
                    continue;
                }
                let nid = tab.annotations.add(
                    seg.page,
                    active_col,
                    AnnotationKind::Underline {
                        rects: seg.rects.clone(),
                        text: seg.text.clone(),
                        width,
                    },
                );
                tab.anno_created_times.insert(nid, now);
            }
            tab.auto_save(auto_save);
            tab.selection = None;
            self.sel_bar_palette_open = false;
        } else if apply_st {
            let tab = &mut self.tabs[self.active_tab];
            for seg in &sel.segments {
                if seg.rects.is_empty() {
                    continue;
                }
                let nid = tab.annotations.add(
                    seg.page,
                    active_col,
                    AnnotationKind::Strikeout {
                        rects: seg.rects.clone(),
                        text: seg.text.clone(),
                        width,
                    },
                );
                tab.anno_created_times.insert(nid, now);
            }
            tab.auto_save(auto_save);
            tab.selection = None;
            self.sel_bar_palette_open = false;
        } else if apply_note {
            let tab = &mut self.tabs[self.active_tab];
            let mut primary_id = None;
            for seg in &sel.segments {
                if seg.rects.is_empty() {
                    continue;
                }
                let nid = tab.annotations.add(
                    seg.page,
                    active_col,
                    AnnotationKind::Highlight {
                        rects: seg.rects.clone(),
                        text: seg.text.clone(),
                    },
                );
                tab.anno_created_times.insert(nid, now);
                if primary_id.is_none() {
                    primary_id = Some(nid);
                }
            }
            if let Some(new_id) = primary_id {
                tab.selected_anno_id = Some(new_id);
                tab.creating_comment_id = Some(new_id);
                tab.expanded_margin_anno_id = None;
                tab.focus_comment_id = Some(new_id);
            }
            tab.selection = None;
            tab.auto_save(auto_save);
            self.sel_bar_palette_open = false;
        } else if apply_copy {
            let raw = sel.full_text();
            let out = if self.settings.smart_copy_text {
                smart_clean_copied_text(&raw)
            } else {
                raw
            };
            ctx.copy_text(out);
            self.tabs[self.active_tab].selection = None;
            self.sel_bar_palette_open = false;
        } else if apply_card {
            let raw = sel.full_text();
            let page = sel.segments.first().map_or(0, |s| s.page);
            let doc_title = self.tabs[self.active_tab].display_name().to_owned();
            let draft = card_studio::CardDraft::new(
                raw,
                String::new(),
                Vec::new(),
                doc_title,
                page,
                lang,
            );
            self.tabs[self.active_tab].selection = None;
            self.sel_bar_palette_open = false;
            self.open_card_studio(draft);
        } else if apply_lookup {
            let raw = sel.full_text();
            let cleaned = if self.settings.smart_copy_text {
                smart_clean_copied_text(&raw)
            } else {
                raw
            };
            let enc = percent_encode_url_param(cleaned.trim());
            let tmpl = self.settings.selection_lookup_url.trim();
            let url = if tmpl.contains("{text}") {
                tmpl.replace("{text}", &enc)
            } else {
                format!("{tmpl}{enc}")
            };
            if let Err(e) = open_external_url(&url) {
                self.show_toast(ctx, e);
            }
            self.tabs[self.active_tab].selection = None;
            self.sel_bar_palette_open = false;
        }
    }

    pub(super) fn show_annotation_inspector(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        anno_id: u64,
        anchor: Pos2,
        cur_color: AnnoColor,
        comment_text: String,
    ) {
        let anno_kind = self.tabs[self.active_tab]
            .annotations
            .items
            .iter()
            .find(|a| a.id == anno_id)
            .map(|a| a.kind.clone());
        let Some(kind) = anno_kind else {
            return;
        };
        let is_sig = matches!(kind, AnnotationKind::Signature { .. });
        let is_ft = matches!(kind, AnnotationKind::FreeText { .. });
        let is_en = self.lang() == ResolvedLang::EnUs;
        // Scale floating annotation inspector proportionally with paper zoom
        let s = self
            .tabs
            .get(self.active_tab)
            .map_or(1.0, |tb| tb.zoom)
            .clamp(0.55, 1.45);
        let dot_cell = 22.0 * s;
        let btn_cell = 24.0 * s;
        let ico_sz = 13.0 * s;
        let pad_x = (8.0 * s).round().clamp(4.0, 14.0) as i8;
        let pad_y = (5.0 * s).round().clamp(3.0, 9.0) as i8;
        let bar_rad = CornerRadius::same((20.0 * s).round().clamp(10.0, 26.0) as u8);

        let est_w = (if is_ft {
            288.0
        } else if is_sig {
            176.0
        } else {
            232.0
        }) * s;
        let content = ctx.content_rect();
        let top_min = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT + 8.0;
        let bar_pos = Pos2::new(
            (anchor.x - est_w * 0.5).clamp(10.0, (content.right() - est_w - 10.0).max(10.0)),
            (anchor.y - 44.0 * s).max(top_min),
        );
        let auto_save = self.settings.auto_save_annotations;
        let t = self.tr();
        let mut open_sig_studio = false;

        egui::Area::new(Id::new(("anno_inspector", anno_id)))
            .order(Order::Foreground)
            .fixed_pos(bar_pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(bar_rad)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(pad_x, pad_y))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0 * s;

                            if let AnnotationKind::Signature { ink_rgb, .. } = kind {
                                // Signature Inspector: Ink Black / Fountain Blue / Seal Red + Re-sign + Delete
                                for (rgb, zh, en) in signature::SIG_INK_SWATCHES {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(dot_cell), Sense::click());
                                    let resp = resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(if is_en { en } else { zh });
                                    let active = ink_rgb == rgb;
                                    let dot = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                    if active {
                                        let ring = if pal.dark {
                                            display_signature_ink(rgb, true)
                                        } else {
                                            dot
                                        };
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            8.5 * s,
                                            Stroke::new((1.4 * s).max(0.9), ring),
                                        );
                                    }
                                    ui.painter().circle_filled(rect.center(), 5.8 * s, dot);
                                    if pal.dark && rgb[0] < 40 && rgb[2] < 40 {
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            5.8 * s,
                                            Stroke::new(0.8, Color32::from_white_alpha(86)),
                                        );
                                    }
                                    if resp.clicked() {
                                        let tab = &mut self.tabs[self.active_tab];
                                        if tab.annotations.set_signature_ink(anno_id, rgb) {
                                            tab.auto_save(auto_save);
                                        }
                                    }
                                }
                                let _ = ui.allocate_exact_size(Vec2::new(8.0 * s, 14.0 * s), Sense::hover());
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Signature,
                                    Vec2::splat(btn_cell),
                                    ico_sz,
                                    false,
                                    true,
                                    if is_en { "Signature Studio" } else { "管理 / 重签" },
                                )
                                .clicked()
                                {
                                    open_sig_studio = true;
                                }
                            } else if let AnnotationKind::FreeText { font_size, .. } = kind {
                                // Single-click FreeText top bar: Colors + Font Size A- / pt / A+ (double-click edits directly inside blue box!)
                                for color in AnnoColor::ALL {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0 * s), Sense::click());
                                    if cur_color == color {
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            8.0 * s,
                                            Stroke::new((1.4 * s).max(0.9), color.stroke()),
                                        );
                                    }
                                    ui.painter().circle_filled(rect.center(), 5.2 * s, color.swatch());
                                    if resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(color.name_for(self.lang()))
                                        .clicked()
                                    {
                                        let tab = &mut self.tabs[self.active_tab];
                                        tab.annotations.set_color(anno_id, color);
                                        tab.auto_save(auto_save);
                                    }
                                }
                                let _ = ui.allocate_exact_size(Vec2::new(6.0 * s, 14.0 * s), Sense::hover());
                                for (delta, lbl) in [(-2.0f32, "A-"), (2.0f32, "A+")] {
                                    let (br, bresp) = ui.allocate_exact_size(
                                        Vec2::splat(dot_cell),
                                        Sense::click(),
                                    );
                                    let bresp = bresp.on_hover_cursor(CursorIcon::PointingHand);
                                    if bresp.hovered() {
                                        ui.painter().rect_filled(
                                            br,
                                            MICRO_RADIUS,
                                            pal.hover_gray,
                                        );
                                    }
                                    ui.painter().text(
                                        br.center(),
                                        Align2::CENTER_CENTER,
                                        lbl,
                                        FontId::proportional((12.0 * s).clamp(8.5, 16.0)),
                                        pal.ink_primary,
                                    );
                                    if bresp.clicked() {
                                        let tab = &mut self.tabs[self.active_tab];
                                        if tab.annotations.set_freetext_font_size(anno_id, delta) {
                                            tab.auto_save(auto_save);
                                        }
                                    }
                                }
                                ui.label(
                                    RichText::new(format!("{}", font_size.round() as i32))
                                        .font(crate::theme::tabular((12.0 * s).clamp(8.5, 16.0)))
                                        .color(pal.ink_muted),
                                );
                            } else {
                                // Standard markup inspector: 5 Colors + Add/Edit Comment + Delete
                                for color in AnnoColor::ALL {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(dot_cell), Sense::click());
                                    let hov = ui.ctx().animate_bool_with_time(
                                        Id::new(("insp_col", anno_id, color as u8)),
                                        resp.hovered(),
                                        0.10,
                                    );
                                    let r = (5.5 + hov * 1.2) * s;
                                    if cur_color == color {
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            8.5 * s,
                                            Stroke::new((1.5 * s).max(0.9), color.stroke()),
                                        );
                                    }
                                    ui.painter().circle_filled(rect.center(), r, color.swatch());
                                    if resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(color.name_for(self.lang()))
                                        .clicked()
                                    {
                                        let tab = &mut self.tabs[self.active_tab];
                                        tab.annotations.set_color(anno_id, color);
                                        tab.auto_save(auto_save);
                                    }
                                }
                                let _ = ui.allocate_exact_size(Vec2::new(8.0 * s, 14.0 * s), Sense::hover());
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    if comment_text.trim().is_empty() { Icon::NewComment } else { Icon::Comment },
                                    Vec2::splat(btn_cell),
                                    ico_sz,
                                    !comment_text.trim().is_empty(),
                                    true,
                                    if comment_text.trim().is_empty() { t.add_comment } else { t.edit_comment },
                                )
                                .clicked()
                                {
                                    let tab = &mut self.tabs[self.active_tab];
                                    tab.creating_comment_id = Some(anno_id);
                                    tab.expanded_margin_anno_id = None;
                                    tab.focus_comment_id = Some(anno_id);
                                }
                            }

                            let _ = ui.allocate_exact_size(Vec2::new(8.0 * s, 14.0 * s), Sense::hover());
                            if icon_button_sized(
                                ui,
                                pal,
                                Icon::Trash,
                                Vec2::splat(btn_cell),
                                ico_sz,
                                false,
                                true,
                                t.delete,
                            )
                            .clicked()
                            {
                                let tab = &mut self.tabs[self.active_tab];
                                tab.annotations.remove_by_id(anno_id);
                                tab.selected_anno_id = None;
                                tab.editing_freetext_id = None;
                                tab.creating_comment_id = None;
                                tab.expanded_margin_anno_id = None;
                                tab.auto_save(auto_save);
                            }
                        });
                    });
            });

        if open_sig_studio {
            self.open_signature_modal();
        }
    }

    pub(super) fn show_note_popup(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        note_id: u64,
        screen_pos: Pos2,
        note_color: AnnoColor,
        mut note_text: String,
    ) {
        let content = ctx.content_rect();
        let top_min = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT + 8.0;
        let win_pos = Pos2::new(
            (screen_pos.x + 16.0).clamp(10.0, (content.right() - 252.0).max(10.0)),
            (screen_pos.y - 14.0).clamp(top_min, (content.bottom() - 168.0).max(top_min)),
        );
        let auto_save = self.settings.auto_save_annotations;
        let mut close_note = false;
        let mut delete_note = false;

        egui::Area::new(Id::new(("note_popup", note_id)))
            .order(Order::Foreground)
            .fixed_pos(win_pos)
            .show(ctx, |ui| {
                let np = sticky_note_palette(note_color, pal.dark);
                Frame::NONE
                    .fill(np.paper_fill)
                    .corner_radius(CornerRadius::ZERO)
                    .stroke(Stroke::new(1.0, with_alpha_factor(np.accent_ink, 0.28)))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(224.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for color in AnnoColor::ALL {
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                                if color == note_color {
                                    ui.painter().circle_stroke(
                                        rect.center(),
                                        7.2,
                                        Stroke::new(1.4, color.note_ink_accent(pal.dark)),
                                    );
                                }
                                ui.painter()
                                    .circle_filled(rect.center(), 4.6, color.swatch());
                                if resp.clicked() {
                                    let tab = &mut self.tabs[self.active_tab];
                                    tab.annotations.set_color(note_id, color);
                                    tab.auto_save(auto_save);
                                }
                            }
                            let t = self.tr();
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(20.0),
                                    10.0,
                                    false,
                                    true,
                                    t.close,
                                )
                                .clicked()
                                {
                                    close_note = true;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Trash,
                                    Vec2::splat(20.0),
                                    10.0,
                                    false,
                                    true,
                                    t.delete_note,
                                )
                                .clicked()
                                {
                                    delete_note = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let resp = ui.add(
                            TextEdit::multiline(&mut note_text)
                                .desired_rows(4)
                                .desired_width(220.0)
                                .text_color(np.ink_primary)
                                .font(caption())
                                .frame(Frame::NONE)
                                .hint_text(self.tr().note_hint),
                        );
                        if resp.changed() {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.update_note_content(note_id, note_text);
                            tab.auto_save(auto_save);
                        }
                    });
            });

        if delete_note {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(note_id);
            tab.open_note_id = None;
            tab.auto_save(auto_save);
        } else if close_note {
            self.tabs[self.active_tab].open_note_id = None;
        }
    }

    pub(super) fn show_active_context_menu(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(kind) = self.context_menu.clone() else {
            self.context_submenu = None;
            return;
        };

        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let content = ctx.content_rect();
        let screen_pos = match &kind {
            ContextMenuKind::Page { screen_pos, .. }
            | ContextMenuKind::Canvas { screen_pos }
            | ContextMenuKind::Tab { screen_pos, .. } => *screen_pos,
        };
        let menu_w = if is_en { 248.0 } else { 216.0 };
        let menu_pos = Pos2::new(
            screen_pos.x.clamp(8.0, (content.right() - menu_w - 8.0).max(8.0)),
            screen_pos
                .y
                .clamp(TITLEBAR_HEIGHT + 4.0, (content.bottom() - 304.0).max(TITLEBAR_HEIGHT + 4.0)),
        );
        let auto_save = self.settings.auto_save_annotations;
        let mut close_menu = false;
        let active_sub = self.context_submenu;
        let mut next_sub: Option<ContextSubmenu> = active_sub;
        let mut sub_anchor: Option<(ContextSubmenu, f32)> = None;
        let mut sub_trigger_rect: Option<Rect> = None;

        // Concentric 20px outer / 8px padding / 12px row radius for refined visual alignment
        let resp = egui::Area::new(Id::new("tocoreader_context_menu"))
            .order(Order::Foreground)
            .fixed_pos(menu_pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 16.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                        match kind.clone() {
                            ContextMenuKind::Page {
                                page,
                                norm_pt,
                                link,
                                anno_id,
                                ..
                            } => {
                                let has_sel = self
                                    .current_tab()
                                    .is_some_and(|tb| tb.selection.as_ref().is_some_and(|s| !s.is_empty()));
                                let has_path = self
                                    .current_tab()
                                    .and_then(|tb| tb.meta.as_ref())
                                    .is_some_and(|m| m.path.is_some());

                                // 1) PDF Link context actions
                                if let Some(target) = link {
                                    match target {
                                        LinkTarget::Uri(url) => {
                                            if menu_row(ui, pal, Icon::Link, t.open_link, "") {
                                                if let Err(e) = open_external_url(&url) {
                                                    self.show_toast(ctx, e);
                                                }
                                                close_menu = true;
                                            }
                                            if menu_row(ui, pal, Icon::CopyLink, t.copy_link, "") {
                                                ctx.copy_text(url);
                                                self.show_toast(ctx, t.toast_copied_link);
                                                close_menu = true;
                                            }
                                        }
                                        LinkTarget::Page { page: target_pg, .. } => {
                                            let lbl = if is_en {
                                                format!("Jump to Page {}", target_pg + 1)
                                            } else {
                                                format!("跳转至第 {} 页", target_pg + 1)
                                            };
                                            if menu_row(ui, pal, Icon::JumpToPage, &lbl, "") {
                                                if let Some(tab) = self.current_tab_mut() {
                                                    tab.jump_to_page_with_history(target_pg);
                                                }
                                                close_menu = true;
                                            }
                                        }
                                    }
                                    hairline_h(ui, pal);
                                }

                                // 2) Existing Annotation context actions (color moved into sleek cascading submenu!)
                                if let Some(aid) = anno_id
                                    && let Some(anno_snap) = self.tabs[self.active_tab]
                                        .annotations
                                        .items
                                        .iter()
                                        .find(|a| a.id == aid)
                                        .cloned()
                                {
                                    let is_note = matches!(anno_snap.kind, AnnotationKind::Note { .. });
                                    let is_ft = matches!(anno_snap.kind, AnnotationKind::FreeText { .. });
                                    let is_sig = matches!(anno_snap.kind, AnnotationKind::Signature { .. });
                                    let has_cmt = anno_snap.has_margin_content();

                                    if is_sig {
                                        if menu_row(
                                            ui,
                                            pal,
                                            Icon::Signature,
                                            if is_en { "Signature Studio…" } else { "管理 / 重签…" },
                                            "",
                                        ) {
                                            self.open_signature_modal();
                                            close_menu = true;
                                        }
                                    } else {
                                        let color_lbl = if is_en { "Change Color" } else { "更改颜色" };
                                        let sub_kind = ContextSubmenu::AnnoColor(aid);
                                        let is_open = active_sub == Some(sub_kind);
                                        let cr = menu_row_color_submenu(
                                            ui,
                                            pal,
                                            anno_snap.color,
                                            color_lbl,
                                            is_open,
                                        );
                                        if cr.hovered() || cr.clicked() {
                                            next_sub = Some(sub_kind);
                                        }
                                        if is_open || cr.hovered() {
                                            sub_anchor = Some((sub_kind, cr.rect.top() - 8.0));
                                            sub_trigger_rect = Some(cr.rect);
                                        }

                                        if is_note {
                                            let lbl = if is_en { "Open Note" } else { "打开便签" };
                                            if menu_row(ui, pal, Icon::Note, lbl, "") {
                                                let tab = &mut self.tabs[self.active_tab];
                                                tab.open_note_id = Some(aid);
                                                tab.selected_anno_id = None;
                                                tab.creating_comment_id = None;
                                                tab.expanded_margin_anno_id = None;
                                                close_menu = true;
                                            }
                                        } else if is_ft {
                                            let lbl = if is_en { "Edit Text" } else { "编辑页面文字" };
                                            if menu_row(ui, pal, Icon::TypeText, lbl, "") {
                                                let tab = &mut self.tabs[self.active_tab];
                                                tab.selected_anno_id = Some(aid);
                                                tab.editing_freetext_id = Some(aid);
                                                tab.focus_freetext_id = Some(aid);
                                                close_menu = true;
                                            }
                                        } else {
                                            let cmt_lbl = if has_cmt { t.edit_comment } else { t.add_comment };
                                            if menu_row(ui, pal, if has_cmt { Icon::Comment } else { Icon::NewComment }, cmt_lbl, "") {
                                                let tab = &mut self.tabs[self.active_tab];
                                                tab.selected_anno_id = Some(aid);
                                                tab.selected_anno_click_norm = Some((page, norm_pt));
                                                if has_cmt {
                                                    tab.expanded_margin_anno_id = Some(aid);
                                                    tab.creating_comment_id = None;
                                                } else {
                                                    tab.creating_comment_id = Some(aid);
                                                    tab.expanded_margin_anno_id = None;
                                                }
                                                tab.focus_comment_id = Some(aid);
                                                close_menu = true;
                                            }
                                        }
                                    }

                                    let quoted_text = match &anno_snap.kind {
                                        AnnotationKind::Highlight { text, .. }
                                        | AnnotationKind::Underline { text, .. }
                                        | AnnotationKind::Strikeout { text, .. } => {
                                            (!text.trim().is_empty()).then(|| text.clone())
                                        }
                                        AnnotationKind::Note { content, .. }
                                        | AnnotationKind::FreeText { content, .. } => {
                                            (!content.trim().is_empty()).then(|| content.clone())
                                        }
                                        _ => None,
                                    };
                                    if let Some(qt) = quoted_text.clone() {
                                        let copy_lbl = if is_en {
                                            "Copy Marked Text"
                                        } else {
                                            "复制标注文本"
                                        };
                                        if menu_row(ui, pal, Icon::Copy, copy_lbl, "") {
                                            let out = if self.settings.smart_copy_text {
                                                smart_clean_copied_text(&qt)
                                            } else {
                                                qt
                                            };
                                            ctx.copy_text(out);
                                            self.show_toast(ctx, t.toast_copied);
                                            close_menu = true;
                                        }
                                    }
                                    // Shareable 2x Journal Excerpt Card export right from annotation context menu!
                                    let (card_quote, card_note) = match &anno_snap.kind {
                                        AnnotationKind::Note { content, .. } => {
                                            (String::new(), content.clone())
                                        }
                                        AnnotationKind::FreeText { content, .. } => {
                                            (content.clone(), anno_snap.comment.clone())
                                        }
                                        AnnotationKind::Highlight { text, .. }
                                        | AnnotationKind::Underline { text, .. }
                                        | AnnotationKind::Strikeout { text, .. } => {
                                            (text.clone(), anno_snap.comment.clone())
                                        }
                                        _ => (String::new(), anno_snap.comment.clone()),
                                    };
                                    if !card_quote.trim().is_empty() || !card_note.trim().is_empty() {
                                        let doc_title = self.tabs[self.active_tab]
                                            .display_name()
                                            .to_owned();
                                        if menu_row(ui, pal, Icon::SaveCard, t.save_excerpt_card, "") {
                                            let draft = card_studio::CardDraft::new(
                                                card_quote,
                                                card_note,
                                                anno_snap.tags.clone(),
                                                doc_title,
                                                anno_snap.page,
                                                lang,
                                            );
                                            self.open_card_studio(draft);
                                            close_menu = true;
                                        }
                                    }
                                    if menu_row_danger(ui, pal, Icon::Trash, t.delete_annotation) {
                                        let tab = &mut self.tabs[self.active_tab];
                                        tab.annotations.remove_by_id(aid);
                                        if tab.selected_anno_id == Some(aid) {
                                            tab.selected_anno_id = None;
                                        }
                                        if tab.creating_comment_id == Some(aid) {
                                            tab.creating_comment_id = None;
                                        }
                                        if tab.expanded_margin_anno_id == Some(aid) {
                                            tab.expanded_margin_anno_id = None;
                                        }
                                        if tab.open_note_id == Some(aid) {
                                            tab.open_note_id = None;
                                        }
                                        if tab.editing_freetext_id == Some(aid) {
                                            tab.editing_freetext_id = None;
                                        }
                                        tab.auto_save(auto_save);
                                        close_menu = true;
                                    }
                                    hairline_h(ui, pal);
                                }

                                // 3) Active text selection actions (cross-page supported)
                                if has_sel {
                                    if menu_row(ui, pal, Icon::Copy, t.copy_text, "Ctrl+C") {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.take() {
                                            let raw = sel.full_text();
                                            let out = if self.settings.smart_copy_text {
                                                smart_clean_copied_text(&raw)
                                            } else {
                                                raw
                                            };
                                            ui.ctx().copy_text(out);
                                        }
                                        close_menu = true;
                                    }
                                    let raw_copy_lbl = if is_en { "Copy Raw Text" } else { "复制原文（保留换行）" };
                                    if self.settings.smart_copy_text
                                        && menu_row(ui, pal, Icon::Copy, raw_copy_lbl, "")
                                    {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.take() {
                                            ui.ctx().copy_text(sel.full_text());
                                        }
                                        close_menu = true;
                                    }
                                    let mk_lbl = if is_en { "Add Markup" } else { "添加标注" };
                                    let sub_kind = ContextSubmenu::SelectionMarkup;
                                    let is_open = active_sub == Some(sub_kind);
                                    let mr = menu_row_submenu(ui, pal, Icon::Highlight, mk_lbl, is_open);
                                    if mr.hovered() || mr.clicked() {
                                        next_sub = Some(sub_kind);
                                    }
                                    if is_open || mr.hovered() {
                                        sub_anchor = Some((sub_kind, mr.rect.top() - 8.0));
                                        sub_trigger_rect = Some(mr.rect);
                                    }
                                    if menu_row(ui, pal, Icon::SaveCard, t.save_excerpt_card, "") {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.as_ref() {
                                            let raw = sel.full_text();
                                            let quote = if self.settings.smart_copy_text {
                                                smart_clean_copied_text(&raw)
                                            } else {
                                                raw
                                            };
                                            let draft = card_studio::CardDraft::new(
                                                quote,
                                                String::new(),
                                                Vec::new(),
                                                self.tabs[self.active_tab]
                                                    .display_name()
                                                    .to_owned(),
                                                sel.release_page,
                                                lang,
                                            );
                                            self.open_card_studio(draft);
                                        }
                                        close_menu = true;
                                    }
                                    hairline_h(ui, pal);
                                }

                                // 4) Restrained page actions (grouped cleanly with cascading "页面工具 ▸")
                                if anno_id.is_none() {
                                    if menu_row(ui, pal, Icon::NewNote, t.tool_note, "") {
                                        let now = ctx.input(|i| i.time);
                                        let c = self.anno_color;
                                        let tab = &mut self.tabs[self.active_tab];
                                        let id = tab.annotations.add(
                                            page,
                                            c,
                                            AnnotationKind::Note {
                                                pos: norm_pt,
                                                content: String::new(),
                                            },
                                        );
                                        tab.anno_created_times.insert(id, now);
                                        tab.open_note_id = Some(id);
                                        tab.auto_save(auto_save);
                                        close_menu = true;
                                    }
                                    let page_bookmarked = self.tabs[self.active_tab]
                                        .annotations
                                        .has_bookmark_on_page(page);
                                    if menu_row(
                                        ui,
                                        pal,
                                        Icon::bookmark_action(page_bookmarked),
                                        if page_bookmarked {
                                            t.remove_page_bookmark
                                        } else {
                                            t.add_page_bookmark
                                        },
                                        "Ctrl+D",
                                    ) {
                                        let tab = &mut self.tabs[self.active_tab];
                                        let default_lbl = if is_en {
                                            format!("Page {}", page + 1)
                                        } else {
                                            format!("第 {} 页", page + 1)
                                        };
                                        tab.annotations.toggle_page_bookmark(page, norm_pt[1], default_lbl);
                                        tab.save_bookmarks_silently();
                                        close_menu = true;
                                    }
                                }

                                let tools_lbl = if is_en { "Page Tools" } else { "页面工具" };
                                let pt_sub = ContextSubmenu::PageTools;
                                let pt_open = active_sub == Some(pt_sub);
                                let ptr = menu_row_submenu(ui, pal, Icon::PageTools, tools_lbl, pt_open);
                                if ptr.hovered() || ptr.clicked() {
                                    next_sub = Some(pt_sub);
                                }
                                if pt_open || ptr.hovered() {
                                    sub_anchor = Some((pt_sub, ptr.rect.top() - 8.0));
                                    sub_trigger_rect = Some(ptr.rect);
                                }

                                if has_path && anno_id.is_none() {
                                    hairline_h(ui, pal);
                                    if menu_row(ui, pal, Icon::Print, t.print, "Ctrl+P") {
                                        self.print_current_doc(ctx);
                                        close_menu = true;
                                    }
                                    if menu_row(ui, pal, Icon::FolderOpen, t.reveal_in_explorer, "") {
                                        self.reveal_tab_file(ctx, self.active_tab);
                                        close_menu = true;
                                    }
                                }

                                hairline_h(ui, pal);
                                if menu_row(ui, pal, Icon::Info, t.doc_properties, "Ctrl+I") {
                                    self.properties_open = true;
                                    close_menu = true;
                                }
                                if menu_row(ui, pal, Icon::Settings, t.settings, "Ctrl+,") {
                                    self.settings_open = true;
                                    close_menu = true;
                                }
                            }
                            ContextMenuKind::Canvas { .. } => {
                                // Outside-page canvas right-click menu: concise cascading Zoom & View submenus
                                let zoom_lbl = if is_en { "Zoom & Fit" } else { "缩放视图" };
                                let z_sub = ContextSubmenu::CanvasZoom;
                                let z_open = active_sub == Some(z_sub);
                                let zr = menu_row_submenu(ui, pal, Icon::Search, zoom_lbl, z_open);
                                if zr.hovered() || zr.clicked() {
                                    next_sub = Some(z_sub);
                                }
                                if z_open || zr.hovered() {
                                    sub_anchor = Some((z_sub, zr.rect.top() - 8.0));
                                    sub_trigger_rect = Some(zr.rect);
                                }

                                let view_lbl = if is_en { "Layout & Display" } else { "布局与显示" };
                                let v_sub = ContextSubmenu::ViewOptions;
                                let v_open = active_sub == Some(v_sub);
                                let vr = menu_row_submenu(ui, pal, Icon::TwoPage, view_lbl, v_open);
                                if vr.hovered() || vr.clicked() {
                                    next_sub = Some(v_sub);
                                }
                                if v_open || vr.hovered() {
                                    sub_anchor = Some((v_sub, vr.rect.top() - 8.0));
                                    sub_trigger_rect = Some(vr.rect);
                                }

                                let is_split = self.split_pane.is_some();
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::split_action(is_split),
                                    if is_split { t.close_split_view } else { t.split_view },
                                    "Ctrl+\\",
                                ) {
                                    self.toggle_split_view(ctx);
                                    close_menu = true;
                                }
                                let is_fs = self.is_immersive_fullscreen(ctx);
                                if menu_row(
                                    ui,
                                    pal,
                                    if is_fs { Icon::ExitFullscreen } else { Icon::Fullscreen },
                                    if is_fs { t.exit_fullscreen } else { t.fullscreen_reading },
                                    "F11",
                                ) {
                                    self.toggle_fullscreen(ctx);
                                    close_menu = true;
                                }
                                hairline_h(ui, pal);
                                if menu_row(ui, pal, Icon::Info, t.doc_properties, "Ctrl+I") {
                                    self.properties_open = true;
                                    close_menu = true;
                                }
                                if menu_row(ui, pal, Icon::Settings, t.settings, "Ctrl+,") {
                                    self.settings_open = true;
                                    close_menu = true;
                                }
                            }
                            ContextMenuKind::Tab { tab_index: tidx, .. } => {
                                let tab_path = self
                                    .tabs
                                    .get(tidx)
                                    .and_then(|t| t.meta.as_ref())
                                    .and_then(|m| m.path.clone());
                                if let Some(p) = tab_path {
                                    if menu_row(ui, pal, Icon::FolderOpen, t.reveal_in_explorer, "") {
                                        self.reveal_tab_file(ctx, tidx);
                                        close_menu = true;
                                    }
                                    if menu_row(ui, pal, Icon::Copy, t.copy_file_path, "") {
                                        ctx.copy_text(p.to_string_lossy().to_string());
                                        self.show_toast(ctx, t.toast_copied_path);
                                        close_menu = true;
                                    }
                                    hairline_h(ui, pal);
                                }
                                if self.tabs.get(tidx).is_some_and(|t| t.meta.is_some())
                                    && menu_row(ui, pal, Icon::SplitView, t.open_in_split, "")
                                {
                                    let pg = self.tabs[tidx].current_page;
                                    self.split_pane = Some(SplitPaneState::new(tidx, pg, Some(pg)));
                                    close_menu = true;
                                }
                                if menu_row(ui, pal, Icon::Info, t.doc_properties, "Ctrl+I") {
                                    if tidx < self.tabs.len() {
                                        self.active_tab = tidx;
                                    }
                                    self.properties_open = true;
                                    close_menu = true;
                                }
                                if menu_row(ui, pal, Icon::Settings, t.settings, "Ctrl+,") {
                                    self.settings_open = true;
                                    close_menu = true;
                                }
                                hairline_h(ui, pal);
                                if menu_row(ui, pal, Icon::Close, t.close_tab, "Ctrl+W") {
                                    self.request_close_tab(tidx);
                                    close_menu = true;
                                }
                                if self.tabs.len() > 1
                                    && menu_row(ui, pal, Icon::CloseOtherTabs, t.close_other_tabs, "")
                                {
                                    self.close_other_tabs(tidx);
                                    close_menu = true;
                                }
                            }
                        }
                    });
            });

        // Cascading secondary submenu panel (auto-places right of primary menu, or flips left near screen edge)
        let mut sub_rect: Option<Rect> = None;
        if !close_menu
            && let Some((sub_kind, anchor_y)) = sub_anchor
        {
            let main_rect = resp.response.rect;
            let sub_w = match sub_kind {
                ContextSubmenu::AnnoColor(_) => if is_en { 156.0 } else { 140.0 },
                ContextSubmenu::SelectionMarkup => if is_en { 188.0 } else { 164.0 },
                ContextSubmenu::PageTools => if is_en { 244.0 } else { 222.0 },
                ContextSubmenu::CanvasZoom => if is_en { 196.0 } else { 172.0 },
                ContextSubmenu::ViewOptions => if is_en { 224.0 } else { 196.0 },
            };
            let sub_x = if main_rect.right() + 6.0 + sub_w <= content.right() - 8.0 {
                main_rect.right() + 6.0
            } else {
                (main_rect.left() - 6.0 - sub_w).max(8.0)
            };
            let sub_y = anchor_y.clamp(
                TITLEBAR_HEIGHT + 4.0,
                (content.bottom() - 196.0).max(TITLEBAR_HEIGHT + 4.0),
            );
            let sresp = egui::Area::new(Id::new("tocoreader_context_submenu"))
                .order(Order::Tooltip)
                .fixed_pos(Pos2::new(sub_x, sub_y))
                .show(ctx, |ui| {
                    Frame::NONE
                        .fill(pal.bg_dropdown)
                        .corner_radius(POPOVER_RADIUS)
                        .stroke(Stroke::new(1.0, pal.dropdown_border))
                        .shadow(pal.popover_shadow)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(sub_w - 16.0);
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                            match sub_kind {
                                ContextSubmenu::AnnoColor(aid) => {
                                    let cur_col = self.tabs[self.active_tab]
                                        .annotations
                                        .items
                                        .iter()
                                        .find(|a| a.id == aid)
                                        .map(|a| a.color);
                                    for col in AnnoColor::ALL {
                                        if menu_row_color_option(
                                            ui,
                                            pal,
                                            col,
                                            col.name_for(lang),
                                            cur_col == Some(col),
                                        ) {
                                            let tab = &mut self.tabs[self.active_tab];
                                            tab.annotations.set_color(aid, col);
                                            tab.auto_save(auto_save);
                                            close_menu = true;
                                        }
                                    }
                                }
                                ContextSubmenu::SelectionMarkup => {
                                    if menu_row(ui, pal, Icon::Highlight, t.tool_highlight, "") {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.take() {
                                            let now = ctx.input(|i| i.time);
                                            let c = self.anno_color;
                                            let tab = &mut self.tabs[self.active_tab];
                                            for seg in sel.segments {
                                                if seg.rects.is_empty() {
                                                    continue;
                                                }
                                                let nid = tab.annotations.add(
                                                    seg.page,
                                                    c,
                                                    AnnotationKind::Highlight {
                                                        rects: seg.rects,
                                                        text: seg.text,
                                                    },
                                                );
                                                tab.anno_created_times.insert(nid, now);
                                            }
                                            tab.auto_save(auto_save);
                                        }
                                        close_menu = true;
                                    }
                                    if menu_row(ui, pal, Icon::Underline, t.tool_underline, "") {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.take() {
                                            let now = ctx.input(|i| i.time);
                                            let c = self.anno_color;
                                            let w = self.stroke_width;
                                            let tab = &mut self.tabs[self.active_tab];
                                            for seg in sel.segments {
                                                if seg.rects.is_empty() {
                                                    continue;
                                                }
                                                let nid = tab.annotations.add(
                                                    seg.page,
                                                    c,
                                                    AnnotationKind::Underline {
                                                        rects: seg.rects,
                                                        text: seg.text,
                                                        width: w,
                                                    },
                                                );
                                                tab.anno_created_times.insert(nid, now);
                                            }
                                            tab.auto_save(auto_save);
                                        }
                                        close_menu = true;
                                    }
                                    if menu_row(ui, pal, Icon::Strikeout, t.tool_strikeout, "") {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.take() {
                                            let now = ctx.input(|i| i.time);
                                            let c = self.anno_color;
                                            let w = self.stroke_width;
                                            let tab = &mut self.tabs[self.active_tab];
                                            for seg in sel.segments {
                                                if seg.rects.is_empty() {
                                                    continue;
                                                }
                                                let nid = tab.annotations.add(
                                                    seg.page,
                                                    c,
                                                    AnnotationKind::Strikeout {
                                                        rects: seg.rects,
                                                        text: seg.text,
                                                        width: w,
                                                    },
                                                );
                                                tab.anno_created_times.insert(nid, now);
                                            }
                                            tab.auto_save(auto_save);
                                        }
                                        close_menu = true;
                                    }
                                    hairline_h(ui, pal);
                                    if menu_row(ui, pal, Icon::NewComment, t.add_comment, "") {
                                        if let Some(sel) = self.tabs[self.active_tab].selection.take() {
                                            let now = ctx.input(|i| i.time);
                                            let c = self.anno_color;
                                            let tab = &mut self.tabs[self.active_tab];
                                            let mut primary = None;
                                            for seg in sel.segments {
                                                if seg.rects.is_empty() {
                                                    continue;
                                                }
                                                let nid = tab.annotations.add(
                                                    seg.page,
                                                    c,
                                                    AnnotationKind::Highlight {
                                                        rects: seg.rects,
                                                        text: seg.text,
                                                    },
                                                );
                                                tab.anno_created_times.insert(nid, now);
                                                if primary.is_none() {
                                                    primary = Some(nid);
                                                }
                                            }
                                            if let Some(nid) = primary {
                                                tab.selected_anno_id = Some(nid);
                                                tab.creating_comment_id = Some(nid);
                                                tab.expanded_margin_anno_id = None;
                                                tab.focus_comment_id = Some(nid);
                                            }
                                            tab.auto_save(auto_save);
                                        }
                                        close_menu = true;
                                    }
                                }
                                ContextSubmenu::PageTools => {
                                    let vp = self.last_viewport_size;
                                    if menu_row(ui, pal, Icon::Signature, t.tool_signature, "") {
                                        self.open_signature_modal();
                                        close_menu = true;
                                    }
                                    let is_snap = self.tool == ToolMode::Snapshot;
                                    if menu_row(
                                        ui,
                                        pal,
                                        Icon::snapshot_action(is_snap),
                                        if is_snap { t.exit_snapshot } else { t.hd_snapshot },
                                        "Ctrl+Shift+S",
                                    ) {
                                        self.tool = if is_snap {
                                            ToolMode::Select
                                        } else {
                                            self.show_toast(ctx, t.toast_snapshot_prompt);
                                            ToolMode::Snapshot
                                        };
                                        close_menu = true;
                                    }
                                    let is_crop = self.tabs[self.active_tab].crop_margins;
                                    if menu_row(
                                        ui,
                                        pal,
                                        Icon::crop_action(is_crop),
                                        if is_crop {
                                            t.restore_margins
                                        } else {
                                            t.auto_crop_margins
                                        },
                                        "Ctrl+M",
                                    ) {
                                        let tab = &mut self.tabs[self.active_tab];
                                        tab.crop_margins = !tab.crop_margins;
                                        tab.recompute_fit_zoom(vp);
                                        close_menu = true;
                                    }
                                    hairline_h(ui, pal);
                                    if menu_row(ui, pal, Icon::RotateCw, t.rotate_cw, "") {
                                        let tab = &mut self.tabs[self.active_tab];
                                        tab.rotation_quarters = (tab.rotation_quarters + 1) % 4;
                                        tab.recompute_fit_zoom(vp);
                                        close_menu = true;
                                    }
                                    if menu_row(ui, pal, Icon::RotateCcw, t.rotate_ccw, "") {
                                        let tab = &mut self.tabs[self.active_tab];
                                        tab.rotation_quarters = (tab.rotation_quarters + 3) % 4;
                                        tab.recompute_fit_zoom(vp);
                                        close_menu = true;
                                    }
                                }
                                ContextSubmenu::CanvasZoom => {
                                    let vp = self.last_viewport_size;
                                    let cur_fit = self.current_tab().map(|tb| tb.fit_mode);
                                    if menu_row_option(ui, pal, Some(Icon::FitWidth), t.fit_width, cur_fit == Some(FitMode::FitWidth)) {
                                        if let Some(tab) = self.current_tab_mut() {
                                            tab.fit_mode = FitMode::FitWidth;
                                            tab.recompute_fit_zoom(vp);
                                        }
                                        close_menu = true;
                                    }
                                    if menu_row_option(ui, pal, Some(Icon::FitPage), t.fit_page, cur_fit == Some(FitMode::FitPage)) {
                                        if let Some(tab) = self.current_tab_mut() {
                                            tab.fit_mode = FitMode::FitPage;
                                            tab.recompute_fit_zoom(vp);
                                        }
                                        close_menu = true;
                                    }
                                    if menu_row_option(
                                        ui,
                                        pal,
                                        Some(Icon::ActualSize),
                                        t.fit_actual_full,
                                        self.current_tab().is_some_and(|tb| (tb.zoom - 1.0).abs() < 0.02),
                                    ) {
                                        if let Some(tab) = self.current_tab_mut() {
                                            tab.zoom_around_point(1.0, None);
                                        }
                                        close_menu = true;
                                    }
                                }
                                ContextSubmenu::ViewOptions => {
                                    let vp = self.last_viewport_size;
                                    let is_two_page = self.current_tab().is_some_and(|tb| {
                                        tb.layout_mode == PageLayoutMode::TwoPageSpread
                                    });
                                    if menu_row_option(ui, pal, Some(Icon::SinglePage), t.single_continuous, !is_two_page) {
                                        if let Some(tab) = self.current_tab_mut() {
                                            tab.layout_mode = PageLayoutMode::SingleContinuous;
                                            tab.recompute_fit_zoom(vp);
                                        }
                                        close_menu = true;
                                    }
                                    if menu_row_option(ui, pal, Some(Icon::TwoPage), t.two_page_spread, is_two_page) {
                                        if let Some(tab) = self.current_tab_mut() {
                                            tab.layout_mode = PageLayoutMode::TwoPageSpread;
                                            tab.recompute_fit_zoom(vp);
                                        }
                                        close_menu = true;
                                    }
                                    hairline_h(ui, pal);
                                    let is_crop = self.current_tab().is_some_and(|tb| tb.crop_margins);
                                    if menu_row(
                                        ui,
                                        pal,
                                        Icon::crop_action(is_crop),
                                        if is_crop { t.restore_margins } else { t.auto_crop_margins },
                                        "Ctrl+M",
                                    ) {
                                        if let Some(tab) = self.current_tab_mut() {
                                            tab.crop_margins = !tab.crop_margins;
                                            tab.recompute_fit_zoom(vp);
                                        }
                                        close_menu = true;
                                    }
                                }
                            }
                        });
                });
            sub_rect = Some(sresp.response.rect);
        }

        if close_menu {
            self.context_menu = None;
            self.context_submenu = None;
        } else {
            // Native cascading hover behavior: hovering a non-submenu row in the primary menu
            // smoothly closes the secondary submenu instead of leaving it stuck open.
            if let Some(hp) = ctx.input(|i| i.pointer.hover_pos()) {
                let in_main = resp.response.rect.contains(hp);
                let in_sub = sub_rect.is_some_and(|r| r.expand(10.0).contains(hp));
                let on_trigger = sub_trigger_rect.is_some_and(|r| r.expand(4.0).contains(hp));
                if in_main && !on_trigger && !in_sub && next_sub == active_sub {
                    next_sub = None;
                }
            }
            self.context_submenu = next_sub;
            if ctx.input(|i| i.pointer.any_pressed()) {
                let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                let in_main = resp.response.rect.contains(ptr);
                let in_sub = sub_rect.is_some_and(|r| r.contains(ptr));
                if !in_main && !in_sub {
                    self.context_menu = None;
                    self.context_submenu = None;
                }
            }
        }
    }

}
