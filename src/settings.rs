use crate::annotations::AnnoColor;
use crate::i18n::{strings, AppLanguage, ResolvedLang};
use crate::icons::Icon;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Application chrome / UI theme (independent from PDF paper tone by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppTheme {
    Light,
    Dark,
}

#[allow(dead_code)]
impl AppTheme {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];
}

/// Optional reading filter applied to PDF pages only (independent from AppTheme).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperTone {
    PureWhite,
    WarmPaper,
    SoftGray,
    NightInvert,
}

impl PaperTone {
    pub const ALL: [Self; 4] = [
        Self::PureWhite,
        Self::WarmPaper,
        Self::SoftGray,
        Self::NightInvert,
    ];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self {
            Self::PureWhite => t.tone_pure_white,
            Self::WarmPaper => t.tone_warm,
            Self::SoftGray => t.tone_soft_gray,
            Self::NightInvert => t.tone_night,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefaultFit {
    FitWidth,
    FitPage,
    ActualSize,
}

#[allow(dead_code)]
impl DefaultFit {
    pub const ALL: [Self; 3] = [Self::FitWidth, Self::FitPage, Self::ActualSize];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageLayoutMode {
    SingleContinuous,
    TwoPageSpread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageGapPreset {
    Compact,
    Comfortable,
    Airy,
}

impl PageGapPreset {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Comfortable, Self::Airy];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self {
            Self::Compact => t.gap_compact,
            Self::Comfortable => t.gap_comfortable,
            Self::Airy => t.gap_airy,
        }
    }

    pub fn pixels(self) -> f32 {
        match self {
            Self::Compact => 12.0,
            Self::Comfortable => 22.0,
            Self::Airy => 34.0,
        }
    }
}

/// Paper shape & binding for right-margin sticky notes (5 deduplicated styles; BinderHoles has punched holes only, no wires).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotePaperStyle {
    #[default]
    Flat,
    FoldedCorner,
    BinderHoles,
    TornEdge,
    Stacked,
}

impl NotePaperStyle {
    pub const ALL: [Self; 5] = [
        Self::Flat,
        Self::FoldedCorner,
        Self::BinderHoles,
        Self::TornEdge,
        Self::Stacked,
    ];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let is_en = lang == ResolvedLang::EnUs;
        match self {
            Self::Flat => if is_en { "Flat Washi" } else { "纯平素纸" },
            Self::FoldedCorner => if is_en { "Folded Corner" } else { "右下折角" },
            Self::BinderHoles => if is_en { "Binder Holes" } else { "侧活页孔" },
            Self::TornEdge => if is_en { "Torn Edge" } else { "手撕毛边" },
            Self::Stacked => if is_en { "Stacked Sheets" } else { "双层叠纸" },
        }
    }
}

/// Inner stationery print pattern for margin sticky notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotePatternStyle {
    #[default]
    Blank,
    Grid,
    Dots,
    Ruled,
    DashedFrame,
    TopPerforated,
    Linen,
}

impl NotePatternStyle {
    pub const ALL: [Self; 7] = [
        Self::Blank,
        Self::Grid,
        Self::Dots,
        Self::Ruled,
        Self::DashedFrame,
        Self::TopPerforated,
        Self::Linen,
    ];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let is_en = lang == ResolvedLang::EnUs;
        match self {
            Self::Blank => if is_en { "Plain" } else { "素纸无纹" },
            Self::Grid => if is_en { "Fine Grid" } else { "淡方格" },
            Self::Dots => if is_en { "Dot Matrix" } else { "细腻点阵" },
            Self::Ruled => if is_en { "Ruled Lines" } else { "横线信笺" },
            Self::DashedFrame => if is_en { "Stitched Dashed" } else { "虚线缝边" },
            Self::TopPerforated => if is_en { "Top Tear Line" } else { "顶部虚线撕口" },
            Self::Linen => if is_en { "Linen Texture" } else { "棉麻微纹" },
        }
    }
}

/// Tactile physical fastener attached to margin sticky notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteFastenerStyle {
    #[default]
    None,
    CornerTape,
    TopTape,
    Staple,
    SidePaperclip,
    Pushpin,
}

impl NoteFastenerStyle {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::CornerTape,
        Self::TopTape,
        Self::Staple,
        Self::SidePaperclip,
        Self::Pushpin,
    ];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let is_en = lang == ResolvedLang::EnUs;
        match self {
            Self::None => if is_en { "None" } else { "无" },
            Self::CornerTape => if is_en { "Corner Washi Tape" } else { "角贴斜纹胶带" },
            Self::TopTape => if is_en { "Top Washi Tape" } else { "顶部胶带" },
            Self::Staple => if is_en { "Angled Metal Staple" } else { "金属斜书钉" },
            Self::SidePaperclip => if is_en { "Side Paperclip" } else { "侧夹回形针" },
            Self::Pushpin => if is_en { "Enamel Pushpin" } else { "釉面珠针" },
        }
    }
}

