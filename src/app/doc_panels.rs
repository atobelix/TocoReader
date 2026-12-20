//! Document inspector panels: page thumbnails, outline tree, bookmarks, and annotations list.
use super::*;

impl TocoReaderApp {

    /// Clean single-column page thumbnail strip with multi-select & lossless page organization
    /// (reorder, delete, extract, merge PDF — zero top-toolbar bloat!).
    pub(super) fn show_pages_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let Some((doc_id, is_flow_native, has_local_pdf, page_sizes)) =
            self.current_tab().and_then(|t| {
                t.meta.as_ref().map(|m| {
                    (
                        t.doc_id,
                        m.kind.is_flow_native(),
                        m.path.is_some() && m.kind.supports_pdf_ops(),
                        m.page_sizes.clone(),
                    )
                })
            })
        else {
            return;
        };
        let is_en = self.lang() == ResolvedLang::EnUs;
        let page_count = page_sizes.len();

        // For natively reflowable books/docs (EPUB, Markdown, TXT), show clean section cards
        // instead of empty PDF thumbnail slots.
        if is_flow_native {
            let cur_pg = self.tabs[self.active_tab].current_page;
            let section_titles: Vec<String> = (0..page_count)
                .map(|pg| {
                    self.tabs[self.active_tab]
                        .flow_doc
                        .as_ref()
                        .and_then(|fd| {
                            fd.blocks
                                .iter()
                                .find(|b| b.anchor().page == pg && !b.plain_text().trim().is_empty())
                                .map(|b| b.plain_text().trim().lines().next().unwrap_or("").to_owned())
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            if is_en {
                                format!("Section {}", pg + 1)
                            } else {
                                format!("第 {} 节", pg + 1)
                            }
                        })
                })
                .collect();
            let mut jump_pg = None;
            ScrollArea::vertical()
                .id_salt(("sidebar_sections_scroll", doc_id))
                .animated(false)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let avail_w = ui.available_width();
                    for (pg, title) in section_titles.iter().enumerate() {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(avail_w, 42.0), Sense::click());
                        let active = pg == cur_pg;
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new(("sec_row_hov", doc_id, pg)),
                            resp.hovered() && !active,
                            0.10,
                        );
                        if active {
                            ui.painter().rect_filled(r, CONTROL_RADIUS, pal.active_gray);
                        } else if hov > 0.01 {
                            ui.painter().rect_filled(
                                r,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, hov),
                            );
                        }
                        let num_txt = format!("{:02}", pg + 1);
                        ui.painter().text(
                            Pos2::new(r.left() + 10.0, r.center().y),
                            Align2::LEFT_CENTER,
                            num_txt,
                            tabular_caption(),
                            if active { pal.accent_ink } else { pal.ink_muted },
                        );
                        let clipped = truncate_to_width(
                            ui.painter(),
                            title,
                            &caption(),
                            (avail_w - 44.0).max(40.0),
                        );
                        ui.painter().text(
                            Pos2::new(r.left() + 34.0, r.center().y),
                            Align2::LEFT_CENTER,
                            clipped,
                            caption(),
                            if active { pal.ink_primary } else { pal.ink_secondary },
                        );
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            jump_pg = Some(pg);
                        }
                    }
                });
            if let Some(pg) = jump_pg {
                let now_t = ui.ctx().input(|i| i.time);
                if let Some(tab) = self.current_tab_mut() {
                    if pg != tab.current_page {
                        tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, pg, now_t, is_en);
                    }
                    tab.jump_to_page_with_history(pg);
                }
            }
            return;
        }

        // Compact quiet organizer action bar (only shown for local PDFs)
        let mut req_move: Option<(usize, isize)> = None;
        let mut req_merge_after: Option<usize> = None;
        let mut req_extract: Option<Vec<usize>> = None;
        let mut req_delete: Option<Vec<usize>> = None;

        if has_local_pdf && page_count > 0 {
            let tab = &self.tabs[self.active_tab];
            let selected_list: Vec<usize> = if tab.selected_pages.is_empty() {
                vec![tab.current_page.min(page_count.saturating_sub(1))]
            } else {
                let mut v: Vec<usize> = tab
                    .selected_pages
                    .iter()
                    .copied()
                    .filter(|&p| p < page_count)
                    .collect();
                v.sort_unstable();
                v
            };
            let single_sel = (selected_list.len() == 1).then(|| selected_list[0]);
            let can_del = selected_list.len() < page_count;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if let Some(sp) = single_sel {
                    if icon_button_sized(
                        ui,
                        pal,
                        Icon::MoveUp,
                        Vec2::splat(24.0),
                        15.5,
                        false,
                        sp > 0,
                        if is_en { "Move page up" } else { "上移此页" },
                    )
                    .clicked()
                    {
                        req_move = Some((sp, -1));
                    }
                    if icon_button_sized(
                        ui,
                        pal,
                        Icon::MoveDown,
                        Vec2::splat(24.0),
                        15.5,
                        false,
                        sp + 1 < page_count,
                        if is_en { "Move page down" } else { "下移此页" },
                    )
                    .clicked()
                    {
                        req_move = Some((sp, 1));
                    }
                }
                if icon_button_sized(
                    ui,
                    pal,
                    Icon::InsertPages,
                    Vec2::splat(24.0),
                    15.5,
                    false,
                    true,
                    if is_en {
                        "Insert / Merge PDF after selected page"
                    } else {
                        "在此页后插入 / 合并其他 PDF"
                    },
                )
                .clicked()
                {
                    let anchor = *selected_list.last().unwrap_or(&0);
                    req_merge_after = Some(anchor);
                }
                if icon_button_sized(
                    ui,
                    pal,
                    Icon::ExtractPages,
                    Vec2::splat(24.0),
                    15.5,
                    false,
                    true,
                    if is_en {
                        "Extract selected page(s) to new PDF"
                    } else {
                        "提取所选页为新 PDF"
                    },
                )
                .clicked()
                {
                    req_extract = Some(selected_list.clone());
                }
                if icon_button_sized(
                    ui,
                    pal,
                    Icon::Trash,
                    Vec2::splat(24.0),
                    15.5,
                    false,
                    can_del,
                    if is_en {
                        "Delete selected page(s)"
                    } else {
                        "删除所选页"
                    },
                )
                .clicked()
                {
                    req_delete = Some(selected_list.clone());
                }
                if selected_list.len() > 1 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(if is_en {
                                format!("{} sel", selected_list.len())
                            } else {
                                format!("已选 {} 页", selected_list.len())
                            })
                            .font(tabular_caption())
                            .color(pal.accent_ink),
                        );
                    });
                }
            });
            ui.add_space(4.0);
            let (dr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            let y = dr.center().y.round() + 0.5;
            ui.painter().line_segment(
                [Pos2::new(dr.left(), y), Pos2::new(dr.right(), y)],
                Stroke::new(0.75, pal.line_hair),
            );
            ui.add_space(4.0);
        }

        let mut click_action: Option<(usize, bool, bool)> = None;
        let mut rclick_menu: Option<(usize, Pos2)> = None;
        let mut to_render: Vec<usize> = Vec::new();
        let (ctrl_down, shift_down) = ui.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));

        ScrollArea::vertical()
            .id_salt(("sidebar_pages_scroll", doc_id))
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let thumb_w = (avail_w - 36.0).clamp(112.0, 178.0);
                for (page_idx, &[pw, ph]) in page_sizes.iter().enumerate() {
                    let aspect = (ph / pw.max(1.0)).clamp(0.42, 2.2);
                    let thumb_h = (thumb_w * aspect).clamp(76.0, 248.0);

                    let (row_rect, resp) = ui.allocate_exact_size(
                        Vec2::new(avail_w, thumb_h + 28.0),
                        Sense::click(),
                    );
                    if ui.is_rect_visible(row_rect) {
                        let tab = &mut self.tabs[self.active_tab];
                        if !tab.thumb_textures.contains_key(&page_idx)
                            && tab.requested_thumbs.insert(page_idx)
                        {
                            to_render.push(page_idx);
                        }

                        let img_left = (row_rect.left() + (avail_w - thumb_w) * 0.5).round();
                        let img_rect = Rect::from_min_size(
                            Pos2::new(img_left, row_rect.top() + 4.0),
                            Vec2::new(thumb_w.round(), thumb_h.round()),
                        );
                        let is_current = tab.current_page == page_idx;
                        let is_multi_sel = tab.selected_pages.contains(&page_idx);
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new(("thumb_hov", doc_id, page_idx)),
                            resp.hovered(),
                            0.11,
                        );
                        let p = ui.painter();

                        if is_multi_sel {
                            p.rect_filled(
                                img_rect.expand(4.0),
                                CONTROL_RADIUS,
                                pal.brand_accent_soft,
                            );
                        } else if is_current {
                            p.rect_filled(
                                img_rect.expand(4.0),
                                CONTROL_RADIUS,
                                pal.active_gray,
                            );
                        } else if hov > 0.01 {
                            p.rect_filled(
                                img_rect.expand(4.0),
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, hov),
                            );
                        }

                        p.rect_filled(img_rect, MICRO_RADIUS, Color32::WHITE);
                        if let Some((tex, last_used)) = tab.thumb_textures.get_mut(&page_idx) {
                            *last_used = self.frame_counter;
                            p.image(
                                tex.id(),
                                img_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            p.rect_filled(img_rect, MICRO_RADIUS, pal.bg_subtle);
                        }

                        p.rect_stroke(
                            img_rect,
                            MICRO_RADIUS,
                            if is_multi_sel {
                                Stroke::new(1.35, pal.brand_accent)
                            } else if is_current {
                                Stroke::new(1.25, pal.line_strong)
                            } else {
                                Stroke::new(0.75, pal.line_hair)
                            },
                            StrokeKind::Outside,
                        );

                        if tab.annotations.has_bookmark_on_page(page_idx) {
                            let bm_r = Rect::from_center_size(
                                Pos2::new(img_rect.right() - 10.0, img_rect.top() + 10.0),
                                Vec2::splat(13.0),
                            );
                            p.circle_filled(bm_r.center(), 7.5, pal.bg_surface);
                            paint_icon_solid(p, bm_r, Icon::Bookmark, pal.accent_ink);
                        }

                        p.text(
                            Pos2::new(img_rect.center().x, img_rect.bottom() + 14.0),
                            Align2::CENTER_CENTER,
                            format!("{}", page_idx + 1),
                            tabular_caption(),
                            if is_multi_sel {
                                pal.accent_ink
                            } else if is_current {
                                pal.ink_primary
                            } else {
                                lerp_color(pal.ink_muted, pal.ink_primary, hov)
                            },
                        );
                    }
                    if resp.secondary_clicked()
                        && let Some(pos) = resp.interact_pointer_pos()
                    {
                        rclick_menu = Some((page_idx, pos));
                    } else if resp.clicked() {
                        click_action = Some((page_idx, ctrl_down, shift_down));
                    }
                    ui.add_space(4.0);
                }
            });

        for page in to_render {
            self.engine.send(EngineCommand::RenderPage {
                doc_id,
                page,
                kind: RenderKind::Thumb,
                paper_tone: PaperTone::PureWhite,
                keep_raw_preview: false,
            });
        }
        if let Some((p, ctrl, shift)) = click_action
            && let Some(tab) = self.current_tab_mut()
        {
            if shift && let Some(anchor) = tab.last_selected_page {
                let lo = anchor.min(p);
                let hi = anchor.max(p);
                for idx in lo..=hi {
                    tab.selected_pages.insert(idx);
                }
            } else if ctrl {
                if !tab.selected_pages.remove(&p) {
                    tab.selected_pages.insert(p);
                }
                tab.last_selected_page = Some(p);
            } else {
                let now_t = ui.ctx().input(|i| i.time);
                let is_en_p = self.lang() == ResolvedLang::EnUs;
                let tab = &mut self.tabs[self.active_tab];
                tab.selected_pages.clear();
                tab.last_selected_page = Some(p);
                if p != tab.current_page {
                    tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, p, now_t, is_en_p);
                }
                tab.jump_to_page_with_history(p);
            }
        }
        if let Some((pg, pos)) = rclick_menu {
            if let Some(tab) = self.current_tab_mut()
                && !tab.selected_pages.contains(&pg)
            {
                tab.selected_pages.clear();
                tab.selected_pages.insert(pg);
                tab.last_selected_page = Some(pg);
            }
            if has_local_pdf {
                self.page_thumb_menu = Some((pg, pos));
            }
        }
        let ctx = ui.ctx().clone();
        if let Some((pg, delta)) = req_move {
            self.organize_move_page(&ctx, pg, delta);
        } else if let Some(anchor) = req_merge_after {
            self.organize_insert_pdf_after(&ctx, anchor);
        } else if let Some(pages) = req_extract {
            self.organize_extract_pages(&ctx, &pages);
        } else if let Some(pages) = req_delete {
            self.request_delete_pages(&ctx, &pages);
        }
    }

    pub(super) fn show_page_thumb_context_menu(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some((page_idx, pos)) = self.page_thumb_menu else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.page_thumb_menu = None;
            return;
        }
        let Some(total) = self.current_tab().map(|t| t.page_count()) else {
            self.page_thumb_menu = None;
            return;
        };
        let is_en = self.lang() == ResolvedLang::EnUs;
        let selected_pages: Vec<usize> = {
            let tab = &self.tabs[self.active_tab];
            if tab.selected_pages.is_empty() {
                vec![page_idx]
            } else {
                let mut v: Vec<usize> = tab.selected_pages.iter().copied().collect();
                v.sort_unstable();
                v
            }
        };
        let screen = ctx.content_rect();
        let menu_w = if is_en { 226.0 } else { 206.0 };
        let menu_pos = Pos2::new(
            pos.x.clamp(8.0, (screen.right() - menu_w - 8.0).max(8.0)),
            pos.y.clamp(TITLEBAR_HEIGHT + 4.0, (screen.bottom() - 220.0).max(40.0)),
        );
        let mut close = false;
        let mut act_move: Option<isize> = None;
        let mut act_merge = false;
        let mut act_extract = false;
        let mut act_delete = false;

        let resp = egui::Area::new(Id::new("page_thumb_ctx_menu"))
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
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if selected_pages.len() == 1 {
                            if page_idx > 0
                                && menu_row(
                                    ui,
                                    pal,
                                    Icon::MoveUp,
                                    if is_en { "Move Page Up" } else { "上移此页" },
                                    "",
                                )
                            {
                                act_move = Some(-1);
                                close = true;
                            }
                            if page_idx + 1 < total
                                && menu_row(
                                    ui,
                                    pal,
                                    Icon::MoveDown,
                                    if is_en { "Move Page Down" } else { "下移此页" },
                                    "",
                                )
                            {
                                act_move = Some(1);
                                close = true;
                            }
                            hairline_h(ui, pal);
                        }
                        if menu_row(
                            ui,
                            pal,
                            Icon::InsertPages,
                            if is_en {
                                "Insert / Merge PDF Here…"
                            } else {
                                "在此后插入 / 合并 PDF…"
                            },
                            "",
                        ) {
                            act_merge = true;
                            close = true;
                        }
                        if menu_row(
                            ui,
                            pal,
                            Icon::ExtractPages,
                            if is_en {
                                "Extract Selected Pages…"
                            } else {
                                "提取所选页为新 PDF…"
                            },
                            "",
                        ) {
                            act_extract = true;
                            close = true;
                        }
                        if selected_pages.len() < total {
                            hairline_h(ui, pal);
                            if menu_row_danger(
                                ui,
                                pal,
                                Icon::Trash,
                                if is_en {
                                    "Delete Selected Pages"
                                } else {
                                    "删除所选页"
                                },
                            ) {
                                act_delete = true;
                                close = true;
                            }
                        }
                    });
            });

        if close {
            self.page_thumb_menu = None;
        } else if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) {
                self.page_thumb_menu = None;
            }
        }
        if let Some(d) = act_move {
            self.organize_move_page(ctx, page_idx, d);
        } else if act_merge {
            self.organize_insert_pdf_after(ctx, *selected_pages.last().unwrap_or(&page_idx));
        } else if act_extract {
            self.organize_extract_pages(ctx, &selected_pages);
        } else if act_delete {
            self.request_delete_pages(ctx, &selected_pages);
        }
    }

    /// Clean hierarchical Table of Contents (zero colored vertical bars).
    pub(super) fn show_outline_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let Some((doc_id, outlines)) = self
            .current_tab()
            .and_then(|t| t.meta.as_ref().map(|m| (t.doc_id, m.outlines.clone())))
        else {
            return;
        };

        let t = self.tr();
        if outlines.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 90.0) * 0.36).max(32.0));
            ui.vertical_centered(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                paint_icon(ui.painter(), ir, Icon::Outline, pal.ink_muted);
                ui.add_space(10.0);
                ui.label(RichText::new(t.no_outline_title).font(body()).color(pal.ink_secondary));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.no_outline_hint)
                        .font(caption())
                        .color(pal.ink_muted),
                );
            });
            return;
        }
        let (cur_page, cur_y) = self
            .current_tab()
            .map(|tb| {
                let y = if tb.reading_mode {
                    tb.current_locator
                        .as_ref()
                        .map_or(tb.last_flow_anchor.1, |l| l.y_norm)
                } else {
                    tb.current_view_top_y_norm()
                };
                (tb.current_page, y)
            })
            .unwrap_or((0, 0.0));
        let active_key = compute_active_outline_key(&outlines, cur_page, cur_y);
        let mut jump_target: Option<(usize, Option<f32>)> = None;
        ScrollArea::vertical()
            .id_salt(("sidebar_outline_scroll", doc_id))
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, item) in outlines.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(2.0);
                    }
                    self.render_outline_item(
                        ui,
                        pal,
                        item,
                        &format!("{i}"),
                        0,
                        active_key.as_deref(),
                        &mut jump_target,
                    );
                }
            });
        if let Some((p, y_opt)) = jump_target {
            let now_t = ui.ctx().input(|i| i.time);
            let is_en_o = self.lang() == ResolvedLang::EnUs;
            if let Some(tab) = self.current_tab_mut() {
                if p != tab.current_page {
                    tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, p, now_t, is_en_o);
                }
                if let Some(y) = y_opt {
                    tab.jump_to_target_with_history(p, y);
                } else {
                    tab.jump_to_page_with_history(p);
                }
            }
        }
    }

    /// Clean Bookmarks list with miniature page previews.
    pub(super) fn show_bookmarks_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let doc_id = self.tabs[self.active_tab].doc_id;
        let cur_page = self.tabs[self.active_tab].current_page;

        let bookmarks = self.tabs[self.active_tab].annotations.bookmarks.clone();
        if bookmarks.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 110.0) * 0.36).max(36.0));
            ui.vertical_centered(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                paint_icon(ui.painter(), ir, Icon::Bookmark, pal.ink_muted);
                ui.add_space(10.0);
                ui.label(RichText::new(t.no_bookmarks_title).font(body()).color(pal.ink_secondary));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.no_bookmarks_hint)
                        .font(caption())
                        .color(pal.ink_muted),
                );
            });
            return;
        }

        let mut jump_to: Option<ContentLocator> = None;
        let mut delete_id: Option<u64> = None;
        let mut rename_to: Option<(u64, String)> = None;
        let mut stop_edit = false;
        let mut start_edit: Option<u64> = None;
        let mut to_render_thumbs: Vec<usize> = Vec::new();
        let editing_id = self.tabs[self.active_tab].editing_bookmark_id;

        ScrollArea::vertical()
            .id_salt(("sidebar_bm_scroll", doc_id))
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let font = body();
                for bm in &bookmarks {
                    let avail_w = ui.available_width();
                    let row_h = 56.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::click());
                    let del_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 16.0, rect.center().y),
                        Vec2::splat(22.0),
                    );
                    let del_resp = ui
                        .interact(del_rect, Id::new(("bm_del", doc_id, bm.id)), Sense::click())
                        .on_hover_text(t.delete_bookmark_tip);

                    if ui.is_rect_visible(rect) {
                        let tab = &mut self.tabs[self.active_tab];
                        if !tab.thumb_textures.contains_key(&bm.page)
                            && tab.requested_thumbs.insert(bm.page)
                        {
                            to_render_thumbs.push(bm.page);
                        }

                        let is_cur = bm.page == cur_page;
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new(("bm_hov", doc_id, bm.id)),
                            resp.hovered() || del_resp.hovered(),
                            0.10,
                        );
                        let p = ui.painter();
                        let r = CONTROL_RADIUS;
                        if is_cur {
                            p.rect_filled(rect, r, pal.active_gray);
                        } else if hov > 0.01 {
                            p.rect_filled(rect, r, with_alpha_factor(pal.hover_gray, hov));
                        }

                        // Miniature PDF page preview card on the left (30×42)
                        let mini_r = Rect::from_min_size(
                            Pos2::new(rect.left() + 8.0, rect.top() + 7.0),
                            Vec2::new(30.0, 42.0),
                        );
                        p.rect_filled(mini_r, MICRO_RADIUS, Color32::WHITE);
                        if let Some((tex, last_used)) = tab.thumb_textures.get_mut(&bm.page) {
                            *last_used = self.frame_counter;
                            p.image(
                                tex.id(),
                                mini_r,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            p.rect_filled(mini_r, MICRO_RADIUS, pal.bg_subtle);
                        }
                        p.rect_stroke(
                            mini_r,
                            MICRO_RADIUS,
                            Stroke::new(
                                1.0,
                                if is_cur {
                                    pal.line_strong
                                } else {
                                    pal.line_hair
                                },
                            ),
                            StrokeKind::Outside,
                        );

                        let text_x = mini_r.right() + 12.0;
                        if editing_id == Some(bm.id) {
                            let mut buf = bm.label.clone();
                            let edit_rect = Rect::from_min_max(
                                Pos2::new(text_x, rect.top() + 8.0),
                                Pos2::new(rect.right() - 32.0, rect.top() + 30.0),
                            );
                            let er = ui
                                .scope_builder(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
                                    centered_singleline_input(
                                        ui,
                                        pal,
                                        &mut buf,
                                        edit_rect.size(),
                                        false,
                                        if is_en { "Bookmark title…" } else { "输入书签名称…" },
                                        Id::new(("bm_edit", doc_id, bm.id)),
                                    )
                                })
                                .inner;
                            if er.changed() {
                                rename_to = Some((bm.id, buf));
                            }
                            if er.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                stop_edit = true;
                            }
                        } else {
                            let max_w = (rect.right() - text_x - 32.0).max(30.0);
                            let title = truncate_to_width(p, &bm.label, &font, max_w);
                            p.text(
                                Pos2::new(text_x, rect.top() + 20.0),
                                Align2::LEFT_CENTER,
                                title,
                                font.clone(),
                                pal.ink_primary,
                            );
                            let pg_lbl = if is_en {
                                format!("Page {}", bm.page + 1)
                            } else {
                                format!("第 {} 页", bm.page + 1)
                            };
                            p.text(
                                Pos2::new(text_x, rect.top() + 38.0),
                                Align2::LEFT_CENTER,
                                pg_lbl,
                                tabular_caption(),
                                pal.ink_muted,
                            );
                        }

                        if resp.hovered() || del_resp.hovered() {
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(del_rect.center(), Vec2::splat(12.0)),
                                Icon::Trash,
                                if del_resp.hovered() {
                                    Color32::from_rgb(218, 66, 72)
                                } else {
                                    pal.ink_muted
                                },
                            );
                        }
                    }

                    if del_resp.clicked() {
                        delete_id = Some(bm.id);
                    } else if resp.double_clicked() {
                        start_edit = Some(bm.id);
                    } else if resp.clicked() {
                        jump_to = Some(
                            bm.locator
                                .clone()
                                .unwrap_or_else(|| ContentLocator::from_page_y(bm.page, bm.y_norm)),
                        );
                        if editing_id.is_some() && editing_id != Some(bm.id) {
                            stop_edit = true;
                        }
                    }
                }
            });

        for page in to_render_thumbs {
            self.engine.send(EngineCommand::RenderPage {
                doc_id,
                page,
                kind: RenderKind::Thumb,
                paper_tone: PaperTone::PureWhite,
                keep_raw_preview: false,
            });
        }

        let tab = &mut self.tabs[self.active_tab];
        if let Some((id, txt)) = rename_to {
            tab.annotations.rename_bookmark(id, txt);
            tab.save_bookmarks_silently();
        }
        if stop_edit {
            tab.editing_bookmark_id = None;
        }
        if let Some(id) = start_edit {
            tab.editing_bookmark_id = Some(id);
        }
        if let Some(id) = delete_id {
            tab.annotations.remove_bookmark(id);
            if tab.editing_bookmark_id == Some(id) {
                tab.editing_bookmark_id = None;
            }
            tab.save_bookmarks_silently();
        }
        if let Some(loc) = jump_to {
            if loc.page != tab.current_page {
                let now_t = ui.ctx().input(|i| i.time);
                tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, loc.page, now_t, is_en);
            }
            tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_outline_item(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        item: &OutlineItem,
        key: &str,
        depth: usize,
        active_key: Option<&str>,
        jump_target: &mut Option<(usize, Option<f32>)>,
    ) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let row_h = if depth == 0 { 34.0 } else { 32.0 };
        let avail_w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::click());
        let has_children = !item.children.is_empty();
        let tab = &mut self.tabs[self.active_tab];
        let collapsed = tab.collapsed_outlines.contains(key);

        if ui.is_rect_visible(rect) {
            let is_current = active_key.is_some_and(|ak| ak == key);
            let hov = ui.ctx().animate_bool_with_time(
                Id::new(("outline_hov", key)),
                resp.hovered(),
                0.10,
            );
            let p = ui.painter();

            if is_current {
                p.rect_filled(rect, CONTROL_RADIUS, pal.active_gray);
            } else if hov > 0.01 {
                p.rect_filled(
                    rect,
                    CONTROL_RADIUS,
                    with_alpha_factor(pal.hover_gray, hov),
                );
            }

            let indent = (depth as f32) * 14.0 + 8.0;
            if has_children {
                let chev_rect = Rect::from_center_size(
                    Pos2::new(rect.left() + indent + 4.0, rect.center().y),
                    Vec2::splat(9.5),
                );
                paint_icon(
                    p,
                    chev_rect,
                    if collapsed {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    },
                    pal.ink_muted,
                );
            }

            let text_left = rect.left() + indent + if has_children { 15.0 } else { 2.0 };
            let page_reserve = if item.page.is_some() { 32.0 } else { 10.0 };
            let font = body();
            let max_w = (rect.right() - page_reserve - text_left).max(16.0);
            let raw_title = if item.title.trim().is_empty() {
                if is_en { "Untitled Bookmark" } else { "未命名书签" }
            } else {
                item.title.as_str()
            };
            let title = truncate_to_width(p, raw_title, &font, max_w);
            let ink = if is_current {
                pal.ink_primary
            } else if depth == 0 {
                lerp_color(pal.ink_primary, pal.ink_secondary, 0.18 * (1.0 - hov))
            } else {
                lerp_color(pal.ink_secondary, pal.ink_primary, hov * 0.85)
            };
            p.text(
                Pos2::new(text_left, rect.center().y),
                Align2::LEFT_CENTER,
                title,
                font,
                ink,
            );

            if let Some(pg) = item.page {
                p.text(
                    Pos2::new(rect.right() - 10.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{}", pg + 1),
                    tabular_caption(),
                    if is_current {
                        pal.ink_secondary
                    } else {
                        pal.ink_muted
                    },
                );
            }
        }

        if resp.clicked() {
            let clicked_arrow = has_children
                && resp.interact_pointer_pos().is_some_and(|pos| {
                    pos.x < rect.left() + (depth as f32) * 14.0 + 24.0
                });
            if clicked_arrow {
                if collapsed {
                    tab.collapsed_outlines.remove(key);
                } else {
                    tab.collapsed_outlines.insert(key.to_owned());
                }
            } else if let Some(pg) = item.page {
                *jump_target = Some((pg, item.y_norm));
            }
        }

        if has_children && !collapsed {
            for (ci, child) in item.children.iter().enumerate() {
                self.render_outline_item(
                    ui,
                    pal,
                    child,
                    &format!("{key}.{ci}"),
                    depth + 1,
                    active_key,
                    jump_target,
                );
            }
        }
    }

    /// Clean Annotations list (ZERO colored vertical bars):
    /// On-demand search, quiet underline tabs, small subtle dot beside metadata, wrapped excerpt & `#tag` chips.
    pub(super) fn show_annotations_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let Some(doc_id) = self.current_tab().map(|t| t.doc_id) else {
            return;
        };

        // On-demand search box (only visible when toggled via header icon or non-empty)
        let has_q = !self.tabs[self.active_tab].anno_search_query.is_empty();
        if self.anno_search_open || has_q {
            let bar_w = ui.available_width();
            let (sr, _) = ui.allocate_exact_size(Vec2::new(bar_w, 32.0), Sense::hover());
            ui.painter().rect_filled(sr, CONTROL_RADIUS, pal.bg_input);
            paint_icon(
                ui.painter(),
                Rect::from_center_size(Pos2::new(sr.left() + 14.0, sr.center().y), Vec2::splat(13.0)),
                Icon::Search,
                pal.ink_muted,
            );
            let inner_h = 20.0f32;
            let edit_r = Rect::from_min_size(
                Pos2::new(sr.left() + 26.0, (sr.center().y - inner_h * 0.5).round()),
                Vec2::new((sr.width() - 36.0).max(20.0), inner_h),
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(edit_r)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add_sized(
                        edit_r.size(),
                        TextEdit::singleline(&mut self.tabs[self.active_tab].anno_search_query)
                            .id_salt(("anno_search_inp", doc_id))
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .vertical_align(Align::Center)
                            .font(body())
                            .text_color(pal.ink_primary)
                            .hint_text(
                                RichText::new(t.search_anno_hint)
                                    .size(12.0)
                                    .color(pal.ink_muted),
                            ),
                    );
                },
            );
            ui.add_space(4.0);
        }

        // Quiet borderless underline filter tabs
        let cur_filter = self.tabs[self.active_tab].anno_filter;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (idx, filter) in AnnoFilter::ALL_KINDS.into_iter().enumerate() {
                let label = filter.label_for(lang);
                let active = cur_filter == filter;
                let font = body();
                let tw = ui
                    .painter()
                    .layout_no_wrap(label.to_owned(), font.clone(), pal.ink_primary)
                    .size()
                    .x;
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(tw + 6.0, 26.0), Sense::click());
                let hov = ui.ctx().animate_bool_with_time(
                    Id::new(("anno_filter_hov", doc_id, idx)),
                    resp.hovered() && !active,
                    0.10,
                );
                let p = ui.painter();
                p.text(
                    Pos2::new(rect.center().x, rect.center().y - 1.0),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    if active {
                        pal.ink_primary
                    } else {
                        lerp_color(pal.ink_muted, pal.ink_primary, hov)
                    },
                );
                if active {
                    let line_y = rect.bottom() - 1.5;
                    p.line_segment(
                        [
                            Pos2::new(rect.left() + 2.0, line_y),
                            Pos2::new(rect.right() - 2.0, line_y),
                        ],
                        Stroke::new(1.8, pal.ink_primary),
                    );
                }
                if resp.clicked() {
                    self.tabs[self.active_tab].anno_filter = filter;
                }
            }
        });

        // Tag filter chips row (shown automatically whenever document has tagged annotations)
        let all_tags = self.tabs[self.active_tab].annotations.all_tags();
        if !all_tags.is_empty() {
            ui.add_space(2.0);
            let cur_tag = self.tabs[self.active_tab].anno_tag_filter.clone();
            let mut next_tag = cur_tag.clone();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for tag in &all_tags {
                    let active = cur_tag.as_deref() == Some(tag.as_str());
                    let lbl = format!("#{tag}");
                    let font = caption();
                    let tw = ui
                        .painter()
                        .layout_no_wrap(lbl.clone(), font.clone(), pal.ink_primary)
                        .size()
                        .x;
                    let (r, resp) =
                        ui.allocate_exact_size(Vec2::new(tw + 14.0, 22.0), Sense::click());
                    let p = ui.painter();
                    let bg = if active {
                        pal.active_gray
                    } else if resp.hovered() {
                        pal.hover_gray
                    } else {
                        pal.bg_subtle
                    };
                    p.rect_filled(r, CONTROL_RADIUS, bg);
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        lbl,
                        font,
                        if active {
                            pal.ink_primary
                        } else {
                            pal.ink_secondary
                        },
                    );
                    if resp.clicked() {
                        next_tag = if active { None } else { Some(tag.clone()) };
                    }
                }
            });
            self.tabs[self.active_tab].anno_tag_filter = next_tag;
        } else {
            self.tabs[self.active_tab].anno_tag_filter = None;
        }

        hairline_h(ui, pal);

        let filter = self.tabs[self.active_tab].anno_filter;
        let tag_filter = self.tabs[self.active_tab].anno_tag_filter.clone();
        let aq = self.tabs[self.active_tab]
            .anno_search_query
            .trim()
            .to_lowercase();
        let aq_clean = aq.trim_start_matches('#');
        let mut sorted: Vec<Annotation> = self.tabs[self.active_tab]
            .annotations
            .items
            .iter()
            .filter(|a| {
                if !filter.matches(&a.kind) {
                    return false;
                }
                if let Some(tf) = &tag_filter
                    && !a.tags.iter().any(|t| t == tf)
                {
                    return false;
                }
                if !aq_clean.is_empty() {
                    let in_sum = a.summary().to_lowercase().contains(aq_clean);
                    let in_tag = a.tags.iter().any(|t| t.to_lowercase().contains(aq_clean));
                    if !in_sum && !in_tag {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();
        sorted.sort_by_key(|a| (a.page, a.id));

        if sorted.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 90.0) * 0.34).max(28.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(t.no_annotations_title)
                        .font(body())
                        .color(pal.ink_secondary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.no_annotations_hint)
                        .font(caption())
                        .color(pal.ink_muted),
                );
            });
            return;
        }

        let mut jump_to: Option<(usize, f32, u64, bool)> = None;
        let mut delete_id: Option<u64> = None;
        let mut relocate_to: Option<(u64, usize, usize, usize, usize)> = None;
        let mut bind_to_selection: Option<u64> = None;
        let has_reading_sel = self
            .reading_selection
            .as_ref()
            .is_some_and(|s| !s.is_empty());
        let selected_id = self.tabs[self.active_tab].selected_anno_id;

        ScrollArea::vertical()
            .id_salt(("sidebar_annos_scroll", doc_id))
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let quote_font = body();
                for (i, item) in sorted.iter().enumerate() {
                    if i > 0 {
                        let w = ui.available_width();
                        let (dr, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                        let y = dr.center().y.round() + 0.5;
                        ui.painter().line_segment(
                            [Pos2::new(dr.left() + 8.0, y), Pos2::new(dr.right() - 8.0, y)],
                            Stroke::new(1.0, pal.line_hair),
                        );
                    }

                    let avail_w = ui.available_width();
                    let text_w = (avail_w - 20.0).max(60.0);
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = text_w;
                    job.wrap.max_rows = 2;
                    job.wrap.overflow_character = Some('…');
                    job.append(
                        &item.summary_for(lang),
                        0.0,
                        egui::TextFormat {
                            font_id: quote_font.clone(),
                            color: pal.ink_primary,
                            ..Default::default()
                        },
                    );
                    let galley = ui.painter().layout_job(job);
                    let quote_h = galley.size().y;
                    let has_tags = !item.tags.is_empty();
                    let row_h = (quote_h + if has_tags { 54.0 } else { 36.0 }).max(58.0);

                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::click());
                    let trash_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 14.0, rect.top() + 15.0),
                        Vec2::splat(22.0),
                    );
                    let trash_resp = ui
                        .interact(
                            trash_rect,
                            Id::new(("anno_del", doc_id, item.id)),
                            Sense::click(),
                        )
                        .on_hover_text(t.delete);

                    if ui.is_rect_visible(rect) {
                        let is_sel = selected_id == Some(item.id);
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new(("anno_card_hov", doc_id, item.id)),
                            resp.hovered() || trash_resp.hovered(),
                            0.10,
                        );
                        let p = ui.painter();
                        let pill = rect.shrink2(Vec2::new(0.0, 2.0));
                        let card_r = CONTROL_RADIUS;
                        if is_sel {
                            p.rect_filled(pill, card_r, pal.active_gray);
                        } else if hov > 0.01 {
                            p.rect_filled(pill, card_r, with_alpha_factor(pal.hover_gray, hov));
                        }

                        // Quiet top metadata line with small subtle color dot (NO vertical bar!)
                        p.circle_filled(
                            Pos2::new(rect.left() + 12.0, rect.top() + 15.0),
                            3.0,
                            item.color.swatch(),
                        );
                        let reloc_suffix = match self.tabs[self.active_tab]
                            .annotation_resolver
                            .status_by_anno
                            .get(&item.id)
                        {
                            Some(crate::annotation_resolver::AnnoResolutionStatus::NeedsRelocation(_)) => {
                                if is_en { " · Needs relocation".to_owned() } else { " · 原文已变动".to_owned() }
                            }
                            Some(crate::annotation_resolver::AnnoResolutionStatus::Partial {
                                matched_segments,
                                total_segments,
                                ..
                            }) => {
                                if is_en {
                                    format!(" · Partial ({matched_segments}/{total_segments})")
                                } else {
                                    format!(" · 部分定位 ({matched_segments}/{total_segments})")
                                }
                            }
                            Some(crate::annotation_resolver::AnnoResolutionStatus::Ambiguous(cands)) => {
                                if is_en {
                                    if cands.len() > 1 { " · Multiple matches".to_owned() } else { String::new() }
                                } else if cands.len() > 1 {
                                    " · 多处相同文字".to_owned()
                                } else {
                                    String::new()
                                }
                            }
                            _ => String::new(),
                        };
                        let meta_lbl = if is_en {
                            format!("P.{} · {}{reloc_suffix}", item.page + 1, item.category_tag_for(lang))
                        } else {
                            format!("第 {} 页 · {}{reloc_suffix}", item.page + 1, item.category_tag_for(lang))
                        };
                        let meta_col = if !reloc_suffix.is_empty() {
                            Color32::from_rgb(214, 148, 36)
                        } else {
                            pal.ink_muted
                        };
                        p.text(
                            Pos2::new(rect.left() + 21.0, rect.top() + 15.0),
                            Align2::LEFT_CENTER,
                            meta_lbl,
                            tabular_caption(),
                            meta_col,
                        );

                        if item.has_comment() && !matches!(item.kind, AnnotationKind::Note { .. }) {
                            paint_icon(
                                p,
                                Rect::from_center_size(
                                    Pos2::new(rect.right() - 32.0, rect.top() + 15.0),
                                    Vec2::splat(11.0),
                                ),
                                Icon::Comment,
                                pal.ink_muted,
                            );
                        }

                        // Wrapped 2-line quote / note excerpt (natively ellipsized, zero clipped pixels)
                        p.galley(
                            Pos2::new(rect.left() + 10.0, rect.top() + 26.0),
                            galley,
                            pal.ink_primary,
                        );

                        if has_tags {
                            let mut tx = rect.left() + 10.0;
                            let ty = rect.top() + 28.0 + quote_h + 11.0;
                            let tfont = FontId::proportional(10.5);
                            for t in item.tags.iter().take(4) {
                                let lbl = format!("#{t}");
                                let tw = p
                                    .layout_no_wrap(lbl.clone(), tfont.clone(), pal.ink_secondary)
                                    .size()
                                    .x;
                                let bw = tw + 10.0;
                                if tx + bw > rect.right() - 8.0 {
                                    break;
                                }
                                let tr = Rect::from_min_size(
                                    Pos2::new(tx, ty - 8.5),
                                    Vec2::new(bw, 17.0),
                                );
                                p.rect_filled(tr, CONTROL_RADIUS, pal.bg_subtle);
                                p.text(
                                    tr.center(),
                                    Align2::CENTER_CENTER,
                                    lbl,
                                    tfont.clone(),
                                    pal.ink_secondary,
                                );
                                tx += bw + 4.0;
                            }
                        }

                        if resp.hovered() || trash_resp.hovered() {
                            paint_icon(
                                p,
                                Rect::from_center_size(trash_rect.center(), Vec2::splat(12.0)),
                                Icon::Trash,
                                if trash_resp.hovered() {
                                    Color32::from_rgb(218, 66, 72)
                                } else {
                                    pal.ink_muted
                                },
                            );
                        }
                    }

                    if trash_resp.clicked() {
                        delete_id = Some(item.id);
                    } else if resp.clicked() {
                        let is_note = matches!(item.kind, AnnotationKind::Note { .. });
                        let anchor_y = item.anchor_norm()[1];
                        jump_to = Some((item.page, anchor_y, item.id, is_note));
                    }

                    // P0-03 Interactive Relocation UI: when a selected annotation is Ambiguous or
                    // NeedsRelocation, let the reader choose the exact candidate or re-bind directly!
                    if selected_id == Some(item.id)
                        && let Some(status) = self.tabs[self.active_tab]
                            .annotation_resolver
                            .status_by_anno
                            .get(&item.id)
                            .cloned()
                    {
                        match status {
                            crate::annotation_resolver::AnnoResolutionStatus::Ambiguous(cands)
                                if cands.len() > 1 =>
                            {
                                Frame::NONE
                                    .fill(pal.bg_subtle)
                                    .corner_radius(CONTROL_RADIUS)
                                    .inner_margin(Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        ui.label(
                                            RichText::new(if is_en {
                                                format!("Choose matching passage ({}):", cands.len())
                                            } else {
                                                format!("找到 {} 处相同文字，请选择归属：", cands.len())
                                            })
                                            .font(caption())
                                            .color(Color32::from_rgb(214, 148, 36)),
                                        );
                                        for (ci, c) in cands.iter().take(4).enumerate() {
                                            ui.horizontal(|ui| {
                                                let ctx_snip = truncate_to_width(
                                                    ui.painter(),
                                                    &c.preview_context,
                                                    &caption(),
                                                    (avail_w - 84.0).max(80.0),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}. {}",
                                                        ci + 1,
                                                        ctx_snip
                                                    ))
                                                    .font(caption())
                                                    .color(pal.ink_secondary),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if inline_pill_button(
                                                            ui,
                                                            pal,
                                                            if is_en { "Use" } else { "选此" },
                                                            true,
                                                        ) {
                                                            relocate_to = Some((
                                                                item.id,
                                                                c.page,
                                                                c.block_idx,
                                                                c.char_start,
                                                                c.char_end,
                                                            ));
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    });
                            }
                            crate::annotation_resolver::AnnoResolutionStatus::NeedsRelocation(_) => {
                                Frame::NONE
                                    .fill(pal.bg_subtle)
                                    .corner_radius(CONTROL_RADIUS)
                                    .inner_margin(Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 5.0;
                                        ui.label(
                                            RichText::new(if is_en {
                                                "Source passage changed. Excerpt & note are preserved."
                                            } else {
                                                "原文已变动，摘录与批注完整保留。选中新句后可重新绑定："
                                            })
                                            .font(caption())
                                            .color(pal.ink_secondary),
                                        );
                                        if has_reading_sel
                                            && inline_pill_button(
                                                ui,
                                                pal,
                                                if is_en {
                                                    "Bind to Current Selection"
                                                } else {
                                                    "绑定到当前选区"
                                                },
                                                true,
                                            )
                                        {
                                            bind_to_selection = Some(item.id);
                                        }
                                    });
                            }
                            _ => {}
                        }
                    }
                }
            });

        let auto_save = self.settings.auto_save_annotations;
        if let Some(id) = delete_id {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(id);
            if tab.open_note_id == Some(id) {
                tab.open_note_id = None;
            }
            if tab.selected_anno_id == Some(id) {
                tab.selected_anno_id = None;
            }
            if tab.creating_comment_id == Some(id) {
                tab.creating_comment_id = None;
            }
            if tab.expanded_margin_anno_id == Some(id) {
                tab.expanded_margin_anno_id = None;
            }
            tab.auto_save(auto_save);
        }
        if let Some((aid, page, bi, c0, c1)) = relocate_to {
            let tab = &mut self.tabs[self.active_tab];
            let span = crate::annotations::FlowSpan {
                start_block: bi,
                start_char: c0,
                end_block: bi,
                end_char: c1,
            };
            if let Some(a) = tab.annotations.items.iter_mut().find(|a| a.id == aid) {
                a.page = page;
            }
            tab.annotations.set_flow_span(aid, span);
            if let Some(ref flow) = tab.flow_doc {
                let sr = crate::annotation_resolver::build_source_range_from_selection(
                    flow,
                    bi,
                    c0,
                    bi,
                    c1,
                    &tab.page_texts,
                    tab.annotations.document_id.clone(),
                    tab.annotations.content_fingerprint.clone(),
                );
                tab.annotations.set_source_range(aid, sr);
                if let Some(loc) = ContentLocator::from_flow_position(flow, bi, c0) {
                    tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, true);
                }
            }
            tab.annotation_resolver.invalidate();
            tab.auto_save(auto_save);
        }
        if let Some(aid) = bind_to_selection
            && let Some(sel) = self.reading_selection.take()
            && !sel.is_empty()
        {
            let (lo, hi) = sel.ordered();
            let tab = &mut self.tabs[self.active_tab];
            let span = crate::annotations::FlowSpan {
                start_block: lo.block_idx,
                start_char: lo.char_idx,
                end_block: hi.block_idx,
                end_char: hi.char_idx,
            };
            if let Some(ref flow) = tab.flow_doc {
                let new_pg = flow
                    .blocks
                    .get(lo.block_idx)
                    .map_or(tab.current_page, |b| b.anchor().page);
                if let Some(a) = tab.annotations.items.iter_mut().find(|a| a.id == aid) {
                    a.page = new_pg;
                }
                tab.annotations.set_flow_span(aid, span);
                let sr = crate::annotation_resolver::build_source_range_from_selection(
                    flow,
                    lo.block_idx,
                    lo.char_idx,
                    hi.block_idx,
                    hi.char_idx,
                    &tab.page_texts,
                    tab.annotations.document_id.clone(),
                    tab.annotations.content_fingerprint.clone(),
                );
                tab.annotations.set_source_range(aid, sr);
            }
            tab.annotation_resolver.invalidate();
            tab.auto_save(auto_save);
        }
        if let Some((page, anchor_y, id, is_note)) = jump_to {
            let tab = &mut self.tabs[self.active_tab];
            tab.jump_to_target_with_history(page, anchor_y);
            tab.selected_anno_click_norm = None;
            tab.creating_comment_id = None;
            if is_note {
                tab.open_note_id = Some(id);
                tab.selected_anno_id = None;
                tab.expanded_margin_anno_id = None;
            } else {
                tab.selected_anno_id = Some(id);
                tab.open_note_id = None;
                tab.expanded_margin_anno_id = None;
            }
        }
    }
}

