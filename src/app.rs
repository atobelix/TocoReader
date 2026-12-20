use std::sync::Arc;
use crate::annotation_resolver::AnnotationResolverCache;
use crate::annotations::{
    norm_to_screen, resolve_note_image_path, save_note_image_asset, screen_to_norm,
    smart_clean_copied_text, AnnoColor, Annotation, AnnotationKind, AnnotationStore,
    CommittedSnapshot, NormRect,
};
use crate::locator::{ContentLocator, NavigationPriority, NavigationRequest};
use crate::persistence::{
    DocSaveStatus, InspectResult, SaveOutcome, StagedOpJournal, StagedOpKind, StagedOpStage,
};
use crate::category_catalog;
use crate::flow_doc::{FlowBlock, FlowDocument};
use crate::formats::{DocumentKind, SUPPORTED_EXTENSIONS};
use crate::i18n::{strings, tr_r, AppLanguage, ResolvedLang, Strings};
use crate::icons::{
    hairline_h, icon_button, icon_button_sized, paint_category_icon, paint_category_icon_animated,
    paint_icon, paint_icon_animated, paint_icon_solid, paint_thin_checkmark, set_reduced_motion,
    subtle_v_sep, Icon, IconVisualState,
};
use crate::pdf_engine::{
    DocWorkerStopHandle, DocumentMeta, EngineCommand, EngineEvent, LinkTarget, OutlineItem,
    PageText, PdfEngine, RenderKind,
};
use crate::pdf_export::{export_annotated_pdf, write_annotations_in_place};
use crate::pdf_pages::{build_organized_pdf, write_pdf_bytes_atomic, PageSpec};
use crate::sample_pdf::build_demo_pdf;
use crate::settings::{
    AppSettings, AppTheme, DefaultFit, PageLayoutMode, PaperTone, SavedFitMode, SavedSession,
    SavedSessionTab, SavedSignature,
};
use crate::settings_ui::{show_settings_modal, truncate_to_width, SettingsSection};
use crate::sys_integration::{
    copy_rgba_to_clipboard, format_file_size, load_png_as_rgba, open_external_url,
    percent_encode_url_param, print_pdf_file, read_clipboard_image_rgba, reveal_in_explorer,
    spawn_ipc_listener,
};
use crate::theme::{
    apply_paper_tone_pixels_smart, apply_theme, body, caption, configure_fonts, ease_out_cubic,
    heading, lerp_color, page_paper_fill, shortcut_font, tabular_caption, with_alpha_factor,
    ThemePalette, CONTROL_RADIUS, MAX_ZOOM, MICRO_RADIUS, MIN_ZOOM, MODAL_RADIUS, PILL_RADIUS,
    POPOVER_ITEM_RADIUS, POPOVER_RADIUS, SEARCH_CURRENT_FILL, SEARCH_MATCH_FILL, SIDEBAR_WIDTH,
    TITLEBAR_HEIGHT, TOOLBAR_HEIGHT, WIN_CLOSE_HOVER,
};
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, CursorIcon, Event, FontId, Frame, Id,
    Key, Layout, Margin, MouseWheelUnit, Order, PointerButton, Pos2, Rect, ResizeDirection,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui,
    Vec2, ViewportCommand, WindowLevel,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

mod canvas;
mod canvas_annotations;
mod canvas_input;
mod canvas_margin;
mod canvas_popovers;
mod card_studio;
mod feedback;
mod chrome;
mod doc_panels;
mod home;
mod library;
mod link_preview;
mod modals;
mod note_wall;
mod paint_helpers;
mod reader;
mod reading_mode;
mod search;
mod selection_bar;
mod signature;
mod split_pane;
pub(crate) mod sticky_notes;
mod update_ui;
#[cfg(test)]
mod ui_tests;

use paint_helpers::*;
use sticky_notes::*;

/// Right-side annotation margin extension in PDF points (included as part of extended page layout
/// whenever a document has margin comments/tags, so zooming never hides margin callouts).
pub(super) const MARGIN_EXT_PDF_PT: f32 = 216.0;

pub(super) fn margin_metrics(zoom: f32) -> (f32, f32, f32) {
    // Strictly proportional to PDF page zoom (1:1 scale lock with page content, zero clamps).
    let gutter = 20.0 * zoom;
    let card_w = 186.0 * zoom;
    (gutter, card_w, MARGIN_EXT_PDF_PT * zoom)
}

