//! CPU compositor. Logical sizes match the material guides. The screen, clipboard and
//! exported pages are rasterised from the same layout with a caller-selected scale.
use super::{design::*, *};
use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use std::collections::HashMap;

pub struct Renderer {
    serif_loaded: bool,
    fonts: Vec<FontArc>,
    tiles: HashMap<String, Bitmap>,
    marks: HashMap<String, Bitmap>,
    logo: Option<image::RgbaImage>,
}
pub struct Page {
    pub bitmap: Bitmap,
    pub count: usize,
}
type Box4 = [f32; 4];
struct Canvas<'a> {
    b: Bitmap,
    s: f32,
    fonts: &'a [FontArc],
    face: usize,
    colors: [Rgb; 4],
    wear: f32,
    seed: u32,
}
fn noise(mut i: u32) -> f32 {
    i = (i ^ (i >> 16)).wrapping_mul(0x7feb352d);
    i = (i ^ (i >> 15)).wrapping_mul(0x846ca68b);
    ((i ^ (i >> 16)) & 65535) as f32 / 65535.0
}
fn glyph_advance(c: char) -> f32 {
    if c == ' ' {
        0.35
    } else if c.is_ascii() {
        if "iltfj:.,!|'".contains(c) {
            0.37
        } else if "WM@&".contains(c) {
            0.94
        } else if c.is_ascii_uppercase() {
            0.75
        } else {
            0.59
        }
    } else if "，。；：、！？“”‘’，".contains(c) {
        0.78
    } else {
        1.08
    }
}
fn em(text: &str) -> f32 {
    text.chars().map(glyph_advance).sum()
}
fn units(text: &str, down: bool) -> Vec<(String, f32)> {
    let mut chars = text.chars().peekable();
    let mut out = vec![];
    while let Some(c) = chars.next() {
        let mut part = c.to_string();
        if c.is_ascii_alphanumeric() {
            while chars
                .peek()
                .is_some_and(|v| v.is_ascii_alphanumeric() || "'-_.".contains(*v))
                && part.len() < if down { 14 } else { 12 }
            {
                part.push(chars.next().unwrap());
            }
        }
        let width = if down
            && (part.len() == 2 && part.chars().all(|v| v.is_ascii_digit()) || !c.is_ascii())
        {
            1.12
        } else {
            em(&part)
        };
        out.push((part, width));
    }
    out
}
fn extent(t: &str, down: bool) -> f32 {
    if down {
        units(t, true).iter().map(|(_, n)| n).sum()
    } else {
        em(t)
    }
}
fn wrap(text: &str, max: f32, down: bool) -> Vec<String> {
    let mut lines = vec![];
    for para in text.trim().lines() {
        if para.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut row = String::new();
        let mut len = 0.;
        for (t, n) in units(para.trim(), down) {
            if len + n > max && !row.is_empty() {
                if "，。；：、！？）》】,.;!?".contains(&t) && row.chars().count() > 1 {
                    let prev = row.pop().unwrap();
                    lines.push(std::mem::take(&mut row));
                    row.push(prev);
                    len = glyph_advance(prev);
                } else {
                    lines.push(std::mem::take(&mut row));
                    len = 0.;
                }
            }
            if t == " " && row.is_empty() {
                continue;
            }
            if n > max && t.is_ascii() {
                for ch in t.chars() {
                    let adv = glyph_advance(ch);
                    if len + adv > max && !row.is_empty() {
                        lines.push(std::mem::take(&mut row));
                        len = 0.;
                    }
                    row.push(ch);
                    len += adv;
                }
            } else {
                row.push_str(&t);
                len += n;
            }
        }
        if !row.is_empty() {
            lines.push(row)
        }
    }
    lines
}

#[derive(Clone, Copy)]
enum BlitTint {
    None,
    Ornament { dual: bool, spot: bool },
    Solid(Rgb),
}

