//! Persistent disk cache for Recent-Files PDF cover thumbnails.
//!
//! Validates every cache hit strictly against canonical file path, exact byte length,
//! and exact filesystem modification timestamp (`mtime` seconds + nanoseconds) so stale
//! covers are never shown while avoiding repeated full-PDF reads on startup.

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const CACHE_MAGIC: &[u8; 8] = b"OPCV0001";
const MAX_CACHED_FILES: usize = 64;
const MAX_DIM: u32 = 2048;

#[derive(Clone, Debug)]
pub struct CachedCover {
    pub width: usize,
    pub height: usize,
    pub rgba_premul: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct CoverCache {
    dir: PathBuf,
}

impl CoverCache {
    pub fn default_location() -> Option<Self> {
        Some(Self::new(crate::paths::cover_cache_dir()))
    }

    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self, pdf_path: &Path) -> Option<CachedCover> {
        let (canon, file_size, mtime_secs, mtime_nanos) = file_fingerprint(pdf_path)?;
        let entry_path = self.entry_path(&canon);
        let raw = std::fs::read(&entry_path).ok()?;
        match decode_entry(&raw, &canon, file_size, mtime_secs, mtime_nanos) {
            Some(cover) => Some(cover),
            None => {
                // Remove stale or corrupted cache entry cleanly.
                let _ = std::fs::remove_file(&entry_path);
                None
            }
        }
    }

