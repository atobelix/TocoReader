//! Lightweight local error & diagnostic logger (`TocoReader/logs/tocoreader.log`).
//!
//! Purely local, zero network telemetry, bounded by automatic size rotation (~512 KB cap)
//! so malformed PDFs or OS integration issues can be diagnosed without bloating disk space.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 512 * 1024;
static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub fn log_file_path() -> PathBuf {
    crate::paths::log_file()
}

pub fn log_error(scope: &str, message: &str) {
    write_entry(&log_file_path(), "ERROR", scope, message);
}

pub fn log_warn(scope: &str, message: &str) {
    write_entry(&log_file_path(), "WARN", scope, message);
}

pub fn write_entry(path: &Path, level: &str, scope: &str, message: &str) {
    let lock = LOG_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock();

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    // Rotate if log exceeds MAX_LOG_BYTES
    if let Ok(meta) = fs::metadata(path)
        && meta.len() >= MAX_LOG_BYTES
    {
        let backup = path.with_extension("log.1");
        let _ = fs::remove_file(&backup);
        let _ = fs::rename(path, &backup);
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let clean_msg = message.replace(['\r', '\n'], " ");

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{ts}] [{level}] [{scope}] {clean_msg}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logger_writes_and_rotates_cleanly() {
        let dir = std::env::temp_dir().join(format!("tocoreader_log_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log_path = dir.join("tocoreader.log");

        write_entry(&log_path, "ERROR", "pdf_parse", "unexpected EOF\nin xref");
        let content = fs::read_to_string(&log_path).expect("log file must exist");
        assert!(content.contains("[ERROR] [pdf_parse] unexpected EOF in xref"));

        // Seed oversized file and verify rotation
        fs::write(&log_path, vec![b'x'; (MAX_LOG_BYTES + 16) as usize]).unwrap();
        write_entry(&log_path, "WARN", "export", "rotated entry");
        assert!(log_path.with_extension("log.1").exists());
        let fresh = fs::read_to_string(&log_path).unwrap();
        assert!(fresh.contains("rotated entry"));
        assert!(fresh.len() < 256);

        let _ = fs::remove_dir_all(&dir);
    }
}
