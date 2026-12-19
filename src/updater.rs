//! Cross-platform GitHub Releases auto-updater (zero extra Rust crates).
//!
//! Uses the OS native `curl` binary (built into Windows 10/11, macOS, and standard Linux) with
//! hidden console spawning (`CREATE_NO_WINDOW` on Windows) so HTTPS uses the native OS TLS stack
//! and system proxy settings cleanly. Verifies downloaded installers against `SHA256SUMS.txt`
//! when published alongside the release.

use eframe::egui;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

pub const RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/atobelix/TocoReader/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/atobelix/TocoReader/releases";

/// Parsed semantic version (`major.minor.patch` + optional prerelease tag).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p.split('+').next().unwrap_or(p).to_owned())),
            None => (s.split('+').next().unwrap_or(s), None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let patch = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub expected_sha256: Option<String>,
}

#[derive(Clone, Debug)]
pub struct UpdateRelease {
    pub version: String,
    pub body: String,
    pub published_date: String,
    pub html_url: String,
    pub asset: Option<ReleaseAsset>,
}

#[derive(Clone, Debug, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(UpdateRelease),
    Downloading {
        release: UpdateRelease,
        downloaded: u64,
        total: u64,
    },
    ReadyToInstall {
        release: UpdateRelease,
        installer_path: PathBuf,
    },
    Error(String),
}

impl UpdateStatus {
    /// True when the sidebar update indicator should appear beside the theme button.
    pub fn should_show_badge(&self, skipped_version: Option<&str>) -> bool {
        match self {
            Self::Available(r) => skipped_version != Some(r.version.as_str()),
            Self::Downloading { .. } | Self::ReadyToInstall { .. } => true,
            _ => false,
        }
    }

    pub fn release(&self) -> Option<&UpdateRelease> {
        match self {
            Self::Available(r)
            | Self::Downloading { release: r, .. }
            | Self::ReadyToInstall { release: r, .. } => Some(r),
            _ => None,
        }
    }
}

enum WorkerEvent {
    CheckDone(Result<Option<UpdateRelease>, String>),
    DownloadProgress {
        downloaded: u64,
        total: u64,
    },
    DownloadDone(Result<PathBuf, String>),
}

/// Non-blocking update controller polled from the UI frame loop.
pub struct UpdateController {
    pub status: UpdateStatus,
    pub modal_open: bool,
    rx: Option<mpsc::Receiver<WorkerEvent>>,
    cancel_flag: Option<Arc<AtomicBool>>,
    /// True when the user explicitly clicked "Check for Updates" (shows UpToDate / Error feedback).
    manual_check: bool,
}

impl Default for UpdateController {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            modal_open: false,
            rx: None,
            cancel_flag: None,
            manual_check: false,
        }
    }
}

impl UpdateController {
    pub fn is_busy(&self) -> bool {
        matches!(
            self.status,
            UpdateStatus::Checking | UpdateStatus::Downloading { .. }
        )
    }

