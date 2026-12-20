//! Full-featured right-hand comparison split pane sharing the main rendering & interaction pipeline.
use super::*;

impl TocoReaderApp {
    /// Optional right-hand comparison split pane — full-featured reading view sharing the same
    /// rendering & interaction pipeline as the primary canvas (1:1 ViewportRegion up to 2000%,
    /// Two-Page Spread & Auto-Crop Margins, per-page highlight compositing, annotations & search
    /// matches, text selection & copy, clickable links, and cursor-anchored Ctrl+Scroll zoom).
    pub(super) fn show_split_pane(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let Some(sp_tab_idx) = self.split_pane.as_ref().map(|s| s.tab_idx) else {
            return;
        };
        if sp_tab_idx >= self.tabs.len()
            || self.tabs[sp_tab_idx].is_blank
            || self.tabs[sp_tab_idx].load_error.is_some()
        {
            self.split_pane = None;
            return;
        }
        if self.tabs[sp_tab_idx].meta.is_none() {
            return;
        }
        if self.tabs.is_empty() || self.tabs[self.active_tab].is_blank {
            return;
        }

        let total_avail_w = ui.available_width().max(320.0);
        if self.split_resizing {
            let down = ui.ctx().input(|i| i.pointer.primary_down());
            if !down {
                self.split_resizing = false;
                self.settings.save();
            } else if let Some(ptr) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                let right_edge = ui.ctx().content_rect().right();
                let desired_w = (right_edge - ptr.x).clamp(220.0, (total_avail_w * 0.76).max(240.0));
                self.settings.split_ratio = (desired_w / total_avail_w).clamp(0.25, 0.75);
                if let Some(sp) = self.split_pane.as_mut() {
                    sp.invalidate_regions();
                }
            }
        }
        let ratio = self.settings.split_ratio.clamp(0.25, 0.75);
        let pane_w = (total_avail_w * ratio).clamp(208.0, (total_avail_w - 200.0).max(208.0));
        let tone = self.effective_paper_tone_for_tab(&self.tabs[sp_tab_idx]);
        let paper_fill = page_paper_fill(tone);
        let page_is_dark = tone == PaperTone::NightInvert;
        let page_gap = self.settings.page_gap.pixels();
        let cover_alone = self.settings.cover_page_alone;
        let ppp = ui.ctx().pixels_per_point();
        let now_time = ui.ctx().input(|i| i.time);
        let keep_raw_preview =
            !self.settings.theme_sync_prompted || self.theme_sync_modal.is_some();
        let mut close_split = false;
        let mut switch_split_tab: Option<usize> = None;
        let mut split_picker_anchor: Option<Pos2> = None;
        let mut base_reqs: Vec<(u64, usize, u32)> = Vec::new();
        let mut region_reqs: Vec<(u64, usize, RenderKind)> = Vec::new();
        let mut meta_reqs: Vec<(u64, usize)> = Vec::new();
        let mut text_reqs: Vec<(u64, usize)> = Vec::new();
        let mut open_uri: Option<String> = None;
        let mut missing_sig_imgs: Vec<String> = Vec::new();
        let split_pdf_path = self.tabs[sp_tab_idx]
            .meta
            .as_ref()
            .and_then(|m| m.path.clone());

