//! Cross-document Sticky-Note Wall (`便签墙` / `Note Wall`) — sidebar panel + full-canvas masonry view.
//!
//! 100% reuses `sticky_notes.rs` so every card mirrors the user's chosen paper shape, pattern,
//! fastener, embellishment, and Light Washi / Dark Black Cardstock tones, while adhering strictly
//! to `theme.rs` tokens (`MODAL_RADIUS`, `CONTROL_RADIUS`, `0.75px line_hair`).

use super::*;
use crate::card_export::{render_excerpt_card_rgba, unpremultiply_rgba, ExcerptCardSpec};
use crate::sys_integration::save_rgba_as_png;

#[derive(Clone, Debug)]
pub(super) struct CrossDocNoteEntry {
    pub path: Option<PathBuf>,
    pub open_tab_idx: Option<usize>,
    pub doc_title: String,
    pub page: usize,
    pub y_norm: f32,
    pub anno_id: u64,
    pub color: AnnoColor,
    pub quote: String,
    pub note: String,
    pub tags: Vec<String>,
    pub images: Vec<String>,
}

fn collect_notes_from_store(
    entries: &mut Vec<CrossDocNoteEntry>,
    store: &AnnotationStore,
    path: Option<PathBuf>,
    open_tab_idx: Option<usize>,
    doc_title: String,
) {
    for a in &store.items {
        let (quote, note) = match &a.kind {
            AnnotationKind::Note { content, .. } => (String::new(), content.clone()),
            AnnotationKind::FreeText { .. } | AnnotationKind::Signature { .. } => continue,
            AnnotationKind::Highlight { text, .. }
            | AnnotationKind::Underline { text, .. }
            | AnnotationKind::Strikeout { text, .. } => (text.clone(), a.comment.clone()),
            _ => (String::new(), a.comment.clone()),
        };
        if note.trim().is_empty() && a.tags.is_empty() && a.images.is_empty() {
            continue;
        }
        let anchor = a.anchor_norm();
        entries.push(CrossDocNoteEntry {
            path: path.clone(),
            open_tab_idx,
            doc_title: doc_title.clone(),
            page: a.page,
            y_norm: anchor[1],
            anno_id: a.id,
            color: a.color,
            quote,
            note,
            tags: a.tags.clone(),
            images: a.images.clone(),
        });
    }
}

impl TocoReaderApp {
    /// Cached cross-document note index: eliminates 60fps synchronous disk reads & JSON parsing.
    /// Open tabs refresh instantly when `annotations.revision` changes; disk sidecars re-parse ONLY
    /// when a sidecar's `mtime` changes (checked at most once every 2.0s or on explicit invalidation).
    pub(super) fn collect_cross_doc_notes(&mut self, now: f64) -> Vec<CrossDocNoteEntry> {
        let open_sig: Vec<(usize, u64, u64)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_blank && !t.is_note_wall)
            .map(|(i, t)| (i, t.doc_id, t.annotations.revision))
            .collect();
        let open_changed = open_sig != self.note_wall_cache.open_tabs_sig;
        let check_disk = self.note_wall_cache.dirty
            || open_changed
            || (now - self.note_wall_cache.last_disk_check) >= 2.0;

        if !self.note_wall_cache.dirty && !open_changed && !check_disk {
            return self.note_wall_cache.entries.clone();
        }

        let mut disk_changed = false;
        let mut active_candidates: HashSet<PathBuf> = HashSet::new();
        let mut disk_order: Vec<PathBuf> = Vec::new();
        for p in self
            .settings
            .pinned_files
            .iter()
            .chain(self.settings.collections.iter().flat_map(|c| c.files.iter()))
            .chain(self.settings.library_default_files.iter())
            .chain(self.settings.recent_files.iter())
        {
            if active_candidates.insert(p.clone()) {
                disk_order.push(p.clone());
            }
        }

        if check_disk {
            self.note_wall_cache.last_disk_check = now;
            let prev_len = self.note_wall_cache.disk_by_path.len();
            self.note_wall_cache
                .disk_by_path
                .retain(|p, _| active_candidates.contains(p));
            if self.note_wall_cache.disk_by_path.len() != prev_len {
                disk_changed = true;
            }

            for p in &disk_order {
                let sidecar = AnnotationStore::sidecar_path(p);
                let cur_mtime = std::fs::metadata(&sidecar).and_then(|m| m.modified()).ok();
                let needs_reload = match self.note_wall_cache.disk_by_path.get(p) {
                    Some((cached_mtime, _)) => *cached_mtime != cur_mtime,
                    None => true,
                };
                if needs_reload {
                    let mut parsed = Vec::new();
                    if cur_mtime.is_some() {
                        let store = AnnotationStore::load_for_pdf(p);
                        if !store.items.is_empty() {
                            let title = self.settings.display_label_for_path(p);
                            collect_notes_from_store(&mut parsed, &store, Some(p.clone()), None, title);
                        }
                    }
                    self.note_wall_cache
                        .disk_by_path
                        .insert(p.clone(), (cur_mtime, parsed));
                    disk_changed = true;
                }
            }
        }

