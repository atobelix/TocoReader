//! Toco v7 Native Vector Motion & Solid-Active Engine.
//!
//! Design principles:
//! - **Hover = Motion**: Deliberate pointer hover (45ms debounce) plays crisp desktop-paced vector
//!   micro-motion directly from the Toco v7 library tracks.
//! - **Active = Solid (实色)**: Selected / active navigation items, toggles, and tools switch to
//!   their native Toco v7 Solid filled geometry (never corner checkmark badges!), with automatic
//!   optical weight compensation (`optical_filled_tint`).
//! - **Solid Hover Continuity**: Hovering an already-active (solid) icon plays its matching Solid
//!   motion track so the icon stays richly filled and alive without flashing back to outline.
//! - **Horological Continuity**: Clock icons (`Recent`, `category/clock`) retain cumulative hand
//!   angles across hovers in both Outline and Solid states.
use crate::icon_motion_data::{self as library, Op, Scene};
use crate::icons::{
    Icon, downsample_white_mask, optical_filled_tint, paint_category_icon_styled,
    paint_icon_styled, snap_icon_rect,
};
use eframe::egui::{self, Color32, ColorImage, Id, Pos2, Rect, TextureHandle, TextureOptions};
use hayro::kurbo::{Affine, BezPath, Cap, Join, PathEl, Stroke as KStroke, dash};
use hayro::vello_cpu::color::PremulRgba8;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::peniko::{BlendMode, Compose, Fill, Mix};
use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

const HOVER_DEBOUNCE_SECS: f64 = 0.045;
const MAX_POOLED_FREE_TEXTURES: usize = 12;

#[derive(Clone, Copy, Debug, Default)]
pub struct IconVisualState {
    pub active: bool,
    pub hovered: bool,
    pub down: bool,
    /// Optional external normalized progress along this icon's own timeline.
    pub value: Option<f32>,
}

pub fn set_reduced_motion(ctx: &egui::Context, reduce: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("tocoreader_reduce_motion"), reduce));
}

pub fn is_reduced_motion(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new("tocoreader_reduce_motion")))
        .unwrap_or(false)
}

/// Desktop-native motion pacing: keeps fast utility actions nimble (340–480ms), expressive
/// navigation/tools clear without dragging (460–720ms), and clocks smoothly horological (850ms).
fn effective_duration(scene: &Scene, is_clock: bool) -> f64 {
    if is_clock {
        return 0.85;
    }
    match scene.key {
        "Prev" | "Next" | "Back" | "ZoomIn" | "ZoomOut" | "Undo" | "Redo" | "Copy" | "Plus"
        | "ChevronUp" | "ChevronDown" | "ChevronRight" => scene.seconds.clamp(0.34, 0.48),
        "Pin" | "Pinned" | "Sidebar" | "SidebarCollapse" => scene.seconds.clamp(0.42, 0.62),
        _ => scene.seconds.clamp(0.46, 0.72),
    }
}

struct RasterScratch {
    ctx: RenderContext,
    pixmap: Pixmap,
    resources: Resources,
}

impl RasterScratch {
    fn new() -> Self {
        Self {
            ctx: RenderContext::new(64, 64),
            pixmap: Pixmap::new(64, 64),
            resources: Resources::default(),
        }
    }

