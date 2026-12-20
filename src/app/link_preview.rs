//! Interactive floating citation & figure mini-PDF viewer.
//!
//! Features:
//! - Hover-bridge grace corridor so moving the cursor from a citation link into the preview card never dismisses it.
//! - Smart single-column & two-column framing with vertical optical centering on the cited entry.
//! - Stepless cursor-anchored zoom (`Ctrl+Wheel`), smooth wheel scrolling, 0-lag drag-to-pan, and prev/next page stepping.
//! - Pin-to-float (supports multiple pinned mini-viewers simultaneously) + 0-lag drag-to-move + stepless corner/edge resize.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResizeEdge {
    Right,
    Bottom,
    BottomRight,
}

pub(super) struct MiniPdfViewer {
    pub id: u64,
    pub doc_id: u64,
    pub page: usize,
    pub initial_page: usize,
    pub initial_x_norm: Option<f32>,
    pub initial_y_norm: f32,
    pub hint_text: Option<String>,
    pub focus_y_norm: f32,
    pub column_x_bounds: [f32; 2],
    /// Current visible region in normalized page space `[0..1]^2`.
    pub view_rect: NormRect,
    /// Optional exact normalized highlight box of the peeked excerpt (drawn over the preview image).
    pub highlight_rect: Option<NormRect>,
    /// Normalized region currently covered by `texture` (for instant 60fps pan/zoom projection).
    pub rendered_rect: Option<NormRect>,
    pub texture: Option<(TextureHandle, [usize; 2])>,
    pub needs_auto_frame: bool,
    pub pending_rerender: bool,
    pub last_motion_time: f64,
    pub last_req_key: Option<(usize, u32, u32, u32, u32, u16, u16, PaperTone)>,
    pub pinned: bool,
    pub shown: bool,
    pub link_screen_rect: Rect,
    pub card_pos: Option<Pos2>,
    pub card_size: Vec2,
    pub hover_since: f64,
    pub last_active_time: f64,
    pub last_link_seen_frame: u64,
    pub last_rendered_rect: Rect,
    dragging_move: Option<Vec2>,
    dragging_resize: Option<(ResizeEdge, Pos2, Vec2)>,
    panning_start: Option<(Pos2, NormRect)>,
}

impl MiniPdfViewer {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        id: u64,
        doc_id: u64,
        page: usize,
        x_norm: Option<f32>,
        y_norm: f32,
        hint_text: Option<String>,
        link_screen_rect: Rect,
        now: f64,
        frame_counter: u64,
    ) -> Self {
        Self {
            id,
            doc_id,
            page,
            initial_page: page,
            initial_x_norm: x_norm,
            initial_y_norm: y_norm,
            hint_text,
            focus_y_norm: y_norm,
            column_x_bounds: [0.04, 0.96],
            view_rect: NormRect {
                x0: 0.04,
                y0: (y_norm - 0.14).clamp(0.0, 0.66),
                x1: 0.96,
                y1: ((y_norm - 0.14).clamp(0.0, 0.66) + 0.34).min(1.0),
            },
            highlight_rect: None,
            rendered_rect: None,
            texture: None,
            needs_auto_frame: true,
            pending_rerender: true,
            last_motion_time: now - 1.0,
            last_req_key: None,
            pinned: false,
            shown: false,
            link_screen_rect,
            card_pos: None,
            card_size: Vec2::new(448.0, 276.0),
            hover_since: now,
            last_active_time: now,
            last_link_seen_frame: frame_counter,
            last_rendered_rect: Rect::NOTHING,
            dragging_move: None,
            dragging_resize: None,
            panning_start: None,
        }
    }

    pub(super) fn invalidate_texture(&mut self) {
        self.pending_rerender = true;
        self.last_req_key = None;
    }

    fn is_interacting(&self) -> bool {
        self.dragging_move.is_some()
            || self.dragging_resize.is_some()
            || self.panning_start.is_some()
    }
}

struct ViewerAction {
    close: bool,
    promote_pin: bool,
    unpin: bool,
    jump_to: Option<(u64, usize, f32)>,
    dock_split: Option<(u64, usize, f32)>,
}

impl TocoReaderApp {
    /// Returns true if `pos` hovers any visible citation mini-viewer (hover or pinned).
    /// Used so main canvas & split pane yield wheel/Ctrl+wheel events cleanly to the mini-viewer.
    pub(super) fn is_any_link_preview_interacting(&self) -> bool {
        self.link_hover_preview
            .as_ref()
            .is_some_and(MiniPdfViewer::is_interacting)
            || self
                .pinned_link_previews
                .iter()
                .any(MiniPdfViewer::is_interacting)
    }

    pub(super) fn is_pointer_over_link_preview(&self, pos: Pos2) -> bool {
        if let Some(lp) = &self.link_hover_preview
            && lp.shown
            && lp.last_rendered_rect.expand(4.0).contains(pos)
        {
            return true;
        }
        self.pinned_link_previews
            .iter()
            .any(|lp| lp.last_rendered_rect.expand(4.0).contains(pos))
    }

    pub(super) fn invalidate_all_link_previews(&mut self) {
        if let Some(lp) = &mut self.link_hover_preview {
            lp.invalidate_texture();
        }
        for lp in &mut self.pinned_link_previews {
            lp.invalidate_texture();
        }
    }