        if self.note_wall_cache.dirty || open_changed || disk_changed {
            let mut entries: Vec<CrossDocNoteEntry> = Vec::new();
            let mut seen_paths: HashSet<PathBuf> = HashSet::new();

            // 1) All currently open tabs (live in-memory state takes precedence)
            for (ti, tab) in self.tabs.iter().enumerate() {
                if tab.is_blank || tab.is_note_wall {
                    continue;
                }
                let p = tab.meta.as_ref().and_then(|m| m.path.clone());
                if let Some(ref path) = p {
                    seen_paths.insert(path.clone());
                }
                let title = p
                    .as_ref()
                    .map(|path| self.settings.display_label_for_path(path))
                    .unwrap_or_else(|| tab.display_name().to_owned());
                collect_notes_from_store(&mut entries, &tab.annotations, p, Some(ti), title);
            }

            // 2) Cached disk sidecars for non-open documents
            for p in &disk_order {
                if !seen_paths.insert(p.clone()) {
                    continue;
                }
                if let Some((_, cached_entries)) = self.note_wall_cache.disk_by_path.get(p) {
                    entries.extend(cached_entries.iter().cloned());
                }
            }

            self.note_wall_cache.entries = entries;
            self.note_wall_cache.open_tabs_sig = open_sig;
            self.note_wall_cache.dirty = false;
        }

