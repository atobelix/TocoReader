//! Pure-Rust lossless PDF page organizer: extract, delete, reorder, and merge pages across PDFs.
//!
//! Deep-copies each selected page dictionary (resolving inherited `/Resources`, `/MediaBox`,
//! `/CropBox`, and `/Rotate` from ancestor `/Pages` nodes) and all transitively referenced
//! indirect objects into a clean, standards-compliant PDF 1.5 output file with remapped object IDs,
//! while preserving document structure:
//! - `/Outlines` (Table of Contents, remapping page references & pruning deleted-page leaves)
//! - `/Names /Dests` and legacy `/Dests` (Named Destinations for internal cross-references)
//! - `/Info` document metadata (`/Title`, `/Author`, `/Subject`, `/Keywords`, `/Creator`, `/Producer`)
//! - Safe `/Catalog` display preferences (`/PageLayout`, `/PageMode`, `/ViewerPreferences`, `/Lang`, `/Metadata`)

use hayro::hayro_interpret::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Stream, String as PdfString,
};
use hayro::hayro_interpret::hayro_syntax::Pdf;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::path::Path;

/// A single page reference `(source_index, 0_based_page_index)` in the composed output PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageSpec {
    pub doc_idx: usize,
    pub page_idx: usize,
}

struct CopyCtx {
    next_obj_id: u32,
    obj_map: HashMap<(usize, ObjectIdentifier), u32>,
    queue: VecDeque<(usize, ObjectIdentifier, u32)>,
    /// All original page OIDs across every source PDF so deleted pages are never pulled in via BFS.
    all_source_page_oids: HashSet<(usize, ObjectIdentifier)>,
    /// Original `/Pages` tree container OIDs across source PDFs.
    all_source_pages_tree_oids: HashSet<(usize, ObjectIdentifier)>,
    /// Mapping of `(doc_idx, orig_page_oid) -> new_page_obj_id` for pages kept in `plan`.
    kept_page_map: HashMap<(usize, ObjectIdentifier), u32>,
    /// Mapping of `(doc_idx, orig_0based_page_idx) -> new_page_obj_id` for numeric dests.
    kept_page_idx_map: HashMap<(usize, usize), u32>,
}

impl CopyCtx {
    fn resolve_ref(&mut self, doc_idx: usize, oid: ObjectIdentifier) -> Option<u32> {
        if let Some(&new_page_id) = self.kept_page_map.get(&(doc_idx, oid)) {
            return Some(new_page_id);
        }
        if self.all_source_page_oids.contains(&(doc_idx, oid)) {
            // Target page was deleted — never revive it as a dangling orphan object
            return None;
        }
        if self.all_source_pages_tree_oids.contains(&(doc_idx, oid)) {
            return Some(2);
        }
        if let Some(&existing) = self.obj_map.get(&(doc_idx, oid)) {
            return Some(existing);
        }
        let id = self.next_obj_id;
        self.next_obj_id += 1;
        self.obj_map.insert((doc_idx, oid), id);
        self.queue.push_back((doc_idx, oid, id));
        Some(id)
    }
}

#[derive(Clone)]
enum RewrittenOutlineAction {
    None,
    DestArray(Vec<u8>),
    NamedDestString(Vec<u8>),
    NamedDestName(Vec<u8>),
    Uri(Vec<u8>),
}

struct SurvivingOutline {
    title_bytes: Vec<u8>,
    action: RewrittenOutlineAction,
    color_nums: Option<Vec<f64>>,
    flags: Option<i64>,
    initially_closed: bool,
    children: Vec<SurvivingOutline>,
}

