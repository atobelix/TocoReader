//! Unified Editorial Book Reading Mode shared by EPUB, Markdown, Plain Text, and Lossless Hybrid PDF.
//!
//! Architecture:
//! - **Zero-Flash Cached Pagination**: `BookLayoutKey` depends strictly on geometry + typography + search,
//!   NEVER on `anno_rev`. Adding/editing annotations or typing notes paints live vector overlays
//!   (seamless highlight rects & understated dashed underlines) with zero re-layout or blank flash.
//! - **Exact `FlowSpan` Binding**: Every Reading Mode annotation binds to `(start_block, start_char,
//!   end_block, end_char)` — zero bleed into neighboring paragraphs, zero selection/highlight mismatch.
//! - **Calm Editorial Marginalia**: Right-hand notes share the book paper surface, align vertically
//!   with their passages, support bidirectional hover correspondence, and reveal controls ONLY on hover.
//! - **No Red Dots, Dashed Underlines for Notes**: General note annotations render as clean dashed
//!   underlines; explicit color highlights render as smooth seam-free rounded rects behind text.
//! - **Custom Fonts, Column Width, Footnote Previews & Local `.md` Navigation**.

use super::*;
use crate::annotations::FlowSpan;
use crate::flow_doc::{FlowBlock, FlowDocument, FlowLinkTarget, FlowRun};
use crate::formats::{decode_raster_image, prepare_page_image_for_canvas, DocumentKind};
use crate::settings::{ReadingLayout, ReadingNoteDisplay};
use crate::theme::{available_reading_fonts, reading_font_named};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

/// Exact character position inside `FlowDocument::blocks[block_idx]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FlowTextPos {
    pub block_idx: usize,
    pub char_idx: usize,
}

