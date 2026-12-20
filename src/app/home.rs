//! Start page. File menus use the same actions as the library sidebar.
use super::*;
use std::path::Path;

const TILE_GAP: f32 = 20.0;
const COVER_HEIGHT: f32 = 206.0;
const TILE_HEIGHT: f32 = 294.0;

struct Shelf {
    cols: usize,
    tile_width: f32,
    width: f32,
}

impl Shelf {
    fn fit(available: f32) -> Self {
        let space = (available - 64.0).clamp(140.0, 760.0);
        let cols = (((space + TILE_GAP) / (144.0 + TILE_GAP)).floor() as usize).clamp(1, 4);
        let tile_width = ((space + TILE_GAP) / cols as f32 - TILE_GAP)
            .floor()
            .min(162.0);
        let width = (tile_width + TILE_GAP) * cols as f32 - TILE_GAP;
        Self {
            cols,
            tile_width,
            width,
        }
    }
}

fn measure_open_button_width(ui: &Ui, label: &str, min_w: f32) -> f32 {
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), body(), Color32::WHITE)
        .size()
        .x;
    // 18px icon + 8px gap + label + 32px horizontal padding
    (text_w + 58.0).ceil().max(min_w)
}

fn open_button(ui: &mut Ui, pal: &ThemePalette, rect: Rect, label: &str, tip: &str) -> bool {
    let resp = ui.interact(rect, ui.make_persistent_id("home_open"), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, PILL_RADIUS, pal.bg_home_action);
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, PILL_RADIUS, pal.active_gray);
    } else if resp.hovered() {
        p.rect_filled(rect, PILL_RADIUS, pal.hover_gray);
    }
    let galley = p.layout_no_wrap(label.to_owned(), body(), pal.ink_primary);
    let icon_sz = 18.0;
    let gap = 7.0;
    let total_w = icon_sz + gap + galley.size().x;
    let start_x = (rect.center().x - total_w * 0.5).round();
    paint_icon(
        p,
        Rect::from_center_size(Pos2::new(start_x + icon_sz * 0.5, rect.center().y), Vec2::splat(icon_sz)),
        Icon::Open,
        pal.ink_primary,
    );
    p.galley(
        Pos2::new(start_x + icon_sz + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        pal.ink_primary,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

impl TocoReaderApp {
    pub(super) fn show_welcome_state(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let dedicated = self.on_recent_tab();
        let mut recents = self.settings.recent_files.clone();
        if self.recent_sort_by_name {
            recents.sort_by(|a, b| {
                self.settings
                    .display_label_for_path(a)
                    .to_lowercase()
                    .cmp(&self.settings.display_label_for_path(b).to_lowercase())
            });
        }
        for path in &recents {
            if !self.recent_covers.contains_key(path)
                && self.requested_recent_covers.insert(path.clone())
            {
                self.engine
                    .send(EngineCommand::RenderRecentCover { path: path.clone() });
            }
        }
        let viewport = ui.max_rect();
        if dedicated && recents.is_empty() {
            let p = ui.painter();
            let center = viewport.center() - Vec2::new(0.0, viewport.height().min(800.0) * 0.05);
            paint_icon(
                p,
                Rect::from_center_size(center - Vec2::new(0.0, 48.0), Vec2::splat(28.0)),
                Icon::Recent,
                pal.ink_muted,
            );
            p.text(
                center - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                t.no_recent_title,
                heading(18.0),
                pal.ink_primary,
            );
            p.text(
                center + Vec2::new(0.0, 18.0),
                Align2::CENTER_CENTER,
                t.no_recent_hint,
                body(),
                pal.ink_muted,
            );
            let btn_w = measure_open_button_width(ui, t.open_file, 140.0);
            let button =
                Rect::from_center_size(center + Vec2::new(0.0, 62.0), Vec2::new(btn_w, 38.0));
            if open_button(ui, pal, button, t.open_file, &strip_shortcut_when_no_alt(ui.ctx(), t.open_file_tip)) {
                self.open_files_dialog();
            }
        } else if recents.is_empty() {
            // A single action and wordmark form one centered group, even with the library open.
            let p = ui.painter();
            let center = viewport.center() - Vec2::new(0.0, viewport.height().min(800.0) * 0.055);
            let title = p.layout_no_wrap("TocoReader".into(), heading(28.0), pal.ink_primary);
            let x = center.x - (title.size().x + 48.0) * 0.5;
            let y = center.y - 52.0;
            paint_icon(
                p,
                Rect::from_center_size(Pos2::new(x + 18.0, y), Vec2::splat(36.0)),
                Icon::BrandMark,
                if pal.dark {
                    Color32::WHITE
                } else {
                    Color32::from_gray(20)
                },
            );
            p.galley(
                Pos2::new(x + 48.0, y - title.size().y * 0.5),
                title,
                pal.ink_primary,
            );
            p.text(
                center + Vec2::new(0.0, 58.0),
                Align2::CENTER_CENTER,
                t.home_empty_subtitle,
                body(),
                pal.ink_muted,
            );
            let btn_w = measure_open_button_width(ui, t.open_file, 140.0);
            let button =
                Rect::from_center_size(center + Vec2::new(0.0, 12.0), Vec2::new(btn_w, 40.0));
            if open_button(ui, pal, button, t.open_file, &strip_shortcut_when_no_alt(ui.ctx(), t.open_file_tip)) {
                self.open_files_dialog();
            }
        } else {
            let mut open_path = None;
            let mut browse = false;
            let mut toggle_sort = false;
            let mut clear_recent = false;
            ScrollArea::vertical()
                .id_salt("recent_shelf")
                .animated(false)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let shelf = Shelf::fit(ui.available_width());
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.add_space((viewport.height() * 0.08).clamp(32.0, 80.0));
                    let (header, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
                    let header =
                        Rect::from_center_size(header.center(), Vec2::new(shelf.width, 40.0));
                    ui.painter().text(
                        header.left_center() + Vec2::new(8.0, 0.0),
                        Align2::LEFT_CENTER,
                        t.recent_open_heading,
                        heading(21.0),
                        pal.ink_primary,
                    );
                    let btn_w = measure_open_button_width(ui, t.open_file, 116.0);
                    let button = Rect::from_min_size(
                        Pos2::new(header.right() - btn_w - 8.0, header.center().y - 18.0),
                        Vec2::new(btn_w, 36.0),
                    );
                    browse = open_button(ui, pal, button, t.open_file, &strip_shortcut_when_no_alt(ui.ctx(), t.open_file_tip));
                    if dedicated {
                        let confirm_id = Id::new("recent_tab_clear_confirm");
                        let confirming: bool = ui
                            .ctx()
                            .data(|d| d.get_temp::<bool>(confirm_id))
                            .unwrap_or(false);
                        let clear_w = if confirming {
                            let lbl = if is_en { "Confirm Clear" } else { "确认清空" };
                            ui.painter()
                                .layout_no_wrap(lbl.to_owned(), caption(), pal.ink_primary)
                                .size()
                                .x
                                + 20.0
                        } else {
                            30.0
                        };
                        let clear_r = Rect::from_min_size(
                            Pos2::new(button.left() - 8.0 - clear_w, header.center().y - 15.0),
                            Vec2::new(clear_w, 30.0),
                        );
                        let cresp = ui
                            .interact(clear_r, Id::new("recent_tab_clear"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let cresp = if confirming {
                            cresp
                        } else {
                            cresp.on_hover_text(t.clear_recent_history)
                        };
                        if confirming {
                            let danger = Color32::from_rgb(218, 68, 76);
                            ui.painter().rect_filled(
                                clear_r,
                                CONTROL_RADIUS,
                                with_alpha_factor(danger, if cresp.hovered() { 0.18 } else { 0.11 }),
                            );
                            ui.painter().text(
                                clear_r.center(),
                                Align2::CENTER_CENTER,
                                if is_en { "Confirm Clear" } else { "确认清空" },
                                caption(),
                                danger,
                            );
                        } else {
                            if cresp.hovered() {
                                ui.painter()
                                    .rect_filled(clear_r, CONTROL_RADIUS, pal.hover_gray);
                            }
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(clear_r.center(), Vec2::splat(15.0)),
                                Icon::Trash,
                                if cresp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_secondary
                                },
                            );
                        }
                        if cresp.clicked() {
                            if confirming {
                                clear_recent = true;
                                ui.ctx().data_mut(|d| d.insert_temp(confirm_id, false));
                            } else {
                                ui.ctx().data_mut(|d| d.insert_temp(confirm_id, true));
                            }
                        } else if confirming && cresp.clicked_elsewhere() {
                            ui.ctx().data_mut(|d| d.insert_temp(confirm_id, false));
                        }

                        let sort_r = Rect::from_center_size(
                            Pos2::new(clear_r.left() - 20.0, header.center().y),
                            Vec2::splat(30.0),
                        );
                        let sort_tip = if self.recent_sort_by_name {
                            if is_en { "Sort: Name (click for Recent)" } else { "当前按名称排序（点击按最近排序）" }
                        } else if is_en {
                            "Sort: Recent (click for Name)"
                        } else {
                            "当前按最近排序（点击按名称排序）"
                        };
                        let sresp = ui
                            .interact(sort_r, Id::new("recent_tab_sort"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(sort_tip);
                        if self.recent_sort_by_name {
                            ui.painter().rect_filled(sort_r, CONTROL_RADIUS, pal.active_gray);
                        } else if sresp.hovered() {
                            ui.painter().rect_filled(sort_r, CONTROL_RADIUS, pal.hover_gray);
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(sort_r.center(), Vec2::splat(15.5)),
                            Icon::Sort,
                            if self.recent_sort_by_name || sresp.hovered() {
                                pal.ink_primary
                            } else {
                                pal.ink_secondary
                            },
                        );
                        if sresp.clicked() {
                            toggle_sort = true;
                        }
                    }
                    ui.add_space(24.0);
                    for paths in recents.chunks(shelf.cols) {
                        let (row, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), TILE_HEIGHT),
                            Sense::hover(),
                        );
                        let start = row.center().x - shelf.width * 0.5;
                        for (idx, path) in paths.iter().enumerate() {
                            let x = start + idx as f32 * (shelf.tile_width + TILE_GAP);
                            let tile = Rect::from_min_size(
                                Pos2::new(x, row.top()),
                                Vec2::new(shelf.tile_width, TILE_HEIGHT),
                            );
                            if self.recent_tile(ui, pal, tile, path) {
                                open_path = Some(path.clone());
                            }
                        }
                        ui.add_space(TILE_GAP);
                    }
                    ui.add_space(24.0);
                });
            if toggle_sort {
                self.recent_sort_by_name = !self.recent_sort_by_name;
            }
            if clear_recent {
                self.settings.recent_files.clear();
                self.settings.save();
            }
            if browse {
                self.open_files_dialog();
            }
            if let Some(path) = open_path {
                self.open_file_path(path);
            }
        }

        if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ui.painter();
            p.rect_filled(
                viewport,
                CornerRadius::ZERO,
                with_alpha_factor(pal.bg_surface, 0.9),
            );
            p.rect_stroke(
                viewport.shrink(20.0),
                POPOVER_RADIUS,
                Stroke::new(1.5, pal.accent_ink),
                StrokeKind::Inside,
            );
            let drop_msg = tr_r(self.lang(), "松开鼠标打开文档", "Drop to open document");
            p.text(
                viewport.center(),
                Align2::CENTER_CENTER,
                drop_msg,
                heading(18.0),
                pal.accent_ink,
            );
        }
    }

    fn recent_tile(&mut self, ui: &mut Ui, pal: &ThemePalette, rect: Rect, path: &Path) -> bool {
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let id = ui.make_persistent_id(("recent", path));
        let card = ui.interact(rect, id, Sense::click());
        let more_rect =
            Rect::from_center_size(rect.right_top() + Vec2::new(-18.0, 18.0), Vec2::splat(28.0));
        let more = ui
            .interact(more_rect, id.with("actions"), Sense::click())
            .on_hover_text(self.tr().categorize_and_more);
        let open = matches!(&self.library_menu, Some(LibraryMenuKind::RecentCard {path: other, ..}) if other == path);
        let hovered = card.hovered() || more.hovered() || open;
        let amount = ui
            .ctx()
            .animate_bool_with_time(id.with("hover"), hovered, 0.12);
        let p = ui.painter();
        let tile_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), COVER_HEIGHT));
        let card_radius = CornerRadius::same(12);
        p.rect_filled(tile_rect, card_radius, pal.bg_card);
        if amount > 0.01 {
            p.rect_filled(
                tile_rect,
                card_radius,
                with_alpha_factor(pal.hover_gray, amount * 1.4),
            );
            p.rect_stroke(
                tile_rect,
                card_radius,
                Stroke::new(1.0, with_alpha_factor(pal.line_strong, amount * 0.75)),
                StrokeKind::Inside,
            );
        }

        let preview = tile_rect.shrink2(Vec2::new(14.0, 13.0));
        let tex = self.recent_covers.get_mut(path).map(|(t, last_used)| {
            *last_used = self.frame_counter;
            t.clone()
        });
        let size = tex
            .as_ref()
            .map(|t| t.size_vec2())
            .unwrap_or(Vec2::new(105.0, 140.0));
        let scale = (preview.width() / size.x.max(1.0)).min(preview.height() / size.y.max(1.0));
        let lift_y = -1.5 * amount;
        let paper = Rect::from_center_size(preview.center() + Vec2::new(0.0, lift_y), size * scale);
        paint_paper_edge(p, paper, pal);
        if let Some(t) = tex {
            p.rect_filled(paper, MICRO_RADIUS, Color32::WHITE);
            p.image(
                t.id(),
                paper,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            p.rect_filled(paper, MICRO_RADIUS, pal.bg_subtle);
            paint_icon(
                p,
                Rect::from_center_size(paper.center(), Vec2::splat(24.0)),
                Icon::Document,
                pal.ink_muted,
            );
        }

        // Reading progress bar & quiet progress metadata (moved cleanly out of left sidebar into Recent cards!)
        let is_en = self.lang() == ResolvedLang::EnUs;
        let doc_st = self.settings.get_doc_state(path).cloned();
        let (prog_frac, prog_label): (f32, Option<String>) = match doc_st {
            Some(ref ds) if ds.status == crate::settings::ReadingStatus::Finished => {
                (1.0, Some(if is_en { "Finished".into() } else { "已读".into() }))
            }
            Some(ref ds) if ds.total_pages > 1 => {
                let frac = ((ds.page + 1) as f32 / ds.total_pages as f32).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round().clamp(1.0, 100.0) as i32;
                let lbl = if is_en {
                    format!("{pct}% · P.{}/{}", ds.page + 1, ds.total_pages)
                } else {
                    format!("{pct}% · 第 {}/{} 页", ds.page + 1, ds.total_pages)
                };
                (frac, Some(lbl))
            }
            Some(ref ds) if ds.status == crate::settings::ReadingStatus::ToRead => {
                (0.0, Some(if is_en { "To Read".into() } else { "待读".into() }))
            }
            _ => (0.0, None),
        };
        if prog_frac > 0.005 {
            let track_r = Rect::from_min_max(
                Pos2::new(tile_rect.left() + 14.0, tile_rect.bottom() - 6.0),
                Pos2::new(tile_rect.right() - 14.0, tile_rect.bottom() - 3.5),
            );
            p.rect_filled(track_r, 1.5, pal.line_strong);
            let fill_w = (track_r.width() * prog_frac).clamp(4.0, track_r.width());
            p.rect_filled(
                Rect::from_min_size(track_r.min, Vec2::new(fill_w, track_r.height())),
                1.5,
                if prog_frac >= 0.999 {
                    AnnoColor::Sage.swatch()
                } else {
                    pal.brand_accent
                },
            );
        }

        let name = self.settings.display_label_for_path(path);
        let (first, second) =
            layout_two_line_filename_end_priority(p, &name, &body(), rect.width() - 8.0);
        let ink = if hovered {
            pal.ink_primary
        } else {
            lerp_color(pal.ink_secondary, pal.ink_primary, 0.78)
        };
        let mut at = rect.center_top() + Vec2::new(0.0, COVER_HEIGHT + 16.0);
        p.text(at, Align2::CENTER_CENTER, first, body(), ink);
        if let Some(line) = second {
            at.y += 17.5;
            p.text(at, Align2::CENTER_CENTER, line, body(), ink);
        }
        // Subtle reading progress line right under title
        if let Some(ref plbl) = prog_label {
            at.y += 17.5;
            p.text(
                at,
                Align2::CENTER_CENTER,
                plbl,
                tabular_caption(),
                with_alpha_factor(pal.ink_muted, 0.90),
            );
        }
        if let Some(col) = self.settings.collection_for_path(path) {
            at.y += 17.0;
            let name = truncate_to_width(p, &col.name, &caption(), rect.width() - 36.0);
            let text = p.layout_no_wrap(name, caption(), pal.ink_muted);
            let x = at.x - (text.size().x + 18.0) * 0.5;
            paint_category_icon(
                p,
                Rect::from_center_size(Pos2::new(x + 7.0, at.y), Vec2::splat(13.5)),
                col.resolved_icon_key(),
                1.85,
                col.resolved_color(pal.dark),
            );
            p.galley(
                Pos2::new(x + 18.0, at.y - text.size().y * 0.5),
                text,
                pal.ink_muted,
            );
        }
        // Root-cause fix: ALWAYS use an opaque neutral pill fill on hover (NEVER translucent `pal.active_gray`!)
        if hovered {
            let btn_bg = if more.hovered() || open {
                if pal.dark { Color32::from_gray(70) } else { Color32::from_gray(236) }
            } else if pal.dark {
                Color32::from_gray(48)
            } else {
                Color32::from_gray(252)
            };
            let btn_border = if pal.dark {
                Color32::from_white_alpha(26)
            } else {
                Color32::from_black_alpha(22)
            };
            p.circle_filled(more_rect.center(), 13.0, btn_bg);
            p.circle_stroke(more_rect.center(), 13.0, Stroke::new(1.0, btn_border));
            paint_icon(
                p,
                Rect::from_center_size(more_rect.center(), Vec2::splat(14.5)),
                Icon::More,
                if more.hovered() || open {
                    pal.ink_primary
                } else {
                    pal.ink_secondary
                },
            );
        }
        if more.clicked() || card.secondary_clicked() {
            let (pos, trigger) = if more.clicked() {
                (more_rect.right_bottom() + Vec2::new(4.0, 0.0), more_rect)
            } else {
                (
                    card.interact_pointer_pos().unwrap_or(rect.center()),
                    Rect::NOTHING,
                )
            };
            self.library_menu = (!(more.clicked() && open)).then(|| LibraryMenuKind::RecentCard {
                path: path.to_owned(),
                pos,
                trigger,
                show_move_submenu: false,
            });
            return false;
        }
        card.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(path.to_string_lossy())
            .clicked()
    }
}