/// Compose a lossless PDF from one or more source PDFs according to `plan`, preserving
/// `/Outlines`, `/Names /Dests`, `/Dests`, `/Info`, and catalog viewer preferences.
pub fn build_organized_pdf(
    sources: &[(&[u8], Option<&str>)],
    plan: &[PageSpec],
) -> Result<Vec<u8>, String> {
    if plan.is_empty() {
        return Err("At least 1 page is required to build a PDF".into());
    }
    let mut parsed: Vec<Pdf> = Vec::with_capacity(sources.len());
    for (idx, &(bytes, pw)) in sources.iter().enumerate() {
        let pdf = match pw {
            Some(p) if !p.is_empty() => Pdf::new_with_password(bytes.to_vec(), p),
            _ => Pdf::new(bytes.to_vec()),
        }
        .map_err(|e| format!("Failed to parse source PDF #{idx}: {e}"))?;
        parsed.push(pdf);
    }

    // Object 1 = /Catalog, Object 2 = root /Pages
    let mut ctx = CopyCtx {
        next_obj_id: 3,
        obj_map: HashMap::new(),
        queue: VecDeque::new(),
        all_source_page_oids: HashSet::new(),
        all_source_pages_tree_oids: HashSet::new(),
        kept_page_map: HashMap::new(),
        kept_page_idx_map: HashMap::new(),
    };

    // Index every source page OID and ancestor /Pages tree OID up front
    for (doc_idx, pdf) in parsed.iter().enumerate() {
        for page in pdf.pages().iter() {
            let raw = page.raw();
            if let Some(oid) = raw.obj_id() {
                ctx.all_source_page_oids.insert((doc_idx, oid));
            }
            let mut p_cursor = raw.get::<Dict<'_>>(b"Parent");
            let mut depth = 0usize;
            while let Some(pdict) = p_cursor {
                if depth > 16 {
                    break;
                }
                if let Some(poid) = pdict.obj_id() {
                    ctx.all_source_pages_tree_oids.insert((doc_idx, poid));
                }
                p_cursor = pdict.get::<Dict<'_>>(b"Parent");
                depth += 1;
            }
        }
    }

    // Pre-allocate new object IDs for every planned output page so cross-page links/outlines
    // resolve accurately even when referencing later pages in the plan.
    let mut output_page_ids: Vec<u32> = Vec::with_capacity(plan.len());
    for &spec in plan {
        let pdf = parsed
            .get(spec.doc_idx)
            .ok_or_else(|| format!("Invalid source PDF index {}", spec.doc_idx))?;
        let page = pdf
            .pages()
            .get(spec.page_idx)
            .ok_or_else(|| format!("Page index out of range: {}", spec.page_idx + 1))?;
        let page_obj_id = ctx.next_obj_id;
        ctx.next_obj_id += 1;
        output_page_ids.push(page_obj_id);

        if let Some(orig_oid) = page.raw().obj_id() {
            ctx.kept_page_map
                .entry((spec.doc_idx, orig_oid))
                .or_insert(page_obj_id);
        }
        ctx.kept_page_idx_map
            .entry((spec.doc_idx, spec.page_idx))
            .or_insert(page_obj_id);
    }

    let mut emitted_objects: Vec<(u32, Vec<u8>)> = Vec::new();

    // 1) Serialize each planned page dictionary with /Parent -> 2 0 R and resolved inherited props
    for (&spec, &page_obj_id) in plan.iter().zip(output_page_ids.iter()) {
        let pdf = &parsed[spec.doc_idx];
        let page = &pdf.pages()[spec.page_idx];
        let raw_dict = page.raw();
        let mut body = Vec::with_capacity(256);
        body.extend_from_slice(b"<< /Type /Page /Parent 2 0 R");

        let mut has_media_box = false;
        let mut has_resources = false;
        let mut has_crop_box = false;
        let mut has_rotate = false;

        for (k, v) in raw_dict.entries() {
            let kb = k.as_ref();
            if kb == b"Type" || kb == b"Parent" || kb == b"StructParents" || kb == b"B" {
                continue;
            }
            if kb == b"MediaBox" {
                has_media_box = true;
            } else if kb == b"Resources" {
                has_resources = true;
            } else if kb == b"CropBox" {
                has_crop_box = true;
            } else if kb == b"Rotate" {
                has_rotate = true;
            }
            body.push(b' ');
            write_pdf_name(&mut body, kb);
            body.push(b' ');
            write_maybe_ref(&mut body, v, spec.doc_idx, &mut ctx, 0);
        }

        // Resolve inheritable attributes from ancestor /Pages nodes if missing on the leaf page
        let mut parent_cursor = raw_dict.get::<Dict<'_>>(b"Parent");
        let mut depth = 0usize;
        while let Some(pdict) = parent_cursor {
            if depth > 16 || (has_media_box && has_resources && has_crop_box && has_rotate) {
                break;
            }
            for (k, v) in pdict.entries() {
                let kb = k.as_ref();
                let need = (kb == b"MediaBox" && !has_media_box)
                    || (kb == b"Resources" && !has_resources)
                    || (kb == b"CropBox" && !has_crop_box)
                    || (kb == b"Rotate" && !has_rotate);
                if need {
                    if kb == b"MediaBox" {
                        has_media_box = true;
                    } else if kb == b"Resources" {
                        has_resources = true;
                    } else if kb == b"CropBox" {
                        has_crop_box = true;
                    } else if kb == b"Rotate" {
                        has_rotate = true;
                    }
                    body.push(b' ');
                    write_pdf_name(&mut body, kb);
                    body.push(b' ');
                    write_maybe_ref(&mut body, v, spec.doc_idx, &mut ctx, 0);
                }
            }
            parent_cursor = pdict.get::<Dict<'_>>(b"Parent");
            depth += 1;
        }

        if !has_media_box {
            let (pw, ph) = page.render_dimensions();
            let _ = write!(
                ByteBuf(&mut body),
                " /MediaBox [0 0 {:.2} {:.2}]",
                pw.max(1.0),
                ph.max(1.0)
            );
        }
        if !has_resources {
            body.extend_from_slice(b" /Resources << >>");
        }
        body.extend_from_slice(b" >>");
        emitted_objects.push((page_obj_id, body));
    }

    // 2) Preserve Named Destinations (/Dests and /Names -> /Dests) across participating source PDFs
    let mut participating_docs: Vec<usize> = Vec::new();
    for &spec in plan {
        if !participating_docs.contains(&spec.doc_idx) {
            participating_docs.push(spec.doc_idx);
        }
    }

    let mut surviving_catalog_dests: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    let mut surviving_name_tree_dests: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();

    for &doc_idx in &participating_docs {
        let pdf = &parsed[doc_idx];
        let xref = pdf.xref();
        let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id()) else {
            continue;
        };
        if let Some(dests_dict) = catalog.get::<Dict<'_>>(b"Dests") {
            for (k, _) in dests_dict.entries() {
                let key = k.as_ref().to_vec();
                if surviving_catalog_dests.contains_key(&key) {
                    continue;
                }
                let rewritten = if let Some(arr) = dests_dict.get::<Array<'_>>(k.as_ref()) {
                    rewrite_dest_array(&arr, doc_idx, &ctx)
                } else if let Some(d) = dests_dict.get::<Dict<'_>>(k.as_ref())
                    && let Some(arr) = d.get::<Array<'_>>(b"D")
                {
                    rewrite_dest_array(&arr, doc_idx, &ctx)
                } else {
                    None
                };
                if let Some(arr_bytes) = rewritten {
                    surviving_catalog_dests.insert(key, arr_bytes);
                }
            }
        }
        if let Some(names) = catalog.get::<Dict<'_>>(b"Names")
            && let Some(dests_tree) = names.get::<Dict<'_>>(b"Dests")
        {
            collect_rewritten_name_tree_dests(
                &dests_tree,
                doc_idx,
                &ctx,
                &mut surviving_name_tree_dests,
                0,
            );
        }
    }

    // 3) Preserve Outlines (/Outlines) from participating docs, remapping targets & pruning deleted leaves
    let mut surviving_outlines: Vec<SurvivingOutline> = Vec::new();
    for &doc_idx in &participating_docs {
        let pdf = &parsed[doc_idx];
        let xref = pdf.xref();
        if let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id())
            && let Some(outlines_root) = catalog.get::<Dict<'_>>(b"Outlines")
            && let Some(first) = outlines_root.get::<Dict<'_>>(b"First")
        {
            let mut visited = HashSet::new();
            let items = collect_surviving_outlines(
                first,
                doc_idx,
                &ctx,
                &surviving_catalog_dests,
                &surviving_name_tree_dests,
                &mut visited,
                0,
            );
            surviving_outlines.extend(items);
        }
    }

    // Emit /Dests dict object if non-empty
    let dests_obj_id: Option<u32> = if !surviving_catalog_dests.is_empty() {
        let id = ctx.next_obj_id;
        ctx.next_obj_id += 1;
        let mut body = Vec::with_capacity(surviving_catalog_dests.len() * 32);
        body.extend_from_slice(b"<<");
        for (k, dest_arr) in &surviving_catalog_dests {
            body.push(b' ');
            write_pdf_name(&mut body, k);
            body.push(b' ');
            body.extend_from_slice(dest_arr);
        }
        body.extend_from_slice(b" >>");
        emitted_objects.push((id, body));
        Some(id)
    } else {
        None
    };

    // Emit /Names -> /Dests name tree object if non-empty
    let names_obj_id: Option<u32> = if !surviving_name_tree_dests.is_empty() {
        let tree_id = ctx.next_obj_id;
        let names_id = ctx.next_obj_id + 1;
        ctx.next_obj_id += 2;
        let mut tree_body = Vec::with_capacity(surviving_name_tree_dests.len() * 40);
        tree_body.extend_from_slice(b"<< /Names [");
        for (idx, (k, dest_arr)) in surviving_name_tree_dests.iter().enumerate() {
            if idx > 0 {
                tree_body.push(b' ');
            }
            write_pdf_hex_string(&mut tree_body, k);
            tree_body.push(b' ');
            tree_body.extend_from_slice(dest_arr);
        }
        tree_body.extend_from_slice(b"] >>");
        emitted_objects.push((tree_id, tree_body));
        emitted_objects.push((names_id, format!("<< /Dests {tree_id} 0 R >>").into_bytes()));
        Some(names_id)
    } else {
        None
    };

    // Emit /Outlines object tree if non-empty
    let outlines_obj_id: Option<u32> = if !surviving_outlines.is_empty() {
        let root_id = ctx.next_obj_id;
        ctx.next_obj_id += 1;
        let (first_id, last_id, visible_count) = emit_outline_siblings(
            &surviving_outlines,
            root_id,
            &mut ctx.next_obj_id,
            &mut emitted_objects,
        );
        let root_body = format!(
            "<< /Type /Outlines /First {first_id} 0 R /Last {last_id} 0 R /Count {visible_count} >>"
        )
        .into_bytes();
        emitted_objects.push((root_id, root_body));
        Some(root_id)
    } else {
        None
    };

    // 4) Build Catalog (object 1), preserving safe viewer preferences from primary source 0
    let mut catalog = Vec::with_capacity(256);
    catalog.extend_from_slice(b"<< /Type /Catalog /Pages 2 0 R");
    if let Some(oid) = outlines_obj_id {
        let _ = write!(ByteBuf(&mut catalog), " /Outlines {oid} 0 R");
    }
    if let Some(nid) = names_obj_id {
        let _ = write!(ByteBuf(&mut catalog), " /Names {nid} 0 R");
    }
    if let Some(did) = dests_obj_id {
        let _ = write!(ByteBuf(&mut catalog), " /Dests {did} 0 R");
    }
    if let Some(src0) = parsed.first()
        && let Some(orig_cat) = src0.xref().get::<Dict<'_>>(src0.xref().root_id())
    {
        for &key_bytes in &[
            b"PageLayout".as_slice(),
            b"PageMode".as_slice(),
            b"ViewerPreferences".as_slice(),
            b"Lang".as_slice(),
            b"Metadata".as_slice(),
        ] {
            for (k, v) in orig_cat.entries() {
                if k.as_ref() == key_bytes {
                    catalog.push(b' ');
                    write_pdf_name(&mut catalog, key_bytes);
                    catalog.push(b' ');
                    write_maybe_ref(&mut catalog, v, 0, &mut ctx, 0);
                    break;
                }
            }
        }
    }
    catalog.extend_from_slice(b" >>");

    // 5) Preserve Document /Info dictionary from primary source 0 (decrypted via hayro metadata)
    let info_obj_id: Option<u32> = parsed.first().and_then(|src0| {
        let m = src0.metadata();
        let mut fields: Vec<(&[u8], &[u8])> = Vec::new();
        if let Some(ref v) = m.title {
            fields.push((b"Title", v));
        }
        if let Some(ref v) = m.author {
            fields.push((b"Author", v));
        }
        if let Some(ref v) = m.subject {
            fields.push((b"Subject", v));
        }
        if let Some(ref v) = m.keywords {
            fields.push((b"Keywords", v));
        }
        if let Some(ref v) = m.creator {
            fields.push((b"Creator", v));
        }
        if let Some(ref v) = m.producer {
            fields.push((b"Producer", v));
        }
        if fields.is_empty() {
            return None;
        }
        let id = ctx.next_obj_id;
        ctx.next_obj_id += 1;
        let mut body = Vec::with_capacity(192);
        body.extend_from_slice(b"<<");
        for (k, v) in fields {
            body.push(b' ');
            write_pdf_name(&mut body, k);
            body.push(b' ');
            write_pdf_hex_string(&mut body, v);
        }
        body.extend_from_slice(b" >>");
        emitted_objects.push((id, body));
        Some(id)
    });

    // 6) BFS copy all transitively referenced indirect objects from source PDFs
    while let Some((doc_idx, orig_oid, new_id)) = ctx.queue.pop_front() {
        let pdf = &parsed[doc_idx];
        let Some(obj) = pdf.xref().get::<Object<'_>>(orig_oid) else {
            emitted_objects.push((new_id, b"null".to_vec()));
            continue;
        };
        let mut body = Vec::new();
        write_object(&mut body, obj, doc_idx, &mut ctx, 0);
        emitted_objects.push((new_id, body));
    }

    // 7) Emit Catalog (1) and root Pages (2)
    let mut kids_str = String::new();
    for &pid in &output_page_ids {
        let _ = write!(kids_str, "{pid} 0 R ");
    }
    let pages_dict = format!(
        "<< /Type /Pages /Count {} /Kids [{}] >>",
        output_page_ids.len(),
        kids_str.trim_end()
    )
    .into_bytes();

    emitted_objects.push((1, catalog));
    emitted_objects.push((2, pages_dict));
    emitted_objects.sort_by_key(|(id, _)| *id);

    // 8) Serialize clean PDF 1.5 file with exact classic xref table
    let mut out: Vec<u8> = Vec::with_capacity(65_536);
    out.extend_from_slice(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n");

    let max_id = emitted_objects.last().map(|(id, _)| *id).unwrap_or(2);
    let mut offsets = vec![0usize; (max_id + 1) as usize];

    for (id, body) in emitted_objects {
        offsets[id as usize] = out.len();
        let _ = writeln!(ByteBuf(&mut out), "{id} 0 obj");
        out.extend_from_slice(&body);
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = out.len();
    let _ = writeln!(ByteBuf(&mut out), "xref\n0 {}", max_id + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &off in &offsets[1..] {
        if off == 0 {
            out.extend_from_slice(b"0000000000 65535 f \n");
        } else {
            let _ = writeln!(ByteBuf(&mut out), "{off:010} 00000 n ");
        }
    }
    let info_entry = info_obj_id
        .map(|id| format!(" /Info {id} 0 R"))
        .unwrap_or_default();
    let _ = write!(
        ByteBuf(&mut out),
        "trailer\n<< /Size {} /Root 1 0 R{info_entry} >>\nstartxref\n{xref_offset}\n%%EOF\n",
        max_id + 1
    );

    Ok(out)
}

fn rewrite_dest_array(arr: &Array<'_>, doc_idx: usize, ctx: &CopyCtx) -> Option<Vec<u8>> {
    let items: Vec<MaybeRef<Object<'_>>> = arr.raw_iter().collect();
    let first = items.first()?;
    let new_page_id = match first {
        MaybeRef::Ref(r) => ctx.kept_page_map.get(&(doc_idx, (*r).into())).copied()?,
        MaybeRef::NotRef(Object::Number(n)) => {
            let pg = n.as_i64().max(0) as usize;
            ctx.kept_page_idx_map.get(&(doc_idx, pg)).copied()?
        }
        _ => return None,
    };

    let mut out = Vec::with_capacity(48);
    let _ = write!(ByteBuf(&mut out), "[{new_page_id} 0 R");
    for item in &items[1..] {
        out.push(b' ');
        match item {
            MaybeRef::NotRef(Object::Null(_)) => out.extend_from_slice(b"null"),
            MaybeRef::NotRef(Object::Name(n)) => write_pdf_name(&mut out, n.as_ref()),
            MaybeRef::NotRef(Object::Number(n)) => write_pdf_number(&mut out, n.as_f64()),
            MaybeRef::NotRef(Object::Boolean(b)) => {
                out.extend_from_slice(if *b { b"true" } else { b"false" });
            }
            _ => out.extend_from_slice(b"null"),
        }
    }
    out.push(b']');
    Some(out)
}

fn collect_rewritten_name_tree_dests(
    node: &Dict<'_>,
    doc_idx: usize,
    ctx: &CopyCtx,
    out: &mut BTreeMap<Vec<u8>, Vec<u8>>,
    depth: usize,
) {
    if depth > 32 || out.len() >= 65_536 {
        return;
    }
    if let Some(names_arr) = node.get::<Array<'_>>(b"Names") {
        let mut iter = names_arr.iter::<Object<'_>>();
        while let (Some(k_obj), Some(v_obj)) = (iter.next(), iter.next()) {
            let key = match k_obj {
                Object::String(s) => s.as_bytes().to_vec(),
                Object::Name(n) => n.as_ref().to_vec(),
                _ => continue,
            };
            if out.contains_key(&key) {
                continue;
            }
            let dest_opt = match v_obj {
                Object::Array(arr) => rewrite_dest_array(&arr, doc_idx, ctx),
                Object::Dict(d) => d
                    .get::<Array<'_>>(b"D")
                    .and_then(|arr| rewrite_dest_array(&arr, doc_idx, ctx)),
                _ => None,
            };
            if let Some(arr_bytes) = dest_opt {
                out.insert(key, arr_bytes);
            }
        }
    }
    if let Some(kids) = node.get::<Array<'_>>(b"Kids") {
        for kid in kids.iter::<Dict<'_>>() {
            collect_rewritten_name_tree_dests(&kid, doc_idx, ctx, out, depth + 1);
        }
    }
}

