//! Native, lazy excerpt card studio. All expensive raster work runs off the UI thread.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    sync::OnceLock,
    time::{Duration, Instant},
};
use tocoreader_card_pack::{
    Bitmap, Pack,
    design::{BrandStyle, Design, Look, hex, load_picture},
    render::{Page, Renderer, save_atomic},
};
mod panel;
mod shelf;
pub(super) use shelf::Section;
use shelf::{Shelf, tab_button};

/// Lightweight draft passed into the paper studio when opening from a highlight, note, or shelf item.
#[derive(Clone, Debug)]
pub(super) struct CardDraft {
    pub quote: String,
    pub note: String,
    pub tags: Vec<String>,
    pub doc_title: String,
    pub page_num: usize,
    pub lang: ResolvedLang,
    pub show_quote: bool,
    pub show_note: bool,
    pub show_tags: bool,
    pub show_source: bool,
    pub show_brand: bool,
    pub saved: Option<Value>,
}

impl CardDraft {
    pub(super) fn new(
        quote: String,
        note: String,
        tags: Vec<String>,
        doc_title: String,
        page_num: usize,
        lang: ResolvedLang,
    ) -> Self {
        Self {
            quote,
            note,
            tags,
            doc_title,
            page_num,
            lang,
            show_quote: true,
            show_note: true,
            show_tags: true,
            show_source: true,
            show_brand: true,
            saved: None,
        }
    }
}

fn resolve_pack_bundle_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("assets").join("card-studio").join("pack.bin"));
        candidates.push(dir.join("card-studio").join("pack.bin"));
        candidates.push(dir.join("pack.bin"));
        if let Some(parent) = dir.parent() {
            candidates.push(parent.join("Resources").join("card-studio").join("pack.bin"));
            candidates.push(
                parent
                    .join("share")
                    .join("tocoreader")
                    .join("card-studio")
                    .join("pack.bin"),
            );
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("card-studio")
            .join("pack.bin"),
    );
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets").join("card-studio").join("pack.bin"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn try_pack() -> Option<&'static Pack> {
    static DATA: OnceLock<Option<Pack>> = OnceLock::new();
    DATA.get_or_init(|| {
        let path = resolve_pack_bundle_path()?;
        match Pack::open_bundle_file(&path) {
            Ok(p) => Some(p),
            Err(e) => {
                crate::logger::log_error(
                    "card_studio",
                    &format!("Failed to load external card pack '{}': {e}", path.display()),
                );
                None
            }
        }
    })
    .as_ref()
}

fn pack() -> &'static Pack {
    try_pack().expect("TocoReader card studio pack.bin not found")
}

fn first_chars(s: &str, max_utf16: usize) -> &str {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        n += c.len_utf16();
        if n > max_utf16 {
            return &s[..i];
        }
    }
    s
}

fn content(draft: &CardDraft) -> Value {
    let raw_title = draft.doc_title.trim();
    let title = raw_title
        .rsplit_once('.')
        .filter(|(stem, ext)| {
            !stem.is_empty() && crate::formats::DocumentKind::from_extension(ext).is_some()
        })
        .map_or(raw_title, |(stem, _)| stem);
    let page = draft.page_num.saturating_add(1);
    let mut value = json!({
        "body": draft.quote, "note": draft.note, "tags": first_chars(&draft.tags.join(" "), 100),
        "book": first_chars(title, 96), "author": "",
        "by": if draft.lang == ResolvedLang::EnUs { format!("p. {page}") } else { format!("第 {page} 页") },
        "showBrand": draft.show_brand, "showQuote": draft.show_quote, "showNote": draft.show_note,
        "showSource": draft.show_source, "showTags": draft.show_tags
    });
    if let Some(Value::Object(params)) = &draft.saved {
        value.as_object_mut().unwrap().extend(params.clone());
    }
    value
}

