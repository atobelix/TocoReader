//! Standards-compliant incremental PDF annotation exporter.
//!
//! Supports:
//! - Classic PDF 1.4 `xref` tables AND PDF 1.5+ compressed Cross-Reference Streams (`/Type /XRef`, `/FlateDecode`)
//! - Page dictionaries stored inside compressed Object Streams (`/ObjStm`)
//! - Encrypted PDFs (`/Encrypt` Standard Security Handler V=1/2/4 RC4, V=4 AES-128-CBC, V=5 AES-256-CBC)
//! - Clean roundtrip of edited & deleted native PDF annotations (preserving `/Link`, `/Widget`, etc.)

use crate::annotations::{AnnoColor, Annotation, AnnotationKind, NormRect};
use crate::pdf_crypto::PdfStringEncryptor;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use hayro::hayro_interpret::hayro_syntax::object::{Array, MaybeRef, ObjectIdentifier};
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::TransformExt;
use hayro::kurbo::Point;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

pub struct ExportBytesResult {
    pub bytes: Vec<u8>,
    /// Mapping of `(annotation_id, (new_pdf_obj_num, gen_num))` for every exported annotation.
    pub assigned_native_objs: Vec<(u64, (u32, u16))>,
}

/// Export a standard PDF file containing all TocoReader annotations appended cleanly via an
/// incremental update (preserves original document streams & fidelity 100%, viewable in
/// Adobe Acrobat, Edge, Chrome, Foxit, Preview, etc.).
pub fn export_annotated_pdf(
    src_pdf_path: &Path,
    dst_pdf_path: &Path,
    annotations: &[Annotation],
    dismissed_native_objs: &[(u32, u16)],
    password: Option<&str>,
) -> Result<(), String> {
    let same_file = std::fs::canonicalize(src_pdf_path).ok()
        == std::fs::canonicalize(dst_pdf_path).ok()
        && src_pdf_path.exists()
        && dst_pdf_path.exists();
    if same_file {
        return Err("Save to a new filename instead of overwriting the currently open PDF".into());
    }
    let orig_bytes = std::fs::read(src_pdf_path).map_err(|e| {
        crate::logger::log_error("pdf_export", &format!("Read failed '{}': {e}", src_pdf_path.display()));
        format!("Failed to read source PDF: {e}")
    })?;
    let res =
        build_annotated_pdf_with_map(&orig_bytes, annotations, dismissed_native_objs, password).map_err(|e| {
            crate::logger::log_error("pdf_export", &format!("Build failed '{}': {e}", src_pdf_path.display()));
            e
        })?;
    // Atomic write via sibling temporary file so partial writes never corrupt the destination PDF.
    let tmp_path = dst_pdf_path.with_extension(format!("tocoreader_tmp_{}", std::process::id()));
    std::fs::write(&tmp_path, res.bytes).map_err(|e| format!("Failed to write exported PDF: {e}"))?;
    if std::fs::rename(&tmp_path, dst_pdf_path).is_err() {
        let _ = std::fs::remove_file(dst_pdf_path);
        std::fs::rename(&tmp_path, dst_pdf_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            format!("Failed to save exported PDF: {e}")
        })?;
    }
    Ok(())
}

/// Safely embed annotations directly into the original PDF via incremental update + atomic swap
/// (with automatic rollback backup on Windows). Caller MUST first call `engine.close_doc_sync(doc_id)`
/// so OS memory-mapping handles are released cleanly before swap.
/// Returns the `(annotation_id, (new_obj_num, gen_num))` mapping so the caller can backfill
/// `native_obj` on each annotation and avoid duplicate imports on reload.
pub fn write_annotations_in_place(
    pdf_path: &Path,
    annotations: &[Annotation],
    dismissed_native_objs: &[(u32, u16)],
    password: Option<&str>,
) -> Result<Vec<(u64, (u32, u16))>, String> {
    let orig_bytes = std::fs::read(pdf_path).map_err(|e| {
        crate::logger::log_error("pdf_export", &format!("In-place read failed '{}': {e}", pdf_path.display()));
        format!("Failed to read source PDF: {e}")
    })?;
    let res =
        build_annotated_pdf_with_map(&orig_bytes, annotations, dismissed_native_objs, password).map_err(|e| {
            crate::logger::log_error("pdf_export", &format!("In-place build failed '{}': {e}", pdf_path.display()));
            e
        })?;
    let pid = std::process::id();
    let tmp_path = pdf_path.with_extension(format!("tocoreader_tmp_{pid}"));
    let bak_path = pdf_path.with_extension(format!("tocoreader_bak_{pid}"));
    std::fs::write(&tmp_path, res.bytes).map_err(|e| format!("Failed to write temporary PDF: {e}"))?;

    if std::fs::rename(pdf_path, &bak_path).is_err() {
        if let Err(e) = std::fs::copy(&tmp_path, pdf_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("Source file is locked by another program; close it or use Save As ({e})"));
        }
        let _ = std::fs::remove_file(&tmp_path);
        return Ok(res.assigned_native_objs);
    }
    if let Err(e) = std::fs::rename(&tmp_path, pdf_path) {
        let _ = std::fs::rename(&bak_path, pdf_path);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Atomic replace failed (original file restored): {e}"));
    }
    let _ = std::fs::remove_file(&bak_path);
    Ok(res.assigned_native_objs)
}

#[cfg(test)]
pub fn build_annotated_pdf_bytes(
    orig_bytes: &[u8],
    annotations: &[Annotation],
    dismissed_native_objs: &[(u32, u16)],
    password: Option<&str>,
) -> Result<Vec<u8>, String> {
    build_annotated_pdf_with_map(orig_bytes, annotations, dismissed_native_objs, password)
        .map(|r| r.bytes)
}

