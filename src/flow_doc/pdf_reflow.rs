//! Lossless Hybrid PDF -> `FlowDocument` Reflow Engine.
//!
//! Architecture:
//! 1. **Visual Non-Text Preservation**: Clusters raster images, dense vector graphics
//!    (plots, diagrams, ruled tables, equation bars/radicals), and math-dense lines into
//!    lossless `FlowBlock::Figure { pdf_slice: Some((page, rect)) }` regions rendered
//!    directly by `hayro` at HiDPI in the active `PaperTone` — zero broken formulas, zero
//!    mangled tables, zero lost charts.
//! 2. **Header/Footer Filtering**: Suppresses running page headers & standalone page numbers.
//! 3. **XY-Cut Multi-Column Ordering**: Separates full-width titles/abstracts from 2-column
//!    academic paper columns so text reads cleanly top-to-bottom without column interleaving.
//! 4. **Semantic Reconstruction**: Detects headings, lists, quotes, paragraphs, hyphenated
//!    word rejoins, and preserves exact `pdf_glyph_range` + `FlowSourceAnchor` for 100%
//!    lossless round-trip switching & annotation anchoring back onto the original PDF!

use super::markdown::is_cjk;
use super::{FlowBlock, FlowRun, FlowSourceAnchor};
use crate::annotations::NormRect;
use crate::pdf_engine::PageText;

/// Per-glyph style metadata captured in the same single `hayro` pass as `PageText`.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlyphStyle {
    /// Approximate font size in PDF points (derived from glyph transform scale).
    pub font_size_pt: f32,
    /// True if rendered via faux-bold overlap or bold fill+stroke draw mode.
    pub bold: bool,
    /// True if sheared / oblique transform indicates italic.
    pub italic: bool,
}

/// Complete single-page layout snapshot extracted by `pdf_engine.rs` for lossless hybrid reflow.
#[derive(Clone, Debug, Default)]
pub struct PdfPageLayout {
    pub page_text: PageText,
    pub glyph_styles: Vec<GlyphStyle>,
    pub image_rects: Vec<NormRect>,
    /// Non-background vector path bounding rects (plots, diagrams, table rules, math bars).
    pub vector_rects: Vec<NormRect>,
}

