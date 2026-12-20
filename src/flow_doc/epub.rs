//! Native pure-Rust EPUB 2 & EPUB 3 parser producing a unified `FlowDocument`.

use super::xml::{parse_xml, XmlElement, XmlNode};
use super::{FlowBlock, FlowDocument, FlowLinkTarget, FlowRun, FlowSourceAnchor};
use crate::formats::{probe_image_dimensions, resolve_archive_relative, ZipArchive};
use crate::pdf_engine::OutlineItem;
use std::collections::HashMap;

/// Parse an EPUB archive from bytes into a complete `FlowDocument` with TOC, cover, and embedded images.
pub fn parse_epub_bytes(bytes: &[u8]) -> Result<FlowDocument, String> {
    let zip = ZipArchive::parse(bytes)?;
    let opf_path = locate_opf_path(&zip, bytes)?;
    let opf_bytes = zip.read_entry(bytes, &opf_path)?;
    let opf_root = parse_xml(&super::markdown::decode_text_bytes(&opf_bytes));

    // 1) Metadata: title & author
    let mut title = None;
    let mut author = None;
    if let Some(meta) = opf_root.find_first("metadata") {
        if let Some(t) = meta.find_first("title") {
            let txt = clean_ws(&t.text_content());
            if !txt.is_empty() {
                title = Some(txt);
            }
        }
        if let Some(c) = meta.find_first("creator") {
            let txt = clean_ws(&c.text_content());
            if !txt.is_empty() {
                author = Some(txt);
            }
        }
    }

    // 2) Manifest: id -> (resolved_path, media_type, properties)
    struct ManifestItem {
        path: String,
        properties: String,
    }
    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    let mut nav_path: Option<String> = None;
    let mut ncx_path: Option<String> = None;

    if let Some(man) = opf_root.find_first("manifest") {
        let mut items = Vec::new();
        man.collect_all("item", &mut items);
        for it in items {
            let Some(id) = it.attr("id") else { continue };
            let Some(href) = it.attr("href") else { continue };
            let Some(resolved) = resolve_archive_relative(&opf_path, href) else {
                continue;
            };
            let media_type = it.attr("media-type").unwrap_or("").to_ascii_lowercase();
            let properties = it.attr("properties").unwrap_or("").to_ascii_lowercase();
            if properties.split_whitespace().any(|p| p == "nav") {
                nav_path = Some(resolved.clone());
            }
            if media_type == "application/x-dtbncx+xml" || resolved.ends_with(".ncx") {
                ncx_path = Some(resolved.clone());
            }
            manifest.insert(
                id.to_owned(),
                ManifestItem {
                    path: resolved,
                    properties,
                },
            );
        }
    }

    // 3) Spine reading order (collect linear="no" separately for footnote/endnote popovers!)
    let mut spine_paths: Vec<String> = Vec::new();
    let mut non_linear_paths: Vec<String> = Vec::new();
    if let Some(spine) = opf_root.find_first("spine") {
        if ncx_path.is_none()
            && let Some(toc_id) = spine.attr("toc")
            && let Some(item) = manifest.get(toc_id)
        {
            ncx_path = Some(item.path.clone());
        }
        let mut refs = Vec::new();
        spine.collect_all("itemref", &mut refs);
        for r in &refs {
            let non_lin = r.attr("linear").is_some_and(|v| v.eq_ignore_ascii_case("no"));
            if let Some(idref) = r.attr("idref")
                && let Some(it) = manifest.get(idref)
                && (!it.properties.split_whitespace().any(|p| p == "nav") || refs.len() <= 2)
            {
                if non_lin {
                    non_linear_paths.push(it.path.clone());
                } else {
                    spine_paths.push(it.path.clone());
                }
            }
        }
    }
    if spine_paths.is_empty() {
        return Err("EPUB contains no readable chapters in spine".into());
    }

    // 4) Parse each spine XHTML chapter into FlowBlocks + build path/fragment -> block lookup
    let mut doc = FlowDocument {
        title,
        author,
        blocks: Vec::new(),
        images: HashMap::new(),
        footnotes: HashMap::new(),
        outlines: Vec::new(),
        page_count: spine_paths.len(),
        page_to_block: Vec::new(),
    };

    let mut path_to_page: HashMap<String, usize> = HashMap::new();
    let mut anchor_to_block: HashMap<(String, String), usize> = HashMap::new();

    for (chapter_idx, chapter_path) in spine_paths.iter().enumerate() {
        path_to_page.insert(chapter_path.clone(), chapter_idx);
        path_to_page.insert(chapter_path.to_ascii_lowercase(), chapter_idx);
        let Ok(raw_bytes) = zip.read_entry(bytes, chapter_path) else {
            // §8.4 / §9.5: NEVER silently skip an unreadable EPUB chapter — preserve chapter slot
            // and TOC position with an explicit placeholder callout!
            doc.blocks.push(FlowBlock::Callout {
                kind: "warning".into(),
                title: format!("本章未能读取（第 {} 章）", chapter_idx + 1),
                runs: vec![FlowRun::plain(format!(
                    "EPUB 资源 `{chapter_path}` 缺失或无法解压，其他章节仍可正常阅读。"
                ))],
                anchor: FlowSourceAnchor::page_only(chapter_idx),
            });
            continue;
        };
        let html = super::markdown::decode_text_bytes(&raw_bytes);
        let root = parse_xml(&html);
        let body = root.find_first("body").unwrap_or(&root);

        let chapter_start = doc.blocks.len();
        let mut ctx = XhtmlExtractCtx {
            chapter_idx,
            chapter_path,
            zip: &zip,
            archive_bytes: bytes,
            blocks: &mut doc.blocks,
            images: &mut doc.images,
            anchor_to_block: &mut anchor_to_block,
        };
        ctx.extract_children(body, 0);

        // Also harvest EPUB3 `<aside epub:type="footnote">` / endnote bodies inside this chapter
        collect_epub_footnotes(
            &root,
            &chapter_path.to_ascii_lowercase(),
            false,
            &mut doc.footnotes,
        );

        // Ensure chapter has at least one anchorable block for page index & TOC
        if doc.blocks.len() == chapter_start {
            doc.blocks.push(FlowBlock::Divider {
                anchor: FlowSourceAnchor::page_only(chapter_idx),
            });
        }
    }

    // Harvest non-linear appendix / footnote XHTML documents into `doc.footnotes` (including EPUB2 `<p id="...">`!)
    for nl_path in &non_linear_paths {
        if let Ok(raw_bytes) = zip.read_entry(bytes, nl_path) {
            let html = super::markdown::decode_text_bytes(&raw_bytes);
            let root = parse_xml(&html);
            collect_epub_footnotes(&root, &nl_path.to_ascii_lowercase(), true, &mut doc.footnotes);
        }
    }

    // Resolve deferred internal EPUB links (chapter.xhtml#frag -> Footnote / Block / Page)
    resolve_internal_links(&mut doc.blocks, &path_to_page, &anchor_to_block, &doc.footnotes);
    doc.rebuild_page_index();

    // 5) Parse TOC from EPUB3 nav.xhtml or EPUB2 toc.ncx (preserving exact `#fragment` y_norm!)
    let mut outlines = Vec::new();
    if let Some(ref np) = nav_path
        && let Ok(nb) = zip.read_entry(bytes, np)
    {
        outlines = parse_nav_toc(
            &super::markdown::decode_text_bytes(&nb),
            np,
            &path_to_page,
            &anchor_to_block,
            &doc.blocks,
        );
    }
    if outlines.is_empty()
        && let Some(ref ncx) = ncx_path
        && let Ok(nb) = zip.read_entry(bytes, ncx)
    {
        outlines = parse_ncx_toc(
            &super::markdown::decode_text_bytes(&nb),
            ncx,
            &path_to_page,
            &anchor_to_block,
            &doc.blocks,
        );
    }
    // Synthesize TOC from chapter headings if EPUB has no TOC
    if outlines.is_empty() {
        for blk in &doc.blocks {
            if let FlowBlock::Heading { level, anchor, .. } = blk
                && *level <= 2
            {
                let t = blk.plain_text();
                if !t.trim().is_empty() {
                    outlines.push(OutlineItem {
                        title: t.trim().to_owned(),
                        page: Some(anchor.page),
                        y_norm: Some(0.0),
                        children: Vec::new(),
                    });
                }
            }
        }
    }
    doc.outlines = outlines;
    Ok(doc)
}