        self.note_wall_cache.entries.clone()
    }

    pub(super) fn copy_excerpt_card_to_clipboard(
        &mut self,
        ctx: &egui::Context,
        spec: ExcerptCardSpec,
    ) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        match render_excerpt_card_rgba(&spec) {
            Ok((w, h, rgba)) => match copy_rgba_to_clipboard(w, h, &rgba) {
                Ok(()) => {
                    let msg = if is_en {
                        "Copied excerpt card image to clipboard"
                    } else {
                        "已复制手帐摘录卡片图，可直接粘贴分享"
                    };
                    self.show_toast(ctx, msg);
                }
                Err(e) => self.show_toast(ctx, e),
            },
            Err(e) => self.show_toast(ctx, e),
        }
    }

    pub(super) fn save_excerpt_card_png(&mut self, ctx: &egui::Context, spec: ExcerptCardSpec) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let clean = spec
            .doc_title
            .trim_end_matches(".pdf")
            .trim_end_matches(".PDF");
        let default_name = format!("{clean}_p{}_card.png", spec.page_num + 1);
        let filter_name = if is_en { "PNG Image" } else { "PNG 图片" };
        if let Some(dst) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(filter_name, &["png"])
            .save_file()
        {
            match render_excerpt_card_rgba(&spec) {
                Ok((w, h, premul)) => {
                    let straight = unpremultiply_rgba(&premul);
                    match save_rgba_as_png(&dst, w, h, &straight) {
                        Ok(()) => {
                            let msg = if is_en {
                                "Saved excerpt card image"
                            } else {
                                "已保存手帐摘录卡片图"
                            };
                            self.show_toast(ctx, msg);
                        }
                        Err(e) => self.show_toast(ctx, e),
                    }
                }
                Err(e) => self.show_toast(ctx, e),
            }
        }
    }

    fn jump_to_cross_doc_note(&mut self, entry: &CrossDocNoteEntry) {
        if let Some(ti) = entry.open_tab_idx
            && ti < self.tabs.len()
        {
            self.switch_to_tab(ti);
            let tab = &mut self.tabs[self.active_tab];
            tab.selected_anno_id = Some(entry.anno_id);
            tab.jump_to_target_with_history(entry.page, entry.y_norm);
        } else if let Some(path) = &entry.path {
            self.open_file_path(path.clone());
            if let Some(tab) = self.current_tab_mut() {
                tab.selected_anno_id = Some(entry.anno_id);
                tab.pending_scroll_target = Some((entry.page, entry.y_norm));
                tab.pending_scroll_to_page = Some(entry.page);
            }
        }
    }

    /// Compact cross-document notes list inside the left workspace sidebar (`SidebarTab::NoteWall`).
    #[allow(dead_code)]
    pub(super) fn show_note_wall_sidebar_panel(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let lang = self.lang();
        let is_en = lang == ResolvedLang::EnUs;
        let now = ui.ctx().input(|i| i.time);
        let entries = self.collect_cross_doc_notes(now);

        // Compact pill button to open full-canvas masonry Note Wall
        let w = ui.available_width();
        let (btn_r, btn_resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
        let btn_resp = btn_resp.on_hover_cursor(CursorIcon::PointingHand);
        let bhov = ui.ctx().animate_bool_with_time(
            Id::new("sb_open_wall_hov"),
            btn_resp.hovered(),
            0.10,
        );
        let p = ui.painter();
        let fill = if bhov > 0.01 {
            lerp_color(pal.bg_subtle, pal.hover_gray, bhov)
        } else {
            pal.bg_subtle
        };
        p.rect_filled(btn_r, CONTROL_RADIUS, fill);
        let active_wall = self.on_note_wall();
        let lbl = if active_wall {
            if is_en { "＋ New excerpt card" } else { "＋ 制作摘录卡片" }.to_owned()
        } else if is_en {
            format!("Open Note Wall ({})", entries.len())
        } else {
            format!("展开便签卡片墙 ({})", entries.len())
        };
        p.text(
            btn_r.center(),
            Align2::CENTER_CENTER,
            lbl,
            caption(),
            pal.ink_primary,
        );
        if btn_resp.clicked() {
            if active_wall { self.new_paper_card(); } else { self.open_note_wall_tab(); }
        }
        ui.add_space(6.0);

        if entries.is_empty() {
            let avail_h = ui.available_height();
            ui.add_space(((avail_h - 90.0) * 0.34).max(24.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(if is_en { "No notes yet" } else { "暂无便签与批注" })
                        .font(body())
                        .color(pal.ink_secondary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if is_en {
                        "Highlight or add sticky notes in any PDF to collect them here"
                    } else {
                        "在任意 PDF 中添加批注或便签后会自动汇聚于此"
                    })
                    .font(caption())
                    .color(pal.ink_muted),
                );
            });
            return;
        }

        let mut jump_target: Option<CrossDocNoteEntry> = None;
        ScrollArea::vertical()
            .id_salt("sb_note_wall_scroll")
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (idx, entry) in entries.iter().enumerate() {
                    let rw = ui.available_width();
                    let snippet = if !entry.note.trim().is_empty() {
                        entry.note.lines().next().unwrap_or("").trim().to_owned()
                    } else if !entry.quote.trim().is_empty() {
                        entry.quote.lines().next().unwrap_or("").trim().to_owned()
                    } else {
                        entry
                            .tags
                            .iter()
                            .map(|t| format!("#{t}"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    let (cr, resp) = ui.allocate_exact_size(Vec2::new(rw, 50.0), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let hov = ui.ctx().animate_bool_with_time(
                        Id::new(("sb_nw_item", idx, entry.anno_id)),
                        resp.hovered(),
                        0.10,
                    );
                    let p = ui.painter();
                    let card_bg = if pal.dark { pal.bg_card } else { pal.bg_surface };
                    p.rect_filled(
                        cr,
                        CONTROL_RADIUS,
                        if hov > 0.01 {
                            lerp_color(card_bg, pal.hover_gray, hov)
                        } else {
                            card_bg
                        },
                    );
                    p.rect_stroke(
                        cr,
                        CONTROL_RADIUS,
                        Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair),
                        StrokeKind::Inside,
                    );
                    let bar = Rect::from_min_size(
                        Pos2::new(cr.left() + 2.0, cr.top() + 8.0),
                        Vec2::new(2.5, cr.height() - 16.0),
                    );
                    p.rect_filled(bar, MICRO_RADIUS, entry.color.swatch());
                    let shown = truncate_to_width(p, &snippet, &caption(), (rw - 22.0).max(20.0));
                    p.text(
                        Pos2::new(cr.left() + 12.0, cr.top() + 17.0),
                        Align2::LEFT_CENTER,
                        shown,
                        caption(),
                        pal.ink_primary,
                    );
                    let meta = format!("{} · P.{}", entry.doc_title, entry.page + 1);
                    let meta_shown =
                        truncate_to_width(p, &meta, &tabular_caption(), (rw - 22.0).max(20.0));
                    p.text(
                        Pos2::new(cr.left() + 12.0, cr.bottom() - 13.0),
                        Align2::LEFT_CENTER,
                        meta_shown,
                        tabular_caption(),
                        pal.ink_muted,
                    );
                    if resp.clicked() {
                        jump_target = Some(entry.clone());
                    }
                }
            });

        if let Some(target) = jump_target {
            self.jump_to_cross_doc_note(&target);
        }
    }

    pub(super) fn on_note_wall(&self) -> bool {
        self.current_tab().is_some_and(|tab| tab.is_note_wall)
    }

    pub(super) fn open_note_wall_tab(&mut self) {
        let index = self.tabs.iter().position(|t| t.is_note_wall).unwrap_or_else(|| {
            let mut tab = DocTab::new(self.next_doc_id, self.tr().note_wall.to_owned(), &self.settings);
            self.next_doc_id += 1;
            tab.is_note_wall = true;
            self.tabs.push(tab);
            self.tabs.len() - 1
        });
        self.switch_to_tab(index);
    }

    pub(crate) fn new_paper_card(&mut self) {
        self.open_card_export_modal(ExcerptCardSpec::with_defaults(
            "行到水穷处，\n坐看云起时。".to_owned(), String::new(), vec![], "终南别业".into(),
            0, AnnoColor::Sky, self.settings.margin_note_style, self.palette().dark, self.lang(),
        ));
        if let Some(state) = self.card_export_modal.as_mut() {
            state.saved = Some(serde_json::json!({"author":"王维", "by":""}));
        }
    }

    pub(super) fn show_note_wall_tab(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let context = ui.ctx().clone();
        let ctx = &context;
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let now = ctx.input(|i| i.time);
        let all_entries = self.collect_cross_doc_notes(now);
        let mut all_tags: Vec<String> = Vec::new();
        for e in &all_entries {
            for tg in &e.tags {
                if !all_tags.iter().any(|x| x.eq_ignore_ascii_case(tg)) {
                    all_tags.push(tg.clone());
                }
            }
        }
        all_tags.sort_by_key(|a| a.to_lowercase());

        let q = self.note_wall_query.trim().to_lowercase();
        let filtered: Vec<&CrossDocNoteEntry> = all_entries
            .iter()
            .filter(|e| {
                if let Some(c) = self.note_wall_color
                    && e.color != c
                {
                    return false;
                }
                if let Some(ref tf) = self.note_wall_tag
                    && !e.tags.iter().any(|x| x.eq_ignore_ascii_case(tf))
                {
                    return false;
                }
                if !q.is_empty() {
                    let hay = format!(
                        "{} {} {} {}",
                        e.doc_title,
                        e.note,
                        e.quote,
                        e.tags.join(" ")
                    )
                    .to_lowercase();
                    if !hay.contains(&q) {
                        return false;
                    }
                }
                true
            })
            .collect();

        // Note Wall UI strictly follows the app's active Light/Dark theme (export dialog handles custom card themes)
        let wall_dark = pal.dark;

        let note_style = self.settings.margin_note_style;
        let mut jump_to: Option<CrossDocNoteEntry> = None;
        let mut copy_card_spec: Option<ExcerptCardSpec> = None;
        let mut save_card_spec: Option<ExcerptCardSpec> = None;

        egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                Frame::NONE
                    .fill(pal.bg_popover)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.spacing_mut().item_spacing.y = 10.0;
                        if self.show_card_shelf(ui, pal) {
                            return;
                        }
                        // Clean single-row search + Filter button (zero redundant "便签墙 0" title; colors & tags tucked inside Filter popover)
                        let has_active_filter =
                            self.note_wall_color.is_some() || self.note_wall_tag.is_some();
                        let mut filter_btn_rect = Rect::NOTHING;
                        ui.horizontal(|ui| {
                            // Compact search pill on the left
                            let search_w = (ui.available_width() - 96.0).clamp(160.0, 280.0);
                            let (search_r, _) =
                                ui.allocate_exact_size(Vec2::new(search_w, 28.0), Sense::hover());
                            ui.painter()
                                .rect_filled(search_r, CONTROL_RADIUS, pal.bg_input);
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(search_r.left() + 14.0, search_r.center().y),
                                    Vec2::splat(13.0),
                                ),
                                Icon::Search,
                                pal.ink_muted,
                            );
                            let edit_r = Rect::from_min_max(
                                Pos2::new(search_r.left() + 26.0, search_r.top() + 4.0),
                                Pos2::new(search_r.right() - 8.0, search_r.bottom() - 4.0),
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(edit_r)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    ui.add_sized(
                                        edit_r.size(),
                                        TextEdit::singleline(&mut self.note_wall_query)
                                            .id_salt("note_wall_search_edit")
                                            .frame(Frame::NONE)
                                            .margin(Margin::ZERO)
                                            .vertical_align(Align::Center)
                                            .font(caption())
                                            .text_color(pal.ink_primary)
                                            .hint_text(if is_en {
                                                "Search notes, quotes, #tags…"
                                            } else {
                                                "搜索便签、摘录或 #标签…"
                                            }),
                                    );
                                },
                            );

                            // Filter button with active indicator dot
                            ui.add_space(6.0);
                            let flbl = if is_en { "Filter" } else { "筛选" };
                            let ftw = ui
                                .painter()
                                .layout_no_wrap(flbl.to_owned(), caption(), pal.ink_primary)
                                .size()
                                .x;
                            let (fr, fresp) = ui.allocate_exact_size(
                                Vec2::new(ftw + if has_active_filter { 44.0 } else { 34.0 }, 28.0),
                                Sense::click(),
                            );
                            filter_btn_rect = fr;
                            let fresp = fresp.on_hover_cursor(CursorIcon::PointingHand);
                            let f_open = self.note_wall_filter_open;
                            if f_open || has_active_filter {
                                ui.painter()
                                    .rect_filled(fr, CONTROL_RADIUS, pal.active_gray);
                            } else if fresp.hovered() {
                                ui.painter()
                                    .rect_filled(fr, CONTROL_RADIUS, pal.hover_gray);
                            }
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(fr.left() + 14.0, fr.center().y),
                                    Vec2::splat(13.5),
                                ),
                                if has_active_filter {
                                    Icon::FilterActive
                                } else {
                                    Icon::Filter
                                },
                                if f_open || has_active_filter || fresp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_secondary
                                },
                            );
                            ui.painter().text(
                                Pos2::new(fr.left() + 26.0, fr.center().y),
                                Align2::LEFT_CENTER,
                                flbl,
                                caption(),
                                if f_open || has_active_filter || fresp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_secondary
                                },
                            );
                            if has_active_filter {
                                ui.painter().circle_filled(
                                    Pos2::new(fr.right() - 10.0, fr.center().y),
                                    3.2,
                                    pal.brand_accent,
                                );
                            }
                            if fresp.clicked() {
                                self.note_wall_filter_open = !self.note_wall_filter_open;
                            }

                            // Active filter summary chip (click to clear quickly)
                            if let Some(c) = self.note_wall_color {
                                ui.add_space(4.0);
                                let chip_lbl = format!("{} ×", c.name_for(lang));
                                let cw = ui
                                    .painter()
                                    .layout_no_wrap(chip_lbl.clone(), caption(), pal.ink_primary)
                                    .size()
                                    .x;
                                let (cr, cresp) = ui.allocate_exact_size(
                                    Vec2::new(cw + 26.0, 24.0),
                                    Sense::click(),
                                );
                                ui.painter()
                                    .rect_filled(cr, CONTROL_RADIUS, pal.bg_subtle);
                                ui.painter().circle_filled(
                                    Pos2::new(cr.left() + 10.0, cr.center().y),
                                    4.0,
                                    c.swatch(),
                                );
                                ui.painter().text(
                                    Pos2::new(cr.left() + 19.0, cr.center().y),
                                    Align2::LEFT_CENTER,
                                    chip_lbl,
                                    caption(),
                                    pal.ink_secondary,
                                );
                                if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.note_wall_color = None;
                                }
                            }
                            if let Some(ref tf) = self.note_wall_tag.clone() {
                                ui.add_space(4.0);
                                let chip_lbl = format!("#{tf} ×");
                                let cw = ui
                                    .painter()
                                    .layout_no_wrap(chip_lbl.clone(), caption(), pal.accent_ink)
                                    .size()
                                    .x;
                                let (cr, cresp) = ui.allocate_exact_size(
                                    Vec2::new(cw + 16.0, 24.0),
                                    Sense::click(),
                                );
                                ui.painter()
                                    .rect_filled(cr, CONTROL_RADIUS, pal.brand_accent_soft);
                                ui.painter().text(
                                    cr.center(),
                                    Align2::CENTER_CENTER,
                                    chip_lbl,
                                    caption(),
                                    pal.accent_ink,
                                );
                                if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.note_wall_tag = None;
                                }
                            }
                        });

                        if self.note_wall_filter_open {
                            let pop_w = 276.0f32.min((ctx.content_rect().width() - 24.0).max(200.0));
                            let pop_pos = Pos2::new(
                                filter_btn_rect
                                    .left()
                                    .clamp(10.0, (ctx.content_rect().right() - pop_w - 10.0).max(10.0)),
                                filter_btn_rect.bottom() + 6.0,
                            );
                            let pop_resp = egui::Area::new(Id::new("note_wall_filter_popover"))
                                .order(Order::Foreground)
                                .fixed_pos(pop_pos)
                                .show(ctx, |ui| {
                                    Frame::NONE
                                        .fill(pal.bg_dropdown)
                                        .corner_radius(POPOVER_RADIUS)
                                        .stroke(Stroke::new(1.0, pal.dropdown_border))
                                        .shadow(pal.popover_shadow)
                                        .inner_margin(Margin::same(12))
                                        .show(ui, |ui| {
                                            ui.set_width(pop_w - 24.0);
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if is_en { "By Color" } else { "按颜色筛选" })
                                                        .font(caption())
                                                        .color(pal.ink_muted),
                                                );
                                                if has_active_filter {
                                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                        if ui
                                                            .add(
                                                                egui::Label::new(
                                                                    RichText::new(if is_en { "Reset" } else { "重置" })
                                                                        .font(caption())
                                                                        .color(pal.accent_ink),
                                                                )
                                                                .sense(Sense::click()),
                                                            )
                                                            .on_hover_cursor(CursorIcon::PointingHand)
                                                            .clicked()
                                                        {
                                                            self.note_wall_color = None;
                                                            self.note_wall_tag = None;
                                                        }
                                                    });
                                                }
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                                for c in AnnoColor::ALL {
                                                    let active = self.note_wall_color == Some(c);
                                                    let (cr, resp) = ui.allocate_exact_size(
                                                        Vec2::splat(24.0),
                                                        Sense::click(),
                                                    );
                                                    let resp = resp
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .on_hover_text(c.name_for(lang));
                                                    if active {
                                                        ui.painter().circle_stroke(
                                                            cr.center(),
                                                            10.0,
                                                            Stroke::new(1.5, c.stroke()),
                                                        );
                                                    }
                                                    ui.painter().circle_filled(
                                                        cr.center(),
                                                        6.5,
                                                        c.swatch(),
                                                    );
                                                    if resp.clicked() {
                                                        self.note_wall_color =
                                                            if active { None } else { Some(c) };
                                                    }
                                                }
                                            });
                                            if !all_tags.is_empty() {
                                                hairline_h(ui, pal);
                                                ui.label(
                                                    RichText::new(if is_en { "By Tag" } else { "按标签筛选" })
                                                        .font(caption())
                                                        .color(pal.ink_muted),
                                                );
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                                    for tg in all_tags.iter().take(16) {
                                                        let active = self
                                                            .note_wall_tag
                                                            .as_deref()
                                                            .is_some_and(|x| x.eq_ignore_ascii_case(tg));
                                                        let lbl = format!("#{tg}");
                                                        let tw = ui
                                                            .painter()
                                                            .layout_no_wrap(
                                                                lbl.clone(),
                                                                caption(),
                                                                pal.ink_primary,
                                                            )
                                                            .size()
                                                            .x;
                                                        let (tr, resp) = ui.allocate_exact_size(
                                                            Vec2::new(tw + 16.0, 22.0),
                                                            Sense::click(),
                                                        );
                                                        let resp = resp
                                                            .on_hover_cursor(CursorIcon::PointingHand);
                                                        ui.painter().rect_filled(
                                                            tr,
                                                            CONTROL_RADIUS,
                                                            if active {
                                                                pal.brand_accent_soft
                                                            } else {
                                                                pal.bg_subtle
                                                            },
                                                        );
                                                        ui.painter().text(
                                                            tr.center(),
                                                            Align2::CENTER_CENTER,
                                                            lbl,
                                                            caption(),
                                                            if active {
                                                                pal.accent_ink
                                                            } else {
                                                                pal.ink_secondary
                                                            },
                                                        );
                                                        if resp.clicked() {
                                                            self.note_wall_tag = if active {
                                                                None
                                                            } else {
                                                                Some(tg.clone())
                                                            };
                                                        }
                                                    }
                                                });
                                            }
                                        });
                                });
                            if ctx.input(|i| i.pointer.any_pressed()) {
                                let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                                if !pop_resp.response.rect.contains(ptr)
                                    && !filter_btn_rect.contains(ptr)
                                {
                                    self.note_wall_filter_open = false;
                                }
                            }
                        }

                        // 3) Pure neutral grayscale wall stage following the app theme (zero warm/yellow cast)
                        let stage_bg = if pal.dark {
                            Color32::from_gray(26)
                        } else {
                            pal.bg_canvas
                        };
                        let avail = ui.available_size();
                        Frame::NONE
                            .fill(stage_bg)
                            .corner_radius(POPOVER_ITEM_RADIUS)
                            .inner_margin(Margin::same(16))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(
                                    (avail.x - 32.0).max(200.0),
                                    (avail.y - 32.0).max(160.0),
                                ));
                                if filtered.is_empty() {
                                    ui.add_space(((avail.y - 120.0) * 0.35).max(32.0));
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(if is_en {
                                                "No matching notes"
                                            } else {
                                                "暂无匹配的便签"
                                            })
                                            .font(body())
                                            .color(pal.ink_muted),
                                        );
                                    });
                                    return;
                                }

                                ScrollArea::vertical()
                                    .id_salt("note_wall_masonry_scroll")
                                    .animated(false)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let grid_w = (ui.available_width() - 8.0).max(220.0);
                                        let cols = if grid_w >= 820.0 {
                                            3usize
                                        } else if grid_w >= 500.0 {
                                            2
                                        } else {
                                            1
                                        };
                                        let col_gap = 16.0f32;
                                        let row_gap = 16.0f32;
                                        let card_w = ((grid_w - col_gap * (cols as f32 - 1.0))
                                            / cols as f32)
                                            .floor();
                                        let z = 1.04f32;
                                        let insets = sticky_note_insets(note_style, z);
                                        let font_sz = 12.0 * z;
                                        let line_h = font_sz * 1.40;
                                        let text_w = (card_w - insets.left - insets.right).max(60.0);

                                        // Pre-measure every card to balance masonry columns cleanly
                                        struct MeasuredCard<'a> {
                                            entry: &'a CrossDocNoteEntry,
                                            quote_galley: Option<std::sync::Arc<egui::Galley>>,
                                            md: Option<StickyMarkdownLayout>,
                                            height: f32,
                                        }
                                        let mut measured: Vec<MeasuredCard<'_>> =
                                            Vec::with_capacity(filtered.len());
                                        for entry in &filtered {
                                            let np = sticky_note_palette(entry.color, wall_dark);
                                            let qg = if !entry.quote.trim().is_empty() {
                                                let mut job = egui::text::LayoutJob::default();
                                                job.wrap.max_width = (text_w - 8.0).max(40.0);
                                                job.wrap.max_rows = 2;
                                                job.wrap.overflow_character = Some('…');
                                                job.append(
                                                    entry.quote.trim(),
                                                    0.0,
                                                    egui::TextFormat {
                                                        font_id: caption(),
                                                        color: np.ink_secondary,
                                                        line_height: Some(15.5),
                                                        ..Default::default()
                                                    },
                                                );
                                                Some(ui.painter().layout_job(job))
                                            } else {
                                                None
                                            };
                                            let md = if !entry.note.trim().is_empty() {
                                                Some(layout_sticky_markdown(
                                                    ui.painter(),
                                                    entry.note.trim(),
                                                    text_w,
                                                    6,
                                                    font_sz,
                                                    line_h,
                                                    np,
                                                    z,
                                                ))
                                            } else {
                                                None
                                            };
                                            let mut h = insets.top + insets.bottom;
                                            if let Some(ref g) = qg {
                                                h += g.size().y + 7.0;
                                            }
                                            if let Some(ref m) = md {
                                                h += m.total_height + 6.0;
                                            }
                                            if !entry.tags.is_empty() {
                                                h += 20.0;
                                            }
                                            h += 18.0; // source footer
                                            measured.push(MeasuredCard {
                                                entry,
                                                quote_galley: qg,
                                                md,
                                                height: h.max(76.0),
                                            });
                                        }

                                        let mut col_ys = vec![0.0f32; cols];
                                        let mut placements: Vec<(usize, f32, usize)> =
                                            Vec::with_capacity(measured.len());
                                        for (idx, mc) in measured.iter().enumerate() {
                                            let best_col = col_ys
                                                .iter()
                                                .enumerate()
                                                .min_by(|a, b| a.1.total_cmp(b.1))
                                                .map(|(c, _)| c)
                                                .unwrap_or(0);
                                            let y = col_ys[best_col];
                                            placements.push((best_col, y, idx));
                                            col_ys[best_col] += mc.height + row_gap;
                                        }
                                        let total_h = col_ys
                                            .into_iter()
                                            .fold(0.0f32, f32::max)
                                            .max(120.0);
                                        let (board_r, _) = ui.allocate_exact_size(
                                            Vec2::new(grid_w, total_h),
                                            Sense::hover(),
                                        );

                                        for (col, rel_y, idx) in placements {
                                            let mc = &mut measured[idx];
                                            let entry = mc.entry;
                                            let card_r = Rect::from_min_size(
                                                Pos2::new(
                                                    board_r.left() + col as f32 * (card_w + col_gap),
                                                    board_r.top() + rel_y,
                                                ),
                                                Vec2::new(card_w, mc.height),
                                            );
                                            let cresp = ui
                                                .interact(
                                                    card_r,
                                                    Id::new(("nw_card", idx, entry.anno_id)),
                                                    Sense::click(),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand);
                                            let hov = ui.ctx().animate_bool_with_time(
                                                Id::new(("nw_card_hov", idx, entry.anno_id)),
                                                cresp.hovered(),
                                                0.10,
                                            );
                                            let np = sticky_note_palette(entry.color, wall_dark);
                                            paint_sticky_note_backdrop(
                                                ui.painter(),
                                                card_r,
                                                entry.anno_id,
                                                entry.color,
                                                note_style,
                                                z,
                                                stage_bg,
                                                wall_dark,
                                                hov,
                                                false,
                                                false,
                                                line_h,
                                            );

                                            let tx = card_r.left() + insets.left;
                                            let mut cy = card_r.top() + insets.top;
                                            if let Some(qg) = mc.quote_galley.take() {
                                                let qh = qg.size().y;
                                                ui.painter().rect_filled(
                                                    Rect::from_min_size(
                                                        Pos2::new(tx, cy + 1.5),
                                                        Vec2::new(2.0, (qh - 3.0).max(6.0)),
                                                    ),
                                                    CornerRadius::ZERO,
                                                    with_alpha_factor(np.accent_ink, 0.55),
                                                );
                                                ui.painter().galley(
                                                    Pos2::new(tx + 7.0, cy),
                                                    qg,
                                                    np.ink_secondary,
                                                );
                                                cy += qh + 7.0;
                                            }
                                            if let Some(md) = mc.md.take() {
                                                let cb_sz = 9.5 * z;
                                                for line in md.lines {
                                                    let lh = line.galley.size().y.max(line_h);
                                                    if let Some((_, checked)) = line.checkbox {
                                                        let cbr = Rect::from_center_size(
                                                            Pos2::new(
                                                                tx + cb_sz * 0.55,
                                                                cy + line_h * 0.48,
                                                            ),
                                                            Vec2::splat(cb_sz),
                                                        );
                                                        paint_sticky_checkbox(
                                                            ui.painter(),
                                                            cbr,
                                                            checked,
                                                            np,
                                                            z,
                                                        );
                                                    }
                                                    ui.painter().galley(
                                                        Pos2::new(tx + line.x_offset, cy),
                                                        line.galley,
                                                        np.ink_primary,
                                                    );
                                                    cy += lh;
                                                }
                                                cy += 6.0;
                                            }
                                            if !entry.tags.is_empty() {
                                                let mut tag_x = tx;
                                                for tg in entry.tags.iter().take(4) {
                                                    let lbl = format!("#{tg}");
                                                    let tw = ui
                                                        .painter()
                                                        .layout_no_wrap(
                                                            lbl.clone(),
                                                            caption(),
                                                            np.ink_secondary,
                                                        )
                                                        .size()
                                                        .x;
                                                    let bw = tw + 8.0;
                                                    if tag_x + bw > card_r.right() - insets.right {
                                                        break;
                                                    }
                                                    let tr = Rect::from_min_size(
                                                        Pos2::new(tag_x, cy),
                                                        Vec2::new(bw, 17.0),
                                                    );
                                                    ui.painter().rect_filled(
                                                        tr,
                                                        CornerRadius::ZERO,
                                                        np.tag_bg,
                                                    );
                                                    ui.painter().text(
                                                        tr.center(),
                                                        Align2::CENTER_CENTER,
                                                        lbl,
                                                        caption(),
                                                        np.ink_secondary,
                                                    );
                                                    tag_x += bw + 4.0;
                                                }
                                            }

                                            // Quiet bottom source caption (with pasted image count badge if any)
                                            let foot_y = card_r.bottom() - insets.bottom - 6.0;
                                            let foot_str = if entry.images.is_empty() {
                                                format!("{} · P.{}", entry.doc_title, entry.page + 1)
                                            } else {
                                                format!(
                                                    "{} · P.{} · {}×{}",
                                                    entry.doc_title,
                                                    entry.page + 1,
                                                    if is_en { "Img" } else { "图" },
                                                    entry.images.len()
                                                )
                                            };
                                            let foot_shown = truncate_to_width(
                                                ui.painter(),
                                                &foot_str,
                                                &tabular_caption(),
                                                (text_w - 42.0).max(30.0),
                                            );
                                            ui.painter().text(
                                                Pos2::new(tx, foot_y),
                                                Align2::LEFT_CENTER,
                                                foot_shown,
                                                tabular_caption(),
                                                with_alpha_factor(np.ink_secondary, 0.85),
                                            );

                                            paint_sticky_note_foreground(
                                                ui.painter(),
                                                card_r,
                                                entry.color,
                                                note_style,
                                                z,
                                                wall_dark,
                                            );

                                            // Hover quick actions: copy / save shareable journal excerpt card!
                                            let btn_copy_r = Rect::from_center_size(
                                                Pos2::new(
                                                    card_r.right() - insets.right - 26.0,
                                                    foot_y,
                                                ),
                                                Vec2::splat(20.0),
                                            );
                                            let btn_save_r = Rect::from_center_size(
                                                Pos2::new(
                                                    card_r.right() - insets.right - 5.0,
                                                    foot_y,
                                                ),
                                                Vec2::splat(20.0),
                                            );
                                            let r_copy = ui
                                                .interact(
                                                    btn_copy_r,
                                                    Id::new(("nw_copy_card", idx, entry.anno_id)),
                                                    Sense::click(),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(t.copy_excerpt_card);
                                            let r_save = ui
                                                .interact(
                                                    btn_save_r,
                                                    Id::new(("nw_save_card", idx, entry.anno_id)),
                                                    Sense::click(),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(t.save_excerpt_card);
                                            if cresp.hovered() || r_copy.hovered() || r_save.hovered()
                                            {
                                                for (br, r, ico) in [
                                                    (btn_copy_r, &r_copy, Icon::CopyCard),
                                                    (btn_save_r, &r_save, Icon::SaveCard),
                                                ] {
                                                    if r.hovered() {
                                                        ui.painter().rect_filled(
                                                            br,
                                                            MICRO_RADIUS,
                                                            np.tag_bg,
                                                        );
                                                    }
                                                    paint_icon(
                                                        ui.painter(),
                                                        Rect::from_center_size(
                                                            br.center(),
                                                            Vec2::splat(14.5),
                                                        ),
                                                        ico,
                                                        np.ink_secondary,
                                                    );
                                                }
                                            }
                                            let make_spec = || ExcerptCardSpec::with_defaults(
                                                entry.quote.clone(),
                                                entry.note.clone(),
                                                entry.tags.clone(),
                                                entry.doc_title.clone(),
                                                entry.page,
                                                entry.color,
                                                note_style,
                                                wall_dark,
                                                lang,
                                            );
                                            if r_copy.clicked() {
                                                copy_card_spec = Some(make_spec());
                                            } else if r_save.clicked() {
                                                save_card_spec = Some(make_spec());
                                            } else if cresp.clicked() {
                                                jump_to = Some(entry.clone());
                                            }
                                        }
                                    });
                            });
                    });
            });

        if let Some(spec) = copy_card_spec {
            self.copy_excerpt_card_to_clipboard(ctx, spec);
        }
        if let Some(spec) = save_card_spec {
            self.open_card_export_modal(spec);
        }
        if let Some(entry) = jump_to {
            self.jump_to_cross_doc_note(&entry);
        }
    }
}
