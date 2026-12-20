use eframe::egui;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::Duration;

const IPC_MAGIC_V2: &str = "TOCOREADER_IPC_V2";
const IPC_MAX_FILES: usize = 64;
const IPC_MAX_LINE_BYTES: usize = 4096;

fn is_safe_local_ipc_path(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > IPC_MAX_LINE_BYTES || raw.contains('\0') {
        return false;
    }
    if raw.starts_with("tocoreader://") {
        return raw.len() <= 512 && !raw.chars().any(char::is_control);
    }
    // Reject Windows UNC network paths (`\\server\share`) so local IPC cannot trigger SMB egress
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return false;
    }
    true
}

#[cfg(target_os = "windows")]
fn ipc_lock_path() -> PathBuf {
    crate::paths::cache_dir().join("ipc.lock")
}

#[cfg(not(target_os = "windows"))]
fn ipc_socket_path() -> PathBuf {
    crate::paths::cache_dir().join("ipc.sock")
}

/// If an existing TocoReader instance for the current user is already listening, forward file paths
/// to it (authenticated with a per-user random token on Windows or a 0600 Unix socket on POSIX).
pub fn try_forward_to_existing_instance(files: &[PathBuf]) -> bool {
    let mut payload = String::new();
    #[cfg(target_os = "windows")]
    {
        use std::net::{SocketAddr, TcpStream};
        let Ok(lock_txt) = std::fs::read_to_string(ipc_lock_path()) else {
            return false;
        };
        let mut parts = lock_txt.split_whitespace();
        let Some(port) = parts.next().and_then(|p| p.parse::<u16>().ok()) else {
            return false;
        };
        let Some(token) = parts.next() else {
            return false;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(160)) else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
        payload.push_str(IPC_MAGIC_V2);
        payload.push(' ');
        payload.push_str(token);
        payload.push('\n');
        for f in files.iter().take(IPC_MAX_FILES) {
            let raw_s = f.to_string_lossy();
            if raw_s.starts_with("tocoreader://") {
                if is_safe_local_ipc_path(&raw_s) {
                    payload.push_str(&raw_s);
                    payload.push('\n');
                }
                continue;
            }
            let abs = std::fs::canonicalize(f).unwrap_or_else(|_| f.clone());
            let s = abs.to_string_lossy();
            let clean = s.strip_prefix(r"\\?\").unwrap_or(&s);
            if is_safe_local_ipc_path(clean) {
                payload.push_str(clean);
                payload.push('\n');
            }
        }
        payload.push_str("END\n");
        stream.write_all(payload.as_bytes()).is_ok()
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::net::UnixStream;
        let sock = ipc_socket_path();
        let Ok(mut stream) = UnixStream::connect(&sock) else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
        payload.push_str(IPC_MAGIC_V2);
        payload.push('\n');
        for f in files.iter().take(IPC_MAX_FILES) {
            let raw_s = f.to_string_lossy();
            if raw_s.starts_with("tocoreader://") {
                if is_safe_local_ipc_path(&raw_s) {
                    payload.push_str(&raw_s);
                    payload.push('\n');
                }
                continue;
            }
            let abs = std::fs::canonicalize(f).unwrap_or_else(|_| f.clone());
            let s = abs.to_string_lossy();
            if is_safe_local_ipc_path(&s) {
                payload.push_str(&s);
                payload.push('\n');
            }
        }
        payload.push_str("END\n");
        stream.write_all(payload.as_bytes()).is_ok()
    }
}

/// Start authenticated per-user single-instance IPC listener in a background thread.
pub fn spawn_ipc_listener(tx: Sender<Vec<PathBuf>>, repaint_ctx: egui::Context) {
    #[cfg(target_os = "windows")]
    {
        use std::net::TcpListener;
        let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
            return;
        };
        let Ok(port) = listener.local_addr().map(|a| a.port()) else {
            return;
        };
        let token = encode_hex(&crate::pdf_crypto::random_bytes_16());
        let lock_path = ipc_lock_path();
        if let Some(parent) = lock_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&lock_path, format!("{port} {token}\n"));
        let expected_header = format!("{IPC_MAGIC_V2} {token}");

        let _ = std::thread::Builder::new()
            .name("tocoreader-ipc".to_owned())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                    let mut reader = BufReader::new(conn.take(256 * 1024));
                    let mut header = String::new();
                    if reader.read_line(&mut header).is_ok() && header.trim() == expected_header {
                        let mut paths = Vec::new();
                        for line in reader.lines().map_while(Result::ok).take(IPC_MAX_FILES + 2) {
                            let t = line.trim();
                            if t == "END" {
                                break;
                            }
                            if is_safe_local_ipc_path(t) && paths.len() < IPC_MAX_FILES {
                                paths.push(PathBuf::from(t));
                            }
                        }
                        let _ = tx.send(paths);
                        repaint_ctx.request_repaint();
                    }
                }
            });
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let sock = ipc_socket_path();
        if let Some(parent) = sock.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(&sock);
        let Ok(listener) = UnixListener::bind(&sock) else {
            return;
        };
        let _ = std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600));
        let _ = std::thread::Builder::new()
            .name("tocoreader-ipc".to_owned())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                    let mut reader = BufReader::new(conn.take(256 * 1024));
                    let mut header = String::new();
                    if reader.read_line(&mut header).is_ok() && header.trim() == IPC_MAGIC_V2 {
                        let mut paths = Vec::new();
                        for line in reader.lines().map_while(Result::ok).take(IPC_MAX_FILES + 2) {
                            let t = line.trim();
                            if t == "END" {
                                break;
                            }
                            if is_safe_local_ipc_path(t) && paths.len() < IPC_MAX_FILES {
                                paths.push(PathBuf::from(t));
                            }
                        }
                        let _ = tx.send(paths);
                        repaint_ctx.request_repaint();
                    }
                }
            });
    }
}