/// Reflow a single PDF page into lossless hybrid `FlowBlock`s.
pub fn reflow_pdf_page(
    page_idx: usize,
    page_w: f32,
    page_h: f32,
    layout: &PdfPageLayout,
    is_multi_page: bool,
) -> Vec<FlowBlock> {
    let mut blocks = vec![FlowBlock::PageMarker { page: page_idx }];
    let pt = &layout.page_text;
    let aspect_page = (page_w / page_h.max(1.0)).clamp(0.25, 4.0);

    // Scanned / image-only page: preserve the entire page losslessly as a high-DPI slice!
    if pt.is_scanned_image || pt.glyphs.is_empty() {
        let crop = content_bounds_from_visuals(layout).unwrap_or(NormRect {
            x0: 0.02,
            y0: 0.02,
            x1: 0.98,
            y1: 0.98,
        });
        let slice_aspect = (crop.width() * page_w) / (crop.height() * page_h).max(1.0);
        blocks.push(FlowBlock::Figure {
            image_id: format!("pdfslice:{page_idx}:full"),
            caption: None,
            aspect_ratio: slice_aspect.clamp(0.25, 4.0),
            pdf_slice: Some((page_idx, crop)),
            anchor: FlowSourceAnchor {
                page: page_idx,
                norm_rect: crop,
            },
        });
        return blocks;
    }

    // 1) Detect visual non-text regions (images + dense vector plots/tables)
    let mut visual_regions = build_visual_regions(layout);

    // 2) Build raw horizontal lines from glyphs NOT trapped inside a visual region
    let mut raw_lines = extract_prose_lines(layout, &visual_regions);

    // 3) Promote math-heavy display lines AND scattered chart/diagram/table fragment clusters
    //    into crisp lossless visual slices so scientific plots/tables NEVER become gibberish lines!
    let mut extra_visuals = Vec::new();
    raw_lines.retain(|line| {
        if is_display_math_line(&line.text, line.rect) {
            extra_visuals.push(expand_rect(line.rect, 0.015, 0.010));
            false
        } else {
            true
        }
    });

    // Detect dense scattered short fragments (axis ticks, plot labels, unruled multi-column table cells)
    let is_fragment_like = |l: &ProseLine| -> bool {
        let chars = l.text.chars().count();
        let w = l.rect.width();
        let short_narrow = chars <= 15 && w < 0.26;
        let weird_punct = l
            .text
            .chars()
            .filter(|c| matches!(c, '(' | ')' | '[' | ']' | '|' | '/' | '\\'))
            .count();
        short_narrow || (chars <= 24 && weird_punct >= 2 && w < 0.32)
    };
    let mut frag_clusters: Vec<(NormRect, usize)> = Vec::new();
    for l in &raw_lines {
        if is_fragment_like(l) {
            let mut merged = false;
            for (cr, cnt) in &mut frag_clusters {
                if rects_within(*cr, l.rect, 0.085, 0.048) {
                    *cr = cr.union(l.rect);
                    *cnt += 1;
                    merged = true;
                    break;
                }
            }
            if !merged {
                frag_clusters.push((l.rect, 1));
            }
        }
    }
    for (cr, cnt) in frag_clusters {
        if cnt >= 6 && cr.width() >= 0.08 && cr.height() >= 0.05 {
            extra_visuals.push(expand_rect(cr, 0.018, 0.014));
        }
    }

    if !extra_visuals.is_empty() {
        visual_regions.extend(extra_visuals);
        merge_nearby_rects(&mut visual_regions, 0.020, 0.016);
        raw_lines = extract_prose_lines(layout, &visual_regions);
    }

    // If visual regions cover > 72% of the page and very little prose remains (e.g. slides/posters),
    // preserve the entire page losslessly so nothing breaks.
    let vis_area: f32 = visual_regions.iter().map(|r| r.width() * r.height()).sum();
    if vis_area > 0.72 && raw_lines.len() <= 5 {
        let crop = NormRect {
            x0: 0.02,
            y0: 0.02,
            x1: 0.98,
            y1: 0.98,
        };
        blocks.push(FlowBlock::Figure {
            image_id: format!("pdfslice:{page_idx}:slide"),
            caption: None,
            aspect_ratio: aspect_page,
            pdf_slice: Some((page_idx, crop)),
            anchor: FlowSourceAnchor {
                page: page_idx,
                norm_rect: crop,
            },
        });
        return blocks;
    }

    // 4) Filter running headers & page-number footers on multi-page documents
    if is_multi_page {
        raw_lines.retain(|l| !is_running_margin_noise(l));
    }

    // Estimate median body font size on this page
    let body_pt = estimate_body_font_size(&raw_lines);

    // 5) Detect multi-column structure (XY-Cut) & emit reading items in true reading order
    let ordered_items = order_lines_and_figures(raw_lines, visual_regions);

    // 6) Reconstruct semantic blocks (Heading / Quote / ListItem / Paragraph / Figure)
    let mut fig_counter = 0usize;
    let mut i = 0usize;
    while i < ordered_items.len() {
        match &ordered_items[i] {
            OrderedItem::Visual(vrect) => {
                let mut caption = None;
                // Attach an immediately following `Figure N.` / `Table N.` / `图 N` caption line if present
                if let Some(OrderedItem::Line(next_line)) = ordered_items.get(i + 1)
                    && is_figure_caption(&next_line.text)
                {
                    let mut cap_lines = vec![next_line.text.trim()];
                    let mut k = i + 2;
                    while let Some(OrderedItem::Line(cont)) = ordered_items.get(k) {
                        let dy = cont.rect.y0 - next_line.rect.y1;
                        if dy < next_line.rect.height() * 4.5
                            && cont.font_size_pt <= body_pt * 1.05
                            && !is_figure_caption(&cont.text)
                            && (cont.rect.x0 - next_line.rect.x0).abs() < 0.08
                        {
                            cap_lines.push(cont.text.trim());
                            k += 1;
                            if cap_lines.len() >= 4 {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    caption = Some(super::markdown::join_prose_lines(&cap_lines));
                    i = k - 1;
                }
                let slice_aspect = (vrect.width() * page_w) / (vrect.height() * page_h).max(1.0);
                blocks.push(FlowBlock::Figure {
                    image_id: format!("pdfslice:{page_idx}:{fig_counter}"),
                    caption,
                    aspect_ratio: slice_aspect.clamp(0.2, 6.0),
                    pdf_slice: Some((page_idx, *vrect)),
                    anchor: FlowSourceAnchor {
                        page: page_idx,
                        norm_rect: *vrect,
                    },
                });
                fig_counter += 1;
                i += 1;
            }
            OrderedItem::Line(first) => {
                let trimmed = first.text.trim();
                if trimmed.is_empty() {
                    i += 1;
                    continue;
                }

                // Heading detection: noticeably larger font OR short standalone bold section title
                if let Some(level) = detect_heading_level(first, body_pt) {
                    let mut h_lines = vec![first.clone()];
                    let mut j = i + 1;
                    while let Some(OrderedItem::Line(next)) = ordered_items.get(j) {
                        let prev = h_lines.last().unwrap();
                        let dy = next.rect.y0 - prev.rect.y1;
                        let same_style = (next.font_size_pt - first.font_size_pt).abs() < 1.2
                            && next.col_id == first.col_id;
                        if same_style && dy >= -0.004 && dy <= prev.rect.height() * 1.2 && h_lines.len() < 3 {
                            h_lines.push(next.clone());
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    let (runs, rect) = merge_lines_to_runs(&h_lines);
                    blocks.push(FlowBlock::Heading {
                        level,
                        runs,
                        anchor: FlowSourceAnchor {
                            page: page_idx,
                            norm_rect: rect,
                        },
                    });
                    i = j;
                    continue;
                }

                // List item detection
                if let Some((ordered_num, stripped)) = detect_pdf_list_prefix(trimmed) {
                    let mut item_lines = vec![first.clone()];
                    item_lines[0].text = stripped.to_owned();
                    let mut j = i + 1;
                    while let Some(OrderedItem::Line(next)) = ordered_items.get(j) {
                        let prev = item_lines.last().unwrap();
                        if can_continue_paragraph(prev, next, body_pt)
                            && detect_pdf_list_prefix(next.text.trim()).is_none()
                            && detect_heading_level(next, body_pt).is_none()
                        {
                            item_lines.push(next.clone());
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    let (runs, rect) = merge_lines_to_runs(&item_lines);
                    blocks.push(FlowBlock::ListItem {
                        depth: 0,
                        ordered: ordered_num,
                        checked: None,
                        runs,
                        anchor: FlowSourceAnchor {
                            page: page_idx,
                            norm_rect: rect,
                        },
                    });
                    i = j;
                    continue;
                }

                // Paragraph coalescing across wrapped lines in the same column
                let mut para_lines = vec![first.clone()];
                let mut j = i + 1;
                while let Some(OrderedItem::Line(next)) = ordered_items.get(j) {
                    let prev = para_lines.last().unwrap();
                    if can_continue_paragraph(prev, next, body_pt)
                        && detect_heading_level(next, body_pt).is_none()
                        && detect_pdf_list_prefix(next.text.trim()).is_none()
                    {
                        para_lines.push(next.clone());
                        j += 1;
                    } else {
                        break;
                    }
                }
                let (runs, rect) = merge_lines_to_runs(&para_lines);
                blocks.push(FlowBlock::Paragraph {
                    runs,
                    anchor: FlowSourceAnchor {
                        page: page_idx,
                        norm_rect: rect,
                    },
                });
                i = j;
            }
        }
    }

    blocks
}

#[derive(Clone, Debug)]
struct ProseLine {
    text: String,
    rect: NormRect,
    font_size_pt: f32,
    bold: bool,
    italic: bool,
    glyph_range: (usize, usize),
    col_id: u8,
}

enum OrderedItem {
    Line(ProseLine),
    Visual(NormRect),
}

fn content_bounds_from_visuals(layout: &PdfPageLayout) -> Option<NormRect> {
    let mut acc: Option<NormRect> = None;
    for &r in layout.image_rects.iter().chain(layout.vector_rects.iter()) {
        acc = Some(acc.map_or(r, |cur| cur.union(r)));
    }
    acc.map(|r| expand_rect(r, 0.015, 0.015))
}

fn build_visual_regions(layout: &PdfPageLayout) -> Vec<NormRect> {
    let mut regions: Vec<NormRect> = Vec::new();
    // 1) Raster images larger than tiny icons
    for &r in &layout.image_rects {
        if r.width() >= 0.06 && r.height() >= 0.04 && r.width() * r.height() < 0.96 {
            regions.push(expand_rect(r, 0.008, 0.008));
        }
    }
    // 2) Cluster vector paths (plots, vector figures, ruled tables)
    let mut vec_clusters: Vec<(NormRect, usize)> = Vec::new();
    for &vr in &layout.vector_rects {
        // Ignore full-page background boxes and microscopic specks
        if vr.width() * vr.height() > 0.88 || (vr.width() < 0.004 && vr.height() < 0.004) {
            continue;
        }
        let mut merged = false;
        for (cr, count) in &mut vec_clusters {
            if rects_within(*cr, vr, 0.024, 0.020) {
                *cr = cr.union(vr);
                *count += 1;
                merged = true;
                break;
            }
        }
        if !merged && vec_clusters.len() < 128 {
            vec_clusters.push((vr, 1));
        }
    }
    // Keep vector clusters that look like real graphics or tables (>= 4 paths and meaningful area)
    for (cr, count) in vec_clusters {
        let area = cr.width() * cr.height();
        if (count >= 4 && cr.width() >= 0.10 && cr.height() >= 0.045)
            || (count >= 2 && area >= 0.025 && cr.height() >= 0.05)
        {
            regions.push(expand_rect(cr, 0.010, 0.010));
        }
    }
    // 3) Academic 3-line (booktabs) table preservation: 3+ horizontally aligned wide thin rules
    //    stacked vertically within a table height envelope -> preserve whole table as lossless slice.
    let mut h_rules: Vec<NormRect> = layout
        .vector_rects
        .iter()
        .copied()
        .filter(|r| r.width() >= 0.22 && r.height() <= 0.010 && r.y0 > 0.06 && r.y1 < 0.94)
        .collect();
    h_rules.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut used_rule = vec![false; h_rules.len()];
    for i in 0..h_rules.len() {
        if used_rule[i] {
            continue;
        }
        let base = h_rules[i];
        let mut group = vec![i];
        let mut cur_y = base.y1;
        for j in (i + 1)..h_rules.len() {
            if used_rule[j] {
                continue;
            }
            let cand = h_rules[j];
            let aligned_x = (cand.x0 - base.x0).abs() <= 0.045 && (cand.x1 - base.x1).abs() <= 0.045;
            let dy = cand.y0 - cur_y;
            let total_h = cand.y1 - base.y0;
            if aligned_x && (0.012..=0.36).contains(&dy) && total_h <= 0.62 {
                group.push(j);
                cur_y = cand.y1;
            }
        }
        if group.len() >= 3 {
            let mut tbl = h_rules[group[0]];
            for &idx in &group {
                used_rule[idx] = true;
                tbl = tbl.union(h_rules[idx]);
            }
            if tbl.height() >= 0.05 {
                regions.push(expand_rect(tbl, 0.012, 0.012));
            }
        }
    }
    merge_nearby_rects(&mut regions, 0.016, 0.014);
    regions
}

fn extract_prose_lines(layout: &PdfPageLayout, visuals: &[NormRect]) -> Vec<ProseLine> {
    let pt = &layout.page_text;
    let mut kept: Vec<(usize, NormRect, &str, GlyphStyle)> = Vec::with_capacity(pt.glyphs.len());
    for (gi, g) in pt.glyphs.iter().enumerate() {
        let cx = (g.rect.x0 + g.rect.x1) * 0.5;
        let cy = (g.rect.y0 + g.rect.y1) * 0.5;
        if visuals.iter().any(|v| v.contains_expanded([cx, cy], 0.002)) {
            continue;
        }
        let st = layout.glyph_styles.get(gi).copied().unwrap_or(GlyphStyle {
            font_size_pt: (g.rect.height() * 792.0).clamp(6.0, 48.0),
            bold: false,
            italic: false,
        });
        kept.push((gi, g.rect, pt.glyph_text(g), st));
    }

    // Group glyphs by vertical band first, then split horizontal column jumps cleanly.
    // Avoids scrambling words (`SL dicorresponng`, `fiioncreasng`) when PDF text streams emit
    // glyphs slightly out-of-order or with tiny sub-pixel baseline jitter!
    type GlyphRec<'a> = (usize, NormRect, &'a str, GlyphStyle);
    let mut bands: Vec<(f32, f32, Vec<GlyphRec<'_>>)> = Vec::new();

    for item in kept {
        let r = item.1;
        // Skip clearly vertical/rotated single-char axis glyphs from prose bands
        if r.height() > r.width() * 2.4 && r.height() > 0.018 && item.2.chars().count() == 1 {
            continue;
        }
        let cy = (r.y0 + r.y1) * 0.5;
        let h = r.height().max(0.007);
        let mut placed = false;
        for band in bands.iter_mut().rev().take(24) {
            let tol = band.1.max(h) * 0.52;
            if (cy - band.0).abs() <= tol {
                let n = band.2.len() as f32;
                band.0 = (band.0 * n + cy) / (n + 1.0);
                band.1 = band.1.max(h);
                band.2.push(item);
                placed = true;
                break;
            }
        }
        if !placed {
            bands.push((cy, h, vec![item]));
        }
    }

    bands.sort_by(|a, b| a.0.total_cmp(&b.0));

    let flush = |buf: &[GlyphRec<'_>], out: &mut Vec<ProseLine>| {
        if buf.is_empty() {
            return;
        }
        let mut text = String::new();
        let mut rect = buf[0].1;
        let mut prev_r: Option<NormRect> = None;
        let mut prev_t: &str = "";
        let mut size_sum = 0.0f32;
        let mut bold_cnt = 0usize;
        let mut italic_cnt = 0usize;
        let mut lo_g = usize::MAX;
        let mut hi_g = 0usize;
        let mut used_n = 0usize;
        for &(gi, r, t, st) in buf.iter() {
            // Deduplicate PDF faux-bold double-struck identical glyphs at nearly the same X!
            if let Some(pr) = prev_r
                && t == prev_t
                && (r.x0 - pr.x0).abs() < r.width().max(0.004) * 0.35
                && (r.y0 - pr.y0).abs() < r.height().max(0.004) * 0.35
            {
                continue;
            }
            used_n += 1;
            lo_g = lo_g.min(gi);
            hi_g = hi_g.max(gi);
            rect = rect.union(r);
            size_sum += st.font_size_pt;
            if st.bold {
                bold_cnt += 1;
            }
            if st.italic {
                italic_cnt += 1;
            }
            if let Some(pr) = prev_r {
                let gap = r.x0 - pr.x1;
                let cw = pr.width().max(r.width()).max(0.004);
                if gap > cw * 0.35 && !text.ends_with(' ') && !t.starts_with(' ') {
                    text.push(' ');
                }
            }
            text.push_str(t);
            prev_r = Some(r);
            prev_t = t;
        }
        let n = used_n.max(1);
        let clean = text.trim().to_owned();
        if !clean.is_empty() {
            out.push(ProseLine {
                text: clean,
                rect,
                font_size_pt: size_sum / n as f32,
                bold: bold_cnt * 2 >= n,
                italic: italic_cnt * 2 >= n,
                glyph_range: (lo_g, hi_g),
                col_id: 0,
            });
        }
    };

    let mut lines: Vec<ProseLine> = Vec::new();
    for (_, max_h, mut band_glyphs) in bands {
        band_glyphs.sort_by(|a, b| a.1.x0.total_cmp(&b.1.x0));
        let col_gap_thresh = (max_h * 2.8).max(0.028);
        let mut start = 0usize;
        for i in 1..band_glyphs.len() {
            let gap = band_glyphs[i].1.x0 - band_glyphs[i - 1].1.x1;
            if gap > col_gap_thresh {
                flush(&band_glyphs[start..i], &mut lines);
                start = i;
            }
        }
        flush(&band_glyphs[start..], &mut lines);
    }
    lines
}

fn is_display_math_line(text: &str, rect: NormRect) -> bool {
    let t = text.trim();
    // Standalone display equations are narrower than full body width and never long prose sentences
    if t.is_empty() || rect.width() > 0.78 || t.chars().count() > 85 {
        return false;
    }
    let total = t.chars().filter(|c| !c.is_whitespace()).count();
    if total < 3 {
        return false;
    }
    // Reject obvious prose sentences containing occasional symbols like `±` or `√`
    let prose_words = t
        .split_whitespace()
        .filter(|w| w.len() >= 4 && w.chars().all(|c| c.is_ascii_alphabetic()))
        .count();
    let cjk_chars = t.chars().filter(|&c| is_cjk(c)).count();
    if prose_words >= 4 || cjk_chars >= 6 {
        return false;
    }
    let math_chars = t
        .chars()
        .filter(|&c| {
            matches!(
                c,
                '∑' | '∫' | '∏' | '√' | '∂' | '∇' | '∞' | '≈' | '≠' | '≤' | '≥' | '±' | '×'
                    | '÷' | '∈' | '∉' | '⊂' | '⊆' | '∪' | '∩' | '∀' | '∃' | '→' | '⇒' | '⇔'
                    | 'α' | 'β' | 'γ' | 'δ' | 'ε' | 'θ' | 'λ' | 'μ' | 'π' | 'ρ' | 'σ' | 'τ'
                    | 'φ' | 'ω' | 'Δ' | 'Σ' | 'Ω' | '=' | '+' | '^' | '_'
            )
        })
        .count();
    let big_op = t.contains('∑') || t.contains('∫') || t.contains('∏');
    (math_chars >= 3 && math_chars * 100 / total >= 30) || (big_op && math_chars >= 2)
}

fn is_running_margin_noise(line: &ProseLine) -> bool {
    let t = line.text.trim();
    if t.is_empty() {
        return true;
    }
    // Pure page number in top or bottom margin (strictly numeric / page token)
    if (line.rect.y1 < 0.085 || line.rect.y0 > 0.915)
        && t.len() <= 14
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '–' | '—' | '/' | ' ' | '第' | '页' | 'p' | 'P' | '.'))
    {
        return true;
    }
    // Only strip extreme top/bottom running header/footer strips (never footnotes ending with sentences!)
    let ends_sentence = t
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '。' | '!' | '！' | '?' | '？'));
    if !ends_sentence && (line.rect.y1 < 0.042 || line.rect.y0 > 0.958) && t.chars().count() <= 64 {
        return true;
    }
    false
}

fn estimate_body_font_size(lines: &[ProseLine]) -> f32 {
    let mut sizes: Vec<f32> = lines
        .iter()
        .filter(|l| l.text.chars().count() >= 12)
        .map(|l| l.font_size_pt)
        .collect();
    if sizes.is_empty() {
        sizes = lines.iter().map(|l| l.font_size_pt).collect();
    }
    if sizes.is_empty() {
        return 10.5;
    }
    sizes.sort_by(|a, b| a.total_cmp(b));
    sizes[sizes.len() / 2].clamp(7.0, 24.0)
}

/// Detect whether the page is 2-column via X-interval gutter projection and order all lines + visuals cleanly.
fn order_lines_and_figures(mut lines: Vec<ProseLine>, visuals: Vec<NormRect>) -> Vec<OrderedItem> {
    // Check for a clear central vertical gutter between x = 0.43..0.57
    let mut left_cnt = 0usize;
    let mut right_cnt = 0usize;
    let mut crossing_cnt = 0usize;
    for l in &lines {
        if l.rect.x1 <= 0.515 {
            left_cnt += 1;
        } else if l.rect.x0 >= 0.485 {
            right_cnt += 1;
        } else {
            crossing_cnt += 1;
        }
    }
    let is_two_col = left_cnt >= 4 && right_cnt >= 4 && (left_cnt + right_cnt) > crossing_cnt * 2;

    if !is_two_col {
        let mut items: Vec<(f32, OrderedItem)> = Vec::with_capacity(lines.len() + visuals.len());
        for l in lines {
            items.push((l.rect.y0, OrderedItem::Line(l)));
        }
        for v in visuals {
            items.push((v.y0, OrderedItem::Visual(v)));
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        return items.into_iter().map(|(_, it)| it).collect();
    }

    // Two-column XY-Cut: find exact gutter X between left & right columns
    let left_max = lines
        .iter()
        .filter(|l| l.rect.x1 <= 0.52)
        .map(|l| l.rect.x1)
        .fold(0.45f32, f32::max);
    let right_min = lines
        .iter()
        .filter(|l| l.rect.x0 >= 0.48)
        .map(|l| l.rect.x0)
        .fold(0.55f32, f32::min);
    let split_x = ((left_max + right_min) * 0.5).clamp(0.44, 0.56);

    // Split into bands separated by full-width spanning elements (e.g. Title/Abstract at top, wide Figures/Tables)
    let mut spans: Vec<(f32, f32, OrderedItem)> = Vec::new();
    let mut col_items: Vec<(u8, f32, OrderedItem)> = Vec::new();

    for mut l in lines.drain(..) {
        if l.rect.x1 <= split_x + 0.015 {
            l.col_id = 1;
            col_items.push((1, l.rect.y0, OrderedItem::Line(l)));
        } else if l.rect.x0 >= split_x - 0.015 {
            l.col_id = 2;
            col_items.push((2, l.rect.y0, OrderedItem::Line(l)));
        } else {
            l.col_id = 0;
            spans.push((l.rect.y0, l.rect.y1, OrderedItem::Line(l)));
        }
    }
    for v in visuals {
        if v.x1 <= split_x + 0.02 {
            col_items.push((1, v.y0, OrderedItem::Visual(v)));
        } else if v.x0 >= split_x - 0.02 {
            col_items.push((2, v.y0, OrderedItem::Visual(v)));
        } else {
            spans.push((v.y0, v.y1, OrderedItem::Visual(v)));
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Emit band-by-band: any column items above a spanning block come first (col 1 then col 2), then the span!
    let mut out = Vec::with_capacity(col_items.len() + spans.len());
    let mut band_top = 0.0f32;
    let mut used = vec![false; col_items.len()];

    let emit_band = |top: f32,
                     bottom: f32,
                     col_items: &mut Vec<(u8, f32, OrderedItem)>,
                     used: &mut [bool],
                     out: &mut Vec<OrderedItem>| {
        let mut left_idx: Vec<(f32, usize)> = Vec::new();
        let mut right_idx: Vec<(f32, usize)> = Vec::new();
        for (i, &(col, y, _)) in col_items.iter().enumerate() {
            if !used[i] && y >= top - 0.005 && y < bottom {
                if col == 1 {
                    left_idx.push((y, i));
                } else {
                    right_idx.push((y, i));
                }
            }
        }
        left_idx.sort_by(|a, b| a.0.total_cmp(&b.0));
        right_idx.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(_, i) in left_idx.iter().chain(right_idx.iter()) {
            used[i] = true;
            // Swap out with dummy divider (never read again because `used[i] == true`)
            let item = std::mem::replace(
                &mut col_items[i].2,
                OrderedItem::Visual(NormRect {
                    x0: 0.0,
                    y0: 0.0,
                    x1: 0.0,
                    y1: 0.0,
                }),
            );
            out.push(item);
        }
    };

    for (sy0, sy1, span_item) in spans {
        emit_band(band_top, sy0, &mut col_items, &mut used, &mut out);
        out.push(span_item);
        band_top = band_top.max(sy1);
    }
    emit_band(band_top, 2.0, &mut col_items, &mut used, &mut out);
    out
}

fn detect_heading_level(line: &ProseLine, body_pt: f32) -> Option<u8> {
    let t = line.text.trim();
    let len = t.chars().count();
    if len == 0 || len > 110 || t.ends_with('.') && len > 65 {
        return None;
    }
    let ratio = line.font_size_pt / body_pt.max(6.0);
    if ratio >= 1.55 {
        return Some(1);
    }
    if ratio >= 1.24 {
        return Some(2);
    }
    if ratio >= 1.12 && line.bold {
        return Some(3);
    }
    if line.bold && len <= 64 && !t.ends_with(',') && !t.ends_with('，') && !t.ends_with('。') {
        // Common numbered section headers (`1. Introduction`, `2.1 Methods`, `第一章 ...`)
        let numbered = t
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '第')
            && (t.contains(". ") || t.contains('章') || t.contains('节'));
        let standard = matches!(
            t.to_ascii_lowercase().as_str(),
            "abstract" | "introduction" | "methods" | "results" | "discussion" | "conclusion"
                | "conclusions" | "references" | "acknowledgments" | "acknowledgements" | "摘要"
                | "引言" | "结论" | "参考文献"
        );
        if numbered || standard {
            return Some(2);
        }
    }
    None
}

fn detect_pdf_list_prefix(trimmed: &str) -> Option<(Option<usize>, &str)> {
    for prefix in ["• ", "· ", "▪ ", "- ", "– ", "— "] {
        if let Some(rest) = trimmed.strip_prefix(prefix)
            && !rest.trim().is_empty()
        {
            return Some((None, rest.trim()));
        }
    }
    // Ordered lists: `1. Item`, `2) Item`, `(3) Item`
    let s = trimmed.strip_prefix('(').unwrap_or(trimmed);
    let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=3).contains(&digits) {
        let after_d = &s[digits..];
        let rest = after_d
            .strip_prefix(". ")
            .or_else(|| after_d.strip_prefix(") "))
            .or_else(|| after_d.strip_prefix("、"));
        if let Some(body) = rest
            && !body.trim().is_empty()
            && let Ok(n) = s[..digits].parse::<usize>()
        {
            return Some((Some(n), body.trim()));
        }
    }
    None
}

fn is_figure_caption(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    lower.starts_with("figure ")
        || lower.starts_with("fig. ")
        || lower.starts_with("fig ")
        || lower.starts_with("table ")
        || text.trim().starts_with("图 ")
        || text.trim().starts_with("图")
            && text
                .trim()
                .chars()
                .nth(1)
                .is_some_and(|c| c.is_ascii_digit())
        || text.trim().starts_with("表 ")
        || text.trim().starts_with("表")
            && text
                .trim()
                .chars()
                .nth(1)
                .is_some_and(|c| c.is_ascii_digit())
}

fn can_continue_paragraph(prev: &ProseLine, next: &ProseLine, body_pt: f32) -> bool {
    if prev.col_id != next.col_id {
        return false;
    }
    let line_h = prev.rect.height().max(next.rect.height()).max(0.010);
    let dy = next.rect.y0 - prev.rect.y1;
    if dy < -line_h * 0.4 || dy > line_h * 1.15 {
        return false;
    }
    if (next.font_size_pt - prev.font_size_pt).abs() > body_pt * 0.25 {
        return false;
    }
    // New paragraph indentation check: if `next` indents significantly to the right of `prev` AND `prev` ended a sentence
    let ends_sentence = prev
        .text
        .trim_end()
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | ':' | '：'));
    if ends_sentence && next.rect.x0 - prev.rect.x0 > 0.018 {
        return false;
    }
    // Very short previous line ending in sentence punctuation strongly signals paragraph end
    let col_w = if prev.col_id == 0 { 0.65 } else { 0.34 };
    if ends_sentence && prev.rect.width() < col_w * 0.68 {
        return false;
    }
    true
}

fn merge_lines_to_runs(lines: &[ProseLine]) -> (Vec<FlowRun>, NormRect) {
    let mut runs: Vec<FlowRun> = Vec::new();
    let mut bounds = lines[0].rect;

    for (idx, line) in lines.iter().enumerate() {
        bounds = bounds.union(line.rect);
        let t = line.text.trim();
        if t.is_empty() {
            continue;
        }
        let mut piece = t.to_owned();
        if idx > 0
            && let Some(prev_run) = runs.last_mut()
            && let Some(prev_ch) = prev_run.text.chars().last()
            && let Some(next_ch) = piece.chars().next()
        {
            if prev_ch == '-'
                && next_ch.is_ascii_lowercase()
                && prev_run.text.len() >= 2
                && prev_run.text[..prev_run.text.len() - 1]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_alphabetic())
            {
                prev_run.text.pop();
            } else if !is_cjk(prev_ch) && !is_cjk(next_ch) && !prev_ch.is_whitespace() {
                piece.insert(0, ' ');
            }
        }
        if let Some(last) = runs.last_mut()
            && last.bold == line.bold
            && last.italic == line.italic
        {
            last.text.push_str(&piece);
            if let Some((a, b)) = last.pdf_glyph_range {
                last.pdf_glyph_range = Some((a.min(line.glyph_range.0), b.max(line.glyph_range.1)));
            }
        } else {
            runs.push(FlowRun {
                text: piece,
                bold: line.bold,
                italic: line.italic,
                code: false,
                strike: false,
                link: None,
                pdf_glyph_range: Some(line.glyph_range),
            });
        }
    }
    (runs, bounds)
}

fn expand_rect(r: NormRect, dx: f32, dy: f32) -> NormRect {
    NormRect {
        x0: (r.x0 - dx).clamp(0.0, 1.0),
        y0: (r.y0 - dy).clamp(0.0, 1.0),
        x1: (r.x1 + dx).clamp(0.0, 1.0),
        y1: (r.y1 + dy).clamp(0.0, 1.0),
    }
}

fn rects_within(a: NormRect, b: NormRect, tol_x: f32, tol_y: f32) -> bool {
    a.x0 <= b.x1 + tol_x
        && b.x0 <= a.x1 + tol_x
        && a.y0 <= b.y1 + tol_y
        && b.y0 <= a.y1 + tol_y
}

fn merge_nearby_rects(rects: &mut Vec<NormRect>, tol_x: f32, tol_y: f32) {
    let mut i = 0;
    while i < rects.len() {
        let mut merged = false;
        let mut j = i + 1;
        while j < rects.len() {
            if rects_within(rects[i], rects[j], tol_x, tol_y) {
                rects[i] = rects[i].union(rects[j]);
                rects.remove(j);
                merged = true;
            } else {
                j += 1;
            }
        }
        if !merged {
            i += 1;
        }
    }
}
