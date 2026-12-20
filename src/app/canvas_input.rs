//! Per-page pointer, link, text selection, and annotation drag interaction.
use super::*;

impl TocoReaderApp {
    pub(super) fn handle_page_interaction(
        &mut self,
        ui: &mut Ui,
        page_idx: usize,
        page_rect: Rect,
        resp: &egui::Response,
        effective_pan: bool,
    ) {
        let rotation = self.tabs[self.active_tab].rotation_quarters;
        let auto_save = self.settings.auto_save_annotations;
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let hover_in_page = hover_pos.filter(|p| page_rect.contains(*p));

        // Accurate cursor feedback ONLY when this page widget is actually the top-most hovered layer!
        // Prevents I-beam cursor from leaking onto toolbars, floating bars, or popups.
        if resp.hovered()
            && let Some(hp) = hover_in_page
            && self.autoscroll_anchor.is_none()
            && !effective_pan
        {
            let norm_h = screen_to_norm(hp, page_rect, rotation);
            let tab = &self.tabs[self.active_tab];
            let hovered_link = tab
                .meta
                .as_ref()
                .and_then(|m| m.page_links.get(page_idx))
                .and_then(|links| links.iter().find(|l| l.rect.contains_expanded(norm_h, 0.002)))
                .cloned();
            let cursor = match self.tool {
                ToolMode::Select => {
                    let on_resize_handle = tab.selected_anno_id.is_some_and(|sid| {
                        tab.annotations
                            .items
                            .iter()
                            .find(|a| a.id == sid && a.page == page_idx)
                            .and_then(|a| a.resize_handle_norm())
                            .is_some_and(|hpt| {
                                let hsp = norm_to_screen(hpt, page_rect, rotation);
                                (hp - hsp).length() <= 11.0
                            })
                    });
                    let over_movable = tab
                        .annotations
                        .hit_test_top(page_idx, norm_h, 0.012)
                        .and_then(|aid| tab.annotations.items.iter().find(|a| a.id == aid))
                        .is_some_and(|a| a.is_movable());
                    if matches!(tab.active_drag, Some(ActiveDrag::ResizeAnnotation { .. }))
                        || on_resize_handle
                    {
                        CursorIcon::ResizeNwSe
                    } else if matches!(tab.active_drag, Some(ActiveDrag::MoveAnnotation { .. })) {
                        CursorIcon::Grabbing
                    } else if over_movable {
                        CursorIcon::Grab
                    } else if hovered_link.is_some()
                        || find_note_at(&tab.annotations, page_idx, norm_h).is_some()
                    {
                        CursorIcon::PointingHand
                    } else if tab
                        .page_texts
                        .get(&page_idx)
                        .is_some_and(|pt| pt.hit_test_glyph(norm_h).is_some())
                    {
                        CursorIcon::Text
                    } else {
                        CursorIcon::Default
                    }
                }
                ToolMode::Highlight
                | ToolMode::Underline
                | ToolMode::Strikeout
                | ToolMode::RectBox
                | ToolMode::Pen
                | ToolMode::Note
                | ToolMode::FreeText
                | ToolMode::Signature
                | ToolMode::Snapshot => CursorIcon::Crosshair,
                ToolMode::Eraser => CursorIcon::PointingHand,
            };
            ui.ctx().set_cursor_icon(cursor);

            // Interactive citation/figure mini-PDF viewer on hover (with smart column framing & hover-bridge)
            if self.tool == ToolMode::Select
                && let Some(link) = hovered_link
            {
                let link_sr = link.rect.to_screen_rect(page_rect, rotation);
                let mut showing_mini_preview = false;
                if let LinkTarget::Page {
                    page,
                    x_norm,
                    y_norm,
                } = &link.target
                {
                    let doc_id = self.tabs[self.active_tab].doc_id;
                    let target_y = y_norm.unwrap_or(0.0);
                    let now = ui.ctx().input(|i| i.time);
                    // Extract short citation label under the hovered link (e.g. "13", "[13]", "Fig. 2")
                    let hint_text: Option<String> = self.tabs[self.active_tab]
                        .page_texts
                        .get(&page_idx)
                        .and_then(|pt| {
                            let mut s = String::new();
                            for g in &pt.glyphs {
                                let cx = (g.rect.x0 + g.rect.x1) * 0.5;
                                let cy = (g.rect.y0 + g.rect.y1) * 0.5;
                                if link.rect.contains_expanded([cx, cy], 0.004) {
                                    s.push_str(pt.glyph_text(g));
                                    if s.len() > 28 {
                                        break;
                                    }
                                }
                            }
                            let tr = s.trim();
                            if tr.is_empty() || tr.len() > 24 {
                                None
                            } else {
                                Some(tr.to_owned())
                            }
                        });
                    showing_mini_preview = self.notify_hover_internal_link(
                        doc_id,
                        *page,
                        *x_norm,
                        target_y,
                        hint_text,
                        link_sr,
                        now,
                    );
                }

                if !showing_mini_preview {
                    let is_en = self.lang() == ResolvedLang::EnUs;
                    let tip = match &link.target {
                        LinkTarget::Page { page, .. } => {
                            if is_en {
                                format!("Go to page {}", page + 1)
                            } else {
                                format!("跳转至第 {} 页", page + 1)
                            }
                        }
                        LinkTarget::Uri(url) => url.clone(),
                    };
                    let screen = ui.ctx().content_rect();
                    let pal_tip = self.palette();
                    let max_w = 380.0f32.min((screen.width() - 36.0).max(140.0));
                    let font = caption();
                    let shown = truncate_to_width(ui.painter(), &tip, &font, max_w);
                    let galley = ui
                        .painter()
                        .layout_no_wrap(shown, font, pal_tip.ink_secondary);
                    let pill_w = (galley.size().x + 18.0).ceil();
                    let pill_h = (galley.size().y + 10.0).ceil();
                    let anchor_y = if link_sr.bottom() + pill_h + 10.0 <= screen.bottom() {
                        link_sr.bottom() + 6.0
                    } else {
                        (link_sr.top() - pill_h - 6.0).max(TITLEBAR_HEIGHT + 4.0)
                    };
                    let anchor_pos = Pos2::new(
                        link_sr
                            .left()
                            .clamp(12.0, (screen.right() - pill_w - 12.0).max(12.0)),
                        anchor_y,
                    );
                    egui::Area::new(Id::new("pdf_link_hover_tip"))
                        .order(Order::Tooltip)
                        .interactable(false)
                        .fixed_pos(anchor_pos)
                        .show(ui.ctx(), |ui| {
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::new(pill_w, pill_h), Sense::hover());
                            let p = ui.painter();
                            p.add(pal_tip.popover_shadow.as_shape(r, CONTROL_RADIUS));
                            p.rect_filled(r, CONTROL_RADIUS, pal_tip.bg_popover);
                            p.rect_stroke(
                                r,
                                CONTROL_RADIUS,
                                Stroke::new(0.75, pal_tip.line_hair),
                                StrokeKind::Inside,
                            );
                            let text_pos = Pos2::new(
                                r.left() + 9.0,
                                (r.center().y - galley.size().y * 0.5).round(),
                            );
                            p.galley(text_pos, galley, pal_tip.ink_secondary);
                        });
                }
            }
        }

