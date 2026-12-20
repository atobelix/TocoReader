//! Single source of truth for all TocoReader brand directories, caches, logs, and sidecars.
//!
//! Platform layout:
//! - Windows: `%APPDATA%\TocoReader` (config/data) & `%LOCALAPPDATA%\TocoReader` (cache/logs/updates)
//! - macOS:   `~/Library/Application Support/TocoReader`, `~/Library/Caches/TocoReader`, `~/Library/Logs/TocoReader`
//! - Linux:   XDG Base Directory Specification (`$XDG_CONFIG_HOME`, `$XDG_DATA_HOME`, `$XDG_CACHE_HOME`, `$XDG_STATE_HOME`)

use std::path::{Path, PathBuf};

#[cfg(not(test))]
pub const APP_DIR_NAME: &str = "TocoReader";
pub const SIDECAR_EXT: &str = ".tocoreader.json";
pub const NOTE_ASSETS_EXT: &str = ".tocoreader_assets";

#[cfg(test)]
fn test_root() -> PathBuf {
    std::env::temp_dir().join(format!("tocoreader_test_{}", std::process::id()))
}

#[cfg(not(test))]
fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(not(test))]
fn home_dir() -> Option<PathBuf> {
    env_path("USERPROFILE").or_else(|| env_path("HOME"))
}

/// Directory for user configuration (`settings.json`).
pub fn config_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_root().join("config")
    }
    #[cfg(all(not(test), target_os = "windows"))]
    {
        env_path("APPDATA")
            .or_else(|| home_dir().map(|h| h.join("AppData").join("Roaming")))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
    #[cfg(all(not(test), target_os = "macos"))]
    {
        home_dir()
            .map(|h| h.join("Library").join("Application Support"))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
    #[cfg(all(not(test), not(target_os = "windows"), not(target_os = "macos")))]
    {
        env_path("XDG_CONFIG_HOME")
            .or_else(|| home_dir().map(|h| h.join(".config")))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
}

/// Directory for persistent user data (`note_assets/`, `note_index/`).
pub fn data_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_root().join("data")
    }
    #[cfg(all(not(test), target_os = "windows"))]
    {
        config_dir()
    }
    #[cfg(all(not(test), target_os = "macos"))]
    {
        config_dir()
    }
    #[cfg(all(not(test), not(target_os = "windows"), not(target_os = "macos")))]
    {
        env_path("XDG_DATA_HOME")
            .or_else(|| home_dir().map(|h| h.join(".local").join("share")))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
}

/// Directory for regenerable caches (`cover_cache/`, `updates/`).
pub fn cache_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_root().join("cache")
    }
    #[cfg(all(not(test), target_os = "windows"))]
    {
        env_path("LOCALAPPDATA")
            .or_else(|| env_path("APPDATA"))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
    #[cfg(all(not(test), target_os = "macos"))]
    {
        home_dir()
            .map(|h| h.join("Library").join("Caches"))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
    #[cfg(all(not(test), not(target_os = "windows"), not(target_os = "macos")))]
    {
        env_path("XDG_CACHE_HOME")
            .or_else(|| home_dir().map(|h| h.join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
}

/// Directory for local diagnostic logs (`tocoreader.log`).
pub fn logs_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_root().join("logs")
    }
    #[cfg(all(not(test), target_os = "windows"))]
    {
        cache_dir().join("logs")
    }
    #[cfg(all(not(test), target_os = "macos"))]
    {
        home_dir()
            .map(|h| h.join("Library").join("Logs"))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
    }
    #[cfg(all(not(test), not(target_os = "windows"), not(target_os = "macos")))]
    {
        env_path("XDG_STATE_HOME")
            .or_else(|| home_dir().map(|h| h.join(".local").join("state")))
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_DIR_NAME)
            .join("logs")
    }
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn note_assets_dir() -> PathBuf {
    data_dir().join("note_assets")
}

pub fn note_index_dir() -> PathBuf {
    data_dir().join("note_index")
}

pub fn cover_cache_dir() -> PathBuf {
    cache_dir().join("cover_cache")
}

pub fn log_file() -> PathBuf {
    logs_dir().join("tocoreader.log")
}

pub fn updates_dir() -> PathBuf {
    cache_dir().join("updates")
}

pub fn feedback_dir() -> PathBuf {
    data_dir().join("feedback")
}

pub fn drafts_dir() -> PathBuf {
    data_dir().join("drafts")
}

pub fn history_dir() -> PathBuf {
    data_dir().join("history")
}

pub fn staged_ops_dir() -> PathBuf {
    data_dir().join("staged_ops")
}

pub fn pending_imports_dir() -> PathBuf {
    data_dir().join("pending_imports")
}

pub fn doc_bindings_file() -> PathBuf {
    data_dir().join("doc_bindings.json")
}

pub fn search_index_dir() -> PathBuf {
    cache_dir().join("search_index")
}

pub fn sidecar_for(pdf_path: &Path) -> PathBuf {
    let mut os = pdf_path.as_os_str().to_os_string();
    os.push(SIDECAR_EXT);
    PathBuf::from(os)
}

pub fn note_assets_sidecar_for(pdf_path: &Path) -> PathBuf {
    let mut os = pdf_path.as_os_str().to_os_string();
    os.push(NOTE_ASSETS_EXT);
    PathBuf::from(os)
}