    fn paint(&mut self, scene: &Scene, ops: &[Op], size: u16, hours: f64) -> ColorImage {
        let ss = if size <= 48 { 4 } else { 2 };
        let hi = size.saturating_mul(ss);
        self.ctx.reset_and_resize(hi, hi);
        if self.pixmap.width() != hi {
            self.pixmap = Pixmap::new(hi, hi);
        } else {
            self.pixmap.data_mut().fill(PremulRgba8 {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            });
        }
        let scale = Affine::scale(f64::from(hi) / 24.0);
        let ctx = &mut self.ctx;
        ctx.set_paint(WHITE);
        ctx.set_fill_rule(Fill::NonZero);
        let pen = |w| KStroke::new(w).with_caps(Cap::Round).with_join(Join::Round);
        for op in ops {
            match op {
                Op::Fill(i, m) => {
                    ctx.set_fill_rule(Fill::NonZero);
                    ctx.set_transform(scale * Affine::new(*m));
                    ctx.fill_path(&scene.paths[*i]);
                }
                Op::FillEvenOdd(i, m) => {
                    ctx.set_fill_rule(Fill::EvenOdd);
                    ctx.set_transform(scale * Affine::new(*m));
                    ctx.fill_path(&scene.paths[*i]);
                    ctx.set_fill_rule(Fill::NonZero);
                }
                Op::Stroke(i, m, w) => {
                    let path = &scene.paths[*i];
                    let mut transform = scale * Affine::new(*m);
                    if hours != 0.0 {
                        transform *= hand_rotation(path, hours);
                    }
                    ctx.set_transform(transform);
                    ctx.set_stroke(pen(*w));
                    ctx.stroke_path(path);
                }
                Op::Dash(i, m, w, offset, pattern) => {
                    ctx.set_transform(scale * Affine::new(*m));
                    ctx.set_stroke(pen(*w));
                    let path: BezPath = dash(scene.paths[*i].iter(), *offset, pattern).collect();
                    ctx.stroke_path(&path);
                }
                Op::Clip(i, m) => {
                    ctx.set_transform(scale * Affine::new(*m));
                    ctx.push_clip_layer(&scene.paths[*i]);
                }
                Op::Layer(alpha) => ctx.push_opacity_layer(*alpha),
                Op::Cut => ctx.push_blend_layer(BlendMode::new(Mix::Normal, Compose::DestOut)),
                Op::End => ctx.pop_layer(),
            }
        }
        ctx.flush();
        ctx.render(&mut self.pixmap, &mut self.resources);
        downsample_white_mask(&self.pixmap, size, ss)
    }
}

thread_local! {
    static SCRATCH: RefCell<RasterScratch> = RefCell::new(RasterScratch::new());
}

fn rasterize(scene: &Scene, ops: &[Op], size: u16, hours: f64) -> ColorImage {
    SCRATCH.with(|s| s.borrow_mut().paint(scene, ops, size, hours))
}

pub(crate) fn rest(scene: &Scene, size: u16) -> ColorImage {
    rasterize(scene, scene.rest_ops(false), size, 0.0)
}

pub(crate) fn rest_solid(scene: &Scene, size: u16) -> ColorImage {
    rasterize(scene, scene.rest_ops(true), size, 0.0)
}

fn hand_rotation(path: &BezPath, hours: f64) -> Affine {
    // The two independent rays are read from the v7 poses (both Outline and Solid mask hands!).
    // The face and all other paths remain fixed. Twelve minutes move the hour hand by six degrees.
    let [PathEl::MoveTo(center), PathEl::LineTo(tip)] = path.elements() else {
        return Affine::IDENTITY;
    };
    let turns = if (tip.x - center.x).abs() < 0.001 {
        hours
    } else {
        hours / 12.0
    };
    Affine::rotate_about(turns * std::f64::consts::TAU, *center)
}

#[derive(Clone, Default)]
struct AnimSlotState {
    key: &'static str,
    last_frame: u64,
    entered: Option<f64>,
    played: bool,
    start: Option<f64>,
    clock_from: f64,
    clock_target: f64,
    clock_hours: f64,
}

#[derive(Clone, Copy, Default)]
struct Step {
    frame: Option<usize>,
    hours: f64,
    repaint: Option<Duration>,
}

