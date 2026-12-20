//! Reading controls stay on the same row when markup is opened.
use super::*;
use crate::theme::{BUTTON_SIZE, CONTROL_RADIUS, GAP, ICON_SIZE, body, tabular_body};

const MARKUP_HEIGHT: f32 = 44.0;
const TOOL_SLOTS: [(ToolMode, Icon); 8] = [
    (ToolMode::Highlight, Icon::Highlight),
    (ToolMode::Underline, Icon::Underline),
    (ToolMode::Strikeout, Icon::Strikeout),
    (ToolMode::RectBox, Icon::RectBox),
    (ToolMode::Pen, Icon::Pen),
    (ToolMode::Note, Icon::Note),
    (ToolMode::FreeText, Icon::TypeText),
    (ToolMode::Eraser, Icon::Eraser),
];

fn tool_label(mode: ToolMode, t: &Strings) -> &'static str {
    match mode {
        ToolMode::Highlight => t.tool_highlight,
        ToolMode::Underline => t.tool_underline,
        ToolMode::Strikeout => t.tool_strikeout,
        ToolMode::RectBox => t.tool_rect,
        ToolMode::Pen => t.tool_pen,
        ToolMode::Note => t.tool_note,
        ToolMode::FreeText => t.tool_freetext,
        ToolMode::Signature => t.tool_signature,
        ToolMode::Eraser => t.tool_eraser,
        ToolMode::Snapshot => t.snapshot,
        ToolMode::Select => "",
    }
}

#[derive(Clone, Copy)]
struct Metrics {
    compact: bool,
    side: f32,
    gap: f32,
    entry: f32,
    total: f32,
    percent: f32,
    picker: f32,
    markup_w: f32,
}

impl Metrics {
    fn new(width: f32, markup_label_w: f32) -> Self {
        if width < 560.0 {
            Self {
                compact: true,
                side: 26.0,
                gap: 2.0,
                entry: 36.0,
                total: 36.0,
                percent: 42.0,
                picker: 32.0,
                markup_w: 26.0,
            }
        } else if width < 740.0 {
            Self {
                compact: true,
                side: 28.0,
                gap: 2.0,
                entry: 40.0,
                total: 42.0,
                percent: 48.0,
                picker: 36.0,
                markup_w: 28.0,
            }
        } else {
            // Adaptive markup pill width: icon (18) + left pad (10) + gap (6) + measured text + right pad (12)
            let markup_w = (markup_label_w + 46.0).ceil().clamp(72.0, 124.0);
            Self {
                compact: false,
                side: BUTTON_SIZE,
                gap: GAP,
                entry: 50.0,
                total: 50.0,
                percent: 58.0,
                picker: 44.0,
                markup_w,
            }
        }
    }

    fn nav_width(self, has_reading_toggle: bool) -> f32 {
        // Strictly identical geometry across Original PDF AND Reading Mode (0.0px shift on toggle!):
        // [View ▾] | [< Page / N >] | [- 100% +] | [Reading (PDF)] [Markup]
        let reading_extra = if has_reading_toggle {
            self.side + self.gap
        } else {
            0.0
        };
        4.0 * self.side
            + self.entry
            + self.total
            + self.percent
            + self.picker
            + reading_extra
            + self.markup_w
            + 24.0
            + 11.0 * self.gap
    }

    fn markup_width(self) -> f32 {
        // 8 tools + Save button + Color picker + Stroke picker + 2 separators
        let buttons = TOOL_SLOTS.len() as f32 + 1.0;
        self.side * buttons + self.picker * 2.0 + 16.0 + (buttons + 3.0) * self.gap
    }

    fn button(
        self,
        ui: &mut Ui,
        pal: &ThemePalette,
        icon: Icon,
        active: bool,
        enabled: bool,
        tip: &str,
    ) -> egui::Response {
        if self.compact {
            icon_button_sized(
                ui,
                pal,
                icon,
                Vec2::splat(self.side),
                16.0,
                active,
                enabled,
                tip,
            )
        } else {
            icon_button(ui, pal, icon, active, enabled, tip)
        }
    }
}

// A group has a stable ID, even when the adjacent groups change their contents.
fn group(ui: &mut Ui, id: &'static str, rect: Rect, gap: f32, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            add(ui);
            #[cfg(test)]
            assert!(
                rect.expand(1.5).contains_rect(ui.min_rect()),
                "{id} bounds {rect:?} actual {:?}",
                ui.min_rect()
            );
        },
    );
}

fn control(
    ui: &mut Ui,
    pal: &ThemePalette,
    size: Vec2,
    active: bool,
    label: &str,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.is_pointer_button_down_on() || active {
        pal.active_gray
    } else if resp.hovered() {
        pal.hover_gray
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, CONTROL_RADIUS, fill);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn chevron(ui: &Ui, rect: Rect, ink: Color32) {
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.right_center() - Vec2::new(9.0, 0.0), Vec2::splat(12.0)),
        Icon::ChevronDown,
        ink,
    );
}

impl TocoReaderApp {
    pub(super) fn toggle_markup(&mut self) {
        self.markup_open = !self.markup_open;
        self.toolbar_dropdown = None;
        if !self.markup_open || self.tool == ToolMode::Snapshot {
            self.tool = ToolMode::Select;
        }
    }