/// P1-07: Compute the exact active outline item key: the last navigable outline entry whose
/// `(page, y_norm)` is at or before `(cur_page, cur_y + 0.025)`, so multiple subsections within
/// the same chapter/page highlight ONLY the exact active subsection!
pub(super) fn compute_active_outline_key(
    outlines: &[OutlineItem],
    cur_page: usize,
    cur_y: f32,
) -> Option<String> {
    let mut best: Option<(String, usize, f32)> = None;
    fn walk(
        items: &[OutlineItem],
        prefix: &str,
        cur_page: usize,
        cur_y: f32,
        best: &mut Option<(String, usize, f32)>,
    ) {
        for (i, item) in items.iter().enumerate() {
            let key = if prefix.is_empty() {
                format!("{i}")
            } else {
                format!("{prefix}.{i}")
            };
            if let Some(pg) = item.page {
                let y = item.y_norm.unwrap_or(0.0);
                let not_after = pg < cur_page || (pg == cur_page && y <= cur_y + 0.025);
                if not_after {
                    let is_later = best.as_ref().is_none_or(|(_, bp, by)| {
                        pg > *bp || (pg == *bp && y >= *by)
                    });
                    if is_later {
                        *best = Some((key.clone(), pg, y));
                    }
                }
            }
            if !item.children.is_empty() {
                walk(&item.children, &key, cur_page, cur_y, best);
            }
        }
    }
    walk(outlines, "", cur_page, cur_y, &mut best);
    best.map(|(k, _, _)| k)
}
