//! Persistent Local Library Full-Text Search Index (Batch 5 Refactor: A32–A40, A52, A55, A62).
//!
//! Guarantees:
//! 1. **Publisher-controlled disk writes (A32)**: Background workers NEVER write directly to disk cache.
//!    Only `LibrarySearchIndex::poll()` publishes results after verifying generation & live file signature.
//! 2. **Exact disk cache key tracking (A33 / A34)**: Stores the exact cache path on every `IndexedBook` so
//!    renaming, removing, or truncating a file to 0 bytes ALWAYS deletes its old readable cache file!
//! 3. **Zero queue starvation on bad books (A35 / Q23)**: Empty (`0`-byte) files and failed/corrupt files
//!    are settled for their current version immediately so 24 bad EPUBs NEVER starve book #25, and modifying
//!    a bad book automatically re-queues it!
//! 4. **Arbitrary-length cross-boundary search (A36 / Q22)**: Oversized pages are stored as clean contiguous
//!    UTF-8 chunks (`~256 KiB` each) and searched seamlessly across chunk boundaries with exact offsets!
//! 5. **True content freshness (A37 / Q12)**: Files `<= 8 MiB` use full SHA-256 content digests so even
//!    equal-length middle edits with preserved mtime are detected immediately!
//! 6. **Accurate status taxonomy (A55 / A62)**: Distinguishes `Complete`, `Partial`, `Empty`, `Scanned`,
//!    `Encrypted` (`LoadPdfError::Decryption`), and `Error` (corrupt PDFs NEVER misreported as encrypted),
//!    and includes EPUB/Markdown footnotes in indexed text!

use crate::annotations::compute_pdf_fingerprint;
use crate::formats::DocumentKind;
use crate::locator::{
    NormalizedText, find_normalized_in_precomputed, normalize_with_map,
};
use crate::persistence::{canonical_path_key, sha256_hex, write_atomic_verified};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::UNIX_EPOCH;

