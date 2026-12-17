//! Structured parametric layered animation definitions for TocoReader v5 icons.
//!
//! Covers all 32 logical animation groups (42 v5 animated SVGs: 25 UI groups + 7 category groups)
//! using zero runtime CSS parsing. Future v6/v7 icon updates simply update or append entries here.
#![allow(dead_code)]

use crate::icons::Icon;

#[derive(Clone, Copy, Debug)]
pub struct CubicBezier(pub f32, pub f32, pub f32, pub f32);

pub const EASE_SNAP: CubicBezier = CubicBezier(0.20, 0.80, 0.24, 1.0);
pub const EASE_INK: CubicBezier = CubicBezier(0.42, 0.00, 0.22, 1.0);
pub const EASE_CLOCK: CubicBezier = CubicBezier(0.34, 0.04, 0.28, 1.0);
pub const EASE_LIFT: CubicBezier = CubicBezier(0.30, 0.04, 0.16, 1.0);
pub const EASE_ARROW: CubicBezier = CubicBezier(0.31, 0.08, 0.28, 1.0);
pub const EASE_TILE: CubicBezier = CubicBezier(0.28, 0.04, 0.18, 1.0);
pub const EASE_FOLD: CubicBezier = CubicBezier(0.25, 0.06, 0.21, 0.99);
pub const EASE_FILTER: CubicBezier = CubicBezier(0.38, 0.00, 0.21, 1.0);
pub const EASE_TAB: CubicBezier = CubicBezier(0.34, 0.04, 0.19, 1.0);
pub const EASE_IN_OUT: CubicBezier = CubicBezier(0.42, 0.00, 0.58, 1.0);