fn resolve_outline_action(
    dict: &Dict<'_>,
    doc_idx: usize,
    ctx: &CopyCtx,
    catalog_dests: &BTreeMap<Vec<u8>, Vec<u8>>,
    name_tree_dests: &BTreeMap<Vec<u8>, Vec<u8>>,
) -> (RewrittenOutlineAction, bool) {
    // Returns `(action, had_target_that_was_deleted)`
    let check_dest_key = |d: &Dict<'_>, key: &[u8]| -> Option<(RewrittenOutlineAction, bool)> {
        if let Some(arr) = d.get::<Array<'_>>(key) {
            return match rewrite_dest_array(&arr, doc_idx, ctx) {
                Some(bytes) => Some((RewrittenOutlineAction::DestArray(bytes), false)),
                None => Some((RewrittenOutlineAction::None, true)),
            };
        }
        if let Some(s) = d.get::<PdfString<'_>>(key) {
            let raw = s.as_bytes().to_vec();
            if name_tree_dests.contains_key(&raw) {
                return Some((RewrittenOutlineAction::NamedDestString(raw), false));
            }
            if catalog_dests.contains_key(&raw) {
                return Some((RewrittenOutlineAction::NamedDestName(raw), false));
            }
            return Some((RewrittenOutlineAction::None, true));
        }
        if let Some(n) = d.get::<Name<'_>>(key) {
            let raw = n.as_ref().to_vec();
            if catalog_dests.contains_key(&raw) {
                return Some((RewrittenOutlineAction::NamedDestName(raw), false));
            }
            if name_tree_dests.contains_key(&raw) {
                return Some((RewrittenOutlineAction::NamedDestString(raw), false));
            }
            return Some((RewrittenOutlineAction::None, true));
        }
        None
    };

    if let Some(res) = check_dest_key(dict, b"Dest") {
        return res;
    }
    if let Some(action) = dict.get::<Dict<'_>>(b"A")
        && let Some(s) = action.get::<Name<'_>>(b"S")
    {
        match s.as_ref() {
            b"GoTo" => {
                if let Some(res) = check_dest_key(&action, b"D") {
                    return res;
                }
            }
            b"URI" => {
                if let Some(uri) = action.get::<PdfString<'_>>(b"URI") {
                    return (RewrittenOutlineAction::Uri(uri.as_bytes().to_vec()), false);
                }
            }
            _ => {}
        }
    }
    (RewrittenOutlineAction::None, false)
}