fn build_design_from_draft(p: &Pack, draft: &CardDraft) -> Design {
    let mut raw = json!(Design::sample(p));
    raw.as_object_mut()
        .unwrap()
        .extend(content(draft).as_object().unwrap().clone());
    serde_json::from_value(raw).unwrap_or_else(|_| Design::sample(p))
}

fn png(data: &str, area: usize) -> Result<(usize, usize, Vec<u8>), &'static str> {
    let buf = STANDARD.decode(data).map_err(|_| "图像编码无效")?;
    if buf.len() < 24 || !buf.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("无效的 PNG");
    }
    let w = u32::from_be_bytes(buf[16..20].try_into().unwrap()) as usize;
    let h = u32::from_be_bytes(buf[20..24].try_into().unwrap()) as usize;
    if w == 0 || h == 0 || w.saturating_mul(h) > area {
        return Err("图像尺寸超出限制");
    }
    crate::sys_integration::decode_png_bytes_to_rgba(&buf).map_err(|_| "图像损坏")
}

#[derive(Default)]
pub(super) struct Studio {
    editor: Option<Box<Editor>>,
    pub(super) shelf: Shelf,
}
impl Studio {
    pub(super) fn reset(&mut self) {
        self.editor = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Tab {
    Styles,
    Layout,
    Art,
    Content,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum List {
    Home,
    Styles,
    Palette,
    Paper,
    Favorite,
    Settings,
    Edges,
}

enum Work {
    Preview(u64, Box<Design>),
    Thumb(String, Box<Look>),
    Save(Box<Design>, PathBuf),
    Collect(Box<Design>, bool),
}

enum Done {
    Preview(u64, Page),
    Thumb(String, Bitmap),
    Saved,
    Collected(Value),
    PreviewError(String),
    ActionError(String),
}

fn execute(r: &mut Renderer, job: Work) -> std::io::Result<Done> {
    let p = pack();
    match job {
        Work::Preview(id, d) => Ok(Done::Preview(id, r.render(p, &d, 0, 3.)?)),
        Work::Thumb(key, look) => {
            let mut d = Design::sample(p);
            d.look = *look;
            d.show_brand = false;
            let b = if key.starts_with("art/") || key.starts_with("paper/") {
                r.swatch(p, &d.look, key.starts_with("art/"))?
            } else {
                r.render(p, &d, 0, if d.look.vertical { 0.48 } else { 0.65 })?
                    .bitmap
            };
            Ok(Done::Thumb(key, b))
        }
        Work::Save(d, path) => {
            let data = r.render(p, &d, 0, 3.)?.bitmap.png()?;
            save_atomic(&path, |file| file.write_all(&data))?;
            Ok(Done::Saved)
        }
        Work::Collect(d, style) => {
            let mut sample = Design::sample(p);
            let (data, label) = if style {
                sample.look = d.look.clone();
                let l_name = p
                    .layouts
                    .iter()
                    .find(|v| v.id == d.look.frame)
                    .or_else(|| p.layouts.first())
                    .map_or("Layout", |v| v.name.as_str());
                let pal = p
                    .palettes
                    .iter()
                    .find(|v| Some(&v.id) == d.look.palette.as_ref())
                    .map_or("自定义", |v| v.name.as_str());
                (json!(d.look), format!("{l_name} · {pal}"))
            } else {
                sample = *d;
                let line = [sample.quote(), sample.notes(), "摘录卡片"]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or("摘录卡片");
                (
                    json!(sample),
                    line.chars()
                        .take(58)
                        .map(|c| if c.is_whitespace() { ' ' } else { c })
                        .collect(),
                )
            };
            let bitmap = r
                .render(
                    p,
                    &sample,
                    0,
                    if sample.look.vertical { 0.49 } else { 0.85 },
                )?
                .bitmap;
            Ok(Done::Collected(json!({
                "label": label,
                "data": data,
                "kind": if style { "style" } else { "card" },
                "thumbnail": STANDARD.encode(bitmap.png()?)
            })))
        }
    }
}

fn worker(ctx: egui::Context) -> (mpsc::Sender<Work>, Receiver<Done>) {
    let (tx, tasks) = mpsc::channel();
    let (results, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(p) = try_pack() else {
            let _ = results.send(Done::PreviewError("Card studio pack.bin missing".into()));
            ctx.request_repaint();
            return;
        };
        let brand_png = crate::icons::build_monochrome_brand_png(64);
        let mut r = match Renderer::new(
            p,
            include_bytes!("../../assets/fonts/NotoSansSC-Regular.otf"),
            &brand_png,
        ) {
            Ok(r) => r,
            Err(e) => {
                let _ = results.send(Done::PreviewError(e.to_string()));
                ctx.request_repaint();
                return;
            }
        };
        for job in tasks {
            let is_preview = matches!(job, Work::Preview(..));
            let result = execute(&mut r, job).unwrap_or_else(|e| {
                if is_preview {
                    Done::PreviewError(e.to_string())
                } else {
                    Done::ActionError(e.to_string())
                }
            });
            if results.send(result).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (tx, rx)
}

fn texture(ctx: &egui::Context, b: &Bitmap) -> TextureHandle {
    ctx.load_texture(
        "paper-card",
        ColorImage::from_rgba_unmultiplied([b.width as usize, b.height as usize], &b.rgba),
        TextureOptions::LINEAR,
    )
}

struct Editor {
    baseline: Design,
    lang: ResolvedLang,
    d: Design,
    undo: Vec<Design>,
    last_edit: Instant,
    tab: Tab,
    list: List,
    filter: String,
    zoom: f32,
    display_zoom: f32,
    expanded: bool,
    preview: Option<(TextureHandle, Bitmap)>,
    id: u64,
    drawn: u64,
    busy: bool,
    saving: bool,
    next_render: Instant,
    thumb_busy: bool,
    thumbs: HashMap<String, TextureHandle>,
    tx: mpsc::Sender<Work>,
    rx: Receiver<Done>,
    notice: Option<(String, Instant)>,
    ignored: Option<[String; 4]>,
    favorites: Vec<(String, Look)>,
    save_menu_open: bool,
    save_menu_trigger: Rect,
    font_menu_open: bool,
    font_menu_trigger: Rect,
    wall: bool,
    close: bool,
    wrong: bool,
}

impl Editor {
    fn new(ctx: &egui::Context, draft: &CardDraft, lang: ResolvedLang) -> Self {
        let d = build_design_from_draft(pack(), draft);
        let (tx, rx) = worker(ctx.clone());
        Self {
            baseline: d.clone(),
            lang,
            d,
            tab: Tab::Styles,
            list: List::Home,
            filter: String::new(),
            zoom: 1.,
            display_zoom: 1.,
            expanded: false,
            undo: Vec::new(),
            preview: None,
            id: 1,
            drawn: 0,
            busy: false,
            saving: false,
            thumb_busy: false,
            thumbs: HashMap::new(),
            tx,
            rx,
            next_render: Instant::now(),
            last_edit: Instant::now(),
            notice: None,
            ignored: None,
            favorites: Vec::new(),
            save_menu_open: false,
            save_menu_trigger: Rect::NOTHING,
            font_menu_open: false,
            font_menu_trigger: Rect::NOTHING,
            wall: false,
            close: false,
            wrong: false,
        }
    }

    fn is_en(&self) -> bool {
        self.lang == ResolvedLang::EnUs
    }

    fn tr<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        if self.is_en() { en } else { zh }
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now() + Duration::from_secs(3)));
    }

    fn tick(&mut self, ctx: &egui::Context, shelf: &mut Shelf) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Done::PreviewError(e) => {
                    self.busy = false;
                    self.wrong = true;
                    let prefix = self.tr("预览失败 · ", "Preview failed · ");
                    self.say(format!("{prefix}{e}"));
                }
                Done::ActionError(e) => {
                    self.saving = false;
                    self.thumb_busy = false;
                    let prefix = self.tr("操作未完成 · ", "Action failed · ");
                    self.say(format!("{prefix}{e}"));
                }
                Done::Saved => {
                    self.saving = false;
                    let msg = self.tr("已保存", "Saved").to_owned();
                    self.say(msg);
                }
                Done::Collected(item) => {
                    self.saving = false;
                    let is_en = self.is_en();
                    match shelf.save(item, is_en) {
                        Ok(t) | Err(t) => self.say(t),
                    }
                }
                Done::Preview(id, rendered) => {
                    self.busy = false;
                    if self.id == id {
                        if self.drawn == 0 {
                            crate::logger::write_entry(
                                &crate::logger::log_file_path(),
                                "INFO",
                                "paper",
                                "Native preview ready",
                            );
                        }
                        self.drawn = id;
                        self.preview = Some((texture(ctx, &rendered.bitmap), rendered.bitmap));
                    }
                }
                Done::Thumb(key, b) => {
                    self.thumb_busy = false;
                    if self.thumbs.len() >= 96 {
                        self.thumbs.clear()
                    }
                    self.thumbs.insert(key, texture(ctx, &b));
                }
            }
        }
        if self.drawn != self.id && !self.busy && !self.wrong {
            let now = Instant::now();
            if now < self.next_render {
                ctx.request_repaint_after(self.next_render - now);
            } else {
                self.busy = self
                    .tx
                    .send(Work::Preview(self.id, Box::new(self.d.clone())))
                    .is_ok();
            }
        }
    }

    fn changed(&mut self, ctx: &egui::Context) {
        self.id += 1;
        self.wrong = false;
        self.next_render = Instant::now() + Duration::from_millis(64);
        ctx.request_repaint();
    }

    fn back(&mut self) {
        if self.font_menu_open {
            self.font_menu_open = false;
        } else if self.save_menu_open {
            self.save_menu_open = false;
        } else if self.expanded {
            self.expanded = false
        } else if self.list != List::Home {
            self.list = List::Home;
            self.filter.clear();
        } else if self.saving {
            let msg = self.tr("请等待保存完成", "Wait for save to finish").to_owned();
            self.say(msg);
        } else {
            self.close = true;
        }
    }

    fn save(&mut self) {
        if self.saving {
            return;
        }
        let name = self.tr("TocoReader-摘录卡片.png", "TocoReader-card.png");
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter("PNG", &["png"])
            .save_file()
        {
            self.saving = self
                .tx
                .send(Work::Save(Box::new(self.d.clone()), path))
                .is_ok();
        }
    }

    fn copy(&mut self) {
        if self.drawn != self.id {
            let msg = self.tr("请等待预览更新", "Wait for preview to finish").to_owned();
            self.say(msg);
            return;
        }
        if let Some((_, b)) = &self.preview {
            let ok = crate::sys_integration::copy_rgba_unpremultiplied_to_clipboard(
                b.width as usize,
                b.height as usize,
                &b.rgba,
            )
            .is_ok();
            let msg = if ok {
                self.tr("图片已复制", "Image copied")
            } else {
                self.tr(
                    "剪贴板正忙，请重试或保存 PNG",
                    "Clipboard busy; retry or save PNG",
                )
            }
            .to_owned();
            self.say(msg);
        }
    }

    fn parameters(&mut self, import: bool) {
        let dialog = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        if import {
            if let Some(path) = dialog.pick_file() {
                let read = || -> std::io::Result<Design> {
                    if path.metadata()?.len() > 2_000_000 {
                        return Err(std::io::Error::other("Preset file too large"));
                    }
                    let value = serde_json::from_slice(&fs::read(path)?)?;
                    Design::import(pack(), value)
                };
                match read() {
                    Ok(d) => {
                        self.d = d;
                        self.list = List::Home;
                        self.tab = Tab::Styles;
                        let msg = self.tr("已导入参数", "Parameters imported").to_owned();
                        self.say(msg);
                    }
                    Err(_) => {
                        let msg = self
                            .tr(
                                "无法导入，请检查文件和参数格式",
                                "Failed to import; check file format",
                            )
                            .to_owned();
                        self.say(msg);
                    }
                }
            }
        } else if let Some(path) = dialog
            .set_file_name(self.tr("TocoReader-排版参数.json", "TocoReader-preset.json"))
            .save_file()
        {
            let data = serde_json::to_vec_pretty(&self.d).unwrap();
            let msg = if save_atomic(&path, |f| f.write_all(&data)).is_ok() {
                self.tr("排版参数已保存", "Parameters saved")
            } else {
                self.tr("无法保存参数", "Failed to save parameters")
            }
            .to_owned();
            self.say(msg);
        }
    }
}

