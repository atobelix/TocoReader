//! Interactive Excerpt Card Export Studio modal: live 2x preview + theme/width/content designer.
use super::*;
use crate::card_export::{
    render_excerpt_card_rgba, CardTheme, CardWidthPreset, ExcerptCardSpec,
};

pub(super) struct CardExportModalState {
    pub spec: ExcerptCardSpec,
    pub saved: Option<serde_json::Value>,
    pub classic: bool,
    preview_tex: Option<(TextureHandle, [usize; 2])>,
    preview_dirty: bool,
}

impl CardExportModalState {
    pub(super) fn new(spec: ExcerptCardSpec) -> Self {
        Self {
            spec,
            saved: None,
            classic: false,
            preview_tex: None,
            preview_dirty: true,
        }
    }
}

impl TocoReaderApp {
    pub(super) fn open_card_export_modal(&mut self, spec: ExcerptCardSpec) {
        self.studio.reset();
        self.card_export_modal = Some(CardExportModalState::new(spec));
        self.context_menu = None;
        self.context_submenu = None;
    }

    pub(super) fn show_card_export_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if self.card_export_modal.as_ref().is_some_and(|state| !state.classic) {
            self.show_paper_studio(ctx,pal);
            return;
        }
        let Some(mut state) = self.card_export_modal.take() else {
            return;
        };
        let lang = self.lang();
        let is_en = lang == ResolvedLang::EnUs;
        let t = strings(lang);

        // Rebuild live 2x preview texture strictly when a setting changed
        if state.preview_dirty || state.preview_tex.is_none() {
            state.preview_dirty = false;
            if let Ok((w, h, rgba)) = render_excerpt_card_rgba(&state.spec) {
                let img = ColorImage::from_rgba_premultiplied([w, h], &rgba);
                let tex = ctx.load_texture(
                    "tocoreader_card_export_preview",
                    img,
                    TextureOptions::LINEAR,
                );
                state.preview_tex = Some((tex, [w, h]));
            }
        }

        let screen = ctx.content_rect();
        let mut close_modal = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut do_copy = false;
        let mut do_save = false;