impl AnimSlotState {
    fn advance(
        &mut self,
        scene: &Scene,
        solid: bool,
        state: IconVisualState,
        now: f64,
        frame: u64,
    ) -> Step {
        let switched = self.key != scene.key;
        let trigger_state_switch = switched
            && matches!(
                (self.key, scene.key),
                ("Pin", "Pinned")
                    | ("Pinned", "Pin")
                    | ("Sidebar", "SidebarCollapse")
                    | ("SidebarCollapse", "Sidebar")
            );
        if switched {
            *self = Self {
                key: scene.key,
                ..Self::default()
            };
        }
        self.last_frame = frame;
        let mut step = Step::default();
        let frames = scene.motion_frames(solid);
        if frames.is_empty() {
            return step;
        }
        let end = frames.len() - 1;
        if let Some(value) = state.value.filter(|v| v.is_finite()) {
            step.frame = Some((value.clamp(0., 1.) * end as f32).round() as usize);
            return step;
        }
        let clock = matches!(scene.key, "Recent" | "category/clock");
        let pin = matches!(scene.key, "Pin" | "Pinned");
        let mut trigger = trigger_state_switch;
        if !state.hovered {
            self.entered = None;
            self.played = false;
        } else if !self.played && !state.down && !pin {
            let entered = *self.entered.get_or_insert(now);
            let wait = HOVER_DEBOUNCE_SECS - (now - entered);
            if wait > 0.0 {
                step.repaint = Some(Duration::from_secs_f64(wait));
            } else {
                self.played = true;
                trigger = true;
            }
        }
        if trigger && (clock || self.start.is_none()) {
            self.start = Some(now);
            if clock {
                self.clock_from = self.clock_hours;
                self.clock_target += 1.0;
            }
        }
        if let Some(start) = self.start {
            let duration = effective_duration(scene, clock);
            let t = ((now - start) / duration).clamp(0., 1.);
            if clock {
                let ease = t * t * (3. - 2. * t);
                self.clock_hours = self.clock_from + (self.clock_target - self.clock_from) * ease;
            }
            if t < 1.0 {
                if !clock {
                    step.frame = Some((t * end as f64).round() as usize);
                }
                step.repaint = Some(Duration::ZERO);
            } else {
                self.start = None;
            }
        }
        if clock {
            step.hours = self.clock_hours % 12.;
            if step.hours.abs() > 1e-6 {
                step.frame = Some(0);
            }
        }
        step
    }
}

struct DynamicTexSlot {
    tex: TextureHandle,
    phys_px: u16,
    last_frame: u64,
    settled_sig: Option<u64>,
}

#[derive(Clone, Default)]
struct IconAnimStore {
    frame: u64,
    states: HashMap<Id, AnimSlotState>,
    active_slots: HashMap<Id, DynamicTexSlot>,
    free_by_size: HashMap<u16, Vec<TextureHandle>>,
}

impl Clone for DynamicTexSlot {
    fn clone(&self) -> Self {
        Self {
            tex: self.tex.clone(),
            phys_px: self.phys_px,
            last_frame: self.last_frame,
            settled_sig: self.settled_sig,
        }
    }
}

impl IconAnimStore {
    fn total_free(&self) -> usize {
        self.free_by_size.values().map(Vec::len).sum()
    }

    fn recycle_slot(&mut self, id: Id) {
        if let Some(slot) = self.active_slots.remove(&id)
            && self.total_free() < MAX_POOLED_FREE_TEXTURES
        {
            self.free_by_size
                .entry(slot.phys_px)
                .or_default()
                .push(slot.tex);
        }
    }

    fn sweep_stale(&mut self, cur_frame: u64) {
        let stale_ids: Vec<Id> = self
            .active_slots
            .iter()
            .filter(|(_, s)| cur_frame.saturating_sub(s.last_frame) > 120)
            .map(|(id, _)| *id)
            .collect();
        for id in stale_ids {
            self.recycle_slot(id);
        }
        if self.states.len() > 256 {
            self.states
                .retain(|_, st| cur_frame.saturating_sub(st.last_frame) <= 300);
        }
    }

    fn take_reusable_tex(&mut self, id: Id, phys_px: u16) -> Option<TextureHandle> {
        if let Some(slot) = self.active_slots.remove(&id) {
            if slot.phys_px == phys_px {
                return Some(slot.tex);
            }
            if self.total_free() < MAX_POOLED_FREE_TEXTURES {
                self.free_by_size
                    .entry(slot.phys_px)
                    .or_default()
                    .push(slot.tex);
            }
        }
        self.free_by_size.get_mut(&phys_px).and_then(Vec::pop)
    }

    fn store_slot(&mut self, id: Id, phys_px: u16, tex: TextureHandle, settled_sig: Option<u64>) {
        let cur_frame = self.frame;
        if let Some(old) = self.active_slots.insert(
            id,
            DynamicTexSlot {
                tex,
                phys_px,
                last_frame: cur_frame,
                settled_sig,
            },
        ) && self.total_free() < MAX_POOLED_FREE_TEXTURES
        {
            self.free_by_size
                .entry(old.phys_px)
                .or_default()
                .push(old.tex);
        }
    }
}

