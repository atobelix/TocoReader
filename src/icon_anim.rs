//! Pure-Rust layered vector icon animation engine & dynamic texture reuse pool.
//!
//! Renders v5 layered icon motion directly via `kurbo` + `vello_cpu` + `egui` with zero extra
//! runtime dependencies:
//! - Interruptible hover / active / press transitions with 60ms hover debounce.
//! - Exact cubic-bezier easing, isomorphic `BezPath` morphing, arc-length `pathLength="1"` slicing,
//!   vertical clip reveals, and `DestOut` cutout masks.
//! - Persistent cumulative clock angles (hands never snap back when hovering ends).
//! - Small dynamic GPU texture pool (`tex.set(...)` in-place updates; idle icons hit static cache).

use crate::icon_motion_data::{
    category_motion_for, ui_motion_for, CubicBezier, DrawStroke, MotionBinding, MotionPreset,
    EASE_ARROW, EASE_CLOCK, EASE_FILTER, EASE_FOLD, EASE_INK, EASE_IN_OUT, EASE_SNAP, EASE_TAB,
    EASE_TILE,
};
use crate::icons::{downsample_white_mask, optical_filled_tint, paint_icon, snap_icon_rect, Icon};
use eframe::egui::{self, Color32, ColorImage, Id, Pos2, Rect, TextureHandle, TextureOptions};
use hayro::kurbo::{
    Affine, BezPath, Cap, Circle, Join, ParamCurve, ParamCurveArclen, PathEl, Point, Rect as KRect,
    RoundedRect, Shape, Stroke as KStroke,
};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::color::PremulRgba8;
use hayro::vello_cpu::peniko::{BlendMode, Compose, Mix};
use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;

const HOVER_DEBOUNCE_SECS: f64 = 0.060;
const MAX_POOLED_FREE_TEXTURES: usize = 12;

#[derive(Clone, Copy, Debug, Default)]
pub struct IconVisualState {
    pub active: bool,
    pub hovered: bool,
    pub down: bool,
    /// Optional external normalized progress (`0.0..=1.0`) for `Draw` presets (`--tr-value`).
    pub value: Option<f32>,
}

/// Sync user's "Reduce Motion" preference into `egui::Context` once per frame.
pub fn set_reduced_motion(ctx: &egui::Context, reduce: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("tocoreader_reduce_motion"), reduce));
}

pub fn is_reduced_motion(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new("tocoreader_reduce_motion")))
        .unwrap_or(false)
}

// =============================================================================
// Math & Geometry Primitives
// =============================================================================

