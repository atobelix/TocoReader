//! In-document floating find bar and full-scope global search modal.
use super::*;

impl TocoReaderApp {

    /// Lightweight floating in-document find bar anchored below the top-right of `reader_bar`.
    /// Default is compact; clicking the match count or list toggle expands a scrollable match list right below.
    pub(super) fn show_doc_find_bar(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        if !self.doc_find_open || self.current_tab().is_none_or(|t| t.is_blank || t.meta.is_none()) {
            self.doc_find_rect = Rect::NOTHING;
            return;
        }
        self.request_all_text_for_active();
        let screen = ctx.content_rect();
        let bar_w = 392.0f32.min(screen.width() - 24.0);
        let in_reading = self.current_tab().is_some_and(|tb| tb.reading_mode);
        let extra_h = if self.markup_open && !in_reading { 44.0 } else { 0.0 };
        let top_y = if self.is_immersive_fullscreen(ctx) {
            64.0 + extra_h
        } else {
            TITLEBAR_HEIGHT + TOOLBAR_HEIGHT + extra_h + 8.0
        };
        let pos = Pos2::new((screen.right() - bar_w - 14.0).max(12.0), top_y);

        let mut close_find = false;
        let mut switch_to_global = false;
        let mut return_pre_find = false;
        let mut step_dir: i32 = 0;
        let mut pick_hit: Option<usize> = None;
        let has_pre_find = self.tabs[self.active_tab].pre_find_locator.is_some();

        let area_resp = egui::Area::new(Id::new("tocoreader_doc_find_bar"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        let inner_w = bar_w - 16.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);

                        let doc_id = self.tabs[self.active_tab].doc_id;
                        let invalid_regex = self.tabs[self.active_tab].search_regex
                            && !self.tabs[self.active_tab].search_query.trim().is_empty()
                            && regex_lite::Regex::new(self.tabs[self.active_tab].search_query.trim()).is_err();
                        let (sr, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 34.0), Sense::hover());
                        ui.painter().rect_filled(sr, POPOVER_ITEM_RADIUS, pal.bg_input);
                        if invalid_regex {
                            ui.painter().rect_stroke(
                                sr,
                                POPOVER_ITEM_RADIUS,
                                Stroke::new(1.1, WIN_CLOSE_HOVER),
                                StrokeKind::Inside,
                            );
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(sr.left() + 15.0, sr.center().y),
                                Vec2::splat(14.5),
                            ),
                            Icon::Search,
                            pal.ink_muted,
                        );

                        let hit_count = self.tabs[self.active_tab].search_hits.len();
                        let cur_hit = self.tabs[self.active_tab].current_hit;
                        let has_q = !self.tabs[self.active_tab].search_query.trim().is_empty();
                        let count_str = if !has_q {
                            String::new()
                        } else if hit_count == 0 {
                            "0/0".into()
                        } else {
                            format!("{}/{}", cur_hit + 1, hit_count)
                        };
                        let count_w = if count_str.is_empty() { 0.0 } else { 44.0 };
                        let controls_w = 102.0 + count_w;
                        let edit_r = Rect::from_min_max(
                            Pos2::new(sr.left() + 29.0, sr.top() + 5.0),
                            Pos2::new(
                                (sr.right() - controls_w).max(sr.left() + 72.0),
                                sr.bottom() - 5.0,
                            ),
                        );