/// Subtle corner embellishment for margin sticky notes (auto-avoids FoldedCorner).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteEmbellishmentStyle {
    #[default]
    None,
    Badge,
    Stamp,
}

impl NoteEmbellishmentStyle {
    pub const ALL: [Self; 3] = [Self::None, Self::Badge, Self::Stamp];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let is_en = lang == ResolvedLang::EnUs;
        match self {
            Self::None => if is_en { "None" } else { "无" },
            Self::Badge => if is_en { "Soft Micro-Badge" } else { "柔色微徽" },
            Self::Stamp => if is_en { "Journal Stamp" } else { "手帐印章" },
        }
    }
}

/// Freely combinable 4-dimension sticky-note appearance configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarginNoteStyle {
    pub paper: NotePaperStyle,
    pub pattern: NotePatternStyle,
    pub fastener: NoteFastenerStyle,
    pub embellishment: NoteEmbellishmentStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginNotePreset {
    QuietWashi,
    FoldedMinimal,
    WashiGrid,
    StitchedBadge,
    DotStapleStamp,
    BinderRuled,
    StackedClip,
    TornLinen,
}

impl MarginNotePreset {
    pub const ALL: [Self; 8] = [
        Self::QuietWashi,
        Self::FoldedMinimal,
        Self::WashiGrid,
        Self::StitchedBadge,
        Self::DotStapleStamp,
        Self::BinderRuled,
        Self::StackedClip,
        Self::TornLinen,
    ];

    pub fn style(self) -> MarginNoteStyle {
        match self {
            Self::QuietWashi => MarginNoteStyle {
                paper: NotePaperStyle::Flat,
                pattern: NotePatternStyle::Blank,
                fastener: NoteFastenerStyle::None,
                embellishment: NoteEmbellishmentStyle::None,
            },
            Self::FoldedMinimal => MarginNoteStyle {
                paper: NotePaperStyle::FoldedCorner,
                pattern: NotePatternStyle::Blank,
                fastener: NoteFastenerStyle::None,
                embellishment: NoteEmbellishmentStyle::None,
            },
            Self::WashiGrid => MarginNoteStyle {
                paper: NotePaperStyle::Flat,
                pattern: NotePatternStyle::Grid,
                fastener: NoteFastenerStyle::CornerTape,
                embellishment: NoteEmbellishmentStyle::None,
            },
            Self::StitchedBadge => MarginNoteStyle {
                paper: NotePaperStyle::Flat,
                pattern: NotePatternStyle::DashedFrame,
                fastener: NoteFastenerStyle::None,
                embellishment: NoteEmbellishmentStyle::Badge,
            },
            Self::DotStapleStamp => MarginNoteStyle {
                paper: NotePaperStyle::Flat,
                pattern: NotePatternStyle::Dots,
                fastener: NoteFastenerStyle::Staple,
                embellishment: NoteEmbellishmentStyle::Stamp,
            },
            Self::BinderRuled => MarginNoteStyle {
                paper: NotePaperStyle::BinderHoles,
                pattern: NotePatternStyle::Ruled,
                fastener: NoteFastenerStyle::None,
                embellishment: NoteEmbellishmentStyle::None,
            },
            Self::StackedClip => MarginNoteStyle {
                paper: NotePaperStyle::Stacked,
                pattern: NotePatternStyle::Dots,
                fastener: NoteFastenerStyle::SidePaperclip,
                embellishment: NoteEmbellishmentStyle::None,
            },
            Self::TornLinen => MarginNoteStyle {
                paper: NotePaperStyle::TornEdge,
                pattern: NotePatternStyle::Linen,
                fastener: NoteFastenerStyle::TopTape,
                embellishment: NoteEmbellishmentStyle::Badge,
            },
        }
    }