/// Open an external http/https/mailto URL safely in the default system browser via native OS API.
pub fn open_external_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:"))
    {
        return Err("Unsupported URL scheme".into());
    }
    #[cfg(target_os = "windows")]
    {
        return win32_shell_execute("open", trimmed)
            .map_err(|e| format!("Failed to open URL: {e}"));
    }
    #[cfg(target_os = "macos")]
    {
        return Command::new("open")
            .arg(trimmed)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"));
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"))
    }
}

/// Encode premultiplied RGBA pixels into a Win32 `CF_DIB` payload
/// (40-byte `BITMAPINFOHEADER` + bottom-up 24-bit BGR rows composited over white, 4-byte aligned).
pub fn build_dib_24bpp(
    width: usize,
    height: usize,
    rgba_premul: &[u8],
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || rgba_premul.len() != width.saturating_mul(height).saturating_mul(4) {
        return Err("Invalid image dimensions".into());
    }
    let row_stride = (width * 3).div_ceil(4) * 4;
    let pixel_bytes = row_stride
        .checked_mul(height)
        .ok_or_else(|| "Image dimensions out of range".to_owned())?;
    let mut dib = Vec::with_capacity(40 + pixel_bytes);

    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&2835i32.to_le_bytes()); // biXPelsPerMeter (~72 DPI)
    dib.extend_from_slice(&2835i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let pad = row_stride - width * 3;
    for y in (0..height).rev() {
        let row = y * width;
        for x in 0..width {
            let i = (row + x) * 4;
            let a = rgba_premul[i + 3] as u16;
            // Composite premultiplied RGB over opaque white
            let inv = 255 - a;
            let r = (rgba_premul[i] as u16 + inv).min(255) as u8;
            let g = (rgba_premul[i + 1] as u16 + inv).min(255) as u8;
            let b = (rgba_premul[i + 2] as u16 + inv).min(255) as u8;
            dib.push(b);
            dib.push(g);
            dib.push(r);
        }
        for _ in 0..pad {
            dib.push(0);
        }
    }
    Ok(dib)
}

