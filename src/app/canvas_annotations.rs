//! On-page annotation & selection overlay painting (highlights, underlines, freehand, signatures,
//! search hits, zero-lag cursor-locked drag/resize, and active draw previews).
use super::*;

pub(super) struct PageOverlayCtx<'a> {
    pub page_idx: usize,
    pub page_rect: Rect,
    pub rotation: u8,
    pub zoom: f32,
    pub pal: &'a ThemePalette,
    pub now_time: f64,
    pub hover_pos: Option<Pos2>,
    pub has_page_tex: bool,
}

pub(super) struct PageOverlayOut<'a> {
    pub any_anno_animating: &'a mut bool,
    pub note_anchor_screen: &'a mut Option<(u64, Pos2, AnnoColor, String)>,
    pub freetext_anchor_screen: &'a mut Option<(u64, Pos2, AnnoColor, String)>,
    pub selection_toolbar_anchor: &'a mut Option<Pos2>,
    pub selected_anno_anchor: &'a mut Option<(u64, Pos2, AnnoColor, String)>,
    pub comment_anchor_screen: &'a mut Option<(u64, Pos2, AnnoColor, String)>,
}

impl TocoReaderApp {
    pub(super) fn paint_page_annotations_and_overlays(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        ov: PageOverlayCtx<'_>,
        out: PageOverlayOut<'_>,
    ) {
        let PageOverlayCtx {
            page_idx,
            page_rect,
            rotation,
            zoom,
            pal,
            now_time,
            hover_pos,
            has_page_tex,
        } = ov;
        let mut any_anno_animating = *out.any_anno_animating;
        let mut note_anchor_screen = out.note_anchor_screen.take();
        let mut freetext_anchor_screen = out.freetext_anchor_screen.take();
        let mut selection_toolbar_anchor = *out.selection_toolbar_anchor;
        let mut selected_anno_anchor = out.selected_anno_anchor.take();
        let mut comment_anchor_screen = out.comment_anchor_screen.take();

        let tab = &self.tabs[self.active_tab];
        if self.doc_find_open {
            for (hi, hit) in tab.search_hits.iter().enumerate() {
                if hit.page == page_idx {
                    let fill = if hi == tab.current_hit {
                        SEARCH_CURRENT_FILL
                    } else {
                        SEARCH_MATCH_FILL
                    };
                    for r in &hit.rects {
                        let sr = r.to_screen_rect(page_rect, rotation).expand2(Vec2::new(1.0, 0.5));
                        painter.rect_filled(sr, MICRO_RADIUS, fill);
                    }
                }
            }
        }

        // Zero-lag 1:1 cursor-locked dragging/resizing: update movable annotation coordinates
        // BEFORE painting this frame so stamps, signatures, notes & boxes track the pointer with 0 latency!
        {
            let (p_down, p_latest) = ui.input(|i| {
                (
                    i.pointer.primary_down(),
                    i.pointer.latest_pos().or(i.pointer.hover_pos()),
                )
            });
            let tab = &mut self.tabs[self.active_tab];
            if p_down && let Some(live_pos) = p_latest {
                let pt = screen_to_norm(live_pos, page_rect, rotation);
                let mut did_live_drag = false;
                match &mut tab.active_drag {
                    Some(ActiveDrag::MoveAnnotation {
                        page,
                        anno_id,
                        last_pt,
                        moved,
                        ..
                    }) if *page == page_idx => {
                        let dx = pt[0] - last_pt[0];
                        let dy = pt[1] - last_pt[1];
                        if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                            let aid = *anno_id;
                            *last_pt = pt;
                            if tab.annotations.translate_annotation(aid, dx, dy) {
                                *moved = true;
                            }
                        }
                        did_live_drag = true;
                    }
                    Some(ActiveDrag::ResizeAnnotation {
                        page,
                        anno_id,
                        anchor_tl,
                        keep_norm_aspect,
                        resized,
                        ..
                    }) if *page == page_idx => {
                        let aid = *anno_id;
                        let tl = *anchor_tl;
                        let mut new_w =
                            (pt[0] - tl[0]).clamp(0.04, (0.99 - tl[0]).max(0.04));
                        let mut new_h = if let Some(ratio) = *keep_norm_aspect {
                            (new_w / ratio)
                                .clamp(0.02, (0.99 - tl[1]).max(0.02))
                        } else {
                            (pt[1] - tl[1])
                                .clamp(0.015, (0.99 - tl[1]).max(0.015))
                        };
                        if let Some(ratio) = *keep_norm_aspect
                            && tl[1] + new_h >= 0.989
                        {
                            new_h = (0.99 - tl[1]).max(0.02);
                            new_w = (new_h * ratio)
                                .clamp(0.04, (0.99 - tl[0]).max(0.04));
                        }
                        let nr = NormRect {
                            x0: tl[0],
                            y0: tl[1],
                            x1: (tl[0] + new_w).min(0.995),
                            y1: (tl[1] + new_h).min(0.995),
                        };
                        if tab.annotations.resize_annotation_rect(aid, nr) {
                            *resized = true;
                        }
                        did_live_drag = true;
                    }
                    _ => {}
                }
                if did_live_drag {
                    ui.ctx().request_repaint();
                }
            }
        }