/// Fast cover extraction for Recent Files cover worker without parsing every chapter.
pub fn extract_epub_cover_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    let zip = ZipArchive::parse(bytes).ok()?;
    let opf_path = locate_opf_path(&zip, bytes).ok()?;
    let opf_bytes = zip.read_entry(bytes, &opf_path).ok()?;
    let opf_root = parse_xml(&String::from_utf8_lossy(&opf_bytes));

    let mut cover_meta_id = None;
    if let Some(meta) = opf_root.find_first("metadata") {
        let mut metas = Vec::new();
        meta.collect_all("meta", &mut metas);
        for m in metas {
            if m.attr("name").is_some_and(|n| n.eq_ignore_ascii_case("cover")) {
                cover_meta_id = m.attr("content").map(str::to_owned);
            }
        }
    }
    let man = opf_root.find_first("manifest")?;
    let mut items = Vec::new();
    man.collect_all("item", &mut items);
    let mut fallback = None;
    for it in items {
        let Some(href) = it.attr("href") else { continue };
        let Some(resolved) = resolve_archive_relative(&opf_path, href) else {
            continue;
        };
        let mt = it.attr("media-type").unwrap_or("").to_ascii_lowercase();
        let props = it.attr("properties").unwrap_or("").to_ascii_lowercase();
        if props.split_whitespace().any(|p| p == "cover-image")
            || (cover_meta_id.is_some() && it.attr("id") == cover_meta_id.as_deref())
        {
            return zip.read_entry(bytes, &resolved).ok();
        }
        if fallback.is_none() && mt.starts_with("image/") && resolved.to_ascii_lowercase().contains("cover") {
            fallback = Some(resolved);
        }
    }
    fallback.and_then(|p| zip.read_entry(bytes, &p).ok())
}

