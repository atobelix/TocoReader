//! One local file per snapshot; thumbnails are decoded only for visible rows.
use super::*;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Section {
    #[default]
    Notes,
    Cards,
    Styles,
}

#[derive(Serialize, Deserialize)]
struct Item {
    kind: String,
    label: String,
    thumbnail: String,
    data: Value,
}
impl Item {
    fn validate(&mut self) -> Result<Section, &'static str> {
        let invalid = "收藏数据不完整";
        let obj = self.data.as_object_mut().ok_or(invalid)?;
        if self.label.len() > 512
            || self.thumbnail.len() > 750_000
            || !["frame", "paper", "art"]
                .iter()
                .all(|k| obj.get(*k).is_some_and(Value::is_string))
        {
            return Err(invalid);
        }
        match self.kind.as_str() {
            "card" if obj.get("body").is_some_and(Value::is_string) => Ok(Section::Cards),
            "style" => {
                // Keep visual parameters only, even for a style from an older editor.
                obj.retain(|k, _| {
                    matches!(
                        k.as_str(),
                        "style"
                            | "pinArt"
                            | "frame"
                            | "art"
                            | "palette"
                            | "colors"
                            | "paper"
                            | "edge"
                            | "spot"
                            | "seed"
                            | "size"
                            | "ornament"
                            | "wear"
                            | "grain"
                            | "fibers"
                            | "vertical"
                            | "face"
                    )
                });
                Ok(Section::Styles)
            }
            _ => Err(invalid),
        }
    }
}

const LIMIT: u64 = 3 * 1024 * 1024;
fn folder() -> PathBuf {
    crate::paths::data_dir().join("cards")
}

fn read(path: &Path) -> Option<Item> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let mut item: Item = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    item.validate().ok()?;
    Some(item)
}

fn entries(dir: &Path, section: Section) -> Vec<PathBuf> {
    let suffix = if section == Section::Styles {
        ".style.json"
    } else {
        ".card.json"
    };
    let mut files = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(suffix)?;
            (id.starts_with("toco-")
                && id[5..].chars().all(|c| c.is_ascii_digit() || c == '-')
                && e.file_type().ok()?.is_file())
            .then(|| e.path())
        })
        .collect::<Vec<_>>();
    files.sort_unstable_by(|a, b| b.cmp(a));
    files
}

fn persist(dir: &Path, item: &mut Item) -> Result<Section, &'static str> {
    let section = item.validate()?;
    png(&item.thumbnail, 360 * 340)?;
    let fail = "无法保存收藏，请检查本地存储空间";
    let data = serde_json::to_vec(item).map_err(|_| fail)?;
    if data.len() as u64 > LIMIT {
        return Err("收藏文件过大");
    }
    fs::create_dir_all(dir).map_err(|_| fail)?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let stem = format!("toco-{stamp:020}-{}", std::process::id());
    let path = dir.join(format!("{stem}.{}.json", item.kind));
    let temp = dir.join(format!("{stem}.tmp"));
    let mut file = fs::File::create_new(&temp).map_err(|_| fail)?;
    let result = file.write_all(&data).and_then(|_| file.sync_all());
    drop(file);
    if result.and_then(|_| fs::rename(&temp, &path)).is_err() {
        let _ = fs::remove_file(temp);
        return Err(fail);
    }
    Ok(section)
}

#[derive(Default)]
pub(in crate::app) struct Shelf {
    pub section: Section,
    loaded: Option<Section>,
    files: Vec<PathBuf>,
    preview: HashMap<PathBuf, Option<(String, TextureHandle)>>,
    confirming: Option<PathBuf>,
}

impl Shelf {
    pub fn invalidate(&mut self) {
        self.loaded = None;
        self.confirming = None;
        self.preview.clear();
    }
    pub fn save(&mut self, value: Value, is_en: bool) -> Result<&'static str, &'static str> {
        let mut item: Item =
            serde_json::from_value(value).map_err(|_| if is_en { "Invalid item" } else { "无效的收藏" })?;
        self.section = persist(&folder(), &mut item)?;
        self.invalidate();
        Ok(if self.section == Section::Cards {
            if is_en { "Card saved" } else { "卡片已收藏" }
        } else if is_en {
            "Style saved"
        } else {
            "样式已收藏"
        })
    }
    pub(super) fn styles(&self) -> Vec<(String, Look)> {
        let Some(p) = try_pack() else {
            return Vec::new();
        };
        entries(&folder(), Section::Styles)
            .iter()
            .filter_map(|path| {
                let item = read(path)?;
                if item.kind != "style" {
                    return None;
                }
                let mut raw = item.data;
                raw["body"] = json!("");
                Some((item.label, Design::import(p, raw).ok()?.look))
            })
            .collect()
    }
}

