//! Native, lazy card studio. All expensive raster work is isolated from the reader's UI thread.
use super::card_export_ui::CardExportModalState;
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
    design::{Design, Look, hex, load_picture},
    render::{Page, Renderer, save_atomic},
};
mod panel;
mod shelf;
use shelf::{Section, Shelf, tab_button};

fn pack() -> &'static Pack {
    static DATA: OnceLock<Pack> = OnceLock::new();
    DATA.get_or_init(|| {
        Pack::bundled(include_bytes!("../../assets/card-studio/pack.bin"))
            .expect("validated TocoReader card pack")
    })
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

fn content(state: &CardExportModalState) -> Value {
    let spec = &state.spec;
    let title = spec.doc_title.trim();
    let title = title
        .get(title.len().saturating_sub(4)..)
        .filter(|ext| ext.eq_ignore_ascii_case(".pdf"))
        .map_or(title, |_| &title[..title.len() - 4]);
    let page = spec.page_num.saturating_add(1);
    let mut value = json!({
        "body":spec.quote, "note":spec.note, "tags":first_chars(&spec.tags.join(" "), 100),
        "book":first_chars(title,96), "author":"",
        "by": if spec.lang == ResolvedLang::EnUs {format!("p. {page}")} else {format!("第 {page} 页")},
        "showBrand":spec.show_brand, "showQuote":spec.show_quote, "showNote":spec.show_note,
        "showSource":spec.show_source, "showTags":spec.show_tags, "watermark":""
    });
    if let Some(Value::Object(params)) = &state.saved {
        value.as_object_mut().unwrap().extend(params.clone());
    }
    value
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
    shelf: Shelf,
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
    Save,
    Settings,
    Fonts,
    Edges,
}
enum Work {
    Preview(u64, Box<Design>, usize),
    Thumb(String, Box<Look>),
    Save(Box<Design>, usize, PathBuf, bool),
    Collect(Box<Design>, bool),
}
enum Done {
    Preview(u64, Page),
    Thumb(String, Bitmap),
    Saved,
    Collected(Value),
    Error(String),
}
fn execute(r: &mut Renderer, job: Work) -> std::io::Result<Done> {
    let p = pack();
    match job {
        Work::Preview(id, d, page) => Ok(Done::Preview(id, r.render(p, &d, page, 3.)?)),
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
        Work::Save(d, page, path, zip) => {
            if zip {
                r.zip(p, &d, &path)?;
            } else {
                let data = r.render(p, &d, page, 3.)?.bitmap.png()?;
                save_atomic(&path, |file| file.write_all(&data))?;
            }
            Ok(Done::Saved)
        }
        Work::Collect(d, style) => {
            let mut sample = Design::sample(p);
            let (data, label) = if style {
                sample.look = d.look.clone();
                let l = p.layouts.iter().find(|v| v.id == d.look.frame).unwrap();
                let pal = p
                    .palettes
                    .iter()
                    .find(|v| Some(&v.id) == d.look.palette.as_ref())
                    .map_or("自定义", |v| v.name.as_str());
                (json!(d.look), format!("{} · {}", l.name, pal))
            } else {
                sample = *d;
                let line = [sample.quote(), sample.notes(), "摘录卡片"]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap();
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
            Ok(Done::Collected(
                json!({"label":label,"data":data,"kind":if style{"style"}else{"card"},"thumbnail":STANDARD.encode(bitmap.png()?)}),
            ))
        }
    }
}
fn worker(ctx: egui::Context) -> (mpsc::Sender<Work>, Receiver<Done>) {
    let (tx, tasks) = mpsc::channel();
    let (results, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut r = match Renderer::new(
            pack(),
            include_bytes!("../../assets/fonts/NotoSansSC-Regular.otf"),
            include_bytes!("../../assets/toco-color-128.png"),
        ) {
            Ok(r) => r,
            Err(e) => {
                let _ = results.send(Done::Error(e.to_string()));
                ctx.request_repaint();
                return;
            }
        };
        for job in tasks {
            let result = execute(&mut r, job).unwrap_or_else(|e| Done::Error(e.to_string()));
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
    brand: TextureHandle,
    dark: Option<bool>,
    d: Design,
    undo: Vec<Design>,
    last_edit: Instant,
    tab: Tab,
    list: List,
    filter: String,
    zoom: f32,
    expanded: bool,
    page: usize,
    pages: usize,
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
    wall: bool,
    close: bool,
    classic: bool,
    wrong: bool,
}
impl Editor {
    fn new(ctx: &egui::Context, state: &CardExportModalState) -> Self {
        let mut raw = json!(Design::sample(pack()));
        raw.as_object_mut()
            .unwrap()
            .extend(content(state).as_object().unwrap().clone());
        let d: Design = serde_json::from_value(raw).unwrap_or_else(|_| Design::sample(pack()));
        let (tx, rx) = worker(ctx.clone());
        let ico = crate::icons::build_app_window_icon();
        let brand = ctx.load_texture(
            "paper-toucan",
            ColorImage::from_rgba_unmultiplied(
                [ico.width as usize, ico.height as usize],
                &ico.rgba,
            ),
            TextureOptions::LINEAR,
        );
        Self {
            baseline: d.clone(),
            brand,
            dark: None,
            d,
            tab: Tab::Styles,
            list: List::Home,
            filter: String::new(),
            zoom: 1.,
            expanded: false,
            page: 0,
            pages: 1,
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
            wall: false,
            close: false,
            classic: false,
            wrong: false,
        }
    }
    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now() + Duration::from_secs(3)));
    }
    fn tick(&mut self, ctx: &egui::Context, shelf: &mut Shelf) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Done::Error(e) => {
                    self.saving = false;
                    self.busy = false;
                    self.thumb_busy = false;
                    self.wrong = true;
                    self.say(format!("操作未完成 · {e}"))
                }
                Done::Saved => {
                    self.saving = false;
                    self.say("已保存");
                }
                Done::Collected(item) => {
                    self.saving = false;
                    match shelf.save(item) {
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
                        self.pages = rendered.count;
                        self.page = self.page.min(self.pages - 1);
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
                    .send(Work::Preview(self.id, Box::new(self.d.clone()), self.page))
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
        if self.expanded {
            self.expanded = false
        } else if self.list != List::Home {
            self.list = List::Home;
            self.filter.clear();
        } else if self.saving {
            self.say("请等待保存完成")
        } else {
            self.close = true;
        }
    }
    fn save(&mut self, zip: bool) {
        if self.saving {
            return;
        }
        let (ext, name) = if zip {
            ("zip", "TocoReader-全部摘录.zip".into())
        } else {
            ("png", format!("TocoReader-摘录-{}.png", self.page + 1))
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter(ext.to_uppercase(), &[ext])
            .save_file()
        {
            self.saving = self
                .tx
                .send(Work::Save(Box::new(self.d.clone()), self.page, path, zip))
                .is_ok();
        }
    }
    fn copy(&mut self) {
        if self.drawn != self.id {
            self.say("请等待预览更新");
            return;
        }
        if let Some((_, b)) = &self.preview {
            if copy_rgba_to_clipboard(b.width as usize, b.height as usize, &b.rgba).is_ok() {
                self.say("图片已复制");
            } else {
                self.say("剪贴板正忙，请重试或保存 PNG");
            }
        }
    }
    fn parameters(&mut self, import: bool) {
        let dialog = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        if import {
            if let Some(path) = dialog.pick_file() {
                let read = || -> std::io::Result<Design> {
                    if path.metadata()?.len() > 2_000_000 {
                        return Err(std::io::Error::other("参数文件过大"));
                    }
                    let value = serde_json::from_slice(&fs::read(path)?)?;
                    Design::import(pack(), value)
                };
                match read() {
                    Ok(d) => {
                        self.d = d;
                        self.list = List::Home;
                        self.tab = Tab::Styles;
                        self.say("已导入参数")
                    }
                    Err(_) => self.say("无法导入，请检查文件和参数格式"),
                }
            }
        } else if let Some(path) = dialog.set_file_name("TocoReader-排版参数.json").save_file()
        {
            let data = serde_json::to_vec_pretty(&self.d).unwrap();
            self.say(if save_atomic(&path, |f| f.write_all(&data)).is_ok() {
                "排版参数已保存"
            } else {
                "无法保存参数"
            })
        }
    }
}
impl TocoReaderApp {
    pub(super) fn show_paper_studio(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(state) = self.card_export_modal.as_mut() else {
            return;
        };
        let e = self
            .studio
            .editor
            .get_or_insert_with(|| Box::new(Editor::new(ctx, state)));
        e.tick(ctx, &mut self.studio.shelf);
        e.ui(ctx, pal, &mut self.studio.shelf);
        if e.classic {
            state.classic = true;
            let spec = &mut state.spec;
            spec.quote = e.d.body.clone();
            spec.note = e.d.note.clone();
            spec.tags = e.d.tags.split_whitespace().map(String::from).collect();
            spec.show_quote = e.d.show_quote;
            spec.show_brand = e.d.show_brand;
            spec.show_note = e.d.show_note;
            spec.show_tags = e.d.show_tags;
            spec.show_source = e.d.show_source;
            spec.doc_title = e.d.book.clone();
            self.studio.reset();
        } else if e.close || e.wall {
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
        let mut renderer = Renderer::new(
            p,
            include_bytes!("../../assets/fonts/NotoSansSC-Regular.otf"),
            include_bytes!("../../assets/toco-color-128.png"),
        )
        .unwrap();
        let state = CardExportModalState::new(crate::card_export::ExcerptCardSpec::with_defaults(
            "TocoReader 2026 年".into(),
            "".into(),
            vec!["灵感".into()],
            "文集.PDF".into(),
            2,
            AnnoColor::Sky,
            AppSettings::default().margin_note_style,
            false,
            ResolvedLang::ZhCn,
        ));
        let d = Editor::new(&egui::Context::default(), &state).d;
        assert_eq!(
            (&*d.body, &*d.book, &*d.by, &*d.tags),
            ("TocoReader 2026 年", "文集", "第 3 页", "灵感")
        );
        assert_eq!(d.brand(), "TocoReader");
        let Done::Preview(_, page) =
            execute(&mut renderer, Work::Preview(0, Box::new(d.clone()), 0)).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (page.bitmap.width, page.bitmap.height, page.count),
            (1200, 600, 1)
        );
        let path = std::env::temp_dir().join(format!("toco-preview-{}.png", std::process::id()));
        execute(
            &mut renderer,
            Work::Save(Box::new(d.clone()), 0, path.clone(), false),
        )
        .unwrap();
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
