//! Unified source-level location & navigation arbitration model (P0-02 & P0-03).
//!
//! Shared across Reading Mode resume, Bookmarks, Back/Forward history, Search/Note Wall jumps,
//! Split View synchronization, and drift-proof Annotation source anchoring.
//!
//! Offset convention:
//! - All character offsets inside `ContentLocator` and `SourceSegment` are **Unicode scalar**
//!   indices (`str::chars()`) over decoded plain text, using half-open `[start, end)` intervals.
//! - Matching normalization produces an exact back-mapping table (`norm_char_idx -> orig_char_idx`)
//!   so CJK, fullwidth/halfwidth punctuation, whitespace collapse, and soft hyphens never drift.

use crate::annotations::NormRect;
use crate::flow_doc::{FlowBlock, FlowDocument};
use serde::{Deserialize, Serialize};

pub const QUOTE_NORM_VERSION: u8 = 1;

/// Exact text quote + surrounding context for drift-resistant re-anchoring across
/// font-size changes, column reflow, asynchronous PDF page loads, and minor source edits.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextQuoteAnchor {
    pub exact: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suffix: String,
    #[serde(default = "default_norm_version")]
    pub norm_version: u8,
}

fn default_norm_version() -> u8 {
    QUOTE_NORM_VERSION
}

impl TextQuoteAnchor {
    /// Extract an anchor from `plain` covering Unicode scalar range `[char_start, char_end)`
    /// along with up to `ctx_chars` characters of prefix and suffix context.
    pub fn from_char_slice(plain: &str, char_start: usize, char_end: usize, ctx_chars: usize) -> Self {
        let chars: Vec<char> = plain.chars().collect();
        let len = chars.len();
        let s = char_start.min(len);
        let e = char_end.min(len).max(s);
        let p0 = s.saturating_sub(ctx_chars);
        let s1 = (e + ctx_chars).min(len);
        Self {
            exact: chars[s..e].iter().collect(),
            prefix: chars[p0..s].iter().collect(),
            suffix: chars[e..s1].iter().collect(),
            norm_version: QUOTE_NORM_VERSION,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.exact.trim().is_empty()
    }
}

/// Universal source-level location for any supported format (PDF, EPUB, Markdown, TXT, CBZ, Image).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContentLocator {
    /// Logical page / EPUB spine index / image index.
    pub page: usize,
    /// Fallback normalized vertical position `[0.0, 1.0]` within `page`.
    pub y_norm: f32,
    /// Optional fixed-layout canvas scroll Y (px) or long-image vertical offset.
    #[serde(default)]
    pub scroll_y: f32,
    /// Relative non-marker block index within `page` (immune to earlier pages loading asynchronously!).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_in_page: Option<usize>,
    /// Unicode scalar offset within the target block (for mid-paragraph resume & bookmarks).
    #[serde(default)]
    pub char_offset: usize,
    /// Nearest heading / chapter title (human-readable progress & fallback matching).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_title: Option<String>,
    /// Short sentence/line quote + prefix/suffix context around the anchor point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<TextQuoteAnchor>,
    /// Unrotated normalized PDF rect when sourced from a PDF page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_rect: Option<NormRect>,
    /// Optional archive member name (EPUB spine href or CBZ image filename).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_name: Option<String>,
}

impl ContentLocator {
    pub fn from_page_y(page: usize, y_norm: f32) -> Self {
        Self {
            page,
            y_norm: y_norm.clamp(0.0, 1.0),
            ..Self::default()
        }
    }

    /// Build a rich sentence-level locator from a `FlowDocument` block and character offset.
    pub fn from_flow_position(flow: &FlowDocument, block_idx: usize, char_offset: usize) -> Option<Self> {
        let blk = flow.blocks.get(block_idx)?;
        let anchor = blk.anchor();
        let page = anchor.page;
        let block_in_page = relative_block_index_in_page(flow, block_idx);
        let plain = blk.plain_text();
        let total_chars = plain.chars().count();
        let c0 = char_offset.min(total_chars);
        let c1 = (c0 + 36).min(total_chars);
        let quote = if total_chars > 0 {
            let (qs, qe) = if c0 < c1 {
                (c0, c1)
            } else {
                (total_chars.saturating_sub(36), total_chars)
            };
            let q = TextQuoteAnchor::from_char_slice(&plain, qs, qe, 28);
            (!q.is_empty()).then_some(q)
        } else {
            None
        };
        let chapter_title = nearest_heading_title(flow, block_idx);
        Some(Self {
            page,
            y_norm: anchor.norm_rect.y0.clamp(0.0, 1.0),
            scroll_y: 0.0,
            block_in_page: Some(block_in_page),
            char_offset: c0,
            chapter_title,
            quote,
            pdf_rect: (anchor.norm_rect.height() > 0.001).then_some(anchor.norm_rect),
            member_name: None,
        })
    }