/// Convert premultiplied RGBA8 pixels into straight (unpremultiplied) RGBA8 for PNG output.
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub fn unpremultiply_rgba(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    for px in premul.chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(px);
        } else {
            let af = a as f32 / 255.0;
            out.push(((px[0] as f32 / af).min(255.0)).round() as u8);
            out.push(((px[1] as f32 / af).min(255.0)).round() as u8);
            out.push(((px[2] as f32 / af).min(255.0)).round() as u8);
            out.push(a);
        }
    }
    out
}

/// Copy an **unpremultiplied** (straight-alpha) RGBA8 bitmap to the OS clipboard cleanly,
/// converting to premultiplied before Windows DIB compositing so translucent edges never halo.
pub fn copy_rgba_unpremultiplied_to_clipboard(
    width: usize,
    height: usize,
    rgba_straight: &[u8],
) -> Result<(), String> {
    if width == 0
        || height == 0
        || rgba_straight.len() != width.saturating_mul(height).saturating_mul(4)
    {
        return Err("Invalid image dimensions".into());
    }
    let mut premul = Vec::with_capacity(rgba_straight.len());
    for px in rgba_straight.chunks_exact(4) {
        let a = px[3] as u16;
        if a == 255 {
            premul.extend_from_slice(px);
        } else if a == 0 {
            premul.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            premul.push(((px[0] as u16 * a + 127) / 255) as u8);
            premul.push(((px[1] as u16 * a + 127) / 255) as u8);
            premul.push(((px[2] as u16 * a + 127) / 255) as u8);
            premul.push(px[3]);
        }
    }
    copy_rgba_to_clipboard(width, height, &premul)
}

/// Copy a premultiplied RGBA bitmap directly to the OS clipboard as a crisp image:
/// - Windows: native Win32 `CF_DIB`
/// - macOS: native `osascript` PNG pasteboard
/// - Linux: `wl-copy` (Wayland) with `xclip` (X11) fallback
pub fn copy_rgba_to_clipboard(width: usize, height: usize, rgba_premul: &[u8]) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let dib = build_dib_24bpp(width, height, rgba_premul)?;
        win32_set_clipboard_dib(&dib)
    }
    #[cfg(target_os = "macos")]
    {
        let straight = unpremultiply_rgba(rgba_premul);
        let tmp = std::env::temp_dir().join(format!("tocoreader_clip_{}.png", std::process::id()));
        save_rgba_as_png(&tmp, width, height, &straight)?;
        let script = format!(
            "set the clipboard to (read (POSIX file \"{}\") as «class PNGf»)",
            tmp.to_string_lossy().replace('"', "\\\"")
        );
        let status = Command::new("osascript")
            .args(["-e", &script])
            .status()
            .map_err(|e| format!("Failed to invoke osascript: {e}"));
        let _ = std::fs::remove_file(&tmp);
        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("macOS clipboard copy failed ({s})")),
            Err(e) => Err(e),
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        use std::process::Stdio;
        let straight = unpremultiply_rgba(rgba_premul);
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, width as u32, height as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc
                .write_header()
                .map_err(|e| format!("Failed to encode clipboard PNG: {e}"))?;
            w.write_image_data(&straight)
                .map_err(|e| format!("Failed to encode clipboard PNG: {e}"))?;
        }
        let try_pipe = |program: &str, args: &[&str]| -> bool {
            if let Ok(mut child) = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&png_bytes);
                }
                return child.wait().is_ok_and(|s| s.success());
            }
            false
        };
        if try_pipe("wl-copy", &["--type", "image/png"])
            || try_pipe("xclip", &["-selection", "clipboard", "-t", "image/png", "-i"])
        {
            Ok(())
        } else {
            Err("Install wl-copy or xclip to copy images to clipboard on Linux".into())
        }
    }
}