    pub fn match_style(style: MarginNoteStyle) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.style() == style)
    }

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let is_en = lang == ResolvedLang::EnUs;
        match self {
            Self::QuietWashi => if is_en { "Quiet Washi (Minimal)" } else { "静谧和纸（极简）" },
            Self::FoldedMinimal => if is_en { "Folded Corner" } else { "折角素签" },
            Self::WashiGrid => if is_en { "Washi Tape · Grid" } else { "和纸胶带 · 方格" },
            Self::StitchedBadge => if is_en { "Stitched · Badge" } else { "虚线缝边 · 微徽" },
            Self::DotStapleStamp => if is_en { "Dots · Staple · Stamp" } else { "点阵书钉 · 印章" },
            Self::BinderRuled => if is_en { "Binder · Ruled" } else { "活页信笺 · 横线" },
            Self::StackedClip => if is_en { "Stacked · Paperclip" } else { "叠纸点阵 · 回形针" },
            Self::TornLinen => if is_en { "Torn Linen · Tape" } else { "手撕棉麻 · 胶带" },
        }
    }

    pub fn short_label_for(self, lang: ResolvedLang) -> &'static str {
        let is_en = lang == ResolvedLang::EnUs;
        match self {
            Self::QuietWashi => if is_en { "Quiet Washi" } else { "静谧和纸" },
            Self::FoldedMinimal => if is_en { "Folded Corner" } else { "折角素签" },
            Self::WashiGrid => if is_en { "Tape · Grid" } else { "胶带 · 方格" },
            Self::StitchedBadge => if is_en { "Stitched" } else { "缝边 · 微徽" },
            Self::DotStapleStamp => if is_en { "Dots · Staple" } else { "点阵 · 书钉" },
            Self::BinderRuled => if is_en { "Binder · Ruled" } else { "活页 · 横线" },
            Self::StackedClip => if is_en { "Stacked · Clip" } else { "叠纸 · 夹针" },
            Self::TornLinen => if is_en { "Torn · Linen" } else { "手撕 · 棉麻" },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CollectionIcon {
    #[default]
    Folder,
    Book,
    Paper,
    Star,
    Flask,
    Code,
    Globe,
    Briefcase,
    Archive,
    Tag,
}

impl CollectionIcon {
    #[allow(dead_code)]
    pub const ALL: [Self; 10] = [
        Self::Folder,
        Self::Book,
        Self::Paper,
        Self::Star,
        Self::Flask,
        Self::Code,
        Self::Globe,
        Self::Briefcase,
        Self::Archive,
        Self::Tag,
    ];

    pub fn to_catalog_key(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Book => "book",
            Self::Paper => "paper",
            Self::Star => "star",
            Self::Flask => "flask",
            Self::Code => "code",
            Self::Globe => "earth",
            Self::Briefcase => "case",
            Self::Archive => "box",
            Self::Tag => "tag",
        }
    }

    #[allow(dead_code)]
    pub fn to_icon(self) -> Icon {
        match self {
            Self::Folder => Icon::ColFolder,
            Self::Book => Icon::ColBook,
            Self::Paper => Icon::ColPaper,
            Self::Star => Icon::ColStar,
            Self::Flask => Icon::ColFlask,
            Self::Code => Icon::ColCode,
            Self::Globe => Icon::ColGlobe,
            Self::Briefcase => Icon::ColBriefcase,
            Self::Archive => Icon::ColArchive,
            Self::Tag => Icon::ColTag,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: CollectionIcon,
    #[serde(default)]
    pub icon_color: Option<AnnoColor>,
    /// Stable category key, including symbols retired from the picker.
    #[serde(default)]
    pub icon_key: String,
    /// Extended paint token ("0".."39" palette index or "#RRGGBB").
    #[serde(default)]
    pub paint: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Portable document IDs of collection members (used for cross-machine backup/restore without private paths).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_doc_ids: Vec<String>,
}

impl PdfCollection {
    pub fn resolved_icon_key(&self) -> &str {
        if !self.icon_key.is_empty() {
            &self.icon_key
        } else {
            self.icon.to_catalog_key()
        }
    }

    pub fn resolved_paint(&self) -> String {
        if !self.paint.is_empty() {
            return self.paint.clone();
        }
        match self.icon_color {
            None => "0".into(),
            Some(AnnoColor::Sky) => "6".into(),
            Some(AnnoColor::Sage) => "4".into(),
            Some(AnnoColor::Amber) => "3".into(),
            Some(AnnoColor::Rose) => "1".into(),
            Some(AnnoColor::Lavender) => "7".into(),
        }
    }

    pub fn resolved_color(&self, is_dark: bool) -> eframe::egui::Color32 {
        crate::category_catalog::resolve_icon_paint(&self.resolved_paint(), is_dark)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedFitMode {
    #[default]
    FitWidth,
    FitPage,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadingLayout {
    /// Desktop wide viewports (>= 960px) automatically use a Two-Column Book Spread;
    /// narrower windows gracefully adapt to Single-Column continuous flow.
    #[default]
    Auto,
    Single,
    TwoColumn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadingNoteDisplay {
    /// Highlights appear inline; clicking an annotated passage opens a clean floating inspector.
    #[default]
    ClickPopup,
    /// Companion notes & highlights display together in a calm right-hand margin column.
    RightMargin,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadingStatus {
    #[default]
    None,
    ToRead,
    Reading,
    Finished,
}

impl ReadingStatus {
    #[allow(dead_code)]
    pub const ALL: [Self; 4] = [Self::None, Self::ToRead, Self::Reading, Self::Finished];

    pub fn label_for(self, lang: ResolvedLang) -> &'static str {
        let en = lang == ResolvedLang::EnUs;
        match self {
            Self::None => if en { "Unset" } else { "未标记" },
            Self::ToRead => if en { "To Read" } else { "待读" },
            Self::Reading => if en { "Reading" } else { "在读" },
            Self::Finished => if en { "Finished" } else { "已读" },
        }
    }
}

/// Complete per-document reading context remembered across close & reopen.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DocViewState {
    pub page: usize,
    pub total_pages: usize,
    pub scroll_y: f32,
    pub zoom: f32,
    pub fit_mode: SavedFitMode,
    pub layout_mode: PageLayoutMode,
    pub crop_margins: bool,
    pub rotation_quarters: u8,
    pub reading_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_tone: Option<PaperTone>,
    pub status: ReadingStatus,
    /// Source-level exact reading position (sentence/paragraph/page/image) for P0-02 precision resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<crate::locator::ContentLocator>,
}

impl Default for DocViewState {
    fn default() -> Self {
        Self {
            page: 0,
            total_pages: 0,
            scroll_y: 0.0,
            zoom: 1.0,
            fit_mode: SavedFitMode::FitWidth,
            layout_mode: PageLayoutMode::SingleContinuous,
            crop_margins: false,
            rotation_quarters: 0,
            reading_mode: false,
            paper_tone: None,
            status: ReadingStatus::None,
            locator: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadingTypography {
    pub font_size: f32,
    pub line_height: f32,
    /// Paragraph spacing multiplier (`0.65` compact, `1.0` normal, `1.45` relaxed).
    pub paragraph_spacing: f32,
    pub column_width: f32,
    /// Outer page margin scale (`0.65` narrow, `1.0` normal, `1.4` generous).
    pub page_margin: f32,
    /// Optional 2-em editorial first-line paragraph indent (great for Chinese books & TXT).
    pub first_line_indent: bool,
    pub serif: bool,
    /// Named reading font id (`"sans"`, `"serif"`, `"wenkai"`, `"kaiti"`, `"fangsong"`, `"source_serif"`).
    pub font_family: String,
    pub layout: ReadingLayout,
    pub note_display: ReadingNoteDisplay,
}

impl Default for ReadingTypography {
    fn default() -> Self {
        Self {
            font_size: 18.0,
            line_height: 1.78,
            paragraph_spacing: 1.0,
            column_width: 680.0,
            page_margin: 1.0,
            first_line_indent: false,
            serif: false,
            font_family: "sans".into(),
            layout: ReadingLayout::Auto,
            note_display: ReadingNoteDisplay::ClickPopup,
        }
    }
}

impl ReadingTypography {
    pub fn resolved_font_family(&self) -> &str {
        if !self.font_family.is_empty() && self.font_family != "sans" {
            &self.font_family
        } else if self.serif {
            "serif"
        } else {
            "sans"
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSessionTab {
    pub path: PathBuf,
    pub page: usize,
    pub zoom: f32,
    pub fit_mode: SavedFitMode,
    pub scroll_y: f32,
    pub layout_mode: PageLayoutMode,
    pub crop_margins: bool,
    pub rotation_quarters: u8,
    pub reading_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<crate::locator::ContentLocator>,
}

impl Default for SavedSessionTab {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            page: 0,
            zoom: 1.0,
            fit_mode: SavedFitMode::FitWidth,
            scroll_y: 0.0,
            layout_mode: PageLayoutMode::SingleContinuous,
            crop_margins: false,
            rotation_quarters: 0,
            reading_mode: false,
            locator: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSession {
    pub tabs: Vec<SavedSessionTab>,
    pub active_tab: usize,
    pub split_tab: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSignature {
    pub id: String,
    pub name: String,
    /// Normalized strokes inside `[0.0..1.0] x [0.0..1.0]` bounding box.
    #[serde(default)]
    pub strokes: Vec<Vec<[f32; 2]>>,
    /// RGB ink color (e.g. `[20, 20, 20]` black, `[24, 58, 122]` blue, `[178, 42, 42]` seal red).
    #[serde(default = "default_sig_ink")]
    pub ink_rgb: [u8; 3],
    /// Width / height aspect ratio of the signature pad or imported image.
    #[serde(default = "default_sig_aspect")]
    pub aspect: f32,
    /// Optional transparent PNG filename stored in `%APPDATA%\TocoReader\note_assets\`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_asset: Option<String>,
}

fn default_sig_ink() -> [u8; 3] {
    [20, 20, 20]
}

fn default_sig_aspect() -> f32 {
    2.6
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: AppLanguage,
    pub app_theme: AppTheme,
    pub paper_tone: PaperTone,
    pub page_follows_theme: bool,
    pub theme_sync_prompted: bool,
    pub reduce_motion: bool,
    pub default_fit: DefaultFit,
    pub default_layout: PageLayoutMode,
    pub cover_page_alone: bool,
    pub smart_copy_text: bool,
    pub auto_reload_modified: bool,
    pub page_gap: PageGapPreset,
    pub wheel_zoom_speed: f32,
    pub remember_last_page: bool,
    pub restore_last_session: bool,
    pub default_anno_color: AnnoColor,
    pub default_stroke_width: f32,
    pub margin_note_style: MarginNoteStyle,
    pub auto_save_annotations: bool,
    pub show_selection_popover: bool,
    pub selection_lookup_label: String,
    pub selection_lookup_url: String,
    pub open_sidebar_by_default: bool,
    pub recent_files: Vec<PathBuf>,
    pub last_pages: HashMap<String, usize>,
    /// LRU recency order for `last_pages` (oldest first) so cap eviction never wipes all history.
    pub last_pages_order: Vec<String>,
    pub last_session: Option<SavedSession>,
    pub collections: Vec<PdfCollection>,
    pub pinned_files: Vec<PathBuf>,
    pub library_default_files: Vec<PathBuf>,
    pub file_aliases: HashMap<String, String>,
    pub saved_signatures: Vec<SavedSignature>,
    /// DPAPI-encrypted (Windows) or locally stored remembered PDF passwords keyed by normalized file path.
    pub saved_passwords: HashMap<String, String>,
    /// Automatically check GitHub Releases for new versions in the background on startup.
    pub auto_check_updates: bool,
    /// Optional release version string explicitly skipped by the user (e.g. `"0.2.0"`).
    pub skipped_update_version: Option<String>,
    /// Unified typography settings for Reading Mode (EPUB, Markdown, TXT, and PDF Reading Mode).
    pub reading_typography: ReadingTypography,
    /// Optional separate paper tone for reflowable books (EPUB/MD/TXT) vs PDFs when desired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_paper_tone: Option<PaperTone>,
    /// Per-document remembered reading state (page, scroll, zoom, layout, reading mode, status).
    pub doc_states: HashMap<String, DocViewState>,
    pub doc_states_order: Vec<String>,
    /// Automatically glide top tab bar & toolbar away when actively reading, and reveal on top-edge hover.
    pub auto_immersive: bool,
    /// Split pane width ratio (`0.25..=0.75`, draggable divider).
    pub split_ratio: f32,
    /// Per-file manual text encoding overrides (`canonical_path_key -> encoding_key`) for MD/TXT (Q19).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub text_encodings: HashMap<String, String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: AppLanguage::FollowSystem,
            app_theme: AppTheme::Light,
            paper_tone: PaperTone::PureWhite,
            page_follows_theme: false,
            theme_sync_prompted: false,
            reduce_motion: false,
            default_fit: DefaultFit::FitWidth,
            default_layout: PageLayoutMode::SingleContinuous,
            cover_page_alone: true,
            smart_copy_text: true,
            auto_reload_modified: true,
            page_gap: PageGapPreset::Comfortable,
            wheel_zoom_speed: 1.45,
            remember_last_page: true,
            restore_last_session: true,
            default_anno_color: AnnoColor::Amber,
            default_stroke_width: 2.0,
            margin_note_style: MarginNoteStyle::default(),
            auto_save_annotations: true,
            show_selection_popover: true,
            selection_lookup_label: String::new(),
            selection_lookup_url: String::new(),
            open_sidebar_by_default: false,
            recent_files: Vec::new(),
            last_pages: HashMap::new(),
            last_pages_order: Vec::new(),
            last_session: None,
            collections: Vec::new(),
            pinned_files: Vec::new(),
            library_default_files: Vec::new(),
            file_aliases: HashMap::new(),
            saved_signatures: Vec::new(),
            saved_passwords: HashMap::new(),
            auto_check_updates: true,
            skipped_update_version: None,
            reading_typography: ReadingTypography::default(),
            book_paper_tone: None,
            doc_states: HashMap::new(),
            doc_states_order: Vec::new(),
            auto_immersive: true,
            split_ratio: 0.48,
            text_encodings: HashMap::new(),
        }
    }
}

impl AppSettings {
    pub fn encoding_for_path(&self, path: &Path) -> crate::flow_doc::markdown::TextEncodingChoice {
        let key = crate::persistence::canonical_path_key(path);
        self.text_encodings
            .get(&key)
            .map(|k| crate::flow_doc::markdown::TextEncodingChoice::from_key(k))
            .unwrap_or_default()
    }

    pub fn set_encoding_for_path(
        &mut self,
        path: &Path,
        choice: crate::flow_doc::markdown::TextEncodingChoice,
    ) {
        let key = crate::persistence::canonical_path_key(path);
        if choice == crate::flow_doc::markdown::TextEncodingChoice::Auto {
            self.text_encodings.remove(&key);
        } else {
            self.text_encodings.insert(key, choice.key().to_owned());
        }
        self.save();
    }

    pub fn config_path() -> Option<PathBuf> {
        Some(crate::paths::settings_file())
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(mut parsed) = serde_json::from_str::<Self>(text.trim_start_matches('\u{feff}'))
        {
            // Keep paths in library/collections/recent/session intact even if an external drive or
            // cloud folder is temporarily offline; UI marks missing files softly instead of erasing them.
            if let Some(sess) = &mut parsed.last_session {
                if sess.tabs.is_empty() {
                    parsed.last_session = None;
                } else {
                    sess.active_tab = sess.active_tab.min(sess.tabs.len() - 1);
                    if let Some(sp) = sess.split_tab
                        && sp >= sess.tabs.len()
                    {
                        sess.split_tab = None;
                    }
                }
            }
            if parsed.last_pages_order.is_empty() && !parsed.last_pages.is_empty() {
                parsed.last_pages_order = parsed.last_pages.keys().cloned().collect();
            }
            parsed.wheel_zoom_speed = parsed.wheel_zoom_speed.clamp(0.5, 2.0);
            parsed.default_stroke_width = parsed.default_stroke_width.clamp(1.0, 4.0);
            return parsed;
        }
        Self::default()
    }

    pub fn save(&self) {
        #[cfg(test)]
        {
            // Never touch the user's real AppData settings.json during unit tests!
            let _ = self;
            return;
        }
        #[cfg(not(test))]
        {
            let Some(path) = Self::config_path() else {
                return;
            };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = crate::persistence::write_atomic_verified(&path, json.as_bytes());
            }
        }
    }

    pub fn record_recent(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(50);
        self.save();
    }

    pub fn remove_recent(&mut self, path: &PathBuf) {
        self.recent_files.retain(|p| p != path);
        self.save();
    }

    pub fn remember_doc_state(&mut self, path: &Path, mut state: DocViewState) {
        const MAX_DOC_STATES: usize = 500;
        let key = path.to_string_lossy().to_string();
        // Preserve existing manual reading status unless auto-promoted from None
        if state.status == ReadingStatus::None
            && let Some(prev) = self.doc_states.get(&key)
            && prev.status != ReadingStatus::None
        {
            state.status = prev.status;
        }
        // Auto-promote to Reading / Finished when user actually progresses through the document
        if state.status == ReadingStatus::None && state.total_pages > 1 && state.page > 0 {
            state.status = if state.page + 1 >= state.total_pages {
                ReadingStatus::Finished
            } else {
                ReadingStatus::Reading
            };
        }
        if !self.remember_last_page {
            // Keep visual prefs (zoom, layout, paper tone, status) while respecting user privacy/setting
            // to NOT remember reading position or quote excerpts!
            state.page = 0;
            state.scroll_y = 0.0;
            state.locator = None;
        } else {
            self.remember_page(path, state.page);
        }
        self.doc_states_order.retain(|k| k != &key);
        self.doc_states_order.push(key.clone());
        self.doc_states.insert(key, state);
        while self.doc_states_order.len() > MAX_DOC_STATES {
            let oldest = self.doc_states_order.remove(0);
            self.doc_states.remove(&oldest);
        }
    }

    pub fn get_doc_state(&self, path: &Path) -> Option<&DocViewState> {
        let key = path.to_string_lossy().to_string();
        self.doc_states.get(&key)
    }

    pub fn set_doc_status(&mut self, path: &Path, status: ReadingStatus) {
        let key = path.to_string_lossy().to_string();
        let entry = self.doc_states.entry(key.clone()).or_default();
        entry.status = status;
        self.doc_states_order.retain(|k| k != &key);
        self.doc_states_order.push(key);
        self.save();
    }

    pub fn remember_page(&mut self, path: &Path, page: usize) {
        if !self.remember_last_page {
            return;
        }
        const MAX_REMEMBERED_PAGES: usize = 200;
        let key = path.to_string_lossy().to_string();
        self.last_pages_order.retain(|k| k != &key);
        self.last_pages_order.push(key.clone());
        self.last_pages.insert(key, page);
        while self.last_pages_order.len() > MAX_REMEMBERED_PAGES {
            let oldest = self.last_pages_order.remove(0);
            self.last_pages.remove(&oldest);
        }
    }

    pub fn get_remembered_page(&self, path: &Path) -> Option<usize> {
        if !self.remember_last_page {
            return None;
        }
        let key = path.to_string_lossy().to_string();
        self.last_pages.get(&key).copied()
    }

    pub fn add_collection_v2(
        &mut self,
        name: String,
        icon_key: String,
        paint: String,
    ) -> String {
        let mut n = self.collections.len() + 1;
        let mut id = format!("col_{n}");
        while self.collections.iter().any(|c| c.id == id) {
            n += 1;
            id = format!("col_{n}");
        }
        let clean = name.trim();
        self.collections.push(PdfCollection {
            id: id.clone(),
            name: if clean.is_empty() {
                "Untitled".into()
            } else {
                clean.to_owned()
            },
            icon: CollectionIcon::Folder,
            icon_color: None,
            icon_key: if icon_key.is_empty() {
                "folder".into()
            } else {
                icon_key
            },
            paint: if paint.is_empty() { "6".into() } else { paint },
            pinned: false,
            files: Vec::new(),
            member_doc_ids: Vec::new(),
        });
        self.save();
        id
    }

    pub fn update_collection_v2(
        &mut self,
        id: &str,
        name: String,
        icon_key: String,
        paint: String,
    ) {
        let clean = name.trim();
        if let Some(c) = self.collections.iter_mut().find(|c| c.id == id) {
            if !clean.is_empty() {
                c.name = clean.to_owned();
            }
            c.icon_key = icon_key;
            c.paint = paint;
            self.save();
        }
    }

    #[allow(dead_code)]
    pub fn add_collection(&mut self, name: String) -> String {
        self.add_collection_v2(name, "folder".into(), "6".into())
    }

    #[allow(dead_code)]
    pub fn set_collection_icon_key(&mut self, id: &str, icon_key: String) {
        if let Some(c) = self.collections.iter_mut().find(|c| c.id == id) {
            c.icon_key = icon_key;
            self.save();
        }
    }

    #[allow(dead_code)]
    pub fn set_collection_paint(&mut self, id: &str, paint: String) {
        if let Some(c) = self.collections.iter_mut().find(|c| c.id == id) {
            c.paint = paint;
            self.save();
        }
    }

    #[allow(dead_code)]
    pub fn rename_collection(&mut self, id: &str, name: String) {
        let t = name.trim();
        if t.is_empty() {
            return;
        }
        if let Some(c) = self.collections.iter_mut().find(|c| c.id == id) {
            c.name = t.to_owned();
            self.save();
        }
    }

    pub fn toggle_pin_collection(&mut self, id: &str) {
        if let Some(c) = self.collections.iter_mut().find(|c| c.id == id) {
            c.pinned = !c.pinned;
            self.save();
        }
    }

    pub fn remove_collection(&mut self, id: &str) {
        let mut orphaned = Vec::new();
        if let Some(pos) = self.collections.iter().position(|c| c.id == id) {
            let removed = self.collections.remove(pos);
            orphaned = removed.files;
        }
        // Return orphaned files cleanly to default uncategorized area
        for p in orphaned {
            if !self.pinned_files.contains(&p) && !self.library_default_files.contains(&p) {
                self.library_default_files.push(p);
            }
        }
        self.save();
    }

    /// Ensure an opened PDF is tracked in the library (either kept in its existing collection/pinned slot,
    /// or placed cleanly in the default uncategorized area — NEVER dumped into a collection folder).
    pub fn ensure_in_library(&mut self, path: PathBuf) {
        let in_col = self.collections.iter().any(|c| c.files.contains(&path));
        if in_col {
            self.library_default_files.retain(|p| p != &path);
            return;
        }
        if !self.pinned_files.contains(&path) {
            self.library_default_files.retain(|p| p != &path);
            self.library_default_files.insert(0, path);
            self.save();
        }
    }

    pub fn assign_file_to_collection(&mut self, path: PathBuf, col_id: Option<&str>) {
        for c in &mut self.collections {
            c.files.retain(|p| p != &path);
        }
        if let Some(cid) = col_id
            && let Some(c) = self.collections.iter_mut().find(|c| c.id == cid)
        {
            c.files.insert(0, path.clone());
            self.library_default_files.retain(|p| p != &path);
        } else if !self.pinned_files.contains(&path) {
            self.library_default_files.retain(|p| p != &path);
            self.library_default_files.insert(0, path);
        }
        self.save();
    }

    pub fn is_file_pinned(&self, path: &Path) -> bool {
        self.pinned_files.iter().any(|p| p == path)
    }

    pub fn toggle_pin_file(&mut self, path: PathBuf) -> bool {
        if let Some(pos) = self.pinned_files.iter().position(|p| p == &path) {
            self.pinned_files.remove(pos);
            let in_col = self.collections.iter().any(|c| c.files.contains(&path));
            if !in_col && !self.library_default_files.contains(&path) {
                self.library_default_files.insert(0, path);
            }
            self.save();
            false
        } else {
            self.pinned_files.insert(0, path.clone());
            self.library_default_files.retain(|p| p != &path);
            self.save();
            true
        }
    }

    pub fn set_file_alias(&mut self, path: &Path, alias: String) {
        let key = path.to_string_lossy().to_string();
        let trimmed = alias.trim();
        if trimmed.is_empty() {
            self.file_aliases.remove(&key);
        } else {
            self.file_aliases.insert(key, trimmed.to_owned());
        }
        self.save();
    }

    pub fn display_label_for_path(&self, path: &Path) -> String {
        let key = path.to_string_lossy().to_string();
        if let Some(alias) = self.file_aliases.get(&key)
            && !alias.trim().is_empty()
        {
            return alias.clone();
        }
        path.file_stem()
            .or_else(|| path.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(key)
    }

    pub fn all_known_file_paths(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for p in self
            .pinned_files
            .iter()
            .chain(self.library_default_files.iter())
            .chain(self.collections.iter().flat_map(|c| c.files.iter()))
            .chain(self.recent_files.iter())
        {
            if seen.insert(p.clone()) {
                out.push(p.clone());
            }
        }
        out
    }

    pub fn collection_for_path(&self, path: &Path) -> Option<&PdfCollection> {
        self.collections
            .iter()
            .find(|c| c.files.iter().any(|p| p == path))
    }

    pub fn remove_from_library(&mut self, path: &Path) {
        self.pinned_files.retain(|p| p != path);
        self.library_default_files.retain(|p| p != path);
        for c in &mut self.collections {
            c.files.retain(|p| p != path);
        }
        self.save();
    }

    fn normalize_password_key(path: &Path) -> String {
        let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let s = canon.to_string_lossy();
        #[cfg(target_os = "windows")]
        {
            s.trim_start_matches(r"\\?\").to_lowercase()
        }
        #[cfg(not(target_os = "windows"))]
        {
            s.into_owned()
        }
    }

    pub fn saved_password_for(&self, path: &Path) -> Option<String> {
        let key = Self::normalize_password_key(path);
        if let Some(enc) = self.saved_passwords.get(&key) {
            return crate::sys_integration::unprotect_secret(enc);
        }
        let raw_key = path.to_string_lossy().to_lowercase();
        self.saved_passwords
            .get(&raw_key)
            .and_then(|enc| crate::sys_integration::unprotect_secret(enc))
    }

    pub fn remember_password(&mut self, path: &Path, password: &str) {
        if password.is_empty() {
            return;
        }
        if let Some(enc) = crate::sys_integration::protect_secret(password) {
            let key = Self::normalize_password_key(path);
            self.saved_passwords.insert(key, enc);
            self.save();
        }
    }

    pub fn forget_password(&mut self, path: &Path) -> bool {
        let key = Self::normalize_password_key(path);
        let raw_key = path.to_string_lossy().to_lowercase();
        let removed = self.saved_passwords.remove(&key).is_some()
            | self.saved_passwords.remove(&raw_key).is_some();
        if removed {
            self.save();
        }
        removed
    }

    pub fn clear_saved_passwords(&mut self) -> usize {
        let n = self.saved_passwords.len();
        if n > 0 {
            self.saved_passwords.clear();
            self.save();
        }
        n
    }
}
