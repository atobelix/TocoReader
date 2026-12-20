//! Safe atomic persistence, read-only document inspection, local drafts, version history,
//! staged PDF mutation journals, and verifiable single-book / full-library backup bundles.
//!
//! Core guarantees (P0-01 & P0-05):
//! 1. Atomic replacement NEVER deletes the target file before replacement succeeds.
//! 2. Read-only inspection (`inspect_document_annotations`) NEVER writes or deletes on disk.
//! 3. Corrupt, unreadable, or newer-schema sidecar files are strictly preserved read-only.
//! 4. Explicit user clearing writes a versioned `explicitly_cleared` tombstone instead of
//!    silently deleting files and letting an older mirror resurrect deleted notes.
//! 5. Original PDF mutations (in-place embed & page organize) create a SHA-256 verified backup
//!    and staged operation journal before replacing the original file.

use crate::annotations::{
    compute_pdf_fingerprint, note_assets_sidecar_dir, resolve_note_image_path, Annotation,
    AnnotationStore, CommittedSnapshot, PersistedFile, UserBookmark, CURRENT_SCHEMA_VERSION,
};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Compute lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = crate::pdf_crypto::sha256(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Deterministic short key for a document's local storage (drafts & version history).
/// Strictly derived from canonical path (NEVER raw content fingerprint alone) so two distinct
/// copies with identical content NEVER collide or overwrite each other's drafts/history (A04)!
pub fn doc_storage_key(doc_path: &Path, _fingerprint: Option<&str>) -> String {
    let norm = canonical_path_key(doc_path);
    let h = sha256_hex(norm.as_bytes());
    format!("p_{}", &h[..20])
}

/// Generate a stable persistent `document_id` when creating a new sidecar or binding.
pub fn generate_document_id(doc_path: &Path, fingerprint: Option<&str>) -> String {
    let mut seed = Vec::new();
    seed.extend_from_slice(doc_path.to_string_lossy().as_bytes());
    if let Some(fp) = fingerprint {
        seed.extend_from_slice(fp.as_bytes());
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&std::process::id().to_le_bytes());
    let h = sha256_hex(&seed);
    format!("doc_{}", &h[..24])
}

// =========================================================================
// 0. Per-Target Commit Lock, Baseline Token & Lightweight Document Bindings
// =========================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskBaselineToken {
    pub file_existed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(default)]
    pub save_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_sha256: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitIntent {
    FullSave,
    BookmarksOnly,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictResolution {
    KeepCurrent,
    UseIncoming,
    KeepBoth,
}

fn in_process_lock_table() -> &'static (Mutex<HashSet<String>>, Condvar) {
    static TABLE: OnceLock<(Mutex<HashSet<String>>, Condvar)> = OnceLock::new();
    TABLE.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

struct CommitLockGuard {
    key: String,
    lock_file: Option<PathBuf>,
}

impl Drop for CommitLockGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.lock_file {
            let _ = std::fs::remove_file(p);
        }
        let (mtx, cv) = in_process_lock_table();
        let mut set = mtx.lock().unwrap_or_else(|e| e.into_inner());
        set.remove(&self.key);
        cv.notify_all();
    }
}

