//! Curated PDF library panel, 3-view category editor dialog, and library context menus.
use super::*;

impl TocoReaderApp {

    pub(super) fn open_new_collection_dialog(&mut self, pending_file: Option<PathBuf>) {
        if self.collection_dialog.is_some() {
            return;
        }
        self.collection_dialog = Some(CollectionDialogState::new_create(pending_file));
    }

    pub(super) fn open_edit_collection_dialog(&mut self, col_id: &str, start_view: CategoryModalView) {
        if let Some(c) = self.settings.collections.iter().find(|c| c.id == col_id) {
            let paint = c.resolved_paint();
            let hex_buf = if paint.starts_with('#') {
                paint.to_uppercase()
            } else {
                let idx = paint.parse::<usize>().unwrap_or(6).min(category_catalog::PALETTE.len() - 1);
                category_catalog::PALETTE[idx].hex(self.palette().dark)
            };
            self.collection_dialog = Some(CollectionDialogState {
                editing_id: Some(c.id.clone()),
                name: c.name.clone(),
                icon_key: c.resolved_icon_key().to_owned(),
                paint,
                view: start_view,
                icon_group: category_catalog::find_icon(c.resolved_icon_key()).group,
                icon_search: String::new(),
                hex_buf,
                hex_invalid: false,
                pending_assign_file: None,
                focus_input: start_view == CategoryModalView::Editor,
            });
        }
    }