/// Active native character-level text selection in Reading Mode (supports multi-paragraph & cross-column).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ReadingSelection {
    pub anchor: FlowTextPos,
    pub head: FlowTextPos,
    pub dragging: bool,
    pub toolbar_anchor: Option<Pos2>,
    /// Exact screen bounding rect covering all selected lines (used for side-avoiding note placement).
    pub selection_rect: Option<Rect>,
    /// Pointer release position so the initial selection capsule tracks where the user's cursor stopped.
    pub release_pos: Option<Pos2>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadingTypoSubmenu {
    None,
    FontFamily,
    LineHeight,
    ParagraphSpacing,
    Margins,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ReadingDockPopover {
    Theme { anchor: Rect },
    Typography { anchor: Rect, submenu: ReadingTypoSubmenu },
}

impl ReadingSelection {
    pub(super) fn ordered(&self) -> (FlowTextPos, FlowTextPos) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

type LiveAnnoSpan = crate::annotation_resolver::ResolvedBlockSpan;

/// Visible text slice geometry recorded during layout for unified hit-testing, annotation overlays & selection.
#[derive(Clone)]
struct RenderedTextSlice {
    block_idx: usize,
    galley: Arc<egui::Galley>,
    galley_origin: Pos2,
    clip_rect: Rect,
    row_start: usize,
    row_end: usize,
    annos: Vec<LiveAnnoSpan>,
    has_link: bool,
}

/// Pagination cache key — intentionally EXCLUDES `anno_rev` AND `search_hash` so editing notes
/// or typing in `Ctrl+F` NEVER repaginates the book (0 repaginations per keystroke — P0-04)!
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct BookLayoutKey {
    flow_rev: u64,
    col_w_px: i32,
    col_h_px: i32,
    font_size_tenth: i32,
    line_height_pct: i32,
    para_spacing_pct: i32,
    first_line_indent: bool,
    font_family_hash: u64,
    tone: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextSliceKind {
    Heading,
    Paragraph,
    Quote,
    ListItem,
}

#[derive(Clone)]
enum BookSlice {
    TextRows {
        block_idx: usize,
        kind: TextSliceKind,
        galley: Arc<egui::Galley>,
        row_start: usize,
        row_end: usize,
        y_offset: f32,
        height: f32,
        top_space: f32,
        indent: f32,
        prefix: Option<String>,
    },
    Atomic {
        block_idx: usize,
        height: f32,
    },
}

impl BookSlice {
    fn block_idx(&self) -> usize {
        match self {
            Self::TextRows { block_idx, .. } | Self::Atomic { block_idx, .. } => *block_idx,
        }
    }
}

#[derive(Clone, Default)]
struct BookColumn {
    slices: Vec<BookSlice>,
    first_page: usize,
    last_page: usize,
    first_y_norm: f32,
    first_block: usize,
}

#[derive(Clone)]
pub(super) struct CachedBookLayout {
    key: BookLayoutKey,
    columns: Vec<BookColumn>,
}

impl CachedBookLayout {
    pub(super) fn spread_count(&self) -> usize {
        self.columns.len().div_ceil(2).max(1)
    }
}

/// Measured per-block height cache for Single-Column continuous Reading Mode (P0-04 virtualization).
/// Offscreen blocks with a cached height allocate an O(1) spacer without running `layout_job`!
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SingleColCacheKey {
    flow_rev: u64,
    col_w_px: i32,
    font_size_tenth: i32,
    line_height_pct: i32,
    para_spacing_pct: i32,
    first_line_indent: bool,
    font_family_hash: u64,
}

#[derive(Clone)]
pub(super) struct SingleColHeightCache {
    key: SingleColCacheKey,
    heights: Vec<Option<f32>>,
}

/// Resolved Reading Mode palette derived strictly from `PaperTone`.
/// All neutral themes (PureWhite, SoftGray, NightInvert) use strictly pure grayscale (`R == G == B`)
/// with zero blue tint, harmonizing seamlessly with `ThemePalette`'s neutral chrome.
#[derive(Clone, Copy)]
struct ReadingColors {
    paper_bg: Color32,
    spine_line: Color32,
    ink_primary: Color32,
    ink_secondary: Color32,
    ink_muted: Color32,
    code_bg: Color32,
    quote_bar: Color32,
    table_header_bg: Color32,
    divider: Color32,
    search_hl: Color32,
    dark_paper: bool,
}

impl ReadingColors {
    fn for_tone(tone: PaperTone, pal: &ThemePalette) -> Self {
        match tone {
            PaperTone::PureWhite => Self {
                paper_bg: Color32::from_gray(252),
                spine_line: Color32::from_black_alpha(16),
                ink_primary: Color32::from_gray(26),
                ink_secondary: Color32::from_gray(84),
                ink_muted: Color32::from_gray(138),
                code_bg: Color32::from_gray(244),
                quote_bar: Color32::from_gray(196),
                table_header_bg: Color32::from_gray(244),
                divider: Color32::from_black_alpha(16),
                search_hl: Color32::from_rgba_unmultiplied(255, 214, 64, 115),
                dark_paper: false,
            },
            PaperTone::WarmPaper => Self {
                paper_bg: Color32::from_rgb(248, 243, 231),
                spine_line: Color32::from_rgba_unmultiplied(110, 88, 56, 22),
                ink_primary: Color32::from_rgb(44, 35, 24),
                ink_secondary: Color32::from_rgb(102, 86, 66),
                ink_muted: Color32::from_rgb(148, 132, 110),
                code_bg: Color32::from_rgb(239, 231, 214),
                quote_bar: Color32::from_rgb(194, 178, 152),
                table_header_bg: Color32::from_rgb(240, 233, 218),
                divider: Color32::from_rgba_unmultiplied(92, 74, 48, 22),
                search_hl: Color32::from_rgba_unmultiplied(245, 198, 56, 120),
                dark_paper: false,
            },
            PaperTone::SoftGray => Self {
                paper_bg: Color32::from_gray(238),
                spine_line: Color32::from_black_alpha(18),
                ink_primary: Color32::from_gray(30),
                ink_secondary: Color32::from_gray(86),
                ink_muted: Color32::from_gray(130),
                code_bg: Color32::from_gray(228),
                quote_bar: Color32::from_gray(178),
                table_header_bg: Color32::from_gray(230),
                divider: Color32::from_black_alpha(18),
                search_hl: Color32::from_rgba_unmultiplied(255, 214, 64, 110),
                dark_paper: false,
            },
            PaperTone::NightInvert => Self {
                // Deep pure neutral charcoal (#141414), subtly lifted above #0D0D0D canvas, zero blue cast!
                paper_bg: Color32::from_gray(20),
                spine_line: Color32::from_white_alpha(14),
                ink_primary: Color32::from_gray(222),
                ink_secondary: Color32::from_gray(158),
                ink_muted: Color32::from_gray(112),
                code_bg: Color32::from_gray(28),
                quote_bar: Color32::from_gray(74),
                table_header_bg: Color32::from_gray(26),
                divider: Color32::from_white_alpha(14),
                search_hl: with_alpha_factor(pal.brand_accent, 0.44),
                dark_paper: true,
            },
        }
    }
}

/// Single source of truth for paragraph gap in Two-Column pagination AND rendering (prevents bottom-line clipping!).
fn two_col_para_gap(typo: &crate::settings::ReadingTypography) -> f32 {
    (typo.font_size * 0.48 * typo.paragraph_spacing.clamp(0.6, 1.6)).clamp(5.0, 24.0)
}

#[derive(Clone, Copy)]
enum ReadingMarkupStyle {
    Highlight,
    Underline,
    DashedNote,
    Strikeout,
}

struct SelectionMarkupAction {
    page: usize,
    text: String,
    anchor_rect: NormRect,
    glyph_range: Option<(usize, usize)>,
    flow_span: FlowSpan,
    color: AnnoColor,
    style: ReadingMarkupStyle,
    open_note_editor: bool,
    passage_rect: Rect,
}

impl DocTab {
    /// Rebuild `self.flow_doc` for a PDF tab from whichever pages have been reflowed so far.
    pub(super) fn rebuild_pdf_flow_doc_if_dirty(&mut self) {
        if !self.pdf_flow_dirty {
            return;
        }
        let Some(meta) = self.meta.as_ref() else {
            return;
        };
        if meta.kind != DocumentKind::Pdf {
            self.pdf_flow_dirty = false;
            return;
        }
        let page_count = meta.page_sizes.len().max(1);
        let mut blocks = Vec::new();
        for pg in 0..page_count {
            if let Some(page_blocks) = self.pdf_reflow_pages.get(&pg) {
                blocks.extend(page_blocks.iter().cloned());
            } else {
                blocks.push(FlowBlock::PageMarker { page: pg });
            }
        }
        // Stitch sentences split across consecutive PDF page boundaries into continuous Word-like paragraphs!
        crate::flow_doc::pdf_reflow::merge_cross_page_paragraphs(&mut blocks);
        let mut doc = FlowDocument {
            title: meta.title.clone().or_else(|| Some(meta.display_name.clone())),
            author: meta.author.clone(),
            blocks,
            images: HashMap::new(),
            footnotes: HashMap::new(),
            outlines: meta.outlines.clone(),
            page_count,
            page_to_block: Vec::new(),
        };
        doc.rebuild_page_index();
        self.flow_doc = Some(Arc::new(doc));
        self.flow_doc_rev = self.flow_doc_rev.wrapping_add(1);
        self.annotation_resolver.invalidate();
        self.reading_layout_cache = None;
        self.single_col_heights = None;
        self.pdf_flow_dirty = false;
    }

    pub(super) fn invalidate_flow_slices(&mut self) {
        self.flow_textures.retain(|k, _| !k.starts_with("pdfslice:"));
        self.flow_slice_requested.clear();
    }
}

impl TocoReaderApp {
    /// Effective paper tone for the active tab (supports separate book tone or per-document override).
    pub(super) fn effective_paper_tone_for_tab(&self, tab: &DocTab) -> PaperTone {
        if let Some(t) = tab.paper_tone_override {
            return t;
        }
        if tab
            .meta
            .as_ref()
            .is_some_and(|m| m.kind.is_flow_native())
            && let Some(bt) = self.settings.book_paper_tone
        {
            return bt;
        }
        self.settings.paper_tone
    }

    /// Extract currently selected plain text in Reading Mode (used by `Ctrl+C` and selection toolbar).
    pub(super) fn reading_selected_text(&self) -> Option<String> {
        let sel = self.reading_selection.as_ref()?;
        if sel.is_empty() {
            return None;
        }
        let flow = self.current_tab()?.flow_doc.as_ref()?;
        let (lo, hi) = sel.ordered();
        let text = extract_selection_text(flow, lo, hi);
        (!text.trim().is_empty()).then_some(text)
    }

    /// Toggle Reading Mode cleanly for the active document (PDF toggles with exact lossless
    /// round-trip position sync; EPUB/MD/TXT are natively always in Reading Mode).
    pub(super) fn toggle_reading_mode(&mut self) {
        let Some((entering, doc_id, page_count)) = self.current_tab().and_then(|tab| {
            let meta = tab.meta.as_ref()?;
            if !meta.kind.supports_reading_mode() || meta.kind.is_flow_native() {
                return None;
            }
            Some((!tab.reading_mode, tab.doc_id, meta.page_sizes.len()))
        }) else {
            return;
        };
        self.reading_selection = None;
        self.reading_drag_origin = None;
        self.reading_inspect_anno = None;
        self.reading_focus_note_id = None;
        self.reading_dock_popover = None;
        self.reading_hovered_anno = None;
        self.reading_footnote_preview = None;
        self.immersive_engaged = false;
        self.immersive_peek = false;
        let mut to_reflow = Vec::new();
        if let Some(tab) = self.current_tab_mut() {
            if entering {
                let anchor_y = tab.current_view_top_y_norm();
                let cur_pg = tab.current_page.min(page_count.saturating_sub(1));
                tab.reading_mode = true;
                tab.return_prompt = None;
                tab.reading_zoom_anchor = None;
                tab.pending_flow_sync = Some((cur_pg, anchor_y));
                tab.pdf_flow_dirty = true;
                tab.reading_layout_cache = None;
                tab.selection = None;
                let start = cur_pg.saturating_sub(2);
                let end = (cur_pg + 5).min(page_count.saturating_sub(1));
                if tab.pdf_reflow_requested.insert(cur_pg) {
                    to_reflow.push(cur_pg);
                }
                for pg in start..=end {
                    if tab.pdf_reflow_requested.insert(pg) {
                        to_reflow.push(pg);
                    }
                }
            } else {
                let (pg, y_norm) = tab.last_flow_anchor;
                tab.reading_mode = false;
                tab.return_prompt = None;
                tab.reading_zoom_anchor = None;
                tab.jump_to_target(pg.min(page_count.saturating_sub(1)), y_norm);
            }
        }
        for pg in to_reflow {
            self.engine.send(EngineCommand::ReflowPdfPage { doc_id, page: pg });
        }
        self.toolbar_dropdown = None;
    }

    /// Engage auto-immersive top-chrome hiding smoothly if enabled and no sidebars/modals block it.
    pub(super) fn maybe_engage_auto_immersive(&mut self, ctx: &egui::Context) {
        if !self.settings.auto_immersive
            || self.immersive_engaged
            || self.sidebar_open
            || self.doc_nav_panel.is_some()
            || self.toolbar_dropdown.is_some()
            || self.doc_find_open
            || self.global_search_open
            || self.has_blocking_overlay()
            || self.is_immersive_fullscreen(ctx)
        {
            return;
        }
        let pointer_in_top = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| p.y <= TITLEBAR_HEIGHT + TOOLBAR_HEIGHT + 16.0);
        if !pointer_in_top {
            self.immersive_engaged = true;
            self.immersive_peek = false;
            let _ = ctx.animate_bool_with_time(Id::new("auto_immersive_chrome_t"), true, 0.0);
            ctx.request_repaint();
        }
    }

    /// Render the unified Editorial Reading Mode inside `CentralPanel`.
    pub(super) fn show_reading_mode(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        let ctx = ui.ctx().clone();
        let tone = self.effective_paper_tone_for_tab(&self.tabs[self.active_tab]);
        let rc = ReadingColors::for_tone(tone, pal);
        let typo = self.settings.reading_typography.clone();
        let lang = self.lang();
        let is_en = lang == ResolvedLang::EnUs;
        let ppp = ctx.pixels_per_point();
        let now_t = ctx.input(|i| i.time);

        let Some(tab_meta_kind) = self.current_tab().and_then(|t| t.meta.as_ref().map(|m| m.kind))
        else {
            return;
        };
        let is_pdf = tab_meta_kind == DocumentKind::Pdf;
        let doc_id = self.tabs[self.active_tab].doc_id;

        if is_pdf {
            self.tabs[self.active_tab].rebuild_pdf_flow_doc_if_dirty();
        }

        {
            let tab = &mut self.tabs[self.active_tab];
            if let Some((pg, yn)) = tab.pending_scroll_target.take() {
                tab.pending_flow_sync = Some((pg, yn));
                tab.pending_scroll_to_page = None;
            } else if let Some(pg) = tab.pending_scroll_to_page.take() {
                tab.pending_flow_sync = Some((pg, 0.0));
            }
        }

        let Some(flow) = self.tabs[self.active_tab].flow_doc.clone() else {
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(rc.paper_bg))
                .show(ui, |ui| {
                    let rect = ui.available_rect_before_wrap();
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        if is_en { "Preparing book…" } else { "正在排版阅读视图…" },
                        body(),
                        rc.ink_muted,
                    );
                });
            return;
        };

        let search_q = self.tabs[self.active_tab].search_query.trim().to_owned();
        let flow_rev = self.tabs[self.active_tab].flow_doc_rev;
        // Resolve all annotations once per `(flow_rev, anno_rev)` via drift-proof `AnnotationResolverCache` (P0-03 & P0-04)!
        {
            let tab = &mut self.tabs[self.active_tab];
            let reflowed_set: HashSet<usize> = tab.pdf_reflow_pages.keys().copied().collect();
            let anno_rev = tab.annotations.revision;
            tab.annotation_resolver.ensure_resolved(
                &flow,
                flow_rev,
                &tab.annotations.items,
                anno_rev,
                is_pdf,
                &reflowed_set,
            );
        }
        let pending_nav_dest = self.tabs[self.active_tab]
            .pending_nav
            .as_ref()
            .map(|n| n.destination.clone());
        let pending_sync = self.tabs[self.active_tab].pending_flow_sync;
        let target_pos: Option<(usize, usize)> = if let Some(ref dest) = pending_nav_dest {
            if is_pdf && !self.tabs[self.active_tab].pdf_reflow_pages.contains_key(&dest.page) {
                None
            } else {
                crate::locator::resolve_locator_in_flow(&flow, dest)
            }
        } else {
            pending_sync.and_then(|(pg, yn)| {
                if is_pdf && !self.tabs[self.active_tab].pdf_reflow_pages.contains_key(&pg) {
                    None
                } else {
                    flow.block_for_page_y(pg, yn).map(|bi| (bi, 0))
                }
            })
        };
        let target_block_idx = target_pos.map(|(bi, _)| bi);
        let target_char_offset = target_pos.map_or(0, |(_, c)| c);
        let clear_sync = target_block_idx.is_some();

        let mut req_reflow_pages: Vec<usize> = Vec::new();
        let mut req_slices: Vec<(String, usize, NormRect, u16)> = Vec::new();
        let mut decode_flow_images: Vec<String> = Vec::new();
        let mut jump_to_original: Option<(usize, f32)> = None;
        let mut jump_to_block: Option<usize> = None;
        let mut jump_to_page: Option<(usize, f32)> = None;
        let mut open_uri: Option<String> = None;
        let mut open_local_file: Option<(PathBuf, Option<String>)> = None;
        let mut open_footnote: Option<(String, Pos2)> = None;
        let mut trigger_immersive = false;
        let mut suppress_locator_writeback = false;
        let mut pill_bounds_rect = ctx.content_rect();
        let mut visible_pages_range: (usize, usize) = (
            self.tabs[self.active_tab].current_page,
            self.tabs[self.active_tab].current_page,
        );
        let mut first_visible_anchor: Option<(usize, f32)> = None;
        let mut first_visible_block: Option<(usize, usize)> = None;
        let mut rendered_slices: Vec<RenderedTextSlice> = Vec::new();
        // Map `anno_id -> vertical screen Y` so right-margin notes align 1:1 with their passage!
        let mut anno_screen_y: HashMap<u64, f32> = HashMap::new();
        // Inline footnotes visible on the current page/spread: `(key, body, screen_y)`
        let mut visible_footnotes: Vec<(String, String, f32)> = Vec::new();
        let hovered_anno_id = self.reading_hovered_anno;

        // Right-margin mode reserves a clean fixed lane in Two-Column mode (zero layout jump across pages!),
        // while Single-Column mode floats notes directly inside its natural right paper margin!
        let want_margin = typo.note_display == ReadingNoteDisplay::RightMargin;
        let margin_target_w = 244.0f32;

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(rc.paper_bg).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                let full_rect = ui.available_rect_before_wrap();
                if (full_rect.size() - self.last_viewport_size).length() > 1.0 {
                    self.last_viewport_size = full_rect.size();
                }

                let use_two_col = match typo.layout {
                    ReadingLayout::TwoColumn => full_rect.width() >= 680.0,
                    ReadingLayout::Auto => full_rect.width() >= 960.0,
                    ReadingLayout::Single => false,
                };

                // In Two-Column + RightMargin, reserve a steady right lane (so pages with/without notes
                // NEVER shift column width!). In Single-Column, keep `book_rect = full_rect` and place
                // notes directly in the generous right paper margin next to each paragraph!
                let two_col_margin_w = if use_two_col && want_margin && full_rect.width() >= 920.0 {
                    margin_target_w
                } else {
                    0.0
                };
                let book_rect = Rect::from_min_max(
                    full_rect.min,
                    Pos2::new(full_rect.right() - two_col_margin_w, full_rect.bottom()),
                );
                pill_bounds_rect = book_rect;
                let mut single_col_right_edge = book_rect.right();

                if is_pdf
                    && let Some((pg, _)) = pending_sync
                    && self.tabs[self.active_tab].pdf_reflow_requested.insert(pg)
                {
                    req_reflow_pages.push(pg);
                }

                if use_two_col {
                    // =============================================================
                    // TWO-COLUMN PAGINATED BOOK SPREAD
                    // =============================================================
                    let margin_scale = typo.page_margin.clamp(0.6, 1.45);
                    let outer_x = (book_rect.width() * 0.064 * margin_scale).clamp(28.0, 132.0);
                    let spine_gap = (64.0 * margin_scale.clamp(0.85, 1.2)).round();
                    let col_cap = (typo.column_width * 0.78).clamp(400.0, 680.0);
                    let col_w = ((book_rect.width() - outer_x * 2.0 - spine_gap) * 0.5)
                        .clamp(240.0, col_cap);
                    let spread_total_w = col_w * 2.0 + spine_gap;
                    let spread_left = (book_rect.center().x - spread_total_w * 0.5).round();
                    let top_pad = (20.0 * margin_scale.clamp(0.8, 1.25)).round();
                    let header_h = 32.0;
                    let footer_h = 44.0;
                    let bot_pad = 14.0;
                    let col_top = book_rect.top() + top_pad + header_h;
                    let col_h = (book_rect.height() - top_pad - header_h - footer_h - bot_pad)
                        .max(180.0);

                    let layout_key = BookLayoutKey {
                        flow_rev,
                        col_w_px: col_w.round() as i32,
                        col_h_px: col_h.round() as i32,
                        font_size_tenth: (typo.font_size * 10.0).round() as i32,
                        line_height_pct: (typo.line_height * 100.0).round() as i32,
                        para_spacing_pct: (typo.paragraph_spacing * 100.0).round() as i32,
                        first_line_indent: typo.first_line_indent,
                        font_family_hash: hash_str(typo.resolved_font_family()),
                        tone: tone as u8,
                    };

                    let needs_rebuild = self.tabs[self.active_tab]
                        .reading_layout_cache
                        .as_ref()
                        .is_none_or(|c| c.key != layout_key);

                    if needs_rebuild {
                        // Drift-proof sticky zoom anchor:
                        // During rapid/repeated zoom in & out, ALWAYS resolve against the EXACT original
                        // top `(block_idx, char_offset)` captured at the start of the zoom burst — NEVER
                        // ratchet backward when an odd-column landing temporarily shifts `left_col.first_block`!
                        let existing_sticky = self.tabs[self.active_tab]
                            .reading_zoom_anchor
                            .filter(|&(_, _, ts)| (now_t - ts).abs() < 1.6)
                            .map(|(b, c, _)| (b, c));
                        let prev_pos: Option<(usize, usize)> = existing_sticky
                            .or_else(|| {
                                self.tabs[self.active_tab]
                                    .current_locator
                                    .as_ref()
                                    .and_then(|loc| crate::locator::resolve_locator_in_flow(&flow, loc))
                            })
                            .or_else(|| {
                                self.tabs[self.active_tab]
                                    .reading_layout_cache
                                    .as_ref()
                                    .and_then(|c| {
                                        let col_i = self.tabs[self.active_tab].reading_spread_idx * 2;
                                        c.columns.get(col_i).map(first_block_and_char_of_column)
                                    })
                            });
                        let columns = paginate_flow_document(
                            &ctx,
                            &flow,
                            col_w,
                            col_h,
                            &typo,
                            &rc,
                            pal.accent_ink,
                            "",
                        );
                        let new_spread_count = columns.len().div_ceil(2).max(1);
                        let tab = &mut self.tabs[self.active_tab];
                        if let Some((pb, pc)) = prev_pos
                            && target_block_idx.is_none()
                        {
                            let col_pos = find_column_for_block_char(&columns, pb, pc);
                            tab.reading_spread_idx = (col_pos / 2).min(new_spread_count - 1);
                            tab.reading_zoom_anchor = Some((pb, pc, now_t));
                            suppress_locator_writeback = true;
                        } else {
                            tab.reading_spread_idx =
                                tab.reading_spread_idx.min(new_spread_count - 1);
                            tab.reading_zoom_anchor = None;
                        }
                        tab.reading_layout_cache = Some(CachedBookLayout {
                            key: layout_key,
                            columns,
                        });
                    }
                    // Keep `current_locator` protected while sticky zoom anchor is hot (cleared on any manual turn/jump)
                    if self.tabs[self.active_tab]
                        .reading_zoom_anchor
                        .is_some_and(|(_, _, ts)| (now_t - ts).abs() < 1.6)
                    {
                        suppress_locator_writeback = true;
                    }

                    if let Some(t_bi) = target_block_idx
                        && let Some(cache) = &self.tabs[self.active_tab].reading_layout_cache
                    {
                        let col_pos =
                            find_column_for_block_char(&cache.columns, t_bi, target_char_offset);
                        let max_sp = cache.columns.len().div_ceil(2).saturating_sub(1);
                        self.tabs[self.active_tab].reading_spread_idx = (col_pos / 2).min(max_sp);
                    }

                    let total_cols = self.tabs[self.active_tab]
                        .reading_layout_cache
                        .as_ref()
                        .map_or(1, |c| c.columns.len().max(1));
                    let total_spreads = total_cols.div_ceil(2).max(1);
                    let cur_spread = self.tabs[self.active_tab]
                        .reading_spread_idx
                        .min(total_spreads - 1);

                    let mut turn_delta: isize = 0;
                    let typing = ctx.egui_wants_keyboard_input();
                    let is_dragging_sel = self
                        .reading_selection
                        .as_ref()
                        .is_some_and(|s| s.dragging);
                    let overlay_blocking = self.has_blocking_overlay()
                        || self.toolbar_dropdown.is_some()
                        || self.reading_dock_popover.is_some()
                        || self.reading_inspect_anno.is_some()
                        || self.reading_footnote_preview.is_some()
                        || is_dragging_sel;
                    if !typing && !overlay_blocking {
                        ctx.input(|i| {
                            if i.key_pressed(Key::ArrowRight)
                                || i.key_pressed(Key::PageDown)
                                || (i.key_pressed(Key::Space) && !i.modifiers.shift)
                            {
                                turn_delta = 1;
                            } else if i.key_pressed(Key::ArrowLeft)
                                || i.key_pressed(Key::PageUp)
                                || (i.key_pressed(Key::Space) && i.modifiers.shift)
                            {
                                turn_delta = -1;
                            }
                        });
                        let hover_in_book = ctx
                            .input(|i| i.pointer.hover_pos())
                            .is_some_and(|p| book_rect.contains(p));
                        if hover_in_book && turn_delta == 0 {
                            let (ctrl_held, wheel_y) = ctx.input(|i| {
                                let c = i.modifiers.ctrl || i.modifiers.command;
                                let mut dy = 0.0f32;
                                if !c {
                                    for ev in &i.events {
                                        if let egui::Event::MouseWheel {
                                            unit,
                                            delta,
                                            modifiers,
                                            ..
                                        } = ev
                                            && !(modifiers.ctrl || modifiers.command)
                                        {
                                            dy += match unit {
                                                egui::MouseWheelUnit::Point => delta.y,
                                                egui::MouseWheelUnit::Line => delta.y * 40.0,
                                                egui::MouseWheelUnit::Page => delta.y * 120.0,
                                            };
                                        }
                                    }
                                }
                                (c, dy)
                            });
                            let recent_zoom = (now_t - self.last_wheel_zoom_time) < 0.28;
                            if ctrl_held || recent_zoom {
                                self.tabs[self.active_tab].reading_wheel_accum = 0.0;
                            } else if wheel_y.abs() > 0.1 {
                                let tab = &mut self.tabs[self.active_tab];
                                tab.reading_wheel_accum += wheel_y;
                                if tab.reading_wheel_accum <= -38.0 {
                                    turn_delta = 1;
                                    tab.reading_wheel_accum = 0.0;
                                } else if tab.reading_wheel_accum >= 38.0 {
                                    turn_delta = -1;
                                    tab.reading_wheel_accum = 0.0;
                                }
                            } else {
                                self.tabs[self.active_tab].reading_wheel_accum *= 0.78;
                            }
                        }
                    }

                    let left_edge_r = Rect::from_min_max(
                        Pos2::new(book_rect.left(), col_top),
                        Pos2::new((spread_left - 8.0).max(book_rect.left() + 36.0), col_top + col_h),
                    );
                    let right_edge_r = Rect::from_min_max(
                        Pos2::new(
                            (spread_left + spread_total_w + 8.0).min(book_rect.right() - 36.0),
                            col_top,
                        ),
                        Pos2::new(book_rect.right(), col_top + col_h),
                    );
                    if cur_spread > 0 && !is_dragging_sel {
                        let lresp = ui.interact(
                            left_edge_r,
                            Id::new(("rm_turn_prev", doc_id)),
                            Sense::click(),
                        );
                        let lhov = ctx.animate_bool_with_time(
                            Id::new("rm_turn_prev_hov"),
                            lresp.hovered(),
                            motion_duration(&ctx, 0.14),
                        );
                        if lhov > 0.02 {
                            let btn_c = Pos2::new(left_edge_r.center().x, col_top + col_h * 0.5);
                            let br = Rect::from_center_size(btn_c, Vec2::splat(34.0));
                            ui.painter().circle_filled(
                                btn_c,
                                17.0,
                                with_alpha_factor(rc.divider, lhov * 1.4),
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(br.center(), Vec2::splat(16.0)),
                                Icon::Prev,
                                with_alpha_factor(rc.ink_secondary, lhov * 0.9),
                            );
                        }
                        if lresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            turn_delta = -1;
                        }
                    }
                    if cur_spread + 1 < total_spreads && !is_dragging_sel {
                        let rresp = ui.interact(
                            right_edge_r,
                            Id::new(("rm_turn_next", doc_id)),
                            Sense::click(),
                        );
                        let rhov = ctx.animate_bool_with_time(
                            Id::new("rm_turn_next_hov"),
                            rresp.hovered(),
                            motion_duration(&ctx, 0.14),
                        );
                        if rhov > 0.02 {
                            let btn_c = Pos2::new(right_edge_r.center().x, col_top + col_h * 0.5);
                            let br = Rect::from_center_size(btn_c, Vec2::splat(34.0));
                            ui.painter().circle_filled(
                                btn_c,
                                17.0,
                                with_alpha_factor(rc.divider, rhov * 1.4),
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(br.center(), Vec2::splat(16.0)),
                                Icon::Next,
                                with_alpha_factor(rc.ink_secondary, rhov * 0.9),
                            );
                        }
                        if rresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            turn_delta = 1;
                        }
                    }

                    let mut active_spread = cur_spread;
                    if turn_delta != 0 {
                        let next = (cur_spread as isize + turn_delta)
                            .clamp(0, (total_spreads - 1) as isize) as usize;
                        if next != cur_spread {
                            active_spread = next;
                            let tab = &mut self.tabs[self.active_tab];
                            tab.reading_spread_idx = next;
                            tab.reading_spread_anim = (turn_delta as f32, now_t);
                            tab.reading_zoom_anchor = None;
                            tab.observe_return_prompt_activity(0.0, turn_delta, now_t);
                            suppress_locator_writeback = false;
                            self.reading_selection = None;
                            self.reading_drag_origin = None;
                            self.reading_inspect_anno = None;
                            self.reading_dock_popover = None;
                            self.reading_footnote_preview = None;
                            trigger_immersive = true;
                            ctx.request_repaint();
                        }
                    }

                    let (dir, anim_t0) = self.tabs[self.active_tab].reading_spread_anim;
                    let turn_dur = motion_duration(&ctx, 0.16);
                    let (slide_dx, spread_alpha) = if turn_dur > 0.0 && anim_t0 > 0.0 {
                        let prog = ((now_t - anim_t0).max(0.0) as f32 / turn_dur).clamp(0.0, 1.0);
                        if prog < 1.0 {
                            ctx.request_repaint();
                        }
                        let e = ease_out_cubic(prog);
                        (dir * (1.0 - e) * 18.0, 0.65 + 0.35 * e)
                    } else {
                        (0.0, 1.0)
                    };

                    let left_col_idx = active_spread * 2;
                    let right_col_idx = left_col_idx + 1;
                    let (left_col, right_col) = {
                        let cache = self.tabs[self.active_tab]
                            .reading_layout_cache
                            .as_ref()
                            .unwrap();
                        (
                            cache.columns.get(left_col_idx).cloned().unwrap_or_default(),
                            cache.columns.get(right_col_idx).cloned(),
                        )
                    };

                    let spread_first_pg = left_col.first_page;
                    let spread_last_pg = right_col
                        .as_ref()
                        .map_or(left_col.last_page, |rc_col| rc_col.last_page);
                    visible_pages_range = (spread_first_pg, spread_last_pg);
                    first_visible_anchor = Some((left_col.first_page, left_col.first_y_norm));
                    first_visible_block = Some(first_block_and_char_of_column(&left_col));

                    if is_pdf {
                        let prefetch_end = (spread_last_pg + 4).min(flow.page_count.saturating_sub(1));
                        for pg in spread_first_pg..=prefetch_end {
                            if !self.tabs[self.active_tab].pdf_reflow_pages.contains_key(&pg)
                                && self.tabs[self.active_tab].pdf_reflow_requested.insert(pg)
                            {
                                req_reflow_pages.push(pg);
                            }
                        }
                    }

                    // 1) Whisper-thin full-bleed center hairline (no boxy bordered card, no faux-book shadows!)
                    let p = ui.painter();
                    let spine_x = (spread_left + col_w + spine_gap * 0.5).round() + 0.5;
                    p.line_segment(
                        [
                            Pos2::new(spine_x, col_top - 4.0),
                            Pos2::new(spine_x, col_top + col_h + 4.0),
                        ],
                        Stroke::new(crate::theme::HAIRLINE_WIDTH, rc.spine_line),
                    );

                    // 2) Quiet Book Running Header (deduplicated — never repeats book title on both sides!)
                    let hdr_y = book_rect.top() + top_pad + header_h * 0.36;
                    let book_title = flow
                        .title
                        .as_deref()
                        .unwrap_or_else(|| self.tabs[self.active_tab].display_name());
                    let title_clipped =
                        truncate_to_width(p, book_title, &caption(), col_w * 0.85);
                    p.text(
                        Pos2::new(spread_left, hdr_y),
                        Align2::LEFT_CENTER,
                        title_clipped,
                        caption(),
                        with_alpha_factor(rc.ink_muted, 0.72),
                    );
                    let chap_lbl = resolve_running_header_right(
                        &flow,
                        book_title,
                        spread_first_pg,
                        is_pdf,
                        is_en,
                    );
                    let chap_clipped =
                        truncate_to_width(p, &chap_lbl, &caption(), col_w * 0.82);
                    let right_edge_x = spread_left + spread_total_w;
                    let is_bookmarked = self.tabs[self.active_tab]
                        .annotations
                        .has_bookmark_on_page(spread_first_pg);
                    let bm_offset = if is_bookmarked { 20.0 } else { 0.0 };
                    p.text(
                        Pos2::new(right_edge_x - bm_offset, hdr_y),
                        Align2::RIGHT_CENTER,
                        chap_clipped,
                        caption(),
                        with_alpha_factor(rc.ink_muted, 0.72),
                    );
                    if is_bookmarked {
                        paint_icon_solid(
                            p,
                            Rect::from_center_size(
                                Pos2::new(right_edge_x - 7.0, hdr_y),
                                Vec2::splat(13.0),
                            ),
                            Icon::Bookmark,
                            pal.accent_ink,
                        );
                    }

                    // 3) Render Left Column & Right Column inside the spread
                    let left_col_r = Rect::from_min_size(
                        Pos2::new(spread_left + slide_dx, col_top),
                        Vec2::new(col_w, col_h),
                    );
                    let right_col_r = Rect::from_min_size(
                        Pos2::new(spread_left + col_w + spine_gap + slide_dx, col_top),
                        Vec2::new(col_w, col_h),
                    );

                    for (col_slot, (col_data, col_rect)) in [
                        (Some(&left_col), left_col_r),
                        (right_col.as_ref(), right_col_r),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let Some(col_data) = col_data else { continue };
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .id_salt(("rm_col", doc_id, active_spread, col_slot))
                                .max_rect(col_rect)
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                ui.set_clip_rect(col_rect.expand2(Vec2::new(14.0, 4.0)));
                                ui.multiply_opacity(spread_alpha);
                                self.render_book_column(
                                    ui,
                                    pal,
                                    &rc,
                                    &typo,
                                    &flow,
                                    col_data,
                                    col_rect,
                                    is_pdf,
                                    is_en,
                                    ppp,
                                    &search_q,
                                    hovered_anno_id,
                                    &mut rendered_slices,
                                    &mut anno_screen_y,
                                    &mut req_slices,
                                    &mut decode_flow_images,
                                    &mut jump_to_original,
                                );
                            },
                        );
                    }

                    // 4) Whisper-Quiet Bottom Folio + Hover-Revealed Scrubber + Quiet Bottom Reading Dock
                    let foot_y = book_rect.bottom() - bot_pad - footer_h * 0.36;
                    let progress = ((active_spread + 1) as f32 / total_spreads as f32).clamp(0.0, 1.0);
                    let foot_zone = Rect::from_min_max(
                        Pos2::new(spread_left, book_rect.bottom() - bot_pad - footer_h),
                        Pos2::new(spread_left + spread_total_w, book_rect.bottom()),
                    );
                    let scrub_bar_y = book_rect.bottom() - bot_pad - footer_h + 10.0;
                    let scrub_hit = Rect::from_min_max(
                        Pos2::new(spread_left, scrub_bar_y - 8.0),
                        Pos2::new(spread_left + spread_total_w, scrub_bar_y + 8.0),
                    );
                    let scrub_resp = ui.interact(
                        scrub_hit,
                        Id::new(("rm_progress_scrub", doc_id)),
                        Sense::click_and_drag(),
                    );
                    let hover_footer = scrub_resp.hovered()
                        || scrub_resp.dragged()
                        || ui
                            .ctx()
                            .input(|i| i.pointer.hover_pos())
                            .is_some_and(|p| foot_zone.contains(p));
                    let scrub_t = ctx.animate_bool_with_time(
                        Id::new("rm_scrub_reveal_t"),
                        hover_footer && total_spreads > 1,
                        motion_duration(&ctx, 0.14),
                    );
                    if scrub_t > 0.02 {
                        let track_h = 2.5;
                        let prog_track = Rect::from_min_size(
                            Pos2::new(spread_left, scrub_bar_y - track_h * 0.5),
                            Vec2::new(spread_total_w, track_h),
                        );
                        ui.painter().rect_filled(
                            prog_track,
                            1.5,
                            with_alpha_factor(rc.divider, 1.1 * scrub_t),
                        );
                        let fill_w = (spread_total_w * progress).clamp(2.0, spread_total_w);
                        ui.painter().rect_filled(
                            Rect::from_min_size(prog_track.min, Vec2::new(fill_w, track_h)),
                            1.5,
                            with_alpha_factor(rc.ink_secondary, 0.65 * scrub_t),
                        );
                        let thumb_c = Pos2::new(spread_left + fill_w, scrub_bar_y);
                        ui.painter().circle_filled(
                            thumb_c,
                            if scrub_resp.dragged() { 5.2 } else { 4.2 },
                            with_alpha_factor(rc.ink_primary, 0.85 * scrub_t),
                        );
                        if (scrub_resp.clicked() || scrub_resp.dragged())
                            && let Some(ptr) = scrub_resp.interact_pointer_pos()
                        {
                            let frac = ((ptr.x - spread_left) / spread_total_w.max(1.0)).clamp(0.0, 1.0);
                            let target_sp = ((frac * (total_spreads - 1) as f32).round() as usize)
                                .min(total_spreads - 1);
                            if target_sp != active_spread {
                                let tab = &mut self.tabs[self.active_tab];
                                tab.reading_spread_idx = target_sp;
                                tab.reading_spread_anim = (0.0, 0.0);
                                tab.reading_zoom_anchor = None;
                                suppress_locator_writeback = false;
                                self.reading_selection = None;
                                self.reading_inspect_anno = None;
                                self.reading_dock_popover = None;
                                self.reading_footnote_preview = None;
                                ctx.request_repaint();
                            }
                        }
                        let _ = scrub_resp.on_hover_cursor(CursorIcon::PointingHand);
                    }

                    let left_p = left_col_idx + 1;
                    let right_p = (right_col_idx + 1).min(total_cols);
                    let folio = if right_col.is_some() && right_p > left_p {
                        format!(
                            "{left_p}–{right_p} / {total_cols}  ·  {}%",
                            (progress * 100.0).round() as i32
                        )
                    } else {
                        format!(
                            "{left_p} / {total_cols}  ·  {}%",
                            (progress * 100.0).round() as i32
                        )
                    };
                    self.render_reading_bottom_bar(
                        ui,
                        &ctx,
                        pal,
                        &rc,
                        doc_id,
                        spread_left,
                        right_edge_x,
                        foot_y,
                        &folio,
                        hover_footer,
                        is_pdf,
                        is_en,
                        spread_first_pg,
                        left_col.first_y_norm,
                        &mut jump_to_original,
                    );
                } else {
                    // =============================================================
                    // SINGLE-COLUMN FULL-BLEED EDITORIAL FLOW (Zero borders, calm neutral canvas + O(visible) cache)
                    // =============================================================
                    // Root-cause fix: clear Two-Column cache immediately upon entering Single-Column so
                    // toolbar `<`/`>` and keyboard stepping ALWAYS operate in Single-Column mode!
                    let switched_from_two_col =
                        self.tabs[self.active_tab].reading_layout_cache.take().is_some();

                    let min_side = (48.0 * typo.page_margin.clamp(0.6, 1.45)).round();
                    let col_w = typo
                        .column_width
                        .clamp(460.0, (book_rect.width() - min_side * 2.0).max(280.0));
                    let natural_pad = ((book_rect.width() - col_w) * 0.5).max(min_side);
                    let side_pad = if want_margin
                        && natural_pad < 228.0
                        && book_rect.width() - col_w >= 260.0
                    {
                        ((book_rect.width() - col_w - 236.0) * 0.5).max(28.0)
                    } else {
                        natural_pad
                    };
                    single_col_right_edge = book_rect.left() + side_pad + col_w;

                    // Quiet editorial running header directly on the full-bleed surface (zero box border!)
                    let sc_header_h = 34.0f32;
                    let sc_footer_h = 38.0f32;
                    let sc_header_r = Rect::from_min_max(
                        book_rect.min,
                        Pos2::new(book_rect.right(), book_rect.top() + sc_header_h),
                    );
                    let sc_body_r = Rect::from_min_max(
                        Pos2::new(book_rect.left(), sc_header_r.bottom()),
                        Pos2::new(
                            book_rect.right(),
                            (book_rect.bottom() - sc_footer_h).max(sc_header_r.bottom() + 80.0),
                        ),
                    );
                    {
                        let p = ui.painter();
                        let hdr_left = book_rect.left() + side_pad;
                        let hdr_right = hdr_left + col_w;
                        let hdr_y = sc_header_r.center().y + 1.0;
                        let book_title = flow
                            .title
                            .as_deref()
                            .unwrap_or_else(|| self.tabs[self.active_tab].display_name());
                        let title_clipped =
                            truncate_to_width(p, book_title, &caption(), (col_w * 0.56).max(90.0));
                        p.text(
                            Pos2::new(hdr_left, hdr_y),
                            Align2::LEFT_CENTER,
                            title_clipped,
                            caption(),
                            with_alpha_factor(rc.ink_muted, 0.78),
                        );
                        let cur_pg = self.tabs[self.active_tab].current_page;
                        let chap_lbl = resolve_running_header_right(
                            &flow,
                            book_title,
                            cur_pg,
                            is_pdf,
                            is_en,
                        );
                        let is_bm = self.tabs[self.active_tab]
                            .annotations
                            .has_bookmark_on_page(cur_pg);
                        let bm_off = if is_bm { 18.0 } else { 0.0 };
                        let chap_clipped = truncate_to_width(
                            p,
                            &chap_lbl,
                            &caption(),
                            (col_w * 0.40 - bm_off).max(60.0),
                        );
                        p.text(
                            Pos2::new(hdr_right - bm_off, hdr_y),
                            Align2::RIGHT_CENTER,
                            chap_clipped,
                            caption(),
                            with_alpha_factor(rc.ink_muted, 0.78),
                        );
                        if is_bm {
                            paint_icon_solid(
                                p,
                                Rect::from_center_size(
                                    Pos2::new(hdr_right - 6.5, hdr_y),
                                    Vec2::splat(12.0),
                                ),
                                Icon::Bookmark,
                                pal.accent_ink,
                            );
                        }
                        p.line_segment(
                            [
                                Pos2::new(hdr_left, sc_header_r.bottom() - 0.5),
                                Pos2::new(hdr_right, sc_header_r.bottom() - 0.5),
                            ],
                            Stroke::new(crate::theme::HAIRLINE_WIDTH, with_alpha_factor(rc.divider, 0.75)),
                        );
                    }

                    // Ensure per-block single-column height cache matches current typography & width (P0-04).
                    // When font size / typography changes (or after switching from Two-Column), re-anchor to
                    // `current_locator` so zooming NEVER jumps to a different page!
                    let sc_key = SingleColCacheKey {
                        flow_rev,
                        col_w_px: col_w.round() as i32,
                        font_size_tenth: (typo.font_size * 10.0).round() as i32,
                        line_height_pct: (typo.line_height * 100.0).round() as i32,
                        para_spacing_pct: (typo.paragraph_spacing * 100.0).round() as i32,
                        first_line_indent: typo.first_line_indent,
                        font_family_hash: hash_str(typo.resolved_font_family()),
                    };
                    let had_prev_sc = self.tabs[self.active_tab].single_col_heights.is_some();
                    let sc_layout_changed = self.tabs[self.active_tab]
                        .single_col_heights
                        .as_ref()
                        .is_none_or(|c| c.key != sc_key || c.heights.len() != flow.blocks.len());
                    if sc_layout_changed {
                        self.tabs[self.active_tab].single_col_heights = Some(SingleColHeightCache {
                            key: sc_key,
                            heights: vec![None; flow.blocks.len()],
                        });
                    }
                    let reanchor_pos: Option<(usize, usize)> = if (switched_from_two_col
                        || (had_prev_sc && sc_layout_changed))
                        && target_block_idx.is_none()
                    {
                        let sticky = self.tabs[self.active_tab]
                            .reading_zoom_anchor
                            .filter(|&(_, _, ts)| (now_t - ts).abs() < 1.6)
                            .map(|(b, c, _)| (b, c));
                        let pos = sticky.or_else(|| {
                            self.tabs[self.active_tab]
                                .current_locator
                                .as_ref()
                                .and_then(|loc| crate::locator::resolve_locator_in_flow(&flow, loc))
                        });
                        if let Some((pb, pc)) = pos {
                            self.tabs[self.active_tab].reading_zoom_anchor = Some((pb, pc, now_t));
                            // Protect `current_locator` for 2 frames while `scroll_to_rect` settles!
                            self.tabs[self.active_tab].reading_anchor_lock_frames = 2;
                        }
                        pos
                    } else {
                        None
                    };
                    let sc_sync_block = target_block_idx.or_else(|| reanchor_pos.map(|(bi, _)| bi));
                    let sc_sync_char = if target_block_idx.is_some() {
                        target_char_offset
                    } else {
                        reanchor_pos.map_or(0, |(_, c)| c)
                    };
                    if sc_sync_block.is_some() {
                        self.tabs[self.active_tab].reading_anchor_lock_frames =
                            self.tabs[self.active_tab].reading_anchor_lock_frames.max(2);
                        suppress_locator_writeback = true;
                    } else if self.tabs[self.active_tab].reading_anchor_lock_frames > 0 {
                        self.tabs[self.active_tab].reading_anchor_lock_frames -= 1;
                        suppress_locator_writeback = true;
                    }
                    if self.tabs[self.active_tab]
                        .reading_zoom_anchor
                        .is_some_and(|(_, _, ts)| (now_t - ts).abs() < 1.6)
                    {
                        suppress_locator_writeback = true;
                    }

                    // Prevent egui's `ScrollArea` from leaking Ctrl+Wheel zoom inertia into vertical scroll!
                    let suppress_sc_wheel = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command)
                        || (now_t - self.last_wheel_zoom_time) < 0.22;
                    if suppress_sc_wheel {
                        ctx.input_mut(|i| {
                            i.smooth_scroll_delta = Vec2::ZERO;
                        });
                    }

                    self.tabs[self.active_tab].last_reading_viewport_h = sc_body_r.height().max(240.0);
                    let scroll_delta_req =
                        std::mem::take(&mut self.tabs[self.active_tab].pending_reading_scroll_delta);
                    let explicit_scroll_y = self.tabs[self.active_tab].pending_reading_scroll_y.take();
                    // Handle PageUp / PageDown / Space / ArrowLeft / ArrowRight in Single-Column mode
                    let kb_scroll_delta = if !ctx.egui_wants_keyboard_input()
                        && !self.has_blocking_overlay()
                        && self.toolbar_dropdown.is_none()
                        && self.reading_dock_popover.is_none()
                        && self.reading_inspect_anno.is_none()
                    {
                        let step = (sc_body_r.height() * 0.88).max(200.0);
                        ctx.input(|i| {
                            if i.key_pressed(Key::PageDown)
                                || i.key_pressed(Key::ArrowRight)
                                || (i.key_pressed(Key::Space) && !i.modifiers.shift)
                            {
                                step
                            } else if i.key_pressed(Key::PageUp)
                                || i.key_pressed(Key::ArrowLeft)
                                || (i.key_pressed(Key::Space) && i.modifiers.shift)
                            {
                                -step
                            } else {
                                0.0
                            }
                        })
                    } else {
                        0.0
                    };
                    let total_delta = scroll_delta_req + kb_scroll_delta;
                    let apply_scroll_y = if sc_sync_block.is_some() {
                        None
                    } else {
                        explicit_scroll_y.or_else(|| {
                            (total_delta.abs() > 0.5).then(|| {
                                (self.tabs[self.active_tab].reading_scroll_y + total_delta).max(0.0)
                            })
                        })
                    };

                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt(("rm_single_host", doc_id))
                            .max_rect(sc_body_r)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            let mut sa = ScrollArea::vertical()
                                .id_salt(("reading_mode_scroll", doc_id))
                                .animated(false)
                                .auto_shrink([false, false]);
                            if let Some(sy_target) = apply_scroll_y {
                                sa = sa.vertical_scroll_offset(sy_target);
                            }
                            let scroll_out = sa.show(ui, |ui| {
                                    ui.add_space(34.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(side_pad);
                                        ui.vertical(|ui| {
                                            ui.set_width(col_w);
                                            let para_gap_s = (typo.font_size
                                                * 0.72
                                                * typo.paragraph_spacing.clamp(0.6, 1.6))
                                            .clamp(8.0, 34.0);
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, para_gap_s);

                                            // Editorial Title Page Opener (centered display title, quiet author, delicate rule ornament)
                                            if !is_pdf
                                                && let Some(ref title) = flow.title
                                                && !title.trim().is_empty()
                                            {
                                                ui.add_space(10.0);
                                                ui.vertical_centered(|ui| {
                                                    ui.label(
                                                        RichText::new(title.trim())
                                                            .font(reading_font_named(
                                                                (typo.font_size * 1.62).clamp(22.0, 42.0),
                                                                typo.resolved_font_family(),
                                                                true,
                                                            ))
                                                            .color(rc.ink_primary),
                                                    );
                                                    if let Some(ref author) = flow.author
                                                        && !author.trim().is_empty()
                                                    {
                                                        ui.add_space(6.0);
                                                        ui.label(
                                                            RichText::new(author.trim())
                                                                .font(reading_font_named(
                                                                    (typo.font_size * 0.86).max(12.5),
                                                                    typo.resolved_font_family(),
                                                                    false,
                                                                ))
                                                                .color(rc.ink_muted),
                                                        );
                                                    }
                                                });
                                                ui.add_space(14.0);
                                                let (dr, _) = ui.allocate_exact_size(
                                                    Vec2::new(col_w, 12.0),
                                                    Sense::hover(),
                                                );
                                                let rule_half = (col_w * 0.14).clamp(36.0, 84.0);
                                                ui.painter().line_segment(
                                                    [
                                                        Pos2::new(dr.center().x - rule_half, dr.center().y),
                                                        Pos2::new(dr.center().x + rule_half, dr.center().y),
                                                    ],
                                                    Stroke::new(1.0, rc.quote_bar),
                                                );
                                                ui.add_space(18.0);
                                            }

                                            let clip_r = ui.clip_rect();
                                            let prefetch_r = clip_r
                                                .expand2(Vec2::new(0.0, clip_r.height() * 1.2));

                                            for (bi, blk) in flow.blocks.iter().enumerate() {
                                                let is_sync_target = sc_sync_block == Some(bi);
                                                let anchor = blk.anchor();

                                                if is_pdf
                                                    && matches!(blk, FlowBlock::PageMarker { .. })
                                                    && !self.tabs[self.active_tab]
                                                        .pdf_reflow_pages
                                                        .contains_key(&anchor.page)
                                                {
                                                    let cur_top = ui.cursor().top();
                                                    if cur_top >= prefetch_r.top() - 400.0
                                                        && cur_top <= prefetch_r.bottom() + 400.0
                                                        && self.tabs[self.active_tab]
                                                            .pdf_reflow_requested
                                                            .insert(anchor.page)
                                                    {
                                                        req_reflow_pages.push(anchor.page);
                                                    }
                                                }

                                                // O(1) Offscreen Virtualization: skip `layout_job` completely
                                                // for offscreen blocks whose height is already cached!
                                                let cached_h = self.tabs[self.active_tab]
                                                    .single_col_heights
                                                    .as_ref()
                                                    .and_then(|c| c.heights.get(bi).copied().flatten());
                                                let cur_y = ui.cursor().top();
                                                if !is_sync_target
                                                    && let Some(h) = cached_h
                                                    && (cur_y + h < clip_r.top() - 280.0
                                                        || cur_y > clip_r.bottom() + 280.0)
                                                {
                                                    let _ = ui.allocate_exact_size(
                                                        Vec2::new(col_w, h),
                                                        Sense::hover(),
                                                    );
                                                    continue;
                                                }

                                                let y_before = ui.cursor().top();
                                                let block_resp = self.render_single_col_block(
                                                    ui,
                                                    pal,
                                                    &rc,
                                                    &typo,
                                                    &flow,
                                                    bi,
                                                    blk,
                                                    col_w,
                                                    is_pdf,
                                                    is_en,
                                                    ppp,
                                                    &search_q,
                                                    clip_r,
                                                    hovered_anno_id,
                                                    &mut rendered_slices,
                                                    &mut anno_screen_y,
                                                    &mut req_slices,
                                                    &mut decode_flow_images,
                                                    &mut jump_to_original,
                                                );
                                                let measured_h =
                                                    (ui.cursor().top() - y_before - para_gap_s).max(1.0);
                                                if let Some(ref mut hc) =
                                                    self.tabs[self.active_tab].single_col_heights
                                                    && bi < hc.heights.len()
                                                {
                                                    hc.heights[bi] = Some(measured_h);
                                                }

                                                if is_sync_target {
                                                    if sc_sync_char > 0
                                                        && let Some(sl) = rendered_slices
                                                            .iter()
                                                            .rev()
                                                            .find(|s| s.block_idx == bi)
                                                    {
                                                        let c_rect = sl.galley.pos_from_cursor(
                                                            egui::text::CCursor::new(sc_sync_char),
                                                        );
                                                        let sub_r = Rect::from_min_size(
                                                            Pos2::new(
                                                                block_resp.rect.left(),
                                                                sl.galley_origin.y + c_rect.top(),
                                                            ),
                                                            Vec2::new(
                                                                block_resp.rect.width(),
                                                                c_rect.height().max(24.0),
                                                            ),
                                                        );
                                                        ui.scroll_to_rect(sub_r, Some(Align::TOP));
                                                    } else {
                                                        block_resp.scroll_to_me(Some(Align::TOP));
                                                    }
                                                }

                                                if block_resp.rect.bottom() >= clip_r.top() + 12.0
                                                    && block_resp.rect.top() <= clip_r.bottom()
                                                {
                                                    if first_visible_anchor.is_none()
                                                        && !matches!(blk, FlowBlock::PageMarker { .. })
                                                    {
                                                        let char_off = rendered_slices
                                                            .iter()
                                                            .rev()
                                                            .find(|s| s.block_idx == bi)
                                                            .map(|sl| {
                                                                first_visible_char_in_slice(
                                                                    sl,
                                                                    clip_r.top() + 10.0,
                                                                )
                                                            })
                                                            .unwrap_or(0);
                                                        first_visible_anchor =
                                                            Some((anchor.page, anchor.norm_rect.y0));
                                                        first_visible_block = Some((bi, char_off));
                                                        visible_pages_range.0 = anchor.page;
                                                    }
                                                    visible_pages_range.1 = anchor.page;
                                                }
                                            }
                                        });
                                    });
                                    ui.add_space(56.0);
                                });

                            let sy = scroll_out.state.offset.y;
                            let prev_sy = self.tabs[self.active_tab].reading_scroll_y;
                            self.tabs[self.active_tab].reading_scroll_y = sy;
                            let scroll_dy = sy - prev_sy;
                            // Clear sticky zoom anchor on genuine manual scroll & inform return prompt
                            if sc_sync_block.is_none()
                                && explicit_scroll_y.is_none()
                                && !suppress_sc_wheel
                                && (total_delta.abs() > 0.5 || scroll_dy.abs() > 2.0)
                            {
                                let tab = &mut self.tabs[self.active_tab];
                                tab.reading_zoom_anchor = None;
                                tab.reading_anchor_lock_frames = 0;
                                suppress_locator_writeback = false;
                                tab.observe_return_prompt_activity(
                                    if total_delta.abs() > 0.5 {
                                        total_delta
                                    } else {
                                        scroll_dy
                                    },
                                    0,
                                    now_t,
                                );
                            }
                            // Reliable Auto-Immersive detection in Single-Column mode:
                            // accumulates genuine downward scroll delta independent of `ScrollArea` event
                            // consumption and high-refresh frame rates (works with wheel, trackpad, PageDown, toolbar)!
                            if sc_sync_block.is_some() || explicit_scroll_y.is_some() {
                                self.tabs[self.active_tab].reading_scroll_down_accum = 0.0;
                            } else if total_delta > 0.5 {
                                trigger_immersive = true;
                                self.tabs[self.active_tab].reading_scroll_down_accum = 0.0;
                            } else if sy > prev_sy + 0.5 {
                                let acc = &mut self.tabs[self.active_tab].reading_scroll_down_accum;
                                *acc += sy - prev_sy;
                                if *acc >= 28.0 && sy > 36.0 {
                                    trigger_immersive = true;
                                    *acc = 0.0;
                                }
                            } else if sy + 2.0 < prev_sy {
                                self.tabs[self.active_tab].reading_scroll_down_accum = 0.0;
                            }
                        },
                    );

                    // Unified Whisper-Quiet Bottom Folio + Quiet Reading Dock in Single-Column mode!
                    let sc_cur_pg = first_visible_anchor
                        .map(|(p, _)| p)
                        .unwrap_or(self.tabs[self.active_tab].current_page);
                    let sc_cur_yn = first_visible_anchor
                        .map(|(_, y)| y)
                        .unwrap_or(self.tabs[self.active_tab].last_flow_anchor.1);
                    let sc_total = flow.page_count.max(1);
                    let sc_pct = (((sc_cur_pg + 1) as f32 / sc_total as f32) * 100.0)
                        .round()
                        .clamp(1.0, 100.0) as i32;
                    let sc_folio = format!("{} / {sc_total}  ·  {sc_pct}%", sc_cur_pg + 1);
                    let sc_left_x = book_rect.left() + side_pad;
                    let sc_right_x = sc_left_x + col_w;
                    let sc_foot_y = (book_rect.bottom() - sc_footer_h * 0.5).round();
                    let sc_foot_zone = Rect::from_min_max(
                        Pos2::new(sc_left_x, sc_body_r.bottom()),
                        Pos2::new(sc_right_x, book_rect.bottom()),
                    );
                    let sc_hover_footer = ui
                        .ctx()
                        .input(|i| i.pointer.hover_pos())
                        .is_some_and(|p| sc_foot_zone.contains(p));
                    self.render_reading_bottom_bar(
                        ui,
                        &ctx,
                        pal,
                        &rc,
                        doc_id,
                        sc_left_x,
                        sc_right_x,
                        sc_foot_y,
                        &sc_folio,
                        sc_hover_footer,
                        is_pdf,
                        is_en,
                        sc_cur_pg,
                        sc_cur_yn,
                        &mut jump_to_original,
                    );
                }

                // =============================================================
                // UNIFIED NATIVE CHARACTER-LEVEL TEXT SELECTION & INTERACTION
                // =============================================================
                self.handle_reading_text_selection(
                    ui,
                    pal,
                    &flow,
                    book_rect,
                    &rendered_slices,
                    &mut jump_to_block,
                    &mut jump_to_page,
                    &mut open_uri,
                    &mut open_local_file,
                    &mut open_footnote,
                );

                // Collect any inline footnotes referenced inside currently visible slices
                // (so RightMargin mode displays both user notes AND text footnotes on the current page!)
                if want_margin && !flow.footnotes.is_empty() {
                    let mut seen_fn: HashSet<String> = HashSet::new();
                    for sl in &rendered_slices {
                        let Some(runs) = flow.blocks[sl.block_idx].runs() else {
                            continue;
                        };
                        let mut c_cur = 0usize;
                        for run in runs {
                            let len = run.text.chars().count();
                            if let Some(FlowLinkTarget::Footnote(ref key)) = run.link
                                && seen_fn.insert(key.clone())
                                && let Some(body) = flow.footnotes.get(key)
                            {
                                let r_pos = sl.galley.pos_from_cursor(egui::text::CCursor::new(c_cur));
                                let sy = sl.galley_origin.y + r_pos.center().y;
                                if sy >= full_rect.top() - 10.0 && sy <= full_rect.bottom() + 10.0 {
                                    visible_footnotes.push((key.clone(), body.clone(), sy));
                                }
                            }
                            c_cur += len;
                        }
                    }
                }

                // =============================================================
                // MODE 2: QUIET PER-PAGE EDITORIAL MARGINALIA (Current Page ONLY!)
                // - Zero display when the current page/spread has no notes or footnotes
                // - Strictly aligned to each passage's vertical Y coordinate (both Single & 2-Col)
                // - Zero colored vertical bars, zero divider lines, hover-only subtle actions
                // =============================================================
                let margin_rect = if use_two_col && two_col_margin_w > 120.0 {
                    Some(Rect::from_min_max(
                        Pos2::new(book_rect.right(), full_rect.top()),
                        full_rect.max,
                    ))
                } else if !use_two_col && want_margin {
                    let avail_right = full_rect.right() - single_col_right_edge - 24.0;
                    if avail_right >= 164.0 {
                        let mw = avail_right.min(256.0);
                        Some(Rect::from_min_max(
                            Pos2::new(single_col_right_edge + 20.0, full_rect.top()),
                            Pos2::new(single_col_right_edge + 20.0 + mw, full_rect.bottom()),
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                };

                // P1-15: Record whether the right-margin lane ACTUALLY fit this frame so clicking
                // "笔记" in a narrow window or split pane automatically falls back to the floating bubble!
                self.tabs[self.active_tab].last_margin_lane_available = margin_rect.is_some();
                if margin_rect.is_none()
                    && let Some(edit_id) = self.reading_margin_editing_id.take()
                {
                    let fallback_r = Rect::from_center_size(
                        Pos2::new(book_rect.center().x, book_rect.top() + 120.0),
                        Vec2::new(160.0, 24.0),
                    );
                    self.reading_inspect_anno = Some((edit_id, fallback_r));
                    self.reading_focus_note_id = Some(edit_id);
                }

                if want_margin
                    && let Some(mrect) = margin_rect
                    && (!anno_screen_y.is_empty() || !visible_footnotes.is_empty())
                {
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt(("rm_right_notes", doc_id))
                            .max_rect(mrect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            ui.set_clip_rect(mrect);
                            self.render_reading_right_notes_panel(
                                ui,
                                pal,
                                &rc,
                                mrect,
                                &anno_screen_y,
                                &visible_footnotes,
                                is_en,
                            );
                        },
                    );
                } else {
                    self.reading_hovered_anno = None;
                }
            });

        if trigger_immersive {
            self.maybe_engage_auto_immersive(&ctx);
        }

        // Decode newly-visible EPUB/Markdown embedded images into GPU textures (LRU capped at 32)
        for img_id in decode_flow_images {
            if self.tabs[self.active_tab].flow_textures.contains_key(&img_id) {
                continue;
            }
            if let Some(bytes) = flow.images.get(&img_id)
                && let Ok(decoded) = decode_raster_image(bytes, 32 * 1024 * 1024)
            {
                let (w, h, rgba, _) =
                    prepare_page_image_for_canvas(decoded, 1600, PaperTone::PureWhite, true);
                if w > 0 && h > 0 {
                    let ci = ColorImage::from_rgba_premultiplied([w, h], &rgba);
                    let tex = ctx.load_texture(
                        format!("flow_img_{doc_id}_{img_id}"),
                        ci,
                        TextureOptions::LINEAR,
                    );
                    let tab = &mut self.tabs[self.active_tab];
                    // Proper LRU eviction (cap 48) instead of clearing all visible textures at 32!
                    while tab.flow_textures.len() >= 48 {
                        let oldest = tab
                            .flow_textures
                            .iter()
                            .min_by_key(|(_, (_, last_f))| *last_f)
                            .map(|(k, _)| k.clone());
                        if let Some(k) = oldest {
                            tab.flow_textures.remove(&k);
                        } else {
                            break;
                        }
                    }
                    tab.flow_textures.insert(img_id, (tex, self.frame_counter));
                }
            }
        }

        for pg in req_reflow_pages {
            self.engine.send(EngineCommand::ReflowPdfPage { doc_id, page: pg });
        }
        for (slice_id, page, norm_rect, target_w_px) in req_slices {
            self.engine.send(EngineCommand::RenderFlowSlice {
                doc_id,
                slice_id,
                page,
                norm_rect,
                target_w_px,
                paper_tone: tone,
            });
        }

        if clear_sync {
            let tab = &mut self.tabs[self.active_tab];
            tab.pending_flow_sync = None;
            tab.pending_nav = None;
        }
        if let Some((vis_pg, vis_y)) = first_visible_anchor {
            let tab = &mut self.tabs[self.active_tab];
            if !suppress_locator_writeback {
                tab.last_flow_anchor = (vis_pg, vis_y);
                if let Some((fbi, fchar)) = first_visible_block
                    && let Some(mut loc) = ContentLocator::from_flow_position(&flow, fbi, fchar)
                {
                    loc.scroll_y = tab.reading_scroll_y;
                    tab.current_locator = Some(loc);
                }
            }
            if !ctx.egui_wants_keyboard_input() && vis_pg != tab.current_page {
                tab.current_page = vis_pg;
                tab.page_input = (vis_pg + 1).to_string();
            }
        }

        if let Some((pg, yn)) = jump_to_original {
            let tab = &mut self.tabs[self.active_tab];
            tab.reading_mode = false;
            tab.arm_return_prompt(ReturnPromptKind::ReadingMode, pg, now_t, is_en);
            self.immersive_engaged = false;
            self.reading_selection = None;
            tab.jump_to_target(pg, yn);
        }
        if let Some(bi) = jump_to_block
            && let Some(blk) = flow.blocks.get(bi)
        {
            let target_visible = rendered_slices.iter().any(|s| s.block_idx == bi);
            let a = blk.anchor();
            let tab = &mut self.tabs[self.active_tab];
            if !target_visible {
                tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, a.page, now_t, is_en);
            }
            let dest_loc = ContentLocator::from_flow_position(&flow, bi, 0)
                .unwrap_or_else(|| ContentLocator::from_page_y(a.page, a.norm_rect.y0));
            tab.request_navigation(dest_loc, NavigationPriority::ExplicitUserJump, true);
        }
        if let Some((pg, yn)) = jump_to_page {
            let tab = &mut self.tabs[self.active_tab];
            if pg != tab.current_page || (yn - tab.last_flow_anchor.1).abs() > 0.35 {
                tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, pg, now_t, is_en);
            }
            tab.request_navigation(
                ContentLocator::from_page_y(pg, yn),
                NavigationPriority::ExplicitUserJump,
                true,
            );
        }
        if let Some(url) = open_uri {
            let _ = crate::sys_integration::open_external_url(&url);
        }
        if let Some((path, frag_opt)) = open_local_file {
            if path.exists() {
                self.open_file_path(path);
                if let Some(frag) = frag_opt
                    && let Some(tab) = self.current_tab_mut()
                {
                    if let Some(ref loaded_flow) = tab.flow_doc {
                        if let Some(bi) = find_heading_block_by_fragment(loaded_flow, &frag)
                            && let Some(loc) = ContentLocator::from_flow_position(loaded_flow, bi, 0)
                        {
                            tab.request_navigation(loc, NavigationPriority::ExplicitUserJump, true);
                        }
                    } else {
                        tab.pending_heading_fragment = Some(frag);
                    }
                }
            } else {
                self.show_toast(
                    &ctx,
                    if is_en {
                        format!("Linked file not found: {}", path.display())
                    } else {
                        format!("未找到关联文档：{}", path.display())
                    },
                );
            }
        }
        if let Some((fn_text, pos)) = open_footnote {
            self.reading_footnote_preview = Some((fn_text, pos));
        }

        self.show_reading_selection_bar(&ctx, pal, &flow, is_pdf);
        self.show_reading_anno_inspector(&ctx, pal, is_pdf);
        self.show_reading_footnote_popover(&ctx, pal);
        self.show_reading_dock_popover(&ctx, pal);
        self.show_return_origin_pill(&ctx, pal, pill_bounds_rect, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_book_column(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        rc: &ReadingColors,
        typo: &crate::settings::ReadingTypography,
        flow: &FlowDocument,
        col: &BookColumn,
        col_rect: Rect,
        is_pdf: bool,
        is_en: bool,
        ppp: f32,
        search_q: &str,
        hovered_anno_id: Option<u64>,
        rendered_slices: &mut Vec<RenderedTextSlice>,
        anno_screen_y: &mut HashMap<u64, f32>,
        req_slices: &mut Vec<(String, usize, NormRect, u16)>,
        decode_flow_images: &mut Vec<String>,
        jump_to_original: &mut Option<(usize, f32)>,
    ) {
        let col_w = col_rect.width();
        let doc_id = self.tabs[self.active_tab].doc_id;

        for (si, slice) in col.slices.iter().enumerate() {
            match slice {
                BookSlice::TextRows {
                    block_idx,
                    kind,
                    galley,
                    row_start,
                    row_end,
                    y_offset,
                    height,
                    top_space,
                    indent,
                    prefix,
                } => {
                    if *top_space > 0.0 {
                        ui.add_space(*top_space);
                    }
                    let (r, _) =
                        ui.allocate_exact_size(Vec2::new(col_w, *height), Sense::hover());
                    let p = ui.painter();

                    if *kind == TextSliceKind::Quote {
                        p.rect_filled(
                            r.expand2(Vec2::new(0.0, 2.0)),
                            CONTROL_RADIUS,
                            with_alpha_factor(rc.code_bg, if rc.dark_paper { 0.55 } else { 0.48 }),
                        );
                        p.line_segment(
                            [
                                Pos2::new(r.left() + 4.0, r.top() + 3.0),
                                Pos2::new(r.left() + 4.0, r.bottom() - 3.0),
                            ],
                            Stroke::new(2.4, rc.quote_bar),
                        );
                    }
                    if let Some(pref) = prefix
                        && *row_start == 0
                    {
                        p.text(
                            Pos2::new(
                                r.left() + (*indent - 18.0).max(0.0),
                                r.top() + typo.font_size * 0.55,
                            ),
                            Align2::LEFT_CENTER,
                            pref,
                            reading_font_named(typo.font_size, typo.resolved_font_family(), false),
                            rc.ink_muted,
                        );
                    }

                    let galley_origin = Pos2::new(r.left() + *indent, r.top() - *y_offset);
                    let text_clip = Rect::from_min_max(
                        Pos2::new(r.left() + *indent - 2.0, r.top() - 1.0),
                        Pos2::new(r.right() + 2.0, r.bottom() + 2.0),
                    );
                    let blk = &flow.blocks[*block_idx];
                    let live_annos: Vec<LiveAnnoSpan> = self.tabs[self.active_tab]
                        .annotation_resolver
                        .spans_for_block(*block_idx)
                        .to_vec();

                    // 1) Paint smooth seam-free highlight fills & cross-style search hits BEHIND text
                    paint_live_annotation_fills(
                        &p.with_clip_rect(text_clip),
                        galley,
                        galley_origin,
                        *row_start,
                        *row_end,
                        &live_annos,
                        hovered_anno_id,
                        rc.dark_paper,
                        anno_screen_y,
                    );
                    if !search_q.is_empty() {
                        paint_live_search_highlights(
                            &p.with_clip_rect(text_clip),
                            galley,
                            galley_origin,
                            *row_start,
                            *row_end,
                            &blk.plain_text(),
                            search_q,
                            rc.search_hl,
                        );
                    }

                    // 2) Paint crisp book text galley
                    p.with_clip_rect(text_clip).galley(
                        galley_origin,
                        galley.clone(),
                        rc.ink_primary,
                    );

                    // 3) Paint understated dashed underlines (notes) / solid underlines / strikeouts OVER baseline
                    paint_live_annotation_strokes(
                        &p.with_clip_rect(text_clip),
                        galley,
                        galley_origin,
                        *row_start,
                        *row_end,
                        &live_annos,
                        hovered_anno_id,
                        anno_screen_y,
                    );

                    let has_link = blk
                        .runs()
                        .is_some_and(|rs| rs.iter().any(|run| run.link.is_some()));
                    rendered_slices.push(RenderedTextSlice {
                        block_idx: *block_idx,
                        galley: galley.clone(),
                        galley_origin,
                        clip_rect: text_clip,
                        row_start: *row_start,
                        row_end: *row_end,
                        annos: live_annos,
                        has_link,
                    });

                    // Match `paginate_flow_document` 1:1 (only add gap after final slice of a block!)
                    let para_gap = two_col_para_gap(typo);
                    if *row_end >= galley.rows.len() {
                        ui.add_space(para_gap);
                    }
                }
                BookSlice::Atomic { block_idx, height } => {
                    let blk = &flow.blocks[*block_idx];
                    self.render_atomic_block(
                        ui,
                        pal,
                        rc,
                        typo,
                        flow,
                        doc_id,
                        *block_idx,
                        si,
                        blk,
                        col_w,
                        *height,
                        is_pdf,
                        is_en,
                        ppp,
                        search_q,
                        req_slices,
                        decode_flow_images,
                        jump_to_original,
                    );
                    ui.add_space((typo.font_size * 0.45).clamp(6.0, 14.0));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_single_col_block(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        rc: &ReadingColors,
        typo: &crate::settings::ReadingTypography,
        flow: &FlowDocument,
        bi: usize,
        blk: &FlowBlock,
        col_w: f32,
        is_pdf: bool,
        is_en: bool,
        ppp: f32,
        search_q: &str,
        viewport_clip: Rect,
        hovered_anno_id: Option<u64>,
        rendered_slices: &mut Vec<RenderedTextSlice>,
        anno_screen_y: &mut HashMap<u64, f32>,
        req_slices: &mut Vec<(String, usize, NormRect, u16)>,
        decode_flow_images: &mut Vec<String>,
        jump_to_original: &mut Option<(usize, f32)>,
    ) -> egui::Response {
        let doc_id = self.tabs[self.active_tab].doc_id;
        let family = typo.resolved_font_family();
        match blk {
            FlowBlock::PageMarker { page } => {
                let loaded = !is_pdf
                    || self.tabs[self.active_tab]
                        .pdf_reflow_pages
                        .contains_key(page);
                if *page == 0 && loaded {
                    return ui
                        .allocate_exact_size(Vec2::new(col_w, 4.0), Sense::hover())
                        .1;
                }
                ui.add_space(6.0);
                let (mr, resp) = ui.allocate_exact_size(Vec2::new(col_w, 28.0), Sense::click());
                let lbl = if !loaded {
                    if is_en {
                        format!("Page {} · Loading…", page + 1)
                    } else {
                        format!("第 {} 页 · 正在排版…", page + 1)
                    }
                } else if is_pdf && resp.hovered() {
                    if is_en {
                        format!("Page {} · View Original", page + 1)
                    } else {
                        format!("第 {} 页 · 查看原版", page + 1)
                    }
                } else if is_en {
                    format!("Page {}", page + 1)
                } else {
                    format!("第 {} 页", page + 1)
                };
                let p = ui.painter();
                let tw = p
                    .layout_no_wrap(lbl.clone(), tabular_caption(), rc.ink_muted)
                    .size()
                    .x;
                let pill_w = tw + 18.0;
                let pill_r = Rect::from_center_size(mr.center(), Vec2::new(pill_w, 20.0));
                let cy = mr.center().y;
                if pill_r.left() > mr.left() + 14.0 {
                    p.line_segment(
                        [Pos2::new(mr.left(), cy), Pos2::new(pill_r.left() - 10.0, cy)],
                        Stroke::new(crate::theme::HAIRLINE_WIDTH, with_alpha_factor(rc.divider, 0.72)),
                    );
                    p.line_segment(
                        [Pos2::new(pill_r.right() + 10.0, cy), Pos2::new(mr.right(), cy)],
                        Stroke::new(crate::theme::HAIRLINE_WIDTH, with_alpha_factor(rc.divider, 0.72)),
                    );
                }
                if is_pdf && resp.hovered() {
                    p.rect_filled(pill_r, PILL_RADIUS, pal.brand_accent_soft);
                }
                p.text(
                    mr.center(),
                    Align2::CENTER_CENTER,
                    lbl,
                    tabular_caption(),
                    if is_pdf && resp.hovered() {
                        pal.accent_ink
                    } else {
                        with_alpha_factor(rc.ink_muted, 0.72)
                    },
                );
                if is_pdf {
                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if is_en {
                            "Switch to original PDF page"
                        } else {
                            "切回原版 PDF 查看此页"
                        });
                    if resp.clicked() {
                        *jump_to_original = Some((*page, 0.0));
                    }
                    resp
                } else {
                    resp
                }
            }
            FlowBlock::Heading { level, runs, .. } => {
                let (mult, top_sp, bot_sp, draw_rule) = match level {
                    1 => (1.50, 26.0, 10.0, true),
                    2 => (1.28, 20.0, 6.0, false),
                    3 => (1.14, 14.0, 3.0, false),
                    _ => (1.05, 8.0, 2.0, false),
                };
                let sz = (typo.font_size * mult).clamp(15.5, 40.0);
                let h_ink = if *level >= 4 { rc.ink_secondary } else { rc.ink_primary };
                ui.add_space(top_sp);
                let job = build_flow_layout_job(
                    runs,
                    sz,
                    family,
                    true,
                    typo.line_height * 0.84,
                    h_ink,
                    pal.accent_ink,
                    rc.code_bg,
                    rc.search_hl,
                    search_q,
                    col_w,
                );
                let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                let rule_h = if draw_rule { 10.0 } else { 0.0 };
                let (r, resp) = ui.allocate_exact_size(
                    Vec2::new(col_w, galley.size().y + rule_h),
                    Sense::hover(),
                );
                if r.intersects(viewport_clip) {
                    let live_annos: Vec<LiveAnnoSpan> = self.tabs[self.active_tab]
                        .annotation_resolver
                        .spans_for_block(bi)
                        .to_vec();
                    let row_end = galley.rows.len();
                    let clip_p = ui.painter().with_clip_rect(r.intersect(viewport_clip).expand(2.0));
                    paint_live_annotation_fills(
                        &clip_p,
                        &galley,
                        r.min,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        rc.dark_paper,
                        anno_screen_y,
                    );
                    if !search_q.is_empty() {
                        paint_live_search_highlights(
                            &clip_p,
                            &galley,
                            r.min,
                            0,
                            row_end,
                            &blk.plain_text(),
                            search_q,
                            rc.search_hl,
                        );
                    }
                    clip_p.galley(r.min, galley.clone(), h_ink);
                    paint_live_annotation_strokes(
                        &clip_p,
                        &galley,
                        r.min,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        anno_screen_y,
                    );
                    if draw_rule {
                        let ry = r.bottom() - 2.0;
                        clip_p.line_segment(
                            [Pos2::new(r.left(), ry), Pos2::new(r.right(), ry)],
                            Stroke::new(crate::theme::HAIRLINE_WIDTH, rc.divider),
                        );
                    }
                    rendered_slices.push(RenderedTextSlice {
                        block_idx: bi,
                        galley,
                        galley_origin: r.min,
                        clip_rect: r.intersect(viewport_clip),
                        row_start: 0,
                        row_end,
                        annos: live_annos,
                        has_link: runs.iter().any(|run| run.link.is_some()),
                    });
                }
                if bot_sp > 0.0 {
                    ui.add_space(bot_sp);
                }
                resp
            }
            FlowBlock::Paragraph { runs, .. } => {
                let job = build_flow_layout_job_indented(
                    runs,
                    typo.font_size,
                    family,
                    false,
                    typo.line_height,
                    rc.ink_primary,
                    pal.accent_ink,
                    rc.code_bg,
                    rc.search_hl,
                    search_q,
                    col_w,
                    if typo.first_line_indent { typo.font_size * 2.0 } else { 0.0 },
                );
                let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                let (r, resp) =
                    ui.allocate_exact_size(Vec2::new(col_w, galley.size().y), Sense::hover());
                if r.intersects(viewport_clip) {
                    let live_annos: Vec<LiveAnnoSpan> = self.tabs[self.active_tab]
                        .annotation_resolver
                        .spans_for_block(bi)
                        .to_vec();
                    let row_end = galley.rows.len();
                    let clip_p = ui.painter().with_clip_rect(r.intersect(viewport_clip).expand(2.0));
                    paint_live_annotation_fills(
                        &clip_p,
                        &galley,
                        r.min,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        rc.dark_paper,
                        anno_screen_y,
                    );
                    if !search_q.is_empty() {
                        paint_live_search_highlights(
                            &clip_p,
                            &galley,
                            r.min,
                            0,
                            row_end,
                            &blk.plain_text(),
                            search_q,
                            rc.search_hl,
                        );
                    }
                    clip_p.galley(r.min, galley.clone(), rc.ink_primary);
                    paint_live_annotation_strokes(
                        &clip_p,
                        &galley,
                        r.min,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        anno_screen_y,
                    );
                    rendered_slices.push(RenderedTextSlice {
                        block_idx: bi,
                        galley,
                        galley_origin: r.min,
                        clip_rect: r.intersect(viewport_clip),
                        row_start: 0,
                        row_end,
                        annos: live_annos,
                        has_link: runs.iter().any(|run| run.link.is_some()),
                    });
                }
                resp
            }
            FlowBlock::Quote { runs, .. } => {
                let pad_left = 18.0;
                let pad_right = 14.0;
                let pad_v = 11.0;
                let job = build_flow_layout_job(
                    runs,
                    (typo.font_size * 0.95).max(13.0),
                    family,
                    false,
                    typo.line_height * 0.98,
                    rc.ink_secondary,
                    pal.accent_ink,
                    rc.code_bg,
                    rc.search_hl,
                    search_q,
                    (col_w - pad_left - pad_right).max(160.0),
                );
                let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                let (r, resp) = ui.allocate_exact_size(
                    Vec2::new(col_w, galley.size().y + pad_v * 2.0),
                    Sense::hover(),
                );
                if r.intersects(viewport_clip) {
                    let live_annos: Vec<LiveAnnoSpan> = self.tabs[self.active_tab]
                        .annotation_resolver
                        .spans_for_block(bi)
                        .to_vec();
                    let row_end = galley.rows.len();
                    let p = ui.painter();
                    p.rect_filled(
                        r,
                        CONTROL_RADIUS,
                        with_alpha_factor(rc.code_bg, if rc.dark_paper { 0.58 } else { 0.48 }),
                    );
                    p.line_segment(
                        [
                            Pos2::new(r.left() + 5.0, r.top() + 8.0),
                            Pos2::new(r.left() + 5.0, r.bottom() - 8.0),
                        ],
                        Stroke::new(2.5, rc.quote_bar),
                    );
                    let origin = Pos2::new(r.left() + pad_left, r.top() + pad_v);
                    let clip_p = p.with_clip_rect(r.intersect(viewport_clip).expand(2.0));
                    paint_live_annotation_fills(
                        &clip_p,
                        &galley,
                        origin,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        rc.dark_paper,
                        anno_screen_y,
                    );
                    if !search_q.is_empty() {
                        paint_live_search_highlights(
                            &clip_p,
                            &galley,
                            origin,
                            0,
                            row_end,
                            &blk.plain_text(),
                            search_q,
                            rc.search_hl,
                        );
                    }
                    clip_p.galley(origin, galley.clone(), rc.ink_secondary);
                    paint_live_annotation_strokes(
                        &clip_p,
                        &galley,
                        origin,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        anno_screen_y,
                    );
                    rendered_slices.push(RenderedTextSlice {
                        block_idx: bi,
                        galley,
                        galley_origin: origin,
                        clip_rect: r.intersect(viewport_clip),
                        row_start: 0,
                        row_end,
                        annos: live_annos,
                        has_link: runs.iter().any(|run| run.link.is_some()),
                    });
                }
                resp
            }
            FlowBlock::ListItem {
                depth,
                ordered,
                checked,
                runs,
                ..
            } => {
                let indent = 22.0 + (*depth as f32) * 18.0;
                let marker = if let Some(chk) = checked {
                    if *chk { "☑" } else { "☐" }.to_owned()
                } else if let Some(n) = ordered {
                    format!("{n}.")
                } else {
                    "•".to_owned()
                };
                let job = build_flow_layout_job(
                    runs,
                    typo.font_size,
                    family,
                    false,
                    typo.line_height,
                    rc.ink_primary,
                    pal.accent_ink,
                    rc.code_bg,
                    rc.search_hl,
                    search_q,
                    (col_w - indent).max(140.0),
                );
                let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                let (r, resp) =
                    ui.allocate_exact_size(Vec2::new(col_w, galley.size().y), Sense::hover());
                if r.intersects(viewport_clip) {
                    let live_annos: Vec<LiveAnnoSpan> = self.tabs[self.active_tab]
                        .annotation_resolver
                        .spans_for_block(bi)
                        .to_vec();
                    let row_end = galley.rows.len();
                    ui.painter().text(
                        Pos2::new(r.left() + (indent - 18.0).max(0.0), r.top() + typo.font_size * 0.55),
                        Align2::LEFT_CENTER,
                        marker,
                        reading_font_named(typo.font_size, family, false),
                        rc.ink_muted,
                    );
                    let origin = Pos2::new(r.left() + indent, r.top());
                    let clip_p = ui.painter().with_clip_rect(r.intersect(viewport_clip).expand(2.0));
                    paint_live_annotation_fills(
                        &clip_p,
                        &galley,
                        origin,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        rc.dark_paper,
                        anno_screen_y,
                    );
                    clip_p.galley(origin, galley.clone(), rc.ink_primary);
                    paint_live_annotation_strokes(
                        &clip_p,
                        &galley,
                        origin,
                        0,
                        row_end,
                        &live_annos,
                        hovered_anno_id,
                        anno_screen_y,
                    );
                    rendered_slices.push(RenderedTextSlice {
                        block_idx: bi,
                        galley,
                        galley_origin: origin,
                        clip_rect: r.intersect(viewport_clip),
                        row_start: 0,
                        row_end,
                        annos: live_annos,
                        has_link: runs.iter().any(|run| run.link.is_some()),
                    });
                }
                resp
            }
            _ => {
                let est_h = match blk {
                    FlowBlock::Figure { aspect_ratio, .. } => {
                        (col_w.min(680.0) / aspect_ratio.max(0.2)).clamp(56.0, 520.0)
                    }
                    _ => 0.0,
                };
                self.render_atomic_block(
                    ui,
                    pal,
                    rc,
                    typo,
                    flow,
                    doc_id,
                    bi,
                    0,
                    blk,
                    col_w,
                    est_h,
                    is_pdf,
                    is_en,
                    ppp,
                    search_q,
                    req_slices,
                    decode_flow_images,
                    jump_to_original,
                )
            }
        }
    }

    /// Unified native character-level drag selection, double-click word select, link/footnote click,
    /// existing-annotation click-to-inspect, and crisp translucent selection rectangle rendering.
    #[allow(clippy::too_many_arguments)]
    fn handle_reading_text_selection(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        flow: &FlowDocument,
        book_rect: Rect,
        slices: &[RenderedTextSlice],
        jump_to_block: &mut Option<usize>,
        jump_to_page: &mut Option<(usize, f32)>,
        open_uri: &mut Option<String>,
        open_local_file: &mut Option<(PathBuf, Option<String>)>,
        open_footnote: &mut Option<(String, Pos2)>,
    ) {
        let ctx = ui.ctx();
        let (hover_pos, primary_pressed, primary_down, primary_released, double_clicked) =
            ctx.input(|i| {
                (
                    i.pointer.hover_pos(),
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.primary_released(),
                    i.pointer.button_double_clicked(PointerButton::Primary),
                )
            });

        let pointer_on_overlay = hover_pos.is_some_and(|p| {
            ctx.layer_id_at(p)
                .is_some_and(|l| matches!(l.order, Order::Foreground | Order::Tooltip | Order::Middle))
        });

        let blocking = self.has_blocking_overlay() || self.toolbar_dropdown.is_some();

        // 1) Cursor feedback
        if !blocking
            && !pointer_on_overlay
            && let Some(hp) = hover_pos
            && book_rect.contains(hp)
            && let Some(slice) = find_slice_containing(slices, hp)
        {
            let hit_char: usize = slice
                .galley
                .cursor_from_pos(hp - slice.galley_origin)
                .index
                .into();
            let over_anno = find_anno_at_char(slice, hit_char).is_some();
            if slice.has_link || over_anno {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            } else {
                ctx.set_cursor_icon(CursorIcon::Text);
            }
        }

        // 2) Pointer down
        if !blocking
            && !pointer_on_overlay
            && primary_pressed
            && let Some(hp) = hover_pos
            && book_rect.contains(hp)
        {
            self.reading_footnote_preview = None;
            if let Some(slice) = find_slice_containing(slices, hp) {
                let char_idx: usize = slice
                    .galley
                    .cursor_from_pos(hp - slice.galley_origin)
                    .index
                    .into();
                if double_clicked {
                    let (w0, w1) = expand_word_bounds(slice.galley.text(), char_idx);
                    if w0 < w1 {
                        self.reading_inspect_anno = None;
                        self.reading_drag_origin = None;
                        self.reading_selection = Some(ReadingSelection {
                            anchor: FlowTextPos {
                                block_idx: slice.block_idx,
                                char_idx: w0,
                            },
                            head: FlowTextPos {
                                block_idx: slice.block_idx,
                                char_idx: w1,
                            },
                            dragging: false,
                            toolbar_anchor: None,
                            selection_rect: None,
                            release_pos: Some(hp),
                        });
                    }
                } else {
                    self.reading_inspect_anno = None;
                    self.reading_drag_origin = Some(hp);
                    let pos = FlowTextPos {
                        block_idx: slice.block_idx,
                        char_idx,
                    };
                    self.reading_selection = Some(ReadingSelection {
                        anchor: pos,
                        head: pos,
                        dragging: true,
                        toolbar_anchor: None,
                        selection_rect: None,
                        release_pos: None,
                    });
                }
            } else {
                self.reading_selection = None;
                self.reading_drag_origin = None;
            }
        }

        // 3) Active drag update
        if primary_down
            && self.reading_selection.as_ref().is_some_and(|s| s.dragging)
            && let Some(hp) = hover_pos
        {
            let moved_enough = self
                .reading_drag_origin
                .is_none_or(|orig| (hp - orig).length() > 3.0);
            if moved_enough && let Some(slice) = find_closest_slice(slices, hp) {
                let char_idx: usize = slice
                    .galley
                    .cursor_from_pos(hp - slice.galley_origin)
                    .index
                    .into();
                if let Some(sel) = &mut self.reading_selection {
                    sel.head = FlowTextPos {
                        block_idx: slice.block_idx,
                        char_idx,
                    };
                }
                ctx.set_cursor_icon(CursorIcon::Text);
            }
        }

        // 4) Pointer release: finalize real drag OR handle link / footnote / existing annotation click
        if primary_released
            && self.reading_selection.as_ref().is_some_and(|s| s.dragging)
        {
            let sel = self.reading_selection.take().unwrap();
            self.reading_drag_origin = None;
            if !sel.is_empty() {
                self.reading_selection = Some(ReadingSelection {
                    dragging: false,
                    release_pos: hover_pos,
                    ..sel
                });
            } else if let Some(hp) = hover_pos
                && !pointer_on_overlay
                && let Some(slice) = find_slice_containing(slices, hp)
            {
                let hit_char: usize = slice
                    .galley
                    .cursor_from_pos(hp - slice.galley_origin)
                    .index
                    .into();
                let blk = &flow.blocks[slice.block_idx];
                if let Some(link) = find_link_at_char(blk, hit_char) {
                    match link {
                        FlowLinkTarget::Footnote(key) => {
                            if let Some(body) = flow.footnotes.get(key) {
                                *open_footnote = Some((body.clone(), hp));
                            }
                        }
                        FlowLinkTarget::Block(bi) => {
                            // If target block is a short footnote/endnote, preview it in place!
                            if let Some(tb) = flow.blocks.get(*bi) {
                                let txt = tb.plain_text();
                                let cur_pg = blk.anchor().page;
                                if tb.anchor().page != cur_pg && txt.chars().count() <= 320 && !txt.trim().is_empty() {
                                    *open_footnote = Some((txt, hp));
                                } else {
                                    *jump_to_block = Some(*bi);
                                }
                            }
                        }
                        FlowLinkTarget::Page { page, y_norm } => *jump_to_page = Some((*page, *y_norm)),
                        FlowLinkTarget::Uri(u) => *open_uri = Some(u.clone()),
                        FlowLinkTarget::HeadingFragment(frag) => {
                            if let Some(bi) = find_heading_block_by_fragment(flow, frag) {
                                *jump_to_block = Some(bi);
                            }
                        }
                        FlowLinkTarget::LocalFile(p) => *open_local_file = Some((p.clone(), None)),
                        FlowLinkTarget::LocalFileWithFragment { path, fragment } => {
                            *open_local_file = Some((path.clone(), Some(fragment.clone())));
                        }
                    }
                } else if let Some(aid) = find_anno_at_char(slice, hit_char) {
                    // Compute exact screen bounding rect of the clicked annotation so the note card avoids it!
                    let mut anno_bounds: Option<Rect> = None;
                    for sl in slices {
                        for sp in &sl.annos {
                            if sp.anno_id == aid {
                                for r in galley_span_rects(
                                    &sl.galley,
                                    sl.galley_origin,
                                    sl.row_start,
                                    sl.row_end,
                                    sp.char_start,
                                    sp.char_end,
                                ) {
                                    let cr = r.intersect(sl.clip_rect);
                                    if cr.is_positive() {
                                        anno_bounds = Some(anno_bounds.map_or(cr, |b| b.union(cr)));
                                    }
                                }
                            }
                        }
                    }
                    let passage_r = anno_bounds.unwrap_or_else(|| {
                        Rect::from_center_size(hp, Vec2::new(140.0, 24.0))
                    });
                    self.on_click_reading_annotation(aid, passage_r);
                }
            }
        }

        // 5) Paint crisp selection rectangles, capture full passage bounding rect,
        //    and anchor the selection capsule naturally near the pointer release location!
        if let Some(sel) = &mut self.reading_selection
            && !sel.is_empty()
        {
            let (lo, hi) = sel.ordered();
            let p = ui.painter();
            let mut first_rect: Option<Rect> = None;
            let mut union_rect: Option<Rect> = None;

            for slice in slices {
                if slice.block_idx < lo.block_idx || slice.block_idx > hi.block_idx {
                    continue;
                }
                let total_chars = slice.galley.text().chars().count();
                let c0 = if slice.block_idx == lo.block_idx {
                    lo.char_idx.min(total_chars)
                } else {
                    0
                };
                let c1 = if slice.block_idx == hi.block_idx {
                    hi.char_idx.min(total_chars)
                } else {
                    total_chars
                };
                if c0 >= c1 {
                    continue;
                }
                let clip_p = p.with_clip_rect(slice.clip_rect);
                for sel_r in galley_span_rects(
                    &slice.galley,
                    slice.galley_origin,
                    slice.row_start,
                    slice.row_end,
                    c0,
                    c1,
                ) {
                    clip_p.rect_filled(sel_r, 2.0, pal.selection_fill);
                    let cr = sel_r.intersect(slice.clip_rect);
                    if cr.is_positive() {
                        if first_rect.is_none() {
                            first_rect = Some(cr);
                        }
                        union_rect = Some(union_rect.map_or(cr, |u| u.union(cr)));
                    }
                }
            }
            sel.selection_rect = union_rect;
            if let Some(ur) = union_rect {
                let anchor_pt = if let Some(rp) = sel.release_pos {
                    Pos2::new(rp.x.clamp(ur.left(), ur.right()), ur.top())
                } else if let Some(fr) = first_rect {
                    Pos2::new(fr.center().x, fr.top())
                } else {
                    Pos2::new(ur.center().x, ur.top())
                };
                sel.toolbar_anchor = Some(anchor_pt);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_atomic_block(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        rc: &ReadingColors,
        typo: &crate::settings::ReadingTypography,
        flow: &FlowDocument,
        doc_id: u64,
        bi: usize,
        slot: usize,
        blk: &FlowBlock,
        col_w: f32,
        target_h: f32,
        is_pdf: bool,
        is_en: bool,
        ppp: f32,
        search_q: &str,
        req_slices: &mut Vec<(String, usize, NormRect, u16)>,
        decode_flow_images: &mut Vec<String>,
        jump_to_original: &mut Option<(usize, f32)>,
    ) -> egui::Response {
        let family = typo.resolved_font_family();
        match blk {
            FlowBlock::Divider { .. } => {
                let (dr, resp) = ui.allocate_exact_size(Vec2::new(col_w, 16.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        Pos2::new(dr.center().x - col_w * 0.22, dr.center().y),
                        Pos2::new(dr.center().x + col_w * 0.22, dr.center().y),
                    ],
                    Stroke::new(crate::theme::HAIRLINE_WIDTH, rc.divider),
                );
                resp
            }
            FlowBlock::Callout {
                kind, title, runs, ..
            } => {
                let accent = match kind.to_ascii_lowercase().as_str() {
                    "warning" | "caution" | "danger" | "important" => AnnoColor::Rose.swatch(),
                    "tip" | "hint" | "success" => AnnoColor::Sage.swatch(),
                    "question" | "faq" | "quote" => AnnoColor::Lavender.swatch(),
                    _ => pal.brand_accent,
                };
                Frame::NONE
                    .fill(with_alpha_factor(accent, if rc.dark_paper { 0.12 } else { 0.07 }))
                    .corner_radius(CONTROL_RADIUS)
                    .stroke(Stroke::new(
                        crate::theme::HAIRLINE_WIDTH,
                        with_alpha_factor(accent, 0.35),
                    ))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width((col_w - 28.0).max(140.0));
                        let hdr = if title.trim().is_empty() {
                            kind.to_ascii_uppercase()
                        } else {
                            title.clone()
                        };
                        ui.label(
                            RichText::new(hdr)
                                .font(reading_font_named(
                                    (typo.font_size * 0.88).clamp(12.5, 20.0),
                                    family,
                                    true,
                                ))
                                .color(accent),
                        );
                        let job = build_flow_layout_job(
                            runs,
                            (typo.font_size * 0.94).clamp(12.5, 24.0),
                            family,
                            false,
                            typo.line_height * 0.94,
                            rc.ink_primary,
                            pal.accent_ink,
                            rc.code_bg,
                            rc.search_hl,
                            search_q,
                            (col_w - 30.0).max(120.0),
                        );
                        ui.add(egui::Label::new(job).selectable(true));
                    })
                    .response
            }
            FlowBlock::MathBlock { display_text, .. } => {
                let mut copy_math = false;
                let inner_w = (col_w - 32.0).max(140.0);
                let resp = Frame::NONE
                    .fill(with_alpha_factor(rc.code_bg, if rc.dark_paper { 0.72 } else { 0.62 }))
                    .corner_radius(CONTROL_RADIUS)
                    .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, with_alpha_factor(rc.divider, 0.75)))
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        ScrollArea::horizontal()
                            .id_salt(("flow_math_scroll", doc_id, bi, slot))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_min_width(inner_w);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(display_text)
                                                .font(reading_font_named(
                                                    (typo.font_size * 1.06).clamp(14.5, 26.0),
                                                    "serif",
                                                    false,
                                                ))
                                                .color(rc.ink_primary),
                                        )
                                        .selectable(true),
                                    );
                                });
                            });
                    })
                    .response;
                if resp.hovered() {
                    let c_r = Rect::from_min_size(
                        Pos2::new(resp.rect.right() - 28.0, resp.rect.top() + 6.0),
                        Vec2::splat(22.0),
                    );
                    let c_resp = ui
                        .interact(c_r, Id::new(("math_copy", doc_id, bi, slot)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if is_en { "Copy equation" } else { "复制公式" });
                    if c_resp.hovered() {
                        ui.painter().rect_filled(c_r, MICRO_RADIUS, pal.hover_gray);
                    }
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(c_r.center(), Vec2::splat(12.0)),
                        Icon::Copy,
                        if c_resp.hovered() { pal.ink_primary } else { rc.ink_muted },
                    );
                    if c_resp.clicked() {
                        copy_math = true;
                    }
                }
                if copy_math {
                    ui.ctx().copy_text(display_text.clone());
                    let msg = self.tr().toast_copied;
                    self.show_toast(ui.ctx(), msg);
                }
                resp
            }
            FlowBlock::CodeBlock { language, code, .. } => {
                let mut copy_code = false;
                let inner_w = (col_w - 24.0).max(140.0);
                let resp = Frame::NONE
                    .fill(rc.code_bg)
                    .corner_radius(CONTROL_RADIUS)
                    .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, rc.divider))
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        // Editorial code header bar: language label on left + subtle one-click copy button on right
                        ui.horizontal(|ui| {
                            let lang_lbl = if language.trim().is_empty() {
                                "code"
                            } else {
                                language.trim()
                            };
                            ui.label(
                                RichText::new(lang_lbl)
                                    .font(FontId::monospace(11.0))
                                    .color(rc.ink_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let cp_lbl = if is_en { "Copy" } else { "复制" };
                                let tw = ui
                                    .painter()
                                    .layout_no_wrap(cp_lbl.to_owned(), caption(), rc.ink_muted)
                                    .size()
                                    .x;
                                let (cr, cresp) = ui.allocate_exact_size(
                                    Vec2::new(tw + 24.0, 20.0),
                                    Sense::click(),
                                );
                                if cresp.hovered() {
                                    ui.painter().rect_filled(cr, MICRO_RADIUS, pal.hover_gray);
                                }
                                let ink = if cresp.hovered() {
                                    rc.ink_primary
                                } else {
                                    rc.ink_muted
                                };
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(cr.left() + 9.0, cr.center().y),
                                        Vec2::splat(11.0),
                                    ),
                                    Icon::Copy,
                                    ink,
                                );
                                ui.painter().text(
                                    Pos2::new(cr.left() + 18.0, cr.center().y),
                                    Align2::LEFT_CENTER,
                                    cp_lbl,
                                    caption(),
                                    ink,
                                );
                                if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    copy_code = true;
                                }
                            });
                        });
                        let (hr, _) = ui.allocate_exact_size(Vec2::new(inner_w, 5.0), Sense::hover());
                        ui.painter().line_segment(
                            [hr.left_center(), hr.right_center()],
                            Stroke::new(crate::theme::HAIRLINE_WIDTH, with_alpha_factor(rc.divider, 0.85)),
                        );
                        let code_sz = (typo.font_size * 0.82).clamp(11.5, 17.5);
                        let job = build_syntax_code_job(code, language, code_sz, rc);
                        ScrollArea::horizontal()
                            .id_salt(("flow_code_scroll", doc_id, bi, slot))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(job).selectable(true).extend());
                            });
                    })
                    .response;
                if copy_code {
                    ui.ctx().copy_text(code.clone());
                    let msg = self.tr().toast_copied;
                    self.show_toast(ui.ctx(), msg);
                }
                resp
            }
            FlowBlock::Table { headers, rows, .. } => {
                // Editorial Booktabs Three-Line Table with horizontal scrolling for wide tables (P1-23)!
                let cols = headers
                    .len()
                    .max(rows.iter().map(Vec::len).max().unwrap_or(1))
                    .max(1);
                // Minimum readable column width of 96px — wide tables scroll horizontally instead of crushing text!
                let cell_w = ((col_w - 16.0) / cols as f32).max(96.0);
                let cell_sz = (typo.font_size * 0.86).clamp(12.0, 19.0);
                Frame::NONE
                    .inner_margin(Margin::symmetric(0, 6))
                    .show(ui, |ui| {
                        ui.set_width(col_w);
                        ScrollArea::horizontal()
                            .id_salt(("flow_tbl_scroll", doc_id, bi, slot))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let tbl_w = (cell_w * cols as f32 + (cols.saturating_sub(1)) as f32 * 12.0)
                                    .max(col_w);
                                // Top booktabs rule (1.25px)
                                let (top_r, _) =
                                    ui.allocate_exact_size(Vec2::new(tbl_w, 2.0), Sense::hover());
                                ui.painter().line_segment(
                                    [top_r.left_center(), top_r.right_center()],
                                    Stroke::new(1.25, with_alpha_factor(rc.ink_secondary, 0.55)),
                                );

                                // Header row (only when explicit `<th>` / Markdown header exists!)
                                if !headers.is_empty() {
                                    Frame::NONE
                                        .fill(with_alpha_factor(rc.table_header_bg, 0.72))
                                        .inner_margin(Margin::symmetric(4, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal_top(|ui| {
                                                ui.spacing_mut().item_spacing.x = 12.0;
                                                for cell in headers {
                                                    let job = build_flow_layout_job(
                                                        cell,
                                                        cell_sz,
                                                        family,
                                                        true,
                                                        1.42,
                                                        rc.ink_primary,
                                                        pal.accent_ink,
                                                        rc.code_bg,
                                                        rc.search_hl,
                                                        search_q,
                                                        cell_w,
                                                    );
                                                    ui.allocate_ui_with_layout(
                                                        Vec2::new(cell_w, 0.0),
                                                        Layout::top_down(Align::Min),
                                                        |ui| {
                                                            ui.add(
                                                                egui::Label::new(job).selectable(true),
                                                            );
                                                        },
                                                    );
                                                }
                                            });
                                        });
                                    // Mid booktabs rule (0.8px)
                                    let (mid_r, _) =
                                        ui.allocate_exact_size(Vec2::new(tbl_w, 1.5), Sense::hover());
                                    ui.painter().line_segment(
                                        [mid_r.left_center(), mid_r.right_center()],
                                        Stroke::new(0.8, with_alpha_factor(rc.ink_secondary, 0.35)),
                                    );
                                }

                                // Data rows with subtle editorial alternating tint
                                for (ri, row) in rows.iter().enumerate() {
                                    let row_fill = if ri % 2 == 1 {
                                        with_alpha_factor(rc.code_bg, if rc.dark_paper { 0.34 } else { 0.32 })
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    Frame::NONE
                                        .fill(row_fill)
                                        .inner_margin(Margin::symmetric(4, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal_top(|ui| {
                                                ui.spacing_mut().item_spacing.x = 12.0;
                                                for ci in 0..cols {
                                                    ui.allocate_ui_with_layout(
                                                        Vec2::new(cell_w, 0.0),
                                                        Layout::top_down(Align::Min),
                                                        |ui| {
                                                            if let Some(cell) = row.get(ci) {
                                                                let job = build_flow_layout_job(
                                                                    cell,
                                                                    cell_sz,
                                                                    family,
                                                                    false,
                                                                    1.48,
                                                                    rc.ink_primary,
                                                                    pal.accent_ink,
                                                                    rc.code_bg,
                                                                    rc.search_hl,
                                                                    search_q,
                                                                    cell_w,
                                                                );
                                                                ui.add(
                                                                    egui::Label::new(job)
                                                                        .selectable(true),
                                                                );
                                                            }
                                                        },
                                                    );
                                                }
                                            });
                                        });
                                }

                                // Bottom booktabs rule (1.25px)
                                let (bot_r, _) =
                                    ui.allocate_exact_size(Vec2::new(tbl_w, 2.0), Sense::hover());
                                ui.painter().line_segment(
                                    [bot_r.left_center(), bot_r.right_center()],
                                    Stroke::new(1.25, with_alpha_factor(rc.ink_secondary, 0.55)),
                                );
                            });
                    })
                    .response
            }
            FlowBlock::Figure {
                image_id,
                caption,
                aspect_ratio,
                pdf_slice,
                ..
            } => {
                let cap_h = if caption.as_ref().is_some_and(|c| !c.trim().is_empty()) {
                    24.0
                } else {
                    0.0
                };
                let max_img_h = if target_h > 40.0 {
                    (target_h - cap_h).max(48.0)
                } else {
                    (col_w / aspect_ratio.max(0.2)).clamp(56.0, 480.0)
                };
                let est_w = (max_img_h * aspect_ratio.max(0.2)).min(col_w);
                let est_h = (est_w / aspect_ratio.max(0.2)).min(max_img_h);
                let (slot_r, resp) =
                    ui.allocate_exact_size(Vec2::new(col_w, est_h), Sense::click());
                let img_r = Rect::from_center_size(slot_r.center(), Vec2::new(est_w, est_h));

                if let Some((tex, _)) = self.tabs[self.active_tab].flow_textures.get(image_id) {
                    let tsz = tex.size_vec2();
                    let sc = (col_w / tsz.x.max(1.0)).min(est_h / tsz.y.max(1.0));
                    let draw_r = Rect::from_center_size(slot_r.center(), tsz * sc);
                    ui.painter().image(
                        tex.id(),
                        draw_r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().rect_stroke(
                        draw_r,
                        MICRO_RADIUS,
                        Stroke::new(crate::theme::HAIRLINE_WIDTH, rc.divider),
                        StrokeKind::Inside,
                    );
                } else {
                    ui.painter().rect_filled(img_r, CONTROL_RADIUS, rc.code_bg);
                    if ui.is_rect_visible(slot_r) {
                        if let Some((spg, srect)) = pdf_slice {
                            if self.tabs[self.active_tab]
                                .flow_slice_requested
                                .insert(image_id.clone())
                            {
                                let target_w =
                                    (col_w * ppp).round().clamp(480.0, 1800.0) as u16;
                                req_slices.push((image_id.clone(), *spg, *srect, target_w));
                            }
                        } else if flow.images.contains_key(image_id) {
                            decode_flow_images.push(image_id.clone());
                        }
                    }
                }
                if let Some(cap) = caption
                    && !cap.trim().is_empty()
                {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(cap)
                                .font(reading_font_named(
                                    (typo.font_size * 0.78).clamp(11.5, 15.0),
                                    family,
                                    false,
                                ))
                                .color(rc.ink_muted),
                        );
                    });
                }
                if let Some((spg, srect)) = pdf_slice {
                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if is_en {
                            "Click to inspect in original PDF"
                        } else {
                            "点击切回原版 PDF 查看原图"
                        });
                    if resp.clicked() {
                        *jump_to_original = Some((*spg, srect.y0));
                    }
                    resp
                } else {
                    let _ = is_pdf;
                    resp
                }
            }
            _ => ui.allocate_exact_size(Vec2::new(col_w, 4.0), Sense::hover()).1,
        }
    }

    fn on_click_reading_annotation(&mut self, anno_id: u64, passage_rect: Rect) {
        self.reading_selection = None;
        self.reading_drag_origin = None;
        let use_margin = self.settings.reading_typography.note_display
            == ReadingNoteDisplay::RightMargin
            && self
                .tabs
                .get(self.active_tab)
                .is_some_and(|tb| tb.last_margin_lane_available);
        if use_margin {
            self.reading_margin_editing_id = Some(anno_id);
        } else {
            self.reading_inspect_anno = Some((anno_id, passage_rect));
        }
        self.reading_focus_note_id = Some(anno_id);
    }

    fn apply_reading_markup(&mut self, ctx: &egui::Context, act: SelectionMarkupAction) {
        let auto_save = self.settings.auto_save_annotations;
        let is_en = self.lang() == ResolvedLang::EnUs;

        // If user clicked "笔记" on a span that ALREADY has an underline/highlight/strikeout,
        // DO NOT overwrite or duplicate its style — attach/edit the note directly on the existing mark!
        if act.open_note_editor {
            let existing_id = self.tabs[self.active_tab]
                .annotations
                .items
                .iter()
                .find(|a| {
                    if let Some(sp) = a.flow_span {
                        let a_lo = (sp.start_block, sp.start_char);
                        let a_hi = (sp.end_block, sp.end_char);
                        let b_lo = (act.flow_span.start_block, act.flow_span.start_char);
                        let b_hi = (act.flow_span.end_block, act.flow_span.end_char);
                        a_lo < b_hi && b_lo < a_hi
                    } else {
                        a.page == act.page
                            && match &a.kind {
                                AnnotationKind::Highlight { text, .. }
                                | AnnotationKind::Underline { text, .. }
                                | AnnotationKind::Strikeout { text, .. } => {
                                    let t = text.trim();
                                    !t.is_empty() && t == act.text.trim()
                                }
                                _ => false,
                            }
                    }
                })
                .map(|a| a.id);
            if let Some(eid) = existing_id {
                let use_margin = self.settings.reading_typography.note_display
                    == ReadingNoteDisplay::RightMargin
                    && self
                        .tabs
                        .get(self.active_tab)
                        .is_some_and(|tb| tb.last_margin_lane_available);
                if use_margin {
                    self.reading_margin_editing_id = Some(eid);
                } else {
                    self.reading_inspect_anno = Some((eid, act.passage_rect));
                }
                self.reading_focus_note_id = Some(eid);
                return;
            }
        }

        let tab = &mut self.tabs[self.active_tab];
        let rects = if let Some((g0, g1)) = act.glyph_range
            && let Some(pt) = tab.page_texts.get(&act.page)
            && !pt.glyphs.is_empty()
        {
            let (_, r) = pt.slice_text_and_rects(g0, g1);
            if r.is_empty() {
                vec![act.anchor_rect]
            } else {
                r
            }
        } else {
            vec![act.anchor_rect]
        };
        let kind = match act.style {
            ReadingMarkupStyle::Highlight => AnnotationKind::Highlight {
                rects,
                text: act.text,
            },
            // Explicit Underline (`width = 2.0`) NEVER degrades into dashed even when a note is added!
            ReadingMarkupStyle::Underline => AnnotationKind::Underline {
                rects,
                text: act.text,
                width: 2.0,
            },
            // Fresh Note on plain text (`width = 1.0`) renders as an understated dashed underline.
            ReadingMarkupStyle::DashedNote => AnnotationKind::Underline {
                rects,
                text: act.text,
                width: 1.0,
            },
            ReadingMarkupStyle::Strikeout => AnnotationKind::Strikeout {
                rects,
                text: act.text,
                width: 2.0,
            },
        };
        let id = tab.annotations.add(act.page, act.color, kind);
        tab.annotations.set_flow_span(id, act.flow_span);
        if let Some(ref flow) = tab.flow_doc {
            let sr = crate::annotation_resolver::build_source_range_from_selection(
                flow,
                act.flow_span.start_block,
                act.flow_span.start_char,
                act.flow_span.end_block,
                act.flow_span.end_char,
                &tab.page_texts,
                tab.annotations.document_id.clone(),
                tab.annotations.content_fingerprint.clone(),
            );
            tab.annotations.set_source_range(id, sr);
        }
        tab.auto_save(auto_save);
        if act.open_note_editor {
            let use_margin = self.settings.reading_typography.note_display
                == ReadingNoteDisplay::RightMargin
                && self
                    .tabs
                    .get(self.active_tab)
                    .is_some_and(|tb| tb.last_margin_lane_available);
            if use_margin {
                self.reading_margin_editing_id = Some(id);
            } else {
                self.reading_inspect_anno = Some((id, act.passage_rect));
            }
            self.reading_focus_note_id = Some(id);
        } else {
            let msg = match act.style {
                ReadingMarkupStyle::Highlight => if is_en { "Highlighted" } else { "已高亮" },
                ReadingMarkupStyle::Underline | ReadingMarkupStyle::DashedNote => {
                    if is_en { "Underlined" } else { "已添加下划线" }
                }
                ReadingMarkupStyle::Strikeout => if is_en { "Struck out" } else { "已添加删除线" },
            };
            self.show_toast(ctx, msg);
        }
    }

    /// Unified 2-Row Orthogonal Selection Capsule (delegates to `selection_bar::show_selection_capsule`).
    fn show_reading_selection_bar(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        flow: &FlowDocument,
        is_pdf: bool,
    ) {
        let Some(sel) = self.reading_selection.clone() else {
            reset_entrance(ctx, Id::new(("rm_selection_toolbar", "enter")));
            return;
        };
        if sel.dragging || sel.is_empty() || !self.settings.show_selection_popover {
            reset_entrance(ctx, Id::new(("rm_selection_toolbar", "enter")));
            return;
        }
        let Some(anchor_pos) = sel.toolbar_anchor else {
            return;
        };
        let (lo, hi) = sel.ordered();
        let selected_text = extract_selection_text(flow, lo, hi);
        if selected_text.trim().is_empty() {
            return;
        }
        let first_blk = &flow.blocks[lo.block_idx];
        let anchor = first_blk.anchor();
        let flow_span = FlowSpan {
            start_block: lo.block_idx,
            start_char: lo.char_idx,
            end_block: hi.block_idx,
            end_char: hi.char_idx,
        };
        let glyph_range = if lo.block_idx == hi.block_idx {
            first_blk.pdf_glyph_range_for_chars(lo.char_idx, hi.char_idx)
        } else {
            let full_c = first_blk.plain_text().chars().count();
            first_blk.pdf_glyph_range_for_chars(lo.char_idx, full_c)
        };

        let has_lookup = !self.settings.selection_lookup_url.trim().is_empty();
        // Clamp strictly within the left reading pane when Split View is open!
        let screen = ctx.content_rect();
        let bounds_rect = if let Some(sp) = &self.split_pane
            && sp.last_canvas_inner_rect.left() > screen.left() + 260.0
        {
            Rect::from_min_max(
                screen.min,
                Pos2::new(sp.last_canvas_inner_rect.left() - 6.0, screen.bottom()),
            )
        } else {
            screen
        };

        let out = selection_bar::show_selection_capsule(
            ctx,
            &selection_bar::SelectionCapsuleSpec {
                id_salt: "rm_selection_toolbar",
                anchor_pos,
                bounds_rect,
                prefer_above: true,
                active_color: self.anno_color,
                show_peek_pdf: is_pdf,
                show_lookup: has_lookup,
                lang: self.lang(),
                pal,
            },
        );

        if let Some(c) = out.picked_color {
            self.anno_color = c;
        }
        let active_col = self.anno_color;

        let passage_rect = sel
            .selection_rect
            .unwrap_or_else(|| Rect::from_center_size(anchor_pos, Vec2::new(160.0, 26.0)));
        let mut close_sel = false;
        if let Some(style_choice) = out.apply_style {
            let style = match style_choice {
                selection_bar::MarkupStyleChoice::Highlight => ReadingMarkupStyle::Highlight,
                selection_bar::MarkupStyleChoice::Underline => ReadingMarkupStyle::Underline,
                selection_bar::MarkupStyleChoice::Strikeout => ReadingMarkupStyle::Strikeout,
            };
            self.apply_reading_markup(
                ctx,
                SelectionMarkupAction {
                    page: anchor.page,
                    text: selected_text.clone(),
                    anchor_rect: anchor.norm_rect,
                    glyph_range,
                    flow_span,
                    color: active_col,
                    style,
                    open_note_editor: false,
                    passage_rect,
                },
            );
            close_sel = true;
        } else if out.open_note {
            self.apply_reading_markup(
                ctx,
                SelectionMarkupAction {
                    page: anchor.page,
                    text: selected_text.clone(),
                    anchor_rect: anchor.norm_rect,
                    glyph_range,
                    flow_span,
                    color: active_col,
                    style: ReadingMarkupStyle::DashedNote,
                    open_note_editor: true,
                    passage_rect,
                },
            );
            close_sel = true;
        } else if out.copy {
            ctx.copy_text(selected_text.clone());
            let msg = self.tr().toast_copied;
            self.show_toast(ctx, msg);
            close_sel = true;
        } else if out.card {
            let doc_title = self.tabs[self.active_tab].display_name().to_owned();
            let draft = card_studio::CardDraft::new(
                selected_text.clone(),
                String::new(),
                Vec::new(),
                doc_title,
                anchor.page,
                self.lang(),
            );
            self.open_card_studio(draft);
            close_sel = true;
        } else if out.lookup {
            let enc = percent_encode_url_param(selected_text.trim());
            let tmpl = self.settings.selection_lookup_url.trim();
            let url = if tmpl.contains("{text}") {
                tmpl.replace("{text}", &enc)
            } else {
                format!("{tmpl}{enc}")
            };
            if let Err(e) = open_external_url(&url) {
                self.show_toast(ctx, e);
            }
            close_sel = true;
        } else if out.peek_pdf {
            let doc_id = self.tabs[self.active_tab].doc_id;
            let now = ctx.input(|i| i.time);
            let hint: String = selected_text.trim().chars().take(40).collect();
            self.open_peek_original_pdf(
                doc_id,
                anchor.page,
                anchor.norm_rect,
                anchor_pos,
                (!hint.is_empty()).then_some(hint),
                now,
            );
        }

        if close_sel {
            self.reading_selection = None;
            self.reading_drag_origin = None;
        }
    }

    /// Floating Footnote Speech-Bubble Card (large rounded card + triangular pointer beak `"小啾啾"`).
    fn show_reading_footnote_popover(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some((text, pos)) = self.reading_footnote_preview.clone() else {
            reset_entrance(ctx, Id::new("rm_fn_pop_enter"));
            return;
        };
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let enter = entrance_progress(ctx, Id::new("rm_fn_pop_enter"), 0.11);
        let w = 328.0f32.min((screen.width() - 24.0).max(220.0));
        let est_h = 128.0;
        let px = (pos.x - w * 0.5).clamp(12.0, (screen.right() - w - 12.0).max(12.0));
        let place_below = pos.y + 18.0 + est_h <= screen.bottom() - 12.0;
        let py = if place_below {
            pos.y + 16.0 - (1.0 - enter) * 4.0
        } else {
            (pos.y - est_h - 16.0 + (1.0 - enter) * 4.0).max(screen.top() + 12.0)
        };
        let resp = egui::Area::new(Id::new("rm_footnote_popover"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(px, py))
            .show(ctx, |ui| {
                ui.multiply_opacity(enter);
                let inner = Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(16, 13))
                    .show(ui, |ui| {
                        ui.set_width(w - 32.0);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(
                            RichText::new(if is_en { "Footnote" } else { "注释" })
                                .font(caption())
                                .color(pal.ink_muted),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&text).font(body()).color(pal.ink_primary),
                            )
                            .selectable(true),
                        );
                    });
                paint_speech_bubble_beak(
                    ui.painter(),
                    inner.response.rect,
                    pos.x,
                    place_below,
                    pal.bg_dropdown,
                    pal.dropdown_border,
                );
            });
        if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) {
                self.reading_footnote_preview = None;
            }
        }
    }

    /// Mode 1 (`ClickPopup`): Side-Avoiding Floating Note Card.
    /// - Strictly avoids covering `passage_rect` so the reader can read the full excerpt while writing a note!
    ///   Prefers left/right side beside the passage first, falling back strictly above or below the passage.
    /// - No redundant excerpt quote line; auto-focuses the note cursor immediately upon opening.
    fn show_reading_anno_inspector(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        is_pdf: bool,
    ) {
        let Some((anno_id, passage_rect)) = self.reading_inspect_anno else {
            reset_entrance(ctx, Id::new("rm_anno_pop_enter"));
            return;
        };
        let Some(anno_snap) = self.tabs[self.active_tab]
            .annotations
            .items
            .iter()
            .find(|a| a.id == anno_id)
            .cloned()
        else {
            self.reading_inspect_anno = None;
            return;
        };
        let is_en = self.lang() == ResolvedLang::EnUs;
        let auto_save = self.settings.auto_save_annotations;
        let screen = ctx.content_rect();
        let enter = entrance_progress(ctx, Id::new("rm_anno_pop_enter"), 0.11);
        let card_w = 316.0f32.min((screen.width() - 28.0).max(230.0));
        let est_h = 168.0;
        let top_min = (screen.top() + TITLEBAR_HEIGHT + 12.0).min(screen.bottom() - est_h - 12.0);
        let bot_max = (screen.bottom() - est_h - 16.0).max(top_min);
        let gap = 16.0;

        // Side-first non-occluding placement:
        // 1) Right of passage (ideal for left column or single-column with right margin)
        // 2) Left of passage (ideal for right column in two-column spread!)
        // 3) Strictly below passage (never covering highlighted text)
        // 4) Strictly above passage
        let room_right = screen.right() - 12.0 - (passage_rect.right() + gap);
        let room_left = (passage_rect.left() - gap) - (screen.left() + 12.0);
        let (px, py) = if room_right >= card_w {
            (
                passage_rect.right() + gap + (1.0 - enter) * 4.0,
                (passage_rect.top() - 6.0).clamp(top_min, bot_max),
            )
        } else if room_left >= card_w {
            (
                passage_rect.left() - gap - card_w - (1.0 - enter) * 4.0,
                (passage_rect.top() - 6.0).clamp(top_min, bot_max),
            )
        } else {
            let cx = (passage_rect.center().x - card_w * 0.5)
                .clamp(screen.left() + 12.0, (screen.right() - card_w - 12.0).max(screen.left() + 12.0));
            if passage_rect.bottom() + 12.0 + est_h <= screen.bottom() - 12.0 {
                (cx, passage_rect.bottom() + 12.0 - (1.0 - enter) * 4.0)
            } else {
                (cx, (passage_rect.top() - est_h - 12.0 + (1.0 - enter) * 4.0).max(top_min))
            }
        };

        let mut comment = anno_snap.comment.clone();
        let quote = anno_snap.excerpt_text();
        let mut close_pop = false;
        let mut delete_anno = false;
        let mut open_card = false;
        let mut jump_orig = false;

        let resp = egui::Area::new(Id::new(("rm_anno_inspector", anno_id)))
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(px.round(), py.round()))
            .show(ctx, |ui| {
                ui.multiply_opacity(enter);
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::symmetric(13, 11))
                    .show(ui, |ui| {
                        ui.set_width(card_w - 26.0);
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);

                        // Top quiet utility strip: 5 color dots + minimal icon actions
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for c in AnnoColor::ALL {
                                let (cr, cresp) =
                                    ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                if c == anno_snap.color {
                                    ui.painter().circle_stroke(
                                        cr.center(),
                                        8.0,
                                        Stroke::new(1.4, c.stroke()),
                                    );
                                }
                                ui.painter().circle_filled(cr.center(), 5.0, c.swatch());
                                if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    let tab = &mut self.tabs[self.active_tab];
                                    tab.annotations.set_color(anno_id, c);
                                    tab.auto_save(auto_save);
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(24.0),
                                    12.0,
                                    false,
                                    true,
                                    if is_en { "Close" } else { "关闭" },
                                )
                                .clicked()
                                {
                                    close_pop = true;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Trash,
                                    Vec2::splat(24.0),
                                    12.5,
                                    false,
                                    true,
                                    if is_en { "Delete" } else { "删除" },
                                )
                                .clicked()
                                {
                                    delete_anno = true;
                                    close_pop = true;
                                }
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::SaveCard,
                                    Vec2::splat(24.0),
                                    13.0,
                                    false,
                                    true,
                                    if is_en { "Excerpt Card" } else { "制作摘录卡片" },
                                )
                                .clicked()
                                {
                                    open_card = true;
                                    close_pop = true;
                                }
                                if is_pdf
                                    && icon_button_sized(
                                        ui,
                                        pal,
                                        Icon::Document,
                                        Vec2::splat(24.0),
                                        13.0,
                                        false,
                                        true,
                                        if is_en { "Original PDF" } else { "查看原版" },
                                    )
                                    .clicked()
                                {
                                    jump_orig = true;
                                    close_pop = true;
                                }
                            });
                        });

                        // Clean rounded note input (zero redundant quote repetition; auto-focused immediately!)
                        let edit_resp = Frame::NONE
                            .fill(pal.bg_input)
                            .corner_radius(CONTROL_RADIUS)
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.add_sized(
                                    Vec2::new(card_w - 46.0, 76.0),
                                    TextEdit::multiline(&mut comment)
                                        .id_salt(("rm_anno_note_edit", anno_id))
                                        .frame(Frame::NONE)
                                        .font(body())
                                        .text_color(pal.ink_primary)
                                        .hint_text(
                                            RichText::new(if is_en {
                                                "Write a note or thought…"
                                            } else {
                                                "写下批注或想法…"
                                            })
                                            .color(pal.ink_muted),
                                        ),
                                )
                            })
                            .inner;
                        if self.reading_focus_note_id == Some(anno_id) {
                            edit_resp.request_focus();
                            self.reading_focus_note_id = None;
                        }
                        if edit_resp.changed() {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.update_comment(anno_id, comment.clone());
                            tab.auto_save(auto_save);
                        }

                        // Compact `#tag` chips + quick add input
                        let mut remove_tag: Option<String> = None;
                        let mut add_tag_val: Option<String> = None;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                            for tg in &anno_snap.tags {
                                let lbl = format!("#{tg} ×");
                                let tw = ui
                                    .painter()
                                    .layout_no_wrap(lbl.clone(), caption(), pal.ink_secondary)
                                    .size()
                                    .x;
                                let (tr, tresp) = ui.allocate_exact_size(
                                    Vec2::new(tw + 14.0, 21.0),
                                    Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    tr,
                                    CONTROL_RADIUS,
                                    if tresp.hovered() { pal.hover_gray } else { pal.bg_subtle },
                                );
                                ui.painter().text(
                                    tr.center(),
                                    Align2::CENTER_CENTER,
                                    lbl,
                                    caption(),
                                    if tresp.hovered() { pal.ink_primary } else { pal.ink_secondary },
                                );
                                if tresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    remove_tag = Some(tg.clone());
                                }
                            }
                            let tab = &mut self.tabs[self.active_tab];
                            let tag_edit = centered_singleline_input_with_font(
                                ui,
                                pal,
                                &mut tab.tag_input_buf,
                                Vec2::new(96.0, 22.0),
                                false,
                                if is_en { "+ #tag" } else { "+ 添加标签" },
                                Id::new(("rm_anno_tag_input", anno_id)),
                                caption(),
                            );
                            if tag_edit.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter))
                                && !tab.tag_input_buf.trim().is_empty()
                            {
                                add_tag_val = Some(std::mem::take(&mut tab.tag_input_buf));
                            }
                        });
                        if let Some(tg) = remove_tag {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.toggle_tag(anno_id, &tg);
                            tab.auto_save(auto_save);
                        }
                        if let Some(tg) = add_tag_val {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.annotations.add_tag(anno_id, &tg);
                            tab.auto_save(auto_save);
                        }
                    });
            });

        if delete_anno {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(anno_id);
            tab.auto_save(auto_save);
        }
        if open_card {
            let doc_title = self.tabs[self.active_tab].display_name().to_owned();
            let draft = card_studio::CardDraft::new(
                quote,
                comment,
                anno_snap.tags.clone(),
                doc_title,
                anno_snap.page,
                self.lang(),
            );
            self.open_card_studio(draft);
        }
        if jump_orig {
            let y0 = anno_snap.anchor_norm()[1];
            let now_t = ctx.input(|i| i.time);
            let tab = &mut self.tabs[self.active_tab];
            tab.reading_mode = false;
            tab.arm_return_prompt(ReturnPromptKind::ReadingMode, anno_snap.page, now_t, is_en);
            self.immersive_engaged = false;
            tab.jump_to_target(anno_snap.page, y0);
        }

        if close_pop {
            self.reading_inspect_anno = None;
        } else if ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
            if !resp.response.rect.contains(ptr) {
                self.reading_inspect_anno = None;
            }
        }
    }

    /// Mode 2 (`RightMargin`): Ultra-quiet per-page editorial marginalia.
    /// - Strictly shows ONLY annotations & inline footnotes visible on the CURRENT page/spread
    /// - Positioned directly at each passage's vertical Y coordinate (both Single-Column and Two-Column!)
    /// - Zero header clutter, zero divider lines, zero colored vertical bars; controls fade in only on hover.
    #[allow(clippy::too_many_arguments)]
    fn render_reading_right_notes_panel(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        rc: &ReadingColors,
        margin_rect: Rect,
        anno_screen_y: &HashMap<u64, f32>,
        visible_footnotes: &[(String, String, f32)],
        is_en: bool,
    ) {
        let auto_save = self.settings.auto_save_annotations;
        let hover_pos = ui.ctx().input(|i| i.pointer.hover_pos());
        let mut next_hovered_anno: Option<u64> = None;

        enum MarginEntry {
            Anno { item: Annotation, target_y: f32 },
            Footnote { key: String, body: String, target_y: f32 },
        }
        impl MarginEntry {
            fn target_y(&self) -> f32 {
                match self {
                    Self::Anno { target_y, .. } | Self::Footnote { target_y, .. } => *target_y,
                }
            }
        }

        let mut entries: Vec<MarginEntry> = self.tabs[self.active_tab]
            .annotations
            .items
            .iter()
            .filter_map(|a| {
                let &sy = anno_screen_y.get(&a.id)?;
                Some(MarginEntry::Anno {
                    item: a.clone(),
                    target_y: sy,
                })
            })
            .collect();

        for (k, body, sy) in visible_footnotes {
            entries.push(MarginEntry::Footnote {
                key: k.clone(),
                body: body.clone(),
                target_y: *sy,
            });
        }
        if entries.is_empty() {
            self.reading_hovered_anno = None;
            return;
        }
        entries.sort_by(|a, b| a.target_y().total_cmp(&b.target_y()));

        let mut delete_id: Option<u64> = None;
        let mut open_card: Option<Annotation> = None;
        let mut set_color: Option<(u64, AnnoColor)> = None;
        let mut update_comment: Option<(u64, String)> = None;

        let inner_w = (margin_rect.width() - 22.0).max(130.0);
        let mut next_min_y = margin_rect.top() + 24.0;

        for (ei, entry) in entries.into_iter().enumerate() {
            let y_pos = (entry.target_y() - 10.0)
                .max(next_min_y)
                .min((margin_rect.bottom() - 48.0).max(next_min_y));
            let slot_rect = Rect::from_min_max(
                Pos2::new(margin_rect.left() + 8.0, y_pos),
                Pos2::new(margin_rect.left() + 8.0 + inner_w, margin_rect.bottom() - 12.0),
            );
            if slot_rect.height() < 24.0 {
                break;
            }

            let used_bottom = ui
                .scope_builder(
                    egui::UiBuilder::new()
                        .id_salt(("rm_marg_slot", ei))
                        .max_rect(slot_rect)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| match entry {
                        MarginEntry::Footnote { key, body, .. } => {
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let tag_lbl = if is_en {
                                format!("Note · {key}")
                            } else {
                                format!("注 · {key}")
                            };
                            ui.label(
                                RichText::new(tag_lbl)
                                    .font(caption())
                                    .color(with_alpha_factor(rc.ink_muted, 0.72)),
                            );
                            let resp = ui.add(
                                egui::Label::new(
                                    RichText::new(body)
                                        .font(caption())
                                        .color(with_alpha_factor(rc.ink_secondary, 0.88)),
                                )
                                .selectable(true),
                            );
                            resp.rect.bottom()
                        }
                        MarginEntry::Anno { item, .. } => {
                            let is_editing = self.reading_margin_editing_id == Some(item.id);
                            let pure_excerpt = item.excerpt_text();
                            let has_comment = !item.comment.trim().is_empty();
                            let probe_rect = Rect::from_min_size(
                                Pos2::new(slot_rect.left() - 6.0, slot_rect.top() - 4.0),
                                Vec2::new(inner_w + 12.0, 90.0),
                            );
                            let item_hov = hover_pos.is_some_and(|p| probe_rect.contains(p));
                            let ctrl_t = ui.ctx().animate_bool_with_time(
                                Id::new(("rm_marg_ctrl", item.id)),
                                item_hov || is_editing,
                                motion_duration(ui.ctx(), 0.11),
                            );

                            let card_resp = Frame::NONE
                                .fill(if item_hov || is_editing {
                                    with_alpha_factor(rc.divider, 0.55)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CONTROL_RADIUS)
                                .inner_margin(Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 16.0).max(110.0));
                                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);

                                    // Root-cause fix: when the user has a note (or is writing one) right beside
                                    // the highlighted passage, show ONLY the note — NEVER duplicate comment or
                                    // repeat the passage quote above it! Only pure highlights with no note yet
                                    // show a quiet single-line pure excerpt anchor.
                                    if is_editing {
                                        let mut buf = item.comment.clone();
                                        let ed = ui.add(
                                            TextEdit::multiline(&mut buf)
                                                .id_salt(("rm_margin_ed", item.id))
                                                .desired_rows(2)
                                                .desired_width((inner_w - 18.0).max(100.0))
                                                .frame(Frame::NONE)
                                                .font(body())
                                                .text_color(rc.ink_primary)
                                                .hint_text(
                                                    RichText::new(if is_en {
                                                        "Write a note…"
                                                    } else {
                                                        "写下批注…"
                                                    })
                                                    .color(with_alpha_factor(rc.ink_muted, 0.65)),
                                                ),
                                        );
                                        if self.reading_focus_note_id == Some(item.id) {
                                            ed.request_focus();
                                            self.reading_focus_note_id = None;
                                        }
                                        if ed.changed() {
                                            update_comment = Some((item.id, buf));
                                        }
                                    } else if has_comment {
                                        let nresp = ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(item.comment.trim())
                                                        .font(body())
                                                        .color(rc.ink_secondary),
                                                )
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if nresp.clicked() {
                                            self.reading_margin_editing_id = Some(item.id);
                                            self.reading_focus_note_id = Some(item.id);
                                        }
                                    } else {
                                        if !pure_excerpt.is_empty() {
                                            let q_shown = truncate_to_width(
                                                ui.painter(),
                                                &pure_excerpt,
                                                &caption(),
                                                (inner_w - 18.0).max(80.0),
                                            );
                                            let qresp = ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(q_shown)
                                                            .font(caption())
                                                            .color(with_alpha_factor(
                                                                rc.ink_muted,
                                                                if item_hov { 0.88 } else { 0.56 },
                                                            )),
                                                    )
                                                    .sense(Sense::click()),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand);
                                            if qresp.clicked() {
                                                self.reading_margin_editing_id = Some(item.id);
                                                self.reading_focus_note_id = Some(item.id);
                                            }
                                        }
                                        if ctrl_t > 0.05 {
                                            let nresp = ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(if is_en {
                                                            "Add note…"
                                                        } else {
                                                            "添加批注…"
                                                        })
                                                        .font(caption())
                                                        .color(with_alpha_factor(
                                                            rc.ink_muted,
                                                            0.68 * ctrl_t,
                                                        )),
                                                    )
                                                    .sense(Sense::click()),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand);
                                            if nresp.clicked() {
                                                self.reading_margin_editing_id = Some(item.id);
                                                self.reading_focus_note_id = Some(item.id);
                                            }
                                        }
                                    }

                                    // Hover-only quiet action strip
                                    if ctrl_t > 0.05 {
                                        ui.scope(|ui| {
                                            ui.multiply_opacity(ctrl_t);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                for c in AnnoColor::ALL {
                                                    let (cr, cresp) = ui.allocate_exact_size(
                                                        Vec2::splat(15.0),
                                                        Sense::click(),
                                                    );
                                                    let rad = if c == item.color { 4.2 } else { 3.2 };
                                                    ui.painter().circle_filled(
                                                        cr.center(),
                                                        rad,
                                                        with_alpha_factor(
                                                            c.swatch(),
                                                            if c == item.color { 0.95 } else { 0.55 },
                                                        ),
                                                    );
                                                    if cresp
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .clicked()
                                                    {
                                                        set_color = Some((item.id, c));
                                                    }
                                                }
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if icon_button_sized(
                                                            ui,
                                                            pal,
                                                            Icon::Trash,
                                                            Vec2::splat(19.0),
                                                            10.5,
                                                            false,
                                                            true,
                                                            if is_en { "Delete" } else { "删除" },
                                                        )
                                                        .clicked()
                                                        {
                                                            delete_id = Some(item.id);
                                                        }
                                                        if icon_button_sized(
                                                            ui,
                                                            pal,
                                                            Icon::SaveCard,
                                                            Vec2::splat(19.0),
                                                            11.0,
                                                            false,
                                                            true,
                                                            if is_en {
                                                                "Excerpt Card"
                                                            } else {
                                                                "制作摘录卡片"
                                                            },
                                                        )
                                                        .clicked()
                                                        {
                                                            open_card = Some(item.clone());
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    }
                                })
                                .response;

                            if card_resp.hovered()
                                || hover_pos.is_some_and(|p| card_resp.rect.expand(4.0).contains(p))
                            {
                                next_hovered_anno = Some(item.id);
                            }
                            card_resp.rect.bottom()
                        }
                    },
                )
                .inner;

            next_min_y = used_bottom + 10.0;
        }

        if self.reading_margin_editing_id.is_some()
            && ui.ctx().input(|i| i.pointer.primary_pressed())
            && hover_pos.is_some_and(|p| !margin_rect.contains(p))
        {
            self.reading_margin_editing_id = None;
        }

        if let Some((id, c)) = set_color {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.set_color(id, c);
            tab.auto_save(auto_save);
        }
        if let Some((id, txt)) = update_comment {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.update_comment(id, txt);
            tab.auto_save(auto_save);
        }
        if let Some(id) = delete_id {
            let tab = &mut self.tabs[self.active_tab];
            tab.annotations.remove_by_id(id);
            tab.auto_save(auto_save);
            if self.reading_margin_editing_id == Some(id) {
                self.reading_margin_editing_id = None;
            }
        }
        if let Some(item) = open_card {
            let doc_title = self.tabs[self.active_tab].display_name().to_owned();
            let draft = card_studio::CardDraft::new(
                item.excerpt_text(),
                item.comment,
                item.tags,
                doc_title,
                item.page,
                self.lang(),
            );
            self.open_card_studio(draft);
        }

        self.reading_hovered_anno = next_hovered_anno;
    }

    /// Unified Whisper-Quiet Bottom Reading Bar shared by Single-Column & Two-Column Reading Mode:
    /// - Clear, comfortable typography (`13px` tabular folio, `14px` standard `Aa` glyph, `16px` crisp icons).
    /// - Generous breathing room between folio and controls (`10px` button gaps, `30px` targets).
    /// - Solid filled bookmark icon when bookmarked (NEVER a checkmark!).
    /// - Column layout lives cleanly in the invariant top toolbar `[View ▾]`, NOT duplicated here.
    #[allow(clippy::too_many_arguments)]
    fn render_reading_bottom_bar(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
        rc: &ReadingColors,
        doc_id: u64,
        left_x: f32,
        right_x: f32,
        foot_y: f32,
        folio: &str,
        hover_footer: bool,
        is_pdf: bool,
        is_en: bool,
        cur_page: usize,
        cur_y_norm: f32,
        jump_to_original: &mut Option<(usize, f32)>,
    ) {
        let folio_font = crate::theme::tabular(13.0);
        let center_x = (left_x + right_x) * 0.5;
        let folio_w = ui
            .painter()
            .layout_no_wrap(folio.to_owned(), folio_font.clone(), rc.ink_muted)
            .size()
            .x;
        let dock_open = self.reading_dock_popover.is_some();

        // 1) Centered progress folio (legible 13px tabular numeral, quiet yet effortless to read)
        ui.painter().text(
            Pos2::new(center_x, foot_y),
            Align2::CENTER_CENTER,
            folio,
            folio_font.clone(),
            with_alpha_factor(rc.ink_secondary, if hover_footer || dock_open { 0.96 } else { 0.74 }),
        );

        // 2) Spacious quiet controls to the right of progress folio:
        //    Unified visual grammar: ALL active icons render Solid (实色) in `pal.accent_ink` with ZERO
        //    mismatched blue square boxes; ALL inactive icons render Linear (线性) in quiet `idle_ink`!
        let btn_sz = 30.0f32;
        let btn_gap = 10.0f32;
        let total_dock_w = btn_sz * 4.0 + btn_gap * 3.0;
        let mut bx = (center_x + folio_w * 0.5 + 24.0).round();
        let max_right = if is_pdf { right_x - 86.0 } else { right_x - 4.0 };
        if bx + total_dock_w > max_right {
            bx = (max_right - total_dock_w).max(left_x + 4.0);
        }

        let idle_ink = with_alpha_factor(rc.ink_secondary, if hover_footer || dock_open { 0.90 } else { 0.68 });
        let paint_dock_icon = |ui: &mut Ui,
                               id_tag: &str,
                               x: f32,
                               ico: Icon,
                               active: bool,
                               tip: &str|
         -> (Rect, bool) {
            let r = Rect::from_center_size(Pos2::new(x + btn_sz * 0.5, foot_y), Vec2::splat(btn_sz));
            let resp = ui
                .interact(r, Id::new(("rm_dock_btn", doc_id, id_tag)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip);
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(r, CONTROL_RADIUS, rc.divider);
            }
            let col = if active {
                pal.accent_ink
            } else if resp.hovered() {
                rc.ink_primary
            } else {
                idle_ink
            };
            paint_icon_animated(
                p,
                Rect::from_center_size(r.center(), Vec2::splat(16.0)),
                Id::new(("rm_dock_ico", doc_id, id_tag)),
                ico,
                IconVisualState {
                    active,
                    hovered: resp.hovered(),
                    down: resp.is_pointer_button_down_on(),
                    value: None,
                },
                col,
            );
            (r, resp.clicked())
        };

        let cur_pop = self.reading_dock_popover;

        // 1) Theme / Paper Tone (Solid when open, Linear when closed)
        let theme_open = matches!(cur_pop, Some(ReadingDockPopover::Theme { .. }));
        let (tr, theme_clicked) = paint_dock_icon(
            ui,
            "theme",
            bx,
            Icon::Palette,
            theme_open,
            if is_en { "Paper theme" } else { "阅读主题" },
        );
        if theme_clicked {
            self.reading_dock_popover = (!theme_open).then_some(ReadingDockPopover::Theme { anchor: tr });
        }
        bx += btn_sz + btn_gap;

        // 2) Typography & Spacing (`Aa` standard typographic mark)
        let typo_open = matches!(cur_pop, Some(ReadingDockPopover::Typography { .. }));
        {
            let r = Rect::from_center_size(Pos2::new(bx + btn_sz * 0.5, foot_y), Vec2::splat(btn_sz));
            let resp = ui
                .interact(r, Id::new(("rm_dock_btn", doc_id, "typo")), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(if is_en { "Font & spacing" } else { "字体与间距" });
            let p = ui.painter();
            if resp.hovered() || typo_open {
                p.rect_filled(r, CONTROL_RADIUS, rc.divider);
            }
            let col = if typo_open {
                pal.accent_ink
            } else if resp.hovered() {
                rc.ink_primary
            } else {
                idle_ink
            };
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Aa",
                if typo_open { heading(14.0) } else { body() },
                col,
            );
            if resp.clicked() {
                self.reading_dock_popover = (!typo_open).then_some(ReadingDockPopover::Typography {
                    anchor: r,
                    submenu: ReadingTypoSubmenu::None,
                });
            }
        }
        bx += btn_sz + btn_gap;

        // 3) Companion Notes Toggle (Solid when RightMargin active, Linear when inactive)
        let margin_on = self.settings.reading_typography.note_display == ReadingNoteDisplay::RightMargin;
        let (_, notes_clicked) = paint_dock_icon(
            ui,
            "notes",
            bx,
            Icon::Annotations,
            margin_on,
            if margin_on {
                if is_en { "Margin notes on (click for popup)" } else { "右侧伴读批注已开启（点击切换气泡）" }
            } else if is_en {
                "Show notes in right margin"
            } else {
                "开启右侧伴读批注"
            },
        );
        if notes_clicked {
            self.settings.reading_typography.note_display = if margin_on {
                ReadingNoteDisplay::ClickPopup
            } else {
                ReadingNoteDisplay::RightMargin
            };
            self.reading_inspect_anno = None;
            self.reading_dock_popover = None;
            self.settings.save();
        }
        bx += btn_sz + btn_gap;

        // 4) Quick Bookmark Toggle (Solid when bookmarked, Linear when not)
        let is_bm = self.tabs[self.active_tab].annotations.has_bookmark_on_page(cur_page);
        let (_, bm_clicked) = paint_dock_icon(
            ui,
            "bookmark",
            bx,
            Icon::Bookmark,
            is_bm,
            if is_bm {
                if is_en { "Remove bookmark" } else { "取消此页书签" }
            } else if is_en {
                "Add bookmark"
            } else {
                "添加书签"
            },
        );
        if bm_clicked {
            self.toggle_page_bookmark(ctx);
        }

        // 3) PDF-only readable "原版 P.X" link on far right
        if is_pdf {
            let pdf_lbl = if is_en {
                format!("Original P.{}", cur_page + 1)
            } else {
                format!("原版 P.{}", cur_page + 1)
            };
            let tw = ui
                .painter()
                .layout_no_wrap(pdf_lbl.clone(), folio_font.clone(), rc.ink_secondary)
                .size()
                .x;
            let pr = Rect::from_min_size(
                Pos2::new(right_x - tw - 14.0, foot_y - 13.0),
                Vec2::new(tw + 14.0, 26.0),
            );
            let presp = ui
                .interact(pr, Id::new(("rm_orig_jump", doc_id)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(if is_en {
                    "View this page in Original PDF"
                } else {
                    "查看原版 PDF 对应页"
                });
            if presp.hovered() {
                ui.painter().rect_filled(pr, CONTROL_RADIUS, rc.divider);
            }
            ui.painter().text(
                pr.center(),
                Align2::CENTER_CENTER,
                pdf_lbl,
                folio_font,
                if presp.hovered() {
                    pal.accent_ink
                } else {
                    idle_ink
                },
            );
            if presp.clicked() {
                *jump_to_original = Some((cur_page, cur_y_norm));
            }
        }
    }

    /// Clean, spacious upward-opening popovers for the Quiet Bottom Reading Dock:
    /// - Standard `14px` `body()` menu rows (`34px` row height, generous padding)
    /// - Theme: 4 clean swatch rows
    /// - Typography (`Aa`): 4 single-responsibility cascading menus (`阅读字体 ▸`, `行距 ▸`, `段距 ▸`, `页边距 ▸`)
    ///   where EVERY submenu is a clean checkmarked vertical list (ZERO crammed multi-row boxes!)
    fn show_reading_dock_popover(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(pop) = self.reading_dock_popover else {
            return;
        };
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let mut close_pop = false;
        let mut dirty = false;
        let mut tone_changed = false;
        let mut next_pop: Option<ReadingDockPopover> = None;
        let mut sub_anchor: Option<(Pos2, ReadingTypoSubmenu)> = None;

        let (anchor, menu_w, est_h) = match pop {
            ReadingDockPopover::Theme { anchor } => (anchor, if is_en { 176.0 } else { 156.0 }, 160.0),
            ReadingDockPopover::Typography { anchor, .. } => {
                (anchor, if is_en { 196.0 } else { 176.0 }, 156.0)
            }
        };
        let px = (anchor.center().x - menu_w * 0.5)
            .clamp(10.0, (screen.right() - menu_w - 10.0).max(10.0))
            .round();
        let py = (anchor.top() - est_h - 10.0)
            .clamp(TITLEBAR_HEIGHT + 8.0, (screen.bottom() - est_h - 10.0).max(TITLEBAR_HEIGHT + 8.0))
            .round();

        let is_flow_book = self
            .current_tab()
            .and_then(|t| t.meta.as_ref())
            .is_some_and(|m| m.kind.is_flow_native());

        let main_resp = egui::Area::new(Id::new("tocoreader_rm_dock_popover"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(px, py))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        let inner_w = menu_w - 16.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                        match pop {
                            ReadingDockPopover::Theme { .. } => {
                                let cur_tone = self
                                    .current_tab()
                                    .map(|t| self.effective_paper_tone_for_tab(t))
                                    .unwrap_or(self.settings.paper_tone);
                                for tone in PaperTone::ALL {
                                    let active = cur_tone == tone;
                                    let (dot_col, lbl) = match tone {
                                        PaperTone::PureWhite => (
                                            Color32::from_gray(248),
                                            if is_en { "Pure White" } else { "纯白" },
                                        ),
                                        PaperTone::WarmPaper => (
                                            Color32::from_rgb(245, 234, 210),
                                            if is_en { "Warm Paper" } else { "暖纸" },
                                        ),
                                        PaperTone::SoftGray => (
                                            Color32::from_gray(224),
                                            if is_en { "Soft Gray" } else { "柔灰" },
                                        ),
                                        PaperTone::NightInvert => (
                                            Color32::from_gray(26),
                                            if is_en { "Night" } else { "夜间" },
                                        ),
                                    };
                                    let (r, resp) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 34.0),
                                        Sense::click(),
                                    );
                                    let hov = ui.ctx().animate_bool_with_time(
                                        resp.id.with("tmh"),
                                        resp.hovered(),
                                        0.09,
                                    );
                                    if hov > 0.01 {
                                        ui.painter().rect_filled(
                                            r,
                                            POPOVER_ITEM_RADIUS,
                                            with_alpha_factor(pal.hover_gray, hov),
                                        );
                                    }
                                    let dc = Pos2::new(r.left() + 16.0, r.center().y);
                                    ui.painter().circle_filled(dc, 6.5, dot_col);
                                    ui.painter().circle_stroke(
                                        dc,
                                        6.5,
                                        Stroke::new(0.9, pal.line_strong),
                                    );
                                    ui.painter().text(
                                        Pos2::new(r.left() + 34.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        lbl,
                                        body(),
                                        pal.ink_primary,
                                    );
                                    if active {
                                        paint_thin_checkmark(
                                            ui.painter(),
                                            Pos2::new(r.right() - 12.0, r.center().y),
                                            pal.accent_ink,
                                        );
                                    }
                                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        if !active {
                                            if is_flow_book {
                                                self.settings.book_paper_tone = Some(tone);
                                                if let Some(tab) = self.current_tab_mut() {
                                                    tab.paper_tone_override = Some(tone);
                                                }
                                            } else {
                                                self.settings.paper_tone = tone;
                                                if let Some(tab) = self.current_tab_mut() {
                                                    tab.paper_tone_override = None;
                                                }
                                            }
                                            dirty = true;
                                            tone_changed = true;
                                        }
                                        close_pop = true;
                                    }
                                }
                            }
                            ReadingDockPopover::Typography { anchor: a, submenu } => {
                                // 1) 阅读字体 ▸ (clean Aa mark on the standard left+16 icon axis)
                                let font_open = submenu == ReadingTypoSubmenu::FontFamily;
                                let (fr, fresp) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, 34.0),
                                    Sense::click(),
                                );
                                let fhov = ui.ctx().animate_bool_with_time(
                                    fresp.id.with("fh"),
                                    fresp.hovered() || font_open,
                                    0.09,
                                );
                                if font_open {
                                    ui.painter().rect_filled(fr, POPOVER_ITEM_RADIUS, pal.hover_gray);
                                } else if fhov > 0.01 {
                                    ui.painter().rect_filled(
                                        fr,
                                        POPOVER_ITEM_RADIUS,
                                        with_alpha_factor(pal.hover_gray, fhov),
                                    );
                                }
                                ui.painter().text(
                                    Pos2::new(fr.left() + 16.0, fr.center().y),
                                    Align2::CENTER_CENTER,
                                    "Aa",
                                    caption(),
                                    lerp_color(pal.ink_secondary, pal.ink_primary, fhov),
                                );
                                ui.painter().text(
                                    Pos2::new(fr.left() + 38.0, fr.center().y),
                                    Align2::LEFT_CENTER,
                                    if is_en { "Typeface" } else { "阅读字体" },
                                    body(),
                                    pal.ink_primary,
                                );
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(fr.right() - 12.0, fr.center().y),
                                        Vec2::splat(12.0),
                                    ),
                                    Icon::ChevronRight,
                                    lerp_color(pal.ink_muted, pal.ink_secondary, fhov),
                                );
                                let fresp = fresp.on_hover_cursor(CursorIcon::PointingHand);
                                if fresp.hovered() || fresp.clicked() {
                                    next_pop = Some(ReadingDockPopover::Typography {
                                        anchor: a,
                                        submenu: ReadingTypoSubmenu::FontFamily,
                                    });
                                }
                                if font_open || fresp.hovered() {
                                    sub_anchor = Some((
                                        Pos2::new(px + menu_w + 6.0, fr.top() - 8.0),
                                        ReadingTypoSubmenu::FontFamily,
                                    ));
                                }

                                hairline_h(ui, pal);

                                // 2) 行距 ▸  3) 段距 ▸  4) 页边距 ▸ (each cascades its own airy 3-row menu!)
                                for (which, ico, lbl) in [
                                    (
                                        ReadingTypoSubmenu::LineHeight,
                                        Icon::Outline,
                                        if is_en { "Line Spacing" } else { "行距" },
                                    ),
                                    (
                                        ReadingTypoSubmenu::ParagraphSpacing,
                                        Icon::Pages,
                                        if is_en { "Paragraphs" } else { "段距" },
                                    ),
                                    (
                                        ReadingTypoSubmenu::Margins,
                                        Icon::FitWidth,
                                        if is_en { "Page Margins" } else { "页边距" },
                                    ),
                                ] {
                                    let is_open = submenu == which;
                                    let r = menu_row_submenu(ui, pal, ico, lbl, is_open);
                                    if r.hovered() || r.clicked() {
                                        next_pop = Some(ReadingDockPopover::Typography {
                                            anchor: a,
                                            submenu: which,
                                        });
                                    }
                                    if is_open || r.hovered() {
                                        sub_anchor = Some((
                                            Pos2::new(px + menu_w + 6.0, r.rect.top() - 8.0),
                                            which,
                                        ));
                                    }
                                }
                            }
                        }
                    });
            });

        // Clean single-responsibility cascading submenu (all standard 34px rows at 14px `body()` font!)
        let mut sub_rect: Option<Rect> = None;
        if let Some((spos, which)) = sub_anchor
            && which != ReadingTypoSubmenu::None
        {
            let sub_w = match which {
                ReadingTypoSubmenu::FontFamily => if is_en { 176.0 } else { 156.0 },
                _ => if is_en { 148.0 } else { 132.0 },
            };
            let sub_est_h = match which {
                ReadingTypoSubmenu::FontFamily => 156.0,
                _ => 124.0,
            };
            let sx = if spos.x + sub_w + 10.0 <= screen.right() {
                spos.x
            } else {
                (px - sub_w - 6.0).max(10.0)
            };
            let sy = spos.y.clamp(
                TITLEBAR_HEIGHT + 8.0,
                (screen.bottom() - sub_est_h - 10.0).max(TITLEBAR_HEIGHT + 8.0),
            );
            let sresp = egui::Area::new(Id::new("tocoreader_rm_dock_submenu"))
                .order(Order::Tooltip)
                .fixed_pos(Pos2::new(sx.round(), sy.round()))
                .show(ctx, |ui| {
                    Frame::NONE
                        .fill(pal.bg_dropdown)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0, pal.dropdown_border))
                        .shadow(pal.popover_shadow)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            let sw = sub_w - 16.0;
                            ui.set_width(sw);
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                            match which {
                                ReadingTypoSubmenu::FontFamily => {
                                    let choices = available_reading_fonts();
                                    let cur_fam = self
                                        .settings
                                        .reading_typography
                                        .resolved_font_family()
                                        .to_owned();
                                    let font_items: Vec<(String, String)> = if choices.len() <= 2 {
                                        vec![
                                            ("sans".into(), if is_en { "Noto Sans".into() } else { "默认黑体".into() }),
                                            ("serif".into(), if is_en { "System Serif".into() } else { "系统宋体".into() }),
                                        ]
                                    } else {
                                        choices
                                            .iter()
                                            .map(|c| {
                                                (
                                                    c.id.clone(),
                                                    if is_en { c.label_en.clone() } else { c.label_zh.clone() },
                                                )
                                            })
                                            .collect()
                                    };
                                    for (id, lbl) in &font_items {
                                        let active = cur_fam == *id;
                                        if menu_row_option(ui, pal, None, lbl, active) {
                                            self.settings.reading_typography.font_family = id.clone();
                                            self.settings.reading_typography.serif = id == "serif";
                                            dirty = true;
                                            close_pop = true;
                                        }
                                    }
                                }
                                ReadingTypoSubmenu::LineHeight => {
                                    for (v, lbl) in [
                                        (1.48f32, if is_en { "Tight" } else { "紧凑" }),
                                        (1.78f32, if is_en { "Normal" } else { "适中" }),
                                        (2.04f32, if is_en { "Relaxed" } else { "宽松" }),
                                    ] {
                                        let active = (self.settings.reading_typography.line_height - v).abs() < 0.12;
                                        if menu_row_option(ui, pal, None, lbl, active) {
                                            self.settings.reading_typography.line_height = v;
                                            dirty = true;
                                            close_pop = true;
                                        }
                                    }
                                }
                                ReadingTypoSubmenu::ParagraphSpacing => {
                                    for (v, lbl) in [
                                        (0.65f32, if is_en { "Tight" } else { "紧凑" }),
                                        (1.0f32, if is_en { "Normal" } else { "适中" }),
                                        (1.45f32, if is_en { "Relaxed" } else { "宽松" }),
                                    ] {
                                        let active = (self.settings.reading_typography.paragraph_spacing - v).abs() < 0.18;
                                        if menu_row_option(ui, pal, None, lbl, active) {
                                            self.settings.reading_typography.paragraph_spacing = v;
                                            dirty = true;
                                            close_pop = true;
                                        }
                                    }
                                }
                                ReadingTypoSubmenu::Margins => {
                                    for ((cw, pm), lbl) in [
                                        ((820.0f32, 0.72f32), if is_en { "Narrow" } else { "窄" }),
                                        ((680.0f32, 1.0f32), if is_en { "Normal" } else { "适中" }),
                                        ((560.0f32, 1.32f32), if is_en { "Wide" } else { "宽" }),
                                    ] {
                                        let active = (self.settings.reading_typography.column_width - cw).abs() < 55.0;
                                        if menu_row_option(ui, pal, None, lbl, active) {
                                            self.settings.reading_typography.column_width = cw;
                                            self.settings.reading_typography.page_margin = pm;
                                            dirty = true;
                                            close_pop = true;
                                        }
                                    }
                                }
                                ReadingTypoSubmenu::None => {}
                            }
                        });
                });
            sub_rect = Some(sresp.response.rect);
        }

        if dirty {
            self.settings.save();
        }
        if tone_changed {
            if is_flow_book {
                for tab in &mut self.tabs {
                    if tab.meta.as_ref().is_some_and(|m| m.kind.is_flow_native()) {
                        tab.invalidate_flow_slices();
                        tab.reading_layout_cache = None;
                    }
                }
            } else {
                for tab in &mut self.tabs {
                    tab.invalidate_page_textures();
                    tab.invalidate_flow_slices();
                }
                if let Some(sp) = &mut self.split_pane {
                    sp.invalidate_regions();
                }
                self.invalidate_all_link_previews();
            }
        }

        if close_pop {
            self.reading_dock_popover = None;
        } else {
            if let Some(np) = next_pop {
                self.reading_dock_popover = Some(np);
            }
            if ctx.input(|i| i.pointer.any_pressed()) {
                let ptr = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                let in_main = main_resp.response.rect.contains(ptr);
                let in_sub = sub_rect.is_some_and(|r| r.contains(ptr));
                let in_trig = anchor.contains(ptr);
                if !in_main && !in_sub && !in_trig {
                    self.reading_dock_popover = None;
                }
            }
        }
    }
}

