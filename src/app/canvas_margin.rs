//! Right-margin extended callout column: tactile sticky-note cards, non-crossing monotonic
//! stepped leader lines, inline markdown/checkbox editing, tags, and clipboard image attachments.
use super::*;

pub(super) struct MarginColumnParams<'a> {
    pub pal: &'a ThemePalette,
    pub visible_full_pages: &'a [(usize, Rect, Rect, bool, Color32)],
    pub doc_id: u64,
    pub zoom: f32,
    pub rotation: u8,
    pub has_margin_ext: bool,
    pub margin_gutter: f32,
    pub margin_card_w: f32,
}

impl TocoReaderApp {
    pub(super) fn show_canvas_margin_column(&mut self, ui: &mut Ui, mp: MarginColumnParams<'_>) {
        let MarginColumnParams {
            pal,
            visible_full_pages,
            doc_id,
            zoom,
            rotation,
            has_margin_ext,
            margin_gutter,
            margin_card_w,
        } = mp;

        // Right-Margin Extended Callout Column (part of extended page layout — scales with zoom,
        // non-crossing monotonic stepped leader lines, local cluster reordering, and in-place inline editor!)
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let auto_save = self.settings.auto_save_annotations;

        let mut margin_click_expand: Option<(u64, usize, [f32; 2], bool)> = None;
        let mut margin_rclick: Option<(Pos2, usize, [f32; 2], u64)> = None;
        let mut margin_close_expanded = false;
        let mut margin_delete_id: Option<u64> = None;
        let mut margin_set_color: Option<(u64, AnnoColor)> = None;
        let mut margin_update_comment: Option<(u64, String)> = None;
        let mut margin_toggle_tag: Option<(u64, String)> = None;
        let mut margin_add_tag: Option<(u64, String)> = None;
        let mut margin_toggle_cb: Option<(u64, usize)> = None;
        let mut margin_paste_img_for: Option<u64> = None;
        let mut margin_remove_img: Option<(u64, String)> = None;
        let mut margin_open_lightbox: Option<String> = None;
        let mut margin_clear_focus = false;
        let mut next_hovered_margin: Option<u64> = None;
        let active_pdf_path = self.tabs[self.active_tab]
            .meta
            .as_ref()
            .and_then(|m| m.path.clone());

        if has_margin_ext {
            let active_sel_id = self.tabs[self.active_tab].selected_anno_id;
            let expanded_id = self.tabs[self.active_tab].expanded_margin_anno_id;
            let creating_id = self.tabs[self.active_tab].creating_comment_id;
            let focus_cid = self.tabs[self.active_tab].focus_comment_id;
            let note_style = self.settings.margin_note_style;
            let insets = sticky_note_insets(note_style, zoom);

            // Comfortable clamped scaling with PDF page zoom so margin notes remain readable when zoomed out
            // and never overpower the page when zoomed in closely.
            let view_font_sz = (11.0 * zoom).clamp(9.5, 15.0);
            let view_font = FontId::proportional(view_font_sz);
            let line_height = view_font_sz * 1.38;
            let tag_font_sz = (9.5 * zoom).clamp(8.5, 13.0);
            let tag_font = FontId::proportional(tag_font_sz);
            let card_gap = 7.5 * zoom;
            let badge_dx = 4.8 * zoom;
            let badge_dy = -1.0 * zoom;
            let badge_edge_dx = 3.6 * zoom;
            let tag_pad_x = 7.0 * zoom;
            let tag_pad_y = 4.0 * zoom;
            let tag_gap_x = 4.0 * zoom;
            let top_margin_pad = 5.0 * zoom;
            let edit_font = view_font.clone();

            for &(page_idx, vis_pr, full_pr, page_has_ext, ext_bg) in visible_full_pages {
                if !page_has_ext {
                    continue;
                }

                // Adapt sticky-note surface & ink to the actual extended PDF paper luminance
                // (dark mode uses refined Black Cardstock Journal tones, never harsh negative film!)
                let ext_luma = ext_bg.r() as u32 * 299
                    + ext_bg.g() as u32 * 587
                    + ext_bg.b() as u32 * 114;
                let ext_is_dark = ext_luma < 128_000;

                let card_left = vis_pr.right() + margin_gutter;

                // Collect annotations on this page that live in the right margin
                struct MarginItem {
                    id: u64,
                    dot_sp: Pos2,
                    anchor_n: [f32; 2],
                    color: AnnoColor,
                    text: String,
                    tags: Vec<String>,
                    images: Vec<String>,
                    is_note: bool,
                    is_expanded: bool,
                }
                let mut items: Vec<MarginItem> = Vec::new();
                for anno in &self.tabs[self.active_tab].annotations.items {
                    if anno.page != page_idx || creating_id == Some(anno.id) {
                        continue;
                    }
                    match &anno.kind {
                        AnnotationKind::FreeText { .. }
                        | AnnotationKind::Signature { .. } => continue,
                        AnnotationKind::Note { pos, content } => {
                            if content.trim().is_empty()
                                && anno.tags.is_empty()
                                && anno.images.is_empty()
                            {
                                continue;
                            }
                            let sp = norm_to_screen(*pos, full_pr, rotation);
                            items.push(MarginItem {
                                id: anno.id,
                                dot_sp: sp,
                                anchor_n: *pos,
                                color: anno.color,
                                text: content.clone(),
                                tags: anno.tags.clone(),
                                images: anno.images.clone(),
                                is_note: true,
                                is_expanded: false,
                            });
                        }
                        _ => {
                            let is_exp = expanded_id == Some(anno.id);
                            if !is_exp && !anno.has_margin_content() {
                                continue;
                            }
                            let anchor_n = anno
                                .comment_badge_norm()
                                .unwrap_or_else(|| anno.anchor_norm());
                            let sp = norm_to_screen(anchor_n, full_pr, rotation);
                            items.push(MarginItem {
                                id: anno.id,
                                dot_sp: Pos2::new(sp.x + badge_dx, sp.y + badge_dy),
                                anchor_n,
                                color: anno.color,
                                text: anno.comment.clone(),
                                tags: anno.tags.clone(),
                                images: anno.images.clone(),
                                is_note: false,
                                is_expanded: is_exp,
                            });
                        }
                    }
                }
                if items.is_empty() {
                    continue;
                }

                // Strictly sort by anchor Y so gutter segments NEVER cross!
                items.sort_by(|a, b| {
                    a.dot_sp
                        .y
                        .partial_cmp(&b.dot_sp.y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| {
                            b.dot_sp
                                .x
                                .partial_cmp(&a.dot_sp.x)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .then_with(|| a.id.cmp(&b.id))
                });

                // Pre-measure every card height + ideal top for bidirectional local cluster relaxation
                let mut md_layouts: Vec<Option<StickyMarkdownLayout>> =
                    Vec::with_capacity(items.len());
                let mut heights: Vec<f32> = Vec::with_capacity(items.len());
                let mut ideal_tops: Vec<f32> = Vec::with_capacity(items.len());
                let mut connect_offsets: Vec<f32> = Vec::with_capacity(items.len());
                let img_thumb_h = 46.0 * zoom;

                for item in &items {
                    let np = sticky_note_palette(item.color, ext_is_dark);
                    if item.is_expanded {
                        let cached_h: f32 = ui
                            .ctx()
                            .data(|d| {
                                d.get_temp(Id::new(("margin_exp_h", doc_id, item.id)))
                            })
                            .unwrap_or(116.0 * zoom);
                        md_layouts.push(None);
                        heights.push(cached_h);
                        let c_off = (insets.top + 8.0 * zoom).min(cached_h * 0.5);
                        connect_offsets.push(c_off);
                        ideal_tops.push((item.dot_sp.y - c_off).max(vis_pr.top() + top_margin_pad));
                    } else {
                        let trimmed = item.text.trim();
                        let text_max_w = (margin_card_w - insets.left - insets.right).max(4.0);
                        let md = if !trimmed.is_empty() {
                            Some(layout_sticky_markdown(
                                ui.painter(),
                                trimmed,
                                text_max_w,
                                5,
                                view_font_sz,
                                line_height,
                                np,
                                zoom,
                            ))
                        } else {
                            None
                        };
                        let text_h = md.as_ref().map_or(0.0, |m| m.total_height);
                        let imgs_h = if item.images.is_empty() {
                            0.0
                        } else {
                            img_thumb_h + if md.is_some() { 5.0 * zoom } else { 0.0 }
                        };
                        let tag_pill_h = tag_font_sz + tag_pad_y;
                        let tags_h = if item.tags.is_empty() {
                            0.0
                        } else {
                            tag_pill_h + 2.0 * zoom
                        };
                        let inner_gap = if (md.is_some() || !item.images.is_empty())
                            && !item.tags.is_empty()
                        {
                            4.0 * zoom
                        } else {
                            0.0
                        };
                        let h = (insets.top + insets.bottom + text_h + imgs_h + inner_gap + tags_h)
                            .max(insets.top + insets.bottom + line_height);
                        let c_off = (insets.top + line_height * 0.5).min(h * 0.5);
                        md_layouts.push(md);
                        heights.push(h);
                        connect_offsets.push(c_off);
                        ideal_tops.push((item.dot_sp.y - c_off).max(vis_pr.top() + top_margin_pad));
                    }
                }

                let card_tops = relax_callout_positions(
                    &ideal_tops,
                    &heights,
                    vis_pr.top() + top_margin_pad,
                    card_gap,
                );

                // Shared vertical gutter rail scaled 1:1 with page zoom -> mathematically zero crossings!
                let rail_x = vis_pr.right() + 5.0 * zoom;
                let stub_x = (card_left - 5.0 * zoom).max(rail_x);

                // Compute per-item rail Y scaled with zoom so same-line annotations separate cleanly
                let min_rail_sep = 2.5 * zoom;
                let mut rail_ys: Vec<f32> = items.iter().map(|it| it.dot_sp.y).collect();
                for i in 1..rail_ys.len() {
                    if rail_ys[i] - rail_ys[i - 1] < min_rail_sep {
                        rail_ys[i] = rail_ys[i - 1] + min_rail_sep;
                    }
                }

                for (idx, item) in items.into_iter().enumerate() {
                    let card_top = card_tops[idx];
                    let card_h = heights[idx];
                    let c_off = connect_offsets[idx];
                    let connect_y = card_top + c_off;
                    let ry = rail_ys[idx];
                    let draw_w = margin_card_w;
                    let card_rect = Rect::from_min_size(
                        Pos2::new(card_left, card_top),
                        Vec2::new(draw_w, card_h),
                    );
                    let is_active =
                        active_sel_id == Some(item.id) || item.is_expanded;

                    let np = sticky_note_palette(item.color, ext_is_dark);

                    if item.is_expanded {
                        // Non-crossing thin stepped leader line (scaled 1:1 with zoom)
                        let p = ui.painter();
                        let inner_stroke = Stroke::new(
                            (0.8 * zoom).max(0.5),
                            with_alpha_factor(np.accent_ink, 0.54),
                        );
                        let outer_stroke = Stroke::new(
                            (1.0 * zoom).max(0.5),
                            with_alpha_factor(np.accent_ink, 0.88),
                        );
                        if item.dot_sp.x + badge_edge_dx < rail_x {
                            p.line_segment(
                                [
                                    Pos2::new(item.dot_sp.x + badge_edge_dx, item.dot_sp.y),
                                    Pos2::new(rail_x, ry),
                                ],
                                inner_stroke,
                            );
                        }
                        p.line(
                            vec![
                                Pos2::new(rail_x, ry),
                                Pos2::new(stub_x, connect_y),
                                Pos2::new(card_left, connect_y),
                            ],
                            outer_stroke,
                        );

                        // Panel 2: In-place Expanded Sticky-Note Editor strictly matching page zoom & note style!
                        // Register background click-absorber BEFORE child widgets so child TextEdit/buttons keep focus.
                        let catch_resp = ui.interact(
                            card_rect,
                            Id::new(("margin_exp_catch", doc_id, item.id)),
                            Sense::click(),
                        );
                        if catch_resp.hovered() {
                            next_hovered_margin = Some(item.id);
                        }
                        // Paint tactile sticky-note paper backdrop + pattern + holes/fold/embellishment
                        paint_sticky_note_backdrop(
                            ui.painter(),
                            card_rect,
                            item.id,
                            item.color,
                            note_style,
                            zoom,
                            ext_bg,
                            ext_is_dark,
                            1.0,
                            true,
                            true,
                            line_height,
                        );

                        let pad_l = insets.left.round().clamp(4.0, 48.0) as i8;
                        let pad_r = insets.right.round().clamp(4.0, 48.0) as i8;
                        let pad_t = insets.top.round().clamp(4.0, 32.0) as i8;
                        let pad_b = insets.bottom.round().clamp(4.0, 32.0) as i8;
                        let tag_query = self.tabs[self.active_tab].tag_input_buf.clone();
                        let tag_sugg = self.collect_tag_suggestions(&item.tags, &tag_query);
                        let exp_rect = Rect::from_min_size(
                            Pos2::new(card_left, card_top),
                            Vec2::new(draw_w, (260.0 * zoom).max(96.0)),
                        );
                        let exp_out = ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(exp_rect)
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                let frame_resp = Frame::NONE
                                    .inner_margin(Margin {
                                        left: pad_l,
                                        right: pad_r,
                                        top: pad_t,
                                        bottom: pad_b,
                                    })
                                    .show(ui, |ui| {
                                        let iw = (draw_w - pad_l as f32 - pad_r as f32).max(24.0);
                                        ui.set_width(iw);
                                        ui.spacing_mut().item_spacing.y = (5.0 * zoom).max(2.0);

                                        // Compact zoom-scaled header: 5 color dots + Trash + Close
                                        let hdr_btn = (17.0 * zoom).max(10.0);
                                        let hdr_ico = (10.0 * zoom).max(6.0);
                                        let swatch_cell = (14.5 * zoom).max(8.0);
                                        let swatch_r = (3.8 * zoom).max(2.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = (2.5 * zoom).max(1.0);
                                            for c in AnnoColor::ALL {
                                                let (r, resp) = ui.allocate_exact_size(
                                                    Vec2::splat(swatch_cell),
                                                    Sense::click(),
                                                );
                                                if c == item.color {
                                                    ui.painter().circle_stroke(
                                                        r.center(),
                                                        swatch_r + (1.8 * zoom).max(1.0),
                                                        Stroke::new((1.1 * zoom).max(0.6), c.note_ink_accent(ext_is_dark)),
                                                    );
                                                }
                                                ui.painter().circle_filled(
                                                    r.center(),
                                                    swatch_r,
                                                    c.swatch(),
                                                );
                                                if resp
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .on_hover_text(c.name_for(lang))
                                                    .clicked()
                                                {
                                                    margin_set_color = Some((item.id, c));
                                                }
                                            }
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if icon_button_sized(
                                                        ui,
                                                        pal,
                                                        Icon::Close,
                                                        Vec2::splat(hdr_btn),
                                                        hdr_ico,
                                                        false,
                                                        true,
                                                        t.close,
                                                    )
                                                    .clicked()
                                                    {
                                                        margin_close_expanded = true;
                                                    }
                                                    if icon_button_sized(
                                                        ui,
                                                        pal,
                                                        Icon::Trash,
                                                        Vec2::splat(hdr_btn),
                                                        hdr_ico,
                                                        false,
                                                        true,
                                                        t.delete_annotation,
                                                    )
                                                    .clicked()
                                                    {
                                                        margin_delete_id = Some(item.id);
                                                    }
                                                    let paste_tip = if is_en {
                                                        "Paste clipboard image (Ctrl+V)"
                                                    } else {
                                                        "粘贴剪贴板图片 (Ctrl+V)"
                                                    };
                                                    if icon_button_sized(
                                                        ui,
                                                        pal,
                                                        Icon::PasteImage,
                                                        Vec2::splat(hdr_btn),
                                                        hdr_ico,
                                                        false,
                                                        true,
                                                        paste_tip,
                                                    )
                                                    .clicked()
                                                    {
                                                        margin_paste_img_for = Some(item.id);
                                                    }
                                                },
                                            );
                                        });

                                        // Height-capped scrollable multiline editor (auto-saves every keystroke,
                                        // supports **bold**, *italic*, - [ ] todo, and Ctrl+V image paste!)
                                        let max_editor_h = (92.0 * zoom).max(24.0);
                                        let mut buf = item.text.clone();
                                        let edit_resp = ScrollArea::vertical()
                                            .id_salt(("margin_edit_scroll", item.id))
                                            .max_height(max_editor_h)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.add(
                                                    TextEdit::multiline(&mut buf)
                                                        .id_salt(("margin_edit_cmt", item.id))
                                                        .desired_rows(2)
                                                        .desired_width(iw)
                                                        .text_color(np.ink_primary)
                                                        .font(edit_font.clone())
                                                        .frame(Frame::NONE)
                                                        .hint_text(t.comment_hint),
                                                )
                                            })
                                            .inner;
                                        if focus_cid == Some(item.id) {
                                            edit_resp.request_focus();
                                            margin_clear_focus = true;
                                        }
                                        if edit_resp.has_focus()
                                            && ui.input(|i| {
                                                (i.modifiers.ctrl || i.modifiers.command)
                                                    && i.key_pressed(Key::V)
                                            })
                                            && !edit_resp.changed()
                                        {
                                            margin_paste_img_for = Some(item.id);
                                        }
                                        if edit_resp.changed() {
                                            margin_update_comment = Some((item.id, buf));
                                        }

                                        // Attached pasted images strip (Polaroid-style minimal border, click to enlarge, × to remove)
                                        if !item.images.is_empty() {
                                            let th = (44.0 * zoom).max(24.0);
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing =
                                                    Vec2::splat((4.0 * zoom).max(2.0));
                                                for img_name in &item.images {
                                                    if let Some((tex, [tw_px, th_px])) = self
                                                        .ensure_note_image_texture(
                                                            ui.ctx(),
                                                            active_pdf_path.as_deref(),
                                                            img_name,
                                                        )
                                                    {
                                                        let aspect = (tw_px.max(1) as f32
                                                            / th_px.max(1) as f32)
                                                            .clamp(0.5, 2.4);
                                                        let disp_w = (th * aspect).min(iw);
                                                        let (ir, iresp) = ui.allocate_exact_size(
                                                            Vec2::new(disp_w, th),
                                                            Sense::click(),
                                                        );
                                                        let frame_bg = if ext_is_dark {
                                                            Color32::from_gray(52)
                                                        } else {
                                                            Color32::WHITE
                                                        };
                                                        ui.painter().rect_filled(
                                                            ir,
                                                            CornerRadius::ZERO,
                                                            frame_bg,
                                                        );
                                                        ui.painter().image(
                                                            tex.id(),
                                                            ir.shrink((1.5 * zoom).max(1.0)),
                                                            Rect::from_min_max(
                                                                Pos2::ZERO,
                                                                Pos2::new(1.0, 1.0),
                                                            ),
                                                            Color32::WHITE,
                                                        );
                                                        let del_sz = (13.0 * zoom).max(9.0);
                                                        let del_r = Rect::from_min_size(
                                                            Pos2::new(ir.right() - del_sz, ir.top()),
                                                            Vec2::splat(del_sz),
                                                        );
                                                        let del_resp = ui
                                                            .interact(
                                                                del_r,
                                                                Id::new((
                                                                    "del_note_img",
                                                                    item.id,
                                                                    img_name,
                                                                )),
                                                                Sense::click(),
                                                            )
                                                            .on_hover_cursor(
                                                                CursorIcon::PointingHand,
                                                            );
                                                        if iresp.hovered() || del_resp.hovered() {
                                                            ui.painter().rect_filled(
                                                                del_r,
                                                                CornerRadius::ZERO,
                                                                Color32::from_black_alpha(150),
                                                            );
                                                            paint_icon(
                                                                ui.painter(),
                                                                Rect::from_center_size(
                                                                    del_r.center(),
                                                                    Vec2::splat((9.0 * zoom).clamp(7.0, 12.0)),
                                                                ),
                                                                Icon::Close,
                                                                Color32::WHITE,
                                                            );
                                                        }
                                                        if del_resp.clicked() {
                                                            margin_remove_img = Some((
                                                                item.id,
                                                                img_name.clone(),
                                                            ));
                                                        } else if iresp
                                                            .on_hover_cursor(
                                                                CursorIcon::PointingHand,
                                                            )
                                                            .clicked()
                                                        {
                                                            margin_open_lightbox =
                                                                Some(img_name.clone());
                                                        }
                                                    }
                                                }
                                            });
                                        }

                                        // Subtle tinted divider
                                        {
                                            let (dr, _) = ui.allocate_exact_size(
                                                Vec2::new(iw, 1.0),
                                                Sense::hover(),
                                            );
                                            let y = dr.center().y.round() + 0.5;
                                            ui.painter().line_segment(
                                                [Pos2::new(dr.left(), y), Pos2::new(dr.right(), y)],
                                                Stroke::new(
                                                    0.75,
                                                    with_alpha_factor(np.accent_ink, 0.24),
                                                ),
                                            );
                                        }

                                        // Attached user tags (square sticky-note chips, click to remove)
                                        if !item.tags.is_empty() {
                                            let chip_h = (tag_font_sz + tag_pad_y).max(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing =
                                                    Vec2::splat((3.0 * zoom).max(1.5));
                                                for tg in &item.tags {
                                                    let lbl = format!("#{tg}");
                                                    let tw = ui
                                                        .painter()
                                                        .layout_no_wrap(
                                                            lbl.clone(),
                                                            tag_font.clone(),
                                                            np.ink_secondary,
                                                        )
                                                        .size()
                                                        .x;
                                                    let (r, tr) = ui.allocate_exact_size(
                                                        Vec2::new(tw + 14.0 * zoom, chip_h),
                                                        Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        r,
                                                        CornerRadius::ZERO,
                                                        if tr.hovered() {
                                                            with_alpha_factor(np.accent_ink, 0.16)
                                                        } else {
                                                            np.tag_bg
                                                        },
                                                    );
                                                    ui.painter().text(
                                                        Pos2::new(r.left() + 4.0 * zoom, r.center().y),
                                                        Align2::LEFT_CENTER,
                                                        lbl,
                                                        tag_font.clone(),
                                                        np.ink_primary,
                                                    );
                                                    paint_icon(
                                                        ui.painter(),
                                                        Rect::from_center_size(
                                                            Pos2::new(r.right() - 7.0 * zoom, r.center().y),
                                                            Vec2::splat((8.5 * zoom).clamp(6.5, 11.0)),
                                                        ),
                                                        Icon::Close,
                                                        np.ink_secondary,
                                                    );
                                                    if tr
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .clicked()
                                                    {
                                                        margin_toggle_tag =
                                                            Some((item.id, tg.clone()));
                                                    }
                                                }
                                            });
                                        }

                                        // Zoom-scaled square inline tag input with live autocomplete
                                        let tag_inp_h = (20.0 * zoom).max(12.0);
                                        let (tr_box, _) = ui.allocate_exact_size(
                                            Vec2::new(iw, tag_inp_h),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            tr_box,
                                            CornerRadius::ZERO,
                                            np.tag_bg,
                                        );
                                        let tag_inner = tr_box.shrink2(Vec2::new((4.0 * zoom).max(2.0), 1.0));
                                        let tag_edit = ui
                                            .scope_builder(
                                                egui::UiBuilder::new()
                                                    .max_rect(tag_inner)
                                                    .layout(Layout::left_to_right(Align::Center)),
                                                |ui| {
                                                    ui.add_sized(
                                                        tag_inner.size(),
                                                        TextEdit::singleline(
                                                            &mut self.tabs[self.active_tab].tag_input_buf,
                                                        )
                                                        .id(Id::new(("margin_tag_inp", item.id)))
                                                        .frame(Frame::NONE)
                                                        .margin(Margin::ZERO)
                                                        .vertical_align(Align::Center)
                                                        .text_color(np.ink_primary)
                                                        .font(tag_font.clone())
                                                        .hint_text(t.add_tag_hint),
                                                    )
                                                },
                                            )
                                            .inner;
                                        let typed_clean = self.tabs[self.active_tab]
                                            .tag_input_buf
                                            .trim()
                                            .trim_start_matches('#')
                                            .to_owned();
                                        let exact_in_cur = !typed_clean.is_empty()
                                            && item
                                                .tags
                                                .iter()
                                                .any(|c| c.eq_ignore_ascii_case(&typed_clean));
                                        let exact_in_sugg = !typed_clean.is_empty()
                                            && tag_sugg
                                                .iter()
                                                .any(|s| s.eq_ignore_ascii_case(&typed_clean));

                                        if (tag_edit.has_focus() || tag_edit.lost_focus())
                                            && ui.input(|i| i.key_pressed(Key::Enter))
                                            && !typed_clean.is_empty()
                                        {
                                            let pick = if !exact_in_sugg
                                                && let Some(top) = tag_sugg.first()
                                                && top
                                                    .to_lowercase()
                                                    .starts_with(&typed_clean.to_lowercase())
                                            {
                                                top.clone()
                                            } else {
                                                typed_clean.clone()
                                            };
                                            margin_add_tag = Some((item.id, pick));
                                            tag_edit.request_focus();
                                        }

                                        let show_sugg = (tag_edit.has_focus()
                                            || !typed_clean.is_empty())
                                            && (!tag_sugg.is_empty()
                                                || (!typed_clean.is_empty() && !exact_in_cur));
                                        if show_sugg {
                                            let row_h = (19.0 * zoom).max(12.0);
                                            Frame::NONE
                                                .fill(np.tag_bg)
                                                .corner_radius(CornerRadius::ZERO)
                                                .stroke(Stroke::new(
                                                    0.8,
                                                    with_alpha_factor(np.accent_ink, 0.28),
                                                ))
                                                .inner_margin(Margin::same(3))
                                                .show(ui, |ui| {
                                                    ui.set_width((iw - 6.0).max(20.0));
                                                    ui.spacing_mut().item_spacing.y = 1.5;
                                                    for (si, cand) in tag_sugg.iter().enumerate() {
                                                        let rw = ui.available_width();
                                                        let (sr, sresp) = ui.allocate_exact_size(
                                                            Vec2::new(rw, row_h),
                                                            Sense::click(),
                                                        );
                                                        if sresp.hovered()
                                                            || (si == 0 && !typed_clean.is_empty())
                                                        {
                                                            ui.painter().rect_filled(
                                                                sr,
                                                                CornerRadius::ZERO,
                                                                with_alpha_factor(
                                                                    np.accent_ink,
                                                                    if sresp.hovered() { 0.20 } else { 0.10 },
                                                                ),
                                                            );
                                                        }
                                                        ui.painter().text(
                                                            Pos2::new(sr.left() + 5.0 * zoom, sr.center().y),
                                                            Align2::LEFT_CENTER,
                                                            format!("#{cand}"),
                                                            tag_font.clone(),
                                                            np.ink_primary,
                                                        );
                                                        if sresp
                                                            .on_hover_cursor(CursorIcon::PointingHand)
                                                            .clicked()
                                                        {
                                                            margin_add_tag =
                                                                Some((item.id, cand.clone()));
                                                        }
                                                    }
                                                    if !typed_clean.is_empty()
                                                        && !exact_in_cur
                                                        && !exact_in_sugg
                                                    {
                                                        let rw = ui.available_width();
                                                        let (cr, cresp) = ui.allocate_exact_size(
                                                            Vec2::new(rw, row_h),
                                                            Sense::click(),
                                                        );
                                                        if cresp.hovered() {
                                                            ui.painter().rect_filled(
                                                                cr,
                                                                CornerRadius::ZERO,
                                                                with_alpha_factor(np.accent_ink, 0.14),
                                                            );
                                                        }
                                                        let lbl = if is_en {
                                                            format!("Create #{typed_clean}")
                                                        } else {
                                                            format!("新建标签 #{typed_clean}")
                                                        };
                                                        paint_icon(
                                                            ui.painter(),
                                                            Rect::from_center_size(
                                                                cr.left_center() + Vec2::new(10.0 * zoom, 0.0),
                                                                Vec2::splat(14.0 * zoom),
                                                            ),
                                                            Icon::NewTag,
                                                            np.accent_ink,
                                                        );
                                                        ui.painter().text(
                                                            Pos2::new(cr.left() + 21.0 * zoom, cr.center().y),
                                                            Align2::LEFT_CENTER,
                                                            lbl,
                                                            tag_font.clone(),
                                                            np.accent_ink,
                                                        );
                                                        if cresp
                                                            .on_hover_cursor(CursorIcon::PointingHand)
                                                            .clicked()
                                                        {
                                                            margin_add_tag =
                                                                Some((item.id, typed_clean.clone()));
                                                        }
                                                    }
                                                });
                                        }
                                    })
                                    .response
                                    .rect;
                                frame_resp.height()
                            },
                        );
                        let actual_h = exp_out.inner;
                        let final_exp_rect = Rect::from_min_size(
                            Pos2::new(card_left, card_top),
                            Vec2::new(draw_w, actual_h),
                        );
                        paint_sticky_note_foreground(
                            ui.painter(),
                            final_exp_rect,
                            item.color,
                            note_style,
                            zoom,
                            ext_is_dark,
                        );
                        if (actual_h - card_h).abs() > 1.0 {
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    Id::new(("margin_exp_h", doc_id, item.id)),
                                    actual_h,
                                );
                            });
                            ui.ctx().request_repaint();
                        }
                    } else {
                        // Compact Tactile Sticky-Note Card (pure 1:1 zoom, zero UI border, zero inner dot!)
                        let cresp = ui
                            .interact(
                                card_rect,
                                Id::new(("margin_callout", doc_id, item.id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if cresp.hovered() {
                            next_hovered_margin = Some(item.id);
                        }
                        let hov = ui.ctx().animate_bool_with_time(
                            Id::new(("margin_callout_hov", doc_id, item.id)),
                            cresp.hovered() || is_active,
                            0.10,
                        );

                        let p = ui.painter();
                        // Non-crossing two-tier thin leader line (scaled 1:1 with page zoom)
                        let inner_stroke = Stroke::new(
                            ((0.72 + 0.18 * hov) * zoom).max(0.5),
                            with_alpha_factor(np.accent_ink, 0.22 + 0.50 * hov),
                        );
                        let outer_stroke = Stroke::new(
                            ((0.82 + 0.24 * hov) * zoom).max(0.5),
                            with_alpha_factor(np.accent_ink, 0.38 + 0.48 * hov),
                        );
                        if item.dot_sp.x + badge_edge_dx < rail_x {
                            p.line_segment(
                                [
                                    Pos2::new(item.dot_sp.x + badge_edge_dx, item.dot_sp.y),
                                    Pos2::new(rail_x, ry),
                                ],
                                inner_stroke,
                            );
                        }
                        p.line(
                            vec![
                                Pos2::new(rail_x, ry),
                                Pos2::new(stub_x, connect_y),
                                Pos2::new(card_left, connect_y),
                            ],
                            outer_stroke,
                        );

                        // Sticky-note backdrop: paper shape, pattern, binder holes / fold / embellishment
                        paint_sticky_note_backdrop(
                            p,
                            card_rect,
                            item.id,
                            item.color,
                            note_style,
                            zoom,
                            ext_bg,
                            ext_is_dark,
                            hov,
                            is_active,
                            false,
                            line_height,
                        );

                        // Note text (with lightweight Markdown & clickable checkboxes) + pasted image thumbs
                        let text_x = card_rect.left() + insets.left;
                        let mut cur_y = card_rect.top() + insets.top;
                        let mut consumed_click = false;
                        if let Some(md) = md_layouts[idx].take() {
                            let cb_sz = (9.5 * zoom).clamp(5.0, 18.0);
                            for line in md.lines {
                                let lh = line.galley.size().y.max(line_height);
                                if let Some((orig_line_idx, checked)) = line.checkbox {
                                    let cb_rect = Rect::from_center_size(
                                        Pos2::new(
                                            text_x + cb_sz * 0.55,
                                            cur_y + line_height * 0.48,
                                        ),
                                        Vec2::splat(cb_sz),
                                    );
                                    let cb_resp = ui
                                        .interact(
                                            cb_rect.expand(2.5 * zoom),
                                            Id::new((
                                                "margin_md_cb",
                                                doc_id,
                                                item.id,
                                                orig_line_idx,
                                            )),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    paint_sticky_checkbox(
                                        ui.painter(),
                                        cb_rect,
                                        checked,
                                        np,
                                        zoom,
                                    );
                                    if cb_resp.clicked() {
                                        margin_toggle_cb =
                                            Some((item.id, orig_line_idx));
                                        consumed_click = true;
                                    }
                                }
                                ui.painter().galley(
                                    Pos2::new(text_x + line.x_offset, cur_y),
                                    line.galley,
                                    np.ink_primary,
                                );
                                cur_y += lh;
                            }
                            cur_y += 4.0 * zoom;
                        }
                        if !item.images.is_empty() {
                            let avail_w =
                                (card_rect.right() - insets.right - text_x).max(16.0);
                            let mut ix = text_x;
                            let frame_bg = if ext_is_dark {
                                Color32::from_gray(52)
                            } else {
                                Color32::WHITE
                            };
                            for img_name in item.images.iter().take(2) {
                                if let Some((tex, [tw_px, th_px])) = self
                                    .ensure_note_image_texture(
                                        ui.ctx(),
                                        active_pdf_path.as_deref(),
                                        img_name,
                                    )
                                {
                                    let aspect = (tw_px.max(1) as f32
                                        / th_px.max(1) as f32)
                                        .clamp(0.55, 2.3);
                                    let dw = (img_thumb_h * aspect)
                                        .min(avail_w - (ix - text_x));
                                    if dw < 12.0 * zoom {
                                        break;
                                    }
                                    let ir = Rect::from_min_size(
                                        Pos2::new(ix, cur_y),
                                        Vec2::new(dw, img_thumb_h),
                                    );
                                    let iresp = ui
                                        .interact(
                                            ir,
                                            Id::new((
                                                "margin_img_thumb",
                                                doc_id,
                                                item.id,
                                                img_name,
                                            )),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        ir,
                                        CornerRadius::ZERO,
                                        frame_bg,
                                    );
                                    ui.painter().image(
                                        tex.id(),
                                        ir.shrink((1.5 * zoom).max(1.0)),
                                        Rect::from_min_max(
                                            Pos2::ZERO,
                                            Pos2::new(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                    if iresp.clicked() {
                                        margin_open_lightbox =
                                            Some(img_name.clone());
                                        consumed_click = true;
                                    }
                                    ix += dw + 4.0 * zoom;
                                }
                            }
                            cur_y += img_thumb_h + 4.0 * zoom;
                        }
                        if !item.tags.is_empty() {
                            let p = ui.painter();
                            let mut tx = text_x;
                            let pill_h = tag_font_sz + tag_pad_y;
                            for tg in item.tags.iter().take(3) {
                                let lbl = format!("#{tg}");
                                let tw = p
                                    .layout_no_wrap(
                                        lbl.clone(),
                                        tag_font.clone(),
                                        np.ink_secondary,
                                    )
                                    .size()
                                    .x;
                                let bw = tw + tag_pad_x;
                                if tx + bw > card_rect.right() - insets.right * 0.5 {
                                    break;
                                }
                                let tr = Rect::from_min_size(
                                    Pos2::new(tx, cur_y),
                                    Vec2::new(bw, pill_h),
                                );
                                p.rect_filled(tr, CornerRadius::ZERO, np.tag_bg);
                                p.text(
                                    tr.center(),
                                    Align2::CENTER_CENTER,
                                    lbl,
                                    tag_font.clone(),
                                    np.ink_secondary,
                                );
                                tx += bw + tag_gap_x;
                            }
                        }

                        // Physical foreground fastener (tape / staple / side paperclip / pushpin)
                        paint_sticky_note_foreground(
                            ui.painter(),
                            card_rect,
                            item.color,
                            note_style,
                            zoom,
                            ext_is_dark,
                        );

                        if cresp.secondary_clicked()
                            && let Some(pos) = cresp.interact_pointer_pos()
                        {
                            margin_rclick = Some((pos, page_idx, item.anchor_n, item.id));
                        } else if !consumed_click && cresp.clicked() {
                            margin_click_expand =
                                Some((item.id, page_idx, item.anchor_n, item.is_note));
                        }
                    }
                }
            }
        }

        // Sync bidirectional hover state (triggers repaint if anchor highlight changed)
        if self.tabs[self.active_tab].hovered_margin_anno_id != next_hovered_margin {
            self.tabs[self.active_tab].hovered_margin_anno_id = next_hovered_margin;
            ui.ctx().request_repaint();
        }

        // Apply margin inline editor mutations cleanly after iteration
        if margin_clear_focus {
            self.tabs[self.active_tab].focus_comment_id = None;
        }
        if let Some((aid, c)) = margin_set_color {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.set_color(aid, c);
            tab.auto_save(auto_save);
        }
        if let Some((aid, txt)) = margin_update_comment {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.update_comment(aid, txt);
            tab.auto_save(auto_save);
        }
        if let Some((aid, tg)) = margin_toggle_tag {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.toggle_tag(aid, &tg);
            tab.auto_save(auto_save);
        }
        if let Some((aid, tg)) = margin_add_tag {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.add_tag(aid, &tg);
            tab.tag_input_buf.clear();
            tab.auto_save(auto_save);
        }
        if let Some((aid, line_idx)) = margin_toggle_cb {
            let tab = &mut self.tabs[self.active_tab];
            if tab.annotations.toggle_checkbox(aid, line_idx) {
                tab.auto_save(auto_save);
            }
        }
        if let Some(aid) = margin_paste_img_for {
            if let Some((w, h, rgba)) = read_clipboard_image_rgba() {
                match save_note_image_asset(active_pdf_path.as_deref(), w, h, &rgba) {
                    Ok(filename) => {
                        let tab = &mut self.tabs[self.active_tab];
                        tab.annotations.add_image(aid, filename);
                        tab.auto_save(auto_save);
                        let msg = if is_en {
                            format!("Image attached ({w}×{h})")
                        } else {
                            format!("已贴入便签图片 ({w}×{h})")
                        };
                        self.show_toast(ui.ctx(), msg);
                    }
                    Err(e) => self.show_toast(ui.ctx(), e),
                }
            } else {
                let msg = if is_en {
                    "No image found in clipboard"
                } else {
                    "剪贴板中暂无图片（可先 Ctrl+Shift+S 截图）"
                };
                self.show_toast(ui.ctx(), msg);
            }
        }
        if let Some((aid, img_name)) = margin_remove_img {
            let tab = &mut self.tabs[self.active_tab];
            if tab.annotations.remove_image(aid, &img_name) {
                tab.auto_save(auto_save);
            }
        }
        if let Some(img_name) = margin_open_lightbox {
            self.note_image_lightbox = Some(img_name);
        }
        if let Some(aid) = margin_delete_id {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(aid);
            tab.selected_anno_id = None;
            tab.expanded_margin_anno_id = None;
            tab.creating_comment_id = None;
            tab.tag_input_buf.clear();
            tab.auto_save(auto_save);
        } else if margin_close_expanded {
            let tab = &mut self.tabs[self.active_tab];
            tab.expanded_margin_anno_id = None;
            tab.tag_input_buf.clear();
        } else if let Some((pos, pg, anchor_n, aid)) = margin_rclick {
            self.context_menu = Some(ContextMenuKind::Page {
                screen_pos: pos,
                page: pg,
                norm_pt: anchor_n,
                link: None,
                anno_id: Some(aid),
            });
            self.context_submenu = None;
        } else if let Some((aid, pg, anchor_n, is_note)) = margin_click_expand {
            self.context_menu = None;
            self.context_submenu = None;
            let tab = &mut self.tabs[self.active_tab];
            tab.selection = None;
            tab.creating_comment_id = None;
            if is_note {
                tab.open_note_id = Some(aid);
                tab.selected_anno_id = None;
                tab.expanded_margin_anno_id = None;
            } else {
                // Clicking the margin callout card expands THAT card in place for inline editing!
                tab.selected_anno_id = Some(aid);
                tab.selected_anno_click_norm = Some((pg, anchor_n));
                tab.expanded_margin_anno_id = Some(aid);
                tab.focus_comment_id = Some(aid);
                tab.tag_input_buf.clear();
                tab.open_note_id = None;
            }
        }
    }
}

/// Bidirectional local cluster relaxation (Pool Adjacent Violators isotonic regression):
/// - An isolated annotation stays dead-level with its anchor (`top == ideal_top`).
/// - Colliding annotations merge into a local contiguous cluster centered around the mean
///   ideal offset of their anchors, so leader lines stay short, symmetrical, strictly monotonic,
///   and mathematically guaranteed never to cross inside the margin gutter.
pub(super) fn relax_callout_positions(
    ideal_tops: &[f32],
    heights: &[f32],
    min_y: f32,
    gap: f32,
) -> Vec<f32> {
    let n = ideal_tops.len();
    if n == 0 {
        return Vec::new();
    }
    struct Cluster {
        start: usize,
        end: usize,
        top: f32,
        total_h: f32,
    }
    let optimal_top = |start: usize, end: usize| -> (f32, f32) {
        let mut offset = 0.0f32;
        let mut sum_target = 0.0f32;
        let count = (end - start + 1) as f32;
        for i in start..=end {
            sum_target += ideal_tops[i] - offset;
            offset += heights[i] + if i < end { gap } else { 0.0 };
        }
        ((sum_target / count).max(min_y), offset)
    };

    let mut stack: Vec<Cluster> = Vec::with_capacity(n);
    for i in 0..n {
        let (top, total_h) = optimal_top(i, i);
        stack.push(Cluster {
            start: i,
            end: i,
            top,
            total_h,
        });
        while stack.len() >= 2 {
            let len = stack.len();
            let prev_bottom = stack[len - 2].top + stack[len - 2].total_h + gap;
            if prev_bottom > stack[len - 1].top {
                let last = stack.pop().unwrap();
                let prev = stack.pop().unwrap();
                let (merged_top, merged_h) = optimal_top(prev.start, last.end);
                stack.push(Cluster {
                    start: prev.start,
                    end: last.end,
                    top: merged_top,
                    total_h: merged_h,
                });
            } else {
                break;
            }
        }
    }

    let mut tops = vec![0.0f32; n];
    for c in stack {
        let mut y = c.top;
        for i in c.start..=c.end {
            tops[i] = y.round();
            y += heights[i] + gap;
        }
    }
    tops
}