impl Canvas<'_> {
    #[inline]
    fn ink(&mut self, x: i32, y: i32, col: Rgb, alpha: f32) {
        if alpha <= 0. || x < 0 || y < 0 || x >= self.b.width as i32 || y >= self.b.height as i32 {
            return;
        }
        let i = y as usize * self.b.width as usize + x as usize;
        let dest = &mut self.b.rgba[4 * i..4 * i + 3];
        let grain = noise(self.seed ^ (i as u32));
        let cloud = noise(self.seed.wrapping_add((y as u32 / 3) * 8057 + x as u32 / 3));
        let strength = (grain - 0.5) * 1.66
            + (cloud - 0.5) * 2.75
            + (dest[1] as f32 - self.colors[0][1] as f32) * 0.046;
        let loss = (0.03 + strength * 0.042 + (strength - 1.08).max(0.).powi(2) * 0.33) * self.wear;
        let a = (alpha * (1. - loss.clamp(0., 0.97))).clamp(0., 1.);
        for k in 0..3 {
            dest[k] = (dest[k] as f32 * (1. - a)
                + (col[k] as f32 + strength * self.wear * 2.2) * a
                + 0.5) as u8
        }
    }
    fn rect(&mut self, [x, y, w, h]: Box4, c: Rgb, op: f32) {
        let (x0, x1, y0, y1) = (x * self.s, (x + w) * self.s, y * self.s, (y + h) * self.s);
        for j in y0.floor() as i32..y1.ceil() as i32 {
            for i in x0.floor() as i32..x1.ceil() as i32 {
                let a = (x1.min(i as f32 + 1.) - x0.max(i as f32))
                    * (y1.min(j as f32 + 1.) - y0.max(j as f32));
                self.ink(i, j, c, a * op)
            }
        }
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, c: Rgb) {
        let (x, y, r) = (x * self.s, y * self.s, r * self.s);
        for j in (y - r).floor() as i32..(y + r).ceil() as i32 {
            for i in (x - r).floor() as i32..(x + r).ceil() as i32 {
                let dist = ((i as f32 + 0.5 - x).powi(2) + (j as f32 + 0.5 - y).powi(2)).sqrt();
                self.ink(i, j, c, (r + 0.5 - dist).clamp(0., 1.))
            }
        }
    }
    // Draw around the optical centre of the glyph. Latin runs rotate together.
    fn glyph(&mut self, ch: char, x: f32, y: f32, z: f32, c: Rgb, rot: bool) {
        if ch.is_whitespace() {
            return;
        }
        let font = &self.fonts[self.face];
        let f = if font.glyph_id(ch).0 == 0 {
            &self.fonts[1]
        } else {
            font
        };
        let scale =
            PxScale::from(z * self.s * f.height_unscaled() / f.units_per_em().unwrap_or(1000.));
        let sc = f.as_scaled(scale);
        let id = f.glyph_id(ch);
        let gl = id.with_scale_and_position(
            scale,
            point(-sc.h_advance(id) * 0.5, (sc.ascent() + sc.descent()) * 0.5),
        );
        if let Some(g) = f.outline_glyph(gl) {
            let m = g.px_bounds().min;
            let (x, y) = ((x * self.s).round() as i32, (y * self.s).round() as i32);
            g.draw(|i, j, a| {
                let (i, j) = (i as i32 + m.x as i32, j as i32 + m.y as i32);
                let (u, v) = if rot { (-j - 1, i) } else { (i, j) };
                self.ink(x + u, y + v, c, a)
            })
        }
    }
    fn line(&mut self, t: &str, x: f32, y: f32, z: f32, c: Rgb) {
        let mut pos = x;
        for ch in t.chars() {
            let adv = glyph_advance(ch) * z;
            self.glyph(ch, pos + adv * 0.5, y, z, c, false);
            pos += adv;
        }
    }
    fn vertical(&mut self, t: &str, x: f32, y: f32, z: f32, c: Rgb) {
        let mut pos = y;
        for (part, width) in units(t, true) {
            if part.len() == 2 && part.chars().all(|ch| ch.is_ascii_digit()) {
                self.line(&part, x - 0.49 * z, pos + width * z * 0.5, z * 0.83, c)
            } else if part.is_ascii()
                && part
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric())
            {
                let mut at = pos;
                for ch in part.chars() {
                    let adv = glyph_advance(ch) * z;
                    self.glyph(ch, x, at + adv * 0.5, z, c, true);
                    at += adv;
                }
            } else {
                let ch = part.chars().next().unwrap();
                let p = "，。、；：!?".contains(ch);
                self.glyph(
                    ch,
                    x + if p { 0.43 * z } else { 0. },
                    pos + z * if p { 0.04 } else { 0.52 },
                    z,
                    c,
                    false,
                );
            }
            pos += width * z;
        }
    }
    fn fitted(&mut self, t: &str, x: f32, y: f32, z: f32, w: f32, c: Rgb) {
        let pt = z.min(w / em(t).max(0.1));
        self.line(t, x, y, pt, c);
    }
    fn blit(
        &mut self,
        bytes: &[u8],
        [sw, sh]: [u32; 2],
        area: Box4,
        mask: &str,
        tint: BlitTint,
        focus: f32,
        max_scale: Option<f32>,
    ) {
        let [x, y, w, h] = area.map(|v| v * self.s);
        let cover = matches!(
            mask,
            "round" | "arch" | "moonrise" | "coast" | "sash" | "steps" | "sidebar" | "avatar"
        );
        let (u, v) = (w / sw as f32, h / sh as f32);
        let mut k = if cover { u.max(v) } else { u.min(v) };
        if !cover
            && let Some(cap) = max_scale
        {
            k = k.min(cap);
        }
        // Keep tree crowns and breaking waves intact in the panoramic band.
        let ky = if matches!(mask, "coast" | "steps" | "sash")
            && w > h * 2.
            && sw as f32 > sh as f32 * 2.0
        {
            v
        } else {
            k
        };
        let (left, top) = ((w - sw as f32 * k) * focus, (h - sh as f32 * ky) * 0.5);
        let sw_i = sw as i32;
        let sh_i = sh as i32;
        let colors = self.colors;
        let tap_rgba = |sx: i32, sy: i32| -> ([f32; 3], f32) {
            if !cover && (sx < 0 || sy < 0 || sx >= sw_i || sy >= sh_i) {
                return ([0.; 3], 0.);
            }
            let cx = sx.clamp(0, sw_i - 1) as u32;
            let cy = sy.clamp(0, sh_i - 1) as u32;
            let p = ((cy * sw + cx) * 4) as usize;
            let col = match tint {
                BlitTint::Ornament { dual, spot } => {
                    colors[if dual
                        && spot
                        && bytes[p] as i16 - bytes[p + 1] as i16 > 40
                    {
                        3
                    } else {
                        2
                    }]
                }
                BlitTint::Solid(rgb_col) => rgb_col,
                BlitTint::None => [bytes[p], bytes[p + 1], bytes[p + 2]],
            };
            ([col[0] as f32, col[1] as f32, col[2] as f32], bytes[p + 3] as f32)
        };
        let bicubic = k >= 1.0 || ky >= 1.0;
        let j0 = if cover { 0 } else { (top.floor() as i32 - 1).max(0) };
        let j1 = if cover {
            h.ceil() as i32
        } else {
            ((top + sh as f32 * ky).ceil() as i32 + 1).min(h.ceil() as i32)
        };
        let i0 = if cover { 0 } else { (left.floor() as i32 - 1).max(0) };
        let i1 = if cover {
            w.ceil() as i32
        } else {
            ((left + sw as f32 * k).ceil() as i32 + 1).min(w.ceil() as i32)
        };
        for j in j0..j1 {
            for i in i0..i1 {
                let (ix, iy) = (i as f32 + 0.5, j as f32 + 0.5);
                let (a, b) = ((ix - left) / k, (iy - top) / ky);
                if a < -0.5 || b < -0.5 || a >= sw as f32 + 0.5 || b >= sh as f32 + 0.5 {
                    continue;
                }
                let mut mask_cov = 1.;
                if matches!(mask, "round" | "avatar" | "arch" | "moonrise") {
                    let (cx, cy, r) = if mask == "moonrise" {
                        (w, h * 0.5, h * 0.64)
                    } else if mask == "arch" {
                        (w * 0.5, w * 0.5, w * 0.5)
                    } else {
                        (w * 0.5, h * 0.5, w.min(h) * 0.5)
                    };
                    if mask != "arch" || iy < cy {
                        mask_cov = (r + 0.5 - ((ix - cx).powi(2) + (iy - cy).powi(2)).sqrt())
                            .clamp(0., 1.);
                    }
                }
                if mask_cov == 0. {
                    continue;
                }
                if bicubic {
                    // Catmull-Rom 4x4 bicubic interpolation eliminates staircase pixelation on upscaled ornaments.
                    let fx = a - 0.5;
                    let fy = b - 0.5;
                    let ix0 = fx.floor() as i32;
                    let iy0 = fy.floor() as i32;
                    let wx = catmull_rom(fx - ix0 as f32);
                    let wy = catmull_rom(fy - iy0 as f32);
                    let mut sum_rgb = [0f32; 3];
                    let mut sum_a = 0f32;
                    for (ry, &wy_v) in wy.iter().enumerate() {
                        let sy = iy0 + ry as i32 - 1;
                        for (rx, &wx_v) in wx.iter().enumerate() {
                            let sx = ix0 + rx as i32 - 1;
                            let wt = wx_v * wy_v;
                            let (c, al) = tap_rgba(sx, sy);
                            sum_a += wt * al;
                            if al > 0. {
                                let wa = wt * al;
                                sum_rgb[0] += wa * c[0];
                                sum_rgb[1] += wa * c[1];
                                sum_rgb[2] += wa * c[2];
                            }
                        }
                    }
                    let alpha = (sum_a / 255.).clamp(0., 1.);
                    if alpha > 0.002 {
                        let col = match tint {
                            BlitTint::Solid(rgb_col) => rgb_col,
                            BlitTint::Ornament { dual: false, .. } => self.colors[2],
                            _ => {
                                let denom = sum_a.max(1e-3);
                                [
                                    (sum_rgb[0] / denom).clamp(0., 255.).round() as u8,
                                    (sum_rgb[1] / denom).clamp(0., 255.).round() as u8,
                                    (sum_rgb[2] / denom).clamp(0., 255.).round() as u8,
                                ]
                            }
                        };
                        self.ink(x.round() as i32 + i, y.round() as i32 + j, col, mask_cov * alpha);
                    }
                } else {
                    if a < 0. || b < 0. || a >= sw as f32 || b >= sh as f32 {
                        continue;
                    }
                    // Box filter protects fine engraved lines even in reduced-size thumbnails.
                    let n = if k.min(ky) < 0.5 { 3 } else { 2 };
                    let mut sum = [0u32; 4];
                    for dy in 0..n {
                        for dx in 0..n {
                            let ox = ((a + ((dx as f32 + 0.5) / n as f32 - 0.5) / k) as i32)
                                .clamp(0, sw_i - 1) as u32;
                            let oy = ((b + ((dy as f32 + 0.5) / n as f32 - 0.5) / ky) as i32)
                                .clamp(0, sh_i - 1) as u32;
                            let p = ((oy * sw + ox) * 4) as usize;
                            let col = match tint {
                                BlitTint::Ornament { dual, spot } => {
                                    self.colors[if dual
                                        && spot
                                        && bytes[p] as i16 - bytes[p + 1] as i16 > 40
                                    {
                                        3
                                    } else {
                                        2
                                    }]
                                }
                                BlitTint::Solid(rgb_col) => rgb_col,
                                BlitTint::None => [bytes[p], bytes[p + 1], bytes[p + 2]],
                            };
                            let alpha = bytes[p + 3] as u32;
                            for t in 0..3 {
                                sum[t] += alpha * col[t] as u32;
                            }
                            sum[3] += alpha;
                        }
                    }
                    if sum[3] > 0 {
                        let col = [0, 1, 2].map(|idx| (sum[idx] / sum[3]) as u8);
                        self.ink(
                            x.round() as i32 + i,
                            y.round() as i32 + j,
                            col,
                            mask_cov * sum[3] as f32 / (n * n * 255) as f32,
                        )
                    }
                }
            }
        }
    }
}