                        let edit = ui
                            .scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(edit_r)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    ui.add_sized(
                                        edit_r.size(),
                                        TextEdit::singleline(
                                            &mut self.tabs[self.active_tab].search_query,
                                        )
                                        .id_salt(("doc_find_inp", doc_id))
                                        .frame(Frame::NONE)
                                        .margin(Margin::ZERO)
                                        .vertical_align(Align::Center)
                                        .font(body())
                                        .text_color(pal.ink_primary)
                                        .hint_text(
                                            RichText::new(t.find_in_doc_hint)
                                                .font(body())
                                                .color(pal.ink_muted),
                                        ),
                                    )
                                },
                            )
                            .inner;

                        if self.focus_search_input {
                            edit.request_focus();
                            self.focus_search_input = false;
                        }
                        if edit.changed() {
                            // P1-11: Typing in Find highlights live on the current viewport WITHOUT
                            // yanking the reader back to page 1! Press Enter / arrows or click a hit to jump.
                            self.tabs[self.active_tab].rebuild_search_hits();
                        }
                        let (enter_hit, shift_down) =
                            ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
                        if (edit.has_focus() || edit.lost_focus()) && enter_hit && hit_count > 0 {
                            step_dir = if shift_down { -1 } else { 1 };
                            edit.request_focus();
                        }

                        if !count_str.is_empty() {
                            let cnt_r = Rect::from_min_max(
                                Pos2::new(sr.right() - 102.0 - count_w, sr.top() + 4.0),
                                Pos2::new(sr.right() - 100.0, sr.bottom() - 4.0),
                            );
                            let cresp = ui
                                .interact(cnt_r, Id::new("doc_find_cnt_btn"), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(if self.doc_find_list_open {
                                    t.collapse_match_list_tip
                                } else {
                                    t.expand_match_list_tip
                                });
                            ui.painter().text(
                                cnt_r.center(),
                                Align2::CENTER_CENTER,
                                &count_str,
                                tabular_caption(),
                                if cresp.hovered() || self.doc_find_list_open {
                                    pal.ink_primary
                                } else {
                                    pal.ink_muted
                                },
                            );
                            if cresp.clicked() {
                                self.doc_find_list_open = !self.doc_find_list_open;
                            }
                        }

                        let has_hits = hit_count > 0;
                        let nav_r = Rect::from_min_max(
                            Pos2::new(sr.right() - 98.0, sr.top()),
                            Pos2::new(sr.right() - 4.0, sr.bottom()),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(nav_r)
                                .layout(Layout::right_to_left(Align::Center)),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(22.0),
                                    12.0,
                                    false,
                                    true,
                                    t.close_search_tip,
                                )
                                .clicked()
                                {
                                    close_find = true;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    if self.doc_find_list_open { Icon::ResultsCollapse } else { Icon::ResultsExpand },
                                    Vec2::splat(22.0),
                                    15.0,
                                    self.doc_find_list_open,
                                    true,
                                    if self.doc_find_list_open {
                                        t.collapse_match_list_tip
                                    } else {
                                        t.expand_match_list_tip
                                    },
                                )
                                .clicked()
                                {
                                    self.doc_find_list_open = !self.doc_find_list_open;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::ChevronDown,
                                    Vec2::splat(22.0),
                                    12.0,
                                    false,
                                    has_hits,
                                    t.next_match_tip,
                                )
                                .clicked()
                                {
                                    step_dir = 1;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::ChevronUp,
                                    Vec2::splat(22.0),
                                    12.0,
                                    false,
                                    has_hits,
                                    t.prev_match_tip,
                                )
                                .clicked()
                                {
                                    step_dir = -1;
                                }
                            },
                        );

                        // Compact Find Options row: Case-Sensitive (Aa), Whole Word (W), Regex (.*)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let mut opts_changed = false;
                            let opts = [
                                (0u8, "Aa", if is_en { "Match case" } else { "区分大小写" }),
                                (1u8, "W", if is_en { "Whole word" } else { "全词匹配" }),
                                (2u8, ".*", if is_en { "Regular expression" } else { "正则表达式" }),
                            ];
                            for (kind_i, glyph, tip) in opts {
                                let tab = &mut self.tabs[self.active_tab];
                                let active = match kind_i {
                                    0 => tab.search_case_sensitive,
                                    1 => tab.search_whole_word,
                                    _ => tab.search_regex,
                                };
                                let (br, bresp) = ui.allocate_exact_size(Vec2::new(26.0, 20.0), Sense::click());
                                if active {
                                    ui.painter().rect_filled(br, MICRO_RADIUS, pal.brand_accent_soft);
                                } else if bresp.hovered() {
                                    ui.painter().rect_filled(br, MICRO_RADIUS, pal.hover_gray);
                                }
                                ui.painter().text(
                                    br.center(),
                                    Align2::CENTER_CENTER,
                                    glyph,
                                    shortcut_font(),
                                    if active { pal.accent_ink } else { pal.ink_muted },
                                );
                                if bresp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    match kind_i {
                                        0 => tab.search_case_sensitive = !tab.search_case_sensitive,
                                        1 => tab.search_whole_word = !tab.search_whole_word,
                                        _ => tab.search_regex = !tab.search_regex,
                                    }
                                    opts_changed = true;
                                }
                            }
                            if opts_changed {
                                self.tabs[self.active_tab].rebuild_search_hits();
                            }
                            if invalid_regex {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(if is_en { "Invalid regex" } else { "正则表达式语法无效" })
                                        .font(caption())
                                        .color(WIN_CLOSE_HOVER),
                                );
                            }
                        });

                        // P1-24: Honest coverage for both pure-scanned AND mixed scanned PDFs!
                        let (text_pages_n, scanned_pages_n) = {
                            let tab = &self.tabs[self.active_tab];
                            let mut txt_n = 0usize;
                            let mut scan_n = 0usize;
                            for pt in tab.page_texts.values() {
                                if pt.is_scanned_image {
                                    scan_n += 1;
                                } else {
                                    txt_n += 1;
                                }
                            }
                            (txt_n, scan_n)
                        };
                        if has_q && scanned_pages_n > 0 {
                            ui.add_space(2.0);
                            let scan_msg = if text_pages_n == 0 {
                                t.toast_scanned_page_hint.to_owned()
                            } else if is_en {
                                format!(
                                    "Searched {text_pages_n} text page(s); {scanned_pages_n} scanned image page(s) have no searchable text"
                                )
                            } else {
                                format!(
                                    "已搜 {text_pages_n} 页正文，另有 {scanned_pages_n} 页扫描图无文字层"
                                )
                            };
                            ui.label(
                                RichText::new(scan_msg)
                                    .font(caption())
                                    .color(pal.ink_muted),
                            );
                        }
                        let (gr, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 24.0), Sense::hover());
                        if has_pre_find {
                            let ret_lbl = if is_en { "Return" } else { "返回查找前" };
                            let ret_tw = ui
                                .painter()
                                .layout_no_wrap(ret_lbl.to_owned(), caption(), pal.accent_ink)
                                .size()
                                .x;
                            let ret_r = Rect::from_min_size(
                                Pos2::new(gr.left() + 2.0, gr.top() + 1.0),
                                Vec2::new(ret_tw + 16.0, 22.0),
                            );
                            let ret_resp = ui
                                .interact(ret_r, Id::new("doc_find_return_pre"), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                ret_r,
                                CONTROL_RADIUS,
                                if ret_resp.hovered() {
                                    with_alpha_factor(pal.brand_accent, if pal.dark { 0.28 } else { 0.20 })
                                } else {
                                    pal.brand_accent_soft
                                },
                            );
                            ui.painter().text(
                                ret_r.center(),
                                Align2::CENTER_CENTER,
                                ret_lbl,
                                caption(),
                                pal.accent_ink,
                            );
                            if ret_resp.clicked() {
                                return_pre_find = true;
                            }
                        } else {
                            ui.painter().text(
                                Pos2::new(gr.left() + 4.0, gr.center().y),
                                Align2::LEFT_CENTER,
                                t.current_doc_only,
                                caption(),
                                pal.ink_muted,
                            );
                        }
                        let link_tw = ui
                            .painter()
                            .layout_no_wrap(
                                t.switch_to_global_search.to_owned(),
                                caption(),
                                pal.ink_secondary,
                            )
                            .size()
                            .x;
                        let link_r = Rect::from_min_max(
                            Pos2::new(gr.right() - (link_tw + 26.0), gr.top()),
                            gr.max,
                        );
                        let lresp = ui
                            .interact(link_r, Id::new("doc_find_to_global"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let lcol = if lresp.hovered() {
                            pal.accent_ink
                        } else {
                            pal.ink_secondary
                        };
                        ui.painter().text(
                            Pos2::new(link_r.right() - 16.0, link_r.center().y),
                            Align2::RIGHT_CENTER,
                            t.switch_to_global_search,
                            caption(),
                            lcol,
                        );
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(link_r.right() - 7.0, link_r.center().y),
                                Vec2::splat(11.0),
                            ),
                            Icon::ChevronRight,
                            lcol,
                        );
                        if lresp.clicked() {
                            switch_to_global = true;
                        }

                        // Optional expandable match list right under the compact bar
                        if self.doc_find_list_open {
                            hairline_h(ui, pal);
                            let q_trim = self.tabs[self.active_tab].search_query.trim().to_owned();
                            let hits = self.tabs[self.active_tab].search_hits.clone();
                            let cur = self.tabs[self.active_tab].current_hit;
                            if q_trim.is_empty() {
                                ui.add_space(10.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(t.type_to_list_matches)
                                            .font(caption())
                                            .color(pal.ink_muted),
                                    );
                                });
                                ui.add_space(10.0);
                            } else if hits.is_empty() {
                                ui.add_space(10.0);
                                let empty_msg = if is_en {
                                    format!("No matches for \"{q_trim}\"")
                                } else {
                                    format!("未找到 “{q_trim}”")
                                };
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(empty_msg)
                                            .font(caption())
                                            .color(pal.ink_muted),
                                    );
                                });
                                ui.add_space(10.0);
                            } else {
                                let list_h = (screen.bottom() - pos.y - 110.0).clamp(160.0, 320.0);
                                ScrollArea::vertical()
                                    .id_salt(("doc_find_list_scroll", doc_id))
                                    .min_scrolled_height(list_h.min(hits.len() as f32 * 40.0 + 4.0))
                                    .max_height(list_h)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        for (idx, hit) in hits.iter().enumerate() {
                                            let w = ui.available_width();
                                            let (r, resp) = ui.allocate_exact_size(
                                                Vec2::new(w, 38.0),
                                                Sense::click(),
                                            );
                                            if ui.is_rect_visible(r) {
                                                let active = idx == cur;
                                                if active {
                                                    ui.painter().rect_filled(
                                                        r,
                                                        POPOVER_ITEM_RADIUS,
                                                        pal.active_gray,
                                                    );
                                                } else if resp.hovered() {
                                                    ui.painter().rect_filled(
                                                        r,
                                                        POPOVER_ITEM_RADIUS,
                                                        pal.hover_gray,
                                                    );
                                                }
                                                paint_highlighted_snippet(
                                                    ui.painter(),
                                                    Pos2::new(r.left() + 8.0, r.center().y),
                                                    (r.width() - 56.0).max(40.0),
                                                    &hit.snippet,
                                                    &q_trim,
                                                    body(),
                                                    if active {
                                                        pal.ink_primary
                                                    } else {
                                                        pal.ink_secondary
                                                    },
                                                    pal.ink_primary,
                                                    if pal.dark {
                                                        Color32::from_rgba_unmultiplied(245, 194, 66, 72)
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(245, 194, 66, 115)
                                                    },
                                                );
                                                ui.painter().text(
                                                    Pos2::new(r.right() - 8.0, r.center().y),
                                                    Align2::RIGHT_CENTER,
                                                    format!("P.{}", hit.page + 1),
                                                    caption(),
                                                    pal.ink_muted,
                                                );
                                            }
                                            if resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                pick_hit = Some(idx);
                                            }
                                        }
                                    });
                            }
                        }
                    });
            });
        self.doc_find_rect = area_resp.response.rect;

        if return_pre_find {
            let tab = &mut self.tabs[self.active_tab];
            if let Some(orig_loc) = tab.pre_find_locator.take() {
                tab.request_navigation(orig_loc, NavigationPriority::ExplicitUserJump, false);
            }
        } else if let Some(idx) = pick_hit {
            let tab = &mut self.tabs[self.active_tab];
            if tab.pre_find_locator.is_none() {
                let snap = tab.current_locator.clone().unwrap_or_else(|| {
                    ContentLocator::from_page_y(tab.current_page, tab.current_view_top_y_norm())
                });
                tab.pre_find_locator = Some(snap);
            }
            if idx < tab.search_hits.len() {
                tab.current_hit = idx;
                let p = tab.search_hits[idx].page;
                let y = hit_center_y(&tab.search_hits[idx]);
                tab.jump_to_target_with_history(p, y);
            }
        } else if step_dir != 0 {
            let tab = &mut self.tabs[self.active_tab];
            let len = tab.search_hits.len();
            if len > 0 {
                if tab.pre_find_locator.is_none() {
                    let snap = tab.current_locator.clone().unwrap_or_else(|| {
                        ContentLocator::from_page_y(tab.current_page, tab.current_view_top_y_norm())
                    });
                    tab.pre_find_locator = Some(snap);
                }
                tab.current_hit = if step_dir > 0 {
                    (tab.current_hit + 1) % len
                } else if tab.current_hit == 0 {
                    len - 1
                } else {
                    tab.current_hit - 1
                };
                if let Some(hit) = tab.search_hits.get(tab.current_hit) {
                    let p = hit.page;
                    let y = hit_center_y(hit);
                    tab.jump_to_target_with_history(p, y);
                }
            }
        }
        if switch_to_global {
            let cur_q = self.tabs[self.active_tab].search_query.clone();
            if !cur_q.trim().is_empty() {
                self.global_search_query = cur_q;
            }
            self.open_global_search();
        } else if close_find {
            self.tabs[self.active_tab].pre_find_locator = None;
            self.doc_find_open = false;
            self.doc_find_list_open = false;
            self.doc_find_rect = Rect::NOTHING;
        }
    }

    /// Roomy Global Search palette (top-left Global Search button / Ctrl+K):
    /// Searches EVERYTHING: #tags, annotations/notes/comments, bookmarks, categories, library/recent files, and full text across all open PDFs.
    pub(super) fn show_global_search_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.global_search_open {
            return;
        }
        let lang = self.lang();
        let is_en = lang == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let mut close_modal = false;
        let mut open_path_req: Option<PathBuf> = None;
        let mut locate_file_req: Option<PathBuf> = None;
        let mut jump_tab_hit: Option<(usize, usize, f32)> = None;
        let mut jump_tab_anno: Option<(Option<usize>, Option<PathBuf>, usize, f32, u64)> = None;
        let mut filter_tab_tag: Option<(usize, String)> = None;
        let mut open_library_col: Option<String> = None;

        egui::Area::new(Id::new("global_search_scrim"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    close_modal = true;
                }
            });

        let modal_w = 640.0f32.min(screen.width() - 32.0);
        let list_h = (screen.height() * 0.58).clamp(240.0, 440.0);
        let est_total_h = list_h + 78.0;
        let pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - est_total_h * 0.5)
                .round()
                .max(36.0),
        );

        let q_trimmed = self.global_search_query.trim().to_owned();
        let q_lower = q_trimmed.to_lowercase();
        let q_tag = q_lower.trim_start_matches('#');

        // 1) Tags across all open tabs
        let mut matched_tags: Vec<(usize, String, usize)> = Vec::new();
        {
            let mut tag_map: HashMap<String, (usize, usize)> = HashMap::new();
            for (tidx, tab) in self.tabs.iter().enumerate() {
                for a in &tab.annotations.items {
                    for tg in &a.tags {
                        if q_tag.is_empty() || tg.to_lowercase().contains(q_tag) {
                            let entry = tag_map.entry(tg.clone()).or_insert((tidx, 0));
                            entry.1 += 1;
                        }
                    }
                }
            }
            for (tg, (tidx, cnt)) in tag_map {
                matched_tags.push((tidx, tg, cnt));
            }
            matched_tags.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
            matched_tags.truncate(8);
        }

        // Trigger async disk sidecar refresh so Global Search covers closed library books too!
        let _ = self.collect_cross_doc_notes(ctx, ctx.input(|i| i.time));

        // 2) Annotations / Notes / Comments across open tabs AND closed cached library documents
        let mut matched_annos: Vec<(Option<usize>, Option<PathBuf>, String, usize, f32, u64, AnnoColor, String, &'static str)> =
            Vec::new();
        let mut open_paths: HashSet<PathBuf> = HashSet::new();
        for (tidx, tab) in self.tabs.iter().enumerate() {
            if tab.is_blank {
                continue;
            }
            if let Some(p) = tab.meta.as_ref().and_then(|m| m.path.clone()) {
                open_paths.insert(p);
            }
            let doc_name = tab.display_name().to_owned();
            for a in &tab.annotations.items {
                let summary = a.summary_for(lang);
                let cat_tag = a.category_tag_for(lang);
                let matches = if q_lower.is_empty() {
                    matched_annos.len() < 4
                } else {
                    summary.to_lowercase().contains(&q_lower)
                        || a.comment.to_lowercase().contains(&q_lower)
                        || cat_tag.to_lowercase().contains(&q_lower)
                        || a.tags.iter().any(|t| t.to_lowercase().contains(q_tag))
                };
                if matches {
                    let y = a.anchor_norm()[1];
                    matched_annos.push((
                        Some(tidx),
                        None,
                        doc_name.clone(),
                        a.page,
                        y,
                        a.id,
                        a.color,
                        summary,
                        cat_tag,
                    ));
                    if matched_annos.len() >= 14 {
                        break;
                    }
                }
            }
        }
        // Closed library documents' notes & highlights from async disk sidecar cache
        if matched_annos.len() < 16 {
            for (path, (_, disk_entries)) in &self.note_wall_cache.disk_by_path {
                if open_paths.contains(path) {
                    continue;
                }
                for e in disk_entries {
                    let matches = if q_lower.is_empty() {
                        false
                    } else {
                        e.quote.to_lowercase().contains(&q_lower)
                            || e.note.to_lowercase().contains(&q_lower)
                            || e.tags.iter().any(|t| t.to_lowercase().contains(q_tag))
                    };
                    if matches {
                        let summary = if !e.note.trim().is_empty() {
                            e.note.trim().to_owned()
                        } else {
                            e.quote.trim().to_owned()
                        };
                        let cat_lbl = if e.is_pure_highlight {
                            if is_en { "Highlight" } else { "高亮" }
                        } else if is_en {
                            "Note"
                        } else {
                            "笔记"
                        };
                        matched_annos.push((
                            None,
                            Some(path.clone()),
                            e.doc_title.clone(),
                            e.page,
                            e.y_norm,
                            e.anno_id,
                            e.color,
                            summary,
                            cat_lbl,
                        ));
                        if matched_annos.len() >= 16 {
                            break;
                        }
                    }
                }
                if matched_annos.len() >= 16 {
                    break;
                }
            }
        }

        // 3) Bookmarks across all open tabs
        let mut matched_bms: Vec<(usize, String, usize, f32, String)> = Vec::new();
        for (tidx, tab) in self.tabs.iter().enumerate() {
            if tab.is_blank {
                continue;
            }
            let doc_name = tab.display_name().to_owned();
            for bm in &tab.annotations.bookmarks {
                let matches = if q_lower.is_empty() {
                    matched_bms.len() < 3
                } else {
                    bm.label.to_lowercase().contains(&q_lower)
                        || format!("第{}页", bm.page + 1).contains(&q_lower)
                        || format!("page {}", bm.page + 1).contains(&q_lower)
                };
                if matches {
                    matched_bms.push((tidx, doc_name.clone(), bm.page, bm.y_norm, bm.label.clone()));
                    if matched_bms.len() >= 10 {
                        break;
                    }
                }
            }
        }

        // 4) Categories
        let matched_cols: Vec<_> = if q_lower.is_empty() {
            self.settings.collections.iter().take(6).cloned().collect()
        } else {
            self.settings
                .collections
                .iter()
                .filter(|c| c.name.to_lowercase().contains(&q_lower))
                .cloned()
                .collect()
        };

        // 5) Files across library & recent
        let mut all_files: Vec<PathBuf> = Vec::new();
        let mut seen_files: HashSet<PathBuf> = HashSet::new();
        for p in self
            .settings
            .pinned_files
            .iter()
            .chain(self.settings.library_default_files.iter())
            .chain(self.settings.collections.iter().flat_map(|c| c.files.iter()))
            .chain(self.settings.recent_files.iter())
        {
            if seen_files.insert(p.clone()) {
                all_files.push(p.clone());
            }
        }
        let matched_files: Vec<PathBuf> = if q_lower.is_empty() {
            all_files.into_iter().take(8).collect()
        } else {
            all_files
                .into_iter()
                .filter(|p| {
                    // P1-05: Match both custom display alias AND original filename / folder name!
                    let lbl = self.settings.display_label_for_path(p).to_lowercase();
                    let raw_fname = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    let parent_dir = p
                        .parent()
                        .and_then(|d| d.file_name())
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    lbl.contains(&q_lower)
                        || raw_fname.contains(&q_lower)
                        || parent_dir.contains(&q_lower)
                })
                .take(12)
                .collect()
        };

        // 6) Full-text matches across open tabs + closed library index — strictly cached per
        //    `(query, open_tabs_sig, lib_index_rev)` so repeated warm egui draws perform ZERO file I/O
        //    and ZERO redundant matching (A38 / A52 / Q21)!
        self.library_search_index.poll();
        let lib_paths = self.settings.all_known_file_paths();
        let should_refresh_idx = self.global_search_needs_index_check
            || self
                .global_search_last_index_check
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(10));
        if should_refresh_idx {
            self.global_search_needs_index_check = false;
            self.global_search_last_index_check = Some(std::time::Instant::now());
            self.library_search_index.ensure_indexing(ctx, &lib_paths);
        }
        let lib_rev = self.library_search_index.revision();
        let open_tabs_sig: Vec<(u64, usize, u64)> = self
            .tabs
            .iter()
            .map(|tb| {
                let mut text_sig = tb.flow_doc_rev.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                for (&pg, pt) in &tb.page_texts {
                    text_sig ^= pt
                        .text_hash
                        .wrapping_add((pg as u64).wrapping_mul(0x517C_C1B7_2722_0A95));
                }
                (tb.doc_id, tb.page_texts.len(), text_sig)
            })
            .collect();
        let cache_valid = self.global_search_cache.query == q_trimmed
            && self.global_search_cache.lib_index_rev == lib_rev
            && self.global_search_cache.open_tabs_sig == open_tabs_sig;
        if !cache_valid {
            let mut computed: Vec<GlobalContentHit> = Vec::new();
            if !q_lower.is_empty() {
                for (tidx, tab) in self.tabs.iter().enumerate() {
                    if tab.is_blank || tab.meta.is_none() {
                        continue;
                    }
                    let doc_name = tab.display_name().to_owned();
                    let mut pages: Vec<usize> = tab.page_texts.keys().copied().collect();
                    pages.sort_unstable();
                    let mut per_tab_hits = 0usize;
                    'tab_loop: for page in pages {
                        if let Some(pt) = tab.page_texts.get(&page) {
                            for (snippet, rects) in pt.search(&q_lower) {
                                let y = rects
                                    .first()
                                    .map(|r| (r.y0 + r.y1) * 0.5)
                                    .unwrap_or(0.5);
                                computed.push((Some(tidx), None, doc_name.clone(), page, y, snippet));
                                per_tab_hits += 1;
                                if per_tab_hits >= 3 || computed.len() >= 18 {
                                    break 'tab_loop;
                                }
                            }
                        }
                    }
                    if computed.len() >= 18 {
                        break;
                    }
                }
                if computed.len() < 28 {
                    let remaining = 28 - computed.len();
                    let closed_hits = self.library_search_index.search_closed_books(
                        &q_trimmed,
                        &open_paths,
                        |p| self.settings.display_label_for_path(p),
                        remaining,
                    );
                    for h in closed_hits {
                        computed.push((None, Some(h.path), h.doc_title, h.page, h.y_norm, h.snippet));
                    }
                }
            }
            self.global_search_cache.query = q_trimmed.clone();
            self.global_search_cache.open_tabs_sig = open_tabs_sig;
            self.global_search_cache.lib_index_rev = lib_rev;
            self.global_search_cache.content_hits = computed;
            self.global_search_cache.compute_count =
                self.global_search_cache.compute_count.wrapping_add(1);
        }
        // Cache `lib_stats` by `(lib_rev, lib_paths.len())` so warm frames avoid 100x `Path::is_file()` syscalls (A52)!
        if self.global_search_cache.stats_rev != lib_rev
            || self.global_search_cache.stats_paths_len != lib_paths.len()
        {
            self.global_search_cache.cached_stats = self.library_search_index.stats(&lib_paths);
            self.global_search_cache.stats_rev = lib_rev;
            self.global_search_cache.stats_paths_len = lib_paths.len();
        }
        let lib_stats = self.global_search_cache.cached_stats;
        let content_hits = self.global_search_cache.content_hits.clone();
        let mut jump_closed_hit: Option<(PathBuf, usize, f32)> = None;

        egui::Area::new(Id::new("global_search_card"))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        let inner_w = modal_w - 28.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);

                        // Top search input row (concentric 12px radius inside 26px modal with 14px margin)
                        let (sr, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 42.0), Sense::hover());
                        ui.painter().rect_filled(sr, POPOVER_ITEM_RADIUS, pal.bg_input);
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(sr.left() + 18.0, sr.center().y),
                                Vec2::splat(16.5),
                            ),
                            Icon::Search,
                            pal.ink_muted,
                        );
                        let clear_pad = if self.global_search_query.is_empty() { 12.0 } else { 36.0 };
                        let edit_r = Rect::from_min_max(
                            Pos2::new(sr.left() + 36.0, sr.top() + 6.0),
                            Pos2::new(sr.right() - clear_pad, sr.bottom() - 6.0),
                        );
                        let edit = ui
                            .scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(edit_r)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    let gs_hint = self.tr().global_search_hint;
                                    ui.add_sized(
                                        edit_r.size(),
                                        TextEdit::singleline(&mut self.global_search_query)
                                            .id_salt("global_search_input")
                                            .frame(Frame::NONE)
                                            .margin(Margin::ZERO)
                                            .vertical_align(Align::Center)
                                            .font(FontId::proportional(15.0))
                                            .text_color(pal.ink_primary)
                                            .hint_text(
                                                RichText::new(gs_hint)
                                                    .size(14.0)
                                                    .color(pal.ink_muted),
                                            ),
                                    )
                                },
                            )
                            .inner;
                        if self.focus_global_search {
                            edit.request_focus();
                            self.focus_global_search = false;
                        }
                        if !self.global_search_query.is_empty() {
                            let cr = Rect::from_center_size(
                                Pos2::new(sr.right() - 18.0, sr.center().y),
                                Vec2::splat(24.0),
                            );
                            let cresp = ui
                                .interact(cr, Id::new("global_search_clear"), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(cr.center(), Vec2::splat(13.0)),
                                Icon::Close,
                                if cresp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_muted
                                },
                            );
                            if cresp.clicked() {
                                self.global_search_query.clear();
                                edit.request_focus();
                            }
                        }

                        ScrollArea::vertical()
                            .id_salt("global_search_results")
                            .min_scrolled_height(list_h)
                            .max_height(list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;

                                let draw_group_label = |ui: &mut Ui, label: &str| {
                                    let (r, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 24.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().text(
                                        Pos2::new(r.left() + 8.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        caption(),
                                        pal.ink_muted,
                                    );
                                };

                                let gs_lang = self.lang();
                                let gs_t = strings(gs_lang);
                                let gs_en = gs_lang == ResolvedLang::EnUs;

                                if !matched_tags.is_empty() {
                                    draw_group_label(ui, gs_t.group_tags);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                        for (tidx, tag, cnt) in &matched_tags {
                                            let txt = format!("#{tag}  {cnt}");
                                            let tw = ui
                                                .painter()
                                                .layout_no_wrap(
                                                    txt.clone(),
                                                    caption(),
                                                    pal.ink_primary,
                                                )
                                                .size()
                                                .x;
                                            let (r, resp) = ui.allocate_exact_size(
                                                Vec2::new(tw + 18.0, 26.0),
                                                Sense::click(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                PILL_RADIUS,
                                                if resp.hovered() {
                                                    pal.active_gray
                                                } else {
                                                    pal.bg_input
                                                },
                                            );
                                            ui.painter().text(
                                                r.center(),
                                                Align2::CENTER_CENTER,
                                                txt,
                                                caption(),
                                                pal.ink_primary,
                                            );
                                            if resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                filter_tab_tag = Some((*tidx, tag.clone()));
                                                close_modal = true;
                                            }
                                        }
                                    });
                                    ui.add_space(4.0);
                                }

                                if !matched_annos.is_empty() {
                                    draw_group_label(ui, gs_t.group_annotations);
                                    for (tidx, opt_path, doc_name, page, y, aid, col, summary, kind_lbl) in
                                        &matched_annos
                                    {
                                        let w = ui.available_width();
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(w, 46.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                r,
                                                POPOVER_ITEM_RADIUS,
                                                pal.hover_gray,
                                            );
                                        }
                                        ui.painter().circle_filled(
                                            Pos2::new(r.left() + 14.0, r.top() + 16.0),
                                            4.5,
                                            col.swatch(),
                                        );
                                        paint_highlighted_snippet(
                                            ui.painter(),
                                            Pos2::new(r.left() + 26.0, r.top() + 15.0),
                                            (r.width() - 36.0).max(40.0),
                                            summary,
                                            &q_lower,
                                            body(),
                                            pal.ink_primary,
                                            pal.ink_primary,
                                            if pal.dark {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 72)
                                            } else {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 115)
                                            },
                                        );
                                        let meta = if gs_en {
                                            format!("{kind_lbl} · {doc_name} · P.{}", page + 1)
                                        } else {
                                            format!("{kind_lbl} · {doc_name} · 第 {} 页", page + 1)
                                        };
                                        let shown_meta = truncate_to_width(
                                            ui.painter(),
                                            &meta,
                                            &caption(),
                                            (r.width() - 36.0).max(40.0),
                                        );
                                        ui.painter().text(
                                            Pos2::new(r.left() + 26.0, r.top() + 33.0),
                                            Align2::LEFT_CENTER,
                                            shown_meta,
                                            caption(),
                                            pal.ink_muted,
                                        );
                                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                        {
                                            jump_tab_anno = Some((*tidx, opt_path.clone(), *page, *y, *aid));
                                            close_modal = true;
                                        }
                                    }
                                }

                                if !matched_bms.is_empty() {
                                    draw_group_label(ui, gs_t.group_bookmarks);
                                    for (tidx, doc_name, page, y, label) in &matched_bms {
                                        let w = ui.available_width();
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(w, 36.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                r,
                                                POPOVER_ITEM_RADIUS,
                                                pal.hover_gray,
                                            );
                                        }
                                        paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(
                                                Pos2::new(r.left() + 16.0, r.center().y),
                                                Vec2::splat(15.0),
                                            ),
                                            Icon::Bookmark,
                                            pal.ink_secondary,
                                        );
                                        paint_highlighted_snippet(
                                            ui.painter(),
                                            Pos2::new(r.left() + 36.0, r.center().y),
                                            (r.width() - 150.0).max(40.0),
                                            label,
                                            &q_lower,
                                            body(),
                                            pal.ink_primary,
                                            pal.ink_primary,
                                            if pal.dark {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 72)
                                            } else {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 115)
                                            },
                                        );
                                        let right_txt = format!("{doc_name} · P.{}", page + 1);
                                        let shown_r = truncate_to_width(
                                            ui.painter(),
                                            &right_txt,
                                            &caption(),
                                            116.0,
                                        );
                                        ui.painter().text(
                                            Pos2::new(r.right() - 10.0, r.center().y),
                                            Align2::RIGHT_CENTER,
                                            shown_r,
                                            caption(),
                                            pal.ink_muted,
                                        );
                                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                        {
                                            jump_tab_hit = Some((*tidx, *page, *y));
                                            close_modal = true;
                                        }
                                    }
                                }

                                if !matched_cols.is_empty() {
                                    draw_group_label(ui, gs_t.group_categories);
                                    for c in &matched_cols {
                                        let w = ui.available_width();
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(w, 36.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                r,
                                                POPOVER_ITEM_RADIUS,
                                                pal.hover_gray,
                                            );
                                        }
                                        paint_category_icon(
                                            ui.painter(),
                                            Rect::from_center_size(
                                                Pos2::new(r.left() + 16.0, r.center().y),
                                                Vec2::splat(16.0),
                                            ),
                                            c.resolved_icon_key(),
                                            1.85,
                                            c.resolved_color(pal.dark),
                                        );
                                        paint_highlighted_snippet(
                                            ui.painter(),
                                            Pos2::new(r.left() + 36.0, r.center().y),
                                            (r.width() - 96.0).max(40.0),
                                            &c.name,
                                            &q_lower,
                                            body(),
                                            pal.ink_primary,
                                            pal.ink_primary,
                                            if pal.dark {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 72)
                                            } else {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 115)
                                            },
                                        );
                                        let cnt_lbl = if gs_en {
                                            format!("{} files", c.files.len())
                                        } else {
                                            format!("{} 篇", c.files.len())
                                        };
                                        ui.painter().text(
                                            Pos2::new(r.right() - 10.0, r.center().y),
                                            Align2::RIGHT_CENTER,
                                            cnt_lbl,
                                            tabular_caption(),
                                            pal.ink_muted,
                                        );
                                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                        {
                                            open_library_col = Some(c.id.clone());
                                            close_modal = true;
                                        }
                                    }
                                }

                                if !matched_files.is_empty() {
                                    draw_group_label(
                                        ui,
                                        if q_lower.is_empty() {
                                            gs_t.group_recent_and_lib
                                        } else {
                                            gs_t.group_docs
                                        },
                                    );
                                    for path in &matched_files {
                                        let w = ui.available_width();
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(w, 36.0),
                                            Sense::click(),
                                        );
                                        let col_opt = self.settings.collection_for_path(path);
                                        let in_library = col_opt.is_some()
                                            || self.settings.is_file_pinned(path)
                                            || self.settings.library_default_files.contains(path);
                                        let loc_r = Rect::from_center_size(
                                            Pos2::new(r.right() - 18.0, r.center().y),
                                            Vec2::splat(24.0),
                                        );
                                        let loc_resp = in_library.then(|| {
                                            ui.interact(
                                                loc_r,
                                                Id::new(("gs_loc_file", path)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(gs_t.locate_in_library)
                                        });
                                        let row_hov = resp.hovered()
                                            || loc_resp.as_ref().is_some_and(|lr| lr.hovered());
                                        if row_hov {
                                            ui.painter().rect_filled(
                                                r,
                                                POPOVER_ITEM_RADIUS,
                                                pal.hover_gray,
                                            );
                                        }
                                        paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(
                                                Pos2::new(r.left() + 16.0, r.center().y),
                                                Vec2::splat(15.5),
                                            ),
                                            Icon::Document,
                                            pal.ink_secondary,
                                        );
                                        let title = self.settings.display_label_for_path(path);
                                        let col_tag =
                                            col_opt.map(|c| c.name.as_str()).unwrap_or("");
                                        let loc_reserve = if in_library { 32.0 } else { 0.0 };
                                        let right_pad = if col_tag.is_empty() {
                                            14.0 + loc_reserve
                                        } else {
                                            92.0 + loc_reserve
                                        };
                                        paint_highlighted_snippet(
                                            ui.painter(),
                                            Pos2::new(r.left() + 36.0, r.center().y),
                                            (r.width() - 36.0 - right_pad).max(40.0),
                                            &title,
                                            &q_lower,
                                            body(),
                                            pal.ink_primary,
                                            pal.ink_primary,
                                            if pal.dark {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 72)
                                            } else {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 115)
                                            },
                                        );
                                        if !col_tag.is_empty() {
                                            ui.painter().text(
                                                Pos2::new(
                                                    r.right() - 10.0 - loc_reserve,
                                                    r.center().y,
                                                ),
                                                Align2::RIGHT_CENTER,
                                                col_tag,
                                                caption(),
                                                pal.ink_muted,
                                            );
                                        }
                                        if let Some(lr) = loc_resp {
                                            if lr.hovered() {
                                                ui.painter().rect_filled(
                                                    loc_r,
                                                    CONTROL_RADIUS,
                                                    pal.active_gray,
                                                );
                                            }
                                            paint_icon(
                                                ui.painter(),
                                                Rect::from_center_size(
                                                    loc_r.center(),
                                                    Vec2::splat(14.5),
                                                ),
                                                Icon::Locate,
                                                if lr.hovered() {
                                                    pal.accent_ink
                                                } else if row_hov {
                                                    pal.ink_secondary
                                                } else {
                                                    pal.ink_muted
                                                },
                                            );
                                            if lr.clicked() {
                                                locate_file_req = Some(path.clone());
                                                close_modal = true;
                                            } else if resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                open_path_req = Some(path.clone());
                                                close_modal = true;
                                            }
                                        } else if resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            open_path_req = Some(path.clone());
                                            close_modal = true;
                                        }
                                    }
                                }

                                if !content_hits.is_empty() {
                                    draw_group_label(
                                        ui,
                                        if gs_en { "Full-Text Matches" } else { "正文检索" },
                                    );
                                    for (opt_tidx, opt_path, doc_name, page, y, snippet) in &content_hits {
                                        let w = ui.available_width();
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(w, 48.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                r,
                                                POPOVER_ITEM_RADIUS,
                                                pal.hover_gray,
                                            );
                                        }
                                        paint_highlighted_snippet(
                                            ui.painter(),
                                            Pos2::new(r.left() + 10.0, r.top() + 15.0),
                                            (r.width() - 24.0).max(40.0),
                                            snippet,
                                            &q_lower,
                                            body(),
                                            pal.ink_primary,
                                            pal.ink_primary,
                                            if pal.dark {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 72)
                                            } else {
                                                Color32::from_rgba_unmultiplied(245, 194, 66, 115)
                                            },
                                        );
                                        let scope_tag = if opt_tidx.is_none() {
                                            if gs_en { " · Library" } else { " · 书库" }
                                        } else {
                                            ""
                                        };
                                        let meta_txt = if gs_en {
                                            format!("{doc_name}  ·  Page {}{scope_tag}", page + 1)
                                        } else {
                                            format!("{doc_name}  ·  第 {} 页{scope_tag}", page + 1)
                                        };
                                        let shown_meta = truncate_to_width(
                                            ui.painter(),
                                            &meta_txt,
                                            &caption(),
                                            (r.width() - 24.0).max(40.0),
                                        );
                                        ui.painter().text(
                                            Pos2::new(r.left() + 10.0, r.top() + 34.0),
                                            Align2::LEFT_CENTER,
                                            shown_meta,
                                            caption(),
                                            pal.ink_muted,
                                        );
                                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                        {
                                            if let Some(tidx) = opt_tidx {
                                                jump_tab_hit = Some((*tidx, *page, *y));
                                            } else if let Some(p) = opt_path {
                                                jump_closed_hit = Some((p.clone(), *page, *y));
                                            }
                                            close_modal = true;
                                        }
                                    }
                                }

                                if matched_tags.is_empty()
                                    && matched_annos.is_empty()
                                    && matched_bms.is_empty()
                                    && matched_cols.is_empty()
                                    && matched_files.is_empty()
                                    && content_hits.is_empty()
                                {
                                    ui.add_space(48.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(if q_trimmed.is_empty() {
                                                gs_t.global_search_empty_prompt
                                            } else {
                                                gs_t.no_matches_found
                                            })
                                            .font(body())
                                            .color(pal.ink_muted),
                                        );
                                    });
                                }
                            });

                        // Whisper-quiet footer showing honest library index coverage (never claims complete when partial!)
                        if lib_stats.total_books > 0 {
                            hairline_h(ui, pal);
                            let mut parts: Vec<String> = Vec::new();
                            if is_en {
                                parts.push(format!(
                                    "Library index: {} / {} books",
                                    lib_stats.indexed_books, lib_stats.total_books
                                ));
                                if lib_stats.partial_books > 0 {
                                    parts.push(format!("{} indexing remaining pages", lib_stats.partial_books));
                                }
                                if lib_stats.scanned_books > 0 {
                                    parts.push(format!("{} scanned/image", lib_stats.scanned_books));
                                }
                            } else {
                                parts.push(format!(
                                    "书库索引：{} / {} 本已建索引",
                                    lib_stats.indexed_books, lib_stats.total_books
                                ));
                                if lib_stats.partial_books > 0 {
                                    parts.push(format!("{} 本正在补全剩余页", lib_stats.partial_books));
                                }
                                if lib_stats.scanned_books > 0 {
                                    parts.push(format!("{} 本扫描/图集", lib_stats.scanned_books));
                                }
                            }
                            ui.label(
                                RichText::new(parts.join(" · "))
                                    .font(caption())
                                    .color(pal.ink_muted),
                            );
                        }
                    });
            });

        if let Some(cid) = open_library_col {
            self.doc_nav_panel = None;
            self.sidebar_open = true;
            self.sidebar_tab = SidebarTab::Library;
            self.collapsed_collections.remove(&cid);
        }
        if let Some((tidx, tag)) = filter_tab_tag {
            if tidx < self.tabs.len() {
                self.switch_to_tab(tidx);
                self.tabs[self.active_tab].anno_tag_filter = Some(tag);
                self.open_doc_nav_panel(DocNavPanel::Annotations);
            }
        }
        if let Some((opt_tidx, opt_path, page, y, aid)) = jump_tab_anno {
            let loc = ContentLocator::from_page_y(page, y);
            if let Some(tidx) = opt_tidx
                && tidx < self.tabs.len()
            {
                self.switch_to_tab(tidx);
                let tab = &mut self.tabs[self.active_tab];
                tab.selected_anno_id = Some(aid);
                tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, true);
            } else if let Some(path) = opt_path {
                self.open_file_path(path);
                if let Some(tab) = self.current_tab_mut() {
                    tab.selected_anno_id = Some(aid);
                    tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, false);
                }
            }
        }
        if let Some(p) = locate_file_req {
            self.doc_nav_panel = None;
            self.sidebar_open = true;
            self.sidebar_drag_collapsed = false;
            self.sidebar_tab = SidebarTab::Library;
            if let Some(c) = self.settings.collection_for_path(&p).cloned() {
                if c.pinned {
                    self.pinned_section_collapsed = false;
                } else {
                    self.collections_section_collapsed = false;
                }
                self.collapsed_collections.remove(&c.id);
                self.expanded_collections_full.insert(c.id);
            } else if self.settings.is_file_pinned(&p) {
                self.pinned_section_collapsed = false;
            } else {
                self.default_section_collapsed = false;
                self.default_section_expanded_full = true;
            }
            let now = ctx.input(|i| i.time);
            self.located_library_file = Some((p, now + 2.6));
            self.pending_scroll_to_located = true;
        }
        if let Some(p) = open_path_req {
            self.open_file_path(p);
        }
        if let Some((tidx, page, y)) = jump_tab_hit {
            if tidx < self.tabs.len() {
                self.switch_to_tab(tidx);
                let tab = &mut self.tabs[self.active_tab];
                if !q_trimmed.is_empty() {
                    tab.search_query = q_trimmed.clone();
                    tab.rebuild_search_hits();
                    self.doc_find_open = true;
                }
                tab.jump_to_target_with_history(page, y);
            }
        }
        if let Some((path, page, y)) = jump_closed_hit {
            self.open_file_path(path);
            let open_find = !q_trimmed.is_empty();
            if let Some(tab) = self.current_tab_mut() {
                if open_find {
                    tab.search_query = q_trimmed;
                }
                tab.request_navigation(
                    ContentLocator::from_page_y(page, y),
                    NavigationPriority::ExplicitUserJump,
                    false,
                );
            }
            if open_find {
                self.doc_find_open = true;
            }
        }
        if close_modal {
            self.global_search_open = false;
        }
    }

    /// Clean Full-Text Search panel with pixel-centered pill input, continuous Enter stepping,
    /// viewport-center scrolling, and highlighted keywords inside result snippets.
    #[allow(dead_code)]
    pub(super) fn show_search_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        self.request_all_text_for_active();
        let doc_id = self.tabs[self.active_tab].doc_id;

        let bar_w = ui.available_width();
        let (sr, _) = ui.allocate_exact_size(Vec2::new(bar_w, 32.0), Sense::hover());
        ui.painter().rect_filled(sr, CONTROL_RADIUS, pal.bg_input);
        paint_icon(
            ui.painter(),
            Rect::from_center_size(Pos2::new(sr.left() + 16.0, sr.center().y), Vec2::splat(13.5)),
            Icon::Search,
            pal.ink_muted,
        );
        let is_en = self.lang() == ResolvedLang::EnUs;
        let inner_h = 20.0f32;
        let edit_r = Rect::from_min_size(
            Pos2::new(sr.left() + 28.0, (sr.center().y - inner_h * 0.5).round()),
            Vec2::new((sr.width() - 82.0).max(20.0), inner_h),
        );
        let edit = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(edit_r)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add_sized(
                        edit_r.size(),
                        TextEdit::singleline(&mut self.tabs[self.active_tab].search_query)
                            .id_salt(("search_input", doc_id))
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .vertical_align(Align::Center)
                            .font(body())
                            .text_color(pal.ink_primary)
                            .hint_text(
                                RichText::new(if is_en { "Find in document…" } else { "搜索正文…" })
                                    .font(body())
                                    .color(pal.ink_muted),
                            ),
                    )
                },
            )
            .inner;
        if self.focus_search_input {
            edit.request_focus();
            self.focus_search_input = false;
        }

        let query_changed = {
            let tab = &mut self.tabs[self.active_tab];
            if tab.search_query != tab.last_searched_query {
                tab.rebuild_search_hits();
                if let Some(hit) = tab.search_hits.first() {
                    let y = hit_center_y(hit);
                    let p = hit.page;
                    tab.jump_to_target(p, y);
                }
                true
            } else {
                false
            }
        };

        let (enter_key, shift_down) =
            ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
        let enter_triggered =
            !query_changed && enter_key && (edit.has_focus() || edit.lost_focus());

        let nav_r = Rect::from_min_max(
            Pos2::new(sr.right() - 50.0, sr.top()),
            Pos2::new(sr.right() - 4.0, sr.bottom()),
        );
        let has_hits = !self.tabs[self.active_tab].search_hits.is_empty();
        let mut step_dir: i32 = 0;
        if enter_triggered && has_hits {
            step_dir = if shift_down { -1 } else { 1 };
            edit.request_focus();
        }

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(nav_r)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                if icon_button_sized(
                    ui,
                    pal,
                    Icon::ChevronDown,
                    Vec2::splat(22.0),
                    11.5,
                    false,
                    has_hits,
                    if is_en { "Next match (Enter)" } else { "下一个 (Enter)" },
                )
                .clicked()
                {
                    step_dir = 1;
                }
                if icon_button_sized(
                    ui,
                    pal,
                    Icon::ChevronUp,
                    Vec2::splat(22.0),
                    11.5,
                    false,
                    has_hits,
                    if is_en { "Previous match (Shift+Enter)" } else { "上一个 (Shift+Enter)" },
                )
                .clicked()
                {
                    step_dir = -1;
                }
            },
        );

        if step_dir != 0 && has_hits {
            let tab = &mut self.tabs[self.active_tab];
            let len = tab.search_hits.len();
            tab.current_hit = if step_dir > 0 {
                (tab.current_hit + 1) % len
            } else if tab.current_hit == 0 {
                len - 1
            } else {
                tab.current_hit - 1
            };
            if let Some(hit) = tab.search_hits.get(tab.current_hit) {
                let p = hit.page;
                let y = hit_center_y(hit);
                tab.jump_to_target_with_history(p, y);
            }
        }

        let query_trimmed = self.tabs[self.active_tab].search_query.trim().to_owned();
        let hits = self.tabs[self.active_tab].search_hits.clone();
        let cur_hit = self.tabs[self.active_tab].current_hit;

        if query_trimmed.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 70.0) * 0.34).max(28.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(if is_en {
                        "Type keywords to search full text"
                    } else {
                        "输入关键词检索全文"
                    })
                    .font(body())
                    .color(pal.ink_secondary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if is_en {
                        "Press Enter / Shift+Enter to jump between matches"
                    } else {
                        "Enter / Shift+Enter 快速定位至屏幕中央"
                    })
                    .font(caption())
                    .color(pal.ink_muted),
                );
            });
            return;
        }

        if hits.is_empty() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(if is_en {
                        format!("No matches for \"{query_trimmed}\"")
                    } else {
                        format!("未找到 “{query_trimmed}”")
                    })
                    .font(body())
                    .color(pal.ink_muted),
                );
            });
            return;
        }

        ui.add_space(4.0);

        let mut select_hit: Option<usize> = None;
        let q_lower = query_trimmed.to_lowercase();

        ScrollArea::vertical()
            .id_salt(("sidebar_search_scroll", doc_id))
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (idx, hit) in hits.iter().enumerate() {
                    if idx > 0 {
                        let w = ui.available_width();
                        let (dr, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                        let y = dr.center().y.round() + 0.5;
                        ui.painter().line_segment(
                            [Pos2::new(dr.left() + 8.0, y), Pos2::new(dr.right() - 8.0, y)],
                            Stroke::new(1.0, pal.line_hair),
                        );
                    }
                    let avail_w = ui.available_width();
                    let row_h = 54.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::click());
                    if ui.is_rect_visible(rect) {
                        let active = idx == cur_hit;
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new(("search_hit_hov", doc_id, idx)),
                            resp.hovered(),
                            0.10,
                        );
                        let p = ui.painter();
                        let pill = rect.shrink2(Vec2::new(0.0, 2.0));
                        let r = CONTROL_RADIUS;
                        if active {
                            p.rect_filled(pill, r, pal.active_gray);
                        } else if hov > 0.01 {
                            p.rect_filled(pill, r, with_alpha_factor(pal.hover_gray, hov));
                        }

                        let mut job = egui::text::LayoutJob::default();
                        job.wrap.max_width = (rect.width() - 48.0).max(40.0);
                        job.wrap.max_rows = 2;
                        job.wrap.overflow_character = Some('…');
                        let normal_fmt = egui::TextFormat {
                            font_id: body(),
                            color: pal.ink_secondary,
                            ..Default::default()
                        };
                        let match_fmt = egui::TextFormat {
                            font_id: body(),
                            color: pal.ink_primary,
                            background: pal.brand_accent_soft,
                            ..Default::default()
                        };
                        let snip = &hit.snippet;
                        let snip_lower = snip.to_lowercase();
                        if !q_lower.is_empty() && snip_lower.len() == snip.len() {
                            let mut cursor = 0usize;
                            while let Some(rel) = snip_lower[cursor..].find(&q_lower) {
                                let start = cursor + rel;
                                let end = start + q_lower.len();
                                if start > cursor {
                                    job.append(&snip[cursor..start], 0.0, normal_fmt.clone());
                                }
                                job.append(&snip[start..end], 0.0, match_fmt.clone());
                                cursor = end;
                            }
                            if cursor < snip.len() {
                                job.append(&snip[cursor..], 0.0, normal_fmt);
                            }
                        } else {
                            job.append(snip, 0.0, normal_fmt);
                        }

                        let galley = p.layout_job(job);
                        let clip = Rect::from_min_size(
                            Pos2::new(rect.left() + 10.0, rect.top() + 8.0),
                            Vec2::new((rect.width() - 48.0).max(40.0), 38.0),
                        );
                        p.with_clip_rect(clip).galley(clip.min, galley, pal.ink_primary);

                        p.text(
                            Pos2::new(rect.right() - 10.0, rect.top() + 16.0),
                            Align2::RIGHT_CENTER,
                            format!("P.{}", hit.page + 1),
                            caption(),
                            if active { pal.ink_primary } else { pal.ink_muted },
                        );
                    }
                    if resp.clicked() {
                        select_hit = Some(idx);
                    }
                }
            });

        if let Some(idx) = select_hit {
            let tab = &mut self.tabs[self.active_tab];
            tab.current_hit = idx;
            if let Some(hit) = tab.search_hits.get(idx) {
                let p = hit.page;
                let y = hit_center_y(hit);
                tab.jump_to_target_with_history(p, y);
            }
        }
    }
}