pub struct LaunchOptions {
    pub initial_files: Vec<PathBuf>,
    pub demo_mode: bool,
    pub open_sidebar_tab: Option<SidebarTab>,
    pub open_bookmarks: bool,
    pub open_markup_bar: bool,
    pub open_settings: bool,
    pub initial_settings_section: Option<SettingsSection>,
    pub open_collection_dialog: bool,
    pub open_theme_prompt: bool,
    pub open_split: bool,
    pub enable_ipc: bool,
    pub force_theme: Option<AppTheme>,
    pub force_paper_tone: Option<PaperTone>,
    pub force_language: Option<AppLanguage>,
    pub initial_page: Option<usize>,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarTab {
    Library,
    Recent,
    NoteWall,
    Pages,
    Outline,
    Bookmarks,
    Annotations,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocNavPanel {
    Pages,
    Outline,
    Bookmarks,
    Annotations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LibrarySortMode {
    Default,
    NameAsc,
    FileCountDesc,
}

impl LibrarySortMode {
    fn label_for(self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self {
            Self::Default => t.sort_default,
            Self::NameAsc => t.sort_by_name,
            Self::FileCountDesc => t.sort_by_count,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolMode {
    Select,
    Highlight,
    Underline,
    Strikeout,
    RectBox,
    Pen,
    Note,
    FreeText,
    Signature,
    Eraser,
    Snapshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileMenuSubmenu {
    None,
    MoveToCategory,
    ReadingStatus,
}

#[derive(Clone, Debug)]
enum LibraryMenuKind {
    Collection {
        col_id: String,
        pos: Pos2,
        trigger: Rect,
    },
    File {
        path: PathBuf,
        pos: Pos2,
        trigger: Rect,
        submenu: FileMenuSubmenu,
    },
    RecentCard {
        path: PathBuf,
        pos: Pos2,
        trigger: Rect,
        show_move_submenu: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CategoryModalView {
    Editor,
    Palette,
    IconLibrary,
}

#[derive(Clone, Debug)]
struct CollectionDialogState {
    editing_id: Option<String>,
    name: String,
    icon_key: String,
    paint: String,
    view: CategoryModalView,
    icon_group: usize,
    icon_search: String,
    hex_buf: String,
    hex_invalid: bool,
    /// Optional PDF to assign immediately upon creating the collection.
    pending_assign_file: Option<PathBuf>,
    focus_input: bool,
}

impl CollectionDialogState {
    fn new_create(pending_assign_file: Option<PathBuf>) -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            icon_key: "folder".into(),
            paint: "6".into(),
            view: CategoryModalView::Editor,
            icon_group: 0,
            icon_search: String::new(),
            hex_buf: "#147DED".into(),
            hex_invalid: false,
            pending_assign_file,
            focus_input: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitMode {
    Custom,
    FitWidth,
    FitPage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnnoFilter {
    All,
    Text,
    Shapes,
    Notes,
}

impl AnnoFilter {
    const ALL_KINDS: [Self; 4] = [Self::All, Self::Text, Self::Shapes, Self::Notes];

    fn label_for(self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self {
            Self::All => t.filter_all,
            Self::Text => t.filter_text,
            Self::Shapes => t.filter_shapes,
            Self::Notes => t.filter_notes,
        }
    }

    fn matches(self, kind: &AnnotationKind) -> bool {
        match self {
            Self::All => true,
            Self::Text => matches!(
                kind,
                AnnotationKind::Highlight { .. }
                    | AnnotationKind::Underline { .. }
                    | AnnotationKind::Strikeout { .. }
            ),
            Self::Shapes => matches!(
                kind,
                AnnotationKind::RectBox { .. }
                    | AnnotationKind::Freehand { .. }
                    | AnnotationKind::Signature { .. }
            ),
            Self::Notes => matches!(
                kind,
                AnnotationKind::Note { .. } | AnnotationKind::FreeText { .. }
            ),
        }
    }
}

#[derive(Clone, Debug)]
struct SelectionSegment {
    page: usize,
    text: String,
    rects: Vec<NormRect>,
}

#[derive(Clone, Debug)]
struct TextSelection {
    segments: Vec<SelectionSegment>,
    /// Page & normalized point where the pointer released (keeps floating bar right at hand).
    release_page: usize,
    release_norm: [f32; 2],
}

impl TextSelection {
    fn single(page: usize, text: String, rects: Vec<NormRect>, release_norm: [f32; 2]) -> Self {
        Self {
            segments: if rects.is_empty() && text.is_empty() {
                Vec::new()
            } else {
                vec![SelectionSegment { page, text, rects }]
            },
            release_page: page,
            release_norm,
        }
    }

    fn full_text(&self) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            if seg.text.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&seg.text);
        }
        out
    }

    fn is_empty(&self) -> bool {
        self.segments.iter().all(|s| s.rects.is_empty())
    }

    fn rects_for_page(&self, page: usize) -> Option<&[NormRect]> {
        self.segments
            .iter()
            .find(|s| s.page == page)
            .map(|s| s.rects.as_slice())
    }
}

#[derive(Clone, Debug)]
enum ActiveDrag {
    TextSelect {
        page: usize,
        anchor: usize,
    },
    MarkupText {
        page: usize,
        anchor: usize,
        mode: TextMarkupMode,
    },
    RectShape {
        page: usize,
        start: [f32; 2],
        current: [f32; 2],
        kind: RectDragKind,
    },
    Freehand {
        page: usize,
        points: Vec<[f32; 2]>,
    },
    MoveAnnotation {
        page: usize,
        anno_id: u64,
        last_pt: [f32; 2],
        snapshot: (Vec<Annotation>, Vec<(u32, u16)>),
        moved: bool,
    },
    ResizeAnnotation {
        page: usize,
        anno_id: u64,
        anchor_tl: [f32; 2],
        /// Optional locked width/height ratio in normalized page space (for Signature).
        keep_norm_aspect: Option<f32>,
        snapshot: (Vec<Annotation>, Vec<(u32, u16)>),
        resized: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextMarkupMode {
    Highlight,
    Underline,
    Strikeout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RectDragKind {
    RectBox,
    FallbackHighlight,
    FallbackUnderline,
    FallbackStrikeout,
    Snapshot,
}

enum PasswordPurpose {
    OpenDoc {
        doc_id: u64,
        path: PathBuf,
    },
    MergePdf {
        doc_id: u64,
        after_page: usize,
        other_path: PathBuf,
        other_bytes: Vec<u8>,
    },
}

struct PasswordPrompt {
    purpose: PasswordPurpose,
    input: String,
    remember: bool,
    wrong_password: bool,
    needs_focus: bool,
}

impl PasswordPrompt {
    fn display_path(&self) -> &PathBuf {
        match &self.purpose {
            PasswordPurpose::OpenDoc { path, .. } => path,
            PasswordPurpose::MergePdf { other_path, .. } => other_path,
        }
    }
}

enum BgFileOpResult {
    EmbedDone {
        doc_id: u64,
        src_path: PathBuf,
        password: Option<String>,
        journal: StagedOpJournal,
        res: Result<(Vec<(u64, (u32, u16))>, crate::persistence::OriginalReplaceReceipt), String>,
    },
    ExportDone {
        doc_id: u64,
        res: Result<(), String>,
    },
    OrganizeInPlaceDone {
        doc_id: u64,
        src_path: PathBuf,
        password: Option<String>,
        plan_len: usize,
        old_to_new: Vec<Option<usize>>,
        ok_toast: String,
        journal: StagedOpJournal,
        res: Result<(), String>,
    },
    ExtractDone {
        doc_id: u64,
        page_count: usize,
        res: Result<(), String>,
    },
}

#[derive(Default)]
struct NoteWallCache {
    /// Per-file cached sidecar notes keyed by PDF path + last observed sidecar mtime.
    disk_by_path: HashMap<PathBuf, (Option<SystemTime>, Vec<note_wall::CrossDocNoteEntry>)>,
    /// Background non-blocking sidecar scanner receiver (zero disk I/O on the UI thread!).
    scan_rx: Option<Receiver<Vec<(PathBuf, Option<SystemTime>, Vec<note_wall::CrossDocNoteEntry>)>>>,
    /// Merged cross-document note list (open tabs + disk sidecars).
    entries: Vec<note_wall::CrossDocNoteEntry>,
    /// Signature of open tabs `(doc_id, annotation_revision)` used to detect in-memory edits.
    open_tabs_sig: Vec<(usize, u64, u64)>,
    /// Last egui time when disk mtimes were checked.
    last_disk_check: f64,
    /// Set to true whenever tabs, annotations, library, or aliases change.
    dirty: bool,
}

type GlobalContentHit = (Option<usize>, Option<PathBuf>, String, usize, f32, String);

/// Cached global search full-text hits so repeated egui frames with unchanged query & index state
/// perform ZERO redundant text matching (Q21)!
#[derive(Default)]
struct GlobalSearchCache {
    query: String,
    open_tabs_sig: Vec<(u64, usize, u64)>,
    lib_index_rev: u64,
    content_hits: Vec<GlobalContentHit>,
    /// Diagnostic counter incremented only when a real search computation runs.
    compute_count: u64,
    stats_rev: u64,
    stats_paths_len: usize,
    cached_stats: crate::search_index::LibraryIndexStats,
}

#[derive(Clone, Debug)]
struct NavEntry {
    page: usize,
    scroll_y: f32,
    locator: Option<ContentLocator>,
}

struct SplitPaneState {
    tab_idx: usize,
    zoom: f32,
    current_page: usize,
    pending_scroll_to_page: Option<usize>,
    pending_scroll_target: Option<(usize, f32)>,
    pending_zoom_anchor: Option<PendingZoomAnchor>,
    last_scroll_offset: Vec2,
    last_scroll_activity_time: f64,
    last_zoom_activity_time: f64,
    last_canvas_inner_rect: Rect,
    last_page_rects: Vec<(usize, Rect)>,
    region_textures: HashMap<usize, CachedRegionTex>,
    requested_regions: HashMap<usize, (u32, u32, u32, u16, u16)>,
    selection: Option<TextSelection>,
    active_text_drag: Option<(usize, usize)>,
}

impl SplitPaneState {
    fn new(tab_idx: usize, current_page: usize, scroll_to: Option<usize>) -> Self {
        Self {
            tab_idx,
            zoom: 0.0,
            current_page,
            pending_scroll_to_page: scroll_to,
            pending_scroll_target: None,
            pending_zoom_anchor: None,
            last_scroll_offset: Vec2::ZERO,
            last_scroll_activity_time: -10.0,
            last_zoom_activity_time: -10.0,
            last_canvas_inner_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 640.0)),
            last_page_rects: Vec::new(),
            region_textures: HashMap::new(),
            requested_regions: HashMap::new(),
            selection: None,
            active_text_drag: None,
        }
    }

    fn invalidate_regions(&mut self) {
        self.region_textures.clear();
        self.requested_regions.clear();
    }

    fn evict_old_regions(&mut self) {
        const MAX_SPLIT_REGIONS: usize = 4;
        const MAX_SPLIT_BYTES: usize = 32 * 1024 * 1024;
        let cur = self.current_page;
        let mut bytes: usize = self
            .region_textures
            .values()
            .map(|c| c.clean_rgba.len())
            .sum();
        if self.region_textures.len() <= MAX_SPLIT_REGIONS && bytes <= MAX_SPLIT_BYTES {
            return;
        }
        let mut entries: Vec<(usize, u64, usize)> = self
            .region_textures
            .iter()
            .map(|(&p, c)| (p, c.last_used_frame, c.clean_rgba.len()))
            .collect();
        entries.sort_by_key(|&(p, f, _)| (p == cur, f));
        for (page, _, sz) in entries {
            if self.region_textures.len() <= MAX_SPLIT_REGIONS && bytes <= MAX_SPLIT_BYTES {
                break;
            }
            if page == cur && self.region_textures.len() <= 2 {
                break;
            }
            self.region_textures.remove(&page);
            self.requested_regions.remove(&page);
            bytes = bytes.saturating_sub(sz);
        }
    }

    fn zoom_around_point(&mut self, new_zoom: f32, cursor_screen_pos: Option<Pos2>, now: f64) {
        let clamped = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if (clamped - self.zoom).abs() < 0.0005 {
            return;
        }
        if self.pending_zoom_anchor.is_none() && !self.last_page_rects.is_empty() {
            let inner = self.last_canvas_inner_rect;
            let anchor_screen = cursor_screen_pos
                .filter(|p| inner.contains(*p))
                .unwrap_or_else(|| inner.center());
            let cursor_in_view = anchor_screen - inner.min;
            let mut best: Option<(usize, Rect, f32)> = None;
            for &(pg, rect) in &self.last_page_rects {
                let dx = (anchor_screen.x - rect.right())
                    .max(rect.left() - anchor_screen.x)
                    .max(0.0);
                let dy = (anchor_screen.y - rect.bottom())
                    .max(rect.top() - anchor_screen.y)
                    .max(0.0);
                let dist_sq = dx * dx + dy * dy;
                if best.is_none_or(|(_, _, b)| dist_sq < b) {
                    best = Some((pg, rect, dist_sq));
                }
            }
            if let Some((page_idx, rect, _)) = best {
                let norm_x = (anchor_screen.x - rect.left()) / rect.width().max(1.0);
                let norm_y = (anchor_screen.y - rect.top()) / rect.height().max(1.0);
                self.pending_zoom_anchor = Some(PendingZoomAnchor {
                    page_idx,
                    norm_x,
                    norm_y,
                    cursor_in_view,
                });
            }
        }
        self.zoom = clamped;
        self.last_zoom_activity_time = now;
    }
}

#[derive(Clone, Debug)]
struct SearchHit {
    page: usize,
    snippet: String,
    rects: Vec<NormRect>,
}

struct CachedPageTex {
    #[allow(dead_code)]
    scale_milli: u32,
    width: usize,
    height: usize,
    clean_rgba: Vec<u8>,
    /// Median sampled background colors along the 4 unrotated page edges: [Right, Bottom, Left, Top].
    edge_bg_colors: [Color32; 4],
    applied_hl_rev: u64,
    texture: TextureHandle,
    last_used_frame: u64,
}

struct CachedRegionTex {
    scale_milli: u32,
    norm_rect: NormRect,
    width: usize,
    height: usize,
    clean_rgba: Vec<u8>,
    applied_hl_rev: u64,
    texture: TextureHandle,
    last_used_frame: u64,
}

#[derive(Clone, Copy, Debug)]
struct PendingZoomAnchor {
    page_idx: usize,
    /// Unclamped normalized coordinates on `page_idx` (exact cursor point before zoom).
    norm_x: f32,
    norm_y: f32,
    /// Cursor position relative to the ScrollArea's `inner_rect.min`.
    cursor_in_view: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReturnPromptKind {
    /// Jumped via internal hyperlink, footnote/endnote, or navigation drawer to another screen.
    JumpOrigin,
    /// Switched from PDF Reading Mode into Original PDF via "原版 P.X" / "查看原版".
    ReadingMode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ReturnPromptPhase {
    /// Quiet initial appearance right after jumping (auto-hides into `Dormant` after 6s).
    InitialVisible { shown_at: f64 },
    /// Hidden after timeout (never reached if user explicitly dismissed via `×`).
    /// Observes local scroll/page-turn gestures to re-offer at most ONCE when user finishes inspecting.
    Dormant {
        hidden_at: f64,
        scroll_gestures: u8,
        travel_px: f32,
        spread_turns: u8,
        last_gesture_at: f64,
        saw_down: bool,
        saw_up: bool,
    },
    /// Second and final quiet offer ("回到刚才的阅读位置？"), auto-hides after 7s and expires forever.
    Reoffered { shown_at: f64 },
}

#[derive(Clone, Debug)]
pub(super) struct ReturnOriginPrompt {
    pub kind: ReturnPromptKind,
    pub origin_page: usize,
    pub origin_scroll_y: f32,
    pub origin_locator: Option<ContentLocator>,
    pub origin_label: String,
    pub dest_page: usize,
    pub jumped_at: f64,
    pub phase: ReturnPromptPhase,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
enum ToolbarDropdown {
    Color { pos: Pos2, trigger: Rect },
    StrokeWidth { pos: Pos2, trigger: Rect },
    Categorize { pos: Pos2, trigger: Rect },
    DocMore { pos: Pos2, trigger: Rect },
    View { pos: Pos2, trigger: Rect },
    TabList { pos: Pos2, trigger: Rect },
    MainMenu { pos: Pos2, trigger: Rect },
    LibrarySort { pos: Pos2, trigger: Rect },
    RecentSort { pos: Pos2, trigger: Rect },
    MarkupOverflow { pos: Pos2, trigger: Rect },
}

impl ToolbarDropdown {
    fn trigger_rect(self) -> Rect {
        match self {
            Self::Color { trigger, .. }
            | Self::StrokeWidth { trigger, .. }
            | Self::Categorize { trigger, .. }
            | Self::DocMore { trigger, .. }
            | Self::View { trigger, .. }
            | Self::TabList { trigger, .. }
            | Self::MainMenu { trigger, .. }
            | Self::LibrarySort { trigger, .. }
            | Self::RecentSort { trigger, .. }
            | Self::MarkupOverflow { trigger, .. } => trigger,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PendingClose {
    Tabs {
        doc_ids: Vec<u64>,
        close_window_after: bool,
        save_errors: Vec<(u64, String, String)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContextSubmenu {
    AnnoColor(u64),
    SelectionMarkup,
    PageTools,
    ViewOptions,
    CanvasZoom,
}

#[derive(Clone)]
enum ContextMenuKind {
    Page {
        screen_pos: Pos2,
        page: usize,
        norm_pt: [f32; 2],
        link: Option<LinkTarget>,
        anno_id: Option<u64>,
    },
    Canvas {
        screen_pos: Pos2,
    },
    Tab {
        screen_pos: Pos2,
        tab_index: usize,
    },
}

struct DocTab {
    doc_id: u64,
    is_blank: bool,
    is_note_wall: bool,
    is_recent: bool,
    pending_name: String,
    /// Original requested file path while loading (P1-02: prevents duplicate tabs on fast double-click
    /// and enables format-aware error messaging before `meta` arrives).
    pending_path: Option<PathBuf>,
    meta: Option<DocumentMeta>,
    load_error: Option<String>,
    password: Option<String>,
    /// True when the current open attempt used a previously remembered password.
    used_saved_password: bool,
    /// True when the user checked "Remember password" and we should save it once unlock succeeds.
    pending_remember_password: bool,
    file_mtime: Option<SystemTime>,
    preserve_on_reload: Option<(usize, Vec2)>,

    fit_mode: FitMode,
    fit_viewport: Vec2,
    zoom: f32,
    smooth_zoom_target: Option<f32>,
    smooth_zoom_cursor: Option<Pos2>,
    layout_mode: PageLayoutMode,
    crop_margins: bool,
    rotation_quarters: u8,
    current_page: usize,
    page_input: String,
    pending_scroll_to_page: Option<usize>,
    /// Exact `(page_idx, y_norm)` to scroll squarely into the vertical center of the viewport.
    pending_scroll_target: Option<(usize, f32)>,
    pending_scroll_offset: Option<Vec2>,
    pending_zoom_anchor: Option<PendingZoomAnchor>,
    /// Pinned PDF canvas zoom anchor reused across a continuous zoom burst (zero cumulative drift).
    sticky_zoom_anchor: Option<(PendingZoomAnchor, f64)>,

    /// Navigation history stack for Alt+Left / Alt+Right and mouse side buttons
    nav_back: Vec<NavEntry>,
    nav_forward: Vec<NavEntry>,
    last_scroll_offset: Vec2,
    last_scroll_activity_time: f64,
    last_zoom_activity_time: f64,

    last_canvas_inner_rect: Rect,
    last_page_rects: Vec<(usize, Rect)>,

    /// Fast full-page fallback raster (for instant scroll / zoom continuity).
    page_textures: HashMap<usize, CachedPageTex>,
    /// Exact 1:1 physical-pixel viewport region raster (vector-sharp up to 2000% zoom!).
    region_textures: HashMap<usize, CachedRegionTex>,
    /// LRU-capped thumbnail textures `(texture, last_used_frame)`.
    thumb_textures: HashMap<usize, (TextureHandle, u64)>,
    /// Embedded raster image bounding boxes per page (for smart dark mode color preservation).
    page_image_rects: HashMap<usize, Vec<NormRect>>,
    /// Detected non-white content bounds per page for Auto Crop White Margins.
    page_content_crops: HashMap<usize, NormRect>,
    /// Un-toned raw RGBA snapshots (LRU-capped, only populated while theme-sync preview may need them).
    raw_base_pixels: HashMap<usize, (usize, usize, Vec<u8>, u64)>,
    raw_thumb_pixels: HashMap<usize, (usize, usize, Vec<u8>, u64)>,
    requested_base: HashSet<usize>,
    requested_regions: HashMap<usize, (u32, u32, u32, u16, u16)>,
    requested_thumbs: HashSet<usize>,
    requested_meta_pages: HashSet<usize>,
    page_texts: HashMap<usize, PageText>,
    requested_texts: HashSet<usize>,
    all_text_requested: bool,

    selection: Option<TextSelection>,
    active_drag: Option<ActiveDrag>,
    annotations: AnnotationStore,
    committed: CommittedSnapshot,
    save_status: DocSaveStatus,
    inspect_notice: Option<InspectResult>,
    staged_op_notice: Option<StagedOpJournal>,
    missing_assets: Vec<String>,
    save_banner_dismissed: bool,
    anno_created_times: HashMap<u64, f64>,
    selected_anno_id: Option<u64>,
    selected_anno_click_norm: Option<(usize, [f32; 2])>,
    /// Panel 1 (initial creation floating popover): ONLY active while adding a brand-new comment
    /// to an annotation that does not yet live in the right-margin column.
    creating_comment_id: Option<u64>,
    /// Panel 2 (in-place expanded right-margin card): active when clicking an existing margin
    /// callout card to edit its color, text, or tags directly in the margin!
    expanded_margin_anno_id: Option<u64>,
    /// Tracks whichever right-margin sticky note is currently hovered for bidirectional PDF anchor highlight.
    hovered_margin_anno_id: Option<u64>,
    focus_comment_id: Option<u64>,
    open_note_id: Option<u64>,
    editing_freetext_id: Option<u64>,
    focus_freetext_id: Option<u64>,
    editing_bookmark_id: Option<u64>,
    collapsed_outlines: HashSet<String>,
    anno_filter: AnnoFilter,
    anno_tag_filter: Option<String>,
    anno_search_query: String,
    tag_input_buf: String,

    search_query: String,
    last_searched_query: String,
    search_hits: Vec<SearchHit>,
    current_hit: usize,
    search_case_sensitive: bool,
    search_whole_word: bool,
    search_regex: bool,
    scanned_hint_shown: bool,
    /// Multi-selected page indices in the Pages thumbnail organizer drawer.
    selected_pages: HashSet<usize>,
    last_selected_page: Option<usize>,

    /// Unified Reading Mode state (native for EPUB/Markdown/TXT; lossless hybrid toggle for PDF).
    reading_mode: bool,
    paper_tone_override: Option<PaperTone>,
    flow_doc: Option<Arc<FlowDocument>>,
    flow_doc_rev: u64,
    annotation_resolver: AnnotationResolverCache,
    pdf_reflow_pages: HashMap<usize, Vec<FlowBlock>>,
    pdf_reflow_requested: HashSet<usize>,
    pdf_flow_dirty: bool,
    pending_flow_sync: Option<(usize, f32)>,
    pending_nav: Option<NavigationRequest>,
    next_nav_req_id: u64,
    /// Optional target heading `#fragment` when opening a cross-document Markdown link (P1-22).
    pending_heading_fragment: Option<String>,
    current_locator: Option<ContentLocator>,
    last_flow_anchor: (usize, f32),
    flow_textures: HashMap<String, (TextureHandle, u64)>,
    flow_slice_requested: HashSet<String>,
    reading_spread_idx: usize,
    reading_spread_anim: (f32, f64),
    reading_wheel_accum: f32,
    reading_scroll_y: f32,
    /// Cumulative downward scroll distance in single-column reading mode (reliable Auto-Immersive trigger).
    reading_scroll_down_accum: f32,
    /// Tracks whether the right margin note lane actually fit on screen in the last frame (P1-15).
    last_margin_lane_available: bool,
    /// Viewport height of the single-column reading scroll area (P1-06 consistent page-turn stepping).
    last_reading_viewport_h: f32,
    /// Pending vertical scroll delta requested by toolbar / keyboard Next/Prev in single-column reading mode.
    pending_reading_scroll_delta: f32,
    /// Pending explicit vertical scroll Y target in single-column reading mode.
    pending_reading_scroll_y: Option<f32>,
    reading_layout_cache: Option<reading_mode::CachedBookLayout>,
    /// Per-block measured height cache for O(visible) single-column virtualization (P0-04).
    single_col_heights: Option<reading_mode::SingleColHeightCache>,
    /// Pinned top `(block_idx, char_offset, last_zoom_time)` preserved across rapid Reading Mode zoom
    /// bursts so zooming in & out repeatedly NEVER ratchets or drifts to another page!
    reading_zoom_anchor: Option<(usize, usize, f64)>,
    /// Suppresses `current_locator` writeback while a single-column `scroll_to_rect` settles (1-2 frames).
    reading_anchor_lock_frames: u8,
    /// Position captured right before stepping into an in-doc find match (P1-11 "返回查找前").
    pre_find_locator: Option<ContentLocator>,
    /// Unified restrained Jump-Return prompt (hyperlinks, footnotes/endnotes, nav jumps, Original PDF).
    return_prompt: Option<ReturnOriginPrompt>,
}

impl DocTab {
    fn new(doc_id: u64, pending_name: String, settings: &AppSettings) -> Self {
        let (fit_mode, zoom) = match settings.default_fit {
            DefaultFit::FitWidth => (FitMode::FitWidth, 1.0),
            DefaultFit::FitPage => (FitMode::FitPage, 1.0),
            DefaultFit::ActualSize => (FitMode::Custom, 1.0),
        };
        Self {
            doc_id,
            is_blank: false,
            is_note_wall: false,
            is_recent: false,
            pending_name,
            pending_path: None,
            meta: None,
            load_error: None,
            password: None,
            used_saved_password: false,
            pending_remember_password: false,
            file_mtime: None,
            preserve_on_reload: None,
            fit_mode,
            fit_viewport: Vec2::ZERO,
            zoom,
            smooth_zoom_target: None,
            smooth_zoom_cursor: None,
            layout_mode: settings.default_layout,
            crop_margins: false,
            rotation_quarters: 0,
            current_page: 0,
            page_input: String::new(),
            pending_scroll_to_page: None,
            pending_scroll_target: None,
            pending_scroll_offset: None,
            pending_zoom_anchor: None,
            sticky_zoom_anchor: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            last_scroll_offset: Vec2::ZERO,
            last_scroll_activity_time: -10.0,
            last_zoom_activity_time: -10.0,
            last_canvas_inner_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0)),
            last_page_rects: Vec::new(),
            page_textures: HashMap::new(),
            region_textures: HashMap::new(),
            thumb_textures: HashMap::new(),
            page_image_rects: HashMap::new(),
            page_content_crops: HashMap::new(),
            raw_base_pixels: HashMap::new(),
            raw_thumb_pixels: HashMap::new(),
            requested_base: HashSet::new(),
            requested_regions: HashMap::new(),
            requested_thumbs: HashSet::new(),
            requested_meta_pages: HashSet::new(),
            page_texts: HashMap::new(),
            requested_texts: HashSet::new(),
            all_text_requested: false,
            selection: None,
            active_drag: None,
            annotations: AnnotationStore::empty_clean(),
            committed: CommittedSnapshot::default(),
            save_status: DocSaveStatus::Clean,
            inspect_notice: None,
            staged_op_notice: None,
            missing_assets: Vec::new(),
            save_banner_dismissed: false,
            anno_created_times: HashMap::new(),
            selected_anno_id: None,
            selected_anno_click_norm: None,
            creating_comment_id: None,
            expanded_margin_anno_id: None,
            hovered_margin_anno_id: None,
            focus_comment_id: None,
            open_note_id: None,
            editing_freetext_id: None,
            focus_freetext_id: None,
            editing_bookmark_id: None,
            collapsed_outlines: HashSet::new(),
            anno_filter: AnnoFilter::All,
            anno_tag_filter: None,
            anno_search_query: String::new(),
            tag_input_buf: String::new(),
            search_query: String::new(),
            last_searched_query: String::new(),
            search_hits: Vec::new(),
            current_hit: 0,
            search_case_sensitive: false,
            search_whole_word: false,
            search_regex: false,
            scanned_hint_shown: false,
            selected_pages: HashSet::new(),
            last_selected_page: None,
            reading_mode: false,
            paper_tone_override: None,
            flow_doc: None,
            flow_doc_rev: 0,
            annotation_resolver: AnnotationResolverCache::default(),
            pdf_reflow_pages: HashMap::new(),
            pdf_reflow_requested: HashSet::new(),
            pdf_flow_dirty: false,
            pending_flow_sync: None,
            pending_nav: None,
            next_nav_req_id: 1,
            pending_heading_fragment: None,
            current_locator: None,
            last_flow_anchor: (0, 0.0),
            flow_textures: HashMap::new(),
            flow_slice_requested: HashSet::new(),
            reading_spread_idx: 0,
            reading_spread_anim: (0.0, -10.0),
            reading_wheel_accum: 0.0,
            reading_scroll_y: 0.0,
            reading_scroll_down_accum: 0.0,
            last_margin_lane_available: false,
            last_reading_viewport_h: 600.0,
            pending_reading_scroll_delta: 0.0,
            pending_reading_scroll_y: None,
            reading_layout_cache: None,
            single_col_heights: None,
            reading_zoom_anchor: None,
            reading_anchor_lock_frames: 0,
            pre_find_locator: None,
            return_prompt: None,
        }
    }

    fn effective_crop(&self, page: usize) -> NormRect {
        if !self.crop_margins {
            return NormRect {
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            };
        }
        self.page_content_crops
            .get(&page)
            .copied()
            .unwrap_or(NormRect {
                x0: 0.07,
                y0: 0.06,
                x1: 0.93,
                y1: 0.94,
            })
    }

    fn page_display_size(&self, page: usize) -> Vec2 {
        let base = self.page_base_size(page);
        if !self.crop_margins {
            return base;
        }
        let c = self.effective_crop(page);
        if self.rotation_quarters % 2 == 1 {
            Vec2::new(base.x * c.height(), base.y * c.width())
        } else {
            Vec2::new(base.x * c.width(), base.y * c.height())
        }
    }

    fn push_nav_history(&mut self) {
        let cur = NavEntry {
            page: self.current_page,
            scroll_y: if self.reading_mode {
                self.reading_scroll_y
            } else {
                self.last_scroll_offset.y
            },
            locator: self.current_locator.clone(),
        };
        if let Some(last) = self.nav_back.last() {
            let same = match (&last.locator, &cur.locator) {
                (Some(a), Some(b)) => a.matches_same_spot(b),
                _ => last.page == cur.page && (last.scroll_y - cur.scroll_y).abs() < 40.0,
            };
            if same {
                return;
            }
        }
        self.nav_back.push(cur);
        if self.nav_back.len() > 60 {
            self.nav_back.remove(0);
        }
        self.nav_forward.clear();
    }

    /// Priority-arbitrated navigation entry point (P0-02):
    /// Explicit user jumps (bookmarks, search, note wall, TOC) always beat session/view restores.
    fn request_navigation(
        &mut self,
        dest: ContentLocator,
        priority: NavigationPriority,
        record_history: bool,
    ) {
        if let Some(ref cur_req) = self.pending_nav
            && priority < cur_req.priority
        {
            return;
        }
        if record_history {
            self.push_nav_history();
        }
        let id = self.next_nav_req_id;
        self.next_nav_req_id = id.wrapping_add(1);
        let page = dest.page;
        let y_norm = dest.y_norm.clamp(0.0, 1.0);
        let scroll_y = dest.scroll_y;
        self.pending_nav = Some(NavigationRequest::new(id, dest, priority, record_history));

        let count = self.page_count();
        if count > 0 {
            let clamped = page.min(count - 1);
            self.current_page = clamped;
            self.page_input = (clamped + 1).to_string();
            if self.reading_mode {
                self.pending_flow_sync = Some((clamped, y_norm));
            } else if scroll_y > 1.0 && y_norm <= 0.001 {
                self.pending_scroll_offset = Some(Vec2::new(self.last_scroll_offset.x, scroll_y));
                self.pending_scroll_target = None;
                self.pending_scroll_to_page = None;
            } else if y_norm > 0.001 {
                self.pending_scroll_target = Some((clamped, y_norm));
                self.pending_scroll_to_page = None;
            } else {
                self.pending_scroll_to_page = Some(clamped);
                self.pending_scroll_target = None;
            }
            self.pending_zoom_anchor = None;
            self.sticky_zoom_anchor = None;
            self.reading_zoom_anchor = None;
        }
    }

    fn jump_to_page_with_history(&mut self, page: usize) {
        if page != self.current_page {
            self.push_nav_history();
        }
        self.jump_to_page(page);
    }

    fn jump_to_target(&mut self, page: usize, y_norm: f32) {
        self.request_navigation(
            ContentLocator::from_page_y(page, y_norm),
            NavigationPriority::ExplicitUserJump,
            false,
        );
    }

    fn jump_to_target_with_history(&mut self, page: usize, y_norm: f32) {
        self.request_navigation(
            ContentLocator::from_page_y(page, y_norm),
            NavigationPriority::ExplicitUserJump,
            true,
        );
    }

    /// Approximate normalized vertical position at the center of the current viewport on `current_page`.
    fn current_view_center_y_norm(&self) -> f32 {
        let cy = self.last_canvas_inner_rect.center().y;
        if let Some((_, rect)) = self
            .last_page_rects
            .iter()
            .find(|(p, _)| *p == self.current_page)
            && rect.height() > 1.0
        {
            return ((cy - rect.top()) / rect.height()).clamp(0.0, 1.0);
        }
        0.5
    }

    /// Top visible normalized vertical position on `current_page` (for Reading Mode top-aligned sync).
    fn current_view_top_y_norm(&self) -> f32 {
        let top_y = self.last_canvas_inner_rect.top() + 18.0;
        if let Some((_, rect)) = self
            .last_page_rects
            .iter()
            .find(|(p, _)| *p == self.current_page)
            && rect.height() > 1.0
        {
            return ((top_y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        }
        0.0
    }

    fn navigate_back(&mut self) -> bool {
        let Some(prev) = self.nav_back.pop() else {
            return false;
        };
        self.nav_forward.push(NavEntry {
            page: self.current_page,
            scroll_y: if self.reading_mode {
                self.reading_scroll_y
            } else {
                self.last_scroll_offset.y
            },
            locator: self.current_locator.clone(),
        });
        let target_pg = prev.page.min(self.page_count().saturating_sub(1));
        self.current_page = target_pg;
        self.page_input = (target_pg + 1).to_string();
        if self.reading_mode {
            let loc = prev
                .locator
                .unwrap_or_else(|| ContentLocator::from_page_y(target_pg, 0.0));
            let id = self.next_nav_req_id;
            self.next_nav_req_id = id.wrapping_add(1);
            self.pending_flow_sync = Some((loc.page, loc.y_norm));
            self.pending_nav = Some(NavigationRequest::new(
                id,
                loc,
                NavigationPriority::HistoryStep,
                false,
            ));
        } else {
            self.pending_scroll_offset = Some(Vec2::new(self.last_scroll_offset.x, prev.scroll_y));
        }
        self.pending_scroll_to_page = None;
        self.pending_zoom_anchor = None;
        self.sticky_zoom_anchor = None;
        self.reading_zoom_anchor = None;
        self.return_prompt = None;
        true
    }

    fn navigate_forward(&mut self) -> bool {
        let Some(next) = self.nav_forward.pop() else {
            return false;
        };
        self.nav_back.push(NavEntry {
            page: self.current_page,
            scroll_y: if self.reading_mode {
                self.reading_scroll_y
            } else {
                self.last_scroll_offset.y
            },
            locator: self.current_locator.clone(),
        });
        let target_pg = next.page.min(self.page_count().saturating_sub(1));
        self.current_page = target_pg;
        self.page_input = (target_pg + 1).to_string();
        if self.reading_mode {
            let loc = next
                .locator
                .unwrap_or_else(|| ContentLocator::from_page_y(target_pg, 0.0));
            let id = self.next_nav_req_id;
            self.next_nav_req_id = id.wrapping_add(1);
            self.pending_flow_sync = Some((loc.page, loc.y_norm));
            self.pending_nav = Some(NavigationRequest::new(
                id,
                loc,
                NavigationPriority::HistoryStep,
                false,
            ));
        } else {
            self.pending_scroll_offset = Some(Vec2::new(self.last_scroll_offset.x, next.scroll_y));
        }
        self.pending_scroll_to_page = None;
        self.pending_zoom_anchor = None;
        self.sticky_zoom_anchor = None;
        self.reading_zoom_anchor = None;
        self.return_prompt = None;
        true
    }

    /// Arm the unified restrained jump-return pill right BEFORE jumping away to `dest_page`.
    pub(super) fn arm_return_prompt(
        &mut self,
        kind: ReturnPromptKind,
        dest_page: usize,
        now_t: f64,
        is_en: bool,
    ) {
        let origin_page = self.current_page;
        let origin_scroll_y = if self.reading_mode {
            self.reading_scroll_y
        } else {
            self.last_scroll_offset.y
        };
        let origin_locator = self.current_locator.clone().or_else(|| {
            Some(ContentLocator::from_page_y(
                origin_page,
                self.current_view_top_y_norm(),
            ))
        });
        let origin_label = if is_en {
            format!("P.{}", origin_page + 1)
        } else {
            format!("第 {} 页", origin_page + 1)
        };
        self.return_prompt = Some(ReturnOriginPrompt {
            kind,
            origin_page,
            origin_scroll_y,
            origin_locator,
            origin_label,
            dest_page,
            jumped_at: now_t,
            phase: ReturnPromptPhase::InitialVisible { shown_at: now_t },
        });
    }

    /// Observe genuine user scroll or spread-turn activity to drive the non-intrusive single re-offer
    /// (`Dormant -> Reoffered`), or silently expire the prompt if the user wandered far away or returned.
    pub(super) fn observe_return_prompt_activity(
        &mut self,
        scroll_dy_px: f32,
        spread_delta: isize,
        now_t: f64,
    ) {
        let Some(ref mut rp) = self.return_prompt else {
            return;
        };
        if rp.kind == ReturnPromptKind::ReadingMode {
            return;
        }
        if now_t - rp.jumped_at > 180.0 || self.current_page.abs_diff(rp.dest_page) > 6 {
            self.return_prompt = None;
            return;
        }
        if now_t - rp.jumped_at > 1.2 && self.current_page == rp.origin_page {
            let back_at_origin = match (&self.current_locator, &rp.origin_locator) {
                (Some(cur), Some(orig)) if self.reading_mode => cur.matches_same_spot(orig),
                _ => {
                    let cur_sy = if self.reading_mode {
                        self.reading_scroll_y
                    } else {
                        self.last_scroll_offset.y
                    };
                    (cur_sy - rp.origin_scroll_y).abs() < 110.0
                }
            };
            if back_at_origin {
                self.return_prompt = None;
                return;
            }
        }

        if let ReturnPromptPhase::Dormant {
            ref mut scroll_gestures,
            ref mut travel_px,
            ref mut spread_turns,
            ref mut last_gesture_at,
            ref mut saw_down,
            ref mut saw_up,
            ..
        } = rp.phase
        {
            if spread_delta != 0 {
                if now_t - *last_gesture_at >= 0.35 || *spread_turns == 0 {
                    *scroll_gestures = scroll_gestures.saturating_add(1);
                }
                *spread_turns =
                    spread_turns.saturating_add(spread_delta.unsigned_abs().min(4) as u8);
                *last_gesture_at = now_t;
                if spread_delta > 0 {
                    *saw_down = true;
                } else {
                    *saw_up = true;
                }
            } else if scroll_dy_px.abs() >= 3.0 {
                *travel_px += scroll_dy_px.abs();
                if scroll_dy_px > 4.0 {
                    *saw_down = true;
                } else if scroll_dy_px < -4.0 {
                    *saw_up = true;
                }
                if now_t - *last_gesture_at >= 0.45 {
                    *scroll_gestures = scroll_gestures.saturating_add(1);
                    *last_gesture_at = now_t;
                } else if *scroll_gestures == 0 {
                    *scroll_gestures = 1;
                    *last_gesture_at = now_t;
                }
            }
        }
    }

    /// Execute return to the exact origin recorded by `self.return_prompt` (or fallback to `nav_back`).
    pub(super) fn execute_return_from_prompt(&mut self) -> bool {
        let Some(rp) = self.return_prompt.take() else {
            return self.navigate_back();
        };
        if let Some(last) = self.nav_back.last()
            && last.page == rp.origin_page
        {
            return self.navigate_back();
        }
        let target_pg = rp.origin_page.min(self.page_count().saturating_sub(1));
        self.current_page = target_pg;
        self.page_input = (target_pg + 1).to_string();
        if self.reading_mode {
            let loc = rp
                .origin_locator
                .unwrap_or_else(|| ContentLocator::from_page_y(target_pg, 0.0));
            self.request_navigation(loc, NavigationPriority::HistoryStep, false);
        } else {
            self.pending_scroll_offset =
                Some(Vec2::new(self.last_scroll_offset.x, rp.origin_scroll_y));
        }
        self.pending_scroll_to_page = None;
        self.pending_zoom_anchor = None;
        self.sticky_zoom_anchor = None;
        self.reading_zoom_anchor = None;
        true
    }

    fn display_name(&self) -> &str {
        self.meta
            .as_ref()
            .map(|m| m.display_name.as_str())
            .unwrap_or(&self.pending_name)
    }

    fn page_count(&self) -> usize {
        self.meta.as_ref().map_or(0, |m| m.page_sizes.len())
    }

    fn page_base_size(&self, page: usize) -> Vec2 {
        let raw = self
            .meta
            .as_ref()
            .and_then(|m| m.page_sizes.get(page))
            .copied()
            .unwrap_or([595.0, 842.0]);
        if self.rotation_quarters % 2 == 1 {
            Vec2::new(raw[1], raw[0])
        } else {
            Vec2::new(raw[0], raw[1])
        }
    }

    fn page_raw_size(&self, page: usize) -> Vec2 {
        let raw = self
            .meta
            .as_ref()
            .and_then(|m| m.page_sizes.get(page))
            .copied()
            .unwrap_or([595.0, 842.0]);
        Vec2::new(raw[0], raw[1])
    }

    /// True if any annotation in this document belongs in the right-margin callout column.
    fn has_margin_annotations(&self) -> bool {
        self.annotations.items.iter().any(|a| {
            self.creating_comment_id != Some(a.id)
                && (self.expanded_margin_anno_id == Some(a.id)
                    || match &a.kind {
                        AnnotationKind::FreeText { .. }
                        | AnnotationKind::Signature { .. } => false,
                        AnnotationKind::Note { content, .. } => {
                            !content.trim().is_empty() || !a.tags.is_empty() || !a.images.is_empty()
                        }
                        _ => a.has_margin_content(),
                    })
        })
    }

    fn recompute_fit_zoom(&mut self, viewport: Vec2) {
        if self.meta.is_none() || self.fit_mode == FitMode::Custom {
            return;
        }
        let page_sz = self.page_display_size(self.current_page);
        let spread_factor = match self.layout_mode {
            PageLayoutMode::SingleContinuous => 1.0,
            PageLayoutMode::TwoPageSpread => {
                if self.page_count() >= 2 {
                    2.0
                } else {
                    1.0
                }
            }
        };
        let gutter = if spread_factor > 1.5 { 14.0 } else { 0.0 };
        let margin_ext_pt = if self.has_margin_annotations() {
            MARGIN_EXT_PDF_PT
        } else {
            0.0
        };
        let total_row_pt = (page_sz.x * spread_factor + margin_ext_pt).max(1.0);
        let avail_w = (viewport.x - 104.0 - gutter).max(200.0);
        let avail_h = (viewport.y - 58.0).max(200.0);
        let next = match self.fit_mode {
            FitMode::FitWidth => avail_w / total_row_pt,
            FitMode::FitPage => (avail_w / total_row_pt).min(avail_h / page_sz.y.max(1.0)),
            FitMode::Custom => self.zoom,
        };
        self.zoom = next.clamp(MIN_ZOOM, MAX_ZOOM);
        self.smooth_zoom_target = None;
        self.smooth_zoom_cursor = None;
    }

    /// Initiate a restrained, silky zoom glide toward `target_zoom` (snaps instantly when Reduce Motion is on).
    fn zoom_smooth_to(&mut self, target_zoom: f32, cursor_screen_pos: Option<Pos2>, reduced_motion: bool) {
        let clamped = target_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if reduced_motion {
            self.smooth_zoom_target = None;
            self.smooth_zoom_cursor = None;
            self.zoom_around_point(clamped, cursor_screen_pos);
        } else {
            self.fit_mode = FitMode::Custom;
            self.smooth_zoom_target = Some(clamped);
            self.smooth_zoom_cursor = cursor_screen_pos;
        }
    }

    /// Advance smooth zoom interpolation by one frame; returns true while animating.
    fn tick_smooth_zoom(&mut self, dt: f32, now_time: f64, reduced_motion: bool) -> bool {
        let Some(target) = self.smooth_zoom_target else {
            return false;
        };
        let cursor = self.smooth_zoom_cursor;
        let diff = target - self.zoom;
        if reduced_motion || diff.abs() < 0.002 || dt <= 0.0 {
            self.smooth_zoom_target = None;
            self.smooth_zoom_cursor = None;
            self.zoom_around_point(target, cursor);
            self.last_zoom_activity_time = now_time;
            return false;
        }
        // Restrained critically-damped exponential glide (~135ms settling)
        let alpha = 1.0 - (-dt.min(0.05) * 20.0).exp();
        let next = self.zoom + diff * alpha.clamp(0.12, 0.85);
        self.zoom_around_point(next, cursor);
        self.last_zoom_activity_time = now_time;
        true
    }

    /// True sub-pixel cursor-anchored zoom (15% .. 2000%) with sticky burst anchoring:
    /// Captures the exact unclamped normalized coordinates at the start of a continuous zoom burst
    /// and reuses that exact anchor across rapid zoom-in / zoom-out ticks so zero cumulative drift occurs!
    fn zoom_around_point(&mut self, new_zoom: f32, cursor_screen_pos: Option<Pos2>) {
        let old_zoom = self.zoom;
        let clamped = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if (clamped - old_zoom).abs() < 0.0005 {
            return;
        }

        if self.pending_zoom_anchor.is_none() && !self.last_page_rects.is_empty() {
            let inner = self.last_canvas_inner_rect;
            let anchor_screen = cursor_screen_pos
                .filter(|p| inner.contains(*p))
                .unwrap_or_else(|| inner.center());
            let cursor_in_view = anchor_screen - inner.min;

            let reuse_sticky = self.sticky_zoom_anchor.as_mut().and_then(|(sa, ts)| {
                let recent = (self.last_zoom_activity_time - *ts).abs() < 0.75;
                let same_spot = (sa.cursor_in_view - cursor_in_view).length() <= 16.0;
                if recent && same_spot {
                    *ts = self.last_zoom_activity_time;
                    Some(*sa)
                } else {
                    None
                }
            });

            if let Some(sa) = reuse_sticky {
                self.pending_zoom_anchor = Some(sa);
            } else {
                let mut best: Option<(usize, Rect, f32)> = None;
                for &(pg, rect) in &self.last_page_rects {
                    let dx = (anchor_screen.x - rect.right())
                        .max(rect.left() - anchor_screen.x)
                        .max(0.0);
                    let dy = (anchor_screen.y - rect.bottom())
                        .max(rect.top() - anchor_screen.y)
                        .max(0.0);
                    let dist_sq = dx * dx + dy * dy;
                    if best.is_none_or(|(_, _, b)| dist_sq < b) {
                        best = Some((pg, rect, dist_sq));
                    }
                }
                if let Some((page_idx, rect, _)) = best {
                    let norm_x = (anchor_screen.x - rect.left()) / rect.width().max(1.0);
                    let norm_y = (anchor_screen.y - rect.top()) / rect.height().max(1.0);
                    let anchor = PendingZoomAnchor {
                        page_idx,
                        norm_x,
                        norm_y,
                        cursor_in_view,
                    };
                    self.pending_zoom_anchor = Some(anchor);
                    self.sticky_zoom_anchor = Some((anchor, self.last_zoom_activity_time));
                }
            }
        }

        self.fit_mode = FitMode::Custom;
        self.zoom = clamped;
    }

    fn jump_to_page(&mut self, page: usize) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        let clamped = page.min(count - 1);
        self.current_page = clamped;
        self.page_input = (clamped + 1).to_string();
        self.pending_scroll_to_page = Some(clamped);
        self.pending_scroll_target = None;
        self.pending_zoom_anchor = None;
        if self.reading_mode {
            self.pending_flow_sync = Some((clamped, 0.0));
        }
    }

    fn rebuild_search_hits(&mut self) {
        let q = self.search_query.trim().to_owned();
        self.last_searched_query = self.search_query.clone();
        self.search_hits.clear();
        if q.is_empty() {
            self.current_hit = 0;
            return;
        }
        let page_count = self.page_count();
        for page in 0..page_count {
            if let Some(pt) = self.page_texts.get(&page) {
                for (snippet, rects) in pt.search_with_options(
                    &q,
                    self.search_case_sensitive,
                    self.search_whole_word,
                    self.search_regex,
                ) {
                    self.search_hits.push(SearchHit {
                        page,
                        snippet,
                        rects,
                    });
                }
            }
        }
        // P1-11: Position cursor on the first match at or after `current_page` (or 0 if earlier),
        // keeping counter & list strictly synchronized with the new query.
        self.current_hit = self
            .search_hits
            .iter()
            .position(|h| h.page >= self.current_page)
            .unwrap_or(0);
    }

    /// Incrementally insert search matches for a single newly-extracted page in O(page_hits + log H)
    /// without re-scanning already indexed pages (eliminates O(P^2) search cost during background indexing).
    fn append_search_hits_for_page(&mut self, page: usize) {
        let q = self.search_query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        let Some(pt) = self.page_texts.get(&page) else {
            return;
        };
        let new_hits: Vec<SearchHit> = pt
            .search_with_options(
                &q,
                self.search_case_sensitive,
                self.search_whole_word,
                self.search_regex,
            )
            .into_iter()
            .map(|(snippet, rects)| SearchHit {
                page,
                snippet,
                rects,
            })
            .collect();
        if new_hits.is_empty() {
            return;
        }
        // Remove any prior hits on this page (defensive) and insert sorted by page index
        let prev_cur_page = self.search_hits.get(self.current_hit).map(|h| h.page);
        let ins_pos = self.search_hits.partition_point(|h| h.page < page);
        let mut end_pos = ins_pos;
        while end_pos < self.search_hits.len() && self.search_hits[end_pos].page == page {
            end_pos += 1;
        }
        let added = new_hits.len();
        let removed = end_pos - ins_pos;
        self.search_hits.splice(ins_pos..end_pos, new_hits);
        if let Some(cp) = prev_cur_page
            && page < cp
        {
            self.current_hit = self.current_hit.saturating_add(added).saturating_sub(removed);
        }
        if self.current_hit >= self.search_hits.len() {
            self.current_hit = 0;
        }
    }

    fn evict_old_textures(&mut self) {
        const MAX_BASE_PAGES: usize = 20;
        const MAX_BASE_BYTES: usize = 64 * 1024 * 1024;
        let cur = self.current_page;

        let mut base_bytes: usize = self
            .page_textures
            .values()
            .map(|c| c.clean_rgba.len())
            .sum();
        if self.page_textures.len() > MAX_BASE_PAGES || base_bytes > MAX_BASE_BYTES {
            let mut entries: Vec<(usize, u64, usize)> = self
                .page_textures
                .iter()
                .map(|(&p, c)| (p, c.last_used_frame, c.clean_rgba.len()))
                .collect();
            entries.sort_by_key(|&(p, f, _)| (p == cur, f));
            for (page, _, sz) in entries {
                if self.page_textures.len() <= MAX_BASE_PAGES && base_bytes <= MAX_BASE_BYTES {
                    break;
                }
                if page == cur && self.page_textures.len() <= 2 {
                    break;
                }
                self.page_textures.remove(&page);
                self.requested_base.remove(&page);
                base_bytes = base_bytes.saturating_sub(sz);
            }
        }

        const MAX_REGION_PAGES: usize = 8;
        const MAX_REGION_BYTES: usize = 64 * 1024 * 1024;
        let mut region_bytes: usize = self
            .region_textures
            .values()
            .map(|c| c.clean_rgba.len())
            .sum();
        if self.region_textures.len() > MAX_REGION_PAGES || region_bytes > MAX_REGION_BYTES {
            let mut entries: Vec<(usize, u64, usize)> = self
                .region_textures
                .iter()
                .map(|(&p, c)| (p, c.last_used_frame, c.clean_rgba.len()))
                .collect();
            entries.sort_by_key(|&(p, f, _)| (p == cur, f));
            for (page, _, sz) in entries {
                if self.region_textures.len() <= MAX_REGION_PAGES
                    && region_bytes <= MAX_REGION_BYTES
                {
                    break;
                }
                if page == cur && self.region_textures.len() <= 2 {
                    break;
                }
                self.region_textures.remove(&page);
                self.requested_regions.remove(&page);
                region_bytes = region_bytes.saturating_sub(sz);
            }
        }

        // Strict LRU caps on raw un-toned preview buffers (never clear the active page!)
        const MAX_RAW_BASE: usize = 2;
        if self.raw_base_pixels.len() > MAX_RAW_BASE {
            let mut entries: Vec<(usize, u64)> = self
                .raw_base_pixels
                .iter()
                .map(|(&p, &(_, _, _, f))| (p, f))
                .collect();
            entries.sort_by_key(|&(p, f)| (p == cur, f));
            let drop_n = self.raw_base_pixels.len().saturating_sub(MAX_RAW_BASE);
            for (page, _) in entries.into_iter().take(drop_n) {
                self.raw_base_pixels.remove(&page);
            }
        }
        const MAX_RAW_THUMBS: usize = 4;
        if self.raw_thumb_pixels.len() > MAX_RAW_THUMBS {
            let mut entries: Vec<(usize, u64)> = self
                .raw_thumb_pixels
                .iter()
                .map(|(&p, &(_, _, _, f))| (p, f))
                .collect();
            entries.sort_by_key(|&(p, f)| (p == cur, f));
            let drop_n = self.raw_thumb_pixels.len().saturating_sub(MAX_RAW_THUMBS);
            for (page, _) in entries.into_iter().take(drop_n) {
                self.raw_thumb_pixels.remove(&page);
            }
        }

        // Strict LRU cap on page thumbnails so long 500+ page documents never leak GPU VRAM
        const MAX_THUMB_TEXTURES: usize = 48;
        if self.thumb_textures.len() > MAX_THUMB_TEXTURES {
            let mut entries: Vec<(usize, u64)> = self
                .thumb_textures
                .iter()
                .map(|(&p, &(_, f))| (p, f))
                .collect();
            entries.sort_by_key(|&(p, f)| (p == cur, f));
            let drop_n = self.thumb_textures.len().saturating_sub(MAX_THUMB_TEXTURES);
            for (page, _) in entries.into_iter().take(drop_n) {
                self.thumb_textures.remove(&page);
                self.requested_thumbs.remove(&page);
            }
        }
    }

    fn invalidate_page_textures(&mut self) {
        self.page_textures.clear();
        self.region_textures.clear();
        self.requested_base.clear();
        self.requested_regions.clear();
    }

    fn has_session_edits(&self) -> bool {
        self.annotations.items != self.committed.items
            || self.annotations.bookmarks != self.committed.bookmarks
            || self.annotations.dismissed_native_objs != self.committed.dismissed_native_objs
            || matches!(
                self.save_status,
                DocSaveStatus::DraftOnly { .. }
                    | DocSaveStatus::Conflict { .. }
                    | DocSaveStatus::Error { .. }
            )
    }

    fn apply_save_outcome(&mut self, outcome: SaveOutcome) -> SaveOutcome {
        match &outcome {
            SaveOutcome::Saved {
                target,
                mirror_warning,
                ..
            } => {
                self.committed = CommittedSnapshot::from_store(&self.annotations);
                self.annotations.dirty = false;
                self.save_status = DocSaveStatus::Saved {
                    target: target.clone(),
                    mirror_warning: mirror_warning.clone(),
                };
                self.save_banner_dismissed = false;
            }
            SaveOutcome::DraftOnly {
                draft_path,
                primary_error,
                ..
            } => {
                self.annotations.dirty = true;
                self.save_status = DocSaveStatus::DraftOnly {
                    draft_path: draft_path.clone(),
                    primary_error: primary_error.clone(),
                };
                self.save_banner_dismissed = false;
            }
            SaveOutcome::Conflict {
                reason,
                draft_path,
                ..
            } => {
                self.annotations.dirty = true;
                self.save_status = DocSaveStatus::Conflict {
                    reason: reason.clone(),
                    draft_path: draft_path.clone(),
                };
                self.save_banner_dismissed = false;
            }
            SaveOutcome::Failed { reason } => {
                self.annotations.dirty = true;
                self.save_status = DocSaveStatus::Error {
                    reason: reason.clone(),
                };
                self.save_banner_dismissed = false;
            }
        }
        outcome
    }

    /// Single session commit entry point for bookmarks (Q01):
    /// routes through `persistence::commit_document_annotations` with `CommitIntent::BookmarksOnly`,
    /// preserving any uncommitted note edits in the session draft without prematurely committing them!
    fn save_bookmarks_silently(&mut self) -> SaveOutcome {
        if let Some(path) = self.meta.as_ref().and_then(|m| m.path.clone()) {
            let outcome = crate::persistence::commit_document_annotations(
                &path,
                &mut self.annotations,
                &self.committed,
                crate::persistence::CommitIntent::BookmarksOnly,
                "bookmark",
                None,
            );
            match &outcome {
                SaveOutcome::Saved {
                    target,
                    mirror_warning,
                    ..
                } => {
                    self.committed.bookmarks = self.annotations.bookmarks.clone();
                    self.annotations.dirty = self.has_session_edits();
                    if !self.annotations.dirty {
                        self.save_status = DocSaveStatus::Saved {
                            target: target.clone(),
                            mirror_warning: mirror_warning.clone(),
                        };
                    }
                }
                SaveOutcome::DraftOnly {
                    draft_path,
                    primary_error,
                    ..
                } => {
                    self.annotations.dirty = true;
                    self.save_status = DocSaveStatus::DraftOnly {
                        draft_path: draft_path.clone(),
                        primary_error: primary_error.clone(),
                    };
                    self.save_banner_dismissed = false;
                }
                SaveOutcome::Conflict {
                    reason,
                    draft_path,
                    ..
                } => {
                    self.annotations.dirty = true;
                    self.save_status = DocSaveStatus::Conflict {
                        reason: reason.clone(),
                        draft_path: draft_path.clone(),
                    };
                    self.save_banner_dismissed = false;
                }
                SaveOutcome::Failed { reason } => {
                    self.annotations.dirty = true;
                    self.save_status = DocSaveStatus::Error {
                        reason: reason.clone(),
                    };
                    self.save_banner_dismissed = false;
                }
            }
            outcome
        } else {
            self.committed.bookmarks = self.annotations.bookmarks.clone();
            self.annotations.dirty = self.has_session_edits();
            SaveOutcome::Saved {
                target: PathBuf::new(),
                mirror_warning: None,
                save_revision: self.annotations.save_revision,
            }
        }
    }

    fn auto_save(&mut self, enabled: bool) -> Option<SaveOutcome> {
        let dirty_now = self.has_session_edits();
        self.annotations.dirty = dirty_now;
        if enabled
            && dirty_now
            && let Some(path) = self.meta.as_ref().and_then(|m| m.path.clone())
        {
            let outcome = crate::persistence::commit_document_annotations(
                &path,
                &mut self.annotations,
                &self.committed,
                crate::persistence::CommitIntent::FullSave,
                "auto",
                None,
            );
            return Some(self.apply_save_outcome(outcome));
        }
        None
    }

    fn force_save(&mut self) -> SaveOutcome {
        let Some(path) = self.meta.as_ref().and_then(|m| m.path.clone()) else {
            let outcome = SaveOutcome::Failed {
                reason: "当前文档尚未保存到本地磁盘，无法写入批注文件".into(),
            };
            return self.apply_save_outcome(outcome);
        };
        let outcome = crate::persistence::commit_document_annotations(
            &path,
            &mut self.annotations,
            &self.committed,
            crate::persistence::CommitIntent::FullSave,
            "manual",
            None,
        );
        let applied = self.apply_save_outcome(outcome);
        if matches!(applied, SaveOutcome::Saved { .. })
            && let Some(mut j) = self.staged_op_notice.take()
        {
            j.complete_and_cleanup();
        }
        applied
    }

    fn discard_session_edits(&mut self) {
        if let Some(path) = self.meta.as_ref().and_then(|m| m.path.as_ref()) {
            // A03: Clear ONLY THIS session's recovery draft — NEVER delete another process's draft!
            crate::persistence::clear_session_draft(
                path,
                self.annotations.content_fingerprint.as_deref(),
                None,
            );
        }
        // Roll back ONLY in-memory edits to the last committed snapshot — NEVER overwrite valid files on disk!
        self.annotations.rollback_to_committed(&self.committed);
        self.save_status = DocSaveStatus::Clean;
    }

    fn load_annotations_readonly(&mut self, path: &std::path::Path) {
        let res = crate::persistence::inspect_document_annotations(path);
        self.staged_op_notice = crate::persistence::find_incomplete_staged_op(path);
        self.save_status = DocSaveStatus::Clean;
        self.save_banner_dismissed = false;
        match res {
            InspectResult::CleanNew => {
                self.annotations = AnnotationStore::empty_clean();
                self.committed = CommittedSnapshot::from_store(&self.annotations);
                self.inspect_notice = None;
                self.missing_assets.clear();
            }
            InspectResult::Loaded {
                store,
                newer_draft,
                missing_assets,
            } => {
                self.annotations = store;
                self.committed = CommittedSnapshot::from_store(&self.annotations);
                self.missing_assets = missing_assets;
                self.inspect_notice = if newer_draft.is_some() {
                    Some(InspectResult::Loaded {
                        store: AnnotationStore::empty_clean(),
                        newer_draft,
                        missing_assets: self.missing_assets.clone(),
                    })
                } else {
                    None
                };
            }
            InspectResult::RecoverableFromMirror {
                candidate,
                newer_draft,
            } => {
                // Strictly read-only load: show candidate notes in memory & offer explicit link/copy banner;
                // NEVER write sidecar silently on open!
                self.annotations = candidate.store.clone();
                self.annotations.recovered_from_fingerprint =
                    candidate.item_count + candidate.bookmark_count;
                self.committed = CommittedSnapshot::from_store(&self.annotations);
                self.missing_assets = candidate.missing_assets.clone();
                self.inspect_notice = Some(InspectResult::RecoverableFromMirror {
                    candidate,
                    newer_draft,
                });
            }
            InspectResult::CorruptOrUnreadable {
                sidecar_path,
                reason,
                detail,
                recoverable_mirror,
                newer_draft,
                history_count,
            } => {
                // Strictly read-only protection: keep original corrupt/future file untouched!
                let mut st = AnnotationStore::empty_clean();
                st.read_only_corrupt = true;
                self.annotations = st;
                self.committed = CommittedSnapshot::from_store(&self.annotations);
                self.missing_assets.clear();
                self.inspect_notice = Some(InspectResult::CorruptOrUnreadable {
                    sidecar_path,
                    reason,
                    detail,
                    recoverable_mirror,
                    newer_draft,
                    history_count,
                });
            }
            InspectResult::Diverged {
                sidecar_store,
                mirror_candidate,
                missing_assets,
                reason,
            } => {
                self.annotations = sidecar_store.clone();
                self.committed = CommittedSnapshot::from_store(&self.annotations);
                self.missing_assets = missing_assets.clone();
                self.inspect_notice = Some(InspectResult::Diverged {
                    sidecar_store,
                    mirror_candidate,
                    missing_assets,
                    reason,
                });
            }
            InspectResult::EditionMismatch {
                sidecar_store,
                mirror_candidate,
                newer_draft,
                missing_assets,
                old_fingerprint,
                new_fingerprint,
            } => {
                // A23: Check if this edition change is an unfinished paired PDF operation (`OriginalReplaced`)
                // whose live PDF SHA-256 matches `journal.new_sha256` and carries pre-computed `remapped_annotations`!
                let paired_recovery = self.staged_op_notice.as_ref().and_then(|j| {
                    if j.stage != StagedOpStage::OriginalReplaced {
                        return None;
                    }
                    let want_sha = j.new_sha256.as_deref()?;
                    let live_bytes = std::fs::read(path).ok()?;
                    if crate::persistence::sha256_hex(&live_bytes) != want_sha {
                        return None;
                    }
                    j.remapped_annotations.clone()
                });
                if let Some(remapped_pf) = paired_recovery {
                    let mut st = AnnotationStore::from_persisted_file(remapped_pf);
                    st.baseline_token = sidecar_store.baseline_token.clone();
                    st.document_id = sidecar_store.document_id.clone().or(st.document_id);
                    st.save_revision = sidecar_store.save_revision;
                    st.last_saved_at = sidecar_store.last_saved_at;
                    st.content_fingerprint = Some(new_fingerprint);
                    st.dirty = true;
                    self.annotations = st;
                    self.committed = CommittedSnapshot::from_store(&sidecar_store);
                    self.missing_assets = missing_assets;
                    self.inspect_notice = None;
                } else {
                    // Q05 & A21: Isolate old-edition annotations read-only while preserving the on-disk
                    // `baseline_token` & `document_id` so an explicit user migration can commit cleanly!
                    let mut st = AnnotationStore::empty_clean();
                    st.read_only_corrupt = true;
                    st.baseline_token = sidecar_store.baseline_token.clone();
                    st.document_id = sidecar_store.document_id.clone();
                    st.save_revision = sidecar_store.save_revision;
                    st.last_saved_at = sidecar_store.last_saved_at;
                    st.content_fingerprint = Some(new_fingerprint.clone());
                    self.annotations = st;
                    self.committed = CommittedSnapshot::from_store(&self.annotations);
                    self.missing_assets = missing_assets.clone();
                    self.inspect_notice = Some(InspectResult::EditionMismatch {
                        sidecar_store,
                        mirror_candidate,
                        newer_draft,
                        missing_assets,
                        old_fingerprint,
                        new_fingerprint,
                    });
                }
            }
        }
    }
}

pub struct TocoReaderApp {
    engine: PdfEngine,
    settings: AppSettings,
    next_doc_id: u64,
    tabs: Vec<DocTab>,
    active_tab: usize,
    first_visible_tab: usize,
    markup_open: bool,

    // Chrome state
    sidebar_open: bool,
    sidebar_tab: SidebarTab,
    sidebar_width: f32,
    sidebar_resizing: bool,
    sidebar_drag_collapsed: bool,
    doc_nav_panel: Option<DocNavPanel>,
    last_doc_nav_panel: DocNavPanel,
    doc_nav_width: f32,
    doc_nav_resizing: bool,
    doc_nav_drag_collapsed: bool,
    doc_find_open: bool,
    doc_find_list_open: bool,
    doc_find_rect: Rect,
    global_search_open: bool,
    global_search_query: String,
    focus_global_search: bool,
    global_search_cache: GlobalSearchCache,
    global_search_needs_index_check: bool,
    global_search_last_index_check: Option<std::time::Instant>,
    footer_menu_open: bool,
    footer_menu_trigger: Rect,
    fullscreen_mode: bool,
    fullscreen_bar_revealed: bool,
    fullscreen_intro_until: f64,
    /// Auto-Immersive chrome state: glides top tabs & toolbar smoothly away while actively reading.
    immersive_engaged: bool,
    immersive_peek: bool,
    immersive_peek_until: f64,
    /// Reading Mode native character-level text selection, side-avoiding annotation popover,
    /// instant note auto-focus, quiet bottom reading dock & right margin state.
    reading_selection: Option<reading_mode::ReadingSelection>,
    reading_drag_origin: Option<Pos2>,
    reading_inspect_anno: Option<(u64, Rect)>,
    reading_focus_note_id: Option<u64>,
    reading_dock_popover: Option<reading_mode::ReadingDockPopover>,
    reading_hovered_anno: Option<u64>,
    reading_footnote_preview: Option<(String, Pos2)>,
    reading_margin_editing_id: Option<u64>,
    /// Delayed hover preview card for left-sidebar library files: `(path, row_rect, hover_since)`.
    library_hover_card: Option<(PathBuf, Rect, f64)>,
    note_wall_include_highlights: bool,
    focus_page_input: bool,
    split_resizing: bool,
    split_picker_open: bool,
    library_sort: LibrarySortMode,
    recent_sort_by_name: bool,
    located_library_file: Option<(PathBuf, f64)>,
    pending_scroll_to_located: bool,
    library_search_open: bool,
    library_search_query: String,
    anno_search_open: bool,
    pinned_section_collapsed: bool,
    collections_section_collapsed: bool,
    default_section_collapsed: bool,
    feedback: feedback::FeedbackState,
    note_wall_filter_open: bool,
    default_section_expanded_full: bool,
    collapsed_collections: HashSet<String>,
    expanded_collections_full: HashSet<String>,
    collection_dialog: Option<CollectionDialogState>,
    editing_file_alias: Option<PathBuf>,
    editing_file_alias_buf: String,
    library_menu: Option<LibraryMenuKind>,
    settings_open: bool,
    settings_section: SettingsSection,
    settings_pos: Option<Pos2>,
    properties_open: bool,
    backup_modal_open: bool,
    /// Pending read-only backup import preview awaiting explicit user confirmation (P0-05 §changes).
    pending_backup_import: Option<crate::persistence::BackupImportPlan>,
    toolbar_dropdown: Option<ToolbarDropdown>,
    pending_close: Option<PendingClose>,
    allow_window_close: bool,
    always_on_top: bool,
    /// First-time visual comparison modal: `Some((target_theme, selected_page_follows_theme))`
    theme_sync_modal: Option<(AppTheme, bool)>,
    /// Cached real-time rendered preview pair: `(doc_id, page_idx, orig_white_tex, night_invert_tex)`
    theme_preview_cache: Option<(u64, usize, TextureHandle, TextureHandle)>,
    /// Asynchronous Page-1 cover thumbnails for Recent Files on New Tab screen `(tex, last_used_frame)`.
    recent_covers: HashMap<PathBuf, (TextureHandle, u64)>,
    requested_recent_covers: HashSet<PathBuf>,
    /// Single-instance IPC receiver for opening external PDF files in this window.
    ipc_rx: Option<Receiver<Vec<PathBuf>>>,
    /// Recently closed file paths for `Ctrl+Shift+T` restore.
    closed_tabs_history: Vec<PathBuf>,
    /// Visual-only ghost for the most recently closed tab `(rel_x, width, title, started_at)` for a silky 110ms fold-out.
    closing_tab_ghost: Option<(f32, f32, String, f64)>,
    /// Last rendered `(rel_x, width)` per `doc_id` inside the top tab strip.
    last_tab_rel_rects: HashMap<u64, (f32, f32)>,
    /// Optional same-window right split comparison pane.
    split_pane: Option<SplitPaneState>,
    /// Encrypted PDF password unlock dialog (for opening or merging encrypted PDFs).
    password_prompt: Option<PasswordPrompt>,
    /// Pending confirmation dialog before permanently deleting pages from a local PDF.
    pending_delete_pages: Option<(u64, Vec<usize>)>,
    /// Cross-platform GitHub Releases auto-updater controller.
    updater: crate::updater::UpdateController,
    /// Background file-operation completion channel (embed / export / page-organize off UI thread).
    bg_file_op_tx: mpsc::Sender<BgFileOpResult>,
    bg_file_op_rx: Receiver<BgFileOpResult>,
    /// Active in-flight heavy disk operations keyed by `doc_id` -> status text (prevents concurrent writes).
    busy_docs: HashMap<u64, String>,
    /// Last timestamp we checked file modification times for auto hot-reload.
    last_mtime_check: f64,

    tool: ToolMode,
    anno_color: AnnoColor,
    stroke_width: f32,
    focus_search_input: bool,
    context_menu: Option<ContextMenuKind>,
    context_submenu: Option<ContextSubmenu>,
    last_viewport_size: Vec2,
    frame_counter: u64,
    toast_msg: Option<(String, f64, bool)>,
    pending_toast: Option<String>,
    /// Interactive hover & pinned citation / figure mini-PDF viewers.
    next_link_preview_id: u64,
    link_hover_preview: Option<link_preview::MiniPdfViewer>,
    pinned_link_previews: Vec<link_preview::MiniPdfViewer>,
    /// LRU-capped texture cache for pasted sticky-note PNG images (`filename -> (tex, [w, h], last_used_frame)`).
    note_image_textures: HashMap<String, (TextureHandle, [usize; 2], u64)>,
    /// Currently open lightbox filename when clicking an attached sticky-note image.
    note_image_lightbox: Option<String>,
    /// One wall tab per window. Cards use a separate local shelf, never PDF sidecars.
    studio: card_studio::Studio,
    note_wall_query: String,
    note_wall_color: Option<AnnoColor>,
    note_wall_tag: Option<String>,
    note_wall_cache: NoteWallCache,
    /// Persistent local library full-text search index (§8.2) for searching closed books.
    library_search_index: crate::search_index::LibrarySearchIndex,
    /// Interactive editorial Excerpt Card export designer modal.
    card_export_modal: Option<card_studio::CardDraft>,
    /// Electronic signature studio modal & drawing pad state.
    signature_modal_open: bool,
    sig_pad_strokes: Vec<Vec<[f32; 2]>>,
    sig_pad_redo: Vec<Vec<[f32; 2]>>,
    sig_active_stroke: Vec<[f32; 2]>,
    sig_replay_start: Option<f64>,
    sig_ink_rgb: [u8; 3],
    active_signature: Option<SavedSignature>,
    /// Subtle, non-intrusive ambient visual cues (brief fading glow ring on destination buttons/rows).
    doc_nav_cue_until: f64,
    sidebar_cue_until: f64,
    created_col_cue: Option<(String, f64)>,
    /// Right-click context menu on a thumbnail in the Pages organizer panel: `(page_idx, screen_pos)`.
    page_thumb_menu: Option<(usize, Pos2)>,

    // Mouse / gesture navigation state
    autoscroll_anchor: Option<Pos2>,
    middle_press_origin: Option<Pos2>,
    middle_is_dragging: bool,
    blank_longpress: Option<(Pos2, f64)>,
    longpress_panning: bool,
    last_wheel_zoom_time: f64,
    wheel_zoom_streak: f32,
}

impl TocoReaderApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: LaunchOptions) -> Self {
        Self::with_settings(&cc.egui_ctx, opts, AppSettings::load())
    }

    fn with_settings(ctx: &egui::Context, opts: LaunchOptions, mut settings: AppSettings) -> Self {
        configure_fonts(ctx);
        if let Some(lang) = opts.force_language {
            settings.language = lang;
        }
        if let Some(t) = opts.force_theme {
            settings.app_theme = t;
            if settings.page_follows_theme {
                settings.paper_tone = match t {
                    AppTheme::Light => PaperTone::PureWhite,
                    AppTheme::Dark => PaperTone::NightInvert,
                };
            }
        }
        if let Some(tone) = opts.force_paper_tone {
            settings.paper_tone = tone;
        }
        apply_theme(ctx, settings.app_theme);

        let initial_theme_modal = if opts.open_theme_prompt {
            let next = match settings.app_theme {
                AppTheme::Light => AppTheme::Dark,
                AppTheme::Dark => AppTheme::Light,
            };
            Some((next, settings.page_follows_theme))
        } else {
            None
        };
        let ipc_rx = if opts.enable_ipc {
            let (tx, rx) = mpsc::channel();
            spawn_ipc_listener(tx, ctx.clone());
            Some(rx)
        } else {
            None
        };
        let _ = opts.open_bookmarks;
        let engine = PdfEngine::spawn(ctx.clone());
        let (bg_file_op_tx, bg_file_op_rx) = mpsc::channel();
        let has_initial_files = !opts.initial_files.is_empty() || opts.demo_mode;
        let (init_sidebar_open, init_sidebar_tab, init_doc_nav, init_doc_find) =
            match opts.open_sidebar_tab {
                Some(SidebarTab::Pages) => (false, SidebarTab::Library, Some(DocNavPanel::Pages), false),
                Some(SidebarTab::Outline) => (false, SidebarTab::Library, Some(DocNavPanel::Outline), false),
                Some(SidebarTab::Bookmarks) => (false, SidebarTab::Library, Some(DocNavPanel::Bookmarks), false),
                Some(SidebarTab::Annotations) => (false, SidebarTab::Library, Some(DocNavPanel::Annotations), false),
                Some(SidebarTab::Search) => (false, SidebarTab::Library, None, true),
                Some(SidebarTab::Recent) => (true, SidebarTab::Recent, None, false),
                Some(SidebarTab::Library) => (true, SidebarTab::Library, None, false),
                Some(SidebarTab::NoteWall) => (true, SidebarTab::NoteWall, None, false),
                None => (
                    !has_initial_files,
                    SidebarTab::Library,
                    None,
                    false,
                ),
            };
        let mut app = Self {
            engine,
            next_doc_id: 1,
            tabs: Vec::new(),
            active_tab: 0,
            first_visible_tab: 0,
            markup_open: opts.open_markup_bar,
            sidebar_open: init_sidebar_open,
            sidebar_tab: init_sidebar_tab,
            sidebar_width: SIDEBAR_WIDTH,
            sidebar_resizing: false,
            sidebar_drag_collapsed: false,
            doc_nav_panel: init_doc_nav,
            last_doc_nav_panel: init_doc_nav.unwrap_or(DocNavPanel::Pages),
            doc_nav_width: 264.0,
            doc_nav_resizing: false,
            doc_nav_drag_collapsed: false,
            doc_find_open: init_doc_find,
            doc_find_list_open: false,
            doc_find_rect: Rect::NOTHING,
            global_search_open: false,
            global_search_query: String::new(),
            focus_global_search: false,
            global_search_cache: GlobalSearchCache::default(),
            global_search_needs_index_check: true,
            global_search_last_index_check: None,
            footer_menu_open: false,
            footer_menu_trigger: Rect::NOTHING,
            fullscreen_mode: false,
            fullscreen_bar_revealed: false,
            fullscreen_intro_until: -10.0,
            immersive_engaged: false,
            immersive_peek: false,
            immersive_peek_until: -10.0,
            reading_selection: None,
            reading_drag_origin: None,
            reading_inspect_anno: None,
            reading_focus_note_id: None,
            reading_dock_popover: None,
            reading_hovered_anno: None,
            reading_footnote_preview: None,
            reading_margin_editing_id: None,
            library_hover_card: None,
            note_wall_include_highlights: false,
            focus_page_input: false,
            split_resizing: false,
            split_picker_open: false,
            library_sort: LibrarySortMode::Default,
            recent_sort_by_name: false,
            located_library_file: None,
            pending_scroll_to_located: false,
            library_search_open: false,
            library_search_query: String::new(),
            anno_search_open: false,
            pinned_section_collapsed: false,
            collections_section_collapsed: false,
            default_section_collapsed: false,
            feedback: feedback::FeedbackState::default(),
            note_wall_filter_open: false,
            default_section_expanded_full: false,
            collapsed_collections: HashSet::new(),
            expanded_collections_full: HashSet::new(),
            collection_dialog: if opts.open_collection_dialog {
                Some(CollectionDialogState::new_create(None))
            } else {
                None
            },
            editing_file_alias: None,
            editing_file_alias_buf: String::new(),
            library_menu: None,
            settings_open: opts.open_settings,
            settings_section: opts.initial_settings_section.unwrap_or(SettingsSection::Reading),
            settings_pos: None,
            properties_open: false,
            backup_modal_open: false,
            pending_backup_import: None,
            toolbar_dropdown: None,
            pending_close: None,
            allow_window_close: false,
            always_on_top: false,
            theme_sync_modal: initial_theme_modal,
            theme_preview_cache: None,
            recent_covers: HashMap::new(),
            requested_recent_covers: HashSet::new(),
            ipc_rx,
            closed_tabs_history: Vec::new(),
            closing_tab_ghost: None,
            last_tab_rel_rects: HashMap::new(),
            split_pane: None,
            password_prompt: None,
            pending_delete_pages: None,
            updater: crate::updater::UpdateController::default(),
            bg_file_op_tx,
            bg_file_op_rx,
            busy_docs: HashMap::new(),
            last_mtime_check: 0.0,
            tool: ToolMode::Select,
            anno_color: settings.default_anno_color,
            stroke_width: settings.default_stroke_width,
            focus_search_input: false,
            context_menu: None,
            context_submenu: None,
            last_viewport_size: Vec2::new(1000.0, 740.0),
            frame_counter: 0,
            toast_msg: None,
            pending_toast: None,
            next_link_preview_id: 1,
            link_hover_preview: None,
            pinned_link_previews: Vec::new(),
            note_image_textures: HashMap::new(),
            note_image_lightbox: None,
            studio: card_studio::Studio::default(),
            note_wall_query: String::new(),
            note_wall_color: None,
            note_wall_tag: None,
            note_wall_cache: NoteWallCache {
                dirty: true,
                ..NoteWallCache::default()
            },
            library_search_index: crate::search_index::LibrarySearchIndex::default(),
            card_export_modal: None,
            signature_modal_open: false,
            sig_pad_strokes: Vec::new(),
            sig_pad_redo: Vec::new(),
            sig_active_stroke: Vec::new(),
            sig_replay_start: None,
            sig_ink_rgb: [20, 20, 20],
            active_signature: None,
            doc_nav_cue_until: -10.0,
            sidebar_cue_until: -10.0,
            created_col_cue: None,
            page_thumb_menu: None,
            autoscroll_anchor: None,
            middle_press_origin: None,
            middle_is_dragging: false,
            blank_longpress: None,
            longpress_panning: false,
            last_wheel_zoom_time: -10.0,
            wheel_zoom_streak: 0.0,
            settings,
        };

        for path in opts.initial_files {
            let s = path.to_string_lossy();
            if s.starts_with("tocoreader://") {
                app.handle_deep_link(&s);
            } else {
                app.open_file_path(path);
            }
        }
        if let Some(pg) = opts.initial_page
            && let Some(tab) = app.current_tab_mut()
            && !tab.is_blank
        {
            tab.pending_scroll_to_page = Some(pg);
        }
        if opts.demo_mode && app.tabs.is_empty() {
            app.open_demo_tabs();
        }
        // Phase 1: Automatically restore previous reading session (tabs, page, zoom, scroll, split)
        // when launching the app normally without explicit CLI files/modals.
        if app.tabs.is_empty()
            && app.settings.restore_last_session
            && !opts.open_settings
            && !opts.open_collection_dialog
            && !opts.open_theme_prompt
            && let Some(sess) = app.settings.last_session.clone()
        {
            app.restore_saved_session(&sess);
        }
        if app.tabs.is_empty() {
            app.open_blank_tab();
        }
        if opts.open_sidebar_tab == Some(SidebarTab::NoteWall) {
            app.open_note_wall_tab();
        }
        if opts.open_split && !app.tabs.is_empty() {
            let right_idx = if app.tabs.len() >= 2 { 0 } else { app.active_tab };
            app.split_pane = Some(SplitPaneState::new(right_idx, 0, Some(0)));
        }
        #[cfg(not(test))]
        if app.settings.auto_check_updates
            && opts.enable_ipc
            && !opts.demo_mode
            && !opts.open_settings
            && !opts.open_collection_dialog
            && !opts.open_theme_prompt
        {
            app.updater.start_check(ctx, false);
        }
        app
    }

    pub(super) fn has_blocking_overlay(&self) -> bool {
        self.global_search_open
            || self.footer_menu_open
            || self.settings_open
            || self.properties_open
            || self.backup_modal_open
            || self.signature_modal_open
            || self.card_export_modal.is_some()
            || self.note_image_lightbox.is_some()
            || self.pending_close.is_some()
            || self.pending_delete_pages.is_some()
            || self.toolbar_dropdown.is_some()
            || self.context_menu.is_some()
            || self.library_menu.is_some()
            || self.collection_dialog.is_some()
            || self.theme_sync_modal.is_some()
            || self.password_prompt.is_some()
            || self.page_thumb_menu.is_some()
            || self.updater.modal_open
            || self.feedback.open
    }

    fn lang(&self) -> ResolvedLang {
        self.settings.language.resolve()
    }

    fn tr(&self) -> &'static Strings {
        strings(self.lang())
    }

    /// Collect autocomplete tag candidates from the current document and all open tabs,
    /// ranked by exact prefix match -> substring match -> usage frequency, excluding already-attached tags.
    fn collect_tag_suggestions(&self, current_tags: &[String], query: &str) -> Vec<String> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (ti, tab) in self.tabs.iter().enumerate() {
            let weight = if ti == self.active_tab { 3 } else { 1 };
            for anno in &tab.annotations.items {
                for tag in &anno.tags {
                    let clean = tag.trim().trim_start_matches('#');
                    if !clean.is_empty() {
                        *counts.entry(clean.to_owned()).or_insert(0) += weight;
                    }
                }
            }
        }
        let q = query.trim().trim_start_matches('#').to_lowercase();
        let mut candidates: Vec<(u8, usize, String)> = counts
            .into_iter()
            .filter(|(tag, _)| !current_tags.iter().any(|c| c.eq_ignore_ascii_case(tag)))
            .filter_map(|(tag, freq)| {
                let lower = tag.to_lowercase();
                if q.is_empty() {
                    Some((1u8, freq, tag))
                } else if lower.starts_with(&q) {
                    Some((0u8, freq, tag))
                } else if lower.contains(&q) {
                    Some((1u8, freq, tag))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
        });
        candidates.into_iter().take(6).map(|(_, _, t)| t).collect()
    }

    fn format_load_error(&self, raw: &str, path_hint: Option<&std::path::Path>) -> String {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let kind = path_hint.and_then(DocumentKind::from_path);
        if raw == "ENCRYPTED_MEMORY" {
            t.err_encrypted_needs_pw.to_owned()
        } else if let Some(rest) = raw.strip_prefix("IO_ERROR: ") {
            if is_en {
                format!("Unable to read file (check drive connection or permissions): {rest}")
            } else {
                format!("无法读取文件（请检查外接盘连接或访问权限）：{rest}")
            }
        } else if let Some(rest) = raw.strip_prefix("PARSE_ERROR: ") {
            match kind {
                Some(DocumentKind::Pdf) | None => format!("{} ({rest})", t.err_pdf_corrupt_hint),
                Some(DocumentKind::Epub) => {
                    if is_en {
                        format!("Unable to open EPUB book ({rest})")
                    } else {
                        format!("无法解析该 EPUB 电子书（{rest}）")
                    }
                }
                Some(DocumentKind::Cbz) => {
                    if is_en {
                        format!("Unable to open CBZ comic archive ({rest})")
                    } else {
                        format!("压缩包中没有可读图片或已损坏（{rest}）")
                    }
                }
                Some(DocumentKind::Image) => {
                    if is_en {
                        format!("Unable to decode image ({rest})")
                    } else {
                        format!("无法解码该图片文件（{rest}）")
                    }
                }
                Some(DocumentKind::Markdown | DocumentKind::PlainText) => {
                    if is_en {
                        format!("Unable to read text document ({rest})")
                    } else {
                        format!("无法读取该文本文档（{rest}）")
                    }
                }
            }
        } else {
            raw.to_owned()
        }
    }

    fn palette(&self) -> ThemePalette {
        ThemePalette::for_theme(self.settings.app_theme)
    }

    fn current_tab(&self) -> Option<&DocTab> {
        self.tabs.get(self.active_tab)
    }

    fn current_tab_mut(&mut self) -> Option<&mut DocTab> {
        self.tabs.get_mut(self.active_tab)
    }

    fn show_toast(&mut self, ctx: &egui::Context, msg: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.toast_msg = Some((msg.into(), now + 2.2, false));
    }

    fn show_centered_toast(&mut self, ctx: &egui::Context, msg: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.toast_msg = Some((msg.into(), now + 2.8, true));
    }

    fn toggle_theme_action(&mut self, ctx: &egui::Context) {
        let target = match self.settings.app_theme {
            AppTheme::Light => AppTheme::Dark,
            AppTheme::Dark => AppTheme::Light,
        };
        if !self.settings.theme_sync_prompted {
            self.theme_sync_modal = Some((target, self.settings.page_follows_theme));
        } else {
            self.apply_theme_switch(ctx, target);
        }
    }

    fn apply_theme_switch(&mut self, ctx: &egui::Context, target: AppTheme) {
        self.settings.app_theme = target;
        apply_theme(ctx, target);
        if self.settings.page_follows_theme {
            let new_tone = match target {
                AppTheme::Light => PaperTone::PureWhite,
                AppTheme::Dark => PaperTone::NightInvert,
            };
            if self.settings.paper_tone != new_tone {
                self.settings.paper_tone = new_tone;
                for tab in &mut self.tabs {
                    tab.invalidate_page_textures();
                    tab.invalidate_flow_slices();
                }
                if let Some(sp) = &mut self.split_pane {
                    sp.invalidate_regions();
                }
            }
        }
        self.settings.save();
    }

    fn toggle_always_on_top(&mut self, ctx: &egui::Context) {
        self.always_on_top = !self.always_on_top;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }));
    }

    fn is_immersive_fullscreen(&self, ctx: &egui::Context) -> bool {
        self.fullscreen_mode || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let next = !self.is_immersive_fullscreen(ctx);
        let now = ctx.input(|i| i.time);
        self.fullscreen_mode = next;
        // Show the top toolbar initially upon entering fullscreen, then smoothly slide it upward away.
        self.fullscreen_bar_revealed = next;
        self.fullscreen_intro_until = if next { now + 1.6 } else { -10.0 };
        self.footer_menu_open = false;
        self.toolbar_dropdown = None;
        self.library_menu = None;
        if next {
            // Seed animation to 1.0 immediately so the bar appears visible and then glides upward out.
            let _ = ctx.animate_bool_with_time(Id::new("fs_top_bar_anim"), true, 0.0);
            ctx.request_repaint();
            let msg = self.tr().toast_fullscreen_entered;
            self.show_centered_toast(ctx, msg);
        }
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(next));
    }

    fn open_files_dialog(&mut self) {
        let filter = DocumentKind::dialog_filter_name(self.lang());
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(filter, SUPPORTED_EXTENSIONS)
            .pick_files()
        {
            for path in paths {
                self.open_file_path(path);
            }
        }
    }

    fn open_blank_tab(&mut self) {
        let doc_id = self.next_doc_id;
        self.next_doc_id += 1;
        let mut tab = DocTab::new(doc_id, self.tr().new_tab.to_owned(), &self.settings);
        tab.is_blank = true;
        self.tabs.push(tab);
        self.switch_to_tab(self.tabs.len() - 1);
    }

    pub(super) fn on_recent_tab(&self) -> bool {
        self.current_tab().is_some_and(|tab| tab.is_recent)
    }

    pub(super) fn open_recent_tab(&mut self) {
        let index = self
            .tabs
            .iter()
            .position(|t| t.is_recent)
            .unwrap_or_else(|| {
                let mut tab = DocTab::new(
                    self.next_doc_id,
                    self.tr().recent.to_owned(),
                    &self.settings,
                );
                self.next_doc_id += 1;
                tab.is_blank = true;
                tab.is_recent = true;
                self.tabs.push(tab);
                self.tabs.len() - 1
            });
        self.switch_to_tab(index);
    }

    fn open_file_path(&mut self, path: PathBuf) {
        if let Some(existing_idx) = self.tabs.iter().position(|t| {
            t.meta
                .as_ref()
                .and_then(|m| m.path.as_ref())
                .or(t.pending_path.as_ref())
                .is_some_and(|p| p == &path)
        }) {
            self.footer_menu_open = false;
            self.switch_to_tab(existing_idx);
            return;
        }

        let display_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "document".to_owned());
        let doc_id = self.next_doc_id;
        self.next_doc_id += 1;

        let mut tab = DocTab::new(doc_id, display_name, &self.settings);
        tab.pending_path = Some(path.clone());
        tab.load_annotations_readonly(&path);
        tab.file_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();

        // Restore complete per-document context (zoom, fit, layout, crop, rotation, reading mode, paper tone, scroll)!
        if let Some(ds) = self.settings.get_doc_state(&path).cloned() {
            tab.fit_mode = match ds.fit_mode {
                SavedFitMode::FitWidth => FitMode::FitWidth,
                SavedFitMode::FitPage => FitMode::FitPage,
                SavedFitMode::Custom => FitMode::Custom,
            };
            tab.zoom = ds.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            tab.layout_mode = ds.layout_mode;
            tab.crop_margins = ds.crop_margins;
            tab.rotation_quarters = ds.rotation_quarters % 4;
            tab.reading_mode = ds.reading_mode;
            tab.paper_tone_override = ds.paper_tone;
            if self.settings.remember_last_page {
                if let Some(loc) = ds.locator {
                    tab.request_navigation(loc, NavigationPriority::DocViewRestore, false);
                } else if ds.page > 0 || ds.scroll_y > 1.0 {
                    let mut loc = ContentLocator::from_page_y(ds.page, 0.0);
                    loc.scroll_y = ds.scroll_y.max(0.0);
                    tab.request_navigation(loc, NavigationPriority::DocViewRestore, false);
                    tab.preserve_on_reload = Some((ds.page, Vec2::new(0.0, ds.scroll_y.max(0.0))));
                }
            }
        }

        let saved_pw = self.settings.saved_password_for(&path);
        if let Some(ref pw) = saved_pw {
            tab.password = Some(pw.clone());
            tab.used_saved_password = true;
        }

        // Respect the user's current left sidebar state — never force-close or force-open it!
        self.footer_menu_open = false;
        if self.tabs.get(self.active_tab).is_some_and(|t| t.is_blank) {
            self.tabs[self.active_tab] = tab;
            if !self.sidebar_open && self.settings.open_sidebar_by_default {
                self.doc_nav_panel = Some(DocNavPanel::Pages);
            }
        } else {
            self.tabs.push(tab);
            self.switch_to_tab(self.tabs.len() - 1);
        }
        // P1-02: Do NOT pollute Recent Files before the file actually loads cleanly!
        // `record_recent` & `last_session` are recorded inside `EngineEvent::Loaded`.
        self.engine.send(EngineCommand::LoadFile {
            doc_id,
            path,
            password: saved_pw,
        });
    }

    /// Parse and safely resolve an opaque `tocoreader://open?doc=<token>&page=<1-based>[&uid=<record_uid>]` deep link.
    /// Security & Identity (Q16 / Q24 / A27 / B12):
    /// - Resolves strictly by `doc_bindings.json` binding, `document_id`, or unique `content_fingerprint`.
    /// - Verifies source edition fingerprint before switching/opening so a replaced book at the old path is NEVER silently opened (A27)!
    /// - Supports record-level `&uid=` targeting so multiple annotations/bookmarks on the same page resolve accurately (B12).
    pub(super) fn handle_deep_link(&mut self, uri: &str) -> bool {
        let Some((doc_token, page_1based, record_uid)) = parse_tocoreader_deep_link(uri) else {
            return false;
        };
        let target_page = page_1based.saturating_sub(1);

        let resolve_target_in_tab = |tab: &mut DocTab| {
            if let Some(ref uid) = record_uid {
                if let Some(a) = tab.annotations.items.iter().find(|a| a.record_uid == *uid) {
                    let aid = a.id;
                    let pg = a.page;
                    let y = a.anchor_norm()[1];
                    tab.selected_anno_id = Some(aid);
                    tab.request_navigation(
                        ContentLocator::from_page_y(pg, y),
                        NavigationPriority::ExplicitUserJump,
                        true,
                    );
                    return;
                }
                if let Some(b) = tab.annotations.bookmarks.iter().find(|b| b.record_uid == *uid) {
                    let loc = b
                        .locator
                        .clone()
                        .unwrap_or_else(|| ContentLocator::from_page_y(b.page, b.y_norm));
                    tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, true);
                    return;
                }
            }
            tab.request_navigation(
                ContentLocator::from_page_y(target_page, 0.0),
                NavigationPriority::ExplicitUserJump,
                true,
            );
        };

        // 0) Resolve via persistent lightweight binding registry first, verifying source edition (A27)!
        let bound_verified = crate::persistence::resolve_doc_binding(&doc_token).and_then(|b| {
            if !b.path.is_file() {
                return None;
            }
            if let Some(ref expected_fp) = b.content_fingerprint {
                let live_fp = crate::annotations::compute_pdf_fingerprint(&b.path);
                if live_fp.as_deref() != Some(expected_fp.as_str()) {
                    return None;
                }
            }
            Some((crate::persistence::canonical_path_key(&b.path), b.path))
        });

        // 1) Check already open tabs by exact document_id, verified bound path, or unique fingerprint
        let mut open_matches: Vec<usize> = Vec::new();
        for ti in 0..self.tabs.len() {
            let tab = &self.tabs[ti];
            if tab.is_blank || tab.is_note_wall || tab.is_recent {
                continue;
            }
            let tab_path = tab
                .meta
                .as_ref()
                .and_then(|m| m.path.as_ref())
                .or(tab.pending_path.as_ref());
            let tab_path_key = tab_path.map(|p| crate::persistence::canonical_path_key(p));
            let exact_id = tab.annotations.document_id.as_deref() == Some(doc_token.as_str())
                && !matches!(tab.inspect_notice, Some(InspectResult::EditionMismatch { .. }));
            let exact_bound = bound_verified
                .as_ref()
                .is_some_and(|(bk, _)| tab_path_key.as_deref() == Some(bk.as_str()));
            let exact_fp = tab.annotations.content_fingerprint.as_deref() == Some(doc_token.as_str());
            if exact_id || exact_bound {
                self.switch_to_tab(ti);
                resolve_target_in_tab(&mut self.tabs[ti]);
                return true;
            }
            if exact_fp {
                open_matches.push(ti);
            }
        }
        if open_matches.len() == 1 {
            let ti = open_matches[0];
            self.switch_to_tab(ti);
            resolve_target_in_tab(&mut self.tabs[ti]);
            return true;
        }

        // 2) If bound to an existing verified disk file not currently open, open it directly!
        if let Some((_, bound_path)) = bound_verified {
            self.open_file_path(bound_path);
            if let Some(tab) = self.current_tab_mut() {
                resolve_target_in_tab(tab);
            }
            return true;
        }

        // 3) Resolve against known library / recent files on disk by exact document_id or unique fingerprint
        let mut fp_disk_matches: Vec<PathBuf> = Vec::new();
        let mut seen_keys: HashSet<String> = HashSet::new();
        for p in self.settings.all_known_file_paths() {
            if !p.is_file() || !seen_keys.insert(crate::persistence::canonical_path_key(&p)) {
                continue;
            }
            if let InspectResult::Loaded { store, .. } =
                crate::persistence::inspect_document_annotations(&p)
                && store.document_id.as_deref() == Some(doc_token.as_str())
            {
                self.open_file_path(p);
                if let Some(tab) = self.current_tab_mut() {
                    resolve_target_in_tab(tab);
                }
                return true;
            }
            if let Some(fp) = crate::annotations::compute_pdf_fingerprint(&p)
                && fp == doc_token
            {
                fp_disk_matches.push(p);
            }
        }
        if fp_disk_matches.len() == 1 {
            self.open_file_path(fp_disk_matches.remove(0));
            if let Some(tab) = self.current_tab_mut() {
                resolve_target_in_tab(tab);
            }
            return true;
        }

        false
    }

    /// Open `path` directly inside the right Split Pane WITHOUT hijacking or switching `self.active_tab`!
    /// If `path` is already open in a tab, binds the right pane to that existing tab; otherwise loads
    /// it in a background tab and points the right pane at it so the reader's left book stays intact.
    pub(super) fn open_file_in_split(&mut self, path: PathBuf) {
        let target_idx = if let Some(existing) = self.tabs.iter().position(|t| {
            t.meta
                .as_ref()
                .and_then(|m| m.path.as_ref())
                .or(t.pending_path.as_ref())
                .is_some_and(|p| p == &path)
        }) {
            existing
        } else {
            let display_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "document".to_owned());
            let doc_id = self.next_doc_id;
            self.next_doc_id += 1;
            let mut tab = DocTab::new(doc_id, display_name, &self.settings);
            tab.pending_path = Some(path.clone());
            tab.load_annotations_readonly(&path);
            tab.file_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            let saved_pw = self.settings.saved_password_for(&path);
            if let Some(ref pw) = saved_pw {
                tab.password = Some(pw.clone());
                tab.used_saved_password = true;
            }
            self.tabs.push(tab);
            self.engine.send(EngineCommand::LoadFile {
                doc_id,
                path,
                password: saved_pw,
            });
            self.tabs.len() - 1
        };
        let pg = self.tabs[target_idx].current_page;
        self.split_pane = Some(SplitPaneState::new(target_idx, pg, Some(pg)));
    }

    fn reopen_closed_tab(&mut self, ctx: &egui::Context) {
        while let Some(path) = self.closed_tabs_history.pop() {
            if path.exists() {
                self.open_file_path(path);
                return;
            }
        }
        let msg = self.tr().no_closed_tabs;
        self.show_toast(ctx, msg);
    }

    fn toggle_split_view(&mut self, ctx: &egui::Context) {
        if self.split_pane.is_some() {
            self.split_pane = None;
            return;
        }
        if self.current_tab().is_none_or(|t| t.meta.is_none()) {
            let msg = if self.lang() == ResolvedLang::EnUs {
                "Open a document before enabling split view"
            } else {
                "请先打开文档再开启分屏"
            };
            self.show_toast(ctx, msg);
            return;
        }
        let target_idx = self
            .tabs
            .iter()
            .enumerate()
            .find(|(i, t)| *i != self.active_tab && t.meta.is_some())
            .map(|(i, _)| i)
            .unwrap_or(self.active_tab);
        let cur_page = self.tabs[target_idx].current_page;
        self.split_pane = Some(SplitPaneState::new(target_idx, cur_page, Some(cur_page)));
    }

    fn restore_saved_session(&mut self, sess: &SavedSession) {
        let mut old_to_new: Vec<Option<usize>> = Vec::with_capacity(sess.tabs.len());
        let mut missing_split = false;
        for st in &sess.tabs {
            if !st.path.exists() {
                old_to_new.push(None);
                continue;
            }
            let display_name = st
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "document.pdf".to_owned());
            let doc_id = self.next_doc_id;
            self.next_doc_id += 1;

            let mut tab = DocTab::new(doc_id, display_name, &self.settings);
            tab.load_annotations_readonly(&st.path);
            tab.file_mtime = std::fs::metadata(&st.path).and_then(|m| m.modified()).ok();
            tab.fit_mode = match st.fit_mode {
                SavedFitMode::FitWidth => FitMode::FitWidth,
                SavedFitMode::FitPage => FitMode::FitPage,
                SavedFitMode::Custom => FitMode::Custom,
            };
            tab.zoom = st.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            tab.layout_mode = st.layout_mode;
            tab.crop_margins = st.crop_margins;
            tab.rotation_quarters = st.rotation_quarters % 4;
            tab.reading_mode = st.reading_mode;
            if self.settings.remember_last_page {
                if let Some(ref loc) = st.locator {
                    tab.request_navigation(loc.clone(), NavigationPriority::SessionRestore, false);
                } else if st.page > 0 || st.scroll_y > 1.0 {
                    let mut loc = ContentLocator::from_page_y(st.page, 0.0);
                    loc.scroll_y = st.scroll_y.max(0.0);
                    tab.request_navigation(loc, NavigationPriority::SessionRestore, false);
                    tab.preserve_on_reload = Some((st.page, Vec2::new(0.0, st.scroll_y.max(0.0))));
                }
            }
            let saved_pw = self.settings.saved_password_for(&st.path);
            if let Some(ref pw) = saved_pw {
                tab.password = Some(pw.clone());
                tab.used_saved_password = true;
            }
            let new_idx = self.tabs.len();
            self.tabs.push(tab);
            old_to_new.push(Some(new_idx));
            self.engine.send(EngineCommand::LoadFile {
                doc_id,
                path: st.path.clone(),
                password: saved_pw,
            });
        }
        if !self.tabs.is_empty() {
            // Map old active_tab index accurately even when earlier files were missing!
            self.active_tab = old_to_new
                .get(sess.active_tab)
                .and_then(|&o| o)
                .unwrap_or(0)
                .min(self.tabs.len() - 1);
            if let Some(old_sp) = sess.split_tab {
                if let Some(new_sp) = old_to_new.get(old_sp).and_then(|&o| o) {
                    let pg = if self.settings.remember_last_page {
                        sess.tabs.get(old_sp).map_or(0, |t| t.page)
                    } else {
                        0
                    };
                    self.split_pane = Some(SplitPaneState::new(new_sp, pg, Some(pg)));
                } else {
                    missing_split = true;
                }
            }
            if missing_split {
                self.pending_toast = Some(if self.lang() == ResolvedLang::EnUs {
                    "Split comparison file was missing; closed split pane".into()
                } else {
                    "右侧分屏对照文档已移动或缺失，已自动收起副窗".into()
                });
            }
        }
    }

    fn capture_saved_session(&self) -> Option<SavedSession> {
        let mut saved_tabs = Vec::new();
        let mut orig_to_saved: Vec<Option<usize>> = Vec::with_capacity(self.tabs.len());
        for tab in &self.tabs {
            let path = tab.meta.as_ref().and_then(|m| m.path.clone());
            if let Some(path) = path
                && !tab.is_blank
                && path.exists()
            {
                let idx = saved_tabs.len();
                saved_tabs.push(SavedSessionTab {
                    path,
                    page: tab.current_page,
                    zoom: tab.zoom,
                    fit_mode: match tab.fit_mode {
                        FitMode::FitWidth => SavedFitMode::FitWidth,
                        FitMode::FitPage => SavedFitMode::FitPage,
                        FitMode::Custom => SavedFitMode::Custom,
                    },
                    scroll_y: tab.last_scroll_offset.y,
                    layout_mode: tab.layout_mode,
                    crop_margins: tab.crop_margins,
                    rotation_quarters: tab.rotation_quarters,
                    reading_mode: tab.reading_mode,
                    locator: if self.settings.remember_last_page {
                        tab.current_locator.clone()
                    } else {
                        None
                    },
                });
                orig_to_saved.push(Some(idx));
            } else {
                orig_to_saved.push(None);
            }
        }
        if saved_tabs.is_empty() {
            return None;
        }
        let active_tab = orig_to_saved
            .get(self.active_tab)
            .and_then(|&o| o)
            .unwrap_or(0);
        let split_tab = self
            .split_pane
            .as_ref()
            .and_then(|sp| orig_to_saved.get(sp.tab_idx).and_then(|&o| o));
        Some(SavedSession {
            tabs: saved_tabs,
            active_tab,
            split_tab,
        })
    }

    pub(super) fn cancel_password_prompt(&mut self) {
        if let Some(p) = self.password_prompt.take()
            && let PasswordPurpose::OpenDoc { doc_id, .. } = p.purpose
            && let Some(idx) = self.tabs.iter().position(|t| t.doc_id == doc_id)
            && self.tabs[idx].meta.is_none()
        {
            self.close_tab_now(idx, false);
        }
    }

    pub(super) fn submit_password_prompt(&mut self, ctx: &egui::Context) {
        let Some(p) = self.password_prompt.take() else {
            return;
        };
        match p.purpose {
            PasswordPurpose::OpenDoc { doc_id, path } => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                    tab.password = Some(p.input.clone());
                    tab.used_saved_password = false;
                    tab.pending_remember_password = p.remember;
                }
                self.engine.send(EngineCommand::LoadFile {
                    doc_id,
                    path,
                    password: Some(p.input),
                });
            }
            PasswordPurpose::MergePdf {
                doc_id,
                after_page,
                other_path,
                other_bytes,
            } => {
                self.continue_merge_pdf_with_password(
                    ctx,
                    doc_id,
                    after_page,
                    other_path,
                    other_bytes,
                    Some(p.input),
                    p.remember,
                    false,
                );
            }
        }
    }

    fn is_doc_busy(&self, doc_id: u64) -> bool {
        self.busy_docs.contains_key(&doc_id)
    }

    fn toast_doc_busy(&mut self, ctx: &egui::Context) {
        let msg = if self.lang() == ResolvedLang::EnUs {
            "Another file operation is in progress for this document"
        } else {
            "当前文档正在处理文件写入，请稍候"
        };
        self.show_toast(ctx, msg);
    }

    fn embed_annotations_in_current_pdf(&mut self, ctx: &egui::Context) {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(tab) = self.current_tab() else {
            return;
        };
        let doc_id = tab.doc_id;
        if self.is_doc_busy(doc_id) {
            self.toast_doc_busy(ctx);
            return;
        }
        let Some(src_path) = tab.meta.as_ref().and_then(|m| m.path.clone()) else {
            self.show_toast(ctx, t.toast_export_pdf_local_only);
            return;
        };
        if tab.annotations.items.is_empty() && tab.annotations.dismissed_native_objs.is_empty() {
            self.show_toast(ctx, t.toast_export_md_empty);
            return;
        }
        let annos = tab.annotations.items.clone();
        let dismissed = tab.annotations.dismissed_native_objs.clone();
        let password = tab.password.clone();

        // Record a pre-embed local history restore point and staged operation journal (A22: abort if journal fails!)
        let fp = crate::annotations::compute_pdf_fingerprint(&src_path);
        let pre_payload = tab.annotations.to_persisted_file(fp);
        let _ = crate::persistence::record_history_snapshot(&src_path, &pre_payload, "pre_embed");
        let mut journal = StagedOpJournal::new(StagedOpKind::EmbedAnnotations, src_path.clone());
        if let Err(e) = journal.persist() {
            self.show_toast(
                ctx,
                if is_en {
                    format!("Cannot write recovery journal — aborted PDF update: {e}")
                } else {
                    format!("无法写入操作恢复日志，已中止修改原 PDF：{e}")
                },
            );
            return;
        }

        // Detach worker so the background I/O thread releases the Windows mmap handle without stalling UI
        let stop_handle: Option<DocWorkerStopHandle> = self.engine.take_doc_worker(doc_id);
        let status = if is_en {
            "Embedding annotations into PDF…".to_owned()
        } else {
            "正在将标注写入 PDF…".to_owned()
        };
        self.busy_docs.insert(doc_id, status);
        let tx = self.bg_file_op_tx.clone();
        let repaint = ctx.clone();
        std::thread::Builder::new()
            .name(format!("tocoreader-embed-{doc_id}"))
            .spawn(move || {
                if let Some(h) = stop_handle {
                    h.stop_and_wait();
                }
                let res = write_annotations_in_place(
                    &src_path,
                    &annos,
                    &dismissed,
                    password.as_deref(),
                );
                if let Ok((_, ref receipt)) = res {
                    journal.backup_pdf = Some(receipt.backup_path.clone());
                    journal.orig_sha256 = Some(receipt.orig_sha256.clone());
                    journal.new_sha256 = Some(receipt.new_sha256.clone());
                    journal.stage = StagedOpStage::OriginalReplaced;
                    let _ = journal.persist();
                } else if let Err(ref e) = res {
                    journal.error_detail = Some(e.clone());
                    journal.complete_and_cleanup();
                }
                let _ = tx.send(BgFileOpResult::EmbedDone {
                    doc_id,
                    src_path,
                    password,
                    journal,
                    res,
                });
                repaint.request_repaint();
            })
            .ok();
    }

    fn ensure_note_image_texture(
        &mut self,
        ctx: &egui::Context,
        pdf_path: Option<&std::path::Path>,
        filename: &str,
    ) -> Option<(TextureHandle, [usize; 2])> {
        let fc = self.frame_counter;
        if let Some(hit) = self.note_image_textures.get_mut(filename) {
            hit.2 = fc;
            return Some((hit.0.clone(), hit.1));
        }
        let path = resolve_note_image_path(pdf_path, filename)?;
        let (w, h, rgba) = load_png_as_rgba(&path).ok()?;
        let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        let tex = ctx.load_texture(format!("note_img_{filename}"), img, TextureOptions::LINEAR);
        self.note_image_textures
            .insert(filename.to_owned(), (tex.clone(), [w, h], fc));
        const MAX_NOTE_IMAGES: usize = 32;
        if self.note_image_textures.len() > MAX_NOTE_IMAGES {
            let mut lru: Vec<(String, u64)> = self
                .note_image_textures
                .iter()
                .map(|(k, v)| (k.clone(), v.2))
                .collect();
            lru.sort_by_key(|&(_, f)| f);
            let drop_n = self.note_image_textures.len().saturating_sub(MAX_NOTE_IMAGES);
            for (k, _) in lru.into_iter().take(drop_n) {
                if k != filename {
                    self.note_image_textures.remove(&k);
                }
            }
        }
        Some((tex, [w, h]))
    }

    fn show_note_image_lightbox(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(filename) = self.note_image_lightbox.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.note_image_lightbox = None;
            return;
        }
        let pdf_path = self
            .current_tab()
            .and_then(|t| t.meta.as_ref())
            .and_then(|m| m.path.clone());
        let Some((tex, [iw, ih])) =
            self.ensure_note_image_texture(ctx, pdf_path.as_deref(), &filename)
        else {
            self.note_image_lightbox = None;
            return;
        };
        let screen = ctx.content_rect();
        egui::Area::new(Id::new("note_img_lightbox_bg"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    self.note_image_lightbox = None;
                }
            });

        let max_w = (screen.width() * 0.78).max(240.0);
        let max_h = (screen.height() * 0.78).max(180.0);
        let scale = (max_w / (iw.max(1) as f32))
            .min(max_h / (ih.max(1) as f32))
            .min(2.0);
        let disp_w = (iw as f32 * scale).round();
        let disp_h = (ih as f32 * scale).round();
        let card_size = Vec2::new(disp_w + 24.0, disp_h + 24.0);
        let pos = Pos2::new(
            (screen.center().x - card_size.x * 0.5).round(),
            (screen.center().y - card_size.y * 0.5).round(),
        );
        egui::Area::new(Id::new("note_img_lightbox_card"))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(0.75, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        let (ir, resp) =
                            ui.allocate_exact_size(Vec2::new(disp_w, disp_h), Sense::click());
                        ui.painter().image(
                            tex.id(),
                            ir,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        if resp.clicked() {
                            self.note_image_lightbox = None;
                        }
                    });
            });
    }

    /// Reorganize pages of the currently active local PDF in-place (delete / reorder / merge)
    /// asynchronously off the UI thread, remapping annotations & bookmarks cleanly and resetting
    /// all page-indexed caches on completion.
    pub(super) fn apply_page_plan_in_place(
        &mut self,
        ctx: &egui::Context,
        extra_pdf: Option<(Vec<u8>, Option<String>)>,
        plan: Vec<PageSpec>,
        old_to_new: Vec<Option<usize>>,
        ok_toast: String,
    ) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(tab) = self.current_tab() else {
            return;
        };
        let doc_id = tab.doc_id;
        if self.is_doc_busy(doc_id) {
            self.toast_doc_busy(ctx);
            return;
        }
        let Some(src_path) = tab.meta.as_ref().and_then(|m| m.path.clone()) else {
            self.show_toast(ctx, self.tr().toast_export_pdf_local_only);
            return;
        };
        let password = tab.password.clone();
        let plan_len = plan.len();
        // Record pre-organize restore point & pre-computed remapped journal BEFORE modifying original PDF (A22 / A23)!
        let fp = crate::annotations::compute_pdf_fingerprint(&src_path);
        let pre_payload = tab.annotations.to_persisted_file(fp.clone());
        let _ = crate::persistence::record_history_snapshot(&src_path, &pre_payload, "pre_organize");
        let mut remapped_preview = tab.annotations.clone();
        remapped_preview.remap_pages(&old_to_new);
        let mut journal = StagedOpJournal::new(StagedOpKind::OrganizePages, src_path.clone());
        journal.old_to_new = Some(old_to_new.clone());
        journal.remapped_annotations = Some(remapped_preview.to_persisted_file(fp));
        if let Err(e) = journal.persist() {
            self.show_toast(
                ctx,
                if is_en {
                    format!("Cannot write recovery journal — aborted PDF page organize: {e}")
                } else {
                    format!("无法写入操作恢复日志，已中止调整原 PDF 页面：{e}")
                },
            );
            return;
        }

        let stop_handle = self.engine.take_doc_worker(doc_id);
        let status = if is_en {
            "Updating PDF pages…".to_owned()
        } else {
            "正在更新 PDF 页面…".to_owned()
        };
        self.busy_docs.insert(doc_id, status);
        let tx = self.bg_file_op_tx.clone();
        let repaint = ctx.clone();
        std::thread::Builder::new()
            .name(format!("tocoreader-org-{doc_id}"))
            .spawn(move || {
                if let Some(h) = stop_handle {
                    h.stop_and_wait();
                }
                let res = (|| -> Result<(), String> {
                    let orig_bytes = std::fs::read(&src_path).map_err(|e| {
                        if is_en {
                            format!("Failed to read source PDF: {e}")
                        } else {
                            format!("读取当前 PDF 失败: {e}")
                        }
                    })?;
                    let mut sources: Vec<(&[u8], Option<&str>)> =
                        vec![(&orig_bytes, password.as_deref())];
                    if let Some((ref eb, ref epw)) = extra_pdf {
                        sources.push((eb.as_slice(), epw.as_deref()));
                    }
                    let out_bytes = build_organized_pdf(&sources, &plan)?;
                    let receipt = crate::persistence::replace_original_pdf_safely(
                        &src_path,
                        &out_bytes,
                        "organize",
                    )?;
                    journal.backup_pdf = Some(receipt.backup_path);
                    journal.orig_sha256 = Some(receipt.orig_sha256);
                    journal.new_sha256 = Some(receipt.new_sha256);
                    journal.stage = StagedOpStage::OriginalReplaced;
                    let _ = journal.persist();
                    Ok(())
                })();
                if res.is_err() {
                    journal.complete_and_cleanup();
                }
                let _ = tx.send(BgFileOpResult::OrganizeInPlaceDone {
                    doc_id,
                    src_path,
                    password,
                    plan_len,
                    old_to_new,
                    ok_toast,
                    journal,
                    res,
                });
                repaint.request_repaint();
            })
            .ok();
    }

    pub(super) fn request_delete_pages(&mut self, ctx: &egui::Context, pages_to_delete: &[usize]) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some((doc_id, total)) = self.current_tab().map(|t| (t.doc_id, t.page_count())) else {
            return;
        };
        if self.is_doc_busy(doc_id) {
            self.toast_doc_busy(ctx);
            return;
        }
        let mut sorted: Vec<usize> = pages_to_delete
            .iter()
            .copied()
            .filter(|&p| p < total)
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() || sorted.len() >= total {
            self.show_toast(
                ctx,
                if is_en {
                    "At least 1 page must remain"
                } else {
                    "至少需要保留 1 页"
                },
            );
            return;
        }
        self.pending_delete_pages = Some((doc_id, sorted));
    }

    pub(super) fn organize_delete_pages(&mut self, ctx: &egui::Context, pages_to_delete: &[usize]) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(total) = self.current_tab().map(|t| t.page_count()) else {
            return;
        };
        let del_set: HashSet<usize> = pages_to_delete.iter().copied().collect();
        if del_set.is_empty() || del_set.len() >= total {
            self.show_toast(
                ctx,
                if is_en {
                    "At least 1 page must remain"
                } else {
                    "至少需要保留 1 页"
                },
            );
            return;
        }
        let mut plan = Vec::with_capacity(total - del_set.len());
        let mut map = vec![None; total];
        for p in 0..total {
            if !del_set.contains(&p) {
                map[p] = Some(plan.len());
                plan.push(PageSpec {
                    doc_idx: 0,
                    page_idx: p,
                });
            }
        }
        let msg = if is_en {
            format!("Deleted {} page(s)", del_set.len())
        } else {
            format!("已删除 {} 页", del_set.len())
        };
        self.apply_page_plan_in_place(ctx, None, plan, map, msg);
    }

    pub(super) fn organize_move_page(&mut self, ctx: &egui::Context, page: usize, delta: isize) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(total) = self.current_tab().map(|t| t.page_count()) else {
            return;
        };
        let target = page as isize + delta;
        if target < 0 || target as usize >= total {
            return;
        }
        let target = target as usize;
        let mut order: Vec<usize> = (0..total).collect();
        order.swap(page, target);
        let plan: Vec<PageSpec> = order
            .iter()
            .map(|&p| PageSpec {
                doc_idx: 0,
                page_idx: p,
            })
            .collect();
        let mut map = vec![None; total];
        for (new_idx, &old_idx) in order.iter().enumerate() {
            map[old_idx] = Some(new_idx);
        }
        let msg = if is_en {
            format!("Moved page {} to {}", page + 1, target + 1)
        } else {
            format!("已将第 {} 页移至第 {} 页", page + 1, target + 1)
        };
        self.apply_page_plan_in_place(ctx, None, plan, map, msg);
    }

    pub(super) fn organize_extract_pages(&mut self, ctx: &egui::Context, pages: &[usize]) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let t = self.tr();
        let Some(tab) = self.current_tab() else {
            return;
        };
        let doc_id = tab.doc_id;
        if self.is_doc_busy(doc_id) {
            self.toast_doc_busy(ctx);
            return;
        }
        let Some(src_path) = tab.meta.as_ref().and_then(|m| m.path.clone()) else {
            self.show_toast(ctx, t.toast_export_pdf_local_only);
            return;
        };
        if pages.is_empty() {
            return;
        }
        let mut sorted = pages.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let stem = src_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "document".into());
        let default_name = format!("{stem}_extracted.pdf");
        let password = tab.password.clone();
        if let Some(dst_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(t.pdf_filter_name, &["pdf"])
            .save_file()
        {
            let plan: Vec<PageSpec> = sorted
                .iter()
                .map(|&p| PageSpec {
                    doc_idx: 0,
                    page_idx: p,
                })
                .collect();
            let page_count = sorted.len();
            let status = if is_en {
                "Extracting pages…".to_owned()
            } else {
                "正在提取所选页面…".to_owned()
            };
            self.busy_docs.insert(doc_id, status);
            let tx = self.bg_file_op_tx.clone();
            let repaint = ctx.clone();
            std::thread::Builder::new()
                .name(format!("tocoreader-extract-{doc_id}"))
                .spawn(move || {
                    let res = std::fs::read(&src_path)
                        .map_err(|e| e.to_string())
                        .and_then(|orig_bytes| {
                            build_organized_pdf(&[(&orig_bytes, password.as_deref())], &plan)
                        })
                        .and_then(|bytes| write_pdf_bytes_atomic(&dst_path, &bytes));
                    let _ = tx.send(BgFileOpResult::ExtractDone {
                        doc_id,
                        page_count,
                        res,
                    });
                    repaint.request_repaint();
                })
                .ok();
        }
    }

    pub(super) fn organize_insert_pdf_after(&mut self, ctx: &egui::Context, after_page: usize) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let t = self.tr();
        let Some(doc_id) = self.current_tab().filter(|t| t.meta.is_some()).map(|t| t.doc_id) else {
            return;
        };
        if self.is_doc_busy(doc_id) {
            self.toast_doc_busy(ctx);
            return;
        }
        let Some(other_path) = rfd::FileDialog::new()
            .add_filter(t.pdf_filter_name, &["pdf"])
            .pick_file()
        else {
            return;
        };
        let Ok(other_bytes) = std::fs::read(&other_path) else {
            self.show_toast(
                ctx,
                if is_en {
                    "Failed to read selected PDF"
                } else {
                    "读取待合并 PDF 失败"
                },
            );
            return;
        };
        let saved_pw = self.settings.saved_password_for(&other_path);
        let used_saved = saved_pw.is_some();
        self.continue_merge_pdf_with_password(
            ctx,
            doc_id,
            after_page,
            other_path,
            other_bytes,
            saved_pw,
            false,
            used_saved,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn continue_merge_pdf_with_password(
        &mut self,
        ctx: &egui::Context,
        doc_id: u64,
        after_page: usize,
        other_path: PathBuf,
        other_bytes: Vec<u8>,
        other_password: Option<String>,
        remember_on_success: bool,
        used_saved_password: bool,
    ) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let had_pw = other_password.as_deref().is_some_and(|s| !s.is_empty());
        let parsed = match other_password.as_deref() {
            Some(pw) if !pw.is_empty() => {
                hayro::hayro_interpret::hayro_syntax::Pdf::new_with_password(other_bytes.clone(), pw)
            }
            _ => hayro::hayro_interpret::hayro_syntax::Pdf::new(other_bytes.clone()),
        };
        let other_pages = match parsed {
            Ok(p) => {
                if remember_on_success
                    && let Some(pw) = other_password.as_deref()
                    && !pw.is_empty()
                {
                    self.settings.remember_password(&other_path, pw);
                }
                p.pages().len()
            }
            Err(hayro::hayro_interpret::hayro_syntax::LoadPdfError::Decryption(_)) => {
                if used_saved_password {
                    self.settings.forget_password(&other_path);
                }
                self.password_prompt = Some(PasswordPrompt {
                    purpose: PasswordPurpose::MergePdf {
                        doc_id,
                        after_page,
                        other_path,
                        other_bytes,
                    },
                    input: String::new(),
                    remember: if used_saved_password { true } else { remember_on_success || !had_pw },
                    wrong_password: had_pw && !used_saved_password,
                    needs_focus: true,
                });
                return;
            }
            Err(e) => {
                let prefix = if is_en {
                    "Failed to parse selected PDF"
                } else {
                    "解析待合并 PDF 失败"
                };
                self.show_toast(ctx, format!("{prefix}: {e}"));
                return;
            }
        };
        if other_pages == 0 {
            return;
        }
        let Some(total) = self
            .tabs
            .iter()
            .find(|t| t.doc_id == doc_id)
            .map(|t| t.page_count())
        else {
            return;
        };
        let insert_pos = (after_page + 1).min(total);
        let mut plan = Vec::with_capacity(total + other_pages);
        let mut map = vec![None; total];
        for p in 0..insert_pos {
            map[p] = Some(plan.len());
            plan.push(PageSpec {
                doc_idx: 0,
                page_idx: p,
            });
        }
        for op in 0..other_pages {
            plan.push(PageSpec {
                doc_idx: 1,
                page_idx: op,
            });
        }
        for p in insert_pos..total {
            map[p] = Some(plan.len());
            plan.push(PageSpec {
                doc_idx: 0,
                page_idx: p,
            });
        }
        let msg = if is_en {
            format!("Merged {other_pages} page(s) after page {insert_pos}")
        } else {
            format!("已在第 {insert_pos} 页后合并插入 {other_pages} 页")
        };
        self.apply_page_plan_in_place(ctx, Some((other_bytes, other_password)), plan, map, msg);
    }

    fn export_current_annotated_pdf(&mut self, ctx: &egui::Context) {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(tab) = self.current_tab() else {
            return;
        };
        let doc_id = tab.doc_id;
        if self.is_doc_busy(doc_id) {
            self.toast_doc_busy(ctx);
            return;
        }
        let Some(src_path) = tab.meta.as_ref().and_then(|m| m.path.clone()) else {
            self.show_toast(ctx, t.toast_export_pdf_local_only);
            return;
        };
        let stem = src_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "document".into());
        let default_name = if is_en {
            format!("{stem}_annotated.pdf")
        } else {
            format!("{stem}_已标注.pdf")
        };
        let annos = tab.annotations.items.clone();
        let dismissed = tab.annotations.dismissed_native_objs.clone();
        let password = tab.password.clone();

        if let Some(dst_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(t.pdf_filter_name, &["pdf"])
            .save_file()
        {
            let status = if is_en {
                "Exporting annotated PDF…".to_owned()
            } else {
                "正在导出带标注 PDF…".to_owned()
            };
            self.busy_docs.insert(doc_id, status);
            let tx = self.bg_file_op_tx.clone();
            let repaint = ctx.clone();
            std::thread::Builder::new()
                .name(format!("tocoreader-export-{doc_id}"))
                .spawn(move || {
                    let res = export_annotated_pdf(
                        &src_path,
                        &dst_path,
                        &annos,
                        &dismissed,
                        password.as_deref(),
                    );
                    let _ = tx.send(BgFileOpResult::ExportDone { doc_id, res });
                    repaint.request_repaint();
                })
                .ok();
        }
    }

    fn poll_bg_file_ops(&mut self, ctx: &egui::Context) {
        let mut results = Vec::new();
        while let Ok(r) = self.bg_file_op_rx.try_recv() {
            results.push(r);
        }
        let is_en = self.lang() == ResolvedLang::EnUs;
        let t = self.tr();
        for res in results {
            match res {
                BgFileOpResult::EmbedDone {
                    doc_id,
                    src_path,
                    password,
                    mut journal,
                    res,
                } => {
                    self.busy_docs.remove(&doc_id);
                    match res {
                        Ok((assigned_objs, _receipt)) => {
                            let mut sidecar_ok = true;
                            if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                                // Backfill newly assigned PDF indirect object IDs BEFORE saving sidecar & reloading
                                // so `merge_native_annotations` recognizes every embedded item (zero duplicates!).
                                tab.annotations.apply_embedded_native_objs(&assigned_objs);
                                tab.file_mtime =
                                    std::fs::metadata(&src_path).and_then(|m| m.modified()).ok();
                                tab.preserve_on_reload =
                                    Some((tab.current_page, tab.last_scroll_offset));
                                let save_out = tab
                                    .annotations
                                    .save_for_pdf_verified(&src_path, "post_embed");
                                let applied = tab.apply_save_outcome(save_out);
                                sidecar_ok = matches!(applied, SaveOutcome::Saved { .. });
                                if !sidecar_ok {
                                    journal.error_detail = Some(
                                        "PDF updated, but annotation sidecar failed to sync".into(),
                                    );
                                    let _ = journal.persist();
                                    tab.staged_op_notice = Some(journal.clone());
                                } else {
                                    journal.complete_and_cleanup();
                                    tab.staged_op_notice = None;
                                }
                                tab.invalidate_page_textures();
                                tab.thumb_textures.clear();
                                tab.requested_thumbs.clear();
                                tab.requested_meta_pages.clear();
                                tab.page_image_rects.clear();
                                tab.raw_base_pixels.clear();
                                tab.raw_thumb_pixels.clear();
                            } else {
                                journal.complete_and_cleanup();
                            }
                            if let Some(sp) = &mut self.split_pane
                                && self.tabs.get(sp.tab_idx).is_some_and(|t| t.doc_id == doc_id)
                            {
                                sp.invalidate_regions();
                            }
                            self.note_wall_cache.dirty = true;
                            self.recent_covers.remove(&src_path);
                            self.requested_recent_covers.remove(&src_path);
                            self.engine.send(EngineCommand::LoadFile {
                                doc_id,
                                path: src_path,
                                password,
                            });
                            if sidecar_ok {
                                self.show_toast(ctx, t.toast_embed_pdf_ok);
                            } else {
                                self.show_toast(
                                    ctx,
                                    if is_en {
                                        "PDF updated, but annotation sidecar failed to sync — retry in status bar"
                                    } else {
                                        "PDF 已更新，但批注关联尚未完成，请在顶部提示条重试"
                                    },
                                );
                            }
                        }
                        Err(e) => {
                            self.engine.send(EngineCommand::LoadFile {
                                doc_id,
                                path: src_path,
                                password,
                            });
                            let prefix = if is_en { "Write failed" } else { "写入原 PDF 失败" };
                            self.show_toast(ctx, format!("{prefix}: {e}"));
                        }
                    }
                }
                BgFileOpResult::ExportDone { doc_id, res } => {
                    self.busy_docs.remove(&doc_id);
                    match res {
                        Ok(()) => self.show_toast(ctx, t.toast_export_pdf_ok),
                        Err(e) => {
                            let prefix = if is_en { "PDF export failed" } else { "导出 PDF 失败" };
                            self.show_toast(ctx, format!("{prefix}: {e}"));
                        }
                    }
                }
                BgFileOpResult::OrganizeInPlaceDone {
                    doc_id,
                    src_path,
                    password,
                    plan_len,
                    old_to_new,
                    ok_toast,
                    mut journal,
                    res,
                } => {
                    self.busy_docs.remove(&doc_id);
                    match res {
                        Ok(()) => {
                            let mut sidecar_ok = true;
                            if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                                // A23: Refresh `content_fingerprint` to the newly written PDF before committing remapped sidecar!
                                tab.annotations.content_fingerprint =
                                    crate::annotations::compute_pdf_fingerprint(&src_path);
                                tab.annotations.remap_pages(&old_to_new);
                                let save_out = tab
                                    .annotations
                                    .save_for_pdf_verified(&src_path, "post_organize");
                                let applied = tab.apply_save_outcome(save_out);
                                sidecar_ok = matches!(applied, SaveOutcome::Saved { .. });
                                if !sidecar_ok {
                                    journal.error_detail = Some(
                                        "PDF pages updated, but sidecar remap failed to sync".into(),
                                    );
                                    let _ = journal.persist();
                                    tab.staged_op_notice = Some(journal.clone());
                                } else {
                                    journal.complete_and_cleanup();
                                    tab.staged_op_notice = None;
                                }
                                tab.file_mtime =
                                    std::fs::metadata(&src_path).and_then(|m| m.modified()).ok();
                                let next_pg = tab.current_page.min(plan_len.saturating_sub(1));
                                tab.preserve_on_reload = Some((next_pg, Vec2::ZERO));
                                // Thoroughly clear ALL page-indexed caches so stale crops/search/history never misalign!
                                tab.selected_pages.clear();
                                tab.last_selected_page = None;
                                tab.invalidate_page_textures();
                                tab.thumb_textures.clear();
                                tab.requested_thumbs.clear();
                                tab.requested_meta_pages.clear();
                                tab.page_image_rects.clear();
                                tab.page_content_crops.clear();
                                tab.raw_base_pixels.clear();
                                tab.raw_thumb_pixels.clear();
                                tab.page_texts.clear();
                                tab.requested_texts.clear();
                                tab.all_text_requested = false;
                                tab.flow_doc = None;
                                tab.reading_layout_cache = None;
                                tab.single_col_heights = None;
                                tab.pdf_reflow_pages.clear();
                                tab.pdf_reflow_requested.clear();
                                tab.pdf_flow_dirty = tab.reading_mode;
                                tab.flow_textures.clear();
                                tab.flow_slice_requested.clear();
                                tab.search_hits.clear();
                                tab.last_searched_query.clear();
                                tab.current_hit = 0;
                                tab.nav_back.clear();
                                tab.nav_forward.clear();
                                tab.selection = None;
                            } else {
                                journal.complete_and_cleanup();
                            }
                            if let Some(sp) = &mut self.split_pane
                                && self.tabs.get(sp.tab_idx).is_some_and(|t| t.doc_id == doc_id)
                            {
                                sp.invalidate_regions();
                                sp.selection = None;
                                sp.current_page = sp.current_page.min(plan_len.saturating_sub(1));
                                sp.pending_scroll_to_page = Some(sp.current_page);
                            }
                            self.note_wall_cache.dirty = true;
                            self.recent_covers.remove(&src_path);
                            self.requested_recent_covers.remove(&src_path);
                            self.engine.send(EngineCommand::LoadFile {
                                doc_id,
                                path: src_path,
                                password,
                            });
                            if sidecar_ok {
                                self.show_toast(ctx, ok_toast);
                            } else {
                                self.show_toast(
                                    ctx,
                                    if is_en {
                                        "PDF updated, but sidecar remap failed — retry in status bar"
                                    } else {
                                        "PDF 页面已更新，但批注关联尚未完成，请在顶部提示条重试"
                                    },
                                );
                            }
                        }
                        Err(e) => {
                            self.engine.send(EngineCommand::LoadFile {
                                doc_id,
                                path: src_path,
                                password,
                            });
                            self.show_toast(ctx, e);
                        }
                    }
                }
                BgFileOpResult::ExtractDone {
                    doc_id,
                    page_count,
                    res,
                } => {
                    self.busy_docs.remove(&doc_id);
                    match res {
                        Ok(()) => {
                            let msg = if is_en {
                                format!("Extracted {page_count} page(s) to new PDF")
                            } else {
                                format!("已提取 {page_count} 页并保存为新 PDF")
                            };
                            self.show_toast(ctx, msg);
                        }
                        Err(e) => self.show_toast(ctx, e),
                    }
                }
            }
        }
    }

    fn poll_ipc_and_hot_reload(&mut self, ctx: &egui::Context) {
        // 1) Single-instance IPC: open files forwarded by another double-click in Explorer,
        //    or simply bring the existing window to front when user re-clicks the app shortcut!
        let mut incoming: Vec<PathBuf> = Vec::new();
        let mut received_ipc = false;
        if let Some(rx) = &self.ipc_rx {
            while let Ok(paths) = rx.try_recv() {
                received_ipc = true;
                incoming.extend(paths);
            }
        }
        if received_ipc {
            for p in incoming {
                let s = p.to_string_lossy();
                if s.starts_with("tocoreader://") {
                    if !self.handle_deep_link(&s) {
                        let is_en = self.lang() == ResolvedLang::EnUs;
                        self.show_toast(
                            ctx,
                            if is_en {
                                "Linked document not found in your library — open or relink it first"
                            } else {
                                "未在本机书库中找到该链接对应的文档，请先打开原书"
                            },
                        );
                    }
                } else if p.exists() {
                    self.open_file_path(p);
                }
            }
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }

        // 2) Auto hot-reload when an open PDF is modified externally (preserves page & scroll offset!)
        if !self.settings.auto_reload_modified {
            return;
        }
        let now = ctx.input(|i| i.time);
        if now - self.last_mtime_check < 1.25 {
            return;
        }
        self.last_mtime_check = now;

        let mut reload_list: Vec<(usize, u64, PathBuf, Option<String>)> = Vec::new();
        for (idx, tab) in self.tabs.iter_mut().enumerate() {
            let Some(path) = tab.meta.as_ref().and_then(|m| m.path.clone()) else {
                continue;
            };
            let Ok(mtime) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
                continue;
            };
            if tab.file_mtime.is_some_and(|prev| prev != mtime) {
                tab.file_mtime = Some(mtime);
                tab.preserve_on_reload = Some((tab.current_page, tab.last_scroll_offset));
                tab.invalidate_page_textures();
                tab.thumb_textures.clear();
                tab.requested_thumbs.clear();
                tab.requested_meta_pages.clear();
                tab.page_image_rects.clear();
                tab.raw_base_pixels.clear();
                tab.raw_thumb_pixels.clear();
                tab.page_texts.clear();
                tab.requested_texts.clear();
                tab.all_text_requested = false;
                tab.flow_doc = None;
                tab.reading_layout_cache = None;
                tab.single_col_heights = None;
                tab.pdf_reflow_pages.clear();
                tab.pdf_reflow_requested.clear();
                tab.pdf_flow_dirty = tab.reading_mode;
                tab.flow_textures.clear();
                tab.flow_slice_requested.clear();
                // Keep native PDF annotations strictly consistent with the externally updated file
                // whenever the user has no unsaved edits in this session.
                if !tab.has_session_edits() {
                    tab.annotations.items.retain(|a| a.native_obj.is_none());
                    tab.committed.items.retain(|a| a.native_obj.is_none());
                    tab.annotations.revision = tab.annotations.revision.wrapping_add(1);
                }
                reload_list.push((idx, tab.doc_id, path, tab.password.clone()));
            }
        }
        if !reload_list.is_empty() {
            for (_, doc_id, path, password) in reload_list {
                if self
                    .theme_preview_cache
                    .as_ref()
                    .is_some_and(|(cd, _, _, _)| *cd == doc_id)
                {
                    self.theme_preview_cache = None;
                }
                self.recent_covers.remove(&path);
                self.requested_recent_covers.remove(&path);
                self.engine.send(EngineCommand::LoadFile {
                    doc_id,
                    path,
                    password,
                });
            }
            let msg = self.tr().toast_doc_reloaded;
            self.show_toast(ctx, msg);
        }
    }

    fn open_demo_tabs(&mut self) {
        let id1 = self.next_doc_id;
        self.next_doc_id += 1;
        let mut tab1 = DocTab::new(id1, "TocoReader Specification.pdf".into(), &self.settings);
        let h_id = tab1.annotations.add(
            0,
            AnnoColor::Amber,
            AnnotationKind::Highlight {
                rects: vec![NormRect {
                    x0: 0.08,
                    y0: 0.256,
                    x1: 0.62,
                    y1: 0.273,
                }],
                text: "TocoReader eliminates visual clutter through strict right-angle geometry."
                    .into(),
            },
        );
        let is_en = self.lang() == ResolvedLang::EnUs;
        tab1.annotations.update_comment(
            h_id,
            if is_en {
                "Crisp geometry and 1px neutral hairlines keep reading calm."
            } else {
                "极简直角与 1px 浅灰细线构成核心秩序感"
            }
            .into(),
        );
        tab1.annotations.add(
            0,
            AnnoColor::Sky,
            AnnotationKind::Note {
                pos: [0.89, 0.56],
                content: if is_en {
                    "Pure-Rust vector pipeline: hayro -> vello_cpu -> egui"
                } else {
                    "纯 Rust 渲染管线：hayro → vello_cpu → egui"
                }
                .into(),
            },
        );
        tab1.annotations.dirty = false;
        tab1.committed = CommittedSnapshot::from_store(&tab1.annotations);
        self.tabs.push(tab1);
        self.engine.send(EngineCommand::LoadBytes {
            doc_id: id1,
            name: "TocoReader Specification.pdf".into(),
            bytes: build_demo_pdf(),
        });

        let id2 = self.next_doc_id;
        self.next_doc_id += 1;
        let tab2 = DocTab::new(id2, "Architecture Notes.pdf".into(), &self.settings);
        self.tabs.push(tab2);
        self.engine.send(EngineCommand::LoadBytes {
            doc_id: id2,
            name: "Architecture Notes.pdf".into(),
            bytes: build_demo_pdf(),
        });

        self.active_tab = 0;
    }

    /// Unified explicit save handler for ALL 3 entry points (`Ctrl+S`, toolbar button, `DocMore` menu).
    /// NEVER reports false success — shows truthful target path, mirror warning, draft notice, or error!
    pub(super) fn save_tab_explicit(&mut self, ctx: &egui::Context, idx: usize) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        let is_en = self.lang() == ResolvedLang::EnUs;
        let outcome = self.tabs[idx].force_save();
        match outcome {
            SaveOutcome::Saved {
                mirror_warning: None,
                ..
            } => {
                let msg = self.tr().saved_annotations_toast;
                self.show_toast(ctx, msg);
                true
            }
            SaveOutcome::Saved {
                mirror_warning: Some(_),
                ..
            } => {
                self.show_toast(
                    ctx,
                    if is_en {
                        "Annotations saved · Local backup failed to update"
                    } else {
                        "批注已保存 · 本机备份未更新"
                    },
                );
                true
            }
            SaveOutcome::DraftOnly { .. } => {
                self.show_toast(
                    ctx,
                    if is_en {
                        "Folder is read-only — saved to local draft only (click banner to save copy)"
                    } else {
                        "无法写入当前文件夹，已暂存为本机草稿（可在顶部提示条另存副本）"
                    },
                );
                false
            }
            SaveOutcome::Conflict { .. } => {
                self.show_toast(
                    ctx,
                    if is_en {
                        "Sidecar changed externally — your edits were preserved in local draft"
                    } else {
                        "随书批注已被其他窗口或外部程序更新，当前修改已保全至本机草稿"
                    },
                );
                false
            }
            SaveOutcome::Failed { reason } => {
                self.show_toast(
                    ctx,
                    if is_en {
                        format!("Save failed: {reason}")
                    } else {
                        format!("保存失败：{reason}")
                    },
                );
                false
            }
        }
    }

    /// Unified close coordinator for single tab, close-other-tabs, and window close (P0-01 + P0-05).
    /// - Uses stable `doc_id`s so tab reordering during save never closes the wrong tab.
    /// - Clean tabs close immediately WITHOUT writing or deleting any sidecar on disk!
    /// - Dirty tabs enter `PendingClose::Tabs` and NEVER close silently on save failure.
    fn request_close_scope(
        &mut self,
        ctx: Option<&egui::Context>,
        target_doc_ids: Vec<u64>,
        close_window_after: bool,
    ) {
        let mut clean_ids = Vec::new();
        let mut dirty_ids = Vec::new();
        for doc_id in target_doc_ids {
            if let Some(tab) = self.tabs.iter().find(|t| t.doc_id == doc_id) {
                if tab.has_session_edits() {
                    dirty_ids.push(doc_id);
                } else {
                    clean_ids.push(doc_id);
                }
            }
        }
        // Only finalize clean tabs immediately when NOT closing the whole window (so Cancel on window close preserves layout!)
        if !close_window_after {
            for doc_id in clean_ids {
                self.finalize_close_doc_id(doc_id);
            }
        }
        if !dirty_ids.is_empty() {
            if let Some(first_dirty) = dirty_ids.first().copied()
                && let Some(pos) = self.tabs.iter().position(|t| t.doc_id == first_dirty)
            {
                self.active_tab = pos;
            }
            self.pending_close = Some(PendingClose::Tabs {
                doc_ids: dirty_ids,
                close_window_after,
                save_errors: Vec::new(),
            });
        } else if close_window_after {
            self.allow_window_close = true;
            if let Some(c) = ctx {
                c.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn request_close_tab(&mut self, index: usize) {
        let Some(doc_id) = self.tabs.get(index).map(|t| t.doc_id) else {
            return;
        };
        self.request_close_scope(None, vec![doc_id], false);
    }

    fn request_close_window(&mut self, ctx: &egui::Context) {
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.doc_id).collect();
        self.request_close_scope(Some(ctx), ids, true);
    }

    fn close_other_tabs(&mut self, keep_index: usize) {
        if keep_index >= self.tabs.len() {
            return;
        }
        let keep_id = self.tabs[keep_index].doc_id;
        let ids: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| t.doc_id != keep_id)
            .map(|t| t.doc_id)
            .collect();
        self.request_close_scope(None, ids, false);
    }

    /// Finalize closing a single tab by stable `doc_id` AFTER save/discard has already succeeded.
    /// Strictly NEVER writes or deletes any sidecar file!
    pub(super) fn finalize_close_doc_id(&mut self, doc_id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.doc_id == doc_id) else {
            return;
        };
        if let Some(path) = self.tabs[index]
            .meta
            .as_ref()
            .and_then(|m| m.path.clone())
        {
            let state = capture_doc_view_state(&self.tabs[index]);
            self.settings.remember_doc_state(&path, state);
            self.closed_tabs_history.push(path);
            if self.closed_tabs_history.len() > 20 {
                self.closed_tabs_history.remove(0);
            }
        }
        if let Some(&(rx, rw)) = self.last_tab_rel_rects.get(&doc_id) {
            let ghost_title = self.tabs[index].display_name().to_owned();
            self.closing_tab_ghost = Some((rx, rw, ghost_title, -1.0));
        }
        self.last_tab_rel_rects.remove(&doc_id);
        self.engine.send(EngineCommand::CloseDoc { doc_id });
        self.tabs.remove(index);
        if let Some(sp) = &mut self.split_pane {
            if self.tabs.is_empty() || sp.tab_idx == index {
                self.split_pane = None;
            } else if index < sp.tab_idx {
                sp.tab_idx = sp.tab_idx.saturating_sub(1);
            }
        }
        if self.tabs.is_empty() {
            self.open_blank_tab();
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if index < self.active_tab {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
        self.context_menu = None;
        self.context_submenu = None;
        self.toolbar_dropdown = None;
        self.autoscroll_anchor = None;
    }

    fn close_tab_now(&mut self, index: usize, save: bool) {
        let Some(doc_id) = self.tabs.get(index).map(|t| t.doc_id) else {
            return;
        };
        if save {
            if self.tabs[index].has_session_edits() {
                let outcome = self.tabs[index].force_save();
                if !matches!(outcome, SaveOutcome::Saved { .. }) {
                    // Never close a tab whose save failed!
                    let name = self.tabs[index].display_name().to_owned();
                    let err = match outcome {
                        SaveOutcome::DraftOnly { primary_error, .. } => primary_error,
                        SaveOutcome::Conflict { reason, .. } => reason,
                        SaveOutcome::Failed { reason } => reason,
                        SaveOutcome::Saved { .. } => String::new(),
                    };
                    self.pending_close = Some(PendingClose::Tabs {
                        doc_ids: vec![doc_id],
                        close_window_after: false,
                        save_errors: vec![(doc_id, name, err)],
                    });
                    return;
                }
            }
        } else {
            self.tabs[index].discard_session_edits();
        }
        self.finalize_close_doc_id(doc_id);
    }

    /// Resolve a `PendingClose` when user chooses "Save": saves each dirty tab independently.
    /// Any tab that succeeds is committed and closed (or cleared from the prompt); any tab that fails
    /// stays open with its exact error message so the user can retry, export backup, or continue editing.
    pub(super) fn resolve_pending_close_save(
        &mut self,
        ctx: &egui::Context,
        doc_ids: Vec<u64>,
        close_window_after: bool,
    ) {
        let mut failed_ids = Vec::new();
        let mut save_errors = Vec::new();
        for doc_id in doc_ids {
            let Some(pos) = self.tabs.iter().position(|t| t.doc_id == doc_id) else {
                continue;
            };
            if !self.tabs[pos].has_session_edits() {
                if !close_window_after {
                    self.finalize_close_doc_id(doc_id);
                }
                continue;
            }
            let name = self.tabs[pos].display_name().to_owned();
            let outcome = self.tabs[pos].force_save();
            match outcome {
                SaveOutcome::Saved { .. } => {
                    if !close_window_after {
                        self.finalize_close_doc_id(doc_id);
                    }
                }
                SaveOutcome::DraftOnly { primary_error, .. } => {
                    failed_ids.push(doc_id);
                    save_errors.push((doc_id, name, format!("仅存本机草稿：{primary_error}")));
                }
                SaveOutcome::Conflict { reason, .. } => {
                    failed_ids.push(doc_id);
                    save_errors.push((doc_id, name, reason));
                }
                SaveOutcome::Failed { reason } => {
                    failed_ids.push(doc_id);
                    save_errors.push((doc_id, name, reason));
                }
            }
        }
        if failed_ids.is_empty() {
            self.pending_close = None;
            if close_window_after {
                self.allow_window_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else {
            if let Some(&first) = failed_ids.first()
                && let Some(pos) = self.tabs.iter().position(|t| t.doc_id == first)
            {
                self.active_tab = pos;
            }
            self.pending_close = Some(PendingClose::Tabs {
                doc_ids: failed_ids,
                close_window_after,
                save_errors,
            });
        }
    }

    /// Resolve a `PendingClose` when user explicitly chooses "Discard unsaved edits".
    pub(super) fn resolve_pending_close_discard(
        &mut self,
        ctx: &egui::Context,
        doc_ids: Vec<u64>,
        close_window_after: bool,
    ) {
        self.pending_close = None;
        for doc_id in doc_ids {
            if let Some(pos) = self.tabs.iter().position(|t| t.doc_id == doc_id) {
                self.tabs[pos].discard_session_edits();
            }
            if !close_window_after {
                self.finalize_close_doc_id(doc_id);
            }
        }
        if close_window_after {
            self.allow_window_close = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn print_current_doc(&mut self, ctx: &egui::Context) {
        let t = self.tr();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(path) = self
            .current_tab()
            .and_then(|t| t.meta.as_ref())
            .and_then(|m| m.path.clone())
        else {
            self.show_toast(ctx, t.toast_print_local_only);
            return;
        };
        match print_pdf_file(&path) {
            Ok(()) => self.show_toast(
                ctx,
                if is_en { "Sent to system print service" } else { "已发送至系统打印服务" },
            ),
            Err(e) => self.show_toast(ctx, e),
        }
    }

    fn reveal_tab_file(&mut self, ctx: &egui::Context, tab_idx: usize) {
        let is_en = self.lang() == ResolvedLang::EnUs;
        let Some(path) = self
            .tabs
            .get(tab_idx)
            .and_then(|t| t.meta.as_ref())
            .and_then(|m| m.path.clone())
        else {
            self.show_toast(
                ctx,
                if is_en { "In-memory document has no local path" } else { "当前为内存演示文档，无本地路径" },
            );
            return;
        };
        if let Err(e) = reveal_in_explorer(&path) {
            self.show_toast(ctx, e);
        }
    }

    /// Atomic Markdown + self-contained image assets deliverable writer (Q17 / Q28 / F07):
    /// - Supports bookmarks-only documents (rejects ONLY when both annotations AND bookmarks are empty).
    /// - When images are referenced, writes & verifies every image into a dedicated sibling `<stem>.assets/`
    ///   directory (checking readability & image dimensions) BEFORE atomically publishing the `.md` file!
    /// - Fails cleanly without writing dangling relative image paths if any referenced image is missing.
    pub(super) fn write_markdown_deliverable(
        store: &AnnotationStore,
        doc_name: &str,
        doc_path: Option<&std::path::Path>,
        save_path: &std::path::Path,
        shareable: bool,
        lang: ResolvedLang,
    ) -> Result<(usize, Option<PathBuf>), String> {
        if !store.has_exportable_markdown_content() {
            return Err(strings(lang).toast_export_md_empty.to_owned());
        }
        let images = store.referenced_markdown_images();
        let md_stem = save_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("notes");
        let parent = save_path.parent().unwrap_or_else(|| std::path::Path::new("."));
        let default_rel_dir = format!("{md_stem}.assets");
        let mut asset_rel_dir = default_rel_dir.clone();
        let mut created_fresh_dir = false;

        let mut copied_assets = 0usize;
        let mut created_asset_dir: Option<PathBuf> = None;
        if !images.is_empty() {
            // 1) Pre-flight: verify every referenced image exists on disk and is decodable before touching output!
            let mut sources: Vec<(String, PathBuf, Vec<u8>)> = Vec::with_capacity(images.len());
            let mut missing: Vec<String> = Vec::new();
            for img in &images {
                if let Some(src_p) = crate::annotations::resolve_note_image_path(doc_path, img)
                    && let Ok(bytes) = std::fs::read(&src_p)
                    && image::load_from_memory(&bytes).is_ok()
                {
                    sources.push((img.clone(), src_p, bytes));
                } else {
                    missing.push(img.clone());
                }
            }
            if !missing.is_empty() {
                return Err(if lang == ResolvedLang::EnUs {
                    format!("Missing or unreadable image attachment(s): {}", missing.join(", "))
                } else {
                    format!("缺少或无法读取批注图片附件：{}，已中止导出", missing.join("、"))
                });
            }

            // 2) A28: NEVER overwrite or mutate files inside an existing assets directory before `.md` succeeds!
            let mut assets_dir = parent.join(&asset_rel_dir);
            if assets_dir.exists() {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                asset_rel_dir = format!("{md_stem}.assets_{:x}", stamp & 0xFFFF_FFFF);
                assets_dir = parent.join(&asset_rel_dir);
            }
            if assets_dir.exists() && !assets_dir.is_dir() {
                return Err(format!(
                    "Target assets path is occupied by a file: {}",
                    assets_dir.display()
                ));
            }
            std::fs::create_dir_all(&assets_dir)
                .map_err(|e| format!("Failed to create export assets directory: {e}"))?;
            created_fresh_dir = true;
            for (img, _, bytes) in &sources {
                let dst = assets_dir.join(img);
                if let Err(e) = crate::persistence::write_atomic_verified(&dst, bytes).and_then(|()| {
                    image::image_dimensions(&dst)
                        .map(|_| ())
                        .map_err(|de| format!("Exported image verification failed ({img}): {de}"))
                }) {
                    if created_fresh_dir {
                        let _ = std::fs::remove_dir_all(&assets_dir);
                    }
                    return Err(e);
                }
                copied_assets += 1;
            }
            created_asset_dir = Some(assets_dir);
        }

        let md = store.export_markdown_with_asset_dir(
            doc_name,
            doc_path,
            lang,
            !shareable,
            &asset_rel_dir,
        );
        if let Err(e) = crate::persistence::write_atomic_verified(save_path, md.as_bytes()) {
            // A28: Roll back ONLY the brand-new unused assets directory we just created; old `.md` & old images stay 100% intact!
            if created_fresh_dir
                && let Some(ref d) = created_asset_dir
            {
                let _ = std::fs::remove_dir_all(d);
            }
            return Err(e);
        }
        Ok((copied_assets, created_asset_dir))
    }

    pub(super) fn export_current_annotations_md_to_path(
        &mut self,
        ctx: &egui::Context,
        save_path: &std::path::Path,
        shareable: bool,
    ) -> Result<usize, String> {
        let lang = self.lang();
        let t = strings(lang);
        let is_en = lang == ResolvedLang::EnUs;
        let Some(tab) = self.current_tab() else {
            return Err("no active tab".into());
        };
        let doc_name = tab.display_name().to_owned();
        let doc_path = tab.meta.as_ref().and_then(|m| m.path.clone());
        let res = Self::write_markdown_deliverable(
            &tab.annotations,
            &doc_name,
            doc_path.as_deref(),
            save_path,
            shareable,
            lang,
        );
        match res {
            Ok((copied_imgs, _)) => {
                let msg = if shareable {
                    if is_en {
                        if copied_imgs > 0 {
                            format!("Exported shareable Markdown with {copied_imgs} image(s)")
                        } else {
                            "Exported shareable Markdown (private paths stripped)".into()
                        }
                    } else if copied_imgs > 0 {
                        format!("已导出分享版 Markdown 与 {copied_imgs} 张图片（已移除本机路径与私有链接）")
                    } else {
                        "已导出分享版 Markdown（已移除本机路径与私有链接）".into()
                    }
                } else if copied_imgs > 0 {
                    if is_en {
                        format!("Exported Markdown with {copied_imgs} image(s)")
                    } else {
                        format!("已导出 Markdown 与 {copied_imgs} 张图片")
                    }
                } else {
                    t.toast_export_md_ok.to_owned()
                };
                self.show_toast(ctx, msg);
                Ok(copied_imgs)
            }
            Err(e) => {
                let prefix = if is_en { "Export failed" } else { "导出失败" };
                self.show_toast(ctx, format!("{prefix}: {e}"));
                Err(e)
            }
        }
    }

    /// Reopen the active Markdown/PlainText document using an explicit text encoding override (Q19).
    /// Persists the per-file choice, clears stale search index cache for that file, and reloads cleanly
    /// WITHOUT ever modifying the source file bytes on disk!
    pub(super) fn reopen_tab_with_encoding(
        &mut self,
        ctx: &egui::Context,
        choice: crate::flow_doc::markdown::TextEncodingChoice,
    ) {
        let Some((doc_id, path, pw)) = self.current_tab().and_then(|t| {
            let p = t.meta.as_ref()?.path.clone()?;
            Some((t.doc_id, p, t.password.clone()))
        }) else {
            return;
        };
        self.settings.set_encoding_for_path(&path, choice);
        self.library_search_index.clear_book_index(&path);
        self.global_search_cache = GlobalSearchCache::default();
        if let Some(tab) = self.current_tab_mut() {
            // A40: Invalidate ALL text/search/layout caches so open-tab search immediately reflects new encoding!
            tab.page_texts.clear();
            tab.requested_texts.clear();
            tab.all_text_requested = false;
            tab.search_hits.clear();
            tab.reading_layout_cache = None;
            tab.single_col_heights = None;
            tab.annotation_resolver.invalidate();
        }
        self.engine.send(EngineCommand::LoadFile {
            doc_id,
            path,
            password: pw,
        });
        let is_en = self.lang() == ResolvedLang::EnUs;
        self.show_toast(
            ctx,
            if is_en {
                format!("Reloading with {}", choice.label(true))
            } else {
                format!("已按「{}」重新解码（原文件未改动）", choice.label(false))
            },
        );
    }

    fn export_current_annotations_md(&mut self, ctx: &egui::Context, shareable: bool) {
        let lang = self.lang();
        let t = strings(lang);
        let Some(tab) = self.current_tab() else {
            return;
        };
        if !tab.annotations.has_exportable_markdown_content() {
            self.show_toast(ctx, t.toast_export_md_empty);
            return;
        }
        let doc_name = tab.display_name().to_owned();
        let stem = doc_name.trim_end_matches(".pdf");
        let default_md = if shareable {
            format!("{stem}.share.md")
        } else {
            format!("{stem}.notes.md")
        };
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name(&default_md)
            .add_filter(t.markdown_filter_name, &["md"])
            .save_file()
        {
            let _ = self.export_current_annotations_md_to_path(ctx, &save_path, shareable);
        }
    }

    fn process_engine_events(&mut self, ctx: &egui::Context) {
        let tone = self.settings.paper_tone;
        let viewport = self.last_viewport_size;
        let frame_counter = self.frame_counter;

        for ev in self.engine.poll_events() {
            match ev {
                EngineEvent::Loaded(meta) => {
                    let loaded_path = meta.path.clone();
                    let remembered = meta
                        .path
                        .as_ref()
                        .and_then(|p| self.settings.get_remembered_page(p));
                    let mut save_pw: Option<(PathBuf, String)> = None;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == meta.doc_id) {
                        let page_count = meta.page_sizes.len();
                        tab.load_error = None;
                        tab.pending_path = None;
                        if tab.pending_remember_password {
                            tab.pending_remember_password = false;
                            if let (Some(p), Some(pw)) = (&meta.path, &tab.password) {
                                save_pw = Some((p.clone(), pw.clone()));
                            }
                        }
                        tab.used_saved_password = false;
                        if let Some(p) = &meta.path {
                            tab.file_mtime = std::fs::metadata(p).and_then(|m| m.modified()).ok();
                        }
                        let doc_kind = meta.kind;
                        let restored = tab.preserve_on_reload.take();
                        let want_reading = doc_kind.is_flow_native()
                            || (doc_kind == DocumentKind::Pdf && tab.reading_mode);
                        tab.reading_mode = want_reading;
                        let mut initial_reflow_pg = None;
                        tab.meta = Some(meta);
                        if let Some(nav) = tab.pending_nav.clone() {
                            // High-priority navigation request (bookmark/search/note-wall/session locator) takes precedence!
                            if tab.fit_mode != FitMode::Custom {
                                tab.recompute_fit_zoom(viewport);
                            }
                            let clamped = nav.destination.page.min(page_count.saturating_sub(1));
                            tab.current_page = clamped;
                            tab.page_input = (clamped + 1).to_string();
                            if want_reading {
                                tab.pending_flow_sync = Some((clamped, nav.destination.y_norm));
                            } else if nav.destination.y_norm > 0.001 {
                                tab.pending_scroll_target = Some((clamped, nav.destination.y_norm));
                            } else if nav.destination.scroll_y > 1.0 {
                                tab.pending_scroll_offset = Some(Vec2::new(0.0, nav.destination.scroll_y));
                            } else {
                                tab.pending_scroll_to_page = Some(clamped);
                            }
                            initial_reflow_pg = Some(clamped);
                        } else if let Some((old_pg, old_off)) = restored {
                            if tab.fit_mode != FitMode::Custom {
                                tab.recompute_fit_zoom(viewport);
                            }
                            let clamped = old_pg.min(page_count.saturating_sub(1));
                            tab.current_page = clamped;
                            tab.page_input = (clamped + 1).to_string();
                            tab.pending_scroll_offset = Some(old_off);
                            if want_reading {
                                tab.pending_flow_sync = Some((clamped, 0.0));
                                initial_reflow_pg = Some(clamped);
                            }
                        } else {
                            tab.recompute_fit_zoom(viewport);
                            if let Some(req_pg) = tab.pending_scroll_to_page.take()
                                && req_pg < page_count
                            {
                                tab.jump_to_page(req_pg);
                                initial_reflow_pg = Some(req_pg);
                            } else if let Some(pg) = remembered
                                && pg > 0
                                && pg < page_count
                            {
                                tab.jump_to_page(pg);
                                initial_reflow_pg = Some(pg);
                            } else {
                                tab.page_input = if page_count == 0 {
                                    String::new()
                                } else {
                                    "1".into()
                                };
                                initial_reflow_pg = Some(0);
                            }
                        }
                        if doc_kind == DocumentKind::Pdf
                            && want_reading
                            && let Some(pg) = initial_reflow_pg
                        {
                            tab.pdf_flow_dirty = true;
                            if tab.pdf_reflow_requested.insert(pg) {
                                self.engine
                                    .send(EngineCommand::ReflowPdfPage { doc_id: tab.doc_id, page: pg });
                            }
                        }
                    }
                    if let Some((p, pw)) = save_pw {
                        self.settings.remember_password(&p, &pw);
                    }
                    // P1-02: Record in Recent Files & Session ONLY once the document loads cleanly!
                    if let Some(p) = loaded_path {
                        self.settings.record_recent(p);
                        if self.settings.restore_last_session {
                            self.settings.last_session = self.capture_saved_session();
                            self.settings.save();
                        }
                    }
                }
                EngineEvent::FlowDocumentReady { doc_id, doc } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        tab.reading_mode = true;
                        let arc_doc = Arc::new(*doc);
                        if let Some(frag) = tab.pending_heading_fragment.take()
                            && let Some(bi) = reading_mode::find_heading_block_by_fragment(&arc_doc, &frag)
                            && let Some(loc) = ContentLocator::from_flow_position(&arc_doc, bi, 0)
                        {
                            tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, false);
                        }
                        tab.flow_doc = Some(arc_doc.clone());
                        tab.flow_doc_rev = tab.flow_doc_rev.wrapping_add(1);
                        // A40: Populate `page_texts` directly from freshly decoded FlowDocument so open-tab
                        // search immediately reflects encoding changes without stale cached page text!
                        tab.page_texts.clear();
                        tab.requested_texts.clear();
                        tab.all_text_requested = true;
                        let pc = arc_doc.page_count.max(1);
                        let mut grouped: Vec<String> = vec![String::new(); pc];
                        for blk in &arc_doc.blocks {
                            let pg = blk.anchor().page;
                            if pg < pc {
                                let t = blk.plain_text();
                                let tr = t.trim();
                                if !tr.is_empty() {
                                    if !grouped[pg].is_empty() {
                                        grouped[pg].push('\n');
                                    }
                                    grouped[pg].push_str(tr);
                                }
                            }
                        }
                        for (pg, text) in grouped.into_iter().enumerate() {
                            if !text.is_empty() {
                                tab.page_texts.insert(
                                    pg,
                                    PageText::from_raw_glyphs(
                                        vec![(
                                            text,
                                            crate::annotations::NormRect {
                                                x0: 0.05,
                                                y0: 0.05,
                                                x1: 0.95,
                                                y1: 0.95,
                                            },
                                        )],
                                        false,
                                    ),
                                );
                            }
                        }
                        tab.annotation_resolver.invalidate();
                        tab.reading_layout_cache = None;
                        tab.single_col_heights = None;
                    }
                }
                EngineEvent::PdfReflowPageReady {
                    doc_id,
                    page,
                    blocks,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        tab.pdf_reflow_pages.insert(page, blocks);
                        tab.pdf_flow_dirty = true;
                    }
                }
                EngineEvent::FlowSliceReady {
                    doc_id,
                    slice_id,
                    width,
                    height,
                    rgba_premul,
                    applied_tone,
                } => {
                    let expected_tone = self
                        .tabs
                        .iter()
                        .find(|t| t.doc_id == doc_id)
                        .map(|t| self.effective_paper_tone_for_tab(t))
                        .unwrap_or(tone);
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        if applied_tone != expected_tone {
                            tab.flow_slice_requested.remove(&slice_id);
                            continue;
                        }
                        let ci = ColorImage::from_rgba_premultiplied([width, height], &rgba_premul);
                        let tex = ctx.load_texture(
                            format!("flow_slice_{doc_id}_{slice_id}_{tone:?}"),
                            ci,
                            TextureOptions::LINEAR,
                        );
                        if tab.flow_textures.len() >= 32 {
                            tab.flow_textures.clear();
                            tab.flow_slice_requested.clear();
                        }
                        tab.flow_textures.insert(slice_id, (tex, frame_counter));
                    }
                }
                EngineEvent::PasswordRequired {
                    doc_id,
                    path,
                    wrong_password,
                } => {
                    let mut was_saved = false;
                    let mut prev_remember = true;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        was_saved = tab.used_saved_password;
                        if wrong_password && !was_saved {
                            prev_remember = tab.pending_remember_password;
                        }
                        tab.used_saved_password = false;
                        tab.pending_remember_password = false;
                        tab.password = None;
                    }
                    if was_saved {
                        // Remembered password is no longer valid (document re-encrypted): forget it cleanly
                        self.settings.forget_password(&path);
                    }
                    self.password_prompt = Some(PasswordPrompt {
                        purpose: PasswordPurpose::OpenDoc { doc_id, path },
                        input: String::new(),
                        remember: prev_remember,
                        wrong_password: wrong_password && !was_saved,
                        needs_focus: true,
                    });
                }
                EngineEvent::LoadFailed { doc_id, error } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        tab.load_error = Some(error);
                    }
                }
                EngineEvent::SnapshotReady {
                    width,
                    height,
                    rgba_premul,
                    ..
                } => match copy_rgba_to_clipboard(width, height, &rgba_premul) {
                    Ok(()) => {
                        let msg = if self.lang() == ResolvedLang::EnUs {
                            format!("Copied HD snapshot ({width}×{height})")
                        } else {
                            format!("已复制高清截图 ({width}×{height})")
                        };
                        self.show_toast(ctx, msg);
                    }
                    Err(e) => self.show_toast(ctx, e),
                },
                EngineEvent::LinkPreviewReady {
                    doc_id,
                    preview_id,
                    page,
                    rendered_rect,
                    column_x_bounds,
                    focus_y_norm,
                    width,
                    height,
                    rgba_premul,
                } => {
                    self.on_link_preview_ready(
                        ctx,
                        doc_id,
                        preview_id,
                        page,
                        rendered_rect,
                        column_x_bounds,
                        focus_y_norm,
                        width,
                        height,
                        rgba_premul,
                    );
                }
                EngineEvent::PageRendered(bmp) => {
                    let keep_raw_preview =
                        !self.settings.theme_sync_prompted || self.theme_sync_modal.is_some();
                    let split_doc_id = self
                        .split_pane
                        .as_ref()
                        .and_then(|sp| self.tabs.get(sp.tab_idx))
                        .map(|t| t.doc_id);
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == bmp.doc_id) {
                        match bmp.kind {
                            RenderKind::Thumb => {
                                if keep_raw_preview {
                                    tab.raw_thumb_pixels.insert(
                                        bmp.page,
                                        (
                                            bmp.width,
                                            bmp.height,
                                            bmp.rgba_premul.clone(),
                                            frame_counter,
                                        ),
                                    );
                                }
                                let image = ColorImage::from_rgba_premultiplied(
                                    [bmp.width, bmp.height],
                                    &bmp.rgba_premul,
                                );
                                let name = format!("pdf_thumb_{}_{}", bmp.doc_id, bmp.page);
                                let tex = ctx.load_texture(name, image, TextureOptions::LINEAR);
                                tab.thumb_textures.insert(bmp.page, (tex, frame_counter));
                                tab.evict_old_textures();
                            }
                            RenderKind::BasePage { scale_milli } => {
                                if keep_raw_preview
                                    && let Some(raw_px) = bmp.raw_preview_rgba
                                {
                                    tab.raw_base_pixels.insert(
                                        bmp.page,
                                        (bmp.width, bmp.height, raw_px, frame_counter),
                                    );
                                }
                                if bmp.image_rects_known {
                                    let changed = tab
                                        .page_image_rects
                                        .insert(bmp.page, bmp.image_rects.clone())
                                        .as_deref()
                                        != Some(bmp.image_rects.as_slice());
                                    if changed
                                        && self.theme_preview_cache.as_ref().is_some_and(
                                            |(cd, cp, _, _)| *cd == bmp.doc_id && *cp == bmp.page,
                                        )
                                    {
                                        self.theme_preview_cache = None;
                                    }
                                }
                                if let Some(crop) = bmp.content_crop {
                                    tab.page_content_crops.insert(bmp.page, crop);
                                }
                                // Discard stale base renders if user switched paper tone while in flight
                                if bmp.applied_tone != tone {
                                    tab.requested_base.remove(&bmp.page);
                                    continue;
                                }
                                let full_norm = NormRect {
                                    x0: 0.0,
                                    y0: 0.0,
                                    x1: 1.0,
                                    y1: 1.0,
                                };
                                let hl_rev = tab.annotations.page_revision(bmp.page);
                                let composited = composite_highlights_into_rgba(
                                    &bmp.rgba_premul,
                                    bmp.width,
                                    bmp.height,
                                    full_norm,
                                    bmp.page,
                                    &tab.annotations.items,
                                    tone,
                                );
                                let pixels = composited.as_deref().unwrap_or(&bmp.rgba_premul);
                                let image = ColorImage::from_rgba_premultiplied(
                                    [bmp.width, bmp.height],
                                    pixels,
                                );
                                let name = format!(
                                    "pdf_base_{}_{}_{}_{:?}",
                                    bmp.doc_id, bmp.page, scale_milli, tone
                                );
                                let tex = ctx.load_texture(name, image, TextureOptions::LINEAR);
                                tab.page_textures.insert(
                                    bmp.page,
                                    CachedPageTex {
                                        scale_milli,
                                        width: bmp.width,
                                        height: bmp.height,
                                        clean_rgba: bmp.rgba_premul,
                                        edge_bg_colors: bmp.edge_bg_colors,
                                        applied_hl_rev: hl_rev,
                                        texture: tex,
                                        last_used_frame: frame_counter,
                                    },
                                );
                                tab.evict_old_textures();
                            }
                            RenderKind::ViewportRegion {
                                scale_milli,
                                crop_x,
                                crop_y,
                                crop_w,
                                crop_h,
                                norm_rect,
                            } => {
                                if bmp.image_rects_known {
                                    let changed = tab
                                        .page_image_rects
                                        .insert(bmp.page, bmp.image_rects.clone())
                                        .as_deref()
                                        != Some(bmp.image_rects.as_slice());
                                    if changed
                                        && self.theme_preview_cache.as_ref().is_some_and(
                                            |(cd, cp, _, _)| *cd == bmp.doc_id && *cp == bmp.page,
                                        )
                                    {
                                        self.theme_preview_cache = None;
                                    }
                                }
                                let req_key = (scale_milli, crop_x, crop_y, crop_w, crop_h);
                                let is_for_split = split_doc_id == Some(bmp.doc_id)
                                    && self.split_pane.as_ref().is_some_and(|sp| {
                                        sp.requested_regions.get(&bmp.page) == Some(&req_key)
                                    });
                                let is_for_main =
                                    tab.requested_regions.get(&bmp.page) == Some(&req_key);

                                if bmp.applied_tone != tone {
                                    if is_for_main {
                                        tab.requested_regions.remove(&bmp.page);
                                    }
                                    if is_for_split && let Some(sp) = &mut self.split_pane {
                                        sp.requested_regions.remove(&bmp.page);
                                    }
                                    continue;
                                }
                                let hl_rev = tab.annotations.page_revision(bmp.page);
                                let composited = composite_highlights_into_rgba(
                                    &bmp.rgba_premul,
                                    bmp.width,
                                    bmp.height,
                                    norm_rect,
                                    bmp.page,
                                    &tab.annotations.items,
                                    tone,
                                );
                                let pixels = composited.as_deref().unwrap_or(&bmp.rgba_premul);
                                let image = ColorImage::from_rgba_premultiplied(
                                    [bmp.width, bmp.height],
                                    pixels,
                                );
                                let prefix = if is_for_split && !is_for_main {
                                    "pdf_sreg"
                                } else {
                                    "pdf_reg"
                                };
                                let name = format!(
                                    "{prefix}_{}_{}_{}_{}_{}_{:?}",
                                    bmp.doc_id, bmp.page, scale_milli, crop_x, crop_y, tone
                                );
                                let tex = ctx.load_texture(name, image, TextureOptions::LINEAR);
                                if is_for_split && !is_for_main {
                                    if let Some(sp) = &mut self.split_pane {
                                        sp.region_textures.insert(
                                            bmp.page,
                                            CachedRegionTex {
                                                scale_milli,
                                                norm_rect,
                                                width: bmp.width,
                                                height: bmp.height,
                                                clean_rgba: bmp.rgba_premul,
                                                applied_hl_rev: hl_rev,
                                                texture: tex,
                                                last_used_frame: frame_counter,
                                            },
                                        );
                                        sp.evict_old_regions();
                                    }
                                } else {
                                    let split_dup_rgba = if is_for_split {
                                        Some(bmp.rgba_premul.clone())
                                    } else {
                                        None
                                    };
                                    let split_dup_tex = is_for_split.then(|| tex.clone());
                                    tab.region_textures.insert(
                                        bmp.page,
                                        CachedRegionTex {
                                            scale_milli,
                                            norm_rect,
                                            width: bmp.width,
                                            height: bmp.height,
                                            clean_rgba: bmp.rgba_premul,
                                            applied_hl_rev: hl_rev,
                                            texture: tex,
                                            last_used_frame: frame_counter,
                                        },
                                    );
                                    tab.evict_old_textures();
                                    if let (Some(sp), Some(srgba), Some(stex)) =
                                        (&mut self.split_pane, split_dup_rgba, split_dup_tex)
                                    {
                                        sp.region_textures.insert(
                                            bmp.page,
                                            CachedRegionTex {
                                                scale_milli,
                                                norm_rect,
                                                width: bmp.width,
                                                height: bmp.height,
                                                clean_rgba: srgba,
                                                applied_hl_rev: hl_rev,
                                                texture: stex,
                                                last_used_frame: frame_counter,
                                            },
                                        );
                                        sp.evict_old_regions();
                                    }
                                }
                            }
                        }
                    }
                }
                EngineEvent::PageLinksReady {
                    doc_id,
                    page,
                    links,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id)
                        && let Some(meta) = tab.meta.as_mut()
                    {
                        if page >= meta.page_links.len() {
                            meta.page_links.resize_with(page + 1, Vec::new);
                        }
                        meta.page_links[page] = links;
                    }
                }
                EngineEvent::PageNativeAnnotsReady {
                    doc_id,
                    page: _,
                    annotations,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        tab.annotations
                            .merge_native_annotations(annotations, &mut tab.committed);
                    }
                }
                EngineEvent::PageTextReady { doc_id, page, text } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id) {
                        tab.page_texts.insert(page, text);
                        if !tab.search_query.trim().is_empty() {
                            tab.append_search_hits_for_page(page);
                        }
                    }
                }
                EngineEvent::RecentCoverReady {
                    path,
                    width,
                    height,
                    rgba_premul,
                } => {
                    let image =
                        ColorImage::from_rgba_premultiplied([width, height], &rgba_premul);
                    let name = format!("recent_cover_{}", path.to_string_lossy());
                    let tex = ctx.load_texture(name, image, TextureOptions::LINEAR);
                    self.recent_covers.insert(path.clone(), (tex, frame_counter));
                    const MAX_RECENT_COVERS: usize = 48;
                    if self.recent_covers.len() > MAX_RECENT_COVERS {
                        let mut lru: Vec<(PathBuf, u64)> = self
                            .recent_covers
                            .iter()
                            .map(|(p, &(_, f))| (p.clone(), f))
                            .collect();
                        lru.sort_by_key(|&(_, f)| f);
                        let drop_n = self.recent_covers.len().saturating_sub(MAX_RECENT_COVERS);
                        for (old_p, _) in lru.into_iter().take(drop_n) {
                            if old_p != path {
                                self.recent_covers.remove(&old_p);
                                self.requested_recent_covers.remove(&old_p);
                            }
                        }
                    }
                }
            }
        }
    }

    fn handle_window_resize_edges(&self, ctx: &egui::Context) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_max
            || self.is_immersive_fullscreen(ctx)
            || ctx.dragged_id().is_some()
            || self.autoscroll_anchor.is_some()
        {
            return;
        }
        let rect = ctx.content_rect();
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if self.is_pointer_over_link_preview(pos) || self.is_any_link_preview_interacting() {
            return;
        }
        // Narrow 4px outer edge so scrollbars (inset 5px) never trigger accidental window resize.
        let edge = 4.0;
        let corner = 8.0;

        let left = pos.x - rect.left() <= edge;
        let right = rect.right() - pos.x <= edge;
        let top = pos.y - rect.top() <= edge;
        let bottom = rect.bottom() - pos.y <= edge;

        let left_c = pos.x - rect.left() <= corner;
        let right_c = rect.right() - pos.x <= corner;
        let top_c = pos.y - rect.top() <= corner;
        let bottom_c = rect.bottom() - pos.y <= corner;

        let dir = if top_c && left_c {
            Some(ResizeDirection::NorthWest)
        } else if top_c && right_c {
            Some(ResizeDirection::NorthEast)
        } else if bottom_c && left_c {
            Some(ResizeDirection::SouthWest)
        } else if bottom_c && right_c {
            Some(ResizeDirection::SouthEast)
        } else if top {
            Some(ResizeDirection::North)
        } else if bottom {
            Some(ResizeDirection::South)
        } else if left {
            Some(ResizeDirection::West)
        } else if right {
            Some(ResizeDirection::East)
        } else {
            None
        };

        if let Some(direction) = dir {
            let cursor = match direction {
                ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
                ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
                ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
                ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
            };
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.card_export_modal.is_some() { return; }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path
                && DocumentKind::is_supported_path(&path)
            {
                self.open_file_path(path);
            }
        }

        let typing = ctx.egui_wants_keyboard_input();

        let (
            open_file,
            print_file,
            doc_props,
            close_tab,
            reopen_tab,
            toggle_bookmark,
            toggle_snapshot,
            toggle_split,
            toggle_crop,
            nav_back,
            nav_forward,
            next_tab,
            prev_tab,
            open_search,
            open_global_search,
            open_settings,
            do_copy,
            do_undo,
            do_redo,
            do_save,
            zoom_in,
            zoom_out,
            fit_100,
            del_anno,
            esc,
            prev_p,
            next_p,
            go_home,
            go_end,
            raw_ctrl_wheel,
            pinch_zoom,
            pointer_pos,
            now_time,
        ) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;
            let mut ctrl_wheel_y = 0.0f32;
            let mut pinch = 1.0f32;
            for ev in &i.events {
                match ev {
                    Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } if modifiers.ctrl || modifiers.command => {
                        let notch = match unit {
                            MouseWheelUnit::Point => (delta.x + delta.y) / 48.0,
                            MouseWheelUnit::Line => delta.x + delta.y,
                            MouseWheelUnit::Page => (delta.x + delta.y) * 3.0,
                        };
                        ctrl_wheel_y += notch;
                    }
                    Event::Zoom(z) => {
                        pinch *= *z;
                    }
                    _ => {}
                }
            }
            (
                ctrl && !shift && i.key_pressed(Key::O),
                ctrl && !shift && i.key_pressed(Key::P),
                ctrl && !shift && i.key_pressed(Key::I),
                ctrl && !shift && i.key_pressed(Key::W),
                ctrl && shift && i.key_pressed(Key::T),
                ctrl && !shift && i.key_pressed(Key::D),
                ctrl && shift && i.key_pressed(Key::S),
                ctrl && i.key_pressed(Key::Backslash),
                ctrl && !shift && i.key_pressed(Key::M),
                (!typing
                    && ((alt && i.key_pressed(Key::ArrowLeft))
                        || (cfg!(target_os = "macos")
                            && i.modifiers.command
                            && i.key_pressed(Key::OpenBracket))))
                    || i.pointer.button_pressed(PointerButton::Extra1),
                (!typing
                    && ((alt && i.key_pressed(Key::ArrowRight))
                        || (cfg!(target_os = "macos")
                            && i.modifiers.command
                            && i.key_pressed(Key::CloseBracket))))
                    || i.pointer.button_pressed(PointerButton::Extra2),
                ctrl && !shift && i.key_pressed(Key::Tab),
                ctrl && shift && i.key_pressed(Key::Tab),
                ctrl && i.key_pressed(Key::F),
                ctrl && !shift && i.key_pressed(Key::K),
                ctrl && i.key_pressed(Key::Comma),
                ctrl && !typing && i.key_pressed(Key::C),
                ctrl && !typing && !shift && i.key_pressed(Key::Z),
                ctrl && !typing && (i.key_pressed(Key::Y) || (shift && i.key_pressed(Key::Z))),
                ctrl && !shift && i.key_pressed(Key::S),
                ctrl && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
                ctrl && i.key_pressed(Key::Minus),
                ctrl && !typing && i.key_pressed(Key::Num0),
                !typing && (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)),
                i.key_pressed(Key::Escape),
                !typing && i.key_pressed(Key::PageUp),
                !typing && i.key_pressed(Key::PageDown),
                !typing && i.key_pressed(Key::Home),
                !typing && i.key_pressed(Key::End),
                ctrl_wheel_y,
                pinch,
                i.pointer.hover_pos(),
                i.time,
            )
        });

        if open_file {
            self.open_files_dialog();
        }
        if print_file
            && !self.tabs.is_empty()
            && !self.on_note_wall()
            && self
                .current_tab()
                .and_then(|t| t.meta.as_ref())
                .is_some_and(|m| m.kind.supports_pdf_ops())
        {
            self.print_current_doc(ctx);
        }
        if doc_props && !self.tabs.is_empty() && !self.on_note_wall() {
            self.properties_open = !self.properties_open;
        }
        if close_tab && !self.tabs.is_empty() {
            self.request_close_tab(self.active_tab);
        }
        if reopen_tab {
            self.reopen_closed_tab(ctx);
        }
        if toggle_bookmark && !self.on_note_wall() {
            self.toggle_page_bookmark(ctx);
        }
        if !typing && !self.settings_open && self.current_tab().is_some_and(|t| t.meta.is_some())
            && ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command)
                && i.modifiers.shift && i.key_pressed(Key::A))
        {
            self.toggle_markup();
        }
        let t = self.tr();
        let can_fixed_canvas_op = self.current_tab().is_some_and(|tb| {
            !tb.reading_mode
                && tb
                    .meta
                    .as_ref()
                    .is_some_and(|m| m.kind.is_fixed_layout())
        });
        if toggle_snapshot && can_fixed_canvas_op {
            self.tool = if self.tool == ToolMode::Snapshot {
                ToolMode::Select
            } else {
                self.show_toast(ctx, t.toast_snapshot_prompt);
                ToolMode::Snapshot
            };
        }
        if toggle_split && !self.on_note_wall() {
            self.toggle_split_view(ctx);
        }
        if toggle_crop && can_fixed_canvas_op {
            let vp = self.last_viewport_size;
            let now_on = if let Some(tab) = self.current_tab_mut() {
                tab.crop_margins = !tab.crop_margins;
                tab.recompute_fit_zoom(vp);
                tab.crop_margins
            } else {
                false
            };
            self.show_toast(
                ctx,
                if now_on {
                    t.toast_crop_on
                } else {
                    t.toast_crop_off
                },
            );
        }
        if nav_back {
            let returned_from_reading_mode = self
                .current_tab()
                .and_then(|tb| tb.return_prompt.as_ref())
                .is_some_and(|rp| rp.kind == ReturnPromptKind::ReadingMode);
            if returned_from_reading_mode {
                self.toggle_reading_mode();
            } else if let Some(tab) = self.current_tab_mut()
                && tab.navigate_back()
            {
                self.show_toast(ctx, t.toast_nav_back);
            }
        }
        if nav_forward
            && let Some(tab) = self.current_tab_mut()
            && tab.navigate_forward()
        {
            self.show_toast(ctx, t.toast_nav_forward);
        }
        // Right-clicking anywhere while armed with a Signature stamp cleanly disarms it (no sticky cursor)
        if self.tool == ToolMode::Signature && ctx.input(|i| i.pointer.secondary_pressed()) {
            self.tool = ToolMode::Select;
        }
        // Signature Studio keyboard shortcuts (Ctrl+Z undo / Ctrl+Y redo while drafting)
        if self.signature_modal_open {
            if do_undo && let Some(st) = self.sig_pad_strokes.pop() {
                self.sig_pad_redo.push(st);
                self.sig_replay_start = None;
            }
            if do_redo && let Some(st) = self.sig_pad_redo.pop() {
                self.sig_pad_strokes.push(st);
                self.sig_replay_start = None;
            }
        }
        if next_tab && self.tabs.len() > 1 {
            if self.tool == ToolMode::Signature {
                self.tool = ToolMode::Select;
            }
            self.switch_to_tab((self.active_tab + 1) % self.tabs.len());
        }
        if prev_tab && self.tabs.len() > 1 {
            if self.tool == ToolMode::Signature {
                self.tool = ToolMode::Select;
            }
            self.switch_to_tab((self.active_tab + self.tabs.len() - 1) % self.tabs.len());
        }
        if open_settings {
            self.settings_open = !self.settings_open;
        }
        if open_search && self.current_tab().is_some_and(|t| t.meta.is_some()) {
            self.doc_find_open = true;
            self.focus_search_input = true;
            self.request_all_text_for_active();
        }
        if open_global_search {
            self.open_global_search();
        }

        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.toggle_fullscreen(ctx);
        }

        // Power-user keyboard navigation:
        // - Ctrl+G: Jump to page (focus page counter & reveal immersive chrome if hidden)
        // - Ctrl+B: Toggle left workspace sidebar
        // - Ctrl+1..9: Jump directly to Tab 1..9
        // - Single-key annotation tools (V/H/U/N/P/E/T/R) when on PDF canvas & not typing
        if !self.has_blocking_overlay() {
            let (goto_page, toggle_sb, tab_num_idx, quick_tool) = ctx.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let plain = !typing && !ctrl && !i.modifiers.alt && !i.modifiers.shift;
                let tab_keys = [
                    Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5,
                    Key::Num6, Key::Num7, Key::Num8, Key::Num9,
                ];
                let tab_pick = if ctrl && !i.modifiers.shift && !i.modifiers.alt {
                    tab_keys.iter().position(|&k| i.key_pressed(k))
                } else {
                    None
                };
                let tool = if plain {
                    if i.key_pressed(Key::V) {
                        Some(ToolMode::Select)
                    } else if i.key_pressed(Key::H) {
                        Some(ToolMode::Highlight)
                    } else if i.key_pressed(Key::U) {
                        Some(ToolMode::Underline)
                    } else if i.key_pressed(Key::N) {
                        Some(ToolMode::Note)
                    } else if i.key_pressed(Key::P) {
                        Some(ToolMode::Pen)
                    } else if i.key_pressed(Key::E) {
                        Some(ToolMode::Eraser)
                    } else if i.key_pressed(Key::T) {
                        Some(ToolMode::FreeText)
                    } else if i.key_pressed(Key::R) {
                        Some(ToolMode::RectBox)
                    } else {
                        None
                    }
                } else {
                    None
                };
                (
                    ctrl && !i.modifiers.shift && i.key_pressed(Key::G),
                    ctrl && !i.modifiers.shift && i.key_pressed(Key::B),
                    tab_pick,
                    tool,
                )
            });
            if goto_page && self.current_tab().is_some_and(|t| t.meta.is_some()) {
                self.immersive_engaged = false;
                self.immersive_peek = true;
                self.focus_page_input = true;
            }
            if toggle_sb {
                self.sidebar_open = !self.sidebar_open;
                self.sidebar_drag_collapsed = false;
            }
            if let Some(ti) = tab_num_idx
                && self.tabs.len() > 1
                && ti < self.tabs.len()
            {
                self.switch_to_tab(ti);
            }
            if let Some(new_tool) = quick_tool
                && self
                    .current_tab()
                    .is_some_and(|t| !t.is_blank && !t.is_note_wall && !t.reading_mode && t.meta.is_some())
            {
                self.tool = new_tool;
                if new_tool != ToolMode::Select {
                    self.markup_open = true;
                }
            }
        }

        let auto_save = self.settings.auto_save_annotations;

        if esc {
            if self.updater.modal_open {
                self.updater.modal_open = false;
            } else if self.feedback.open {
                self.feedback.open = false;
            } else if self.note_wall_filter_open {
                self.note_wall_filter_open = false;
            } else if self.password_prompt.is_some() {
                self.cancel_password_prompt();
            } else if self.pending_delete_pages.is_some() {
                self.pending_delete_pages = None;
            } else if self.signature_modal_open {
                self.signature_modal_open = false;
            } else if self.note_image_lightbox.is_some() {
                self.note_image_lightbox = None;
            } else if self.card_export_modal.is_some() {
                // Handled step-by-step inside `show_paper_studio` (`Editor::back()`:
                // popovers -> expanded preview -> sub-page -> close modal).
            } else if self.page_thumb_menu.is_some() {
                self.page_thumb_menu = None;
            } else if self.global_search_open {
                self.global_search_open = false;
            } else if self.footer_menu_open {
                self.footer_menu_open = false;
            } else if self.collection_dialog.is_some() {
                self.collection_dialog = None;
            } else if self.doc_find_open {
                self.doc_find_open = false;
            } else if self.library_menu.is_some() {
                self.library_menu = None;
            } else if self.theme_sync_modal.is_some() {
                self.theme_sync_modal = None;
            } else if self.pending_close.is_some() {
                self.pending_close = None;
            } else if self.backup_modal_open {
                self.backup_modal_open = false;
                self.pending_backup_import = None;
            } else if self.link_hover_preview.is_some() {
                self.link_hover_preview = None;
            } else if !self.pinned_link_previews.is_empty() {
                // Peel back the topmost peeked original PDF preview on Esc while keeping reading selection intact!
                self.pinned_link_previews.pop();
            } else if self.reading_footnote_preview.is_some() {
                self.reading_footnote_preview = None;
            } else if self.reading_dock_popover.is_some() {
                self.reading_dock_popover = None;
            } else if self.reading_inspect_anno.is_some() {
                self.reading_inspect_anno = None;
            } else if self.reading_selection.is_some() {
                self.reading_selection = None;
                self.reading_drag_origin = None;
            } else if self.toolbar_dropdown.is_some() {
                self.toolbar_dropdown = None;
            } else if self.autoscroll_anchor.is_some() {
                self.autoscroll_anchor = None;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.properties_open {
                self.properties_open = false;
            } else if self.context_menu.is_some() {
                self.context_menu = None;
                self.context_submenu = None;
            } else if self.link_hover_preview.is_some() {
                self.link_hover_preview = None;
            } else if self.immersive_engaged {
                self.immersive_engaged = false;
                self.immersive_peek = false;
            } else if self.is_immersive_fullscreen(ctx) {
                self.toggle_fullscreen(ctx);
            } else if !self.tabs.is_empty() {
                let tab = &mut self.tabs[self.active_tab];
                if tab.open_note_id.is_some()
                    || tab.editing_freetext_id.is_some()
                    || tab.selected_anno_id.is_some()
                    || tab.creating_comment_id.is_some()
                    || tab.expanded_margin_anno_id.is_some()
                    || tab.selection.is_some()
                {
                    tab.open_note_id = None;
                    tab.editing_freetext_id = None;
                    tab.selected_anno_id = None;
                    tab.creating_comment_id = None;
                    tab.expanded_margin_anno_id = None;
                    tab.tag_input_buf.clear();
                    tab.selection = None;
                    tab.annotations.reset_text_undo_coalescing();
                } else if self.tool != ToolMode::Select {
                    self.tool = ToolMode::Select;
                } else if self.markup_open && !tab.is_blank && !tab.is_note_wall {
                    self.toggle_markup();
                }
            }
        }

        if self.on_note_wall() { return; }
        let mut saved_toast = false;
        let smart_copy = self.settings.smart_copy_text;
        let copy_from_split = do_copy
            && self
                .split_pane
                .as_ref()
                .and_then(|sp| sp.selection.as_ref())
                .is_some_and(|sel| !sel.full_text().is_empty())
            && self
                .current_tab()
                .and_then(|t| t.selection.as_ref())
                .is_none_or(|sel| sel.full_text().is_empty());
        if copy_from_split
            && let Some(sel) = self.split_pane.as_ref().and_then(|sp| sp.selection.as_ref())
        {
            let raw_text = sel.full_text();
            let out = if smart_copy {
                smart_clean_copied_text(&raw_text)
            } else {
                raw_text
            };
            ctx.copy_text(out);
            let msg = self.tr().toast_copied;
            self.show_toast(ctx, msg);
        }
        let reduced_motion = self.settings.reduce_motion;
        let in_reading_mode = self.current_tab().is_some_and(|t| t.reading_mode);
        if in_reading_mode && do_copy {
            if let Some(text) = self.reading_selected_text()
                && !text.is_empty()
            {
                ctx.copy_text(text);
                let msg = self.tr().toast_copied;
                self.show_toast(ctx, msg);
            }
        }
        if in_reading_mode && (zoom_in || zoom_out || fit_100) {
            let cur_pct = ((self.settings.reading_typography.font_size / 18.0) * 10.0).round();
            if zoom_in {
                let next_pct = (cur_pct + 1.0).clamp(7.0, 19.0);
                self.settings.reading_typography.font_size = (next_pct * 1.8).clamp(12.0, 34.0);
            } else if zoom_out {
                let next_pct = (cur_pct - 1.0).clamp(7.0, 19.0);
                self.settings.reading_typography.font_size = (next_pct * 1.8).clamp(12.0, 34.0);
            } else if fit_100 {
                self.settings.reading_typography.font_size = 18.0;
            }
            self.settings.save();
        }
        if let Some(tab) = self.current_tab_mut() {
            if do_copy && !copy_from_split && let Some(sel) = &tab.selection {
                let raw_text = sel.full_text();
                if !raw_text.is_empty() {
                    let out = if smart_copy {
                        smart_clean_copied_text(&raw_text)
                    } else {
                        raw_text
                    };
                    ctx.copy_text(out);
                }
            }
            if do_undo && tab.annotations.undo() {
                // Clean up stale selection / editor pointers referencing undone items
                let exists = |id: Option<u64>, items: &[Annotation]| {
                    id.filter(|&i| items.iter().any(|a| a.id == i))
                };
                tab.selected_anno_id = exists(tab.selected_anno_id, &tab.annotations.items);
                tab.editing_freetext_id = exists(tab.editing_freetext_id, &tab.annotations.items);
                tab.open_note_id = exists(tab.open_note_id, &tab.annotations.items);
                tab.creating_comment_id = exists(tab.creating_comment_id, &tab.annotations.items);
                tab.expanded_margin_anno_id =
                    exists(tab.expanded_margin_anno_id, &tab.annotations.items);
                tab.auto_save(auto_save);
            }
            if do_redo && tab.annotations.redo() {
                tab.auto_save(auto_save);
            }
            if do_save {
                saved_toast = true;
            }
            if !in_reading_mode {
                if zoom_in {
                    let base = tab.smooth_zoom_target.unwrap_or(tab.zoom);
                    tab.zoom_smooth_to(base * 1.25, None, reduced_motion);
                    tab.last_zoom_activity_time = now_time;
                }
                if zoom_out {
                    let base = tab.smooth_zoom_target.unwrap_or(tab.zoom);
                    tab.zoom_smooth_to(base / 1.25, None, reduced_motion);
                    tab.last_zoom_activity_time = now_time;
                }
                if fit_100 {
                    tab.zoom_smooth_to(1.0, None, reduced_motion);
                    tab.last_zoom_activity_time = now_time;
                }
            }
            if del_anno {
                let target_id = tab
                    .selected_anno_id
                    .take()
                    .or_else(|| tab.editing_freetext_id.take())
                    .or_else(|| tab.open_note_id.take());
                if let Some(sel_id) = target_id {
                    tab.annotations.remove_by_id(sel_id);
                    if tab.creating_comment_id == Some(sel_id) {
                        tab.creating_comment_id = None;
                    }
                    if tab.expanded_margin_anno_id == Some(sel_id) {
                        tab.expanded_margin_anno_id = None;
                    }
                    if tab.open_note_id == Some(sel_id) {
                        tab.open_note_id = None;
                    }
                    if tab.editing_freetext_id == Some(sel_id) {
                        tab.editing_freetext_id = None;
                    }
                    tab.auto_save(auto_save);
                }
            }
            if !in_reading_mode {
                if prev_p && tab.current_page > 0 {
                    tab.jump_to_page(tab.current_page - 1);
                }
                if next_p && tab.current_page + 1 < tab.page_count() {
                    tab.jump_to_page(tab.current_page + 1);
                }
            }
            if go_home {
                tab.jump_to_page(0);
            }
            if go_end && tab.page_count() > 0 {
                tab.jump_to_page(tab.page_count() - 1);
            }
        }
        if saved_toast {
            let idx = self.active_tab;
            self.save_tab_explicit(ctx, idx);
        }

        // Snappy, zero-damping Ctrl + Mouse Wheel zoom with dynamic scroll-velocity acceleration!
        // Automatically targets the right Split Pane when the pointer hovers over it, and yields to any overlay
        // or hovered citation mini-viewer!
        let over_link_preview = pointer_pos.is_some_and(|p| self.is_pointer_over_link_preview(p));
        if !self.has_blocking_overlay() && !over_link_preview {
            let over_split = self.split_pane.as_ref().is_some_and(|sp| {
                pointer_pos.is_some_and(|p| sp.last_canvas_inner_rect.contains(p))
            });
            if raw_ctrl_wheel.abs() > 0.001 {
                let dt = now_time - self.last_wheel_zoom_time;
                if dt < 0.24 {
                    self.wheel_zoom_streak = (self.wheel_zoom_streak + 0.38).min(1.6);
                } else {
                    self.wheel_zoom_streak = 0.0;
                }
                self.last_wheel_zoom_time = now_time;
                // Sensitive base (~1.24x per notch) ramping up smoothly up to ~1.58x when spinning fast
                let accel = 1.0 + self.wheel_zoom_streak * 0.48;
                let step_exp = raw_ctrl_wheel * 0.22 * accel;
                let factor = step_exp.exp().clamp(0.45, 2.4);
                let reduced_motion = self.settings.reduce_motion;
                if over_split && let Some(sp) = self.split_pane.as_mut() {
                    let new_zoom = sp.zoom * factor;
                    sp.zoom_around_point(new_zoom, pointer_pos, now_time);
                } else if in_reading_mode {
                    let next_fs = (self.settings.reading_typography.font_size * factor).clamp(12.0, 34.0);
                    if (next_fs - self.settings.reading_typography.font_size).abs() > 0.05 {
                        self.settings.reading_typography.font_size = next_fs;
                        self.settings.save();
                    }
                } else if let Some(tab) = self.current_tab_mut()
                    && tab.meta.is_some()
                {
                    let base = tab.smooth_zoom_target.unwrap_or(tab.zoom);
                    tab.zoom_smooth_to(base * factor, pointer_pos, reduced_motion);
                    tab.last_zoom_activity_time = now_time;
                }
            } else if (pinch_zoom - 1.0).abs() > 0.001 {
                if over_split && let Some(sp) = self.split_pane.as_mut() {
                    let new_zoom = sp.zoom * pinch_zoom.powf(1.35);
                    sp.zoom_around_point(new_zoom, pointer_pos, now_time);
                } else if in_reading_mode {
                    let next_fs =
                        (self.settings.reading_typography.font_size * pinch_zoom).clamp(12.0, 34.0);
                    if (next_fs - self.settings.reading_typography.font_size).abs() > 0.05 {
                        self.settings.reading_typography.font_size = next_fs;
                        self.settings.save();
                    }
                } else if let Some(tab) = self.current_tab_mut()
                    && tab.meta.is_some()
                {
                    let new_zoom = tab.zoom * pinch_zoom.powf(1.35);
                    tab.zoom_around_point(new_zoom, pointer_pos);
                    tab.last_zoom_activity_time = now_time;
                }
            }
        }
    }

    fn request_all_text_for_active(&mut self) {
        if let Some(tab) = self.current_tab_mut()
            && !tab.all_text_requested
            && tab.meta.is_some()
        {
            tab.all_text_requested = true;
            let doc_id = tab.doc_id;
            self.engine.send(EngineCommand::ExtractAllText { doc_id });
        }
    }

    fn request_all_text_for_all_tabs(&mut self) {
        for tab in &mut self.tabs {
            if !tab.all_text_requested && tab.meta.is_some() {
                tab.all_text_requested = true;
                self.engine
                    .send(EngineCommand::ExtractAllText { doc_id: tab.doc_id });
            }
        }
    }

    fn open_global_search(&mut self) {
        self.global_search_open = true;
        self.focus_global_search = true;
        self.global_search_needs_index_check = true;
        self.doc_find_open = false;
        self.toolbar_dropdown = None;
        self.library_menu = None;
        self.request_all_text_for_all_tabs();
    }

    fn toggle_doc_nav_drawer(&mut self) {
        if self.doc_nav_panel.is_some() {
            self.doc_nav_panel = None;
            self.doc_nav_drag_collapsed = false;
        } else {
            let is_flow = self
                .current_tab()
                .and_then(|t| t.meta.as_ref())
                .is_some_and(|m| m.kind.is_flow_native());
            let next_panel = if is_flow && self.last_doc_nav_panel == DocNavPanel::Pages {
                DocNavPanel::Outline
            } else {
                self.last_doc_nav_panel
            };
            self.doc_nav_panel = Some(next_panel);
            self.doc_nav_drag_collapsed = false;
            if self.last_viewport_size.x < 980.0 {
                self.sidebar_open = false;
            }
        }
    }

    fn open_doc_nav_panel(&mut self, panel: DocNavPanel) {
        self.last_doc_nav_panel = panel;
        self.doc_nav_panel = Some(panel);
        self.doc_nav_drag_collapsed = false;
        if self.last_viewport_size.x < 980.0 {
            self.sidebar_open = false;
        }
    }


    fn paint_window_outer_border(&self, ctx: &egui::Context, pal: &ThemePalette) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_max {
            return;
        }
        let rect = ctx.content_rect();
        // Use Debug order painter so it never creates an interactive foreground area.
        ctx.debug_painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, pal.line_window),
            StrokeKind::Inside,
        );
    }
    fn draw(&mut self, ui: &mut Ui) {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let ctx = ui.ctx().clone();
        set_reduced_motion(&ctx, self.settings.reduce_motion);

        // Intercept OS window close (Alt+F4 / taskbar close) if ANY tab has unsaved edits or failed writes
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_window_close {
            let dirty_ids: Vec<u64> = self
                .tabs
                .iter()
                .filter(|t| t.has_session_edits())
                .map(|t| t.doc_id)
                .collect();
            if !dirty_ids.is_empty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.pending_close = Some(PendingClose::Tabs {
                    doc_ids: dirty_ids,
                    close_window_after: true,
                    save_errors: Vec::new(),
                });
            }
        }

        if let Some(msg) = self.pending_toast.take() {
            self.show_toast(&ctx, msg);
        }

        self.poll_ipc_and_hot_reload(&ctx);
        self.poll_bg_file_ops(&ctx);
        if let Some(upd_evt) = self.updater.poll() {
            let is_en = self.lang() == ResolvedLang::EnUs;
            match upd_evt {
                crate::updater::UpdatePollEvent::UpdateFound { manual, version } => {
                    if self.settings.skipped_update_version.as_deref() == Some(version.as_str())
                        && manual
                    {
                        self.settings.skipped_update_version = None;
                        self.settings.save();
                    }
                    if manual {
                        self.updater.modal_open = true;
                    }
                }
                crate::updater::UpdatePollEvent::UpToDate => {
                    self.show_toast(
                        &ctx,
                        if is_en {
                            format!("TocoReader v{} is up to date", env!("CARGO_PKG_VERSION"))
                        } else {
                            format!("当前 TocoReader v{} 已是最新版本", env!("CARGO_PKG_VERSION"))
                        },
                    );
                }
                crate::updater::UpdatePollEvent::Failed(err) => {
                    self.show_toast(
                        &ctx,
                        if is_en {
                            format!("Update check failed: {err}")
                        } else {
                            format!("检查更新失败：{err}")
                        },
                    );
                }
            }
        }
        self.process_engine_events(&ctx);
        self.handle_window_resize_edges(&ctx);
        self.handle_shortcuts(&ctx);

        if self.tool == ToolMode::Signature
            && (self.settings_open
                || self.doc_find_open
                || self.global_search_open
                || self.properties_open
                || self.on_note_wall()
                || self.toolbar_dropdown.is_some()
                || self.context_menu.is_some())
        {
            self.tool = ToolMode::Select;
        }
        let pal = self.palette();
        let immersive_fs = self.is_immersive_fullscreen(&ctx);

        let in_reading_mode = self
            .current_tab()
            .is_some_and(|t| !t.is_blank && t.meta.is_some() && t.reading_mode);
        let has_active_doc = self
            .current_tab()
            .is_some_and(|t| !t.is_blank && t.meta.is_some());

        if !self.settings.auto_immersive
            || !has_active_doc
            || self.on_note_wall()
            || self.sidebar_open
            || self.doc_nav_panel.is_some()
            || immersive_fs
        {
            self.immersive_engaged = false;
            self.immersive_peek = false;
        }

        if immersive_fs && !self.on_note_wall() {
            // True Immersive Fullscreen: 100% document canvas, hover top edge to reveal floating tools!
            self.show_split_pane(ui, &pal);
            if in_reading_mode {
                self.show_reading_mode(ui, &pal);
            } else {
                self.show_canvas(ui, &pal);
            }
            self.show_fullscreen_overlay_bar(&ctx, &pal);
        } else if self.immersive_engaged && has_active_doc && !self.on_note_wall() {
            // Auto-Immersive Windowed Mode: 100% full-height document canvas (zero layout jump);
            // top tabs + toolbar smoothly slide down over the top edge on hover!
            let sidebar_w = self.show_sidebar_drawer(ui, &pal);
            let doc_nav_edge = self.show_doc_nav_drawer(ui, &pal);
            self.show_split_pane(ui, &pal);
            if in_reading_mode {
                self.show_reading_mode(ui, &pal);
            } else {
                self.show_canvas(ui, &pal);
            }
            self.show_auto_immersive_top_chrome(&ctx, &pal, sidebar_w);
            self.show_panel_resize_handles(ui, &pal, sidebar_w, doc_nav_edge);
            self.show_sidebar_footer_menu(&ctx, &pal);
        } else {
            // Notion-style panel order:
            // Full-height Docked Workspace Sidebar FIRST (pushes BOTH Top Tab Bar AND Main Content right together!)
            let sidebar_w = self.show_sidebar_drawer(ui, &pal);
            self.show_titlebar_and_tabs(ui, &pal, sidebar_w);
            let doc_nav_edge = if self.on_note_wall() {
                self.show_note_wall_tab(ui, &pal);
                None
            } else {
                self.show_reader_bar(ui, &pal);
                self.show_doc_status_banner(ui, &pal);
                let edge = self.show_doc_nav_drawer(ui, &pal);
                self.show_split_pane(ui, &pal);
                if in_reading_mode {
                    self.show_reading_mode(ui, &pal);
                } else {
                    self.show_canvas(ui, &pal);
                }
                edge
            };
            // Flicker-free permanent chrome & resize handles rendered directly inside root `ui` right above panels (still below all modals/popovers!)
            self.show_top_left_chrome(ui, &pal, sidebar_w, 0.0);
            self.show_panel_resize_handles(ui, &pal, sidebar_w, doc_nav_edge);
            self.show_sidebar_footer_menu(&ctx, &pal);
        }

        self.show_doc_find_bar(&ctx, &pal);
        self.show_library_menu(&ctx, &pal);
        self.show_collection_dialog(&ctx, &pal);
        self.show_global_search_modal(&ctx, &pal);
        self.show_toolbar_dropdown(&ctx, &pal);
        self.show_active_context_menu(&ctx, &pal);
        self.show_properties_modal(&ctx, &pal);
        self.show_backup_recovery_modal(&ctx, &pal);
        self.show_close_confirm_modal(&ctx, &pal);
        self.show_delete_pages_confirm_modal(&ctx, &pal);
        self.show_theme_sync_modal(&ctx, &pal);
        self.show_password_modal(&ctx, &pal);
        self.show_link_hover_preview_card(&ctx, &pal);
        self.show_note_image_lightbox(&ctx, &pal);
        self.show_paper_studio(&ctx, &pal);
        self.show_signature_modal(&ctx, &pal);
        self.show_update_modal(&ctx, &pal);
        self.show_feedback_modal(&ctx, &pal);
        self.show_page_thumb_context_menu(&ctx, &pal);
        self.show_busy_op_pill(&ctx, &pal);

        let outcome = show_settings_modal(
            &ctx,
            &pal,
            &mut self.settings_open,
            &mut self.settings_section,
            &mut self.settings,
            &mut self.settings_pos,
        );
        if outcome.theme_changed {
            apply_theme(&ctx, self.settings.app_theme);
        }
        if outcome.tone_changed {
            for tab in &mut self.tabs {
                tab.invalidate_page_textures();
                tab.invalidate_flow_slices();
            }
            if let Some(sp) = &mut self.split_pane {
                sp.invalidate_regions();
            }
            self.invalidate_all_link_previews();
        }
        if outcome.layout_changed {
            let layout = self.settings.default_layout;
            let vp = self.last_viewport_size;
            if let Some(tab) = self.current_tab_mut() {
                tab.layout_mode = layout;
                tab.recompute_fit_zoom(vp);
            }
        }
        if outcome.clear_search_index {
            self.library_search_index.clear_all_indexes();
            self.global_search_cache = GlobalSearchCache::default();
            let msg = if self.lang() == ResolvedLang::EnUs {
                "Cleared local full-text search index (notes and bookmarks untouched)"
            } else {
                "已清除本地全文搜索索引（批注与书签未受影响）"
            };
            self.show_toast(&ctx, msg);
        }
        if let Some(msg) = outcome.toast {
            self.show_toast(&ctx, msg);
        }
        if outcome.check_updates {
            self.settings_open = false;
            self.updater.modal_open = true;
            if self.updater.status.release().is_none() {
                self.updater.start_check(&ctx, true);
            }
        }

        let pal_final = self.palette();
        self.show_toast_overlay(&ctx, &pal_final);
        self.paint_window_outer_border(&ctx, &pal_final);
    }
}