    /// Human-readable default bookmark label (`"章节名 · 这一句开头"` or `"第 N 页"`).
    pub fn default_bookmark_label(&self, is_en: bool) -> String {
        let snippet: String = self
            .quote
            .as_ref()
            .map(|q| q.exact.trim())
            .unwrap_or("")
            .chars()
            .take(22)
            .collect();
        match (&self.chapter_title, snippet.is_empty()) {
            (Some(ch), false) if !ch.trim().is_empty() => {
                let ch_short: String = ch.trim().chars().take(16).collect();
                format!("{ch_short} · {snippet}")
            }
            (_, false) => snippet,
            (Some(ch), true) if !ch.trim().is_empty() => ch.trim().chars().take(28).collect(),
            _ => {
                if is_en {
                    format!("Page {}", self.page + 1)
                } else {
                    format!("第 {} 页", self.page + 1)
                }
            }
        }
    }

    /// True if two locators refer to essentially the same reading point (used for bookmark toggle & nav dedup).
    pub fn matches_same_spot(&self, other: &Self) -> bool {
        if self.page != other.page {
            return false;
        }
        if let (Some(a), Some(b)) = (self.block_in_page, other.block_in_page) {
            return a == b && self.char_offset.abs_diff(other.char_offset) <= 24;
        }
        (self.y_norm - other.y_norm).abs() < 0.04
    }
}

/// Source segment belonging to one logical page / chapter inside a multi-block or cross-page annotation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceSegment {
    pub page: usize,
    /// Relative non-marker block index on `page` (stable even when earlier pages load later!).
    pub block_in_page: usize,
    /// Unicode scalar half-open range `[char_start, char_end)` inside that block's plain text.
    pub char_start: usize,
    pub char_end: usize,
    pub segment_text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_rects: Vec<NormRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_obj: Option<(u32, u16)>,
    /// True when the source page containing this segment was deleted during PDF page reorganization (A24).
    /// Preserves the original segment count & evidence so the annotation resolves as `Partial`, NEVER `Verified`!
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing_page: bool,
}

/// Complete, drift-proof source anchor for an annotation (P0-03).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition_fingerprint: Option<String>,
    pub quote: TextQuoteAnchor,
    #[serde(default)]
    pub segments: Vec<SourceSegment>,
}

