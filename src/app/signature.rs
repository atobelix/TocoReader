//! Transparent Handwritten & Cutout-Image Electronic Signature Studio.
//!
//! Strictly adheres to TocoReader's `theme.rs` tokens (`MODAL_RADIUS`, `POPOVER_ITEM_RADIUS`,
//! `CONTROL_RADIUS`, `PILL_RADIUS`, `0.75px line_hair`). Uses serene low-glare dark drafting
//! surfaces in Dark mode (never blinding white slabs), crisp ink swatches with visible contrast
//! rings, smooth vector ink drawing, white-background PNG auto-cutout, and instant click-to-place.

use super::*;
use crate::settings::SavedSignature;

pub(super) const SIG_INK_SWATCHES: [([u8; 3], &str, &str); 3] = [
    ([20, 20, 20], "墨黑", "Ink Black"),
    ([24, 58, 122], "钢笔蓝", "Fountain Blue"),
    ([178, 42, 42], "印泥红", "Seal Red"),
];

/// Remove white / light paper background from a scanned signature PNG, turning dark strokes
/// into smooth anti-aliased alpha tinted with `ink_rgb` (zero harsh jagged cutout edges).
pub(crate) fn cutout_white_bg_signature(rgba: &mut [u8], ink_rgb: [u8; 3]) {
    for px in rgba.chunks_exact_mut(4) {
        let orig_a = px[3] as f32 / 255.0;
        let luma = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
        let ink_strength = ((0.86 - luma) / (0.86 - 0.45)).clamp(0.0, 1.0);
        let smooth = ink_strength * ink_strength * (3.0 - 2.0 * ink_strength);
        let alpha = (smooth * orig_a * 255.0).round().clamp(0.0, 255.0) as u8;
        px[0] = ink_rgb[0];
        px[1] = ink_rgb[1];
        px[2] = ink_rgb[2];
        px[3] = alpha;
    }
}