pub fn build_annotated_pdf_with_map(
    orig_bytes: &[u8],
    annotations: &[Annotation],
    dismissed_native_objs: &[(u32, u16)],
    password: Option<&str>,
) -> Result<ExportBytesResult, String> {
    let pw_str = password.unwrap_or("");
    let pdf = match password {
        Some(pw) if !pw.is_empty() => Pdf::new_with_password(orig_bytes.to_vec(), pw),
        _ => Pdf::new(orig_bytes.to_vec()),
    }
    .map_err(|e| format!("Failed to parse source PDF: {e}"))?;

    if annotations.is_empty() && dismissed_native_objs.is_empty() {
        return Ok(ExportBytesResult {
            bytes: orig_bytes.to_vec(),
            assigned_native_objs: Vec::new(),
        });
    }

    let prev_startxref = find_last_startxref(orig_bytes)
        .ok_or_else(|| "Source PDF lacks a valid startxref for incremental update".to_owned())?;

    let prev_info = inspect_prev_xref(orig_bytes, prev_startxref)?;

    // Build string encryptor if original PDF is encrypted
    let encryptor: Option<PdfStringEncryptor> = if let Some((enc_obj, enc_gen)) = prev_info.encrypt_ref {
        let oid = ObjectIdentifier::new(enc_obj, enc_gen as i32);
        PdfStringEncryptor::from_pdf_encrypt_ref(
            &pdf,
            oid,
            &prev_info.id_first_bytes,
            pw_str.as_bytes(),
        )?
    } else if prev_info.has_inline_encrypt {
        return Err("Inline /Encrypt dictionaries are not supported for incremental update".into());
    } else {
        None
    };

    let root_id = pdf.xref().root_id();
    let max_existing = find_max_obj_num(&pdf, prev_info.size);
    let mut next_obj_num = max_existing + 1;

    let dismissed_set: HashSet<(u32, u16)> = dismissed_native_objs.iter().copied().collect();

    // Group annotations by page and track which pages need `/Annots` updated
    let mut by_page: HashMap<usize, Vec<&Annotation>> = HashMap::new();
    let mut touched_pages: HashSet<usize> = HashSet::new();
    for anno in annotations {
        by_page.entry(anno.page).or_default().push(anno);
        touched_pages.insert(anno.page);
    }

    let pages = pdf.pages();
    // Also mark any page whose `/Annots` contains a dismissed native annotation (indirect or synthetic inline)
    if !dismissed_set.is_empty() {
        for (page_idx, page) in pages.iter().enumerate() {
            if let Some(arr) = page.raw().get::<Array<'_>>(b"Annots") {
                let mut inline_seq: u32 = 1;
                for item in arr.raw_iter() {
                    match item {
                        MaybeRef::Ref(r) => {
                            if dismissed_set.contains(&(r.obj_number, r.gen_number as u16)) {
                                touched_pages.insert(page_idx);
                                break;
                            }
                        }
                        MaybeRef::NotRef(obj) => {
                            if obj.into_dict().is_some() {
                                let synth = (0x8000_0000u32 | ((page_idx as u32) << 12) | inline_seq, 0u16);
                                inline_seq = inline_seq.saturating_add(1);
                                if dismissed_set.contains(&synth) {
                                    touched_pages.insert(page_idx);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut sorted_pages: Vec<usize> = touched_pages.into_iter().collect();
    sorted_pages.sort_unstable();

    let mut out = orig_bytes.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }

    let mut new_entries: Vec<(u32, usize)> = Vec::new();
    let mut assigned_native_objs: Vec<(u64, (u32, u16))> = Vec::new();

    for page_idx in sorted_pages {
        let Some(page) = pages.get(page_idx) else {
            continue;
        };
        let Some(page_oid) = page.raw().obj_id() else {
            continue;
        };

        let (page_w, page_h) = page.render_dimensions();
        let inv_tf = page.initial_transform(true).to_kurbo().inverse();

        let norm_to_pdf = |nx: f32, ny: f32| -> (f64, f64) {
            let p = inv_tf * Point::new(nx as f64 * page_w as f64, ny as f64 * page_h as f64);
            (p.x, p.y)
        };
        let norm_rect_to_pdf = |r: NormRect| -> [f64; 4] {
            let (x0, y0) = norm_to_pdf(r.x0, r.y0);
            let (x1, y1) = norm_to_pdf(r.x1, r.y1);
            [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
        };

        let page_annos = by_page.get(&page_idx).map(Vec::as_slice).unwrap_or(&[]);
        let mut superseded_native: HashSet<(u32, u16)> = HashSet::new();
        for a in page_annos {
            if let Some(oid) = a.native_obj {
                superseded_native.insert(oid);
            }
        }

        let mut added_annot_ids: Vec<(u32, u16)> = Vec::new();

        for anno in page_annos {
            // Allocate a clean fresh indirect object (avoids gen-number clashes with deleted/objstm objects)
            let obj_num = next_obj_num;
            next_obj_num += 1;
            let offset = out.len();
            let obj_body = format_annotation_object(
                obj_num,
                anno,
                encryptor.as_ref(),
                &norm_to_pdf,
                &norm_rect_to_pdf,
            );
            out.extend_from_slice(obj_body.as_bytes());
            new_entries.push((obj_num, offset));
            added_annot_ids.push((obj_num, 0));
            assigned_native_objs.push((anno.id, (obj_num, 0)));
        }

        // Preserve ALL existing non-dismissed, non-superseded annotations (BOTH indirect refs AND inline dicts like inline /Link or /Widget!)
        let mut merged_annots_bytes: Vec<u8> = Vec::new();
        merged_annots_bytes.extend_from_slice(b"/Annots [");
        let mut need_space = false;
        if let Some(arr) = page.raw().get::<Array<'_>>(b"Annots") {
            let mut inline_seq: u32 = 1;
            for item in arr.raw_iter() {
                match item {
                    MaybeRef::Ref(r) => {
                        let key = (r.obj_number, r.gen_number as u16);
                        if dismissed_set.contains(&key) || superseded_native.contains(&key) {
                            continue;
                        }
                        if need_space {
                            merged_annots_bytes.push(b' ');
                        }
                        let _ = write!(
                            out_string_adapter(&mut merged_annots_bytes),
                            "{} {} R",
                            r.obj_number,
                            r.gen_number
                        );
                        need_space = true;
                    }
                    MaybeRef::NotRef(obj) => {
                        if let Some(dict) = obj.into_dict() {
                            let synth = (0x8000_0000u32 | ((page_idx as u32) << 12) | inline_seq, 0u16);
                            inline_seq = inline_seq.saturating_add(1);
                            if dismissed_set.contains(&synth) || superseded_native.contains(&synth) {
                                continue;
                            }
                            let raw = dict.data();
                            if !raw.is_empty() {
                                if need_space {
                                    merged_annots_bytes.push(b' ');
                                }
                                let trimmed = raw.trim_ascii();
                                if trimmed.starts_with(b"<<") {
                                    merged_annots_bytes.extend_from_slice(trimmed);
                                } else {
                                    merged_annots_bytes.extend_from_slice(b"<<");
                                    merged_annots_bytes.extend_from_slice(trimmed);
                                    merged_annots_bytes.extend_from_slice(b">>");
                                }
                                need_space = true;
                            }
                        }
                    }
                }
            }
        }
        for &(id, gen_num) in &added_annot_ids {
            if need_space {
                merged_annots_bytes.push(b' ');
            }
            let _ = write!(out_string_adapter(&mut merged_annots_bytes), "{id} {gen_num} R");
            need_space = true;
        }
        merged_annots_bytes.push(b']');

        // Rewrite updated Page dictionary with merged /Annots array
        // (Valid both for classic pages and pages originally compressed inside an /ObjStm!)
        let orig_dict_bytes = page.raw().data();
        let cleaned_dict = strip_dict_key_annots(orig_dict_bytes);

        let page_offset = out.len();
        let page_header = format!("{} {} obj\n<<", page_oid.obj_number, page_oid.gen_number);
        out.extend_from_slice(page_header.as_bytes());
        out.extend_from_slice(&cleaned_dict);
        out.push(b' ');
        out.extend_from_slice(&merged_annots_bytes);
        out.extend_from_slice(b">>\nendobj\n");
        new_entries.push((page_oid.obj_number, page_offset));
    }

    if new_entries.is_empty() {
        return Ok(ExportBytesResult {
            bytes: orig_bytes.to_vec(),
            assigned_native_objs,
        });
    }

    let extra_trailer_entries = format_preserved_trailer_entries(&prev_info);

    if prev_info.is_xref_stream {
        // PDF 1.5+ Cross-Reference Stream incremental update (required whenever /Prev is an XRef stream)
        let xref_obj_num = next_obj_num;
        next_obj_num += 1;
        let xref_offset = out.len();
        new_entries.push((xref_obj_num, xref_offset));
        new_entries.sort_by_key(|&(id, _)| id);

        let size = next_obj_num.max(new_entries.last().map(|x| x.0 + 1).unwrap_or(1));
        let off_w: usize = if xref_offset > u32::MAX as usize { 8 } else { 4 };

        let mut index_parts = Vec::new();
        let mut raw_stream = Vec::with_capacity(new_entries.len() * (1 + off_w + 2));

        let mut i = 0;
        while i < new_entries.len() {
            let start_id = new_entries[i].0;
            let mut end = i + 1;
            while end < new_entries.len() && new_entries[end].0 == new_entries[end - 1].0 + 1 {
                end += 1;
            }
            let count = end - i;
            index_parts.push(format!("{start_id} {count}"));
            for &(_, off) in &new_entries[i..end] {
                raw_stream.push(1u8); // Type 1 = uncompressed in-use object at byte offset
                if off_w == 4 {
                    raw_stream.extend_from_slice(&(off as u32).to_be_bytes());
                } else {
                    raw_stream.extend_from_slice(&(off as u64).to_be_bytes());
                }
                raw_stream.extend_from_slice(&0u16.to_be_bytes()); // gen = 0
            }
            i = end;
        }

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw_stream)
            .map_err(|e| format!("Failed to compress XRef stream: {e}"))?;
        let compressed = enc
            .finish()
            .map_err(|e| format!("Failed to finalize XRef stream: {e}"))?;

        let header = format!(
            "{xref_obj_num} 0 obj\n<< /Type /XRef /Size {size} /Root {} {} R /Prev {prev_startxref}{extra_trailer_entries} /W [1 {off_w} 2] /Index [{}] /Filter /FlateDecode /Length {} >>\nstream\n",
            root_id.obj_number,
            root_id.gen_number,
            index_parts.join(" "),
            compressed.len()
        );
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&compressed);
        out.extend_from_slice(b"\nendstream\nendobj\n");
        let tail = format!("startxref\n{xref_offset}\n%%EOF\n");
        out.extend_from_slice(tail.as_bytes());
    } else {
        // Classic PDF 1.4 incremental XRef table
        new_entries.sort_by_key(|&(id, _)| id);
        let xref_offset = out.len();
        out.extend_from_slice(b"xref\n");

        let mut i = 0;
        while i < new_entries.len() {
            let start_id = new_entries[i].0;
            let mut end = i + 1;
            while end < new_entries.len() && new_entries[end].0 == new_entries[end - 1].0 + 1 {
                end += 1;
            }
            let count = end - i;
            let _ = writeln!(out_string_adapter(&mut out), "{start_id} {count}");
            for &(_, off) in &new_entries[i..end] {
                let line = format!("{off:010} 00000 n \n");
                out.extend_from_slice(line.as_bytes());
            }
            i = end;
        }

        let size = next_obj_num.max(new_entries.last().map(|x| x.0 + 1).unwrap_or(1));
        let trailer = format!(
            "trailer\n<< /Size {size} /Root {} {} R /Prev {prev_startxref}{extra_trailer_entries} >>\nstartxref\n{xref_offset}\n%%EOF\n",
            root_id.obj_number, root_id.gen_number
        );
        out.extend_from_slice(trailer.as_bytes());
    }

    Ok(ExportBytesResult {
        bytes: out,
        assigned_native_objs,
    })
}

#[derive(Default, Debug)]
struct PrevXrefInfo {
    is_xref_stream: bool,
    size: u32,
    info_ref: Option<(u32, u16)>,
    encrypt_ref: Option<(u32, u16)>,
    has_inline_encrypt: bool,
    id_raw: Option<String>,
    id_first_bytes: Vec<u8>,
}

fn format_preserved_trailer_entries(info: &PrevXrefInfo) -> String {
    let mut s = String::new();
    if let Some((o, g)) = info.info_ref {
        let _ = write!(s, " /Info {o} {g} R");
    }
    if let Some((o, g)) = info.encrypt_ref {
        let _ = write!(s, " /Encrypt {o} {g} R");
    }
    if let Some(ref id_raw) = info.id_raw {
        let _ = write!(s, " /ID {id_raw}");
    }
    s
}

/// Inspect the last XRef section (classic `xref ... trailer <<...>>` or PDF 1.5+ `N G obj << /Type /XRef ... >>`).
fn inspect_prev_xref(bytes: &[u8], startxref: usize) -> Result<PrevXrefInfo, String> {
    if startxref >= bytes.len() {
        return Err("Source PDF startxref offset is out of bounds".into());
    }
    let slice = &bytes[startxref..];
    let mut i = 0;
    while i < slice.len() && slice[i].is_ascii_whitespace() {
        i += 1;
    }

    let mut info = PrevXrefInfo::default();
    let dict_bytes: &[u8];

    if slice[i..].starts_with(b"xref") {
        info.is_xref_stream = false;
        let trailer_rel = slice[i..]
            .windows(7)
            .position(|w| w == b"trailer")
            .ok_or_else(|| "Missing trailer dictionary after classic xref table".to_owned())?;
        let after_trailer = &slice[i + trailer_rel + 7..];
        dict_bytes = extract_first_dict_slice(after_trailer)
            .ok_or_else(|| "Failed to parse source PDF trailer dictionary".to_owned())?;
    } else {
        info.is_xref_stream = true;
        dict_bytes = extract_first_dict_slice(&slice[i..])
            .ok_or_else(|| "Failed to parse source PDF XRef stream dictionary".to_owned())?;
    }

    info.size = parse_dict_u32(dict_bytes, b"/Size").unwrap_or(0);
    info.info_ref = parse_dict_ref(dict_bytes, b"/Info");
    if let Some(er) = parse_dict_ref(dict_bytes, b"/Encrypt") {
        info.encrypt_ref = Some(er);
    } else if find_top_level_key(dict_bytes, b"/Encrypt").is_some() {
        info.has_inline_encrypt = true;
    }
    if let Some((raw_arr, first_bytes)) = parse_dict_id_array(dict_bytes) {
        info.id_raw = Some(raw_arr);
        info.id_first_bytes = first_bytes;
    }

    Ok(info)
}

fn extract_first_dict_slice(data: &[u8]) -> Option<&[u8]> {
    let start = data.windows(2).position(|w| w == b"<<")?;
    let mut i = start;
    let mut depth = 0i32;
    let mut in_str = false;
    while i < data.len() {
        let b = data[i];
        if in_str {
            if b == b'\\' && i + 1 < data.len() {
                i += 2;
                continue;
            }
            if b == b')' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            in_str = true;
            i += 1;
            continue;
        }
        if i + 1 < data.len() && &data[i..i + 2] == b"<<" {
            depth += 1;
            i += 2;
            continue;
        }
        if i + 1 < data.len() && &data[i..i + 2] == b">>" {
            depth -= 1;
            i += 2;
            if depth <= 0 {
                return Some(&data[start..i]);
            }
            continue;
        }
        i += 1;
    }
    None
}

fn find_top_level_key(dict_bytes: &[u8], key: &[u8]) -> Option<usize> {
    let mut inner = dict_bytes;
    if inner.starts_with(b"<<") {
        inner = &inner[2..];
    }
    let offset_base = dict_bytes.len() - inner.len();
    let mut i = 0;
    let mut depth_d = 0i32;
    let mut depth_a = 0i32;
    let mut in_str = false;
    while i < inner.len() {
        let b = inner[i];
        if in_str {
            if b == b'\\' && i + 1 < inner.len() {
                i += 2;
                continue;
            }
            if b == b')' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            in_str = true;
            i += 1;
            continue;
        }
        if i + 1 < inner.len() && &inner[i..i + 2] == b"<<" {
            depth_d += 1;
            i += 2;
            continue;
        }
        if i + 1 < inner.len() && &inner[i..i + 2] == b">>" {
            if depth_d == 0 {
                break;
            }
            depth_d -= 1;
            i += 2;
            continue;
        }
        if b == b'[' {
            depth_a += 1;
            i += 1;
            continue;
        }
        if b == b']' {
            depth_a -= 1;
            i += 1;
            continue;
        }
        if depth_d == 0
            && depth_a == 0
            && inner[i..].starts_with(key)
            && (i + key.len() >= inner.len() || !inner[i + key.len()].is_ascii_alphanumeric())
        {
            return Some(offset_base + i + key.len());
        }
        i += 1;
    }
    None
}

fn parse_dict_u32(dict_bytes: &[u8], key: &[u8]) -> Option<u32> {
    let pos = find_top_level_key(dict_bytes, key)?;
    let tail = &dict_bytes[pos..];
    let s = std::str::from_utf8(tail).ok()?;
    s.split_whitespace().next()?.parse::<u32>().ok()
}

fn parse_dict_ref(dict_bytes: &[u8], key: &[u8]) -> Option<(u32, u16)> {
    let pos = find_top_level_key(dict_bytes, key)?;
    let tail = &dict_bytes[pos..];
    let s = std::str::from_utf8(tail).ok()?;
    let mut toks = s.split_whitespace();
    let obj = toks.next()?.parse::<u32>().ok()?;
    let gen_num = toks.next()?.parse::<u16>().ok()?;
    let r = toks.next()?;
    if r == "R" || r.starts_with("R/") || r.starts_with("R>") {
        Some((obj, gen_num))
    } else {
        None
    }
}

fn parse_dict_id_array(dict_bytes: &[u8]) -> Option<(String, Vec<u8>)> {
    let pos = find_top_level_key(dict_bytes, b"/ID")?;
    let tail = &dict_bytes[pos..];
    let arr_start = tail.iter().position(|&b| b == b'[')?;
    let mut i = arr_start;
    let mut in_str = false;
    let mut depth = 0i32;
    while i < tail.len() {
        let b = tail[i];
        if in_str {
            if b == b'\\' && i + 1 < tail.len() {
                i += 2;
                continue;
            }
            if b == b')' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b'[' {
            depth += 1;
        } else if b == b']' {
            depth -= 1;
            if depth <= 0 {
                let raw_slice = &tail[arr_start..=i];
                let raw_str = String::from_utf8_lossy(raw_slice).into_owned();
                let first_bytes = extract_first_pdf_string_bytes(&raw_slice[1..raw_slice.len() - 1])
                    .unwrap_or_default();
                return Some((raw_str, first_bytes));
            }
        }
        i += 1;
    }
    None
}

fn extract_first_pdf_string_bytes(slice: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0;
    while i < slice.len() && slice[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= slice.len() {
        return None;
    }
    if slice[i] == b'<' {
        i += 1;
        let mut hex = Vec::new();
        while i < slice.len() && slice[i] != b'>' {
            if slice[i].is_ascii_hexdigit() {
                hex.push(slice[i]);
            }
            i += 1;
        }
        if !hex.len().is_multiple_of(2) {
            hex.push(b'0');
        }
        let mut out = Vec::with_capacity(hex.len() / 2);
        for pair in hex.chunks_exact(2) {
            let s = std::str::from_utf8(pair).ok()?;
            out.push(u8::from_str_radix(s, 16).ok()?);
        }
        return Some(out);
    }
    if slice[i] == b'(' {
        i += 1;
        let mut out = Vec::new();
        let mut paren_depth = 1i32;
        while i < slice.len() && paren_depth > 0 {
            let b = slice[i];
            if b == b'\\' && i + 1 < slice.len() {
                i += 1;
                let esc = slice[i];
                match esc {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'0'..=b'7' => {
                        let mut val = (esc - b'0') as u32;
                        for _ in 0..2 {
                            if i + 1 < slice.len() && (b'0'..=b'7').contains(&slice[i + 1]) {
                                i += 1;
                                val = val * 8 + (slice[i] - b'0') as u32;
                            } else {
                                break;
                            }
                        }
                        out.push((val & 0xFF) as u8);
                    }
                    other => out.push(other),
                }
                i += 1;
                continue;
            }
            if b == b'(' {
                paren_depth += 1;
                out.push(b);
            } else if b == b')' {
                paren_depth -= 1;
                if paren_depth > 0 {
                    out.push(b);
                }
            } else {
                out.push(b);
            }
            i += 1;
        }
        return Some(out);
    }
    None
}

struct ByteWriter<'a>(&'a mut Vec<u8>);
impl std::fmt::Write for ByteWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}
fn out_string_adapter(buf: &mut Vec<u8>) -> ByteWriter<'_> {
    ByteWriter(buf)
}

fn color_rgb_f32(c: AnnoColor) -> [f32; 3] {
    let s = c.swatch();
    [s.r() as f32 / 255.0, s.g() as f32 / 255.0, s.b() as f32 / 255.0]
}

fn encode_utf16be_bytes(s: &str) -> Vec<u8> {
    let mut raw = Vec::with_capacity(2 + s.len() * 2);
    raw.push(0xFE);
    raw.push(0xFF);
    for u in s.encode_utf16() {
        raw.extend_from_slice(&u.to_be_bytes());
    }
    raw
}

fn to_pdf_hex_string(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2 + 2);
    hex.push('<');
    for &b in bytes {
        let _ = write!(hex, "{b:02X}");
    }
    hex.push('>');
    hex
}

fn format_pdf_text_string(
    obj_num: u32,
    text: &str,
    encryptor: Option<&PdfStringEncryptor>,
) -> String {
    let plain = encode_utf16be_bytes(text);
    let payload = match encryptor {
        Some(enc) => enc.encrypt_string(obj_num, 0, &plain),
        None => plain,
    };
    to_pdf_hex_string(&payload)
}

fn format_pdf_ascii_string(
    obj_num: u32,
    text: &str,
    encryptor: Option<&PdfStringEncryptor>,
) -> String {
    match encryptor {
        Some(enc) => {
            let ct = enc.encrypt_string(obj_num, 0, text.as_bytes());
            to_pdf_hex_string(&ct)
        }
        None => format!("({text})"),
    }
}

fn format_annotation_object(
    obj_num: u32,
    anno: &Annotation,
    encryptor: Option<&PdfStringEncryptor>,
    norm_to_pdf: &impl Fn(f32, f32) -> (f64, f64),
    norm_rect_to_pdf: &impl Fn(NormRect) -> [f64; 4],
) -> String {
    let [r, g, b] = color_rgb_f32(anno.color);
    let comment_entry = if !anno.comment.trim().is_empty() {
        format!(
            " /Contents {}",
            format_pdf_text_string(obj_num, &anno.comment, encryptor)
        )
    } else {
        String::new()
    };

    match &anno.kind {
        AnnotationKind::Highlight { rects, .. }
        | AnnotationKind::Underline { rects, .. }
        | AnnotationKind::Strikeout { rects, .. } => {
            let subtype = match anno.kind {
                AnnotationKind::Highlight { .. } => "Highlight",
                AnnotationKind::Underline { .. } => "Underline",
                _ => "StrikeOut",
            };
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            let mut quads = String::new();
            for &nr in rects {
                let [x0, y0, x1, y1] = norm_rect_to_pdf(nr);
                min_x = min_x.min(x0);
                min_y = min_y.min(y0);
                max_x = max_x.max(x1);
                max_y = max_y.max(y1);
                // PDF QuadPoints order: UL, UR, LL, LR
                let _ = write!(
                    quads,
                    "{x0:.2} {y1:.2} {x1:.2} {y1:.2} {x0:.2} {y0:.2} {x1:.2} {y0:.2} "
                );
            }
            if !min_x.is_finite() {
                min_x = 0.0;
                min_y = 0.0;
                max_x = 10.0;
                max_y = 10.0;
            }
            let bs_entry = match &anno.kind {
                AnnotationKind::Underline { width, .. }
                | AnnotationKind::Strikeout { width, .. } => {
                    format!(" /BS << /W {width:.2} >>")
                }
                _ => String::new(),
            };
            format!(
                "{obj_num} 0 obj\n<< /Type /Annot /Subtype /{subtype} /Rect [{min_x:.2} {min_y:.2} {max_x:.2} {max_y:.2}] /QuadPoints [{quads}] /C [{r:.3} {g:.3} {b:.3}]{bs_entry} /F 4{comment_entry} >>\nendobj\n"
            )
        }
        AnnotationKind::RectBox { rect, width } => {
            let [x0, y0, x1, y1] = norm_rect_to_pdf(*rect);
            format!(
                "{obj_num} 0 obj\n<< /Type /Annot /Subtype /Square /Rect [{x0:.2} {y0:.2} {x1:.2} {y1:.2}] /C [{r:.3} {g:.3} {b:.3}] /BS << /W {width:.2} >> /F 4{comment_entry} >>\nendobj\n"
            )
        }
        AnnotationKind::Freehand { points, width } => {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            let mut list = String::new();
            for &[nx, ny] in points {
                let (px, py) = norm_to_pdf(nx, ny);
                min_x = min_x.min(px);
                min_y = min_y.min(py);
                max_x = max_x.max(px);
                max_y = max_y.max(py);
                let _ = write!(list, "{px:.2} {py:.2} ");
            }
            if !min_x.is_finite() {
                min_x = 0.0;
                min_y = 0.0;
                max_x = 10.0;
                max_y = 10.0;
            }
            format!(
                "{obj_num} 0 obj\n<< /Type /Annot /Subtype /Ink /Rect [{:.2} {:.2} {:.2} {:.2}] /InkList [[{list}]] /C [{r:.3} {g:.3} {b:.3}] /BS << /W {width:.2} >> /F 4{comment_entry} >>\nendobj\n",
                min_x - 4.0,
                min_y - 4.0,
                max_x + 4.0,
                max_y + 4.0
            )
        }
        AnnotationKind::Note { pos, content } => {
            let (px, py) = norm_to_pdf(pos[0], pos[1]);
            let body = format_pdf_text_string(obj_num, content, encryptor);
            format!(
                "{obj_num} 0 obj\n<< /Type /Annot /Subtype /Text /Rect [{:.2} {:.2} {:.2} {:.2}] /C [{r:.3} {g:.3} {b:.3}] /Name /Comment /Contents {body} /F 4 >>\nendobj\n",
                px - 10.0,
                py - 10.0,
                px + 10.0,
                py + 10.0
            )
        }
        AnnotationKind::FreeText {
            pos,
            content,
            font_size,
        } => {
            let (px, py) = norm_to_pdf(pos[0], pos[1]);
            let body = format_pdf_text_string(obj_num, content, encryptor);
            let da_raw = format!("/Helv {font_size:.1} Tf {r:.3} {g:.3} {b:.3} rg");
            let da = format_pdf_ascii_string(obj_num, &da_raw, encryptor);
            let est_w = (content.chars().count().clamp(6, 40) as f64) * (*font_size as f64 * 0.6);
            let est_h = (content.lines().count().max(1) as f64) * (*font_size as f64 * 1.45);
            format!(
                "{obj_num} 0 obj\n<< /Type /Annot /Subtype /FreeText /Rect [{:.2} {:.2} {:.2} {:.2}] /Contents {body} /DA {da} /F 4 >>\nendobj\n",
                px,
                py - est_h,
                px + est_w.max(80.0),
                py + 6.0
            )
        }
        AnnotationKind::Signature {
            rect,
            strokes,
            ink_rgb,
            ..
        } => {
            let [x0, y0, x1, y1] = norm_rect_to_pdf(*rect);
            let sr = ink_rgb[0] as f32 / 255.0;
            let sg = ink_rgb[1] as f32 / 255.0;
            let sb = ink_rgb[2] as f32 / 255.0;
            let mut ink_list = String::new();
            for stroke in strokes {
                if stroke.len() < 2 {
                    continue;
                }
                ink_list.push('[');
                for &[sx, sy] in stroke {
                    let nx = rect.x0 + sx * rect.width();
                    let ny = rect.y0 + sy * rect.height();
                    let (px, py) = norm_to_pdf(nx, ny);
                    let _ = write!(ink_list, "{px:.2} {py:.2} ");
                }
                ink_list.push_str("] ");
            }
            if ink_list.is_empty() {
                let _ = write!(ink_list, "[{x0:.2} {y0:.2} {x1:.2} {y1:.2}]");
            }
            format!(
                "{obj_num} 0 obj\n<< /Type /Annot /Subtype /Ink /Rect [{x0:.2} {y0:.2} {x1:.2} {y1:.2}] /InkList [{ink_list}] /C [{sr:.3} {sg:.3} {sb:.3}] /BS << /W 1.80 >> /F 4 >>\nendobj\n"
            )
        }
    }
}

fn find_max_obj_num(pdf: &Pdf, prev_size: u32) -> u32 {
    let mut max_id = prev_size.saturating_sub(1).max(1);
    for page in pdf.pages().iter() {
        if let Some(oid) = page.raw().obj_id() {
            max_id = max_id.max(oid.obj_number);
        }
    }
    max_id = max_id.max(pdf.xref().root_id().obj_number);
    max_id.max(pdf.len() as u32)
}

fn find_last_startxref(bytes: &[u8]) -> Option<usize> {
    let needle = b"startxref";
    let pos = bytes
        .windows(needle.len())
        .rposition(|w| w == needle)?;
    let tail = &bytes[pos + needle.len()..];
    let s = std::str::from_utf8(tail).ok()?;
    for tok in s.split_whitespace() {
        if let Ok(n) = tok.parse::<usize>() {
            return Some(n);
        }
    }
    None
}

/// Strip outer `<< ... >>` and remove any top-level `/Annots ...` entry from a raw PDF Page dict.
fn strip_dict_key_annots(raw: &[u8]) -> Vec<u8> {
    let mut inner = raw;
    if let Some(start) = inner.windows(2).position(|w| w == b"<<") {
        inner = &inner[start + 2..];
    }
    if let Some(end) = inner.windows(2).rposition(|w| w == b">>") {
        inner = &inner[..end];
    }

    let mut out = Vec::with_capacity(inner.len());
    let mut i = 0;
    let mut depth_dict = 0i32;
    let mut depth_arr = 0i32;
    let mut in_str = false;

    while i < inner.len() {
        let b = inner[i];
        if in_str {
            out.push(b);
            if b == b'\\' && i + 1 < inner.len() {
                i += 1;
                out.push(inner[i]);
            } else if b == b')' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            in_str = true;
            out.push(b);
            i += 1;
            continue;
        }
        if i + 1 < inner.len() && &inner[i..i + 2] == b"<<" {
            depth_dict += 1;
            out.extend_from_slice(b"<<");
            i += 2;
            continue;
        }
        if i + 1 < inner.len() && &inner[i..i + 2] == b">>" {
            depth_dict -= 1;
            out.extend_from_slice(b">>");
            i += 2;
            continue;
        }
        if b == b'[' {
            depth_arr += 1;
            out.push(b);
            i += 1;
            continue;
        }
        if b == b']' {
            depth_arr -= 1;
            out.push(b);
            i += 1;
            continue;
        }

        if depth_dict == 0
            && depth_arr == 0
            && inner[i..].starts_with(b"/Annots")
            && (i + 7 >= inner.len() || !inner[i + 7].is_ascii_alphanumeric())
        {
            // Skip `/Annots` and its value (either `[ ... ]` or `N G R`)
            i += 7;
            while i < inner.len() && inner[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < inner.len() && inner[i] == b'[' {
                let mut d = 0i32;
                while i < inner.len() {
                    if inner[i] == b'[' {
                        d += 1;
                    } else if inner[i] == b']' {
                        d -= 1;
                        i += 1;
                        if d <= 0 {
                            break;
                        }
                        continue;
                    }
                    i += 1;
                }
            } else {
                // Skip `obj_num gen_num R`
                let mut toks = 0;
                while i < inner.len() && toks < 3 {
                    while i < inner.len() && inner[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    let start = i;
                    while i < inner.len()
                        && !inner[i].is_ascii_whitespace()
                        && inner[i] != b'/'
                        && inner[i] != b'>'
                    {
                        i += 1;
                    }
                    if i == start {
                        break;
                    }
                    toks += 1;
                }
            }
            continue;
        }

        out.push(b);
        i += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_annots::parse_page_native_annotations;
    use crate::pdf_crypto::{aes_cbc_encrypt, md5, rc4_apply};
    use crate::sample_pdf::build_demo_pdf;

    fn sample_annotations() -> Vec<Annotation> {
        vec![
            Annotation {
                id: 1,
                page: 0,
                color: AnnoColor::Amber,
                kind: AnnotationKind::Highlight {
                    rects: vec![NormRect {
                        x0: 0.1,
                        y0: 0.2,
                        x1: 0.5,
                        y1: 0.23,
                    }],
                    text: "TocoReader".into(),
                },
                comment: "测试批注".into(),
                tags: vec!["重点".into()],
                images: Vec::new(),
                native_obj: None,
                flow_span: None,
            },
            Annotation {
                id: 2,
                page: 0,
                color: AnnoColor::Sky,
                kind: AnnotationKind::Note {
                    pos: [0.8, 0.5],
                    content: "纯 Rust 导出验证".into(),
                },
                comment: String::new(),
                tags: Vec::new(),
                images: Vec::new(),
                native_obj: None,
                flow_span: None,
            },
        ]
    }

    #[test]
    fn incremental_pdf_export_roundtrips_and_reads_back_native_annotations() {
        let demo = build_demo_pdf();
        let annos = sample_annotations();
        let exported =
            build_annotated_pdf_bytes(&demo, &annos, &[], None).expect("export must succeed");
        assert!(exported.len() > demo.len());
        let parsed = Pdf::new(exported.clone()).expect("exported PDF must re-parse cleanly");
        assert_eq!(parsed.pages().len(), 3);
        let p0_annots = parsed.pages()[0]
            .raw()
            .get::<Array<'_>>(b"Annots")
            .expect("page 0 must have /Annots");
        assert_eq!(p0_annots.raw_iter().count(), 2);

        // Read back through native_annots parser & verify content + color + deletion roundtrip!
        let imported = parse_page_native_annotations(&parsed.pages()[0], 0);
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].comment, "测试批注");
        assert_eq!(imported[0].color, AnnoColor::Amber);
        match &imported[1].kind {
            AnnotationKind::Note { content, .. } => assert_eq!(content, "纯 Rust 导出验证"),
            other => panic!("expected Note, got {other:?}"),
        }

        // Delete the first native annotation and edit the second, then re-export
        let dismissed = vec![imported[0].native_obj.unwrap()];
        let mut edited = imported[1].clone();
        edited.color = AnnoColor::Rose;
        if let AnnotationKind::Note { content, .. } = &mut edited.kind {
            *content = "更新后的便签内容".into();
        }
        let reexported = build_annotated_pdf_bytes(&exported, &[edited], &dismissed, None)
            .expect("re-export after edit/delete must succeed");
        let reparsed = Pdf::new(reexported).expect("re-exported PDF must parse cleanly");
        let reimported = parse_page_native_annotations(&reparsed.pages()[0], 0);
        assert_eq!(reimported.len(), 1, "deleted native annotation must be omitted");
        assert_eq!(reimported[0].color, AnnoColor::Rose);
        match &reimported[0].kind {
            AnnotationKind::Note { content, .. } => assert_eq!(content, "更新后的便签内容"),
            other => panic!("expected Note, got {other:?}"),
        }
    }

    /// Build a genuine PDF 1.5 compressed XRef stream (`/Type /XRef` + `/FlateDecode`) document.
    fn build_xref_stream_pdf() -> Vec<u8> {
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n");
        let mut offs = vec![0usize; 5]; // objs 1..=4
        offs[1] = pdf.len();
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        offs[2] = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        offs[3] = pdf.len();
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n",
        );
        offs[4] = pdf.len();

        let mut raw_xref = Vec::new();
        // obj 0 free
        raw_xref.push(0u8);
        raw_xref.extend_from_slice(&0u32.to_be_bytes());
        raw_xref.extend_from_slice(&65535u16.to_be_bytes());
        for &o in &offs[1..=4] {
            raw_xref.push(1u8);
            raw_xref.extend_from_slice(&(o as u32).to_be_bytes());
            raw_xref.extend_from_slice(&0u16.to_be_bytes());
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw_xref).unwrap();
        let comp = enc.finish().unwrap();

        let header = format!(
            "4 0 obj\n<< /Type /XRef /Size 5 /Root 1 0 R /W [1 4 2] /Filter /FlateDecode /Length {} >>\nstream\n",
            comp.len()
        );
        pdf.extend_from_slice(header.as_bytes());
        pdf.extend_from_slice(&comp);
        pdf.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{}\n%%EOF\n", offs[4]).as_bytes());
        pdf
    }

    #[test]
    fn compressed_xref_stream_pdf_exports_valid_incremental_xref_stream() {
        let base = build_xref_stream_pdf();
        assert!(Pdf::new(base.clone()).is_ok());

        let exported = build_annotated_pdf_bytes(&base, &sample_annotations(), &[], None)
            .expect("xref-stream export must succeed");
        // Verify incremental section wrote a `/Type /XRef` stream (NOT a classic `xref` table!)
        let tail_str = String::from_utf8_lossy(&exported[base.len()..]);
        assert!(tail_str.contains("/Type /XRef"));
        assert!(!tail_str.contains("\nxref\n"));

        let parsed = Pdf::new(exported).expect("exported xref-stream PDF must re-parse cleanly");
        assert_eq!(parsed.pages().len(), 1);
        let imported = parse_page_native_annotations(&parsed.pages()[0], 0);
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].comment, "测试批注");
    }

    /// Build a genuine encrypted PDF (Standard Security Handler V=4 / R=4 / AES-128-CBC or V=2 / R=3 / RC4-128).
    fn build_encrypted_pdf(use_aes128: bool, user_pw: &str) -> Vec<u8> {
        let pw_pad: [u8; 32] = [
            0x28,0xBF,0x4E,0x5E,0x4E,0x75,0x8A,0x41,0x64,0x00,0x4E,0x56,0xFF,0xFA,0x01,0x08,
            0x2E,0x2E,0x00,0xB6,0xD0,0x68,0x3E,0x80,0x2F,0x0C,0xA9,0xFE,0x64,0x53,0x69,0x7A,
        ];
        let pad = |s: &[u8]| -> [u8; 32] {
            let mut b = [0u8; 32];
            let n = s.len().min(32);
            b[..n].copy_from_slice(&s[..n]);
            b[n..].copy_from_slice(&pw_pad[..32 - n]);
            b
        };
        let id0: [u8; 16] = [0x11; 16];
        let p_val: i32 = -4; // all permissions allowed

        // Compute /O (Rev 3/4)
        let mut oh = md5(&pad(user_pw.as_bytes()));
        for _ in 0..50 {
            oh = md5(&oh);
        }
        let mut o_val = pad(user_pw.as_bytes()).to_vec();
        for round in 0u8..=19 {
            let rk: Vec<u8> = oh.iter().map(|b| b ^ round).collect();
            o_val = rc4_apply(&rk, &o_val);
        }

        // Compute file key (16 bytes)
        let mut k_in = pad(user_pw.as_bytes()).to_vec();
        k_in.extend_from_slice(&o_val);
        k_in.extend_from_slice(&(p_val as u32).to_le_bytes());
        k_in.extend_from_slice(&id0);
        let mut file_key = md5(&k_in);
        for _ in 0..50 {
            file_key = md5(&file_key);
        }

        // Compute /U (Rev 3/4)
        let mut u_in = pw_pad.to_vec();
        u_in.extend_from_slice(&id0);
        let mut u_val = md5(&u_in).to_vec();
        for round in 0u8..=19 {
            let rk: Vec<u8> = file_key.iter().map(|b| b ^ round).collect();
            u_val = rc4_apply(&rk, &u_val);
        }
        u_val.resize(32, 0);

        let o_hex = to_pdf_hex_string(&o_val);
        let u_hex = to_pdf_hex_string(&u_val);
        let id_hex = to_pdf_hex_string(&id0);

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.6\n");
        let mut offs = vec![0usize; 5];
        offs[1] = pdf.len();
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        offs[2] = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        offs[3] = pdf.len();
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n",
        );
        offs[4] = pdf.len();
        let enc_dict = if use_aes128 {
            format!(
                "4 0 obj\n<< /Filter /Standard /V 4 /R 4 /Length 128 /P {p_val} /O {o_hex} /U {u_hex} /CF << /StdCF << /CFM /AESV2 /AuthEvent /DocOpen /Length 16 >> >> /StmF /StdCF /StrF /StdCF >>\nendobj\n"
            )
        } else {
            format!(
                "4 0 obj\n<< /Filter /Standard /V 2 /R 3 /Length 128 /P {p_val} /O {o_hex} /U {u_hex} >>\nendobj\n"
            )
        };
        pdf.extend_from_slice(enc_dict.as_bytes());
        let xref_off = pdf.len();
        pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
        for &o in &offs[1..=4] {
            pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size 5 /Root 1 0 R /Encrypt 4 0 R /ID [{id_hex} {id_hex}] >>\nstartxref\n{xref_off}\n%%EOF\n"
            )
            .as_bytes(),
        );
        // Sanity check aes_cbc_encrypt symbol usage
        let _ = aes_cbc_encrypt(&file_key, &[0u8; 16], b"ok", true);
        pdf
    }

    /// Build a genuine PDF 1.5 document where the `/Page` object itself is compressed inside
    /// an `/ObjStm` (Object Stream) AND indexed via a compressed `/Type /XRef` stream.
    fn build_objstm_xref_stream_pdf() -> Vec<u8> {
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n");
        let mut offs = vec![0usize; 6]; // objs 1, 2, 4, 5 (obj 3 lives inside ObjStm 4!)

        offs[1] = pdf.len();
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        offs[2] = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

        // Obj 4: Object Stream containing Obj 3 (/Page)
        let obj3_body = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>";
        let objstm_header = b"3 0 ";
        let mut objstm_raw = Vec::new();
        objstm_raw.extend_from_slice(objstm_header);
        objstm_raw.extend_from_slice(obj3_body);
        let mut enc_os = ZlibEncoder::new(Vec::new(), Compression::default());
        enc_os.write_all(&objstm_raw).unwrap();
        let comp_os = enc_os.finish().unwrap();

        offs[4] = pdf.len();
        pdf.extend_from_slice(
            format!(
                "4 0 obj\n<< /Type /ObjStm /N 1 /First {} /Filter /FlateDecode /Length {} >>\nstream\n",
                objstm_header.len(),
                comp_os.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&comp_os);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");

        // Obj 5: Compressed XRef stream referencing Obj 3 as Type 2 (in ObjStm 4, index 0)
        offs[5] = pdf.len();
        let mut raw_xref = Vec::new();
        // 0: free
        raw_xref.push(0u8);
        raw_xref.extend_from_slice(&0u32.to_be_bytes());
        raw_xref.extend_from_slice(&65535u16.to_be_bytes());
        // 1: normal
        raw_xref.push(1u8);
        raw_xref.extend_from_slice(&(offs[1] as u32).to_be_bytes());
        raw_xref.extend_from_slice(&0u16.to_be_bytes());
        // 2: normal
        raw_xref.push(1u8);
        raw_xref.extend_from_slice(&(offs[2] as u32).to_be_bytes());
        raw_xref.extend_from_slice(&0u16.to_be_bytes());
        // 3: Type 2 (compressed in ObjStm 4, index 0)
        raw_xref.push(2u8);
        raw_xref.extend_from_slice(&4u32.to_be_bytes());
        raw_xref.extend_from_slice(&0u16.to_be_bytes());
        // 4: normal
        raw_xref.push(1u8);
        raw_xref.extend_from_slice(&(offs[4] as u32).to_be_bytes());
        raw_xref.extend_from_slice(&0u16.to_be_bytes());
        // 5: normal (the XRef stream itself)
        raw_xref.push(1u8);
        raw_xref.extend_from_slice(&(offs[5] as u32).to_be_bytes());
        raw_xref.extend_from_slice(&0u16.to_be_bytes());

        let mut enc_x = ZlibEncoder::new(Vec::new(), Compression::default());
        enc_x.write_all(&raw_xref).unwrap();
        let comp_x = enc_x.finish().unwrap();

        pdf.extend_from_slice(
            format!(
                "5 0 obj\n<< /Type /XRef /Size 6 /Root 1 0 R /W [1 4 2] /Filter /FlateDecode /Length {} >>\nstream\n",
                comp_x.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&comp_x);
        pdf.extend_from_slice(
            format!("\nendstream\nendobj\nstartxref\n{}\n%%EOF\n", offs[5]).as_bytes(),
        );
        pdf
    }

    #[test]
    fn objstm_page_and_xref_stream_pdf_exports_and_roundtrips_cleanly() {
        let base = build_objstm_xref_stream_pdf();
        assert!(Pdf::new(base.clone()).is_ok(), "base ObjStm PDF must parse");

        let exported = build_annotated_pdf_bytes(&base, &sample_annotations(), &[], None)
            .expect("export of ObjStm page PDF must succeed");
        let parsed = Pdf::new(exported).expect("exported ObjStm PDF must re-parse cleanly");
        assert_eq!(parsed.pages().len(), 1);
        let imported = parse_page_native_annotations(&parsed.pages()[0], 0);
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].comment, "测试批注");
    }

    #[test]
    fn encrypted_rc4_and_aes128_pdfs_export_and_decrypt_annotations_cleanly() {
        for use_aes128 in [false, true] {
            let pw = "tocoreader2026";
            let enc_pdf = build_encrypted_pdf(use_aes128, pw);
            assert!(
                Pdf::new_with_password(enc_pdf.clone(), pw).is_ok(),
                "fixture encrypted pdf (aes={use_aes128}) must parse with password"
            );

            let exported = build_annotated_pdf_bytes(&enc_pdf, &sample_annotations(), &[], Some(pw))
                .expect("encrypted export must succeed");

            // Opening without password MUST still fail (encryption preserved!)
            assert!(Pdf::new(exported.clone()).is_err());

            // Opening with password MUST succeed and decrypt Chinese UTF-16BE annotations verbatim!
            let parsed = Pdf::new_with_password(exported, pw)
                .expect("exported encrypted PDF must decrypt cleanly with password");
            let imported = parse_page_native_annotations(&parsed.pages()[0], 0);
            assert_eq!(imported.len(), 2);
            assert_eq!(imported[0].comment, "测试批注");
            match &imported[1].kind {
                AnnotationKind::Note { content, .. } => assert_eq!(content, "纯 Rust 导出验证"),
                other => panic!("expected Note, got {other:?}"),
            }
        }
    }
}