/// Center a single-line search snippet around its matched keyword so the search term is NEVER
/// truncated off by narrow rows, and highlight every case-insensitive match cleanly inline.
#[allow(clippy::too_many_arguments)]
fn paint_highlighted_snippet(
    painter: &egui::Painter,
    left_center: Pos2,
    max_w: f32,
    snippet: &str,
    query: &str,
    font: FontId,
    normal_col: Color32,
    match_col: Color32,
    match_bg: Color32,
) {
    let q_lower = query.trim().to_lowercase();
    let measure = |s: &str| -> f32 {
        painter
            .layout_no_wrap(s.to_owned(), font.clone(), normal_col)
            .size()
            .x
    };

    // Locate first case-insensitive match via char indices so CJK & non-ASCII case folds never panic
    let chars: Vec<(usize, char)> = snippet.char_indices().collect();
    let mut match_char_range: Option<(usize, usize)> = None;
    if !q_lower.is_empty() {
        let mut lower = String::with_capacity(snippet.len());
        let mut lower_to_ci: Vec<usize> = Vec::with_capacity(snippet.len());
        for (ci, &(_, ch)) in chars.iter().enumerate() {
            for lc in ch.to_lowercase() {
                let mut buf = [0u8; 4];
                let enc = lc.encode_utf8(&mut buf);
                lower.push_str(enc);
                for _ in 0..enc.len() {
                    lower_to_ci.push(ci);
                }
            }
        }
        if let Some(pos) = lower.find(&q_lower) {
            let end_b = pos + q_lower.len();
            if pos < lower_to_ci.len() {
                let c0 = lower_to_ci[pos];
                let c1 = if end_b < lower_to_ci.len() {
                    lower_to_ci[end_b]
                } else {
                    chars.len()
                };
                match_char_range = Some((c0, c1.max(c0 + 1).min(chars.len())));
            }
        }
    }

    // Build visible window guaranteed to include the matched keyword even when snippet > max_w
    let visible: String = if measure(snippet) <= max_w || chars.is_empty() {
        snippet.to_owned()
    } else if let Some((m0, m1)) = match_char_range {
        let mut lo = m0;
        let mut hi = m1;
        let slice_str = |a: usize, b: usize| -> String {
            let mut s = String::new();
            if a > 0 {
                s.push('…');
            }
            let b0 = chars[a].0;
            let b1 = if b < chars.len() { chars[b].0 } else { snippet.len() };
            s.push_str(&snippet[b0..b1]);
            if b < chars.len() {
                s.push('…');
            }
            s
        };
        let mut best = slice_str(lo, hi);
        // Expand symmetrically left & right around the match until we fill max_w
        let mut expand_left = true;
        while lo > 0 || hi < chars.len() {
            let (next_lo, next_hi) = if expand_left && lo > 0 {
                (lo - 1, hi)
            } else if hi < chars.len() {
                (lo, hi + 1)
            } else if lo > 0 {
                (lo - 1, hi)
            } else {
                break;
            };
            let cand = slice_str(next_lo, next_hi);
            if measure(&cand) <= max_w {
                lo = next_lo;
                hi = next_hi;
                best = cand;
                expand_left = !expand_left;
            } else {
                // Try the other side once before stopping
                let alt = if next_lo != lo && hi < chars.len() {
                    Some((lo, hi + 1))
                } else if next_hi != hi && lo > 0 {
                    Some((lo - 1, hi))
                } else {
                    None
                };
                if let Some((alo, ahi)) = alt {
                    let cand2 = slice_str(alo, ahi);
                    if measure(&cand2) <= max_w {
                        lo = alo;
                        hi = ahi;
                        best = cand2;
                        continue;
                    }
                }
                break;
            }
        }
        best
    } else {
        truncate_to_width(painter, snippet, &font, max_w)
    };

    // Build LayoutJob highlighting every match inside `visible`
    let mut job = egui::text::LayoutJob::default();
    let normal_fmt = egui::TextFormat {
        font_id: font.clone(),
        color: normal_col,
        ..Default::default()
    };
    let match_fmt = egui::TextFormat {
        font_id: font,
        color: match_col,
        background: match_bg,
        ..Default::default()
    };

    if q_lower.is_empty() {
        job.append(&visible, 0.0, normal_fmt);
    } else {
        let v_chars: Vec<(usize, char)> = visible.char_indices().collect();
        let mut v_lower = String::with_capacity(visible.len());
        let mut v_map: Vec<usize> = Vec::with_capacity(visible.len());
        for &(orig_b, ch) in &v_chars {
            for lc in ch.to_lowercase() {
                let mut buf = [0u8; 4];
                let enc = lc.encode_utf8(&mut buf);
                v_lower.push_str(enc);
                for _ in 0..enc.len() {
                    v_map.push(orig_b);
                }
            }
        }
        let mut orig_cursor = 0usize;
        let mut low_cursor = 0usize;
        while let Some(rel) = v_lower[low_cursor..].find(&q_lower) {
            let ls = low_cursor + rel;
            let le = ls + q_lower.len();
            if ls >= v_map.len() {
                break;
            }
            let os = v_map[ls];
            let oe = if le < v_map.len() { v_map[le] } else { visible.len() };
            if os > orig_cursor {
                job.append(&visible[orig_cursor..os], 0.0, normal_fmt.clone());
            }
            if oe > os {
                job.append(&visible[os..oe], 0.0, match_fmt.clone());
            }
            orig_cursor = oe;
            low_cursor = le.max(ls + 1);
        }
        if orig_cursor < visible.len() {
            job.append(&visible[orig_cursor..], 0.0, normal_fmt);
        }
    }

    let galley = painter.layout_job(job);
    let pos = Pos2::new(left_center.x, left_center.y - galley.size().y * 0.5);
    let clip = Rect::from_min_size(
        Pos2::new(left_center.x, left_center.y - galley.size().y * 0.5 - 2.0),
        Vec2::new(max_w + 4.0, galley.size().y + 4.0),
    );
    painter.with_clip_rect(clip).galley(pos, galley, normal_col);
}