fn locate_opf_path(zip: &ZipArchive, bytes: &[u8]) -> Result<String, String> {
    if let Ok(cont) = zip.read_entry(bytes, "META-INF/container.xml") {
        let root = parse_xml(&String::from_utf8_lossy(&cont));
        if let Some(rf) = root.find_first("rootfile")
            && let Some(fp) = rf.attr("full-path")
        {
            return Ok(fp.trim_start_matches('/').to_owned());
        }
    }
    zip.entries()
        .iter()
        .find(|e| e.name.to_ascii_lowercase().ends_with(".opf"))
        .map(|e| e.name.clone())
        .ok_or_else(|| "EPUB missing OPF package file".to_owned())
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ScriptMode {
    #[default]
    Normal,
    Sup,
    Sub,
}

#[derive(Clone, Copy, Default)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    script: ScriptMode,
}

struct XhtmlExtractCtx<'a> {
    chapter_idx: usize,
    chapter_path: &'a str,
    zip: &'a ZipArchive,
    archive_bytes: &'a [u8],
    blocks: &'a mut Vec<FlowBlock>,
    images: &'a mut HashMap<String, Vec<u8>>,
    anchor_to_block: &'a mut HashMap<(String, String), usize>,
}

impl XhtmlExtractCtx<'_> {
    fn record_id(&mut self, el: &XmlElement) {
        if let Some(id) = el.attr("id").filter(|s| !s.is_empty()) {
            let next_idx = self.blocks.len();
            self.anchor_to_block
                .entry((self.chapter_path.to_ascii_lowercase(), id.to_owned()))
                .or_insert(next_idx);
        }
    }

    fn extract_children(&mut self, parent: &XmlElement, list_depth: u8) {
        let mut loose_runs: Vec<FlowRun> = Vec::new();
        let flush_loose = |runs: &mut Vec<FlowRun>, blocks: &mut Vec<FlowBlock>, ch: usize| {
            let trimmed = trim_runs(std::mem::take(runs));
            if !trimmed.is_empty() {
                blocks.push(FlowBlock::Paragraph {
                    runs: trimmed,
                    anchor: FlowSourceAnchor::page_only(ch),
                });
            }
        };

        for node in &parent.children {
            match node {
                XmlNode::Text(t) => {
                    let clean = collapse_inline_ws(t);
                    if !clean.is_empty() {
                        push_styled_run(&mut loose_runs, &clean, InlineStyle::default(), None);
                    }
                }
                XmlNode::Element(el) => {
                    if matches!(el.tag.as_str(), "script" | "style" | "head" | "title" | "meta" | "link") {
                        continue;
                    }
                    self.record_id(el);
                    match el.tag.as_str() {
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            let level = el.tag[1..].parse::<u8>().unwrap_or(2).clamp(1, 6);
                            let mut runs = Vec::new();
                            self.collect_inline(el, InlineStyle::default(), None, &mut runs);
                            let runs = trim_runs(runs);
                            if !runs.is_empty() {
                                self.blocks.push(FlowBlock::Heading {
                                    level,
                                    runs,
                                    anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                                });
                            }
                        }
                        "p" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            // P1-20: Preserve exact in-paragraph reading order of text & inline images
                            // (e.g. formula images stay right between their surrounding clauses!).
                            let mut runs = Vec::new();
                            self.extract_paragraph_ordered(el, InlineStyle::default(), None, &mut runs);
                            let runs = trim_runs(runs);
                            if !runs.is_empty() {
                                self.blocks.push(FlowBlock::Paragraph {
                                    runs,
                                    anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                                });
                            }
                        }
                        "blockquote" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            let mut runs = Vec::new();
                            self.collect_inline(el, InlineStyle::default(), None, &mut runs);
                            let runs = trim_runs(runs);
                            if !runs.is_empty() {
                                self.blocks.push(FlowBlock::Quote {
                                    runs,
                                    anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                                });
                            }
                        }
                        "pre" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            let code = el.text_content().trim_matches('\n').to_owned();
                            if !code.is_empty() {
                                self.blocks.push(FlowBlock::CodeBlock {
                                    language: String::new(),
                                    code,
                                    anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                                });
                            }
                        }
                        "ul" | "ol" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            let ordered = el.tag == "ol";
                            let mut num = 1usize;
                            for child in el.child_elements() {
                                if child.tag == "li" {
                                    self.record_id(child);
                                    let mut runs = Vec::new();
                                    let mut nested_lists = Vec::new();
                                    for ln in &child.children {
                                        match ln {
                                            XmlNode::Element(sub) if matches!(sub.tag.as_str(), "ul" | "ol") => {
                                                nested_lists.push(sub);
                                            }
                                            other => self.collect_inline_node(
                                                other,
                                                InlineStyle::default(),
                                                None,
                                                &mut runs,
                                            ),
                                        }
                                    }
                                    let runs = trim_runs(runs);
                                    if !runs.is_empty() {
                                        self.blocks.push(FlowBlock::ListItem {
                                            depth: list_depth,
                                            ordered: ordered.then_some(num),
                                            checked: None,
                                            runs,
                                            anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                                        });
                                        num += 1;
                                    }
                                    for nl in nested_lists {
                                        self.extract_children(nl, list_depth.saturating_add(1));
                                    }
                                }
                            }
                        }
                        "table" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            if let Some(tbl) = self.extract_table(el) {
                                self.blocks.push(tbl);
                            }
                        }
                        "hr" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            self.blocks.push(FlowBlock::Divider {
                                anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                            });
                        }
                        "figure" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            let caption = el
                                .find_first("figcaption")
                                .map(|c| clean_ws(&c.text_content()))
                                .filter(|s| !s.is_empty());
                            if let Some(img_el) = el.find_first("img").or_else(|| el.find_first("image"))
                                && let Some(fig) = self.make_figure(img_el, caption)
                            {
                                self.blocks.push(fig);
                            }
                        }
                        "img" | "image" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            if let Some(fig) = self.make_figure(el, None) {
                                self.blocks.push(fig);
                            }
                        }
                        "aside" => {
                            // EPUB3 `<aside epub:type="footnote">` / endnote is harvested for floating popovers;
                            // skip rendering it inline in the prose body so it doesn't appear twice!
                            let et = el.attr("type").unwrap_or("").to_ascii_lowercase();
                            let role = el.attr("role").unwrap_or("").to_ascii_lowercase();
                            let is_footnote_aside = et.contains("footnote")
                                || et.contains("rearnote")
                                || et.contains("endnote")
                                || role.contains("footnote")
                                || role.contains("endnote");
                            if !is_footnote_aside {
                                flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                                self.extract_children(el, list_depth);
                            }
                        }
                        "div" | "section" | "article" | "main" | "header" | "footer" | "svg" => {
                            flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
                            self.extract_children(el, list_depth);
                        }
                        _ => {
                            self.collect_inline_node(
                                &XmlNode::Element(el.clone()),
                                InlineStyle::default(),
                                None,
                                &mut loose_runs,
                            );
                        }
                    }
                }
            }
        }
        flush_loose(&mut loose_runs, self.blocks, self.chapter_idx);
    }

    fn make_figure(&mut self, img_el: &XmlElement, caption: Option<String>) -> Option<FlowBlock> {
        let src = img_el
            .attr("src")
            .or_else(|| img_el.attr("href"))?;
        let resolved = resolve_archive_relative(self.chapter_path, src)?;
        if !self.images.contains_key(&resolved) {
            let raw = self.zip.read_entry(self.archive_bytes, &resolved).ok()?;
            self.images.insert(resolved.clone(), raw);
        }
        let aspect = self
            .images
            .get(&resolved)
            .and_then(|b| probe_image_dimensions(b))
            .map(|(w, h)| (w as f32 / h.max(1) as f32).clamp(0.2, 5.0))
            .unwrap_or(1.5);
        let alt = caption.or_else(|| {
            img_el
                .attr("alt")
                .map(clean_ws)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("image"))
        });
        Some(FlowBlock::Figure {
            image_id: resolved,
            caption: alt,
            aspect_ratio: aspect,
            pdf_slice: None,
            anchor: FlowSourceAnchor::page_only(self.chapter_idx),
        })
    }

    fn extract_table(&mut self, table_el: &XmlElement) -> Option<FlowBlock> {
        let mut trs = Vec::new();
        table_el.collect_all("tr", &mut trs);
        if trs.is_empty() {
            return None;
        }
        let mut headers = Vec::new();
        let mut rows = Vec::new();
        for (ri, tr) in trs.iter().enumerate() {
            let mut cells = Vec::new();
            let mut is_header_row = ri == 0;
            let mut saw_th = false;
            for cell in tr.child_elements() {
                if cell.tag == "th" || cell.tag == "td" {
                    if cell.tag == "th" {
                        saw_th = true;
                    }
                    let mut runs = Vec::new();
                    self.collect_inline(cell, InlineStyle::default(), None, &mut runs);
                    cells.push(trim_runs(runs));
                }
            }
            if cells.is_empty() {
                continue;
            }
            if ri > 0 {
                is_header_row = false;
            }
            // P1-20: Only promote row 0 to header if it explicitly uses `<th>` or sits inside `<thead>`;
            // NEVER falsely promote ordinary `<td>` data rows into headers!
            let in_thead = table_el.find_first("thead").is_some_and(|th| {
                let mut thead_trs = Vec::new();
                th.collect_all("tr", &mut thead_trs);
                !thead_trs.is_empty() && ri == 0
            });
            if is_header_row && (saw_th || in_thead) {
                headers = cells;
            } else {
                rows.push(cells);
            }
        }
        if headers.is_empty() && rows.is_empty() {
            None
        } else {
            Some(FlowBlock::Table {
                headers,
                rows,
                anchor: FlowSourceAnchor::page_only(self.chapter_idx),
            })
        }
    }

    fn collect_inline(
        &mut self,
        el: &XmlElement,
        style: InlineStyle,
        href: Option<&str>,
        out: &mut Vec<FlowRun>,
    ) {
        for node in &el.children {
            self.collect_inline_node(node, style, href, out);
        }
    }

    /// Walk a `<p>` element in exact document order: whenever an `<img>`/`<image>` is encountered,
    /// flush accumulated preceding text runs as a Paragraph, emit the Figure right in place, and
    /// continue collecting subsequent text runs (P1-20).
    fn extract_paragraph_ordered(
        &mut self,
        el: &XmlElement,
        style: InlineStyle,
        href: Option<&str>,
        runs: &mut Vec<FlowRun>,
    ) {
        for node in &el.children {
            match node {
                XmlNode::Element(child) if matches!(child.tag.as_str(), "img" | "image") => {
                    let flushed = trim_runs(std::mem::take(runs));
                    if !flushed.is_empty() {
                        self.blocks.push(FlowBlock::Paragraph {
                            runs: flushed,
                            anchor: FlowSourceAnchor::page_only(self.chapter_idx),
                        });
                    }
                    if let Some(fig) = self.make_figure(child, None) {
                        self.blocks.push(fig);
                    }
                }
                XmlNode::Element(child)
                    if matches!(child.tag.as_str(), "span" | "a" | "em" | "strong" | "b" | "i")
                        && child.find_first("img").is_some() =>
                {
                    let mut next_style = style;
                    let mut next_href = href;
                    match child.tag.as_str() {
                        "b" | "strong" => next_style.bold = true,
                        "i" | "em" => next_style.italic = true,
                        "a" => {
                            if let Some(h) = child.attr("href") {
                                next_href = Some(h);
                            }
                        }
                        _ => {}
                    }
                    self.extract_paragraph_ordered(child, next_style, next_href, runs);
                }
                other => self.collect_inline_node(other, style, href, runs),
            }
        }
    }

    #[allow(dead_code)]
    fn collect_inline_and_images(
        &mut self,
        el: &XmlElement,
        style: InlineStyle,
        href: Option<&str>,
        out: &mut Vec<FlowRun>,
        figs: &mut Vec<FlowBlock>,
    ) {
        for node in &el.children {
            match node {
                XmlNode::Element(child) if matches!(child.tag.as_str(), "img" | "image") => {
                    if let Some(fig) = self.make_figure(child, None) {
                        figs.push(fig);
                    }
                }
                other => self.collect_inline_node(other, style, href, out),
            }
        }
    }

    fn collect_inline_node(
        &mut self,
        node: &XmlNode,
        style: InlineStyle,
        href: Option<&str>,
        out: &mut Vec<FlowRun>,
    ) {
        match node {
            XmlNode::Text(t) => {
                let s = collapse_inline_ws(t);
                if !s.is_empty() {
                    let mapped = match style.script {
                        ScriptMode::Normal => s,
                        ScriptMode::Sup => s
                            .chars()
                            .map(|c| super::markdown::to_sup_char(c).unwrap_or(c))
                            .collect(),
                        ScriptMode::Sub => s
                            .chars()
                            .map(|c| super::markdown::to_sub_char(c).unwrap_or(c))
                            .collect(),
                    };
                    let link = href.map(|h| encode_pending_link(self.chapter_path, h));
                    push_styled_run(out, &mapped, style, link);
                }
            }
            XmlNode::Element(el) => {
                if matches!(el.tag.as_str(), "script" | "style" | "rp") {
                    return;
                }
                if el.tag == "br" {
                    push_styled_run(out, "\n", style, None);
                    return;
                }
                // Ruby furigana/pinyin (`<ruby>漢<rt>かん</rt></ruby>`) -> clean `漢(かん)`
                if el.tag == "rt" {
                    let rt_txt = clean_ws(&el.text_content());
                    if !rt_txt.is_empty() {
                        let link = href.map(|h| encode_pending_link(self.chapter_path, h));
                        push_styled_run(out, &format!("({rt_txt})"), style, link);
                    }
                    return;
                }
                let mut next_style = style;
                let mut next_href = href;
                if let Some(css) = el.attr("style") {
                    let low = css.to_ascii_lowercase();
                    if low.contains("font-weight:bold") || low.contains("font-weight: bold") {
                        next_style.bold = true;
                    }
                    if low.contains("font-style:italic") || low.contains("font-style: italic") {
                        next_style.italic = true;
                    }
                }
                match el.tag.as_str() {
                    "b" | "strong" => next_style.bold = true,
                    "i" | "em" | "cite" => next_style.italic = true,
                    "code" | "tt" | "kbd" => next_style.code = true,
                    "s" | "del" | "strike" => next_style.strike = true,
                    // Propagate Sup/Sub into children so `<sup><a href="...">1</a></sup>` keeps its link!
                    "sup" => next_style.script = ScriptMode::Sup,
                    "sub" => next_style.script = ScriptMode::Sub,
                    "a" => {
                        if let Some(h) = el.attr("href").filter(|s| !s.is_empty()) {
                            next_href = Some(h);
                        }
                    }
                    _ => {}
                }
                for child in &el.children {
                    self.collect_inline_node(child, next_style, next_href, out);
                }
            }
        }
    }
}

