//! Single source of truth for supported document formats, safe pure-Rust ZIP reading,
//! natural filename sorting, and shared image decoding.

use crate::i18n::ResolvedLang;
use crate::settings::PaperTone;
use crate::theme::{apply_paper_tone_pixels_smart, sample_edge_bg_colors};
use eframe::egui::Color32;
use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// All document formats supported natively by TocoReader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DocumentKind {
    #[default]
    Pdf,
    Epub,
    Markdown,
    PlainText,
    Cbz,
    Image,
}

/// All file extensions accepted by Open File dialogs, Library import, and drag-and-drop.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "pdf", "epub", "md", "markdown", "txt", "cbz", "png", "jpg", "jpeg", "webp", "bmp", "gif",
    "tif", "tiff",
];

/// Extensions treated as image pages inside CBZ archives or standalone image viewing.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];

impl DocumentKind {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "epub" => Some(Self::Epub),
            "md" | "markdown" => Some(Self::Markdown),
            "txt" => Some(Self::PlainText),
            "cbz" => Some(Self::Cbz),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff" => Some(Self::Image),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_extension)
    }

    pub fn is_supported_path(path: &Path) -> bool {
        Self::from_path(path).is_some()
    }

    pub fn is_image_name(name: &str) -> bool {
        Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|&ext| e.eq_ignore_ascii_case(ext)))
    }

    /// True for fixed-page bitmap/vector documents rendered on the page canvas (`PDF`, `CBZ`, `Image`).
    pub fn is_fixed_layout(self) -> bool {
        matches!(self, Self::Pdf | Self::Cbz | Self::Image)
    }

    /// True for natively reflowable text/book documents (`EPUB`, `Markdown`, `TXT`).
    pub fn is_flow_native(self) -> bool {
        matches!(self, Self::Epub | Self::Markdown | Self::PlainText)
    }

    /// True when the document can be viewed in Reading Mode (`PDF` toggleable; `EPUB`/`MD`/`TXT` native).
    pub fn supports_reading_mode(self) -> bool {
        matches!(self, Self::Pdf | Self::Epub | Self::Markdown | Self::PlainText)
    }

    /// True when PDF-specific file mutations (incremental embed, PDF page reorder/delete/merge) apply.
    pub fn supports_pdf_ops(self) -> bool {
        matches!(self, Self::Pdf)
    }

    /// Human-readable short format label (used in Properties modal & metadata).
    pub fn label(self, lang: ResolvedLang) -> &'static str {
        let en = lang == ResolvedLang::EnUs;
        match self {
            Self::Pdf => "PDF",
            Self::Epub => "EPUB",
            Self::Markdown => "Markdown",
            Self::PlainText => if en { "Plain Text" } else { "纯文本 (TXT)" },
            Self::Cbz => if en { "CBZ Comic Archive" } else { "CBZ 图集" },
            Self::Image => if en { "Image" } else { "图像" },
        }
    }

    pub fn dialog_filter_name(lang: ResolvedLang) -> &'static str {
        if lang == ResolvedLang::EnUs {
            "Supported Documents"
        } else {
            "支持的文档 (PDF, EPUB, MD, TXT, CBZ, 图片)"
        }
    }
}