    pub fn store(&self, pdf_path: &Path, width: usize, height: usize, rgba_premul: &[u8]) {
        if width == 0
            || height == 0
            || width as u32 > MAX_DIM
            || height as u32 > MAX_DIM
            || rgba_premul.len() != width.saturating_mul(height).saturating_mul(4)
        {
            return;
        }
        let Some((canon, file_size, mtime_secs, mtime_nanos)) = file_fingerprint(pdf_path) else {
            return;
        };
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let Some(encoded) = encode_entry(
            &canon,
            file_size,
            mtime_secs,
            mtime_nanos,
            width as u32,
            height as u32,
            rgba_premul,
        ) else {
            return;
        };

        let dst = self.entry_path(&canon);
        let tmp_name = format!(
            "{}.{}.{:?}.tmp",
            hash_path_key(&canon),
            std::process::id(),
            std::thread::current().id()
        );
        let tmp = self.dir.join(tmp_name);
        if std::fs::write(&tmp, encoded).is_ok() {
            // Atomic swap on POSIX; remove-then-rename fallback on Windows if target exists.
            if std::fs::rename(&tmp, &dst).is_err() {
                let _ = std::fs::remove_file(&dst);
                if std::fs::rename(&tmp, &dst).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
        self.prune_if_needed();
    }

    fn entry_path(&self, canon: &str) -> PathBuf {
        self.dir.join(format!("{}.opcv", hash_path_key(canon)))
    }

    fn prune_if_needed(&self) {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut entries: Vec<(PathBuf, SystemTime)> = Vec::new();
        for ent in rd.flatten() {
            let path = ent.path();
            if path.extension().and_then(|e| e.to_str()) != Some("opcv") {
                continue;
            }
            let modified = ent
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            entries.push((path, modified));
        }
        if entries.len() <= MAX_CACHED_FILES {
            return;
        }
        entries.sort_by_key(|(_, t)| *t);
        let excess = entries.len().saturating_sub(MAX_CACHED_FILES);
        for (path, _) in entries.into_iter().take(excess) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn file_fingerprint(path: &Path) -> Option<(String, u64, u64, u32)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let dur = modified.duration_since(UNIX_EPOCH).unwrap_or_default();
    let canon = std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    #[cfg(target_os = "windows")]
    let canon = canon.to_lowercase();
    Some((canon, meta.len(), dur.as_secs(), dur.subsec_nanos()))
}

fn hash_path_key(canon: &str) -> String {
    // Two independent 64-bit FNV-1a passes with distinct seeds -> 128-bit collision-free filename key.
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in canon.as_bytes() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 ^= (b.rotate_left(3)) as u64;
        h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h1:016x}{h2:016x}")
}

fn encode_entry(
    canon: &str,
    file_size: u64,
    mtime_secs: u64,
    mtime_nanos: u32,
    width: u32,
    height: u32,
    rgba_premul: &[u8],
) -> Option<Vec<u8>> {
    let path_bytes = canon.as_bytes();
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(rgba_premul.len() / 4), Compression::fast());
    encoder.write_all(rgba_premul).ok()?;
    let compressed = encoder.finish().ok()?;

    let mut out = Vec::with_capacity(40 + path_bytes.len() + compressed.len());
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&mtime_secs.to_le_bytes());
    out.extend_from_slice(&mtime_nanos.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&(path_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(path_bytes);
    out.extend_from_slice(&compressed);
    Some(out)
}

fn decode_entry(
    raw: &[u8],
    expected_canon: &str,
    expected_size: u64,
    expected_secs: u64,
    expected_nanos: u32,
) -> Option<CachedCover> {
    if raw.len() < 40 || &raw[0..8] != CACHE_MAGIC {
        return None;
    }
    let file_size = u64::from_le_bytes(raw[8..16].try_into().ok()?);
    let mtime_secs = u64::from_le_bytes(raw[16..24].try_into().ok()?);
    let mtime_nanos = u32::from_le_bytes(raw[24..28].try_into().ok()?);
    let width = u32::from_le_bytes(raw[28..32].try_into().ok()?);
    let height = u32::from_le_bytes(raw[32..36].try_into().ok()?);
    let path_len = u32::from_le_bytes(raw[36..40].try_into().ok()?) as usize;

    if file_size != expected_size
        || mtime_secs != expected_secs
        || mtime_nanos != expected_nanos
        || width == 0
        || height == 0
        || width > MAX_DIM
        || height > MAX_DIM
    {
        return None;
    }

    let path_end = 40usize.checked_add(path_len)?;
    if raw.len() <= path_end {
        return None;
    }
    let stored_path = std::str::from_utf8(&raw[40..path_end]).ok()?;
    if stored_path != expected_canon {
        return None;
    }

    let expected_bytes = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    let mut decoder = ZlibDecoder::new(&raw[path_end..]);
    let mut rgba_premul = Vec::with_capacity(expected_bytes);
    decoder.read_to_end(&mut rgba_premul).ok()?;
    if rgba_premul.len() != expected_bytes {
        return None;
    }
    Some(CachedCover {
        width: width as usize,
        height: height as usize,
        rgba_premul,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_cover_cache_roundtrips_validates_mtime_and_recovers_from_corruption() {
        let root = std::env::temp_dir().join(format!(
            "tocoreader_cover_cache_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let pdf_file = root.join("sample.pdf");
        std::fs::write(&pdf_file, b"%PDF-1.4\nhello").unwrap();

        let cache = CoverCache::new(root.join("cache"));
        assert!(cache.load(&pdf_file).is_none());

        let pixels = vec![120u8, 180, 220, 255, 10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255];
        cache.store(&pdf_file, 2, 2, &pixels);

        let hit = cache.load(&pdf_file).expect("cache should hit for unchanged file");
        assert_eq!(hit.width, 2);
        assert_eq!(hit.height, 2);
        assert_eq!(hit.rgba_premul, pixels);

        // Modifying the file changes length (and/or mtime) -> cache MUST strictly invalidate
        std::fs::write(&pdf_file, b"%PDF-1.4\nhello modified content!").unwrap();
        assert!(
            cache.load(&pdf_file).is_none(),
            "modified PDF must invalidate stale cached cover"
        );

        // Corrupt cache file -> gracefully returns None and cleans up
        cache.store(&pdf_file, 2, 2, &pixels);
        let (canon, _, _, _) = file_fingerprint(&pdf_file).unwrap();
        let entry_file = cache.entry_path(&canon);
        std::fs::write(&entry_file, b"CORRUPTED_GARBAGE").unwrap();
        assert!(cache.load(&pdf_file).is_none());
        assert!(!entry_file.exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