/// Normalize raw pad strokes to tight `[0.04..0.96]` bounds and compute natural aspect ratio.
fn normalize_strokes(raw: &[Vec<[f32; 2]>], pad_aspect: f32) -> (Vec<Vec<[f32; 2]>>, f32) {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for s in raw {
        for &[x, y] in s {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    if !min_x.is_finite() {
        return (Vec::new(), pad_aspect);
    }
    let dx = (max_x - min_x).max(0.04);
    let dy = (max_y - min_y).max(0.04);
    let aspect = ((dx * pad_aspect) / dy).clamp(1.1, 5.0);
    let norm = raw
        .iter()
        .filter(|s| s.len() >= 2)
        .map(|s| {
            s.iter()
                .map(|&[x, y]| {
                    let nx = 0.04 + ((x - min_x) / dx) * 0.92;
                    let ny = 0.04 + ((y - min_y) / dy) * 0.92;
                    [nx.clamp(0.0, 1.0), ny.clamp(0.0, 1.0)]
                })
                .collect()
        })
        .collect();
    (norm, aspect)
}

/// Gentle Chaikin corner-cutting smoothing so mouse-drawn handwritten strokes look fluid & natural.
fn smooth_stroke(pts: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * 2);
    out.push(pts[0]);
    for w in pts.windows(2) {
        let [x0, y0] = w[0];
        let [x1, y1] = w[1];
        out.push([x0 * 0.75 + x1 * 0.25, y0 * 0.75 + y1 * 0.25]);
        out.push([x0 * 0.25 + x1 * 0.75, y0 * 0.25 + y1 * 0.75]);
    }
    out.push(*pts.last().unwrap());
    out
}

impl TocoReaderApp {
    pub(super) fn open_signature_modal(&mut self) {
        self.signature_modal_open = true;
        self.sig_replay_start = None;
        self.toolbar_dropdown = None;
        self.context_menu = None;
    }

    pub(super) fn show_signature_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.signature_modal_open {
            return;
        }
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let screen = ctx.content_rect();

        // Backdrop
        egui::Area::new(Id::new("sig_modal_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    self.signature_modal_open = false;
                }
            });

        let modal_w = 504.0f32.min((screen.width() - 36.0).max(340.0));
        let has_saved = !self.settings.saved_signatures.is_empty();
        let modal_h = if has_saved { 430.0 } else { 334.0 };
        let pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - modal_h * 0.5).round(),
        );

        // Serene drafting surface matching Light/Dark palette (zero blinding white slab in Dark mode!)
        let surface_bg = if pal.dark {
            Color32::from_gray(30)
        } else {
            Color32::from_rgb(252, 252, 251)
        };
        let guide_line_col = if pal.dark {
            Color32::from_white_alpha(18)
        } else {
            Color32::from_black_alpha(16)
        };

        let mut close = false;
        let mut pick_sig: Option<SavedSignature> = None;
        let mut delete_sig_id: Option<String> = None;
        let mut save_and_place_pad = false;
        let mut import_image_sig = false;

        let saved_snapshot = self.settings.saved_signatures.clone();

        egui::Area::new(Id::new("sig_studio_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(0.75, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        let iw = modal_w - 48.0;
                        ui.set_width(iw);
                        ui.spacing_mut().item_spacing.y = 12.0;

                        // 1) Header
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t.tool_signature)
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
                                    close = true;
                                }
                            });
                        });

                        // 2) Saved signatures shelf (click any card to arm & place immediately)
                        if !saved_snapshot.is_empty() {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                ui.label(
                                    RichText::new(if is_en {
                                        "Saved Signatures"
                                    } else {
                                        "签名库"
                                    })
                                    .font(caption())
                                    .color(pal.ink_muted),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                    for (idx, sig) in saved_snapshot.iter().enumerate() {
                                        let card_w = ((iw - 16.0) / 3.0).clamp(112.0, 148.0);
                                        let card_h = 56.0;
                                        let (cr, resp) = ui.allocate_exact_size(
                                            Vec2::new(card_w, card_h),
                                            Sense::click(),
                                        );
                                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                        let active = self
                                            .active_signature
                                            .as_ref()
                                            .is_some_and(|a| a.id == sig.id);
                                        let hov = ui.ctx().animate_bool_with_time(
                                            Id::new(("saved_sig_hov", idx)),
                                            resp.hovered(),
                                            0.10,
                                        );
                                        let p = ui.painter();
                                        if active {
                                            p.rect_filled(cr, CONTROL_RADIUS, pal.hover_gray);
                                            p.rect_stroke(
                                                cr,
                                                CONTROL_RADIUS,
                                                Stroke::new(
                                                    1.15,
                                                    with_alpha_factor(pal.brand_accent, 0.72),
                                                ),
                                                StrokeKind::Inside,
                                            );
                                        } else if hov > 0.01 {
                                            p.rect_filled(
                                                cr,
                                                CONTROL_RADIUS,
                                                with_alpha_factor(pal.hover_gray, hov),
                                            );
                                        }

                                        let inner = cr.shrink(9.0);
                                        if let Some(ref img_name) = sig.image_asset {
                                            if let Some((tex, [tw, th])) = self
                                                .ensure_note_image_texture(ui.ctx(), None, img_name)
                                            {
                                                let sc = (inner.width() / tw.max(1) as f32)
                                                    .min(inner.height() / th.max(1) as f32);
                                                let dst = Rect::from_center_size(
                                                    inner.center(),
                                                    Vec2::new(tw as f32 * sc, th as f32 * sc),
                                                );
                                                let tint = if pal.dark {
                                                    display_signature_ink(sig.ink_rgb, true)
                                                } else {
                                                    Color32::WHITE
                                                };
                                                ui.painter().image(
                                                    tex.id(),
                                                    dst,
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    tint,
                                                );
                                            }
                                        } else {
                                            let ink = display_signature_ink(sig.ink_rgb, pal.dark);
                                            for st in &sig.strokes {
                                                if st.len() < 2 {
                                                    continue;
                                                }
                                                let pts: Vec<Pos2> = st
                                                    .iter()
                                                    .map(|&[x, y]| {
                                                        Pos2::new(
                                                            inner.left() + x * inner.width(),
                                                            inner.top() + y * inner.height(),
                                                        )
                                                    })
                                                    .collect();
                                                ui.painter().line(pts, Stroke::new(1.5, ink));
                                            }
                                        }

                                        let del_r = Rect::from_center_size(
                                            Pos2::new(cr.right() - 10.0, cr.top() + 10.0),
                                            Vec2::splat(16.0),
                                        );
                                        let del_resp = ui
                                            .interact(
                                                del_r,
                                                Id::new(("del_saved_sig", idx)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if resp.hovered() || del_resp.hovered() {
                                            ui.painter().circle_filled(
                                                del_r.center(),
                                                7.5,
                                                if pal.dark {
                                                    Color32::from_white_alpha(28)
                                                } else {
                                                    Color32::from_black_alpha(32)
                                                },
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                Rect::from_center_size(del_r.center(), Vec2::splat(9.0)),
                                                Icon::Close,
                                                pal.ink_primary,
                                            );
                                        }
                                        if del_resp.clicked() {
                                            delete_sig_id = Some(sig.id.clone());
                                        } else if resp.clicked() {
                                            pick_sig = Some(sig.clone());
                                        }
                                    }
                                });
                            });

                            // Ultra-subtle 0.75px hairline divider
                            let (dr, _) =
                                ui.allocate_exact_size(Vec2::new(iw, 1.0), Sense::hover());
                            let y = dr.center().y.round() + 0.5;
                            ui.painter().line_segment(
                                [Pos2::new(dr.left(), y), Pos2::new(dr.right(), y)],
                                Stroke::new(0.75, pal.line_hair),
                            );
                        }

                        // 3) Drafting controls: ink color dots (with clear contrast ring in Dark mode) + compact actions
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for (rgb, zh, en) in SIG_INK_SWATCHES {
                                let active = self.sig_ink_rgb == rgb;
                                let (sr, resp) =
                                    ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                                let resp = resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(if is_en { en } else { zh });
                                let dot_col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                let ring_col = if pal.dark {
                                    display_signature_ink(rgb, true)
                                } else {
                                    dot_col
                                };
                                if active {
                                    ui.painter().circle_stroke(
                                        sr.center(),
                                        10.0,
                                        Stroke::new(1.5, ring_col),
                                    );
                                }
                                ui.painter().circle_filled(sr.center(), 6.8, dot_col);
                                // Subtle visibility rim for Ink Black swatch on dark modal surface
                                if pal.dark && rgb[0] < 40 && rgb[2] < 40 {
                                    ui.painter().circle_stroke(
                                        sr.center(),
                                        6.8,
                                        Stroke::new(0.9, Color32::from_white_alpha(86)),
                                    );
                                }
                                if resp.clicked() {
                                    self.sig_ink_rgb = rgb;
                                }
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let clear_lbl = if is_en { "Clear" } else { "重写" };
                                if sig_toolbar_chip(
                                    ui,
                                    pal,
                                    clear_lbl,
                                    !self.sig_pad_strokes.is_empty(),
                                    "",
                                ) {
                                    self.sig_pad_strokes.clear();
                                    self.sig_pad_redo.clear();
                                    self.sig_active_stroke.clear();
                                    self.sig_replay_start = None;
                                }
                                let imp_lbl = if is_en { "Import PNG" } else { "导入图片" };
                                let imp_tip = if is_en {
                                    "Import a white-background PNG signature and automatically remove background"
                                } else {
                                    "导入白底签名 PNG，自动抠除背景为透明墨迹"
                                };
                                if sig_toolbar_chip(ui, pal, imp_lbl, true, imp_tip) {
                                    import_image_sig = true;
                                }
                                let replay_lbl = if is_en { "Replay" } else { "回放" };
                                if sig_toolbar_chip(
                                    ui,
                                    pal,
                                    replay_lbl,
                                    !self.sig_pad_strokes.is_empty(),
                                    "",
                                ) {
                                    self.sig_replay_start = Some(ui.input(|i| i.time));
                                    ui.ctx().request_repaint();
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Redo,
                                    Vec2::splat(26.0),
                                    13.5,
                                    false,
                                    !self.sig_pad_redo.is_empty(),
                                    if is_en { "Redo (Ctrl+Y)" } else { "重做 (Ctrl+Y)" },
                                )
                                .clicked()
                                    && let Some(st) = self.sig_pad_redo.pop()
                                {
                                    self.sig_pad_strokes.push(st);
                                    self.sig_replay_start = None;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Undo,
                                    Vec2::splat(26.0),
                                    13.5,
                                    false,
                                    !self.sig_pad_strokes.is_empty(),
                                    if is_en { "Undo (Ctrl+Z)" } else { "撤回 (Ctrl+Z)" },
                                )
                                .clicked()
                                    && let Some(st) = self.sig_pad_strokes.pop()
                                {
                                    self.sig_pad_redo.push(st);
                                    self.sig_replay_start = None;
                                }
                            });
                        });

                        // 4) Serene low-glare handwritten signing pad
                        let pad_h = 148.0;
                        let (pad_r, pad_resp) =
                            ui.allocate_exact_size(Vec2::new(iw, pad_h), Sense::click_and_drag());
                        let p = ui.painter();
                        p.rect_filled(pad_r, POPOVER_ITEM_RADIUS, surface_bg);
                        p.rect_stroke(
                            pad_r,
                            POPOVER_ITEM_RADIUS,
                            Stroke::new(0.75, pal.line_hair),
                            StrokeKind::Inside,
                        );
                        // Delicate signing baseline
                        let base_y = pad_r.bottom() - 32.0;
                        p.line_segment(
                            [
                                Pos2::new(pad_r.left() + 24.0, base_y),
                                Pos2::new(pad_r.right() - 24.0, base_y),
                            ],
                            Stroke::new(0.75, guide_line_col),
                        );
                        if self.sig_pad_strokes.is_empty() && self.sig_active_stroke.is_empty() {
                            p.text(
                                Pos2::new(pad_r.center().x, pad_r.center().y - 6.0),
                                Align2::CENTER_CENTER,
                                if is_en {
                                    "Sign smoothly with mouse or stylus"
                                } else {
                                    "在此处手写签名"
                                },
                                caption(),
                                pal.ink_muted,
                            );
                        }

                        if pad_resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                        }
                        if pad_resp.drag_started_by(PointerButton::Primary)
                            && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
                        {
                            let nx =
                                ((pos.x - pad_r.left()) / pad_r.width().max(1.0)).clamp(0.0, 1.0);
                            let ny =
                                ((pos.y - pad_r.top()) / pad_r.height().max(1.0)).clamp(0.0, 1.0);
                            self.sig_active_stroke = vec![[nx, ny]];
                            self.sig_replay_start = None;
                            ui.ctx().request_repaint();
                        } else if pad_resp.dragged_by(PointerButton::Primary)
                            && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
                        {
                            let nx =
                                ((pos.x - pad_r.left()) / pad_r.width().max(1.0)).clamp(0.0, 1.0);
                            let ny =
                                ((pos.y - pad_r.top()) / pad_r.height().max(1.0)).clamp(0.0, 1.0);
                            let push = self.sig_active_stroke.last().is_none_or(|last| {
                                let dx = last[0] - nx;
                                let dy = last[1] - ny;
                                dx * dx + dy * dy > 0.000012
                            });
                            if push {
                                self.sig_active_stroke.push([nx, ny]);
                            }
                            ui.ctx().request_repaint();
                        } else if pad_resp.drag_stopped() && self.sig_active_stroke.len() >= 2 {
                            let finished = smooth_stroke(&std::mem::take(&mut self.sig_active_stroke));
                            self.sig_pad_strokes.push(finished);
                            self.sig_pad_redo.clear();
                        }

                        // Render strokes (supports animated stroke-by-stroke playback when Replay is active)
                        let live_ink = display_signature_ink(self.sig_ink_rgb, pal.dark);
                        let now_t = ui.input(|i| i.time);
                        let total_pts: usize = self.sig_pad_strokes.iter().map(|s| s.len()).sum();
                        let replay_budget: Option<usize> = self.sig_replay_start.and_then(|t0| {
                            if total_pts < 2 {
                                return None;
                            }
                            let elapsed = (now_t - t0).max(0.0);
                            let dur = (total_pts as f64 / 120.0).clamp(0.45, 2.2);
                            if elapsed >= dur {
                                None
                            } else {
                                ui.ctx().request_repaint();
                                Some(((elapsed / dur) * total_pts as f64).ceil().max(2.0) as usize)
                            }
                        });
                        if self.sig_replay_start.is_some() && replay_budget.is_none() {
                            self.sig_replay_start = None;
                        }
                        let mut remaining = replay_budget.unwrap_or(usize::MAX);
                        for st in self
                            .sig_pad_strokes
                            .iter()
                            .chain(std::iter::once(&self.sig_active_stroke))
                        {
                            if st.len() < 2 || remaining < 2 {
                                continue;
                            }
                            let take_n = st.len().min(remaining);
                            remaining = remaining.saturating_sub(take_n);
                            let pts: Vec<Pos2> = st[..take_n]
                                .iter()
                                .map(|&[x, y]| {
                                    Pos2::new(
                                        pad_r.left() + x * pad_r.width(),
                                        pad_r.top() + y * pad_r.height(),
                                    )
                                })
                                .collect();
                            ui.painter().line(pts, Stroke::new(2.2, live_ink));
                        }

                        // 5) Footer aligned to TocoReader modal pill button tokens (34px height, PILL_RADIUS)
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let has_ink = !self.sig_pad_strokes.is_empty();
                                let ok_lbl = if is_en { "Save & Place" } else { "保存并落章" };
                                if modal_pill_button(ui, pal, ok_lbl, true, has_ink) {
                                    save_and_place_pad = true;
                                }
                                if modal_pill_button(ui, pal, t.cancel, false, true) {
                                    close = true;
                                }
                            });
                        });
                    });
            });

        if let Some(del_id) = delete_sig_id {
            self.settings.saved_signatures.retain(|s| s.id != del_id);
            if self
                .active_signature
                .as_ref()
                .is_some_and(|a| a.id == del_id)
            {
                self.active_signature = None;
            }
            self.settings.save();
        }
        if let Some(sig) = pick_sig {
            self.active_signature = Some(sig);
            self.tool = ToolMode::Signature;
            self.signature_modal_open = false;
            let msg = if is_en {
                "Click anywhere on the page to place signature (Esc to cancel)"
            } else {
                "请在页面任意位置点击放置签名（Esc 取消）"
            };
            self.show_toast(ctx, msg);
            return;
        }
        if import_image_sig {
            let filter_name = if is_en { "PNG Image" } else { "PNG 图片" };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(filter_name, &["png"])
                .pick_file()
            {
                match load_png_as_rgba(&path) {
                    Ok((w, h, mut rgba)) => {
                        cutout_white_bg_signature(&mut rgba, self.sig_ink_rgb);
                        match save_note_image_asset(None, w, h, &rgba) {
                            Ok(asset_name) => {
                                let sig = SavedSignature {
                                    id: format!(
                                        "sig_{}_{}",
                                        self.settings.saved_signatures.len() + 1,
                                        self.frame_counter
                                    ),
                                    name: path
                                        .file_stem()
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "Signature".into()),
                                    strokes: Vec::new(),
                                    ink_rgb: self.sig_ink_rgb,
                                    aspect: (w.max(1) as f32 / h.max(1) as f32).clamp(0.8, 5.0),
                                    image_asset: Some(asset_name),
                                };
                                self.settings.saved_signatures.insert(0, sig.clone());
                                self.settings.saved_signatures.truncate(6);
                                self.settings.save();
                                self.active_signature = Some(sig);
                                self.tool = ToolMode::Signature;
                                self.signature_modal_open = false;
                                let msg = if is_en {
                                    "Background removed — click page to place signature"
                                } else {
                                    "已自动抠除白底，请在页面点击放置签名"
                                };
                                self.show_toast(ctx, msg);
                            }
                            Err(e) => self.show_toast(ctx, e),
                        }
                    }
                    Err(e) => self.show_toast(ctx, e),
                }
            }
            return;
        }
        if save_and_place_pad && !self.sig_pad_strokes.is_empty() {
            let pad_aspect = (modal_w - 48.0) / 148.0;
            let (norm_strokes, aspect) = normalize_strokes(&self.sig_pad_strokes, pad_aspect);
            let sig = SavedSignature {
                id: format!(
                    "sig_{}_{}",
                    self.settings.saved_signatures.len() + 1,
                    self.frame_counter
                ),
                name: if is_en { "Handwritten" } else { "手写签名" }.to_owned(),
                strokes: norm_strokes,
                ink_rgb: self.sig_ink_rgb,
                aspect,
                image_asset: None,
            };
            self.settings.saved_signatures.insert(0, sig.clone());
            self.settings.saved_signatures.truncate(6);
            self.settings.save();
            self.sig_pad_strokes.clear();
            self.sig_pad_redo.clear();
            self.sig_active_stroke.clear();
            self.sig_replay_start = None;
            self.active_signature = Some(sig);
            self.tool = ToolMode::Signature;
            self.signature_modal_open = false;
            let msg = if is_en {
                "Click anywhere on the page to place signature (Esc to cancel)"
            } else {
                "请在页面任意位置点击放置签名（Esc 取消）"
            };
            self.show_toast(ctx, msg);
            return;
        }
        if close {
            self.signature_modal_open = false;
        }
    }
}