/// Compute screen-space per-row rectangles for character span `[c0, c1)` inside a galley slice.
fn galley_span_rects(
    galley: &egui::Galley,
    galley_origin: Pos2,
    row_start: usize,
    row_end: usize,
    c0: usize,
    c1: usize,
) -> Vec<Rect> {
    let mut out = Vec::new();
    let total_chars = galley.text().chars().count();
    let lo = c0.min(total_chars);
    let hi = c1.min(total_chars);
    if lo >= hi {
        return out;
    }
    let r0 = galley.pos_from_cursor(egui::text::CCursor::new(lo));
    let r1 = galley.pos_from_cursor(egui::text::CCursor::new(hi));

    for r_idx in row_start..row_end.min(galley.rows.len()) {
        let rr = galley.rows[r_idx].rect();
        if rr.bottom() <= r0.top() + 1.0 || rr.top() >= r1.bottom() - 1.0 {
            continue;
        }
        let on_start = r0.center().y >= rr.top() - 1.0 && r0.center().y <= rr.bottom() + 1.0;
        let on_end = r1.center().y >= rr.top() - 1.0 && r1.center().y <= rr.bottom() + 1.0;
        let x0 = if on_start { r0.left() } else { rr.left() };
        let x1 = if on_end { r1.left() } else { rr.right() };
        if x1 > x0 + 0.5 {
            out.push(Rect::from_min_max(
                galley_origin + Vec2::new(x0, rr.top()),
                galley_origin + Vec2::new(x1, rr.bottom()),
            ));
        }
    }
    out
}

