//! Native Markdown & Plain Text parsers producing the unified `FlowDocument`.
//!
//! Features:
//! - Automatic legacy Chinese encoding detection (`UTF-8 / UTF-16 LE/BE / GB18030 / Big5`) via `encoding_rs`
//! - YAML Frontmatter stripping (`--- ... ---`) with automatic `title` / `author` extraction
//! - Display math (`$$...$$` -> `FlowBlock::MathBlock`) & inline LaTeX math (`$...$`) with Unicode symbol rendering
//! - Obsidian/GitHub Callouts (`> [!note]`, `> [!tip]`, `> [!warning]`)
//! - Footnote definitions (`[^1]: ...`) & inline footnote references (`[^1]` -> floating preview popover)
//! - Wikilinks (`[[Note]]`, `[[Note|Alias]]`) & local relative `.md` links (`FlowLinkTarget::LocalFile`)
//! - Local images + `data:image/...;base64,...` embedded images + inline images
//! - Heading-driven sectioning (no artificial mid-section 2400-char breaks)

use super::{FlowBlock, FlowDocument, FlowLinkTarget, FlowRun, FlowSourceAnchor};
use crate::formats::probe_image_dimensions;
use crate::pdf_engine::OutlineItem;
use base64::Engine as _;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Explicit text encoding option for Markdown / PlainText documents (Q18 / Q19).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextEncodingChoice {
    #[default]
    Auto,
    Utf8,
    Gb18030,
    Big5,
    ShiftJis,
    Windows1252,
}

impl TextEncodingChoice {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Utf8,
        Self::Gb18030,
        Self::Big5,
        Self::ShiftJis,
        Self::Windows1252,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Utf8 => "utf-8",
            Self::Gb18030 => "gb18030",
            Self::Big5 => "big5",
            Self::ShiftJis => "shift_jis",
            Self::Windows1252 => "windows-1252",
        }
    }

    pub fn from_key(k: &str) -> Self {
        match k.to_ascii_lowercase().as_str() {
            "utf-8" | "utf8" => Self::Utf8,
            "gb18030" | "gbk" => Self::Gb18030,
            "big5" => Self::Big5,
            "shift_jis" | "shift-jis" | "sjis" => Self::ShiftJis,
            "windows-1252" | "cp1252" | "latin1" => Self::Windows1252,
            _ => Self::Auto,
        }
    }

    pub fn label(self, is_en: bool) -> &'static str {
        match self {
            Self::Auto => if is_en { "Auto Detect" } else { "自动识别" },
            Self::Utf8 => "UTF-8",
            Self::Gb18030 => "GB18030 / GBK",
            Self::Big5 => "Big5 (繁体)",
            Self::ShiftJis => "Shift-JIS (日本語)",
            Self::Windows1252 => "Windows-1252",
        }
    }
}

/// Single authoritative decoding entry point shared by reading AND search indexing (Q18 / Q19):
/// Explicit user choice takes priority; otherwise BOM -> strict UTF-8 -> scored legacy CJK/Latin.
/// Never alters the source file bytes on disk.
pub fn decode_text_bytes_with_override(bytes: &[u8], choice: TextEncodingChoice) -> String {
    match choice {
        TextEncodingChoice::Auto => decode_text_bytes(bytes),
        TextEncodingChoice::Utf8 => {
            let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            String::from_utf8_lossy(rest).into_owned()
        }
        TextEncodingChoice::Gb18030 => encoding_rs::GB18030.decode(bytes).0.into_owned(),
        TextEncodingChoice::Big5 => encoding_rs::BIG5.decode(bytes).0.into_owned(),
        TextEncodingChoice::ShiftJis => encoding_rs::SHIFT_JIS.decode(bytes).0.into_owned(),
        TextEncodingChoice::Windows1252 => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Decode text bytes cleanly: UTF-8 BOM / UTF-16 LE/BE / strict UTF-8 / scored CJK (GB18030 vs Big5 vs Shift-JIS) / Windows-1252.
pub fn decode_text_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_owned();
    }
    // Score candidate legacy encodings on a prefix sample so Big5 Traditional Chinese or Shift-JIS
    // is never silently mojibaked by GB18030's overlapping 2-byte space!
    let sample = &bytes[..bytes.len().min(16 * 1024)];
    let candidates: [&'static encoding_rs::Encoding; 4] = [
        encoding_rs::GB18030,
        encoding_rs::BIG5,
        encoding_rs::SHIFT_JIS,
        encoding_rs::WINDOWS_1252,
    ];
    let mut best_enc = encoding_rs::GB18030;
    let mut best_score = i64::MIN;
    for enc in candidates {
        let (cow, _, had_err) = enc.decode(sample);
        let score = score_decoded_text(&cow, had_err, enc == encoding_rs::WINDOWS_1252);
        if score > best_score {
            best_score = score;
            best_enc = enc;
        }
    }
    let (decoded, _, _) = best_enc.decode(bytes);
    decoded.into_owned()
}