#[inline]
pub fn eval_cubic_bezier(curve: CubicBezier, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let CubicBezier(x1, y1, x2, y2) = curve;
    let sample_x = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * x1 + 3.0 * inv * u * u * x2 + u * u * u
    };
    let sample_dx = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * x1 + 6.0 * inv * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
    };
    let sample_y = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
    };

    let mut u = t;
    for _ in 0..5 {
        let err = sample_x(u) - t;
        if err.abs() < 1e-4 {
            return sample_y(u).clamp(0.0, 1.0);
        }
        let dx = sample_dx(u);
        if dx.abs() < 1e-5 {
            break;
        }
        u = (u - err / dx).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..8 {
        let mid = 0.5 * (lo + hi);
        if sample_x(mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    sample_y(0.5 * (lo + hi)).clamp(0.0, 1.0)
}

#[inline]
fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn lerp_pt(a: Point, b: Point, t: f64) -> Point {
    Point::new(lerp_f64(a.x, b.x, t), lerp_f64(a.y, b.y, t))
}

fn morph_bez_paths(a: &BezPath, b: &BezPath, t: f64) -> BezPath {
    if t <= 0.0005 {
        return a.clone();
    }
    if t >= 0.9995 {
        return b.clone();
    }
    let ea = a.elements();
    let eb = b.elements();
    if ea.len() != eb.len() {
        return if t < 0.5 { a.clone() } else { b.clone() };
    }
    let mut out = BezPath::with_capacity(ea.len());
    for (pa, pb) in ea.iter().zip(eb.iter()) {
        match (*pa, *pb) {
            (PathEl::MoveTo(p0), PathEl::MoveTo(p1)) => out.move_to(lerp_pt(p0, p1, t)),
            (PathEl::LineTo(p0), PathEl::LineTo(p1)) => out.line_to(lerp_pt(p0, p1, t)),
            (PathEl::QuadTo(q0, p0), PathEl::QuadTo(q1, p1)) => {
                out.quad_to(lerp_pt(q0, q1, t), lerp_pt(p0, p1, t));
            }
            (PathEl::CurveTo(c0a, c0b, p0), PathEl::CurveTo(c1a, c1b, p1)) => {
                out.curve_to(lerp_pt(c0a, c1a, t), lerp_pt(c0b, c1b, t), lerp_pt(p0, p1, t));
            }
            (PathEl::ClosePath, PathEl::ClosePath) => out.close_path(),
            _ => return if t < 0.5 { a.clone() } else { b.clone() },
        }
    }
    out
}

/// Extract exact prefix `[0..keep_frac]` of a `BezPath` by arc length (`pathLength="1"`).
fn slice_path_prefix(path: &BezPath, keep_frac: f64) -> BezPath {
    if keep_frac <= 0.001 {
        return BezPath::new();
    }
    if keep_frac >= 0.999 {
        return path.clone();
    }
    let segs: Vec<_> = path.segments().collect();
    if segs.is_empty() {
        return BezPath::new();
    }
    let lens: Vec<f64> = segs.iter().map(|s| s.arclen(0.02)).collect();
    let total: f64 = lens.iter().sum();
    if total <= 1e-6 {
        return BezPath::new();
    }
    let target = total * keep_frac;
    let mut acc = 0.0;
    let mut out = BezPath::new();
    let mut started = false;
    for (seg, seg_len) in segs.into_iter().zip(lens.into_iter()) {
        if acc >= target {
            break;
        }
        let rem = target - acc;
        if rem >= seg_len - 1e-5 {
            if !started {
                out.move_to(seg.start());
                started = true;
            }
            out.push(seg.as_path_el());
            acc += seg_len;
        } else {
            // Solve param `u` in [0, 1] such that subsegment(0..u).arclen == rem
            let mut lo = 0.0f64;
            let mut hi = 1.0f64;
            for _ in 0..10 {
                let mid = 0.5 * (lo + hi);
                if seg.subsegment(0.0..mid).arclen(0.02) < rem {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let partial = seg.subsegment(0.0..(0.5 * (lo + hi)));
            if !started {
                out.move_to(partial.start());
            }
            out.push(partial.as_path_el());
            break;
        }
    }
    out
}

#[inline]
fn rotate_around(origin: (f64, f64), deg: f64) -> Affine {
    if deg.abs() < 1e-5 {
        return Affine::IDENTITY;
    }
    Affine::translate(origin) * Affine::rotate(deg * PI / 180.0) * Affine::translate((-origin.0, -origin.1))
}

// =============================================================================
// Thread-Local Zero-Allocation Scratch Renderer + Parsed Path Cache
// =============================================================================

struct RasterScratch {
    ctx: RenderContext,
    pixmap: Pixmap,
    resources: Resources,
    paths: HashMap<usize, BezPath>,
}

impl RasterScratch {
    fn new() -> Self {
        Self {
            ctx: RenderContext::new(64, 64),
            pixmap: Pixmap::new(64, 64),
            resources: Resources::default(),
            paths: HashMap::with_capacity(128),
        }
    }

    fn parsed(&mut self, d: &'static str) -> BezPath {
        if d.is_empty() {
            return BezPath::new();
        }
        let key = d.as_ptr() as usize;
        if let Some(p) = self.paths.get(&key) {
            return p.clone();
        }
        let parsed = BezPath::from_svg(d).unwrap_or_default();
        self.paths.insert(key, parsed.clone());
        parsed
    }

    fn prepare(&mut self, hi: u16, stroke_w: f64) -> Affine {
        self.ctx.reset_and_resize(hi, hi);
        if self.pixmap.width() != hi || self.pixmap.height() != hi {
            self.pixmap = Pixmap::new(hi, hi);
        } else {
            self.pixmap
                .data_mut()
                .fill(PremulRgba8 { r: 0, g: 0, b: 0, a: 0 });
        }
        self.ctx.set_paint(WHITE);
        self.ctx.set_stroke(
            KStroke::new(stroke_w)
                .with_caps(Cap::Round)
                .with_join(Join::Round),
        );
        Affine::scale(hi as f64 / 24.0)
    }

    fn finish(&mut self, dst_size: u16, ss: u16) -> ColorImage {
        self.ctx.flush();
        self.ctx.render(&mut self.pixmap, &mut self.resources);
        downsample_white_mask(&self.pixmap, dst_size, ss)
    }
}

thread_local! {
    static SCRATCH: RefCell<RasterScratch> = RefCell::new(RasterScratch::new());
}

// =============================================================================
// Per-Button Animation State Machine + Dynamic Texture Pool
// =============================================================================

#[derive(Clone, Debug)]
struct AnimSlotState {
    group_key: &'static str,
    last_time: f64,
    hover_raw: bool,
    hover_enter_time: Option<f64>,
    hover_debounced: bool,
    hover_t: f32,
    hover_edge_time: Option<f64>,
    hover_edge_start: f32,
    active_target: bool,
    active_t: f32,
    active_change_time: f64,
    down_t: f32,
    pulse_start: Option<f64>,
    /// Persistent cumulative clock hour count (never resets on unhover!).
    clock_hours: f32,
    clock_start_hours: f32,
    clock_target_hours: f32,
    clock_start_time: Option<f64>,
    last_frame: u64,
}

impl AnimSlotState {
    fn new(group_key: &'static str, state: IconVisualState, now: f64, frame: u64) -> Self {
        Self {
            group_key,
            last_time: now,
            hover_raw: state.hovered,
            hover_enter_time: state.hovered.then_some(now),
            hover_debounced: false,
            hover_t: 0.0,
            hover_edge_time: None,
            hover_edge_start: 0.0,
            active_target: state.active,
            active_t: if state.active { 1.0 } else { 0.0 },
            active_change_time: now - 10.0,
            down_t: if state.down { 1.0 } else { 0.0 },
            pulse_start: None,
            clock_hours: 0.0,
            clock_start_hours: 0.0,
            clock_target_hours: 0.0,
            clock_start_time: None,
            last_frame: frame,
        }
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

struct StepResult {
    is_animating: bool,
    /// True if the icon is currently resting in a non-static pose (e.g. settled hover, pressed,
    /// custom `--tr-value`, or a clock resting at a non-zero cumulative hour angle).
    needs_custom_pose: bool,
    /// Pending hover debounce wakeup (ms) — schedules a single cheap wake-up instead of 60fps.
    debounce_wait_ms: Option<u64>,
    /// Stable hash when `!is_animating && needs_custom_pose` so settled poses skip rasterization.
    settled_sig: u64,
}

fn approach(cur: f32, target: f32, dt: f32, dur_secs: f32) -> f32 {
    let step = (dt / dur_secs.max(0.01)).min(1.0);
    if cur < target {
        (cur + step).min(target)
    } else if cur > target {
        (cur - step).max(target)
    } else {
        target
    }
}

fn step_anim_state(
    st: &mut AnimSlotState,
    preset: &MotionPreset,
    input: IconVisualState,
    now: f64,
    frame: u64,
) -> StepResult {
    let dt = (now - st.last_time).clamp(0.0, 0.05) as f32;
    st.last_time = now;
    st.last_frame = frame;

    // 1) Hover 60ms debounce (prevents整排扫过触发波浪动画; background pill hover remains instant)
    let mut debounce_wait_ms = None;
    if input.hovered {
        if !st.hover_raw {
            st.hover_enter_time = Some(now);
        }
        st.hover_raw = true;
        let held = now - st.hover_enter_time.unwrap_or(now);
        if held >= HOVER_DEBOUNCE_SECS {
            if !st.hover_debounced {
                st.hover_debounced = true;
                st.hover_edge_time = Some(now);
                st.hover_edge_start = st.hover_t;
                match preset {
                    MotionPreset::Draw {
                        reveal_on_hover: false,
                        ..
                    }
                    | MotionPreset::ArrowPulse { .. } => {
                        if input.value.is_none() {
                            st.pulse_start = Some(now);
                        }
                    }
                    MotionPreset::Clock { .. } => {
                        st.clock_start_hours = st.clock_hours;
                        st.clock_target_hours += 1.0;
                        st.clock_start_time = Some(now);
                    }
                    _ => {}
                }
            }
        } else {
            let rem_ms = ((HOVER_DEBOUNCE_SECS - held) * 1000.0).ceil().max(8.0) as u64;
            debounce_wait_ms = Some(rem_ms);
        }
    } else {
        st.hover_raw = false;
        st.hover_enter_time = None;
        if st.hover_debounced {
            st.hover_debounced = false;
            st.hover_edge_time = Some(now);
            st.hover_edge_start = st.hover_t;
        }
    }

    // 2) Active state change tracking
    if input.active != st.active_target {
        st.active_target = input.active;
        st.active_change_time = now;
    }

    // 3) Advance continuous transition channels according to preset timing guidelines
    let (hover_dur, active_dur) = match preset {
        MotionPreset::Draw {
            reveal_on_hover: true,
            ..
        } => (0.23, 0.18),
        MotionPreset::Draw { .. } => (0.18, 0.185),
        MotionPreset::Clock { .. } => (0.17, 0.18),
        MotionPreset::ArrowPulse { .. } => (0.20, 0.20),
        MotionPreset::Lift { duration_ms, .. } => (*duration_ms / 1000.0, 0.185),
        MotionPreset::Stagger { .. } => (0.36, 0.20),
        MotionPreset::Bookmark { .. } => (0.19, 0.19),
        MotionPreset::Sidebar { .. } => (0.16, 0.22),
        MotionPreset::Library { .. } => (0.23, 0.21),
        MotionPreset::NoteWall { .. } => (0.38, 0.18),
        MotionPreset::PageSpread { .. } => (0.20, 0.285),
        MotionPreset::CloseOtherTabs { .. } => (0.26, 0.20),
        MotionPreset::FilterReveal { .. } => (0.18, 0.285),
    };
    let target_h = if st.hover_debounced { 1.0 } else { 0.0 };
    let target_a = if st.active_target { 1.0 } else { 0.0 };
    st.hover_t = approach(st.hover_t, target_h, dt, hover_dur);
    st.active_t = approach(st.active_t, target_a, dt, active_dur);
    // Keep click press completely grounded (no press-down wobble/shift on click)
    let _ = input.down;
    st.down_t = 0.0;

    // 4) Advance one-shot pulse (`Draw` / `ArrowPulse`)
    let mut pulse_running = false;
    if let Some(t0) = st.pulse_start {
        let total_ms = match preset {
            MotionPreset::Draw { strokes, .. } => strokes
                .iter()
                .map(|s| s.delay_ms + s.duration_ms)
                .fold(0.0f32, f32::max),
            MotionPreset::ArrowPulse { duration_ms, .. } => *duration_ms,
            _ => 0.0,
        };
        if total_ms > 0.0 && ((now - t0) as f32 * 1000.0) < total_ms {
            pulse_running = true;
        } else {
            st.pulse_start = None;
        }
    }

    // 5) Advance cumulative clock rotation (1050ms smooth cubic-bezier)
    let mut clock_running = false;
    if let Some(t0) = st.clock_start_time {
        let elapsed = ((now - t0) as f32 / 1.05).clamp(0.0, 1.0);
        let e = eval_cubic_bezier(EASE_CLOCK, elapsed);
        st.clock_hours = st.clock_start_hours + (st.clock_target_hours - st.clock_start_hours) * e;
        if elapsed < 1.0 {
            clock_running = true;
        } else {
            st.clock_hours = st.clock_target_hours;
            st.clock_start_time = None;
        }
    }

    // Request repaints for all layered hover animations (morph, stagger, inner-layer motion, reveal),
    // while keeping whole-body click wobble and whole-body Pin hover rock disabled.
    let preset_uses_hover = match preset {
        MotionPreset::Sidebar { .. }
        | MotionPreset::Bookmark { .. }
        | MotionPreset::NoteWall { .. }
        | MotionPreset::CloseOtherTabs { .. }
        | MotionPreset::Stagger { .. }
        | MotionPreset::Draw {
            reveal_on_hover: true,
            ..
        } => true,
        MotionPreset::Library { .. } => !st.active_target || st.hover_t > 1e-3,
        MotionPreset::Lift {
            static_fill,
            static_stroke,
            underline_path,
            ..
        } => static_fill.is_some() || static_stroke.is_some() || underline_path.is_some(),
        _ => false,
    };
    let channels_moving = (preset_uses_hover && (st.hover_t - target_h).abs() > 1e-4)
        || (st.active_t - target_a).abs() > 1e-4;

    let is_animating = channels_moving || pulse_running || clock_running;

    // Determine whether resting state differs from the pure static SVG
    let clock_offset = matches!(preset, MotionPreset::Clock { .. })
        && ((st.clock_hours % 12.0).abs() > 1e-3 && (12.0 - (st.clock_hours % 12.0).abs()) > 1e-3);
    let hover_resting_pose = st.hover_t > 1e-3 && preset_uses_hover;
    let has_value = input.value.is_some() && matches!(preset, MotionPreset::Draw { .. });
    let needs_custom_pose = hover_resting_pose || clock_offset || has_value;

    // Compact signature for settled non-static poses (avoids re-rasterizing while mouse stays still!)
    let mut sig = 0u64;
    sig ^= ((st.hover_t * 1000.0).round() as u64) << 0;
    sig ^= ((st.active_t * 1000.0).round() as u64) << 12;
    sig ^= ((st.down_t * 1000.0).round() as u64) << 24;
    sig ^= (((st.clock_hours % 12.0) * 100.0).round() as u64) << 36;
    if let Some(v) = input.value {
        sig ^= ((v.clamp(0.0, 1.0) * 1000.0).round() as u64) << 48;
    }

    StepResult {
        is_animating,
        needs_custom_pose,
        debounce_wait_ms,
        settled_sig: sig,
    }
}

// =============================================================================
// Layered Vector Rasterizer (100% Pure Rust kurbo + vello_cpu)
// =============================================================================

fn rasterize_preset_frame(
    preset: &MotionPreset,
    st: &AnimSlotState,
    value_opt: Option<f32>,
    now: f64,
    size_px: u16,
) -> ColorImage {
    let ss: u16 = if size_px <= 48 { 4 } else { 2 };
    let hi = size_px.saturating_mul(ss);

    SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        match *preset {
            MotionPreset::Draw {
                stroke_width,
                base_stroke,
                strokes,
                active_fill,
                tip_path,
                reveal_on_hover,
            } => {
                let base_tf = sc.prepare(hi, stroke_width);
                if !base_stroke.is_empty() {
                    let p = sc.parsed(base_stroke);
                    sc.ctx.set_transform(base_tf);
                    sc.ctx.stroke_path(&p);
                }

                // Moving highlighter tip (`mark` category icon) gliding along the underline as it draws
                if let Some(tip_d) = tip_path {
                    let tp = sc.parsed(tip_d);
                    let (dx, dy) = if let Some(t0) = st.pulse_start {
                        let frac = ((now - t0) as f32 / 0.50).clamp(0.0, 1.0);
                        eval_mark_tip_offset(frac)
                    } else {
                        (0.0, 0.0)
                    };
                    sc.ctx.set_transform(base_tf * Affine::translate((dx, dy)));
                    sc.ctx.stroke_path(&tp);
                }

                let active_e = eval_cubic_bezier(EASE_SNAP, st.active_t);
                let rules_alpha = if active_fill.is_some() {
                    (1.0 - active_e).clamp(0.0, 1.0)
                } else {
                    1.0
                };

                if rules_alpha > 0.01 {
                    for ds in strokes {
                        let full_p = sc.parsed(ds.path);
                        let (keep_frac, guide_alpha, stroke_alpha) = if reveal_on_hover {
                            let h = eval_cubic_bezier(EASE_IN_OUT, st.hover_t);
                            (h as f64, 0.0f32, h * rules_alpha)
                        } else if let Some(v) = value_opt {
                            let f = ((v - ds.value_start) / ds.value_span.max(1e-3)).clamp(0.0, 1.0);
                            let sa = (f * 30.0).clamp(0.0, 1.0) * rules_alpha;
                            (f as f64, 0.24 * rules_alpha, sa)
                        } else if let Some(t0) = st.pulse_start {
                            let elapsed_ms = (now - t0) as f32 * 1000.0 - ds.delay_ms;
                            if elapsed_ms <= 0.0 {
                                (1.0, 0.0, rules_alpha)
                            } else {
                                let p_frac = (elapsed_ms / ds.duration_ms.max(1.0)).clamp(0.0, 1.0);
                                let offset = eval_draw_dashoffset(p_frac, ds);
                                let guide = eval_guide_opacity(p_frac) * rules_alpha;
                                ((1.0 - offset).clamp(0.0, 1.0) as f64, guide, rules_alpha)
                            }
                        } else {
                            (1.0, 0.0, rules_alpha)
                        };

                        sc.ctx.set_transform(base_tf);
                        if guide_alpha > 0.005 {
                            sc.ctx.set_paint(WHITE.with_alpha(guide_alpha));
                            sc.ctx.stroke_path(&full_p);
                        }
                        if stroke_alpha > 0.005 && keep_frac > 0.005 {
                            let sub = slice_path_prefix(&full_p, keep_frac);
                            sc.ctx.set_paint(WHITE.with_alpha(stroke_alpha));
                            sc.ctx.stroke_path(&sub);
                        }
                    }
                }

                if let Some(fill_d) = active_fill
                    && active_e > 0.01
                {
                    let fp = sc.parsed(fill_d);
                    sc.ctx.set_transform(base_tf);
                    sc.ctx.set_paint(WHITE.with_alpha(active_e));
                    sc.ctx.fill_path(&fp);
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::Clock {
                stroke_width,
                dial_circle,
                static_stroke,
                origin,
                minute_path,
                hour_path,
                active_face_r,
            } => {
                let base_tf = sc.prepare(hi, stroke_width);
                let active_e = eval_cubic_bezier(EASE_SNAP, st.active_t);
                let line_alpha = if active_face_r.is_some() {
                    (1.0 - active_e).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let min_deg = (st.clock_hours as f64) * 360.0;
                let hr_deg = (st.clock_hours as f64) * 30.0;
                let min_tf = base_tf * rotate_around(origin, min_deg);
                let hr_tf = base_tf * rotate_around(origin, hr_deg);
                let min_p = sc.parsed(minute_path);
                let hr_p = sc.parsed(hour_path);

                // 1) Outline dial + hands (fades out when `RecentActive` solid face fades in)
                if line_alpha > 0.01 {
                    sc.ctx.set_paint(WHITE.with_alpha(line_alpha));
                    sc.ctx.set_transform(base_tf);
                    if let Some((cx, cy, r)) = dial_circle {
                        let c = Circle::new((cx, cy), r).to_path(0.05);
                        sc.ctx.stroke_path(&c);
                    }
                    if !static_stroke.is_empty() {
                        let sp = sc.parsed(static_stroke);
                        sc.ctx.stroke_path(&sp);
                    }
                    sc.ctx.set_transform(min_tf);
                    sc.ctx.stroke_path(&min_p);
                    sc.ctx.set_transform(hr_tf);
                    sc.ctx.stroke_path(&hr_p);
                }

                // 2) Active solid clock face with live rotated hands cleanly punched out (`DestOut`)
                if let Some(face_r) = active_face_r
                    && active_e > 0.01
                {
                    let face_c = Circle::new(origin, face_r).to_path(0.05);
                    sc.ctx.push_opacity_layer(active_e);
                    sc.ctx.set_paint(WHITE);
                    sc.ctx.set_transform(base_tf);
                    sc.ctx.fill_path(&face_c);
                    sc.ctx.push_blend_layer(BlendMode::new(Mix::Normal, Compose::DestOut));
                    sc.ctx.set_paint(WHITE);
                    sc.ctx.set_transform(min_tf);
                    sc.ctx.stroke_path(&min_p);
                    sc.ctx.set_transform(hr_tf);
                    sc.ctx.stroke_path(&hr_p);
                    sc.ctx.pop_layer(); // blend
                    sc.ctx.pop_layer(); // opacity
                }

                sc.finish(size_px, ss)
            }

            MotionPreset::ArrowPulse {
                stroke_width,
                base_stroke,
                shaft_path,
                head_path,
                duration_ms,
                retract_to,
                peak_frac,
                head_dx,
                head_dy,
                ..
            } => {
                // Smooth directional stroke-draw & arrow motion (`SaveNotes`, `ExportNotes`, `ImportPdf`, `ReopenTab`);
                // keep `ReopenTab` arrowhead grounded (no rotational tip wobble).
                let base_tf = sc.prepare(hi, stroke_width);
                if !base_stroke.is_empty() {
                    let bp = sc.parsed(base_stroke);
                    sc.ctx.set_transform(base_tf);
                    sc.ctx.stroke_path(&bp);
                }
                let pulse = if let Some(t0) = st.pulse_start {
                    let f = (((now - t0) as f32 * 1000.0) / duration_ms.max(1.0)).clamp(0.0, 1.0);
                    if f <= peak_frac {
                        eval_cubic_bezier(EASE_ARROW, f / peak_frac.max(1e-3))
                    } else {
                        1.0 - eval_cubic_bezier(
                            EASE_ARROW,
                            (f - peak_frac) / (1.0 - peak_frac).max(1e-3),
                        )
                    }
                } else {
                    0.0
                };
                let shaft_p = sc.parsed(shaft_path);
                let keep = (1.0 - retract_to * pulse).clamp(0.0, 1.0) as f64;
                let sub = slice_path_prefix(&shaft_p, keep);
                sc.ctx.set_transform(base_tf);
                sc.ctx.stroke_path(&sub);

                let head_p = sc.parsed(head_path);
                let h_tf = base_tf
                    * Affine::translate((head_dx * pulse as f64, head_dy * pulse as f64));
                sc.ctx.set_transform(h_tf);
                sc.ctx.stroke_path(&head_p);
                sc.finish(size_px, ss)
            }

            MotionPreset::Lift {
                stroke_width,
                static_fill,
                static_stroke,
                move_stroke,
                active_fill,
                underline_path,
                origin,
                hover_dx,
                hover_dy,
                hover_deg,
                curve,
                ..
            } => {
                // Layered icons with a stationary anchor (`AddLibrary`, `RemoveLibrary`, `FileAssociation`)
                // animate their secondary inner layer smoothly on hover while keeping click press rock-solid.
                // Single-body icons (`Pin`, `MarkupToggle`) stay completely grounded without body tilt/wobble,
                // preserving smooth in-place active fill & underline stroke draw.
                let base_tf = sc.prepare(hi, stroke_width);
                sc.ctx.set_transform(base_tf);
                if let Some(sf) = static_fill {
                    let p = sc.parsed(sf);
                    sc.ctx.fill_path(&p);
                }
                if let Some(ss_d) = static_stroke {
                    let p = sc.parsed(ss_d);
                    sc.ctx.stroke_path(&p);
                }

                let h = eval_cubic_bezier(curve, st.hover_t) as f64;
                let a = eval_cubic_bezier(EASE_SNAP, st.active_t) as f64;
                let has_anchor_frame = static_fill.is_some() || static_stroke.is_some();
                let grp_tf = if has_anchor_frame && h > 1e-4 {
                    base_tf
                        * Affine::translate((hover_dx * h, hover_dy * h))
                        * rotate_around(origin, hover_deg * h)
                } else {
                    base_tf
                };

                let mp = sc.parsed(move_stroke);
                sc.ctx.set_transform(grp_tf);
                sc.ctx.stroke_path(&mp);

                if let Some(af) = active_fill
                    && a > 0.01
                {
                    let fp = sc.parsed(af);
                    sc.ctx.set_paint(WHITE.with_alpha(a as f32));
                    sc.ctx.fill_path(&fp);
                    sc.ctx.set_paint(WHITE);
                }

                if let Some(ul) = underline_path {
                    // Hover peeks 63% of underline; active draws 100% smoothly in place
                    let target_keep = (h * 0.63).max(a);
                    let ul_alpha = h.max(a) as f32;
                    if ul_alpha > 0.01 && target_keep > 0.01 {
                        let up = sc.parsed(ul);
                        let sub = slice_path_prefix(&up, target_keep);
                        sc.ctx.set_transform(base_tf);
                        sc.ctx.set_paint(WHITE.with_alpha(ul_alpha));
                        sc.ctx.stroke_path(&sub);
                    }
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::Stagger {
                stroke_width,
                layers,
            } => {
                // Smooth staggered 3-layer fan-out (`layers` category icon)
                let base_tf = sc.prepare(hi, stroke_width);
                for layer in layers {
                    let lt = eval_stagger_hover(st, layer.delay_ms, layer.duration_ms, now);
                    let e = eval_cubic_bezier(EASE_SNAP, lt) as f64;
                    let lp = sc.parsed(layer.path);
                    sc.ctx.set_transform(
                        base_tf * Affine::translate((0.0, layer.hover_dy as f64 * e)),
                    );
                    sc.ctx.stroke_path(&lp);
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::Bookmark {
                stroke_width,
                base_d,
                hover_d,
            } => {
                // Smooth bottom notch deepen morph on hover + in-place solid fill on active
                let base_tf = sc.prepare(hi, stroke_width);
                let h = eval_cubic_bezier(EASE_SNAP, st.hover_t) as f64;
                let a = eval_cubic_bezier(EASE_SNAP, st.active_t);
                let p0 = sc.parsed(base_d);
                let p1 = sc.parsed(hover_d);
                let morphed = morph_bez_paths(&p0, &p1, h);
                sc.ctx.set_transform(base_tf);
                if a > 0.01 {
                    sc.ctx.set_paint(WHITE.with_alpha(a));
                    sc.ctx.fill_path(&morphed);
                    sc.ctx.set_paint(WHITE);
                }
                sc.ctx.stroke_path(&morphed);
                sc.finish(size_px, ss)
            }

            MotionPreset::Sidebar {
                stroke_width,
                frame_rect: (x, y, w, h_r, rx),
                divider_d,
                pane_closed_d,
                pane_open_d,
                arrow_expand_d,
                arrow_collapse_d,
            } => {
                let base_tf = sc.prepare(hi, stroke_width);
                let a = eval_cubic_bezier(EASE_SNAP, st.active_t) as f64;
                let h = eval_cubic_bezier(EASE_SNAP, st.hover_t);

                sc.ctx.set_transform(base_tf);
                let frame_p =
                    RoundedRect::from_rect(KRect::new(x, y, x + w, y + h_r), rx).to_path(0.05);
                sc.ctx.stroke_path(&frame_p);

                if a > 0.01 {
                    let p0 = sc.parsed(pane_closed_d);
                    let p1 = sc.parsed(pane_open_d);
                    let pane = morph_bez_paths(&p0, &p1, a);
                    sc.ctx.fill_path(&pane);
                }
                let div = sc.parsed(divider_d);
                sc.ctx.stroke_path(&div);

                if h > 0.01 {
                    // Inner directional chevron slides smoothly into place while outer frame stays fixed
                    let ae = sc.parsed(arrow_expand_d);
                    let ac = sc.parsed(arrow_collapse_d);
                    let arrow = morph_bez_paths(&ae, &ac, a);
                    let rest_dx = lerp_f64(-1.1, 1.1, a);
                    let dx = lerp_f64(rest_dx, 0.0, h as f64);
                    sc.ctx.set_transform(base_tf * Affine::translate((dx, 0.0)));
                    sc.ctx.set_paint(WHITE.with_alpha(h));
                    sc.ctx.stroke_path(&arrow);
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::Library {
                stroke_width,
                backs_idle_d,
                backs_active_d,
                third_idle_d,
                third_hover_d,
                selected_fill_d,
                ..
            } => {
                // Anchored spines thicken on active; inactive hover smoothly morphs & gently lifts the 3rd book
                // (no shaky rotational rock when already active!).
                let base_tf = sc.prepare(hi, stroke_width);
                let a = eval_cubic_bezier(EASE_SNAP, st.active_t);
                let h = eval_cubic_bezier(EASE_SNAP, st.hover_t);

                let b0 = sc.parsed(backs_idle_d);
                let b1 = sc.parsed(backs_active_d);
                let backs = morph_bez_paths(&b0, &b1, a as f64);
                sc.ctx.set_transform(base_tf);
                sc.ctx.fill_path(&backs);

                let third_alpha = (1.0 - a).clamp(0.0, 1.0);
                if third_alpha > 0.01 {
                    let inactive_h = (h * third_alpha) as f64;
                    let t0 = sc.parsed(third_idle_d);
                    let t1 = sc.parsed(third_hover_d);
                    let third = morph_bez_paths(&t0, &t1, inactive_h);
                    let vol_tf = base_tf * Affine::translate((0.0, -0.85 * inactive_h));
                    sc.ctx.set_transform(vol_tf);
                    sc.ctx.set_paint(WHITE.with_alpha(third_alpha));
                    sc.ctx.stroke_path(&third);
                }
                if a > 0.01 {
                    let sel = sc.parsed(selected_fill_d);
                    sc.ctx.set_transform(base_tf);
                    sc.ctx.set_paint(WHITE.with_alpha(a));
                    sc.ctx.fill_path(&sel);
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::NoteWall {
                stroke_width,
                tiles,
            } => {
                // 4-tile masonry rearrange morph (staggered 0ms / 52ms) on hover + smooth solid fill on active
                let base_tf = sc.prepare(hi, stroke_width);
                let a = eval_cubic_bezier(EASE_SNAP, st.active_t);
                sc.ctx.set_transform(base_tf);
                for tile in tiles {
                    let lt = eval_stagger_hover(st, tile.delay_ms, 320.0, now);
                    let e = eval_cubic_bezier(EASE_TILE, lt) as f64;
                    let p0 = sc.parsed(tile.base_d);
                    let p1 = sc.parsed(tile.hover_d);
                    let mp = morph_bez_paths(&p0, &p1, e);
                    if a > 0.01 {
                        sc.ctx.set_paint(WHITE.with_alpha(a));
                        sc.ctx.fill_path(&mp);
                        sc.ctx.set_paint(WHITE);
                    }
                    sc.ctx.stroke_path(&mp);
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::PageSpread {
                stroke_width,
                frame_rect: (x, y, w, h_r, rx),
                text_single_d,
                text_two_d,
                mid_single_d,
                mid_two_d,
                fold_single_d,
                fold_two_d,
            } => {
                let base_tf = sc.prepare(hi, stroke_width);
                sc.ctx.set_transform(base_tf);
                let frame_p =
                    RoundedRect::from_rect(KRect::new(x, y, x + w, y + h_r), rx).to_path(0.05);
                sc.ctx.stroke_path(&frame_p);

                let a = eval_cubic_bezier(EASE_FOLD, st.active_t) as f64;
                let t0 = sc.parsed(text_single_d);
                let t1 = sc.parsed(text_two_d);
                let txt = morph_bez_paths(&t0, &t1, a);
                sc.ctx.stroke_path(&txt);

                // Mid horizontal bar collapses early when going Single -> Two, returns late going back
                let mid_alpha = (1.0 - (a * 1.4).clamp(0.0, 1.0)) as f32;
                if mid_alpha > 0.01 {
                    let m0 = sc.parsed(mid_single_d);
                    let m1 = sc.parsed(mid_two_d);
                    let mid = morph_bez_paths(&m0, &m1, (a * 1.35).clamp(0.0, 1.0));
                    sc.ctx.set_paint(WHITE.with_alpha(mid_alpha));
                    sc.ctx.stroke_path(&mid);
                }
                // Center spine fold expands after mid clears
                let fold_t = ((a - 0.25) / 0.75).clamp(0.0, 1.0);
                if fold_t > 0.01 {
                    let f0 = sc.parsed(fold_single_d);
                    let f1 = sc.parsed(fold_two_d);
                    let fold = morph_bez_paths(&f0, &f1, fold_t);
                    sc.ctx.set_paint(WHITE.with_alpha(fold_t as f32));
                    sc.ctx.stroke_path(&fold);
                }
                sc.finish(size_px, ss)
            }

            MotionPreset::CloseOtherTabs {
                stroke_width,
                base_d,
                shoulder_idle_d,
                shoulder_hover_d,
                close_x_d,
            } => {
                // Anchored frame with smooth inner tab shoulder morph + subtle X fade on hover
                let base_tf = sc.prepare(hi, stroke_width);
                let h = eval_cubic_bezier(EASE_TAB, st.hover_t);
                sc.ctx.set_transform(base_tf);
                let bp = sc.parsed(base_d);
                sc.ctx.stroke_path(&bp);

                let s0 = sc.parsed(shoulder_idle_d);
                let s1 = sc.parsed(shoulder_hover_d);
                let sh = morph_bez_paths(&s0, &s1, h as f64);
                sc.ctx.stroke_path(&sh);

                let xp = sc.parsed(close_x_d);
                let x_alpha = 1.0 - 0.28 * h;
                sc.ctx.set_paint(WHITE.with_alpha(x_alpha));
                sc.ctx.stroke_path(&xp);
                sc.finish(size_px, ss)
            }

            MotionPreset::FilterReveal {
                idle_stroke_w,
                active_stroke_w,
                funnel_d,
            } => {
                let a = eval_cubic_bezier(EASE_FILTER, st.active_t);
                let sw = lerp_f64(idle_stroke_w, active_stroke_w, a as f64);
                let base_tf = sc.prepare(hi, sw);
                let fp = sc.parsed(funnel_d);
                sc.ctx.set_transform(base_tf);
                sc.ctx.stroke_path(&fp);
                if a > 0.01 {
                    let reveal_h = (hi as f64) * (a as f64);
                    sc.ctx.push_clip_rect(&KRect::new(0.0, 0.0, hi as f64, reveal_h));
                    sc.ctx.set_transform(base_tf);
                    sc.ctx.fill_path(&fp);
                    sc.ctx.pop_clip();
                }
                sc.finish(size_px, ss)
            }
        }
    })
}

fn eval_draw_dashoffset(p: f32, ds: &DrawStroke) -> f32 {
    let retract_end = ds.pause_end.clamp(0.25, 0.45);
    let pause_start = (retract_end - 0.06).max(0.24);
    if p <= pause_start {
        let u = eval_cubic_bezier(EASE_INK, p / pause_start.max(1e-3));
        u * ds.retract_to
    } else if p <= retract_end {
        ds.retract_to
    } else {
        let u = eval_cubic_bezier(EASE_INK, (p - retract_end) / (1.0 - retract_end).max(1e-3));
        ds.retract_to * (1.0 - u)
    }
}

fn eval_guide_opacity(p: f32) -> f32 {
    if p <= 0.12 {
        0.24 * eval_cubic_bezier(EASE_IN_OUT, p / 0.12)
    } else if p <= 0.86 {
        0.24
    } else {
        0.24 * (1.0 - eval_cubic_bezier(EASE_IN_OUT, (p - 0.86) / 0.14))
    }
}

fn eval_mark_tip_offset(p: f32) -> (f64, f64) {
    if p <= 0.30 {
        let u = eval_cubic_bezier(EASE_IN_OUT, p / 0.30) as f64;
        (-0.10 * u, -0.70 * u)
    } else if p <= 0.74 {
        let u = eval_cubic_bezier(EASE_IN_OUT, (p - 0.30) / 0.44) as f64;
        (lerp_f64(-0.10, 1.14, u), lerp_f64(-0.70, -0.14, u))
    } else {
        let u = eval_cubic_bezier(EASE_IN_OUT, (p - 0.74) / 0.26) as f64;
        (lerp_f64(1.14, 0.0, u), lerp_f64(-0.14, 0.0, u))
    }
}

fn eval_stagger_hover(st: &AnimSlotState, delay_ms: f32, duration_ms: f32, now: f64) -> f32 {
    if let Some(edge_t) = st.hover_edge_time {
        let elapsed_ms = (now - edge_t) as f32 * 1000.0;
        let local = ((elapsed_ms - delay_ms) / duration_ms.max(1.0)).clamp(0.0, 1.0);
        let target = if st.hover_debounced { 1.0 } else { 0.0 };
        st.hover_edge_start + (target - st.hover_edge_start) * local
    } else {
        st.hover_t
    }
}

// =============================================================================
// Public UI Entry Points
// =============================================================================

/// Paint a UI `Icon` with v5 layered vector motion if a motion preset exists,
/// falling back cleanly to the static 1:1 pixel cache when idle or when Reduce Motion is enabled.
pub fn paint_icon_animated(
    painter: &egui::Painter,
    rect: Rect,
    id: Id,
    icon: Icon,
    mut state: IconVisualState,
    color: Color32,
) {
    let ctx = painter.ctx();
    let Some(binding) = ui_motion_for(icon) else {
        paint_icon(painter, rect, icon, color);
        return;
    };
    if is_reduced_motion(ctx) {
        paint_icon(painter, rect, icon, color);
        return;
    }
    state.active |= binding.implied_active;
    if !paint_binding(painter, rect, id, binding, state, color) {
        // Steady idle pose — use zero-cost static cache!
        let static_icon = resolve_static_variant(icon, state.active);
        paint_icon(painter, rect, static_icon, color);
    }
}

/// Paint a category icon with v5 layered vector motion if the key is one of the 7 animated symbols
/// (`checklist`, `clock`, `done`, `graph`, `layers`, `mark`, `progress`).
pub fn paint_category_icon_animated(
    painter: &egui::Painter,
    rect: Rect,
    id: Id,
    icon_key: &str,
    stroke_w: f32,
    state: IconVisualState,
    color: Color32,
) {
    let ctx = painter.ctx();
    if is_reduced_motion(ctx) {
        crate::icons::paint_category_icon(painter, rect, icon_key, stroke_w, color);
        return;
    }
    if let Some(binding) = category_motion_for(icon_key)
        && paint_binding(painter, rect, id, binding, state, color)
    {
        return;
    }
    crate::icons::paint_category_icon(painter, rect, icon_key, stroke_w, color);
}

fn resolve_static_variant(icon: Icon, active: bool) -> Icon {
    use Icon::*;
    match (icon, active) {
        (Annotations | AnnotationsActive, true) => AnnotationsActive,
        (Annotations | AnnotationsActive, false) => Annotations,
        (Bookmark | BookmarkActive, true) => BookmarkActive,
        (Bookmark | BookmarkActive, false) => Bookmark,
        (Filter | FilterActive, true) => FilterActive,
        (Filter | FilterActive, false) => Filter,
        (Library | LibraryActive, true) => LibraryActive,
        (Library | LibraryActive, false) => Library,
        (MarkupToggle | MarkupActive, true) => MarkupActive,
        (MarkupToggle | MarkupActive, false) => MarkupToggle,
        (NoteWall | NoteWallActive, true) => NoteWallActive,
        (NoteWall | NoteWallActive, false) => NoteWall,
        (Pin | Pinned, true) => Pinned,
        (Pin | Pinned, false) => Pin,
        (Recent | RecentActive, true) => RecentActive,
        (Recent | RecentActive, false) => Recent,
        (Sidebar | SidebarCollapse, true) => SidebarCollapse,
        (Sidebar | SidebarCollapse, false) => Sidebar,
        (SinglePage | TwoPage, true) => TwoPage,
        (SinglePage | TwoPage, false) => SinglePage,
        _ => icon,
    }
}

fn preset_fills_on_active(preset: &MotionPreset) -> bool {
    matches!(
        preset,
        MotionPreset::Draw {
            active_fill: Some(_),
            ..
        } | MotionPreset::Clock {
            active_face_r: Some(_),
            ..
        } | MotionPreset::Lift {
            active_fill: Some(_),
            ..
        } | MotionPreset::Bookmark { .. }
            | MotionPreset::Sidebar { .. }
            | MotionPreset::Library { .. }
            | MotionPreset::NoteWall { .. }
            | MotionPreset::FilterReveal { .. }
    )
}

/// Returns `true` if a dynamic/custom frame was painted; `false` means caller should draw static icon.
fn paint_binding(
    painter: &egui::Painter,
    rect: Rect,
    id: Id,
    binding: MotionBinding,
    state: IconVisualState,
    color: Color32,
) -> bool {
    let ctx = painter.ctx();
    let now = ctx.input(|i| i.time);
    let (snapped, phys_px) = snap_icon_rect(rect, ctx.pixels_per_point());
    let store_id = Id::new("tocoreader_icon_anim_store");

    enum DrawPlan {
        UseStatic,
        UseExisting {
            tex: TextureHandle,
            active_t: f32,
        },
        RenderAndUpload {
            snapshot: AnimSlotState,
            settled_sig: Option<u64>,
            request_repaint: bool,
        },
    }

    let mut debounce_ms: Option<u64> = None;
    let plan = ctx.data_mut(|d| {
        let store = d.get_temp_mut_or_default::<IconAnimStore>(store_id);
        store.frame = store.frame.wrapping_add(1);
        let cur_frame = store.frame;
        if cur_frame.is_multiple_of(120) {
            store.sweep_stale(cur_frame);
        }

        let entry = store.states.entry(id).or_insert_with(|| {
            AnimSlotState::new(binding.group_key, state, now, cur_frame)
        });
        if entry.group_key != binding.group_key {
            *entry = AnimSlotState::new(binding.group_key, state, now, cur_frame);
        }
        let step = step_anim_state(entry, binding.preset, state, now, cur_frame);
        debounce_ms = step.debounce_wait_ms;

        if !step.is_animating && !step.needs_custom_pose {
            store.recycle_slot(id);
            return DrawPlan::UseStatic;
        }

        // Settled non-static pose (e.g. hover held still or clock resting at hour 3): reuse existing GPU texture with 0 CPU!
        if !step.is_animating
            && step.needs_custom_pose
            && let Some(slot) = store.active_slots.get_mut(&id)
            && slot.phys_px == phys_px
            && slot.settled_sig == Some(step.settled_sig)
        {
            slot.last_frame = cur_frame;
            return DrawPlan::UseExisting {
                tex: slot.tex.clone(),
                active_t: entry.active_t,
            };
        }

        let snapshot = entry.clone();
        DrawPlan::RenderAndUpload {
            snapshot,
            settled_sig: (!step.is_animating).then_some(step.settled_sig),
            request_repaint: step.is_animating,
        }
    });

    if let Some(ms) = debounce_ms {
        ctx.request_repaint_after(std::time::Duration::from_millis(ms));
    }

    let fills_on_active = preset_fills_on_active(binding.preset);
    match plan {
        DrawPlan::UseStatic => false,
        DrawPlan::UseExisting { tex, active_t } => {
            let tint = if fills_on_active {
                optical_filled_tint(color, eval_cubic_bezier(EASE_SNAP, active_t))
            } else {
                color
            };
            painter.image(
                tex.id(),
                snapped,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
            true
        }
        DrawPlan::RenderAndUpload {
            snapshot,
            settled_sig,
            request_repaint,
        } => {
            let img = rasterize_preset_frame(binding.preset, &snapshot, state.value, now, phys_px);
            // Pull a pooled handle under lock, then mutate/create GPU texture OUTSIDE ctx.data_mut
            // to guarantee zero nested egui::Context lock contention!
            let (reusable, next_idx) = ctx.data_mut(|d| {
                let store = d.get_temp_mut_or_default::<IconAnimStore>(store_id);
                (store.take_reusable_tex(id, phys_px), store.active_slots.len())
            });
            let tex = if let Some(mut existing) = reusable {
                existing.set(img, TextureOptions::LINEAR);
                existing
            } else {
                ctx.load_texture(
                    format!("tr_anim_pool_{phys_px}_{next_idx}"),
                    img,
                    TextureOptions::LINEAR,
                )
            };
            ctx.data_mut(|d| {
                let store = d.get_temp_mut_or_default::<IconAnimStore>(store_id);
                store.store_slot(id, phys_px, tex.clone(), settled_sig);
            });
            let tint = if fills_on_active {
                optical_filled_tint(color, eval_cubic_bezier(EASE_SNAP, snapshot.active_t))
            } else {
                color
            };
            painter.image(
                tex.id(),
                snapped,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
            if request_repaint {
                ctx.request_repaint();
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon_motion_data::ALL_TEST_PRESETS;

    #[test]
    fn all_32_v5_motion_presets_render_mid_animation_and_benchmark_speed() {
        let mut total_frames = 0usize;
        let t0 = std::time::Instant::now();
        for &(name, preset) in ALL_TEST_PRESETS {
            let mut st = AnimSlotState::new(
                name,
                IconVisualState {
                    active: false,
                    hovered: true,
                    down: false,
                    value: None,
                },
                0.0,
                1,
            );
            st.hover_debounced = true;
            st.hover_t = 0.55;
            st.active_t = 0.50;
            st.down_t = 0.25;
            st.hover_edge_time = Some(0.0);
            st.pulse_start = Some(0.0);
            st.clock_hours = 0.35;

            let img = rasterize_preset_frame(preset, &st, None, 0.22, 20);
            assert_eq!(img.size, [20, 20], "{name} wrong size");
            let painted = img.pixels.iter().filter(|p| p.a() > 40).count();
            assert!(painted > 4, "{name} rendered blank mid-animation");
            total_frames += 1;
        }
        let elapsed_us = t0.elapsed().as_micros();
        let per_icon_us = elapsed_us / total_frames.max(1) as u128;
        println!(
            "v5 layered icon raster benchmark: {total_frames} presets @ 20px (4x SSAA 80x80) in {elapsed_us}us ({per_icon_us}us/icon)"
        );
    }

    #[test]
    fn clock_keeps_cumulative_angle_across_hovers_without_snapping_back() {
        let preset = ui_motion_for(Icon::Recent).unwrap().preset;
        let mut st = AnimSlotState::new("Recent", IconVisualState::default(), 0.0, 1);

        // Hover < 60ms must NOT trigger clock yet (debounce works)
        let r0 = step_anim_state(
            &mut st,
            preset,
            IconVisualState {
                hovered: true,
                ..Default::default()
            },
            0.03,
            2,
        );
        assert!(r0.debounce_wait_ms.is_some());
        assert_eq!(st.clock_target_hours, 0.0);

        // Hold hover past 60ms -> advances target to 1.0 hour
        let r1 = step_anim_state(
            &mut st,
            preset,
            IconVisualState {
                hovered: true,
                ..Default::default()
            },
            0.10,
            3,
        );
        assert!(r1.is_animating);
        assert!((st.clock_target_hours - 1.0).abs() < 1e-4);

        // Advance time past 1.05s and leave hover -> stays cleanly at 1.0 hour (no snap back to 0!)
        let r2 = step_anim_state(
            &mut st,
            preset,
            IconVisualState {
                hovered: false,
                ..Default::default()
            },
            1.30,
            4,
        );
        assert!(!r2.is_animating);
        assert!((st.clock_hours - 1.0).abs() < 1e-4);
        assert!(r2.needs_custom_pose, "resting clock at hour 1 must keep settled custom texture");
    }

    #[test]
    fn layered_hover_animations_active_without_click_wobble() {
        // 1) Restored layered animations (NoteWall, Bookmark, ArrowPulse, Library inactive) animate on hover
        for icon in [Icon::NoteWall, Icon::Bookmark, Icon::SaveNotes, Icon::Library] {
            let preset = ui_motion_for(icon).unwrap().preset;
            let mut st = AnimSlotState::new("test", IconVisualState::default(), 0.0, 1);
            let _ = step_anim_state(
                &mut st,
                preset,
                IconVisualState {
                    hovered: true,
                    ..Default::default()
                },
                0.02,
                2,
            );
            let res = step_anim_state(
                &mut st,
                preset,
                IconVisualState {
                    hovered: true,
                    ..Default::default()
                },
                0.10,
                3,
            );
            assert!(res.is_animating, "{icon:?} layered hover animation should run");
        }

        // 2) Click press (`down: true`) never introduces press-down wobble, and Pin stays steady on hover
        let pin_preset = ui_motion_for(Icon::Pin).unwrap().preset;
        let mut pin_st = AnimSlotState::new("Pin", IconVisualState::default(), 0.0, 1);
        let pin_res = step_anim_state(
            &mut pin_st,
            pin_preset,
            IconVisualState {
                hovered: true,
                down: true,
                ..Default::default()
            },
            0.10,
            2,
        );
        assert_eq!(pin_st.down_t, 0.0, "click press must not wobble");
        assert!(!pin_res.is_animating, "Pin must not tilt/rock on hover");
    }
}