fn collect_surviving_outlines<'a>(
    first: Dict<'a>,
    doc_idx: usize,
    ctx: &CopyCtx,
    catalog_dests: &BTreeMap<Vec<u8>, Vec<u8>>,
    name_tree_dests: &BTreeMap<Vec<u8>, Vec<u8>>,
    visited: &mut HashSet<ObjectIdentifier>,
    depth: usize,
) -> Vec<SurvivingOutline> {
    if depth > 32 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cursor = Some(first);
    while let Some(dict) = cursor {
        if let Some(oid) = dict.obj_id()
            && !visited.insert(oid)
        {
            break;
        }
        let title_bytes = dict
            .get::<PdfString<'_>>(b"Title")
            .map(|s| s.as_bytes().to_vec())
            .unwrap_or_default();
        let (action, deleted_target) =
            resolve_outline_action(&dict, doc_idx, ctx, catalog_dests, name_tree_dests);
        let children = dict
            .get::<Dict<'_>>(b"First")
            .map(|child| {
                collect_surviving_outlines(
                    child,
                    doc_idx,
                    ctx,
                    catalog_dests,
                    name_tree_dests,
                    visited,
                    depth + 1,
                )
            })
            .unwrap_or_default();

        // Prune leaf items whose target page was deleted; retain parent headings if children survived
        if !deleted_target || !children.is_empty() {
            let color_nums = dict
                .get::<Array<'_>>(b"C")
                .map(|a| a.iter::<f64>().collect::<Vec<_>>())
                .filter(|v| v.len() == 3);
            let flags = dict.get::<i64>(b"F").filter(|&f| f != 0);
            let initially_closed = dict.get::<i64>(b"Count").is_some_and(|c| c < 0);
            out.push(SurvivingOutline {
                title_bytes,
                action,
                color_nums,
                flags,
                initially_closed,
                children,
            });
        }
        cursor = dict.get::<Dict<'_>>(b"Next");
    }
    out
}