/// Read an image from the OS clipboard and return unpremultiplied RGBA8 pixels.
pub fn read_clipboard_image_rgba() -> Option<(usize, usize, Vec<u8>)> {
    #[cfg(target_os = "windows")]
    {
        let dib = win32_get_clipboard_dib()?;
        parse_dib_to_rgba(&dib)
    }
    #[cfg(target_os = "macos")]
    {
        let tmp = std::env::temp_dir().join(format!("tocoreader_paste_{}.png", std::process::id()));
        let script = format!(
            "try\nset d to the clipboard as «class PNGf»\nset f to open for access POSIX file \"{}\" with write permission\nset eof f to 0\nwrite d to f\nclose access f\nend try",
            tmp.to_string_lossy().replace('"', "\\\"")
        );
        let ok = Command::new("osascript")
            .args(["-e", &script])
            .status()
            .is_ok_and(|s| s.success());
        let res = if ok && tmp.exists() {
            load_png_as_rgba(&tmp).ok()
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp);
        res
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let raw = Command::new("wl-paste")
            .args(["--no-newline", "--type", "image/png"])
            .output()
            .ok()
            .filter(|o| o.status.success() && !o.stdout.is_empty())
            .or_else(|| {
                Command::new("xclip")
                    .args(["-selection", "clipboard", "-t", "image/png", "-o"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success() && !o.stdout.is_empty())
            })?
            .stdout;
        decode_png_bytes_to_rgba(&raw).ok()
    }
}

/// Parse a Windows `BITMAPINFOHEADER` DIB payload (24bpp or 32bpp, BI_RGB or BI_BITFIELDS) into RGBA8.
pub fn parse_dib_to_rgba(dib: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    if dib.len() < 40 {
        return None;
    }
    let header_sz = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    if header_sz < 40 || dib.len() < header_sz {
        return None;
    }
    let width_i = i32::from_le_bytes(dib[4..8].try_into().ok()?);
    let height_i = i32::from_le_bytes(dib[8..12].try_into().ok()?);
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let comp = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    if width_i <= 0 || height_i == 0 || width_i > 8192 || height_i.abs() > 8192 {
        return None;
    }
    if !matches!(bpp, 24 | 32) || !matches!(comp, 0 | 3) {
        return None;
    }
    let width = width_i as usize;
    let height = height_i.unsigned_abs() as usize;
    let top_down = height_i < 0;
    let extra_masks = if comp == 3 && header_sz == 40 { 12 } else { 0 };
    let data_offset = header_sz + extra_masks;
    let bytes_per_px = (bpp / 8) as usize;
    let row_stride = (width * bytes_per_px).div_ceil(4) * 4;
    if dib.len() < data_offset.saturating_add(row_stride.saturating_mul(height)) {
        return None;
    }
    let pixels = &dib[data_offset..];
    let mut out = vec![0u8; width * height * 4];
    let mut any_nonzero_alpha = false;
    for y in 0..height {
        let src_row_idx = if top_down { y } else { height - 1 - y };
        let src_row = &pixels[src_row_idx * row_stride..];
        let dst_row = &mut out[y * width * 4..(y + 1) * width * 4];
        for x in 0..width {
            let si = x * bytes_per_px;
            let di = x * 4;
            dst_row[di] = src_row[si + 2];
            dst_row[di + 1] = src_row[si + 1];
            dst_row[di + 2] = src_row[si];
            let a = if bytes_per_px == 4 { src_row[si + 3] } else { 255 };
            if a != 0 {
                any_nonzero_alpha = true;
            }
            dst_row[di + 3] = a;
        }
    }
    // Many Windows screenshots write 32bpp DIBs with alpha channel set to 0 -> treat as opaque!
    if bytes_per_px == 4 && !any_nonzero_alpha {
        for px in out.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    Some((width, height, out))
}

/// Encode RGBA8 pixels to a standard PNG file on disk.
pub fn save_rgba_as_png(path: &Path, width: usize, height: usize, rgba: &[u8]) -> Result<(), String> {
    if width == 0 || height == 0 || rgba.len() != width.saturating_mul(height).saturating_mul(4) {
        return Err("Invalid image data".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("Failed to create PNG: {e}"))?;
    let w = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Failed to write PNG header: {e}"))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| format!("Failed to write PNG data: {e}"))
}

#[cfg_attr(target_os = "windows", allow(dead_code))]
pub(crate) fn decode_png_bytes_to_rgba(raw: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    decode_png_reader(std::io::Cursor::new(raw))
}

fn decode_png_reader<R: std::io::BufRead + std::io::Seek>(
    r: R,
) -> Result<(usize, usize, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(r);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("Failed to parse PNG: {e}"))?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| "PNG buffer too large".to_owned())?
    ];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("Failed to decode PNG frame: {e}"))?;
    let bytes = &buf[..info.buffer_size()];
    let w = info.width as usize;
    let h = info.height as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(w * h * 4);
            for px in bytes.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(w * h * 4);
            for px in bytes.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(w * h * 4);
            for &g in bytes {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return Err("Unsupported PNG color format".into()),
    };
    Ok((w, h, rgba))
}

