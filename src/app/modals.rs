//! Modal dialogs and transient overlays: properties, close confirmation, theme sync preview, password, and toasts.
use super::*;

impl TocoReaderApp {

    pub(super) fn show_properties_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let anim_t = ctx.animate_bool_with_time(
            Id::new("props_modal_anim"),
            self.properties_open,
            0.16,
        );
        if anim_t <= 0.01 {
            return;
        }
        let Some(meta) = self.current_tab().and_then(|t| t.meta.clone()) else {
            self.properties_open = false;
            return;
        };
        let cur_page = self.tabs[self.active_tab].current_page;
        let (pw, ph) = meta
            .page_sizes
            .get(cur_page)
            .copied()
            .map(|s| (s[0], s[1]))
            .unwrap_or((595.0, 842.0));
        let pw_mm = pw * 25.4 / 72.0;
        let ph_mm = ph * 25.4 / 72.0;

        let ease = ease_out_cubic(anim_t);
        let rise_y = (1.0 - ease) * 10.0;

        let screen = ctx.content_rect();
        egui::Area::new(Id::new("props_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    with_alpha_factor(pal.modal_backdrop, ease),
                );
                if resp.clicked() {
                    self.properties_open = false;
                }
            });

        let w = 468.0f32.min(screen.width() - 48.0);
        let h = 330.0;
        let pos = Pos2::new(
            (screen.center().x - w * 0.5).round(),
            (screen.center().y - h * 0.5 + rise_y).round(),
        );

        egui::Area::new(Id::new("props_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(w, h));
                        ui.set_max_size(Vec2::new(w, h));
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        let (h_rect, _) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::hover());
                        {
                            let p = ui.painter();
                            paint_icon(
                                p,
                                Rect::from_center_size(
                                    Pos2::new(h_rect.left() + 22.0, h_rect.center().y),
                                    Vec2::splat(14.0),
                                ),
                                Icon::Info,
                                pal.ink_secondary,
                            );
                            p.text(
                                Pos2::new(h_rect.left() + 38.0, h_rect.center().y),
                                Align2::LEFT_CENTER,
                                t.doc_properties,
                                heading(14.0),
                                pal.ink_primary,
                            );
                        }
                        let cr = Rect::from_center_size(
                            Pos2::new(h_rect.right() - 20.0, h_rect.center().y),
                            Vec2::splat(26.0),
                        );
                        let cresp = ui
                            .interact(cr, Id::new("props_close"), Sense::click())
                            .on_hover_text(t.close);
                        let c_hov = ui.ctx().animate_bool_with_time(
                            Id::new("props_close_hov"),
                            cresp.hovered(),
                            0.10,
                        );
                        if c_hov > 0.01 {
                            ui.painter().rect_filled(
                                cr,
                                CONTROL_RADIUS,
                                with_alpha_factor(pal.hover_gray, c_hov),
                            );
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(cr.center(), Vec2::splat(10.5)),
                            Icon::Close,
                            lerp_color(pal.ink_secondary, pal.ink_primary, c_hov),
                        );
                        if cresp.clicked() {
                            self.properties_open = false;
                        }

                        Frame::NONE.inner_margin(Margin::same(18)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            let pages_str = if meta.kind.is_flow_native() {
                                if is_en {
                                    format!("{} sections", meta.page_sizes.len())
                                } else {
                                    format!("{} 节", meta.page_sizes.len())
                                }
                            } else if is_en {
                                format!("{} pages", meta.page_sizes.len())
                            } else {
                                format!("{} 页", meta.page_sizes.len())
                            };
                            let mut rows: Vec<(&str, String)> = vec![
                                (t.prop_filename, meta.display_name.clone()),
                                (
                                    t.prop_path,
                                    meta.path
                                        .as_ref()
                                        .map(|p| p.to_string_lossy().to_string())
                                        .unwrap_or_else(|| t.prop_memory_doc.into()),
                                ),
                                (t.prop_size, format_file_size(meta.file_size)),
                                (t.prop_pages, pages_str),
                            ];
                            if meta.kind.is_fixed_layout() {
                                rows.push((
                                    t.prop_page_size,
                                    format!("{pw_mm:.1} × {ph_mm:.1} mm ({pw:.0} × {ph:.0} pt)"),
                                ));
                            }
                            rows.push((
                                if meta.kind == DocumentKind::Pdf {
                                    t.prop_pdf_version
                                } else if is_en {
                                    "Format"
                                } else {
                                    "文件格式"
                                },
                                if meta.kind == DocumentKind::Pdf {
                                    meta.pdf_version.clone()
                                } else {
                                    meta.kind.label(self.lang()).to_owned()
                                },
                            ));
                            rows.push((
                                t.prop_title,
                                meta.title.clone().unwrap_or_else(|| "—".into()),
                            ));
                            rows.push((
                                t.prop_author,
                                meta.author.clone().unwrap_or_else(|| "—".into()),
                            ));
                            rows.push((
                                t.prop_creator,
                                meta.creator.clone().unwrap_or_else(|| "—".into()),
                            ));

                            let font = tabular_caption();
                            let label_col_w = if is_en { 98.0 } else { 88.0 };
                            for (k, v) in rows {
                                let avail_w = ui.available_width();
                                let (rr, _) =
                                    ui.allocate_exact_size(Vec2::new(avail_w, 22.0), Sense::hover());
                                let p = ui.painter();
                                p.text(
                                    Pos2::new(rr.left(), rr.center().y),
                                    Align2::LEFT_CENTER,
                                    k,
                                    caption(),
                                    pal.ink_muted,
                                );
                                let clipped = truncate_to_width(
                                    p,
                                    &v,
                                    &font,
                                    (rr.width() - label_col_w - 8.0).max(60.0),
                                );
                                p.text(
                                    Pos2::new(rr.left() + label_col_w, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    clipped,
                                    font.clone(),
                                    pal.ink_primary,
                                );
                            }
                        });
                    });
            });
    }



    pub(super) fn show_toast_overlay(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let now = ctx.input(|i| i.time);
        if let Some((msg, expire, centered)) = &self.toast_msg {
            if now > *expire {
                self.toast_msg = None;
                return;
            }
            let remaining = (*expire - now) as f32;
            let alpha = (remaining / 0.30).clamp(0.0, 1.0);
            let (anchor, offset, font_sz, margin) = if *centered {
                (Align2::CENTER_CENTER, Vec2::ZERO, 14.0, Margin::symmetric(22, 12))
            } else {
                (
                    Align2::CENTER_BOTTOM,
                    Vec2::new(0.0, -20.0),
                    12.5,
                    Margin::symmetric(16, 8),
                )
            };
            let bg = if *centered {
                with_alpha_factor(pal.bg_popover, alpha * 0.96)
            } else {
                with_alpha_factor(pal.ink_primary, alpha)
            };
            let fg = if *centered {
                with_alpha_factor(pal.ink_primary, alpha)
            } else {
                with_alpha_factor(pal.bg_surface, alpha)
            };
            let stroke = if *centered {
                Stroke::new(1.0, with_alpha_factor(pal.line_strong, alpha))
            } else {
                Stroke::NONE
            };
            let screen_w = ctx.content_rect().width();
            let max_text_w = (screen_w - 96.0).clamp(220.0, 640.0);
            egui::Area::new(Id::new("tocoreader_toast"))
                .order(Order::Tooltip)
                .anchor(anchor, offset)
                .interactable(false)
                .show(ctx, |ui| {
                    Frame::NONE
                        .fill(bg)
                        .corner_radius(if *centered { POPOVER_RADIUS } else { PILL_RADIUS })
                        .stroke(stroke)
                        .shadow(pal.popover_shadow)
                        .inner_margin(margin)
                        .show(ui, |ui| {
                            let font = FontId::proportional(font_sz);
                            let natural_w = ui
                                .painter()
                                .layout_no_wrap(msg.clone(), font, fg)
                                .size()
                                .x;
                            // Explicit width prevents egui's anchored Area from squeezing toasts into a narrow vertical column
                            ui.set_width((natural_w + 4.0).min(max_text_w));
                            ui.add(
                                egui::Label::new(RichText::new(msg).size(font_sz).color(fg))
                                    .wrap_mode(egui::TextWrapMode::Wrap),
                            );
                        });
                });
            ctx.request_repaint();
        }
    }

    pub(super) fn show_close_confirm_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(pending) = self.pending_close.clone() else {
            return;
        };
        let screen = ctx.content_rect();
        egui::Area::new(Id::new("close_confirm_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    self.pending_close = None;
                }
            });

        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let PendingClose::Tabs {
            doc_ids,
            close_window_after,
            save_errors,
        } = pending;
        let doc_names: Vec<String> = doc_ids
            .iter()
            .filter_map(|&did| {
                self.tabs
                    .iter()
                    .find(|tb| tb.doc_id == did)
                    .map(|tb| tb.display_name().to_owned())
            })
            .collect();
        let has_errors = !save_errors.is_empty();
        let w = 468.0f32.min(screen.width() - 48.0);
        let h = if has_errors {
            (224.0 + (save_errors.len().min(4) as f32) * 28.0).min(screen.height() - 60.0)
        } else if doc_names.len() > 1 {
            (188.0 + (doc_names.len().min(5) as f32) * 20.0).min(screen.height() - 60.0)
        } else {
            174.0
        };
        let pos = Pos2::new(
            (screen.center().x - w * 0.5).round(),
            (screen.center().y - h * 0.5).round(),
        );
        let title_str = if has_errors {
            if is_en {
                "Unable to Save Some Notes"
            } else {
                "部分批注无法写入原文件夹"
            }
        } else {
            t.save_changes_title
        };
        let msg = if has_errors {
            if is_en {
                "Your latest notes are still kept safely in this window. Retry, export a backup copy, or continue editing."
            } else {
                "最新笔记仍安全保留在当前窗口中。您可以重试、另存批注副本或继续编辑。"
            }
            .to_owned()
        } else if doc_names.len() == 1 && !close_window_after {
            let name = &doc_names[0];
            if is_en {
                format!("Save annotation changes to \"{name}\"?")
            } else {
                format!("是否保存对「{name}」的未保存标注修改？")
            }
        } else if is_en {
            format!(
                "Save unsaved annotation changes across {} document(s)?",
                doc_names.len()
            )
        } else {
            format!(
                "以下 {} 个文档有尚未写入磁盘的标注修改，是否先保存？",
                doc_names.len()
            )
        };

        let mut action: Option<u8> = None; // 0=cancel, 1=discard, 2=save/retry, 3=save_backup_copy
        egui::Area::new(Id::new("close_confirm_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(w - 44.0, h - 44.0));
                        ui.set_max_size(Vec2::new(w - 44.0, h - 44.0));
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.label(
                            RichText::new(title_str)
                                .font(heading(16.0))
                                .color(pal.ink_primary),
                        );
                        ui.label(RichText::new(&msg).font(body()).color(pal.ink_secondary));

                        if has_errors {
                            for (_, name, err) in save_errors.iter().take(4) {
                                ui.label(
                                    RichText::new(format!("• {name}：{err}"))
                                        .font(caption())
                                        .color(Color32::from_rgb(212, 76, 76)),
                                );
                            }
                        } else if doc_names.len() > 1 {
                            for name in doc_names.iter().take(5) {
                                ui.label(
                                    RichText::new(format!("• {name}"))
                                        .font(caption())
                                        .color(pal.ink_muted),
                                );
                            }
                        }

                        ui.add_space(6.0);

                        let measure = |lbl: &str| {
                            (ui.painter()
                                .layout_no_wrap(lbl.to_owned(), body(), pal.ink_primary)
                                .size()
                                .x
                                + 28.0)
                                .max(78.0)
                        };
                        let save_lbl = if has_errors {
                            if is_en { "Retry" } else { "重试" }
                        } else {
                            t.save
                        };
                        let cancel_lbl = if has_errors {
                            if is_en { "Keep Editing" } else { "继续编辑" }
                        } else {
                            t.cancel
                        };
                        let discard_lbl = if has_errors {
                            if is_en { "Discard & Close" } else { "放弃修改" }
                        } else {
                            t.dont_save
                        };
                        let backup_lbl = if is_en { "Save Backup" } else { "另存副本" };

                        let w_save = measure(save_lbl);
                        let w_backup = measure(backup_lbl);
                        let w_discard = measure(discard_lbl);
                        let w_cancel = measure(cancel_lbl);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if dialog_button(ui, pal, save_lbl, true, w_save) {
                                action = Some(2);
                            }
                            if has_errors && dialog_button(ui, pal, backup_lbl, false, w_backup) {
                                action = Some(3);
                            }
                            if dialog_button(ui, pal, discard_lbl, false, w_discard) {
                                action = Some(1);
                            }
                            if dialog_button(ui, pal, cancel_lbl, false, w_cancel) {
                                action = Some(0);
                            }
                        });
                    });
            });

        match action {
            Some(0) => self.pending_close = None,
            Some(1) => self.resolve_pending_close_discard(ctx, doc_ids, close_window_after),
            Some(2) => self.resolve_pending_close_save(ctx, doc_ids, close_window_after),
            Some(3) => {
                if let Some(&first_id) = doc_ids.first()
                    && let Some(pos) = self.tabs.iter().position(|tb| tb.doc_id == first_id)
                {
                    let name = self.tabs[pos].display_name().to_owned();
                    let doc_path = self.tabs[pos].meta.as_ref().and_then(|m| m.path.clone());
                    let store = self.tabs[pos].annotations.clone();
                    if let Some(out) = rfd::FileDialog::new()
                        .set_file_name(format!("{name}.tocoreader-backup.json"))
                        .add_filter("TocoReader Backup", &["json"])
                        .save_file()
                    {
                        match crate::persistence::export_single_book_backup(
                            doc_path.as_deref(),
                            &name,
                            &store,
                            &out,
                        ) {
                            Ok((assets, _)) => {
                                self.show_toast(
                                    ctx,
                                    if is_en {
                                        format!("Saved verifiable backup ({assets} assets)")
                                    } else {
                                        format!("已另存可恢复备份副本（含 {assets} 张附件）")
                                    },
                                );
                            }
                            Err(e) => self.show_toast(ctx, e),
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn show_delete_pages_confirm_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        let Some((doc_id, ref pages)) = self.pending_delete_pages else {
            return;
        };
        let pages = pages.clone();
        let screen = ctx.content_rect();
        egui::Area::new(Id::new("del_pages_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    self.pending_delete_pages = None;
                }
            });

        let is_en = self.lang() == ResolvedLang::EnUs;
        let t = self.tr();
        let w = 412.0f32.min(screen.width() - 48.0);
        let title = if is_en { "Delete Pages?" } else { "确认删除页面？" };
        let preview_nums: String = pages
            .iter()
            .take(6)
            .map(|p| (p + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let more_suffix = if pages.len() > 6 {
            if is_en { "…" } else { " 等" }
        } else {
            ""
        };
        let msg = if is_en {
            format!(
                "Permanently delete {} page(s) ({preview_nums}{more_suffix}) from this PDF file? This modifies the local file directly.",
                pages.len()
            )
        } else {
            format!(
                "将从原 PDF 文件中永久删除 {} 页（第 {preview_nums}{more_suffix} 页），此操作会直接修改本地文件且无法撤销。",
                pages.len()
            )
        };
        let confirm_lbl = if is_en { "Delete" } else { "删除" };

        let mut confirmed = false;
        let mut canceled = false;

        egui::Area::new(Id::new("del_pages_confirm_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width((w - 44.0).max(240.0));
                        ui.spacing_mut().item_spacing.y = 10.0;
                        ui.label(
                            RichText::new(title)
                                .font(heading(16.0))
                                .color(pal.ink_primary),
                        );
                        ui.label(RichText::new(&msg).font(body()).color(pal.ink_secondary));
                        ui.add_space(6.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            // Danger primary pill button
                            let del_w = (ui
                                .painter()
                                .layout_no_wrap(confirm_lbl.to_owned(), body(), Color32::WHITE)
                                .size()
                                .x
                                + 32.0)
                                .max(84.0);
                            let (dr, dresp) =
                                ui.allocate_exact_size(Vec2::new(del_w, 34.0), Sense::click());
                            let dresp = dresp.on_hover_cursor(CursorIcon::PointingHand);
                            let base_red = Color32::from_rgb(214, 62, 68);
                            let fill = if dresp.is_pointer_button_down_on() {
                                Color32::from_rgb(184, 46, 52)
                            } else if dresp.hovered() {
                                Color32::from_rgb(226, 74, 80)
                            } else {
                                base_red
                            };
                            ui.painter().rect_filled(dr, PILL_RADIUS, fill);
                            ui.painter().text(
                                dr.center(),
                                Align2::CENTER_CENTER,
                                confirm_lbl,
                                body(),
                                Color32::WHITE,
                            );
                            if dresp.clicked() {
                                confirmed = true;
                            }
                            let cancel_w = (ui
                                .painter()
                                .layout_no_wrap(t.cancel.to_owned(), body(), pal.ink_primary)
                                .size()
                                .x
                                + 32.0)
                                .max(84.0);
                            if dialog_button(ui, pal, t.cancel, false, cancel_w) {
                                canceled = true;
                            }
                        });
                    });
            });

        if canceled {
            self.pending_delete_pages = None;
        } else if confirmed {
            self.pending_delete_pages = None;
            if self.current_tab().is_some_and(|t| t.doc_id == doc_id) {
                self.organize_delete_pages(ctx, &pages);
            }
        }
    }

    pub(super) fn show_busy_op_pill(&self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(status) = self
            .current_tab()
            .and_then(|t| self.busy_docs.get(&t.doc_id))
            .or_else(|| self.busy_docs.values().next())
        else {
            return;
        };
        egui::Area::new(Id::new("tocoreader_busy_pill"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -56.0))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(PILL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.spinner();
                            ui.label(
                                RichText::new(status)
                                    .font(caption())
                                    .color(pal.ink_primary),
                            );
                        });
                    });
            });
    }

    pub(super) fn ensure_theme_preview_textures(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<(TextureHandle, TextureHandle)> {
        // Ignore blank home tabs & unloaded tabs so the built-in Demo PDF fallback renders immediately
        // instead of stalling on an empty preview with a 60fps repaint loop.
        let active_doc = self
            .current_tab()
            .filter(|t| !t.is_blank && t.meta.is_some());
        let (key_doc, key_page) = active_doc
            .map(|t| (t.doc_id, t.current_page))
            .unwrap_or((0, 0));

        if let Some((cd, cp, ref orig, ref inv)) = self.theme_preview_cache
            && cd == key_doc
            && cp == key_page
        {
            return Some((orig.clone(), inv.clone()));
        }

        let raw_opt: Option<(usize, usize, Vec<u8>)> = if let Some(tab) = active_doc {
            tab.raw_base_pixels
                .get(&key_page)
                .or_else(|| tab.raw_thumb_pixels.get(&key_page))
                .map(|(w, h, px, _)| (*w, *h, px.clone()))
        } else {
            // Render built-in demo PDF page 0 if invoked from welcome screen with no open doc
            use hayro::hayro_interpret::hayro_syntax::Pdf;
            use hayro::hayro_interpret::{InterpreterSettings, TransformExt};
            use hayro::kurbo::Affine;
            use hayro::vello_cpu::color::palette::css::WHITE;
            use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
            use hayro::{RenderCache, RenderSettings};

            Pdf::new(build_demo_pdf()).ok().and_then(|pdf| {
                let page = pdf.pages().first()?;
                let (pw, ph) = page.render_dimensions();
                let scale = (640.0 / pw.max(1.0)).clamp(0.4, 1.5);
                let w = ((pw * scale).round() as u16).max(1);
                let h = ((ph * scale).round() as u16).max(1);
                let mut rctx = RenderContext::new(w, h);
                let tf = Affine::scale(scale as f64) * page.initial_transform(true).to_kurbo();
                hayro::render_into(
                    page,
                    &RenderCache::new(),
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &mut rctx,
                    tf,
                );
                rctx.flush();
                let mut pixmap = Pixmap::new(w, h);
                let mut res = Resources::default();
                rctx.render_with(
                    &mut pixmap,
                    &mut res,
                    RasterizerSettings {
                        target_init: TargetInit::Clear(WHITE),
                        ..Default::default()
                    },
                );
                let mut rgba = Vec::with_capacity(pixmap.data().len() * 4);
                for px in pixmap.data() {
                    rgba.extend_from_slice(&[px.r, px.g, px.b, px.a]);
                }
                Some((pixmap.width() as usize, pixmap.height() as usize, rgba))
            })
        };

        let Some((w, h, raw)) = raw_opt else {
            if key_doc > 0 {
                self.engine.send(EngineCommand::RenderPage {
                    doc_id: key_doc,
                    page: key_page,
                    kind: RenderKind::BasePage { scale_milli: 1000 },
                    paper_tone: self.settings.paper_tone,
                    keep_raw_preview: true,
                });
            }
            return None;
        };
        let mut need_img_rects_for_preview = false;
        let img_rects: Vec<NormRect> = if let Some(tab) =
            self.current_tab().filter(|t| !t.is_blank && t.meta.is_some())
        {
            if let Some(cached) = tab.page_image_rects.get(&key_page) {
                cached.clone()
            } else {
                need_img_rects_for_preview = key_doc > 0;
                Vec::new()
            }
        } else {
            Vec::new()
        };
        if need_img_rects_for_preview {
            self.engine.send(EngineCommand::RenderPage {
                doc_id: key_doc,
                page: key_page,
                kind: RenderKind::BasePage { scale_milli: 1000 },
                paper_tone: self.settings.paper_tone,
                keep_raw_preview: true,
            });
        }
        let orig_img = ColorImage::from_rgba_premultiplied([w, h], &raw);
        let orig_tex = ctx.load_texture(
            format!("theme_prev_orig_{key_doc}_{key_page}"),
            orig_img,
            TextureOptions::LINEAR,
        );

        let mut inv_rgba = raw;
        apply_paper_tone_pixels_smart(
            &mut inv_rgba,
            w,
            h,
            NormRect {
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            },
            &img_rects,
            PaperTone::NightInvert,
        );
        let inv_img = ColorImage::from_rgba_premultiplied([w, h], &inv_rgba);
        let inv_tex = ctx.load_texture(
            format!("theme_prev_inv_{key_doc}_{key_page}"),
            inv_img,
            TextureOptions::LINEAR,
        );

        self.theme_preview_cache = Some((key_doc, key_page, orig_tex.clone(), inv_tex.clone()));
        Some((orig_tex, inv_tex))
    }

    pub(super) fn show_theme_sync_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some((target_theme, mut follow_selected)) = self.theme_sync_modal else {
            return;
        };

        let preview_pair = self.ensure_theme_preview_textures(ctx);
        let rotation = self
            .current_tab()
            .filter(|t| !t.is_blank && t.meta.is_some())
            .map(|t| t.rotation_quarters)
            .unwrap_or(0);

        let anim_t = ctx.animate_bool_with_time(Id::new("theme_sync_modal_anim"), true, 0.16);
        let ease = ease_out_cubic(anim_t);
        let rise_y = (1.0 - ease) * 10.0;

        let screen = ctx.content_rect();
        egui::Area::new(Id::new("theme_sync_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    with_alpha_factor(pal.modal_backdrop, ease),
                );
                if resp.clicked() {
                    self.theme_sync_modal = None;
                }
            });

        let t = self.tr();
        let w = 684.0f32.min(screen.width() - 48.0).max(520.0);
        let h = 446.0;
        let pos = Pos2::new(
            (screen.center().x - w * 0.5).round(),
            (screen.center().y - h * 0.5 + rise_y).round(),
        );

        let mut confirm = false;
        let mut cancel = false;

        egui::Area::new(Id::new("theme_sync_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                // Borderless elevated floating card (zero outer stroke!)
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::NONE)
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(w - 48.0, h - 48.0));
                        ui.set_max_size(Vec2::new(w - 48.0, h - 48.0));
                        ui.spacing_mut().item_spacing.y = 6.0;

                        // Compact header: Title + Close (live comparison cards take immediate visual focus)
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t.paper_and_theme_title)
                                    .font(heading(18.0))
                                    .color(pal.ink_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(28.0),
                                    13.0,
                                    false,
                                    true,
                                    t.close,
                                )
                                .clicked()
                                {
                                    cancel = true;
                                }
                            });
                        });

                        ui.label(
                            RichText::new(t.paper_and_theme_desc)
                                .size(13.0)
                                .color(pal.ink_secondary),
                        );

                        ui.add_space(8.0);

                        // Side-by-side borderless real-time rendered PDF comparison cards
                        let avail_w = w - 48.0;
                        let card_gap = 16.0;
                        let card_w = ((avail_w - card_gap) * 0.5).floor();
                        let card_h = 278.0;

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = card_gap;

                            let options = [
                                (false, t.keep_current_paper, t.keep_current_paper_desc),
                                (true, t.paper_follows_theme_title, t.paper_follows_theme_desc),
                            ];

                            for (is_follow, title, desc) in options {
                                let selected = follow_selected == is_follow;
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(card_w, card_h),
                                    Sense::click(),
                                );
                                let sel_t = ui.ctx().animate_bool_with_time(
                                    Id::new(("tsync_sel", is_follow)),
                                    selected,
                                    0.14,
                                );
                                let hov_t = ui.ctx().animate_bool_with_time(
                                    Id::new(("tsync_hov", is_follow)),
                                    resp.hovered() && !selected,
                                    0.10,
                                );
                                let p = ui.painter();

                                // Soft tonal card surface — concentric POPOVER_ITEM_RADIUS inside MODAL_RADIUS
                                let base_bg = pal.bg_card;
                                p.rect_filled(rect, POPOVER_ITEM_RADIUS, base_bg);
                                if sel_t > 0.01 {
                                    p.rect_filled(
                                        rect,
                                        POPOVER_ITEM_RADIUS,
                                        with_alpha_factor(pal.brand_accent_soft, sel_t),
                                    );
                                } else if hov_t > 0.01 {
                                    p.rect_filled(
                                        rect,
                                        POPOVER_ITEM_RADIUS,
                                        with_alpha_factor(pal.hover_gray, hov_t),
                                    );
                                }

                                // Live Real-Time Rendered PDF Preview Viewport (dark chrome + actual current PDF page)
                                let mock = Rect::from_min_size(
                                    Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
                                    Vec2::new(rect.width() - 24.0, 174.0),
                                );
                                let dark = ThemePalette::for_theme(AppTheme::Dark);
                                let chrome_dark = dark.bg_surface;
                                let canvas_dark = dark.bg_canvas;

                                p.rect_filled(mock, CONTROL_RADIUS, canvas_dark);
                                // Subtle mini dark window header bar
                                let hdr_h = 20.0;
                                p.rect_filled(
                                    Rect::from_min_size(mock.min, Vec2::new(mock.width(), hdr_h)),
                                    CornerRadius {
                                        nw: CONTROL_RADIUS.nw,
                                        ne: CONTROL_RADIUS.ne,
                                        sw: 0,
                                        se: 0,
                                    },
                                    chrome_dark,
                                );
                                // Subtle neutral window dots on top-left of mini header
                                for di in 0..3 {
                                    p.circle_filled(
                                        Pos2::new(mock.left() + 12.0 + di as f32 * 8.0, mock.top() + 10.0),
                                        2.2,
                                        Color32::from_gray(86),
                                    );
                                }

                                // Live PDF page area inside dark reading canvas
                                let page_box = Rect::from_min_max(
                                    Pos2::new(mock.left() + 14.0, mock.top() + hdr_h + 8.0),
                                    Pos2::new(mock.right() - 14.0, mock.bottom() - 8.0),
                                );
                                let fallback_bg = if is_follow {
                                    page_paper_fill(PaperTone::NightInvert)
                                } else {
                                    page_paper_fill(PaperTone::PureWhite)
                                };
                                p.rect_filled(page_box, MICRO_RADIUS, fallback_bg);

                                if let Some((ref orig_tex, ref inv_tex)) = preview_pair {
                                    let tex = if is_follow { inv_tex } else { orig_tex };
                                    let tsz = tex.size_vec2();
                                    if tsz.x > 1.0 && tsz.y > 1.0 {
                                        // Fit width cleanly and show the top portion of the real page so text is crisp and legible
                                        let vis_h_norm = ((page_box.height() / page_box.width())
                                            * (tsz.x / tsz.y))
                                            .clamp(0.25, 1.0);
                                        let uv = Rect::from_min_max(
                                            Pos2::new(0.0, 0.0),
                                            Pos2::new(1.0, vis_h_norm),
                                        );
                                        if rotation == 0 {
                                            p.image(tex.id(), page_box, uv, Color32::WHITE);
                                        } else {
                                            paint_rotated_texture(p, tex.id(), page_box, rotation);
                                        }
                                    }
                                }

                                // Title and selection indicator.
                                let title_y = mock.bottom() + 24.0;
                                p.text(
                                    Pos2::new(rect.left() + 14.0, title_y),
                                    Align2::LEFT_CENTER,
                                    title,
                                    heading(14.0),
                                    if selected {
                                        pal.brand_accent
                                    } else {
                                        pal.ink_primary
                                    },
                                );

                                // Selection indicator
                                let radio_c = Pos2::new(rect.right() - 22.0, title_y);
                                if selected {
                                    p.circle_filled(radio_c, 9.0, pal.brand_accent);
                                    p.line(
                                        vec![
                                            Pos2::new(radio_c.x - 3.8, radio_c.y + 0.3),
                                            Pos2::new(radio_c.x - 1.1, radio_c.y + 3.1),
                                            Pos2::new(radio_c.x + 4.1, radio_c.y - 2.9),
                                        ],
                                        Stroke::new(1.7, pal.on_accent),
                                    );
                                } else {
                                    p.circle_filled(radio_c, 8.5, pal.bg_subtle);
                                }

                                let galley = p.layout(
                                    desc.to_owned(),
                                    caption(),
                                    pal.ink_secondary,
                                    rect.width() - 28.0,
                                );
                                p.galley(
                                    Pos2::new(rect.left() + 14.0, title_y + 18.0),
                                    galley,
                                    pal.ink_secondary,
                                );

                                if resp.clicked() {
                                    follow_selected = is_follow;
                                }
                            }
                        });

                        ui.add_space(12.0);
                        let w_confirm = (ui
                            .painter()
                            .layout_no_wrap(t.confirm_and_switch.to_owned(), body(), pal.ink_primary)
                            .size()
                            .x
                            + 34.0)
                            .max(112.0);
                        let w_cancel = (ui
                            .painter()
                            .layout_no_wrap(t.cancel.to_owned(), body(), pal.ink_primary)
                            .size()
                            .x
                            + 32.0)
                            .max(82.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if dialog_button(ui, pal, t.confirm_and_switch, true, w_confirm) {
                                confirm = true;
                            }
                            if dialog_button(ui, pal, t.cancel, false, w_cancel) {
                                cancel = true;
                            }
                        });
                    });
            });

        if cancel {
            self.theme_sync_modal = None;
        } else if confirm {
            self.theme_sync_modal = None;
            self.settings.page_follows_theme = follow_selected;
            self.settings.theme_sync_prompted = true;
            self.theme_preview_cache = None;
            for tab in &mut self.tabs {
                tab.raw_base_pixels.clear();
                tab.raw_thumb_pixels.clear();
            }
            self.apply_theme_switch(ctx, target_theme);
        } else if let Some((_, ref mut sel)) = self.theme_sync_modal {
            *sel = follow_selected;
        }
    }

    pub(super) fn show_password_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let Some(ref mut prompt) = self.password_prompt else {
            return;
        };
        let screen = ctx.content_rect();
        let mut submit = false;
        let mut cancel = false;

        egui::Area::new(Id::new("pw_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    cancel = true;
                }
            });

        let w = 412.0f32.min(screen.width() - 48.0);
        let fname = prompt
            .display_path()
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| if is_en { "Protected PDF" } else { "受保护的 PDF" }.into());

        // Auto-sizing centered dialog (no hardcoded 212px height lock!) so wrapped filenames + error message never clip buttons
        egui::Area::new(Id::new("pw_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .shadow(pal.popover_shadow)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        let inner_w = (w - 44.0).max(240.0);
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = 10.0;

                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                            paint_icon(ui.painter(), ir, Icon::Lock, pal.ink_primary);
                            ui.label(
                                RichText::new(t.password_modal_title)
                                    .font(heading(16.0))
                                    .color(pal.ink_primary),
                            );
                        });
                        let pw_desc = if is_en {
                            format!("\"{fname}\" is encrypted. Enter its password to unlock.")
                        } else {
                            format!("「{fname}」已加密，请输入密码解锁。")
                        };
                        ui.label(
                            RichText::new(pw_desc)
                                .size(12.5)
                                .color(pal.ink_secondary),
                        );

                        // Unified borderless soft-tonal input matching all other dialogs
                        let (box_r, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 36.0), Sense::hover());
                        ui.painter()
                            .rect_filled(box_r, CONTROL_RADIUS, pal.bg_input);
                        let inner_edit = box_r.shrink2(Vec2::new(12.0, 6.0));
                        let edit = ui
                            .scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(inner_edit)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    ui.add_sized(
                                        inner_edit.size(),
                                        TextEdit::singleline(&mut prompt.input)
                                            .id_salt("tocoreader_pw_input")
                                            .password(true)
                                            .frame(Frame::NONE)
                                            .margin(Margin::ZERO)
                                            .vertical_align(Align::Center)
                                            .font(body())
                                            .text_color(pal.ink_primary)
                                            .hint_text(
                                                RichText::new(t.password_input_hint)
                                                    .font(body())
                                                    .color(pal.ink_muted),
                                            ),
                                    )
                                },
                            )
                            .inner;
                        if edit.has_focus() {
                            ui.painter().rect_stroke(
                                box_r,
                                CONTROL_RADIUS,
                                Stroke::new(1.25, pal.brand_accent),
                                StrokeKind::Inside,
                            );
                        }
                        if prompt.needs_focus {
                            edit.request_focus();
                            prompt.needs_focus = false;
                        }
                        if (edit.lost_focus() || edit.has_focus())
                            && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            submit = true;
                        }
                        if prompt.wrong_password {
                            ui.label(
                                RichText::new(t.password_wrong)
                                    .font(caption())
                                    .color(Color32::from_rgb(220, 74, 82)),
                            );
                        }

                        // "Remember password for this PDF" checkbox row (only when OS provides secure storage)
                        let secure_pw_ok = crate::sys_integration::supports_secure_password_storage();
                        if secure_pw_ok {
                            let (chk_row, chk_resp) =
                                ui.allocate_exact_size(Vec2::new(inner_w, 24.0), Sense::click());
                            let chk_resp = chk_resp.on_hover_cursor(CursorIcon::PointingHand);
                            if chk_resp.clicked() {
                                prompt.remember = !prompt.remember;
                            }
                            let box_sz = 15.0;
                            let cbox = Rect::from_center_size(
                                Pos2::new(chk_row.left() + box_sz * 0.5, chk_row.center().y),
                                Vec2::splat(box_sz),
                            );
                            let p = ui.painter();
                            if prompt.remember {
                                p.rect_filled(cbox, MICRO_RADIUS, pal.brand_accent);
                                p.line(
                                    vec![
                                        Pos2::new(cbox.left() + 3.5, cbox.center().y + 0.3),
                                        Pos2::new(cbox.center().x - 0.8, cbox.bottom() - 3.6),
                                        Pos2::new(cbox.right() - 3.2, cbox.top() + 3.8),
                                    ],
                                    Stroke::new(1.6, pal.on_accent),
                                );
                            } else {
                                p.rect_filled(cbox, MICRO_RADIUS, pal.bg_input);
                                p.rect_stroke(
                                    cbox,
                                    MICRO_RADIUS,
                                    Stroke::new(
                                        1.0,
                                        if chk_resp.hovered() {
                                            pal.ink_secondary
                                        } else {
                                            pal.line_strong
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                            }
                            p.text(
                                Pos2::new(cbox.right() + 8.0, chk_row.center().y),
                                Align2::LEFT_CENTER,
                                t.password_remember,
                                caption(),
                                if chk_resp.hovered() {
                                    pal.ink_primary
                                } else {
                                    pal.ink_secondary
                                },
                            );
                        } else {
                            prompt.remember = false;
                            ui.label(
                                RichText::new(if is_en {
                                    "System keyring unavailable; password will not be stored on disk."
                                } else {
                                    "未检测到系统密钥环，密码仅用于本次会话且不会明文落盘。"
                                })
                                .font(caption())
                                .color(pal.ink_muted),
                            );
                        }

                        ui.add_space(4.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if dialog_button(ui, pal, t.unlock, true, 88.0) {
                                submit = true;
                            }
                            if dialog_button(ui, pal, t.cancel, false, 84.0) {
                                cancel = true;
                            }
                        });
                    });
            });

        if cancel {
            self.cancel_password_prompt();
        } else if submit {
            self.submit_password_prompt(ctx);
        }
    }

    /// Quiet inline status banner (P0-01 & P0-05): ONLY shown when the current document has an
    /// active save warning/error, a read-only recovery notice (corrupt/mirror/diverged/draft),
    /// or an incomplete staged PDF write-back. Never interrupts normal clean reading!
    pub(super) fn show_doc_status_banner(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let idx = self.active_tab;
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        if tab.is_blank || tab.is_note_wall || tab.is_recent || tab.save_banner_dismissed {
            return;
        }
        let has_save_issue = tab.save_status.has_warning_or_error();
        let has_inspect = tab.inspect_notice.is_some();
        let has_staged = tab.staged_op_notice.is_some();
        if !has_save_issue && !has_inspect && !has_staged {
            return;
        }

        let is_en = self.lang() == ResolvedLang::EnUs;
        let (msg, accent_col, show_retry, show_link_mirror) = if has_staged {
            (
                if is_en {
                    "PDF file was updated, but annotation linkage did not finish — click Retry or inspect backup."
                } else {
                    "PDF 已更新，但批注关联尚未完成 — 可点击「修复关联」或查看原件备份。"
                }
                .to_owned(),
                Color32::from_rgb(214, 148, 36),
                true,
                false,
            )
        } else if has_save_issue {
            match &tab.save_status {
                DocSaveStatus::Saved {
                    mirror_warning: Some(_),
                    ..
                } => (
                    if is_en {
                        "Annotations saved · Local backup did not update."
                    } else {
                        "批注已保存 · 本机备份未更新。"
                    }
                    .to_owned(),
                    Color32::from_rgb(214, 148, 36),
                    true,
                    false,
                ),
                DocSaveStatus::DraftOnly { primary_error, .. } => (
                    if is_en {
                        format!("Saved to local draft only ({primary_error})")
                    } else {
                        format!("仅保存在本机草稿（{primary_error}）")
                    },
                    Color32::from_rgb(214, 148, 36),
                    true,
                    false,
                ),
                DocSaveStatus::Conflict { reason, .. } => (
                    if is_en {
                        format!("Sidecar changed externally — edits kept in local draft ({reason})")
                    } else {
                        format!("随书批注已有外部更新，当前修改已保全至本机草稿（{reason}）")
                    },
                    Color32::from_rgb(214, 148, 36),
                    false,
                    false,
                ),
                DocSaveStatus::Error { reason } => (
                    if is_en {
                        format!("Cannot write to folder — notes are kept in this window ({reason})")
                    } else {
                        format!("无法写入当前文件夹，笔记仍保留在此窗口（{reason}）")
                    },
                    Color32::from_rgb(216, 72, 72),
                    true,
                    false,
                ),
                _ => return,
            }
        } else {
            match tab.inspect_notice.as_ref().unwrap() {
                InspectResult::CorruptOrUnreadable {
                    recoverable_mirror,
                    history_count,
                    ..
                } => {
                    let hint = if recoverable_mirror.is_some() || *history_count > 0 {
                        if is_en {
                            "Annotation file could not be read (original preserved). Recoverable local backup found."
                        } else {
                            "这本书的批注文件无法读取，原文件已保留。检测到可恢复的本机备份。"
                        }
                    } else if is_en {
                        "Annotation file could not be read or uses a newer version. Original file preserved read-only."
                    } else {
                        "这本书的批注文件无法读取或来自较新版本，原文件已保留为只读。"
                    };
                    (hint.to_owned(), Color32::from_rgb(216, 72, 72), false, false)
                }
                InspectResult::RecoverableFromMirror { candidate, .. } => (
                    if is_en {
                        format!(
                            "Found {} note(s) and {} bookmark(s) in local backup for this document (read-only preview).",
                            candidate.item_count, candidate.bookmark_count
                        )
                    } else {
                        format!(
                            "从本机历史中找到匹配此书的 {} 条批注与 {} 个书签（当前只读预览，未改动磁盘）。",
                            candidate.item_count, candidate.bookmark_count
                        )
                    },
                    pal.brand_accent,
                    false,
                    true,
                ),
                InspectResult::Diverged { reason, .. } => (
                    if is_en {
                        format!("Annotation versions diverged ({reason}). Open Notes & Backups to compare.")
                    } else {
                        format!("{reason}，可在「批注与备份」中选择版本。")
                    },
                    Color32::from_rgb(214, 148, 36),
                    false,
                    false,
                ),
                InspectResult::EditionMismatch { sidecar_store, .. } => (
                    if is_en {
                        format!(
                            "Document content changed — {} previous note(s) isolated read-only. Open Notes & Backups to review.",
                            sidecar_store.items.len()
                        )
                    } else {
                        format!(
                            "当前文档内容已变化，已隔离 {} 条旧版批注（未写入磁盘）。可在「批注与备份」中查看或迁移。",
                            sidecar_store.items.len()
                        )
                    },
                    Color32::from_rgb(214, 148, 36),
                    false,
                    false,
                ),
                InspectResult::Loaded {
                    newer_draft: Some(d),
                    ..
                } => (
                    if is_en {
                        format!(
                            "Found an uncommitted local draft ({} notes). Open Notes & Backups to restore or discard.",
                            d.item_count
                        )
                    } else {
                        format!(
                            "检测到一份未提交的本机草稿（{} 条批注），可在「批注与备份」中恢复或忽略。",
                            d.item_count
                        )
                    },
                    Color32::from_rgb(214, 148, 36),
                    false,
                    false,
                ),
                _ => return,
            }
        };

        let ctx = ui.ctx().clone();
        let mut do_retry = false;
        let mut do_link_mirror = false;
        let mut do_open_backup = false;
        let mut do_dismiss = false;

        egui::Panel::top("tocoreader_doc_status_banner")
            .exact_size(34.0)
            .show_separator_line(true)
            .frame(
                Frame::NONE
                    .fill(with_alpha_factor(accent_col, if pal.dark { 0.14 } else { 0.09 }))
                    .inner_margin(Margin::symmetric(14, 5)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(&msg).font(caption()).color(pal.ink_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button_sized(
                            ui,
                            pal,
                            Icon::Close,
                            Vec2::splat(22.0),
                            11.0,
                            false,
                            true,
                            if is_en { "Dismiss" } else { "收起提示" },
                        )
                        .clicked()
                        {
                            do_dismiss = true;
                        }
                        if inline_pill_button(
                            ui,
                            pal,
                            if is_en { "Notes & Backups" } else { "批注与备份" },
                            false,
                        ) {
                            do_open_backup = true;
                        }
                        if show_link_mirror
                            && inline_pill_button(
                                ui,
                                pal,
                                if is_en { "Link to This Book" } else { "关联到这本书" },
                                true,
                            )
                        {
                            do_link_mirror = true;
                        }
                        if show_retry
                            && inline_pill_button(
                                ui,
                                pal,
                                if is_en { "Retry" } else { "重试" },
                                true,
                            )
                        {
                            do_retry = true;
                        }
                    });
                });
            });

        if do_retry {
            if self.save_tab_explicit(&ctx, idx)
                && let Some(mut j) = self.tabs[idx].staged_op_notice.take()
            {
                j.complete_and_cleanup();
            }
        } else if do_link_mirror {
            if self.save_tab_explicit(&ctx, idx) {
                self.tabs[idx].inspect_notice = None;
            }
        } else if do_open_backup {
            self.backup_modal_open = true;
        } else if do_dismiss {
            self.tabs[idx].save_banner_dismissed = true;
        }
    }

    /// User-facing "批注与备份" Recovery & Migration Modal (P0-05 Section 7.5).
    pub(super) fn show_backup_recovery_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.backup_modal_open {
            return;
        }
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        egui::Area::new(Id::new("backup_modal_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    self.backup_modal_open = false;
                }
            });

        let w = 520.0f32.min(screen.width() - 48.0);
        let max_h = (screen.height() - 80.0).clamp(320.0, 560.0);
        let pos = Pos2::new(
            (screen.center().x - w * 0.5).round(),
            (screen.center().y - max_h * 0.5).round(),
        );

        let idx = self.active_tab;
        let doc_path = self
            .tabs
            .get(idx)
            .and_then(|tb| tb.meta.as_ref().and_then(|m| m.path.clone()));
        let doc_name = self
            .tabs
            .get(idx)
            .map(|tb| tb.display_name().to_owned())
            .unwrap_or_default();
        let save_status = self
            .tabs
            .get(idx)
            .map(|tb| tb.save_status.clone())
            .unwrap_or_default();
        let inspect_notice = self
            .tabs
            .get(idx)
            .and_then(|tb| tb.inspect_notice.clone());
        let missing_assets = self
            .tabs
            .get(idx)
            .map(|tb| tb.missing_assets.clone())
            .unwrap_or_default();
        let history = doc_path
            .as_deref()
            .map(crate::persistence::list_history_snapshots)
            .unwrap_or_default();

        let mut close_modal = false;
        let mut do_export_book = false;
        let mut do_export_lib = false;
        let mut do_import_backup = false;
        let mut do_confirm_import: Option<bool> = None; // Some(allow_cross_book_override)
        let mut do_cancel_import = false;
        let mut do_restore_history: Option<PathBuf> = None;
        let mut do_use_mirror_store: Option<AnnotationStore> = None;
        let mut do_use_draft_store: Option<AnnotationStore> = None;
        let mut do_discard_draft = false;
        let pending_plan_snap = self.pending_backup_import.clone();

        egui::Area::new(Id::new("backup_recovery_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(w - 44.0);
                        ui.spacing_mut().item_spacing.y = 10.0;

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_en {
                                    "Notes, Recovery & Backups"
                                } else {
                                    "批注与备份"
                                })
                                .font(heading(16.0))
                                .color(pal.ink_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(24.0),
                                    12.0,
                                    false,
                                    true,
                                    self.tr().close,
                                )
                                .clicked()
                                {
                                    close_modal = true;
                                }
                            });
                        });

                        ScrollArea::vertical()
                            .max_height(max_h - 110.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 10.0;

                                // 1) Current document persistence status
                                if let Some(ref p) = doc_path {
                                    let sidecar = AnnotationStore::sidecar_path(p);
                                    let sidecar_name = sidecar
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_default();
                                    ui.label(
                                        RichText::new(&doc_name)
                                            .font(body())
                                            .color(pal.ink_primary),
                                    );
                                    let st_line = match &save_status {
                                        DocSaveStatus::Clean => if is_en {
                                            format!("Synced with {sidecar_name}")
                                        } else {
                                            format!("已与随书批注同步 · {sidecar_name}")
                                        },
                                        DocSaveStatus::Saved {
                                            mirror_warning: None,
                                            ..
                                        } => if is_en {
                                            format!("Saved & verified · {sidecar_name}")
                                        } else {
                                            format!("已安全保存 · {sidecar_name}")
                                        },
                                        DocSaveStatus::Saved {
                                            mirror_warning: Some(w),
                                            ..
                                        } => if is_en {
                                            format!("Saved · Local backup pending ({w})")
                                        } else {
                                            format!("已保存（本机备份待重试：{w}）")
                                        },
                                        DocSaveStatus::DraftOnly { primary_error, .. } => if is_en {
                                            format!("Saved to local draft only ({primary_error})")
                                        } else {
                                            format!("仅保存在本机草稿（{primary_error}）")
                                        },
                                        DocSaveStatus::Conflict { reason, .. } => if is_en {
                                            format!("Version conflict — edits kept in local draft ({reason})")
                                        } else {
                                            format!("版本冲突，修改已暂存本机草稿（{reason}）")
                                        },
                                        DocSaveStatus::Error { reason } => if is_en {
                                            format!("Unable to write to disk ({reason})")
                                        } else {
                                            format!("未能写入磁盘（{reason}）")
                                        },
                                    };
                                    ui.label(
                                        RichText::new(st_line)
                                            .font(caption())
                                            .color(pal.ink_secondary),
                                    )
                                    .on_hover_text(sidecar.display().to_string());
                                    if !missing_assets.is_empty() {
                                        ui.label(
                                            RichText::new(if is_en {
                                                format!(
                                                    "Missing {} attached image(s): {}",
                                                    missing_assets.len(),
                                                    missing_assets.join(", ")
                                                )
                                            } else {
                                                format!(
                                                    "缺少 {} 张批注附件图片：{}（文本笔记仍可正常阅读与编辑）",
                                                    missing_assets.len(),
                                                    missing_assets.join("、")
                                                )
                                            })
                                            .font(caption())
                                            .color(Color32::from_rgb(214, 148, 36)),
                                        );
                                    }
                                }

                                // 2) Contextual Recovery Card (Corrupt / Mirror / Diverged / Draft)
                                if let Some(ref notice) = inspect_notice {
                                    hairline_h(ui, pal);
                                    match notice {
                                        InspectResult::CorruptOrUnreadable {
                                            detail,
                                            recoverable_mirror,
                                            newer_draft,
                                            ..
                                        } => {
                                            ui.label(
                                                RichText::new(if is_en {
                                                    format!("Sidecar unreadable (original preserved): {detail}")
                                                } else {
                                                    format!("原批注文件无法读取（已保留原件）：{detail}")
                                                })
                                                .font(caption())
                                                .color(Color32::from_rgb(216, 72, 72)),
                                            );
                                            if let Some(mc) = recoverable_mirror {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "本机备份含 {} 条批注、{} 个书签",
                                                            mc.item_count, mc.bookmark_count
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
                                                                if is_en {
                                                                    "Load Backup"
                                                                } else {
                                                                    "加载本机备份"
                                                                },
                                                                true,
                                                            ) {
                                                                do_use_mirror_store =
                                                                    Some(mc.store.clone());
                                                            }
                                                        },
                                                    );
                                                });
                                            }
                                            if let Some(dc) = newer_draft {
                                                let lbl = if is_en {
                                                    format!("Restore Draft ({} notes)", dc.item_count)
                                                } else {
                                                    format!("恢复本机草稿（{} 条批注）", dc.item_count)
                                                };
                                                if inline_pill_button(ui, pal, &lbl, true) {
                                                    do_use_draft_store = Some(dc.store.clone());
                                                }
                                            }
                                        }
                                        InspectResult::Diverged {
                                            mirror_candidate,
                                            reason,
                                            ..
                                        } => {
                                            ui.label(
                                                RichText::new(reason)
                                                    .font(caption())
                                                    .color(Color32::from_rgb(214, 148, 36)),
                                            );
                                            ui.horizontal(|ui| {
                                                let lbl = if is_en {
                                                    format!(
                                                        "Merge Backup ({} notes)",
                                                        mirror_candidate.item_count
                                                    )
                                                } else {
                                                    format!(
                                                        "合并本机备份（{} 条批注）",
                                                        mirror_candidate.item_count
                                                    )
                                                };
                                                if inline_pill_button(ui, pal, &lbl, true) {
                                                    do_use_mirror_store =
                                                        Some(mirror_candidate.store.clone());
                                                }
                                            });
                                        }
                                        InspectResult::EditionMismatch {
                                            sidecar_store,
                                            ..
                                        } => {
                                            ui.label(
                                                RichText::new(if is_en {
                                                    format!(
                                                        "File content changed at this path ({} note(s) from prior edition isolated read-only).",
                                                        sidecar_store.items.len()
                                                    )
                                                } else {
                                                    format!(
                                                        "当前路径的文件内容已变更，已隔离旧版批注（{} 条）避免误绑。",
                                                        sidecar_store.items.len()
                                                    )
                                                })
                                                .font(caption())
                                                .color(Color32::from_rgb(214, 148, 36)),
                                            );
                                            ui.horizontal(|ui| {
                                                if inline_pill_button(
                                                    ui,
                                                    pal,
                                                    if is_en {
                                                        "Relocate Old Notes"
                                                    } else {
                                                        "迁移旧版批注到当前文档"
                                                    },
                                                    true,
                                                ) {
                                                    do_use_mirror_store = Some(sidecar_store.clone());
                                                }
                                            });
                                        }
                                        InspectResult::Loaded {
                                            newer_draft: Some(dc),
                                            ..
                                        } => {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "未提交本机草稿（{} 条批注）",
                                                        dc.item_count
                                                    ))
                                                    .font(caption())
                                                    .color(pal.ink_primary),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if inline_pill_button_danger(
                                                            ui,
                                                            pal,
                                                            if is_en {
                                                                "Discard"
                                                            } else {
                                                                "丢弃草稿"
                                                            },
                                                        ) {
                                                            do_discard_draft = true;
                                                        }
                                                        if inline_pill_button(
                                                            ui,
                                                            pal,
                                                            if is_en {
                                                                "Restore Draft"
                                                            } else {
                                                                "恢复草稿"
                                                            },
                                                            true,
                                                        ) {
                                                            do_use_draft_store =
                                                                Some(dc.store.clone());
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                        _ => {}
                                    }
                                }

                                // 3) Local version history snapshots
                                if !history.is_empty() {
                                    hairline_h(ui, pal);
                                    ui.label(
                                        RichText::new(if is_en {
                                            format!("Local Version History ({})", history.len())
                                        } else {
                                            format!("本机版本历史（最近 {} 份）", history.len())
                                        })
                                        .font(body())
                                        .color(pal.ink_primary),
                                    );
                                    for entry in history.iter().take(8) {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {} 条批注 / {} 书签",
                                                    entry.label,
                                                    entry.item_count,
                                                    entry.bookmark_count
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
                                                        if is_en {
                                                            "Restore"
                                                        } else {
                                                            "恢复此版本"
                                                        },
                                                        false,
                                                    ) {
                                                        do_restore_history =
                                                            Some(entry.path.clone());
                                                    }
                                                },
                                            );
                                        });
                                    }
                                }

                                // 4) Verifiable Single-Book & Full-Library Backup Export / Import
                                hairline_h(ui, pal);
                                ui.label(
                                    RichText::new(if is_en {
                                        "Verifiable Backup Packages (SHA-256 + Embedded Images)"
                                    } else {
                                        "可校验备份包（含 SHA-256 完整性校验与内嵌图片，与 Markdown 导出分离）"
                                    })
                                    .font(caption())
                                    .color(pal.ink_muted),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                    if doc_path.is_some()
                                        && dialog_button(
                                            ui,
                                            pal,
                                            if is_en {
                                                "Export Book Backup"
                                            } else {
                                                "导出本书备份包"
                                            },
                                            false,
                                            132.0,
                                        )
                                    {
                                        do_export_book = true;
                                    }
                                    if dialog_button(
                                        ui,
                                        pal,
                                        if is_en {
                                            "Export Library Backup"
                                        } else {
                                            "导出整库备份包"
                                        },
                                        false,
                                        132.0,
                                    ) {
                                        do_export_lib = true;
                                    }
                                    if dialog_button(
                                        ui,
                                        pal,
                                        if is_en {
                                            "Import Backup…"
                                        } else {
                                            "导入备份包…"
                                        },
                                        true,
                                        118.0,
                                    ) {
                                        do_import_backup = true;
                                    }
                                });

                                // 5) Read-only Backup Import Preview & Explicit Confirmation (P0-05 §changes)
                                if let Some(ref plan) = pending_plan_snap {
                                    hairline_h(ui, pal);
                                    let is_mismatch = matches!(
                                        plan.target_status,
                                        crate::persistence::BackupTargetStatus::Mismatch { .. }
                                    );
                                    let border_col = if is_mismatch
                                        || plan.target_sidecar_corrupt_or_diverged.is_some()
                                    {
                                        Color32::from_rgb(214, 148, 36)
                                    } else {
                                        pal.brand_accent
                                    };
                                    Frame::NONE
                                        .fill(with_alpha_factor(
                                            border_col,
                                            if pal.dark { 0.12 } else { 0.07 },
                                        ))
                                        .corner_radius(CONTROL_RADIUS)
                                        .stroke(Stroke::new(1.0, with_alpha_factor(border_col, 0.55)))
                                        .inner_margin(Margin::same(10))
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 6.0;
                                            let src_label = plan
                                                .bundle
                                                .documents
                                                .first()
                                                .map(|d| d.display_name.as_str())
                                                .unwrap_or("Backup");
                                            ui.label(
                                                RichText::new(if is_en {
                                                    format!(
                                                        "Import Preview ({} book(s), {} notes, {} bookmarks, {} images)",
                                                        plan.bundle.documents.len(),
                                                        plan.total_incoming_annotations,
                                                        plan.total_incoming_bookmarks,
                                                        plan.total_incoming_assets
                                                    )
                                                } else {
                                                    format!(
                                                        "导入预览（含 {} 本书，{} 条批注、{} 书签、{} 张图片）",
                                                        plan.bundle.documents.len(),
                                                        plan.total_incoming_annotations,
                                                        plan.total_incoming_bookmarks,
                                                        plan.total_incoming_assets
                                                    )
                                                })
                                                .font(body())
                                                .color(pal.ink_primary),
                                            );
                                            match &plan.target_status {
                                                crate::persistence::BackupTargetStatus::ExactMatch => {
                                                    let conflict_note = if plan.estimated_conflicts > 0 {
                                                        if is_en {
                                                            format!(" · {} edited conflict(s) (keep both)", plan.estimated_conflicts)
                                                        } else {
                                                            format!(" · {} 处修订冲突（保留两份）", plan.estimated_conflicts)
                                                        }
                                                    } else {
                                                        String::new()
                                                    };
                                                    ui.label(
                                                        RichText::new(if is_en {
                                                            format!(
                                                                "Matched \"{src_label}\": +{} notes, +{} bookmarks ({} unchanged){conflict_note}",
                                                                plan.estimated_new_annotations,
                                                                plan.estimated_new_bookmarks,
                                                                plan.estimated_duplicates
                                                            )
                                                        } else {
                                                            format!(
                                                                "目标核对一致：「{src_label}」→ 预计新增 {} 条批注、{} 个书签（跳过 {} 条相同）{conflict_note}",
                                                                plan.estimated_new_annotations,
                                                                plan.estimated_new_bookmarks,
                                                                plan.estimated_duplicates
                                                            )
                                                        })
                                                        .font(caption())
                                                        .color(pal.ink_secondary),
                                                    );
                                                }
                                                crate::persistence::BackupTargetStatus::Mismatch {
                                                    backup_book,
                                                    target_book,
                                                } => {
                                                    ui.label(
                                                        RichText::new(if is_en {
                                                            format!(
                                                                "Mismatch: backup is from \"{backup_book}\", but current document is \"{target_book}\". Blocked by default."
                                                            )
                                                        } else {
                                                            format!(
                                                                "注意：备份来自「{backup_book}」，与当前打开的「{target_book}」内容身份不一致！默认不会写入当前书。"
                                                            )
                                                        })
                                                        .font(caption())
                                                        .color(Color32::from_rgb(216, 72, 72)),
                                                    );
                                                }
                                                crate::persistence::BackupTargetStatus::MirrorOnly => {
                                                    let matched_n = plan
                                                        .doc_plans
                                                        .iter()
                                                        .filter(|d| d.resolved_path.is_some())
                                                        .count();
                                                    let unbound_n = plan.doc_plans.len().saturating_sub(matched_n);
                                                    ui.label(
                                                        RichText::new(if is_en {
                                                            format!(
                                                                "{matched_n} book(s) matched locally, {unbound_n} pending binding (+{} notes, +{} bookmarks).",
                                                                plan.estimated_new_annotations,
                                                                plan.estimated_new_bookmarks
                                                            )
                                                        } else {
                                                            format!(
                                                                "已定位 {matched_n} 本书将直接写回，{unbound_n} 本将暂存为待绑定材料（预计新增 {} 条批注、{} 书签）。",
                                                                plan.estimated_new_annotations,
                                                                plan.estimated_new_bookmarks
                                                            )
                                                        })
                                                        .font(caption())
                                                        .color(pal.ink_secondary),
                                                    );
                                                }
                                            }
                                            if let Some(ref warn) =
                                                plan.target_sidecar_corrupt_or_diverged
                                            {
                                                ui.label(
                                                    RichText::new(warn)
                                                        .font(caption())
                                                        .color(Color32::from_rgb(214, 148, 36)),
                                                );
                                            }
                                            if plan.target_has_unsaved_edits {
                                                ui.label(
                                                    RichText::new(if is_en {
                                                        "Unsaved edits in window will be preserved via 3-way merge on top of the imported notes."
                                                    } else {
                                                        "当前文档有未保存修改：导入后将保留未提交笔记并与导入内容合并，不会丢失。"
                                                    })
                                                    .font(caption())
                                                    .color(Color32::from_rgb(214, 148, 36)),
                                                );
                                            }
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                if inline_pill_button(
                                                    ui,
                                                    pal,
                                                    if is_en { "Cancel" } else { "取消" },
                                                    false,
                                                ) {
                                                    do_cancel_import = true;
                                                }
                                                if !is_mismatch
                                                    && inline_pill_button(
                                                        ui,
                                                        pal,
                                                        if is_en {
                                                            "Confirm Import"
                                                        } else {
                                                            "确认导入"
                                                        },
                                                        true,
                                                    )
                                                {
                                                    do_confirm_import = Some(false);
                                                }
                                                if is_mismatch
                                                    && inline_pill_button_danger(
                                                        ui,
                                                        pal,
                                                        if is_en {
                                                            "Force Cross-Book Import"
                                                        } else {
                                                            "强制迁移到当前书"
                                                        },
                                                    )
                                                {
                                                    do_confirm_import = Some(true);
                                                }
                                            });
                                        });
                                }
                            });
                    });
            });

        if close_modal {
            self.backup_modal_open = false;
            self.pending_backup_import = None;
        }
        if do_cancel_import {
            self.pending_backup_import = None;
        }
        if let Some(hist_path) = do_restore_history {
            match crate::persistence::load_history_snapshot(&hist_path) {
                Ok(restored) => {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        // A02: Preserve the session's confirmed on-disk baseline token when loading history!
                        tab.annotations
                            .replace_working_content_preserving_baseline(restored);
                        tab.save_banner_dismissed = false;
                    }
                    self.show_toast(
                        ctx,
                        if is_en {
                            "Loaded snapshot into window — press Ctrl+S to save"
                        } else {
                            "已加载历史版本到当前窗口，按 Ctrl+S 确认保存"
                        },
                    );
                }
                Err(e) => self.show_toast(ctx, e),
            }
        }
        if let Some(mirror_st) = do_use_mirror_store
            && let Some(tab) = self.tabs.get_mut(idx)
        {
            // A21: If migrating from `EditionMismatch`, first save a pre-migration backup of the old sidecar
            // and bind the confirmed new source fingerprint so `force_save()` commits cleanly (and detects later swaps!).
            if let Some(InspectResult::EditionMismatch {
                sidecar_store,
                new_fingerprint,
                ..
            }) = &tab.inspect_notice
            {
                if let Some(ref p) = doc_path {
                    let old_snap = sidecar_store
                        .to_persisted_file(sidecar_store.content_fingerprint.clone());
                    let _ = crate::persistence::record_history_snapshot(p, &old_snap, "pre_migrate");
                }
                tab.annotations.content_fingerprint = Some(new_fingerprint.clone());
            }
            let st = crate::persistence::merge_store_semantic(
                &mut tab.annotations,
                &mirror_st,
                crate::persistence::ConflictResolution::KeepBoth,
            );
            tab.annotations.read_only_corrupt = false;
            tab.annotations.dirty = true;
            tab.inspect_notice = None;
            self.show_toast(
                ctx,
                if is_en {
                    format!(
                        "Merged {} notes and {} bookmarks — press Ctrl+S to save",
                        st.added_annotations, st.added_bookmarks
                    )
                } else {
                    format!(
                        "已合并 {} 条批注与 {} 个书签，按 Ctrl+S 确认保存",
                        st.added_annotations, st.added_bookmarks
                    )
                },
            );
        }
        if let Some(draft_st) = do_use_draft_store
            && let Some(tab) = self.tabs.get_mut(idx)
        {
            // A01 & A56: Preserve confirmed on-disk `baseline_token` & `save_revision` when restoring draft!
            tab.annotations
                .replace_working_content_preserving_baseline(draft_st);
            tab.inspect_notice = None;
            self.show_toast(
                ctx,
                if is_en {
                    "Restored local draft — press Ctrl+S to commit"
                } else {
                    "已恢复本机草稿，按 Ctrl+S 保存"
                },
            );
        }
        if do_discard_draft {
            let target_draft = self.tabs.get(idx).and_then(|tb| {
                match tb.inspect_notice.as_ref()? {
                    InspectResult::Loaded { newer_draft, .. }
                    | InspectResult::RecoverableFromMirror { newer_draft, .. }
                    | InspectResult::CorruptOrUnreadable { newer_draft, .. }
                    | InspectResult::EditionMismatch { newer_draft, .. } => {
                        newer_draft.as_ref().map(|d| d.draft_path.clone())
                    }
                    _ => None,
                }
            });
            if let Some(dp) = target_draft {
                if dp.exists() {
                    let _ = std::fs::remove_file(&dp);
                }
            } else if let Some(ref p) = doc_path {
                let fp = self
                    .tabs
                    .get(idx)
                    .and_then(|tb| tb.annotations.content_fingerprint.clone());
                crate::persistence::clear_session_draft(p, fp.as_deref(), None);
            }
            if let Some(tab) = self.tabs.get_mut(idx) {
                tab.inspect_notice = None;
            }
        }
        if do_export_book
            && let Some(tab) = self.tabs.get(idx)
            && let Some(out) = rfd::FileDialog::new()
                .set_file_name(format!("{doc_name}.tocoreader-backup.json"))
                .add_filter("TocoReader Backup", &["json"])
                .save_file()
        {
            match crate::persistence::export_single_book_backup(
                doc_path.as_deref(),
                &doc_name,
                &tab.annotations,
                &out,
            ) {
                Ok((assets, missing)) => {
                    self.show_toast(
                        ctx,
                        if is_en {
                            if missing > 0 {
                                format!("Exported book backup ({assets} images, {missing} missing)")
                            } else {
                                format!("Exported book backup ({assets} images, SHA-256 verified)")
                            }
                        } else if missing > 0 {
                            format!("已导出单书备份包（含 {assets} 张图片，缺 {missing} 张）")
                        } else {
                            format!("已导出单书备份包（含 {assets} 张图片，已写入 SHA-256 校验）")
                        },
                    );
                }
                Err(e) => self.show_toast(ctx, e),
            }
        }
        if do_export_lib
            && let Some(out) = rfd::FileDialog::new()
                .set_file_name("TocoReader-Library-Backup.json")
                .add_filter("TocoReader Backup", &["json"])
                .save_file()
        {
            let mut docs: Vec<(Option<PathBuf>, String, AnnotationStore)> = Vec::new();
            let mut seen: HashSet<PathBuf> = HashSet::new();
            for tab in &self.tabs {
                if tab.is_blank || tab.is_note_wall || tab.is_recent {
                    continue;
                }
                let p = tab.meta.as_ref().and_then(|m| m.path.clone());
                if let Some(ref pb) = p {
                    seen.insert(pb.clone());
                }
                docs.push((p, tab.display_name().to_owned(), tab.annotations.clone()));
            }
            for p in self.settings.all_known_file_paths() {
                if seen.insert(p.clone()) {
                    let st = AnnotationStore::load_for_pdf(&p);
                    if !st.items.is_empty() || !st.bookmarks.is_empty() {
                        let lbl = self.settings.display_label_for_path(&p);
                        docs.push((Some(p), lbl, st));
                    }
                }
            }
            match crate::persistence::export_full_library_backup(
                &docs,
                &self.settings.collections,
                &out,
            ) {
                Ok((ndocs, nassets, missing)) => {
                    self.show_toast(
                        ctx,
                        if missing > 0 {
                            format!("已导出整库备份（{ndocs} 本书，{nassets} 张图片，缺 {missing} 张）")
                        } else {
                            format!("已导出整库备份（{ndocs} 本书，{nassets} 张图片，不含密码与私人路径）")
                        },
                    );
                }
                Err(e) => self.show_toast(ctx, e),
            }
        }
        if do_import_backup
            && let Some(src) = rfd::FileDialog::new()
                .add_filter("TocoReader Backup", &["json"])
                .pick_file()
        {
            let active_doc_id = self
                .tabs
                .get(idx)
                .and_then(|tb| tb.annotations.document_id.clone());
            let active_unsaved = self.tabs.get(idx).is_some_and(|tb| tb.has_session_edits());
            let known_paths = self.settings.all_known_file_paths();
            let open_ctxs: Vec<crate::persistence::OpenTabImportCtx<'_>> = self
                .tabs
                .iter()
                .filter_map(|tb| {
                    let p = tb.meta.as_ref().and_then(|m| m.path.clone())?;
                    Some(crate::persistence::OpenTabImportCtx {
                        doc_path: p,
                        document_id: tb.annotations.document_id.as_deref(),
                        working: &tb.annotations,
                        committed: &tb.committed,
                        has_unsaved_edits: tb.has_session_edits(),
                    })
                })
                .collect();
            match crate::persistence::plan_backup_import_with_context(
                &src,
                doc_path.as_deref(),
                active_doc_id.as_deref(),
                active_unsaved,
                &open_ctxs,
                &known_paths,
            ) {
                Ok(plan) => {
                    self.pending_backup_import = Some(plan);
                }
                Err(e) => self.show_toast(ctx, e),
            }
        }
        if let Some(allow_override) = do_confirm_import
            && let Some(plan) = self.pending_backup_import.take()
        {
            let open_ctxs: Vec<crate::persistence::OpenTabImportCtx<'_>> = self
                .tabs
                .iter()
                .filter_map(|tb| {
                    let p = tb.meta.as_ref().and_then(|m| m.path.clone())?;
                    Some(crate::persistence::OpenTabImportCtx {
                        doc_path: p,
                        document_id: tb.annotations.document_id.as_deref(),
                        working: &tb.annotations,
                        committed: &tb.committed,
                        has_unsaved_edits: tb.has_session_edits(),
                    })
                })
                .collect();
            match crate::persistence::execute_backup_import_with_context(
                &plan,
                allow_override,
                crate::persistence::ConflictResolution::KeepBoth,
                &open_ctxs,
                None,
            ) {
                Ok(sum) => {
                    // Synchronize EVERY affected open tab cleanly with its 3-way merged formal & working state!
                    for upd in &sum.updated_open_docs {
                        let key = crate::persistence::canonical_path_key(&upd.doc_path);
                        for tab in &mut self.tabs {
                            let tp = tab.meta.as_ref().and_then(|m| m.path.as_ref());
                            if tp.is_some_and(|p| crate::persistence::canonical_path_key(p) == key) {
                                tab.committed = upd.new_committed.clone();
                                tab.annotations = upd.new_working.clone();
                                tab.annotations.dirty = upd.still_has_unsaved;
                                tab.save_status = if upd.still_has_unsaved {
                                    DocSaveStatus::Clean
                                } else {
                                    DocSaveStatus::Saved {
                                        target: AnnotationStore::sidecar_path(&upd.doc_path),
                                        mirror_warning: None,
                                    }
                                };
                            }
                        }
                    }
                    // Restore portable collection memberships by `member_doc_ids` (never by bare filename!)
                    if !plan.bundle.collections.is_empty() {
                        let mut cols_changed = false;
                        for inc_col in &plan.bundle.collections {
                            let mut resolved_files: Vec<PathBuf> = Vec::new();
                            for did in &inc_col.member_doc_ids {
                                if let Some(p) = sum
                                    .resolved_doc_paths
                                    .get(did)
                                    .cloned()
                                    .or_else(|| crate::persistence::resolve_doc_binding(did).map(|b| b.path))
                                    && p.is_file()
                                    && !resolved_files.contains(&p)
                                {
                                    resolved_files.push(p);
                                }
                            }
                            if resolved_files.is_empty() && inc_col.member_doc_ids.is_empty() {
                                continue;
                            }
                            if let Some(existing) = self
                                .settings
                                .collections
                                .iter_mut()
                                .find(|c| c.id == inc_col.id || c.name == inc_col.name)
                            {
                                for f in resolved_files {
                                    if !existing.files.contains(&f) {
                                        existing.files.push(f);
                                        cols_changed = true;
                                    }
                                }
                                for did in &inc_col.member_doc_ids {
                                    if !existing.member_doc_ids.contains(did) {
                                        existing.member_doc_ids.push(did.clone());
                                        cols_changed = true;
                                    }
                                }
                            } else {
                                let mut new_col = inc_col.clone();
                                new_col.files = resolved_files;
                                self.settings.collections.push(new_col);
                                cols_changed = true;
                            }
                        }
                        if cols_changed {
                            self.settings.save();
                        }
                    }
                    self.note_wall_cache.dirty = true;
                    let msg = if is_en {
                        let mut parts = vec![format!(
                            "Import done: {} saved, +{} notes, +{} bookmarks",
                            sum.committed_docs, sum.annotations_added, sum.bookmarks_added
                        )];
                        if sum.pending_unbound_docs > 0 {
                            parts.push(format!("{} pending binding", sum.pending_unbound_docs));
                        }
                        if sum.draft_only_docs > 0 {
                            parts.push(format!("{} draft only", sum.draft_only_docs));
                        }
                        if !sum.failed_docs.is_empty() || sum.assets_failed > 0 {
                            parts.push(format!(
                                "{} doc / {} image failed",
                                sum.failed_docs.len(),
                                sum.assets_failed
                            ));
                        }
                        parts.join(" · ")
                    } else {
                        let mut parts = vec![format!(
                            "导入完成：写回 {} 本（新增 {} 批注、{} 书签）",
                            sum.committed_docs, sum.annotations_added, sum.bookmarks_added
                        )];
                        if sum.pending_unbound_docs > 0 {
                            parts.push(format!("待绑定 {} 本", sum.pending_unbound_docs));
                        }
                        if sum.draft_only_docs > 0 {
                            parts.push(format!("仅草稿 {} 本", sum.draft_only_docs));
                        }
                        if !sum.failed_docs.is_empty() || sum.assets_failed > 0 {
                            parts.push(format!(
                                "失败 {} 本 / {} 图",
                                sum.failed_docs.len(),
                                sum.assets_failed
                            ));
                        }
                        parts.join(" · ")
                    };
                    self.show_toast(ctx, msg);
                }
                Err(e) => self.show_toast(ctx, e),
            }
        }
    }

}