/// Paint smooth, seam-free per-row highlight rectangles behind text (never splits across CJK/ASCII fonts!).
#[allow(clippy::too_many_arguments)]
fn paint_live_annotation_fills(
    painter: &egui::Painter,
    galley: &egui::Galley,
    galley_origin: Pos2,
    row_start: usize,
    row_end: usize,
    annos: &[LiveAnnoSpan],
    hovered_anno_id: Option<u64>,
    dark_paper: bool,
    anno_screen_y: &mut HashMap<u64, f32>,
) {
    for a in annos {
        let is_hov = hovered_anno_id == Some(a.anno_id);
        let rects = galley_span_rects(galley, galley_origin, row_start, row_end, a.char_start, a.char_end);
        if let Some(first) = rects.first() {
            anno_screen_y.entry(a.anno_id).or_insert(first.center().y);
        }
        if a.is_highlight {
            let base = if dark_paper {
                let rgb = a.color.highlight_dark_paper_rgb();
                Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], if is_hov { 215 } else { 170 })
            } else {
                let mut f = a.color.highlight_fill();
                if is_hov {
                    f = with_alpha_factor(f, 1.45);
                }
                f
            };
            for r in rects {
                // Tighten vertically slightly for refined editorial highlighter look
                let tight = Rect::from_min_max(
                    Pos2::new(r.left() - 1.0, r.top() + 1.5),
                    Pos2::new(r.right() + 1.0, r.bottom() - 1.5),
                );
                painter.rect_filled(tight, 3.0, base);
            }
        } else if is_hov {
            // Soft hover tint on dashed-underlined note passages when hovering the corresponding note in margin
            let tint = with_alpha_factor(a.color.swatch(), if dark_paper { 0.22 } else { 0.14 });
            for r in rects {
                painter.rect_filled(r.shrink2(Vec2::new(0.0, 1.5)), 3.0, tint);
            }
        }
    }
}