impl eframe::App for TocoReaderApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self) {
        let auto = self.settings.auto_save_annotations;
        for tab in &mut self.tabs {
            if let Some(path) = tab.meta.as_ref().and_then(|m| m.path.clone()) {
                let state = capture_doc_view_state(tab);
                self.settings.remember_doc_state(&path, state);
            }
            // Only auto-save if the tab actually has unpersisted edits; never write/delete on clean close!
            if auto && tab.has_session_edits() {
                let _ = tab.auto_save(true);
            }
        }
        self.settings.last_session = if self.settings.restore_last_session {
            self.capture_saved_session()
        } else {
            None
        };
        self.settings.save();
    }
}

/// Parse an opaque `tocoreader://open?doc=<token>&page=<1-based>[&uid=<record_uid>]` deep link.
pub(crate) fn parse_tocoreader_deep_link(uri: &str) -> Option<(String, usize, Option<String>)> {
    let rest = uri.trim().strip_prefix("tocoreader://")?;
    let (_, query) = rest.split_once('?')?;
    let mut doc: Option<String> = None;
    let mut page: usize = 1;
    let mut uid: Option<String> = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "doc" => {
                    let clean = v.trim();
                    if !clean.is_empty()
                        && clean.len() <= 128
                        && clean
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                    {
                        doc = Some(clean.to_owned());
                    }
                }
                "page" => {
                    if let Ok(p) = v.trim().parse::<usize>()
                        && p >= 1
                    {
                        page = p;
                    }
                }
                "uid" => {
                    let clean = v.trim();
                    if !clean.is_empty()
                        && clean.len() <= 128
                        && clean
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                    {
                        uid = Some(clean.to_owned());
                    }
                }
                _ => {}
            }
        }
    }
    doc.map(|d| (d, page, uid))
}