fn score_decoded_text(s: &str, had_err: bool, is_latin: bool) -> i64 {
    let mut score: i64 = if had_err { -200 } else { 0 };
    let mut non_ascii = 0i64;
    for ch in s.chars() {
        let cp = ch as u32;
        if cp < 0x80 {
            continue;
        }
        non_ascii += 1;
        if ch == '\u{FFFD}' {
            score -= 40;
        } else if matches!(
            ch,
            '，' | '。' | '、' | '！' | '？' | '；' | '：' | '（' | '）' | '「' | '」' | '『' | '』'
                | '《' | '》' | '“' | '”' | '—' | '…' | '\u{3000}'
        ) {
            score += 18;
        } else if (0x3040..=0x30FF).contains(&cp) {
            score += 14;
        } else if (0x4E00..=0x9FFF).contains(&cp) {
            if matches!(
                ch,
                '的' | '一' | '是' | '在' | '不' | '了' | '有' | '和' | '人' | '这' | '這' | '中'
                    | '大' | '为' | '為' | '上' | '个' | '個' | '国' | '國' | '我' | '以' | '要'
                    | '他' | '时' | '時' | '来' | '來' | '用' | '们' | '們' | '生' | '到' | '作'
                    | '地' | '于' | '於' | '出' | '就' | '分' | '对' | '對' | '成' | '会' | '會'
                    | '可' | '主' | '发' | '發' | '年' | '动' | '動' | '同' | '工' | '也' | '能'
                    | '下' | '过' | '過' | '子' | '说' | '說' | '产' | '產' | '种' | '種' | '面'
                    | '而' | '方' | '后' | '後' | '多' | '定' | '行' | '学' | '學' | '法' | '所'
                    | '民' | '得' | '经' | '經' | '十' | '三' | '之' | '进' | '進' | '着' | '著'
                    | '第' | '章' | '節' | '节' | '與' | '無' | '從' | '當' | '還' | '體'
                    | '書' | '話' | '見' | '間' | '長' | '點' | '開' | '關' | '問' | '題'
                    | '日' | '本' | '東' | '京' | '都' | '市' | '北' | '西' | '南' | '山' | '川'
                    | '新' | '高' | '明' | '文' | '語' | '記' | '社' | '海' | '空' | '白' | '青'
            ) {
                score += 12;
            } else {
                score += 3;
            }
        } else if is_latin && (0x00A0..=0x00FF).contains(&cp) {
            score += 2;
        } else if (0xE000..=0xF8FF).contains(&cp) || cp < 0x20 {
            score -= 25;
        } else {
            score -= 8;
        }
    }
    if is_latin && non_ascii > 0 {
        score -= non_ascii * 2;
    }
    score
}