        let tab = &self.tabs[self.active_tab];
        let page_is_dark = self.settings.paper_tone == PaperTone::NightInvert;
        let mut missing_sig_imgs: Vec<String> = Vec::new();
        for anno in &tab.annotations.items {
            if anno.page != page_idx {
                continue;
            }
            let is_selected = tab.selected_anno_id == Some(anno.id);
            let is_linked_hl =
                is_selected || tab.hovered_margin_anno_id == Some(anno.id);
            let anim_t = match tab.anno_created_times.get(&anno.id) {
                Some(&t0) => {
                    let elapsed = ((now_time - t0) as f32).clamp(0.0, 1.0);
                    if elapsed < 0.24 {
                        any_anno_animating = true;
                    }
                    ease_out_cubic(elapsed / 0.24)
                }
                None => 1.0,
            };
            let is_inline_editing_ft = tab.editing_freetext_id == Some(anno.id)
                && matches!(anno.kind, AnnotationKind::FreeText { .. });
            if !is_inline_editing_ft {
                draw_annotation(
                    painter,
                    anno,
                    page_rect,
                    rotation,
                    zoom,
                    is_linked_hl,
                    anim_t,
                    has_page_tex,
                    page_is_dark,
                );
            }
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

            if tab.open_note_id == Some(anno.id)
                && let AnnotationKind::Note { pos, content } = &anno.kind
            {
                let sp = norm_to_screen(*pos, page_rect, rotation);
                note_anchor_screen =
                    Some((anno.id, sp, anno.color, content.clone()));
            } else if tab.editing_freetext_id == Some(anno.id)
                && let AnnotationKind::FreeText { pos, content, .. } =
                    &anno.kind
            {
                let sp = norm_to_screen(*pos, page_rect, rotation);
                freetext_anchor_screen =
                    Some((anno.id, sp, anno.color, content.clone()));
            } else if tab.creating_comment_id == Some(anno.id)
                && !matches!(
                    anno.kind,
                    AnnotationKind::Note { .. }
                        | AnnotationKind::FreeText { .. }
                        | AnnotationKind::Signature { .. }
                )
            {
                let anchor_n = match tab.selected_anno_click_norm {
                    Some((pg, pt)) if pg == page_idx => pt,
                    _ => anno.anchor_norm(),
                };
                let sp = norm_to_screen(anchor_n, page_rect, rotation);
                comment_anchor_screen =
                    Some((anno.id, sp, anno.color, anno.comment.clone()));
            } else if is_selected
                && tab.active_drag.is_none()
                && tab.editing_freetext_id != Some(anno.id)
                && (matches!(
                    anno.kind,
                    AnnotationKind::FreeText { .. }
                        | AnnotationKind::Signature { .. }
                ) || (!anno.has_margin_content()
                    && !matches!(anno.kind, AnnotationKind::Note { .. })))
            {
                let anchor_n = match &anno.kind {
                    AnnotationKind::Signature { rect, .. } => {
                        [(rect.x0 + rect.x1) * 0.5, rect.y0]
                    }
                    AnnotationKind::FreeText { pos, .. } => *pos,
                    _ => match tab.selected_anno_click_norm {
                        Some((pg, pt)) if pg == page_idx => pt,
                        _ => anno.anchor_norm(),
                    },
                };
                let sp = norm_to_screen(anchor_n, page_rect, rotation);
                selected_anno_anchor =
                    Some((anno.id, sp, anno.color, anno.comment.clone()));
            }
        }