/// Paint understated dashed underlines (notes), solid underlines, and strikeouts over text baselines.
#[allow(clippy::too_many_arguments)]
fn paint_live_annotation_strokes(
    painter: &egui::Painter,
    galley: &egui::Galley,
    galley_origin: Pos2,
    row_start: usize,
    row_end: usize,
    annos: &[LiveAnnoSpan],
    hovered_anno_id: Option<u64>,
    anno_screen_y: &mut HashMap<u64, f32>,
) {
    for a in annos {
        if !a.is_dashed_note && !a.is_underline && !a.is_strike {
            continue;
        }
        let is_hov = hovered_anno_id == Some(a.anno_id);
        let rects = galley_span_rects(galley, galley_origin, row_start, row_end, a.char_start, a.char_end);
        if let Some(first) = rects.first() {
            anno_screen_y.entry(a.anno_id).or_insert(first.center().y);
        }
        let col = with_alpha_factor(a.color.swatch(), if is_hov { 0.95 } else { 0.72 });
        let width = if is_hov { 1.7 } else { 1.3 };
        for r in rects {
            if a.is_strike {
                let y = r.center().y;
                painter.line_segment(
                    [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
                    Stroke::new(width, col),
                );
            } else if a.is_dashed_note {
                let y = (r.bottom() - 1.5).round() + 0.5;
                paint_dashed_hline(painter, r.left(), r.right(), y, Stroke::new(width, col));
            } else if a.is_underline {
                let y = (r.bottom() - 1.5).round() + 0.5;
                painter.line_segment(
                    [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
                    Stroke::new(width, col),
                );
            }
        }
    }
}

/// Paint live cross-style search highlights directly over galley rows (P0-04 + §8.2):
/// - Works across styled runs (e.g., bold `"机器"` + plain `"学习"` matches `"机器学习"` cleanly!).
/// - Requires ZERO repagination when typing in `Ctrl+F`!
#[allow(clippy::too_many_arguments)]
fn paint_live_search_highlights(
    painter: &egui::Painter,
    galley: &egui::Galley,
    galley_origin: Pos2,
    row_start: usize,
    row_end: usize,
    plain: &str,
    query: &str,
    fill: Color32,
) {
    if query.is_empty() || plain.is_empty() {
        return;
    }
    for (c0, c1) in crate::locator::find_all_normalized_matches(plain, query) {
        for r in galley_span_rects(galley, galley_origin, row_start, row_end, c0, c1) {
            painter.rect_filled(r.shrink2(Vec2::new(0.0, 1.0)), 2.5, fill);
        }
    }
}

fn paint_dashed_hline(painter: &egui::Painter, x0: f32, x1: f32, y: f32, stroke: Stroke) {
    const DASH: f32 = 4.0;
    const GAP: f32 = 3.0;
    let mut x = x0;
    while x < x1 {
        let end = (x + DASH).min(x1);
        painter.line_segment([Pos2::new(x, y), Pos2::new(end, y)], stroke);
        x += DASH + GAP;
    }
}

fn find_link_at_char(blk: &FlowBlock, char_idx: usize) -> Option<&FlowLinkTarget> {
    let runs = blk.runs()?;
    let mut cur = 0usize;
    for run in runs {
        let len = run.text.chars().count();
        if char_idx >= cur && char_idx < cur + len {
            return run.link.as_ref();
        }
        cur += len;
    }
    None
}

fn find_slice_containing(slices: &[RenderedTextSlice], pos: Pos2) -> Option<&RenderedTextSlice> {
    slices.iter().find(|s| s.clip_rect.contains(pos))
}

fn find_closest_slice(slices: &[RenderedTextSlice], pos: Pos2) -> Option<&RenderedTextSlice> {
    if let Some(exact) = find_slice_containing(slices, pos) {
        return Some(exact);
    }
    slices.iter().min_by(|a, b| {
        let da = rect_point_dist_sq(a.clip_rect, pos);
        let db = rect_point_dist_sq(b.clip_rect, pos);
        da.total_cmp(&db)
    })
}

fn rect_point_dist_sq(r: Rect, p: Pos2) -> f32 {
    let dx = (p.x - r.right()).max(r.left() - p.x).max(0.0);
    let dy = (p.y - r.bottom()).max(r.top() - p.y).max(0.0);
    dx * dx * 4.0 + dy * dy
}

fn find_anno_at_char(slice: &RenderedTextSlice, char_idx: usize) -> Option<u64> {
    slice.annos.iter().find_map(|a| {
        (char_idx >= a.char_start && char_idx <= a.char_end).then_some(a.anno_id)
    })
}

/// P1-08: Language-aware word boundary expansion on double-click:
/// - Preserves technical tokens (`C++`, `HTTP/2`, `3.5`, `snake_case`, hyphenated words).
/// - For CJK prose without spaces, stops cleanly at punctuation, structural particles
///   (`的/了/在/是/和/与/中/对/将/把/被/而/且/但/等`), and caps span to a natural 2–4 char word
///   window instead of swallowing an entire 18-char clause!
pub(super) fn expand_word_bounds(text: &str, char_idx: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let idx = char_idx.min(chars.len() - 1);
    let ch = chars[idx];
    let is_ascii_word = |c: char| {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '.')
    };
    if ch.is_ascii_alphanumeric() || (matches!(ch, '_' | '+') && idx > 0) {
        let mut lo = idx;
        while lo > 0 && is_ascii_word(chars[lo - 1]) {
            lo -= 1;
        }
        let mut hi = idx + 1;
        while hi < chars.len() && is_ascii_word(chars[hi]) {
            hi += 1;
        }
        // Trim trailing sentence dot/slash so `HTTP/2.` doesn't swallow the period
        while hi > lo + 1 && matches!(chars[hi - 1], '.' | '/' | '-') {
            hi -= 1;
        }
        while lo < hi - 1 && matches!(chars[lo], '.' | '/' | '-') {
            lo += 1;
        }
        return (lo, hi);
    }
    let is_sep = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '，' | '。' | '、' | '！' | '？' | '；' | '：' | '（' | '）' | '《' | '》' | '“'
                    | '”' | '‘' | '’' | '【' | '】' | '「' | '」' | ',' | '.' | '!' | '?' | ';'
                    | ':' | '(' | ')' | '[' | ']' | '"' | '\''
            )
    };
    if is_sep(ch) {
        return (idx, (idx + 1).min(chars.len()));
    }
    let is_cjk = |c: char| {
        matches!(
            c as u32,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF
        )
    };
    let is_cjk_stop = |c: char| {
        matches!(
            c,
            '的' | '了' | '着' | '过' | '在' | '是' | '和' | '与' | '及' | '或' | '而' | '且'
                | '但' | '却' | '就' | '都' | '也' | '还' | '把' | '被' | '将' | '对' | '从' | '向'
                | '于' | '为' | '以' | '中' | '里' | '上' | '下' | '后' | '前' | '等' | '会' | '能'
                | '可' | '不' | '没' | '有' | '这' | '那' | '其' | '之'
        )
    };
    if is_cjk(ch) {
        if is_cjk_stop(ch) {
            return (idx, (idx + 1).min(chars.len()));
        }
        // Find contiguous CJK non-stop run containing `idx`
        let mut run_lo = idx;
        while run_lo > 0 && is_cjk(chars[run_lo - 1]) && !is_cjk_stop(chars[run_lo - 1]) {
            run_lo -= 1;
        }
        let mut run_hi = idx + 1;
        while run_hi < chars.len() && is_cjk(chars[run_hi]) && !is_cjk_stop(chars[run_hi]) {
            run_hi += 1;
        }
        let run_len = run_hi - run_lo;
        if run_len <= 4 {
            return (run_lo, run_hi);
        }
        // For longer uninterrupted CJK runs, snap to a clean 2–4 char local phrase window around `idx`
        let lo = idx.saturating_sub(1).max(run_lo);
        let hi = (lo + 4).min(run_hi);
        let lo = hi.saturating_sub(4).max(run_lo).min(idx);
        return (lo, hi);
    }
    let mut lo = idx;
    while lo > 0 && !is_sep(chars[lo - 1]) && !is_cjk(chars[lo - 1]) && idx - lo < 10 {
        lo -= 1;
    }
    let mut hi = idx + 1;
    while hi < chars.len() && !is_sep(chars[hi]) && !is_cjk(chars[hi]) && hi - lo < 16 {
        hi += 1;
    }
    (lo, hi)
}