#[inline]
fn catmull_rom(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

struct Foot {
    labels: Vec<String>,
    name: String,
    brand: String,
    avatar: bool,
    logo: bool,
    size: f32,
    allow: f32,
}
impl Foot {
    fn new(d: &Design, w: f32) -> Self {
        let avatar = d.show_identity && !d.avatar.is_empty();
        let name = if d.show_identity {
            d.username.trim()
        } else {
            ""
        }
        .to_string();
        let logo = d.show_brand_icon();
        let brand = d.brand().to_string();
        let size = if w <= 210. { 8.2 } else { 9.1 };
        let allow = (w - 26.) * if name.is_empty() && !avatar { 1. } else { 0.52 };
        let labels = wrap(&d.labels(), (w - 28.) / size, false);
        Self {
            labels,
            name,
            brand,
            avatar,
            logo,
            size,
            allow,
        }
    }
    fn has_line(&self) -> bool {
        self.avatar || self.logo || !self.name.is_empty() || !self.brand.is_empty()
    }
    fn height(&self) -> f32 {
        let n = self.labels.len() as f32 + if self.has_line() { 1. } else { 0. };
        if n == 0. {
            0.
        } else {
            7. + n * self.size * 1.55
        }
    }
    fn draw(
        &self,
        g: &mut Canvas<'_>,
        d: &Design,
        w: f32,
        h: f32,
        logo: Option<&image::RgbaImage>,
    ) {
        if self.height() == 0. {
            return;
        }
        let z = self.size;
        let c = g.colors[1];
        let top = h - self.height();
        for (i, row) in self.labels.iter().enumerate() {
            g.fitted(
                row,
                14.,
                top + 3. + z * (0.78 + i as f32 * 1.55),
                z,
                w - 28.,
                c,
            );
        }
        let y = h - 4. - z * 0.775;
        let a = 14.;
        let mut tx = 14.;
        if self.avatar
            && let Ok(img) = picture(&d.avatar)
        {
            g.blit(
                &img,
                [img.width(), img.height()],
                [tx, y - a * 0.5, a, a],
                "avatar",
                BlitTint::None,
                0.5,
                None,
            );
            tx += a + 4.;
        }
        g.fitted(&self.name, tx, y, z, w - self.allow - tx - 18., c);
        let has_brand_text = !self.brand.is_empty();
        let allowance = self.allow
            - if self.logo {
                a + if has_brand_text { 4. } else { 0. }
            } else {
                0.
            };
        let brand_w = if has_brand_text {
            (em(&self.brand) * z).min(allowance)
        } else {
            0.
        };
        let x = w - 14. - brand_w;
        if self.logo
            && let Some(img) = logo
        {
            let icon_x = if has_brand_text {
                x - a - 3.
            } else {
                w - 14. - a
            };
            g.blit(
                img,
                [img.width(), img.height()],
                [icon_x, y - a * 0.5, a, a],
                "",
                BlitTint::Solid(c),
                0.5,
                None,
            );
        }
        if has_brand_text {
            g.fitted(&self.brand, x, y, z, allowance, c);
        }
    }
}
struct Row {
    text: String,
    size: f32,
    gap: f32,
    kind: u8,
}
fn layout_long_rows(d: &Design, w: f32, max_h: f32, foot: f32) -> Vec<Row> {
    let mut rows = vec![];
    let text = d.quote();
    let margin = if w < 300. { 21. } else { 30. };
    let mw = w - 2. * margin;
    let mut used = 0.;
    let z = if w == 200. {
        14.2
    } else if text.chars().count() > 95 {
        16.5
    } else {
        19.2
    } * d.look.size as f32
        / 100.;
    let source = d.source();
    let max_body_h = (max_h - 66. - foot).max(160.);
    for (s, size, kind) in [
        (text, z, 0),
        (source.as_str(), 10.8, 1),
        (d.notes(), z.min(15.) * 0.94, 2),
    ] {
        for (i, line) in wrap(s, mw / size, false).into_iter().enumerate() {
            let gap = if i == 0 && !rows.is_empty() {
                if kind == 2 { 24. } else { 11. }
            } else {
                0.
            };
            if used + gap + size * 1.58 > max_body_h && !rows.is_empty() {
                break;
            }
            used += gap + size * 1.58;
            rows.push(Row {
                text: line,
                size,
                gap,
                kind,
            });
        }
    }
    rows
}

impl Canvas<'_> {
    fn edge(&mut self, d: &Design, w: f32, h: f32) {
        let k = if d.look.spot {
            self.colors[3]
        } else {
            self.colors[2]
        };
        match d.look.edge.as_str() {
            "rule" => {
                self.rect([9., 9., w - 18., 0.7], k, 0.68);
                self.rect([9., h - 9., w - 18., 0.7], k, 0.68);
            }
            "thread" => {
                for i in 0..(h / 9.) as usize {
                    self.rect([8., 7. + 9. * i as f32, 0.93, 4.5], k, 0.92)
                }
            }
            "slip" => {
                self.rect([0., 0., 6., h], k, 0.96);
                self.rect([8., 0., 0.65, h], k, 0.7);
            }
            _ => {}
        }
    }
    fn print_art(
        &mut self,
        mark: Option<(&Bitmap, &Ornament)>,
        d: &Design,
        area: Box4,
        mask: &str,
    ) {
        if let Some((img, art)) = mark {
            let [mut x, mut y, mut w, mut h] = area;
            let scale = d.look.ornament as f32 / 100.;
            // Only panoramic landscapes (`pano-*`) fill full-bleed scenic bands, and woodblock prints
            // (`版画`) fill curved apertures (`round`/`arch`/`moonrise`). All standalone objects,
            // vessels, flowers, plants, animals and stamps (`study-`, `fleur-`, `wild-`, `flora-`,
            // `duo-`, etc.) always fit completely inside the slot without hard-edge cropping.
            let is_pano = art.id.starts_with("pano-");
            let is_woodblock = art.group == "版画";
            let scene = (is_pano
                && matches!(
                    mask,
                    "arch" | "round" | "moonrise" | "sash" | "sidebar" | "coast" | "steps"
                ))
                || (is_woodblock && matches!(mask, "arch" | "round" | "moonrise"));
            if !scene && matches!(mask, "coast" | "steps" | "sash" | "sidebar" | "moonrise") {
                // Give standalone motifs natural breathing room inside edge-to-edge slots so they
                // never press against the card border or clip above the footer.
                let px = (w * 0.08).min(14.);
                let py = (h * 0.08).min(10.);
                x += px;
                y += py;
                w = (w - 2. * px).max(16.);
                h = (h - 2. * py).max(16.);
            }
            let eff_scale = if scene { scale.min(1.) } else { scale };
            // Prevent small decorative stamps/flowers from being over-magnified in large slots while
            // keeping identical visual proportions between thumbnails (s=0.5) and exports (s=3.0).
            let max_scale = if scene {
                None
            } else {
                Some(1.6 * (self.s / 3.0) * scale)
            };
            self.blit(
                &img.rgba,
                [img.width, img.height],
                [
                    x + w * (1. - eff_scale) * 0.5,
                    y + h * (1. - eff_scale) * 0.5,
                    w * eff_scale,
                    h * eff_scale,
                ],
                if scene { mask } else { "" },
                BlitTint::Ornament {
                    dual: art.mode == "dual",
                    spot: d.look.spot,
                },
                if scene {
                    art.focus_x.unwrap_or(0.5)
                } else {
                    0.5
                },
                max_scale,
            );
        }
    }
    fn text_block(
        &mut self,
        text: &str,
        credit: &str,
        area: Box4,
        down: bool,
        frame: &str,
        d: &Design,
    ) {
        let [x, y, w, h] = area;
        let ink = self.colors[1];
        let spot = if d.look.spot { self.colors[3] } else { ink };
        let align = if matches!(frame, "flush" | "ribbon") {
            1.
        } else if down
            || matches!(
                frame,
                "aster" | "seal" | "rim" | "label" | "quoted" | "end" | "pause" | "bare"
            )
        {
            0.5
        } else {
            0.
        };
        let side = if credit.is_empty() {
            0.
        } else if down {
            (w * 0.22).min(24.)
        } else {
            (h * 0.3).min(27.)
        };
        let mut z = (if text.chars().count() <= 12 {
            25.5
        } else {
            22.
        }) * d.look.size as f32
            / 100.;
        let lim = if down { h } else { w };
        let cross = if down { w } else { h };
        let stagger = if frame == "steps" { lim * 0.12 } else { 0. };
        let rows = loop {
            let rows = wrap(text, (lim - stagger) / z, down);
            if (rows.len().max(1) as f32 * 1.41 - 0.35) * z + side <= cross
                && rows
                    .iter()
                    .all(|t| extent(t, down) * z <= lim - stagger + 0.1)
                || z <= 4.
            {
                break rows;
            }
            z -= 0.4;
        };
        let span = z * (rows.len().max(1) as f32 * 1.41 - 0.41);
        let start = (cross - span - side) * 0.5;
        for (i, line) in rows.iter().enumerate() {
            let pos = start + z * (0.5 + i as f32 * 1.41);
            let lead = (lim - stagger - extent(line, down) * z).max(0.) * align
                + stagger * i as f32 / (rows.len().saturating_sub(1).max(1) as f32);
            if down {
                self.vertical(line, x + w - pos, y + lead, z, ink)
            } else {
                self.line(line, x + lead, y + pos, z, ink)
            }
        }
        if !credit.is_empty() {
            let sz = (side * 0.48)
                .min(11.8)
                .min((lim - 20.) / extent(credit, down).max(1.));
            let lead = (lim - extent(credit, down) * sz - 19.).max(0.) * align;
            if down {
                let col = x + w - start - span - side * 0.65;
                self.rect([col, y + lead, 1., 12.], spot, 0.94);
                self.vertical(credit, col, y + lead + 18., sz, ink)
            } else {
                let line = y + start + span + side * 0.65;
                self.rect([x + lead, line, 12., 1.05], spot, 0.94);
                self.line(credit, x + lead + 18., line, sz, ink)
            }
        }
    }
    fn short(
        &mut self,
        d: &Design,
        w: f32,
        h: f32,
        layout: &Layout,
        mark: Option<(&Bitmap, &Ornament)>,
    ) {
        let v = d.look.vertical;
        let guide = if v {
            &layout.vertical
        } else {
            &layout.horizontal
        };
        let f = layout.id.as_str();
        let sy = h / if v { 520. } else { 200. };
        let mapped = |a: [u32; 4]| {
            let [x, y, w, h] = a.map(|v| v as f32);
            [x, y * sy, w, h * sy]
        };
        let mut area = mapped(guide.text);
        let spot = if d.look.spot {
            self.colors[3]
        } else {
            self.colors[2]
        };
        let by = d.source();
        let down = guide.writing == "vertical";
        self.edge(d, w, h);
        self.print_art(mark, d, mapped(guide.art), f);
        let y = h * 0.5;
        let mut body = d.quote().to_string();
        if mark.is_none()
            && matches!(
                f,
                "left"
                    | "right"
                    | "seal"
                    | "round"
                    | "arch"
                    | "sidebar"
                    | "moonrise"
                    | "sash"
                    | "page"
                    | "coast"
                    | "end"
            )
        {
            self.text_block(
                &body,
                &by,
                [w * 0.09, h * 0.12, w * 0.82, h * 0.76],
                down,
                "bare",
                d,
            );
            return;
        }
        match f {
            "margin" => self.rect([56., h * 0.12, 1.15, h * 0.76], spot, 0.92),
            "corners" => {
                self.rect([w - 54., 19., 34., 1.], spot, 0.9);
                self.rect([w - 21., 19., 1., 28.], spot, 0.9);
            }
            "ribbon" => {
                self.rect([22., 0., 13., h * 0.23], spot, 0.9);
                self.rect([22., h * 0.23 + 2., 13., 1.2], spot, 0.9);
            }
            "rim" => {
                self.rect([0., 0., w, 5.], spot, 1.);
                self.rect([0., h - 5., w, 5.], spot, 1.);
            }
            "dots" => {
                for i in 0..3 {
                    self.dot(29. + i as f32 * 9., 28., 1.5, spot)
                }
            }
            "twin" => {
                for r in [0., 4.] {
                    if v {
                        self.rect([23., h * 0.64 + r, w - 46., 0.8], spot, 0.8);
                    } else {
                        self.rect([280. + r, 23., 0.8, h - 46.], spot, 0.8);
                    }
                }
            }
            "stub" => {
                for i in 0..if v { 19 } else { 18 } {
                    if v {
                        self.rect([7. + i as f32 * 10., h * 0.632, 4., 0.8], spot, 0.9)
                    } else {
                        self.rect([238., 8. + i as f32 * 10. * sy, 0.85, 4.], spot, 0.9)
                    }
                }
            }
            "sideby" => {
                let x = if v { 65. } else { 280. };
                self.rect([x, h * 0.13, 0.65, h * 0.74], spot, 0.85);
            }
            "label" => {
                self.rect([area[0] - 12., area[1] - 6., 1.6, area[3] + 12.], spot, 1.);
                self.dot(area[0] - 11., area[1] + area[3] + 15., 2., spot);
            }
            "quoted" => self.glyph(
                '“',
                if v { 51. } else { 43. },
                if v { 70. } else { 60. },
                62.,
                spot,
                false,
            ),
            "initial" if body.chars().count() > 1 => {
                let first = body.remove(0);
                self.glyph(
                    first,
                    if v { 100. } else { 67. },
                    if v { 96. * sy } else { y * 0.79 },
                    if v { 92. } else { 76. },
                    spot,
                    false,
                );
            }
            "colophon" => self.rect(
                [27., h * 0.685, if v { 36. } else { 42. }, 1.25],
                spot,
                0.88,
            ),
            "footer" => self.rect([24., h * 0.746, w * 0.37, 0.7], spot, 0.75),
            "pause" if guide.continuation.is_some() => {
                let split = body.find('\n').unwrap_or_else(|| {
                    body.char_indices()
                        .nth(body.chars().count().div_ceil(2))
                        .map_or(body.len(), |v| v.0)
                });
                let (a, b) = body.split_at(split);
                self.text_block(a.trim(), "", area, down, f, d);
                area = mapped(guide.continuation.unwrap());
                body = b.trim().to_string();
            }
            _ => {}
        }
        self.text_block(&body, &by, area, down, f, d);
    }
}
impl Renderer {
    pub fn new(p: &Pack, fallback: &'static [u8], logo: &[u8]) -> io::Result<Self> {
        let mut fonts = vec![];
        for f in &p.fonts {
            fonts.push(
                FontArc::try_from_vec(p.font_bytes(f)?).map_err(|_| invalid("invalid typeface"))?,
            );
        }
        if fonts.is_empty() {
            return Err(invalid("missing typeface"));
        }
        let primary = fonts.remove(0);
        let other = FontArc::try_from_slice(fallback).unwrap_or_else(|_| primary.clone());
        let mut faces = vec![primary.clone(), other];
        faces.push(primary);
        faces.extend(fonts);
        Ok(Self {
            fonts: faces,
            serif_loaded: false,
            tiles: HashMap::new(),
            marks: HashMap::new(),
            logo: image::load_from_memory(logo).ok().map(|v| v.into_rgba8()),
        })
    }
    pub fn swatch(&self, p: &Pack, l: &Look, art: bool) -> io::Result<Bitmap> {
        if art {
            let a = p
                .ornaments
                .iter()
                .find(|a| a.id == l.art)
                .ok_or_else(|| invalid("missing ornament"))?;
            let b = p.ornament(a, &l.colors[2], l.spot.then_some(l.colors[3].as_str()))?;
            let src = image::RgbaImage::from_raw(b.width, b.height, b.rgba).unwrap();
            let im = image::DynamicImage::ImageRgba8(src)
                .thumbnail(216, 112)
                .into_rgba8();
            Ok(Bitmap {
                width: im.width(),
                height: im.height(),
                rgba: im.into_raw(),
            })
        } else {
            let tex = p
                .papers
                .iter()
                .find(|a| a.id == l.paper)
                .ok_or_else(|| invalid("missing paper"))?;
            let b = p.paper(tex, &tex.base, 100)?;
            let mut rgba = vec![];
            for j in 0..110 {
                let offset = j * b.width as usize * 4;
                rgba.extend_from_slice(&b.rgba[offset..offset + 180 * 4]);
            }
            Ok(Bitmap {
                width: 180,
                height: 110,
                rgba,
            })
        }
    }
    pub fn render(&mut self, p: &Pack, d: &Design, _page: usize, scale: f32) -> io::Result<Page> {
        let l = &d.look;
        let s = scale.clamp(0.25, 3.);
        let long = d.long();
        let w = if !l.vertical {
            400.
        } else if long {
            280.
        } else {
            200.
        };
        let foot = Foot::new(d, w);
        let fh = foot.height();
        let min_h = if l.vertical { 520. } else { 200. };
        // Generous single-card height ceiling so quotes & notes flow naturally without ugly page splits
        let max_h = 3600.;
        let rows = if long {
            layout_long_rows(d, w, max_h, fh)
        } else {
            Vec::new()
        };
        let total = rows.iter().map(|r| r.size * 1.58 + r.gap).sum::<f32>();
        let h = if !long {
            min_h
        } else {
            (total + fh + 66.)
                .clamp(if l.vertical { 480. } else { 200. }, max_h)
                .ceil()
        };
        let paper = p
            .papers
            .iter()
            .find(|x| x.id == l.paper)
            .ok_or_else(|| invalid("unknown paper"))?;
        if !self.tiles.contains_key(&l.paper) {
            if self.tiles.len() >= 3 {
                self.tiles.clear();
            }
            self.tiles.insert(
                l.paper.clone(),
                p.decode(&paper.file, paper.pixels, paper.pixels)?,
            );
        }
        let tile = &self.tiles[&l.paper];
        let colors = l.inks();
        let base = rgb(&paper.base)?;
        let (width, height) = ((w * s).round() as u32, (h * s).round() as u32);
        let mut b = Bitmap {
            width,
            height,
            rgba: vec![255; (width * height * 4) as usize],
        };
        let mixed = (l.seed ^ paper.seed).wrapping_mul(0x9e3779b1);
        let n = tile.width;
        let step = n as f32 / (paper.period as f32 * s);
        let xx = (0..width)
            .map(|i| ((i as f32 * step) as u32 + (mixed & 0xffff)) % n)
            .collect::<Vec<_>>();
        let grain = l.grain as i32;
        let fibers = l.fibers as i32 - 100;
        for (j, line) in b.rgba.chunks_exact_mut(width as usize * 4).enumerate() {
            let y = ((j as f32 * step) as u32 + (mixed >> 16)) % n;
            let at = |x: u32, y: u32| ((y * n + x) * 4) as usize;
            for (&x, pix) in xx.iter().zip(line.chunks_exact_mut(4)) {
                let center = at(x, y);
                let detail = if fibers == 0 {
                    0
                } else {
                    let v = |x, y| tile.rgba[at(x, y) + 1] as i32;
                    let mean = (v((x + n - 2) % n, y)
                        + v((x + 2) % n, y)
                        + v(x, (y + n - 2) % n)
                        + v(x, (y + 2) % n))
                        / 4;
                    (v(x, y) - mean) * fibers / 100
                };
                for k in 0..3 {
                    let delta = tile.rgba[center + k] as i32 - base[k] as i32 + detail;
                    pix[k] = (colors[0][k] as i32 + delta * grain / 100).clamp(0, 255) as u8;
                }
            }
        }
        let layout = p
            .layouts
            .iter()
            .find(|x| x.id == l.frame)
            .ok_or_else(|| invalid("unknown layout"))?;
        let mut mark = None;
        if let Some(art) = p.ornaments.iter().find(|x| x.id == l.art) {
            if !self.marks.contains_key(&l.art) {
                if self.marks.len() >= 16 {
                    self.marks.clear()
                }
                self.marks
                    .insert(l.art.clone(), p.decode(&art.file, art.width, art.height)?);
            }
            mark = Some((&self.marks[&l.art], art))
        }
        if l.face == "serif" && !self.serif_loaded {
            self.serif_loaded = true;
            let mut candidates: Vec<PathBuf> = Vec::new();
            if let Some(win) = std::env::var_os("WINDIR") {
                candidates.push(Path::new(&win).join("Fonts/simsun.ttc"));
                candidates.push(Path::new(&win).join("Fonts/msyh.ttc"));
            }
            for p in [
                "/System/Library/Fonts/Supplemental/Songti.ttc",
                "/System/Library/Fonts/STSong.ttf",
                "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
                "/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc",
                "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
            ] {
                candidates.push(PathBuf::from(p));
            }
            for cand in candidates {
                if let Ok(bytes) = fs::read(&cand)
                    && let Ok(font) = FontArc::try_from_vec(bytes)
                {
                    self.fonts[2] = font;
                    break;
                }
            }
        }
        let face = match l.face.as_str() {
            "sans" => 1,
            "serif" => 2,
            name => p
                .fonts
                .iter()
                .position(|f| f.web_family.as_deref() == Some(name) || f.id == name)
                .map_or(0, |idx| if idx == 0 { 0 } else { idx + 2 }),
        };
        let mut g = Canvas {
            b,
            s,
            fonts: &self.fonts,
            face,
            colors,
            wear: l.wear as f32 * 0.01,
            seed: l.seed,
        };
        let main = h - fh;
        if long {
            let left = if w < 300. { 21. } else { 30. };
            let mut top = ((main - total) * 0.48).max(20.);
            let accent = if l.spot { colors[3] } else { colors[2] };
            g.edge(d, w, main);
            g.print_art(
                mark,
                d,
                [w - left - 36., 3., 36., (top - 6.).clamp(11., 28.)],
                "",
            );
            for (i, row) in rows.iter().enumerate() {
                top += row.gap;
                if row.kind == 2 && (i == 0 || rows[i - 1].kind != 2) {
                    g.rect([left, top - 10., 19., 1.3], accent, 0.95);
                }
                g.face = face;
                let ink = if row.kind == 1 && ratio(colors[0], accent) >= 4.5 {
                    accent
                } else {
                    colors[1]
                };
                g.fitted(
                    &row.text,
                    left,
                    top + row.size * 0.75,
                    row.size,
                    w - 2. * left,
                    ink,
                );
                top += row.size * 1.58;
            }
        } else {
            g.short(d, w, main, layout, mark);
        }
        foot.draw(&mut g, d, w, h, self.logo.as_ref());
        Ok(Page {
            bitmap: g.b,
            count: 1,
        })
    }
}
impl Bitmap {
    pub fn png(&self) -> io::Result<Vec<u8>> {
        let mut data = vec![];
        {
            let mut e = png::Encoder::new(&mut data, self.width, self.height);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.set_compression(png::Compression::Fast);
            e.write_header()
                .map_err(io::Error::other)?
                .write_image_data(&self.rgba)
                .map_err(io::Error::other)?;
        }
        Ok(data)
    }
}