fn paint_motion(
    painter: &egui::Painter,
    rect: Rect,
    id: Id,
    scene: &'static Scene,
    solid: bool,
    state: IconVisualState,
    tint: Color32,
) -> bool {
    let ctx = painter.ctx();
    if is_reduced_motion(ctx) || !painter.is_visible() {
        return false;
    }
    let (snapped, size) = snap_icon_rect(rect, ctx.pixels_per_point());
    let store_id = Id::new("tocoreader_icon_anim_store");
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    let solid_bit: u64 = if solid { 1 << 63 } else { 0 };
    let (step, existing) = ctx.data_mut(|d| {
        let store = d.get_temp_mut_or_default::<IconAnimStore>(store_id);
        if frame != store.frame && frame.is_multiple_of(120) {
            store.sweep_stale(frame);
        }
        store.frame = frame;
        let slot = store.states.entry(id).or_default();
        let changed = slot.key != scene.key;
        let step = slot.advance(scene, solid, state, now, frame);
        if changed || step.frame.is_none() {
            store.recycle_slot(id);
        }
        let signature = step
            .frame
            .map(|f| solid_bit ^ (step.hours.to_bits().rotate_left(12)) ^ f as u64);
        let tex = store.active_slots.get_mut(&id).and_then(|s| {
            s.last_frame = frame;
            (s.phys_px == size && s.settled_sig == signature).then(|| s.tex.clone())
        });
        (step, tex)
    });
    if let Some(delay) = step.repaint {
        ctx.request_repaint_after(delay);
    }
    let Some(index) = step.frame else {
        return false;
    };
    let frames = scene.motion_frames(solid);
    let Some(frame_ops) = frames.get(index) else {
        return false;
    };
    let tex = if let Some(existing) = existing {
        existing
    } else {
        let image = rasterize(scene, frame_ops, size, step.hours);
        let recycled = ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<IconAnimStore>(store_id)
                .take_reusable_tex(id, size)
        });
        let texture = if let Some(mut t) = recycled {
            t.set(image, TextureOptions::LINEAR);
            t
        } else {
            ctx.load_texture(
                format!("toco_motion_{size}_{id:?}"),
                image,
                TextureOptions::LINEAR,
            )
        };
        ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<IconAnimStore>(store_id);
            cache.store_slot(
                id,
                size,
                texture.clone(),
                Some(solid_bit ^ (step.hours.to_bits().rotate_left(12)) ^ index as u64),
            );
        });
        texture
    };
    painter.image(
        tex.id(),
        snapped,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        tint,
    );
    true
}

pub fn paint_icon_animated(
    painter: &egui::Painter,
    rect: Rect,
    id: Id,
    icon: Icon,
    state: IconVisualState,
    color: Color32,
) {
    // Only Pin and Sidebar remap to dedicated semantic glyphs when active (already filled!);
    // ALL other active states (Recent, NoteWall, Library, Bookmark, Annotations, Filter, Pages,
    // Outline, MarkupToggle, Tools, Settings, Search, etc.) render their native Solid (实色) style!
    let resolved = resolve_static_variant(icon, state.active);
    let use_solid = state.active && !matches!(resolved, Icon::Pinned | Icon::SidebarCollapse);
    let tint = if use_solid || resolved.is_filled_active() {
        optical_filled_tint(color, 1.0)
    } else {
        color
    };
    if resolved == Icon::BrandMark
        || !paint_motion(
            painter,
            rect,
            id,
            library::ui(resolved.key()),
            use_solid,
            state,
            tint,
        )
    {
        paint_icon_styled(painter, rect, resolved, use_solid, color);
    }
}

fn resolve_static_variant(icon: Icon, active: bool) -> Icon {
    if !active {
        return icon;
    }
    use Icon::*;
    match icon {
        Pin => Pinned,
        Sidebar => SidebarCollapse,
        // All other active toggles stay on their clean base glyph and render Solid (实色)
        // instead of showing a corner checkmark badge!
        _ => icon,
    }
}