        egui::Area::new(Id::new("card_export_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    close_modal = true;
                }
            });

        let modal_w = (screen.width() - 56.0).clamp(640.0, 920.0);
        let modal_h = (screen.height() - 56.0).clamp(440.0, 640.0);
        let pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - modal_h * 0.5).round(),
        );

        egui::Area::new(Id::new("card_export_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        let inner_w = modal_w - 44.0;
                        let inner_h = modal_h - 44.0;
                        ui.set_min_size(Vec2::new(inner_w, inner_h));
                        ui.set_max_size(Vec2::new(inner_w, inner_h));
                        ui.spacing_mut().item_spacing.y = 12.0;

                        // Header
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_en {
                                    "Export Excerpt Card"
                                } else {
                                    "导出摘录卡片"
                                })
                                .font(heading(17.0))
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
                                    close_modal = true;
                                }
                            });
                        });

                        let body_h = (inner_h - 42.0).max(260.0);
                        let controls_w = 276.0f32;
                        let preview_w = (inner_w - controls_w - 18.0).max(260.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 18.0;

                            // Left: Live real-time 2x rendered card preview stage (strictly centered in top-down layout!)
                            let stage_bg = if pal.dark {
                                Color32::from_gray(28)
                            } else {
                                Color32::from_gray(242)
                            };
                            let stage_inner_w = (preview_w - 36.0).max(160.0);
                            let stage_inner_h = (body_h - 36.0).max(160.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(preview_w, body_h),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    Frame::NONE
                                        .fill(stage_bg)
                                        .corner_radius(POPOVER_ITEM_RADIUS)
                                        .stroke(Stroke::new(
                                            crate::theme::HAIRLINE_WIDTH,
                                            pal.line_hair,
                                        ))
                                        .inner_margin(Margin::same(18))
                                        .show(ui, |ui| {
                                            ui.set_min_size(Vec2::new(stage_inner_w, stage_inner_h));
                                            ui.set_max_size(Vec2::new(stage_inner_w, stage_inner_h));
                                            ScrollArea::vertical()
                                                .id_salt("card_export_preview_scroll")
                                                .animated(false)
                                                .auto_shrink([false, false])
                                                .show(ui, |ui| {
                                                    if let Some((ref tex, [pw, ph])) =
                                                        state.preview_tex
                                                    {
                                                        let fit_w =
                                                            (stage_inner_w - 16.0).max(120.0);
                                                        let fit_h =
                                                            (stage_inner_h - 16.0).max(120.0);
                                                        let logical_w = pw as f32 * 0.5;
                                                        let logical_h = ph as f32 * 0.5;
                                                        let fit_scale = (fit_w
                                                            / logical_w.max(1.0))
                                                        .min(1.0)
                                                        .min((fit_h / logical_h.max(1.0)).max(0.55));
                                                        let disp = Vec2::new(
                                                            (logical_w * fit_scale).round(),
                                                            (logical_h * fit_scale).round(),
                                                        );
                                                        let board_h =
                                                            stage_inner_h.max(disp.y + 16.0);
                                                        let (board_r, _) = ui.allocate_exact_size(
                                                            Vec2::new(stage_inner_w, board_h),
                                                            Sense::hover(),
                                                        );
                                                        let ir = Rect::from_center_size(
                                                            board_r.center(),
                                                            disp,
                                                        );
                                                        let p = ui.painter();
                                                        p.add(
                                                            pal.popover_shadow.as_shape(
                                                                ir,
                                                                CornerRadius::ZERO,
                                                            ),
                                                        );
                                                        p.image(
                                                            tex.id(),
                                                            ir,
                                                            Rect::from_min_max(
                                                                Pos2::ZERO,
                                                                Pos2::new(1.0, 1.0),
                                                            ),
                                                            Color32::WHITE,
                                                        );
                                                        p.rect_stroke(
                                                            ir,
                                                            CornerRadius::ZERO,
                                                            Stroke::new(
                                                                crate::theme::HAIRLINE_WIDTH,
                                                                pal.line_hair,
                                                            ),
                                                            StrokeKind::Inside,
                                                        );
                                                    }
                                                });
                                        });
                                },
                            );

                            // Right: Design & Content Controls + Action Buttons
                            ui.allocate_ui_with_layout(
                                Vec2::new(controls_w, body_h),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 10.0;

                                    // 1) Theme 2x2 selector
                                    ui.label(
                                        RichText::new(if is_en { "Style" } else { "卡片风格" })
                                            .font(caption())
                                            .color(pal.ink_muted),
                                    );
                                    let gap = 8.0;
                                    let cw = ((controls_w - gap) * 0.5).floor();
                                    let ch = 46.0;
                                    for row in 0..2 {
                                        let (rr, _) = ui.allocate_exact_size(
                                            Vec2::new(controls_w, ch),
                                            Sense::hover(),
                                        );
                                        for col in 0..2 {
                                            let idx = row * 2 + col;
                                            let theme = CardTheme::ALL[idx];
                                            let cr = Rect::from_min_size(
                                                Pos2::new(
                                                    rr.left() + col as f32 * (cw + gap),
                                                    rr.top(),
                                                ),
                                                Vec2::new(cw, ch),
                                            );
                                            let resp = ui
                                                .interact(
                                                    cr,
                                                    Id::new(("ce_theme", idx)),
                                                    Sense::click(),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand);
                                            let selected = state.spec.theme == theme;
                                            let p = ui.painter();
                                            if selected {
                                                p.rect_filled(cr, CONTROL_RADIUS, pal.hover_gray);
                                                p.rect_stroke(
                                                    cr,
                                                    CONTROL_RADIUS,
                                                    Stroke::new(
                                                        1.15,
                                                        with_alpha_factor(pal.brand_accent, 0.75),
                                                    ),
                                                    StrokeKind::Inside,
                                                );
                                            } else if resp.hovered() {
                                                p.rect_filled(cr, CONTROL_RADIUS, pal.hover_gray);
                                            }
                                            // Mini theme swatch dot
                                            let swatch = match theme {
                                                CardTheme::PureWhite => Color32::WHITE,
                                                CardTheme::EditorialPaper => {
                                                    Color32::from_rgb(250, 249, 246)
                                                }
                                                CardTheme::ObsidianNight => {
                                                    Color32::from_rgb(26, 26, 29)
                                                }
                                                CardTheme::TintedPaper => {
                                                    state.spec.color.swatch()
                                                }
                                            };
                                            let sc = Pos2::new(cr.left() + 18.0, cr.center().y);
                                            p.circle_filled(sc, 7.0, swatch);
                                            p.circle_stroke(
                                                sc,
                                                7.0,
                                                Stroke::new(0.75, pal.line_strong),
                                            );
                                            p.text(
                                                Pos2::new(cr.left() + 34.0, cr.center().y),
                                                Align2::LEFT_CENTER,
                                                theme.label_for(lang),
                                                caption(),
                                                if selected {
                                                    pal.ink_primary
                                                } else {
                                                    pal.ink_secondary
                                                },
                                            );
                                            if resp.clicked() && !selected {
                                                state.spec.theme = theme;
                                                state.spec.dark_mode =
                                                    theme == CardTheme::ObsidianNight;
                                                state.preview_dirty = true;
                                            }
                                        }
                                    }

                                    // 2) Width preset segmented pill
                                    ui.label(
                                        RichText::new(if is_en { "Width" } else { "卡片宽度" })
                                            .font(caption())
                                            .color(pal.ink_muted),
                                    );
                                    let (seg_r, _) = ui.allocate_exact_size(
                                        Vec2::new(controls_w, 30.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(seg_r, CONTROL_RADIUS, pal.bg_subtle);
                                    let sw = (seg_r.width() - 4.0) / 3.0;
                                    for (wi, preset) in CardWidthPreset::ALL.into_iter().enumerate()
                                    {
                                        let br = Rect::from_min_size(
                                            Pos2::new(
                                                seg_r.left() + 2.0 + wi as f32 * sw,
                                                seg_r.top() + 2.0,
                                            ),
                                            Vec2::new(sw, seg_r.height() - 4.0),
                                        );
                                        let resp = ui
                                            .interact(
                                                br,
                                                Id::new(("ce_width", wi)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        let active = state.spec.width_preset == preset;
                                        if active {
                                            ui.painter().rect_filled(
                                                br,
                                                CONTROL_RADIUS,
                                                if pal.dark {
                                                    pal.bg_dropdown
                                                } else {
                                                    pal.bg_popover
                                                },
                                            );
                                        }
                                        ui.painter().text(
                                            br.center(),
                                            Align2::CENTER_CENTER,
                                            preset.label_for(lang),
                                            caption(),
                                            if active {
                                                pal.ink_primary
                                            } else {
                                                pal.ink_secondary
                                            },
                                        );
                                        if resp.clicked() && !active {
                                            state.spec.width_preset = preset;
                                            state.preview_dirty = true;
                                        }
                                    }

                                    // 3) Content toggles
                                    ui.label(
                                        RichText::new(if is_en { "Content" } else { "显示内容" })
                                            .font(caption())
                                            .color(pal.ink_muted),
                                    );
                                    let has_quote_src = !state.spec.quote.trim().is_empty();
                                    let has_note_src = !state.spec.note.trim().is_empty();
                                    let has_tags_src = !state.spec.tags.is_empty();
                                    let toggle_opt =
                                        |ui: &mut Ui,
                                         id: &str,
                                         lbl: &str,
                                         val: &mut bool,
                                         enabled: bool| {
                                            let (rr, resp) = ui.allocate_exact_size(
                                                Vec2::new(controls_w, 28.0),
                                                if enabled {
                                                    Sense::click()
                                                } else {
                                                    Sense::hover()
                                                },
                                            );
                                            let resp = if enabled {
                                                resp.on_hover_cursor(CursorIcon::PointingHand)
                                            } else {
                                                resp
                                            };
                                            let p = ui.painter();
                                            p.text(
                                                Pos2::new(rr.left() + 2.0, rr.center().y),
                                                Align2::LEFT_CENTER,
                                                lbl,
                                                body(),
                                                if enabled {
                                                    pal.ink_primary
                                                } else {
                                                    pal.ink_muted
                                                },
                                            );
                                            let tr = Rect::from_center_size(
                                                Pos2::new(rr.right() - 18.0, rr.center().y),
                                                Vec2::new(34.0, 19.0),
                                            );
                                            let on = enabled && *val;
                                            let track = if on {
                                                pal.brand_accent
                                            } else {
                                                pal.bg_switch_off
                                            };
                                            p.rect_filled(tr, PILL_RADIUS, track);
                                            let kx = if on {
                                                tr.right() - 9.5
                                            } else {
                                                tr.left() + 9.5
                                            };
                                            p.circle_filled(
                                                Pos2::new(kx, tr.center().y),
                                                7.0,
                                                Color32::WHITE,
                                            );
                                            let _ = id;
                                            if enabled && resp.clicked() {
                                                *val = !*val;
                                                true
                                            } else {
                                                false
                                            }
                                        };

                                    if toggle_opt(
                                        ui,
                                        "ce_q",
                                        if is_en { "Original Quote" } else { "原文摘录" },
                                        &mut state.spec.show_quote,
                                        has_quote_src,
                                    ) {
                                        state.preview_dirty = true;
                                    }
                                    if toggle_opt(
                                        ui,
                                        "ce_n",
                                        if is_en { "Annotation Note" } else { "批注笔记" },
                                        &mut state.spec.show_note,
                                        has_note_src,
                                    ) {
                                        state.preview_dirty = true;
                                    }
                                    if toggle_opt(
                                        ui,
                                        "ce_t",
                                        if is_en { "Tags" } else { "标签" },
                                        &mut state.spec.show_tags,
                                        has_tags_src,
                                    ) {
                                        state.preview_dirty = true;
                                    }
                                    if toggle_opt(
                                        ui,
                                        "ce_s",
                                        if is_en { "Source & Page" } else { "来源文档与页码" },
                                        &mut state.spec.show_source,
                                        true,
                                    ) {
                                        state.preview_dirty = true;
                                    }
                                    if toggle_opt(
                                        ui,
                                        "ce_b",
                                        if is_en { "Brand Watermark" } else { "品牌角标" },
                                        &mut state.spec.show_brand,
                                        true,
                                    ) {
                                        state.preview_dirty = true;
                                    }

                                    // Spacer pushes action pills cleanly to the bottom right
                                    let rem_h = (ui.available_height() - 40.0).max(6.0);
                                    ui.add_space(rem_h);

                                    let half_btn = ((controls_w - 8.0) * 0.5).floor();
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if dialog_button_with_icon(
                                            ui,
                                            pal,
                                            Some(Icon::CopyCard),
                                            if is_en { "Copy Image" } else { "复制图片" },
                                            false,
                                            half_btn,
                                        ) {
                                            do_copy = true;
                                        }
                                        if dialog_button_with_icon(
                                            ui,
                                            pal,
                                            Some(Icon::SaveCard),
                                            if is_en { "Save PNG…" } else { "保存 PNG…" },
                                            true,
                                            half_btn,
                                        ) {
                                            do_save = true;
                                        }
                                    });
                                },
                            );
                        });
                    });
            });

        let spec_snapshot = state.spec.clone();
        if !close_modal {
            self.card_export_modal = Some(state);
        }
        if do_copy {
            self.copy_excerpt_card_to_clipboard(ctx, spec_snapshot.clone());
        }
        if do_save {
            self.save_excerpt_card_png(ctx, spec_snapshot);
        }
    }
}