/// Emit a sibling list of outlines and return `(first_id, last_id, visible_descendant_count)`.
fn emit_outline_siblings(
    nodes: &[SurvivingOutline],
    parent_id: u32,
    next_obj_id: &mut u32,
    emitted: &mut Vec<(u32, Vec<u8>)>,
) -> (u32, u32, usize) {
    let ids: Vec<u32> = nodes
        .iter()
        .map(|_| {
            let id = *next_obj_id;
            *next_obj_id += 1;
            id
        })
        .collect();

    let mut visible_total = nodes.len();
    for (idx, node) in nodes.iter().enumerate() {
        let my_id = ids[idx];
        let mut body = Vec::with_capacity(128);
        body.extend_from_slice(b"<< /Title ");
        write_pdf_hex_string(&mut body, &node.title_bytes);
        let _ = write!(ByteBuf(&mut body), " /Parent {parent_id} 0 R");
        if idx > 0 {
            let _ = write!(ByteBuf(&mut body), " /Prev {} 0 R", ids[idx - 1]);
        }
        if idx + 1 < ids.len() {
            let _ = write!(ByteBuf(&mut body), " /Next {} 0 R", ids[idx + 1]);
        }
        match &node.action {
            RewrittenOutlineAction::None => {}
            RewrittenOutlineAction::DestArray(arr) => {
                body.extend_from_slice(b" /Dest ");
                body.extend_from_slice(arr);
            }
            RewrittenOutlineAction::NamedDestString(raw) => {
                body.extend_from_slice(b" /A << /S /GoTo /D ");
                write_pdf_hex_string(&mut body, raw);
                body.extend_from_slice(b" >>");
            }
            RewrittenOutlineAction::NamedDestName(raw) => {
                body.extend_from_slice(b" /Dest ");
                write_pdf_name(&mut body, raw);
            }
            RewrittenOutlineAction::Uri(raw) => {
                body.extend_from_slice(b" /A << /S /URI /URI ");
                write_pdf_hex_string(&mut body, raw);
                body.extend_from_slice(b" >>");
            }
        }
        if let Some(ref c) = node.color_nums {
            body.extend_from_slice(b" /C [");
            for (ci, &v) in c.iter().enumerate() {
                if ci > 0 {
                    body.push(b' ');
                }
                write_pdf_number(&mut body, v);
            }
            body.push(b']');
        }
        if let Some(f) = node.flags {
            let _ = write!(ByteBuf(&mut body), " /F {f}");
        }
        if !node.children.is_empty() {
            let (c_first, c_last, c_vis) =
                emit_outline_siblings(&node.children, my_id, next_obj_id, emitted);
            let signed_count: isize = if node.initially_closed {
                -(c_vis as isize)
            } else {
                visible_total += c_vis;
                c_vis as isize
            };
            let _ = write!(
                ByteBuf(&mut body),
                " /First {c_first} 0 R /Last {c_last} 0 R /Count {signed_count}"
            );
        }
        body.extend_from_slice(b" >>");
        emitted.push((my_id, body));
    }

    (*ids.first().unwrap(), *ids.last().unwrap(), visible_total)
}