/// Parse Markdown into a rich `FlowDocument` for distraction-free study & reading.
pub fn parse_markdown(
    text: &str,
    base_dir: Option<&Path>,
    fallback_title: Option<String>,
) -> FlowDocument {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<FlowBlock> = Vec::new();
    let mut images: HashMap<String, Vec<u8>> = HashMap::new();
    let mut footnotes: HashMap<String, String> = HashMap::new();
    let mut outlines: Vec<OutlineItem> = Vec::new();
    let mut title: Option<String> = None;
    let mut author: Option<String> = None;
    let mut page_idx = 0usize;
    let mut idx = 0usize;

    // 0) Strip YAML Frontmatter (`--- ... ---` at top of file) & harvest `title` / `author`
    if lines.first().is_some_and(|l| l.trim() == "---") {
        let mut end_fm = None;
        for (i, line) in lines.iter().enumerate().skip(1).take(60) {
            let t = line.trim();
            if t == "---" || t == "..." {
                end_fm = Some(i);
                break;
            }
        }
        if let Some(end_i) = end_fm {
            for line in &lines[1..end_i] {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').trim();
                    if val.is_empty() {
                        continue;
                    }
                    if key == "title" && title.is_none() {
                        title = Some(val.to_owned());
                    } else if key == "author" && author.is_none() {
                        author = Some(val.to_owned());
                    }
                }
            }
            idx = end_i + 1;
        }
    }

    // Pre-pass: collect footnote definitions (`[^id]: body`) while strictly skipping fenced code blocks!
    let mut is_fn_def_line = vec![false; lines.len()];
    {
        let mut i = idx;
        let mut in_fence: Option<(char, usize)> = None;
        while i < lines.len() {
            let trimmed = lines[i].trim_start();
            if let Some((fch, flen)) = in_fence {
                if trimmed.chars().take_while(|&c| c == fch).count() >= flen
                    && trimmed.trim_start_matches(fch).trim().is_empty()
                {
                    in_fence = None;
                }
                i += 1;
                continue;
            }
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let fch = trimmed.chars().next().unwrap_or('`');
                let flen = trimmed.chars().take_while(|&c| c == fch).count();
                in_fence = Some((fch, flen));
                i += 1;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("[^")
                && let Some((fn_id, body_first)) = rest.split_once("]:")
                && !fn_id.is_empty()
                && !fn_id.contains(char::is_whitespace)
            {
                is_fn_def_line[i] = true;
                let mut body = body_first.trim().to_owned();
                i += 1;
                while i < lines.len()
                    && (lines[i].starts_with("    ") || lines[i].starts_with('\t'))
                {
                    let cont = lines[i].trim();
                    if !cont.is_empty() {
                        if !body.is_empty() {
                            body.push('\n');
                        }
                        body.push_str(cont);
                    }
                    is_fn_def_line[i] = true;
                    i += 1;
                }
                if !body.is_empty() {
                    footnotes.insert(fn_id.to_owned(), body);
                }
                continue;
            }
            i += 1;
        }
    }

    while idx < lines.len() {
        if is_fn_def_line[idx] {
            idx += 1;
            continue;
        }
        let raw = lines[idx];
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            idx += 1;
            continue;
        }

        // 1) Fenced code block (``` or ~~~)
        if let Some(fence_ch) = trimmed
            .starts_with("```")
            .then_some('`')
            .or_else(|| trimmed.starts_with("~~~").then_some('~'))
        {
            let fence_len = trimmed.chars().take_while(|&c| c == fence_ch).count();
            let lang = trimmed[fence_len..].trim().to_owned();
            idx += 1;
            let mut code_lines = Vec::new();
            while idx < lines.len() {
                let close = lines[idx].trim();
                if close.chars().take_while(|&c| c == fence_ch).count() >= fence_len
                    && close.trim_start_matches(fence_ch).trim().is_empty()
                {
                    idx += 1;
                    break;
                }
                code_lines.push(lines[idx]);
                idx += 1;
            }
            let code = code_lines.join("\n");
            if lang.eq_ignore_ascii_case("math") || lang.eq_ignore_ascii_case("latex") {
                blocks.push(FlowBlock::MathBlock {
                    display_text: render_latex_unicode(&code),
                    anchor: FlowSourceAnchor::page_only(page_idx),
                });
            } else {
                blocks.push(FlowBlock::CodeBlock {
                    language: lang,
                    code,
                    anchor: FlowSourceAnchor::page_only(page_idx),
                });
            }
            continue;
        }

        // 2) Display Math block (`$$ ... $$`)
        if trimmed.starts_with("$$") {
            let after_open = trimmed.strip_prefix("$$").unwrap_or("").trim();
            if let Some(single) = after_open.strip_suffix("$$")
                && !after_open.is_empty()
            {
                blocks.push(FlowBlock::MathBlock {
                    display_text: render_latex_unicode(single.trim()),
                    anchor: FlowSourceAnchor::page_only(page_idx),
                });
                idx += 1;
                continue;
            }
            idx += 1;
            let mut math_lines = Vec::new();
            if !after_open.is_empty() {
                math_lines.push(after_open);
            }
            while idx < lines.len() {
                let ml = lines[idx].trim();
                if let Some(before_close) = ml.strip_suffix("$$") {
                    if !before_close.trim().is_empty() {
                        math_lines.push(before_close.trim());
                    }
                    idx += 1;
                    break;
                }
                math_lines.push(ml);
                idx += 1;
            }
            let raw_tex = math_lines.join("\n");
            blocks.push(FlowBlock::MathBlock {
                display_text: render_latex_unicode(&raw_tex),
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            continue;
        }

        // 3) Horizontal rule
        if is_hr(trimmed) {
            blocks.push(FlowBlock::Divider {
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            idx += 1;
            continue;
        }

        // 4) ATX Heading (# .. ######) — natural section boundary on H1/H2 only after body content
        if let Some((level, heading_txt)) = parse_atx_heading(trimmed) {
            let cur_page_has_body = blocks
                .iter()
                .rev()
                .take_while(|b| b.anchor().page == page_idx)
                .any(|b| !matches!(b, FlowBlock::Heading { .. }));
            if cur_page_has_body && level <= 2 {
                page_idx += 1;
            }
            let runs = parse_inline_markdown_ctx(heading_txt, base_dir, &footnotes);
            let plain = super::runs_plain_text(&runs);
            if title.is_none() && level == 1 && !plain.is_empty() {
                title = Some(plain.clone());
            }
            if level <= 3 && !plain.is_empty() {
                outlines.push(OutlineItem {
                    title: plain,
                    page: Some(page_idx),
                    y_norm: Some(0.0),
                    children: Vec::new(),
                });
            }
            blocks.push(FlowBlock::Heading {
                level,
                runs,
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            idx += 1;
            continue;
        }

        // 5) Standalone image line `![alt](path)` or `![alt](data:image/...;base64,...)`
        if let Some((alt, src)) = parse_standalone_md_image(trimmed)
            && let Some((id, aspect)) = load_md_image(base_dir, src, &mut images)
        {
            blocks.push(FlowBlock::Figure {
                image_id: id,
                caption: (!alt.is_empty()).then(|| alt.to_owned()),
                aspect_ratio: aspect,
                pdf_slice: None,
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            idx += 1;
            continue;
        }

        // 6) GFM Pipe Table
        if trimmed.starts_with('|')
            && idx + 1 < lines.len()
            && is_md_table_sep(lines[idx + 1].trim())
        {
            let headers: Vec<Vec<FlowRun>> = split_table_cells(trimmed)
                .into_iter()
                .map(|c| parse_inline_markdown_ctx(&c, base_dir, &footnotes))
                .collect();
            idx += 2;
            let mut rows = Vec::new();
            while idx < lines.len() {
                let rl = lines[idx].trim();
                if rl.is_empty() || !rl.contains('|') {
                    break;
                }
                let cells: Vec<Vec<FlowRun>> = split_table_cells(rl)
                    .into_iter()
                    .map(|c| parse_inline_markdown_ctx(&c, base_dir, &footnotes))
                    .collect();
                rows.push(cells);
                idx += 1;
            }
            blocks.push(FlowBlock::Table {
                headers,
                rows,
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            continue;
        }

        // 7) Blockquote or Obsidian/GitHub Callout (`> [!note] Title`)
        if trimmed.starts_with('>') {
            let mut qlines = Vec::new();
            while idx < lines.len() {
                let qt = lines[idx].trim();
                if let Some(rest) = qt.strip_prefix('>') {
                    qlines.push(rest.trim());
                    idx += 1;
                } else {
                    break;
                }
            }
            if let Some(first) = qlines.first()
                && let Some(after) = first.strip_prefix("[!")
                && let Some((kind_raw, rest_title)) = after.split_once(']')
                && !kind_raw.trim().is_empty()
            {
                let kind = kind_raw.trim().to_owned();
                let callout_title = rest_title.trim().to_owned();
                let body = qlines[1..].join(" ");
                blocks.push(FlowBlock::Callout {
                    kind,
                    title: callout_title,
                    runs: parse_inline_markdown_ctx(&body, base_dir, &footnotes),
                    anchor: FlowSourceAnchor::page_only(page_idx),
                });
                continue;
            }
            let joined = qlines.join(" ");
            blocks.push(FlowBlock::Quote {
                runs: parse_inline_markdown_ctx(&joined, base_dir, &footnotes),
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            continue;
        }

        // 8) List item (unordered, ordered, task checkbox)
        if let Some((depth, ordered, checked, rest)) = parse_list_item(raw) {
            blocks.push(FlowBlock::ListItem {
                depth,
                ordered,
                checked,
                runs: parse_inline_markdown_ctx(rest, base_dir, &footnotes),
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            idx += 1;
            continue;
        }

        // 9) Setext heading (`Title\n===` or `Subtitle\n---`)
        if idx + 1 < lines.len() {
            let next_t = lines[idx + 1].trim();
            let setext_lvl = if next_t.len() >= 3 && next_t.chars().all(|c| c == '=') {
                Some(1u8)
            } else if next_t.len() >= 3 && next_t.chars().all(|c| c == '-') {
                Some(2u8)
            } else {
                None
            };
            if let Some(level) = setext_lvl {
                if !blocks.is_empty() {
                    page_idx += 1;
                }
                let runs = parse_inline_markdown_ctx(trimmed, base_dir, &footnotes);
                let plain = super::runs_plain_text(&runs);
                if title.is_none() && level == 1 {
                    title = Some(plain.clone());
                }
                outlines.push(OutlineItem {
                    title: plain,
                    page: Some(page_idx),
                    y_norm: Some(0.0),
                    children: Vec::new(),
                });
                blocks.push(FlowBlock::Heading {
                    level,
                    runs,
                    anchor: FlowSourceAnchor::page_only(page_idx),
                });
                idx += 2;
                continue;
            }
        }

        // 10) Paragraph (coalesce contiguous prose lines & extract any inline images cleanly)
        let mut plines = vec![trimmed];
        idx += 1;
        while idx < lines.len() {
            if is_fn_def_line[idx] {
                break;
            }
            let nt = lines[idx].trim();
            if nt.is_empty()
                || nt.starts_with('#')
                || nt.starts_with('>')
                || nt.starts_with("```")
                || nt.starts_with("~~~")
                || nt.starts_with("$$")
                || is_hr(nt)
                || parse_standalone_md_image(nt).is_some()
                || parse_list_item(lines[idx]).is_some()
                || (nt.starts_with('|')
                    && idx + 1 < lines.len()
                    && is_md_table_sep(lines[idx + 1].trim()))
            {
                break;
            }
            plines.push(nt);
            idx += 1;
        }
        let para = join_prose_lines(&plines);
        // Extract any inline `![alt](src)` figures inside prose so images are never silently lost
        let (clean_para, inline_figs) = extract_inline_md_images(&para, base_dir, &mut images, page_idx);
        if !clean_para.trim().is_empty() {
            blocks.push(FlowBlock::Paragraph {
                runs: parse_inline_markdown_ctx(&clean_para, base_dir, &footnotes),
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
        }
        blocks.extend(inline_figs);
    }

    let mut doc = FlowDocument {
        title: title.or(fallback_title),
        author,
        blocks,
        images,
        footnotes,
        outlines,
        page_count: page_idx + 1,
        page_to_block: Vec::new(),
    };
    doc.rebuild_page_index();
    doc
}

/// Parse Plain Text (`.txt`) faithfully 1:1 into a clean `FlowDocument`:
/// - Preserves every intentional newline (never mashes separate short lines or structured specs together!)
/// - Converts ASCII / Unicode separator rules (`---`, `===`, `───`, `———`) into clean `FlowBlock::Divider`
/// - Detects chapter & section headings cleanly without corrupting body lines.
pub fn parse_plain_text(text: &str, fallback_title: Option<String>) -> FlowDocument {
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<FlowBlock> = Vec::new();
    let mut outlines: Vec<OutlineItem> = Vec::new();
    let mut page_idx = 0usize;
    let mut chars_in_page = 0usize;

    for (i, raw) in raw_lines.iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // 1) Horizontal separator rules (`---`, `===`, `───`, `———`, `***`) -> clean Divider block
        if is_txt_divider(trimmed) {
            blocks.push(FlowBlock::Divider {
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            continue;
        }

        let prev_blank_or_div = i == 0
            || raw_lines[i - 1].trim().is_empty()
            || is_txt_divider(raw_lines[i - 1].trim());
        let next_blank_or_div = i + 1 >= raw_lines.len()
            || raw_lines[i + 1].trim().is_empty()
            || is_txt_divider(raw_lines[i + 1].trim());

        // 2) Chapter heading (`第X章`, `Chapter X`) or standalone numbered/short section title (`01 文件与导航`)
        let is_chap = is_txt_chapter_heading(trimmed);
        let is_standalone_sec = prev_blank_or_div
            && next_blank_or_div
            && is_txt_section_heading(trimmed);
        if is_chap || is_standalone_sec {
            let cur_page_has_body = blocks
                .iter()
                .rev()
                .take_while(|b| b.anchor().page == page_idx)
                .any(|b| !matches!(b, FlowBlock::Heading { .. } | FlowBlock::Divider { .. }));
            if cur_page_has_body && is_chap {
                page_idx += 1;
                chars_in_page = 0;
            }
            outlines.push(OutlineItem {
                title: trimmed.to_owned(),
                page: Some(page_idx),
                y_norm: Some(0.0),
                children: Vec::new(),
            });
            blocks.push(FlowBlock::Heading {
                level: if is_chap { 1 } else { 2 },
                runs: vec![FlowRun::plain(trimmed)],
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            continue;
        }

        // 3) Faithful line-preserving paragraph: never mash distinct lines into one run-on block!
        if !blocks.is_empty() && chars_in_page >= 4500 {
            page_idx += 1;
            chars_in_page = 0;
        }
        chars_in_page += trimmed.len();
        blocks.push(FlowBlock::Paragraph {
            runs: vec![FlowRun::plain(trimmed)],
            anchor: FlowSourceAnchor::page_only(page_idx),
        });
    }

    let mut doc = FlowDocument {
        title: fallback_title,
        author: None,
        blocks,
        images: HashMap::new(),
        footnotes: HashMap::new(),
        outlines,
        page_count: page_idx + 1,
        page_to_block: Vec::new(),
    };
    doc.rebuild_page_index();
    doc
}

fn is_txt_divider(trimmed: &str) -> bool {
    let non_ws: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if non_ws.len() < 3 {
        return false;
    }
    let first = non_ws[0];
    matches!(first, '-' | '=' | '_' | '*' | '─' | '━' | '═' | '—' | '–' | '~' | '·')
        && non_ws.iter().all(|&c| c == first)
}

fn is_txt_section_heading(line: &str) -> bool {
    let chars = line.chars().count();
    if !(2..=36).contains(&chars) {
        return false;
    }
    // Reject normal sentences ending in terminal punctuation or comma
    if line
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '。' | '，' | '.' | ',' | '；' | ';' | '：' | ':'))
    {
        return false;
    }
    // Match `01 标题`, `1. 标题`, or very short standalone section labels (`中文提示词`, `英文原始提示词`)
    let starts_num_title = line
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit())
        && line.contains(' ');
    starts_num_title || chars <= 18
}

fn is_txt_chapter_heading(line: &str) -> bool {
    let char_count = line.chars().count();
    if char_count == 0 || char_count > 44 {
        return false;
    }
    if let Some(rest) = line.strip_prefix('第') {
        let mut saw_num = false;
        for c in rest.chars() {
            if c.is_ascii_digit()
                || matches!(
                    c,
                    '零' | '〇' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九'
                        | '十' | '百' | '千' | '万' | '两'
                )
            {
                saw_num = true;
            } else if saw_num && matches!(c, '章' | '节' | '回' | '卷' | '部' | '篇' | '集') {
                return true;
            } else {
                break;
            }
        }
    }
    let lower = line.to_ascii_lowercase();
    for prefix in ["chapter ", "part ", "book ", "section ", "prologue", "epilogue"] {
        if lower.starts_with(prefix) {
            return true;
        }
    }
    matches!(line, "序" | "序言" | "前言" | "引言" | "后记" | "尾声" | "楔子")
}

fn parse_atx_heading(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
            let clean = rest.trim().trim_end_matches('#').trim();
            return Some((hashes as u8, clean));
        }
    }
    None
}

fn is_hr(trimmed: &str) -> bool {
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 3 {
        return false;
    }
    compact.chars().all(|c| c == '-')
        || compact.chars().all(|c| c == '*')
        || compact.chars().all(|c| c == '_')
}

fn parse_list_item(raw: &str) -> Option<(u8, Option<usize>, Option<bool>, &str)> {
    let indent_spaces = raw
        .chars()
        .take_while(|&c| c == ' ' || c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum::<usize>();
    let depth = (indent_spaces / 2).min(4) as u8;
    let trimmed = raw.trim_start();
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        if let Some(body) = rest.strip_prefix("[ ] ") {
            return Some((depth, None, Some(false), body.trim()));
        }
        if let Some(body) = rest
            .strip_prefix("[x] ")
            .or_else(|| rest.strip_prefix("[X] "))
        {
            return Some((depth, None, Some(true), body.trim()));
        }
        return Some((depth, None, None, rest.trim()));
    }
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits) {
        let after = &trimmed[digits..];
        if let Some(rest) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") "))
            && let Ok(num) = trimmed[..digits].parse::<usize>()
        {
            return Some((depth, Some(num), None, rest.trim()));
        }
    }
    None
}

fn is_md_table_sep(trimmed: &str) -> bool {
    if !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_cells(line: &str) -> Vec<String> {
    let s = line.trim().trim_start_matches('|').trim_end_matches('|');
    s.split('|').map(|c| c.trim().to_owned()).collect()
}

fn parse_standalone_md_image(trimmed: &str) -> Option<(&str, &str)> {
    let rest = trimmed.strip_prefix("![")?;
    let (alt, after) = rest.split_once("](")?;
    let src = after.strip_suffix(')')?.trim();
    if src.is_empty() {
        None
    } else {
        Some((alt.trim(), src))
    }
}

fn extract_inline_md_images(
    para: &str,
    base_dir: Option<&Path>,
    images: &mut HashMap<String, Vec<u8>>,
    page_idx: usize,
) -> (String, Vec<FlowBlock>) {
    if !para.contains("![") {
        return (para.to_owned(), Vec::new());
    }
    let mut out = String::with_capacity(para.len());
    let mut figs = Vec::new();
    let mut rest = para;
    while let Some(pos) = rest.find("![") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        if let Some((alt, after_b)) = after.split_once("](")
            && let Some((src, tail)) = after_b.split_once(')')
            && let Some((id, aspect)) = load_md_image(base_dir, src.trim(), images)
        {
            figs.push(FlowBlock::Figure {
                image_id: id,
                caption: (!alt.trim().is_empty()).then(|| alt.trim().to_owned()),
                aspect_ratio: aspect,
                pdf_slice: None,
                anchor: FlowSourceAnchor::page_only(page_idx),
            });
            rest = tail;
            continue;
        }
        out.push_str("![");
        rest = after;
    }
    out.push_str(rest);
    (out, figs)
}

fn load_md_image(
    base_dir: Option<&Path>,
    src: &str,
    images: &mut HashMap<String, Vec<u8>>,
) -> Option<(String, f32)> {
    // Support embedded `data:image/...;base64,...` URIs cleanly
    if let Some(rest) = src.strip_prefix("data:image/")
        && let Some((_, b64)) = rest.split_once(";base64,")
    {
        let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&clean)
            && bytes.len() <= 24 * 1024 * 1024
            && let Some((w, h)) = probe_image_dimensions(&bytes)
        {
            let id = format!("mddata:{}", images.len());
            images.insert(id.clone(), bytes);
            return Some((id, (w as f32 / h.max(1) as f32).clamp(0.2, 5.0)));
        }
        return None;
    }
    if src.starts_with("http://") || src.starts_with("https://") {
        return None;
    }
    let dir = base_dir?;
    let rel = Path::new(src);
    if rel.is_absolute() {
        return None;
    }
    let candidate = dir.join(rel);
    let canon_base = std::fs::canonicalize(dir).ok()?;
    let canon_file = std::fs::canonicalize(&candidate).ok()?;
    if !canon_file.starts_with(&canon_base) {
        return None;
    }
    let bytes = std::fs::read(&canon_file).ok()?;
    if bytes.len() > 24 * 1024 * 1024 {
        return None;
    }
    let (w, h) = probe_image_dimensions(&bytes)?;
    let id = format!("mdimg:{src}");
    images.entry(id.clone()).or_insert(bytes);
    Some((id, (w as f32 / h.max(1) as f32).clamp(0.2, 5.0)))
}

pub fn join_prose_lines(lines: &[&str]) -> String {
    let mut out = String::new();
    for line in lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(prev_ch) = out.chars().last()
            && let Some(next_ch) = t.chars().next()
        {
            if prev_ch == '-'
                && next_ch.is_ascii_lowercase()
                && out.len() >= 2
                && out[..out.len() - 1]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_alphabetic())
            {
                out.pop();
            } else if !is_cjk(prev_ch) && !is_cjk(next_ch) && !prev_ch.is_whitespace() {
                out.push(' ');
            }
        }
        out.push_str(t);
    }
    out
}

#[inline]
pub fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF
    )
}

/// Render common LaTeX math commands into clean, crisp Unicode mathematical typography.
/// Uses maximal-token command scanning so `\le` can NEVER corrupt `\left`, `\in` can NEVER corrupt
/// `\inf`, `\to` can NEVER corrupt `\top`, and escaped set braces `\{ \}` stay intact!
pub fn render_latex_unicode(raw: &str) -> String {
    let mut s = raw.trim().to_owned();
    while let Some(pos) = s.find("\\frac{") {
        let rest = &s[pos + 6..];
        if let Some((num, after_num)) = take_brace_group(rest)
            && let Some(after_open) = after_num.strip_prefix('{')
            && let Some((den, tail)) = take_brace_group(after_open)
        {
            let rep = format!("({num})/({den})");
            s = format!("{}{}{}", &s[..pos], rep, tail);
            continue;
        }
        break;
    }
    while let Some(pos) = s.find("\\sqrt{") {
        let rest = &s[pos + 6..];
        if let Some((inner, tail)) = take_brace_group(rest) {
            s = format!("{}√({inner}){tail}", &s[..pos]);
            continue;
        }
        break;
    }
    for wrap in ["\\text{", "\\mathrm{", "\\mathbf{", "\\mathcal{", "\\mathbb{", "\\operatorname{"] {
        while let Some(pos) = s.find(wrap) {
            let rest = &s[pos + wrap.len()..];
            if let Some((inner, tail)) = take_brace_group(rest) {
                s = format!("{}{inner}{tail}", &s[..pos]);
            } else {
                break;
            }
        }
    }

    s = replace_scripts(&s, '^', to_sup_char);
    s = replace_scripts(&s, '_', to_sub_char);

    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while !rest.is_empty() {
        if let Some(after_bs) = rest.strip_prefix('\\') {
            if let Some(ch) = after_bs.chars().next() {
                if ch.is_ascii_alphabetic() {
                    let cmd_len = after_bs.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
                    let cmd = &after_bs[..cmd_len];
                    if let Some(sym) = latex_cmd_to_unicode(cmd) {
                        out.push_str(sym);
                    } else {
                        out.push_str(cmd);
                    }
                    rest = &after_bs[cmd_len..];
                    continue;
                }
                match ch {
                    '{' | '}' | '%' | '#' | '&' | '_' | '$' => out.push(ch),
                    '\\' => out.push('\n'),
                    ',' | ';' | ':' | ' ' => out.push(' '),
                    '!' => {}
                    other => out.push(other),
                }
                rest = &after_bs[ch.len_utf8()..];
                continue;
            }
            break;
        }
        let ch = rest.chars().next().unwrap();
        if ch != '{' && ch != '}' {
            out.push(ch);
        }
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn latex_cmd_to_unicode(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ",
        "epsilon" | "varepsilon" => "ε", "zeta" => "ζ", "eta" => "η", "theta" | "vartheta" => "θ",
        "iota" => "ι", "kappa" => "κ", "lambda" => "λ", "mu" => "μ", "nu" => "ν", "xi" => "ξ",
        "pi" | "varpi" => "π", "rho" | "varrho" => "ρ", "sigma" | "varsigma" => "σ", "tau" => "τ",
        "upsilon" => "υ", "phi" | "varphi" => "φ", "chi" => "χ", "psi" => "ψ", "omega" => "ω",
        "Gamma" => "Γ", "Delta" => "Δ", "Theta" => "Θ", "Lambda" => "Λ", "Xi" => "Ξ",
        "Pi" => "Π", "Sigma" => "Σ", "Phi" => "Φ", "Psi" => "Ψ", "Omega" => "Ω",
        "sum" => "∑", "prod" => "∏", "int" => "∫", "oint" => "∮", "partial" => "∂",
        "nabla" => "∇", "infty" => "∞", "pm" => "±", "mp" => "∓",
        "times" => "×", "cdot" => "·", "div" => "÷", "neq" | "ne" => "≠",
        "leq" | "le" => "≤", "geq" | "ge" => "≥", "approx" => "≈", "equiv" => "≡",
        "sim" => "∼", "simeq" => "≃", "cong" => "≅", "propto" => "∝",
        "in" => "∈", "notin" => "∉", "subset" => "⊂", "subseteq" => "⊆",
        "supset" => "⊃", "supseteq" => "⊇", "cup" => "∪", "cap" => "∩",
        "forall" => "∀", "exists" => "∃", "neg" | "lnot" => "¬", "land" => "∧", "lor" => "∨",
        "emptyset" | "varnothing" => "∅", "top" => "⊤", "bot" => "⊥",
        "to" | "rightarrow" => "→", "leftarrow" => "←", "leftrightarrow" => "↔",
        "Rightarrow" | "implies" => "⇒", "Leftarrow" => "⇐", "Leftrightarrow" | "iff" => "⇔",
        "mapsto" => "↦", "ldots" | "dots" => "…", "cdots" => "⋯",
        "quad" => "  ", "qquad" => "    ",
        "left" | "right" | "big" | "Big" | "bigg" | "Bigg" => "",
        "inf" => "inf", "sup" => "sup", "lim" => "lim", "max" => "max", "min" => "min",
        "log" => "log", "ln" => "ln", "exp" => "exp", "sin" => "sin", "cos" => "cos", "tan" => "tan",
        _ => return None,
    })
}

fn take_brace_group(s: &str) -> Option<(&str, &str)> {
    let mut depth = 1usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[..i], &s[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn replace_scripts(s: &str, marker: char, map_fn: fn(char) -> Option<char>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find(marker) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + marker.len_utf8()..];
        if let Some(braced) = after.strip_prefix('{')
            && let Some((inner, tail)) = take_brace_group(braced)
        {
            let mapped: Option<String> = inner.chars().map(map_fn).collect();
            if let Some(m) = mapped {
                out.push_str(&m);
            } else {
                out.push(marker);
                out.push('(');
                out.push_str(inner);
                out.push(')');
            }
            rest = tail;
            continue;
        }
        if let Some(ch) = after.chars().next() {
            if let Some(m) = map_fn(ch) {
                out.push(m);
            } else {
                out.push(marker);
                out.push(ch);
            }
            rest = &after[ch.len_utf8()..];
            continue;
        }
        out.push(marker);
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn to_sup_char(c: char) -> Option<char> {
    match c {
        '0' => Some('⁰'), '1' => Some('¹'), '2' => Some('²'), '3' => Some('³'),
        '4' => Some('⁴'), '5' => Some('⁵'), '6' => Some('⁶'), '7' => Some('⁷'),
        '8' => Some('⁸'), '9' => Some('⁹'), '+' => Some('⁺'), '-' => Some('⁻'),
        '=' => Some('⁼'), '(' => Some('⁽'), ')' => Some('⁾'), 'n' => Some('ⁿ'),
        'i' => Some('ⁱ'),
        _ => None,
    }
}

pub fn to_sub_char(c: char) -> Option<char> {
    match c {
        '0' => Some('₀'), '1' => Some('₁'), '2' => Some('₂'), '3' => Some('₃'),
        '4' => Some('₄'), '5' => Some('₅'), '6' => Some('₆'), '7' => Some('₇'),
        '8' => Some('₈'), '9' => Some('₉'), '+' => Some('₊'), '-' => Some('₋'),
        '=' => Some('₌'), '(' => Some('₍'), ')' => Some('₎'),
        'a' => Some('ₐ'), 'e' => Some('ₑ'), 'i' => Some('ᵢ'), 'j' => Some('ⱼ'),
        'k' => Some('ₖ'), 'n' => Some('ₙ'), 'o' => Some('ₒ'), 'x' => Some('ₓ'),
        _ => None,
    }
}

fn percent_decode_fragment(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn resolve_local_md_link(base_dir: Option<&Path>, raw_target: &str) -> Option<PathBuf> {
    let dir = base_dir?;
    let clean = raw_target.split('#').next().unwrap_or(raw_target).trim();
    if clean.is_empty() || clean.contains("://") {
        return None;
    }
    let rel = Path::new(clean);
    // Security: strictly reject absolute paths and any `..` traversal escaping `base_dir`!
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let canon_base = std::fs::canonicalize(dir).ok()?;
    for cand in [dir.join(rel), dir.join(format!("{clean}.md"))] {
        if let Ok(canon_target) = std::fs::canonicalize(&cand)
            && canon_target.starts_with(&canon_base)
            && canon_target.is_file()
        {
            return Some(canon_target);
        }
    }
    None
}

/// Parse inline Markdown (`**bold**`, `*italic*`, `` `code` ``, `$math$`, `~~strike~~`,
/// `[^fn]`, `[[wikilink]]`, `[label](url_or_local_md)`).
pub fn parse_inline_markdown_ctx(
    raw: &str,
    base_dir: Option<&Path>,
    footnotes: &HashMap<String, String>,
) -> Vec<FlowRun> {
    let mut out = Vec::new();
    let mut rest = raw;
    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_strike = rest.find("~~");
        let next_code = rest.find('`');
        let next_math = rest.find('$');
        let next_link = rest.find('[');
        let next_em = rest.find('*').filter(|&i| next_bold != Some(i));

        let next_pos = [next_bold, next_strike, next_code, next_math, next_link, next_em]
            .into_iter()
            .flatten()
            .min();
        let Some(pos) = next_pos else {
            out.push(FlowRun::plain(rest));
            break;
        };
        if pos > 0 {
            out.push(FlowRun::plain(&rest[..pos]));
            rest = &rest[pos..];
            continue;
        }
        // Bold `**...**`
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            let mut r = FlowRun::plain(&after[..end]);
            r.bold = true;
            out.push(r);
            rest = &after[end + 2..];
            continue;
        }
        // Strike `~~...~~`
        if let Some(after) = rest.strip_prefix("~~")
            && let Some(end) = after.find("~~")
            && end > 0
        {
            let mut r = FlowRun::plain(&after[..end]);
            r.strike = true;
            out.push(r);
            rest = &after[end + 2..];
            continue;
        }
        // Inline code
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && end > 0
        {
            let mut r = FlowRun::plain(&after[..end]);
            r.code = true;
            out.push(r);
            rest = &after[end + 1..];
            continue;
        }
        // Inline LaTeX math `$...$`
        if let Some(after) = rest.strip_prefix('$')
            && !after.starts_with('$')
            && !after.starts_with(' ')
            && let Some(end) = after.find('$')
            && end > 0
            && !after[..end].ends_with(' ')
        {
            let mut r = FlowRun::plain(render_latex_unicode(&after[..end]));
            r.italic = true;
            out.push(r);
            rest = &after[end + 1..];
            continue;
        }
        // Obsidian Wikilink `[[Target]]`, `[[Target#Heading]]`, `[[#Heading]]`, or `[[Target|Alias]]` (P1-22)
        if let Some(after) = rest.strip_prefix("[[")
            && let Some((inner, tail)) = after.split_once("]]")
            && !inner.trim().is_empty()
        {
            let (target, label) = inner
                .split_once('|')
                .map(|(t, l)| (t.trim(), l.trim()))
                .unwrap_or((inner.trim(), inner.trim()));
            let mut r = FlowRun::plain(label);
            if let Some(frag) = target.strip_prefix('#')
                && !frag.trim().is_empty()
            {
                r.link = Some(FlowLinkTarget::HeadingFragment(frag.trim().to_owned()));
            } else if let Some(p) = resolve_local_md_link(base_dir, target) {
                if let Some((_, frag)) = target.split_once('#')
                    && !frag.trim().is_empty()
                {
                    r.link = Some(FlowLinkTarget::LocalFileWithFragment {
                        path: p,
                        fragment: frag.trim().to_owned(),
                    });
                } else {
                    r.link = Some(FlowLinkTarget::LocalFile(p));
                }
            }
            out.push(r);
            rest = tail;
            continue;
        }
        // Footnote reference `[^id]`
        if let Some(after) = rest.strip_prefix("[^")
            && let Some((fn_id, tail)) = after.split_once(']')
            && !fn_id.is_empty()
            && !fn_id.contains(char::is_whitespace)
            && footnotes.contains_key(fn_id)
        {
            let sup: String = fn_id
                .chars()
                .map(|c| to_sup_char(c).unwrap_or(c))
                .collect();
            let mut r = FlowRun::plain(format!("[{sup}]"));
            r.link = Some(FlowLinkTarget::Footnote(fn_id.to_owned()));
            out.push(r);
            rest = tail;
            continue;
        }
        // Markdown link `[label](url_or_local_file#fragment)` (P1-22)
        if let Some(after) = rest.strip_prefix('[')
            && let Some((label, after_b)) = after.split_once("](")
            && let Some((url, after_p)) = after_b.split_once(')')
            && !label.is_empty()
        {
            let url_t = url.trim();
            let mut r = FlowRun::plain(label);
            if url_t.starts_with("http://") || url_t.starts_with("https://") {
                r.link = Some(FlowLinkTarget::Uri(url_t.to_owned()));
            } else if let Some(frag) = url_t.strip_prefix('#')
                && !frag.trim().is_empty()
            {
                r.link = Some(FlowLinkTarget::HeadingFragment(
                    percent_decode_fragment(frag.trim()),
                ));
            } else if let Some(local) = resolve_local_md_link(base_dir, url_t) {
                if let Some((_, frag)) = url_t.split_once('#')
                    && !frag.trim().is_empty()
                {
                    r.link = Some(FlowLinkTarget::LocalFileWithFragment {
                        path: local,
                        fragment: percent_decode_fragment(frag.trim()),
                    });
                } else {
                    r.link = Some(FlowLinkTarget::LocalFile(local));
                }
            }
            out.push(r);
            rest = after_p;
            continue;
        }
        // Italic `*...*`
        if let Some(after) = rest.strip_prefix('*')
            && let Some(end) = after.find('*')
            && end > 0
        {
            let mut r = FlowRun::plain(&after[..end]);
            r.italic = true;
            out.push(r);
            rest = &after[end + 1..];
            continue;
        }
        let ch_len = rest.chars().next().map_or(1, char::len_utf8);
        out.push(FlowRun::plain(&rest[..ch_len]));
        rest = &rest[ch_len..];
    }
    if out.is_empty() {
        out.push(FlowRun::plain(raw));
    }
    out
}

#[allow(dead_code)]
pub fn parse_inline_markdown(raw: &str) -> Vec<FlowRun> {
    parse_inline_markdown_ctx(raw, None, &HashMap::new())
}