/// P1-22: Resolve a Markdown `#fragment` (either raw heading text or GitHub-style slug)
/// to the matching `FlowBlock::Heading` index inside `flow`.
pub(super) fn find_heading_block_by_fragment(flow: &FlowDocument, fragment: &str) -> Option<usize> {
    let target_norm = normalize_heading_slug(fragment);
    if target_norm.is_empty() {
        return None;
    }
    // 1) Exact slug / normalized match
    for (bi, blk) in flow.blocks.iter().enumerate() {
        if let FlowBlock::Heading { .. } = blk {
            let h_slug = normalize_heading_slug(&blk.plain_text());
            if h_slug == target_norm {
                return Some(bi);
            }
        }
    }
    // 2) Substring fallback (e.g. `#安装` matching `## 1. 安装说明`)
    for (bi, blk) in flow.blocks.iter().enumerate() {
        if let FlowBlock::Heading { .. } = blk {
            let h_slug = normalize_heading_slug(&blk.plain_text());
            if h_slug.contains(&target_norm) {
                return Some(bi);
            }
        }
    }
    None
}

fn normalize_heading_slug(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_' | '.' | ':' | '：' | '、' | '·'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn extract_selection_text(flow: &FlowDocument, lo: FlowTextPos, hi: FlowTextPos) -> String {
    if lo >= hi || flow.blocks.is_empty() {
        return String::new();
    }
    let b0 = lo.block_idx.min(flow.blocks.len() - 1);
    let b1 = hi.block_idx.min(flow.blocks.len() - 1);
    let mut out = String::new();
    for bi in b0..=b1 {
        let plain = flow.blocks[bi].plain_text();
        if plain.is_empty() {
            continue;
        }
        let chars: Vec<char> = plain.chars().collect();
        let c0 = if bi == b0 { lo.char_idx.min(chars.len()) } else { 0 };
        let c1 = if bi == b1 { hi.char_idx.min(chars.len()) } else { chars.len() };
        if c0 < c1 {
            if !out.is_empty() {
                out.push('\n');
            }
            for &ch in &chars[c0..c1] {
                out.push(ch);
            }
        }
    }
    out
}