        // Right-click opens context-aware page menu (detects Link / Annotation under cursor!)
        if resp.secondary_clicked()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let norm_pt = screen_to_norm(pos, page_rect, rotation);
            let tab = &self.tabs[self.active_tab];
            let link = tab
                .meta
                .as_ref()
                .and_then(|m| m.page_links.get(page_idx))
                .and_then(|links| {
                    links
                        .iter()
                        .find(|l| l.rect.contains_expanded(norm_pt, 0.003))
                        .map(|l| l.target.clone())
                });
            let anno_id = tab.annotations.hit_test_top(page_idx, norm_pt, 0.012);
            self.context_menu = Some(ContextMenuKind::Page {
                screen_pos: pos,
                page: page_idx,
                norm_pt,
                link,
                anno_id,
            });
            self.context_submenu = None;
            return;
        }

        if effective_pan || self.autoscroll_anchor.is_some() {
            return;
        }

        // Long-press left mouse on blank page margin (>0.26s) -> switches into smooth Grabbing pan!
        if self.tool == ToolMode::Select && resp.is_pointer_button_down_on() {
            let now = ui.input(|i| i.time);
            if let Some(hp) = hover_in_page {
                let norm_h = screen_to_norm(hp, page_rect, rotation);
                let over_text = self.tabs[self.active_tab]
                    .page_texts
                    .get(&page_idx)
                    .is_some_and(|pt| pt.hit_test_glyph(norm_h).is_some());
                let over_anno = self.tabs[self.active_tab]
                    .annotations
                    .hit_test_top(page_idx, norm_h, 0.012)
                    .is_some();
                if !over_text && !over_anno && self.tabs[self.active_tab].active_drag.is_none() {
                    match self.blank_longpress {
                        None => self.blank_longpress = Some((hp, now)),
                        Some((orig, t0)) => {
                            if (hp - orig).length() > 6.0 {
                                self.blank_longpress = None;
                            } else if now - t0 >= 0.26 {
                                self.longpress_panning = true;
                                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                            } else {
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                }
            }
        }

        let pointer_norm = resp
            .interact_pointer_pos()
            .map(|p| screen_to_norm(p, page_rect, rotation));

        // Double click: opens FreeText editor in-place when double-clicking a FreeText, else selects word
        if self.tool == ToolMode::Select
            && resp.double_clicked()
            && let Some(pt) = pointer_norm
        {
            let tab = &mut self.tabs[self.active_tab];
            if let Some(hit_id) = tab.annotations.hit_test_top(page_idx, pt, 0.012)
                && tab.annotations.items.iter().any(|a| {
                    a.id == hit_id && matches!(a.kind, AnnotationKind::FreeText { .. })
                })
            {
                tab.selected_anno_id = Some(hit_id);
                tab.editing_freetext_id = Some(hit_id);
                tab.focus_freetext_id = Some(hit_id);
                tab.selection = None;
                return;
            }
            if let Some(ptext) = tab.page_texts.get(&page_idx)
                && let Some(gi) = ptext.hit_test_glyph(pt)
            {
                let (lo, hi) = ptext.word_bounds(gi);
                let (text, rects) = ptext.slice_text_and_rects(lo, hi);
                tab.selection = Some(TextSelection::single(page_idx, text, rects, pt));
                tab.selected_anno_id = None;
                return;
            }
        }

        // Single click
        if resp.clicked()
            && let Some(pt) = pointer_norm
        {
            self.context_menu = None;
            let now = ui.input(|i| i.time);
            let color = self.anno_color;
            let mut open_uri: Option<String> = None;
            let tab = &mut self.tabs[self.active_tab];
            match self.tool {
                ToolMode::Note => {
                    if let Some(existing_note) = find_note_at(&tab.annotations, page_idx, pt) {
                        tab.open_note_id = Some(existing_note);
                        tab.selected_anno_id = None;
                    } else {
                        let id = tab.annotations.add(
                            page_idx,
                            color,
                            AnnotationKind::Note {
                                pos: pt,
                                content: String::new(),
                            },
                        );
                        tab.anno_created_times.insert(id, now);
                        tab.open_note_id = Some(id);
                        tab.selected_anno_id = None;
                        tab.auto_save(auto_save);
                    }
                }
                ToolMode::FreeText => {
                    let id = tab.annotations.add(
                        page_idx,
                        color,
                        AnnotationKind::FreeText {
                            pos: pt,
                            content: String::new(),
                            font_size: 13.0,
                        },
                    );
                    tab.anno_created_times.insert(id, now);
                    tab.editing_freetext_id = Some(id);
                    tab.focus_freetext_id = Some(id);
                    tab.selected_anno_id = Some(id);
                    tab.open_note_id = None;
                    tab.auto_save(auto_save);
                    self.tool = ToolMode::Select;
                }
                ToolMode::Signature => {
                    if let Some(sig) = self.active_signature.clone() {
                        let page_aspect = (page_rect.width() / page_rect.height().max(1.0)).max(0.3);
                        let w_norm = 0.22f32;
                        let h_norm = ((w_norm * page_aspect) / sig.aspect.max(0.8)).clamp(0.035, 0.22);
                        let x0 = (pt[0] - w_norm * 0.5).clamp(0.02, (0.98 - w_norm).max(0.02));
                        let y0 = (pt[1] - h_norm * 0.5).clamp(0.02, (0.98 - h_norm).max(0.02));
                        let rect = NormRect {
                            x0,
                            y0,
                            x1: x0 + w_norm,
                            y1: y0 + h_norm,
                        };
                        let id = tab.annotations.add(
                            page_idx,
                            color,
                            AnnotationKind::Signature {
                                rect,
                                strokes: sig.strokes,
                                ink_rgb: sig.ink_rgb,
                                image_asset: sig.image_asset,
                            },
                        );
                        tab.anno_created_times.insert(id, now);
                        tab.selected_anno_id = Some(id);
                        tab.auto_save(auto_save);
                        self.tool = ToolMode::Select;
                    }
                }
                ToolMode::Snapshot => {}
                ToolMode::Eraser => {
                    if let Some(hit_id) = tab.annotations.hit_test_top(page_idx, pt, 0.015) {
                        tab.annotations.remove_by_id(hit_id);
                        if tab.open_note_id == Some(hit_id) {
                            tab.open_note_id = None;
                        }
                        if tab.editing_freetext_id == Some(hit_id) {
                            tab.editing_freetext_id = None;
                        }
                        if tab.selected_anno_id == Some(hit_id) {
                            tab.selected_anno_id = None;
                        }
                        tab.auto_save(auto_save);
                    }
                }
                _ => {
                    // Check native PDF links first when clicking in Select mode
                    let clicked_link = if self.tool == ToolMode::Select {
                        tab.meta
                            .as_ref()
                            .and_then(|m| m.page_links.get(page_idx))
                            .and_then(|links| {
                                links
                                    .iter()
                                    .find(|l| l.rect.contains_expanded(pt, 0.002))
                                    .map(|l| l.target.clone())
                            })
                    } else {
                        None
                    };
                    if let Some(target) = clicked_link {
                        let is_en = self.settings.language.resolve() == ResolvedLang::EnUs;
                        let now_t = ui.ctx().input(|i| i.time);
                        match target {
                            LinkTarget::Page { page, y_norm, .. } => {
                                let cur_y = tab.current_view_center_y_norm();
                                let far_jump = page != tab.current_page
                                    || y_norm.is_some_and(|y| (y - cur_y).abs() > 0.32);
                                if far_jump {
                                    tab.arm_return_prompt(
                                        ReturnPromptKind::JumpOrigin,
                                        page,
                                        now_t,
                                        is_en,
                                    );
                                }
                                if let Some(y) = y_norm {
                                    tab.jump_to_target_with_history(page, y);
                                } else {
                                    tab.jump_to_page_with_history(page);
                                }
                            }
                            LinkTarget::Uri(url) => {
                                open_uri = Some(url);
                            }
                        }
                        self.link_hover_preview = None;
                        tab.selection = None;
                    } else if let Some(note_id) = find_note_at(&tab.annotations, page_idx, pt) {
                        tab.open_note_id = if tab.open_note_id == Some(note_id) {
                            None
                        } else {
                            Some(note_id)
                        };
                        tab.editing_freetext_id = None;
                        tab.selected_anno_id = None;
                        tab.creating_comment_id = None;
                        tab.expanded_margin_anno_id = None;
                        tab.selection = None;
                    } else if let Some(hit_id) = tab.annotations.hit_test_top(page_idx, pt, 0.012) {
                        let hit_info = tab.annotations.items.iter().find(|a| a.id == hit_id).map(|a| {
                            (
                                matches!(a.kind, AnnotationKind::FreeText { .. }),
                                a.has_margin_content(),
                            )
                        });
                        if let Some((is_ft, has_comment_or_tags)) = hit_info {
                            if is_ft {
                                // Single-click FreeText selects it (so user can drag to move, press Delete, or use floating bar);
                                // double-click or clicking Edit opens text editor!
                                tab.selected_anno_id = Some(hit_id);
                                tab.selected_anno_click_norm = Some((page_idx, pt));
                                tab.editing_freetext_id = None;
                                tab.creating_comment_id = None;
                                tab.expanded_margin_anno_id = None;
                            } else if has_comment_or_tags {
                                tab.selected_anno_id = Some(hit_id);
                                tab.selected_anno_click_norm = Some((page_idx, pt));
                                tab.creating_comment_id = None;
                                if tab.expanded_margin_anno_id != Some(hit_id) {
                                    tab.expanded_margin_anno_id = None;
                                }
                                tab.focus_comment_id = None;
                                tab.editing_freetext_id = None;
                            } else {
                                tab.selected_anno_id = Some(hit_id);
                                tab.selected_anno_click_norm = Some((page_idx, pt));
                                tab.creating_comment_id = None;
                                tab.expanded_margin_anno_id = None;
                                tab.editing_freetext_id = None;
                            }
                        }
                        tab.open_note_id = None;
                        tab.selection = None;
                    } else {
                        tab.selection = None;
                        tab.selected_anno_id = None;
                        tab.selected_anno_click_norm = None;
                        tab.creating_comment_id = None;
                        tab.expanded_margin_anno_id = None;
                        tab.tag_input_buf.clear();
                        tab.open_note_id = None;
                        tab.editing_freetext_id = None;
                    }
                }
            }
            if let Some(url) = open_uri {
                let ctx = ui.ctx().clone();
                if let Err(e) = open_external_url(&url) {
                    self.show_toast(&ctx, e);
                }
            }
        }

        // Drag start
        if resp.drag_started_by(PointerButton::Primary)
            && let Some(pt) = pointer_norm
        {
            self.context_menu = None;
            let press_screen = resp.interact_pointer_pos().unwrap_or(Pos2::ZERO);
            let tab = &mut self.tabs[self.active_tab];
            let prev_selected = tab.selected_anno_id;
            tab.open_note_id = None;
            tab.editing_freetext_id = None;
            tab.creating_comment_id = None;
            tab.expanded_margin_anno_id = None;
            tab.tag_input_buf.clear();

            match self.tool {
                ToolMode::Select => {
                    // Priority 1: Bottom-right resize handle on currently selected Signature / RectBox
                    let resize_hit = prev_selected.and_then(|sid| {
                        let a = tab
                            .annotations
                            .items
                            .iter()
                            .find(|x| x.id == sid && x.page == page_idx)?;
                        let hpt = a.resize_handle_norm()?;
                        let hsp = norm_to_screen(hpt, page_rect, rotation);
                        if (press_screen - hsp).length() <= 13.0 {
                            match &a.kind {
                                AnnotationKind::Signature { rect, .. } => Some((
                                    sid,
                                    [rect.x0, rect.y0],
                                    Some((rect.width() / rect.height().max(0.005)).clamp(0.4, 8.0)),
                                )),
                                AnnotationKind::RectBox { rect, .. } => {
                                    Some((sid, [rect.x0, rect.y0], None))
                                }
                                _ => None,
                            }
                        } else {
                            None
                        }
                    });

                    // Priority 2: Direct drag-to-move on any movable annotation (Signature / FreeText / Note / RectBox / Freehand)
                    let move_hit = if resize_hit.is_none() {
                        tab.annotations
                            .hit_test_top(page_idx, pt, 0.014)
                            .filter(|&aid| {
                                tab.annotations
                                    .items
                                    .iter()
                                    .find(|a| a.id == aid)
                                    .is_some_and(|a| a.is_movable())
                            })
                    } else {
                        None
                    };

                    if let Some((aid, anchor_tl, keep_norm_aspect)) = resize_hit {
                        let snapshot = tab.annotations.snapshot_state();
                        tab.selected_anno_id = Some(aid);
                        tab.selection = None;
                        tab.active_drag = Some(ActiveDrag::ResizeAnnotation {
                            page: page_idx,
                            anno_id: aid,
                            anchor_tl,
                            keep_norm_aspect,
                            snapshot,
                            resized: false,
                        });
                    } else if let Some(aid) = move_hit {
                        let snapshot = tab.annotations.snapshot_state();
                        tab.selected_anno_id = Some(aid);
                        tab.selection = None;
                        tab.active_drag = Some(ActiveDrag::MoveAnnotation {
                            page: page_idx,
                            anno_id: aid,
                            last_pt: pt,
                            snapshot,
                            moved: false,
                        });
                    } else if let Some(ptext) = tab.page_texts.get(&page_idx)
                        && let Some(gi) = ptext.hit_test_glyph(pt)
                    {
                        tab.selected_anno_id = None;
                        tab.active_drag = Some(ActiveDrag::TextSelect {
                            page: page_idx,
                            anchor: gi,
                        });
                        let (text, rects) = ptext.slice_text_and_rects(gi, gi);
                        tab.selection = Some(TextSelection::single(page_idx, text, rects, pt));
                    } else {
                        tab.selected_anno_id = None;
                        tab.selection = None;
                        let is_scan = tab
                            .page_texts
                            .get(&page_idx)
                            .is_some_and(|p| p.is_scanned_image);
                        if is_scan && !tab.scanned_hint_shown {
                            tab.scanned_hint_shown = true;
                            let hint = self.tr().toast_scanned_page_hint;
                            self.show_toast(ui.ctx(), hint);
                        }
                    }
                }
                ToolMode::Highlight | ToolMode::Underline | ToolMode::Strikeout => {
                    tab.selected_anno_id = None;
                    let (mode, fallback) = match self.tool {
                        ToolMode::Highlight => (
                            TextMarkupMode::Highlight,
                            RectDragKind::FallbackHighlight,
                        ),
                        ToolMode::Underline => (
                            TextMarkupMode::Underline,
                            RectDragKind::FallbackUnderline,
                        ),
                        _ => (
                            TextMarkupMode::Strikeout,
                            RectDragKind::FallbackStrikeout,
                        ),
                    };
                    if let Some(ptext) = tab.page_texts.get(&page_idx)
                        && let Some(gi) = ptext.hit_test_glyph(pt)
                    {
                        tab.active_drag = Some(ActiveDrag::MarkupText {
                            page: page_idx,
                            anchor: gi,
                            mode,
                        });
                    } else {
                        tab.active_drag = Some(ActiveDrag::RectShape {
                            page: page_idx,
                            start: pt,
                            current: pt,
                            kind: fallback,
                        });
                    }
                }
                ToolMode::RectBox => {
                    tab.selected_anno_id = None;
                    tab.active_drag = Some(ActiveDrag::RectShape {
                        page: page_idx,
                        start: pt,
                        current: pt,
                        kind: RectDragKind::RectBox,
                    });
                }
                ToolMode::Snapshot => {
                    tab.selected_anno_id = None;
                    tab.active_drag = Some(ActiveDrag::RectShape {
                        page: page_idx,
                        start: pt,
                        current: pt,
                        kind: RectDragKind::Snapshot,
                    });
                }
                ToolMode::Pen => {
                    tab.selected_anno_id = None;
                    tab.active_drag = Some(ActiveDrag::Freehand {
                        page: page_idx,
                        points: vec![pt],
                    });
                }
                ToolMode::Eraser => {
                    tab.selected_anno_id = None;
                    if let Some(hit_id) = tab.annotations.hit_test_top(page_idx, pt, 0.015) {
                        tab.annotations.remove_by_id(hit_id);
                        tab.auto_save(auto_save);
                    }
                }
                ToolMode::Note | ToolMode::FreeText | ToolMode::Signature => {
                    tab.selected_anno_id = None;
                }
            }
        }

        // Drag update (TextSelect & MarkupText cross-page updates run globally in show_canvas!)
        if resp.dragged_by(PointerButton::Primary)
            && let Some(pt) = pointer_norm
        {
            let tab = &mut self.tabs[self.active_tab];
            match &mut tab.active_drag {
                Some(ActiveDrag::MoveAnnotation { .. })
                | Some(ActiveDrag::ResizeAnnotation { .. }) => {
                    // Handled with zero frame lag right before `draw_annotation` inside `show_canvas`.
                }
                Some(ActiveDrag::RectShape { page, current, .. }) if *page == page_idx => {
                    *current = pt;
                }
                Some(ActiveDrag::Freehand { page, points }) if *page == page_idx => {
                    let should_push = points.last().is_none_or(|last| {
                        let dx = pt[0] - last[0];
                        let dy = pt[1] - last[1];
                        dx * dx + dy * dy > 0.000018
                    });
                    if should_push {
                        points.push(pt);
                    }
                }
                _ => {
                    if self.tool == ToolMode::Eraser
                        && let Some(hit_id) = tab.annotations.hit_test_top(page_idx, pt, 0.015)
                    {
                        tab.annotations.remove_by_id(hit_id);
                        tab.auto_save(auto_save);
                    }
                }
            }
        }

        // Drag stop (TextSelect & MarkupText cross-page release runs globally in show_canvas!)
        if resp.drag_stopped_by(PointerButton::Primary) {
            let now = ui.input(|i| i.time);
            let color = self.anno_color;
            let width = self.stroke_width;
            let tab = &mut self.tabs[self.active_tab];
            let is_non_text_drag = matches!(
                tab.active_drag,
                Some(
                    ActiveDrag::RectShape { .. }
                        | ActiveDrag::Freehand { .. }
                        | ActiveDrag::MoveAnnotation { .. }
                        | ActiveDrag::ResizeAnnotation { .. }
                )
            );
            if is_non_text_drag && let Some(drag) = tab.active_drag.take() {
                match drag {
                    ActiveDrag::MoveAnnotation {
                        snapshot, moved, ..
                    } => {
                        if moved {
                            tab.annotations.commit_undo_snapshot(snapshot);
                            tab.auto_save(auto_save);
                        }
                    }
                    ActiveDrag::ResizeAnnotation {
                        snapshot, resized, ..
                    } => {
                        if resized {
                            tab.annotations.commit_undo_snapshot(snapshot);
                            tab.auto_save(auto_save);
                        }
                    }
                    ActiveDrag::RectShape {
                        page,
                        start,
                        current,
                        kind,
                    } => {
                        let r = NormRect::from_two_points(start, current);
                        if kind == RectDragKind::Snapshot {
                            if r.width() > 0.008 && r.height() > 0.008 {
                                let did = tab.doc_id;
                                self.engine.send(EngineCommand::RenderSnapshot {
                                    doc_id: did,
                                    page,
                                    norm_rect: r,
                                    scale: 3.0,
                                });
                                self.tool = ToolMode::Select;
                            }
                        } else if r.width() > 0.005 || r.height() > 0.005 {
                            let anno_kind = match kind {
                                RectDragKind::RectBox => {
                                    AnnotationKind::RectBox { rect: r, width }
                                }
                                RectDragKind::FallbackHighlight => AnnotationKind::Highlight {
                                    rects: vec![r],
                                    text: String::new(),
                                },
                                RectDragKind::FallbackUnderline => AnnotationKind::Underline {
                                    rects: vec![r],
                                    text: String::new(),
                                    width,
                                },
                                RectDragKind::FallbackStrikeout => AnnotationKind::Strikeout {
                                    rects: vec![r],
                                    text: String::new(),
                                    width,
                                },
                                RectDragKind::Snapshot => unreachable!(),
                            };
                            let nid = tab.annotations.add(page, color, anno_kind);
                            tab.anno_created_times.insert(nid, now);
                            tab.auto_save(auto_save);
                        }
                    }
                    ActiveDrag::Freehand { page, points } => {
                        if points.len() >= 2 {
                            let nid = tab.annotations.add(
                                page,
                                color,
                                AnnotationKind::Freehand { points, width },
                            );
                            tab.anno_created_times.insert(nid, now);
                            tab.auto_save(auto_save);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

}