fn capture_doc_view_state(tab: &DocTab) -> crate::settings::DocViewState {
    let mut loc = tab.current_locator.clone().unwrap_or_else(|| {
        let mut l = ContentLocator::from_page_y(tab.current_page, tab.last_flow_anchor.1);
        l.scroll_y = if tab.reading_mode {
            tab.reading_scroll_y
        } else {
            tab.last_scroll_offset.y
        };
        l
    });
    if !tab.reading_mode {
        loc.scroll_y = tab.last_scroll_offset.y;
        loc.page = tab.current_page;
    }
    crate::settings::DocViewState {
        page: tab.current_page,
        total_pages: tab.page_count(),
        scroll_y: if tab.reading_mode {
            tab.reading_scroll_y
        } else {
            tab.last_scroll_offset.y
        },
        zoom: tab.zoom,
        fit_mode: match tab.fit_mode {
            FitMode::FitWidth => SavedFitMode::FitWidth,
            FitMode::FitPage => SavedFitMode::FitPage,
            FitMode::Custom => SavedFitMode::Custom,
        },
        layout_mode: tab.layout_mode,
        crop_margins: tab.crop_margins,
        rotation_quarters: tab.rotation_quarters,
        reading_mode: tab.reading_mode,
        paper_tone: tab.paper_tone_override,
        status: crate::settings::ReadingStatus::None,
        locator: Some(loc),
    }
}