fn encode_pending_link(chapter_path: &str, href: &str) -> FlowLinkTarget {
    let trimmed = href.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("mailto:")
    {
        return FlowLinkTarget::Uri(trimmed.to_owned());
    }
    // Temporarily stash `epub://<resolved_path>#<frag>` in Uri, then resolve cleanly after all chapters parse
    let (file_part, frag) = trimmed.split_once('#').unwrap_or((trimmed, ""));
    let resolved = if file_part.is_empty() {
        chapter_path.to_owned()
    } else {
        resolve_archive_relative(chapter_path, file_part).unwrap_or_else(|| chapter_path.to_owned())
    };
    FlowLinkTarget::Uri(format!("epub://{resolved}#{frag}"))
}

fn resolve_internal_links(
    blocks: &mut [FlowBlock],
    path_to_page: &HashMap<String, usize>,
    anchor_to_block: &HashMap<(String, String), usize>,
    footnotes: &HashMap<String, String>,
) {
    let fix_runs = |runs: &mut [FlowRun]| {
        for run in runs {
            let Some(FlowLinkTarget::Uri(ref uri)) = run.link else {
                continue;
            };
            let Some(rest) = uri.strip_prefix("epub://") else {
                continue;
            };
            let (path, frag) = rest.split_once('#').unwrap_or((rest, ""));
            let key_path = path.to_ascii_lowercase();
            let fn_key = format!("{key_path}#{frag}");
            if !frag.is_empty() && footnotes.contains_key(&fn_key) {
                run.link = Some(FlowLinkTarget::Footnote(fn_key));
                continue;
            }
            if !frag.is_empty()
                && let Some(&bi) = anchor_to_block.get(&(key_path.clone(), frag.to_owned()))
            {
                run.link = Some(FlowLinkTarget::Block(bi));
            } else if let Some(&pg) = path_to_page.get(&key_path) {
                run.link = Some(FlowLinkTarget::Page { page: pg, y_norm: 0.0 });
            } else {
                run.link = None;
            }
        }
    };
    for blk in blocks {
        match blk {
            FlowBlock::Heading { runs, .. }
            | FlowBlock::Paragraph { runs, .. }
            | FlowBlock::Quote { runs, .. }
            | FlowBlock::ListItem { runs, .. } => fix_runs(runs),
            FlowBlock::Table { headers, rows, .. } => {
                for h in headers {
                    fix_runs(h);
                }
                for r in rows {
                    for c in r {
                        fix_runs(c);
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_nav_toc(
    xhtml: &str,
    nav_path: &str,
    path_to_page: &HashMap<String, usize>,
    anchor_to_block: &HashMap<(String, String), usize>,
    blocks: &[FlowBlock],
) -> Vec<OutlineItem> {
    let root = parse_xml(xhtml);
    let mut navs = Vec::new();
    root.collect_all("nav", &mut navs);
    let nav = navs
        .iter()
        .find(|n| {
            n.attr("type")
                .is_some_and(|t| t.eq_ignore_ascii_case("toc"))
        })
        .or_else(|| navs.first())
        .copied();
    let Some(nav) = nav else {
        return Vec::new();
    };
    let Some(ol) = nav.find_first("ol") else {
        return Vec::new();
    };
    collect_nav_ol(ol, nav_path, path_to_page, anchor_to_block, blocks)
}

fn resolve_toc_target(
    base_path: &str,
    raw_href: &str,
    path_to_page: &HashMap<String, usize>,
    anchor_to_block: &HashMap<(String, String), usize>,
    blocks: &[FlowBlock],
) -> (Option<usize>, Option<f32>) {
    let (file_part, frag) = raw_href.split_once('#').unwrap_or((raw_href, ""));
    let Some(resolved) = resolve_archive_relative(base_path, file_part) else {
        return (None, Some(0.0));
    };
    let key_path = resolved.to_ascii_lowercase();
    let page = path_to_page.get(&key_path).copied();
    let y_norm = if !frag.is_empty()
        && let Some(&bi) = anchor_to_block.get(&(key_path, frag.to_owned()))
        && let Some(blk) = blocks.get(bi)
    {
        Some(blk.anchor().norm_rect.y0)
    } else {
        Some(0.0)
    };
    (page, y_norm)
}

fn collect_nav_ol(
    ol: &XmlElement,
    nav_path: &str,
    path_to_page: &HashMap<String, usize>,
    anchor_to_block: &HashMap<(String, String), usize>,
    blocks: &[FlowBlock],
) -> Vec<OutlineItem> {
    let mut out = Vec::new();
    for li in ol.child_elements() {
        if li.tag != "li" {
            continue;
        }
        let a = li.child_elements().find(|c| c.tag == "a");
        let title = a
            .map(|el| clean_ws(&el.text_content()))
            .or_else(|| {
                li.child_elements()
                    .find(|c| c.tag == "span")
                    .map(|el| clean_ws(&el.text_content()))
            })
            .unwrap_or_default();
        let (page, y_norm) = a
            .and_then(|el| el.attr("href"))
            .map(|h| resolve_toc_target(nav_path, h, path_to_page, anchor_to_block, blocks))
            .unwrap_or((None, Some(0.0)));
        let children = li
            .child_elements()
            .find(|c| c.tag == "ol")
            .map(|sub| collect_nav_ol(sub, nav_path, path_to_page, anchor_to_block, blocks))
            .unwrap_or_default();
        if !title.is_empty() || !children.is_empty() {
            out.push(OutlineItem {
                title,
                page,
                y_norm,
                children,
            });
        }
    }
    out
}

fn parse_ncx_toc(
    ncx: &str,
    ncx_path: &str,
    path_to_page: &HashMap<String, usize>,
    anchor_to_block: &HashMap<(String, String), usize>,
    blocks: &[FlowBlock],
) -> Vec<OutlineItem> {
    let root = parse_xml(ncx);
    let Some(map) = root.find_first("navmap") else {
        return Vec::new();
    };
    collect_ncx_points(map, ncx_path, path_to_page, anchor_to_block, blocks)
}

fn collect_ncx_points(
    parent: &XmlElement,
    ncx_path: &str,
    path_to_page: &HashMap<String, usize>,
    anchor_to_block: &HashMap<(String, String), usize>,
    blocks: &[FlowBlock],
) -> Vec<OutlineItem> {
    let mut out = Vec::new();
    for pt in parent.child_elements() {
        if pt.tag != "navpoint" {
            continue;
        }
        let title = pt
            .find_first("text")
            .map(|t| clean_ws(&t.text_content()))
            .unwrap_or_default();
        let (page, y_norm) = pt
            .find_first("content")
            .and_then(|c| c.attr("src"))
            .map(|src| resolve_toc_target(ncx_path, src, path_to_page, anchor_to_block, blocks))
            .unwrap_or((None, Some(0.0)));
        let children = collect_ncx_points(pt, ncx_path, path_to_page, anchor_to_block, blocks);
        if !title.is_empty() || !children.is_empty() {
            out.push(OutlineItem {
                title,
                page,
                y_norm,
                children,
            });
        }
    }
    out
}

fn push_styled_run(
    runs: &mut Vec<FlowRun>,
    text: &str,
    style: InlineStyle,
    link: Option<FlowLinkTarget>,
) {
    if let Some(last) = runs.last_mut()
        && last.bold == style.bold
        && last.italic == style.italic
        && last.code == style.code
        && last.strike == style.strike
        && last.link == link
    {
        last.text.push_str(text);
        return;
    }
    runs.push(FlowRun {
        text: text.to_owned(),
        bold: style.bold,
        italic: style.italic,
        code: style.code,
        strike: style.strike,
        link,
        pdf_glyph_range: None,
    });
}

fn collapse_inline_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn clean_ws(s: &str) -> String {
    collapse_inline_ws(s).trim().to_owned()
}

fn trim_runs(mut runs: Vec<FlowRun>) -> Vec<FlowRun> {
    while let Some(first) = runs.first_mut() {
        let trimmed = first.text.trim_start();
        if trimmed.is_empty() {
            runs.remove(0);
        } else {
            if trimmed.len() != first.text.len() {
                first.text = trimmed.to_owned();
            }
            break;
        }
    }
    while let Some(last) = runs.last_mut() {
        let trimmed = last.text.trim_end();
        if trimmed.is_empty() {
            runs.pop();
        } else {
            if trimmed.len() != last.text.len() {
                last.text = trimmed.to_owned();
            }
            break;
        }
    }
    runs
}

/// Harvest EPUB3 `<aside epub:type="footnote">` / endnote elements and (in non-linear notes files)
/// classic EPUB2 `<p id="fn1">` / `<div id="note1">` elements so clicking footnote links previews cleanly.
fn collect_epub_footnotes(
    el: &XmlElement,
    chapter_path_lower: &str,
    from_non_linear: bool,
    out: &mut HashMap<String, String>,
) {
    if let Some(id) = el.attr("id").filter(|s| !s.is_empty()) {
        let epub_type = el.attr("type").unwrap_or("").to_ascii_lowercase();
        let role = el.attr("role").unwrap_or("").to_ascii_lowercase();
        let is_note_el = (from_non_linear
            && matches!(el.tag.as_str(), "p" | "div" | "li" | "aside" | "section"))
            || el.tag == "aside"
            || epub_type.contains("footnote")
            || epub_type.contains("rearnote")
            || epub_type.contains("note")
            || role.contains("footnote")
            || role.contains("endnote");
        if is_note_el {
            let txt = clean_ws(&el.text_content());
            if !txt.is_empty() && txt.chars().count() <= 1200 {
                out.insert(format!("{chapter_path_lower}#{id}"), txt);
            }
        }
    }
    for child in &el.children {
        if let XmlNode::Element(ce) = child {
            collect_epub_footnotes(ce, chapter_path_lower, from_non_linear, out);
        }
    }
}