    pub(super) fn toggle_page_bookmark(&mut self, ctx: &egui::Context) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(tab) = self.current_tab_mut().filter(|t| t.meta.is_some()) else {
            return;
        };
        let page = tab.current_page;
        let added = if tab.reading_mode {
            let loc = tab
                .current_locator
                .clone()
                .unwrap_or_else(|| ContentLocator::from_page_y(page, tab.last_flow_anchor.1));
            let label = loc.default_bookmark_label(is_en);
            tab.annotations.toggle_bookmark_at_locator(loc, label)
        } else {
            let default_lbl = if is_en {
                format!("Page {}", page + 1)
            } else {
                format!("第 {} 页", page + 1)
            };
            tab.annotations.toggle_page_bookmark(page, 0.0, default_lbl)
        };
        let save_out = tab.save_bookmarks_silently();
        if added && self.doc_nav_panel.is_none() {
            self.doc_nav_cue_until = ctx.input(|i| i.time) + 1.15;
            ctx.request_repaint();
        }
        let msg = match save_out {
            SaveOutcome::Failed { reason } => {
                if is_en {
                    format!("Bookmark save failed: {reason}")
                } else {
                    format!("书签保存失败：{reason}")
                }
            }
            SaveOutcome::Conflict { .. } => {
                if is_en {
                    "Sidecar changed externally — bookmark kept in local draft"
                } else {
                    "随书批注已有外部更新，书签已暂存至本机草稿"
                }
                .to_owned()
            }
            SaveOutcome::DraftOnly { .. } => {
                if is_en {
                    "Bookmark saved to local draft only"
                } else {
                    "书签已暂存至本机草稿（当前目录不可写）"
                }
                .to_owned()
            }
            SaveOutcome::Saved { .. } => {
                if is_en {
                    if added {
                        format!("Bookmarked page {}", page + 1)
                    } else {
                        format!("Removed bookmark on page {}", page + 1)
                    }
                } else {
                    let verb = if added { "添加" } else { "移除" };
                    format!("已{verb}第 {} 页书签", page + 1)
                }
            }
        };
        self.show_toast(ctx, msg);
    }

    pub(super) fn reader_bar_height(&self) -> f32 {
        let Some(tab) = self.current_tab().filter(|t| !t.is_blank) else {
            return 0.0;
        };
        let loaded = tab.meta.is_some();
        let expanded = self.markup_open && loaded && !tab.reading_mode;
        TOOLBAR_HEIGHT + if expanded { MARKUP_HEIGHT } else { 0.0 }
    }

    pub(super) fn show_reader_bar(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let height = self.reader_bar_height();
        if height <= 0.5 {
            return;
        }
        egui::Panel::top("reader_bar")
            .exact_size(height)
            .frame(Frame::NONE.fill(pal.bg_surface))
            .show_separator_line(false)
            .show(ui, |ui| {
                let full = ui.max_rect();
                self.paint_reader_bar_in_rect(ui, pal, full);
            });
    }

    pub(super) fn paint_reader_bar_in_rect(&mut self, ui: &mut Ui, pal: &ThemePalette, full: Rect) {
        let Some(tab) = self.current_tab().filter(|t| !t.is_blank) else {
            return;
        };
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let loaded = tab.meta.is_some();
        let in_reading_mode = tab.reading_mode && loaded;
        let has_reading_toggle = tab
            .meta
            .as_ref()
            .is_some_and(|m| m.kind == DocumentKind::Pdf);
        let expanded = self.markup_open && loaded && !in_reading_mode;
        {
            let row = Rect::from_min_size(full.min, Vec2::new(full.width(), TOOLBAR_HEIGHT));
                let toggle_lbl = if self.tool == ToolMode::Snapshot {
                    t.snapshot
                } else {
                    t.markup
                };
                let markup_label_w = ui
                    .painter()
                    .layout_no_wrap(toggle_lbl.to_owned(), body(), pal.ink_primary)
                    .size()
                    .x;
                let m = Metrics::new(full.width(), markup_label_w);
                let pad = if m.compact { 6.0 } else { 12.0 };
                let line = |y: f32| {
                    [
                        Pos2::new(full.left(), y - 0.5),
                        Pos2::new(full.right(), y - 0.5),
                    ]
                };
                ui.painter()
                    .line_segment(line(full.bottom()), Stroke::new(1.0, pal.line_hair));
                if !loaded {
                    let label = if self.current_tab().is_some_and(|t| t.load_error.is_some()) {
                        t.cannot_open_doc
                    } else {
                        t.opening_doc
                    };
                    ui.painter().text(
                        row.center(),
                        Align2::CENTER_CENTER,
                        label,
                        body(),
                        pal.ink_secondary,
                    );
                    return;
                }

                // Top-left invariant document inspector toggle (Pages / Outline / Bookmarks / Annotations)
                let left_w = m.side;
                let left = Rect::from_min_size(
                    Pos2::new(row.left() + pad, row.top()),
                    Vec2::new(left_w, row.height()),
                );
                group(ui, "doc_nav_toggles", left, m.gap, |ui| {
                    let nav_active = self.doc_nav_panel.is_some() && !self.doc_nav_drag_collapsed;
                    let nav_btn = m.button(
                        ui,
                        pal,
                        Icon::Pages,
                        nav_active,
                        true,
                        if nav_active { t.close_doc_nav_tip } else { t.doc_nav_tip },
                    );
                    // Subtle non-intrusive ambient cue when a bookmark/note is saved while drawer is closed
                    let now_t = ui.input(|i| i.time);
                    if !nav_active && now_t < self.doc_nav_cue_until {
                        let rem = ((self.doc_nav_cue_until - now_t) / 1.15).clamp(0.0, 1.0) as f32;
                        let pulse = (rem * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                        ui.painter().rect_stroke(
                            nav_btn.rect,
                            CONTROL_RADIUS,
                            Stroke::new(1.25, with_alpha_factor(pal.brand_accent, 0.55 * pulse)),
                            StrokeKind::Inside,
                        );
                        ui.ctx().request_repaint();
                    }
                    if nav_btn.clicked() {
                        self.doc_nav_cue_until = -10.0;
                        self.toggle_doc_nav_drawer();
                    }
                });

                // Top-right document actions: [Find] [Categorize] [Fullscreen] [More]
                let tools_w = m.side * 4.0 + m.gap * 3.0;
                let right = Rect::from_min_size(
                    Pos2::new(row.right() - pad - tools_w, row.top()),
                    Vec2::new(tools_w, row.height()),
                );
                let cur_path = self
                    .current_tab()
                    .and_then(|t| t.meta.as_ref())
                    .and_then(|meta| meta.path.clone());
                let cur_col = cur_path
                    .as_ref()
                    .and_then(|p| self.settings.collection_for_path(p))
                    .cloned();
                let is_fs = self.is_immersive_fullscreen(ui.ctx());
                group(ui, "file_actions", right, m.gap, |ui| {
                    let find_resp = m.button(
                        ui,
                        pal,
                        Icon::find_action(self.doc_find_open),
                        self.doc_find_open,
                        true,
                        if self.doc_find_open { t.close_search_tip } else { t.find_in_doc_tip },
                    );
                    if find_resp.clicked() {
                        self.doc_find_open = !self.doc_find_open;
                        if self.doc_find_open {
                            self.focus_search_input = true;
                            self.request_all_text_for_active();
                        }
                    }

                    let cat_open = matches!(
                        self.toolbar_dropdown,
                        Some(ToolbarDropdown::Categorize { .. })
                    );
                    let cat_tip = match &cur_col {
                        Some(c) => {
                            if is_en {
                                format!("Category: {} (click to change)", c.name)
                            } else {
                                format!("已归类：{}（点击更改）", c.name)
                            }
                        }
                        None => t.categorize_doc_tip.into(),
                    };
                    let (cat_r, cat_resp) = ui.allocate_exact_size(
                        Vec2::splat(m.side),
                        if cur_path.is_some() {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    let cat_hov = ui.ctx().animate_bool_with_time(
                        cat_resp.id.with("hov"),
                        cur_path.is_some() && cat_resp.hovered(),
                        0.11,
                    );
                    if cat_open || (cur_path.is_some() && cat_resp.is_pointer_button_down_on()) {
                        ui.painter()
                            .rect_filled(cat_r, CONTROL_RADIUS, pal.active_gray);
                    } else if cat_hov > 0.01 {
                        ui.painter().rect_filled(
                            cat_r,
                            CONTROL_RADIUS,
                            with_alpha_factor(pal.hover_gray, cat_hov),
                        );
                    }
                    let icon_box = Rect::from_center_size(
                        cat_r.center(),
                        Vec2::splat(if m.compact { 16.0 } else { ICON_SIZE }),
                    );
                    if let Some(ref c) = cur_col {
                        paint_category_icon_animated(
                            ui.painter(),
                            icon_box,
                            Id::new("reader_cat_ico"),
                            c.resolved_icon_key(),
                            1.85,
                            IconVisualState {
                                active: cat_open,
                                hovered: cur_path.is_some() && cat_resp.hovered(),
                                down: cur_path.is_some() && cat_resp.is_pointer_button_down_on(),
                                value: None,
                            },
                            c.resolved_color(pal.dark),
                        );
                    } else {
                        let ink = if cur_path.is_none() {
                            with_alpha_factor(pal.ink_secondary, 0.42)
                        } else if cat_open {
                            pal.ink_primary
                        } else {
                            lerp_color(pal.ink_secondary, pal.ink_primary, cat_hov)
                        };
                        paint_icon_animated(
                            ui.painter(),
                            icon_box,
                            Id::new("reader_cat_ico"),
                            Icon::Categorize,
                            IconVisualState {
                                active: cat_open,
                                hovered: cur_path.is_some() && cat_resp.hovered(),
                                down: cur_path.is_some() && cat_resp.is_pointer_button_down_on(),
                                value: None,
                            },
                            ink,
                        );
                    }
                    let cat = if cur_path.is_some() {
                        cat_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(cat_tip)
                    } else {
                        cat_resp
                    };
                    if cat.clicked() && cur_path.is_some() {
                        self.toolbar_dropdown = (!cat_open).then_some(ToolbarDropdown::Categorize {
                            pos: cat.rect.right_bottom() + Vec2::new(0.0, 6.0),
                            trigger: cat.rect,
                        });
                    }

                    if m.button(
                        ui,
                        pal,
                        if is_fs {
                            Icon::ExitFullscreen
                        } else {
                            Icon::Fullscreen
                        },
                        is_fs,
                        true,
                        if is_fs {
                            t.fullscreen_exit_tip
                        } else {
                            t.fullscreen_enter_tip
                        },
                    )
                    .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.toggle_fullscreen(&ctx);
                    }

                    let open =
                        matches!(self.toolbar_dropdown, Some(ToolbarDropdown::DocMore { .. }));
                    let more = m.button(ui, pal, Icon::More, open, true, t.doc_more_tip);
                    if more.clicked() {
                        self.toolbar_dropdown = (!open).then_some(ToolbarDropdown::DocMore {
                            pos: more.rect.right_bottom() + Vec2::new(0.0, 6.0),
                            trigger: more.rect,
                        });
                    }
                });

                // Centered unified invariant reading strip
                let nav_w = m.nav_width(has_reading_toggle);
                let sep_pad = if m.compact { 4.0 } else { 8.0 };
                let min_cx = left.right() + sep_pad + nav_w * 0.5;
                let max_cx = right.left() - sep_pad - nav_w * 0.5;
                let nav_cx = if min_cx <= max_cx {
                    row.center().x.clamp(min_cx, max_cx)
                } else {
                    (left.right() + right.left()) * 0.5
                };
                let nav = Rect::from_center_size(
                    Pos2::new(nav_cx, row.center().y),
                    Vec2::new(nav_w, row.height()),
                );
                group(ui, "reading_nav", nav, m.gap, |ui| {
                    self.reading_controls(ui, pal, m, expanded)
                });
                if expanded {
                    ui.painter()
                        .line_segment(line(row.bottom()), Stroke::new(0.75, pal.line_hair));
                    let markup_y = row.bottom() + MARKUP_HEIGHT * 0.5;
                    let ur_w = m.side * 2.0 + m.gap;
                    let sig_lbl = if is_en { "Sign" } else { "签名" };
                    let sig_w = if m.compact { m.side } else { 76.0 };
                    let center_w = m.markup_width();
                    let fits_sides = (row.width() - center_w) * 0.5 >= ur_w.max(sig_w) + 18.0;

                    let bar = if fits_sides {
                        Rect::from_center_size(
                            Pos2::new(row.center().x, markup_y),
                            Vec2::new(center_w, MARKUP_HEIGHT),
                        )
                    } else {
                        // Narrow window: reserve room on the right for the overflow button so Undo/Redo/Sign NEVER vanish!
                        let overflow_reserve = m.side + 12.0;
                        let avail_center = (row.width() - overflow_reserve - 12.0).max(center_w);
                        let cx = row.left() + 6.0 + avail_center * 0.5;
                        Rect::from_center_size(
                            Pos2::new(cx.min(row.right() - overflow_reserve - center_w * 0.5), markup_y),
                            Vec2::new(center_w, MARKUP_HEIGHT),
                        )
                    };
                    group(ui, "markup_tools", bar, m.gap, |ui| {
                        self.markup_controls(ui, pal, m)
                    });

                    if fits_sides {
                        // Left-side Undo / Redo quick actions (symmetric with right-side Signature pill)
                        let ur_rect = Rect::from_center_size(
                            Pos2::new(row.left() + 14.0 + ur_w * 0.5, markup_y),
                            Vec2::new(ur_w, MARKUP_HEIGHT),
                        );
                        let (can_undo, can_redo) = self
                            .current_tab()
                            .map(|tb| (tb.annotations.can_undo(), tb.annotations.can_redo()))
                            .unwrap_or((false, false));
                        let auto_save = self.settings.auto_save_annotations;
                        let undo_tip = if is_en { "Undo (Ctrl+Z)" } else { "撤销 (Ctrl+Z)" };
                        let redo_tip = if is_en { "Redo (Ctrl+Y)" } else { "重做 (Ctrl+Y)" };
                        group(ui, "markup_undo_redo", ur_rect, m.gap, |ui| {
                            if m.button(ui, pal, Icon::Undo, false, can_undo, undo_tip).clicked()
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
                                tab.open_note_id = exists(tab.open_note_id, &tab.annotations.items);
                                tab.creating_comment_id =
                                    exists(tab.creating_comment_id, &tab.annotations.items);
                                tab.expanded_margin_anno_id =
                                    exists(tab.expanded_margin_anno_id, &tab.annotations.items);
                                tab.auto_save(auto_save);
                            }
                            if m.button(ui, pal, Icon::Redo, false, can_redo, redo_tip).clicked()
                                && let Some(tab) = self.current_tab_mut()
                                && tab.annotations.redo()
                            {
                                tab.auto_save(auto_save);
                            }
                        });

                        // Right-side Signature action button with dedicated `Icon::Signature`
                        let sig_r = Rect::from_center_size(
                            Pos2::new(row.right() - 14.0 - sig_w * 0.5, markup_y),
                            Vec2::new(sig_w, m.side),
                        );
                        let sig_active = self.tool == ToolMode::Signature || self.signature_modal_open;
                        let sig_resp = ui
                            .interact(sig_r, Id::new("markup_sig_btn"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(t.tool_signature);
                        let sig_hov = ui.ctx().animate_bool_with_time(
                            Id::new("markup_sig_hov"),
                            sig_resp.hovered() && !sig_active,
                            0.10,
                        );
                        if sig_active || sig_resp.is_pointer_button_down_on() {
                            ui.painter()
                                .rect_filled(sig_r, CONTROL_RADIUS, pal.active_gray);
                        } else if sig_hov > 0.01 {
                            ui.painter().rect_filled(
                                sig_r,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, sig_hov),
                            );
                        }
                        let sig_ink = if sig_active || sig_resp.hovered() {
                            pal.ink_primary
                        } else {
                            pal.ink_secondary
                        };
                        if m.compact {
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(sig_r.center(), Vec2::splat(16.0)),
                                Icon::Signature,
                                sig_ink,
                            );
                        } else {
                            let g = ui.painter().layout_no_wrap(sig_lbl.to_owned(), body(), sig_ink);
                            let total_w = 15.0 + 5.0 + g.size().x;
                            let sx = (sig_r.center().x - total_w * 0.5).round();
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(sx + 7.5, sig_r.center().y),
                                    Vec2::splat(15.0),
                                ),
                                Icon::Signature,
                                sig_ink,
                            );
                            ui.painter().galley(
                                Pos2::new(sx + 20.0, sig_r.center().y - g.size().y * 0.5),
                                g,
                                sig_ink,
                            );
                        }
                        if sig_resp.clicked() {
                            self.open_signature_modal();
                        }
                    } else {
                        // Narrow-window overflow button: keeps Undo, Redo, and Signature one click away!
                        let ov_r = Rect::from_center_size(
                            Pos2::new(row.right() - 6.0 - m.side * 0.5, markup_y),
                            Vec2::splat(m.side),
                        );
                        let ov_open = matches!(
                            self.toolbar_dropdown,
                            Some(ToolbarDropdown::MarkupOverflow { .. })
                        );
                        let ov_tip = if is_en {
                            "Undo, Redo & Signature"
                        } else {
                            "撤销、重做与电子签名"
                        };
                        let ov_resp = ui
                            .interact(ov_r, Id::new("markup_overflow_btn"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(ov_tip);
                        if ov_open || ov_resp.is_pointer_button_down_on() {
                            ui.painter()
                                .rect_filled(ov_r, CONTROL_RADIUS, pal.active_gray);
                        } else if ov_resp.hovered() {
                            ui.painter()
                                .rect_filled(ov_r, CONTROL_RADIUS, pal.hover_gray);
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(ov_r.center(), Vec2::splat(16.0)),
                            Icon::More,
                            if ov_open || ov_resp.hovered() {
                                pal.ink_primary
                            } else {
                                pal.ink_secondary
                            },
                        );
                        if ov_resp.clicked() {
                            self.toolbar_dropdown =
                                (!ov_open).then_some(ToolbarDropdown::MarkupOverflow {
                                    pos: ov_r.right_bottom() + Vec2::new(0.0, 6.0),
                                    trigger: ov_r,
                                });
                        }
                    }
                }
        }
    }

    /// Hover-to-reveal floating reading pill in Immersive Fullscreen Mode:
    /// Document fills 100% of the screen by default; moving pointer to the top edge smoothly
    /// reveals focused reading controls, search, theme toggle, and exit-fullscreen button.
    pub(super) fn show_fullscreen_overlay_bar(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let screen = ctx.content_rect();
        let has_doc = self
            .current_tab()
            .is_some_and(|t| !t.is_blank && t.meta.is_some());
        let in_reading_mode = self
            .current_tab()
            .is_some_and(|tb| tb.meta.is_some() && tb.reading_mode);
        let has_reading_toggle = self
            .current_tab()
            .and_then(|tb| tb.meta.as_ref())
            .is_some_and(|m| m.kind == DocumentKind::Pdf);
        let expanded = has_doc && self.markup_open && !in_reading_mode;
        let keep_open = self.toolbar_dropdown.is_some()
            || self.doc_find_open
            || self.global_search_open
            || self.settings_open
            || expanded
            || ctx.egui_wants_keyboard_input();

        let now = ctx.input(|i| i.time);
        // Use hover_pos().or(latest_pos()) so slamming the pointer to the very top screen edge (y=0)
        // in Windows fullscreen ALWAYS triggers and never drops to None!
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()));
        let pointer_y = pointer_pos.map(|p| p.y);
        // Generous top hover detection zone (40px) so users don't have to slam to y=0 to reveal tools.
        let trigger_zone = 40.0;
        let stay_zone = if expanded { 172.0 } else { 112.0 };
        let in_intro_grace = now < self.fullscreen_intro_until;
        if in_intro_grace {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
            self.fullscreen_bar_revealed = true;
        } else if keep_open || pointer_y.is_some_and(|y| y <= trigger_zone) {
            self.fullscreen_bar_revealed = true;
        } else if self.fullscreen_bar_revealed && pointer_y.is_some_and(|y| y > stay_zone) {
            self.fullscreen_bar_revealed = false;
        }

        let reveal_t = ctx.animate_bool_with_time(
            Id::new("fs_top_bar_anim"),
            self.fullscreen_bar_revealed,
            0.16,
        );
        // Drive smooth 60fps frames throughout the entire slide-in / slide-out transition
        if reveal_t > 0.002 && reveal_t < 0.998 {
            ctx.request_repaint();
        }

        // Subtle quiet top-center affordance pill + invisible top-edge hover sensor when hidden
        if reveal_t <= 0.01 {
            egui::Area::new(Id::new("fs_top_hint_grip"))
                .order(Order::Foreground)
                .fixed_pos(Pos2::new(screen.left(), 0.0))
                .show(ctx, |ui| {
                    let (strip, sresp) = ui.allocate_exact_size(
                        Vec2::new(screen.width(), 14.0),
                        Sense::hover(),
                    );
                    if sresp.hovered() {
                        self.fullscreen_bar_revealed = true;
                        ctx.request_repaint();
                    }
                    let grip = Rect::from_center_size(
                        Pos2::new(strip.center().x.round(), 6.0),
                        Vec2::new(44.0, 4.0),
                    );
                    ui.painter().rect_filled(
                        grip,
                        MICRO_RADIUS,
                        with_alpha_factor(pal.ink_muted, 0.28),
                    );
                });
            return;
        }

        let t = self.tr();
        let ease = ease_out_cubic(reveal_t);
        let toggle_lbl = if self.tool == ToolMode::Snapshot {
            t.snapshot
        } else {
            t.markup
        };
        let (markup_label_w, exit_label_w) = ctx.fonts_mut(|f| {
            let mw = f
                .layout_no_wrap(toggle_lbl.to_owned(), body(), pal.ink_primary)
                .size()
                .x;
            let ew = f
                .layout_no_wrap(t.exit_fullscreen.to_owned(), body(), pal.ink_primary)
                .size()
                .x;
            (mw, ew)
        });
        let m = Metrics::new(screen.width(), markup_label_w);
        let row_h = 44.0;
        let total_h = row_h + if expanded { MARKUP_HEIGHT } else { 0.0 };
        let extra_tools_w = if has_doc {
            m.side * 3.0 + m.gap * 3.0 + 16.0
        } else {
            (exit_label_w + 52.0).ceil().max(116.0)
        };
        let bar_w = if has_doc {
            (m.nav_width(has_reading_toggle) + extra_tools_w + 24.0)
                .max(if expanded { m.markup_width() + 24.0 } else { 0.0 })
                .min(screen.width() - 24.0)
        } else {
            (extra_tools_w + 32.0).min(screen.width() - 24.0)
        };
        let target_y = 10.0;
        let hidden_y = -(total_h + 12.0);
        let y = hidden_y + (target_y - hidden_y) * ease;
        let x = (screen.center().x - bar_w * 0.5).round();

        egui::Area::new(Id::new("tocoreader_fs_floating_bar"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(x, y))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(10, 0))
                    .show(ui, |ui| {
                        let inner_w = (bar_w - 20.0).max(80.0);
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        let (row_r, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, row_h), Sense::hover());
                        if !has_doc {
                            let exit_r = Rect::from_center_size(
                                row_r.center(),
                                Vec2::new(extra_tools_w.min(inner_w), 32.0),
                            );
                            let resp = ui
                                .interact(exit_r, Id::new("fs_blank_exit"), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if resp.hovered() {
                                ui.painter().rect_filled(exit_r, CONTROL_RADIUS, pal.hover_gray);
                            }
                            let g = ui
                                .painter()
                                .layout_no_wrap(t.exit_fullscreen.to_owned(), body(), pal.ink_primary);
                            let total_w = 16.0 + 6.0 + g.size().x;
                            let sx = (exit_r.center().x - total_w * 0.5).round();
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(sx + 8.0, exit_r.center().y),
                                    Vec2::splat(16.0),
                                ),
                                Icon::ExitFullscreen,
                                pal.ink_primary,
                            );
                            ui.painter().galley(
                                Pos2::new(sx + 22.0, exit_r.center().y - g.size().y * 0.5),
                                g,
                                pal.ink_primary,
                            );
                            if resp.clicked() {
                                self.toggle_fullscreen(ctx);
                            }
                            return;
                        }

                        // Left/center: full reading controls
                        let nav_w = m.nav_width(has_reading_toggle);
                        let right_w = m.side * 3.0 + m.gap * 3.0 + 8.0;
                        let content_w = nav_w + right_w;
                        let start_x = row_r.center().x - content_w * 0.5;
                        let nav_rect = Rect::from_min_size(
                            Pos2::new(start_x, row_r.top()),
                            Vec2::new(nav_w, row_h),
                        );
                        group(ui, "fs_reading_nav", nav_rect, m.gap, |ui| {
                            self.reading_controls(ui, pal, m, expanded)
                        });

                        let right_rect = Rect::from_min_size(
                            Pos2::new(nav_rect.right(), row_r.top()),
                            Vec2::new(right_w, row_h),
                        );
                        group(ui, "fs_actions", right_rect, m.gap, |ui| {
                            subtle_v_sep(ui, pal);
                            if m.button(
                                ui,
                                pal,
                                Icon::find_action(self.doc_find_open),
                                self.doc_find_open,
                                true,
                                if self.doc_find_open { t.close_search_tip } else { t.find_in_doc_tip },
                            )
                            .clicked()
                            {
                                self.doc_find_open = !self.doc_find_open;
                                if self.doc_find_open {
                                    self.focus_search_input = true;
                                    self.request_all_text_for_active();
                                }
                            }
                            let theme_icon = if pal.dark { Icon::Sun } else { Icon::Moon };
                            if m.button(
                                ui,
                                pal,
                                theme_icon,
                                false,
                                true,
                                if pal.dark { t.switch_to_light } else { t.switch_to_dark },
                            )
                            .clicked()
                            {
                                self.toggle_theme_action(ctx);
                            }
                            if m.button(
                                ui,
                                pal,
                                Icon::ExitFullscreen,
                                false,
                                true,
                                t.fullscreen_exit_tip,
                            )
                            .clicked()
                            {
                                self.toggle_fullscreen(ctx);
                            }
                        });

                        if expanded {
                            let sep_y = row_r.bottom().round() - 0.5;
                            ui.painter().line_segment(
                                [
                                    Pos2::new(row_r.left() + 4.0, sep_y),
                                    Pos2::new(row_r.right() - 4.0, sep_y),
                                ],
                                Stroke::new(1.0, pal.line_hair),
                            );
                            let (mr, _) = ui.allocate_exact_size(
                                Vec2::new(inner_w, MARKUP_HEIGHT),
                                Sense::hover(),
                            );
                            let bar = Rect::from_center_size(
                                mr.center(),
                                Vec2::new(m.markup_width(), MARKUP_HEIGHT),
                            );
                            group(ui, "fs_markup_tools", bar, m.gap, |ui| {
                                self.markup_controls(ui, pal, m)
                            });
                        }
                    });
            });
    }

    /// Single unified invariant center toolbar for ALL documents & BOTH Original PDF / Reading Mode:
    /// `[View / 布局 ▾]` | `[< 页码 / 总数 >]` | `[- 100% +]` | `[阅读 (PDF)]` `[标注]`
    /// Zero button position shift (`0.0px`) when toggling between Original PDF and Reading Mode!
    fn reading_controls(&mut self, ui: &mut Ui, pal: &ThemePalette, m: Metrics, expanded: bool) {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(tab) = self.current_tab() else {
            return;
        };
        let in_reading = tab.reading_mode;
        let is_pdf = tab.meta.as_ref().is_some_and(|mt| mt.kind == DocumentKind::Pdf);

        // 1) View / Layout dropdown (ALWAYS left of page navigation across all document types & modes!)
        let view_icon = if in_reading {
            match self.settings.reading_typography.layout {
                crate::settings::ReadingLayout::TwoColumn => Icon::TwoPage,
                crate::settings::ReadingLayout::Single => Icon::SinglePage,
                crate::settings::ReadingLayout::Auto => Icon::FitWidth,
            }
        } else {
            match (tab.layout_mode, tab.fit_mode) {
                (PageLayoutMode::TwoPageSpread, _) => Icon::TwoPage,
                (_, FitMode::FitWidth) => Icon::FitWidth,
                (_, FitMode::FitPage) => Icon::FitPage,
                _ => Icon::SinglePage,
            }
        };
        let view_open = matches!(self.toolbar_dropdown, Some(ToolbarDropdown::View { .. }));
        let view_tip = if in_reading {
            if is_en { "Reading layout" } else { "视图与分栏布局" }
        } else {
            t.view_layout_rotate_tip
        };
        let view = control(ui, pal, Vec2::new(m.picker, m.side), view_open, view_tip);
        let view_ink = if view_open || view.hovered() {
            pal.ink_primary
        } else {
            pal.ink_secondary
        };
        // View is a layout-mode selector (not an on/off toggle) — ALWAYS stays clean linear (`active: false`)!
        paint_icon_animated(
            ui.painter(),
            Rect::from_center_size(
                view.rect.center() - Vec2::new(6.0, 0.0),
                Vec2::splat(if m.compact { 16.0 } else { ICON_SIZE }),
            ),
            Id::new("reader_view_ico"),
            view_icon,
            IconVisualState {
                active: false,
                hovered: view.hovered(),
                down: view.is_pointer_button_down_on(),
                value: None,
            },
            view_ink,
        );
        chevron(ui, view.rect, view_ink);
        if view.clicked() {
            self.toolbar_dropdown = (!view_open).then_some(ToolbarDropdown::View {
                pos: view.rect.right_bottom() + Vec2::new(0.0, 6.0),
                trigger: view.rect,
            });
        }
        subtle_v_sep(ui, pal);

        // 2) Page navigation (< 1 / N >)
        if in_reading {
            let (can_prev, can_next, is_two_col_reading, total_spreads) = {
                let Some(tab) = self.current_tab() else {
                    return;
                };
                if let Some(ref cache) = tab.reading_layout_cache {
                    let spreads = cache.spread_count().max(1);
                    let sp = tab.reading_spread_idx.min(spreads - 1);
                    (sp > 0, sp + 1 < spreads, true, spreads)
                } else {
                    let count = tab.page_count();
                    let page = tab.current_page;
                    (page > 0 || tab.reading_scroll_y > 8.0, page + 1 < count || tab.flow_doc.is_some(), false, count)
                }
            };
            let now_t = ui.ctx().input(|i| i.time);
            let mut step_reading: i32 = 0;
            if m.button(ui, pal, Icon::Prev, false, can_prev, t.prev_page)
                .clicked()
            {
                step_reading = -1;
            }
            {
                let want_focus_page = std::mem::take(&mut self.focus_page_input);
                let Some(tab) = self.current_tab_mut() else {
                    return;
                };
                let count = tab.page_count();
                let entry = centered_singleline_input_with_font(
                    ui,
                    pal,
                    &mut tab.page_input,
                    Vec2::new(m.entry, 26.0),
                    true,
                    "",
                    Id::new(("page_input", tab.doc_id)),
                    tabular_body(),
                );
                if want_focus_page {
                    entry.request_focus();
                }
                if entry.lost_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter))
                        && let Ok(n) = tab.page_input.trim().parse::<usize>()
                        && (1..=count).contains(&n)
                    {
                        tab.jump_to_page_with_history(n - 1);
                    } else {
                        tab.page_input = (tab.current_page + 1).to_string();
                    }
                }
                let (total, _) = ui.allocate_exact_size(Vec2::new(m.total, 24.0), Sense::hover());
                ui.painter().text(
                    total.center(),
                    Align2::CENTER_CENTER,
                    format!("/ {count}"),
                    tabular_body(),
                    pal.ink_secondary,
                );
            }
            if m.button(ui, pal, Icon::Next, false, can_next, t.next_page)
                .clicked()
            {
                step_reading = 1;
            }
            if step_reading != 0 {
                self.reading_selection = None;
                self.reading_drag_origin = None;
                self.reading_inspect_anno = None;
                self.reading_dock_popover = None;
                self.reading_footnote_preview = None;
                if let Some(tab) = self.current_tab_mut() {
                    tab.reading_zoom_anchor = None;
                    if is_two_col_reading {
                        let next = (tab.reading_spread_idx as isize + step_reading as isize)
                            .clamp(0, total_spreads.saturating_sub(1) as isize) as usize;
                        if next != tab.reading_spread_idx {
                            tab.reading_spread_idx = next;
                            tab.reading_spread_anim = (step_reading as f32, now_t);
                            tab.observe_return_prompt_activity(0.0, step_reading as isize, now_t);
                        }
                    } else {
                        let step = (tab.last_reading_viewport_h * 0.86).max(200.0);
                        tab.pending_reading_scroll_delta += step * step_reading as f32;
                    }
                }
                ui.ctx().request_repaint();
            }
            subtle_v_sep(ui, pal);

            // 3) Text Scale (- 100% +)
            let cur_fs = self.settings.reading_typography.font_size;
            let pct_step = ((cur_fs / 18.0) * 10.0).round();
            let pct = if (cur_fs - 17.5).abs() < 0.05 {
                100
            } else {
                ((cur_fs / 18.0) * 100.0).round() as i32
            };
            if m.button(
                ui,
                pal,
                Icon::ZoomOut,
                false,
                cur_fs > 12.6,
                if is_en { "Decrease text size (Ctrl+-)" } else { "缩小字号 (Ctrl+-)" },
            )
            .clicked()
            {
                let next_step = (pct_step - 1.0).clamp(7.0, 19.0);
                self.settings.reading_typography.font_size = (next_step * 1.8).clamp(12.6, 34.2);
                self.settings.save();
            }
            let zoom_btn = control(
                ui,
                pal,
                Vec2::new(m.percent, m.side),
                false,
                if is_en { "Reset text size (Ctrl+0)" } else { "重置字号为 100% (Ctrl+0)" },
            );
            ui.painter().text(
                zoom_btn.rect.center(),
                Align2::CENTER_CENTER,
                format!("{pct}%"),
                tabular_body(),
                pal.ink_primary,
            );
            if zoom_btn.clicked() {
                self.settings.reading_typography.font_size = 18.0;
                self.settings.save();
            }
            if m.button(
                ui,
                pal,
                Icon::ZoomIn,
                false,
                cur_fs < 33.8,
                if is_en { "Increase text size (Ctrl++)" } else { "放大字号 (Ctrl++)" },
            )
            .clicked()
            {
                let next_step = (pct_step + 1.0).clamp(7.0, 19.0);
                self.settings.reading_typography.font_size = (next_step * 1.8).clamp(12.6, 34.2);
                self.settings.save();
            }
        } else {
            let reduced_motion = self.settings.reduce_motion;
            let want_focus_page = std::mem::take(&mut self.focus_page_input);
            let Some(tab) = self.current_tab_mut() else {
                return;
            };
            let count = tab.page_count();
            let page = tab.current_page;
            if m.button(ui, pal, Icon::Prev, false, page > 0, t.prev_page)
                .clicked()
            {
                tab.jump_to_page(page.saturating_sub(1));
            }
            let entry = centered_singleline_input_with_font(
                ui,
                pal,
                &mut tab.page_input,
                Vec2::new(m.entry, 26.0),
                true,
                "",
                Id::new(("page_input", tab.doc_id)),
                tabular_body(),
            );
            if want_focus_page {
                entry.request_focus();
            }
            if entry.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter))
                    && let Ok(n) = tab.page_input.trim().parse::<usize>()
                    && (1..=count).contains(&n)
                {
                    tab.jump_to_page_with_history(n - 1);
                } else {
                    tab.page_input = (tab.current_page + 1).to_string();
                }
            }
            let (total, _) = ui.allocate_exact_size(Vec2::new(m.total, 24.0), Sense::hover());
            ui.painter().text(
                total.center(),
                Align2::CENTER_CENTER,
                format!("/ {count}"),
                tabular_body(),
                pal.ink_secondary,
            );
            if m.button(ui, pal, Icon::Next, false, page + 1 < count, t.next_page)
                .clicked()
            {
                tab.jump_to_page(page + 1);
            }
            subtle_v_sep(ui, pal);

            // 3) Zoom (- 180% +)
            if m.button(ui, pal, Icon::ZoomOut, false, tab.zoom > MIN_ZOOM, t.zoom_out)
                .clicked()
            {
                let base = tab.smooth_zoom_target.unwrap_or(tab.zoom);
                tab.zoom_smooth_to(base / 1.25, None, reduced_motion);
            }
            let zoom = control(
                ui,
                pal,
                Vec2::new(m.percent, m.side),
                false,
                t.zoom_reset_tip,
            );
            ui.painter().text(
                zoom.rect.center(),
                Align2::CENTER_CENTER,
                format!("{}%", (tab.zoom * 100.0).round() as i32),
                tabular_body(),
                pal.ink_primary,
            );
            if zoom.clicked() {
                tab.zoom_smooth_to(1.0, None, reduced_motion);
            }
            if m.button(ui, pal, Icon::ZoomIn, false, tab.zoom < MAX_ZOOM, t.zoom_in)
                .clicked()
            {
                let base = tab.smooth_zoom_target.unwrap_or(tab.zoom);
                tab.zoom_smooth_to(base * 1.25, None, reduced_motion);
            }
        }
        subtle_v_sep(ui, pal);

        // 4) Reading Mode toggle — ALWAYS right beside Markup with 0.0px shift whether active or inactive!
        if is_pdf {
            let rm_tip = if in_reading {
                if is_en { "Back to Original PDF" } else { "切回原版 PDF" }
            } else if is_en {
                "Reading Mode"
            } else {
                "阅读模式"
            };
            if m.button(ui, pal, Icon::Reading, in_reading, true, rm_tip)
                .clicked()
            {
                self.toggle_reading_mode();
            }
        }

        // 5) Markup / Companion Notes toggle (RIGHT beside Reading Mode, identical width across all modes!)
        let margin_notes_on = in_reading
            && self.settings.reading_typography.note_display
                == crate::settings::ReadingNoteDisplay::RightMargin;
        let snapshot = !in_reading && self.tool == ToolMode::Snapshot;
        let toggle_width = m.markup_w;
        let toggle_icon = if snapshot {
            Icon::ExitSnapshot
        } else {
            Icon::MarkupToggle
        };
        let is_active = if in_reading {
            margin_notes_on
        } else {
            expanded || snapshot
        };
        let tip = if in_reading {
            if margin_notes_on {
                if is_en {
                    "Right-margin notes active (click to switch to floating popup)"
                } else {
                    "右侧伴读标注已开启（点击切换为气泡批注）"
                }
            } else if is_en {
                "Show notes & annotations in right margin"
            } else {
                "在右侧显示标注与批注"
            }
        } else if snapshot {
            t.exit_snapshot_tip
        } else if expanded {
            t.collapse_markup_tip
        } else {
            t.expand_markup_tip
        };
        let r = control(ui, pal, Vec2::new(toggle_width, m.side), is_active, tip);
        let ink = if is_active || r.hovered() {
            pal.ink_primary
        } else {
            pal.ink_secondary
        };
        let mk_state = IconVisualState {
            active: is_active,
            hovered: r.hovered(),
            down: r.is_pointer_button_down_on(),
            value: None,
        };
        if m.compact {
            paint_icon_animated(
                ui.painter(),
                Rect::from_center_size(r.rect.center(), Vec2::splat(ICON_SIZE)),
                Id::new("reader_markup_ico"),
                toggle_icon,
                mk_state,
                ink,
            );
        } else {
            let lbl = if snapshot { t.snapshot } else { t.markup };
            let g = ui.painter().layout_no_wrap(lbl.to_owned(), body(), ink);
            let total_w = ICON_SIZE + 6.0 + g.size().x;
            let sx = (r.rect.center().x - total_w * 0.5).round();
            paint_icon_animated(
                ui.painter(),
                Rect::from_center_size(
                    Pos2::new(sx + ICON_SIZE * 0.5, r.rect.center().y),
                    Vec2::splat(ICON_SIZE),
                ),
                Id::new("reader_markup_ico"),
                toggle_icon,
                mk_state,
                ink,
            );
            ui.painter().galley(
                Pos2::new(sx + ICON_SIZE + 6.0, r.rect.center().y - g.size().y * 0.5),
                g,
                ink,
            );
        }
        if r.clicked() {
            if in_reading {
                self.settings.reading_typography.note_display = if margin_notes_on {
                    crate::settings::ReadingNoteDisplay::ClickPopup
                } else {
                    crate::settings::ReadingNoteDisplay::RightMargin
                };
                self.reading_inspect_anno = None;
                self.settings.save();
            } else if snapshot {
                self.tool = ToolMode::Select;
            } else {
                self.toggle_markup();
            }
        }
    }

    fn markup_controls(&mut self, ui: &mut Ui, pal: &ThemePalette, m: Metrics) {
        let t = self.tr();
        for (mode, icon) in TOOL_SLOTS {
            if m.button(ui, pal, icon, self.tool == mode, true, tool_label(mode, t))
                .clicked()
            {
                self.tool = if self.tool == mode {
                    ToolMode::Select
                } else {
                    mode
                };
                self.toolbar_dropdown = None;
                if let Some(tab) = self.current_tab_mut() {
                    tab.selection = None;
                }
            }
        }
        subtle_v_sep(ui, pal);

        let size = Vec2::new(m.picker, m.side);
        let color_open = matches!(self.toolbar_dropdown, Some(ToolbarDropdown::Color { .. }));
        let color = control(ui, pal, size, color_open, t.anno_color_tip);
        ui.painter().circle_filled(
            color.rect.center() - Vec2::new(6.0, 0.0),
            6.0,
            self.anno_color.swatch(),
        );
        chevron(ui, color.rect, pal.ink_secondary);
        if color.clicked() {
            self.toolbar_dropdown = (!color_open).then_some(ToolbarDropdown::Color {
                pos: color.rect.center_bottom() + Vec2::new(0.0, 6.0),
                trigger: color.rect,
            });
        }

        let width_open = matches!(
            self.toolbar_dropdown,
            Some(ToolbarDropdown::StrokeWidth { .. })
        );
        let width = control(ui, pal, size, width_open, t.stroke_width_tip);
        let c = width.rect.center() - Vec2::new(6.0, 0.0);
        let d = Vec2::new(7.0, 0.0);
        ui.painter().line_segment(
            [c - d, c + d],
            Stroke::new(self.stroke_width, pal.ink_primary),
        );
        chevron(ui, width.rect, pal.ink_secondary);
        if width.clicked() {
            self.toolbar_dropdown = (!width_open).then_some(ToolbarDropdown::StrokeWidth {
                pos: width.rect.center_bottom() + Vec2::new(0.0, 6.0),
                trigger: width.rect,
            });
        }
        subtle_v_sep(ui, pal);
        let active_idx = self.active_tab;
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some((has_path, is_dirty, save_status)) = self.tabs.get(active_idx).map(|tab| {
            (
                tab.meta.as_ref().is_some_and(|meta| meta.path.is_some()),
                tab.has_session_edits(),
                tab.save_status.clone(),
            )
        }) else {
            return;
        };
        let save_tip = match &save_status {
            DocSaveStatus::Saved {
                target,
                mirror_warning: None,
            } if !is_dirty => {
                let fname = target
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if is_en {
                    format!("Annotations saved ({fname}) · Ctrl+S")
                } else {
                    format!("批注已保存（{fname}）· Ctrl+S")
                }
            }
            DocSaveStatus::Saved {
                mirror_warning: Some(_),
                ..
            } => {
                if is_en {
                    "Saved · Local backup not updated (click to retry)"
                } else {
                    "批注已保存 · 本机备份未更新（点击重试）"
                }
                .to_owned()
            }
            DocSaveStatus::DraftOnly { primary_error, .. } => {
                if is_en {
                    format!("Local draft only ({primary_error})")
                } else {
                    format!("仅保存在本机草稿（{primary_error}）")
                }
            }
            DocSaveStatus::Conflict { reason, .. } => {
                if is_en {
                    format!("Version conflict — edits kept in local draft ({reason})")
                } else {
                    format!("版本冲突，修改已暂存本机草稿（{reason}）")
                }
            }
            DocSaveStatus::Error { reason } => {
                if is_en {
                    format!("Save failed: {reason}")
                } else {
                    format!("保存失败：{reason}")
                }
            }
            _ => t.save_annotations_tip.to_owned(),
        };
        let save = m.button(ui, pal, Icon::SaveNotes, false, has_path, &save_tip);
        if has_path && (is_dirty || save_status.has_warning_or_error()) {
            let dot_col = match save_status {
                DocSaveStatus::Error { .. } => Color32::from_rgb(220, 68, 68),
                DocSaveStatus::DraftOnly { .. }
                | DocSaveStatus::Conflict { .. }
                | DocSaveStatus::Saved {
                    mirror_warning: Some(_),
                    ..
                } => Color32::from_rgb(214, 148, 36),
                _ => pal.accent_ink,
            };
            ui.painter()
                .circle_filled(save.rect.right_top() + Vec2::new(-5.0, 5.0), 3.2, dot_col);
        }
        if save.clicked() {
            let ctx = ui.ctx().clone();
            self.save_tab_explicit(&ctx, active_idx);
        }
    }

    pub(super) fn view_options(&mut self, ui: &mut Ui, pal: &ThemePalette) -> bool {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let in_reading = self.current_tab().is_some_and(|tb| tb.reading_mode);

        if in_reading {
            let mut changed = false;
            for (lay, icon, label) in [
                (
                    crate::settings::ReadingLayout::Auto,
                    Icon::FitWidth,
                    if is_en { "Auto Columns" } else { "自适应分栏" },
                ),
                (
                    crate::settings::ReadingLayout::Single,
                    Icon::SinglePage,
                    if is_en { "Single Column" } else { "单栏连续" },
                ),
                (
                    crate::settings::ReadingLayout::TwoColumn,
                    Icon::TwoPage,
                    if is_en { "Two Columns" } else { "双栏翻页" },
                ),
            ] {
                if option(ui, pal, icon, label, self.settings.reading_typography.layout == lay)
                    .clicked()
                {
                    self.settings.reading_typography.layout = lay;
                    self.settings.save();
                    changed = true;
                }
            }
            hairline_h(ui, pal);
            let imm_lbl = if is_en { "Auto-Immersive" } else { "自动沉浸式" };
            if option(ui, pal, Icon::Fullscreen, imm_lbl, self.settings.auto_immersive).clicked() {
                self.settings.auto_immersive = !self.settings.auto_immersive;
                if !self.settings.auto_immersive {
                    self.immersive_engaged = false;
                    self.immersive_peek = false;
                }
                self.settings.save();
                return true;
            }
            return changed;
        }

        let viewport = self.last_viewport_size;
        let Some(tab) = self.current_tab_mut() else {
            return true;
        };
        let anchor = tab.current_view_center_y_norm();
        let mut changed = false;
        for (fit, icon, label) in [
            (FitMode::FitWidth, Icon::FitWidth, t.fit_width),
            (FitMode::FitPage, Icon::FitPage, t.fit_page),
        ] {
            if option(ui, pal, icon, label, tab.fit_mode == fit).clicked() {
                tab.fit_mode = fit;
                changed = true;
            }
        }
        hairline_h(ui, pal);
        for (layout, icon, label) in [
            (
                PageLayoutMode::SingleContinuous,
                Icon::SinglePage,
                t.single_continuous,
            ),
            (PageLayoutMode::TwoPageSpread, Icon::TwoPage, t.two_page_spread),
        ] {
            if option(ui, pal, icon, label, tab.layout_mode == layout).clicked() {
                tab.layout_mode = layout;
                changed = true;
            }
        }
        hairline_h(ui, pal);
        for (turns, icon, label) in [
            (3, Icon::RotateCcw, t.rotate_ccw),
            (1, Icon::RotateCw, t.rotate_cw),
        ] {
            if option(ui, pal, icon, label, false).clicked() {
                tab.rotation_quarters = (tab.rotation_quarters + turns) % 4;
                changed = true;
            }
        }
        if changed {
            tab.recompute_fit_zoom(viewport);
            tab.jump_to_target(
                tab.current_page,
                if tab.fit_mode == FitMode::FitPage {
                    0.5
                } else {
                    anchor
                },
            );
        }
        hairline_h(ui, pal);
        let imm_lbl = if self.lang() == ResolvedLang::EnUs {
            "Auto-Immersive"
        } else {
            "自动沉浸式"
        };
        if option(ui, pal, Icon::Fullscreen, imm_lbl, self.settings.auto_immersive).clicked() {
            self.settings.auto_immersive = !self.settings.auto_immersive;
            if !self.settings.auto_immersive {
                self.immersive_engaged = false;
                self.immersive_peek = false;
            }
            self.settings.save();
            return true;
        }
        changed
    }

    pub(super) fn tab_list(&mut self, ui: &mut Ui, pal: &ThemePalette) -> bool {
        let mut next = None;
        for (idx, tab) in self.tabs.iter().enumerate() {
            let active = idx == self.active_tab;
            let icon = if tab.is_note_wall {
                Icon::NoteWall
            } else if tab.is_blank {
                Icon::BrandMark
            } else {
                Icon::Document
            };
            let label = truncate_to_width(
                ui.painter(),
                tab.display_name(),
                &body(),
                ui.available_width() - 56.0,
            );
            let resp = option(ui, pal, icon, &label, active).on_hover_text(tab.display_name());
            if resp.clicked() {
                next = Some(idx);
            }
        }
        if let Some(idx) = next {
            self.switch_to_tab(idx);
            return true;
        }
        false
    }

    /// Single source of truth for the restrained Jump-Return / Back-to-Reading floating pill
    /// shared by BOTH Reading Mode (Two-Column & Single-Column) AND PDF Canvas!
    /// - Drives `InitialVisible (6s) -> Dormant (local gesture/pause watch) -> Reoffered (7s) -> None`
    /// - Strictly never nags: explicit `×` dismiss clears forever; at most ONE re-offer per jump.
    /// - Adapts cleanly across OSes (`Alt+←` on Win/Linux, `⌘[` on macOS) and narrow/split viewports.
    pub(super) fn show_return_origin_pill(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        bounds_rect: Rect,
        in_reading_mode: bool,
    ) {
        const INITIAL_SHOW_SECS: f64 = 6.0;
        const REOFFER_SHOW_SECS: f64 = 7.0;

        let now_t = ctx.input(|i| i.time);
        let doc_id = self.tabs[self.active_tab].doc_id;
        let is_en = self.lang() == ResolvedLang::EnUs;

        let Some(rp_snap) = self.tabs[self.active_tab].return_prompt.clone() else {
            return;
        };

        // Never show ReadingMode pill once already back in Reading Mode
        if rp_snap.kind == ReturnPromptKind::ReadingMode && in_reading_mode {
            self.tabs[self.active_tab].return_prompt = None;
            return;
        }

        // Advance dormant -> reoffered state machine when hidden
        if let ReturnPromptPhase::Dormant {
            hidden_at,
            scroll_gestures,
            travel_px,
            spread_turns,
            last_gesture_at,
            saw_down,
            saw_up,
        } = rp_snap.phase
        {
            // Expire silently after 3 minutes or if user wandered far away
            if now_t - rp_snap.jumped_at > 180.0
                || self.tabs[self.active_tab]
                    .current_page
                    .abs_diff(rp_snap.dest_page)
                    > 6
            {
                self.tabs[self.active_tab].return_prompt = None;
                return;
            }
            let settled_since_hide = now_t - hidden_at >= 1.2;
            let pause_after_gesture = last_gesture_at > 0.0 && (now_t - last_gesture_at) >= 0.55;
            let scrolled_enough =
                (scroll_gestures >= 3 && (travel_px >= 180.0 || spread_turns >= 2))
                    || (saw_down && saw_up && (travel_px >= 90.0 || spread_turns >= 2));
            if settled_since_hide && scrolled_enough && pause_after_gesture {
                if let Some(ref mut rp) = self.tabs[self.active_tab].return_prompt {
                    rp.phase = ReturnPromptPhase::Reoffered { shown_at: now_t };
                }
                ctx.request_repaint();
            } else {
                // If user just finished a qualifying gesture, wake up once after the short pause threshold
                if settled_since_hide && scrolled_enough && last_gesture_at > 0.0 {
                    let wait_ms = ((0.58 - (now_t - last_gesture_at)).max(0.05) * 1000.0) as u64;
                    ctx.request_repaint_after(std::time::Duration::from_millis(wait_ms));
                }
                return;
            }
        }

        let Some(rp) = self.tabs[self.active_tab].return_prompt.clone() else {
            return;
        };
        let is_reoffer = matches!(rp.phase, ReturnPromptPhase::Reoffered { .. });

        let compact = bounds_rect.width() < 540.0;
        let (ico, main_lbl) = match rp.kind {
            ReturnPromptKind::ReadingMode => (
                Icon::Reading,
                if is_en {
                    if compact { "Reading".into() } else { "Back to Reading".into() }
                } else if compact {
                    "回阅读".into()
                } else {
                    "返回阅读模式".into()
                },
            ),
            ReturnPromptKind::JumpOrigin => (
                Icon::Back,
                if is_reoffer {
                    if is_en {
                        if compact {
                            format!("Back to {}", rp.origin_label)
                        } else {
                            format!("Return to {}?", rp.origin_label)
                        }
                    } else if compact {
                        format!("回{}", rp.origin_label)
                    } else {
                        format!("回到刚才的阅读位置 ({})", rp.origin_label)
                    }
                } else if is_en {
                    if compact {
                        format!("Back · {}", rp.origin_label)
                    } else {
                        format!("Back to {}", rp.origin_label)
                    }
                } else if compact {
                    format!("返回 {}", rp.origin_label)
                } else {
                    format!("返回原位置 ({})", rp.origin_label)
                },
            ),
        };
        let kbd_hint: Option<&'static str> = if compact {
            None
        } else if cfg!(target_os = "macos") {
            Some("⌘[")
        } else {
            Some("Alt+←")
        };

        let pill_font = body();
        let tw = ctx.fonts_mut(|f| {
            f.layout_no_wrap(main_lbl.clone(), pill_font.clone(), pal.ink_primary)
                .size()
                .x
        });
        let kbd_w = kbd_hint.map_or(0.0, |k| {
            ctx.fonts_mut(|f| {
                f.layout_no_wrap(k.to_owned(), shortcut_font(), pal.ink_muted)
                    .size()
                    .x
            }) + 16.0
        });
        let main_w = (15.5 + 7.0 + tw + if kbd_w > 0.0 { 8.0 + kbd_w } else { 0.0 } + 4.0).ceil();
        let pill_w = (main_w + 6.0 + 22.0 + 20.0).ceil();
        let pill_h = 34.0;

        let pill_pos = if in_reading_mode {
            // Sit cleanly above the bottom reading bar, centered horizontally inside `bounds_rect`
            Pos2::new(
                (bounds_rect.center().x - pill_w * 0.5)
                    .clamp(bounds_rect.left() + 12.0, (bounds_rect.right() - pill_w - 12.0).max(bounds_rect.left() + 12.0)),
                (bounds_rect.bottom() - pill_h - 48.0).max(bounds_rect.top() + 12.0),
            )
        } else {
            // PDF Canvas: bottom-right corner
            Pos2::new(
                (bounds_rect.right() - pill_w - 20.0).max(bounds_rect.left() + 12.0),
                (bounds_rect.bottom() - pill_h - 18.0).max(bounds_rect.top() + 12.0),
            )
        };

        let mut do_return = false;
        let mut do_dismiss = false;
        let area_resp = egui::Area::new(Id::new(("return_origin_pill", doc_id)))
            .order(Order::Foreground)
            .fixed_pos(pill_pos.round())
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(PILL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (main_r, main_resp) =
                                ui.allocate_exact_size(Vec2::new(main_w, 26.0), Sense::click());
                            let ink = if main_resp.hovered() {
                                pal.accent_ink
                            } else {
                                pal.ink_primary
                            };
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(main_r.left() + 8.0, main_r.center().y),
                                    Vec2::splat(15.0),
                                ),
                                ico,
                                ink,
                            );
                            ui.painter().text(
                                Pos2::new(main_r.left() + 22.5, main_r.center().y),
                                Align2::LEFT_CENTER,
                                &main_lbl,
                                pill_font.clone(),
                                ink,
                            );
                            if let Some(k) = kbd_hint {
                                let kr = Rect::from_min_size(
                                    Pos2::new(main_r.left() + 22.5 + tw + 8.0, main_r.center().y - 9.5),
                                    Vec2::new(kbd_w - 4.0, 19.0),
                                );
                                ui.painter().rect_filled(kr, MICRO_RADIUS, pal.bg_subtle);
                                ui.painter().text(
                                    kr.center(),
                                    Align2::CENTER_CENTER,
                                    k,
                                    shortcut_font(),
                                    pal.ink_muted,
                                );
                            }
                            if main_resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                do_return = true;
                            }
                            if icon_button_sized(
                                ui,
                                pal,
                                Icon::Close,
                                Vec2::splat(22.0),
                                11.0,
                                false,
                                true,
                                if is_en { "Dismiss" } else { "关闭提示" },
                            )
                            .clicked()
                            {
                                do_dismiss = true;
                            }
                        });
                    });
            });

        let pill_hovered = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| area_resp.response.rect.expand(6.0).contains(p));

        if do_return {
            match rp.kind {
                ReturnPromptKind::ReadingMode => {
                    self.toggle_reading_mode();
                }
                ReturnPromptKind::JumpOrigin => {
                    if let Some(tab) = self.current_tab_mut() {
                        tab.execute_return_from_prompt();
                    }
                }
            }
        } else if do_dismiss {
            // Explicit dismiss: NEVER re-offer!
            self.tabs[self.active_tab].return_prompt = None;
        } else if rp.kind == ReturnPromptKind::JumpOrigin {
            // Auto-timeout timer (pauses cleanly while user hovers the pill!)
            if let Some(ref mut cur_rp) = self.tabs[self.active_tab].return_prompt {
                match &mut cur_rp.phase {
                    ReturnPromptPhase::InitialVisible { shown_at } => {
                        if pill_hovered {
                            *shown_at = now_t - (INITIAL_SHOW_SECS - 2.5).max(0.0);
                        } else {
                            let rem = INITIAL_SHOW_SECS - (now_t - *shown_at);
                            if rem <= 0.0 {
                                cur_rp.phase = ReturnPromptPhase::Dormant {
                                    hidden_at: now_t,
                                    scroll_gestures: 0,
                                    travel_px: 0.0,
                                    spread_turns: 0,
                                    last_gesture_at: 0.0,
                                    saw_down: false,
                                    saw_up: false,
                                };
                                ctx.request_repaint();
                            } else {
                                ctx.request_repaint_after(std::time::Duration::from_millis(
                                    (rem.min(0.5) * 1000.0) as u64,
                                ));
                            }
                        }
                    }
                    ReturnPromptPhase::Reoffered { shown_at } => {
                        if pill_hovered {
                            *shown_at = now_t - (REOFFER_SHOW_SECS - 2.5).max(0.0);
                        } else {
                            let rem = REOFFER_SHOW_SECS - (now_t - *shown_at);
                            if rem <= 0.0 {
                                // Second offer expired -> disappear forever!
                                self.tabs[self.active_tab].return_prompt = None;
                                ctx.request_repaint();
                            } else {
                                ctx.request_repaint_after(std::time::Duration::from_millis(
                                    (rem.min(0.5) * 1000.0) as u64,
                                ));
                            }
                        }
                    }
                    ReturnPromptPhase::Dormant { .. } => {}
                }
            }
        }
    }

    pub(super) fn switch_to_tab(&mut self, idx: usize) {
        let was_home = self.current_tab().is_some_and(|t| t.is_blank);
        self.active_tab = idx;
        self.context_menu = None;
        self.context_submenu = None;
        self.toolbar_dropdown = None;
        self.autoscroll_anchor = None;
        self.reading_selection = None;
        self.reading_drag_origin = None;
        self.reading_inspect_anno = None;
        self.reading_focus_note_id = None;
        self.reading_dock_popover = None;
        self.immersive_engaged = false;
        self.immersive_peek = false;
        if self.tabs[idx].is_note_wall {
            self.doc_find_open = false;
        } else if self.tabs[idx].is_blank {
            self.doc_nav_panel = None;
            self.doc_find_open = false;
        } else if was_home && !self.sidebar_open && self.settings.open_sidebar_by_default {
            self.doc_nav_panel = Some(DocNavPanel::Pages);
        }
    }
}