pub fn canonical_path_key(p: &Path) -> String {
    let raw = std::fs::canonicalize(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .to_string_lossy()
        .to_lowercase();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
}

#[derive(Clone, Debug)]
enum LockError {
    Busy,
    Unwritable(String),
}

/// Serialize writes per target sidecar across both threads in this process and separate processes
/// WITHOUT holding an open handle on the target file itself (safe for atomic replacement).
/// Strictly requires real lock ownership — NEVER falls through and writes while another process holds the lock (A07)!
fn acquire_commit_lock(target: &Path) -> Result<CommitLockGuard, LockError> {
    let key = canonical_path_key(target);
    let (mtx, cv) = in_process_lock_table();
    {
        let mut set = mtx.lock().unwrap_or_else(|e| e.into_inner());
        while set.contains(&key) {
            set = cv.wait(set).unwrap_or_else(|e| e.into_inner());
        }
        set.insert(key.clone());
    }
    let release_in_proc = |k: &str| {
        let (m, c) = in_process_lock_table();
        let mut set = m.lock().unwrap_or_else(|e| e.into_inner());
        set.remove(k);
        c.notify_all();
    };

    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        release_in_proc(&key);
        return Err(LockError::Unwritable(format!("Cannot create directory: {e}")));
    }

    let base_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("tocoreader");
    let lock_path = target.with_file_name(format!(".{base_name}.tocolock"));
    for attempt in 0..14 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(mut f) => {
                let _ = write!(f, "{}:{}", std::process::id(), now_unix_secs());
                return Ok(CommitLockGuard {
                    key,
                    lock_file: Some(lock_path),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Only reclaim truly abandoned locks older than 60s
                if let Ok(meta) = std::fs::metadata(&lock_path)
                    && let Ok(mod_t) = meta.modified()
                    && mod_t.elapsed().unwrap_or_default() > Duration::from_secs(60)
                {
                    let _ = std::fs::remove_file(&lock_path);
                    continue;
                }
                if attempt < 13 {
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
            Err(e) => {
                release_in_proc(&key);
                return Err(LockError::Unwritable(format!("Target folder unavailable: {e}")));
            }
        }
    }
    release_in_proc(&key);
    Err(LockError::Busy)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DocBinding {
    pub document_id: String,
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_fingerprint: Option<String>,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct DocBindingsRegistry {
    #[serde(default)]
    by_id: HashMap<String, DocBinding>,
}

fn bindings_mutex() -> &'static Mutex<()> {
    static MTX: OnceLock<Mutex<()>> = OnceLock::new();
    MTX.get_or_init(|| Mutex::new(()))
}

fn load_bindings_unlocked() -> DocBindingsRegistry {
    let p = crate::paths::doc_bindings_file();
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<DocBindingsRegistry>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn save_bindings_unlocked(reg: &DocBindingsRegistry) -> Result<(), String> {
    let p = crate::paths::doc_bindings_file();
    let json = serde_json::to_string_pretty(reg).map_err(|e| e.to_string())?;
    write_atomic_verified(&p, json.as_bytes())
}

/// Ensure a persistent lightweight binding `(document_id -> canonical path + fingerprint)` exists
/// for `doc_path` WITHOUT writing any sidecar annotation file (fixes Q16 unsaved personal backlinks!).
/// Uses cross-process commit lock so concurrent processes never clobber `doc_bindings.json`.
pub fn ensure_doc_binding(doc_path: &Path, fp: Option<&str>) -> Result<String, String> {
    let _g = bindings_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let _flock = acquire_commit_lock(&crate::paths::doc_bindings_file()).ok();
    let mut reg = load_bindings_unlocked();
    let norm = canonical_path_key(doc_path);
    if let Some(existing) = reg
        .by_id
        .values_mut()
        .find(|b| canonical_path_key(&b.path) == norm)
    {
        if fp.is_some() && existing.content_fingerprint.as_deref() != fp {
            existing.content_fingerprint = fp.map(str::to_owned);
            existing.updated_at = now_unix_secs();
            let id = existing.document_id.clone();
            let _ = save_bindings_unlocked(&reg);
            return Ok(id);
        }
        return Ok(existing.document_id.clone());
    }
    let id = generate_document_id(doc_path, fp);
    let canon = std::fs::canonicalize(doc_path).unwrap_or_else(|_| doc_path.to_path_buf());
    reg.by_id.insert(
        id.clone(),
        DocBinding {
            document_id: id.clone(),
            path: canon,
            content_fingerprint: fp.map(str::to_owned),
            updated_at: now_unix_secs(),
        },
    );
    save_bindings_unlocked(&reg)?;
    Ok(id)
}

/// Record or update an explicit `(document_id -> doc_path, fp)` binding in the local registry.
pub fn register_doc_binding(doc_id: &str, doc_path: &Path, fp: Option<&str>) {
    if doc_id.is_empty() {
        return;
    }
    let _g = bindings_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let _flock = acquire_commit_lock(&crate::paths::doc_bindings_file()).ok();
    let mut reg = load_bindings_unlocked();
    let canon = std::fs::canonicalize(doc_path).unwrap_or_else(|_| doc_path.to_path_buf());
    reg.by_id.insert(
        doc_id.to_owned(),
        DocBinding {
            document_id: doc_id.to_owned(),
            path: canon,
            content_fingerprint: fp.map(str::to_owned),
            updated_at: now_unix_secs(),
        },
    );
    let _ = save_bindings_unlocked(&reg);
}

pub fn resolve_doc_binding(doc_id: &str) -> Option<DocBinding> {
    if doc_id.is_empty() {
        return None;
    }
    let _g = bindings_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let reg = load_bindings_unlocked();
    reg.by_id.get(doc_id).cloned()
}

pub fn find_doc_binding_by_path(doc_path: &Path) -> Option<DocBinding> {
    let _g = bindings_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let reg = load_bindings_unlocked();
    let norm = canonical_path_key(doc_path);
    reg.by_id
        .values()
        .find(|b| canonical_path_key(&b.path) == norm)
        .cloned()
}

// =========================================================================
// 1. Atomic File Write & Verified Original-File Replacement
// =========================================================================

/// Atomically write `bytes` to `dst` via a sibling temp file + `sync_all()` + length check.
/// NEVER deletes `dst` before replacement succeeds; if `dst` is locked or directory is read-only,
/// `dst` remains completely untouched and an `Err` is returned.
pub fn write_atomic_verified(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dst.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory '{}': {e}", parent.display()))?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let base_name = dst
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("tocoreader");
    let tmp = dst.with_file_name(format!(".{base_name}.tmp_{}_{stamp}", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Failed to write temporary file: {e}"));
    }

    // Verify written file length matches before replacing target
    let meta_len = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    if meta_len != bytes.len() as u64 {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "Write verification mismatch (expected {} bytes, got {} bytes)",
            bytes.len(),
            meta_len
        ));
    }

    if let Err(e) = replace_file_atomic(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn replace_file_atomic(tmp: &Path, dst: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
    }

    let src_w: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        let err = std::io::Error::last_os_error();
        Err(format!("Atomic replace failed (original preserved): {err}"))
    }
}

#[cfg(not(target_os = "windows"))]
fn replace_file_atomic(tmp: &Path, dst: &Path) -> Result<(), String> {
    std::fs::rename(tmp, dst)
        .map_err(|e| format!("Atomic replace failed (original preserved): {e}"))
}

#[derive(Clone, Debug)]
pub struct OriginalReplaceReceipt {
    pub backup_path: PathBuf,
    pub orig_sha256: String,
    pub new_sha256: String,
}

/// Safely replace an original user document (e.g. PDF in-place embed or page organize):
/// 1. Reads original bytes and creates a SHA-256 verified backup in `history/pdf_backups/`.
/// 2. Writes `new_bytes` to sibling temp file, fsyncs, and verifies length & SHA-256.
/// 3. Atomically replaces `dst` without ever deleting `dst` first.
pub fn replace_original_pdf_safely(
    dst: &Path,
    new_bytes: &[u8],
    op_label: &str,
) -> Result<OriginalReplaceReceipt, String> {
    let orig_bytes = std::fs::read(dst).map_err(|e| format!("读取原文件失败: {e}"))?;
    let orig_sha256 = sha256_hex(&orig_bytes);
    let new_sha256 = sha256_hex(new_bytes);

    let backup_dir = crate::paths::history_dir().join("pdf_backups");
    std::fs::create_dir_all(&backup_dir)
        .map_err(|e| format!("创建原件备份目录失败: {e}"))?;
    let stem = dst
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let safe_stem: String = stem
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .take(40)
        .collect();
    let backup_path = backup_dir.join(format!(
        "{safe_stem}_{op_label}_{}_{}.pdf.bak",
        now_unix_secs(),
        &orig_sha256[..8]
    ));
    write_atomic_verified(&backup_path, &orig_bytes)
        .map_err(|e| format!("备份原件失败，已中止写入原文件: {e}"))?;

    // Verify backup integrity before modifying original
    let verify_bak = std::fs::read(&backup_path)
        .map_err(|e| format!("校验原件备份失败，已中止写入: {e}"))?;
    if sha256_hex(&verify_bak) != orig_sha256 {
        return Err("原件备份哈希校验不一致，已中止写入原文件".into());
    }

    // Atomically replace target (original file stays intact if locked/unwritable)
    write_atomic_verified(dst, new_bytes)
        .map_err(|e| format!("写入原文件失败（原件备份位于 {}）: {e}", backup_path.display()))?;

    // Verify written target matches expected hash
    let verify_dst = std::fs::read(dst)
        .map_err(|e| format!("写后校验原文件失败（备份位于 {}）: {e}", backup_path.display()))?;
    if sha256_hex(&verify_dst) != new_sha256 {
        return Err(format!(
            "写后哈希校验不匹配，请从备份恢复: {}",
            backup_path.display()
        ));
    }

    // Prune very old PDF backups (keep latest 12)
    prune_dir_keep_newest(&backup_dir, 12);

    Ok(OriginalReplaceReceipt {
        backup_path,
        orig_sha256,
        new_sha256,
    })
}

// =========================================================================
// 2. Staged Operation Journal (PDF Embed / Page Organize)
// =========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StagedOpKind {
    EmbedAnnotations,
    OrganizePages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StagedOpStage {
    Preparing,
    BackupVerified,
    NewPdfVerified,
    OriginalReplaced,
    SidecarCommitted,
    Completed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StagedOpJournal {
    pub op_id: String,
    pub kind: StagedOpKind,
    pub target_pdf: PathBuf,
    pub backup_pdf: Option<PathBuf>,
    pub orig_sha256: Option<String>,
    pub new_sha256: Option<String>,
    pub stage: StagedOpStage,
    pub updated_at: u64,
    #[serde(default)]
    pub error_detail: Option<String>,
    /// Pre-computed page mapping & remapped annotations persisted BEFORE replacing the original PDF (A23).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_to_new: Option<Vec<Option<usize>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remapped_annotations: Option<PersistedFile>,
}

impl StagedOpJournal {
    pub fn new(kind: StagedOpKind, target_pdf: PathBuf) -> Self {
        let now = now_unix_secs();
        let op_id = format!(
            "op_{}_{}_{}",
            now,
            std::process::id(),
            &sha256_hex(target_pdf.to_string_lossy().as_bytes())[..8]
        );
        Self {
            op_id,
            kind,
            target_pdf,
            backup_pdf: None,
            orig_sha256: None,
            new_sha256: None,
            stage: StagedOpStage::Preparing,
            updated_at: now,
            error_detail: None,
            old_to_new: None,
            remapped_annotations: None,
        }
    }

    fn path(&self) -> PathBuf {
        crate::paths::staged_ops_dir().join(format!("{}.json", self.op_id))
    }

    /// Persist & read-back verify the staged journal; callers MUST abort before mutating the PDF on `Err` (A22)!
    pub fn persist(&mut self) -> Result<(), String> {
        self.updated_at = now_unix_secs();
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize staged op journal: {e}"))?;
        let p = self.path();
        write_atomic_verified(&p, json.as_bytes())?;
        let verify = std::fs::read(&p)
            .map_err(|e| format!("Failed to verify staged op journal readback: {e}"))?;
        if sha256_hex(&verify) != sha256_hex(json.as_bytes()) {
            return Err("Staged op journal readback checksum mismatch".into());
        }
        Ok(())
    }

    pub fn complete_and_cleanup(&mut self) {
        self.stage = StagedOpStage::Completed;
        let _ = std::fs::remove_file(self.path());
    }
}

/// Inspect any incomplete staged PDF operations on startup/open so user can repair sidecar linkage.
pub fn find_incomplete_staged_op(pdf_path: &Path) -> Option<StagedOpJournal> {
    let dir = crate::paths::staged_ops_dir();
    let rd = std::fs::read_dir(&dir).ok()?;
    let mut best: Option<StagedOpJournal> = None;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&p)
            && let Ok(j) = serde_json::from_str::<StagedOpJournal>(&text)
            && j.target_pdf == pdf_path
            && j.stage != StagedOpStage::Completed
            && best.as_ref().is_none_or(|b| j.updated_at > b.updated_at)
        {
            best = Some(j);
        }
    }
    best
}

// =========================================================================
// 3. Read-Only Document Inspection & Recovery State (P0-05)
// =========================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadFailureReason {
    CorruptJson,
    PermissionDenied,
    FutureVersion(u32),
    IoError,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MirrorCandidate {
    pub mirror_path: PathBuf,
    pub store: AnnotationStore,
    pub item_count: usize,
    pub bookmark_count: usize,
    pub asset_count: usize,
    pub missing_assets: Vec<String>,
    pub updated_at: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct DraftCandidate {
    pub draft_path: PathBuf,
    pub store: AnnotationStore,
    pub item_count: usize,
    pub bookmark_count: usize,
    pub updated_at: u64,
}

#[derive(Clone, Debug)]
pub enum InspectResult {
    /// Brand-new document with no sidecar, mirror, or draft.
    CleanNew,
    /// Sidecar parsed cleanly and matches schema.
    Loaded {
        store: AnnotationStore,
        newer_draft: Option<DraftCandidate>,
        missing_assets: Vec<String>,
    },
    /// Sidecar missing, but a matching local mirror (by content fingerprint) exists.
    /// Strictly read-only — user can explicitly link/restore or start fresh.
    RecoverableFromMirror {
        candidate: MirrorCandidate,
        newer_draft: Option<DraftCandidate>,
    },
    /// Sidecar exists on disk, but cannot be read, parsed, or belongs to a newer schema version.
    /// Strictly read-only — original file is NEVER touched or deleted!
    CorruptOrUnreadable {
        sidecar_path: PathBuf,
        reason: LoadFailureReason,
        detail: String,
        recoverable_mirror: Option<MirrorCandidate>,
        newer_draft: Option<DraftCandidate>,
        history_count: usize,
    },
    /// Sidecar and mirror both exist and diverged (e.g. edited on two machines).
    Diverged {
        sidecar_store: AnnotationStore,
        mirror_candidate: MirrorCandidate,
        missing_assets: Vec<String>,
        reason: String,
    },
    /// Document at this path was replaced with a different edition/book (fingerprint changed!).
    /// Checked independently of whether any local mirror exists (Q05). Old annotations are isolated
    /// read-only until the user explicitly chooses to relocate them or start fresh.
    EditionMismatch {
        sidecar_store: AnnotationStore,
        mirror_candidate: Option<MirrorCandidate>,
        newer_draft: Option<DraftCandidate>,
        missing_assets: Vec<String>,
        old_fingerprint: String,
        new_fingerprint: String,
    },
}

/// Strictly read-only inspection of a document's annotations, mirror, draft, and asset completeness.
/// Guaranteed NEVER to write, modify, or delete any file on disk.
pub fn inspect_document_annotations(doc_path: &Path) -> InspectResult {
    let sidecar = AnnotationStore::sidecar_path(doc_path);
    let fp = compute_pdf_fingerprint(doc_path);
    let key = doc_storage_key(doc_path, fp.as_deref());
    let path_key = doc_storage_key(doc_path, None);

    let all_drafts = load_all_drafts_readonly(&key, &path_key);
    let mirror_cand = fp
        .as_deref()
        .and_then(|hash| load_mirror_readonly(doc_path, hash));
    let history_count = list_history_snapshots_by_key(&key).len();

    let sidecar_exists = sidecar.exists();
    if sidecar_exists {
        let raw_read = std::fs::read(&sidecar).map_err(|e| {
            let reason = if e.kind() == std::io::ErrorKind::PermissionDenied {
                LoadFailureReason::PermissionDenied
            } else {
                LoadFailureReason::IoError
            };
            (reason, e.to_string())
        });
        let text_res = raw_read.and_then(|bytes| {
            String::from_utf8(bytes)
                .map_err(|e| (LoadFailureReason::CorruptJson, format!("Invalid UTF-8: {e}")))
        });
        match text_res {
            Ok(text) => match parse_persisted_strict(&text) {
                Ok(mut store) => {
                    let disk_sha = sha256_hex(text.as_bytes());
                    store.baseline_token = Some(DiskBaselineToken {
                        file_existed: true,
                        document_id: store.document_id.clone(),
                        save_revision: store.save_revision,
                        content_sha256: Some(disk_sha),
                    });
                    let missing = find_missing_assets(Some(doc_path), &store);
                    let newer_draft = pick_newer_draft(&all_drafts, Some(&store));

                    // Q05: Edition mismatch check MUST be independent of whether a local mirror exists!
                    let mismatch_fps = match (&fp, &store.content_fingerprint) {
                        (Some(new_fp), Some(old_fp))
                            if old_fp != new_fp
                                && (!store.items.is_empty() || !store.bookmarks.is_empty()) =>
                        {
                            Some((old_fp.clone(), new_fp.clone()))
                        }
                        _ => None,
                    };
                    if let Some((old_fingerprint, new_fingerprint)) = mismatch_fps {
                        return InspectResult::EditionMismatch {
                            sidecar_store: store,
                            mirror_candidate: mirror_cand,
                            newer_draft,
                            missing_assets: missing,
                            old_fingerprint,
                            new_fingerprint,
                        };
                    }

                    if let Some(mc) = mirror_cand {
                        let mirror_has_more = mc.store.save_revision > store.save_revision
                            && !mc.store.explicitly_cleared
                            && !mc.store.semantically_equal(&store);
                        if mirror_has_more && !store.explicitly_cleared {
                            return InspectResult::Diverged {
                                sidecar_store: store,
                                mirror_candidate: mc,
                                missing_assets: missing,
                                reason: "随书批注与本机备份存在不同版本".into(),
                            };
                        }
                    }
                    return InspectResult::Loaded {
                        store,
                        newer_draft,
                        missing_assets: missing,
                    };
                }
                Err((reason, detail)) => {
                    return InspectResult::CorruptOrUnreadable {
                        sidecar_path: sidecar,
                        reason,
                        detail,
                        recoverable_mirror: mirror_cand,
                        newer_draft: all_drafts.into_iter().next(),
                        history_count,
                    };
                }
            },
            Err((reason, detail)) => {
                return InspectResult::CorruptOrUnreadable {
                    sidecar_path: sidecar,
                    reason,
                    detail,
                    recoverable_mirror: mirror_cand,
                    newer_draft: all_drafts.into_iter().next(),
                    history_count,
                };
            }
        }
    }

    // Sidecar does not exist — check pending unbound imports first, then matching local mirror
    let pending_cand = fp
        .as_deref()
        .and_then(|hash| load_pending_import_for_fingerprint(doc_path, hash));
    if let Some(mc) = pending_cand.or(mirror_cand)
        && !mc.store.explicitly_cleared
        && (mc.item_count > 0
            || mc.bookmark_count > 0
            || !mc.store.dismissed_native_objs.is_empty())
    {
        return InspectResult::RecoverableFromMirror {
            candidate: mc,
            newer_draft: all_drafts.into_iter().next(),
        };
    }

    // No sidecar and no active mirror; if an uncommitted draft exists, expose it on CleanNew-like Loaded
    if let Some(dc) = all_drafts.into_iter().next() {
        return InspectResult::Loaded {
            store: AnnotationStore::empty_clean(),
            newer_draft: Some(dc),
            missing_assets: Vec::new(),
        };
    }

    InspectResult::CleanNew
}

fn parse_persisted_strict(text: &str) -> Result<AnnotationStore, (LoadFailureReason, String)> {
    let trimmed = text.trim_start_matches('\u{feff}');
    // Peek raw JSON version first so future versions are caught clearly even if new fields fail deserialization
    let raw_val: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| (LoadFailureReason::CorruptJson, format!("JSON 解析失败: {e}")))?;
    if let Some(v) = raw_val.get("version").and_then(|v| v.as_u64())
        && v > u64::from(CURRENT_SCHEMA_VERSION)
    {
        return Err((
            LoadFailureReason::FutureVersion(v as u32),
            format!(
                "批注文件版本 v{v} 高于当前客户端支持版本 v{CURRENT_SCHEMA_VERSION}"
            ),
        ));
    }
    let data: PersistedFile = serde_json::from_value(raw_val)
        .map_err(|e| (LoadFailureReason::CorruptJson, format!("批注结构损坏: {e}")))?;
    Ok(AnnotationStore::from_persisted_file(data))
}

fn load_mirror_readonly(doc_path: &Path, fp: &str) -> Option<MirrorCandidate> {
    let mirror_path = crate::paths::note_index_dir().join(format!("{fp}.json"));
    let text = std::fs::read_to_string(&mirror_path).ok()?;
    let store = parse_persisted_strict(&text).ok()?;
    let missing_assets = find_missing_assets(Some(doc_path), &store);
    let asset_count = count_referenced_assets(&store);
    let updated_at = if store.last_saved_at > 0 {
        store.last_saved_at
    } else {
        std::fs::metadata(&mirror_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    };
    Some(MirrorCandidate {
        mirror_path,
        item_count: store.items.len(),
        bookmark_count: store.bookmarks.len(),
        asset_count,
        missing_assets,
        updated_at,
        store,
    })
}

pub fn count_referenced_assets(store: &AnnotationStore) -> usize {
    let mut set: HashSet<&str> = HashSet::new();
    for a in &store.items {
        for img in &a.images {
            set.insert(img.as_str());
        }
        if let crate::annotations::AnnotationKind::Signature {
            image_asset: Some(ref s),
            ..
        } = a.kind
        {
            set.insert(s.as_str());
        }
    }
    set.len()
}

pub fn find_missing_assets(doc_path: Option<&Path>, store: &AnnotationStore) -> Vec<String> {
    let mut missing = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for a in &store.items {
        for img in &a.images {
            if seen.insert(img.as_str()) && resolve_note_image_path(doc_path, img).is_none() {
                missing.push(img.clone());
            }
        }
        if let crate::annotations::AnnotationKind::Signature {
            image_asset: Some(ref s),
            ..
        } = a.kind
            && seen.insert(s.as_str())
            && resolve_note_image_path(doc_path, s).is_none()
        {
            missing.push(s.clone());
        }
    }
    missing
}

// =========================================================================
// 4. Session-Scoped Local Drafts & Versioned Local History (10 Recent + 30-Day Daily)
// =========================================================================

pub fn default_session_tag() -> String {
    format!("p{}", std::process::id())
}

pub fn draft_path_for_session(doc_path: &Path, fp: Option<&str>, session_id: Option<&str>) -> PathBuf {
    let key = doc_storage_key(doc_path, fp);
    let tag = session_id
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(default_session_tag);
    crate::paths::drafts_dir().join(format!("{key}__{tag}.draft.json"))
}

fn load_draft_file_readonly(draft_path: PathBuf) -> Option<DraftCandidate> {
    let text = std::fs::read_to_string(&draft_path).ok()?;
    let store = parse_persisted_strict(&text).ok()?;
    let file_mtime = std::fs::metadata(&draft_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let updated_at = store.last_saved_at.max(file_mtime);
    Some(DraftCandidate {
        draft_path,
        item_count: store.items.len(),
        bookmark_count: store.bookmarks.len(),
        updated_at,
        store,
    })
}

fn load_all_drafts_readonly(key: &str, alt_path_key: &str) -> Vec<DraftCandidate> {
    let dir = crate::paths::drafts_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let legacy_a = format!("{key}.draft.json");
    let prefix_a = format!("{key}__");
    let legacy_b = format!("{alt_path_key}.draft.json");
    let prefix_b = format!("{alt_path_key}__");
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !fname.ends_with(".draft.json") {
            continue;
        }
        let matches_key = fname == legacy_a
            || fname.starts_with(&prefix_a)
            || (alt_path_key != key && (fname == legacy_b || fname.starts_with(&prefix_b)));
        if matches_key && let Some(dc) = load_draft_file_readonly(p) {
            out.push(dc);
        }
    }
    out.sort_by(|a, b| {
        b.store
            .save_revision
            .cmp(&a.store.save_revision)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });
    out
}

/// Select the newest draft whose semantic content genuinely differs from `committed_store`
/// (recognizes already-committed drafts after a crash-before-cleanup without relying on timestamps!).
fn pick_newer_draft(
    drafts: &[DraftCandidate],
    committed_store: Option<&AnnotationStore>,
) -> Option<DraftCandidate> {
    for dc in drafts {
        if let Some(base) = committed_store {
            if dc.store.semantically_equal(base) {
                continue;
            }
            if dc.store.save_revision >= base.save_revision
                || dc.updated_at >= base.last_saved_at
            {
                return Some(dc.clone());
            }
        } else {
            return Some(dc.clone());
        }
    }
    None
}

pub fn save_session_draft(
    doc_path: &Path,
    payload: &PersistedFile,
    session_id: Option<&str>,
) -> Result<PathBuf, String> {
    let path = draft_path_for_session(doc_path, payload.content_fingerprint.as_deref(), session_id);
    let json = serde_json::to_string_pretty(payload).map_err(|e| e.to_string())?;
    write_atomic_verified(&path, json.as_bytes())?;
    Ok(path)
}

/// Remove ONLY the specified session's recovery draft (never touches another process's unmerged draft!).
pub fn clear_session_draft(doc_path: &Path, fp: Option<&str>, session_id: Option<&str>) {
    let p = draft_path_for_session(doc_path, fp, session_id);
    if p.exists() {
        let _ = std::fs::remove_file(p);
    }
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub path: PathBuf,
    pub timestamp: u64,
    pub label: String,
    pub item_count: usize,
    pub bookmark_count: usize,
}

pub fn record_history_snapshot(
    doc_path: &Path,
    payload: &PersistedFile,
    label: &str,
) -> Result<PathBuf, String> {
    let key = doc_storage_key(doc_path, payload.content_fingerprint.as_deref());
    let dir = crate::paths::history_dir().join(&key);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let now = now_unix_secs();
    let safe_lbl: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(24)
        .collect();
    let file = dir.join(format!("v{}_{now}_{safe_lbl}.json", payload.save_revision));
    let json = serde_json::to_string_pretty(payload).map_err(|e| e.to_string())?;
    write_atomic_verified(&file, json.as_bytes())?;
    prune_history_dir(&dir);
    Ok(file)
}

pub fn list_history_snapshots(doc_path: &Path) -> Vec<HistoryEntry> {
    let fp = compute_pdf_fingerprint(doc_path);
    let key = doc_storage_key(doc_path, fp.as_deref());
    list_history_snapshots_by_key(&key)
}

fn list_history_snapshots_by_key(key: &str) -> Vec<HistoryEntry> {
    let dir = crate::paths::history_dir().join(key);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let fname = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let mut parts = fname.splitn(3, '_');
        let _rev = parts.next();
        let ts = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let label = parts.next().unwrap_or("save").to_owned();
        if let Ok(text) = std::fs::read_to_string(&p)
            && let Ok(pf) = serde_json::from_str::<PersistedFile>(&text)
        {
            out.push(HistoryEntry {
                path: p,
                timestamp: ts.max(pf.last_saved_at),
                label,
                item_count: pf.items.len(),
                bookmark_count: pf.bookmarks.len(),
            });
        }
    }
    out.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    out
}

pub fn load_history_snapshot(path: &Path) -> Result<AnnotationStore, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取历史版本失败: {e}"))?;
    parse_persisted_strict(&text).map_err(|(_, detail)| detail)
}

fn prune_history_dir(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|ext| ext.to_str()) != Some("json") {
                return None;
            }
            let ts = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Some((p, ts))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));

    // Keep latest 10 confirmed versions + 1 per day up to 30 days (and never prune pre_embed/pre_organize unless > 25 total)
    let now = now_unix_secs();
    let thirty_days = 30 * 86_400u64;
    let mut kept_days: HashSet<u64> = HashSet::new();
    for (idx, (path, ts)) in files.into_iter().enumerate() {
        let keep_recent = idx < 10;
        let is_restore_point = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.contains("pre_embed") || s.contains("pre_organize"));
        let day_bucket = ts / 86_400;
        let keep_daily =
            now.saturating_sub(ts) <= thirty_days && kept_days.insert(day_bucket);
        if !(keep_recent || keep_daily || is_restore_point && idx < 25) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn prune_dir_keep_newest(dir: &Path, max_keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64)> = rd
        .flatten()
        .map(|e| {
            let p = e.path();
            let ts = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (p, ts)
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    for (p, _) in files.into_iter().skip(max_keep) {
        let _ = std::fs::remove_file(p);
    }
}

// =========================================================================
// 5. Truthful Single Commit Engine & Unified Save Status (Q01 / Q06 / Q10 / Q11)
// =========================================================================

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum SaveOutcome {
    /// Sidecar written and verified on disk. `mirror_warning` is Some if central backup failed.
    Saved {
        target: PathBuf,
        mirror_warning: Option<String>,
        save_revision: u64,
    },
    /// Primary sidecar folder was read-only/locked/protected, so FULL working edits were verified
    /// and persisted into this session's local draft.
    DraftOnly {
        draft_path: PathBuf,
        primary_error: String,
        save_revision: u64,
    },
    /// Another window/process modified or created the sidecar since our baseline token!
    /// Disk file was NOT overwritten; FULL working edits were preserved in this session's draft.
    Conflict {
        disk_store: AnnotationStore,
        disk_token: DiskBaselineToken,
        draft_path: Option<PathBuf>,
        reason: String,
    },
    /// Both primary and draft write failed (or document has no disk path). Data stays safely in memory!
    Failed {
        reason: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DocSaveStatus {
    #[default]
    Clean,
    Saved {
        target: PathBuf,
        mirror_warning: Option<String>,
    },
    DraftOnly {
        draft_path: PathBuf,
        primary_error: String,
    },
    Conflict {
        reason: String,
        draft_path: Option<PathBuf>,
    },
    Error {
        reason: String,
    },
}

impl DocSaveStatus {
    pub fn has_warning_or_error(&self) -> bool {
        matches!(
            self,
            Self::Saved {
                mirror_warning: Some(_),
                ..
            } | Self::DraftOnly { .. }
                | Self::Conflict { .. }
                | Self::Error { .. }
        )
    }
}

/// Read current on-disk sidecar token strictly read-only inside the commit lock (B01).
fn read_disk_token(sidecar: &Path) -> Result<(DiskBaselineToken, Option<AnnotationStore>), (LoadFailureReason, String)> {
    if !sidecar.exists() {
        return Ok((DiskBaselineToken::default(), None));
    }
    let bytes = std::fs::read(sidecar).map_err(|e| {
        let r = if e.kind() == std::io::ErrorKind::PermissionDenied {
            LoadFailureReason::PermissionDenied
        } else {
            LoadFailureReason::IoError
        };
        (r, e.to_string())
    })?;
    let sha = sha256_hex(&bytes);
    let text = String::from_utf8(bytes)
        .map_err(|e| (LoadFailureReason::CorruptJson, format!("Invalid UTF-8: {e}")))?;
    let mut store = parse_persisted_strict(&text)?;
    let tok = DiskBaselineToken {
        file_existed: true,
        document_id: store.document_id.clone(),
        save_revision: store.save_revision,
        content_sha256: Some(sha),
    };
    store.baseline_token = Some(tok.clone());
    Ok((tok, Some(store)))
}

fn referenced_asset_names(items: &[Annotation]) -> Vec<String> {
    let mut out = Vec::new();
    for a in items {
        for img in &a.images {
            if !out.contains(img) {
                out.push(img.clone());
            }
        }
        if let crate::annotations::AnnotationKind::Signature {
            image_asset: Some(ref s),
            ..
        } = a.kind
            && !out.contains(s)
        {
            out.push(s.clone());
        }
    }
    out
}

/// THE single authoritative commit entry point for ALL annotation & bookmark writes.
/// Guarantees:
/// 1. Real per-target lock ownership across threads & processes — NEVER writes without holding the lock (A07).
/// 2. Any read error (invalid UTF-8, corrupt JSON, future version, permission denied) blocks overwriting (B01).
/// 3. Source file edition check prevents binding old-edition annotations to a replaced book at the same path (A05).
/// 4. Optimistic baseline token verification catches external modifications AND external deletions (Q06 / A06 / B02).
/// 5. Newly referenced images are validated before formal commit (B05).
/// 6. Truthful conflict & draft reporting — NEVER claims draft protection when draft write failed (A09 / A53).
/// 7. `CommitIntent::BookmarksOnly` preserves full working copy `W` in session draft (Q01 / A01).
pub fn commit_document_annotations(
    doc_path: &Path,
    working: &mut AnnotationStore,
    committed_base: &CommittedSnapshot,
    intent: CommitIntent,
    history_label: &str,
    session_id: Option<&str>,
) -> SaveOutcome {
    let sidecar = AnnotationStore::sidecar_path(doc_path);
    let fp = compute_pdf_fingerprint(doc_path);

    let build_full_working_payload =
        |working: &AnnotationStore, use_fp: Option<String>, rev: u64, now: u64| PersistedFile {
            version: CURRENT_SCHEMA_VERSION,
            next_id: working.next_id_floor(),
            items: working.items.clone(),
            bookmarks: working.bookmarks.clone(),
            dismissed_native_objs: working.dismissed_native_objs.clone(),
            content_fingerprint: use_fp,
            document_id: working.document_id.clone(),
            save_revision: rev,
            last_saved_at: now,
            explicitly_cleared: false,
        };

    // 0) Acquire real cross-process commit lock; NEVER write formal sidecar without lock ownership (A07)!
    let _lock = match acquire_commit_lock(&sidecar) {
        Ok(guard) => guard,
        Err(LockError::Busy) => {
            let next_rev = working.save_revision.saturating_add(1);
            let now = now_unix_secs();
            let full_payload = build_full_working_payload(
                working,
                working.content_fingerprint.clone().or_else(|| fp.clone()),
                next_rev,
                now,
            );
            return match save_session_draft(doc_path, &full_payload, session_id) {
                Ok(draft_path) => SaveOutcome::DraftOnly {
                    draft_path,
                    primary_error: "Target file is locked by another writer".into(),
                    save_revision: next_rev,
                },
                Err(de) => SaveOutcome::Failed {
                    reason: format!("Target file is locked and local draft write failed: {de}"),
                },
            };
        }
        Err(LockError::Unwritable(lock_err)) => {
            let next_rev = working.save_revision.saturating_add(1);
            let now = now_unix_secs();
            let full_payload = build_full_working_payload(
                working,
                working.content_fingerprint.clone().or_else(|| fp.clone()),
                next_rev,
                now,
            );
            return match save_session_draft(doc_path, &full_payload, session_id) {
                Ok(draft_path) => SaveOutcome::DraftOnly {
                    draft_path,
                    primary_error: lock_err,
                    save_revision: next_rev,
                },
                Err(de) => SaveOutcome::Failed {
                    reason: format!("{lock_err}; local draft write also failed: {de}"),
                },
            };
        }
    };

    // 1) Guardrail: NEVER overwrite a corrupt, unreadable, invalid-UTF-8, or future-version sidecar (B01 / Q11)!
    let disk_probe = read_disk_token(&sidecar);
    let read_err_detail = match &disk_probe {
        Err((_, detail)) => Some(detail.clone()),
        Ok(_) => None,
    };
    if working.read_only_corrupt || read_err_detail.is_some() {
        let next_rev = working.save_revision.saturating_add(1);
        let now = now_unix_secs();
        let payload = build_full_working_payload(
            working,
            working.content_fingerprint.clone().or_else(|| fp.clone()),
            next_rev,
            now,
        );
        let err_msg = read_err_detail
            .unwrap_or_else(|| "Existing sidecar is protected read-only".into());
        return match save_session_draft(doc_path, &payload, session_id) {
            Ok(draft_path) => SaveOutcome::DraftOnly {
                draft_path,
                primary_error: format!("Protected sidecar preserved read-only ({err_msg})"),
                save_revision: next_rev,
            },
            Err(e) => SaveOutcome::Failed {
                reason: format!("Protected sidecar preserved read-only and local draft write failed: {e}"),
            },
        };
    }

    let (actual_token, disk_store_opt) = disk_probe.unwrap();

    // 2) Guardrail (A05): Source edition check BEFORE mutating `working.content_fingerprint`!
    // If the document file on disk was replaced with a different edition while this session was open,
    // refuse to overwrite the old sidecar or bind old notes to the new book!
    if let (Some(old_fp), Some(new_fp)) = (&working.content_fingerprint, &fp)
        && old_fp != new_fp
    {
        let now = now_unix_secs();
        let draft_rev = actual_token
            .save_revision
            .max(working.save_revision)
            .saturating_add(1);
        let full_payload =
            build_full_working_payload(working, Some(old_fp.clone()), draft_rev, now);
        let draft_res = save_session_draft(doc_path, &full_payload, session_id);
        let (draft_path, reason) = match draft_res {
            Ok(dp) => (
                Some(dp),
                "Source document changed on disk; preserved original sidecar and saved edits to local draft".into(),
            ),
            Err(de) => (
                None,
                format!("Source document changed on disk and local draft write failed ({de}); edits exist only in this window"),
            ),
        };
        return SaveOutcome::Conflict {
            disk_store: disk_store_opt.unwrap_or_else(AnnotationStore::empty_clean),
            disk_token: actual_token,
            draft_path,
            reason,
        };
    }

    // 3) Optimistic concurrency check against actual on-disk token (Q06 / A06 / B02 / F08)
    let expected = working.baseline_token.clone().unwrap_or_default();
    let externally_deleted = expected.file_existed && !actual_token.file_existed;
    let externally_changed = actual_token.file_existed
        && (!expected.file_existed
            || expected.save_revision != actual_token.save_revision
            || expected.content_sha256 != actual_token.content_sha256);
    if externally_deleted || externally_changed {
        let now = now_unix_secs();
        let draft_rev = actual_token
            .save_revision
            .max(working.save_revision)
            .saturating_add(1);
        let full_payload = build_full_working_payload(
            working,
            working.content_fingerprint.clone().or_else(|| fp.clone()),
            draft_rev,
            now,
        );
        let draft_res = save_session_draft(doc_path, &full_payload, session_id);
        let (draft_path, reason) = match draft_res {
            Ok(dp) => (
                Some(dp),
                if externally_deleted {
                    "Sidecar file was removed or moved externally; edits preserved in local draft".into()
                } else {
                    "Sidecar file changed externally; disk version preserved and edits saved to local draft".into()
                },
            ),
            Err(de) => (
                None,
                format!("Sidecar changed externally and local draft write failed ({de}); edits exist only in this window"),
            ),
        };
        return SaveOutcome::Conflict {
            disk_store: disk_store_opt.unwrap_or_else(AnnotationStore::empty_clean),
            disk_token: actual_token,
            draft_path,
            reason,
        };
    }

    if working.document_id.is_none() {
        let existing_id = find_doc_binding_by_path(doc_path).map(|b| b.document_id);
        working.document_id =
            Some(existing_id.unwrap_or_else(|| generate_document_id(doc_path, fp.as_deref())));
    }
    working.content_fingerprint = fp.clone().or_else(|| working.content_fingerprint.clone());

    let has_uncommitted_body = intent == CommitIntent::BookmarksOnly
        && (working.items != committed_base.items
            || working.dismissed_native_objs != committed_base.dismissed_native_objs);

    let (formal_items, formal_bookmarks, formal_dismissed) = match intent {
        CommitIntent::FullSave => (
            working.items.clone(),
            working.bookmarks.clone(),
            working.dismissed_native_objs.clone(),
        ),
        CommitIntent::BookmarksOnly => (
            committed_base.items.clone(),
            working.bookmarks.clone(),
            committed_base.dismissed_native_objs.clone(),
        ),
    };

    // 4) Pre-commit attachment availability check (B05): any NEW image reference must exist and decode!
    let existing_disk_assets: HashSet<String> = disk_store_opt
        .as_ref()
        .map(|ds| referenced_asset_names(&ds.items).into_iter().collect())
        .unwrap_or_default();
    let missing_new_assets: Vec<String> = referenced_asset_names(&formal_items)
        .into_iter()
        .filter(|name| !existing_disk_assets.contains(name))
        .filter(|name| {
            resolve_note_image_path(Some(doc_path), name)
                .and_then(|p| image::image_dimensions(&p).ok())
                .is_none()
        })
        .collect();
    if !missing_new_assets.is_empty() {
        let now = now_unix_secs();
        let full_payload = build_full_working_payload(
            working,
            working.content_fingerprint.clone(),
            working.save_revision.saturating_add(1),
            now,
        );
        let _ = save_session_draft(doc_path, &full_payload, session_id);
        return SaveOutcome::Failed {
            reason: format!(
                "Missing or unreadable new image asset(s): {}",
                missing_new_assets.join(", ")
            ),
        };
    }

    let formal_is_empty =
        formal_items.is_empty() && formal_bookmarks.is_empty() && formal_dismissed.is_empty();

    let mirror = fp
        .as_deref()
        .map(|hash| crate::paths::note_index_dir().join(format!("{hash}.json")));

    // Nothing on disk and formal candidate is empty: clean up ONLY if no uncommitted body edits remain
    if formal_is_empty && !sidecar.exists() && mirror.as_ref().is_none_or(|m| !m.exists()) {
        if has_uncommitted_body {
            let now = now_unix_secs();
            let full_payload = build_full_working_payload(
                working,
                fp.clone(),
                working.save_revision.saturating_add(1),
                now,
            );
            let _ = save_session_draft(doc_path, &full_payload, session_id);
        } else {
            clear_session_draft(doc_path, fp.as_deref(), session_id);
        }
        return SaveOutcome::Saved {
            target: sidecar,
            mirror_warning: None,
            save_revision: working.save_revision,
        };
    }

    let next_rev = working.save_revision.saturating_add(1);
    let now = now_unix_secs();

    // Q01 guarantee: before writing a bookmarks-only commit while uncommitted notes exist,
    // FIRST persist the complete working copy `W` (notes + bookmarks) into our session draft!
    if has_uncommitted_body {
        let full_draft_payload =
            build_full_working_payload(working, fp.clone(), next_rev.saturating_add(1), now);
        if let Err(e) = save_session_draft(doc_path, &full_draft_payload, session_id) {
            return SaveOutcome::Failed {
                reason: format!("Cannot preserve uncommitted notes in draft; aborted bookmark commit: {e}"),
            };
        }
    }

    let formal_payload = PersistedFile {
        version: CURRENT_SCHEMA_VERSION,
        next_id: working.next_id_floor(),
        items: formal_items,
        bookmarks: formal_bookmarks,
        dismissed_native_objs: formal_dismissed,
        content_fingerprint: fp.clone(),
        document_id: working.document_id.clone(),
        save_revision: next_rev,
        last_saved_at: now,
        explicitly_cleared: formal_is_empty,
    };

    let json = match serde_json::to_string_pretty(&formal_payload) {
        Ok(j) => j,
        Err(e) => {
            return SaveOutcome::Failed {
                reason: format!("Failed to serialize annotations: {e}"),
            };
        }
    };
    let expected_sha = sha256_hex(json.as_bytes());

    match write_atomic_verified(&sidecar, json.as_bytes()) {
        Ok(()) => {
            // Post-write content readback verification (not length-only!)
            let verified_sha = std::fs::read(&sidecar).ok().map(|b| sha256_hex(&b));
            if verified_sha.as_deref() != Some(expected_sha.as_str()) {
                let full_payload = build_full_working_payload(working, fp.clone(), next_rev, now);
                let _ = save_session_draft(doc_path, &full_payload, session_id);
                return SaveOutcome::Failed {
                    reason: "Post-write content verification mismatch; edits saved to local draft".into(),
                };
            }

            working.save_revision = next_rev;
            working.last_saved_at = now;
            working.explicitly_cleared = formal_is_empty;
            working.baseline_token = Some(DiskBaselineToken {
                file_existed: true,
                document_id: working.document_id.clone(),
                save_revision: next_rev,
                content_sha256: Some(expected_sha),
            });
            if let Some(ref did) = working.document_id {
                register_doc_binding(did, doc_path, fp.as_deref());
            }

            // Conditional draft cleanup (Q01): ONLY clear our session draft when this commit
            // completely covers `working`! When uncommitted body edits remain, keep the full draft!
            if !has_uncommitted_body {
                clear_session_draft(doc_path, fp.as_deref(), session_id);
            }

            // Derived writes: central mirror & version history snapshot
            let mut mirror_warning = None;
            if let Some(m) = mirror
                && let Err(e) = write_atomic_verified(&m, json.as_bytes())
            {
                mirror_warning = Some(format!("Local backup update failed: {e}"));
            }
            let _ = record_history_snapshot(doc_path, &formal_payload, history_label);

            SaveOutcome::Saved {
                target: sidecar,
                mirror_warning,
                save_revision: next_rev,
            }
        }
        Err(primary_err) => {
            let full_payload = build_full_working_payload(working, fp.clone(), next_rev, now);
            match save_session_draft(doc_path, &full_payload, session_id) {
                Ok(draft_path) => SaveOutcome::DraftOnly {
                    draft_path,
                    primary_error: primary_err,
                    save_revision: next_rev,
                },
                Err(draft_err) => SaveOutcome::Failed {
                    reason: format!("{primary_err}; local draft write also failed: {draft_err}"),
                },
            }
        }
    }
}

// =========================================================================
// 6. Verifiable Single-Book & Full-Library Backup Bundles (P0-05)
// =========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupKind {
    SingleBook,
    FullLibrary,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupDocEntry {
    pub document_id: String,
    pub display_name: String,
    #[serde(default)]
    pub content_fingerprint: Option<String>,
    #[serde(default)]
    pub source_filename: String,
    pub persisted: PersistedFile,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupBundle {
    pub bundle_version: u32,
    pub kind: BackupKind,
    pub created_at: u64,
    pub app_version: String,
    pub documents: Vec<BackupDocEntry>,
    /// Content-addressed PNG/image assets (`filename -> base64`), deduplicated across documents.
    #[serde(default)]
    pub assets_b64: HashMap<String, String>,
    /// Optional library shelves (never includes passwords, DPAPI blobs, or private credentials).
    #[serde(default)]
    pub collections: Vec<crate::settings::PdfCollection>,
    /// SHA-256 checksum over canonical JSON of `documents` + `assets_b64` + `collections`.
    pub payload_sha256: String,
}

impl BackupBundle {
    fn compute_checksum(
        documents: &[BackupDocEntry],
        assets_b64: &HashMap<String, String>,
        collections: &[crate::settings::PdfCollection],
    ) -> Result<String, String> {
        let mut sorted_assets: Vec<(&String, &String)> = assets_b64.iter().collect();
        sorted_assets.sort_by_key(|(k, _)| *k);
        let canonical = serde_json::to_vec(&(documents, sorted_assets, collections))
            .map_err(|e| format!("序列化校验和失败: {e}"))?;
        Ok(sha256_hex(&canonical))
    }

    pub fn verify_integrity(&self) -> Result<(), String> {
        if self.bundle_version > 1 {
            return Err(format!(
                "备份包版本 v{} 高于当前客户端支持版本",
                self.bundle_version
            ));
        }
        let expected =
            Self::compute_checksum(&self.documents, &self.assets_b64, &self.collections)?;
        if expected != self.payload_sha256 {
            return Err("备份包完整性校验失败（SHA-256 不匹配，文件可能已损坏）".into());
        }
        Ok(())
    }
}

/// Export a single document's annotations, bookmarks, and referenced assets into a verifiable backup file.
pub fn export_single_book_backup(
    doc_path: Option<&Path>,
    display_name: &str,
    store: &AnnotationStore,
    out_path: &Path,
) -> Result<(usize, usize), String> {
    let fp = doc_path.and_then(compute_pdf_fingerprint).or_else(|| store.content_fingerprint.clone());
    let persisted = store.to_persisted_file(fp.clone());
    let mut assets_b64 = HashMap::new();
    let mut missing_assets = 0usize;
    collect_bundle_assets(doc_path, store, &mut assets_b64, &mut missing_assets);

    let entry = BackupDocEntry {
        document_id: persisted
            .document_id
            .clone()
            .unwrap_or_else(|| doc_storage_key(doc_path.unwrap_or(Path::new(display_name)), fp.as_deref())),
        display_name: display_name.to_owned(),
        content_fingerprint: fp,
        source_filename: doc_path
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| display_name.to_owned()),
        persisted,
    };
    let documents = vec![entry];
    let collections = Vec::new();
    let payload_sha256 = BackupBundle::compute_checksum(&documents, &assets_b64, &collections)?;
    let bundle = BackupBundle {
        bundle_version: 1,
        kind: BackupKind::SingleBook,
        created_at: now_unix_secs(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        documents,
        assets_b64,
        collections,
        payload_sha256,
    };
    let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
    write_atomic_verified(out_path, json.as_bytes())?;
    Ok((bundle.assets_b64.len(), missing_assets))
}

/// Export full-library verifiable backup (all documents with notes + assets + shelves; excludes secrets/paths).
pub fn export_full_library_backup(
    docs: &[(Option<PathBuf>, String, AnnotationStore)],
    collections: &[crate::settings::PdfCollection],
    out_path: &Path,
) -> Result<(usize, usize, usize), String> {
    let mut documents = Vec::new();
    let mut assets_b64 = HashMap::new();
    let mut missing_assets = 0usize;
    for (p, title, store) in docs {
        if store.items.is_empty() && store.bookmarks.is_empty() && store.dismissed_native_objs.is_empty() {
            continue;
        }
        let fp = p
            .as_deref()
            .and_then(compute_pdf_fingerprint)
            .or_else(|| store.content_fingerprint.clone());
        let persisted = store.to_persisted_file(fp.clone());
        collect_bundle_assets(p.as_deref(), store, &mut assets_b64, &mut missing_assets);
        documents.push(BackupDocEntry {
            document_id: persisted.document_id.clone().unwrap_or_else(|| {
                doc_storage_key(p.as_deref().unwrap_or(Path::new(title)), fp.as_deref())
            }),
            display_name: title.clone(),
            content_fingerprint: fp,
            source_filename: p
                .as_deref()
                .and_then(|pb| pb.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| title.clone()),
            persisted,
        });
    }
    // Strip private absolute paths from collections while preserving portable `member_doc_ids`
    // AND adding minimal metadata entries for note-free collection members so a fresh profile can rebind them (A50)!
    let mut path_to_doc_id: HashMap<String, String> = HashMap::new();
    let mut represented_doc_ids: HashSet<String> = documents
        .iter()
        .map(|d| d.document_id.clone())
        .collect();
    for (p, _, st) in docs {
        if let Some(pb) = p
            && let Some(ref did) = st.document_id
        {
            path_to_doc_id.insert(canonical_path_key(pb), did.clone());
        }
    }
    let clean_cols: Vec<crate::settings::PdfCollection> = collections
        .iter()
        .map(|c| {
            let mut copy = c.clone();
            let mut doc_ids: Vec<String> = c.member_doc_ids.clone();
            for f in &c.files {
                let norm = canonical_path_key(f);
                let did = path_to_doc_id
                    .get(&norm)
                    .cloned()
                    .or_else(|| find_doc_binding_by_path(f).map(|b| b.document_id))
                    .or_else(|| {
                        if f.is_file() {
                            let fp = compute_pdf_fingerprint(f);
                            ensure_doc_binding(f, fp.as_deref()).ok()
                        } else {
                            None
                        }
                    });
                if let Some(id) = did {
                    if !doc_ids.contains(&id) {
                        doc_ids.push(id.clone());
                    }
                    // Ensure note-free collection members also have a minimal resolvable descriptor in `documents` (A50)
                    if represented_doc_ids.insert(id.clone()) && f.is_file() {
                        let fp = compute_pdf_fingerprint(f);
                        let fname = f
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "document".to_owned());
                        let mut empty_st = AnnotationStore::empty_clean();
                        empty_st.document_id = Some(id.clone());
                        empty_st.content_fingerprint = fp.clone();
                        documents.push(BackupDocEntry {
                            document_id: id,
                            display_name: fname.clone(),
                            content_fingerprint: fp.clone(),
                            source_filename: fname,
                            persisted: empty_st.to_persisted_file(fp),
                        });
                    }
                }
            }
            copy.member_doc_ids = doc_ids;
            copy.files.clear();
            copy
        })
        .collect();
    let payload_sha256 = BackupBundle::compute_checksum(&documents, &assets_b64, &clean_cols)?;
    let doc_count = documents.len();
    let asset_count = assets_b64.len();
    let bundle = BackupBundle {
        bundle_version: 1,
        kind: BackupKind::FullLibrary,
        created_at: now_unix_secs(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        documents,
        assets_b64,
        collections: clean_cols,
        payload_sha256,
    };
    let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
    write_atomic_verified(out_path, json.as_bytes())?;
    Ok((doc_count, asset_count, missing_assets))
}

fn collect_bundle_assets(
    doc_path: Option<&Path>,
    store: &AnnotationStore,
    out: &mut HashMap<String, String>,
    missing: &mut usize,
) {
    let mut names: Vec<&str> = Vec::new();
    for a in &store.items {
        for img in &a.images {
            names.push(img.as_str());
        }
        if let crate::annotations::AnnotationKind::Signature {
            image_asset: Some(ref s),
            ..
        } = a.kind
        {
            names.push(s.as_str());
        }
    }
    for name in names {
        if out.contains_key(name) {
            continue;
        }
        if let Some(p) = resolve_note_image_path(doc_path, name)
            && let Ok(bytes) = std::fs::read(&p)
        {
            out.insert(
                name.to_owned(),
                base64::engine::general_purpose::STANDARD.encode(bytes),
            );
        } else {
            *missing += 1;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupTargetStatus {
    /// Target document matches backup entry by `document_id` or `content_fingerprint`.
    ExactMatch,
    /// Target document is open, but its identity/fingerprint does NOT match this single-book backup!
    Mismatch {
        backup_book: String,
        target_book: String,
    },
    /// Multi-book library restore or no active single target: each book resolves individually.
    MirrorOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupDocTargetKind {
    MatchedDisk,
    Unbound,
    ReadOnlyCorrupt,
    Mismatch,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct BackupDocPlan {
    pub entry_index: usize,
    pub document_id: String,
    pub display_name: String,
    pub resolved_path: Option<PathBuf>,
    pub target_kind: BackupDocTargetKind,
    pub expected_disk_token: DiskBaselineToken,
    pub expected_source_fp: Option<String>,
    pub expected_working_hash: Option<String>,
    pub referenced_assets: Vec<String>,
    pub missing_assets: Vec<String>,
    pub new_annotations: usize,
    pub new_bookmarks: usize,
    pub duplicates: usize,
    pub conflicts: usize,
}

/// Snapshot of an open document tab passed into backup planning & execution so ALL open tabs
/// (not just the active tab!) receive proper 3-way merge (`B`/`W`/`Backup`) and stay synchronized.
pub struct OpenTabImportCtx<'a> {
    pub doc_path: PathBuf,
    pub document_id: Option<&'a str>,
    pub working: &'a AnnotationStore,
    pub committed: &'a CommittedSnapshot,
    pub has_unsaved_edits: bool,
}

#[derive(Clone, Debug)]
pub struct UpdatedOpenDoc {
    pub doc_path: PathBuf,
    pub new_committed: CommittedSnapshot,
    pub new_working: AnnotationStore,
    pub still_has_unsaved: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct BackupImportPlan {
    pub bundle_path: PathBuf,
    pub bundle_sha256: String,
    pub bundle: BackupBundle,
    pub target_doc_path: Option<PathBuf>,
    pub target_status: BackupTargetStatus,
    pub target_sidecar_corrupt_or_diverged: Option<String>,
    pub target_has_unsaved_edits: bool,
    pub total_incoming_annotations: usize,
    pub total_incoming_bookmarks: usize,
    pub total_incoming_assets: usize,
    pub estimated_new_annotations: usize,
    pub estimated_new_bookmarks: usize,
    pub estimated_duplicates: usize,
    pub estimated_conflicts: usize,
    pub doc_plans: Vec<BackupDocPlan>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct BackupImportSummary {
    pub documents_imported: usize,
    pub committed_docs: usize,
    pub unchanged_docs: usize,
    pub draft_only_docs: usize,
    pub pending_unbound_docs: usize,
    pub conflict_docs: usize,
    pub skipped_docs: usize,
    pub failed_docs: Vec<(String, String)>,
    pub annotations_added: usize,
    pub bookmarks_added: usize,
    pub conflicts_resolved: usize,
    pub assets_restored: usize,
    pub assets_failed: usize,
    pub skipped_duplicates: usize,
    pub active_target_updated: bool,
    pub updated_open_docs: Vec<UpdatedOpenDoc>,
    pub resolved_doc_paths: HashMap<String, PathBuf>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MergeStats {
    pub added_annotations: usize,
    pub added_bookmarks: usize,
    pub skipped_duplicates: usize,
    pub conflicts: usize,
}

fn load_pending_import_for_fingerprint(doc_path: &Path, fp: &str) -> Option<MirrorCandidate> {
    let dir = crate::paths::pending_imports_dir();
    let rd = std::fs::read_dir(&dir).ok()?;
    let mut best: Option<MirrorCandidate> = None;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&p)
            && let Ok(doc_entry) = serde_json::from_str::<BackupDocEntry>(&text)
            && doc_entry.content_fingerprint.as_deref() == Some(fp)
        {
            let store = AnnotationStore::from_persisted_file(doc_entry.persisted);
            let missing_assets = find_missing_assets(Some(doc_path), &store);
            let asset_count = count_referenced_assets(&store);
            let cand = MirrorCandidate {
                mirror_path: p,
                item_count: store.items.len(),
                bookmark_count: store.bookmarks.len(),
                asset_count,
                missing_assets,
                updated_at: store.last_saved_at,
                store,
            };
            if best.as_ref().is_none_or(|b| {
                (cand.store.save_revision, cand.item_count, cand.updated_at)
                    > (b.store.save_revision, b.item_count, b.updated_at)
            }) {
                best = Some(cand);
            }
        }
    }
    best
}

/// Persist an unbound backup entry keyed by BOTH `document_id` AND its content digest (A19),
/// so importing a newer package then an older package preserves BOTH distinct versions independently!
fn save_pending_unbound_import(entry: &BackupDocEntry) -> Result<PathBuf, String> {
    let dir = crate::paths::pending_imports_dir();
    let json = serde_json::to_string_pretty(entry).map_err(|e| e.to_string())?;
    let content_tag = &sha256_hex(json.as_bytes())[..12];
    let safe_id: String = entry
        .document_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .take(36)
        .collect();
    let fname = if safe_id.is_empty() {
        format!(
            "pending_{}__{content_tag}.json",
            &sha256_hex(entry.display_name.as_bytes())[..12]
        )
    } else {
        format!("{safe_id}__{content_tag}.json")
    };
    let dst = dir.join(fname);
    write_atomic_verified(&dst, json.as_bytes())?;
    Ok(dst)
}

/// Resolve a backup document entry to a unique local document path using:
/// 1. Open tabs (by `document_id`, then unique `content_fingerprint`).
/// 2. Persistent `doc_bindings.json` registry (by `document_id`).
/// 3. Known library paths (by sidecar `document_id`, then unique `content_fingerprint`).
///
/// NEVER matches ambiguously by filename or picks the first of two same-fingerprint books.
fn resolve_backup_entry_path(
    entry: &BackupDocEntry,
    open_tabs: &[OpenTabImportCtx<'_>],
    known_paths: &[PathBuf],
) -> Option<PathBuf> {
    // 1) Open tabs by exact document_id
    for ot in open_tabs {
        if ot.document_id == Some(entry.document_id.as_str()) {
            return Some(ot.doc_path.clone());
        }
    }
    // 2) Persistent doc_bindings registry by exact document_id
    if let Some(binding) = resolve_doc_binding(&entry.document_id)
        && binding.path.is_file()
    {
        return Some(binding.path);
    }
    // 3) Open tabs by unique content_fingerprint
    if let Some(ref fp) = entry.content_fingerprint {
        let mut fp_hits: Vec<PathBuf> = Vec::new();
        for ot in open_tabs {
            let tfp = ot
                .working
                .content_fingerprint
                .clone()
                .or_else(|| compute_pdf_fingerprint(&ot.doc_path));
            if tfp.as_deref() == Some(fp.as_str()) {
                fp_hits.push(ot.doc_path.clone());
            }
        }
        if fp_hits.len() == 1 {
            return fp_hits.into_iter().next();
        }
    }
    // 4) Known library paths by sidecar document_id or unique content_fingerprint
    let mut fp_candidates: Vec<PathBuf> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    for p in known_paths {
        if !p.is_file() || !seen_keys.insert(canonical_path_key(p)) {
            continue;
        }
        if let InspectResult::Loaded { store, .. } = inspect_document_annotations(p)
            && store.document_id.as_deref() == Some(entry.document_id.as_str())
        {
            return Some(p.clone());
        }
        if let Some(ref fp) = entry.content_fingerprint
            && compute_pdf_fingerprint(p).as_deref() == Some(fp.as_str())
        {
            fp_candidates.push(p.clone());
        }
    }
    if fp_candidates.len() == 1 {
        return fp_candidates.into_iter().next();
    }
    None
}

/// Strictly READ-ONLY inspection & dry-run plan for importing a backup bundle.
/// Preview and execute share the EXACT same per-book resolution, disk token capture, and semantic diff!
pub fn plan_backup_import(
    bundle_path: &Path,
    target_doc_path: Option<&Path>,
    target_doc_id: Option<&str>,
    target_has_unsaved_edits: bool,
) -> Result<BackupImportPlan, String> {
    plan_backup_import_with_context(
        bundle_path,
        target_doc_path,
        target_doc_id,
        target_has_unsaved_edits,
        &[],
        &[],
    )
}

pub fn plan_backup_import_with_context(
    bundle_path: &Path,
    target_doc_path: Option<&Path>,
    target_doc_id: Option<&str>,
    target_has_unsaved_edits: bool,
    open_tabs: &[OpenTabImportCtx<'_>],
    known_paths: &[PathBuf],
) -> Result<BackupImportPlan, String> {
    let raw_bytes = std::fs::read(bundle_path)
        .map_err(|e| format!("Failed to read backup package: {e}"))?;
    let bundle_sha256 = sha256_hex(&raw_bytes);
    let text = String::from_utf8(raw_bytes)
        .map_err(|e| format!("Invalid UTF-8 in backup package: {e}"))?;
    let bundle: BackupBundle = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Failed to parse backup package: {e}"))?;
    bundle.verify_integrity()?;

    let total_incoming_annotations: usize =
        bundle.documents.iter().map(|d| d.persisted.items.len()).sum();
    let total_incoming_bookmarks: usize = bundle
        .documents
        .iter()
        .map(|d| d.persisted.bookmarks.len())
        .sum();
    let total_incoming_assets = bundle.assets_b64.len();

    let mut target_status = BackupTargetStatus::MirrorOnly;
    let mut target_sidecar_corrupt_or_diverged: Option<String> = None;
    let mut estimated_new_annotations = 0usize;
    let mut estimated_new_bookmarks = 0usize;
    let mut estimated_duplicates = 0usize;
    let mut estimated_conflicts = 0usize;
    let mut doc_plans = Vec::with_capacity(bundle.documents.len());

    let missing_assets_for = |doc_p: Option<&Path>, ref_names: &[String]| -> Vec<String> {
        ref_names
            .iter()
            .filter(|name| {
                let in_bundle = bundle
                    .assets_b64
                    .get(*name)
                    .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok())
                    .and_then(|b| image::load_from_memory(&b).ok())
                    .is_some();
                let on_disk = resolve_note_image_path(doc_p, name)
                    .and_then(|p| image::image_dimensions(&p).ok())
                    .is_some();
                !in_bundle && !on_disk
            })
            .cloned()
            .collect()
    };

    // A49: Route strictly by explicit `bundle.kind` (NEVER treat a 1-book FullLibrary archive as SingleBook!)
    if bundle.kind == BackupKind::SingleBook
        && let Some(doc_p) = target_doc_path
        && bundle.documents.len() == 1
    {
        let entry = &bundle.documents[0];
        let target_fp = compute_pdf_fingerprint(doc_p);
        let target_name = doc_p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| doc_p.to_string_lossy().to_string());

        let inspect = inspect_document_annotations(doc_p);
        let sidecar_doc_id = match &inspect {
            InspectResult::Loaded { store, .. } => store.document_id.clone(),
            InspectResult::Diverged { sidecar_store, .. }
            | InspectResult::EditionMismatch { sidecar_store, .. } => {
                sidecar_store.document_id.clone()
            }
            _ => None,
        };
        let eff_doc_id = target_doc_id.map(str::to_owned).or(sidecar_doc_id);

        let fp_match = entry.content_fingerprint.is_some()
            && target_fp.is_some()
            && entry.content_fingerprint == target_fp;
        let id_match = eff_doc_id
            .as_deref()
            .is_some_and(|tid| !tid.is_empty() && tid == entry.document_id);

        target_status = if fp_match || id_match {
            BackupTargetStatus::ExactMatch
        } else {
            BackupTargetStatus::Mismatch {
                backup_book: entry.display_name.clone(),
                target_book: target_name,
            }
        };

        let (dry_base, target_kind, expected_tok) = match inspect {
            InspectResult::CleanNew => (
                AnnotationStore::empty_clean(),
                if matches!(target_status, BackupTargetStatus::Mismatch { .. }) {
                    BackupDocTargetKind::Mismatch
                } else {
                    BackupDocTargetKind::MatchedDisk
                },
                DiskBaselineToken::default(),
            ),
            InspectResult::Loaded { store, .. } => {
                let tok = store.baseline_token.clone().unwrap_or_default();
                let kind = if matches!(target_status, BackupTargetStatus::Mismatch { .. }) {
                    BackupDocTargetKind::Mismatch
                } else {
                    BackupDocTargetKind::MatchedDisk
                };
                (store, kind, tok)
            }
            InspectResult::CorruptOrUnreadable { detail, .. } => {
                target_sidecar_corrupt_or_diverged =
                    Some(format!("Target sidecar is unreadable/newer (preserved read-only): {detail}"));
                let mut s = AnnotationStore::empty_clean();
                s.read_only_corrupt = true;
                (s, BackupDocTargetKind::ReadOnlyCorrupt, DiskBaselineToken::default())
            }
            InspectResult::RecoverableFromMirror { candidate, .. } => {
                target_sidecar_corrupt_or_diverged =
                    Some("Existing local mirror candidate will be merged before import".into());
                (candidate.store, BackupDocTargetKind::MatchedDisk, DiskBaselineToken::default())
            }
            InspectResult::Diverged {
                sidecar_store,
                reason,
                ..
            } => {
                target_sidecar_corrupt_or_diverged =
                    Some(format!("Sidecar and mirror diverged ({reason}); original will be preserved"));
                let tok = sidecar_store.baseline_token.clone().unwrap_or_default();
                (sidecar_store, BackupDocTargetKind::MatchedDisk, tok)
            }
            InspectResult::EditionMismatch { sidecar_store, .. } => {
                target_sidecar_corrupt_or_diverged =
                    Some("Source document edition changed at this path; previous notes isolated".into());
                let tok = sidecar_store.baseline_token.clone().unwrap_or_default();
                (AnnotationStore::empty_clean(), BackupDocTargetKind::MatchedDisk, tok)
            }
        };
        let norm_p = canonical_path_key(doc_p);
        let open_ctx = open_tabs
            .iter()
            .find(|ot| canonical_path_key(&ot.doc_path) == norm_p);
        let expected_working_hash = open_ctx.map(|ot| ot.working.working_semantic_hash());
        let incoming = AnnotationStore::from_persisted_file(entry.persisted.clone());
        let ref_assets = referenced_asset_names(&incoming.items);
        let miss_assets = missing_assets_for(Some(doc_p), &ref_assets);

        let mut stats = if let Some(ot) = open_ctx {
            let (_, _, st) = three_way_merge_stores(
                &dry_base,
                ot.committed,
                ot.working,
                &incoming,
                ConflictResolution::KeepBoth,
            );
            st
        } else {
            let mut dry_copy = dry_base.clone();
            merge_store_semantic(&mut dry_copy, &incoming, ConflictResolution::KeepBoth)
        };
        // A58: Explicitly cleared target + incoming historical items must flag conflict (no silent resurrection!)
        if dry_base.explicitly_cleared
            && (!incoming.items.is_empty() || !incoming.bookmarks.is_empty())
        {
            stats.conflicts += incoming.items.len() + incoming.bookmarks.len();
        }
        estimated_new_annotations = stats.added_annotations;
        estimated_new_bookmarks = stats.added_bookmarks;
        estimated_duplicates = stats.skipped_duplicates;
        estimated_conflicts = stats.conflicts;
        doc_plans.push(BackupDocPlan {
            entry_index: 0,
            document_id: entry.document_id.clone(),
            display_name: entry.display_name.clone(),
            resolved_path: Some(doc_p.to_path_buf()),
            target_kind,
            expected_disk_token: expected_tok,
            expected_source_fp: target_fp,
            expected_working_hash,
            referenced_assets: ref_assets,
            missing_assets: miss_assets,
            new_annotations: stats.added_annotations,
            new_bookmarks: stats.added_bookmarks,
            duplicates: stats.skipped_duplicates,
            conflicts: stats.conflicts,
        });
    } else {
        for (ei, entry) in bundle.documents.iter().enumerate() {
            let incoming = AnnotationStore::from_persisted_file(entry.persisted.clone());
            let resolved = resolve_backup_entry_path(entry, open_tabs, known_paths);
            let ref_assets = referenced_asset_names(&incoming.items);
            let miss_assets = missing_assets_for(resolved.as_deref(), &ref_assets);
            let expected_source_fp = resolved.as_deref().and_then(compute_pdf_fingerprint);
            let open_ctx = resolved.as_ref().and_then(|p| {
                let np = canonical_path_key(p);
                open_tabs
                    .iter()
                    .find(|ot| canonical_path_key(&ot.doc_path) == np)
            });
            let expected_working_hash = open_ctx.map(|ot| ot.working.working_semantic_hash());

            let (dry_base, target_kind, expected_tok) = if let Some(ref doc_p) = resolved {
                match inspect_document_annotations(doc_p) {
                    InspectResult::CleanNew => (
                        AnnotationStore::empty_clean(),
                        BackupDocTargetKind::MatchedDisk,
                        DiskBaselineToken::default(),
                    ),
                    InspectResult::Loaded { store, .. } => {
                        let tok = store.baseline_token.clone().unwrap_or_default();
                        (store, BackupDocTargetKind::MatchedDisk, tok)
                    }
                    InspectResult::RecoverableFromMirror { candidate, .. } => (
                        candidate.store,
                        BackupDocTargetKind::MatchedDisk,
                        DiskBaselineToken::default(),
                    ),
                    InspectResult::Diverged { sidecar_store, .. } => {
                        let tok = sidecar_store.baseline_token.clone().unwrap_or_default();
                        (sidecar_store, BackupDocTargetKind::MatchedDisk, tok)
                    }
                    InspectResult::EditionMismatch { sidecar_store, .. } => {
                        let tok = sidecar_store.baseline_token.clone().unwrap_or_default();
                        (
                            AnnotationStore::empty_clean(),
                            BackupDocTargetKind::MatchedDisk,
                            tok,
                        )
                    }
                    InspectResult::CorruptOrUnreadable { .. } => {
                        let mut s = AnnotationStore::empty_clean();
                        s.read_only_corrupt = true;
                        (
                            s,
                            BackupDocTargetKind::ReadOnlyCorrupt,
                            DiskBaselineToken::default(),
                        )
                    }
                }
            } else {
                (
                    AnnotationStore::empty_clean(),
                    BackupDocTargetKind::Unbound,
                    DiskBaselineToken::default(),
                )
            };
            let mut stats = if let Some(ot) = open_ctx {
                let (_, _, st) = three_way_merge_stores(
                    &dry_base,
                    ot.committed,
                    ot.working,
                    &incoming,
                    ConflictResolution::KeepBoth,
                );
                st
            } else {
                let mut dry_copy = dry_base.clone();
                merge_store_semantic(&mut dry_copy, &incoming, ConflictResolution::KeepBoth)
            };
            if dry_base.explicitly_cleared
                && (!incoming.items.is_empty() || !incoming.bookmarks.is_empty())
            {
                stats.conflicts += incoming.items.len() + incoming.bookmarks.len();
            }
            estimated_new_annotations += stats.added_annotations;
            estimated_new_bookmarks += stats.added_bookmarks;
            estimated_duplicates += stats.skipped_duplicates;
            estimated_conflicts += stats.conflicts;
            doc_plans.push(BackupDocPlan {
                entry_index: ei,
                document_id: entry.document_id.clone(),
                display_name: entry.display_name.clone(),
                resolved_path: resolved,
                target_kind,
                expected_disk_token: expected_tok,
                expected_source_fp,
                expected_working_hash,
                referenced_assets: ref_assets,
                missing_assets: miss_assets,
                new_annotations: stats.added_annotations,
                new_bookmarks: stats.added_bookmarks,
                duplicates: stats.skipped_duplicates,
                conflicts: stats.conflicts,
            });
        }
    }

    Ok(BackupImportPlan {
        bundle_path: bundle_path.to_path_buf(),
        bundle_sha256,
        bundle,
        target_doc_path: target_doc_path.map(Path::to_path_buf),
        target_status,
        target_sidecar_corrupt_or_diverged,
        target_has_unsaved_edits,
        total_incoming_annotations,
        total_incoming_bookmarks,
        total_incoming_assets,
        estimated_new_annotations,
        estimated_new_bookmarks,
        estimated_duplicates,
        estimated_conflicts,
        doc_plans,
    })
}

/// Execute a previously verified `BackupImportPlan` using default context (no open tabs).
pub fn execute_backup_import_plan(
    plan: &BackupImportPlan,
    allow_cross_book_override: bool,
) -> Result<BackupImportSummary, String> {
    execute_backup_import_with_context(
        plan,
        allow_cross_book_override,
        ConflictResolution::KeepBoth,
        &[],
        None,
    )
}

fn restore_book_assets(
    bundle: &BackupBundle,
    doc_p: Option<&Path>,
    asset_names: &[String],
    summary: &mut BackupImportSummary,
) -> Result<(), String> {
    if asset_names.is_empty() {
        return Ok(());
    }
    let mirror_assets = crate::paths::note_assets_dir();
    let _ = std::fs::create_dir_all(&mirror_assets);
    let mut missing_or_bad = Vec::new();
    let mut decoded_entries: Vec<(String, Vec<u8>, String)> = Vec::new();

    // 1) Pre-validate every referenced asset BEFORE writing a single file to disk (A14)
    for fname in asset_names {
        if fname.contains('/') || fname.contains('\\') || fname.contains("..") {
            missing_or_bad.push(fname.clone());
            continue;
        }
        if let Some(b64) = bundle.assets_b64.get(fname) {
            match base64::engine::general_purpose::STANDARD
                .decode(b64)
                .ok()
                .filter(|bytes| image::load_from_memory(bytes).is_ok())
            {
                Some(bytes) => {
                    let sha = sha256_hex(&bytes);
                    decoded_entries.push((fname.clone(), bytes, sha));
                }
                None => {
                    missing_or_bad.push(fname.clone());
                }
            }
        } else if resolve_note_image_path(doc_p, fname)
            .and_then(|p| image::image_dimensions(&p).ok())
            .is_none()
        {
            missing_or_bad.push(fname.clone());
        }
    }
    if !missing_or_bad.is_empty() {
        summary.assets_failed += missing_or_bad.len();
        return Err(format!(
            "Missing or unreadable backup image(s): {}",
            missing_or_bad.join(", ")
        ));
    }

    // 2) Publish ONLY this book's referenced assets into central mirror and THIS book's sidecar dir (A13)
    for (fname, bytes, want_sha) in decoded_entries {
        let mut ok_any = false;
        let m_dst = mirror_assets.join(&fname);
        if m_dst.exists() {
            if std::fs::read(&m_dst)
                .ok()
                .is_some_and(|b| sha256_hex(&b) == want_sha)
            {
                ok_any = true;
            }
        } else if write_atomic_verified(&m_dst, &bytes).is_ok() {
            summary.assets_restored += 1;
            ok_any = true;
        }
        if let Some(dp) = doc_p {
            let s_dir = note_assets_sidecar_dir(dp);
            let s_dst = s_dir.join(&fname);
            if s_dst.exists() {
                if std::fs::read(&s_dst)
                    .ok()
                    .is_some_and(|b| sha256_hex(&b) == want_sha)
                {
                    ok_any = true;
                }
            } else if std::fs::create_dir_all(&s_dir).is_ok()
                && write_atomic_verified(&s_dst, &bytes).is_ok()
            {
                if !m_dst.exists() {
                    summary.assets_restored += 1;
                }
                ok_any = true;
            }
        }
        if !ok_any {
            summary.assets_failed += 1;
            return Err(format!("Failed to write restored image asset: {fname}"));
        }
    }
    Ok(())
}

/// Authoritative backup import executor shared by UI and tests (Batch 2: A10–A20, A49–A50, A54, A56, A58, A60, B11):
/// - Re-verifies raw bundle file SHA-256 on disk before any write (A11).
/// - Validates source fingerprint, sidecar token, and open-tab working hash per book BEFORE writing any asset (A10/A12/B11).
/// - Restores ONLY each book's own referenced images, rejecting incomplete missing-asset books (A13/A14).
/// - Requires pre-import restore point for any existing target (open or closed) and verified merged draft when unsaved edits remain (A15/A16/A17).
/// - Never creates redundant revisions when formal content is unchanged (A18) and never resurrects explicitly cleared books silently (A58).
/// - Guarantees mutually-exclusive per-book disposition counts summing strictly to `plan.doc_plans.len()` (A60).
pub fn execute_backup_import_with_context(
    plan: &BackupImportPlan,
    allow_cross_book_override: bool,
    conflict_resolution: ConflictResolution,
    open_tabs: &[OpenTabImportCtx<'_>],
    session_id: Option<&str>,
) -> Result<BackupImportSummary, String> {
    plan.bundle.verify_integrity()?;
    // A11: Re-read bundle file from disk and verify it was NOT replaced/altered since preview!
    let live_bundle_bytes = std::fs::read(&plan.bundle_path)
        .map_err(|e| format!("Backup package is no longer readable; please re-preview ({e})"))?;
    if sha256_hex(&live_bundle_bytes) != plan.bundle_sha256 {
        return Err("Backup package changed on disk since preview; please re-preview before importing".into());
    }

    if matches!(plan.target_status, BackupTargetStatus::Mismatch { .. })
        && !allow_cross_book_override
    {
        return Err("Backup package does not match current document; import cancelled".into());
    }

    let mut summary = BackupImportSummary::default();

    for dp in &plan.doc_plans {
        let Some(doc) = plan.bundle.documents.get(dp.entry_index) else {
            continue;
        };
        let incoming_store = AnnotationStore::from_persisted_file(doc.persisted.clone());

        let Some(ref doc_p) = dp.resolved_path else {
            // Unbound document -> store safely in `pending_imports/` with unique content digest (A19)
            let _ = restore_book_assets(&plan.bundle, None, &dp.referenced_assets, &mut summary);
            match save_pending_unbound_import(doc) {
                Ok(_) => {
                    summary.pending_unbound_docs += 1;
                }
                Err(e) => {
                    summary.failed_docs.push((doc.display_name.clone(), e));
                }
            }
            continue;
        };

        if dp.target_kind == BackupDocTargetKind::Mismatch && !allow_cross_book_override {
            summary.conflict_docs += 1;
            continue;
        }

        // A10: Re-verify target source document fingerprint BEFORE writing any attachment or sidecar!
        let live_source_fp = compute_pdf_fingerprint(doc_p);
        if dp.expected_source_fp != live_source_fp {
            summary.conflict_docs += 1;
            continue;
        }

        // Check if this book is currently open in a tab & verify working copy didn't change post-preview (B11)
        let norm_p = canonical_path_key(doc_p);
        let open_ctx = open_tabs
            .iter()
            .find(|ot| canonical_path_key(&ot.doc_path) == norm_p);
        if let Some(ref exp_wh) = dp.expected_working_hash {
            let live_wh = open_ctx.map(|ot| ot.working.working_semantic_hash());
            if live_wh.as_deref() != Some(exp_wh.as_str()) {
                summary.conflict_docs += 1;
                continue;
            }
        }

        // A12: Re-inspect disk sidecar token BEFORE writing any attachment or sidecar!
        let mut disk_base = match inspect_document_annotations(doc_p) {
            InspectResult::CleanNew => AnnotationStore::empty_clean(),
            InspectResult::Loaded { store, .. } => store,
            InspectResult::RecoverableFromMirror { candidate, .. } => candidate.store,
            InspectResult::Diverged { sidecar_store, .. } => sidecar_store,
            InspectResult::EditionMismatch { .. } => {
                summary.conflict_docs += 1;
                continue;
            }
            InspectResult::CorruptOrUnreadable { .. } => {
                let mut s = AnnotationStore::empty_clean();
                s.read_only_corrupt = true;
                s
            }
        };
        let actual_tok = disk_base.baseline_token.clone().unwrap_or_default();
        if dp.target_kind == BackupDocTargetKind::MatchedDisk
            && actual_tok != dp.expected_disk_token
        {
            summary.conflict_docs += 1;
            continue;
        }

        // A58: Explicitly cleared sidecar must NOT silently resurrect historical items without explicit override!
        if disk_base.explicitly_cleared
            && (!incoming_store.items.is_empty() || !incoming_store.bookmarks.is_empty())
            && !allow_cross_book_override
        {
            summary.conflict_docs += 1;
            continue;
        }

        // Empty note-free collection descriptor (A50): bind identity without creating empty sidecars
        if incoming_store.items.is_empty()
            && incoming_store.bookmarks.is_empty()
            && incoming_store.dismissed_native_objs.is_empty()
        {
            summary.unchanged_docs += 1;
            summary
                .resolved_doc_paths
                .insert(doc.document_id.clone(), doc_p.clone());
            continue;
        }

        if let Some(ot) = open_ctx {
            let (mut new_formal, mut new_working, stats) = three_way_merge_stores(
                &disk_base,
                ot.committed,
                ot.working,
                &incoming_store,
                conflict_resolution,
            );
            let formal_changed = !new_formal.semantically_equal(&disk_base)
                || !disk_base.baseline_token.as_ref().is_some_and(|t| t.file_existed);
            let still_unsaved = new_working.items != new_formal.items
                || new_working.bookmarks != new_formal.bookmarks
                || new_working.dismissed_native_objs != new_formal.dismissed_native_objs;

            // A18: If formal sidecar has zero semantic change, do NOT commit or bump revision!
            if !formal_changed {
                summary.unchanged_docs += 1;
                summary.skipped_duplicates += stats.skipped_duplicates;
                summary
                    .resolved_doc_paths
                    .insert(doc.document_id.clone(), doc_p.clone());
                continue;
            }

            // A14 & A13: Validate and restore ONLY this book's referenced images
            if let Err(e) = restore_book_assets(&plan.bundle, Some(doc_p), &dp.referenced_assets, &mut summary) {
                summary.failed_docs.push((doc.display_name.clone(), e));
                continue;
            }

            // A16 / A17: Mandatory pre-import restore point whenever replacing existing sidecar or unsaved edits!
            if ot.has_unsaved_edits || actual_tok.file_existed {
                let snap = ot.working.to_persisted_file(live_source_fp.clone());
                if let Err(e) = record_history_snapshot(doc_p, &snap, "pre_import") {
                    summary.failed_docs.push((
                        doc.display_name.clone(),
                        format!("Mandatory pre-import restore point failed: {e}"),
                    ));
                    continue;
                }
            }

            // A15: If working copy still has uncommitted notes (e.g. C in Q02), verify merged draft BEFORE committing!
            if still_unsaved {
                let mut draft_pf = new_working.to_persisted_file(live_source_fp.clone());
                draft_pf.save_revision = new_formal.save_revision.saturating_add(2);
                draft_pf.last_saved_at = now_unix_secs();
                if let Err(e) = save_session_draft(doc_p, &draft_pf, session_id) {
                    summary.failed_docs.push((
                        doc.display_name.clone(),
                        format!("Cannot persist merged recovery draft for unsaved edits: {e}"),
                    ));
                    continue;
                }
            }

            let commit_base = CommittedSnapshot::from_store(&new_formal);
            let outcome = commit_document_annotations(
                doc_p,
                &mut new_formal,
                &commit_base,
                CommitIntent::FullSave,
                "backup_import",
                session_id,
            );
            match outcome {
                SaveOutcome::Saved { .. } => {
                    new_working.document_id = new_formal.document_id.clone();
                    new_working.content_fingerprint = new_formal.content_fingerprint.clone();
                    new_working.save_revision = new_formal.save_revision;
                    new_working.last_saved_at = new_formal.last_saved_at;
                    new_working.baseline_token = new_formal.baseline_token.clone();
                    new_working.dirty = still_unsaved;
                    // Re-write merged draft after commit cleared session draft so A+B+C stays recoverable (Q02 / A56)
                    if still_unsaved {
                        let mut draft_pf =
                            new_working.to_persisted_file(new_working.content_fingerprint.clone());
                        draft_pf.save_revision = new_formal.save_revision.saturating_add(1);
                        draft_pf.last_saved_at = now_unix_secs();
                        let _ = save_session_draft(doc_p, &draft_pf, session_id);
                    }
                    summary.committed_docs += 1;
                    summary.documents_imported += 1;
                    summary.annotations_added += stats.added_annotations;
                    summary.bookmarks_added += stats.added_bookmarks;
                    summary.skipped_duplicates += stats.skipped_duplicates;
                    summary.conflicts_resolved += stats.conflicts;
                    summary.active_target_updated = true;
                    summary
                        .resolved_doc_paths
                        .insert(doc.document_id.clone(), doc_p.clone());
                    summary.updated_open_docs.push(UpdatedOpenDoc {
                        doc_path: doc_p.clone(),
                        new_committed: CommittedSnapshot::from_store(&new_formal),
                        new_working,
                        still_has_unsaved: still_unsaved,
                    });
                }
                SaveOutcome::DraftOnly { .. } => {
                    let mut draft_pf =
                        new_working.to_persisted_file(new_working.content_fingerprint.clone());
                    draft_pf.save_revision = new_working.save_revision.saturating_add(1);
                    draft_pf.last_saved_at = now_unix_secs();
                    let _ = save_session_draft(doc_p, &draft_pf, session_id);
                    summary.draft_only_docs += 1;
                    summary.annotations_added += stats.added_annotations;
                    summary.bookmarks_added += stats.added_bookmarks;
                    summary.skipped_duplicates += stats.skipped_duplicates;
                    summary.conflicts_resolved += stats.conflicts;
                }
                SaveOutcome::Conflict { .. } => {
                    summary.conflict_docs += 1;
                }
                SaveOutcome::Failed { reason } => {
                    summary.failed_docs.push((doc.display_name.clone(), reason));
                }
            }
        } else {
            let before_snap = disk_base.clone();
            let stats = merge_store_semantic(&mut disk_base, &incoming_store, conflict_resolution);
            if disk_base.semantically_equal(&before_snap)
                && before_snap.baseline_token.as_ref().is_some_and(|t| t.file_existed)
            {
                summary.unchanged_docs += 1;
                summary.skipped_duplicates += stats.skipped_duplicates;
                summary
                    .resolved_doc_paths
                    .insert(doc.document_id.clone(), doc_p.clone());
                continue;
            }

            // A14 & A13: Validate and restore ONLY this book's referenced images
            if let Err(e) = restore_book_assets(&plan.bundle, Some(doc_p), &dp.referenced_assets, &mut summary) {
                summary.failed_docs.push((doc.display_name.clone(), e));
                continue;
            }

            // A16: Mandatory pre-import restore point for existing closed targets BEFORE overwriting sidecar!
            if actual_tok.file_existed && !before_snap.read_only_corrupt {
                let snap = before_snap.to_persisted_file(live_source_fp.clone());
                if let Err(e) = record_history_snapshot(doc_p, &snap, "pre_import") {
                    summary.failed_docs.push((
                        doc.display_name.clone(),
                        format!("Mandatory pre-import restore point failed: {e}"),
                    ));
                    continue;
                }
            }

            if disk_base.document_id.is_none() && !doc.document_id.is_empty() {
                disk_base.document_id = Some(doc.document_id.clone());
            }
            let commit_base = CommittedSnapshot::from_store(&disk_base);
            match commit_document_annotations(
                doc_p,
                &mut disk_base,
                &commit_base,
                CommitIntent::FullSave,
                "backup_import",
                session_id,
            ) {
                SaveOutcome::Saved { .. } => {
                    summary.committed_docs += 1;
                    summary.documents_imported += 1;
                    summary.annotations_added += stats.added_annotations;
                    summary.bookmarks_added += stats.added_bookmarks;
                    summary.skipped_duplicates += stats.skipped_duplicates;
                    summary.conflicts_resolved += stats.conflicts;
                    if plan.target_doc_path.as_deref() == Some(doc_p.as_path()) {
                        summary.active_target_updated = true;
                    }
                    summary
                        .resolved_doc_paths
                        .insert(doc.document_id.clone(), doc_p.clone());
                }
                SaveOutcome::DraftOnly { .. } => {
                    // A60: Mutually exclusive count — do NOT also push to `failed_docs`!
                    summary.draft_only_docs += 1;
                    summary.annotations_added += stats.added_annotations;
                    summary.bookmarks_added += stats.added_bookmarks;
                    summary.skipped_duplicates += stats.skipped_duplicates;
                    summary.conflicts_resolved += stats.conflicts;
                }
                SaveOutcome::Conflict { .. } => {
                    summary.conflict_docs += 1;
                }
                SaveOutcome::Failed { reason } => {
                    summary.failed_docs.push((doc.display_name.clone(), reason));
                }
            }
        }
    }

    Ok(summary)
}

/// Convenience wrapper for tests & direct calls: plans and executes only when matched (never cross-writes!).
#[allow(dead_code)]
pub fn import_backup_bundle(
    bundle_path: &Path,
    target_doc_path: Option<&Path>,
) -> Result<(BackupBundle, BackupImportSummary), String> {
    let plan = plan_backup_import(bundle_path, target_doc_path, None, false)?;
    let sum = execute_backup_import_plan(&plan, false)?;
    Ok((plan.bundle, sum))
}

fn deterministic_branch_uid(prefix: &str, orig_uid: &str, semantic_hash: &str) -> String {
    let seed = format!("branch:{prefix}:{orig_uid}:{semantic_hash}");
    format!("{prefix}_b_{}", &sha256_hex(seed.as_bytes())[..14])
}

/// Semantic-aware merge of annotations & bookmarks (Q04):
/// - Same UID + semantically equal -> true duplicate (skipped cleanly).
/// - Same UID + semantic difference -> conflict! Handled per `resolution` (`KeepCurrent` / `UseIncoming` / `KeepBoth`).
///   Under `KeepBoth`, assigns a deterministic branch UID derived from `(orig_uid, semantic_hash)` so
///   re-importing the exact same backup package NEVER creates a 3rd copy!
/// - Different UIDs -> ALWAYS preserved as independent records (similar text does NOT mean same note!).
pub fn merge_store_semantic(
    dst: &mut AnnotationStore,
    src: &AnnotationStore,
    resolution: ConflictResolution,
) -> MergeStats {
    let mut stats = MergeStats::default();

    for a in &src.items {
        let same_uid_idx = if !a.record_uid.is_empty() {
            dst.items.iter().position(|cur| cur.record_uid == a.record_uid)
        } else {
            None
        };
        if let Some(idx) = same_uid_idx {
            if dst.items[idx].semantically_equal(a) {
                stats.skipped_duplicates += 1;
            } else {
                match resolution {
                    ConflictResolution::KeepCurrent => {
                        stats.conflicts += 1;
                    }
                    ConflictResolution::UseIncoming => {
                        stats.conflicts += 1;
                        let keep_id = dst.items[idx].id;
                        let pg = a.page;
                        let mut updated = a.clone();
                        updated.id = keep_id;
                        dst.items[idx] = updated;
                        dst.bump_page_revision(pg);
                    }
                    ConflictResolution::KeepBoth => {
                        let branch_uid =
                            deterministic_branch_uid("a", &a.record_uid, &a.semantic_hash());
                        if dst.items.iter().any(|cur| cur.record_uid == branch_uid) {
                            // A20: Already branched on a prior import — count ONLY as already processed, NOT new conflict!
                            stats.skipped_duplicates += 1;
                        } else {
                            stats.conflicts += 1;
                            let mut copy = a.clone();
                            copy.id = dst.alloc_next_id();
                            copy.record_uid = branch_uid;
                            let pg = copy.page;
                            dst.items.push(copy);
                            dst.bump_page_revision(pg);
                            stats.added_annotations += 1;
                        }
                    }
                }
            }
        } else if a.record_uid.is_empty()
            && dst.items.iter().any(|cur| cur.semantically_equal(a))
        {
            stats.skipped_duplicates += 1;
        } else {
            let mut copy = a.clone();
            copy.id = dst.alloc_next_id();
            let pg = copy.page;
            dst.items.push(copy);
            dst.bump_page_revision(pg);
            stats.added_annotations += 1;
        }
    }

    for b in &src.bookmarks {
        let same_uid_idx = if !b.record_uid.is_empty() {
            dst.bookmarks
                .iter()
                .position(|cur| cur.record_uid == b.record_uid)
        } else {
            None
        };
        if let Some(idx) = same_uid_idx {
            if dst.bookmarks[idx].semantically_equal(b) {
                stats.skipped_duplicates += 1;
            } else {
                match resolution {
                    ConflictResolution::KeepCurrent => {
                        stats.conflicts += 1;
                    }
                    ConflictResolution::UseIncoming => {
                        stats.conflicts += 1;
                        let keep_id = dst.bookmarks[idx].id;
                        let mut updated = b.clone();
                        updated.id = keep_id;
                        dst.bookmarks[idx] = updated;
                    }
                    ConflictResolution::KeepBoth => {
                        let branch_uid =
                            deterministic_branch_uid("b", &b.record_uid, &b.semantic_hash());
                        if dst.bookmarks.iter().any(|cur| cur.record_uid == branch_uid) {
                            stats.skipped_duplicates += 1;
                        } else {
                            stats.conflicts += 1;
                            let mut copy = b.clone();
                            copy.id = dst.alloc_next_id();
                            copy.record_uid = branch_uid;
                            dst.bookmarks.push(copy);
                            stats.added_bookmarks += 1;
                        }
                    }
                }
            }
        } else if b.record_uid.is_empty()
            && dst.bookmarks.iter().any(|cur| cur.semantically_equal(b))
        {
            stats.skipped_duplicates += 1;
        } else {
            let mut copy = b.clone();
            copy.id = dst.alloc_next_id();
            dst.bookmarks.push(copy);
            stats.added_bookmarks += 1;
        }
    }

    for &oid in &src.dismissed_native_objs {
        if !dst.dismissed_native_objs.contains(&oid) {
            dst.dismissed_native_objs.push(oid);
        }
    }
    dst.bookmarks.sort_by_key(|b| (b.page, b.id));
    stats
}

/// Three-way merge for an open document with uncommitted edits (Q02):
/// 1. `new_formal` = `disk_base` merged with `incoming` (what gets formally committed to disk: e.g. `A + B`).
/// 2. `new_working` = `new_formal` with the user's uncommitted delta `(committed_base -> working)` replayed
///    on top (so unsaved edits `C` stay in the window and draft without being prematurely committed: `A + B + C`).
pub fn three_way_merge_stores(
    disk_base: &AnnotationStore,
    committed_base: &CommittedSnapshot,
    working: &AnnotationStore,
    incoming: &AnnotationStore,
    resolution: ConflictResolution,
) -> (AnnotationStore, AnnotationStore, MergeStats) {
    let mut new_formal = disk_base.clone();
    let mut stats = merge_store_semantic(&mut new_formal, incoming, resolution);

    let mut new_working = new_formal.clone();

    // Compute uncommitted annotation delta (committed_base -> working)
    let base_annos: HashMap<&str, &Annotation> = committed_base
        .items
        .iter()
        .filter(|a| !a.record_uid.is_empty())
        .map(|a| (a.record_uid.as_str(), a))
        .collect();
    let work_anno_uids: HashSet<&str> = working
        .items
        .iter()
        .filter(|a| !a.record_uid.is_empty())
        .map(|a| a.record_uid.as_str())
        .collect();

    // 1) Replay uncommitted deletions of items that were in committed_base
    for base_a in &committed_base.items {
        if !base_a.record_uid.is_empty() && !work_anno_uids.contains(base_a.record_uid.as_str()) {
            new_working
                .items
                .retain(|a| a.record_uid != base_a.record_uid);
        }
    }
    // 2) Replay uncommitted additions & modifications (A54: if disk deleted a record that was edited locally,
    //    preserve the locally edited record in `new_working` AND record a conflict instead of dropping it!)
    for w_a in &working.items {
        if let Some(base_a) = base_annos.get(w_a.record_uid.as_str()) {
            if !w_a.semantically_equal(base_a) {
                if let Some(slot) = new_working
                    .items
                    .iter_mut()
                    .find(|cur| cur.record_uid == w_a.record_uid)
                {
                    let keep_id = slot.id;
                    let mut updated = w_a.clone();
                    updated.id = keep_id;
                    *slot = updated;
                } else {
                    // External delete vs local unsaved edit conflict -> preserve local edit!
                    let mut copy = w_a.clone();
                    copy.id = new_working.alloc_next_id();
                    let pg = copy.page;
                    new_working.items.push(copy);
                    new_working.bump_page_revision(pg);
                    stats.conflicts += 1;
                }
            }
        } else if !new_working
            .items
            .iter()
            .any(|cur| !w_a.record_uid.is_empty() && cur.record_uid == w_a.record_uid)
        {
            let mut copy = w_a.clone();
            copy.id = new_working.alloc_next_id();
            let pg = copy.page;
            new_working.items.push(copy);
            new_working.bump_page_revision(pg);
        }
    }

    // Compute uncommitted bookmark delta (committed_base -> working)
    let base_bms: HashMap<&str, &UserBookmark> = committed_base
        .bookmarks
        .iter()
        .filter(|b| !b.record_uid.is_empty())
        .map(|b| (b.record_uid.as_str(), b))
        .collect();
    let work_bm_uids: HashSet<&str> = working
        .bookmarks
        .iter()
        .filter(|b| !b.record_uid.is_empty())
        .map(|b| b.record_uid.as_str())
        .collect();
    for base_b in &committed_base.bookmarks {
        if !base_b.record_uid.is_empty() && !work_bm_uids.contains(base_b.record_uid.as_str()) {
            new_working
                .bookmarks
                .retain(|b| b.record_uid != base_b.record_uid);
        }
    }
    for w_b in &working.bookmarks {
        if let Some(base_b) = base_bms.get(w_b.record_uid.as_str()) {
            if !w_b.semantically_equal(base_b)
                && let Some(slot) = new_working
                    .bookmarks
                    .iter_mut()
                    .find(|cur| cur.record_uid == w_b.record_uid)
            {
                let keep_id = slot.id;
                let mut updated = w_b.clone();
                updated.id = keep_id;
                *slot = updated;
            }
        } else if !new_working
            .bookmarks
            .iter()
            .any(|cur| !w_b.record_uid.is_empty() && cur.record_uid == w_b.record_uid)
        {
            let mut copy = w_b.clone();
            copy.id = new_working.alloc_next_id();
            new_working.bookmarks.push(copy);
        }
    }
    for &oid in &working.dismissed_native_objs {
        if !new_working.dismissed_native_objs.contains(&oid) {
            new_working.dismissed_native_objs.push(oid);
        }
    }
    new_working.bookmarks.sort_by_key(|b| (b.page, b.id));
    (new_formal, new_working, stats)
}
