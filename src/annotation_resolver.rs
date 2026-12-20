//! Centralized, drift-proof Annotation Resolver & Per-Block Cache (P0-03 & P0-04).
//!
//! Solves two critical issues at once:
//! 1. **Zero silent highlight drift (P0-03)**: Never blindly trusts a raw `FlowSpan` block index when
//!    earlier PDF pages load asynchronously or source text edits shift indices. Verifies source page,
//!    quote, and context first; when text is genuinely missing or ambiguous, marks the annotation as
//!    `NeedsRelocation` or `Ambiguous` instead of silently painting the wrong sentence!
//! 2. **O(1) per-block rendering lookup (P0-04)**: Resolves all annotations ONCE per `(flow_rev, anno_rev)`
//!    and indexes verified spans by `block_idx`, eliminating per-block linear scans of thousands of annotations.

use crate::annotations::{AnnoColor, Annotation, AnnotationKind};
use crate::flow_doc::{FlowBlock, FlowDocument};
use crate::locator::{
    context_match_score, find_all_normalized_matches, global_block_for_page_rel,
    relative_block_index_in_page, SourceRange, SourceSegment, TextQuoteAnchor,
};
use std::collections::{HashMap, HashSet};

/// Verified renderable span on a specific `FlowBlock` inside the current `FlowDocument`.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedBlockSpan {
    pub anno_id: u64,
    pub color: AnnoColor,
    pub char_start: usize,
    pub char_end: usize,
    pub is_highlight: bool,
    pub is_dashed_note: bool,
    pub is_underline: bool,
    pub is_strike: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct RelocateCandidate {
    pub block_idx: usize,
    pub page: usize,
    pub char_start: usize,
    pub char_end: usize,
    pub preview_context: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum AnnoResolutionStatus {
    /// 100% verified: every required source segment matched uniquely and in order.
    Verified,
    /// Source PDF page has not been reflowed yet (delay drawing without altering persisted data).
    PendingReflow,
    /// Some segments matched, but at least one segment is missing, altered, or out of order (Q07).
    Partial {
        matched_segments: usize,
        total_segments: usize,
        reason: String,
    },
    /// Multiple identical text occurrences found with insufficient context to disambiguate.
    Ambiguous(Vec<RelocateCandidate>),
    /// Source text was deleted/changed or page removed; quote & note stay readable in sidebar.
    NeedsRelocation(String),
}

#[derive(Default)]
pub struct AnnotationResolverCache {
    cached_flow_rev: u64,
    cached_anno_rev: u64,
    cached_is_pdf: bool,
    cached_reflowed_count: usize,
    pub by_block: HashMap<usize, Vec<ResolvedBlockSpan>>,
    pub status_by_anno: HashMap<u64, AnnoResolutionStatus>,
}

impl AnnotationResolverCache {
    pub fn invalidate(&mut self) {
        self.cached_flow_rev = u64::MAX;
        self.cached_anno_rev = u64::MAX;
        self.by_block.clear();
        self.status_by_anno.clear();
    }

    /// Recompute the resolved annotation index ONLY when `flow_rev`, `anno_rev`, or reflowed PDF pages change.
    pub fn ensure_resolved(
        &mut self,
        flow: &FlowDocument,
        flow_rev: u64,
        annos: &[Annotation],
        anno_rev: u64,
        is_pdf: bool,
        pdf_reflowed_pages: &HashSet<usize>,
    ) {
        if self.cached_flow_rev == flow_rev
            && self.cached_anno_rev == anno_rev
            && self.cached_is_pdf == is_pdf
            && self.cached_reflowed_count == pdf_reflowed_pages.len()
        {
            return;
        }
        self.cached_flow_rev = flow_rev;
        self.cached_anno_rev = anno_rev;
        self.cached_is_pdf = is_pdf;
        self.cached_reflowed_count = pdf_reflowed_pages.len();
        self.by_block.clear();
        self.status_by_anno.clear();

        // Precompute non-marker block plain texts once per cache rebuild
        let plain_by_block: Vec<String> = flow.blocks.iter().map(FlowBlock::plain_text).collect();

        for a in annos {
            let (text, rects, is_hl, is_ul, ul_w, is_st) = match &a.kind {
                AnnotationKind::Highlight { text, rects } => {
                    (text.as_str(), rects.as_slice(), true, false, 0.0, false)
                }
                AnnotationKind::Underline { text, rects, width } => {
                    (text.as_str(), rects.as_slice(), false, true, *width, false)
                }
                AnnotationKind::Strikeout { text, rects, .. } => {
                    (text.as_str(), rects.as_slice(), false, false, 0.0, true)
                }
                _ => continue,
            };
            let is_dashed_note = is_ul && ul_w <= 1.25;
            let make_span = |c0: usize, c1: usize| ResolvedBlockSpan {
                anno_id: a.id,
                color: a.color,
                char_start: c0,
                char_end: c1,
                is_highlight: is_hl,
                is_dashed_note,
                is_underline: is_ul && !is_dashed_note,
                is_strike: is_st,
            };

            // If PDF Reading Mode and source page isn't reflowed yet -> PendingReflow (never draw on wrong block!)
            if is_pdf && !pdf_reflowed_pages.contains(&a.page) {
                self.status_by_anno
                    .insert(a.id, AnnoResolutionStatus::PendingReflow);
                continue;
            }

            // Tier 1: Authoritative `source_range` — evaluate EVERY segment individually (Q07).
            // ONLY mark `Verified` when ALL segments resolve uniquely in valid document order!
            if let Some(ref sr) = a.source_range
                && !sr.segments.is_empty()
            {
                let total_segs = sr.segments.len();
                let mut matched_segs = 0usize;
                let mut pending_segs = 0usize;
                let mut missing_segs = 0usize;
                let mut ambiguous_cands: Vec<RelocateCandidate> = Vec::new();
                let mut matched_spans: Vec<(usize, ResolvedBlockSpan)> = Vec::new();
                // A25: Track consumed `(bi, char_start, char_end)` intervals and minimum cursor so
                // two identical segments can NEVER both verify against one occurrence!
                let mut consumed_spans: Vec<(usize, usize, usize)> = Vec::new();
                let mut last_matched_pos: Option<(usize, usize)> = None; // (block_idx, char_end)
                let mut order_ok = true;

                let is_available = |bi: usize, s: usize, e: usize, consumed: &[(usize, usize, usize)], min_pos: Option<(usize, usize)>| -> bool {
                    if let Some((pbi, pend)) = min_pos
                        && (bi < pbi || (bi == pbi && s < pend))
                    {
                        return false;
                    }
                    !consumed.iter().any(|&(cbi, cs, ce)| cbi == bi && s < ce && cs < e)
                };

                for seg in &sr.segments {
                    // A24: Page containing this segment was deleted -> permanently missing segment!
                    if seg.missing_page {
                        missing_segs += 1;
                        continue;
                    }
                    if is_pdf && !pdf_reflowed_pages.contains(&seg.page) {
                        pending_segs += 1;
                        continue;
                    }
                    let mut seg_hit: Option<(usize, usize, usize)> = None;
                    let mut seg_ambiguous = false;

                    // 1a) Check expected relative block on `seg.page`
                    if let Some(bi) = global_block_for_page_rel(flow, seg.page, seg.block_in_page) {
                        let plain = &plain_by_block[bi];
                        let total_chars = plain.chars().count();
                        if seg.char_end <= total_chars
                            && seg.char_start < seg.char_end
                            && is_available(bi, seg.char_start, seg.char_end, &consumed_spans, last_matched_pos)
                        {
                            let slice: String = plain
                                .chars()
                                .skip(seg.char_start)
                                .take(seg.char_end - seg.char_start)
                                .collect();
                            if !seg.segment_text.is_empty()
                                && normalized_eq(&slice, &seg.segment_text)
                            {
                                seg_hit = Some((bi, seg.char_start, seg.char_end));
                            }
                        }
                        if seg_hit.is_none() && !seg.segment_text.is_empty() {
                            let hits: Vec<(usize, usize)> = find_all_normalized_matches(plain, &seg.segment_text)
                                .into_iter()
                                .filter(|&(s, e)| is_available(bi, s, e, &consumed_spans, last_matched_pos))
                                .collect();
                            if hits.len() == 1 {
                                let (s, e) = hits[0];
                                seg_hit = Some((bi, s, e));
                            } else if hits.len() > 1 {
                                if let Some((s, e)) =
                                    disambiguate_hits(plain, &hits, &sr.quote, Some(seg.char_start))
                                {
                                    seg_hit = Some((bi, s, e));
                                } else {
                                    seg_ambiguous = true;
                                    for &(s, e) in hits.iter().take(3) {
                                        ambiguous_cands.push(RelocateCandidate {
                                            block_idx: bi,
                                            page: seg.page,
                                            char_start: s,
                                            char_end: e,
                                            preview_context: build_candidate_preview(plain, s, e),
                                        });
                                    }
                                }
                            }
                        }
                    }

                    // 1b) If block index shifted on the same page, search other blocks on `seg.page`
                    if seg_hit.is_none() && !seg_ambiguous && !seg.segment_text.is_empty() {
                        let mut page_hits: Vec<(usize, usize, usize, usize)> = Vec::new();
                        for (bi, blk) in flow.blocks.iter().enumerate() {
                            if blk.anchor().page != seg.page
                                || matches!(blk, FlowBlock::PageMarker { .. })
                            {
                                continue;
                            }
                            let plain = &plain_by_block[bi];
                            for (s, e) in find_all_normalized_matches(plain, &seg.segment_text) {
                                if !is_available(bi, s, e, &consumed_spans, last_matched_pos) {
                                    continue;
                                }
                                let score = context_match_score(plain, s, e, &sr.quote);
                                page_hits.push((bi, s, e, score));
                            }
                        }
                        if page_hits.len() == 1 {
                            let (bi, s, e, _) = page_hits[0];
                            seg_hit = Some((bi, s, e));
                        } else if page_hits.len() > 1 {
                            page_hits.sort_by(|x, y| y.3.cmp(&x.3));
                            if page_hits[0].3 > page_hits[1].3 + 4 {
                                let (bi, s, e, _) = page_hits[0];
                                seg_hit = Some((bi, s, e));
                            } else {
                                for &(bi, s, e, _) in page_hits.iter().take(3) {
                                    ambiguous_cands.push(RelocateCandidate {
                                        block_idx: bi,
                                        page: seg.page,
                                        char_start: s,
                                        char_end: e,
                                        preview_context: build_candidate_preview(
                                            &plain_by_block[bi],
                                            s,
                                            e,
                                        ),
                                    });
                                }
                            }
                        }
                    }

                    if let Some((bi, s, e)) = seg_hit {
                        if let Some((prev_bi, prev_e)) = last_matched_pos
                            && (bi < prev_bi || (bi == prev_bi && s < prev_e))
                        {
                            order_ok = false;
                        }
                        last_matched_pos = Some((bi, e));
                        consumed_spans.push((bi, s, e));
                        matched_spans.push((bi, make_span(s, e)));
                        matched_segs += 1;
                    } else {
                        missing_segs += 1;
                    }
                }

                // Draw whichever segments are reliably verified so the reader sees intact context
                for (bi, sp) in matched_spans {
                    self.by_block.entry(bi).or_default().push(sp);
                }

                // Converge status strictly across ALL segments (never falsely mark Verified on partial match!)
                if matched_segs == total_segs && pending_segs == 0 && missing_segs == 0 && order_ok
                {
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::Verified);
                    continue;
                }
                if matched_segs > 0 && (missing_segs > 0 || !order_ok) {
                    self.status_by_anno.insert(
                        a.id,
                        AnnoResolutionStatus::Partial {
                            matched_segments: matched_segs,
                            total_segments: total_segs,
                            reason: format!(
                                "仅定位 {matched_segs}/{total_segs} 段，部分原文已变动或缺失"
                            ),
                        },
                    );
                    continue;
                }
                if pending_segs > 0 && missing_segs == 0 {
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::PendingReflow);
                    continue;
                }
                if !ambiguous_cands.is_empty() && matched_segs == 0 {
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::Ambiguous(ambiguous_cands));
                    continue;
                }
                if total_segs > 1 {
                    self.status_by_anno.insert(
                        a.id,
                        AnnoResolutionStatus::NeedsRelocation(
                            "原文已变动或所在段落已移除".into(),
                        ),
                    );
                    continue;
                }
                // Single-segment annotation shifted across pages -> fall through to Tier 3 global quote search
            }

            // Tier 2: Legacy `flow_span` — MUST verify page & quote before trusting block indices!
            // (Directly fixes the P0-03 bug where async earlier PDF pages shift block 108 -> 115!)
            if let Some(span) = a.flow_span
                && span.start_block <= span.end_block
                && span.end_block < flow.blocks.len()
            {
                let start_page_ok = flow.blocks[span.start_block].anchor().page == a.page;
                let quote_ok = if text.trim().is_empty() {
                    start_page_ok
                } else {
                    let extracted = extract_block_span_text(
                        &plain_by_block,
                        span.start_block,
                        span.start_char,
                        span.end_block,
                        span.end_char,
                    );
                    start_page_ok && normalized_eq(&extracted, text)
                };
                if quote_ok {
                    for (bi, blk_plain) in plain_by_block
                        .iter()
                        .enumerate()
                        .take(span.end_block + 1)
                        .skip(span.start_block)
                    {
                        let total_chars = blk_plain.chars().count();
                        let c0 = if bi == span.start_block {
                            span.start_char.min(total_chars)
                        } else {
                            0
                        };
                        let c1 = if bi == span.end_block {
                            span.end_char.min(total_chars)
                        } else {
                            total_chars
                        };
                        if c0 < c1 {
                            self.by_block
                                .entry(bi)
                                .or_default()
                                .push(make_span(c0, c1));
                        }
                    }
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::Verified);
                    continue;
                }
            }

            // Tier 3: Safe Quote + Context + Geometry cross-verified search on `a.page`
            let quote = a
                .source_range
                .as_ref()
                .map(|sr| sr.quote.clone())
                .unwrap_or_else(|| TextQuoteAnchor {
                    exact: text.trim().to_owned(),
                    prefix: String::new(),
                    suffix: String::new(),
                    norm_version: crate::locator::QUOTE_NORM_VERSION,
                });

            if !quote.is_empty() {
                let mut page_candidates: Vec<(usize, usize, usize, usize)> = Vec::new(); // (bi, s, e, score)
                let rect_cy = rects.first().map(|r| (r.y0 + r.y1) * 0.5);

                for (bi, blk) in flow.blocks.iter().enumerate() {
                    if blk.anchor().page != a.page || matches!(blk, FlowBlock::PageMarker { .. }) {
                        continue;
                    }
                    let plain = &plain_by_block[bi];
                    for (s, e) in find_all_normalized_matches(plain, &quote.exact) {
                        let mut score = context_match_score(plain, s, e, &quote) * 10;
                        if let Some(rcy) = rect_cy {
                            let b_anchor = blk.anchor().norm_rect;
                            if b_anchor.height() > 0.001 && rcy >= b_anchor.y0 - 0.02 && rcy <= b_anchor.y1 + 0.02 {
                                score += 25;
                            }
                        }
                        page_candidates.push((bi, s, e, score));
                    }
                }

                // Multi-line quote fallback across consecutive blocks on the same page
                if page_candidates.is_empty() && quote.exact.contains('\n') {
                    let first_line = quote
                        .exact
                        .lines()
                        .map(str::trim)
                        .find(|l| l.chars().count() >= 4);
                    if let Some(fl) = first_line {
                        for (bi, blk) in flow.blocks.iter().enumerate() {
                            if blk.anchor().page != a.page
                                || matches!(blk, FlowBlock::PageMarker { .. })
                            {
                                continue;
                            }
                            let plain = &plain_by_block[bi];
                            for (s, e) in find_all_normalized_matches(plain, fl) {
                                let score = context_match_score(plain, s, e, &quote) * 10;
                                page_candidates.push((bi, s, e, score));
                            }
                        }
                    }
                }

                if page_candidates.len() == 1 {
                    let (bi, s, e, _) = page_candidates[0];
                    self.by_block.entry(bi).or_default().push(make_span(s, e));
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::Verified);
                    continue;
                } else if page_candidates.len() > 1 {
                    page_candidates.sort_by(|x, y| y.3.cmp(&x.3));
                    // Only auto-accept if the top candidate strictly beats #2 by context/geometry evidence!
                    if page_candidates[0].3 > page_candidates[1].3 + 8 {
                        let (bi, s, e, _) = page_candidates[0];
                        self.by_block.entry(bi).or_default().push(make_span(s, e));
                        self.status_by_anno
                            .insert(a.id, AnnoResolutionStatus::Verified);
                        continue;
                    } else {
                        // Ambiguous repeated phrase -> DO NOT guess! Record candidates for user choice.
                        let cands = page_candidates
                            .into_iter()
                            .take(5)
                            .map(|(bi, s, e, _)| RelocateCandidate {
                                block_idx: bi,
                                page: flow.blocks[bi].anchor().page,
                                char_start: s,
                                char_end: e,
                                preview_context: build_candidate_preview(&plain_by_block[bi], s, e),
                            })
                            .collect();
                        self.status_by_anno
                            .insert(a.id, AnnoResolutionStatus::Ambiguous(cands));
                        continue;
                    }
                }

                // Not found on expected page -> check if it moved to another page uniquely with strong context
                let mut global_cands: Vec<(usize, usize, usize, usize)> = Vec::new();
                if quote.exact.chars().count() >= 8 {
                    for (bi, blk) in flow.blocks.iter().enumerate() {
                        if blk.anchor().page == a.page || matches!(blk, FlowBlock::PageMarker { .. }) {
                            continue;
                        }
                        let plain = &plain_by_block[bi];
                        for (s, e) in find_all_normalized_matches(plain, &quote.exact) {
                            let score = context_match_score(plain, s, e, &quote);
                            global_cands.push((bi, s, e, score));
                        }
                    }
                }
                if global_cands.len() == 1 && (global_cands[0].3 >= 6 || quote.exact.chars().count() >= 18) {
                    let (bi, s, e, _) = global_cands[0];
                    self.by_block.entry(bi).or_default().push(make_span(s, e));
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::Verified);
                    continue;
                } else if !global_cands.is_empty() {
                    global_cands.sort_by(|x, y| y.3.cmp(&x.3));
                    let cands = global_cands
                        .into_iter()
                        .take(5)
                        .map(|(bi, s, e, _)| RelocateCandidate {
                            block_idx: bi,
                            page: flow.blocks[bi].anchor().page,
                            char_start: s,
                            char_end: e,
                            preview_context: build_candidate_preview(&plain_by_block[bi], s, e),
                        })
                        .collect();
                    self.status_by_anno
                        .insert(a.id, AnnoResolutionStatus::Ambiguous(cands));
                    continue;
                }

                // Text truly not found anywhere -> mark NeedsRelocation, NEVER paint wrong sentence!
                self.status_by_anno.insert(
                    a.id,
                    AnnoResolutionStatus::NeedsRelocation("原文已变动或所在段落已移除".into()),
                );
                continue;
            }

            // Tier 4: Text-less area highlight on PDF only (strict containment inside norm_rect)
            if is_pdf && let Some(first_r) = rects.first() {
                let cy = (first_r.y0 + first_r.y1) * 0.5;
                let mut matched = false;
                for (bi, blk) in flow.blocks.iter().enumerate() {
                    let anc = blk.anchor();
                    if anc.page != a.page || matches!(blk, FlowBlock::PageMarker { .. }) {
                        continue;
                    }
                    let total_chars = plain_by_block[bi].chars().count();
                    if total_chars > 0
                        && anc.norm_rect.height() > 0.001
                        && cy >= anc.norm_rect.y0
                        && cy <= anc.norm_rect.y1
                    {
                        self.by_block
                            .entry(bi)
                            .or_default()
                            .push(make_span(0, total_chars));
                        matched = true;
                        break;
                    }
                }
                self.status_by_anno.insert(
                    a.id,
                    if matched {
                        AnnoResolutionStatus::Verified
                    } else {
                        AnnoResolutionStatus::NeedsRelocation("原 PDF 区域未匹配到重排文本".into())
                    },
                );
            }
        }
    }

    pub fn spans_for_block(&self, block_idx: usize) -> &[ResolvedBlockSpan] {
        self.by_block
            .get(&block_idx)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

/// Build a full, multi-segment `SourceRange` from a Reading Mode selection covering
/// `(start_block, start_char) .. (end_block, end_char)` (supports cross-paragraph & cross-page!).
#[allow(clippy::too_many_arguments)]
pub fn build_source_range_from_selection(
    flow: &FlowDocument,
    start_block: usize,
    start_char: usize,
    end_block: usize,
    end_char: usize,
    page_texts: &HashMap<usize, crate::pdf_engine::PageText>,
    document_id: Option<String>,
    edition_fingerprint: Option<String>,
) -> SourceRange {
    let mut segments = Vec::new();
    let mut full_quote = String::new();
    let mut prefix = String::new();
    let mut suffix = String::new();

    for bi in start_block..=end_block {
        let Some(blk) = flow.blocks.get(bi) else {
            continue;
        };
        if matches!(blk, FlowBlock::PageMarker { .. }) {
            continue;
        }
        let plain = blk.plain_text();
        let chars: Vec<char> = plain.chars().collect();
        let total = chars.len();
        if total == 0 {
            continue;
        }
        let c0 = if bi == start_block {
            start_char.min(total)
        } else {
            0
        };
        let c1 = if bi == end_block {
            end_char.min(total)
        } else {
            total
        };
        if c0 >= c1 {
            continue;
        }
        if bi == start_block {
            let p0 = c0.saturating_sub(32);
            prefix = chars[p0..c0].iter().collect();
        }
        if bi == end_block {
            let s1 = (c1 + 32).min(total);
            suffix = chars[c1..s1].iter().collect();
        }
        let seg_text: String = chars[c0..c1].iter().collect();
        if !full_quote.is_empty() {
            full_quote.push('\n');
        }
        full_quote.push_str(&seg_text);

        let page = blk.anchor().page;
        let page_rects = if let Some((g0, g1)) = blk.pdf_glyph_range_for_chars(c0, c1)
            && let Some(pt) = page_texts.get(&page)
            && !pt.glyphs.is_empty()
        {
            let (_, r) = pt.slice_text_and_rects(g0, g1);
            if r.is_empty() {
                vec![blk.anchor().norm_rect]
            } else {
                r
            }
        } else if blk.anchor().norm_rect.height() > 0.001 {
            vec![blk.anchor().norm_rect]
        } else {
            Vec::new()
        };

        segments.push(SourceSegment {
            page,
            block_in_page: relative_block_index_in_page(flow, bi),
            char_start: c0,
            char_end: c1,
            segment_text: seg_text,
            page_rects,
            native_obj: None,
            missing_page: false,
        });
    }

    SourceRange {
        document_id,
        edition_fingerprint,
        quote: TextQuoteAnchor {
            exact: full_quote,
            prefix,
            suffix,
            norm_version: crate::locator::QUOTE_NORM_VERSION,
        },
        segments,
    }
}

fn normalized_eq(a: &str, b: &str) -> bool {
    let na = crate::locator::normalize_with_map(a).norm_chars;
    let nb = crate::locator::normalize_with_map(b).norm_chars;
    !na.is_empty() && na == nb
}

fn extract_block_span_text(
    plain_by_block: &[String],
    sb: usize,
    sc: usize,
    eb: usize,
    ec: usize,
) -> String {
    let mut out = String::new();
    for bi in sb..=eb {
        let Some(p) = plain_by_block.get(bi) else {
            continue;
        };
        let chars: Vec<char> = p.chars().collect();
        let c0 = if bi == sb { sc.min(chars.len()) } else { 0 };
        let c1 = if bi == eb {
            ec.min(chars.len())
        } else {
            chars.len()
        };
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

fn disambiguate_hits(
    plain: &str,
    hits: &[(usize, usize)],
    quote: &TextQuoteAnchor,
    prefer_char: Option<usize>,
) -> Option<(usize, usize)> {
    let mut scored: Vec<(usize, usize, usize)> = hits
        .iter()
        .map(|&(s, e)| {
            let mut sc = context_match_score(plain, s, e, quote) * 10;
            if let Some(pref) = prefer_char
                && s.abs_diff(pref) <= 8
            {
                sc += 6;
            }
            (s, e, sc)
        })
        .collect();
    scored.sort_by(|a, b| b.2.cmp(&a.2));
    if scored.len() >= 2 && scored[0].2 > scored[1].2 {
        Some((scored[0].0, scored[0].1))
    } else {
        None
    }
}

fn build_candidate_preview(plain: &str, s: usize, e: usize) -> String {
    let chars: Vec<char> = plain.chars().collect();
    let p0 = s.saturating_sub(18);
    let p1 = (e + 18).min(chars.len());
    let mut out = String::new();
    if p0 > 0 {
        out.push('…');
    }
    for &ch in &chars[p0..p1] {
        out.push(ch);
    }
    if p1 < chars.len() {
        out.push('…');
    }
    out
}
