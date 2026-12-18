//! File-based, read-only TocoReader card pack. Does not install anything in the reader.
//! Metadata is loaded once. Decode only the chosen paper, font and optional stamp.
pub mod design;
pub mod render;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, BufReader, Read},
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub schema: u32,
    pub units: Units,
    pub featured: Vec<String>,
    pub default_style: String,
    catalog: BTreeMap<String, String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Units {
    pub horizontal: [u32; 2],
    pub vertical: [u32; 2],
    pub export_scale: u32,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub id: String,
    pub name: String,
    pub vertical_name: String,
    pub group: String,
    pub default_ornament: String,
    pub horizontal: Guide,
    pub vertical: Guide,
}
/// Logical units, top-left origin. All rectangles use [x, y, width, height].
#[derive(Debug, Deserialize)]
pub struct Guide {
    pub text: [u32; 4],
    pub art: [u32; 4],
    pub writing: String,
    pub continuation: Option<[u32; 4]>,
}
#[derive(Debug, Deserialize)]
pub struct Paper {
    pub id: String,
    pub name: String,
    pub base: String,
    pub file: String,
    pub period: u32,
    pub seed: u32,
    pub pixels: u32,
}
#[derive(Debug, Deserialize)]
pub struct Palette {
    pub id: String,
    pub name: String,
    pub paper: String,
    pub text: String,
    pub ink: String,
    pub accent: String,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ornament {
    pub id: String,
    pub name: String,
    pub group: String,
    pub series: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub mode: String,
    pub focus_x: Option<f32>,
}
#[derive(Debug, Deserialize)]
pub struct Font {
    pub id: String,
    pub name: String,
    pub file: String,
    pub license: String,
    #[serde(rename = "webFamily", default)]
    pub web_family: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub id: String,
    pub layout: String,
    pub paper: String,
    pub palette: String,
    pub ornament: Option<String>,
    pub font: String,
    pub edge: String,
    pub spot: bool,
    pub seed: u32,
    pub type_scale: u16,
    pub art_scale: u16,
    pub wear: u16,
    pub grain: u16,
    pub fibers: u16,
}
#[derive(Debug)]
pub struct Pack {
    root: Source,
    pub manifest: Manifest,
    pub styles: Vec<Style>,
    pub layouts: Vec<Layout>,
    pub papers: Vec<Paper>,
    pub ornaments: Vec<Ornament>,
    pub palettes: Vec<Palette>,
    pub fonts: Vec<Font>,
}
#[derive(Debug)]
pub struct Resolved<'a> {
    pub style: &'a Style,
    pub layout: &'a Layout,
    pub paper: &'a Paper,
    pub palette: &'a Palette,
    pub ornament: Option<&'a Ornament>,
    pub font: &'a Font,
}
/// Unpremultiplied, row-major RGBA8.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}
fn asset(root: &Path, relative: &str) -> io::Result<PathBuf> {
    let p = Path::new(relative);
    if relative.is_empty()
        || relative.contains([':', '\\'])
        || !p.components().all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(invalid(format!("invalid resource path: {relative}")));
    }
    let file = root.join(p).canonicalize()?;
    if !file.starts_with(root) || !file.is_file() {
        return Err(invalid("resource outside pack or not a file"));
    }
    Ok(file)
}
#[derive(Debug)]
enum Source {
    Directory(PathBuf),
    Embedded {
        raw: &'static [u8],
        index: BTreeMap<String, (usize, usize)>,
    },
    Mapped {
        mmap: memmap2::Mmap,
        index: BTreeMap<String, (usize, usize)>,
    },
}
fn parse_bundle_index(raw: &[u8]) -> io::Result<BTreeMap<String, (usize, usize)>> {
    let (prefix, rest) = raw.split_at_checked(4).ok_or_else(|| invalid("bad pack"))?;
    let n = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
    let (header, data) = rest
        .split_at_checked(n)
        .ok_or_else(|| invalid("bad pack index"))?;
    let entries: Vec<(String, usize)> =
        serde_json::from_slice(header).map_err(io::Error::other)?;
    let mut map = BTreeMap::new();
    let mut off = 4 + n;
    let mut rem = data.len();
    for (name, len) in entries {
        if len > rem {
            return Err(invalid("truncated pack"));
        }
        if map.insert(name, (off, len)).is_some() {
            return Err(invalid("duplicate entry"));
        }
        off += len;
        rem -= len;
    }
    if rem != 0 {
        return Err(invalid("trailing data"));
    }
    Ok(map)
}
impl Source {
    fn load(&self, name: &str, limit: usize) -> io::Result<Vec<u8>> {
        let decode_blob = |blob: &[u8]| -> io::Result<Vec<u8>> {
            if name.ends_with(".ttf") {
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(blob)
                    .take((limit + 1) as u64)
                    .read_to_end(&mut out)?;
                Ok(out)
            } else {
                Ok(blob.to_vec())
            }
        };
        let bytes = match self {
            Self::Directory(root) => {
                let f = asset(root, name)?;
                if fs::metadata(&f)?.len() > limit as u64 {
                    return Err(invalid("oversized resource"));
                }
                fs::read(f)?
            }
            Self::Embedded { raw, index } => {
                let &(off, len) = index
                    .get(name)
                    .ok_or_else(|| invalid(format!("missing {name}")))?;
                decode_blob(&raw[off..off + len])?
            }
            Self::Mapped { mmap, index } => {
                let &(off, len) = index
                    .get(name)
                    .ok_or_else(|| invalid(format!("missing {name}")))?;
                decode_blob(&mmap[off..off + len])?
            }
        };
        if bytes.len() > limit {
            return Err(invalid("oversized resource"));
        }
        Ok(bytes)
    }
}
fn json<T: DeserializeOwned>(root: &Source, file: &str) -> io::Result<T> {
    serde_json::from_slice(&root.load(file, 4 * 1024 * 1024)?)
        .map_err(|e| invalid(format!("{file}: {e}")))
}
fn rgb(s: &str) -> io::Result<[u8; 3]> {
    if s.len() != 7 || !s.is_ascii() || !s.starts_with('#') {
        return Err(invalid("expected #rrggbb"));
    }
    let c = u32::from_str_radix(&s[1..], 16).map_err(|_| invalid("invalid color"))?;
    Ok([(c >> 16) as u8, (c >> 8) as u8, c as u8])
}
fn unique<'a>(items: impl Iterator<Item = &'a str>) -> io::Result<()> {
    let mut seen = BTreeSet::new();
    for id in items {
        if id.is_empty() || !seen.insert(id) {
            return Err(invalid(format!("duplicate or empty ID: {id}")));
        }
    }
    Ok(())
}
impl Pack {
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        Self::load(Source::Directory(root.as_ref().canonicalize()?))
    }
    /// Immutable, lazy asset archive loaded from an external read-only `pack.bin` via OS mmap.
    /// Zero heap copy of the archive; pages are faulted in on demand only when rendering cards.
    pub fn open_bundle_file(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = fs::File::open(path)?;
        // SAFETY: `pack.bin` is a read-only application asset bundle shipped alongside the binary.
        let mmap = unsafe { memmap2::Mmap::map(&file)? };
        let index = parse_bundle_index(&mmap)?;
        Self::load(Source::Mapped { mmap, index })
    }
    /// Immutable, lazy asset archive from static bytes.
    pub fn bundled(raw: &'static [u8]) -> io::Result<Self> {
        let index = parse_bundle_index(raw)?;
        Self::load(Source::Embedded { raw, index })
    }
    fn load(root: Source) -> io::Result<Self> {
        let m: Manifest = json(&root, "manifest.json")?;
        if m.schema != 1 || m.id != "tocoreader.paper" {
            return Err(invalid("unsupported pack or schema"));
        }
        let file = |s: &str| {
            m.catalog
                .get(s)
                .ok_or_else(|| invalid(format!("missing catalog: {s}")))
        };
        let pack = Self {
            styles: json(&root, file("styles")?)?,
            layouts: json(&root, file("layouts")?)?,
            papers: json(&root, file("papers")?)?,
            ornaments: json(&root, file("ornaments")?)?,
            palettes: json(&root, file("palettes")?)?,
            fonts: json(&root, file("fonts")?)?,
            manifest: m,
            root,
        };
        unique(pack.styles.iter().map(|x| x.id.as_str()))?;
        unique(pack.layouts.iter().map(|x| x.id.as_str()))?;
        unique(pack.papers.iter().map(|x| x.id.as_str()))?;
        unique(pack.ornaments.iter().map(|x| x.id.as_str()))?;
        unique(pack.palettes.iter().map(|x| x.id.as_str()))?;
        unique(pack.fonts.iter().map(|x| x.id.as_str()))?;
        for p in &pack.palettes {
            for c in [&p.paper, &p.text, &p.ink, &p.accent] {
                rgb(c)?;
            }
        }
        for id in pack
            .manifest
            .featured
            .iter()
            .chain([&pack.manifest.default_style])
            .chain(pack.styles.iter().map(|s| &s.id))
        {
            pack.resolve(id)?;
        }
        Ok(pack)
    }
    pub fn resolve(&self, id: &str) -> io::Result<Resolved<'_>> {
        let missing = || invalid(format!("missing style or dependency: {id}"));
        let style = self
            .styles
            .iter()
            .find(|x| x.id == id)
            .ok_or_else(missing)?;
        Ok(Resolved {
            layout: self
                .layouts
                .iter()
                .find(|x| x.id == style.layout)
                .ok_or_else(missing)?,
            paper: self
                .papers
                .iter()
                .find(|x| x.id == style.paper)
                .ok_or_else(missing)?,
            palette: self
                .palettes
                .iter()
                .find(|x| x.id == style.palette)
                .ok_or_else(missing)?,
            font: self
                .fonts
                .iter()
                .find(|x| x.id == style.font)
                .ok_or_else(missing)?,
            ornament: style
                .ornament
                .as_ref()
                .map(|k| {
                    self.ornaments
                        .iter()
                        .find(|x| x.id == *k)
                        .ok_or_else(missing)
                })
                .transpose()?,
            style,
        })
    }
    pub fn font_bytes(&self, font: &Font) -> io::Result<Vec<u8>> {
        self.root.load(&font.file, 64 * 1024 * 1024)
    }
    fn decode(&self, file: &str, w: u32, h: u32) -> io::Result<Bitmap> {
        if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
            return Err(invalid("dimensions out of range"));
        }
        let f = io::Cursor::new(self.root.load(file, 32 * 1024 * 1024)?);
        let mut reader = png::Decoder::new(BufReader::new(f))
            .read_info()
            .map_err(io::Error::other)?;
        let meta = reader.info();
        if (meta.width, meta.height) != (w, h)
            || meta.bit_depth != png::BitDepth::Eight
            || meta.color_type != png::ColorType::Rgba
        {
            return Err(invalid(format!("expected {w}x{h} RGBA8: {file}")));
        }
        let mut rgba = vec![0; w as usize * h as usize * 4];
        reader.next_frame(&mut rgba).map_err(io::Error::other)?;
        Ok(Bitmap {
            width: w,
            height: h,
            rgba,
        })
    }
    /// Tint the actual paper tile by channel offset. Reuse this bitmap when repainting.
    pub fn paper(&self, paper: &Paper, tint: &str, grain: u16) -> io::Result<Bitmap> {
        let base = rgb(&paper.base)?;
        let tint = rgb(tint)?;
        let mut image = self.decode(&paper.file, paper.pixels, paper.pixels)?;
        for pixel in image.rgba.chunks_exact_mut(4) {
            for j in 0..3 {
                let delta = (pixel[j] as i32 - base[j] as i32) * grain.min(155) as i32 / 100;
                pixel[j] = (tint[j] as i32 + delta).clamp(0, 255) as u8
            }
        }
        Ok(image)
    }
    /// Texture synthesis from a real paper tile. The native editor and exports share this path.
    /// A seed changes the toroidal origin; fibers controls the local high-frequency detail.
    pub fn paper_variant(
        &self,
        paper: &Paper,
        tint: &str,
        grain: u16,
        fibers: u16,
        seed: u32,
    ) -> io::Result<Bitmap> {
        let mut image = self.paper(paper, tint, grain)?;
        if seed == paper.seed && fibers == 100 {
            return Ok(image);
        }
        let original = image.rgba.clone();
        let n = image.width as usize;
        let mixed = (seed ^ paper.seed).wrapping_mul(0x9e3779b1);
        let dx = (mixed as usize & 0xffff) % n;
        let dy = ((mixed >> 16) as usize) % n;
        let amount = i32::from(fibers.min(180)) - 100;
        for (i, pixel) in image.rgba.chunks_exact_mut(4).enumerate() {
            let x = (i % n + dx) % n;
            let y = (i / n + dy) % n;
            let at = |x: usize, y: usize| 4 * (y * n + x);
            let center = at(x, y);
            let neighbors = [
                at((x + n - 2) % n, y),
                at((x + 2) % n, y),
                at(x, (y + n - 2) % n),
                at(x, (y + 2) % n),
            ];
            for (ch, v) in pixel.iter_mut().enumerate().take(3) {
                let mean = neighbors
                    .iter()
                    .map(|i| i32::from(original[i + ch]))
                    .sum::<i32>()
                    / 4;
                let raw = i32::from(original[center + ch]);
                *v = (raw + (raw - mean) * amount / 100).clamp(0, 255) as u8;
            }
            pixel[3] = original[center + 3]
        }
        Ok(image)
    }
    /// Preserve the original coverage. A second ink channel exists on duo and glint stamps.
    pub fn ornament(&self, art: &Ornament, ink: &str, accent: Option<&str>) -> io::Result<Bitmap> {
        let ink = rgb(ink)?;
        let spot = accent.map(rgb).transpose()?.unwrap_or(ink);
        let mut image = self.decode(&art.file, art.width, art.height)?;
        for p in image.rgba.chunks_exact_mut(4) {
            let color = if art.mode == "dual" && p[0] as i16 - p[1] as i16 > 40 {
                spot
            } else {
                ink
            };
            p[..3].copy_from_slice(&color)
        }
        Ok(image)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pack() -> Pack {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pack");
        if dir.is_dir() {
            Pack::open(dir).unwrap()
        } else {
            let bundle = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/card-studio/pack.bin");
            Pack::open_bundle_file(bundle).unwrap()
        }
    }
    #[test]
    fn every_style_resolves() {
        let p = pack();
        assert!(!p.styles.is_empty());
        assert!(p.resolve("missing").is_err());
        for s in &p.styles {
            let loaded = p.resolve(&s.id).unwrap();
            assert_eq!(loaded.style.id, s.id)
        }
        for f in &p.fonts {
            assert!(p.font_bytes(f).unwrap().starts_with(&[0, 1, 0, 0]))
        }
    }
    #[test]
    fn every_image_decodes() {
        let p = pack();
        for t in &p.papers {
            let c = p.paper(t, "#fcedcc", 100).unwrap();
            assert_eq!(c.width, t.pixels)
        }
        for a in &p.ornaments {
            let c = p.ornament(a, "#153357", Some("#af3021")).unwrap();
            assert!(c.rgba.chunks_exact(4).any(|x| x[3] > 0))
        }
    }
    #[test]
    fn unsafe_paths_rejected() {
        let p = pack();
        for name in [
            "../README.md",
            "/x",
            "C:/boot.ini",
            "path:stream",
            "fonts/../../README.md",
        ] {
            assert!(p.root.load(name, 1024).is_err())
        }
    }
    #[test]
    fn seeded_variants_are_repeatable_and_fibers_are_independent() {
        let p = pack();
        let paper = &p.papers[0];
        let sample = |seed, fibers| {
            p.paper_variant(paper, &paper.base, 100, fibers, seed)
                .unwrap()
                .rgba
        };
        let reference = sample(5, 80);
        assert!(reference == sample(5, 80));
        assert!(reference != sample(6, 80));
        assert!(reference != sample(5, 160));
        assert!(sample(paper.seed, 100) == p.paper(paper, &paper.base, 100).unwrap().rgba);
    }
    #[test]
    fn valid_colors_required() {
        assert_eq!(rgb("#0A2Cff").unwrap(), [10, 44, 255]);
        assert!(rgb("wrong").is_err())
    }
}