pub(super) fn tab_button(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    selected: bool,
) -> egui::Response {
    let text = ui.painter().layout_no_wrap(
        label.into(),
        caption(),
        if selected {
            pal.ink_primary
        } else {
            pal.ink_secondary
        },
    );
    let (rect, r) = ui.allocate_exact_size(Vec2::new(text.size().x + 20., 28.), Sense::click());
    if selected || r.hovered() {
        ui.painter().rect_filled(
            rect,
            CONTROL_RADIUS,
            if selected {
                pal.active_gray
            } else {
                pal.hover_gray
            },
        );
    }
    ui.painter()
        .galley(rect.center() - text.size() * 0.5, text, pal.ink_primary);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

fn thumb(ctx: &egui::Context, path: &Path) -> Option<(String, TextureHandle)> {
    let item = read(path)?;
    let (w, h, rgba) = png(&item.thumbnail, 360 * 340).ok()?;
    let image = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    let tex = ctx.load_texture("card-snapshot", image, TextureOptions::LINEAR);
    Some((item.label, tex))
}

impl TocoReaderApp {
    /// Renders the left-aligned section tabs (`全部便签` / `收藏卡片` / `收藏样式` + `＋ 制作卡片`).
    /// Caller may place search/filter controls on the exact same horizontal row!
    pub(in crate::app) fn show_card_shelf_tabs(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
    ) -> bool {
        let en = self.lang() == ResolvedLang::EnUs;
        let shelf = &mut self.studio.shelf;
        ui.spacing_mut().item_spacing.x = 3.;
        let items = [
            (Section::Notes, if en { "Notes" } else { "全部便签" }),
            (Section::Cards, if en { "Cards" } else { "收藏卡片" }),
            (Section::Styles, if en { "Styles" } else { "收藏样式" }),
        ];
        // Pre-measure section rects so a single restrained sliding pill glides smoothly between tabs
        let row_origin = ui.cursor().min;
        let mut rects = [Rect::NOTHING; 3];
        let mut resps = Vec::with_capacity(3);
        let mut active_idx = 0usize;
        for (i, &(section, label)) in items.iter().enumerate() {
            let tw = ui
                .painter()
                .layout_no_wrap(label.into(), caption(), pal.ink_primary)
                .size()
                .x;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 20., 28.), Sense::click());
            rects[i] = rect;
            if section == shelf.section {
                active_idx = i;
            }
            resps.push(resp);
        }
        let dur = motion_duration(ui.ctx(), 0.14);
        let target_r = rects[active_idx];
        let anim_x = ui.ctx().animate_value_with_time(
            Id::new("shelf_tab_pill_x"),
            target_r.left() - row_origin.x,
            dur,
        );
        let anim_w = ui.ctx().animate_value_with_time(
            Id::new("shelf_tab_pill_w"),
            target_r.width(),
            dur,
        );
        let pill_r = Rect::from_min_size(
            Pos2::new(row_origin.x + anim_x, target_r.top()),
            Vec2::new(anim_w, target_r.height()),
        );
        ui.painter().rect_filled(pill_r, CONTROL_RADIUS, pal.active_gray);
        for (i, ((section, label), resp)) in items.into_iter().zip(resps.into_iter()).enumerate() {
            let rect = rects[i];
            let selected = section == shelf.section;
            let hov = ui.ctx().animate_bool_with_time(
                Id::new(("shelf_tab_hov", i)),
                resp.hovered() && !selected,
                motion_duration(ui.ctx(), 0.10),
            );
            if !selected && hov > 0.01 {
                ui.painter().rect_filled(
                    rect,
                    CONTROL_RADIUS,
                    with_alpha_factor(pal.hover_gray, hov),
                );
            }
            let ink = if selected {
                pal.ink_primary
            } else {
                lerp_color(pal.ink_secondary, pal.ink_primary, hov * 0.7)
            };
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                caption(),
                ink,
            );
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                shelf.section = section;
                shelf.invalidate();
            }
        }
        ui.add_space(6.);
        let new_lbl = if en { "+ New card" } else { "＋ 制作卡片" };
        let new_tw = ui
            .painter()
            .layout_no_wrap(new_lbl.to_owned(), caption(), pal.on_accent)
            .size()
            .x;
        let (new_r, new_resp) =
            ui.allocate_exact_size(Vec2::new((new_tw + 24.).ceil(), 28.), Sense::click());
        let new_bg = if new_resp.is_pointer_button_down_on() {
            with_alpha_factor(pal.brand_accent, 0.85)
        } else if new_resp.hovered() {
            with_alpha_factor(pal.brand_accent, 0.92)
        } else {
            pal.brand_accent
        };
        ui.painter().rect_filled(new_r, 14., new_bg);
        ui.painter().text(
            new_r.center(),
            Align2::CENTER_CENTER,
            new_lbl,
            caption(),
            pal.on_accent,
        );
        if new_resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.new_paper_card();
            return true;
        }
        false
    }

    pub(in crate::app) fn show_card_shelf_body(&mut self, ui: &mut Ui, pal: &ThemePalette) -> bool {
        let en = self.lang() == ResolvedLang::EnUs;
        let shelf = &mut self.studio.shelf;
        let section = shelf.section;
        if section == Section::Notes {
            return false;
        }
        if shelf.loaded != Some(section) {
            shelf.files = entries(&folder(), section);
            shelf.loaded = Some(section);
        }
        let styles = section == Section::Styles;
        if shelf.files.is_empty() {
            ui.add_space((ui.available_height() * 0.32).max(12.));
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(match (styles, en) {
                        (true, false) => "还没有收藏样式",
                        (false, false) => "还没有收藏卡片",
                        (true, true) => "No saved styles",
                        _ => "No saved cards",
                    })
                    .font(body())
                    .color(pal.ink_muted),
                );
            });
            return true;
        }
        let mut open = None;
        let mut remove = None;
        let cols = (((ui.available_width() - 14.) / 248.).floor() as usize).clamp(1, 6);
        let h = 237.;
        let mut visible = HashSet::new();
        ScrollArea::vertical()
            .id_salt(("card-shelf", styles))
            .auto_shrink([false, false])
            .show_rows(ui, h, shelf.files.len().div_ceil(cols), |ui, rows| {
                let w = (ui.available_width() - 12. * (cols - 1) as f32) / cols as f32;
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.;
                        for path in shelf.files.iter().skip(row * cols).take(cols) {
                            visible.insert(path.to_owned());
                            let preview = shelf
                                .preview
                                .entry(path.clone())
                                .or_insert_with(|| thumb(ui.ctx(), path));
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                            let stage = Rect::from_min_size(rect.min, Vec2::new(w, h - 40.));
                            let id = Id::new(("card-thumb", path));
                            let click = ui
                                .interact(stage, id, Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let p = ui.painter();
                            p.rect_filled(
                                rect,
                                POPOVER_ITEM_RADIUS,
                                if click.hovered() {
                                    pal.hover_gray
                                } else {
                                    pal.bg_subtle
                                },
                            );
                            let label = if let Some((label, tex)) = preview {
                                let dim = tex.size_vec2();
                                let scale = ((w - 30.) / dim.x).min((stage.height() - 24.) / dim.y);
                                let target = Rect::from_center_size(stage.center(), dim * scale);
                                p.image(
                                    tex.id(),
                                    target,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                                    Color32::WHITE,
                                );
                                if click.clicked() {
                                    open = Some(path.clone());
                                }
                                label.as_str()
                            } else if en {
                                "Unavailable"
                            } else {
                                "无法读取这份收藏"
                            };
                            let y = rect.bottom() - 20.;
                            let confirm = shelf.confirming.as_ref() == Some(path);
                            let action = if confirm {
                                if en { "Confirm" } else { "确认移除" }
                            } else if en {
                                "Remove"
                            } else {
                                "移除"
                            };
                            let btn = Rect::from_center_size(
                                Pos2::new(rect.right() - 43., y),
                                Vec2::new(74., 27.),
                            );
                            let del = ui
                                .interact(btn, id.with("remove"), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if del.clicked() {
                                if confirm {
                                    remove = Some(path.clone());
                                } else {
                                    shelf.confirming = Some(path.clone());
                                }
                            } else if confirm && del.clicked_elsewhere() {
                                shelf.confirming = None;
                            }
                            let label = truncate_to_width(p, label, &caption(), (w - 97.).max(24.));
                            p.text(
                                Pos2::new(rect.left() + 14., y),
                                Align2::LEFT_CENTER,
                                label,
                                caption(),
                                pal.ink_primary,
                            );
                            p.text(
                                btn.center(),
                                Align2::CENTER_CENTER,
                                action,
                                caption(),
                                if confirm || del.hovered() {
                                    pal.accent_ink
                                } else {
                                    pal.ink_muted
                                },
                            );
                        }
                    });
                }
            });
        shelf.preview.retain(|p, _| visible.contains(p));
        if let Some(path) = remove {
            if fs::remove_file(path).is_err() {
                self.pending_toast = Some(
                    if en {
                        "Unable to remove item"
                    } else {
                        "未能移除该收藏"
                    }
                    .into(),
                );
            }
            shelf.invalidate();
            ui.ctx().request_repaint();
        }
        if let Some(path) = open
            && let Some(item) = read(&path)
        {
            let mut validation = item.data.clone();
            if styles {
                validation["body"] = json!("");
            }
            let Some(p) = try_pack() else {
                self.pending_toast = Some(
                    if en {
                        "Card studio assets (pack.bin) not found"
                    } else {
                        "未找到摘录卡片素材包 (pack.bin)"
                    }
                    .into(),
                );
                return true;
            };
            if Design::import(p, validation).is_err() {
                self.pending_toast = Some(
                    if en {
                        "Invalid saved card"
                    } else {
                        "这份收藏的数据不完整"
                    }
                    .into(),
                );
                return true;
            }
            self.new_paper_card();
            if let Some(draft) = &mut self.card_export_modal {
                let mut data = item.data;
                if styles {
                    data["author"] = json!("王维");
                    data["by"] = json!("");
                } else {
                    let text = |key: &str| data[key].as_str().unwrap_or("").to_owned();
                    draft.quote = text("body");
                    draft.note = text("note");
                    draft.tags = text("tags").split_whitespace().map(String::from).collect();
                    draft.doc_title = text("book");
                    draft.show_brand = data["showBrand"].as_bool().unwrap_or(true);
                    draft.show_source = data["showSource"].as_bool().unwrap_or(true);
                    draft.show_tags = data["showTags"].as_bool().unwrap_or(true);
                    draft.show_note = data["showNote"].as_bool().unwrap_or(true);
                    draft.show_quote = data["showQuote"].as_bool().unwrap_or(true);
                }
                draft.saved = Some(data);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(kind: &str) -> Item {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[32, 3, 8, 255])
                .unwrap();
        }
        Item {
            kind: kind.into(),
            label: "样例".into(),
            thumbnail: STANDARD.encode(bytes),
            data: json!({"body":"摘录","author":"作者","tags":"私密","note":"笔记","logo":"私有图片",
              "frame":"coast","paper":"rough","art":"none","vertical":true,"showBrand":false}),
        }
    }
    #[test]
    fn card_round_trip_and_style_privacy() {
        let dir = crate::paths::data_dir().join("round-trip");
        let mut card = example("card");
        let mut style = example("style");
        assert_eq!(persist(&dir, &mut card), Ok(Section::Cards));
        assert_eq!(persist(&dir, &mut style), Ok(Section::Styles));
        let a = entries(&dir, Section::Cards);
        let b = entries(&dir, Section::Styles);
        assert_eq!((a.len(), b.len()), (1, 1));
        assert_eq!(read(&a[0]).unwrap().data, card.data);
        assert_eq!(
            read(&b[0]).unwrap().data,
            json!({"frame":"coast","paper":"rough","art":"none","vertical":true})
        );
        let mut bad = example("card");
        bad.thumbnail = "invalid".into();
        assert!(persist(&dir, &mut bad).is_err());
        assert!(persist(&dir, &mut example("../outside")).is_err());
        fs::write(dir.join("unrelated.card.json"), "{}").unwrap();
        assert_eq!(entries(&dir, Section::Cards).len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