/// Navigation priority arbitration (P0-02): higher priority always wins over pending lower priority!
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NavigationPriority {
    DefaultStart = 0,
    DocViewRestore = 1,
    SessionRestore = 2,
    HistoryStep = 3,
    ExplicitUserJump = 4,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct NavigationRequest {
    pub id: u64,
    pub destination: ContentLocator,
    pub priority: NavigationPriority,
    pub record_history: bool,
}

impl NavigationRequest {
    pub fn new(
        id: u64,
        destination: ContentLocator,
        priority: NavigationPriority,
        record_history: bool,
    ) -> Self {
        Self {
            id,
            destination,
            priority,
            record_history,
        }
    }
}

// =========================================================================
// Text Normalization with Exact Back-Mapping Table
// =========================================================================

#[derive(Clone, Debug, Default)]
pub struct NormalizedText {
    /// Lowercased, whitespace-collapsed, fullwidth-folded text.
    pub norm_chars: Vec<char>,
    /// `orig_char_idx[i]` gives the exact Unicode scalar index in the original string for `norm_chars[i]`.
    pub orig_char_idx: Vec<usize>,
}

/// Normalize text for drift-proof matching while preserving an exact back-mapping table
/// (`norm_char_idx -> original Unicode scalar index`).
pub fn normalize_with_map(text: &str) -> NormalizedText {
    let mut norm_chars = Vec::with_capacity(text.len());
    let mut orig_char_idx = Vec::with_capacity(text.len());
    let mut last_was_space = true;

    for (orig_ci, ch) in text.chars().enumerate() {
        // Skip soft hyphen & zero-width formatting characters
        if matches!(ch, '\u{00AD}' | '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}') {
            continue;
        }
        if ch.is_whitespace() {
            if !last_was_space {
                norm_chars.push(' ');
                orig_char_idx.push(orig_ci);
                last_was_space = true;
            }
            continue;
        }
        last_was_space = false;
        let folded = fold_fullwidth_ascii(ch);
        for lc in folded.to_lowercase() {
            norm_chars.push(lc);
            orig_char_idx.push(orig_ci);
        }
    }
    if norm_chars.last() == Some(&' ') {
        norm_chars.pop();
        orig_char_idx.pop();
    }
    NormalizedText {
        norm_chars,
        orig_char_idx,
    }
}

fn fold_fullwidth_ascii(ch: char) -> char {
    match ch {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
        '\u{3000}' => ' ',
        '“' | '”' => '"',
        '‘' | '’' => '\'',
        '—' | '–' => '-',
        _ => ch,
    }
}

/// Single authoritative normalized matching kernel operating on pre-normalized haystack & needle (Q14 / Q33 / A52):
/// - Lazily collects `orig_chars` ONLY if at least one match occurs (zero allocation on misses!).
/// - Preserves exact overlapping match semantics and bit-for-bit identical results to `all().take(k)`.
pub fn find_normalized_in_precomputed(
    nh: &NormalizedText,
    haystack: &str,
    nn: &NormalizedText,
    limit: Option<usize>,
) -> Vec<(usize, usize)> {
    if limit == Some(0) {
        return Vec::new();
    }
    let nlen = nn.norm_chars.len();
    if nlen == 0 || nh.norm_chars.len() < nlen {
        return Vec::new();
    }
    let mut orig_chars: Option<Vec<char>> = None;
    let mut out = Vec::new();
    let first_ch = nn.norm_chars[0];
    let mut i = 0usize;
    let max_i = nh.norm_chars.len() - nlen;
    while i <= max_i {
        if nh.norm_chars[i] == first_ch && nh.norm_chars[i..i + nlen] == nn.norm_chars[..] {
            let chars_ref = orig_chars.get_or_insert_with(|| haystack.chars().collect());
            let orig_total = chars_ref.len();
            let orig_s = nh.orig_char_idx[i];
            let mut orig_e = if i + nlen < nh.orig_char_idx.len() {
                nh.orig_char_idx[i + nlen]
            } else {
                orig_total
            };
            orig_e = orig_e.min(orig_total);
            while orig_e > orig_s && chars_ref[orig_e - 1].is_whitespace() {
                orig_e -= 1;
            }
            if orig_s < orig_e {
                out.push((orig_s, orig_e));
                if let Some(lim) = limit
                    && out.len() >= lim
                {
                    break;
                }
            }
        }
        i += 1;
    }
    out
}

/// Single authoritative normalized matching entry point (Q14 / Q33):
/// delegates directly to `find_normalized_in_precomputed`.
pub fn find_normalized_matches_limited(
    haystack: &str,
    needle: &str,
    limit: Option<usize>,
) -> Vec<(usize, usize)> {
    if limit == Some(0) {
        return Vec::new();
    }
    let nh = normalize_with_map(haystack);
    let nn = normalize_with_map(needle);
    find_normalized_in_precomputed(&nh, haystack, &nn, limit)
}

/// Find all occurrences of `needle` inside `haystack` using normalized matching,
/// returning original Unicode scalar ranges `(orig_char_start, orig_char_end)`.
pub fn find_all_normalized_matches(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    find_normalized_matches_limited(haystack, needle, None)
}

/// Score how well `(orig_s, orig_e)` inside `plain` matches `quote.prefix` and `quote.suffix`.
pub fn context_match_score(plain: &str, orig_s: usize, orig_e: usize, quote: &TextQuoteAnchor) -> usize {
    let chars: Vec<char> = plain.chars().collect();
    let mut score = 0usize;
    if !quote.prefix.trim().is_empty() {
        let p_len = quote.prefix.chars().count().min(32);
        let before: String = chars[orig_s.saturating_sub(p_len + 6)..orig_s].iter().collect();
        let nb = normalize_with_map(&before).norm_chars;
        let np = normalize_with_map(&quote.prefix).norm_chars;
        for (a, b) in nb.iter().rev().zip(np.iter().rev()) {
            if a == b {
                score += 2;
            } else {
                break;
            }
        }
    }
    if !quote.suffix.trim().is_empty() {
        let s_len = quote.suffix.chars().count().min(32);
        let after: String = chars[orig_e..(orig_e + s_len + 6).min(chars.len())]
            .iter()
            .collect();
        let na = normalize_with_map(&after).norm_chars;
        let ns = normalize_with_map(&quote.suffix).norm_chars;
        for (a, b) in na.iter().zip(ns.iter()) {
            if a == b {
                score += 2;
            } else {
                break;
            }
        }
    }
    score
}

// =========================================================================
// FlowDocument Relative Block Helpers & Locator Resolution
// =========================================================================

/// Compute the 0-based non-marker block index of `block_idx` within its logical `page`.
/// Immune to earlier PDF pages being inserted asynchronously!
pub fn relative_block_index_in_page(flow: &FlowDocument, block_idx: usize) -> usize {
    let Some(target) = flow.blocks.get(block_idx) else {
        return 0;
    };
    let page = target.anchor().page;
    let mut rel = 0usize;
    for (bi, blk) in flow.blocks.iter().enumerate() {
        if bi == block_idx {
            return rel;
        }
        if blk.anchor().page == page && !matches!(blk, FlowBlock::PageMarker { .. }) {
            rel += 1;
        }
    }
    rel
}

/// Resolve `(page, block_in_page)` back to the current global `block_idx` inside `flow`.
pub fn global_block_for_page_rel(
    flow: &FlowDocument,
    page: usize,
    block_in_page: usize,
) -> Option<usize> {
    let mut rel = 0usize;
    for (bi, blk) in flow.blocks.iter().enumerate() {
        if blk.anchor().page == page && !matches!(blk, FlowBlock::PageMarker { .. }) {
            if rel == block_in_page {
                return Some(bi);
            }
            rel += 1;
        }
    }
    None
}

/// Find the nearest preceding `Heading` block's plain text for contextual labels & fallback matching.
pub fn nearest_heading_title(flow: &FlowDocument, block_idx: usize) -> Option<String> {
    let end = block_idx.min(flow.blocks.len().saturating_sub(1));
    for bi in (0..=end).rev() {
        if let FlowBlock::Heading { .. } = &flow.blocks[bi] {
            let t = flow.blocks[bi].plain_text();
            let tr = t.trim();
            if !tr.is_empty() {
                return Some(tr.to_owned());
            }
        }
    }
    None
}

/// Resolve a `ContentLocator` into `(global_block_idx, char_offset)` inside `flow`.
/// Uses multi-tier precision:
/// 1. Exact relative block on `loc.page` verified by quote/context.
/// 2. Quote + prefix/suffix search on `loc.page` (handles minor block split/merge).
/// 3. Quote + prefix/suffix search across whole `flow` (handles shifted page/chapter numbering).
/// 4. Chapter title + relative offset / `(page, y_norm)` graceful fallback.
pub fn resolve_locator_in_flow(flow: &FlowDocument, loc: &ContentLocator) -> Option<(usize, usize)> {
    if flow.blocks.is_empty() {
        return None;
    }

    // 1) Try direct relative block on the expected page first
    if let Some(rel) = loc.block_in_page
        && let Some(bi) = global_block_for_page_rel(flow, loc.page, rel)
    {
        let plain = flow.blocks[bi].plain_text();
        if let Some(ref q) = loc.quote
            && !q.is_empty()
        {
            let hits = find_all_normalized_matches(&plain, &q.exact);
            if let Some(&(s, _)) = hits.iter().max_by_key(|&&(s, e)| {
                let ctx = context_match_score(&plain, s, e, q);
                let dist_bonus = 100usize.saturating_sub(s.abs_diff(loc.char_offset).min(100));
                ctx * 10 + dist_bonus
            }) {
                return Some((bi, s));
            }
        } else {
            let clamped = loc.char_offset.min(plain.chars().count());
            return Some((bi, clamped));
        }
    }

    // 2) Quote + context search within `loc.page`
    if let Some(ref q) = loc.quote
        && !q.is_empty()
    {
        let mut best_same_page: Option<(usize, usize, usize)> = None; // (bi, char_s, score)
        for (bi, blk) in flow.blocks.iter().enumerate() {
            if blk.anchor().page != loc.page || matches!(blk, FlowBlock::PageMarker { .. }) {
                continue;
            }
            let plain = blk.plain_text();
            for (s, e) in find_all_normalized_matches(&plain, &q.exact) {
                let score = 1 + context_match_score(&plain, s, e, q);
                if best_same_page.is_none_or(|(_, _, bs)| score > bs) {
                    best_same_page = Some((bi, s, score));
                }
            }
        }
        if let Some((bi, s, _)) = best_same_page {
            return Some((bi, s));
        }

        // 3) Quote + context search across whole document (in case headings/splits shifted pages)
        let mut best_global: Option<(usize, usize, usize)> = None;
        for (bi, blk) in flow.blocks.iter().enumerate() {
            if matches!(blk, FlowBlock::PageMarker { .. }) {
                continue;
            }
            let plain = blk.plain_text();
            for (s, e) in find_all_normalized_matches(&plain, &q.exact) {
                let score = 1 + context_match_score(&plain, s, e, q);
                if best_global.is_none_or(|(_, _, bs)| score > bs) {
                    best_global = Some((bi, s, score));
                }
            }
        }
        if let Some((bi, s, _)) = best_global {
            return Some((bi, s));
        }
    }

    // 4) Fallback to `(page, y_norm)`
    flow.block_for_page_y(loc.page, loc.y_norm).map(|bi| (bi, 0))
}
