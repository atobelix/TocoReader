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
                            let pages_str = if is_en {
                                format!("{} pages", meta.page_sizes.len())
                            } else {
                                format!("{} 页", meta.page_sizes.len())
                            };
                            let rows: Vec<(&str, String)> = vec![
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
                                (
                                    t.prop_page_size,
                                    format!("{pw_mm:.1} × {ph_mm:.1} mm ({pw:.0} × {ph:.0} pt)"),
                                ),
                                (t.prop_pdf_version, meta.pdf_version.clone()),
                                (t.prop_title, meta.title.clone().unwrap_or_else(|| "—".into())),
                                (t.prop_author, meta.author.clone().unwrap_or_else(|| "—".into())),
                                (t.prop_creator, meta.creator.clone().unwrap_or_else(|| "—".into())),
                            ];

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
        let Some(pending) = self.pending_close else {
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
        let w = 420.0f32.min(screen.width() - 48.0);
        let h = 168.0;
        let pos = Pos2::new(
            (screen.center().x - w * 0.5).round(),
            (screen.center().y - h * 0.5).round(),
        );
        let msg = match pending {
            PendingClose::Tab(idx) => {
                let name = self
                    .tabs
                    .get(idx)
                    .map(|t| t.display_name().to_owned())
                    .unwrap_or_else(|| if is_en { "this document" } else { "当前文档" }.into());
                if is_en {
                    format!("Save annotation changes to \"{name}\"?")
                } else {
                    format!("是否保存对「{name}」的标注修改？")
                }
            }
            PendingClose::Window => t.save_changes_window.to_owned(),
        };

        let mut action: Option<u8> = None; // 0=cancel, 1=discard, 2=save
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
                        ui.spacing_mut().item_spacing.y = 10.0;
                        ui.label(
                            RichText::new(t.save_changes_title)
                                .font(heading(16.0))
                                .color(pal.ink_primary),
                        );
                        ui.label(RichText::new(&msg).font(body()).color(pal.ink_secondary));
                        ui.add_space(10.0);

                        let measure = |lbl: &str| {
                            (ui.painter()
                                .layout_no_wrap(lbl.to_owned(), body(), pal.ink_primary)
                                .size()
                                .x
                                + 32.0)
                                .max(84.0)
                        };
                        let w_save = measure(t.save);
                        let w_dont = measure(t.dont_save);
                        let w_cancel = measure(t.cancel);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if dialog_button(ui, pal, t.save, true, w_save) {
                                action = Some(2);
                            }
                            if dialog_button(ui, pal, t.dont_save, false, w_dont) {
                                action = Some(1);
                            }
                            if dialog_button(ui, pal, t.cancel, false, w_cancel) {
                                action = Some(0);
                            }
                        });
                    });
            });

        match action {
            Some(0) => self.pending_close = None,
            Some(1) => {
                self.pending_close = None;
                match pending {
                    PendingClose::Tab(idx) => self.close_tab_now(idx, false),
                    PendingClose::Window => {
                        for tab in &mut self.tabs {
                            tab.discard_session_edits();
                        }
                        self.allow_window_close = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
            Some(2) => {
                self.pending_close = None;
                match pending {
                    PendingClose::Tab(idx) => self.close_tab_now(idx, true),
                    PendingClose::Window => {
                        for tab in &mut self.tabs {
                            tab.force_save();
                        }
                        self.allow_window_close = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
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

    /// Clean, neutral Help & Feedback modal (quick guide, shortcut peek tip, diagnostics copy, log locate, GitHub Issues).
    pub(super) fn show_help_feedback_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.help_open {
            return;
        }
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let w = 480.0f32.min(screen.width() - 40.0);

        let mut close_now = false;
        let mut open_shortcuts = false;
        let mut check_updates = false;
        let mut toast_msg: Option<String> = None;

        egui::Area::new(Id::new("help_feedback_backdrop"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    close_now = true;
                }
            });

        egui::Area::new(Id::new("help_feedback_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        let inner_w = (w - 44.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);

                        // Header
                        let (hdr, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 30.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                Pos2::new(hdr.left() + 12.0, hdr.center().y),
                                Vec2::splat(20.0),
                            ),
                            Icon::BrandMark,
                            pal.ink_primary,
                        );
                        ui.painter().text(
                            Pos2::new(hdr.left() + 30.0, hdr.center().y),
                            Align2::LEFT_CENTER,
                            if is_en { "Help & Feedback" } else { "帮助与反馈" },
                            heading(16.0),
                            pal.ink_primary,
                        );
                        ui.painter().text(
                            Pos2::new(hdr.right() - 34.0, hdr.center().y),
                            Align2::RIGHT_CENTER,
                            format!("v{}", env!("CARGO_PKG_VERSION")),
                            tabular_caption(),
                            pal.ink_muted,
                        );
                        let close_r = Rect::from_center_size(
                            Pos2::new(hdr.right() - 12.0, hdr.center().y),
                            Vec2::splat(26.0),
                        );
                        let cresp = ui
                            .interact(close_r, Id::new("help_modal_close"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if cresp.hovered() {
                            ui.painter().rect_filled(close_r, CONTROL_RADIUS, pal.hover_gray);
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(close_r.center(), Vec2::splat(14.0)),
                            Icon::Close,
                            if cresp.hovered() {
                                pal.ink_primary
                            } else {
                                pal.ink_secondary
                            },
                        );
                        if cresp.clicked() {
                            close_now = true;
                        }

                        // Quick usage cards inside calm recessed surface
                        Frame::NONE
                            .fill(pal.bg_subtle)
                            .corner_radius(POPOVER_ITEM_RADIUS)
                            .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width((inner_w - 28.0).max(200.0));
                                ui.spacing_mut().item_spacing.y = 8.0;
                                let tips: [(&str, &str); 3] = if is_en {
                                    [
                                        (
                                            "Hold Alt to Peek Shortcuts",
                                            "Menus and buttons stay uncluttered by default; hold Alt anytime to reveal keyboard shortcuts.",
                                        ),
                                        (
                                            "Notes, Note Wall & Card Studio",
                                            "Select text to highlight or add margin notes, review all notes in Note Wall, and export crisp excerpt cards.",
                                        ),
                                        (
                                            "Split View & Citation Preview",
                                            "Hover footnotes/citations for a live mini-preview, or open Split View from the reader toolbar.",
                                        ),
                                    ]
                                } else {
                                    [
                                        (
                                            "按住 Alt 随时查看快捷键",
                                            "界面默认保持安静克制，按住 Alt 键即可在菜单与按钮提示中显示对应快捷键。",
                                        ),
                                        (
                                            "批注、便签墙与摘录卡片",
                                            "划词可高亮或添加页边便签；在左侧打开便签墙统一回顾，并一键导出纸墨摘录卡片。",
                                        ),
                                        (
                                            "分屏对照与文献小窗预览",
                                            "悬停文内引用或目录链接可原地预览目标内容，也可从工具栏开启左右分屏对照阅读。",
                                        ),
                                    ]
                                };
                                for (idx, (title, desc)) in tips.into_iter().enumerate() {
                                    if idx > 0 {
                                        hairline_h(ui, pal);
                                    }
                                    ui.label(
                                        RichText::new(title)
                                            .font(body())
                                            .color(pal.ink_primary),
                                    );
                                    ui.label(
                                        RichText::new(desc)
                                            .font(caption())
                                            .color(pal.ink_secondary),
                                    );
                                }
                            });

                        // Action list rows
                        Frame::NONE
                            .fill(pal.bg_surface)
                            .corner_radius(POPOVER_ITEM_RADIUS)
                            .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_width((inner_w - 12.0).max(200.0));
                                ui.spacing_mut().item_spacing.y = 2.0;

                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::Keyboard,
                                    if is_en { "Keyboard Shortcuts Reference" } else { "查看完整快捷键列表" },
                                    "",
                                ) {
                                    open_shortcuts = true;
                                    close_now = true;
                                }
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::Link,
                                    if is_en { "Report a Bug or Suggest a Feature (GitHub)" } else { "反馈问题或提交建议（GitHub Issues）" },
                                    "",
                                ) {
                                    let url = "https://github.com/atobelix/TocoReader/issues/new/choose";
                                    if let Err(e) = crate::sys_integration::open_external_url(url) {
                                        toast_msg = Some(e);
                                    } else {
                                        close_now = true;
                                    }
                                }
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::Copy,
                                    if is_en { "Copy Diagnostics Summary" } else { "复制诊断与版本信息" },
                                    "",
                                ) {
                                    let diag = format!(
                                        "TocoReader v{}\nOS: {} ({})\nTheme: {:?}\nLog: {}",
                                        env!("CARGO_PKG_VERSION"),
                                        std::env::consts::OS,
                                        std::env::consts::ARCH,
                                        self.settings.app_theme,
                                        crate::logger::log_file_path().display()
                                    );
                                    ctx.copy_text(diag);
                                    toast_msg = Some(if is_en {
                                        "Diagnostics info copied to clipboard".into()
                                    } else {
                                        "已复制诊断与版本信息到剪贴板".into()
                                    });
                                }
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::FolderOpen,
                                    if is_en { "Reveal Diagnostic Log File" } else { "打开本地诊断日志目录" },
                                    "",
                                ) {
                                    let log_path = crate::logger::log_file_path();
                                    if !log_path.exists() {
                                        crate::logger::write_entry(
                                            &log_path,
                                            "INFO",
                                            "help",
                                            "Diagnostic log opened from Help & Feedback",
                                        );
                                    }
                                    if let Err(e) = crate::sys_integration::reveal_in_explorer(&log_path) {
                                        toast_msg = Some(e);
                                    }
                                }
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::Update,
                                    if is_en { "Check for Updates" } else { "检查软件更新" },
                                    "",
                                ) {
                                    check_updates = true;
                                    close_now = true;
                                }
                            });
                    });
            });

        if close_now {
            self.help_open = false;
        }
        if open_shortcuts {
            self.settings_section = SettingsSection::Shortcuts;
            self.settings_open = true;
        }
        if check_updates {
            self.updater.modal_open = true;
            if self.updater.status.release().is_none() {
                self.updater.start_check(ctx, true);
            }
        }
        if let Some(msg) = toast_msg {
            self.show_toast(ctx, msg);
        }
    }

}