/// Decode a PNG file on disk into unpremultiplied RGBA8 pixels.
pub fn load_png_as_rgba(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Failed to open PNG: {e}"))?;
    decode_png_reader(std::io::BufReader::new(file))
}

/// Percent-encode text cleanly for URL query substitution (`{text}`).
pub fn percent_encode_url_param(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

/// Open the OS file manager with the specified PDF file highlighted.
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        // Strip Windows extended-length prefix `\\?\` so Explorer selects the file reliably.
        let clean = abs
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let arg = format!("/select,{clean}");
        Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Explorer: {e}"))
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(&abs)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to reveal in Finder: {e}"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let dir = abs.parent().unwrap_or(&abs);
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open file manager: {e}"))
    }
}

/// Trigger native OS PDF printing.
pub fn print_pdf_file(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let clean = abs
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned();
        win32_shell_execute("print", &clean).map_err(|e| format!("Print failed: {e}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("lpr")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Print failed: {e}"))
    }
}

/// Register TocoReader as a per-user Windows `.pdf` handler directly via native Win32 Registry API
/// (`RegCreateKeyExW` + `RegSetValueExW`, zero external `reg.exe` subprocesses, no UAC prompt needed).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn register_pdf_association() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
        let exe_str = exe.to_string_lossy().to_string();
        let open_cmd = format!("\"{exe_str}\" \"%1\"");
        let icon_val = format!("\"{exe_str}\",0");

        let ops: &[(&str, Option<&str>, &str)] = &[
            (
                r"Software\Classes\TocoReader.Document",
                None,
                "TocoReader Document",
            ),
            (
                r"Software\Classes\TocoReader.Document\DefaultIcon",
                None,
                &icon_val,
            ),
            (
                r"Software\Classes\TocoReader.Document\shell\open\command",
                None,
                &open_cmd,
            ),
            (
                r"Software\Classes\.pdf\OpenWithProgids",
                Some("TocoReader.Document"),
                "",
            ),
            (
                r"Software\Classes\.epub\OpenWithProgids",
                Some("TocoReader.Document"),
                "",
            ),
            (
                r"Software\Classes\.md\OpenWithProgids",
                Some("TocoReader.Document"),
                "",
            ),
            (
                r"Software\Classes\.txt\OpenWithProgids",
                Some("TocoReader.Document"),
                "",
            ),
            (
                r"Software\Classes\.cbz\OpenWithProgids",
                Some("TocoReader.Document"),
                "",
            ),
            (
                r"Software\TocoReader\Capabilities",
                Some("ApplicationName"),
                "TocoReader",
            ),
            (
                r"Software\TocoReader\Capabilities",
                Some("ApplicationDescription"),
                "All-in-one offline desktop reader and annotator",
            ),
            (
                r"Software\TocoReader\Capabilities\FileAssociations",
                Some(".pdf"),
                "TocoReader.Document",
            ),
            (
                r"Software\TocoReader\Capabilities\FileAssociations",
                Some(".epub"),
                "TocoReader.Document",
            ),
            (
                r"Software\TocoReader\Capabilities\FileAssociations",
                Some(".md"),
                "TocoReader.Document",
            ),
            (
                r"Software\TocoReader\Capabilities\FileAssociations",
                Some(".txt"),
                "TocoReader.Document",
            ),
            (
                r"Software\TocoReader\Capabilities\FileAssociations",
                Some(".cbz"),
                "TocoReader.Document",
            ),
            (
                r"Software\RegisteredApplications",
                Some("TocoReader"),
                r"Software\TocoReader\Capabilities",
            ),
        ];

        for &(subkey, value_name, data) in ops {
            win32_reg_set_hkcu_sz(subkey, value_name, data)?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("File association registration is only supported on Windows".into())
    }
}