    pub fn start_check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.is_busy() {
            return;
        }
        self.manual_check = manual;
        self.status = UpdateStatus::Checking;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let repaint = ctx.clone();
        let current = env!("CARGO_PKG_VERSION").to_owned();
        let _ = std::thread::Builder::new()
            .name("tocoreader-update-check".into())
            .spawn(move || {
                let res = fetch_latest_release(&current);
                let _ = tx.send(WorkerEvent::CheckDone(res));
                repaint.request_repaint();
            });
    }

    pub fn start_download(&mut self, ctx: &egui::Context) {
        let Some(release) = self.status.release().cloned() else {
            return;
        };
        let Some(asset) = release.asset.clone() else {
            let _ = crate::sys_integration::open_external_url(&release.html_url);
            return;
        };
        let total = asset.size;
        self.status = UpdateStatus::Downloading {
            release: release.clone(),
            downloaded: 0,
            total,
        };
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.rx = Some(rx);
        self.cancel_flag = Some(cancel.clone());
        let repaint = ctx.clone();

        let _ = std::thread::Builder::new()
            .name("tocoreader-update-dl".into())
            .spawn(move || {
                let res = download_asset_with_progress(&asset, &tx, &repaint, &cancel);
                let _ = tx.send(WorkerEvent::DownloadDone(res));
                repaint.request_repaint();
            });
    }

    pub fn cancel_download(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let UpdateStatus::Downloading { release, .. } = &self.status {
            self.status = UpdateStatus::Available(release.clone());
        }
        self.rx = None;
    }

    /// Poll worker messages once per frame. Returns an optional status message on manual check completion.
    pub fn poll(&mut self) -> Option<UpdatePollEvent> {
        let rx = self.rx.as_ref()?;
        let mut finish = false;
        let mut poll_evt = None;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                WorkerEvent::CheckDone(Ok(Some(release))) => {
                    self.status = UpdateStatus::Available(release.clone());
                    poll_evt = Some(UpdatePollEvent::UpdateFound {
                        manual: self.manual_check,
                        version: release.version,
                    });
                    finish = true;
                }
                WorkerEvent::CheckDone(Ok(None)) => {
                    self.status = UpdateStatus::UpToDate;
                    if self.manual_check {
                        poll_evt = Some(UpdatePollEvent::UpToDate);
                    }
                    finish = true;
                }
                WorkerEvent::CheckDone(Err(err)) => {
                    crate::logger::log_warn("updater", &err);
                    if self.manual_check {
                        self.status = UpdateStatus::Error(err.clone());
                        poll_evt = Some(UpdatePollEvent::Failed(err));
                    } else {
                        // Silent background check failures never nag the user
                        self.status = UpdateStatus::Idle;
                    }
                    finish = true;
                }
                WorkerEvent::DownloadProgress { downloaded, total } => {
                    if let UpdateStatus::Downloading {
                        downloaded: d,
                        total: t,
                        ..
                    } = &mut self.status
                    {
                        *d = downloaded;
                        if total > 0 {
                            *t = total;
                        }
                    }
                }
                WorkerEvent::DownloadDone(Ok(path)) => {
                    if let Some(release) = self.status.release().cloned() {
                        self.status = UpdateStatus::ReadyToInstall {
                            release,
                            installer_path: path,
                        };
                    }
                    self.cancel_flag = None;
                    finish = true;
                }
                WorkerEvent::DownloadDone(Err(err)) => {
                    let was_canceled = self
                        .cancel_flag
                        .as_ref()
                        .is_some_and(|f| f.load(Ordering::Relaxed));
                    self.cancel_flag = None;
                    if !was_canceled {
                        crate::logger::log_error("updater_dl", &err);
                        self.status = UpdateStatus::Error(err.clone());
                        poll_evt = Some(UpdatePollEvent::Failed(err));
                    }
                    finish = true;
                }
            }
        }
        if finish {
            self.rx = None;
        }
        poll_evt
    }
}

pub enum UpdatePollEvent {
    UpdateFound { manual: bool, version: String },
    UpToDate,
    Failed(String),
}

// =============================================================================
// GitHub API Parsing & Platform Asset Selection
// =============================================================================

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn curl_command() -> Command {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("curl.exe");
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = Command::new("curl");
    cmd.stdin(Stdio::null());
    cmd
}

fn curl_fetch_text(url: &str, timeout_secs: u32) -> Result<String, String> {
    let output = curl_command()
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "8",
            "--max-time",
            &timeout_secs.to_string(),
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: TocoReader/{}", env!("CARGO_PKG_VERSION")),
            url,
        ])
        .output()
        .map_err(|e| format!("Failed to invoke curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("HTTP request failed ({})", output.status)
        } else {
            stderr
        });
    }
    String::from_utf8(output.stdout).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

/// Strictly allow downloads only from official GitHub / GitHub Release CDN HTTPS endpoints.
pub fn is_allowed_download_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host_l = host.to_ascii_lowercase();
    match host_l.as_str() {
        "github.com" => {
            path.starts_with("atobelix/TocoReader/releases/")
        }
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => !path.is_empty(),
        _ => false,
    }
}