        if let Some(sel) = &tab.selection {
            if let Some(seg_rects) = sel.rects_for_page(page_idx) {
                for r in seg_rects {
                    let sr = r
                        .to_screen_rect(page_rect, rotation)
                        .expand2(Vec2::new(1.0, 0.5));
                    painter.rect_filled(sr, MICRO_RADIUS, pal.selection_fill);
                }
            }
            // Show floating popover right next to release point ONLY after mouse release!
            if tab.active_drag.is_none() && sel.release_page == page_idx && !sel.is_empty() {
                let rel_screen =
                    norm_to_screen(sel.release_norm, page_rect, rotation);
                selection_toolbar_anchor = Some(rel_screen);
            }
        }

        // Ghost preview when hovering a page with ToolMode::Signature armed
        if self.tool == ToolMode::Signature
            && let Some(ref sig) = self.active_signature
            && let Some(hp) = hover_pos
            && page_rect.contains(hp)
        {
            let w_px = page_rect.width() * 0.22;
            let max_h = (page_rect.height() * 0.22).max(20.0);
            let h_px = (w_px / sig.aspect.max(0.8)).clamp(20.0, max_h);
            let gr = Rect::from_center_size(hp, Vec2::new(w_px, h_px));
            painter.rect_stroke(
                gr,
                MICRO_RADIUS,
                Stroke::new(1.0, with_alpha_factor(pal.brand_accent, 0.55)),
                StrokeKind::Inside,
            );
            if let Some(ref img_name) = sig.image_asset {
                if let Some((tex, _, _)) = self.note_image_textures.get(img_name) {
                    painter.image(
                        tex.id(),
                        gr,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_white_alpha(180),
                    );
                } else {
                    missing_sig_imgs.push(img_name.clone());
                }
            } else {
                let ghost_ink = with_alpha_factor(
                    display_signature_ink(sig.ink_rgb, page_is_dark),
                    0.72,
                );
                for st in &sig.strokes {
                    if st.len() < 2 {
                        continue;
                    }
                    let pts: Vec<Pos2> = st
                        .iter()
                        .map(|&[sx, sy]| {
                            Pos2::new(
                                gr.left() + sx * gr.width(),
                                gr.top() + sy * gr.height(),
                            )
                        })
                        .collect();
                    painter.line(pts, Stroke::new((1.8 * zoom).max(0.8), ghost_ink));
                }
            }
        }

        if let Some(drag) = &tab.active_drag {
            draw_active_drag_preview(
                painter,
                drag,
                page_idx,
                page_rect,
                rotation,
                zoom,
                self.anno_color,
                self.stroke_width,
            );
        }

        if !missing_sig_imgs.is_empty() {
            let pdf_path = self.tabs[self.active_tab]
                .meta
                .as_ref()
                .and_then(|m| m.path.clone());
            for img_name in missing_sig_imgs {
                let _ = self.ensure_note_image_texture(
                    ui.ctx(),
                    pdf_path.as_deref(),
                    &img_name,
                );
            }
        }

        *out.any_anno_animating = any_anno_animating;
        *out.note_anchor_screen = note_anchor_screen;
        *out.freetext_anchor_screen = freetext_anchor_screen;
        *out.selection_toolbar_anchor = selection_toolbar_anchor;
        *out.selected_anno_anchor = selected_anno_anchor;
        *out.comment_anchor_screen = comment_anchor_screen;
    }
}