#[cfg(target_os = "windows")]
fn win32_reg_set_hkcu_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    use std::ffi::c_void;

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as isize;
    const KEY_SET_VALUE: u32 = 0x0002;
    const KEY_CREATE_SUB_KEY: u32 = 0x0004;
    const REG_SZ: u32 = 1;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    let w_subkey = to_wide_null(subkey);
    let mut hkey: isize = 0;
    let create_rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w_subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE | KEY_CREATE_SUB_KEY,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if create_rc != 0 {
        return Err(format!("Failed to open registry key ({subkey}, code={create_rc})"));
    }

    let w_val = value_name.map(to_wide_null);
    let w_data = to_wide_null(data);
    let set_rc = unsafe {
        RegSetValueExW(
            hkey,
            w_val.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            0,
            REG_SZ,
            w_data.as_ptr() as *const u8,
            (w_data.len() * std::mem::size_of::<u16>()) as u32,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    if set_rc != 0 {
        return Err(format!("Failed to write registry value ({subkey}, code={set_rc})"));
    }
    Ok(())
}

/// Open Windows 11/10 Default Apps settings page directly via native `ShellExecuteW`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn open_windows_default_apps() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win32_shell_execute("open", "ms-settings:defaultapps")
            .map_err(|e| format!("Failed to open Windows Default Apps: {e}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Default Apps settings is only supported on Windows".into())
    }
}

#[cfg(target_os = "windows")]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(target_os = "windows")]
fn win32_set_clipboard_dib(dib: &[u8]) -> Result<(), String> {
    use std::ffi::c_void;

    const CF_DIB: u32 = 8;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd_new_owner: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    // Retry briefly in case another app temporarily holds the clipboard lock
    let mut opened = false;
    for _ in 0..8 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    if !opened {
        return Err("Clipboard is busy; please try again".into());
    }

    let result = (|| -> Result<(), String> {
        if unsafe { EmptyClipboard() } == 0 {
            return Err("Failed to clear clipboard".into());
        }
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, dib.len()) };
        if hmem.is_null() {
            return Err("Failed to allocate clipboard memory".into());
        }
        let ptr = unsafe { GlobalLock(hmem) };
        if ptr.is_null() {
            unsafe { GlobalFree(hmem) };
            return Err("Failed to lock clipboard memory".into());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr as *mut u8, dib.len());
            GlobalUnlock(hmem);
        }
        let set = unsafe { SetClipboardData(CF_DIB, hmem) };
        if set.is_null() {
            // Ownership did NOT transfer to the OS on failure, so free our allocation
            unsafe { GlobalFree(hmem) };
            return Err("Failed to write image to clipboard".into());
        }
        Ok(())
    })();

    unsafe {
        CloseClipboard();
    }
    result
}

#[cfg(target_os = "windows")]
fn win32_get_clipboard_dib() -> Option<Vec<u8>> {
    use std::ffi::c_void;

    const CF_DIB: u32 = 8;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd_new_owner: *mut c_void) -> i32;
        fn GetClipboardData(u_format: u32) -> *mut c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GlobalSize(h_mem: *mut c_void) -> usize;
    }

    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return None;
    }
    let out = (|| -> Option<Vec<u8>> {
        let hmem = unsafe { GetClipboardData(CF_DIB) };
        if hmem.is_null() {
            return None;
        }
        let sz = unsafe { GlobalSize(hmem) };
        if sz < 40 || sz > 64 * 1024 * 1024 {
            return None;
        }
        let ptr = unsafe { GlobalLock(hmem) };
        if ptr.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr as *const u8, sz) };
        let data = slice.to_vec();
        unsafe {
            GlobalUnlock(hmem);
        }
        Some(data)
    })();
    unsafe {
        CloseClipboard();
    }
    out
}