fn fetch_latest_release(current_version: &str) -> Result<Option<UpdateRelease>, String> {
    let json = curl_fetch_text(RELEASES_LATEST_API, 12)?;
    let mut rel = match parse_release_if_newer(&json, current_version, current_platform_target())? {
        Some(r) => r,
        None => return Ok(None),
    };

    // Fetch SHA256SUMS.txt from an allowed GitHub release URL so downloads enforce fail-closed verification
    if let Ok(parsed) = serde_json::from_str::<GhRelease>(&json)
        && let Some(ref mut asset) = rel.asset
        && let Some(sums) = parsed
            .assets
            .iter()
            .find(|a| a.name.to_ascii_uppercase().contains("SHA256SUMS"))
        && is_allowed_download_url(&sums.browser_download_url)
        && let Ok(sums_text) = curl_fetch_text(&sums.browser_download_url, 10)
    {
        asset.expected_sha256 = lookup_sha256_in_sums(&sums_text, &asset.name);
    }

    Ok(Some(rel))
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformTarget {
    WindowsX64,
    MacosArm64,
    MacosX64,
    LinuxX64,
}

pub fn current_platform_target() -> PlatformTarget {
    #[cfg(target_os = "windows")]
    {
        PlatformTarget::WindowsX64
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        PlatformTarget::MacosArm64
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        PlatformTarget::MacosX64
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        PlatformTarget::LinuxX64
    }
}

pub fn select_best_asset(
    assets: &[(&str, &str, u64)],
    target: PlatformTarget,
) -> Option<ReleaseAsset> {
    let score = |name: &str| -> u8 {
        let lower = name.to_ascii_lowercase();
        if lower.contains("sha256") || lower.ends_with(".txt") || lower.ends_with(".sig") {
            return 0;
        }
        match target {
            PlatformTarget::WindowsX64 => {
                if lower.ends_with(".exe") && (lower.contains("setup") || lower.contains("windows")) {
                    100
                } else if lower.ends_with(".msi") {
                    90
                } else if lower.ends_with(".zip") && lower.contains("windows") {
                    70
                } else {
                    0
                }
            }
            PlatformTarget::MacosArm64 => {
                if lower.ends_with(".dmg") && (lower.contains("arm64") || lower.contains("aarch64")) {
                    100
                } else if lower.ends_with(".dmg") && lower.contains("universal") {
                    90
                } else if lower.ends_with(".dmg") {
                    50
                } else {
                    0
                }
            }
            PlatformTarget::MacosX64 => {
                if lower.ends_with(".dmg") && (lower.contains("x64") || lower.contains("x86_64") || lower.contains("intel")) {
                    100
                } else if lower.ends_with(".dmg") && lower.contains("universal") {
                    90
                } else {
                    0
                }
            }
            PlatformTarget::LinuxX64 => {
                if lower.ends_with(".deb") {
                    100
                } else if lower.ends_with(".appimage") {
                    95
                } else if lower.ends_with(".tar.gz") && lower.contains("linux") {
                    80
                } else {
                    0
                }
            }
        }
    };

    assets
        .iter()
        .filter_map(|&(name, url, size)| {
            let s = score(name);
            (s > 0).then_some((s, name, url, size))
        })
        .max_by_key(|(s, _, _, _)| *s)
        .map(|(_, name, url, size)| ReleaseAsset {
            name: name.to_owned(),
            download_url: url.to_owned(),
            size,
            expected_sha256: None,
        })
}

pub fn parse_release_if_newer(
    json: &str,
    current_version: &str,
    target: PlatformTarget,
) -> Result<Option<UpdateRelease>, String> {
    let gh: GhRelease =
        serde_json::from_str(json).map_err(|e| format!("Failed to parse release JSON: {e}"))?;
    if gh.draft || gh.prerelease {
        return Ok(None);
    }
    let cur = SemVer::parse(current_version)
        .ok_or_else(|| format!("Invalid current version: {current_version}"))?;
    let latest =
        SemVer::parse(&gh.tag_name).ok_or_else(|| format!("Invalid release tag: {}", gh.tag_name))?;
    if latest <= cur {
        return Ok(None);
    }
    let asset_tuples: Vec<(&str, &str, u64)> = gh
        .assets
        .iter()
        .map(|a| (a.name.as_str(), a.browser_download_url.as_str(), a.size))
        .collect();
    let asset = select_best_asset(&asset_tuples, target);
    let version = gh.tag_name.trim_start_matches(['v', 'V']).to_owned();
    let published_date = gh.published_at.split('T').next().unwrap_or("").to_owned();
    let html_url = if gh.html_url.is_empty() {
        RELEASES_PAGE_URL.to_owned()
    } else {
        gh.html_url
    };
    Ok(Some(UpdateRelease {
        version,
        body: gh.body,
        published_date,
        html_url,
        asset,
    }))
}

pub fn lookup_sha256_in_sums(sums_text: &str, filename: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name.eq_ignore_ascii_case(filename)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn download_asset_with_progress(
    asset: &ReleaseAsset,
    tx: &mpsc::Sender<WorkerEvent>,
    repaint: &egui::Context,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    if !is_allowed_download_url(&asset.download_url) {
        return Err("Refusing update download from untrusted host".into());
    }
    let expected = asset.expected_sha256.as_deref().ok_or_else(|| {
        "Release SHA256SUMS.txt checksum is missing; refusing unverified installer download"
            .to_owned()
    })?;

    let dir = crate::paths::updates_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create updates directory: {e}"))?;
    let safe_name: String = asset
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let final_path = dir.join(&safe_name);
    let part_path = dir.join(format!("{safe_name}.part"));
    let _ = std::fs::remove_file(&part_path);

    let mut child = curl_command()
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            "600",
            "-H",
            &format!("User-Agent: TocoReader/{}", env!("CARGO_PKG_VERSION")),
            "-o",
        ])
        .arg(&part_path)
        .arg(&asset.download_url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to launch download: {e}"))?;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&part_path);
            return Err("Download cancelled".into());
        }
        if let Ok(meta) = std::fs::metadata(&part_path) {
            let _ = tx.send(WorkerEvent::DownloadProgress {
                downloaded: meta.len(),
                total: asset.size,
            });
            repaint.request_repaint();
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = std::fs::remove_file(&part_path);
                    let mut err_buf = String::new();
                    if let Some(mut se) = child.stderr.take() {
                        use std::io::Read;
                        let _ = se.read_to_string(&mut err_buf);
                    }
                    let msg = err_buf.trim();
                    return Err(if msg.is_empty() {
                        format!("Download failed ({status})")
                    } else {
                        msg.to_owned()
                    });
                }
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                let _ = std::fs::remove_file(&part_path);
                return Err(format!("Download monitor error: {e}"));
            }
        }
    }

    let bytes = std::fs::read(&part_path).map_err(|e| format!("Failed to read download: {e}"))?;
    let digest = crate::pdf_crypto::sha256(&bytes);
    let mut actual = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut actual, "{b:02x}");
    }
    if !actual.eq_ignore_ascii_case(expected) {
        let _ = std::fs::remove_file(&part_path);
        return Err("Downloaded file failed SHA-256 integrity verification".into());
    }

    let _ = std::fs::remove_file(&final_path);
    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Failed to finalize downloaded installer: {e}"))?;
    Ok(final_path)
}