impl TocoReaderApp {
    pub(super) fn open_card_studio(&mut self, draft: CardDraft) {
        self.studio.reset();
        self.card_export_modal = Some(draft);
    }

    pub(super) fn show_paper_studio(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let lang = self.lang();
        let Some(draft) = self.card_export_modal.as_ref() else {
            return;
        };
        if try_pack().is_none() {
            self.card_export_modal = None;
            self.show_toast(
                ctx,
                if lang == ResolvedLang::EnUs {
                    "Card studio assets (pack.bin) not found"
                } else {
                    "未找到摘录卡片素材包 (pack.bin)"
                },
            );
            return;
        }
        let e = self
            .studio
            .editor
            .get_or_insert_with(|| Box::new(Editor::new(ctx, draft, lang)));
        e.lang = lang;
        e.tick(ctx, &mut self.studio.shelf);
        e.ui(ctx, pal, &mut self.studio.shelf);
        if e.close || e.wall {
            let wall = e.wall;
            self.studio.reset();
            self.card_export_modal = None;
            if wall {
                let shelf = &mut self.studio.shelf;
                if shelf.section == Section::Notes {
                    shelf.section = Section::Cards;
                }
                shelf.invalidate();
                self.open_note_wall_tab();
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_reader_preview_export_and_style_boundaries() {
        let p = pack();
        let brand_png = crate::icons::build_monochrome_brand_png(64);
        let mut renderer = Renderer::new(
            p,
            include_bytes!("../../assets/fonts/NotoSansSC-Regular.otf"),
            &brand_png,
        )
        .unwrap();
        let draft = CardDraft::new(
            "TocoReader 2026 年".into(),
            "".into(),
            vec!["灵感".into()],
            "文集.PDF".into(),
            2,
            ResolvedLang::ZhCn,
        );
        let d = Editor::new(&egui::Context::default(), &draft, ResolvedLang::ZhCn).d;
        assert_eq!(
            (&*d.body, &*d.book, &*d.by, &*d.tags),
            ("TocoReader 2026 年", "文集", "第 3 页", "灵感")
        );
        assert_eq!(d.brand(), "TocoReader");
        let Done::Preview(_, page) =
            execute(&mut renderer, Work::Preview(0, Box::new(d.clone()))).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (page.bitmap.width, page.bitmap.height, page.count),
            (1200, 600, 1)
        );
        let path = std::env::temp_dir().join(format!("toco-preview-{}.png", std::process::id()));
        execute(&mut renderer, Work::Save(Box::new(d.clone()), path.clone())).unwrap();
        assert_eq!(
            crate::sys_integration::load_png_as_rgba(&path).unwrap().2,
            page.bitmap.rgba
        );
        fs::remove_file(path).unwrap();
        for style in [true, false] {
            let Done::Collected(item) =
                execute(&mut renderer, Work::Collect(Box::new(d.clone()), style)).unwrap()
            else {
                panic!()
            };
            assert_eq!(item["data"].get("body").is_none(), style);
            assert!(png(item["thumbnail"].as_str().unwrap(), 360 * 340).is_ok());
        }
    }
}