/// Atomic file writer with sibling backup rollback for in-place page organization.
pub fn write_pdf_bytes_atomic(dst_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let pid = std::process::id();
    let tmp_path = dst_path.with_extension(format!("tocoreader_org_tmp_{pid}"));
    let bak_path = dst_path.with_extension(format!("tocoreader_org_bak_{pid}"));
    std::fs::write(&tmp_path, bytes).map_err(|e| format!("Failed to write temp PDF: {e}"))?;

    if dst_path.exists() {
        if std::fs::rename(dst_path, &bak_path).is_err() {
            if let Err(e) = std::fs::copy(&tmp_path, dst_path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!("File is locked by another process ({e})"));
            }
            let _ = std::fs::remove_file(&tmp_path);
            return Ok(());
        }
        if let Err(e) = std::fs::rename(&tmp_path, dst_path) {
            let _ = std::fs::rename(&bak_path, dst_path);
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("Failed to replace PDF (rolled back): {e}"));
        }
        let _ = std::fs::remove_file(&bak_path);
    } else if let Err(e) = std::fs::rename(&tmp_path, dst_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed to save PDF: {e}"));
    }
    Ok(())
}

struct ByteBuf<'a>(&'a mut Vec<u8>);
impl std::fmt::Write for ByteBuf<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