fn sig_toolbar_chip(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), caption(), pal.ink_primary)
        .size()
        .x;
    let w = (tw + 20.0).max(48.0);
    let (r, mut resp) = ui.allocate_exact_size(
        Vec2::new(w, 28.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    if !tip.is_empty() {
        resp = resp.on_hover_text(tip);
    }
    let bg = if enabled && resp.hovered() {
        pal.hover_gray
    } else {
        pal.bg_subtle
    };
    let fg = if enabled {
        pal.ink_primary
    } else {
        pal.ink_muted
    };
    ui.painter().rect_filled(r, CONTROL_RADIUS, bg);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, caption(), fg);
    enabled && resp.clicked()
}

fn modal_pill_button(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    primary: bool,
    enabled: bool,
) -> bool {
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), body(), pal.ink_primary)
        .size()
        .x;
    let w = (tw + 28.0).max(74.0);
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(w, 34.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let (bg, fg) = if primary {
        if enabled {
            (pal.brand_accent, pal.on_accent)
        } else {
            (pal.brand_accent_disabled_bg, pal.brand_accent_disabled_fg)
        }
    } else if resp.hovered() && enabled {
        (pal.hover_gray, pal.ink_primary)
    } else {
        (pal.bg_subtle, if enabled { pal.ink_primary } else { pal.ink_muted })
    };
    ui.painter().rect_filled(r, PILL_RADIUS, bg);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, body(), fg);
    enabled && resp.clicked()
}