/// PNG files are compressed already. Write them sequentially, keeping only the
/// ZIP directory and one rendered page in memory. Never replace a file on error.
pub fn save_atomic(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = path.with_file_name(format!(".toco-{id}-{}.part", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = write(&mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod test_native {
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
    fn test_palette_pins_visibility_and_repair() {
        let p = pack();
        let mut d = Design::sample(&p);
        let mut obj = serde_json::to_value(&d).unwrap();
        for c in obj["colors"].as_array_mut().unwrap() {
            *c = serde_json::Value::String(c.as_str().unwrap().to_ascii_uppercase())
        }
        d = Design::import(&p, obj).unwrap();
        assert_eq!(d.look.palette.as_deref(), Some("palette-01"));
        for pal in &p.palettes {
            d.look.palette(pal);
            assert!(d.look.issues().is_empty(), "{}", pal.id);
        }
        d.look.colors[1] = d.look.colors[0].clone();
        assert!(!d.look.issues().is_empty());
        d.look.fix();
        assert!(d.look.issues().is_empty());
        d.look.art = "none".into();
        d.look.pin_art = true;
        d.look.layout(&p.layouts[0]);
        assert_eq!(d.look.art, "none");
        d.look.pin_art = false;
        d.look.layout(&p.layouts[1]);
        assert_eq!(d.look.art, p.layouts[1].default_ornament);
        d.tags = "雨，青苔 夕阳".repeat(8);
        assert!(!d.long());
        assert!(!d.labels().is_empty());
        d.show_source = false;
        assert_eq!(d.labels(), "");
        assert_eq!(d.source(), "");
        d.show_brand = false;
        assert_eq!(d.brand(), "");
    }
    #[test]
    fn renders_full_catalog_both_directions() {
        let p = pack();
        let mut r = Renderer::new(&p, &[], &[]).unwrap();
        let mut d = Design::sample(&p);
        for s in &p.styles {
            d.look.apply(&p, &s.id);
            for v in [true, false] {
                d.look.vertical = v;
                let b = r.render(&p, &d, 0, 0.5).unwrap().bitmap;
                assert_eq!((b.width, b.height), if v { (100, 260) } else { (200, 100) });
                assert!(b.rgba.chunks_exact(4).all(|q| q[3] == 255));
            }
        }
    }
    #[test]
    fn long_text_and_seeded_ink() {
        let p = pack();
        let mut r = Renderer::new(&p, &[], &[]).unwrap();
        let mut d = Design::sample(&p);
        d.body = "Toco 2026 年 11 月".into();
        d.tags = "外文".repeat(38);
        d.look.vertical = true;
        let a = r.render(&p, &d, 0, 1.).unwrap();
        assert_eq!(a.count, 1);
        assert_eq!(a.bitmap.height, 520);
        assert_eq!(r.render(&p, &d, 0, 1.).unwrap().bitmap.rgba, a.bitmap.rgba);
        d.look.fibers = 0;
        assert_ne!(r.render(&p, &d, 0, 1.).unwrap().bitmap.rgba, a.bitmap.rgba);
        d.note = "留白，读到这一页。Rust & TocoReader ".repeat(14);
        let b = r.render(&p, &d, 0, 1.).unwrap();
        assert_eq!(b.count, 1, "long card should expand smoothly on a single page");
        assert!(b.bitmap.height > 520, "expanded card height {} should grow past 520", b.bitmap.height);
        d.show_note = false;
        assert_eq!(r.render(&p, &d, 0, 1.).unwrap().count, 1);
    }
    #[test]
    fn standalone_ornaments_never_clip_or_over_magnify_in_scenic_slots() {
        let p = pack();
        let mut r = Renderer::new(&p, &[], &[]).unwrap();
        for art_id in ["study-02", "fleur-14"] {
            let mut d = Design::sample(&p);
            d.look.vertical = true;
            d.look.frame = "coast".into();
            d.look.art = art_id.into();
            d.look.grain = 0;
            d.look.fibers = 100;
            d.show_brand = false;
            let bm = r.render(&p, &d, 0, 3.).unwrap().bitmap;
            let paper = d.look.inks()[0];
            // Check outermost 6px margin at left, right, and bottom of the card:
            // standalone ornaments must NEVER touch/hard-clip against the card border!
            let is_ink = |x: u32, y: u32| {
                let idx = ((y * bm.width + x) * 4) as usize;
                let dr = (bm.rgba[idx] as i32 - paper[0] as i32).abs();
                let dg = (bm.rgba[idx + 1] as i32 - paper[1] as i32).abs();
                let db = (bm.rgba[idx + 2] as i32 - paper[2] as i32).abs();
                dr + dg + db > 24
            };
            let mut border_ink = 0usize;
            for y in (bm.height - 6)..bm.height {
                for x in 0..bm.width {
                    if is_ink(x, y) {
                        border_ink += 1;
                    }
                }
            }
            for y in (bm.height * 2 / 3)..bm.height {
                for x in [0, 1, 2, bm.width - 3, bm.width - 2, bm.width - 1] {
                    if is_ink(x, y) {
                        border_ink += 1;
                    }
                }
            }
            assert_eq!(
                border_ink, 0,
                "standalone ornament '{art_id}' must not hard-clip against card edges"
            );
        }
    }
}