pub fn paint_category_icon_animated(
    painter: &egui::Painter,
    rect: Rect,
    id: Id,
    icon_key: &str,
    stroke_w: f32,
    state: IconVisualState,
    color: Color32,
) {
    let def = crate::category_catalog::find_icon(icon_key);
    let use_solid = state.active;
    let tint = if use_solid {
        optical_filled_tint(color, 0.85)
    } else {
        color
    };
    if let Some(scene) = library::category(def.key)
        && paint_motion(painter, rect, id, scene, use_solid, state, tint)
    {
        return;
    }
    paint_category_icon_styled(painter, rect, def.key, stroke_w, use_solid, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenes() -> impl Iterator<Item = &'static Scene> {
        Icon::ALL
            .iter()
            .filter(|&&i| i != Icon::BrandMark)
            .map(|i| library::ui(i.key()))
            .chain(
                crate::category_catalog::ICONS
                    .iter()
                    .map(|c| library::category(c.key).expect(c.key)),
            )
    }

    /// tools/check_v7_render.py supplies a temporary Chromium alpha atlas.
    /// Compare ink, not canvas area, so thin icons cannot hide missing strokes.
    fn compare_browser_reference(file: std::ffi::OsString) {
        let bytes = std::fs::read(file).expect("Chrome icon reference");
        let mut data = bytes.as_slice();
        let mut seen = std::collections::HashSet::new();
        let mut worst = (0.0_f64, "", 0.0_f64);
        let mut total = 0;
        while !data.is_empty() {
            let end = data.iter().position(|&b| b == 0).unwrap();
            let key = std::str::from_utf8(&data[..end]).unwrap();
            data = &data[end + 1..];
            assert!(seen.insert(key), "duplicate reference {key}");
            let scene = if let Some(k) = key.strip_prefix("category/") {
                library::category(k).expect(k)
            } else {
                library::ui(key)
            };
            for t in [-1.0_f64, 0., 0.21, 0.39, 0.58, 0.77, 1.] {
                let ops = if t < 0.0 {
                    &scene.idle
                } else {
                    &scene.frames[(t * (scene.frames.len() - 1) as f64).round() as usize]
                };
                let img = rasterize(scene, ops, 48, 0.);
                let (target, tail) = data.split_at(48 * 48);
                let mut diff = 0u32;
                let mut area = 0u32;
                for (p, &v) in img.pixels.iter().zip(target) {
                    diff += u32::from(p.a().abs_diff(v));
                    area += u32::from(v.max(p.a()));
                }
                assert_ne!(area, 0, "empty reference {key} at {t}");
                let error = f64::from(diff) / f64::from(area);
                if error > worst.0 {
                    worst = (error, key, t);
                }
                total += 1;
                data = tail;
            }
        }
        assert_eq!(seen.len(), scenes().count());
        println!(
            "{total} browser comparisons. Worst alpha error {:.2}% on {} at t={}",
            worst.0 * 100.,
            worst.1,
            worst.2
        );
        assert!(worst.0 < 0.07, "browser and reader diverged on {}", worst.1);
    }

    #[test]
    fn every_reader_track_renders_all_frames_at_toolbar_size() {
        if let Some(file) = std::env::var_os("TOCO_ICON_REFERENCE") {
            compare_browser_reference(file);
        }
        let mut count = 0;
        let mut still = Vec::new();
        for scene in scenes() {
            count += 1;
            // 1) Outline idle + motion frames
            let base = rasterize(scene, &scene.frames[0], 24, 0.);
            let mut change = 0;
            assert!(!scene.frames.is_empty() && scene.seconds > 0.);
            for (i, ops) in scene.frames.iter().enumerate() {
                let image = rasterize(scene, ops, 24, 0.);
                let ink: u32 = image.pixels.iter().map(|p| u32::from(p.a())).sum();
                assert!(ink > 1000, "empty {} at frame {i}", scene.key);
                let diff: u32 = base
                    .pixels
                    .iter()
                    .zip(&image.pixels)
                    .map(|(a, b)| u32::from(a.a().abs_diff(b.a())))
                    .sum();
                change = change.max(diff);
            }
            if change < 255 {
                still.push(scene.key);
            }
            // 2) Solid active rest + solid motion frames (must be populated & non-empty!)
            assert!(!scene.solid_idle.is_empty(), "missing solid_idle for {}", scene.key);
            let solid_img = rasterize(scene, &scene.solid_idle, 24, 0.);
            let solid_ink: u32 = solid_img.pixels.iter().map(|p| u32::from(p.a())).sum();
            assert!(solid_ink > 1200, "empty solid_idle for {}", scene.key);
            assert!(
                !scene.solid_frames.is_empty(),
                "missing solid_frames for {}",
                scene.key
            );
            let sf0 = rasterize(scene, &scene.solid_frames[0], 24, 0.);
            let sf0_ink: u32 = sf0.pixels.iter().map(|p| u32::from(p.a())).sum();
            assert!(sf0_ink > 1000, "empty solid frame 0 for {}", scene.key);
        }
        assert_eq!(
            count,
            Icon::ALL.len() - 1 + crate::category_catalog::ICONS.len()
        );
        assert!(still.is_empty(), "no visible motion {still:?}");
    }

    fn hover(hovered: bool) -> IconVisualState {
        IconVisualState {
            hovered,
            ..Default::default()
        }
    }

    #[test]
    fn clock_keeps_cumulative_angle_across_hovers_without_snapping_back() {
        let clock = library::ui("Recent");
        for solid in [false, true] {
            let mut slot = AnimSlotState::default();
            assert!(slot.advance(clock, solid, hover(true), 0.01, 1).frame.is_none());
            assert_eq!(
                slot.advance(clock, solid, hover(true), 0.1, 2).repaint,
                Some(Duration::ZERO)
            );
            let halfway = slot.advance(clock, solid, hover(false), 0.525, 3);
            assert!((halfway.hours - 0.5).abs() < 0.01);
            let end = slot.advance(clock, solid, hover(false), 1.1, 4);
            assert_eq!(end.hours, 1.);
            assert!(end.repaint.is_none() && end.frame.is_some());
            slot.advance(clock, solid, hover(true), 1.2, 5);
            slot.advance(clock, solid, hover(true), 1.3, 6);
            assert_eq!(slot.advance(clock, solid, hover(false), 2.3, 7).hours, 2.);
        }
        let angles: Vec<_> = clock.frames[0]
            .iter()
            .filter_map(|op| {
                let Op::Stroke(i, _, _) = op else { return None };
                let m = hand_rotation(&clock.paths[*i], 0.25).as_coeffs();
                Some(m[1].atan2(m[0]).to_degrees())
            })
            .collect();
        assert_eq!(angles.len(), 3);
        assert_eq!(angles[0], 0.);
        assert!((angles[1] - 90.).abs() < 1e-6 && (angles[2] - 7.5).abs() < 1e-6);
    }

    #[test]
    fn choosing_single_page_does_not_change_the_command_to_two_pages() {
        for active in [false, true] {
            for layout in [Icon::SinglePage, Icon::TwoPage] {
                assert_eq!(resolve_static_variant(layout, active), layout);
            }
        }
    }

    #[test]
    fn layered_hover_animations_active_without_click_wobble() {
        for key in ["NoteWall", "Bookmark", "SaveNotes", "Library"] {
            let mut slot = AnimSlotState::default();
            let scene = library::ui(key);
            assert!(slot.advance(scene, false, hover(true), 0.02, 1).frame.is_none());
            assert!(slot.advance(scene, false, hover(true), 0.1, 2).frame.is_some());
            assert!(slot.advance(scene, false, hover(true), 3., 3).frame.is_none());
        }
        let mut slot = AnimSlotState::default();
        let pin = library::ui("Pin");
        let press = IconVisualState {
            down: true,
            ..hover(true)
        };
        slot.advance(pin, false, hover(true), 0.01, 1);
        assert!(slot.advance(pin, false, press, 0.12, 2).frame.is_none());
        assert!(slot.advance(pin, false, hover(true), 0.3, 3).frame.is_none());
        assert!(
            slot.advance(library::ui("Pinned"), false, hover(true), 0.5, 4)
                .frame
                .is_some()
        );
        // Active uses solid variants natively — never maps Recent/NoteWall/Library/Bookmark/Annotations/Filter to checkmark badges!
        assert_eq!(resolve_static_variant(Icon::Pin, true), Icon::Pinned);
        assert_eq!(resolve_static_variant(Icon::Sidebar, true), Icon::SidebarCollapse);
        for clean_solid in [
            Icon::Recent,
            Icon::NoteWall,
            Icon::Library,
            Icon::Bookmark,
            Icon::Annotations,
            Icon::Filter,
            Icon::Pages,
            Icon::MarkupToggle,
        ] {
            assert_eq!(resolve_static_variant(clean_solid, true), clean_solid);
        }
    }
}
