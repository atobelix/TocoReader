//! Unified structured reading document IR (`FlowDocument`) shared across EPUB, Markdown,
//! Plain Text, and Lossless Hybrid PDF Reading Mode.

pub mod epub;
pub mod markdown;
pub mod pdf_reflow;
pub mod xml;

use crate::annotations::NormRect;
use crate::pdf_engine::OutlineItem;
use std::collections::HashMap;

/// Exact source coordinate for a reflowed block so Reading Mode can round-trip losslessly
/// back to the original page/location (and map annotations back to exact PDF coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowSourceAnchor {
    pub page: usize,
    pub norm_rect: NormRect,
}

impl FlowSourceAnchor {
    pub fn page_only(page: usize) -> Self {
        Self {
            page,
            norm_rect: NormRect {
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 0.0,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FlowLinkTarget {
    Block(usize),
    Page { page: usize, y_norm: f32 },
    Uri(String),
    /// Inline footnote key resolved via `FlowDocument::footnotes` (opens quiet floating preview popover!).
    Footnote(String),
    /// Same-document Markdown/EPUB heading anchor (e.g. `[安装说明](#安装)` — P1-22).
    HeadingFragment(String),
    /// Local relative document link (e.g. Obsidian `[[Note#Section]]` or `[link](./other.md#安装)`).
    LocalFile(std::path::PathBuf),
    /// Local relative document link WITH a heading `#fragment` target (P1-22).
    LocalFileWithFragment {
        path: std::path::PathBuf,
        fragment: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlowRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<FlowLinkTarget>,
    /// Inclusive `[start_glyph, end_glyph]` range on `anchor.page` when sourced from a PDF.
    /// Allows highlights created in Reading Mode to persist as exact PDF `NormRect` highlights!
    pub pdf_glyph_range: Option<(usize, usize)>,
}

impl FlowRun {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bold: false,
            italic: false,
            code: false,
            strike: false,
            link: None,
            pdf_glyph_range: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum FlowBlock {
    Heading {
        level: u8,
        runs: Vec<FlowRun>,
        anchor: FlowSourceAnchor,
    },
    Paragraph {
        runs: Vec<FlowRun>,
        anchor: FlowSourceAnchor,
    },
    Quote {
        runs: Vec<FlowRun>,
        anchor: FlowSourceAnchor,
    },
    /// Obsidian / GitHub flavored callout (`> [!note]`, `> [!tip]`, `> [!warning]`).
    Callout {
        kind: String,
        title: String,
        runs: Vec<FlowRun>,
        anchor: FlowSourceAnchor,
    },
    /// Display math equation block (`$$ ... $$`) rendered with clean math Unicode typography.
    MathBlock {
        display_text: String,
        anchor: FlowSourceAnchor,
    },
    ListItem {
        depth: u8,
        ordered: Option<usize>,
        checked: Option<bool>,
        runs: Vec<FlowRun>,
        anchor: FlowSourceAnchor,
    },
    CodeBlock {
        language: String,
        code: String,
        anchor: FlowSourceAnchor,
    },
    Table {
        headers: Vec<Vec<FlowRun>>,
        rows: Vec<Vec<Vec<FlowRun>>>,
        anchor: FlowSourceAnchor,
    },
    Divider {
        anchor: FlowSourceAnchor,
    },
    /// Embedded image (EPUB / Markdown) OR lossless high-DPI visual slice from PDF
    /// (figures, equations, ruled tables, vector plots, scanned pages).
    Figure {
        image_id: String,
        caption: Option<String>,
        aspect_ratio: f32,
        pdf_slice: Option<(usize, NormRect)>,
        anchor: FlowSourceAnchor,
    },
    /// Subtle page separator for PDF Reading Mode (clickable to jump to the original PDF page).
    PageMarker {
        page: usize,
    },
}

impl FlowBlock {
    pub fn anchor(&self) -> FlowSourceAnchor {
        match self {
            Self::Heading { anchor, .. }
            | Self::Paragraph { anchor, .. }
            | Self::Quote { anchor, .. }
            | Self::Callout { anchor, .. }
            | Self::MathBlock { anchor, .. }
            | Self::ListItem { anchor, .. }
            | Self::CodeBlock { anchor, .. }
            | Self::Table { anchor, .. }
            | Self::Divider { anchor }
            | Self::Figure { anchor, .. } => *anchor,
            Self::PageMarker { page } => FlowSourceAnchor::page_only(*page),
        }
    }

    pub fn anchor_mut(&mut self) -> Option<&mut FlowSourceAnchor> {
        match self {
            Self::Heading { anchor, .. }
            | Self::Paragraph { anchor, .. }
            | Self::Quote { anchor, .. }
            | Self::Callout { anchor, .. }
            | Self::MathBlock { anchor, .. }
            | Self::ListItem { anchor, .. }
            | Self::CodeBlock { anchor, .. }
            | Self::Table { anchor, .. }
            | Self::Divider { anchor }
            | Self::Figure { anchor, .. } => Some(anchor),
            Self::PageMarker { .. } => None,
        }
    }

    pub fn runs(&self) -> Option<&[FlowRun]> {
        match self {
            Self::Heading { runs, .. }
            | Self::Paragraph { runs, .. }
            | Self::Quote { runs, .. }
            | Self::Callout { runs, .. }
            | Self::ListItem { runs, .. } => Some(runs),
            _ => None,
        }
    }

    /// Plain text representation of this block (single source of truth for search, copy, and cards).
    pub fn plain_text(&self) -> String {
        match self {
            Self::Heading { runs, .. }
            | Self::Paragraph { runs, .. }
            | Self::Quote { runs, .. }
            | Self::ListItem { runs, .. } => runs_plain_text(runs),
            Self::Callout { title, runs, .. } => {
                let body = runs_plain_text(runs);
                if title.trim().is_empty() {
                    body
                } else if body.trim().is_empty() {
                    title.clone()
                } else {
                    format!("{title}\n{body}")
                }
            }
            Self::MathBlock { display_text, .. } => display_text.clone(),
            Self::CodeBlock { code, .. } => code.clone(),
            Self::Table { headers, rows, .. } => {
                let mut out = String::new();
                if !headers.is_empty() {
                    let h: Vec<String> = headers.iter().map(|c| runs_plain_text(c)).collect();
                    out.push_str(&h.join(" | "));
                }
                for row in rows {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    let r: Vec<String> = row.iter().map(|c| runs_plain_text(c)).collect();
                    out.push_str(&r.join(" | "));
                }
                out
            }
            Self::Figure { caption, .. } => caption.clone().unwrap_or_default(),
            Self::Divider { .. } | Self::PageMarker { .. } => String::new(),
        }
    }

    /// Map a character offset range `[c0, c1)` within `self.plain_text()` back to a PDF glyph range
    /// `(start_glyph, end_glyph)` if this block originated from a PDF page.
    pub fn pdf_glyph_range_for_chars(&self, char_start: usize, char_end: usize) -> Option<(usize, usize)> {
        let runs = self.runs()?;
        let lo = char_start.min(char_end);
        let hi = char_start.max(char_end);
        let mut cur = 0usize;
        let mut g_lo: Option<usize> = None;
        let mut g_hi: Option<usize> = None;
        for run in runs {
            let run_chars = run.text.chars().count();
            let r0 = cur;
            let r1 = cur + run_chars;
            cur = r1;
            if r1 <= lo || r0 >= hi || run_chars == 0 {
                continue;
            }
            if let Some((rg0, rg1)) = run.pdf_glyph_range {
                let total_g = rg1.saturating_sub(rg0);
                let frac0 = (lo.saturating_sub(r0) as f32 / run_chars as f32).clamp(0.0, 1.0);
                let frac1 = (hi.min(r1).saturating_sub(r0) as f32 / run_chars as f32).clamp(0.0, 1.0);
                let mapped0 = rg0 + (total_g as f32 * frac0).floor() as usize;
                let mapped1 = rg0 + (total_g as f32 * frac1).ceil() as usize;
                let mapped1 = mapped1.min(rg1).max(mapped0);
                g_lo = Some(g_lo.map_or(mapped0, |v| v.min(mapped0)));
                g_hi = Some(g_hi.map_or(mapped1, |v| v.max(mapped1)));
            }
        }
        g_lo.zip(g_hi)
    }
}

pub fn runs_plain_text(runs: &[FlowRun]) -> String {
    let mut s = String::new();
    for r in runs {
        s.push_str(&r.text);
    }
    s
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct FlowSearchMatch {
    pub block_idx: usize,
    pub page: usize,
    pub snippet: String,
}

#[derive(Clone, Debug, Default)]
pub struct FlowDocument {
    pub title: Option<String>,
    pub author: Option<String>,
    pub blocks: Vec<FlowBlock>,
    /// Compressed raw image bytes keyed by `image_id` (for EPUB / Markdown embedded images).
    pub images: HashMap<String, Vec<u8>>,
    /// Footnote text bodies keyed by footnote ID (for non-intrusive floating preview popovers).
    pub footnotes: HashMap<String, String>,
    /// Hierarchical table of contents pointing to `(page, y_norm)` where `y_norm` encodes block progress.
    pub outlines: Vec<OutlineItem>,
    pub page_count: usize,
    /// First block index for each logical page/chapter (`len == page_count`).
    pub page_to_block: Vec<usize>,
}

impl FlowDocument {
    /// Rebuild `page_to_block` from `blocks` and assign proportional `[y0, y1]` anchors for
    /// flow-native pages (where blocks originate without PDF coordinates) so search/bookmark jumps
    /// land on the exact paragraph inside long EPUB chapters and Markdown documents.
    pub fn rebuild_page_index(&mut self) {
        self.page_count = self.page_count.max(1);
        self.page_to_block = vec![usize::MAX; self.page_count];
        let mut page_blocks: Vec<Vec<usize>> = vec![Vec::new(); self.page_count];
        for (bi, blk) in self.blocks.iter().enumerate() {
            let pg = blk.anchor().page;
            if pg < self.page_count {
                if self.page_to_block[pg] == usize::MAX {
                    self.page_to_block[pg] = bi;
                }
                if !matches!(blk, FlowBlock::PageMarker { .. }) {
                    page_blocks[pg].push(bi);
                }
            }
        }
        for indices in page_blocks {
            if indices.is_empty() {
                continue;
            }
            let all_unpositioned = indices.iter().all(|&bi| {
                let r = self.blocks[bi].anchor().norm_rect;
                r.y0 == 0.0 && r.y1 == 0.0
            });
            if all_unpositioned {
                let n = indices.len() as f32;
                for (i, &bi) in indices.iter().enumerate() {
                    if let Some(a) = self.blocks[bi].anchor_mut() {
                        a.norm_rect = NormRect {
                            x0: 0.05,
                            y0: (i as f32 / n).clamp(0.0, 0.99),
                            x1: 0.95,
                            y1: ((i + 1) as f32 / n).clamp(0.01, 1.0),
                        };
                    }
                }
            }
        }
        // Fill any empty pages monotonically with the nearest subsequent or previous block
        let mut last = 0usize;
        for slot in &mut self.page_to_block {
            if *slot == usize::MAX {
                *slot = last;
            } else {
                last = *slot;
            }
        }
    }

    /// Find the block index closest to `(page, y_norm)` for lossless Original <-> Reading Mode sync.
    pub fn block_for_page_y(&self, page: usize, y_norm: f32) -> Option<usize> {
        if self.blocks.is_empty() {
            return None;
        }
        let target_page = page.min(self.page_count.saturating_sub(1));
        let mut best: Option<(usize, f32)> = None;
        let mut first_on_page: Option<usize> = None;
        for (bi, blk) in self.blocks.iter().enumerate() {
            let a = blk.anchor();
            if a.page != target_page {
                continue;
            }
            if first_on_page.is_none() {
                first_on_page = Some(bi);
            }
            if matches!(blk, FlowBlock::PageMarker { .. }) {
                continue;
            }
            let cy = (a.norm_rect.y0 + a.norm_rect.y1) * 0.5;
            let dist = (cy - y_norm).abs();
            if best.is_none_or(|(_, bd)| dist < bd) {
                best = Some((bi, dist));
            }
        }
        best.map(|(bi, _)| bi)
            .or(first_on_page)
            .or_else(|| self.page_to_block.get(target_page).copied())
    }

    /// Search all blocks case-insensitively and return snippets + exact block indices.
    #[allow(dead_code)]
    pub fn search(&self, query_lower: &str) -> Vec<FlowSearchMatch> {
        if query_lower.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (bi, blk) in self.blocks.iter().enumerate() {
            let plain = blk.plain_text();
            if plain.is_empty() {
                continue;
            }
            let lower = plain.to_lowercase();
            let mut from = 0usize;
            while let Some(rel) = lower[from..].find(query_lower) {
                let start = from + rel;
                let end = start + query_lower.len();
                let snippet = build_flow_snippet(&plain, start, end);
                out.push(FlowSearchMatch {
                    block_idx: bi,
                    page: blk.anchor().page,
                    snippet,
                });
                if out.len() >= 200 {
                    return out;
                }
                from = end.max(start + 1);
            }
        }
        out
    }

    /// Extract plain text for a given logical page (used to populate `PageText` for unified Global Search).
    #[allow(dead_code)]
    pub fn plain_text_for_page(&self, page: usize) -> String {
        let mut out = String::new();
        for blk in &self.blocks {
            if blk.anchor().page != page {
                continue;
            }
            let t = blk.plain_text();
            if !t.trim().is_empty() {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(t.trim());
            }
        }
        out
    }
}

fn build_flow_snippet(full: &str, approx_start: usize, approx_end: usize) -> String {
    let chars: Vec<(usize, char)> = full.char_indices().collect();
    if chars.is_empty() {
        return String::new();
    }
    let s_ci = chars.partition_point(|&(b, _)| b < approx_start);
    let e_ci = chars.partition_point(|&(b, _)| b < approx_end).max(s_ci + 1).min(chars.len());
    let from = s_ci.saturating_sub(18);
    let to = (e_ci + 28).min(chars.len());
    let mut s = String::new();
    if from > 0 {
        s.push('…');
    }
    for &(_, ch) in &chars[from..to] {
        s.push(if ch.is_whitespace() { ' ' } else { ch });
    }
    if to < chars.len() {
        s.push('…');
    }
    s
}