    pub(super) fn on_link_preview_ready(
        &mut self,
        ctx: &egui::Context,
        doc_id: u64,
        preview_id: u64,
        page: usize,
        rendered_rect: NormRect,
        column_x_bounds: [f32; 2],
        focus_y_norm: f32,
        width: usize,
        height: usize,
        rgba_premul: Vec<u8>,
    ) {
        let apply = |lp: &mut MiniPdfViewer| {
            if width == 0 || height == 0 || rgba_premul.len() != width * height * 4 {
                lp.pending_rerender = false;
                return;
            }
            let img = ColorImage::from_rgba_premultiplied([width, height], &rgba_premul);
            if let Some((ref mut existing_tex, ref mut sz)) = lp.texture {
                existing_tex.set(img, TextureOptions::LINEAR);
                *sz = [width, height];
            } else {
                let tex = ctx.load_texture(
                    format!("tocoreader_link_prev_{}", lp.id),
                    img,
                    TextureOptions::LINEAR,
                );
                lp.texture = Some((tex, [width, height]));
            }
            lp.rendered_rect = Some(rendered_rect);
            if lp.needs_auto_frame {
                lp.view_rect = rendered_rect;
                lp.column_x_bounds = column_x_bounds;
                lp.focus_y_norm = focus_y_norm;
                lp.needs_auto_frame = false;
            }
            lp.pending_rerender = false;
        };

        if let Some(lp) = &mut self.link_hover_preview
            && lp.id == preview_id
            && lp.doc_id == doc_id
            && lp.page == page
        {
            apply(lp);
            return;
        }
        for lp in &mut self.pinned_link_previews {
            if lp.id == preview_id && lp.doc_id == doc_id && lp.page == page {
                apply(lp);
                return;
            }
        }
    }

    /// Explicit "看原文" (Peek Original PDF) floating viewer from PDF Reading Mode selection (§8.1):
    /// opens immediately beside the selection WITHOUT exiting Reading Mode, altering main progress,
    /// or clearing the active selection. Can be zoomed, scrolled, or pinned to stay side-by-side!
    #[allow(clippy::too_many_arguments)]
    pub(super) fn open_peek_original_pdf(
        &mut self,
        doc_id: u64,
        target_page: usize,
        norm_rect: NormRect,
        anchor_pos: Pos2,
        hint_text: Option<String>,
        now: f64,
    ) {
        let id = self.next_link_preview_id;
        self.next_link_preview_id = self.next_link_preview_id.wrapping_add(1).max(1);
        let cx = ((norm_rect.x0 + norm_rect.x1) * 0.5).clamp(0.05, 0.95);
        let cy = ((norm_rect.y0 + norm_rect.y1) * 0.5).clamp(0.0, 1.0);
        let link_rect = Rect::from_center_size(anchor_pos, Vec2::new(24.0, 20.0));
        let mut viewer = MiniPdfViewer::new(
            id,
            doc_id,
            target_page,
            Some(cx),
            cy,
            hint_text,
            link_rect,
            now,
            self.frame_counter,
        );
        // Immediate display (no hover delay) & gently pinned beside selection with exact excerpt highlight box!
        viewer.highlight_rect = Some(norm_rect);
        viewer.shown = true;
        viewer.pinned = true;
        // A26: Reuse existing peek slot ONLY when the passage selection genuinely overlaps the
        // existing pin (or matches the exact same hint & tight vertical band) — NEVER swallow
        // adjacent distinct non-overlapping lines/formulas with wide geometric padding!
        let same_passage = |v: &MiniPdfViewer| -> bool {
            if v.doc_id != doc_id || v.initial_page != target_page {
                return false;
            }
            if let Some(prev_r) = v.highlight_rect {
                let strict_overlap = prev_r.x0 < norm_rect.x1
                    && norm_rect.x0 < prev_r.x1
                    && prev_r.y0 < norm_rect.y1
                    && norm_rect.y0 < prev_r.y1;
                let near_identical = (prev_r.x0 - norm_rect.x0).abs() < 0.008
                    && (prev_r.x1 - norm_rect.x1).abs() < 0.008
                    && (prev_r.y0 - norm_rect.y0).abs() < 0.005
                    && (prev_r.y1 - norm_rect.y1).abs() < 0.005;
                strict_overlap || near_identical
            } else {
                (v.initial_y_norm - cy).abs() < 0.005 && v.hint_text == viewer.hint_text
            }
        };
        if let Some(existing) = self.pinned_link_previews.iter_mut().find(|v| same_passage(v)) {
            *existing = viewer;
            return;
        }
        if self.pinned_link_previews.len() >= 4 {
            self.pinned_link_previews.remove(0);
        }
        self.pinned_link_previews.push(viewer);
    }