/// Paginate a `FlowDocument` into exact visual columns using real `egui::Galley` row metrics.
#[allow(clippy::too_many_arguments)]
fn paginate_flow_document(
    ctx: &egui::Context,
    flow: &FlowDocument,
    col_w: f32,
    col_h: f32,
    typo: &crate::settings::ReadingTypography,
    rc: &ReadingColors,
    link_color: Color32,
    search_q: &str,
) -> Vec<BookColumn> {
    let family = typo.resolved_font_family();
    let mut columns: Vec<BookColumn> = Vec::new();
    let mut cur = BookColumn::default();
    let mut cur_y = 0.0f32;
    let para_gap = two_col_para_gap(typo);

    let push_col = |columns: &mut Vec<BookColumn>, cur: &mut BookColumn, cur_y: &mut f32| {
        if !cur.slices.is_empty() {
            columns.push(std::mem::take(cur));
        }
        *cur_y = 0.0;
    };

    let record_anchor = |cur: &mut BookColumn, bi: usize, pg: usize, yn: f32| {
        if cur.slices.is_empty() {
            cur.first_page = pg;
            cur.first_y_norm = yn;
            cur.first_block = bi;
        }
        cur.last_page = pg;
    };

    for (bi, blk) in flow.blocks.iter().enumerate() {
        let anchor = blk.anchor();
        match blk {
            FlowBlock::PageMarker { .. } => continue,
            FlowBlock::Heading { level, runs, .. } => {
                let mult = match level {
                    1 => 1.42,
                    2 => 1.24,
                    3 => 1.12,
                    _ => 1.04,
                };
                let sz = (typo.font_size * mult).clamp(15.0, 38.0);
                let top_space = if cur.slices.is_empty() {
                    0.0
                } else if *level <= 2 {
                    14.0
                } else {
                    8.0
                };
                let job = build_flow_layout_job(
                    runs,
                    sz,
                    family,
                    true,
                    typo.line_height * 0.86,
                    rc.ink_primary,
                    link_color,
                    rc.code_bg,
                    rc.search_hl,
                    search_q,
                    col_w,
                );
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let h = galley.size().y;
                if !cur.slices.is_empty() && cur_y + top_space + h + typo.font_size * 2.2 > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                let eff_top = if cur.slices.is_empty() { 0.0 } else { top_space };
                let row_end = galley.rows.len().max(1);
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::TextRows {
                    block_idx: bi,
                    kind: TextSliceKind::Heading,
                    galley,
                    row_start: 0,
                    row_end,
                    y_offset: 0.0,
                    height: h,
                    top_space: eff_top,
                    indent: 0.0,
                    prefix: None,
                });
                cur_y += eff_top + h + para_gap;
            }
            FlowBlock::Paragraph { runs, .. }
            | FlowBlock::Quote { runs, .. }
            | FlowBlock::ListItem { runs, .. } => {
                let (kind, indent, prefix, sz, ink) = match blk {
                    FlowBlock::Quote { .. } => (
                        TextSliceKind::Quote,
                        16.0,
                        None,
                        (typo.font_size * 0.96).max(13.0),
                        rc.ink_secondary,
                    ),
                    FlowBlock::ListItem {
                        depth,
                        ordered,
                        checked,
                        ..
                    } => {
                        let ind = 22.0 + (*depth as f32) * 16.0;
                        let pref = if let Some(chk) = checked {
                            if *chk { "☑" } else { "☐" }.to_owned()
                        } else if let Some(n) = ordered {
                            format!("{n}.")
                        } else {
                            "•".to_owned()
                        };
                        (
                            TextSliceKind::ListItem,
                            ind,
                            Some(pref),
                            typo.font_size,
                            rc.ink_primary,
                        )
                    }
                    _ => (
                        TextSliceKind::Paragraph,
                        0.0,
                        None,
                        typo.font_size,
                        rc.ink_primary,
                    ),
                };
                let first_indent = if kind == TextSliceKind::Paragraph && typo.first_line_indent {
                    typo.font_size * 2.0
                } else {
                    0.0
                };
                let job = build_flow_layout_job_indented(
                    runs,
                    sz,
                    family,
                    false,
                    typo.line_height,
                    ink,
                    link_color,
                    rc.code_bg,
                    rc.search_hl,
                    search_q,
                    (col_w - indent).max(120.0),
                    first_indent,
                );
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let total_rows = galley.rows.len();
                if total_rows == 0 {
                    continue;
                }

                let mut r_start = 0usize;
                while r_start < total_rows {
                    let y0 = galley.rows[r_start].rect().top();
                    let avail_h = (col_h - cur_y).max(0.0);
                    let mut r_end = r_start;
                    while r_end < total_rows {
                        let slice_h = galley.rows[r_end].rect().bottom() - y0;
                        if slice_h <= avail_h + 0.5 || (cur.slices.is_empty() && r_end == r_start) {
                            r_end += 1;
                        } else {
                            break;
                        }
                    }
                    if r_end == r_start {
                        push_col(&mut columns, &mut cur, &mut cur_y);
                        continue;
                    }
                    let slice_h = (galley.rows[r_end - 1].rect().bottom() - y0).max(sz);
                    record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                    cur.slices.push(BookSlice::TextRows {
                        block_idx: bi,
                        kind,
                        galley: galley.clone(),
                        row_start: r_start,
                        row_end: r_end,
                        y_offset: y0,
                        height: slice_h,
                        top_space: 0.0,
                        indent,
                        prefix: if r_start == 0 { prefix.clone() } else { None },
                    });
                    cur_y += slice_h + if r_end == total_rows { para_gap } else { 0.0 };
                    r_start = r_end;
                    if r_start < total_rows {
                        push_col(&mut columns, &mut cur, &mut cur_y);
                    }
                }
            }
            FlowBlock::Figure {
                aspect_ratio,
                caption,
                ..
            } => {
                let cap_h = if caption.as_ref().is_some_and(|c| !c.trim().is_empty()) {
                    24.0
                } else {
                    0.0
                };
                let max_h = (col_h * 0.78 - cap_h).max(72.0);
                let img_h = (col_w / aspect_ratio.max(0.2)).clamp(56.0, max_h);
                let total_h = img_h + cap_h;
                if !cur.slices.is_empty() && cur_y + total_h > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::Atomic {
                    block_idx: bi,
                    height: total_h,
                });
                cur_y += total_h + para_gap;
            }
            FlowBlock::Callout { runs, .. } => {
                let est_lines = (crate::flow_doc::runs_plain_text(runs).chars().count() as f32
                    / (col_w / typo.font_size).max(12.0))
                .ceil()
                .max(1.0);
                let total_h = (est_lines * typo.font_size * 1.65 + 46.0).min(col_h * 0.85);
                if !cur.slices.is_empty() && cur_y + total_h > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::Atomic {
                    block_idx: bi,
                    height: total_h,
                });
                cur_y += total_h + para_gap;
            }
            FlowBlock::MathBlock { display_text, .. } => {
                let lines = display_text.lines().count().max(1) as f32;
                let total_h = (lines * typo.font_size * 1.6 + 28.0).min(col_h * 0.6);
                if !cur.slices.is_empty() && cur_y + total_h > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::Atomic {
                    block_idx: bi,
                    height: total_h,
                });
                cur_y += total_h + para_gap;
            }
            FlowBlock::CodeBlock { code, language, .. } => {
                let lines = code.lines().count().max(1) as f32;
                let code_sz = (typo.font_size * 0.82).clamp(11.0, 18.0);
                let total_h = (lines * code_sz * 1.38
                    + 28.0
                    + if language.is_empty() { 0.0 } else { 18.0 })
                .min(col_h * 0.85);
                if !cur.slices.is_empty() && cur_y + total_h > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::Atomic {
                    block_idx: bi,
                    height: total_h,
                });
                cur_y += total_h + para_gap;
            }
            FlowBlock::Table { headers, rows, .. } => {
                let row_cnt = rows.len() + usize::from(!headers.is_empty());
                let total_h = ((row_cnt as f32) * (typo.font_size * 1.85) + 20.0).min(col_h * 0.85);
                if !cur.slices.is_empty() && cur_y + total_h > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::Atomic {
                    block_idx: bi,
                    height: total_h,
                });
                cur_y += total_h + para_gap;
            }
            FlowBlock::Divider { .. } => {
                let total_h = 20.0;
                if !cur.slices.is_empty() && cur_y + total_h > col_h {
                    push_col(&mut columns, &mut cur, &mut cur_y);
                }
                record_anchor(&mut cur, bi, anchor.page, anchor.norm_rect.y0);
                cur.slices.push(BookSlice::Atomic {
                    block_idx: bi,
                    height: total_h,
                });
                cur_y += total_h + para_gap;
            }
        }
    }

    push_col(&mut columns, &mut cur, &mut cur_y);
    if columns.is_empty() {
        columns.push(BookColumn::default());
    }
    columns
}