fn write_pdf_number(out: &mut Vec<u8>, v: f64) {
    if v.fract().abs() < 1e-9 && v.abs() < 9e15 {
        let _ = write!(ByteBuf(out), "{}", v as i64);
    } else {
        let _ = write!(ByteBuf(out), "{v}");
    }
}

fn write_pdf_name(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(b'/');
    for &b in bytes {
        let regular = (0x21..=0x7E).contains(&b)
            && !matches!(
                b,
                b'#' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
            );
        if regular {
            out.push(b);
        } else {
            let _ = write!(ByteBuf(out), "#{b:02X}");
        }
    }
}

fn write_pdf_hex_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(b'<');
    for &b in bytes {
        let _ = write!(ByteBuf(out), "{b:02X}");
    }
    out.push(b'>');
}

fn write_maybe_ref(
    out: &mut Vec<u8>,
    val: MaybeRef<Object<'_>>,
    doc_idx: usize,
    ctx: &mut CopyCtx,
    depth: usize,
) {
    match val {
        MaybeRef::Ref(r) => match ctx.resolve_ref(doc_idx, r.into()) {
            Some(new_id) => {
                let _ = write!(ByteBuf(out), "{new_id} 0 R");
            }
            None => out.extend_from_slice(b"null"),
        },
        MaybeRef::NotRef(obj) => {
            write_object(out, obj, doc_idx, ctx, depth);
        }
    }
}

fn write_object(
    out: &mut Vec<u8>,
    obj: Object<'_>,
    doc_idx: usize,
    ctx: &mut CopyCtx,
    depth: usize,
) {
    if depth > 40 {
        out.extend_from_slice(b"null");
        return;
    }
    match obj {
        Object::Null(_) => out.extend_from_slice(b"null"),
        Object::Boolean(b) => out.extend_from_slice(if b { b"true" } else { b"false" }),
        Object::Number(n) => write_pdf_number(out, n.as_f64()),
        Object::String(s) => write_pdf_hex_string(out, s.as_bytes()),
        Object::Name(n) => write_pdf_name(out, n.as_ref()),
        Object::Array(arr) => write_array(out, arr, doc_idx, ctx, depth + 1),
        Object::Dict(dict) => write_dict(out, &dict, None, doc_idx, ctx, depth + 1),
        Object::Stream(stream) => write_stream(out, &stream, doc_idx, ctx, depth + 1),
    }
}

fn write_array(
    out: &mut Vec<u8>,
    arr: Array<'_>,
    doc_idx: usize,
    ctx: &mut CopyCtx,
    depth: usize,
) {
    out.push(b'[');
    for (idx, item) in arr.raw_iter().enumerate() {
        if idx > 0 {
            out.push(b' ');
        }
        write_maybe_ref(out, item, doc_idx, ctx, depth);
    }
    out.push(b']');
}

fn write_dict(
    out: &mut Vec<u8>,
    dict: &Dict<'_>,
    override_length: Option<usize>,
    doc_idx: usize,
    ctx: &mut CopyCtx,
    depth: usize,
) {
    out.extend_from_slice(b"<<");
    for (k, v) in dict.entries() {
        let kb = k.as_ref();
        if override_length.is_some() && kb == b"Length" {
            continue;
        }
        // Avoid dragging original /Pages parent trees into child objects (form/outline /Parent is safe if non-Pages)
        if kb == b"Parent" {
            if let MaybeRef::Ref(r) = v {
                let oid: ObjectIdentifier = r.into();
                if ctx.all_source_pages_tree_oids.contains(&(doc_idx, oid))
                    || ctx.all_source_page_oids.contains(&(doc_idx, oid))
                {
                    continue;
                }
            } else {
                continue;
            }
        }
        out.push(b' ');
        write_pdf_name(out, kb);
        out.push(b' ');
        write_maybe_ref(out, v, doc_idx, ctx, depth);
    }
    if let Some(len) = override_length {
        let _ = write!(ByteBuf(out), " /Length {len}");
    }
    out.extend_from_slice(b" >>");
}