    /// Hover-trigger entry called from `canvas_input.rs` when pointer hovers an internal PDF link.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn notify_hover_internal_link(
        &mut self,
        doc_id: u64,
        target_page: usize,
        target_x_norm: Option<f32>,
        target_y_norm: f32,
        hint_text: Option<String>,
        link_screen_rect: Rect,
        now: f64,
    ) -> bool {
        let same = self.link_hover_preview.as_ref().is_some_and(|lp| {
            lp.doc_id == doc_id
                && lp.initial_page == target_page
                && (lp.initial_y_norm - target_y_norm).abs() < 0.02
                && match (lp.initial_x_norm, target_x_norm) {
                    (Some(a), Some(b)) => (a - b).abs() < 0.05,
                    (None, None) => true,
                    _ => false,
                }
        });
        if same {
            if let Some(lp) = &mut self.link_hover_preview {
                lp.link_screen_rect = link_screen_rect;
                lp.last_link_seen_frame = self.frame_counter;
                lp.last_active_time = now;
                return lp.shown;
            }
        }
        // Do not yank away an unpinned preview that the user is actively interacting with
        if let Some(lp) = &self.link_hover_preview
            && lp.is_interacting()
        {
            return true;
        }
        let id = self.next_link_preview_id;
        self.next_link_preview_id = self.next_link_preview_id.wrapping_add(1).max(1);
        self.link_hover_preview = Some(MiniPdfViewer::new(
            id,
            doc_id,
            target_page,
            target_x_norm,
            target_y_norm,
            hint_text,
            link_screen_rect,
            now,
            self.frame_counter,
        ));
        false
    }

    pub(super) fn show_link_hover_preview_card(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        // Prune pinned previews whose document tab was closed
        self.pinned_link_previews
            .retain(|lp| self.tabs.iter().any(|t| t.doc_id == lp.doc_id));
        if let Some(lp) = &self.link_hover_preview
            && !self.tabs.iter().any(|t| t.doc_id == lp.doc_id)
        {
            self.link_hover_preview = None;
        }

        let now = ctx.input(|i| i.time);
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()));

        // 1) Render pinned floating mini-viewers first (Order::Foreground so they stay beneath modals)
        let mut jump_req: Option<(u64, usize, f32)> = None;
        let mut dock_split_req: Option<(u64, usize, f32)> = None;
        let mut unpinned_for_next_frame: Option<MiniPdfViewer> = None;
        let mut pinned_idx = 0;
        while pinned_idx < self.pinned_link_previews.len() {
            let mut viewer = self.pinned_link_previews.remove(pinned_idx);
            let act = self.draw_single_mini_viewer(ctx, pal, &mut viewer, now, pointer_pos);
            if let Some(j) = act.jump_to {
                jump_req = Some(j);
            }
            if let Some(d) = act.dock_split {
                dock_split_req = Some(d);
            }
            if act.close || act.dock_split.is_some() {
                // dropped or docked into right split pane
            } else if act.unpin {
                viewer.pinned = false;
                viewer.dragging_move = None;
                viewer.dragging_resize = None;
                viewer.panning_start = None;
                viewer.last_active_time = now;
                // Defer replacing `link_hover_preview` until AFTER step 2 so we NEVER draw
                // the same Area ID twice within a single frame!
                unpinned_for_next_frame = Some(viewer);
            } else {
                self.pinned_link_previews.insert(pinned_idx, viewer);
                pinned_idx += 1;
            }
        }

        // 2) Render active unpinned hover mini-viewer (with hover-bridge corridor + grace timeout)
        if unpinned_for_next_frame.is_some() {
            self.link_hover_preview = unpinned_for_next_frame;
            ctx.request_repaint();
        } else if let Some(mut lp) = self.link_hover_preview.take() {
            let link_currently_hovered = lp.last_link_seen_frame + 1 >= self.frame_counter;
            if !lp.shown {
                if !link_currently_hovered {
                    // Pointer left link before the 260ms preview delay elapsed
                    return;
                }
                let elapsed = now - lp.hover_since;
                if elapsed < 0.26 {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    self.link_hover_preview = Some(lp);
                    return;
                }
                lp.shown = true;
                lp.last_active_time = now;
            }

            // Keep alive while pointer is on the link, inside the hover-bridge corridor, inside the card,
            // or actively panning/zooming/dragging/resizing.
            let in_hover_zone = link_currently_hovered
                || lp.is_interacting()
                || pointer_pos.is_some_and(|p| {
                    let card_r = lp.last_rendered_rect;
                    let link_r = lp.link_screen_rect.expand(12.0);
                    if link_r.contains(p) {
                        return true;
                    }
                    if card_r.is_positive() {
                        if card_r.expand(12.0).contains(p) {
                            return true;
                        }
                        // Hover-bridge corridor spanning the small vertical gap between link and card
                        let bridge = Rect::from_min_max(
                            Pos2::new(
                                link_r.left().min(card_r.left()),
                                link_r.top().min(card_r.top()),
                            ),
                            Pos2::new(
                                link_r.right().max(card_r.right()),
                                link_r.bottom().max(card_r.bottom()),
                            ),
                        );
                        // Keep bridge tight vertically so unrelated areas aren't captured
                        let gap_y0 = link_r.bottom().min(card_r.bottom()) - 14.0;
                        let gap_y1 = link_r.top().max(card_r.top()) + 14.0;
                        let corridor = Rect::from_min_max(
                            Pos2::new(bridge.left(), gap_y0.min(gap_y1)),
                            Pos2::new(bridge.right(), gap_y0.max(gap_y1)),
                        );
                        if corridor.contains(p) {
                            return true;
                        }
                    }
                    false
                });

            if in_hover_zone {
                lp.last_active_time = now;
            } else {
                let away = now - lp.last_active_time;
                if away > 0.28 {
                    // Grace period expired cleanly
                    return;
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(45));
            }

            let act = self.draw_single_mini_viewer(ctx, pal, &mut lp, now, pointer_pos);
            if let Some(j) = act.jump_to {
                jump_req = Some(j);
            }
            if let Some(d) = act.dock_split {
                dock_split_req = Some(d);
            }
            if act.close || act.dock_split.is_some() {
                // closed or docked
            } else if act.promote_pin {
                lp.pinned = true;
                if self.pinned_link_previews.len() >= 4 {
                    self.pinned_link_previews.remove(0);
                }
                self.pinned_link_previews.push(lp);
            } else {
                self.link_hover_preview = Some(lp);
            }
        }

        if let Some((doc_id, pg, y_norm)) = dock_split_req
            && let Some(tab_idx) = self.tabs.iter().position(|t| t.doc_id == doc_id)
        {
            let mut sp = SplitPaneState::new(tab_idx, pg, None);
            sp.pending_scroll_target = Some((pg, y_norm.clamp(0.0, 1.0)));
            self.split_pane = Some(sp);
        }

        if let Some((doc_id, pg, y_norm)) = jump_req
            && let Some(tab_idx) = self.tabs.iter().position(|t| t.doc_id == doc_id)
        {
            self.active_tab = tab_idx;
            self.tabs[tab_idx].jump_to_target_with_history(pg, y_norm);
        }
    }

    fn draw_single_mini_viewer(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        lp: &mut MiniPdfViewer,
        now: f64,
        pointer_pos: Option<Pos2>,
    ) -> ViewerAction {
        let mut action = ViewerAction {
            close: false,
            promote_pin: false,
            unpin: false,
            jump_to: None,
            dock_split: None,
        };
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        // Guard against minimized / zero-sized viewport during OS window transitions
        if !screen.width().is_finite()
            || !screen.height().is_finite()
            || screen.width() < 120.0
            || screen.height() < 120.0
        {
            return action;
        }
        let ppp = ctx.pixels_per_point().clamp(0.5, 4.0);

        let (page_count, page_w, page_h): (usize, f32, f32) = self
            .tabs
            .iter()
            .find(|t| t.doc_id == lp.doc_id)
            .and_then(|t| t.meta.as_ref())
            .map(|m| {
                let sz = m
                    .page_sizes
                    .get(lp.page)
                    .copied()
                    .unwrap_or([612.0, 792.0]);
                (m.page_sizes.len(), sz[0].max(1.0), sz[1].max(1.0))
            })
            .unwrap_or((1, 612.0, 792.0));

        // 1) Zero-lag 1:1 cursor-locked move & stepless resize BEFORE submitting Area::fixed_pos!
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        if let Some(grab_off) = lp.dragging_move {
            if primary_down {
                if let Some(ptr) = pointer_pos {
                    lp.card_pos = Some(ptr - grab_off);
                }
                ctx.request_repaint();
            } else {
                lp.dragging_move = None;
            }
        }
        if let Some((edge, start_ptr, start_sz)) = lp.dragging_resize {
            if primary_down {
                if let Some(ptr) = pointer_pos {
                    let delta = ptr - start_ptr;
                    let max_w = (screen.width() - 32.0).clamp(270.0, 880.0);
                    let max_h = (screen.height() - 64.0).clamp(184.0, 720.0);
                    let next_w = if matches!(edge, ResizeEdge::Right | ResizeEdge::BottomRight) {
                        (start_sz.x + delta.x).clamp(270.0, max_w)
                    } else {
                        start_sz.x.clamp(270.0, max_w)
                    };
                    let next_h = if matches!(edge, ResizeEdge::Bottom | ResizeEdge::BottomRight) {
                        (start_sz.y + delta.y).clamp(184.0, max_h)
                    } else {
                        start_sz.y.clamp(184.0, max_h)
                    };
                    if (next_w - lp.card_size.x).abs() > 0.5
                        || (next_h - lp.card_size.y).abs() > 0.5
                    {
                        lp.card_size = Vec2::new(next_w.round(), next_h.round());
                        // Keep view_rect aspect-synchronized cleanly around current center while resizing
                        let vp_w = (lp.card_size.x - 12.0).max(120.0);
                        let vp_h = (lp.card_size.y - 40.0).max(80.0);
                        let vp_aspect = (vp_w / vp_h).clamp(0.4, 4.0);
                        let cx = (lp.view_rect.x0 + lp.view_rect.x1) * 0.5;
                        let cy = (lp.view_rect.y0 + lp.view_rect.y1) * 0.5;
                        let vw = lp.view_rect.width().clamp(0.14, 1.0);
                        let vh = ((vw * page_w) / (vp_aspect * page_h)).clamp(0.08, 1.0);
                        let x0 = (cx - vw * 0.5).clamp(0.0, (1.0 - vw).max(0.0));
                        let y0 = (cy - vh * 0.5).clamp(0.0, (1.0 - vh).max(0.0));
                        lp.view_rect = NormRect {
                            x0,
                            y0,
                            x1: (x0 + vw).min(1.0),
                            y1: (y0 + vh).min(1.0),
                        };
                        lp.last_motion_time = now;
                        lp.pending_rerender = true;
                    }
                }
                ctx.request_repaint();
            } else {
                lp.dragging_resize = None;
            }
        }

        // Compute clamped window position (initial placement sits neatly below or above the citation link)
        let card_w = lp.card_size.x.min((screen.width() - 24.0).max(260.0));
        let card_h = lp.card_size.y.min((screen.height() - 48.0).max(180.0));
        let default_pos = {
            let link_sr = lp.link_screen_rect;
            let top_min = TITLEBAR_HEIGHT + 8.0;
            let y = if link_sr.bottom() + card_h + 14.0 <= screen.bottom() {
                link_sr.bottom() + 6.0
            } else {
                (link_sr.top() - card_h - 6.0).max(top_min)
            };
            let x = (link_sr.center().x - card_w * 0.5)
                .clamp(12.0, (screen.right() - card_w - 12.0).max(12.0));
            Pos2::new(x.round(), y.round())
        };
        let raw_pos = lp.card_pos.unwrap_or(default_pos);
        let pos = Pos2::new(
            raw_pos
                .x
                .clamp(8.0, (screen.right() - card_w - 8.0).max(8.0))
                .round(),
            raw_pos
                .y
                .clamp(TITLEBAR_HEIGHT + 4.0, (screen.bottom() - card_h - 8.0).max(TITLEBAR_HEIGHT + 4.0))
                .round(),
        );
        lp.card_pos = Some(pos);

        let header_h = 30.0f32;
        let pad = 6.0f32;
        let vp_w = (card_w - pad * 2.0).max(120.0);
        let vp_h = (card_h - header_h - pad * 2.0 - 2.0).max(80.0);
        let vp_aspect = (vp_w / vp_h).clamp(0.4, 4.0);

        let paper_tone = self.settings.paper_tone;
        // Consistent Order::Foreground + movable(false) prevents egui Area drag conflicts & order-switch crashes
        let area_resp = egui::Area::new(Id::new(("tocoreader_mini_pdf", lp.id)))
            .order(Order::Foreground)
            .movable(false)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(
                        1.0,
                        if lp.pinned {
                            with_alpha_factor(pal.brand_accent, 0.58)
                        } else {
                            pal.dropdown_border
                        },
                    ))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(pad as i8))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(vp_w, card_h - pad * 2.0));
                        ui.set_max_size(Vec2::new(vp_w, card_h - pad * 2.0));
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                        // --- Compact Header Bar (drag to move, page step, zoom %, pin, jump, close) ---
                        let (hdr_r, _) =
                            ui.allocate_exact_size(Vec2::new(vp_w, header_h), Sense::hover());

                        // Right-side controls geometry (laid out right-to-left)
                        let mut rx = hdr_r.right() - 2.0;
                        let btn_sz = Vec2::splat(22.0);

                        // Close button
                        let close_r = Rect::from_center_size(
                            Pos2::new(rx - 11.0, hdr_r.center().y),
                            btn_sz,
                        );
                        rx -= 24.0;
                        // Jump button
                        let jump_r = Rect::from_center_size(
                            Pos2::new(rx - 11.0, hdr_r.center().y),
                            btn_sz,
                        );
                        rx -= 24.0;
                        // Dock to Right Split View button (§3.1 Step 2)
                        let split_r = Rect::from_center_size(
                            Pos2::new(rx - 11.0, hdr_r.center().y),
                            btn_sz,
                        );
                        rx -= 24.0;
                        // Pin button
                        let pin_r = Rect::from_center_size(
                            Pos2::new(rx - 11.0, hdr_r.center().y),
                            btn_sz,
                        );
                        rx -= 26.0;
                        // Zoom % reset badge (e.g. "100%" relative to column fit)
                        let col_w = (lp.column_x_bounds[1] - lp.column_x_bounds[0]).clamp(0.20, 0.96);
                        let rel_zoom_pct = ((col_w / lp.view_rect.width().max(0.05)) * 100.0)
                            .round()
                            .clamp(25.0, 600.0) as u32;
                        let zoom_lbl = format!("{rel_zoom_pct}%");
                        let zoom_w = 38.0f32;
                        let zoom_r = Rect::from_center_size(
                            Pos2::new(rx - zoom_w * 0.5, hdr_r.center().y),
                            Vec2::new(zoom_w, 20.0),
                        );
                        rx -= zoom_w + 6.0;

                        // Left-side page controls: [<] P. 17 [>]
                        let mut lx = hdr_r.left() + 4.0;
                        let prev_r = Rect::from_center_size(
                            Pos2::new(lx + 10.0, hdr_r.center().y),
                            Vec2::splat(20.0),
                        );
                        if page_count > 1 {
                            lx += 22.0;
                        }
                        let pg_lbl = format!("P. {}", lp.page + 1);
                        let pg_tw = ui
                            .painter()
                            .layout_no_wrap(pg_lbl.clone(), tabular_caption(), pal.ink_primary)
                            .size()
                            .x;
                        let pg_r = Rect::from_min_size(
                            Pos2::new(lx, hdr_r.top() + 4.0),
                            Vec2::new(pg_tw + 8.0, 22.0),
                        );
                        lx += pg_r.width();
                        let next_r = Rect::from_center_size(
                            Pos2::new(lx + 10.0, hdr_r.center().y),
                            Vec2::splat(20.0),
                        );
                        if page_count > 1 {
                            lx += 22.0;
                        }

                        // Middle draggable header strip
                        if rx > lx + 8.0 {
                            let drag_r = Rect::from_min_max(
                                Pos2::new(lx, hdr_r.top()),
                                Pos2::new(rx, hdr_r.bottom()),
                            );
                            let drag_resp = ui
                                .interact(
                                    drag_r,
                                    Id::new(("mini_pdf_drag", lp.id)),
                                    Sense::drag(),
                                )
                                .on_hover_cursor(CursorIcon::Grab);
                            if drag_resp.drag_started_by(PointerButton::Primary)
                                && let Some(ptr) = ui.input(|i| i.pointer.latest_pos())
                            {
                                lp.dragging_move = Some(ptr - pos);
                                if !lp.pinned {
                                    action.promote_pin = true;
                                }
                                ui.ctx().request_repaint();
                            }
                        }

                        // Render left page controls
                        let paint_mini_btn = |ui: &mut Ui,
                                              id_tag: &str,
                                              r: Rect,
                                              ico: Icon,
                                              active: bool,
                                              enabled: bool,
                                              tip: &str|
                         -> bool {
                            let resp = ui
                                .interact(
                                    r,
                                    Id::new(("mini_btn", lp.id, id_tag)),
                                    if enabled { Sense::click() } else { Sense::hover() },
                                )
                                .on_hover_text(tip);
                            let resp = if enabled {
                                resp.on_hover_cursor(CursorIcon::PointingHand)
                            } else {
                                resp
                            };
                            let p = ui.painter();
                            if active {
                                p.rect_filled(r, MICRO_RADIUS, pal.brand_accent_soft);
                            } else if enabled && resp.hovered() {
                                p.rect_filled(r, MICRO_RADIUS, pal.hover_gray);
                            }
                            let col = if !enabled {
                                with_alpha_factor(pal.ink_muted, 0.45)
                            } else if active {
                                pal.accent_ink
                            } else if resp.hovered() {
                                pal.ink_primary
                            } else {
                                pal.ink_secondary
                            };
                            paint_icon_animated(
                                p,
                                Rect::from_center_size(r.center(), Vec2::splat(12.5)),
                                Id::new(("mini_btn_ico", lp.id, id_tag)),
                                ico,
                                IconVisualState {
                                    active,
                                    hovered: enabled && resp.hovered(),
                                    down: enabled && resp.is_pointer_button_down_on(),
                                    value: None,
                                },
                                col,
                            );
                            enabled && resp.clicked()
                        };

                        if page_count > 1
                            && paint_mini_btn(
                                ui,
                                "prev",
                                prev_r,
                                Icon::Prev,
                                false,
                                lp.page > 0,
                                if is_en { "Previous page" } else { "上一页" },
                            )
                        {
                            lp.page -= 1;
                            lp.rendered_rect = None;
                            lp.pending_rerender = true;
                            lp.last_req_key = None;
                        }

                        let pg_resp = ui
                            .interact(pg_r, Id::new(("mini_pg", lp.id)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if is_en {
                                "Jump to this location"
                            } else {
                                "跳转至此处"
                            });
                        if pg_resp.hovered() {
                            ui.painter().rect_filled(pg_r, MICRO_RADIUS, pal.hover_gray);
                        }
                        ui.painter().text(
                            pg_r.center(),
                            Align2::CENTER_CENTER,
                            pg_lbl,
                            tabular_caption(),
                            pal.ink_primary,
                        );
                        if pg_resp.clicked() {
                            let cy = ((lp.view_rect.y0 + lp.view_rect.y1) * 0.5).clamp(0.0, 1.0);
                            action.jump_to = Some((lp.doc_id, lp.page, cy));
                            if !lp.pinned {
                                action.close = true;
                            }
                        }

                        if page_count > 1
                            && paint_mini_btn(
                                ui,
                                "next",
                                next_r,
                                Icon::Next,
                                false,
                                lp.page + 1 < page_count,
                                if is_en { "Next page" } else { "下一页" },
                            )
                        {
                            lp.page += 1;
                            lp.rendered_rect = None;
                            lp.pending_rerender = true;
                            lp.last_req_key = None;
                        }

                        // Zoom % pill (click to reset back to smart column framing centered on citation)
                        let zresp = ui
                            .interact(zoom_r, Id::new(("mini_zoom_rst", lp.id)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if is_en {
                                "Ctrl+Scroll to zoom · Click to recenter"
                            } else {
                                "Ctrl+滚轮无极缩放 · 点击复位居中"
                            });
                        if zresp.hovered() {
                            ui.painter().rect_filled(zoom_r, MICRO_RADIUS, pal.hover_gray);
                        }
                        ui.painter().text(
                            zoom_r.center(),
                            Align2::CENTER_CENTER,
                            zoom_lbl,
                            tabular_caption(),
                            if zresp.hovered() {
                                pal.ink_primary
                            } else {
                                pal.ink_muted
                            },
                        );
                        if zresp.clicked() {
                            lp.page = lp.initial_page;
                            lp.needs_auto_frame = true;
                            lp.pending_rerender = true;
                            lp.last_req_key = None;
                        }

                        // Pin / Unpin button
                        if paint_mini_btn(
                            ui,
                            "pin",
                            pin_r,
                            Icon::pin_state(lp.pinned),
                            lp.pinned,
                            true,
                            if lp.pinned {
                                if is_en { "Unpin" } else { "取消钉住" }
                            } else if is_en {
                                "Pin window for comparison"
                            } else {
                                "钉住窗口对照查看"
                            },
                        ) {
                            if lp.pinned {
                                action.unpin = true;
                            } else {
                                action.promote_pin = true;
                            }
                        }

                        // Dock to Right Split View button
                        if paint_mini_btn(
                            ui,
                            "dock_split",
                            split_r,
                            Icon::SplitView,
                            false,
                            true,
                            if is_en {
                                "Dock to right split view"
                            } else {
                                "固定到右侧分屏对照"
                            },
                        ) {
                            let cy = if lp.page == lp.initial_page {
                                lp.focus_y_norm
                            } else {
                                ((lp.view_rect.y0 + lp.view_rect.y1) * 0.5).clamp(0.0, 1.0)
                            };
                            action.dock_split = Some((lp.doc_id, lp.page, cy));
                        }

                        // Jump button
                        if paint_mini_btn(
                            ui,
                            "jump",
                            jump_r,
                            Icon::JumpToPage,
                            false,
                            true,
                            if is_en { "Jump to page" } else { "跳转到原位置" },
                        ) {
                            let cy = if lp.page == lp.initial_page {
                                lp.focus_y_norm
                            } else {
                                ((lp.view_rect.y0 + lp.view_rect.y1) * 0.5).clamp(0.0, 1.0)
                            };
                            action.jump_to = Some((lp.doc_id, lp.page, cy));
                            if !lp.pinned {
                                action.close = true;
                            }
                        }

                        // Close button
                        if paint_mini_btn(
                            ui,
                            "close",
                            close_r,
                            Icon::Close,
                            false,
                            true,
                            if is_en { "Close" } else { "关闭" },
                        ) {
                            action.close = true;
                        }

                        // --- Interactive PDF Viewport ---
                        let (vp_rect, vp_resp) = ui.allocate_exact_size(
                            Vec2::new(vp_w, vp_h),
                            Sense::click_and_drag(),
                        );
                        let paper_bg = page_paper_fill(paper_tone);
                        let p = ui.painter();
                        p.rect_filled(vp_rect, CONTROL_RADIUS, paper_bg);

                        // Paint live-projected high-DPI texture (instant 60fps feedback while panning/zooming!)
                        if let Some((ref tex, _)) = lp.texture
                            && let Some(rr) = lp.rendered_rect
                        {
                            let vr = lp.view_rect;
                            let vw = vr.width().max(1e-4);
                            let vh = vr.height().max(1e-4);
                            let sx0 = vp_rect.left() + ((rr.x0 - vr.x0) / vw) * vp_rect.width();
                            let sy0 = vp_rect.top() + ((rr.y0 - vr.y0) / vh) * vp_rect.height();
                            let sx1 = vp_rect.left() + ((rr.x1 - vr.x0) / vw) * vp_rect.width();
                            let sy1 = vp_rect.top() + ((rr.y1 - vr.y0) / vh) * vp_rect.height();
                            let dst = Rect::from_min_max(Pos2::new(sx0, sy0), Pos2::new(sx1, sy1));
                            p.with_clip_rect(vp_rect).image(
                                tex.id(),
                                dst,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            // Subtle quiet loading placeholder while first HiDPI crop renders (~25ms)
                            p.text(
                                vp_rect.center(),
                                Align2::CENTER_CENTER,
                                if is_en { "Loading…" } else { "正在加载…" },
                                caption(),
                                pal.ink_muted,
                            );
                        }

                        // Subtle target citation indicator pill + exact excerpt highlight box on initial target page
                        if lp.page == lp.initial_page && !lp.needs_auto_frame {
                            let vr = lp.view_rect;
                            let vw = vr.width().max(1e-4);
                            let vh = vr.height().max(1e-4);
                            if let Some(hr) = lp.highlight_rect
                                && hr.width() > 0.002
                                && hr.height() > 0.002
                            {
                                let hx0 = vp_rect.left() + ((hr.x0 - vr.x0) / vw) * vp_rect.width();
                                let hy0 = vp_rect.top() + ((hr.y0 - vr.y0) / vh) * vp_rect.height();
                                let hx1 = vp_rect.left() + ((hr.x1 - vr.x0) / vw) * vp_rect.width();
                                let hy1 = vp_rect.top() + ((hr.y1 - vr.y0) / vh) * vp_rect.height();
                                let box_r = Rect::from_min_max(
                                    Pos2::new(hx0 - 2.0, hy0 - 2.0),
                                    Pos2::new(hx1 + 2.0, hy1 + 2.0),
                                );
                                let cp = p.with_clip_rect(vp_rect);
                                cp.rect_filled(
                                    box_r,
                                    MICRO_RADIUS,
                                    with_alpha_factor(pal.brand_accent, 0.14),
                                );
                                cp.rect_stroke(
                                    box_r,
                                    MICRO_RADIUS,
                                    Stroke::new(1.2, with_alpha_factor(pal.brand_accent, 0.72)),
                                    StrokeKind::Outside,
                                );
                            }
                            let anchor_y = lp.focus_y_norm + 0.008;
                            if anchor_y >= vr.y0 && anchor_y <= vr.y1 {
                                let rel_y = (anchor_y - vr.y0) / vh;
                                let sy = vp_rect.top() + rel_y * vp_rect.height();
                                let marker = Rect::from_center_size(
                                    Pos2::new(vp_rect.left() + 4.0, sy),
                                    Vec2::new(2.5, 16.0),
                                );
                                p.with_clip_rect(vp_rect).rect_filled(
                                    marker,
                                    MICRO_RADIUS,
                                    with_alpha_factor(pal.brand_accent, 0.80),
                                );
                            }
                        }

                        p.rect_stroke(
                            vp_rect,
                            CONTROL_RADIUS,
                            Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair),
                            StrokeKind::Inside,
                        );

                        // Viewport pointer interactions: Drag-to-pan + Double-click recenter + Wheel scroll + Ctrl+Wheel stepless zoom
                        if vp_resp.hovered() {
                            ui.ctx().set_cursor_icon(if lp.panning_start.is_some() {
                                CursorIcon::Grabbing
                            } else {
                                CursorIcon::Grab
                            });
                        }
                        if vp_resp.double_clicked() {
                            lp.page = lp.initial_page;
                            lp.needs_auto_frame = true;
                            lp.pending_rerender = true;
                            lp.last_req_key = None;
                        }
                        if vp_resp.drag_started_by(PointerButton::Primary)
                            && let Some(ptr) = ui.input(|i| i.pointer.latest_pos())
                        {
                            lp.panning_start = Some((ptr, lp.view_rect));
                            ui.ctx().request_repaint();
                        }
                        if let Some((start_ptr, start_vr)) = lp.panning_start {
                            if primary_down {
                                if let Some(ptr) = pointer_pos {
                                    let d = ptr - start_ptr;
                                    let dx = -(d.x / vp_rect.width().max(1.0)) * start_vr.width();
                                    let dy = -(d.y / vp_rect.height().max(1.0)) * start_vr.height();
                                    let vw = start_vr.width();
                                    let vh = start_vr.height();
                                    let nx0 = (start_vr.x0 + dx).clamp(0.0, (1.0 - vw).max(0.0));
                                    let ny0 = (start_vr.y0 + dy).clamp(0.0, (1.0 - vh).max(0.0));
                                    lp.view_rect = NormRect {
                                        x0: nx0,
                                        y0: ny0,
                                        x1: (nx0 + vw).min(1.0),
                                        y1: (ny0 + vh).min(1.0),
                                    };
                                    lp.last_motion_time = now;
                                    lp.pending_rerender = true;
                                }
                                ui.ctx().request_repaint();
                            } else {
                                lp.panning_start = None;
                            }
                        }

                        // Raw wheel handling strictly inside viewport (stepless zoom with Ctrl, smooth scroll without Ctrl)
                        if pointer_pos.is_some_and(|pt| vp_rect.contains(pt)) {
                            let cur_pt = pointer_pos.unwrap();
                            let mut scroll_delta = Vec2::ZERO;
                            let mut zoom_delta = 0.0f32;
                            ui.ctx().input(|i| {
                                for ev in &i.events {
                                    if let Event::MouseWheel {
                                        unit,
                                        delta,
                                        modifiers,
                                        ..
                                    } = ev
                                    {
                                        let mult = match unit {
                                            MouseWheelUnit::Point => 1.0,
                                            MouseWheelUnit::Line => 36.0,
                                            MouseWheelUnit::Page => vp_rect.height() * 0.75,
                                        };
                                        if modifiers.ctrl || modifiers.command {
                                            zoom_delta += delta.y * mult;
                                        } else {
                                            let mut d = *delta * mult;
                                            if modifiers.shift {
                                                d = Vec2::new(d.x + d.y, 0.0);
                                            }
                                            scroll_delta += d;
                                        }
                                    }
                                }
                            });
                            if zoom_delta.abs() > 0.01 {
                                let factor = (1.0 + zoom_delta * 0.0024).clamp(0.72, 1.38);
                                let rel_x = ((cur_pt.x - vp_rect.left()) / vp_rect.width().max(1.0))
                                    .clamp(0.0, 1.0);
                                let rel_y = ((cur_pt.y - vp_rect.top()) / vp_rect.height().max(1.0))
                                    .clamp(0.0, 1.0);
                                let ax = lp.view_rect.x0 + rel_x * lp.view_rect.width();
                                let ay = lp.view_rect.y0 + rel_y * lp.view_rect.height();
                                let new_w = (lp.view_rect.width() / factor).clamp(0.14, 1.0);
                                let new_h = ((new_w * page_w) / (vp_aspect * page_h)).clamp(0.08, 1.0);
                                let final_w = ((new_h * vp_aspect * page_h) / page_w)
                                    .min(1.0)
                                    .max(0.14);
                                let nx0 = (ax - rel_x * final_w).clamp(0.0, (1.0 - final_w).max(0.0));
                                let ny0 = (ay - rel_y * new_h).clamp(0.0, (1.0 - new_h).max(0.0));
                                lp.view_rect = NormRect {
                                    x0: nx0,
                                    y0: ny0,
                                    x1: (nx0 + final_w).min(1.0),
                                    y1: (ny0 + new_h).min(1.0),
                                };
                                lp.needs_auto_frame = false;
                                lp.last_motion_time = now;
                                lp.pending_rerender = true;
                                ui.ctx().request_repaint();
                            } else if scroll_delta != Vec2::ZERO {
                                let vw = lp.view_rect.width();
                                let vh = lp.view_rect.height();
                                let dx = -(scroll_delta.x / vp_rect.width().max(1.0)) * vw;
                                let dy = -(scroll_delta.y / vp_rect.height().max(1.0)) * vh;
                                let nx0 = (lp.view_rect.x0 + dx).clamp(0.0, (1.0 - vw).max(0.0));
                                let ny0 = (lp.view_rect.y0 + dy).clamp(0.0, (1.0 - vh).max(0.0));
                                lp.view_rect = NormRect {
                                    x0: nx0,
                                    y0: ny0,
                                    x1: (nx0 + vw).min(1.0),
                                    y1: (ny0 + vh).min(1.0),
                                };
                                lp.needs_auto_frame = false;
                                lp.last_motion_time = now;
                                lp.pending_rerender = true;
                                ui.ctx().request_repaint();
                            }
                        }

                        // --- Stepless Resize Handles (Bottom-Right corner + Right edge + Bottom edge) ---
                        let card_outer = Rect::from_min_size(pos, Vec2::new(card_w, card_h));
                        let corner_r = Rect::from_min_max(
                            Pos2::new(card_outer.right() - 16.0, card_outer.bottom() - 16.0),
                            card_outer.max,
                        );
                        let right_edge_r = Rect::from_min_max(
                            Pos2::new(card_outer.right() - 6.0, card_outer.top() + header_h),
                            Pos2::new(card_outer.right(), card_outer.bottom() - 16.0),
                        );
                        let bottom_edge_r = Rect::from_min_max(
                            Pos2::new(card_outer.left() + 12.0, card_outer.bottom() - 6.0),
                            Pos2::new(card_outer.right() - 16.0, card_outer.bottom()),
                        );

                        let c_resp = ui
                            .interact(corner_r, Id::new(("mini_rs_br", lp.id)), Sense::drag())
                            .on_hover_cursor(CursorIcon::ResizeNwSe);
                        let r_resp = ui
                            .interact(right_edge_r, Id::new(("mini_rs_r", lp.id)), Sense::drag())
                            .on_hover_cursor(CursorIcon::ResizeHorizontal);
                        let b_resp = ui
                            .interact(bottom_edge_r, Id::new(("mini_rs_b", lp.id)), Sense::drag())
                            .on_hover_cursor(CursorIcon::ResizeVertical);

                        // Subtle tactile corner grip cue (2 hairline diagonal ticks)
                        let grip_alpha = if c_resp.hovered() || lp.dragging_resize.is_some() {
                            0.70
                        } else {
                            0.28
                        };
                        let grip_col = with_alpha_factor(pal.ink_muted, grip_alpha);
                        let gp = ui.painter();
                        gp.line_segment(
                            [
                                Pos2::new(card_outer.right() - 11.0, card_outer.bottom() - 4.0),
                                Pos2::new(card_outer.right() - 4.0, card_outer.bottom() - 11.0),
                            ],
                            Stroke::new(1.0, grip_col),
                        );
                        gp.line_segment(
                            [
                                Pos2::new(card_outer.right() - 7.5, card_outer.bottom() - 4.0),
                                Pos2::new(card_outer.right() - 4.0, card_outer.bottom() - 7.5),
                            ],
                            Stroke::new(1.0, grip_col),
                        );

                        let start_resize = if c_resp.drag_started_by(PointerButton::Primary) {
                            Some(ResizeEdge::BottomRight)
                        } else if r_resp.drag_started_by(PointerButton::Primary) {
                            Some(ResizeEdge::Right)
                        } else if b_resp.drag_started_by(PointerButton::Primary) {
                            Some(ResizeEdge::Bottom)
                        } else {
                            None
                        };
                        if let Some(edge) = start_resize
                            && let Some(ptr) = ui.input(|i| i.pointer.latest_pos())
                        {
                            lp.dragging_resize = Some((edge, ptr, lp.card_size));
                            if !lp.pinned {
                                action.promote_pin = true;
                            }
                            ui.ctx().request_repaint();
                        }
                    });
            });
        lp.last_rendered_rect = area_resp.response.rect;

        // 2) Dispatch crisp 1:1 HiDPI render when first opened or 65ms after pan/zoom/resize settles
        //    (avoid flooding GPU texture uploads while actively dragging resize or pan!)
        let settled = (now - lp.last_motion_time) >= 0.065;
        let out_of_cached_bounds = !lp.is_interacting()
            && lp.rendered_rect.is_some_and(|rr| {
                lp.view_rect.x0 < rr.x0 - 0.02
                    || lp.view_rect.y0 < rr.y0 - 0.02
                    || lp.view_rect.x1 > rr.x1 + 0.02
                    || lp.view_rect.y1 > rr.y1 + 0.02
            });
        if lp.pending_rerender
            && (lp.needs_auto_frame || (!lp.is_interacting() && settled) || out_of_cached_bounds)
        {
            let target_px_w = ((vp_w * ppp).ceil() as u16).clamp(160, 1600);
            let target_px_h = ((vp_h * ppp).ceil() as u16).clamp(100, 1200);
            let custom_rect = if lp.needs_auto_frame {
                None
            } else {
                Some(lp.view_rect)
            };
            let key = (
                lp.page,
                (lp.view_rect.x0 * 1000.0).round() as u32,
                (lp.view_rect.y0 * 1000.0).round() as u32,
                (lp.view_rect.x1 * 1000.0).round() as u32,
                (lp.view_rect.y1 * 1000.0).round() as u32,
                target_px_w,
                target_px_h,
                paper_tone,
            );
            if lp.last_req_key != Some(key) {
                lp.last_req_key = Some(key);
                self.engine.send(EngineCommand::RenderLinkPreview {
                    doc_id: lp.doc_id,
                    preview_id: lp.id,
                    page: lp.page,
                    custom_rect,
                    x_norm: lp.initial_x_norm,
                    y_norm: lp.initial_y_norm,
                    hint_text: lp.hint_text.clone(),
                    viewport_aspect: vp_aspect,
                    target_px_w,
                    target_px_h,
                    paper_tone,
                });
            }
        } else if lp.pending_rerender {
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
        }

        action
    }
}