fn find_chapter_title_for_page(flow: &FlowDocument, page: usize) -> Option<String> {
    fn walk(items: &[OutlineItem], page: usize, best: &mut Option<String>) {
        for item in items {
            if let Some(p) = item.page
                && p <= page
                && !item.title.trim().is_empty()
            {
                *best = Some(item.title.trim().to_owned());
            }
            if !item.children.is_empty() {
                walk(&item.children, page, best);
            }
        }
    }
    let mut best: Option<String> = None;
    walk(&flow.outlines, page, &mut best);
    best
}

/// Resolve the right-side running header label without EVER repeating the book title on both sides!
pub(super) fn resolve_running_header_right(
    flow: &FlowDocument,
    book_title: &str,
    page: usize,
    is_pdf: bool,
    is_en: bool,
) -> String {
    let total = flow.page_count.max(1);
    let fallback = if is_pdf {
        if is_en {
            format!("Page {} of {total}", page + 1)
        } else {
            format!("第 {} / {total} 页", page + 1)
        }
    } else if is_en {
        format!("Section {} / {total}", page + 1)
    } else {
        format!("第 {} / {total} 节", page + 1)
    };
    let Some(chap) = find_chapter_title_for_page(flow, page) else {
        return fallback;
    };
    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '–' | '—' | ':' | '：'))
            .flat_map(|c| c.to_lowercase())
            .collect()
    };
    let nc = norm(&chap);
    let nt = norm(book_title);
    if nc.is_empty() || nc == nt || (!nt.is_empty() && (nt.starts_with(&nc) || nc.starts_with(&nt))) {
        fallback
    } else {
        chap
    }
}

/// Compute the exact Unicode scalar offset of the first visible line inside a rendered slice
/// (fixes P0-02 §changes: multi-screen paragraphs now resume & bookmark at the exact visible line!).
fn first_visible_char_in_slice(sl: &RenderedTextSlice, top_y: f32) -> usize {
    if sl.galley.rows.is_empty() {
        return 0;
    }
    let mut char_acc = 0usize;
    for row in &sl.galley.rows {
        let row_bottom = sl.galley_origin.y + row.rect().bottom();
        if row_bottom >= top_y {
            return char_acc;
        }
        char_acc += usize::from(row.char_count_including_newline());
    }
    char_acc
}

/// Compute the exact `(block_idx, char_offset)` of the VERY FIRST slice in a paginated column
/// (guarantees `block_idx` and `char_offset` always belong to the exact same block!).
fn first_block_and_char_of_column(col: &BookColumn) -> (usize, usize) {
    match col.slices.first() {
        Some(BookSlice::TextRows {
            block_idx,
            galley,
            row_start,
            ..
        }) => {
            let c0 = galley
                .rows
                .iter()
                .take(*row_start)
                .map(|r| usize::from(r.char_count_including_newline()))
                .sum();
            (*block_idx, c0)
        }
        Some(BookSlice::Atomic { block_idx, .. }) => (*block_idx, 0),
        None => (col.first_block, 0),
    }
}

/// Find the paginated column index that actually contains `(target_block, target_char_offset)`
/// so jumping into the middle of a 3-screen paragraph lands on the right two-page spread!
fn find_column_for_block_char(
    columns: &[BookColumn],
    target_block: usize,
    target_char: usize,
) -> usize {
    let mut fallback_col: Option<usize> = None;
    for (ci, col) in columns.iter().enumerate() {
        for sl in &col.slices {
            match sl {
                BookSlice::TextRows {
                    block_idx,
                    galley,
                    row_start,
                    row_end,
                    ..
                } if *block_idx == target_block => {
                    if fallback_col.is_none() {
                        fallback_col = Some(ci);
                    }
                    let c0: usize = galley
                        .rows
                        .iter()
                        .take(*row_start)
                        .map(|r| usize::from(r.char_count_including_newline()))
                        .sum();
                    let c1: usize = c0
                        + galley
                            .rows
                            .iter()
                            .skip(*row_start)
                            .take(row_end.saturating_sub(*row_start))
                            .map(|r| usize::from(r.char_count_including_newline()))
                            .sum::<usize>();
                    if target_char >= c0 && target_char < c1.max(c0 + 1) {
                        return ci;
                    }
                }
                _ if sl.block_idx() >= target_block => {
                    if fallback_col.is_none() {
                        fallback_col = Some(ci);
                    }
                }
                _ => {}
            }
        }
    }
    fallback_col.unwrap_or(0)
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Paint a crisp seamless triangular speech-bubble pointer beak ("小啾啾") on the top or bottom edge of a card.
fn paint_speech_bubble_beak(
    painter: &egui::Painter,
    card_rect: Rect,
    anchor_x: f32,
    points_up: bool,
    fill: Color32,
    border: Color32,
) {
    let half_w = 7.5f32;
    let beak_h = 7.5f32;
    let cx = anchor_x.clamp(
        card_rect.left() + 26.0,
        (card_rect.right() - 26.0).max(card_rect.left() + 26.0),
    );
    let (base_y, tip_y, seam_y) = if points_up {
        (card_rect.top() + 1.0, card_rect.top() - beak_h, card_rect.top() + 0.5)
    } else {
        (card_rect.bottom() - 1.0, card_rect.bottom() + beak_h, card_rect.bottom() - 0.5)
    };
    let left_pt = Pos2::new(cx - half_w, base_y);
    let right_pt = Pos2::new(cx + half_w, base_y);
    let tip_pt = Pos2::new(cx, tip_y);
    painter.add(egui::Shape::convex_polygon(
        vec![left_pt, tip_pt, right_pt],
        fill,
        Stroke::NONE,
    ));
    // Mask the 1px card border across the beak base so the beak merges organically into the bubble
    painter.line_segment(
        [Pos2::new(cx - half_w + 1.0, seam_y), Pos2::new(cx + half_w - 1.0, seam_y)],
        Stroke::new(2.0, fill),
    );
    painter.line_segment([left_pt, tip_pt], Stroke::new(1.0, border));
    painter.line_segment([tip_pt, right_pt], Stroke::new(1.0, border));
}

/// Build clean base `LayoutJob` for typography + inline search highlights (annotations paint separately!).
#[allow(clippy::too_many_arguments)]
fn build_flow_layout_job(
    runs: &[FlowRun],
    font_size: f32,
    family_id: &str,
    force_bold: bool,
    line_height_mult: f32,
    ink_color: Color32,
    link_color: Color32,
    code_bg: Color32,
    search_hl: Color32,
    search_q: &str,
    wrap_width: f32,
) -> egui::text::LayoutJob {
    build_flow_layout_job_indented(
        runs,
        font_size,
        family_id,
        force_bold,
        line_height_mult,
        ink_color,
        link_color,
        code_bg,
        search_hl,
        search_q,
        wrap_width,
        0.0,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_flow_layout_job_indented(
    runs: &[FlowRun],
    font_size: f32,
    family_id: &str,
    force_bold: bool,
    line_height_mult: f32,
    ink_color: Color32,
    link_color: Color32,
    code_bg: Color32,
    search_hl: Color32,
    search_q: &str,
    wrap_width: f32,
    first_line_indent: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: wrap_width,
            ..Default::default()
        },
        ..Default::default()
    };
    let lh = Some(font_size * line_height_mult);
    let mut pending_indent = first_line_indent;

    for run in runs {
        let is_bold = force_bold || run.bold;
        let font_id = if run.code {
            FontId::monospace((font_size * 0.88).clamp(11.5, 22.0))
        } else {
            reading_font_named(font_size, family_id, is_bold)
        };
        let base_fmt = egui::TextFormat {
            font_id,
            color: if run.link.is_some() {
                link_color
            } else {
                ink_color
            },
            background: if run.code {
                code_bg
            } else {
                Color32::TRANSPARENT
            },
            italics: run.italic,
            strikethrough: if run.strike {
                Stroke::new(1.0, ink_color)
            } else {
                Stroke::NONE
            },
            underline: if run.link.is_some() {
                Stroke::new(1.0, with_alpha_factor(link_color, 0.55))
            } else {
                Stroke::NONE
            },
            line_height: lh,
            ..Default::default()
        };

        let lead = std::mem::take(&mut pending_indent);
        if search_q.is_empty() {
            job.append(&run.text, lead, base_fmt);
        } else {
            let lower = run.text.to_lowercase();
            let mut cur = 0usize;
            let mut first_piece = lead;
            while cur < lower.len() {
                if let Some(rel) = lower[cur..].find(search_q) {
                    let s = cur + rel;
                    let e = s + search_q.len();
                    if s > cur && run.text.is_char_boundary(cur) && run.text.is_char_boundary(s) {
                        job.append(&run.text[cur..s], std::mem::take(&mut first_piece), base_fmt.clone());
                    }
                    if run.text.is_char_boundary(s) && run.text.is_char_boundary(e) {
                        let mut hl_fmt = base_fmt.clone();
                        hl_fmt.background = search_hl;
                        job.append(&run.text[s..e], std::mem::take(&mut first_piece), hl_fmt);
                    }
                    cur = e.max(cur + 1);
                } else {
                    if run.text.is_char_boundary(cur) {
                        job.append(&run.text[cur..], std::mem::take(&mut first_piece), base_fmt.clone());
                    }
                    break;
                }
            }
        }
    }
    job
}

/// Lightweight, restrained syntax highlighting for Markdown/EPUB code blocks (zero external deps).
fn build_syntax_code_job(
    code: &str,
    _language: &str,
    size: f32,
    rc: &ReadingColors,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font = FontId::monospace(size);
    let col_plain = rc.ink_primary;
    let col_kw = if rc.dark_paper {
        Color32::from_rgb(138, 180, 248)
    } else {
        Color32::from_rgb(28, 92, 184)
    };
    let col_str = if rc.dark_paper {
        Color32::from_rgb(129, 201, 149)
    } else {
        Color32::from_rgb(32, 128, 72)
    };
    let col_comment = rc.ink_muted;
    let col_num = if rc.dark_paper {
        Color32::from_rgb(232, 184, 114)
    } else {
        Color32::from_rgb(168, 96, 20)
    };

    let fmt = |c: Color32| egui::TextFormat {
        font_id: font.clone(),
        color: c,
        line_height: Some(size * 1.42),
        ..Default::default()
    };

    for (li, line) in code.lines().enumerate() {
        if li > 0 {
            job.append("\n", 0.0, fmt(col_plain));
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('#') || trimmed.starts_with("--") {
            job.append(line, 0.0, fmt(col_comment));
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            // Inline comment `//`
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                job.append(&line[i..], 0.0, fmt(col_comment));
                break;
            }
            // Quoted string literal
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let q = bytes[i];
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == q {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                job.append(&line[start..i], 0.0, fmt(col_str));
                continue;
            }
            // Number token
            if bytes[i].is_ascii_digit() {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
                {
                    i += 1;
                }
                job.append(&line[start..i], 0.0, fmt(col_num));
                continue;
            }
            // Identifier / keyword
            if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let tok = &line[start..i];
                let is_kw = matches!(
                    tok,
                    "fn" | "let" | "mut" | "pub" | "struct" | "enum" | "impl" | "trait" | "use"
                        | "mod" | "if" | "else" | "match" | "for" | "while" | "loop" | "return"
                        | "async" | "await" | "const" | "static" | "type" | "where" | "def"
                        | "class" | "import" | "from" | "function" | "var" | "true" | "false"
                        | "None" | "Some" | "Ok" | "Err" | "self" | "Self" | "in" | "as"
                );
                job.append(tok, 0.0, fmt(if is_kw { col_kw } else { col_plain }));
                continue;
            }
            // Any other char (safe UTF-8 step)
            let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
            job.append(&line[i..i + ch_len], 0.0, fmt(col_plain));
            i += ch_len;
        }
    }
    job
}