fn write_stream(
    out: &mut Vec<u8>,
    stream: &Stream<'_>,
    doc_idx: usize,
    ctx: &mut CopyCtx,
    depth: usize,
) {
    let raw = stream.raw_data();
    write_dict(out, stream.dict(), Some(raw.len()), doc_idx, ctx, depth);
    out.extend_from_slice(b"\nstream\n");
    out.extend_from_slice(&raw);
    out.extend_from_slice(b"\nendstream");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_engine::{parse_outlines, LinkIndex};
    use crate::sample_pdf::build_demo_pdf;

    #[test]
    fn extract_delete_reorder_and_merge_preserve_outlines_dests_and_info() {
        let demo = build_demo_pdf(); // 3-page PDF with 3 outlines

        // 1) Reorder & delete page 1 (keep page 2 then page 0)
        let plan_reordered = vec![
            PageSpec {
                doc_idx: 0,
                page_idx: 2,
            },
            PageSpec {
                doc_idx: 0,
                page_idx: 0,
            },
        ];
        let out_2p =
            build_organized_pdf(&[(&demo, None)], &plan_reordered).expect("extract+reorder");
        let parsed_2p = Pdf::new(out_2p.clone()).expect("valid 2-page PDF");
        assert_eq!(parsed_2p.pages().len(), 2);

        // Surviving outlines must point to remapped page indices (orig p2 -> new 0, orig p0 -> new 1)
        let outlines_2p = parse_outlines(&parsed_2p);
        assert_eq!(outlines_2p.len(), 2, "deleted page 1 outline must be pruned");
        assert_eq!(outlines_2p[0].page, Some(1));
        assert_eq!(outlines_2p[1].page, Some(0));

        // 2) Merge 2-page PDF + 3-page PDF -> 5 pages total, preserving outlines from both
        let mut merge_plan = Vec::new();
        for p in 0..2 {
            merge_plan.push(PageSpec {
                doc_idx: 0,
                page_idx: p,
            });
        }
        for p in 0..3 {
            merge_plan.push(PageSpec {
                doc_idx: 1,
                page_idx: p,
            });
        }
        let merged = build_organized_pdf(&[(&out_2p, None), (&demo, None)], &merge_plan)
            .expect("merge 2 + 3 pages");
        let parsed_5p = Pdf::new(merged).expect("valid 5-page merged PDF");
        assert_eq!(parsed_5p.pages().len(), 5);
        let outlines_5p = parse_outlines(&parsed_5p);
        assert_eq!(outlines_5p.len(), 5);

        // 3) Verify /Info and /Names /Dests survive page deletion & reordering
        let mut rich_pdf = Vec::new();
        let mut offsets = vec![0usize];
        rich_pdf.extend_from_slice(b"%PDF-1.5\n");
        let objs: &[&[u8]] = &[
            b"<< /Type /Catalog /Pages 2 0 R /Names 5 0 R /Outlines 7 0 R >>",
            b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> >>",
            b"<< /Dests 6 0 R >>",
            b"<< /Names [(d1) [3 0 R /XYZ 0 700 null] (d2) [4 0 R /XYZ 0 500 null]] >>",
            b"<< /Type /Outlines /First 8 0 R /Last 9 0 R /Count 2 >>",
            b"<< /Title (Page One) /Parent 7 0 R /Next 9 0 R /A << /S /GoTo /D (d1) >> >>",
            b"<< /Title (Page Two) /Parent 7 0 R /Prev 8 0 R /A << /S /GoTo /D (d2) >> >>",
            b"<< /Title (Paper Title) /Author (Ada) >>",
        ];
        for (i, body) in objs.iter().enumerate() {
            offsets.push(rich_pdf.len());
            rich_pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            rich_pdf.extend_from_slice(body);
            rich_pdf.extend_from_slice(b"\nendobj\n");
        }
        let xref_off = rich_pdf.len();
        rich_pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes(),
        );
        for &off in &offsets[1..] {
            rich_pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        rich_pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info 10 0 R >>\nstartxref\n{xref_off}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );

        // Delete page 0, keep only page 1 -> page 1 becomes new page 0!
        let kept_only_p2 = build_organized_pdf(
            &[(&rich_pdf, None)],
            &[PageSpec {
                doc_idx: 0,
                page_idx: 1,
            }],
        )
        .expect("delete page 0");
        let parsed = Pdf::new(kept_only_p2).expect("valid trimmed PDF");
        assert_eq!(parsed.pages().len(), 1);
        assert_eq!(parsed.metadata().title.as_deref(), Some(b"Paper Title".as_slice()));
        assert_eq!(parsed.metadata().author.as_deref(), Some(b"Ada".as_slice()));
        let idx = LinkIndex::build(&parsed);
        let kept_outlines = crate::pdf_engine::parse_outlines_with_index(&parsed, &idx);
        assert_eq!(kept_outlines.len(), 1);
        assert_eq!(kept_outlines[0].title, "Page Two");
        assert_eq!(kept_outlines[0].page, Some(0));
    }
}