        egui::Panel::right("tocoreader_split_pane")
            .exact_size(pane_w)
            .frame(Frame::NONE.fill(pal.bg_canvas).inner_margin(Margin::ZERO))
            .show_separator_line(false)
            .show(ui, |ui| {
                let full_rect = ui.max_rect();
                let lx = full_rect.left().round() + 0.5;
                // Interactive draggable divider on the left edge of the split pane
                let div_r = Rect::from_min_max(
                    Pos2::new(lx - 4.0, full_rect.top()),
                    Pos2::new(lx + 4.0, full_rect.bottom()),
                );
                let div_resp = ui.interact(div_r, Id::new("tocoreader_split_divider"), Sense::drag());
                if div_resp.hovered() || self.split_resizing {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                if div_resp.drag_started_by(PointerButton::Primary) {
                    self.split_resizing = true;
                }
                ui.painter().line_segment(
                    [
                        Pos2::new(lx, full_rect.top()),
                        Pos2::new(lx, full_rect.bottom()),
                    ],
                    Stroke::new(
                        if div_resp.hovered() || self.split_resizing { 2.0 } else { 1.0 },
                        if div_resp.hovered() || self.split_resizing {
                            pal.brand_accent
                        } else {
                            pal.line_strong
                        },
                    ),
                );

                // Minimal split-pane control header
                let hdr_h = 34.0;
                Frame::NONE
                    .fill(pal.bg_surface)
                    .inner_margin(Margin::symmetric(10, 0))
                    .show(ui, |ui| {
                        let (hr, _) = ui.allocate_exact_size(
                            Vec2::new((pane_w - 20.0).max(120.0), hdr_h),
                            Sense::hover(),
                        );
                        let by = hr.bottom().round() - 0.5;
                        ui.painter().line_segment(
                            [
                                Pos2::new(full_rect.left(), by),
                                Pos2::new(full_rect.right(), by),
                            ],
                            Stroke::new(1.0, pal.line_hair),
                        );

                        let doc_name = self.tabs[sp_tab_idx].display_name().to_owned();
                        let page_count = self.tabs[sp_tab_idx].page_count();
                        let doc_tabs: Vec<usize> = self
                            .tabs
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| t.meta.is_some())
                            .map(|(i, _)| i)
                            .collect();

                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(hr)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let title_font = caption();
                                let max_tw = (hr.width() - 188.0).max(40.0);
                                let short =
                                    truncate_to_width(ui.painter(), &doc_name, &title_font, max_tw);
                                let label_txt = if doc_tabs.len() > 1 {
                                    format!("{short} ▾")
                                } else {
                                    short
                                };
                                let title_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(label_txt)
                                                .font(caption())
                                                .color(pal.ink_primary),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .on_hover_cursor(if doc_tabs.len() > 1 {
                                        CursorIcon::PointingHand
                                    } else {
                                        CursorIcon::Default
                                    });
                                let split_t = self.tr();
                                if doc_tabs.len() > 1 {
                                    split_picker_anchor =
                                        Some(Pos2::new(hr.left(), hr.bottom() + 4.0));
                                    if title_resp
                                        .on_hover_text(split_t.tab_switch_split)
                                        .clicked()
                                    {
                                        self.split_picker_open = !self.split_picker_open;
                                    }
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if icon_button_sized(
                                        ui,
                                        pal,
                                        Icon::Close,
                                        Vec2::splat(24.0),
                                        12.0,
                                        false,
                                        true,
                                        split_t.split_close,
                                    )
                                    .clicked()
                                    {
                                        close_split = true;
                                    }

                                    if let Some(sp) = self.split_pane.as_mut() {
                                        if icon_button_sized(
                                            ui,
                                            pal,
                                            Icon::ZoomIn,
                                            Vec2::splat(24.0),
                                            13.0,
                                            false,
                                            true,
                                            split_t.zoom_in,
                                        )
                                        .clicked()
                                        {
                                            let next = (sp.zoom * 1.2).clamp(MIN_ZOOM, MAX_ZOOM);
                                            sp.zoom_around_point(next, None, now_time);
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "{}%",
                                                (sp.zoom * 100.0).round() as i32
                                            ))
                                            .font(tabular_caption())
                                            .color(pal.ink_secondary),
                                        );
                                        if icon_button_sized(
                                            ui,
                                            pal,
                                            Icon::ZoomOut,
                                            Vec2::splat(24.0),
                                            13.0,
                                            false,
                                            true,
                                            split_t.zoom_out,
                                        )
                                        .clicked()
                                        {
                                            let next = (sp.zoom / 1.2).clamp(MIN_ZOOM, MAX_ZOOM);
                                            sp.zoom_around_point(next, None, now_time);
                                        }
                                        if hr.width() >= 264.0 {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}/{}",
                                                    sp.current_page + 1,
                                                    page_count
                                                ))
                                                .font(tabular_caption())
                                                .color(pal.ink_muted),
                                            );
                                        }
                                    }
                                });
                            },
                        );
                    });

                let Some(sp) = self.split_pane.as_mut() else {
                    return;
                };
                // Flow-native documents (EPUB / Markdown / TXT) share `Arc<FlowDocument>` with zero cloning
                // and render complete prose, figures/images, callouts, tables, math & code blocks!
                if let Some(flow) = self.tabs[sp_tab_idx].flow_doc.clone()
                    && self.tabs[sp_tab_idx]
                        .meta
                        .as_ref()
                        .is_some_and(|m| m.kind.is_flow_native())
                {
                    let bg = match tone {
                        PaperTone::PureWhite => Color32::from_gray(252),
                        PaperTone::WarmPaper => Color32::from_rgb(248, 243, 231),
                        PaperTone::SoftGray => Color32::from_gray(238),
                        PaperTone::NightInvert => Color32::from_gray(20),
                    };
                    let ink = if tone == PaperTone::NightInvert {
                        Color32::from_gray(222)
                    } else {
                        Color32::from_gray(30)
                    };
                    let muted = if tone == PaperTone::NightInvert {
                        Color32::from_gray(142)
                    } else {
                        Color32::from_gray(112)
                    };
                    let fs = (self.settings.reading_typography.font_size * 0.92 * sp.zoom.clamp(0.7, 1.5))
                        .clamp(12.5, 26.0);
                    let fam = self.settings.reading_typography.resolved_font_family();
                    let sp_doc_id = self.tabs[sp_tab_idx].doc_id;
                    let mut sp_decode_imgs: Vec<String> = Vec::new();
                    if let Some(sp_mut) = self.split_pane.as_mut() {
                        sp_mut.last_canvas_inner_rect = ui.available_rect_before_wrap();
                    }
                    Frame::NONE
                        .fill(bg)
                        .inner_margin(Margin::symmetric(20, 16))
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt(("split_flow_scroll", sp_doc_id))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = (fs * 0.55).clamp(7.0, 16.0);
                                    let max_w = ui.available_width().max(140.0);
                                    for blk in &flow.blocks {
                                        match blk {
                                            crate::flow_doc::FlowBlock::Figure {
                                                image_id,
                                                caption: fig_cap,
                                                aspect_ratio,
                                                ..
                                            } => {
                                                let fig_w = max_w.min(540.0);
                                                let fig_h = (fig_w / aspect_ratio.clamp(0.25, 4.0))
                                                    .clamp(60.0, 480.0);
                                                if let Some((tex, _)) =
                                                    self.tabs[sp_tab_idx].flow_textures.get(image_id)
                                                {
                                                    let (ir, _) = ui.allocate_exact_size(
                                                        Vec2::new(fig_w, fig_h),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().image(
                                                        tex.id(),
                                                        ir,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1.0, 1.0),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                } else {
                                                    let (ir, _) = ui.allocate_exact_size(
                                                        Vec2::new(fig_w, fig_h.min(180.0)),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        ir,
                                                        CONTROL_RADIUS,
                                                        with_alpha_factor(muted, 0.14),
                                                    );
                                                    if flow.images.contains_key(image_id) {
                                                        sp_decode_imgs.push(image_id.clone());
                                                    }
                                                }
                                                if let Some(cap) = fig_cap
                                                    && !cap.trim().is_empty()
                                                {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(cap.trim())
                                                                .font(caption())
                                                                .color(muted),
                                                        )
                                                        .selectable(true),
                                                    );
                                                }
                                            }
                                            crate::flow_doc::FlowBlock::Divider { .. } => {
                                                let (dr, _) = ui.allocate_exact_size(
                                                    Vec2::new(max_w, 8.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().line_segment(
                                                    [dr.left_center(), dr.right_center()],
                                                    Stroke::new(1.0, with_alpha_factor(muted, 0.25)),
                                                );
                                            }
                                            _ => {
                                                let txt = blk.plain_text();
                                                if txt.trim().is_empty() {
                                                    continue;
                                                }
                                                match blk {
                                                    crate::flow_doc::FlowBlock::Heading { level, .. } => {
                                                        let hsz = (fs * match *level { 1 => 1.42, 2 => 1.24, _ => 1.10 }).clamp(14.5, 30.0);
                                                        ui.add_space(if *level <= 2 { 10.0 } else { 4.0 });
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(txt)
                                                                    .font(crate::theme::reading_font_named(hsz, fam, true))
                                                                    .color(ink),
                                                            )
                                                            .selectable(true),
                                                        );
                                                        if *level == 1 {
                                                            let (hr, _) = ui.allocate_exact_size(Vec2::new(max_w, 4.0), Sense::hover());
                                                            ui.painter().line_segment(
                                                                [hr.left_center(), hr.right_center()],
                                                                Stroke::new(crate::theme::HAIRLINE_WIDTH, with_alpha_factor(muted, 0.28)),
                                                            );
                                                        }
                                                    }
                                                    crate::flow_doc::FlowBlock::Quote { .. }
                                                    | crate::flow_doc::FlowBlock::Callout { .. } => {
                                                        Frame::NONE
                                                            .fill(with_alpha_factor(muted, if tone == PaperTone::NightInvert { 0.14 } else { 0.08 }))
                                                            .corner_radius(CONTROL_RADIUS)
                                                            .inner_margin(Margin::symmetric(12, 8))
                                                            .show(ui, |ui| {
                                                                ui.set_width((max_w - 24.0).max(120.0));
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(txt)
                                                                            .font(crate::theme::reading_font_named(fs * 0.94, fam, false))
                                                                            .color(muted),
                                                                    )
                                                                    .selectable(true),
                                                                );
                                                            });
                                                    }
                                                    crate::flow_doc::FlowBlock::CodeBlock { .. }
                                                    | crate::flow_doc::FlowBlock::MathBlock { .. } => {
                                                        Frame::NONE
                                                            .fill(with_alpha_factor(muted, if tone == PaperTone::NightInvert { 0.18 } else { 0.10 }))
                                                            .corner_radius(CONTROL_RADIUS)
                                                            .inner_margin(Margin::symmetric(10, 8))
                                                            .show(ui, |ui| {
                                                                ui.set_width((max_w - 20.0).max(120.0));
                                                                ScrollArea::horizontal()
                                                                    .id_salt(("sp_code_h", sp_doc_id, txt.len()))
                                                                    .auto_shrink([false, true])
                                                                    .show(ui, |ui| {
                                                                        ui.add(
                                                                            egui::Label::new(
                                                                                RichText::new(txt)
                                                                                    .font(FontId::monospace((fs * 0.84).clamp(11.0, 17.0)))
                                                                                    .color(ink),
                                                                            )
                                                                            .selectable(true)
                                                                            .extend(),
                                                                        );
                                                                    });
                                                            });
                                                    }
                                                    _ => {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(txt)
                                                                    .font(crate::theme::reading_font_named(fs, fam, false))
                                                                    .color(ink),
                                                            )
                                                            .selectable(true),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                });
                        });
                    // Decode up to 2 visible split-pane images per frame sharing the tab's LRU texture map
                    let ctx_sp = ui.ctx().clone();
                    for img_id in sp_decode_imgs.into_iter().take(2) {
                        if let Some(raw) = flow.images.get(&img_id)
                            && let Ok(decoded) =
                                crate::formats::decode_raster_image(raw, 32 * 1024 * 1024)
                        {
                            let (w, h, rgba, _) = crate::formats::prepare_page_image_for_canvas(
                                decoded,
                                1200,
                                PaperTone::PureWhite,
                                true,
                            );
                            if w > 0 && h > 0 {
                                let ci = ColorImage::from_rgba_premultiplied([w, h], &rgba);
                                let tex = ctx_sp.load_texture(
                                    format!("flow_img_{sp_doc_id}_{img_id}"),
                                    ci,
                                    TextureOptions::LINEAR,
                                );
                                self.tabs[sp_tab_idx]
                                    .flow_textures
                                    .insert(img_id, (tex, self.frame_counter));
                            }
                        }
                    }
                    return;
                }

                let tab = &mut self.tabs[sp_tab_idx];
                let doc_id = tab.doc_id;
                let page_count = tab.page_count();
                let rotation = tab.rotation_quarters;
                let crop_margins = tab.crop_margins;
                let layout_mode = tab.layout_mode;

                // Auto-fit right pane width cleanly on first frame if zoom hasn't been tuned
                let avail_split_w = ui.available_width();
                let avail_split_h = ui.available_height();
                let view_w = (avail_split_w - 44.0).max(160.0);
                let first_w = tab.page_display_size(0).x.max(1.0);
                let spread_factor =
                    if layout_mode == PageLayoutMode::TwoPageSpread && page_count >= 2 {
                        2.0
                    } else {
                        1.0
                    };
                if sp.zoom <= 0.05 {
                    sp.zoom = (view_w / (first_w * spread_factor)).clamp(MIN_ZOOM, MAX_ZOOM);
                }
                let zoom = sp.zoom;

                // Build single-column or two-page-spread layout matching main canvas geometry
                let spread_gutter = 12.0f32;
                let mut rows: Vec<Vec<usize>> = Vec::new();
                match layout_mode {
                    PageLayoutMode::SingleContinuous => {
                        for p in 0..page_count {
                            rows.push(vec![p]);
                        }
                    }
                    PageLayoutMode::TwoPageSpread => {
                        let mut p = 0;
                        if cover_alone && page_count > 0 {
                            rows.push(vec![0]);
                            p = 1;
                        }
                        while p < page_count {
                            if p + 1 < page_count {
                                rows.push(vec![p, p + 1]);
                                p += 2;
                            } else {
                                rows.push(vec![p]);
                                p += 1;
                            }
                        }
                    }
                }

                let mut page_layouts: Vec<(usize, Pos2, Vec2)> = Vec::with_capacity(page_count);
                let mut page_row_y = vec![0.0f32; page_count];
                let mut page_szs = vec![Vec2::ZERO; page_count];
                let mut max_row_w = 0.0f32;
                let mut acc_y = 16.0f32;
                type SplitRowEntry = (Vec<(usize, Vec2)>, f32, f32, f32);
                let mut row_entries: Vec<SplitRowEntry> =
                    Vec::with_capacity(rows.len());
                for row in rows {
                    let mut items = Vec::with_capacity(row.len());
                    let mut row_w = 0.0f32;
                    let mut row_h = 0.0f32;
                    for (idx, p) in row.into_iter().enumerate() {
                        let sz = tab.page_display_size(p) * zoom;
                        if idx > 0 {
                            row_w += spread_gutter;
                        }
                        row_w += sz.x;
                        row_h = row_h.max(sz.y);
                        page_szs[p] = sz;
                        items.push((p, sz));
                    }
                    max_row_w = max_row_w.max(row_w);
                    row_entries.push((items, row_w, row_h, acc_y));
                    acc_y += row_h + page_gap;
                }

                let raw_w = max_row_w + 28.0;
                let needs_h = raw_w > avail_split_w + 1.0;
                let content_w = if needs_h {
                    raw_w
                } else {
                    (avail_split_w - 14.0).max(100.0)
                };
                let total_h = (acc_y + 24.0).max(avail_split_h);
                let snap_px = |v: f32| (v * ppp).round() / ppp;

                for (items, row_w, row_h, y) in row_entries {
                    let mut x = (content_w - row_w) * 0.5;
                    for (p, sz) in items {
                        let py = y + (row_h - sz.y) * 0.5;
                        page_row_y[p] = py;
                        page_layouts.push((p, Pos2::new(x, py), sz));
                        x += sz.x + spread_gutter;
                    }
                }

                let mut scroll = ScrollArea::new([needs_h, true])
                    .id_salt(("split_scroll", doc_id))
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
                    .animated(false)
                    .auto_shrink([false, false]);

                if let Some(anchor) = sp.pending_zoom_anchor.take()
                    && let Some((_, rel_pos, sz)) =
                        page_layouts.iter().find(|(p, _, _)| *p == anchor.page_idx)
                {
                    let target_x = (rel_pos.x + anchor.norm_x * sz.x - anchor.cursor_in_view.x)
                        .clamp(0.0, (content_w - avail_split_w).max(0.0));
                    let target_y = (rel_pos.y + anchor.norm_y * sz.y - anchor.cursor_in_view.y)
                        .clamp(0.0, (total_h - avail_split_h).max(0.0));
                    scroll = scroll
                        .horizontal_scroll_offset(target_x)
                        .vertical_scroll_offset(target_y);
                } else if let Some((pg, yn)) = sp.pending_scroll_target.take()
                    && let Some(&y) = page_row_y.get(pg)
                {
                    let h = page_szs.get(pg).map_or(0.0, |s| s.y);
                    let target_y = (y + yn * h - avail_split_h * 0.35).max(0.0);
                    scroll = scroll.vertical_scroll_offset(target_y);
                } else if let Some(pg) = sp.pending_scroll_to_page.take()
                    && let Some(&y) = page_row_y.get(pg)
                {
                    scroll = scroll.vertical_scroll_offset((y - 10.0).max(0.0));
                }

                let hover_pos = ui.input(|i| i.pointer.hover_pos());
                let primary_released = ui.input(|i| i.pointer.primary_released());
                let mut new_page_rects: Vec<(usize, Rect)> = Vec::new();
                let mut jump_internal: Option<(usize, Option<f32>)> = None;

                let out = scroll.show(ui, |ui| {
                    let vp = ui.clip_rect();
                    let center_y = vp.center().y;
                    let (canvas_rect, _) =
                        ui.allocate_exact_size(Vec2::new(content_w, total_h), Sense::hover());
                    let mut best: Option<(usize, f32)> = None;

                    for &(page_idx, rel_pos, sz) in &page_layouts {
                        let vis_page_rect = Rect::from_min_size(
                            Pos2::new(
                                snap_px(canvas_rect.left() + rel_pos.x),
                                snap_px(canvas_rect.top() + rel_pos.y),
                            ),
                            sz,
                        );
                        if !vis_page_rect.intersects(vp.expand(240.0)) {
                            continue;
                        }
                        new_page_rects.push((page_idx, vis_page_rect));

                        let d = (vis_page_rect.center().y - center_y).abs();
                        if best.is_none_or(|(_, bd)| d < bd) {
                            best = Some((page_idx, d));
                        }

                        // Virtual uncropped full page rect (100% consistent with main canvas)
                        let crop_r = tab.effective_crop(page_idx);
                        let page_rect = if crop_margins {
                            let (cx0, cy0, cw, ch) = match rotation % 4 {
                                0 => (crop_r.x0, crop_r.y0, crop_r.width(), crop_r.height()),
                                1 => (1.0 - crop_r.y1, crop_r.x0, crop_r.height(), crop_r.width()),
                                2 => (
                                    1.0 - crop_r.x1,
                                    1.0 - crop_r.y1,
                                    crop_r.width(),
                                    crop_r.height(),
                                ),
                                _ => (
                                    crop_r.y0,
                                    1.0 - crop_r.x1,
                                    crop_r.height(),
                                    crop_r.width(),
                                ),
                            };
                            let full_w = vis_page_rect.width() / cw.max(0.2);
                            let full_h = vis_page_rect.height() / ch.max(0.2);
                            Rect::from_min_size(
                                Pos2::new(
                                    vis_page_rect.left() - cx0 * full_w,
                                    vis_page_rect.top() - cy0 * full_h,
                                ),
                                Vec2::new(full_w, full_h),
                            )
                        } else {
                            vis_page_rect
                        };

                        // 1) Lazy BasePage, PageMeta (links + native annots), and PageText
                        if !tab.page_textures.contains_key(&page_idx)
                            && tab.requested_base.insert(page_idx)
                        {
                            let bs = (1.35 * ppp).clamp(0.8, 2.0);
                            base_reqs.push((doc_id, page_idx, (bs * 1000.0) as u32));
                        }
                        if tab.requested_meta_pages.insert(page_idx) {
                            meta_reqs.push((doc_id, page_idx));
                        }
                        if !tab.page_texts.contains_key(&page_idx)
                            && tab.requested_texts.insert(page_idx)
                        {
                            text_reqs.push((doc_id, page_idx));
                        }

                        // 2) Exact 1:1 physical-pixel ViewportRegion render (debounced 95ms during motion)
                        let vis_strict = vis_page_rect.intersect(vp);
                        if vis_strict.is_positive() {
                            let raw_sz = tab.page_raw_size(page_idx);
                            let scale_milli =
                                ((zoom * ppp * 1000.0).round() as u32).clamp(150, 64000);
                            let full_phys_w = ((raw_sz.x as f64) * (scale_milli as f64 / 1000.0))
                                .round()
                                .max(1.0) as u32;
                            let full_phys_h = ((raw_sz.y as f64) * (scale_milli as f64 / 1000.0))
                                .round()
                                .max(1.0) as u32;
                            let sc0 = screen_to_norm(vis_strict.left_top(), page_rect, rotation);
                            let sc1 =
                                screen_to_norm(vis_strict.right_bottom(), page_rect, rotation);
                            let s_nx0 = sc0[0].min(sc1[0]).clamp(0.0, 1.0);
                            let s_ny0 = sc0[1].min(sc1[1]).clamp(0.0, 1.0);
                            let s_nx1 = sc0[0].max(sc1[0]).clamp(0.0, 1.0);
                            let s_ny1 = sc0[1].max(sc1[1]).clamp(0.0, 1.0);

                            let region_covers = sp.region_textures.get(&page_idx).is_some_and(|c| {
                                let scale_diff =
                                    (c.scale_milli as i32 - scale_milli as i32).abs();
                                let scale_ok = scale_diff <= (scale_milli as i32 / 120).max(2);
                                let eps = 0.002;
                                scale_ok
                                    && c.norm_rect.x0 <= s_nx0 + eps
                                    && c.norm_rect.y0 <= s_ny0 + eps
                                    && c.norm_rect.x1 >= s_nx1 - eps
                                    && c.norm_rect.y1 >= s_ny1 - eps
                            });

                            if !region_covers {
                                let motion_active = (now_time - sp.last_scroll_activity_time) < 0.095
                                    || (now_time - sp.last_zoom_activity_time) < 0.095;
                                if motion_active {
                                    ui.ctx().request_repaint_after(
                                        std::time::Duration::from_millis(100),
                                    );
                                } else {
                                    let vis_over = vis_page_rect.intersect(vp.expand(100.0));
                                    let oc0 =
                                        screen_to_norm(vis_over.left_top(), page_rect, rotation);
                                    let oc1 = screen_to_norm(
                                        vis_over.right_bottom(),
                                        page_rect,
                                        rotation,
                                    );
                                    let o_nx0 = oc0[0].min(oc1[0]).clamp(0.0, 1.0);
                                    let o_ny0 = oc0[1].min(oc1[1]).clamp(0.0, 1.0);
                                    let o_nx1 = oc0[0].max(oc1[0]).clamp(0.0, 1.0);
                                    let o_ny1 = oc0[1].max(oc1[1]).clamp(0.0, 1.0);

                                    let mut x0 = (o_nx0 as f64 * full_phys_w as f64)
                                        .floor()
                                        .clamp(0.0, (full_phys_w - 1) as f64)
                                        as u32;
                                    let mut y0 = (o_ny0 as f64 * full_phys_h as f64)
                                        .floor()
                                        .clamp(0.0, (full_phys_h - 1) as f64)
                                        as u32;
                                    let mut x1 = (o_nx1 as f64 * full_phys_w as f64)
                                        .ceil()
                                        .clamp((x0 + 1) as f64, full_phys_w as f64)
                                        as u32;
                                    let mut y1 = (o_ny1 as f64 * full_phys_h as f64)
                                        .ceil()
                                        .clamp((y0 + 1) as f64, full_phys_h as f64)
                                        as u32;

                                    const MAX_CROP_SIDE: u32 = 2560;
                                    if x1 - x0 > MAX_CROP_SIDE {
                                        let cx = (x0 + x1) / 2;
                                        x0 = cx.saturating_sub(MAX_CROP_SIDE / 2);
                                        x1 = (x0 + MAX_CROP_SIDE).min(full_phys_w);
                                    }
                                    if y1 - y0 > MAX_CROP_SIDE {
                                        let cy = (y0 + y1) / 2;
                                        y0 = cy.saturating_sub(MAX_CROP_SIDE / 2);
                                        y1 = (y0 + MAX_CROP_SIDE).min(full_phys_h);
                                    }
                                    let crop_w = (x1 - x0).max(1) as u16;
                                    let crop_h = (y1 - y0).max(1) as u16;
                                    let req_key = (scale_milli, x0, y0, crop_w, crop_h);
                                    if sp.requested_regions.get(&page_idx) != Some(&req_key) {
                                        sp.requested_regions.insert(page_idx, req_key);
                                        let norm_rect = NormRect {
                                            x0: x0 as f32 / full_phys_w as f32,
                                            y0: y0 as f32 / full_phys_h as f32,
                                            x1: x1 as f32 / full_phys_w as f32,
                                            y1: y1 as f32 / full_phys_h as f32,
                                        };
                                        region_reqs.push((
                                            doc_id,
                                            page_idx,
                                            RenderKind::ViewportRegion {
                                                scale_milli,
                                                crop_x: x0,
                                                crop_y: y0,
                                                crop_w,
                                                crop_h,
                                                norm_rect,
                                            },
                                        ));
                                    }
                                }
                            }
                        }

                        // 3) Paint page paper, BasePage texture, and sharp ViewportRegion with per-page highlight compositing
                        let page_resp = ui.interact(
                            vis_page_rect,
                            Id::new(("split_page_hit", doc_id, page_idx)),
                            Sense::click_and_drag(),
                        );
                        paint_paper_edge(ui.painter(), vis_page_rect, pal);
                        let page_clip = vis_page_rect.intersect(vp);
                        let painter = ui.painter().with_clip_rect(page_clip);
                        painter.rect_filled(vis_page_rect, CornerRadius::ZERO, paper_fill);

                        let hl_rev = tab.annotations.page_revision(page_idx);
                        let annos_ref = &tab.annotations.items;
                        let mut has_page_tex = false;

                        if let Some(cached) = tab.page_textures.get_mut(&page_idx) {
                            if cached.applied_hl_rev != hl_rev {
                                let full_norm = NormRect {
                                    x0: 0.0,
                                    y0: 0.0,
                                    x1: 1.0,
                                    y1: 1.0,
                                };
                                let comp = composite_highlights_into_rgba(
                                    &cached.clean_rgba,
                                    cached.width,
                                    cached.height,
                                    full_norm,
                                    page_idx,
                                    annos_ref,
                                    tone,
                                );
                                let pixels = comp.as_deref().unwrap_or(&cached.clean_rgba);
                                cached.texture.set(
                                    ColorImage::from_rgba_premultiplied(
                                        [cached.width, cached.height],
                                        pixels,
                                    ),
                                    TextureOptions::LINEAR,
                                );
                                cached.applied_hl_rev = hl_rev;
                            }
                            cached.last_used_frame = self.frame_counter;
                            paint_rotated_texture(&painter, cached.texture.id(), page_rect, rotation);
                            has_page_tex = true;
                        }
                        if let Some(reg) = sp.region_textures.get_mut(&page_idx) {
                            if reg.applied_hl_rev != hl_rev {
                                let comp = composite_highlights_into_rgba(
                                    &reg.clean_rgba,
                                    reg.width,
                                    reg.height,
                                    reg.norm_rect,
                                    page_idx,
                                    annos_ref,
                                    tone,
                                );
                                let pixels = comp.as_deref().unwrap_or(&reg.clean_rgba);
                                reg.texture.set(
                                    ColorImage::from_rgba_premultiplied(
                                        [reg.width, reg.height],
                                        pixels,
                                    ),
                                    TextureOptions::LINEAR,
                                );
                                reg.applied_hl_rev = hl_rev;
                            }
                            reg.last_used_frame = self.frame_counter;
                            let reg_rect = reg.norm_rect.to_screen_rect(page_rect, rotation);
                            if reg_rect.intersect(page_rect).is_positive() {
                                paint_rotated_texture(&painter, reg.texture.id(), reg_rect, rotation);
                                has_page_tex = true;
                            }
                        }

                        // 4) Paint search highlights if active for this tab
                        if self.doc_find_open && !tab.search_hits.is_empty() {
                            for (hi, hit) in tab.search_hits.iter().enumerate() {
                                if hit.page == page_idx {
                                    let fill = if hi == tab.current_hit {
                                        SEARCH_CURRENT_FILL
                                    } else {
                                        SEARCH_MATCH_FILL
                                    };
                                    for r in &hit.rects {
                                        let sr = r
                                            .to_screen_rect(page_rect, rotation)
                                            .expand2(Vec2::new(1.0, 0.5));
                                        painter.rect_filled(sr, MICRO_RADIUS, fill);
                                    }
                                }
                            }
                        }

                        // 5) Paint all document annotations & signatures on this page
                        for anno in &tab.annotations.items {
                            if anno.page != page_idx {
                                continue;
                            }
                            draw_annotation(
                                &painter,
                                anno,
                                page_rect,
                                rotation,
                                zoom,
                                false,
                                1.0,
                                has_page_tex,
                                page_is_dark,
                            );
                            if let AnnotationKind::Signature {
                                rect,
                                ink_rgb,
                                image_asset: Some(img_name),
                                ..
                            } = &anno.kind
                            {
                                if let Some((tex, _, _)) = self.note_image_textures.get(img_name) {
                                    let sr = rect.to_screen_rect(page_rect, rotation);
                                    let tint = if page_is_dark {
                                        display_signature_ink(*ink_rgb, true)
                                    } else {
                                        Color32::WHITE
                                    };
                                    painter.image(
                                        tex.id(),
                                        sr,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        tint,
                                    );
                                } else {
                                    missing_sig_imgs.push(img_name.clone());
                                }
                            }
                        }

                        // 6) Paint split-pane text selection
                        if let Some(sel) = &sp.selection
                            && let Some(seg_rects) = sel.rects_for_page(page_idx)
                        {
                            for r in seg_rects {
                                let sr = r
                                    .to_screen_rect(page_rect, rotation)
                                    .expand2(Vec2::new(1.0, 0.5));
                                painter.rect_filled(sr, MICRO_RADIUS, pal.selection_fill);
                            }
                        }

                        // 7) Link hover / click & drag-to-select text interaction
                        let mut hovered_link: Option<LinkTarget> = None;
                        if let Some(hp) = hover_pos
                            && vis_page_rect.contains(hp)
                        {
                            let norm_pt = screen_to_norm(hp, page_rect, rotation);
                            if let Some(links) = tab
                                .meta
                                .as_ref()
                                .and_then(|m| m.page_links.get(page_idx))
                            {
                                for lk in links {
                                    if lk.rect.contains_expanded(norm_pt, 0.003) {
                                        hovered_link = Some(lk.target.clone());
                                        break;
                                    }
                                }
                            }
                            if hovered_link.is_some() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            } else if tab
                                .page_texts
                                .get(&page_idx)
                                .is_some_and(|pt| pt.hit_test_glyph(norm_pt).is_some())
                            {
                                ui.ctx().set_cursor_icon(CursorIcon::Text);
                            }
                        }

                        if page_resp.double_clicked()
                            && let Some(pos) = page_resp.interact_pointer_pos()
                            && let Some(pt) = tab.page_texts.get(&page_idx)
                        {
                            let npt = screen_to_norm(pos, page_rect, rotation);
                            if let Some(gi) = pt.hit_test_glyph(npt) {
                                let (lo, hi) = pt.word_bounds(gi);
                                let (txt, rects) = pt.slice_text_and_rects(lo, hi);
                                sp.selection = Some(TextSelection::single(page_idx, txt, rects, npt));
                                sp.active_text_drag = None;
                            }
                        } else if page_resp.drag_started_by(PointerButton::Primary)
                            && let Some(pos) = page_resp.interact_pointer_pos()
                            && let Some(pt) = tab.page_texts.get(&page_idx)
                        {
                            let npt = screen_to_norm(pos, page_rect, rotation);
                            if let Some(gi) = pt.hit_test_glyph(npt) {
                                sp.active_text_drag = Some((page_idx, gi));
                                let (txt, rects) = pt.slice_text_and_rects(gi, gi);
                                sp.selection = Some(TextSelection::single(page_idx, txt, rects, npt));
                            }
                        } else if page_resp.dragged_by(PointerButton::Primary)
                            && let Some((drag_pg, anchor_g)) = sp.active_text_drag
                            && drag_pg == page_idx
                            && let Some(pos) = page_resp.interact_pointer_pos()
                            && let Some(pt) = tab.page_texts.get(&page_idx)
                        {
                            let npt = screen_to_norm(pos, page_rect, rotation);
                            if let Some(gi) = pt.hit_test_glyph(npt) {
                                let (txt, rects) = pt.slice_text_and_rects(anchor_g, gi);
                                sp.selection = Some(TextSelection::single(page_idx, txt, rects, npt));
                            }
                        } else if page_resp.clicked() {
                            if let Some(target) = hovered_link {
                                match target {
                                    LinkTarget::Page { page, y_norm, .. } => {
                                        jump_internal = Some((page, y_norm));
                                    }
                                    LinkTarget::Uri(url) => {
                                        open_uri = Some(url);
                                    }
                                }
                            } else {
                                sp.selection = None;
                            }
                        }
                    }

                    if primary_released {
                        sp.active_text_drag = None;
                    }
                    if let Some((pg, _)) = best {
                        sp.current_page = pg;
                    }
                });

                sp.last_canvas_inner_rect = out.inner_rect;
                sp.last_page_rects = new_page_rects;
                if (out.state.offset - sp.last_scroll_offset).length_sq() > 0.25 {
                    sp.last_scroll_activity_time = now_time;
                }
                sp.last_scroll_offset = out.state.offset;
                if let Some((pg, yn)) = jump_internal {
                    if let Some(y) = yn {
                        sp.pending_scroll_target = Some((pg, y));
                    } else {
                        sp.pending_scroll_to_page = Some(pg);
                    }
                }
            });

        // Unified 2-Row Orthogonal Selection Capsule inside the comparison split pane (single source of truth!)
        let split_sel_out = if let Some(sp) = &self.split_pane
            && sp.active_text_drag.is_none()
            && let Some(sel) = &sp.selection
            && !sel.full_text().trim().is_empty()
        {
            let anchor_pos = Pos2::new(
                sp.last_canvas_inner_rect.center().x,
                (sp.last_canvas_inner_rect.bottom() - 18.0).max(sp.last_canvas_inner_rect.top() + 80.0),
            );
            Some(selection_bar::show_selection_capsule(
                ui.ctx(),
                &selection_bar::SelectionCapsuleSpec {
                    id_salt: "split_sel_mini_bar",
                    anchor_pos,
                    bounds_rect: sp.last_canvas_inner_rect,
                    prefer_above: true,
                    active_color: self.anno_color,
                    show_peek_pdf: false,
                    show_lookup: !self.settings.selection_lookup_url.trim().is_empty(),
                    lang: self.lang(),
                    pal,
                },
            ))
        } else {
            None
        };
        if let Some(out) = split_sel_out {
            if let Some(c) = out.picked_color {
                self.anno_color = c;
            }
            let col = self.anno_color;
            let auto_save = self.settings.auto_save_annotations;
            let width = self.stroke_width;
            if let Some(style_choice) = out.apply_style
                && let Some(sp) = self.split_pane.as_mut()
                && let Some(sel) = sp.selection.take()
            {
                let tab = &mut self.tabs[sp_tab_idx];
                for seg in &sel.segments {
                    if !seg.rects.is_empty() {
                        let kind = match style_choice {
                            selection_bar::MarkupStyleChoice::Highlight => AnnotationKind::Highlight {
                                rects: seg.rects.clone(),
                                text: seg.text.clone(),
                            },
                            selection_bar::MarkupStyleChoice::Underline => AnnotationKind::Underline {
                                rects: seg.rects.clone(),
                                text: seg.text.clone(),
                                width,
                            },
                            selection_bar::MarkupStyleChoice::Strikeout => AnnotationKind::Strikeout {
                                rects: seg.rects.clone(),
                                text: seg.text.clone(),
                                width,
                            },
                        };
                        tab.annotations.add(seg.page, col, kind);
                    }
                }
                tab.auto_save(auto_save);
            } else if out.open_note
                && let Some(sp) = self.split_pane.as_mut()
                && let Some(sel) = sp.selection.take()
            {
                let tab = &mut self.tabs[sp_tab_idx];
                for seg in &sel.segments {
                    if !seg.rects.is_empty() {
                        tab.annotations.add(
                            seg.page,
                            col,
                            AnnotationKind::Highlight {
                                rects: seg.rects.clone(),
                                text: seg.text.clone(),
                            },
                        );
                    }
                }
                tab.auto_save(auto_save);
            } else if out.copy
                && let Some(sp) = self.split_pane.as_mut()
                && let Some(sel) = sp.selection.take()
            {
                let raw = sel.full_text();
                let txt = if self.settings.smart_copy_text {
                    smart_clean_copied_text(&raw)
                } else {
                    raw
                };
                ui.ctx().copy_text(txt);
                let msg = self.tr().toast_copied;
                let ctx = ui.ctx().clone();
                self.show_toast(&ctx, msg);
            } else if out.card
                && let Some(sp) = self.split_pane.as_mut()
                && let Some(sel) = sp.selection.take()
            {
                let raw = sel.full_text();
                let page = sel.segments.first().map_or(0, |s| s.page);
                let doc_title = self.tabs[sp_tab_idx].display_name().to_owned();
                let draft = card_studio::CardDraft::new(
                    raw,
                    String::new(),
                    Vec::new(),
                    doc_title,
                    page,
                    self.lang(),
                );
                self.open_card_studio(draft);
            } else if out.lookup
                && let Some(sp) = self.split_pane.as_mut()
                && let Some(sel) = sp.selection.take()
            {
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
                    let ctx = ui.ctx().clone();
                    self.show_toast(&ctx, e);
                }
            }
        }

        // Document dropdown picker for Split Pane header
        if self.split_picker_open
            && let Some(anchor_p) = split_picker_anchor
        {
            let doc_tabs: Vec<(usize, String)> = self
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| !t.is_blank && !t.is_note_wall && t.meta.is_some())
                .map(|(i, t)| (i, t.display_name().to_owned()))
                .collect();
            let resp = egui::Area::new(Id::new("split_doc_picker_pop"))
                .order(Order::Foreground)
                .fixed_pos(anchor_p)
                .show(ui.ctx(), |ui| {
                    Frame::NONE
                        .fill(pal.bg_dropdown)
                        .corner_radius(POPOVER_RADIUS)
                        .stroke(Stroke::new(1.0, pal.dropdown_border))
                        .shadow(pal.popover_shadow)
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width(248.0);
                            for (idx, name) in &doc_tabs {
                                let active = *idx == sp_tab_idx;
                                let short = truncate_to_width(ui.painter(), name, &caption(), 200.0);
                                if menu_row(
                                    ui,
                                    pal,
                                    Icon::Document,
                                    &short,
                                    if active { "✓" } else { "" },
                                ) {
                                    switch_split_tab = Some(*idx);
                                    self.split_picker_open = false;
                                }
                            }
                        });
                });
            if ui.ctx().input(|i| i.pointer.any_pressed()) {
                let ptr = ui.ctx().input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                if !resp.response.rect.contains(ptr) {
                    self.split_picker_open = false;
                }
            }
        }

        for img_name in missing_sig_imgs {
            let _ = self.ensure_note_image_texture(ui.ctx(), split_pdf_path.as_deref(), &img_name);
        }
        if let Some(url) = open_uri {
            let _ = open_external_url(&url);
        }
        for (did, page, scale_milli) in base_reqs {
            self.engine.send(EngineCommand::RenderPage {
                doc_id: did,
                page,
                kind: RenderKind::BasePage { scale_milli },
                paper_tone: tone,
                keep_raw_preview,
            });
        }
        for (did, page, kind) in region_reqs {
            self.engine.send(EngineCommand::RenderPage {
                doc_id: did,
                page,
                kind,
                paper_tone: tone,
                keep_raw_preview: false,
            });
        }
        for (did, page) in meta_reqs {
            self.engine
                .send(EngineCommand::EnsurePageMeta { doc_id: did, page });
        }
        for (did, page) in text_reqs {
            self.engine
                .send(EngineCommand::ExtractPageText { doc_id: did, page });
        }
        if close_split {
            self.split_pane = None;
        } else if let Some(next_idx) = switch_split_tab
            && let Some(sp) = self.split_pane.as_mut()
        {
            sp.tab_idx = next_idx;
            sp.current_page = self.tabs[next_idx].current_page;
            sp.pending_scroll_to_page = Some(sp.current_page);
            sp.selection = None;
            sp.active_text_drag = None;
            sp.invalidate_regions();
        }
    }
}