    /// Pure curated PDF Library (`资料库`) — strictly separate from Top Tab Bar management!
    /// Never dumps open tabs into the library. Organizes only the user's curated collections,
    /// pinned PDFs, and explicitly collected uncategorized files.
    pub(super) fn show_library_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let mut collections = self.settings.collections.clone();
        match self.library_sort {
            LibrarySortMode::Default => {}
            LibrarySortMode::NameAsc => {
                collections.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            }
            LibrarySortMode::FileCountDesc => {
                collections.sort_by(|a, b| {
                    b.files
                        .len()
                        .cmp(&a.files.len())
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
            }
        }
        let pinned_files = self.settings.pinned_files.clone();

        let mut categorized_set: HashSet<PathBuf> = HashSet::new();
        for c in &collections {
            for f in &c.files {
                categorized_set.insert(f.clone());
            }
        }
        let default_files: Vec<PathBuf> = self
            .settings
            .library_default_files
            .iter()
            .filter(|p| !categorized_set.contains(*p) && !pinned_files.contains(*p))
            .cloned()
            .collect();

        // Serene, uncluttered empty state when user hasn't created any categories or collected PDFs yet
        if collections.is_empty() && pinned_files.is_empty() && default_files.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 150.0) * 0.38).max(40.0));
            ui.vertical_centered(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                paint_icon(ui.painter(), ir, Icon::ColFolder, pal.ink_muted);
                ui.add_space(12.0);
                ui.label(
                    RichText::new(t.library_empty_title)
                        .size(13.0)
                        .color(pal.ink_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.library_empty_hint)
                        .font(caption())
                        .color(pal.ink_muted),
                );
                ui.add_space(16.0);

                let btn_g = ui
                    .painter()
                    .layout_no_wrap(t.new_category.to_owned(), body(), pal.ink_primary);
                let btn_w = (btn_g.size().x + 48.0).ceil().max(112.0);
                let (br, bresp) = ui.allocate_exact_size(Vec2::new(btn_w, 32.0), Sense::click());
                let hov = ui.ctx().animate_bool_with_time(
                    Id::new("lib_empty_new_col"),
                    bresp.hovered(),
                    0.10,
                );
                let p = ui.painter();
                p.rect_filled(br, CONTROL_RADIUS, pal.bg_input);
                if hov > 0.01 {
                    p.rect_filled(
                        br,
                        CONTROL_RADIUS,
                        with_alpha_factor(pal.hover_gray, hov),
                    );
                }
                let content_w = 14.0 + 6.0 + btn_g.size().x;
                let sx = (br.center().x - content_w * 0.5).round();
                paint_icon(
                    p,
                    Rect::from_center_size(
                        Pos2::new(sx + 7.0, br.center().y),
                        Vec2::splat(14.0),
                    ),
                    Icon::NewCategory,
                    pal.ink_primary,
                );
                p.galley(
                    Pos2::new(sx + 20.0, br.center().y - btn_g.size().y * 0.5),
                    btn_g,
                    pal.ink_primary,
                );
                if bresp.clicked() {
                    self.open_new_collection_dialog(None);
                }
            });
            return;
        }

        // Optional inline filter bar (shown ONLY when user toggles header search icon — borderless recessed pill)
        if self.library_search_open || !self.library_search_query.is_empty() {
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
                        TextEdit::singleline(&mut self.library_search_query)
                            .id_salt("lib_search_input")
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .vertical_align(Align::Center)
                            .font(body())
                            .text_color(pal.ink_primary)
                            .hint_text(RichText::new(t.filter_library_hint).size(12.0).color(pal.ink_muted)),
                    );
                },
            );
            ui.add_space(4.0);
        }

        let q = self.library_search_query.trim().to_lowercase();
        let active_path: Option<PathBuf> = self
            .current_tab()
            .and_then(|t| t.meta.as_ref())
            .and_then(|m| m.path.clone());
        let pinned_cols: Vec<_> = collections.iter().filter(|c| c.pinned).cloned().collect();
        let normal_cols: Vec<_> = collections.iter().filter(|c| !c.pinned).cloned().collect();
        let has_pinned = !pinned_cols.is_empty() || !pinned_files.is_empty();

        let cur_menu = self.library_menu.clone();
        let mut open_file_req: Option<PathBuf> = None;
        let mut quick_add_col: Option<String> = None;
        let open_new_col_modal = false;
        let mut open_col_icon_editor: Option<String> = None;
        let mut import_to_default = false;
        let mut toggle_menu_req: Option<Option<LibraryMenuKind>> = None;
        let mut commit_file_alias: Option<(PathBuf, String)> = None;
        let mut cancel_file_alias = false;
        let mut toggle_col_collapse: Option<String> = None;
        let mut toggle_col_full: Option<String> = None;
        let mut hovered_file_row: Option<(PathBuf, Rect)> = None;

        ScrollArea::vertical()
            .id_salt("lib_panel_scroll")
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;

                // Collapsible section header (hover shifts text color only, action icon appears on hover)
                let draw_section_header = |ui: &mut Ui,
                                           id_key: &str,
                                           title: &str,
                                           collapsed: &mut bool,
                                           action: Option<(Icon, &str)>|
                 -> bool {
                    let w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
                    let mut action_clicked = false;
                    let act_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 12.0, rect.center().y),
                        Vec2::splat(24.0),
                    );
                    let act_resp = action.map(|(_, tip)| {
                        ui.interact(act_rect, Id::new((id_key, "sec_act")), Sense::click())
                            .on_hover_text(tip)
                    });
                    let row_hovered =
                        resp.hovered() || act_resp.as_ref().is_some_and(|r| r.hovered());
                    let hov = ui.ctx().animate_bool_with_time(
                        Id::new((id_key, "sec_hov")),
                        row_hovered,
                        0.10,
                    );

                    let p = ui.painter();
                    let font = caption();
                    let label_col = lerp_color(pal.ink_muted, pal.ink_secondary, hov);
                    let tw = p
                        .layout_no_wrap(title.to_owned(), font.clone(), label_col)
                        .size()
                        .x;
                    p.text(
                        Pos2::new(rect.left() + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        title,
                        font,
                        label_col,
                    );
                    paint_icon(
                        p,
                        Rect::from_center_size(
                            Pos2::new(rect.left() + 8.0 + tw + 10.0, rect.center().y),
                            Vec2::splat(11.0),
                        ),
                        if *collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        label_col,
                    );

                    if let (Some(ar), Some((action_icon, _))) = (act_resp, action) {
                        if hov > 0.02 {
                            let ico_col = if ar.hovered() {
                                pal.ink_primary
                            } else {
                                with_alpha_factor(pal.ink_muted, hov)
                            };
                            paint_icon(
                                p,
                                Rect::from_center_size(act_rect.center(), Vec2::splat(16.0)),
                                action_icon,
                                ico_col,
                            );
                        }
                        if ar.clicked() {
                            action_clicked = true;
                        } else if resp.clicked() {
                            *collapsed = !*collapsed;
                        }
                    } else if resp.clicked() {
                        *collapsed = !*collapsed;
                    }
                    action_clicked
                };

                // Clean 32px PDF item row (8px radius, hover-only `•••` that cleanly toggles open/close)
                let mut draw_file_row = |ui: &mut Ui,
                                         path: &PathBuf,
                                         indent: f32,
                                         id_prefix: &str,
                                         settings: &AppSettings,
                                         editing_file_alias: &Option<PathBuf>,
                                         editing_file_alias_buf: &mut String| {
                    let label = settings.display_label_for_path(path);
                    let raw_fname = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if !q.is_empty()
                        && !label.to_lowercase().contains(&q)
                        && !raw_fname.contains(&q)
                    {
                        return;
                    }
                    let w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                    let more_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 14.0, rect.center().y),
                        Vec2::splat(22.0),
                    );
                    let more_resp = ui
                        .interact(
                            more_rect,
                            Id::new((id_prefix, "more", path)),
                            Sense::click(),
                        )
                        .on_hover_text(t.more_actions);

                    let menu_open_here = matches!(
                        &cur_menu,
                        Some(LibraryMenuKind::File { path: mp, .. }) if mp == path
                    );
                    let is_reading = active_path.as_ref() == Some(path);
                    let now_t = ui.input(|i| i.time);
                    let loc_alpha = self
                        .located_library_file
                        .as_ref()
                        .and_then(|(lp, exp)| {
                            (lp == path && *exp > now_t)
                                .then(|| ((*exp - now_t) as f32 / 0.8).clamp(0.0, 1.0))
                        })
                        .unwrap_or(0.0);
                    if loc_alpha > 0.01 {
                        ui.ctx().request_repaint();
                        if self.pending_scroll_to_located {
                            resp.scroll_to_me(Some(Align::Center));
                            self.pending_scroll_to_located = false;
                        }
                    }
                    let hovered = resp.hovered() || more_resp.hovered() || menu_open_here;
                    let hov = ui.ctx().animate_bool_with_time(
                        Id::new((id_prefix, "hov", path)),
                        hovered,
                        0.10,
                    );
                    let p = ui.painter();

                    if loc_alpha > 0.01 {
                        p.rect_filled(
                            rect,
                            CONTROL_RADIUS,
                            with_alpha_factor(pal.brand_accent_soft, loc_alpha),
                        );
                    } else if menu_open_here {
                        p.rect_filled(rect, CONTROL_RADIUS, pal.active_gray);
                    } else if hov > 0.01 {
                        p.rect_filled(
                            rect,
                            CONTROL_RADIUS,
                            with_alpha_factor(pal.hover_gray, hov),
                        );
                    }

                    let indent = indent + 20.0;
                    let is_missing = !path.exists();
                    paint_icon(
                        p,
                        Rect::from_center_size(
                            Pos2::new(rect.left() + indent - 14.0, rect.center().y),
                            Vec2::splat(15.5),
                        ),
                        Icon::Document,
                        if is_missing {
                            with_alpha_factor(pal.ink_muted, 0.5)
                        } else if is_reading {
                            pal.ink_primary
                        } else {
                            pal.ink_muted
                        },
                    );
                    if editing_file_alias.as_ref() == Some(path) {
                        let edit_r = Rect::from_min_max(
                            Pos2::new(rect.left() + indent, rect.top() + 3.0),
                            Pos2::new(rect.right() - 8.0, rect.bottom() - 3.0),
                        );
                        let er = ui
                            .scope_builder(egui::UiBuilder::new().max_rect(edit_r), |ui| {
                                centered_singleline_input(
                                    ui,
                                    pal,
                                    editing_file_alias_buf,
                                    edit_r.size(),
                                    false,
                                    t.rename_alias_hint,
                                    Id::new(("lib_alias_edit", path)),
                                )
                            })
                            .inner;
                        if er.lost_focus() {
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                commit_file_alias =
                                    Some((path.clone(), editing_file_alias_buf.clone()));
                            } else {
                                cancel_file_alias = true;
                            }
                        }
                    } else {
                        let font = body();
                        let right_pad = if hovered { 28.0 } else { 10.0 };
                        let max_w = (rect.width() - indent - right_pad).max(20.0);
                        let disp = truncate_to_width(p, &label, &font, max_w);
                        p.text(
                            Pos2::new(rect.left() + indent, rect.center().y),
                            Align2::LEFT_CENTER,
                            disp,
                            font,
                            if is_missing {
                                with_alpha_factor(pal.ink_muted, 0.65)
                            } else if is_reading || menu_open_here {
                                pal.ink_primary
                            } else {
                                lerp_color(pal.ink_secondary, pal.ink_primary, 0.35 + hov * 0.65)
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
                        if resp.hovered() && !more_resp.hovered() && cur_menu.is_none() {
                            hovered_file_row = Some((path.clone(), rect));
                        }
                    }

                    if more_resp.clicked() {
                        if menu_open_here {
                            toggle_menu_req = Some(None);
                        } else {
                            toggle_menu_req = Some(Some(LibraryMenuKind::File {
                                path: path.clone(),
                                pos: Pos2::new(more_rect.right() + 6.0, more_rect.top()),
                                trigger: more_rect,
                                submenu: FileMenuSubmenu::None,
                            }));
                        }
                    } else if resp.secondary_clicked() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            toggle_menu_req = Some(Some(LibraryMenuKind::File {
                                path: path.clone(),
                                pos,
                                trigger: Rect::NOTHING,
                                submenu: FileMenuSubmenu::None,
                            }));
                        }
                    } else if resp.clicked() && editing_file_alias.as_ref() != Some(path) {
                        open_file_req = Some(path.clone());
                    }
                };

                // Collection group
                let mut render_col_menu_req: Option<Option<LibraryMenuKind>> = None;
                let render_collection_list = |ui: &mut Ui,
                                              list: &[crate::settings::PdfCollection],
                                              key_tag: &str,
                                              collapsed_set: &HashSet<String>,
                                              full_set: &HashSet<String>,
                                              settings: &AppSettings,
                                              editing_file_alias: &Option<PathBuf>,
                                              editing_file_alias_buf: &mut String,
                                              draw_file: &mut dyn FnMut(
                                                  &mut Ui,
                                                  &PathBuf,
                                                  f32,
                                                  &str,
                                                  &AppSettings,
                                                  &Option<PathBuf>,
                                                  &mut String,
                                              ),
                                              col_menu_req: &mut Option<Option<LibraryMenuKind>>,
                                              open_icon_ed: &mut Option<String>,
                                              quick_add: &mut Option<String>,
                                              toggle_collapse: &mut Option<String>,
                                              toggle_full: &mut Option<String>| {
                    for col in list {
                        let name_match = q.is_empty() || col.name.to_lowercase().contains(&q);
                        let any_file_match = q.is_empty()
                            || col.files.iter().any(|f| {
                                settings
                                    .display_label_for_path(f)
                                    .to_lowercase()
                                    .contains(&q)
                            });
                        if !name_match && !any_file_match {
                            continue;
                        }

                        let col_collapsed = collapsed_set.contains(&col.id) && q.is_empty();
                        let col_full = full_set.contains(&col.id);
                        let w = ui.available_width();
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());

                        let icon_rect = Rect::from_center_size(
                            Pos2::new(rect.left() + 16.0, rect.center().y),
                            Vec2::splat(24.0),
                        );
                        let icon_resp = ui
                            .interact(
                                icon_rect,
                                Id::new((key_tag, "ico", &col.id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(t.change_icon_color_tip);

                        let add_r = Rect::from_center_size(
                            Pos2::new(rect.right() - 12.0, rect.center().y),
                            Vec2::splat(24.0),
                        );
                        let more_r = Rect::from_center_size(
                            Pos2::new(rect.right() - 38.0, rect.center().y),
                            Vec2::splat(24.0),
                        );
                        let add_resp = ui
                            .interact(add_r, Id::new((key_tag, "add", &col.id)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(t.add_pdf_to_category);
                        let more_resp = ui
                            .interact(more_r, Id::new((key_tag, "more", &col.id)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(t.category_options);

                        let col_menu_open = matches!(
                            &cur_menu,
                            Some(LibraryMenuKind::Collection { col_id, .. }) if col_id == &col.id
                        );
                        let hovered = resp.hovered()
                            || icon_resp.hovered()
                            || add_resp.hovered()
                            || more_resp.hovered()
                            || col_menu_open;
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new((key_tag, "hov", &col.id)),
                            hovered,
                            0.10,
                        );
                        let p = ui.painter();

                        // Subtle 1.4s ambient cue on a freshly created category row so the user immediately notices where it appeared
                        if let Some((ref cue_id, cue_until)) = self.created_col_cue
                            && cue_id == &col.id
                        {
                            let now_t = ui.input(|i| i.time);
                            if now_t < cue_until {
                                let rem = ((cue_until - now_t) / 1.4).clamp(0.0, 1.0) as f32;
                                p.rect_filled(
                                    rect,
                                    CONTROL_RADIUS,
                                    with_alpha_factor(pal.brand_accent_soft, rem * 0.9),
                                );
                                p.rect_stroke(
                                    rect,
                                    CONTROL_RADIUS,
                                    Stroke::new(1.0, with_alpha_factor(pal.brand_accent, 0.45 * rem)),
                                    StrokeKind::Inside,
                                );
                                ui.ctx().request_repaint();
                            }
                        }

                        if icon_resp.hovered() {
                            p.rect_filled(icon_rect, CONTROL_RADIUS, pal.hover_gray);
                        }

                        paint_category_icon_animated(
                            p,
                            Rect::from_center_size(icon_rect.center(), Vec2::splat(17.5)),
                            Id::new((key_tag, "cat_ico", &col.id)),
                            col.resolved_icon_key(),
                            1.85,
                            IconVisualState {
                                active: false,
                                hovered,
                                down: resp.is_pointer_button_down_on() || icon_resp.is_pointer_button_down_on(),
                                value: None,
                            },
                            col.resolved_color(pal.dark),
                        );

                        let font = body();
                        let rpad = if hovered { 54.0 } else { 10.0 };
                        let disp = truncate_to_width(
                            p,
                            &col.name,
                            &font,
                            (rect.width() - 32.0 - rpad).max(20.0),
                        );
                        p.text(
                            Pos2::new(rect.left() + 32.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            disp,
                            font,
                            lerp_color(pal.ink_secondary, pal.ink_primary, 0.55 + hov * 0.45),
                        );

                        if hov > 0.02 {
                            paint_icon(
                                p,
                                Rect::from_center_size(more_r.center(), Vec2::splat(14.5)),
                                Icon::More,
                                if more_resp.hovered() || col_menu_open {
                                    pal.ink_primary
                                } else {
                                    with_alpha_factor(pal.ink_muted, hov)
                                },
                            );
                            paint_icon(
                                p,
                                Rect::from_center_size(add_r.center(), Vec2::splat(16.0)),
                                Icon::ImportPdf,
                                if add_resp.hovered() {
                                    pal.ink_primary
                                } else {
                                    with_alpha_factor(pal.ink_muted, hov)
                                },
                            );
                        }

                        if icon_resp.clicked() {
                            *open_icon_ed = Some(col.id.clone());
                        } else if more_resp.clicked() {
                            if col_menu_open {
                                *col_menu_req = Some(None);
                            } else {
                                *col_menu_req = Some(Some(LibraryMenuKind::Collection {
                                    col_id: col.id.clone(),
                                    pos: Pos2::new(more_r.right() + 6.0, more_r.top()),
                                    trigger: more_r,
                                }));
                            }
                        } else if resp.secondary_clicked() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                *col_menu_req = Some(Some(LibraryMenuKind::Collection {
                                    col_id: col.id.clone(),
                                    pos,
                                    trigger: Rect::NOTHING,
                                }));
                            }
                        } else if add_resp.clicked() {
                            *quick_add = Some(col.id.clone());
                        } else if resp.clicked() {
                            *toggle_collapse = Some(col.id.clone());
                        }

                        if !col_collapsed {
                            if col.files.is_empty() {
                                let (er, _) =
                                    ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
                                ui.painter().text(
                                    Pos2::new(er.left() + 24.0, er.center().y),
                                    Align2::LEFT_CENTER,
                                    t.no_docs_in_category,
                                    caption(),
                                    pal.ink_muted,
                                );
                            } else {
                                let limit = if col_full || !q.is_empty() {
                                    col.files.len()
                                } else {
                                    5
                                };
                                for f in col.files.iter().take(limit) {
                                    draw_file(
                                        ui,
                                        f,
                                        24.0,
                                        &col.id,
                                        settings,
                                        editing_file_alias,
                                        editing_file_alias_buf,
                                    );
                                }
                                if col.files.len() > 5 && q.is_empty() {
                                    let (er, eresp) =
                                        ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                                    ui.painter().text(
                                        Pos2::new(er.left() + 24.0, er.center().y),
                                        Align2::LEFT_CENTER,
                                        if col_full { t.collapse_items } else { t.expand_all_items },
                                        caption(),
                                        if eresp.hovered() {
                                            pal.ink_primary
                                        } else {
                                            pal.ink_muted
                                        },
                                    );
                                    if eresp.clicked() {
                                        *toggle_full = Some(col.id.clone());
                                    }
                                }
                            }
                        }
                        ui.add_space(5.0);
                    }
                };

                // 1) 置顶 (Pinned)
                if has_pinned {
                    draw_section_header(
                        ui,
                        "sec_pin",
                        t.pinned_section,
                        &mut self.pinned_section_collapsed,
                        None,
                    );
                    if !self.pinned_section_collapsed || !q.is_empty() {
                        render_collection_list(
                            ui,
                            &pinned_cols,
                            "pcol",
                            &self.collapsed_collections,
                            &self.expanded_collections_full,
                            &self.settings,
                            &self.editing_file_alias,
                            &mut self.editing_file_alias_buf,
                            &mut draw_file_row,
                            &mut render_col_menu_req,
                            &mut open_col_icon_editor,
                            &mut quick_add_col,
                            &mut toggle_col_collapse,
                            &mut toggle_col_full,
                        );
                        for pf in &pinned_files {
                            draw_file_row(
                                ui,
                                pf,
                                12.0,
                                "pinned_f",
                                &self.settings,
                                &self.editing_file_alias,
                                &mut self.editing_file_alias_buf,
                            );
                        }
                    }
                    ui.add_space(6.0);
                }

                // 2) User Collections directly at top level (no redundant `分类 >` header row)
                if !normal_cols.is_empty() {
                    render_collection_list(
                        ui,
                        &normal_cols,
                        "col",
                        &self.collapsed_collections,
                        &self.expanded_collections_full,
                        &self.settings,
                        &self.editing_file_alias,
                        &mut self.editing_file_alias_buf,
                        &mut draw_file_row,
                        &mut render_col_menu_req,
                        &mut open_col_icon_editor,
                        &mut quick_add_col,
                        &mut toggle_col_collapse,
                        &mut toggle_col_full,
                    );
                }

                // 3) 未归类 (Only shown if user explicitly placed files in default library area)
                if !default_files.is_empty() {
                    ui.add_space(6.0);
                    if draw_section_header(
                        ui,
                        "sec_default",
                        t.uncategorized_section,
                        &mut self.default_section_collapsed,
                        Some((Icon::ImportPdf, t.import_local_pdf)),
                    ) {
                        import_to_default = true;
                    }
                    if !self.default_section_collapsed || !q.is_empty() {
                        let limit = if self.default_section_expanded_full || !q.is_empty() {
                            default_files.len()
                        } else {
                            8
                        };
                        for p in default_files.iter().take(limit) {
                            draw_file_row(
                                ui,
                                p,
                                12.0,
                                "default_f",
                                &self.settings,
                                &self.editing_file_alias,
                                &mut self.editing_file_alias_buf,
                            );
                        }
                        if default_files.len() > 8 && q.is_empty() {
                            let w = ui.available_width();
                            let (er, eresp) =
                                ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                            ui.painter().text(
                                Pos2::new(er.left() + 12.0, er.center().y),
                                Align2::LEFT_CENTER,
                                if self.default_section_expanded_full {
                                    t.collapse_items
                                } else {
                                    t.expand_all_items
                                },
                                caption(),
                                if eresp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_muted
                                },
                            );
                            if eresp.clicked() {
                                self.default_section_expanded_full =
                                    !self.default_section_expanded_full;
                            }
                        }
                    }
                }

                if let Some(m) = render_col_menu_req {
                    toggle_menu_req = Some(m);
                }
            });

        if open_new_col_modal {
            self.open_new_collection_dialog(None);
        } else if let Some(cid) = open_col_icon_editor {
            self.open_edit_collection_dialog(&cid, CategoryModalView::IconLibrary);
        }
        let doc_filter = DocumentKind::dialog_filter_name(self.lang());
        if import_to_default {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter(doc_filter, SUPPORTED_EXTENSIONS)
                .pick_files()
            {
                for p in paths {
                    self.settings.ensure_in_library(p);
                }
            }
        }
        if let Some(id) = toggle_col_collapse {
            if !self.collapsed_collections.remove(&id) {
                self.collapsed_collections.insert(id);
            }
        }
        if let Some(id) = toggle_col_full {
            if !self.expanded_collections_full.remove(&id) {
                self.expanded_collections_full.insert(id);
            }
        }
        if let Some((p, alias)) = commit_file_alias {
            self.settings.set_file_alias(&p, alias);
            self.editing_file_alias = None;
        } else if cancel_file_alias {
            self.editing_file_alias = None;
        }
        if let Some(cid) = quick_add_col {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter(doc_filter, SUPPORTED_EXTENSIONS)
                .pick_files()
            {
                for p in paths {
                    self.settings.assign_file_to_collection(p, Some(&cid));
                }
            }
        }
        if let Some(req) = toggle_menu_req {
            self.library_menu = req;
        }
        if let Some(p) = open_file_req {
            self.library_hover_card = None;
            self.open_file_path(p);
        }

        // Delayed Plinth/Notion-style hover detail card next to the hovered sidebar book row
        let now_t = ui.ctx().input(|i| i.time);
        if self.library_menu.is_some()
            || self.has_blocking_overlay()
            || self.editing_file_alias.is_some()
        {
            self.library_hover_card = None;
        } else if let Some((hpath, hrect)) = hovered_file_row {
            let same = self
                .library_hover_card
                .as_ref()
                .is_some_and(|(p, _, _)| p == &hpath);
            if same {
                if let Some((_, ref mut r, _)) = self.library_hover_card {
                    *r = hrect;
                }
            } else {
                self.library_hover_card = Some((hpath, hrect, now_t));
            }
            if let Some((ref hp, hr, since)) = self.library_hover_card.clone() {
                if now_t - since >= 0.28 {
                    self.show_library_hover_card(ui.ctx(), pal, hp, hr);
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
        } else {
            self.library_hover_card = None;
        }
    }

    /// Quiet elevated hover card appearing right beside a hovered sidebar file row:
    /// shows full untruncated title + format tag on top, and reading progress + collection/folder/size below.
    fn show_library_hover_card(
        &self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        path: &PathBuf,
        row_rect: Rect,
    ) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let card_w = 276.0f32.min((screen.width() - row_rect.right() - 24.0).max(200.0));
        let px = (row_rect.right() + 12.0).clamp(8.0, (screen.right() - card_w - 10.0).max(8.0));
        let py = (row_rect.top() - 4.0)
            .clamp(TITLEBAR_HEIGHT + 8.0, (screen.bottom() - 126.0).max(TITLEBAR_HEIGHT + 8.0));

        let title = self.settings.display_label_for_path(path);
        let fmt_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("DOC")
            .to_ascii_uppercase();
        let doc_st = self.settings.get_doc_state(path);
        let (prog_frac, status_txt): (f32, String) = match doc_st {
            Some(ds) if ds.status == crate::settings::ReadingStatus::Finished => (
                1.0,
                if is_en { "Finished".into() } else { "已读完".into() },
            ),
            Some(ds) if ds.total_pages > 1 => {
                let frac = ((ds.page + 1) as f32 / ds.total_pages as f32).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round().clamp(1.0, 100.0) as i32;
                let s = if is_en {
                    format!("Page {} / {} ({pct}%)", ds.page + 1, ds.total_pages)
                } else {
                    format!("读至第 {} / {} 页 · {pct}%", ds.page + 1, ds.total_pages)
                };
                (frac, s)
            }
            Some(ds) if ds.status == crate::settings::ReadingStatus::ToRead => (
                0.0,
                if is_en { "Queued to read".into() } else { "待读".into() },
            ),
            _ => (
                0.0,
                if is_en { "Not started".into() } else { "尚未开始阅读".into() },
            ),
        };
        let open_note_cnt = self
            .tabs
            .iter()
            .find(|tb| {
                tb.meta
                    .as_ref()
                    .and_then(|m| m.path.as_ref())
                    .is_some_and(|p| p == path)
            })
            .map(|tb| tb.annotations.items.len());
        let col_name = self.settings.collection_for_path(path).map(|c| c.name.clone());
        let parent_dir = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let size_str = std::fs::metadata(path)
            .ok()
            .map(|m| format_file_size(m.len()));

        let mut meta_parts: Vec<String> = Vec::new();
        if let Some(c) = col_name.or(parent_dir)
            && !c.trim().is_empty()
        {
            meta_parts.push(c);
        }
        if let Some(sz) = size_str {
            meta_parts.push(sz);
        }
        if let Some(n) = open_note_cnt
            && n > 0
        {
            meta_parts.push(if is_en {
                format!("{n} notes")
            } else {
                format!("{n} 条批注")
            });
        }
        let meta_line = meta_parts.join("  ·  ");

        egui::Area::new(Id::new("tocoreader_lib_hover_card"))
            .order(Order::Tooltip)
            .interactable(false)
            .fixed_pos(Pos2::new(px.round(), py.round()))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        let inner_w = card_w - 28.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = 7.0;

                        // Header: full title (up to 2 lines) + subtle format badge
                        ui.horizontal_top(|ui| {
                            let badge_w = 38.0;
                            let title_w = (inner_w - badge_w - 8.0).max(100.0);
                            let mut job = egui::text::LayoutJob::default();
                            job.wrap = egui::text::TextWrapping {
                                max_width: title_w,
                                max_rows: 2,
                                ..Default::default()
                            };
                            job.append(
                                &title,
                                0.0,
                                egui::TextFormat {
                                    font_id: body(),
                                    color: pal.ink_primary,
                                    ..Default::default()
                                },
                            );
                            let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                            let (tr, _) = ui.allocate_exact_size(
                                Vec2::new(title_w, galley.size().y.max(18.0)),
                                Sense::hover(),
                            );
                            ui.painter().galley(tr.min, galley, pal.ink_primary);

                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                let (br, _) = ui.allocate_exact_size(
                                    Vec2::new(badge_w, 18.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(br, MICRO_RADIUS, pal.bg_subtle);
                                ui.painter().text(
                                    br.center(),
                                    Align2::CENTER_CENTER,
                                    &fmt_ext,
                                    FontId::proportional(10.0),
                                    pal.ink_muted,
                                );
                            });
                        });

                        hairline_h(ui, pal);

                        // Row 1: Reading progress + thin bar
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                            paint_icon(ui.painter(), ir, Icon::Reading, pal.ink_muted);
                            ui.label(
                                RichText::new(&status_txt)
                                    .font(tabular_caption())
                                    .color(pal.ink_secondary),
                            );
                        });
                        if prog_frac > 0.005 {
                            let (pr, _) = ui.allocate_exact_size(
                                Vec2::new(inner_w, 3.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(pr, 1.5, pal.bg_subtle);
                            let fw = (inner_w * prog_frac).clamp(4.0, inner_w);
                            ui.painter().rect_filled(
                                Rect::from_min_size(pr.min, Vec2::new(fw, 3.0)),
                                1.5,
                                if prog_frac >= 0.999 {
                                    AnnoColor::Sage.swatch()
                                } else {
                                    pal.brand_accent
                                },
                            );
                        }

                        // Row 2: Collection / folder, file size & note count
                        if !meta_line.is_empty() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                paint_icon(ui.painter(), ir, Icon::FolderOpen, pal.ink_muted);
                                let shown = truncate_to_width(
                                    ui.painter(),
                                    &meta_line,
                                    &caption(),
                                    (inner_w - 20.0).max(80.0),
                                );
                                ui.label(
                                    RichText::new(shown).font(caption()).color(pal.ink_muted),
                                );
                            });
                        }
                    });
            });
    }

    /// Folio-inspired New/Edit Category Modal (strictly faithful to `分类添加面板/index.html`):
    /// - 398px wide, generous 28px corner radius, 3 seamless in-place views:
    ///   1) Editor: Centered 50px colored emblem + 20px centered name input + 8 quick colors + 8×2 quick icons + `更多图标 ›` / `更多颜色 ›` + equal-width pill Cancel/Create buttons
    ///   2) Palette: 8×5 = 40 curated preset colors + custom `#RRGGBB` hex input & apply button
    ///   3) Icon Library: Search box + 5-group segmented switcher (常用/阅读/办公/标记/生活) + 4-column scrollable 80-icon grid
    pub(super) fn show_collection_dialog(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let Some(mut dlg) = self.collection_dialog.clone() else {
            return;
        };
        let screen = ctx.content_rect();
        let mut close_cancel = false;
        let mut commit_save = false;
        let mut delete_col_id: Option<String> = None;

        // Soft backdrop scrim
        egui::Area::new(Id::new("col_dialog_scrim"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    close_cancel = true;
                }
            });

        let is_edit = dlg.editing_id.is_some();
        let chosen_color = category_catalog::resolve_icon_paint(&dlg.paint, pal.dark);
        let modal_w = 398.0f32.min(screen.width() - 28.0);
        let modal_h = match dlg.view {
            CategoryModalView::Editor => 424.0,
            CategoryModalView::Palette => 332.0,
            CategoryModalView::IconLibrary => 438.0,
        };
        let pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - modal_h * 0.5).round().max(16.0),
        );

        let surface_bg = pal.bg_popover;
        let key_bg = if pal.dark {
            pal.bg_input
        } else {
            Color32::from_gray(247)
        };
        let cancel_bg = if pal.dark {
            pal.bg_input
        } else {
            Color32::from_gray(245)
        };
        let action_bg = pal.brand_accent;
        let danger_fg = if pal.dark {
            Color32::from_rgb(242, 102, 108)
        } else {
            Color32::from_rgb(208, 56, 64)
        };

        // Check duplicate category name
        let trimmed_name = dlg.name.trim().to_owned();
        let is_duplicate = !trimmed_name.is_empty()
            && self.settings.collections.iter().any(|c| {
                dlg.editing_id.as_deref() != Some(c.id.as_str())
                    && c.name.eq_ignore_ascii_case(&trimmed_name)
            });

        egui::Area::new(Id::new("col_dialog_card"))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(surface_bg)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(20))
                    .show(ui, |ui| {
                        let inner_w = modal_w - 40.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);

                        match dlg.view {
                            CategoryModalView::Editor => {
                                // 1) Unified header row: title on left, quiet [Folder minus 移除分类] on right (edit mode only)
                                //    so the body & bottom action footer remain 100% identical between Create and Edit!
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if is_edit { t.edit_category } else { t.new_category })
                                            .font(heading(17.5))
                                            .color(pal.ink_primary),
                                    );
                                    if let Some(ref cid) = dlg.editing_id {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let del_tw = ui
                                                .painter()
                                                .layout_no_wrap(
                                                    t.delete_category.to_owned(),
                                                    caption(),
                                                    pal.ink_muted,
                                                )
                                                .size()
                                                .x;
                                            let del_w = (del_tw + 38.0).ceil().max(76.0);
                                            let (del_r, dresp) = ui.allocate_exact_size(
                                                Vec2::new(del_w, 28.0),
                                                Sense::click(),
                                            );
                                            let dhov = ui.ctx().animate_bool_with_time(
                                                Id::new("fc_del_hdr_hov"),
                                                dresp.hovered(),
                                                0.10,
                                            );
                                            if dhov > 0.01 {
                                                ui.painter().rect_filled(
                                                    del_r,
                                                    PILL_RADIUS,
                                                    Color32::from_rgba_unmultiplied(
                                                        220,
                                                        66,
                                                        74,
                                                        (20.0 * dhov) as u8,
                                                    ),
                                                );
                                            }
                                            let dcol = lerp_color(pal.ink_muted, danger_fg, 0.45 + dhov * 0.55);
                                            paint_icon(
                                                ui.painter(),
                                                Rect::from_center_size(
                                                    Pos2::new(del_r.left() + 15.0, del_r.center().y),
                                                    Vec2::splat(14.0),
                                                ),
                                                Icon::RemoveCategory,
                                                dcol,
                                            );
                                            ui.painter().text(
                                                Pos2::new(del_r.left() + 27.0, del_r.center().y),
                                                Align2::LEFT_CENTER,
                                                t.delete_category,
                                                caption(),
                                                dcol,
                                            );
                                            if dresp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                delete_col_id = Some(cid.clone());
                                            }
                                        });
                                    }
                                });

                                ui.add_space(12.0);

                                // 2) Centered Identity: 50×50 large emblem (click -> Icon Library) + centered 20px name field
                                ui.vertical_centered(|ui| {
                                    let (emb_r, emb_resp) = ui.allocate_exact_size(
                                        Vec2::splat(52.0),
                                        Sense::click(),
                                    );
                                    let emb_hov = ui.ctx().animate_bool_with_time(
                                        Id::new("fc_emblem_hov"),
                                        emb_resp.hovered(),
                                        0.10,
                                    );
                                    if emb_hov > 0.01 {
                                        ui.painter().rect_filled(
                                            emb_r,
                                            POPOVER_ITEM_RADIUS,
                                            with_alpha_factor(pal.hover_gray, emb_hov),
                                        );
                                    }
                                    paint_category_icon(
                                        ui.painter(),
                                        Rect::from_center_size(emb_r.center(), Vec2::splat(40.0)),
                                        &dlg.icon_key,
                                        1.85,
                                        chosen_color,
                                    );
                                    if emb_resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(t.change_icon_tip)
                                        .clicked()
                                    {
                                        dlg.view = CategoryModalView::IconLibrary;
                                    }

                                    ui.add_space(6.0);

                                    let name_w = inner_w - 8.0;
                                    let (nr, n_hov_resp) = ui.allocate_exact_size(
                                        Vec2::new(name_w, 40.0),
                                        Sense::hover(),
                                    );
                                    let inp_id = Id::new("col_dlg_name_inp");
                                    let focused = ui.ctx().memory(|m| m.has_focus(inp_id));
                                    if dlg.name.is_empty() || focused || n_hov_resp.hovered() {
                                        ui.painter().rect_filled(
                                            nr,
                                            POPOVER_ITEM_RADIUS,
                                            key_bg,
                                        );
                                    }
                                    ui.painter().rect_stroke(
                                        nr,
                                        POPOVER_ITEM_RADIUS,
                                        Stroke::new(
                                            1.0,
                                            if focused {
                                                with_alpha_factor(pal.brand_accent, 0.42)
                                            } else {
                                                pal.line_hair
                                            },
                                        ),
                                        StrokeKind::Inside,
                                    );
                                    let edit_r = nr.shrink2(Vec2::new(10.0, 6.0));
                                    if dlg.name.is_empty() {
                                        ui.painter().text(
                                            nr.center(),
                                            Align2::CENTER_CENTER,
                                            t.category_name_hint,
                                            FontId::proportional(18.0),
                                            pal.ink_muted,
                                        );
                                    }
                                    let edit = ui
                                        .scope_builder(
                                            egui::UiBuilder::new()
                                                .max_rect(edit_r)
                                                .layout(Layout::left_to_right(Align::Center)),
                                            |ui| {
                                                ui.add_sized(
                                                    edit_r.size(),
                                                    TextEdit::singleline(&mut dlg.name)
                                                        .id(inp_id)
                                                        .desired_width(edit_r.width())
                                                        .frame(Frame::NONE)
                                                        .margin(Margin::ZERO)
                                                        .horizontal_align(Align::Center)
                                                        .vertical_align(Align::Center)
                                                        .font(FontId::proportional(19.0))
                                                        .text_color(pal.ink_primary),
                                                )
                                            },
                                        )
                                        .inner;
                                    if dlg.focus_input {
                                        edit.request_focus();
                                        dlg.focus_input = false;
                                    }
                                    if ui.input(|i| i.key_pressed(Key::Enter))
                                        && !trimmed_name.is_empty()
                                        && !is_duplicate
                                    {
                                        commit_save = true;
                                    }
                                });

                                if is_duplicate {
                                    ui.add_space(4.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(t.duplicate_category_err)
                                                .font(caption())
                                                .color(danger_fg),
                                        );
                                    });
                                    ui.add_space(6.0);
                                } else {
                                    ui.add_space(12.0);
                                }

                                // 3) Quick Color Row (8 swatches across; custom/extra paint replaces slot 7)
                                let mut visible_paints: Vec<String> =
                                    (0..8).map(|i| i.to_string()).collect();
                                if !visible_paints.contains(&dlg.paint) {
                                    visible_paints[7] = dlg.paint.clone();
                                }
                                let cell_w = inner_w / 8.0;
                                let (crow, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 38.0),
                                    Sense::hover(),
                                );
                                for (idx, tok) in visible_paints.iter().enumerate() {
                                    let cx = crow.left() + cell_w * (idx as f32 + 0.5);
                                    let sr = Rect::from_center_size(
                                        Pos2::new(cx, crow.center().y),
                                        Vec2::new(cell_w, 38.0),
                                    );
                                    let resp = ui
                                        .interact(sr, Id::new(("fc_qc", idx)), Sense::click())
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(category_catalog::paint_label(tok, lang));
                                    let col = category_catalog::resolve_paint(tok, pal.dark);
                                    let active = &dlg.paint == tok;
                                    let hov = ui.ctx().animate_bool_with_time(
                                        Id::new(("fc_qc_h", idx)),
                                        resp.hovered(),
                                        0.10,
                                    );
                                    let p = ui.painter();
                                    if hov > 0.01 && !active {
                                        p.circle_filled(
                                            sr.center(),
                                            13.0,
                                            with_alpha_factor(col, 0.16 * hov),
                                        );
                                    }
                                    if active {
                                        p.circle_stroke(
                                            sr.center(),
                                            13.0,
                                            Stroke::new(1.5, with_alpha_factor(col, 0.72)),
                                        );
                                    }
                                    p.circle_filled(sr.center(), 9.5, col);
                                    if resp.clicked() {
                                        dlg.paint = tok.clone();
                                    }
                                }

                                ui.add_space(10.0);

                                // 4) Quick Icon Grid (8×2 = 16 icons from group 0; custom selection replaces slot 15)
                                let selected = category_catalog::find_icon(&dlg.icon_key);
                                let mut quick: [&category_catalog::CatIconDef; 16] =
                                    std::array::from_fn(|i| &category_catalog::ICONS[i]);
                                if !quick.iter().any(|icon| icon.key == selected.key) {
                                    quick[15] = selected;
                                }
                                for row_idx in 0..2 {
                                    let (irow, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 40.0),
                                        Sense::hover(),
                                    );
                                    for col_idx in 0..8 {
                                        let slot = row_idx * 8 + col_idx;
                                        let def = quick[slot];
                                        let key = def.key;
                                        let cx = irow.left() + cell_w * (col_idx as f32 + 0.5);
                                        let ir = Rect::from_center_size(
                                            Pos2::new(cx, irow.center().y),
                                            Vec2::splat(36.0),
                                        );
                                        let resp = ui
                                            .interact(ir, Id::new(("fc_qi", slot)), Sense::click())
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(def.label(lang));
                                        let active = selected.key == key;
                                        let hov = ui.ctx().animate_bool_with_time(
                                            Id::new(("fc_qi_h", slot)),
                                            resp.hovered() && !active,
                                            0.10,
                                        );
                                        if active {
                                            ui.painter().rect_filled(ir, CONTROL_RADIUS, pal.active_gray);
                                            ui.painter().rect_stroke(
                                                ir,
                                                CONTROL_RADIUS,
                                                Stroke::new(1.0, with_alpha_factor(chosen_color, 0.58)),
                                                StrokeKind::Inside,
                                            );
                                        } else if hov > 0.01 {
                                            ui.painter().rect_filled(
                                                ir,
                                                CONTROL_RADIUS,
                                                with_alpha_factor(pal.hover_gray, hov),
                                            );
                                        }
                                        let (stroke_w, tint) = if active {
                                            (2.0, chosen_color)
                                        } else {
                                            (1.85, lerp_color(pal.ink_secondary, pal.ink_primary, hov))
                                        };
                                        paint_category_icon_animated(
                                            ui.painter(),
                                            Rect::from_center_size(ir.center(), Vec2::splat(20.0)),
                                            resp.id.with(("category_icon", def.key)),
                                            def.key,
                                            stroke_w,
                                            IconVisualState {
                                                active,
                                                hovered: resp.hovered(),
                                                down: resp.is_pointer_button_down_on(),
                                                value: None,
                                            },
                                            tint,
                                        );
                                        if resp.clicked() {
                                            dlg.icon_key = key.to_owned();
                                            dlg.icon_group = def.group;
                                        }
                                    }
                                    if row_idx == 0 {
                                        ui.add_space(4.0);
                                    }
                                }

                                ui.add_space(10.0);

                                // 5) Subtle centered links (adaptive width for both ZH & EN)
                                let (lrow, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 32.0),
                                    Sense::hover(),
                                );
                                let link_font = FontId::proportional(13.0);
                                let lw0 = (ui
                                    .painter()
                                    .layout_no_wrap(t.more_icons.to_owned(), link_font.clone(), pal.ink_muted)
                                    .size()
                                    .x
                                    + 24.0)
                                    .ceil()
                                    .max(82.0);
                                let lw1 = (ui
                                    .painter()
                                    .layout_no_wrap(t.more_colors.to_owned(), link_font.clone(), pal.ink_muted)
                                    .size()
                                    .x
                                    + 24.0)
                                    .ceil()
                                    .max(82.0);
                                let gap = 20.0;
                                let total_lw = lw0 + gap + lw1;
                                let sx_l = (lrow.center().x - total_lw * 0.5).round();
                                let left_link = Rect::from_min_size(
                                    Pos2::new(sx_l, lrow.center().y - 14.0),
                                    Vec2::new(lw0, 28.0),
                                );
                                let right_link = Rect::from_min_size(
                                    Pos2::new(sx_l + lw0 + gap, lrow.center().y - 14.0),
                                    Vec2::new(lw1, 28.0),
                                );
                                for (idx, (lr, text, target_view)) in [
                                    (left_link, t.more_icons, CategoryModalView::IconLibrary),
                                    (right_link, t.more_colors, CategoryModalView::Palette),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    let resp = ui
                                        .interact(lr, Id::new(("fc_link", idx)), Sense::click())
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    let lhov = ui.ctx().animate_bool_with_time(
                                        Id::new(("fc_link_h", idx)),
                                        resp.hovered(),
                                        0.10,
                                    );
                                    let link_col = lerp_color(pal.ink_muted, pal.accent_ink, lhov);
                                    let lg = ui.painter().layout_no_wrap(
                                        text.to_owned(),
                                        link_font.clone(),
                                        link_col,
                                    );
                                    let pair_w = lg.size().x + 4.0 + 12.0;
                                    let px = (lr.center().x - pair_w * 0.5).round();
                                    let text_w = lg.size().x;
                                    ui.painter().galley(
                                        Pos2::new(px, lr.center().y - lg.size().y * 0.5),
                                        lg,
                                        link_col,
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            Pos2::new(px + text_w + 10.0, lr.center().y),
                                            Vec2::splat(12.0),
                                        ),
                                        Icon::ChevronRight,
                                        link_col,
                                    );
                                    if resp.clicked() {
                                        if target_view == CategoryModalView::Palette {
                                            dlg.hex_buf = if dlg.paint.starts_with('#') {
                                                dlg.paint.to_uppercase()
                                            } else {
                                                let pi = dlg
                                                    .paint
                                                    .parse::<usize>()
                                                    .unwrap_or(6)
                                                    .min(category_catalog::PALETTE.len() - 1);
                                                category_catalog::PALETTE[pi].hex(pal.dark)
                                            };
                                            dlg.hex_invalid = false;
                                        }
                                        dlg.view = target_view;
                                    }
                                }

                                ui.add_space(16.0);

                                // 6) Identical large-radius pill action footer for both Create & Edit modes:
                                //    [取消] bottom-left + [创建 / 保存] bottom-right (muted inactive blue when disabled)
                                let can_save = !trimmed_name.is_empty() && !is_duplicate;
                                let (arow, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 36.0),
                                    Sense::hover(),
                                );
                                let btn_radius = PILL_RADIUS;
                                let bw = 108.0;
                                let cancel_r = Rect::from_min_size(arow.min, Vec2::new(bw, 36.0));
                                let create_r = Rect::from_min_size(
                                    Pos2::new(arow.right() - bw, arow.top()),
                                    Vec2::new(bw, 36.0),
                                );

                                let cresp = ui
                                    .interact(cancel_r, Id::new("fc_cancel_btn"), Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                ui.painter().rect_filled(cancel_r, btn_radius, cancel_bg);
                                if cresp.hovered() {
                                    ui.painter()
                                        .rect_filled(cancel_r, btn_radius, pal.hover_gray);
                                }
                                ui.painter().text(
                                    cancel_r.center(),
                                    Align2::CENTER_CENTER,
                                    t.cancel,
                                    body(),
                                    pal.ink_primary,
                                );
                                if cresp.clicked() {
                                    close_cancel = true;
                                }

                                let sresp = ui.interact(
                                    create_r,
                                    Id::new("fc_create_btn"),
                                    if can_save { Sense::click() } else { Sense::hover() },
                                );
                                let (sbg, sfg) = if can_save {
                                    (action_bg, pal.on_accent)
                                } else {
                                    (pal.brand_accent_disabled_bg, pal.brand_accent_disabled_fg)
                                };
                                ui.painter().rect_filled(create_r, btn_radius, sbg);
                                if can_save && sresp.hovered() {
                                    ui.painter().rect_filled(
                                        create_r,
                                        btn_radius,
                                        Color32::from_white_alpha(18),
                                    );
                                }
                                let label = if is_edit { t.save } else { t.create };
                                let icon = if is_edit {
                                    Icon::Save
                                } else if dlg.pending_assign_file.is_some() {
                                    Icon::NewAndAssign
                                } else {
                                    Icon::NewCategory
                                };
                                let text_w = ui.painter().layout_no_wrap(label.into(), body(), sfg).size().x;
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        create_r.center() - Vec2::new(text_w * 0.5 + 3.0, 0.0),
                                        Vec2::splat(16.0),
                                    ),
                                    icon,
                                    sfg,
                                );
                                ui.painter().text(
                                    create_r.center() + Vec2::new(11.0, 0.0),
                                    Align2::CENTER_CENTER,
                                    label,
                                    body(),
                                    sfg,
                                );
                                if can_save
                                    && sresp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                {
                                    commit_save = true;
                                }
                            }
                            CategoryModalView::Palette => {
                                // Top bar: ← 返回 + "选择颜色"
                                let (top_r, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 32.0),
                                    Sense::hover(),
                                );
                                let back_r = Rect::from_center_size(
                                    Pos2::new(top_r.left() + 14.0, top_r.center().y),
                                    Vec2::splat(30.0),
                                );
                                let bresp = ui
                                    .interact(back_r, Id::new("fc_pal_back"), Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(t.back);
                                if bresp.hovered() {
                                    ui.painter().rect_filled(
                                        back_r,
                                        CONTROL_RADIUS,
                                        pal.hover_gray,
                                    );
                                }
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(back_r.center(), Vec2::splat(19.0)),
                                    Icon::Back,
                                    pal.ink_primary,
                                );
                                ui.painter().text(
                                    Pos2::new(top_r.left() + 36.0, top_r.center().y),
                                    Align2::LEFT_CENTER,
                                    t.choose_color,
                                    heading(17.0),
                                    pal.ink_primary,
                                );
                                if bresp.clicked() {
                                    dlg.view = CategoryModalView::Editor;
                                }

                                ui.add_space(12.0);

                                // 8×5 = 40 preset colors matrix
                                let cell_w = inner_w / 8.0;
                                for (r_idx, &row_start) in
                                    category_catalog::PALETTE_ROW_STARTS.iter().enumerate()
                                {
                                    let (row_r, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 40.0),
                                        Sense::hover(),
                                    );
                                    for c_idx in 0..8 {
                                        let pal_i = row_start + c_idx;
                                        let tok = pal_i.to_string();
                                        let def = category_catalog::PALETTE[pal_i];
                                        let col = def.color(pal.dark);
                                        let cx = row_r.left() + cell_w * (c_idx as f32 + 0.5);
                                        let sr = Rect::from_center_size(
                                            Pos2::new(cx, row_r.center().y),
                                            Vec2::new(cell_w, 40.0),
                                        );
                                        let resp = ui
                                            .interact(
                                                sr,
                                                Id::new(("fc_tone", r_idx, c_idx)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(def.label(lang));
                                        let active = dlg.paint == tok;
                                        let hov = ui.ctx().animate_bool_with_time(
                                            Id::new(("fc_tone_h", r_idx, c_idx)),
                                            resp.hovered(),
                                            0.10,
                                        );
                                        let p = ui.painter();
                                        if hov > 0.01 && !active {
                                            p.circle_filled(
                                                sr.center(),
                                                16.0,
                                                with_alpha_factor(col, 0.16 * hov),
                                            );
                                        }
                                        if active {
                                            p.circle_stroke(
                                                sr.center(),
                                                15.5,
                                                Stroke::new(1.5, with_alpha_factor(col, 0.78)),
                                            );
                                        }
                                        p.circle_filled(sr.center(), 12.2, col);
                                        if resp.clicked() {
                                            dlg.paint = tok;
                                            dlg.view = CategoryModalView::Editor;
                                        }
                                    }
                                }

                                ui.add_space(16.0);

                                // Custom hex row: label + hex box + "使用" pill
                                let (hrow, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 36.0),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    Pos2::new(hrow.left() + 4.0, hrow.center().y),
                                    Align2::LEFT_CENTER,
                                    t.custom_hex_label,
                                    body(),
                                    pal.ink_secondary,
                                );

                                let apply_w = 64.0;
                                let hex_w = 114.0;
                                let apply_r = Rect::from_min_size(
                                    Pos2::new(hrow.right() - apply_w, hrow.top() + 1.0),
                                    Vec2::new(apply_w, 34.0),
                                );
                                let hex_r = Rect::from_min_size(
                                    Pos2::new(apply_r.left() - 10.0 - hex_w, hrow.top()),
                                    Vec2::new(hex_w, 36.0),
                                );
                                ui.painter()
                                    .rect_filled(hex_r, POPOVER_ITEM_RADIUS, key_bg);
                                let parsed_hex = category_catalog::parse_hex_color(&dlg.hex_buf);
                                ui.painter().circle_filled(
                                    Pos2::new(hex_r.left() + 16.0, hex_r.center().y),
                                    7.5,
                                    parsed_hex.unwrap_or(Color32::TRANSPARENT),
                                );
                                ui.painter().circle_stroke(
                                    Pos2::new(hex_r.left() + 16.0, hex_r.center().y),
                                    7.5,
                                    Stroke::new(1.0, pal.line_hair),
                                );
                                let hex_edit_r = Rect::from_min_max(
                                    Pos2::new(hex_r.left() + 30.0, hex_r.top() + 6.0),
                                    Pos2::new(hex_r.right() - 8.0, hex_r.bottom() - 6.0),
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(hex_edit_r)
                                        .layout(Layout::left_to_right(Align::Center)),
                                    |ui| {
                                        ui.add_sized(
                                            hex_edit_r.size(),
                                            TextEdit::singleline(&mut dlg.hex_buf)
                                                .id_salt("fc_hex_input")
                                                .char_limit(7)
                                                .frame(Frame::NONE)
                                                .margin(Margin::ZERO)
                                                .vertical_align(Align::Center)
                                                .font(FontId::monospace(13.0))
                                                .text_color(pal.ink_primary)
                                                .hint_text("#368FF5"),
                                        )
                                    },
                                );
                                dlg.hex_invalid =
                                    !dlg.hex_buf.trim().is_empty() && parsed_hex.is_none();

                                let aresp = ui.interact(
                                    apply_r,
                                    Id::new("fc_hex_apply"),
                                    if parsed_hex.is_some() {
                                        Sense::click()
                                    } else {
                                        Sense::hover()
                                    },
                                );
                                let (abg, afg) = if parsed_hex.is_some() {
                                    (action_bg, pal.on_accent)
                                } else {
                                    (pal.brand_accent_disabled_bg, pal.brand_accent_disabled_fg)
                                };
                                ui.painter()
                                    .rect_filled(apply_r, PILL_RADIUS, abg);
                                ui.painter().text(
                                    apply_r.center(),
                                    Align2::CENTER_CENTER,
                                    t.apply,
                                    body(),
                                    afg,
                                );
                                if parsed_hex.is_some()
                                    && aresp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                {
                                    let raw = dlg.hex_buf.trim().trim_start_matches('#');
                                    dlg.paint = format!("#{}", raw.to_uppercase());
                                    dlg.view = CategoryModalView::Editor;
                                }

                                if dlg.hex_invalid {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(t.hex_invalid_hint)
                                            .font(caption())
                                            .color(danger_fg),
                                    );
                                }
                            }
                            CategoryModalView::IconLibrary => {
                                let (top_r, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 32.0),
                                    Sense::hover(),
                                );
                                let back_r = Rect::from_center_size(
                                    Pos2::new(top_r.left() + 14.0, top_r.center().y),
                                    Vec2::splat(30.0),
                                );
                                let bresp = ui
                                    .interact(back_r, Id::new("fc_lib_back"), Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(t.back);
                                if bresp.hovered() {
                                    ui.painter().rect_filled(
                                        back_r,
                                        CONTROL_RADIUS,
                                        pal.hover_gray,
                                    );
                                }
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(back_r.center(), Vec2::splat(19.0)),
                                    Icon::Back,
                                    pal.ink_primary,
                                );
                                ui.painter().text(
                                    Pos2::new(top_r.left() + 36.0, top_r.center().y),
                                    Align2::LEFT_CENTER,
                                    t.choose_icon,
                                    heading(17.0),
                                    pal.ink_primary,
                                );
                                if bresp.clicked() {
                                    dlg.view = CategoryModalView::Editor;
                                }

                                ui.add_space(12.0);

                                // Search box
                                let (sr, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 40.0),
                                    Sense::hover(),
                                );
                                ui.painter()
                                    .rect_filled(sr, POPOVER_ITEM_RADIUS, key_bg);
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(sr.left() + 18.0, sr.center().y),
                                        Vec2::splat(16.0),
                                    ),
                                    Icon::Search,
                                    pal.ink_muted,
                                );
                                let clear_reserve = if dlg.icon_search.is_empty() { 10.0 } else { 32.0 };
                                let s_edit_r = Rect::from_min_max(
                                    Pos2::new(sr.left() + 34.0, sr.top() + 6.0),
                                    Pos2::new(sr.right() - clear_reserve, sr.bottom() - 6.0),
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(s_edit_r)
                                        .layout(Layout::left_to_right(Align::Center)),
                                    |ui| {
                                        ui.add_sized(
                                            s_edit_r.size(),
                                            TextEdit::singleline(&mut dlg.icon_search)
                                                .id_salt("fc_icon_search")
                                                .frame(Frame::NONE)
                                                .margin(Margin::ZERO)
                                                .vertical_align(Align::Center)
                                                .font(body())
                                                .text_color(pal.ink_primary)
                                                .hint_text(
                                                    RichText::new(t.search_icon_hint)
                                                        .font(body())
                                                        .color(pal.ink_muted),
                                                ),
                                        )
                                    },
                                );
                                if !dlg.icon_search.is_empty() {
                                    let cr = Rect::from_center_size(
                                        Pos2::new(sr.right() - 16.0, sr.center().y),
                                        Vec2::splat(22.0),
                                    );
                                    let cresp = ui
                                        .interact(cr, Id::new("fc_icon_clear"), Sense::click())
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
                                        dlg.icon_search.clear();
                                    }
                                }

                                ui.add_space(12.0);

                                // 5-group segmented control (hidden while searching)
                                let q = dlg.icon_search.trim().to_lowercase();
                                if q.is_empty() {
                                    let (gr, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 34.0),
                                        Sense::hover(),
                                    );
                                    ui.painter()
                                        .rect_filled(gr, CONTROL_RADIUS, key_bg);
                                    let groups = category_catalog::ICON_GROUPS_ZH.len();
                                    let seg_w = (inner_w - 6.0) / groups as f32;
                                    let seg_active_bg = if pal.dark {
                                        Color32::from_gray(72)
                                    } else {
                                        Color32::WHITE
                                    };
                                    for gi in 0..groups {
                                        let gname = category_catalog::icon_group_label(gi, lang);
                                        let tr = Rect::from_min_size(
                                            Pos2::new(gr.left() + 3.0 + gi as f32 * seg_w, gr.top() + 3.0),
                                            Vec2::new(seg_w, 28.0),
                                        );
                                        let active = dlg.icon_group == gi;
                                        let resp = ui
                                            .interact(tr, Id::new(("fc_grp", gi)), Sense::click())
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if active {
                                            ui.painter().rect_filled(
                                                tr,
                                                CONTROL_RADIUS,
                                                seg_active_bg,
                                            );
                                        }
                                        let gfont = FontId::proportional(if lang == ResolvedLang::EnUs { 11.5 } else { 13.0 });
                                        ui.painter().text(
                                            tr.center(),
                                            Align2::CENTER_CENTER,
                                            gname,
                                            gfont,
                                            if active || resp.hovered() {
                                                pal.ink_primary
                                            } else {
                                                pal.ink_secondary
                                            },
                                        );
                                        if resp.clicked() {
                                            dlg.icon_group = gi;
                                        }
                                    }
                                    ui.add_space(10.0);
                                }

                                // Filtered icon list (4 columns, icon + localized label)
                                let matching: Vec<&category_catalog::CatIconDef> =
                                    category_catalog::ICONS
                                        .iter()
                                        .filter(|i| {
                                            if q.is_empty() {
                                                i.group == dlg.icon_group
                                            } else {
                                                i.matches_query(&q)
                                            }
                                        })
                                        .collect();

                                ScrollArea::vertical()
                                    .id_salt(("fc_icon_lib_scroll", dlg.icon_group, q.is_empty()))
                                    .max_height(260.0)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if matching.is_empty() {
                                            ui.add_space(48.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(t.no_matching_icons)
                                                        .font(body())
                                                        .color(pal.ink_muted),
                                                );
                                            });
                                            return;
                                        }
                                        let gap = 6.0;
                                        let col_w = ((inner_w - gap * 3.0) / 4.0).floor();
                                        for (ri, chunk) in matching.chunks(4).enumerate() {
                                            let (row_r, _) = ui.allocate_exact_size(
                                                Vec2::new(inner_w, 46.0),
                                                Sense::hover(),
                                            );
                                            for (ci, def) in chunk.iter().enumerate() {
                                                let ir = Rect::from_min_size(
                                                    Pos2::new(
                                                        row_r.left() + ci as f32 * (col_w + gap),
                                                        row_r.top(),
                                                    ),
                                                    Vec2::new(col_w, 44.0),
                                                );
                                                let active = dlg.icon_key == def.key;
                                                let resp = ui
                                                    .interact(
                                                        ir,
                                                        Id::new(("fc_li", ri, ci, def.key)),
                                                        Sense::click(),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                let hov = ui.ctx().animate_bool_with_time(
                                                    Id::new(("fc_li_h", def.key)),
                                                    resp.hovered() && !active,
                                                    0.09,
                                                );
                                                if active {
                                                    ui.painter().rect_filled(
                                                        ir,
                                                        CONTROL_RADIUS,
                                                        pal.active_gray,
                                                    );
                                                } else if hov > 0.01 {
                                                    ui.painter().rect_filled(
                                                        ir,
                                                        CONTROL_RADIUS,
                                                        with_alpha_factor(pal.hover_gray, hov),
                                                    );
                                                }
                                                let (sw, itint) = if active {
                                                    (2.0, chosen_color)
                                                } else {
                                                    (
                                                        1.85,
                                                        lerp_color(
                                                            pal.ink_secondary,
                                                            pal.ink_primary,
                                                            hov,
                                                        ),
                                                    )
                                                };
                                                paint_category_icon_animated(
                                                    ui.painter(),
                                                    Rect::from_center_size(
                                                        Pos2::new(ir.left() + 19.0, ir.center().y),
                                                        Vec2::splat(18.0),
                                                    ),
                                                    resp.id.with(("category_icon", def.key)),
                                                    def.key,
                                                    sw,
                                                    IconVisualState {
                                                        active,
                                                        hovered: resp.hovered(),
                                                        down: resp.is_pointer_button_down_on(),
                                                        value: None,
                                                    },
                                                    itint,
                                                );
                                                let lbl_font = FontId::proportional(if lang == ResolvedLang::EnUs { 11.5 } else { 13.0 });
                                                let lbl_disp = truncate_to_width(
                                                    ui.painter(),
                                                    def.label(lang),
                                                    &lbl_font,
                                                    (ir.width() - 38.0).max(20.0),
                                                );
                                                ui.painter().text(
                                                    Pos2::new(ir.left() + 34.0, ir.center().y),
                                                    Align2::LEFT_CENTER,
                                                    lbl_disp,
                                                    lbl_font,
                                                    if active || resp.hovered() {
                                                        pal.ink_primary
                                                    } else {
                                                        pal.ink_secondary
                                                    },
                                                );
                                                if resp.clicked() {
                                                    dlg.icon_key = def.key.to_owned();
                                                    dlg.icon_group = def.group;
                                                    dlg.icon_search.clear();
                                                    dlg.view = CategoryModalView::Editor;
                                                }
                                            }
                                            ui.add_space(4.0);
                                        }
                                    });
                            }
                        }
                    });
            });

        if let Some(cid) = delete_col_id {
            self.settings.remove_collection(&cid);
            self.collection_dialog = None;
        } else if commit_save {
            if let Some(cid) = dlg.editing_id {
                self.settings
                    .update_collection_v2(&cid, dlg.name, dlg.icon_key, dlg.paint);
            } else {
                let cid = self
                    .settings
                    .add_collection_v2(dlg.name, dlg.icon_key, dlg.paint);
                if let Some(p) = dlg.pending_assign_file {
                    self.settings.assign_file_to_collection(p, Some(&cid));
                }
                let now_t = ctx.input(|i| i.time);
                self.created_col_cue = Some((cid, now_t + 1.4));
                if !self.sidebar_open {
                    self.sidebar_cue_until = now_t + 1.2;
                }
                ctx.request_repaint();
            }
            self.collection_dialog = None;
        } else if close_cancel {
            self.collection_dialog = None;
        } else {
            self.collection_dialog = Some(dlg);
        }
    }

    pub(super) fn show_library_menu(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let Some(menu) = self.library_menu.clone() else {
            return;
        };
        let screen = ctx.content_rect();
        let mut close = false;
        let mut next_menu: Option<LibraryMenuKind> = None;
        let mut sub_anchor: Option<Pos2> = None;
        let mut active_file_sub = FileMenuSubmenu::None;

        let menu_w = if is_en { 236.0 } else { 200.0 };
        let (base_pos, trigger_rect) = match &menu {
            LibraryMenuKind::Collection { pos, trigger, .. }
            | LibraryMenuKind::File { pos, trigger, .. }
            | LibraryMenuKind::RecentCard { pos, trigger, .. } => (*pos, *trigger),
        };
        let pos = Pos2::new(
            base_pos.x.clamp(8.0, (screen.right() - menu_w - 8.0).max(8.0)),
            base_pos
                .y
                .clamp(TITLEBAR_HEIGHT + 4.0, (screen.bottom() - 250.0).max(TITLEBAR_HEIGHT + 4.0)),
        );

        let main_resp = egui::Area::new(Id::new("tocoreader_lib_menu"))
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
                        ui.set_width(menu_w - 16.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                        match &menu {
                            LibraryMenuKind::Collection { col_id, .. } => {
                                let col_opt = self
                                    .settings
                                    .collections
                                    .iter()
                                    .find(|c| &c.id == col_id)
                                    .cloned();
                                let Some(col) = col_opt else {
                                    close = true;
                                    return;
                                };
                                let cur_doc_path = self
                                    .current_tab()
                                    .and_then(|t| t.meta.as_ref())
                                    .and_then(|m| m.path.clone());

                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::pin_action(col.pinned),
                                    if col.pinned { t.unpin_category } else { t.pin_category },
                                    "",
                                ) {
                                    self.settings.toggle_pin_collection(col_id);
                                    close = true;
                                }
                                if menu_row(ui, pal, Icon::EditCategory, t.edit_category, "") {
                                    self.open_edit_collection_dialog(
                                        &col.id,
                                        CategoryModalView::Editor,
                                    );
                                    close = true;
                                }
                                hairline_h(ui, pal);
                                if let Some(p) = cur_doc_path
                                    && !col.files.contains(&p)
                                    && menu_row(ui, pal, Icon::Categorize, t.add_current_doc, "")
                                {
                                    self.settings.assign_file_to_collection(p, Some(col_id));
                                    close = true;
                                }
                                if menu_row(ui, pal, Icon::ImportPdf, t.add_local_pdfs, "") {
                                    let doc_filter = DocumentKind::dialog_filter_name(self.lang());
                                    if let Some(paths) = rfd::FileDialog::new()
                                        .add_filter(doc_filter, SUPPORTED_EXTENSIONS)
                                        .pick_files()
                                    {
                                        for p in paths {
                                            self.settings
                                                .assign_file_to_collection(p, Some(col_id));
                                        }
                                    }
                                    close = true;
                                }
                                hairline_h(ui, pal);
                                if menu_row_danger(ui, pal, Icon::RemoveCategory, t.delete_category) {
                                    self.settings.remove_collection(col_id);
                                    close = true;
                                }
                            }
                            LibraryMenuKind::File {
                                path,
                                pos: mpos,
                                trigger,
                                submenu,
                            } => {
                                let is_pinned = self.settings.is_file_pinned(path);
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::pin_action(is_pinned),
                                    if is_pinned { t.unpin_doc } else { t.pin_doc },
                                    "",
                                ) {
                                    self.settings.toggle_pin_file(path.clone());
                                    close = true;
                                }
                                if menu_row(ui, pal, Icon::Rename, t.rename, "") {
                                    self.editing_file_alias = Some(path.clone());
                                    self.editing_file_alias_buf =
                                        self.settings.display_label_for_path(path);
                                    close = true;
                                }

                                // 1) Move to Category ▸ (reuses shared `menu_row_submenu` single source of truth)
                                let move_open = *submenu == FileMenuSubmenu::MoveToCategory;
                                let mresp = menu_row_submenu(
                                    ui,
                                    pal,
                                    Icon::Categorize,
                                    t.move_to_category,
                                    move_open,
                                );
                                if mresp.hovered() || mresp.clicked() {
                                    next_menu = Some(LibraryMenuKind::File {
                                        path: path.clone(),
                                        pos: *mpos,
                                        trigger: *trigger,
                                        submenu: FileMenuSubmenu::MoveToCategory,
                                    });
                                }
                                if move_open || mresp.hovered() {
                                    sub_anchor = Some(Pos2::new(
                                        pos.x + menu_w + 6.0,
                                        mresp.rect.top() - 8.0,
                                    ));
                                    active_file_sub = FileMenuSubmenu::MoveToCategory;
                                }

                                // 2) Reading Status ▸ (isomorphic submenu row using `menu_row_submenu`)
                                let status_open = *submenu == FileMenuSubmenu::ReadingStatus;
                                let sresp = menu_row_submenu(
                                    ui,
                                    pal,
                                    Icon::Bookmark,
                                    if is_en { "Reading Status" } else { "阅读状态" },
                                    status_open,
                                );
                                if sresp.hovered() || sresp.clicked() {
                                    next_menu = Some(LibraryMenuKind::File {
                                        path: path.clone(),
                                        pos: *mpos,
                                        trigger: *trigger,
                                        submenu: FileMenuSubmenu::ReadingStatus,
                                    });
                                }
                                if status_open || sresp.hovered() {
                                    sub_anchor = Some(Pos2::new(
                                        pos.x + menu_w + 6.0,
                                        sresp.rect.top() - 8.0,
                                    ));
                                    active_file_sub = FileMenuSubmenu::ReadingStatus;
                                }

                                hairline_h(ui, pal);
                                // Only offer "Open in Split View" when the user actually has an open main document!
                                let has_main_doc = self.current_tab().is_some_and(|tb| {
                                    !tb.is_blank && !tb.is_recent && !tb.is_note_wall && tb.meta.is_some()
                                });
                                if has_main_doc
                                    && menu_row(ui, pal, Icon::SplitView, t.open_in_split, "")
                                {
                                    self.open_file_in_split(path.clone());
                                    close = true;
                                }
                                if menu_row(ui, pal, Icon::FolderOpen, t.reveal_in_explorer, "") {
                                    if let Err(e) = reveal_in_explorer(path) {
                                        self.show_toast(ctx, e);
                                    }
                                    close = true;
                                }
                                hairline_h(ui, pal);
                                if menu_row_danger(ui, pal, Icon::RemoveLibrary, t.remove_from_library) {
                                    self.settings.remove_from_library(path);
                                    close = true;
                                }
                            }
                            LibraryMenuKind::RecentCard {
                                path,
                                pos: mpos,
                                trigger,
                                show_move_submenu,
                            } => {
                                let (mr, mresp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 34.0),
                                    Sense::click(),
                                );
                                let mhov = ui.ctx().animate_bool_with_time(
                                    Id::new("recent_move_row_hov"),
                                    mresp.hovered() || *show_move_submenu,
                                    0.09,
                                );
                                if mhov > 0.01 {
                                    ui.painter().rect_filled(
                                        mr,
                                        POPOVER_ITEM_RADIUS,
                                        with_alpha_factor(pal.hover_gray, mhov),
                                    );
                                }
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(mr.left() + 16.0, mr.center().y),
                                        Vec2::splat(16.0),
                                    ),
                                    Icon::Categorize,
                                    lerp_color(pal.ink_secondary, pal.ink_primary, mhov),
                                );
                                ui.painter().text(
                                    Pos2::new(mr.left() + 38.0, mr.center().y),
                                    Align2::LEFT_CENTER,
                                    t.categorize_to,
                                    body(),
                                    pal.ink_primary,
                                );
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(mr.right() - 12.0, mr.center().y),
                                        Vec2::splat(12.0),
                                    ),
                                    Icon::ChevronRight,
                                    pal.ink_muted,
                                );
                                if mresp.hovered() || mresp.clicked() {
                                    next_menu = Some(LibraryMenuKind::RecentCard {
                                        path: path.clone(),
                                        pos: *mpos,
                                        trigger: *trigger,
                                        show_move_submenu: true,
                                    });
                                }
                                if *show_move_submenu || mresp.hovered() {
                                    sub_anchor =
                                        Some(Pos2::new(pos.x + menu_w + 6.0, mr.top() - 8.0));
                                }

                                let is_pinned = self.settings.is_file_pinned(path);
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
                                    close = true;
                                }

                                let in_any = self.settings.collection_for_path(path).is_some()
                                    || is_pinned
                                    || self.settings.library_default_files.contains(path);
                                if !in_any
                                    && menu_row(ui, pal, Icon::AddLibrary, t.add_to_library, "")
                                {
                                    self.settings.ensure_in_library(path.clone());
                                    close = true;
                                }

                                hairline_h(ui, pal);
                                if menu_row(ui, pal, Icon::FolderOpen, t.reveal_in_explorer, "") {
                                    if let Err(e) = reveal_in_explorer(path) {
                                        self.show_toast(ctx, e);
                                    }
                                    close = true;
                                }
                                if menu_row_danger(ui, pal, Icon::RemoveRecent, t.remove_from_recent) {
                                    self.settings.remove_recent(path);
                                    close = true;
                                }
                            }
                        }
                    });
            });

        // Submenu (Move to Category OR Reading Status)
        let mut sub_rect: Option<Rect> = None;
        let move_path = match &menu {
            LibraryMenuKind::File { path, .. } => Some(path.clone()),
            LibraryMenuKind::RecentCard { path, .. } => {
                active_file_sub = FileMenuSubmenu::MoveToCategory;
                Some(path.clone())
            }
            _ => None,
        };
        if let (Some(path), Some(spos)) = (move_path.as_ref(), sub_anchor)
            && active_file_sub == FileMenuSubmenu::ReadingStatus
        {
            let sub_w = if is_en { 172.0 } else { 148.0 };
            let clamped = Pos2::new(
                spos.x.clamp(8.0, (screen.right() - sub_w - 8.0).max(8.0)),
                spos.y.clamp(TITLEBAR_HEIGHT + 4.0, (screen.bottom() - 160.0).max(TITLEBAR_HEIGHT + 4.0)),
            );
            let cur_st = self
                .settings
                .get_doc_state(path)
                .map_or(crate::settings::ReadingStatus::None, |d| d.status);
            let sresp = egui::Area::new(Id::new("tocoreader_lib_status_submenu"))
                .order(Order::Tooltip)
                .fixed_pos(clamped)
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
                            for st in [
                                crate::settings::ReadingStatus::ToRead,
                                crate::settings::ReadingStatus::Reading,
                                crate::settings::ReadingStatus::Finished,
                            ] {
                                let active = cur_st == st;
                                if menu_row_option(ui, pal, None, st.label_for(lang), active) {
                                    let next = if active {
                                        crate::settings::ReadingStatus::None
                                    } else {
                                        st
                                    };
                                    self.settings.set_doc_status(path, next);
                                    close = true;
                                }
                            }
                            if cur_st != crate::settings::ReadingStatus::None {
                                hairline_h(ui, pal);
                                if menu_row_option(
                                    ui,
                                    pal,
                                    None,
                                    if is_en { "Clear Status" } else { "清除状态" },
                                    false,
                                ) {
                                    self.settings
                                        .set_doc_status(path, crate::settings::ReadingStatus::None);
                                    close = true;
                                }
                            }
                        });
                });
            sub_rect = Some(sresp.response.rect);
        } else if let (Some(path), Some(spos)) = (move_path, sub_anchor) {
            let sub_w = if is_en { 232.0 } else { 196.0 };
            let clamped = Pos2::new(
                spos.x.clamp(8.0, (screen.right() - sub_w - 8.0).max(8.0)),
                spos.y.clamp(TITLEBAR_HEIGHT + 4.0, (screen.bottom() - 180.0).max(TITLEBAR_HEIGHT + 4.0)),
            );
            let cols = self.settings.collections.clone();
            let in_any_col = cols.iter().any(|c| c.files.contains(&path));
            let sresp = egui::Area::new(Id::new("tocoreader_lib_submenu"))
                .order(Order::Tooltip)
                .fixed_pos(clamped)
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
                                    close = true;
                                }
                            }
                            if !cols.is_empty() {
                                hairline_h(ui, pal);
                            }
                            if menu_row(ui, pal, Icon::NewAndAssign, t.new_category_and_assign, "") {
                                self.open_new_collection_dialog(Some(path.clone()));
                                close = true;
                            }
                            if in_any_col
                                && menu_row(ui, pal, Icon::Uncategorize, t.move_to_uncategorized, "")
                            {
                                self.settings.assign_file_to_collection(path.clone(), None);
                                close = true;
                            }
                        });
                });
            sub_rect = Some(sresp.response.rect);
        }

        if close {
            self.library_menu = None;
        } else {
            if let Some(nm) = next_menu {
                self.library_menu = Some(nm);
            }
            if ctx.input(|i| i.pointer.any_pressed()) {
                let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                let in_main = main_resp.response.rect.contains(ptr);
                let in_sub = sub_rect.is_some_and(|r| r.contains(ptr));
                let in_trig = trigger_rect.contains(ptr);
                if !in_main && !in_sub && !in_trig {
                    self.library_menu = None;
                }
            }
        }
    }
}