/// Natural alphanumeric comparator so `"page2.jpg"` sorts before `"page10.jpg"`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ac), Some(bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = String::new();
                while let Some(&c) = ai.peek() {
                    if c.is_ascii_digit() {
                        an.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = String::new();
                while let Some(&c) = bi.peek() {
                    if c.is_ascii_digit() {
                        bn.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let a_trim = an.trim_start_matches('0');
                let b_trim = bn.trim_start_matches('0');
                match a_trim.len().cmp(&b_trim.len()).then_with(|| a_trim.cmp(b_trim)) {
                    Ordering::Equal => {
                        if an.len() != bn.len() {
                            return an.len().cmp(&bn.len());
                        }
                    }
                    ord => return ord,
                }
            }
            (Some(ac), Some(bc)) => {
                ai.next();
                bi.next();
                let ord = ac.to_ascii_lowercase().cmp(&bc.to_ascii_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Decoded RGBA image ready for GPU upload or tone mapping.
#[derive(Clone)]
pub struct DecodedImage {
    pub width: usize,
    pub height: usize,
    pub rgba_unpremul: Vec<u8>,
}

/// Decode any supported raster image (PNG, JPEG, WebP, BMP, GIF, TIFF) into unpremultiplied RGBA8.
/// Enforces a hard pixel-count ceiling so malformed huge headers never OOM.
pub fn decode_raster_image(bytes: &[u8], max_pixels: u64) -> Result<DecodedImage, String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Invalid image stream: {e}"))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("Failed to read image dimensions: {e}"))?;
    if w == 0 || h == 0 {
        return Err("Image has zero dimensions".into());
    }
    if (w as u64).saturating_mul(h as u64) > max_pixels {
        return Err(format!("Image too large ({w}×{h})"));
    }
    let img = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Invalid image stream: {e}"))?
        .decode()
        .map_err(|e| format!("Failed to decode image: {e}"))?
        .to_rgba8();
    Ok(DecodedImage {
        width: img.width() as usize,
        height: img.height() as usize,
        rgba_unpremul: img.into_raw(),
    })
}

/// Read only `(width, height)` from an image header without decoding pixels.
pub fn probe_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
        .filter(|&(w, h)| w > 0 && h > 0)
}

/// Composite an unpremultiplied RGBA image over white, optionally downsample to fit `max_dim`,
/// apply `PaperTone` (preserving photographic images cleanly), and return premultiplied RGBA + edge colors.
pub fn prepare_page_image_for_canvas(
    decoded: DecodedImage,
    max_dim: u32,
    tone: PaperTone,
    is_photo_content: bool,
) -> (usize, usize, Vec<u8>, [Color32; 4]) {
    let mut w = decoded.width as u32;
    let mut h = decoded.height as u32;
    let rgba = if max_dim > 0 && (w > max_dim || h > max_dim) {
        let Some(buf) = image::RgbaImage::from_raw(w, h, decoded.rgba_unpremul) else {
            return (0, 0, Vec::new(), [Color32::WHITE; 4]);
        };
        let scale = (max_dim as f32 / w.max(h) as f32).min(1.0);
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        let resized =
            image::imageops::resize(&buf, nw, nh, image::imageops::FilterType::Triangle);
        w = nw;
        h = nh;
        resized.into_raw()
    } else {
        decoded.rgba_unpremul
    };

    // Flatten transparency onto white paper (straight/premultiplied are identical at alpha=255)
    let mut flat = rgba;
    for px in flat.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a < 255 {
            let inv = 255 - a;
            px[0] = ((px[0] as u32 * a + 255 * inv) / 255) as u8;
            px[1] = ((px[1] as u32 * a + 255 * inv) / 255) as u8;
            px[2] = ((px[2] as u32 * a + 255 * inv) / 255) as u8;
            px[3] = 255;
        }
    }

    // Apply paper tone only when not pure photographic artwork in NightInvert (or softly tint monochrome scans)
    let full_rect = [crate::annotations::NormRect {
        x0: 0.0,
        y0: 0.0,
        x1: 1.0,
        y1: 1.0,
    }];
    let preserve: &[crate::annotations::NormRect] = if is_photo_content {
        &full_rect
    } else {
        &[]
    };
    if tone != PaperTone::PureWhite {
        apply_paper_tone_pixels_smart(&mut flat, w as usize, h as usize, full_rect[0], preserve, tone);
    }
    let edges = sample_edge_bg_colors(&flat, w as usize, h as usize);
    (w as usize, h as usize, flat, edges)
}

// =============================================================================
// Safe, Zero-Bloat Pure-Rust ZIP Reader (shared by EPUB & CBZ)
// =============================================================================

#[derive(Clone, Debug)]
pub struct ZipEntryInfo {
    pub name: String,
    pub compression: u16,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub local_header_offset: u64,
}

/// Safe read-only ZIP archive index over an in-memory or mmap-backed byte slice.
/// Supports Stored (0) and Deflate (8), rejects path-traversal entries and zip-bomb explosions.
pub struct ZipArchive {
    entries: Vec<ZipEntryInfo>,
    index: HashMap<String, usize>,
}

const MAX_ZIP_ENTRIES: usize = 32_768;
const MAX_ZIP_ENTRY_BYTES: u64 = 128 * 1024 * 1024;

impl ZipArchive {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        // Locate End of Central Directory (EOCD) signature 0x06054b50 scanning backwards up to 64 KiB + 22
        if data.len() < 22 {
            return Err("Archive is too small to be a valid ZIP".into());
        }
        let search_start = data.len().saturating_sub(65_557);
        let mut eocd_pos = None;
        for pos in (search_start..=data.len() - 22).rev() {
            if &data[pos..pos + 4] == b"PK\x05\x06" {
                let comment_len = read_u16(data, pos + 20) as usize;
                if pos + 22 + comment_len == data.len() {
                    eocd_pos = Some(pos);
                    break;
                }
            }
        }
        let eocd = eocd_pos.ok_or_else(|| "Missing ZIP End of Central Directory".to_owned())?;

        let mut total_entries = read_u16(data, eocd + 10) as u64;
        let mut cd_size = read_u32(data, eocd + 12) as u64;
        let mut cd_offset = read_u32(data, eocd + 16) as u64;

        // Optional ZIP64 locator immediately before EOCD
        if (total_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF)
            && eocd >= 20
            && &data[eocd - 20..eocd - 16] == b"PK\x06\x07"
        {
            let zip64_eocd_off = read_u64(data, eocd - 12) as usize;
            if zip64_eocd_off + 56 <= data.len()
                && &data[zip64_eocd_off..zip64_eocd_off + 4] == b"PK\x06\x06"
            {
                total_entries = read_u64(data, zip64_eocd_off + 32);
                cd_size = read_u64(data, zip64_eocd_off + 40);
                cd_offset = read_u64(data, zip64_eocd_off + 48);
            }
        }

        if total_entries as usize > MAX_ZIP_ENTRIES {
            return Err("ZIP archive exceeds maximum entry count".into());
        }
        let cd_start = cd_offset as usize;
        let cd_end = cd_start
            .checked_add(cd_size as usize)
            .ok_or_else(|| "ZIP central directory overflow".to_owned())?;
        if cd_end > data.len() {
            return Err("ZIP central directory extends past end of file".into());
        }

        let mut entries = Vec::with_capacity((total_entries as usize).min(1024));
        let mut index = HashMap::new();
        let mut cur = cd_start;
        while cur + 46 <= cd_end && entries.len() < total_entries as usize {
            if &data[cur..cur + 4] != b"PK\x01\x02" {
                break;
            }
            let compression = read_u16(data, cur + 10);
            let mut comp_size = read_u32(data, cur + 20) as u64;
            let mut uncomp_size = read_u32(data, cur + 24) as u64;
            let name_len = read_u16(data, cur + 28) as usize;
            let extra_len = read_u16(data, cur + 30) as usize;
            let comment_len = read_u16(data, cur + 32) as usize;
            let mut local_off = read_u32(data, cur + 42) as u64;

            let name_start = cur + 46;
            let extra_start = name_start + name_len;
            let next_cur = extra_start + extra_len + comment_len;
            if next_cur > cd_end {
                break;
            }

            // Parse ZIP64 extra field (header id 0x0001) if any 32-bit field is saturated
            if comp_size == 0xFFFF_FFFF
                || uncomp_size == 0xFFFF_FFFF
                || local_off == 0xFFFF_FFFF
            {
                let mut ex = extra_start;
                let ex_end = extra_start + extra_len;
                while ex + 4 <= ex_end {
                    let hid = read_u16(data, ex);
                    let hlen = read_u16(data, ex + 2) as usize;
                    ex += 4;
                    if ex + hlen > ex_end {
                        break;
                    }
                    if hid == 0x0001 {
                        let mut z = ex;
                        if uncomp_size == 0xFFFF_FFFF && z + 8 <= ex + hlen {
                            uncomp_size = read_u64(data, z);
                            z += 8;
                        }
                        if comp_size == 0xFFFF_FFFF && z + 8 <= ex + hlen {
                            comp_size = read_u64(data, z);
                            z += 8;
                        }
                        if local_off == 0xFFFF_FFFF && z + 8 <= ex + hlen {
                            local_off = read_u64(data, z);
                        }
                        break;
                    }
                    ex += hlen;
                }
            }

            let raw_name = String::from_utf8_lossy(&data[name_start..extra_start]).replace('\\', "/");
            if let Some(clean_name) = sanitize_archive_path(&raw_name) {
                let idx = entries.len();
                index.insert(clean_name.clone(), idx);
                index.insert(clean_name.to_ascii_lowercase(), idx);
                entries.push(ZipEntryInfo {
                    name: clean_name,
                    compression,
                    compressed_size: comp_size,
                    uncompressed_size: uncomp_size,
                    local_header_offset: local_off,
                });
            }
            cur = next_cur;
        }

        Ok(Self { entries, index })
    }

    pub fn entries(&self) -> &[ZipEntryInfo] {
        &self.entries
    }

    pub fn read_entry(&self, data: &[u8], name: &str) -> Result<Vec<u8>, String> {
        let normalized = sanitize_archive_path(name)
            .ok_or_else(|| format!("Invalid archive path: {name}"))?;
        let &idx = self
            .index
            .get(&normalized)
            .or_else(|| self.index.get(&normalized.to_ascii_lowercase()))
            .ok_or_else(|| format!("Archive entry not found: {normalized}"))?;
        self.read_by_index(data, idx)
    }

    pub fn read_by_index(&self, data: &[u8], idx: usize) -> Result<Vec<u8>, String> {
        let ent = self
            .entries
            .get(idx)
            .ok_or_else(|| "Archive entry index out of bounds".to_owned())?;
        if ent.uncompressed_size > MAX_ZIP_ENTRY_BYTES {
            return Err(format!("Archive entry '{}' exceeds safety size limit", ent.name));
        }
        let off = ent.local_header_offset as usize;
        if off + 30 > data.len() || &data[off..off + 4] != b"PK\x03\x04" {
            return Err(format!("Corrupted local file header for '{}'", ent.name));
        }
        let fname_len = read_u16(data, off + 26) as usize;
        let extra_len = read_u16(data, off + 28) as usize;
        let payload_start = off
            .checked_add(30)
            .and_then(|v| v.checked_add(fname_len))
            .and_then(|v| v.checked_add(extra_len))
            .ok_or_else(|| "ZIP header offset overflow".to_owned())?;
        let payload_end = payload_start
            .checked_add(ent.compressed_size as usize)
            .ok_or_else(|| "ZIP payload overflow".to_owned())?;
        if payload_end > data.len() {
            return Err(format!("Truncated payload for '{}'", ent.name));
        }
        let compressed = &data[payload_start..payload_end];
        match ent.compression {
            0 => Ok(compressed.to_vec()),
            8 => {
                let mut dec = DeflateDecoder::new(compressed).take(MAX_ZIP_ENTRY_BYTES + 1);
                let mut out = Vec::with_capacity((ent.uncompressed_size as usize).min(4 * 1024 * 1024));
                dec.read_to_end(&mut out)
                    .map_err(|e| format!("Failed to inflate '{}': {e}", ent.name))?;
                if out.len() as u64 > MAX_ZIP_ENTRY_BYTES {
                    return Err(format!("Archive entry '{}' exceeded safety limit", ent.name));
                }
                Ok(out)
            }
            other => Err(format!(
                "Unsupported ZIP compression method {other} for '{}'",
                ent.name
            )),
        }
    }

    /// Read at most `max_bytes` of an entry (used for fast header-only image dimension probing on large CBZ archives).
    pub fn read_prefix_by_index(
        &self,
        data: &[u8],
        idx: usize,
        max_bytes: usize,
    ) -> Result<Vec<u8>, String> {
        let ent = self
            .entries
            .get(idx)
            .ok_or_else(|| "Archive entry index out of bounds".to_owned())?;
        let off = ent.local_header_offset as usize;
        if off + 30 > data.len() || &data[off..off + 4] != b"PK\x03\x04" {
            return Err(format!("Corrupted local file header for '{}'", ent.name));
        }
        let fname_len = read_u16(data, off + 26) as usize;
        let extra_len = read_u16(data, off + 28) as usize;
        let payload_start = off
            .checked_add(30)
            .and_then(|v| v.checked_add(fname_len))
            .and_then(|v| v.checked_add(extra_len))
            .ok_or_else(|| "ZIP header offset overflow".to_owned())?;
        let payload_end = payload_start
            .checked_add(ent.compressed_size as usize)
            .ok_or_else(|| "ZIP payload overflow".to_owned())?;
        if payload_end > data.len() {
            return Err(format!("Truncated payload for '{}'", ent.name));
        }
        let compressed = &data[payload_start..payload_end];
        match ent.compression {
            0 => Ok(compressed[..compressed.len().min(max_bytes)].to_vec()),
            8 => {
                let mut dec = DeflateDecoder::new(compressed).take(max_bytes as u64);
                let mut out = Vec::with_capacity(max_bytes.min(65536));
                let _ = dec.read_to_end(&mut out);
                Ok(out)
            }
            other => Err(format!(
                "Unsupported ZIP compression method {other} for '{}'",
                ent.name
            )),
        }
    }
}

/// Normalize an archive-internal relative path and reject any `..` traversal or directory entry.
pub fn sanitize_archive_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.ends_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in trimmed.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Resolve a relative href against a base archive path (e.g. `OEBPS/text/ch1.xhtml` + `../img/a.png` -> `OEBPS/img/a.png`).
pub fn resolve_archive_relative(base_file: &str, rel_href: &str) -> Option<String> {
    let clean_href = rel_href.split('#').next().unwrap_or(rel_href).split('?').next().unwrap_or(rel_href);
    let decoded = percent_decode_path(clean_href);
    if decoded.starts_with('/') {
        return sanitize_archive_path(&decoded);
    }
    let base_dir = base_file
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");
    let joined = if base_dir.is_empty() {
        decoded
    } else {
        format!("{base_dir}/{decoded}")
    };
    sanitize_archive_path(&joined)
}

pub fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn read_u64(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

/// Minimal ZIP writer helper strictly for unit tests (creating real EPUB/CBZ fixtures in memory).
#[cfg(test)]
pub fn build_test_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut out = Vec::new();
    let mut central = Vec::new();
    for &(name, content) in files {
        let local_off = out.len() as u32;
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(content).unwrap();
        let comp = enc.finish().unwrap();
        let nb = name.as_bytes();
        // Local header
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes()); // version
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&8u16.to_le_bytes()); // deflate
        out.extend_from_slice(&0u32.to_le_bytes()); // time/date
        out.extend_from_slice(&0u32.to_le_bytes()); // crc (unchecked by reader)
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(&comp);

        // Central directory header
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&8u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        central.extend_from_slice(&(content.len() as u32).to_le_bytes());
        central.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_off.to_le_bytes());
        central.extend_from_slice(nb);
    }
    let cd_off = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}