#[cfg(target_os = "windows")]
fn win32_shell_execute(verb: &str, target: &str) -> Result<(), String> {
    use std::ffi::c_void;

    const SW_SHOWNORMAL: i32 = 1;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let w_verb = to_wide_null(verb);
    let w_target = to_wide_null(target);
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w_verb.as_ptr(),
            w_target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if res > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW returned error code {res}"))
    }
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

/// Encrypt a short UTF-8 secret (e.g. remembered PDF password) using Windows DPAPI
/// (`CryptProtectData`, bound to the current Windows user account) with zero external crates.
/// Returns `true` if the current OS provides secure local credential storage (Windows DPAPI,
/// macOS Keychain, or Linux `secret-tool`). Never silently degrades to plaintext storage.
pub fn supports_secure_password_storage() -> bool {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        true
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("secret-tool")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
    }
}

/// Encrypt / store a short UTF-8 secret (e.g. remembered PDF password) in the OS credential store:
/// - Windows: DPAPI (`CryptProtectData`, bound to current user account)
/// - macOS: Keychain (`security add-generic-password`, only an opaque account token is saved to JSON)
/// - Linux: `secret-tool` (libsecret); returns `None` if unavailable (never stores plaintext hex!)
pub fn protect_secret(plaintext: &str) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        #[repr(C)]
        struct DataBlob {
            cb_data: u32,
            pb_data: *mut u8,
        }

        const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

        #[link(name = "crypt32")]
        unsafe extern "system" {
            fn CryptProtectData(
                p_data_in: *const DataBlob,
                sz_data_descr: *const u16,
                p_optional_entropy: *const DataBlob,
                pv_reserved: *mut c_void,
                p_prompt_struct: *const c_void,
                dw_flags: u32,
                p_data_out: *mut DataBlob,
            ) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LocalFree(hmem: *mut c_void) -> *mut c_void;
        }

        let mut in_bytes = plaintext.as_bytes().to_vec();
        let mut entropy = b"TocoReader-PDF-PW-v1".to_vec();
        let data_in = DataBlob {
            cb_data: u32::try_from(in_bytes.len()).ok()?,
            pb_data: in_bytes.as_mut_ptr(),
        };
        let entropy_blob = DataBlob {
            cb_data: entropy.len() as u32,
            pb_data: entropy.as_mut_ptr(),
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &data_in,
                std::ptr::null(),
                &entropy_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 || data_out.pb_data.is_null() {
            return None;
        }
        let protected = unsafe {
            let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
            let hex = format!("dpapi:{}", encode_hex(slice));
            LocalFree(data_out.pb_data as *mut c_void);
            hex
        };
        Some(protected)
    }
    #[cfg(target_os = "macos")]
    {
        // Store UTF-8 bytes as pure ASCII hex so `security find-generic-password -w` never
        // switches between raw text (ASCII) and hex output (non-ASCII UTF-8) across macOS versions.
        let acct = encode_hex(&crate::pdf_crypto::random_bytes_16());
        let encoded_pw = encode_hex(plaintext.as_bytes());
        let ok = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                "TocoReader",
                "-a",
                &acct,
                "-w",
                &encoded_pw,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        ok.then(|| format!("keychain:{acct}"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        use std::process::Stdio;
        let acct = encode_hex(&crate::pdf_crypto::random_bytes_16());
        let mut child = Command::new("secret-tool")
            .args([
                "store",
                "--label=TocoReader PDF Password",
                "service",
                "TocoReader",
                "account",
                &acct,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(plaintext.as_bytes()).ok()?;
        }
        let ok = child.wait().is_ok_and(|s| s.success());
        ok.then(|| format!("secret-tool:{acct}"))
    }
}

/// Decrypt / fetch a secret previously stored by `protect_secret`.
pub fn unprotect_secret(encoded: &str) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        #[repr(C)]
        struct DataBlob {
            cb_data: u32,
            pb_data: *mut u8,
        }

        const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

        #[link(name = "crypt32")]
        unsafe extern "system" {
            fn CryptUnprotectData(
                p_data_in: *const DataBlob,
                ppsz_data_descr: *mut *mut u16,
                p_optional_entropy: *const DataBlob,
                pv_reserved: *mut c_void,
                p_prompt_struct: *const c_void,
                dw_flags: u32,
                p_data_out: *mut DataBlob,
            ) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LocalFree(hmem: *mut c_void) -> *mut c_void;
        }

        let hex_part = encoded.strip_prefix("dpapi:")?;
        let mut in_bytes = decode_hex(hex_part)?;
        let mut entropy = b"TocoReader-PDF-PW-v1".to_vec();
        let data_in = DataBlob {
            cb_data: u32::try_from(in_bytes.len()).ok()?,
            pb_data: in_bytes.as_mut_ptr(),
        };
        let entropy_blob = DataBlob {
            cb_data: entropy.len() as u32,
            pb_data: entropy.as_mut_ptr(),
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &data_in,
                std::ptr::null_mut(),
                &entropy_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 || data_out.pb_data.is_null() {
            return None;
        }
        let plain = unsafe {
            let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
            let s = String::from_utf8(slice.to_vec()).ok();
            LocalFree(data_out.pb_data as *mut c_void);
            s
        };
        plain
    }
    #[cfg(target_os = "macos")]
    {
        let acct = encoded.strip_prefix("keychain:")?;
        let out = Command::new("security")
            .args(["find-generic-password", "-s", "TocoReader", "-a", acct, "-w"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let raw = String::from_utf8(out.stdout).ok()?;
        let trimmed = raw.trim_end_matches(['\r', '\n']);
        let bytes = decode_hex(trimmed)?;
        String::from_utf8(bytes).ok()
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let acct = encoded.strip_prefix("secret-tool:")?;
        let out = Command::new("secret-tool")
            .args(["lookup", "service", "TocoReader", "account", acct])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_24bpp_header_stride_and_alpha_compositing_are_exact() {
        // 3x2 image: row stride = ceil(3*3 / 4)*4 = 12 bytes -> 3 bytes padding per row
        // Top-left (0,0): opaque red (255,0,0,255)
        // Top-mid (1,0): transparent (0,0,0,0) -> white (255,255,255)
        // Top-right (2,0): 50% premul blue (0,0,128,128) -> (127,127,255)
        // Bottom row: opaque green (0,255,0,255) x3
        let rgba = vec![
            255, 0, 0, 255,   0, 0, 0, 0,       0, 0, 128, 128,
            0, 255, 0, 255,   0, 255, 0, 255,   0, 255, 0, 255,
        ];
        let dib = build_dib_24bpp(3, 2, &rgba).expect("valid DIB");
        assert_eq!(dib.len(), 40 + 12 * 2);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 3);
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 24);
        // Bottom-up row 0 = source y=1 (green -> BGR 0,255,0)
        assert_eq!(&dib[40..43], &[0, 255, 0]);
        assert_eq!(&dib[49..52], &[0, 0, 0]); // padding
        // Bottom-up row 1 = source y=0
        assert_eq!(&dib[52..55], &[0, 0, 255]); // red in BGR
        assert_eq!(&dib[55..58], &[255, 255, 255]); // transparent -> white
        assert_eq!(&dib[58..61], &[255, 127, 127]); // premul blue over white in BGR

        assert!(build_dib_24bpp(0, 2, &[]).is_err());
        assert!(build_dib_24bpp(2, 2, &[0u8; 8]).is_err());
    }

    #[test]
    fn dpapi_secret_protection_roundtrips_and_rejects_corrupt_blobs() {
        let secret = "Toco#2026!密码";
        if supports_secure_password_storage() {
            let blob = protect_secret(secret).expect("protect_secret must succeed when OS keyring is available");
            assert!(!blob.contains(secret), "protected blob must not contain plaintext");
            assert_eq!(unprotect_secret(&blob).as_deref(), Some(secret));
        } else {
            // Headless Linux without `secret-tool` must fail closed instead of storing plaintext hex
            assert!(protect_secret(secret).is_none());
        }
        assert!(unprotect_secret("dpapi:deadbeef").is_none());
        assert!(unprotect_secret("hex:546f636f").is_none());
        assert!(unprotect_secret("invalid").is_none());
    }
}
