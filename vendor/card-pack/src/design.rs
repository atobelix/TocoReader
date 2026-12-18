//! Shared desktop parameters. Separate content and presentation for privacy-safe presets.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub type Rgb = [u8; 3];
fn yes() -> bool {
    true
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub style: Option<String>,
    pub frame: String,
    pub art: String,
    pub paper: String,
    pub palette: Option<String>,
    pub colors: [String; 4],
    pub size: u16,
    pub ornament: u16,
    pub grain: u16,
    pub fibers: u16,
    pub wear: u16,
    pub seed: u32,
    pub edge: String,
    pub spot: bool,
    pub vertical: bool,
    pub pin_art: bool,
    pub fixed: bool,
    pub face: String,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            style: None,
            frame: "coast".into(),
            art: "none".into(),
            paper: "cream".into(),
            palette: None,
            colors: ["#f1e7ce", "#182f4b", "#1c4775", "#c34229"].map(String::from),
            size: 100,
            ornament: 100,
            grain: 100,
            fibers: 100,
            wear: 86,
            seed: 31416,
            edge: "plain".into(),
            spot: true,
            vertical: false,
            pin_art: false,
            fixed: false,
            face: "Huiwen".into(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BrandStyle {
    #[default]
    Full,
    Icon,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Design {
    #[serde(flatten)]
    pub look: Look,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub book: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub brand_style: BrandStyle,
    #[serde(default = "yes")]
    pub show_quote: bool,
    #[serde(default = "yes")]
    pub show_note: bool,
    #[serde(default = "yes")]
    pub show_brand: bool,
    #[serde(default = "yes")]
    pub show_identity: bool,
    #[serde(default = "yes")]
    pub show_tags: bool,
    #[serde(default = "yes")]
    pub show_source: bool,
}
impl Palette {
    pub fn colors(&self) -> [String; 4] {
        [
            self.paper.clone(),
            self.text.clone(),
            self.ink.clone(),
            self.accent.clone(),
        ]
    }
}
impl Look {
    pub fn palette(&mut self, p: &Palette) {
        self.colors = p.colors();
        self.palette = Some(p.id.clone());
        self.style = None;
    }
    pub fn layout(&mut self, l: &Layout) {
        self.frame = l.id.clone();
        if !self.pin_art {
            self.art = l.default_ornament.clone();
        }
        self.style = None
    }
    pub fn apply(&mut self, p: &Pack, id: &str) {
        if let Ok(v) = p.resolve(id) {
            let s = v.style;
            self.palette(v.palette);
            self.frame = s.layout.clone();
            self.art = s.ornament.clone().unwrap_or_else(|| "none".into());
            self.style = Some(s.id.clone());
            self.paper = s.paper.clone();
            self.edge = s.edge.clone();
            self.size = s.type_scale;
            self.ornament = s.art_scale;
            self.spot = s.spot;
            self.grain = s.grain;
            self.fibers = s.fibers;
            self.seed = s.seed;
            self.wear = s.wear;
            self.pin_art = false;
        }
    }
    pub fn inks(&self) -> [Rgb; 4] {
        self.colors.each_ref().map(|x| rgb(x).unwrap_or_default())
    }
    pub fn issues(&self) -> Vec<(usize, f32, f32)> {
        let c = self.inks();
        [(1, 4.5), (2, 3.), (3, 3.)]
            .into_iter()
            .filter_map(|(i, min)| {
                let r = ratio(c[0], c[i]);
                (r < min).then_some((i, r, min))
            })
            .collect()
    }
    pub fn fix(&mut self) {
        let c = self.inks();
        for (i, _, min) in self.issues() {
            let target = if ratio(c[0], [0; 3]) >= ratio(c[0], [255; 3]) {
                0.
            } else {
                255.
            };
            for n in 1..=255 {
                let col =
                    c[i].map(|a| (a as f32 + (target - a as f32) * n as f32 / 255.).round() as u8);
                if ratio(c[0], col) >= min {
                    self.colors[i] = hex(col);
                    break;
                }
            }
        }
        self.palette = None;
        self.style = None;
    }
}
pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
pub fn ratio(a: Rgb, b: Rgb) -> f32 {
    fn l(c: Rgb) -> f32 {
        let [r, g, b] = c.map(|x| {
            let x = x as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    }
    let (x, y) = (l(a), l(b));
    x.max(y) / x.min(y)
}
impl Design {
    pub fn sample(p: &Pack) -> Self {
        let mut d = Self {
            body: "行到水穷处，\n坐看云起时。".into(),
            book: "终南别业".into(),
            author: "王维".into(),
            show_quote: true,
            show_note: true,
            show_tags: true,
            show_identity: true,
            show_source: true,
            show_brand: true,
            ..Default::default()
        };
        d.look.apply(p, &p.manifest.default_style);
        d
    }
    pub fn import(p: &Pack, raw: Value) -> io::Result<Self> {
        if !["frame", "art", "paper", "body", "colors"]
            .iter()
            .all(|k| raw.get(*k).is_some())
        {
            return Err(invalid("缺少必要的排版参数"));
        }
        let pinned = raw.get("pinArt").is_some();
        let mut d: Self = serde_json::from_value(raw).map_err(|_| invalid("排版参数格式错误"))?;
        let l = &mut d.look;
        let layout = p
            .layouts
            .iter()
            .find(|x| x.id == l.frame)
            .ok_or_else(|| invalid("找不到版式"))?;
        if !p.papers.iter().any(|x| x.id == l.paper)
            || (l.art != "none" && !p.ornaments.iter().any(|x| x.id == l.art))
            || !(65..=135).contains(&l.size)
            || !(50..=110).contains(&l.ornament)
            || l.grain > 155
            || l.wear > 190
            || l.fibers > 180
            || !matches!(l.edge.as_str(), "thread" | "slip" | "plain" | "rule")
        {
            return Err(invalid("无效的版式或材质参数"));
        }
        if !matches!(l.face.as_str(), "serif" | "sans") {
            let f = p
                .fonts
                .iter()
                .find(|f| f.id == l.face || f.web_family.as_deref() == Some(&l.face))
                .ok_or_else(|| invalid("未知字体"))?;
            l.face = f.web_family.clone().unwrap_or_else(|| f.id.clone())
        }
        for c in &mut l.colors {
            rgb(c)?;
            c.make_ascii_lowercase();
        }
        l.palette = p
            .palettes
            .iter()
            .find(|x| x.colors() == l.colors)
            .map(|x| x.id.clone());
        l.style = p
            .styles
            .iter()
            .find(|x| {
                x.layout == l.frame
                    && x.paper == l.paper
                    && x.ornament.as_deref().unwrap_or("none") == l.art
                    && Some(&x.palette) == l.palette.as_ref()
            })
            .map(|x| x.id.clone());
        if !pinned {
            l.pin_art = l.art != layout.default_ornament
        }
        for (t, n) in [
            (&d.body, 20000),
            (&d.note, 12000),
            (&d.tags, 100),
            (&d.author, 48),
            (&d.book, 96),
            (&d.by, 56),
            (&d.username, 24),
        ] {
            if t.encode_utf16().count() > n {
                return Err(invalid("文本超过当前参数长度上限"));
            }
        }
        if !d.avatar.is_empty() {
            picture(&d.avatar)?;
        }
        Ok(d)
    }
    pub fn source(&self) -> String {
        if !self.show_source {
            return String::new();
        }
        let mut title = self.book.trim().to_owned();
        if !title.is_empty() && !title.starts_with('《') {
            title = format!("《{title}》")
        }
        [self.author.trim(), title.as_str(), self.by.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub fn labels(&self) -> String {
        if !self.show_source || !self.show_tags {
            return String::new();
        }
        self.tags
            .split(|c: char| c.is_whitespace() || " ,，#".contains(c))
            .filter(|s| !s.is_empty())
            .map(|s| format!("#{s}"))
            .collect::<Vec<_>>()
            .join("  ")
    }
    pub fn brand(&self) -> &'static str {
        if self.show_brand && matches!(self.brand_style, BrandStyle::Full | BrandStyle::Text) {
            "TocoReader"
        } else {
            ""
        }
    }
    pub fn show_brand_icon(&self) -> bool {
        self.show_brand && matches!(self.brand_style, BrandStyle::Full | BrandStyle::Icon)
    }
    pub fn quote(&self) -> &str {
        if self.show_quote {
            self.body.trim()
        } else {
            ""
        }
    }
    pub fn notes(&self) -> &str {
        if self.show_note { self.note.trim() } else { "" }
    }
    pub fn long(&self) -> bool {
        let q = self.quote();
        !self.notes().is_empty()
            || q.chars().count() > if self.look.vertical { 40 } else { 36 }
            || q.lines().count() > 4
            || self.source().chars().count() > 20
    }
}

fn decode_image(bytes: &[u8], size: u32) -> io::Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(size);
    limits.max_image_height = Some(size);
    limits.max_alloc = Some(100 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(io::Error::other)
}
pub fn picture(url: &str) -> io::Result<image::RgbaImage> {
    let (kind, raw) = url.split_once(',').ok_or_else(|| invalid("缺少图片数据"))?;
    if url.len() > 550000
        || !matches!(
            kind,
            "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
        )
    {
        return Err(invalid("无效的图片格式"));
    }
    let b = STANDARD.decode(raw).map_err(io::Error::other)?;
    Ok(decode_image(&b, 1536)?.into_rgba8())
}
pub fn load_picture(path: &Path) -> io::Result<String> {
    if path.metadata()?.len() > 20 * 1024 * 1024 {
        return Err(invalid("图片过大"));
    }
    let im = decode_image(&fs::read(path)?, 8000)?.thumbnail(280, 280);
    let mut data = io::Cursor::new(Vec::new());
    im.write_to(&mut data, image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(data.into_inner())
    ))
}