/// Launch the downloaded installer for the current platform.
/// Returns `Ok(true)` if the app should exit to allow in-place upgrade (Windows installer),
/// or `Ok(false)` if the installer/archive was opened externally.
pub fn launch_installer(path: &Path) -> Result<bool, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    #[cfg(target_os = "windows")]
    {
        if ext == "exe" {
            Command::new(path)
                .spawn()
                .map_err(|e| format!("Failed to start installer: {e}"))?;
            return Ok(true);
        }
        crate::sys_integration::reveal_in_explorer(path)?;
        Ok(false)
    }
    #[cfg(target_os = "macos")]
    {
        if ext == "dmg" {
            Command::new("open")
                .arg(path)
                .spawn()
                .map_err(|e| format!("Failed to open disk image: {e}"))?;
            return Ok(false);
        }
        crate::sys_integration::reveal_in_explorer(path)?;
        Ok(false)
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = ext;
        crate::sys_integration::reveal_in_explorer(path)?;
        Ok(false)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes as f64 >= KB {
        format!("{:.0} KB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_and_release_asset_selection() {
        assert!(SemVer::parse("v0.2.0").unwrap() > SemVer::parse("0.1.0").unwrap());
        assert!(SemVer::parse("1.0.0").unwrap() > SemVer::parse("1.0.0-beta.1").unwrap());
        assert_eq!(SemVer::parse("v0.1.0"), SemVer::parse("0.1.0"));

        let sample_json = r###"{
            "tag_name": "v0.2.0",
            "name": "TocoReader v0.2.0",
            "body": "## Highlights\n- Auto-update support\n- Malformed PDF hardening",
            "draft": false,
            "prerelease": false,
            "published_at": "2026-12-18T10:00:00Z",
            "html_url": "https://github.com/atobelix/TocoReader/releases/tag/v0.2.0",
            "assets": [
                {"name": "SHA256SUMS.txt", "browser_download_url": "https://example/sums", "size": 512},
                {"name": "TocoReader-v0.2.0-windows-x64-portable.zip", "browser_download_url": "https://example/win.zip", "size": 17000000},
                {"name": "TocoReader-v0.2.0-windows-x64-setup.exe", "browser_download_url": "https://example/win.exe", "size": 15000000},
                {"name": "TocoReader-v0.2.0-macos-arm64.dmg", "browser_download_url": "https://example/mac-arm.dmg", "size": 16000000},
                {"name": "TocoReader-v0.2.0-linux-x64.deb", "browser_download_url": "https://example/linux.deb", "size": 14000000}
            ]
        }"###;

        let win = parse_release_if_newer(sample_json, "0.1.0", PlatformTarget::WindowsX64)
            .unwrap()
            .unwrap();
        assert_eq!(win.version, "0.2.0");
        assert_eq!(win.published_date, "2026-12-18");
        assert_eq!(win.asset.unwrap().name, "TocoReader-v0.2.0-windows-x64-setup.exe");

        let mac = parse_release_if_newer(sample_json, "0.1.0", PlatformTarget::MacosArm64)
            .unwrap()
            .unwrap();
        assert_eq!(mac.asset.unwrap().name, "TocoReader-v0.2.0-macos-arm64.dmg");

        let lin = parse_release_if_newer(sample_json, "0.1.0", PlatformTarget::LinuxX64)
            .unwrap()
            .unwrap();
        assert_eq!(lin.asset.unwrap().name, "TocoReader-v0.2.0-linux-x64.deb");

        // Same or older version yields None
        assert!(parse_release_if_newer(sample_json, "0.2.0", PlatformTarget::WindowsX64)
            .unwrap()
            .is_none());
        assert!(parse_release_if_newer(sample_json, "0.3.0", PlatformTarget::WindowsX64)
            .unwrap()
            .is_none());

        let sums = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  TocoReader-v0.2.0-windows-x64-setup.exe\n";
        assert_eq!(
            lookup_sha256_in_sums(sums, "TocoReader-v0.2.0-windows-x64-setup.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );

        assert!(is_allowed_download_url(
            "https://github.com/atobelix/TocoReader/releases/download/v0.1.1/TocoReader-v0.1.1-windows-x64-setup.exe"
        ));
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/asset"
        ));
        assert!(!is_allowed_download_url(
            "http://github.com/atobelix/TocoReader/releases/download/v0.1.1/setup.exe"
        ));
        assert!(!is_allowed_download_url(
            "https://evil.example.com/TocoReader-setup.exe"
        ));
        assert!(!is_allowed_download_url(
            "https://github.com/other/repo/releases/download/v1.0.0/setup.exe"
        ));
    }
}