#[derive(Clone, Copy, Debug)]
pub struct DrawStroke {
    pub path: &'static str,
    pub delay_ms: f32,
    pub duration_ms: f32,
    pub retract_to: f32,
    pub pause_end: f32,
    pub value_start: f32,
    pub value_span: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct StaggerLayer {
    pub path: &'static str,
    pub hover_dy: f32,
    pub delay_ms: f32,
    pub duration_ms: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct NoteTileMorph {
    pub base_d: &'static str,
    pub hover_d: &'static str,
    pub delay_ms: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum MotionPreset {
    /// Staggered stroke-draw pulse with subtle 0.24 guide track and optional active solid overlay.
    Draw {
        stroke_width: f64,
        base_stroke: &'static str,
        strokes: &'static [DrawStroke],
        active_fill: Option<&'static str>,
        /// Optional moving tip path (used by `mark` highlighter).
        tip_path: Option<&'static str>,
        /// Hover-only reveal mode (e.g. `InsertPages`: hidden at rest, draws in on hover).
        reveal_on_hover: bool,
    },
    /// 12:1 coupled clock hands with persistent cumulative angle + optional active cutout face.
    Clock {
        stroke_width: f64,
        /// Optional circle `(cx, cy, r)` for the outline dial.
        dial_circle: Option<(f64, f64, f64)>,
        /// Optional static strokes (arc / arrow / close mark).
        static_stroke: &'static str,
        origin: (f64, f64),
        minute_path: &'static str,
        hour_path: &'static str,
        /// Active solid face circle radius (`Recent`/`RecentActive`) with live rotated hand cutout.
        active_face_r: Option<f64>,
    },
    /// Arrow shaft retract + head kick pulse on hover (`SaveNotes`, `ExportNotes`, `ImportPdf`, `ReopenTab`).
    ArrowPulse {
        stroke_width: f64,
        base_stroke: &'static str,
        shaft_path: &'static str,
        head_path: &'static str,
        duration_ms: f32,
        retract_to: f32,
        peak_frac: f32,
        head_origin: (f64, f64),
        head_dx: f64,
        head_dy: f64,
        head_deg: f64,
    },
    /// Tactile hover lift/tilt + optional 80ms press-down + optional active fill & underline.
    Lift {
        stroke_width: f64,
        static_fill: Option<&'static str>,
        static_stroke: Option<&'static str>,
        move_stroke: &'static str,
        active_fill: Option<&'static str>,
        underline_path: Option<&'static str>,
        origin: (f64, f64),
        hover_dx: f64,
        hover_dy: f64,
        hover_deg: f64,
        active_hover_dx: f64,
        active_hover_dy: f64,
        active_hover_deg: f64,
        down_dx: f64,
        down_dy: f64,
        duration_ms: f32,
        curve: CubicBezier,
    },
    /// Vertical staggered fan-out on hover (`layers`).
    Stagger {
        stroke_width: f64,
        layers: &'static [StaggerLayer],
    },
    /// Bookmark ribbon: notch deepens on hover + fills solid on active.
    Bookmark {
        stroke_width: f64,
        base_d: &'static str,
        hover_d: &'static str,
    },
    /// Sidebar panel: left pane slides in on active + directional chevron reveals on hover.
    Sidebar {
        stroke_width: f64,
        frame_rect: (f64, f64, f64, f64, f64),
        divider_d: &'static str,
        pane_closed_d: &'static str,
        pane_open_d: &'static str,
        arrow_expand_d: &'static str,
        arrow_collapse_d: &'static str,
    },
    /// Library shelves: backs thicken on active + third book morphs/lifts on hover & swaps to filled volume.
    Library {
        stroke_width: f64,
        backs_idle_d: &'static str,
        backs_active_d: &'static str,
        third_idle_d: &'static str,
        third_hover_d: &'static str,
        selected_fill_d: &'static str,
        volume_origin: (f64, f64),
    },
    /// NoteWall 4-tile masonry rearrange on hover + solid fill on active.
    NoteWall {
        stroke_width: f64,
        tiles: &'static [NoteTileMorph],
    },
    /// SinglePage <-> TwoPage continuous fold morph on active.
    PageSpread {
        stroke_width: f64,
        frame_rect: (f64, f64, f64, f64, f64),
        text_single_d: &'static str,
        text_two_d: &'static str,
        mid_single_d: &'static str,
        mid_two_d: &'static str,
        fold_single_d: &'static str,
        fold_two_d: &'static str,
    },
    /// CloseOtherTabs shoulder morph + subtle X fade on hover.
    CloseOtherTabs {
        stroke_width: f64,
        base_d: &'static str,
        shoulder_idle_d: &'static str,
        shoulder_hover_d: &'static str,
        close_x_d: &'static str,
    },
    /// Filter funnel: vertical top-to-bottom clip reveal + stroke weight refinement on active.
    FilterReveal {
        idle_stroke_w: f64,
        active_stroke_w: f64,
        funnel_d: &'static str,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct MotionBinding {
    /// Canonical motion group key (shared by paired idle/active icons).
    pub group_key: &'static str,
    /// When a caller passes an `*Active` / `Pinned` / `SidebarCollapse` / `TwoPage` variant directly,
    /// this supplies the default `active` state so transitions animate seamlessly.
    pub implied_active: bool,
    pub preset: &'static MotionPreset,
}

// =============================================================================
// 1. Draw Presets (10 groups)
// =============================================================================

static ANNOTATIONS_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.81,
    base_stroke: "M4.76 7.19C4.76 4.33 6.05 3.02 8.89 3.02H15.95C18.79 3.02 20.1 4.33 20.1 7.19V16.81C20.1 19.67 18.79 20.98 15.95 20.98H8.89C6.05 20.98 4.76 19.67 4.76 16.81ZM2.7 8.24H6.93M2.7 15.76H6.93",
    strokes: &[
        DrawStroke {
            path: "M10.73 9.74H16.13",
            delay_ms: 0.0,
            duration_ms: 480.0,
            retract_to: 0.92,
            pause_end: 0.32,
            value_start: 0.0,
            value_span: 0.77,
        },
        DrawStroke {
            path: "M10.73 14.2H14.48",
            delay_ms: 60.0,
            duration_ms: 480.0,
            retract_to: 0.92,
            pause_end: 0.32,
            value_start: 0.23,
            value_span: 0.77,
        },
    ],
    active_fill: Some("M4.76 7.19C4.76 4.33 6.05 3.02 8.89 3.02H15.95C18.79 3.02 20.1 4.33 20.1 7.19V16.81C20.1 19.67 18.79 20.98 15.95 20.98H8.89C6.05 20.98 4.76 19.67 4.76 16.81ZM16.13 8.85L10.73 8.85C10.23 8.85 9.84 9.24 9.84 9.74L9.84 9.74C9.84 10.24 10.23 10.63 10.73 10.63L16.13 10.63C16.63 10.63 17.02 10.24 17.02 9.74L17.02 9.74C17.02 9.24 16.63 8.85 16.13 8.85ZM14.48 13.31L10.73 13.31C10.23 13.31 9.84 13.7 9.84 14.2L9.84 14.2C9.84 14.7 10.23 15.09 10.73 15.09L14.48 15.09C14.98 15.09 15.37 14.7 15.37 14.2L15.37 14.2C15.37 13.7 14.98 13.31 14.48 13.31Z"),
    tip_path: None,
    reveal_on_hover: false,
};

static CATEGORIZE_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.88,
    base_stroke: "M12.69 6.6C11.97 6.43 11.55 5.99 10.99 5.24C10.2 4.17 9.54 3.79 8.18 3.79H7.33C4.08 3.79 2.69 5.18 2.69 8.43V15.79C2.69 19.03 4.06 20.4 7.31 20.4H16.55C19.8 20.4 21.17 19.03 21.17 15.79V11.38",
    strokes: &[DrawStroke {
        path: "M15.71 5.65L17.56 7.5Q17.97 7.91 18.39 7.49L22.02 3.7",
        delay_ms: 0.0,
        duration_ms: 485.0,
        retract_to: 1.0,
        pause_end: 0.40,
        value_start: 0.0,
        value_span: 1.0,
    }],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static EMBED_PDF_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.84,
    base_stroke: "M9.25 20.99H7.5C4.61 20.99 3.35 19.73 3.35 16.84V7.04C3.35 4.25 4.61 2.95 7.5 2.95H12.21C13.4 2.95 14.19 3.23 15.05 4.09L18.21 7.25Q19.25 8.29 18.12 8.29H15.1C13.37 8.29 12.57 7.53 12.57 5.76V3.19",
    strokes: &[DrawStroke {
        path: "M13.37 17.68L15.98 20.29Q16.49 20.8 16.99 20.27L21.81 14.61",
        delay_ms: 0.0,
        duration_ms: 485.0,
        retract_to: 1.0,
        pause_end: 0.40,
        value_start: 0.0,
        value_span: 1.0,
    }],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static NEW_AND_ASSIGN_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.82,
    base_stroke: "M12.69 6.6C11.97 6.43 11.55 5.99 10.99 5.24C10.2 4.17 9.54 3.79 8.18 3.79H7.33C4.08 3.79 2.69 5.18 2.69 8.43V15.79C2.69 19.03 4.06 20.4 7.31 20.4H16.55C19.8 20.4 21.17 19.03 21.17 15.79V11.38M15.93 5.6h6.06M18.96 2.57v6.06",
    strokes: &[DrawStroke {
        path: "M8.13 13.43L10.24 15.53Q10.75 16.03 11.26 15.53L15.37 11.4",
        delay_ms: 0.0,
        duration_ms: 485.0,
        retract_to: 1.0,
        pause_end: 0.40,
        value_start: 0.0,
        value_span: 1.0,
    }],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static SORT_COUNT_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.9,
    base_stroke: "M18.25 4.15v15.3m-3.38-3.14 2.8 2.8q.58.58 1.16 0l2.8-2.8",
    strokes: &[
        DrawStroke {
            path: "M3.3 18.55V5.45",
            delay_ms: 0.0,
            duration_ms: 465.0,
            retract_to: 0.72,
            pause_end: 0.34,
            value_start: 0.0,
            value_span: 0.68,
        },
        DrawStroke {
            path: "M7.35 18.55V9.4",
            delay_ms: 46.0,
            duration_ms: 465.0,
            retract_to: 0.72,
            pause_end: 0.34,
            value_start: 0.16,
            value_span: 0.68,
        },
        DrawStroke {
            path: "M11.4 18.55V13.35",
            delay_ms: 92.0,
            duration_ms: 465.0,
            retract_to: 0.72,
            pause_end: 0.34,
            value_start: 0.32,
            value_span: 0.68,
        },
    ],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static INSERT_PAGES_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.88,
    base_stroke: "M9.25 20.99H7.5C4.61 20.99 3.35 19.73 3.35 16.84V7.04C3.35 4.25 4.61 2.95 7.5 2.95H12.21C13.4 2.95 14.19 3.23 15.05 4.09L18.21 7.25Q19.25 8.29 18.12 8.29H15.1C13.37 8.29 12.57 7.53 12.57 5.76V3.19M13.27 16.95h8.12M17.33 12.89v8.12",
    strokes: &[DrawStroke {
        path: "M7.16 12.02H11.48",
        delay_ms: 0.0,
        duration_ms: 230.0,
        retract_to: 1.0,
        pause_end: 0.0,
        value_start: 0.0,
        value_span: 1.0,
    }],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: true,
};

static CAT_DONE_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.8,
    base_stroke: "M2.7 12a9.3 9.3 0 1 0 18.6 0 9.3 9.3 0 1 0-18.6 0Z",
    strokes: &[DrawStroke {
        path: "M7.45 12.2l3.05 3.04 6.1-6.35",
        delay_ms: 0.0,
        duration_ms: 485.0,
        retract_to: 1.0,
        pause_end: 0.40,
        value_start: 0.0,
        value_span: 1.0,
    }],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static CAT_CHECKLIST_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.9,
    base_stroke: "M12.4 7H21M12.4 17.1H21",
    strokes: &[
        DrawStroke {
            path: "M3 6.6l2.05 2.05L8.65 5",
            delay_ms: 0.0,
            duration_ms: 462.0,
            retract_to: 1.0,
            pause_end: 0.40,
            value_start: 0.0,
            value_span: 0.48,
        },
        DrawStroke {
            path: "M3 16.8l2.05 2.05 3.6-3.65",
            delay_ms: 60.0,
            duration_ms: 462.0,
            retract_to: 1.0,
            pause_end: 0.40,
            value_start: 0.52,
            value_span: 0.48,
        },
    ],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static CAT_GRAPH_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.9,
    base_stroke: "M3.1 19.8h17.8",
    strokes: &[
        DrawStroke {
            path: "M5.75 15.6V9.45",
            delay_ms: 0.0,
            duration_ms: 485.0,
            retract_to: 0.72,
            pause_end: 0.34,
            value_start: 0.0,
            value_span: 0.68,
        },
        DrawStroke {
            path: "M12 15.6V3.6",
            delay_ms: 49.0,
            duration_ms: 485.0,
            retract_to: 0.72,
            pause_end: 0.34,
            value_start: 0.16,
            value_span: 0.68,
        },
        DrawStroke {
            path: "M18.25 15.6V6.35",
            delay_ms: 98.0,
            duration_ms: 485.0,
            retract_to: 0.72,
            pause_end: 0.34,
            value_start: 0.32,
            value_span: 0.68,
        },
    ],
    active_fill: None,
    tip_path: None,
    reveal_on_hover: false,
};

static CAT_MARK_PRESET: MotionPreset = MotionPreset::Draw {
    stroke_width: 1.88,
    base_stroke: "",
    strokes: &[DrawStroke {
        path: "M13.72 20.35H20.81",
        delay_ms: 0.0,
        duration_ms: 500.0,
        retract_to: 0.92,
        pause_end: 0.30,
        value_start: 0.0,
        value_span: 1.0,
    }],
    active_fill: None,
    tip_path: Some("M4.68 14.65L15.33 4C16.84 2.49 18.67 2.5 20.03 3.86C21.39 5.22 21.4 7.05 19.89 8.56L9.24 19.21C8.52 19.93 7.86 20.21 6.89 20.4L4.77 20.81C3.54 21.05 2.84 20.35 3.08 19.12L3.49 17C3.68 16.03 3.96 15.37 4.68 14.65ZM13.56 5.77L18.12 10.33"),
    reveal_on_hover: false,
};

// =============================================================================
// 2. Clock Presets (5 groups)
// =============================================================================

static RECENT_PRESET: MotionPreset = MotionPreset::Clock {
    stroke_width: 1.84,
    dial_circle: Some((12.0, 12.0, 9.22)),
    static_stroke: "",
    origin: (12.0, 12.0),
    minute_path: "M12 12V6.55",
    hour_path: "M12 12L15.897 14.25",
    active_face_r: Some(10.14),
};

static REMOVE_RECENT_PRESET: MotionPreset = MotionPreset::Clock {
    stroke_width: 1.84,
    dial_circle: None,
    static_stroke: "M12.47 3.28A8.92 8.92 0 1 0 20.5 11.74M16.6 3.24L21.32 7.96M21.32 3.24L16.6 7.96",
    origin: (11.59, 12.15),
    minute_path: "M11.59 12.15V7.28",
    hour_path: "M11.59 12.15L14.907 14.065",
    active_face_r: None,
};

static SORT_RECENT_PRESET: MotionPreset = MotionPreset::Clock {
    stroke_width: 1.86,
    dial_circle: Some((7.55, 12.12, 5.18)),
    static_stroke: "M18.52 5.22V18.61M15.33 15.7L17.91 18.28Q18.52 18.89 19.13 18.28L21.71 15.7",
    origin: (7.55, 12.12),
    minute_path: "M7.55 12.12V9.35",
    hour_path: "M7.55 12.12L9.49 13.24",
    active_face_r: None,
};

static CAT_CLOCK_PRESET: MotionPreset = MotionPreset::Clock {
    stroke_width: 1.84,
    dial_circle: Some((12.0, 12.0, 9.22)),
    static_stroke: "",
    origin: (12.0, 12.0),
    minute_path: "M12 12V6.55",
    hour_path: "M12 12L15.897 14.25",
    active_face_r: None,
};

static CAT_PROGRESS_PRESET: MotionPreset = MotionPreset::Clock {
    stroke_width: 1.9,
    dial_circle: None,
    static_stroke: "M12 2.7a9.3 9.3 0 1 1-9.3 9.3M3.58 8.07q.42-.93 1.18-1.94M7.2 4.04q.9-.54 1.61-.78",
    origin: (12.0, 12.0),
    minute_path: "M12 12V6.5",
    hour_path: "M12 12H16.25",
    active_face_r: None,
};

// =============================================================================
// 3. ArrowPulse Presets (4 groups)
// =============================================================================

static SAVE_NOTES_PRESET: MotionPreset = MotionPreset::ArrowPulse {
    stroke_width: 1.84,
    base_stroke: "M10.8 20.88H8.7C5.89 20.88 4.53 19.56 4.53 16.71V7.29C4.53 4.46 5.87 3.13 8.7 3.13H15.93C18.73 3.13 20.11 4.46 20.11 7.29V9.78M2.47 8.25H6.69M2.47 15.75H6.69",
    shaft_path: "M17.71 12.24V20.81",
    head_path: "M14.17 17.58L17.13 20.54Q17.71 21.12 18.29 20.54L21.25 17.58",
    duration_ms: 435.0,
    retract_to: 0.25,
    peak_frac: 0.34,
    head_origin: (17.71, 18.0),
    head_dx: 0.0,
    head_dy: -2.14,
    head_deg: 0.0,
};

static EXPORT_NOTES_PRESET: MotionPreset = MotionPreset::ArrowPulse {
    stroke_width: 1.84,
    base_stroke: "M12 3.13H8.7C5.87 3.13 4.53 4.46 4.53 7.29V16.71C4.53 19.56 5.89 20.88 8.7 20.88H15.93C18.73 20.88 20.11 19.56 20.11 16.71V11.83M2.47 8.25H6.69M2.47 15.75H6.69",
    shaft_path: "M14.88 9.06L21.14 2.8",
    head_path: "M16.12 2.8H20.56Q21.14 2.8 21.14 3.38V7.82",
    duration_ms: 435.0,
    retract_to: 0.25,
    peak_frac: 0.34,
    head_origin: (19.0, 5.0),
    head_dx: -1.57,
    head_dy: 1.57,
    head_deg: 0.0,
};

static IMPORT_PDF_PRESET: MotionPreset = MotionPreset::ArrowPulse {
    stroke_width: 1.84,
    base_stroke: "M9.25 20.99H7.5C4.61 20.99 3.35 19.73 3.35 16.84V7.04C3.35 4.25 4.61 2.95 7.5 2.95H12.21C13.4 2.95 14.19 3.23 15.05 4.09L18.21 7.25Q19.25 8.29 18.12 8.29H15.1C13.37 8.29 12.57 7.53 12.57 5.76V3.19",
    shaft_path: "M17.71 12.24V20.81",
    head_path: "M14.17 17.58L17.13 20.54Q17.71 21.12 18.29 20.54L21.25 17.58",
    duration_ms: 435.0,
    retract_to: 0.25,
    peak_frac: 0.34,
    head_origin: (17.71, 18.0),
    head_dx: 0.0,
    head_dy: -2.14,
    head_deg: 0.0,
};

static REOPEN_TAB_PRESET: MotionPreset = MotionPreset::ArrowPulse {
    stroke_width: 2.01,
    base_stroke: "",
    shaft_path: "M20.5 9.27C19.3 5.72 16.09 3.39 12.06 3.39C7.19 3.39 3.27 7.22 3.27 12C3.27 16.78 7.19 20.61 12.06 20.61C15.98 20.61 19.08 18.36 20.38 14.98",
    head_path: "M20.69 4.19V8.86Q20.69 9.55 20 9.55H15.27",
    duration_ms: 485.0,
    retract_to: 0.32,
    peak_frac: 0.30,
    head_origin: (20.69, 9.55),
    head_dx: 0.0,
    head_dy: 0.0,
    head_deg: -6.0,
};

// =============================================================================
// 4. Lift Presets (5 groups)
// =============================================================================

static PIN_PRESET: MotionPreset = MotionPreset::Lift {
    stroke_width: 1.92,
    static_fill: None,
    static_stroke: None,
    move_stroke: "M15.67 4.37C14.03 2.74 11.91 4.24 12.34 6.16C12.51 6.93 12.45 7.35 11.81 7.84L10.97 8.49C10.22 9.06 9.44 9.03 8.17 8.59C6.63 8.05 5.56 8.19 4.88 8.86C4.33 9.42 4.4 10.23 5.05 10.88L13.12 18.95C13.77 19.6 14.58 19.67 15.14 19.12C15.81 18.44 15.95 17.37 15.41 15.83C14.97 14.56 14.94 13.78 15.51 13.03L16.16 12.19C16.65 11.55 17.07 11.49 17.84 11.66C19.76 12.09 21.26 9.97 19.63 8.33ZM9.11 14.89L3.93 20.07",
    active_fill: Some("M15.67 4.37C14.03 2.74 11.91 4.24 12.34 6.16C12.51 6.93 12.45 7.35 11.81 7.84L10.97 8.49C10.22 9.06 9.44 9.03 8.17 8.59C6.63 8.05 5.56 8.19 4.88 8.86C4.33 9.42 4.4 10.23 5.05 10.88L13.12 18.95C13.77 19.6 14.58 19.67 15.14 19.12C15.81 18.44 15.95 17.37 15.41 15.83C14.97 14.56 14.94 13.78 15.51 13.03L16.16 12.19C16.65 11.55 17.07 11.49 17.84 11.66C19.76 12.09 21.26 9.97 19.63 8.33Z"),
    underline_path: None,
    origin: (3.93, 20.07),
    hover_dx: 0.63,
    hover_dy: -0.63,
    hover_deg: -6.0,
    active_hover_dx: 0.68,
    active_hover_dy: -0.68,
    active_hover_deg: 0.0,
    down_dx: -0.5,
    down_dy: 0.5,
    duration_ms: 200.0,
    curve: EASE_SNAP,
};

static MARKUP_TOGGLE_PRESET: MotionPreset = MotionPreset::Lift {
    stroke_width: 1.89,
    static_fill: None,
    static_stroke: None,
    move_stroke: "M4.68 14.65L15.33 4C16.84 2.49 18.67 2.5 20.03 3.86C21.39 5.22 21.4 7.05 19.89 8.56L9.24 19.21C8.52 19.93 7.86 20.21 6.89 20.4L4.77 20.81C3.54 21.05 2.84 20.35 3.08 19.12L3.49 17C3.68 16.03 3.96 15.37 4.68 14.65ZM13.56 5.77L18.12 10.33",
    active_fill: Some("M4.68 14.65L13.56 5.77L18.12 10.33L9.24 19.21Z"),
    underline_path: Some("M13.77 20.31H20.92"),
    origin: (4.0, 20.0),
    hover_dx: 0.76,
    hover_dy: 0.0,
    hover_deg: -4.0,
    active_hover_dx: 0.76,
    active_hover_dy: 0.0,
    active_hover_deg: -4.0,
    down_dx: 0.0,
    down_dy: 0.0,
    duration_ms: 185.0,
    curve: EASE_SNAP,
};

static ADD_LIBRARY_PRESET: MotionPreset = MotionPreset::Lift {
    stroke_width: 1.9,
    static_fill: Some("M4.14 3.39L4.14 3.39C4.77 3.39 5.26 3.88 5.26 4.51L5.26 19.58C5.26 20.21 4.77 20.7 4.14 20.7L4.14 20.7C3.51 20.7 3.02 20.21 3.02 19.58L3.02 4.51C3.02 3.88 3.51 3.39 4.14 3.39Z"),
    static_stroke: Some("M16.015 5.24h6.03M19.03 2.225v6.03"),
    move_stroke: "M9.29 6.87L10.81 6.35C12 5.94 13.26 6.55 13.66 7.74L16.87 17.04C17.27 18.22 16.66 19.48 15.48 19.89L13.95 20.41C12.76 20.82 11.51 20.2 11.11 19.02L7.9 9.72C7.5 8.54 8.1 7.28 9.29 6.87ZM8.87 11.79L14.17 9.96",
    active_fill: None,
    underline_path: None,
    origin: (11.05, 8.65),
    hover_dx: -0.18,
    hover_dy: 0.08,
    hover_deg: 10.0,
    active_hover_dx: -0.18,
    active_hover_dy: 0.08,
    active_hover_deg: 10.0,
    down_dx: 0.0,
    down_dy: 0.0,
    duration_ms: 260.0,
    curve: EASE_LIFT,
};

static REMOVE_LIBRARY_PRESET: MotionPreset = MotionPreset::Lift {
    stroke_width: 1.9,
    static_fill: Some("M4.14 3.39L4.14 3.39C4.77 3.39 5.26 3.88 5.26 4.51L5.26 19.58C5.26 20.21 4.77 20.7 4.14 20.7L4.14 20.7C3.51 20.7 3.02 20.21 3.02 19.58L3.02 4.51C3.02 3.88 3.51 3.39 4.14 3.39Z"),
    static_stroke: Some("M16.015 5.24h6.03"),
    move_stroke: "M9.29 6.87L10.81 6.35C12 5.94 13.26 6.55 13.66 7.74L16.87 17.04C17.27 18.22 16.66 19.48 15.48 19.89L13.95 20.41C12.76 20.82 11.51 20.2 11.11 19.02L7.9 9.72C7.5 8.54 8.1 7.28 9.29 6.87ZM8.87 11.79L14.17 9.96",
    active_fill: None,
    underline_path: None,
    origin: (11.05, 8.65),
    hover_dx: -0.10,
    hover_dy: 0.12,
    hover_deg: -10.0,
    active_hover_dx: -0.10,
    active_hover_dy: 0.12,
    active_hover_deg: -10.0,
    down_dx: 0.0,
    down_dy: 0.0,
    duration_ms: 260.0,
    curve: EASE_LIFT,
};

static FILE_ASSOC_PRESET: MotionPreset = MotionPreset::Lift {
    stroke_width: 1.8,
    static_fill: None,
    static_stroke: Some("M9.25 20.99H7.5C4.61 20.99 3.35 19.73 3.35 16.84V7.04C3.35 4.25 4.61 2.95 7.5 2.95H12.21C13.4 2.95 14.19 3.23 15.05 4.09L18.21 7.25Q19.25 8.29 18.12 8.29H15.1C13.37 8.29 12.57 7.53 12.57 5.76V3.19"),
    move_stroke: "M12.68 14.91V15.19C12.68 17.55 14.19 18.96 16.91 18.96C19.63 18.96 21.14 17.55 21.14 15.19V14.91ZM14.39 14.91V12.05M19.43 14.91V12.05M16.91 18.96V21.63",
    active_fill: None,
    underline_path: None,
    origin: (16.91, 16.0),
    hover_dx: 0.0,
    hover_dy: 0.87,
    hover_deg: 0.0,
    active_hover_dx: 0.0,
    active_hover_dy: 0.87,
    active_hover_deg: 0.0,
    down_dx: 0.0,
    down_dy: -0.24,
    duration_ms: 220.0,
    curve: EASE_SNAP,
};

// =============================================================================
// 5. Stagger Preset (1 group)
// =============================================================================

static CAT_LAYERS_PRESET: MotionPreset = MotionPreset::Stagger {
    stroke_width: 1.8,
    layers: &[
        StaggerLayer {
            path: "M3 7.2 11 3.1q1-.5 2 0l8 4.1q1.17.6 0 1.2l-8 4.1q-1 .5-2 0L3 8.4q-1.17-.6 0-1.2Z",
            hover_dy: -1.21,
            delay_ms: 0.0,
            duration_ms: 265.0,
        },
        StaggerLayer {
            path: "M2.7 12.4l8.3 4.2q1 .5 2 0l8.3-4.2",
            hover_dy: -0.25,
            delay_ms: 41.0,
            duration_ms: 265.0,
        },
        StaggerLayer {
            path: "M2.7 16.75l8.3 4.2q1 .5 2 0l8.3-4.2",
            hover_dy: 0.72,
            delay_ms: 82.0,
            duration_ms: 265.0,
        },
    ],
};

// =============================================================================
// 6. Morph & Reveal Presets (7 groups)
// =============================================================================

static BOOKMARK_PRESET: MotionPreset = MotionPreset::Bookmark {
    stroke_width: 1.9,
    base_d: "M4.95 6.55q0-3.6 3.6-3.6h6.9q3.6 0 3.6 3.6v13.13c0 1.2-1 1.65-2.05.98l-4-2.56q-1-.64-2 0l-4 2.56c-1.05.67-2.05.22-2.05-.98Z",
    hover_d: "M4.95 6.55q0-3.6 3.6-3.6h6.9q3.6 0 3.6 3.6v13.13c0 1.2-1 1.65-2.05.83l-4-3.93q-1-.98-2 0l-4 3.93c-1.05.82-2.05.37-2.05-.83Z",
};

static SIDEBAR_PRESET: MotionPreset = MotionPreset::Sidebar {
    stroke_width: 1.85,
    frame_rect: (2.25, 4.15, 19.5, 15.7, 3.15),
    divider_d: "M8 4.42V19.58",
    pane_closed_d: "M8 4.15V19.85H8C8 19.85 8 18.44 8 16.7V7.3C8 5.56 8 4.15 8 4.15Z",
    pane_open_d: "M8 4.15V19.85H5.4C3.66 19.85 2.25 18.44 2.25 16.7V7.3C2.25 5.56 3.66 4.15 5.4 4.15Z",
    arrow_expand_d: "M13.54 8.92L16.11 11.5Q16.61 12 16.11 12.5L13.54 15.08",
    arrow_collapse_d: "M16.22 8.92L13.65 11.5Q13.15 12 13.65 12.5L16.22 15.08",
};

static LIBRARY_PRESET: MotionPreset = MotionPreset::Library {
    stroke_width: 1.86,
    backs_idle_d: "M3.49 3.14L3.49 3.14C4.12 3.14 4.62 3.64 4.62 4.28L4.62 19.72C4.62 20.36 4.12 20.86 3.49 20.86L3.49 20.86C2.85 20.86 2.35 20.36 2.35 19.72L2.35 4.28C2.35 3.64 2.85 3.14 3.49 3.14ZM8.47 3.14L8.47 3.14C9.11 3.14 9.61 3.64 9.61 4.28L9.61 19.72C9.61 20.36 9.11 20.86 8.47 20.86L8.47 20.86C7.84 20.86 7.34 20.36 7.34 19.72L7.34 4.28C7.34 3.64 7.84 3.14 8.47 3.14Z",
    backs_active_d: "M4 3.12L4.29 3.12C5.39 3.12 6.25 3.98 6.25 5.08L6.25 18.92C6.25 20.02 5.39 20.88 4.29 20.88L4 20.88C2.9 20.88 2.04 20.02 2.04 18.92L2.04 5.08C2.04 3.98 2.9 3.12 4 3.12ZM9.97 3.12L10.26 3.12C11.36 3.12 12.22 3.98 12.22 5.08L12.22 18.92C12.22 20.02 11.36 20.88 10.26 20.88L9.97 20.88C8.87 20.88 8.01 20.02 8.01 18.92L8.01 5.08C8.01 3.98 8.87 3.12 9.97 3.12Z",
    third_idle_d: "M13.98 5.01L14.86 4.77C16.15 4.42 17.43 5.15 17.79 6.44L20.59 16.7C20.95 17.99 20.21 19.28 18.93 19.63L18.05 19.87C16.76 20.22 15.48 19.49 15.12 18.2L12.32 7.94C11.96 6.65 12.7 5.36 13.98 5.01ZM13.08 10.08L18.22 8.67",
    third_hover_d: "M14.19 5.01L15.09 4.87C16.41 4.66 17.61 5.53 17.82 6.85L19.46 17.36C19.67 18.68 18.79 19.88 17.48 20.09L16.58 20.23C15.26 20.43 14.07 19.56 13.86 18.24L12.22 7.73C12 6.41 12.88 5.21 14.19 5.01ZM12.73 9.94L18 9.12",
    selected_fill_d: "M14.96 4.24L16.51 3.83C17.77 3.5 19.01 4.23 19.34 5.49L22.44 17.39C22.77 18.65 22.04 19.9 20.78 20.22L19.23 20.63C17.97 20.96 16.73 20.23 16.4 18.97L13.3 7.07C12.97 5.81 13.7 4.56 14.96 4.24ZM17.74 7.7L15.78 8.21C15.31 8.33 15.06 8.78 15.18 9.23L15.18 9.23C15.3 9.69 15.74 9.95 16.2 9.83L18.17 9.32C18.62 9.2 18.89 8.75 18.77 8.3L18.77 8.3C18.65 7.84 18.2 7.58 17.74 7.7Z",
    volume_origin: (15.1, 6.6),
};

static NOTE_WALL_PRESET: MotionPreset = MotionPreset::NoteWall {
    stroke_width: 1.7,
    tiles: &[
        NoteTileMorph {
            base_d: "M5.15 3.55L7.9 3.55C9.1 3.55 10.05 4.5 10.05 5.7L10.05 10.65C10.05 11.85 9.1 12.8 7.9 12.8L5.15 12.8C3.95 12.8 3 11.85 3 10.65L3 5.7C3 4.5 3.95 3.55 5.15 3.55Z",
            hover_d: "M4.85 3.55L8.2 3.55C9.24 3.55 10.05 4.36 10.05 5.4L10.05 5.6C10.05 6.64 9.24 7.45 8.2 7.45L4.85 7.45C3.81 7.45 3 6.64 3 5.6L3 5.4C3 4.36 3.81 3.55 4.85 3.55Z",
            delay_ms: 0.0,
        },
        NoteTileMorph {
            base_d: "M4.85 16.55L8.2 16.55C9.24 16.55 10.05 17.36 10.05 18.4L10.05 18.6C10.05 19.64 9.24 20.45 8.2 20.45L4.85 20.45C3.81 20.45 3 19.64 3 18.6L3 18.4C3 17.36 3.81 16.55 4.85 16.55Z",
            hover_d: "M5.15 11.2L7.9 11.2C9.1 11.2 10.05 12.15 10.05 13.35L10.05 18.3C10.05 19.5 9.1 20.45 7.9 20.45L5.15 20.45C3.95 20.45 3 19.5 3 18.3L3 13.35C3 12.15 3.95 11.2 5.15 11.2Z",
            delay_ms: 0.0,
        },
        NoteTileMorph {
            base_d: "M15.8 3.55L19.15 3.55C20.19 3.55 21 4.36 21 5.4L21 5.6C21 6.64 20.19 7.45 19.15 7.45L15.8 7.45C14.76 7.45 13.95 6.64 13.95 5.6L13.95 5.4C13.95 4.36 14.76 3.55 15.8 3.55Z",
            hover_d: "M16.1 3.55L18.85 3.55C20.05 3.55 21 4.5 21 5.7L21 10.65C21 11.85 20.05 12.8 18.85 12.8L16.1 12.8C14.9 12.8 13.95 11.85 13.95 10.65L13.95 5.7C13.95 4.5 14.9 3.55 16.1 3.55Z",
            delay_ms: 52.0,
        },
        NoteTileMorph {
            base_d: "M16.1 11.2L18.85 11.2C20.05 11.2 21 12.15 21 13.35L21 18.3C21 19.5 20.05 20.45 18.85 20.45L16.1 20.45C14.9 20.45 13.95 19.5 13.95 18.3L13.95 13.35C13.95 12.15 14.9 11.2 16.1 11.2Z",
            hover_d: "M15.8 16.55L19.15 16.55C20.19 16.55 21 17.36 21 18.4L21 18.6C21 19.64 20.19 20.45 19.15 20.45L15.8 20.45C14.76 20.45 13.95 19.64 13.95 18.6L13.95 18.4C13.95 17.36 14.76 16.55 15.8 16.55Z",
            delay_ms: 52.0,
        },
    ],
};

static PAGE_SPREAD_PRESET: MotionPreset = MotionPreset::PageSpread {
    stroke_width: 1.7,
    frame_rect: (2.65, 4.45, 18.7, 15.1, 3.25),
    text_single_d: "M8.25 8.6H12M12 8.6H15.75M8.25 15.4H10.675M10.675 15.4H13.1",
    text_two_d: "M5.65 10.15H9M15 10.15H18.35M5.65 13.85H8M15 13.85H17.35",
    mid_single_d: "M8.25 12H15.75",
    mid_two_d: "M11.98 12H12.02",
    fold_single_d: "M12 11.98V12.02",
    fold_two_d: "M12 4.6V19.4",
};

static CLOSE_OTHER_TABS_PRESET: MotionPreset = MotionPreset::CloseOtherTabs {
    stroke_width: 1.86,
    base_d: "M11.79 4.22H6.97C4.02 4.22 2.64 5.59 2.64 8.52V15.65C2.64 18.58 4.02 19.95 6.97 19.95H17.03C19.98 19.95 21.36 18.58 21.36 15.65V11.88",
    shoulder_idle_d: "M9.71 4.41V7.87C9.71 10.04 10.64 10.99 12.83 10.99H14.96",
    shoulder_hover_d: "M11.6 4.41V7.8C11.6 9.97 12.55 10.99 14.72 10.99H16.56",
    close_x_d: "M16.37 3.53L21.29 8.45M21.29 3.53L16.37 8.45",
};

static FILTER_REVEAL_PRESET: MotionPreset = MotionPreset::FilterReveal {
    idle_stroke_w: 1.91,
    active_stroke_w: 1.82,
    funnel_d: "M5.45 3.82H18.55C20.19 3.82 21.07 4.45 21.07 5.67C21.07 6.55 20.72 7.14 19.95 7.99L15.13 13.24C14.55 13.88 14.33 14.42 14.33 15.34V17.88C14.33 18.87 14.04 19.24 13.18 19.7L11.4 20.63C10.34 21.18 9.67 20.8 9.67 19.6V15.34C9.67 14.42 9.45 13.88 8.87 13.24L4.05 7.99C3.28 7.14 2.93 6.55 2.93 5.67C2.93 4.45 3.81 3.82 5.45 3.82Z",
};

/// Resolve UI `Icon` -> structured animation binding (covers all 25 UI groups / 35 UI animated SVGs).
pub fn ui_motion_for(icon: Icon) -> Option<MotionBinding> {
    use Icon::*;
    let b = |group_key, implied_active, preset| {
        Some(MotionBinding {
            group_key,
            implied_active,
            preset,
        })
    };
    match icon {
        Annotations => b("Annotations", false, &ANNOTATIONS_PRESET),
        AnnotationsActive => b("Annotations", true, &ANNOTATIONS_PRESET),
        Bookmark => b("Bookmark", false, &BOOKMARK_PRESET),
        BookmarkActive => b("Bookmark", true, &BOOKMARK_PRESET),
        Filter => b("Filter", false, &FILTER_REVEAL_PRESET),
        FilterActive => b("Filter", true, &FILTER_REVEAL_PRESET),
        Library => b("Library", false, &LIBRARY_PRESET),
        LibraryActive => b("Library", true, &LIBRARY_PRESET),
        MarkupToggle => b("MarkupToggle", false, &MARKUP_TOGGLE_PRESET),
        MarkupActive => b("MarkupToggle", true, &MARKUP_TOGGLE_PRESET),
        NoteWall => b("NoteWall", false, &NOTE_WALL_PRESET),
        NoteWallActive => b("NoteWall", true, &NOTE_WALL_PRESET),
        Pin => b("Pin", false, &PIN_PRESET),
        Pinned => b("Pin", true, &PIN_PRESET),
        Recent => b("Recent", false, &RECENT_PRESET),
        RecentActive => b("Recent", true, &RECENT_PRESET),
        Sidebar => b("Sidebar", false, &SIDEBAR_PRESET),
        SidebarCollapse => b("Sidebar", true, &SIDEBAR_PRESET),
        SinglePage => b("SinglePage", false, &PAGE_SPREAD_PRESET),
        TwoPage => b("SinglePage", true, &PAGE_SPREAD_PRESET),

        AddLibrary => b("AddLibrary", false, &ADD_LIBRARY_PRESET),
        Categorize => b("Categorize", false, &CATEGORIZE_PRESET),
        CloseOtherTabs => b("CloseOtherTabs", false, &CLOSE_OTHER_TABS_PRESET),
        EmbedPdf => b("EmbedPdf", false, &EMBED_PDF_PRESET),
        ExportNotes => b("ExportNotes", false, &EXPORT_NOTES_PRESET),
        FileAssociation => b("FileAssociation", false, &FILE_ASSOC_PRESET),
        ImportPdf => b("ImportPdf", false, &IMPORT_PDF_PRESET),
        InsertPages => b("InsertPages", false, &INSERT_PAGES_PRESET),
        NewAndAssign => b("NewAndAssign", false, &NEW_AND_ASSIGN_PRESET),
        RemoveLibrary => b("RemoveLibrary", false, &REMOVE_LIBRARY_PRESET),
        RemoveRecent => b("RemoveRecent", false, &REMOVE_RECENT_PRESET),
        ReopenTab => b("ReopenTab", false, &REOPEN_TAB_PRESET),
        SaveNotes => b("SaveNotes", false, &SAVE_NOTES_PRESET),
        SortCount => b("SortCount", false, &SORT_COUNT_PRESET),
        SortRecent => b("SortRecent", false, &SORT_RECENT_PRESET),
        _ => None,
    }
}

/// Resolve category icon key -> structured animation preset (covers all 7 animated category icons).
pub fn category_motion_for(key: &str) -> Option<MotionBinding> {
    let b = |group_key, preset| {
        Some(MotionBinding {
            group_key,
            implied_active: false,
            preset,
        })
    };
    match key {
        "checklist" => b("cat_checklist", &CAT_CHECKLIST_PRESET),
        "clock" => b("cat_clock", &CAT_CLOCK_PRESET),
        "done" => b("cat_done", &CAT_DONE_PRESET),
        "graph" => b("cat_graph", &CAT_GRAPH_PRESET),
        "layers" => b("cat_layers", &CAT_LAYERS_PRESET),
        "mark" => b("cat_mark", &CAT_MARK_PRESET),
        "progress" => b("cat_progress", &CAT_PROGRESS_PRESET),
        _ => None,
    }
}

#[cfg(test)]
pub const ALL_TEST_PRESETS: &[(&str, &MotionPreset)] = &[
    ("Annotations", &ANNOTATIONS_PRESET),
    ("Bookmark", &BOOKMARK_PRESET),
    ("Filter", &FILTER_REVEAL_PRESET),
    ("Library", &LIBRARY_PRESET),
    ("MarkupToggle", &MARKUP_TOGGLE_PRESET),
    ("NoteWall", &NOTE_WALL_PRESET),
    ("Pin", &PIN_PRESET),
    ("Recent", &RECENT_PRESET),
    ("Sidebar", &SIDEBAR_PRESET),
    ("SinglePage", &PAGE_SPREAD_PRESET),
    ("AddLibrary", &ADD_LIBRARY_PRESET),
    ("Categorize", &CATEGORIZE_PRESET),
    ("CloseOtherTabs", &CLOSE_OTHER_TABS_PRESET),
    ("EmbedPdf", &EMBED_PDF_PRESET),
    ("ExportNotes", &EXPORT_NOTES_PRESET),
    ("FileAssociation", &FILE_ASSOC_PRESET),
    ("ImportPdf", &IMPORT_PDF_PRESET),
    ("InsertPages", &INSERT_PAGES_PRESET),
    ("NewAndAssign", &NEW_AND_ASSIGN_PRESET),
    ("RemoveLibrary", &REMOVE_LIBRARY_PRESET),
    ("RemoveRecent", &REMOVE_RECENT_PRESET),
    ("ReopenTab", &REOPEN_TAB_PRESET),
    ("SaveNotes", &SAVE_NOTES_PRESET),
    ("SortCount", &SORT_COUNT_PRESET),
    ("SortRecent", &SORT_RECENT_PRESET),
    ("cat_checklist", &CAT_CHECKLIST_PRESET),
    ("cat_clock", &CAT_CLOCK_PRESET),
    ("cat_done", &CAT_DONE_PRESET),
    ("cat_graph", &CAT_GRAPH_PRESET),
    ("cat_layers", &CAT_LAYERS_PRESET),
    ("cat_mark", &CAT_MARK_PRESET),
    ("cat_progress", &CAT_PROGRESS_PRESET),
];