const INDEX_SCHEMA_VERSION: u32 = 3;
const PDF_BG_BATCH_PAGES: usize = 200;
const CHUNK_TARGET_BYTES: usize = 256 * 1024;
const BG_DOCS_PER_BATCH: usize = 24;
/// Files up to 8 MiB get a full SHA-256 digest so equal-length middle edits with preserved mtime
/// are caught 100% reliably (A37). Larger files fall back to head+mid+tail fast fingerprint.
const FULL_HASH_MAX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BookIndexStatus {
    Complete,
    Partial {
        indexed_pages: usize,
        total_pages: usize,
    },
    Empty,
    Scanned,
    Encrypted,
    Error(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexedPageText {
    pub page: usize,
    /// Starting character offset of this contiguous chunk within logical `page`.
    #[serde(default)]
    pub char_offset: usize,
    /// Total character length of logical `page` (for accurate `y_norm` calculation).
    #[serde(default)]
    pub page_total_chars: usize,
    pub text: String,
    /// In-memory pre-normalized text for O(N) zero-re-normalization queries (A52).
    #[serde(skip)]
    pub normalized: Option<NormalizedText>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexedBook {
    pub version: u32,
    pub path: PathBuf,
    pub file_len: u64,
    pub mtime_nanos: u128,
    #[serde(default)]
    pub content_fingerprint: Option<String>,
    #[serde(default)]
    pub encoding_key: String,
    pub status: BookIndexStatus,
    pub total_pages: usize,
    pub indexed_pages: usize,
    pub is_scanned: bool,
    pub is_encrypted: bool,
    pub pages: Vec<IndexedPageText>,
    /// Exact disk cache file written for this entry (guarantees reliable cleanup on rename/delete: A33).
    #[serde(default)]
    pub disk_cache_path: Option<PathBuf>,
    /// Pre-computed canonical path key so hot search avoids repeated `fs::canonicalize` syscalls (A52).
    #[serde(skip)]
    pub canonical_key: String,
}

impl IndexedBook {
    fn warm_in_memory_caches(&mut self) {
        if self.canonical_key.is_empty() {
            self.canonical_key = canonical_path_key(&self.path);
        }
        // Pre-normalize single-chunk pages once so changing queries across 100+ books run in a few ms (A52)!
        let mut i = 0usize;
        while i < self.pages.len() {
            let pg = self.pages[i].page;
            let mut end = i + 1;
            while end < self.pages.len() && self.pages[end].page == pg {
                end += 1;
            }
            if end == i + 1 && self.pages[i].normalized.is_none() {
                self.pages[i].normalized = Some(normalize_with_map(&self.pages[i].text));
            }
            i = end;
        }
    }
    /// True only for truly settled valid states (Error is settled for retry backoff, NOT "complete"!).
    pub fn is_complete(&self) -> bool {
        matches!(
            self.status,
            BookIndexStatus::Complete
                | BookIndexStatus::Empty
                | BookIndexStatus::Scanned
                | BookIndexStatus::Encrypted
        )
    }

    pub fn is_settled_for_version(&self) -> bool {
        self.is_complete() || matches!(self.status, BookIndexStatus::Error(_))
    }

    pub fn is_partial(&self) -> bool {
        matches!(self.status, BookIndexStatus::Partial { .. })
    }
}

#[derive(Clone, Debug)]
pub struct LibraryTextHit {
    pub path: PathBuf,
    pub doc_title: String,
    pub page: usize,
    pub y_norm: f32,
    pub snippet: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LibraryIndexStats {
    pub total_books: usize,
    pub indexed_books: usize,
    pub partial_books: usize,
    pub empty_books: usize,
    pub scanned_books: usize,
    pub encrypted_books: usize,
    pub error_books: usize,
}

struct WorkerResult {
    generation: u64,
    books: Vec<IndexedBook>,
}

#[derive(Default)]
pub struct LibrarySearchIndex {
    books: HashMap<PathBuf, IndexedBook>,
    in_flight: bool,
    rx: Option<Receiver<WorkerResult>>,
    generation: u64,
    revision: u64,
}

impl LibrarySearchIndex {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn cache_file_for(path: &Path) -> PathBuf {
        let key = sha256_hex(canonical_path_key(path).as_bytes());
        crate::paths::search_index_dir().join(format!("idx_{}.json", &key[..24]))
    }

    fn delete_disk_cache_for_entry(path: &Path, recorded: Option<&Path>) {
        if let Some(rec) = recorded
            && rec.exists()
        {
            let _ = std::fs::remove_file(rec);
        }
        let p = Self::cache_file_for(path);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Explicitly clear the regenerable search index for a single book (memory + disk cache).
    /// Strictly NEVER touches annotations, drafts, history, or attachments (Q29)!
    pub fn clear_book_index(&mut self, path: &Path) {
        self.generation = self.generation.wrapping_add(1);
        let prev = self.books.remove(path);
        Self::delete_disk_cache_for_entry(
            path,
            prev.as_ref().and_then(|b| b.disk_cache_path.as_deref()),
        );
        self.revision = self.revision.wrapping_add(1);
    }

    /// Explicitly clear ALL regenerable search index files in `paths::search_index_dir()` (Q29 / A32).
    /// Bumps generation so any late in-flight background worker batch is discarded and NEVER writes to disk!
    pub fn clear_all_indexes(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.books.clear();
        self.in_flight = false;
        self.rx = None;
        let dir = crate::paths::search_index_dir();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Publish validated results from background worker (ONLY publisher writes disk cache — A32!).
    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx
            && let Ok(res) = rx.try_recv()
        {
            if res.generation == self.generation {
                for mut book in res.books {
                    if !book.path.is_file() {
                        Self::delete_disk_cache_for_entry(
                            &book.path,
                            book.disk_cache_path.as_deref(),
                        );
                        continue;
                    }
                    let (len, mtime, fp) = file_stat_sig(&book.path);
                    let enc_key = current_encoding_key(&book.path);
                    if book.file_len == len
                        && book.mtime_nanos == mtime
                        && book.content_fingerprint == fp
                        && book.encoding_key == enc_key
                    {
                        let cache_path = Self::cache_file_for(&book.path);
                        book.disk_cache_path = Some(cache_path.clone());
                        if !matches!(book.status, BookIndexStatus::Empty)
                            && let Ok(json) = serde_json::to_string(&book)
                        {
                            let _ = write_atomic_verified(&cache_path, json.as_bytes());
                        }
                        book.warm_in_memory_caches();
                        self.books.insert(book.path.clone(), book);
                    }
                }
                self.revision = self.revision.wrapping_add(1);
            }
            self.in_flight = false;
            self.rx = None;
        }
    }

    /// Synchronously index a complete document and publish its disk cache immediately.
    #[allow(dead_code)]
    pub fn index_file_now(&mut self, path: &Path) -> Option<IndexedBook> {
        let mut book = build_or_continue_book_index(path, None, None)?;
        let cache_path = Self::cache_file_for(path);
        book.disk_cache_path = Some(cache_path.clone());
        if !matches!(book.status, BookIndexStatus::Empty)
            && let Ok(json) = serde_json::to_string(&book)
        {
            let _ = write_atomic_verified(&cache_path, json.as_bytes());
        }
        book.warm_in_memory_caches();
        self.books.insert(path.to_path_buf(), book.clone());
        self.revision = self.revision.wrapping_add(1);
        Some(book)
    }

    /// Trigger background incremental indexing & partial-book continuation for all existing library paths.
    /// - Prunes deleted/renamed/removed books from memory AND exact disk cache path (A33 / Q30).
    /// - Truncated-to-zero files delete old disk cache before marking Empty (A34).
    /// - Modified files (including equal-length middle edits with preserved mtime: A37) invalidate immediately.
    /// - Empty files and settled error versions never starve valid subsequent books (Q23 / A35).
    pub fn ensure_indexing(
        &mut self,
        ctx: &eframe::egui::Context,
        library_paths: &[PathBuf],
    ) {
        self.poll();

        // Prune paths removed from library OR missing on disk (Q29 / Q30 / A33)
        let existing_set: HashSet<PathBuf> = library_paths
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        let removed: Vec<PathBuf> = self
            .books
            .keys()
            .filter(|p| !existing_set.contains(*p))
            .cloned()
            .collect();
        if !removed.is_empty() {
            for p in removed {
                let prev = self.books.remove(&p);
                Self::delete_disk_cache_for_entry(
                    &p,
                    prev.as_ref().and_then(|b| b.disk_cache_path.as_deref()),
                );
            }
            self.revision = self.revision.wrapping_add(1);
        }

        if self.in_flight {
            return;
        }

        let mut todo: Vec<(PathBuf, Option<IndexedBook>)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for p in library_paths {
            if !p.is_file() || !seen.insert(canonical_path_key(p)) {
                continue;
            }
            let (len, mtime_nanos, fp) = file_stat_sig(p);
            let enc_key = current_encoding_key(p);

            // Q23 & A34: Empty files delete any previous disk cache and record Empty immediately!
            if len == 0 {
                let already_empty = self.books.get(p).is_some_and(|b| {
                    b.status == BookIndexStatus::Empty
                        && b.file_len == 0
                        && b.mtime_nanos == mtime_nanos
                });
                if !already_empty {
                    let prev = self.books.remove(p);
                    Self::delete_disk_cache_for_entry(
                        p,
                        prev.as_ref().and_then(|b| b.disk_cache_path.as_deref()),
                    );
                    self.books.insert(
                        p.clone(),
                        IndexedBook {
                            version: INDEX_SCHEMA_VERSION,
                            path: p.clone(),
                            file_len: 0,
                            mtime_nanos,
                            content_fingerprint: None,
                            encoding_key: enc_key,
                            status: BookIndexStatus::Empty,
                            total_pages: 0,
                            indexed_pages: 0,
                            is_scanned: false,
                            is_encrypted: false,
                            pages: Vec::new(),
                            disk_cache_path: None,
                            canonical_key: canonical_path_key(p),
                        },
                    );
                    self.revision = self.revision.wrapping_add(1);
                }
                continue;
            }

            if let Some(existing) = self.books.get(p) {
                let same_file = existing.file_len == len
                    && existing.mtime_nanos == mtime_nanos
                    && existing.content_fingerprint == fp
                    && existing.encoding_key == enc_key;
                if same_file && existing.is_settled_for_version() {
                    continue;
                }
                if same_file && existing.is_partial() {
                    todo.push((p.clone(), Some(existing.clone())));
                    continue;
                }
                // File changed on disk (Q12 / A37): invalidate stale entry & disk cache immediately!
                let prev = self.books.remove(p);
                Self::delete_disk_cache_for_entry(
                    p,
                    prev.as_ref().and_then(|b| b.disk_cache_path.as_deref()),
                );
                self.revision = self.revision.wrapping_add(1);
            }
            todo.push((p.clone(), None));
        }

        if todo.is_empty() {
            return;
        }

        self.in_flight = true;
        let cur_gen = self.generation;
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::Builder::new()
            .name("tocoreader-lib-search-idx".into())
            .spawn(move || {
                let mut out = Vec::new();
                for (p, partial_prev) in todo.into_iter().take(BG_DOCS_PER_BATCH) {
                    if let Some(book) =
                        build_or_continue_book_index(&p, partial_prev, Some(PDF_BG_BATCH_PAGES))
                    {
                        out.push(book);
                    }
                }
                let _ = tx.send(WorkerResult {
                    generation: cur_gen,
                    books: out,
                });
                repaint.request_repaint();
            })
            .ok();
        self.rx = Some(rx);
    }

    pub fn stats(&self, library_paths: &[PathBuf]) -> LibraryIndexStats {
        let mut s = LibraryIndexStats::default();
        let mut seen: HashSet<String> = HashSet::new();
        for p in library_paths {
            if !p.is_file() || !seen.insert(canonical_path_key(p)) {
                continue;
            }
            s.total_books += 1;
            if let Some(b) = self.books.get(p) {
                match b.status {
                    BookIndexStatus::Complete => s.indexed_books += 1,
                    BookIndexStatus::Partial { .. } => {
                        s.indexed_books += 1;
                        s.partial_books += 1;
                    }
                    BookIndexStatus::Empty => {
                        s.indexed_books += 1;
                        s.empty_books += 1;
                    }
                    BookIndexStatus::Scanned => {
                        s.indexed_books += 1;
                        s.scanned_books += 1;
                    }
                    BookIndexStatus::Encrypted => {
                        s.indexed_books += 1;
                        s.encrypted_books += 1;
                    }
                    BookIndexStatus::Error(_) => {
                        s.error_books += 1;
                    }
                }
            }
        }
        s
    }

    /// Search across all indexed closed library books (excluding `open_paths` which are searched live).
    /// - Uses single O(N) capped normalized matcher (Q14 / Q33).
    /// - Reconstructs multi-chunk logical pages seamlessly so phrases of ANY length crossing a chunk
    ///   boundary match with exact original offsets and zero duplicates (A36 / Q22)!
    pub fn search_closed_books(
        &self,
        query: &str,
        open_paths: &HashSet<PathBuf>,
        title_for: impl Fn(&Path) -> String,
        max_hits: usize,
    ) -> Vec<LibraryTextHit> {
        let q = query.trim();
        if q.is_empty() || max_hits == 0 {
            return Vec::new();
        }
        let nn = normalize_with_map(q);
        if nn.norm_chars.is_empty() {
            return Vec::new();
        }
        let open_keys: HashSet<String> = if open_paths.is_empty() {
            HashSet::new()
        } else {
            open_paths.iter().map(|p| canonical_path_key(p)).collect()
        };
        let mut out = Vec::new();
        let mut sorted_paths: Vec<&PathBuf> = self.books.keys().collect();
        sorted_paths.sort();

        for path in sorted_paths {
            let Some(book) = self.books.get(path) else {
                continue;
            };
            if book.is_encrypted || book.pages.is_empty() {
                continue;
            }
            if !open_keys.is_empty() {
                let ck = if book.canonical_key.is_empty() {
                    canonical_path_key(path)
                } else {
                    book.canonical_key.clone()
                };
                if open_keys.contains(&ck) {
                    continue;
                }
            }
            let mut title_opt: Option<String> = None;
            let mut verified_exists = false;
            let mut doc_hits = 0usize;

            let mut idx = 0usize;
            while idx < book.pages.len() {
                let per_doc_rem = 3usize.saturating_sub(doc_hits);
                let total_rem = max_hits.saturating_sub(out.len());
                let want = per_doc_rem.min(total_rem);
                if want == 0 {
                    break;
                }

                let pg_num = book.pages[idx].page;
                let mut end = idx + 1;
                while end < book.pages.len() && book.pages[end].page == pg_num {
                    end += 1;
                }

                // Single-chunk page: use pre-normalized `NormalizedText` with ZERO re-normalization & ZERO allocation on misses!
                // Multi-chunk page: join contiguous chunks seamlessly so arbitrary-length cross-boundary phrases match (A36)!
                let joined_buf: String;
                let (page_text, matches) = if end == idx + 1 {
                    let pt = &book.pages[idx].text;
                    let m = if let Some(ref nh) = book.pages[idx].normalized {
                        find_normalized_in_precomputed(nh, pt, &nn, Some(want))
                    } else {
                        let nh = normalize_with_map(pt);
                        find_normalized_in_precomputed(&nh, pt, &nn, Some(want))
                    };
                    (pt.as_str(), m)
                } else {
                    let total_bytes: usize = book.pages[idx..end].iter().map(|c| c.text.len()).sum();
                    let mut s = String::with_capacity(total_bytes);
                    for c in &book.pages[idx..end] {
                        s.push_str(&c.text);
                    }
                    joined_buf = s;
                    let nh = normalize_with_map(&joined_buf);
                    let m = find_normalized_in_precomputed(&nh, &joined_buf, &nn, Some(want));
                    (joined_buf.as_str(), m)
                };

                if !matches.is_empty() {
                    if !verified_exists {
                        if !path.is_file() {
                            break;
                        }
                        verified_exists = true;
                    }
                    let title = title_opt.get_or_insert_with(|| title_for(path)).clone();
                    let denom = book.pages[idx].page_total_chars.max(1);
                    let chars: Vec<char> = page_text.chars().collect();
                    let denom = denom.max(chars.len()).max(1);
                    for (c0, c1) in matches {
                        let y_norm = (c0 as f32 / denom as f32).clamp(0.0, 0.98);
                        let snippet = extract_snippet_from_chars(&chars, c0, c1, 24);
                        out.push(LibraryTextHit {
                            path: path.clone(),
                            doc_title: title.clone(),
                            page: pg_num,
                            y_norm,
                            snippet,
                        });
                        doc_hits += 1;
                        if out.len() >= max_hits || doc_hits >= 3 {
                            break;
                        }
                    }
                }
                idx = end;
            }
            if out.len() >= max_hits {
                break;
            }
        }
        out
    }
}

fn current_encoding_key(path: &Path) -> String {
    match DocumentKind::from_path(path) {
        Some(DocumentKind::Markdown | DocumentKind::PlainText) => {
            crate::settings::AppSettings::load()
                .encoding_for_path(path)
                .key()
                .to_owned()
        }
        _ => String::new(),
    }
}

fn file_stat_sig(path: &Path) -> (u64, u128, Option<String>) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0, None);
    };
    let len = meta.len();
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    if len == 0 {
        return (0, mtime_nanos, None);
    }
    // A37: Full SHA-256 for files <= 8 MiB guarantees equal-length middle edits with preserved mtime
    // are ALWAYS detected reliably; larger files use head+tail fingerprint.
    let fp = if len <= FULL_HASH_MAX_BYTES {
        std::fs::read(path).ok().map(|b| sha256_hex(&b))
    } else {
        compute_pdf_fingerprint(path)
    };
    (len, mtime_nanos, fp)
}

/// Pure read-only worker function — NEVER writes to disk cache!
/// Publishing to disk is strictly owned by `LibrarySearchIndex::poll()` / `index_file_now()` (A32).
fn build_or_continue_book_index(
    path: &Path,
    partial_prev: Option<IndexedBook>,
    pdf_page_batch_limit: Option<usize>,
) -> Option<IndexedBook> {
    let (file_len, mtime_nanos, fp) = file_stat_sig(path);
    let encoding_key = current_encoding_key(path);
    if file_len == 0 {
        return Some(IndexedBook {
            version: INDEX_SCHEMA_VERSION,
            path: path.to_path_buf(),
            file_len: 0,
            mtime_nanos,
            content_fingerprint: None,
            encoding_key,
            status: BookIndexStatus::Empty,
            total_pages: 0,
            indexed_pages: 0,
            is_scanned: false,
            is_encrypted: false,
            pages: Vec::new(),
            disk_cache_path: None,
            canonical_key: canonical_path_key(path),
        });
    }

    let cache_path = LibrarySearchIndex::cache_file_for(path);
    if partial_prev.is_none()
        && let Ok(text) = std::fs::read_to_string(&cache_path)
        && let Ok(mut cached) = serde_json::from_str::<IndexedBook>(&text)
        && cached.version == INDEX_SCHEMA_VERSION
        && cached.file_len == file_len
        && cached.mtime_nanos == mtime_nanos
        && cached.content_fingerprint == fp
        && cached.encoding_key == encoding_key
        && (cached.is_complete() || pdf_page_batch_limit.is_some())
    {
        cached.disk_cache_path = Some(cache_path);
        return Some(cached);
    }

    let kind = DocumentKind::from_path(path)?;
    let mut pages: Vec<IndexedPageText> = Vec::new();
    let mut is_scanned = false;
    let mut is_encrypted = false;
    let mut total_pages = 0usize;
    let mut indexed_pages = 0usize;
    let mut status = BookIndexStatus::Complete;

    match kind {
        DocumentKind::Markdown | DocumentKind::PlainText => {
            let bytes = std::fs::read(path).ok()?;
            let enc_choice = crate::flow_doc::markdown::TextEncodingChoice::from_key(&encoding_key);
            let text =
                crate::flow_doc::markdown::decode_text_bytes_with_override(&bytes, enc_choice);
            let flow = if kind == DocumentKind::Markdown {
                crate::flow_doc::markdown::parse_markdown(&text, path.parent(), None)
            } else {
                crate::flow_doc::markdown::parse_plain_text(&text, None)
            };
            total_pages = flow.page_count.max(1);
            indexed_pages = total_pages;
            collect_flow_pages_chunked(&flow, &mut pages);
        }
        DocumentKind::Epub => {
            let bytes = std::fs::read(path).ok()?;
            match crate::flow_doc::epub::parse_epub_bytes(&bytes) {
                Ok(flow) => {
                    total_pages = flow.page_count.max(1);
                    indexed_pages = total_pages;
                    collect_flow_pages_chunked(&flow, &mut pages);
                }
                Err(e) => {
                    status = BookIndexStatus::Error(e);
                }
            }
        }
        DocumentKind::Pdf => {
            let bytes = std::fs::read(path).ok()?;
            match hayro::hayro_interpret::hayro_syntax::Pdf::new(bytes) {
                Ok(pdf) => {
                    let page_list = pdf.pages();
                    total_pages = page_list.len();
                    let start_pg = partial_prev
                        .as_ref()
                        .filter(|p| {
                            p.file_len == file_len
                                && p.mtime_nanos == mtime_nanos
                                && p.content_fingerprint == fp
                        })
                        .map(|p| {
                            pages = p.pages.clone();
                            p.indexed_pages
                        })
                        .unwrap_or(0);
                    let end_pg = match pdf_page_batch_limit {
                        Some(batch) => (start_pg + batch).min(total_pages),
                        None => total_pages,
                    };
                    let settings = hayro::hayro_interpret::InterpreterSettings::default();
                    for (pg, page_obj) in page_list
                        .iter()
                        .enumerate()
                        .skip(start_pg)
                        .take(end_pg.saturating_sub(start_pg))
                    {
                        let pt = crate::pdf_engine::extract_page_text(page_obj, &settings);
                        let tr = pt.full_text.trim();
                        if !tr.is_empty() {
                            push_chunked_page_text(pg, tr, &mut pages);
                        }
                    }
                    indexed_pages = end_pg;
                    if indexed_pages < total_pages {
                        status = BookIndexStatus::Partial {
                            indexed_pages,
                            total_pages,
                        };
                    } else if pages.is_empty() && total_pages > 0 {
                        is_scanned = true;
                        status = BookIndexStatus::Scanned;
                    } else {
                        status = BookIndexStatus::Complete;
                    }
                }
                Err(hayro::hayro_interpret::hayro_syntax::LoadPdfError::Decryption(_)) => {
                    is_encrypted = true;
                    status = BookIndexStatus::Encrypted;
                }
                Err(_) => {
                    // A55: Malformed/truncated PDF is an Error, NEVER misclassified as Encrypted or Complete!
                    is_encrypted = false;
                    status = BookIndexStatus::Error("Malformed or unreadable PDF".into());
                }
            }
        }
        DocumentKind::Cbz | DocumentKind::Image => {
            is_scanned = true;
            status = BookIndexStatus::Scanned;
        }
    }

    Some(IndexedBook {
        version: INDEX_SCHEMA_VERSION,
        path: path.to_path_buf(),
        file_len,
        mtime_nanos,
        content_fingerprint: fp,
        encoding_key,
        status,
        total_pages,
        indexed_pages,
        is_scanned,
        is_encrypted,
        pages,
        disk_cache_path: None,
        canonical_key: canonical_path_key(path),
    })
}

fn collect_flow_pages_chunked(
    flow: &crate::flow_doc::FlowDocument,
    out: &mut Vec<IndexedPageText>,
) {
    let pc = flow.page_count.max(1);
    let mut grouped: Vec<String> = vec![String::new(); pc];
    for blk in &flow.blocks {
        let pg = blk.anchor().page;
        if pg >= pc {
            continue;
        }
        let t = blk.plain_text();
        let tr = t.trim();
        if !tr.is_empty() {
            let slot = &mut grouped[pg];
            if !slot.is_empty() {
                slot.push('\n');
            }
            slot.push_str(tr);
        }
    }
    // A62: Also index extracted footnotes so EPUB/Markdown footnote bodies are searchable (no silent blind spot!)
    if !flow.footnotes.is_empty() {
        let mut keys: Vec<&String> = flow.footnotes.keys().collect();
        keys.sort();
        let last_pg = pc.saturating_sub(1);
        for k in keys {
            if let Some(body) = flow.footnotes.get(k) {
                let tr = body.trim();
                if !tr.is_empty() {
                    let slot = &mut grouped[last_pg];
                    if !slot.is_empty() {
                        slot.push('\n');
                    }
                    slot.push_str(tr);
                }
            }
        }
    }
    for (pg, text) in grouped.into_iter().enumerate() {
        if text.is_empty() {
            continue;
        }
        push_chunked_page_text(pg, &text, out);
    }
}

/// Split large single-page text (e.g. > 2 MiB Markdown paragraph) into clean contiguous UTF-8 chunks (A36 / Q22).
/// Search joins chunks for multi-chunk pages on demand so cross-boundary phrases of ANY length match exactly!
fn push_chunked_page_text(page: usize, text: &str, out: &mut Vec<IndexedPageText>) {
    let total_chars = text.chars().count();
    if text.len() <= CHUNK_TARGET_BYTES {
        out.push(IndexedPageText {
            page,
            char_offset: 0,
            page_total_chars: total_chars,
            text: text.to_owned(),
            normalized: None,
        });
        return;
    }

    let mut char_bytes: Vec<usize> = Vec::with_capacity(total_chars + 1);
    for (b_idx, _) in text.char_indices() {
        char_bytes.push(b_idx);
    }
    char_bytes.push(text.len());

    let mut start_ci = 0usize;
    while start_ci < total_chars {
        let start_b = char_bytes[start_ci];
        let mut end_ci = start_ci;
        while end_ci < total_chars && char_bytes[end_ci] - start_b < CHUNK_TARGET_BYTES {
            end_ci += 1;
        }
        if end_ci == start_ci {
            end_ci = (start_ci + 1).min(total_chars);
        }
        let end_b = char_bytes[end_ci];
        out.push(IndexedPageText {
            page,
            char_offset: start_ci,
            page_total_chars: total_chars,
            text: text[start_b..end_b].to_owned(),
            normalized: None,
        });
        start_ci = end_ci;
    }
}

fn extract_snippet_from_chars(chars: &[char], c0: usize, c1: usize, pad: usize) -> String {
    let len = chars.len();
    let s = c0.saturating_sub(pad).min(len);
    let e = (c1 + pad + 12).min(len);
    let mut out = String::with_capacity(e.saturating_sub(s) + 6);
    if s > 0 {
        out.push('…');
    }
    for &ch in &chars[s..e] {
        out.push(if ch == '\n' || ch == '\r' { ' ' } else { ch });
    }
    if e < len {
        out.push('…');
    }
    out
}