fn option(
    ui: &mut Ui,
    pal: &ThemePalette,
    icon: Icon,
    text: &str,
    selected: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.09);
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
    let icon_color = if selected || resp.hovered() {
        pal.ink_primary
    } else {
        pal.ink_secondary
    };
    let l = rect.left_center();
    paint_icon(
        p,
        Rect::from_center_size(l + Vec2::new(18.0, 0.0), Vec2::splat(16.0)),
        icon,
        icon_color,
    );
    p.text(
        l + Vec2::new(38.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        body(),
        pal.ink_primary,
    );
    if selected {
        paint_thin_checkmark(p, rect.right_center() - Vec2::new(15.0, 0.0), pal.accent_ink);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Reserve space for the list button only when the tabs cannot all fit.
pub(super) fn tab_window(
    width: f32,
    count: usize,
    active: usize,
    first: &mut usize,
) -> (usize, f32) {
    let capacity = |w: f32| (((w + TAB_GAP) / (112.0 + TAB_GAP)).floor() as usize).max(1);
    let available = if count > capacity(width) {
        width - LIST_WIDTH
    } else {
        width
    };
    let visible = count.min(capacity(available));
    // Clamp into the range of windows that contain the active tab.
    let last_start = count.saturating_sub(visible).min(active);
    let earliest = (active + 1).saturating_sub(visible).min(last_start);
    *first = (*first).clamp(earliest, last_start);
    let tab_width = (available + TAB_GAP) / visible.max(1) as f32 - TAB_GAP;
    (visible, tab_width.clamp(72.0, 224.0))
}

pub(super) const TAB_GAP: f32 = 4.0;
pub(super) const LIST_WIDTH: f32 = 36.0;
