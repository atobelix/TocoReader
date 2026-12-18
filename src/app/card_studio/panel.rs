//! Paper studio controls. Surfaces, spacing and one small check mark communicate selection.
use super::*;

fn icon(ui: &mut Ui, p: &ThemePalette, i: Icon, label: &str) -> bool {
    icon_button_sized(ui, p, i, Vec2::splat(28.), 15., false, true, label).clicked()
}
fn small(ui: &mut Ui, p: &ThemePalette, text: &str) {
    ui.label(RichText::new(text).font(caption()).color(p.ink_secondary));
}
fn button(ui: &mut Ui, p: &ThemePalette, text: &str, w: f32, primary: bool) -> bool {
    let (r, a) = ui.allocate_exact_size(Vec2::new(w, 36.), Sense::click());
    let bg = if primary {
        p.brand_accent
    } else {
        p.bg_settings_control
    };
    let fg = if primary { p.on_accent } else { p.ink_primary };
    let radius = 18.; // Full concentric capsule pill
    ui.painter().rect_filled(
        r,
        radius,
        if a.hovered() {
            lerp_color(bg, fg, 0.08)
        } else {
            bg
        },
    );
    if !primary {
        ui.painter().rect_stroke(
            r,
            radius,
            Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_strong),
            StrokeKind::Inside,
        );
    }
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, body(), fg);
    a.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn row(ui: &mut Ui, p: &ThemePalette, label: &str, value: &str) -> bool {
    let (r, a) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.), Sense::click());
    if a.hovered() {
        ui.painter().rect_filled(r, CONTROL_RADIUS, p.hover_gray);
    }
    let y = r.center().y;
    ui.painter().text(
        Pos2::new(r.left() + 6., y),
        Align2::LEFT_CENTER,
        label,
        body(),
        p.ink_primary,
    );
    ui.painter().text(
        Pos2::new(r.right() - 26., y),
        Align2::RIGHT_CENTER,
        value,
        caption(),
        p.ink_muted,
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(r.right() - 11., y), Vec2::splat(12.)),
        Icon::ChevronRight,
        p.ink_muted,
    );
    a.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn image(ui: &Ui, tex: &TextureHandle, rect: Rect, rounded: bool) {
    let t = tex.size_vec2();
    let size = t * (rect.width() / t.x).min(rect.height() / t.y);
    let r = Rect::from_center_size(rect.center(), size);
    let mut img = egui::Image::new(tex).fit_to_exact_size(size);
    if rounded {
        img = img.corner_radius(7.);
    }
    img.paint_at(ui, r);
}
fn child(ui: &mut Ui, r: Rect) -> Ui {
    let mut n = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    n.set_clip_rect(r.intersect(ui.clip_rect()));
    n
}
fn field(ui: &mut Ui, p: &ThemePalette, label: &str, s: &mut String, limit: usize, lines: usize) {
    small(ui, p, label);
    let edit = if lines > 1 {
        TextEdit::multiline(s)
    } else {
        TextEdit::singleline(s)
    };
    ui.add(
        edit.id_salt(label)
            .desired_width(ui.available_width())
            .desired_rows(lines)
            .char_limit(limit)
            .font(body())
            .text_color(p.ink_primary)
            .frame(
                Frame::NONE
                    .fill(p.bg_input)
                    .inner_margin(Margin::symmetric(10, 7))
                    .corner_radius(9.),
            ),
    );
}
fn toggle(ui: &mut Ui, p: &ThemePalette, label: &str, on: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 25.), Sense::click());
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *on = !*on;
    }
    ui.painter().text(
        r.left_center() + Vec2::new(5., 0.),
        Align2::LEFT_CENTER,
        label,
        body(),
        p.ink_primary,
    );
    let t = r.right_center() - Vec2::new(21., 0.);
    ui.painter().rect_filled(
        Rect::from_center_size(t, Vec2::new(31., 18.)),
        9.,
        if *on { p.brand_accent } else { p.bg_switch_off },
    );
    ui.painter().circle_filled(
        t + Vec2::new(if *on { 6.5 } else { -6.5 }, 0.),
        6.5,
        Color32::WHITE,
    );
}
fn slider(ui: &mut Ui, p: &ThemePalette, name: &str, v: &mut u16, min: u16, max: u16) {
    ui.horizontal(|ui| {
        small(ui, p, name);
        let (r, resp) = ui.allocate_exact_size(
            Vec2::new((ui.available_width() - 50.).max(80.), 23.),
            Sense::click_and_drag(),
        );
        if let Some(pos) = resp.interact_pointer_pos() {
            *v = (min as f32 + (max - min) as f32 * ((pos.x - r.left()) / r.width()).clamp(0., 1.))
                .round() as u16
        }
        let y = r.center().y;
        let at = r.left() + r.width() * v.saturating_sub(min) as f32 / (max - min) as f32;
        ui.painter().line_segment(
            [r.left_center(), r.right_center()],
            Stroke::new(3., p.active_gray),
        );
        ui.painter().line_segment(
            [r.left_center(), Pos2::new(at, y)],
            Stroke::new(3., p.accent_ink),
        );
        ui.painter()
            .circle_filled(Pos2::new(at, y), 5., p.accent_ink);
        small(ui, p, &format!("{v}%"));
    });
}
impl Editor {
    pub(super) fn ui(&mut self, ctx: &egui::Context, theme: &ThemePalette, shelf: &mut Shelf) {
        let theme = match self.dark {
            Some(dark) => ThemePalette::for_theme(if dark {
                AppTheme::Dark
            } else {
                AppTheme::Light
            }),
            None => *theme,
        };
        let p = &theme;
        let screen = ctx.content_rect().size();
        let outer = if self.expanded {
            screen - Vec2::splat(18.)
        } else {
            (screen - Vec2::splat(32.)).min(Vec2::new(1056., 686.))
        };
        let pad = if outer.x < 850. { 14. } else { 21. };
        let dim = outer - Vec2::splat(pad * 2.);
        let mut undo = false;
        let oldpage = self.page;
        let response = egui::Modal::new(Id::new("paper-studio"))
            .backdrop_color(p.modal_backdrop)
            .frame(
                Frame::NONE
                    .fill(p.bg_popover)
                    .corner_radius(24.)
                    .shadow(p.popover_shadow)
                    .inner_margin(Margin::same(pad as i8)),
            )
            .show(ctx, |ui| {
                ui.set_min_size(dim);
                ui.set_max_size(dim);
                ui.style_mut().visuals.selection.bg_fill = p.selection_fill;
                ui.style_mut().visuals.override_text_color = Some(p.ink_primary);
                ui.spacing_mut().item_spacing = Vec2::new(6., 6.);
                let is_en = self.is_en();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.), Sense::hover());
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(r.center(), Vec2::splat(20.)),
                        Icon::BrandMark,
                        p.ink_primary,
                    );
                    ui.label(
                        RichText::new(if is_en { "Export Excerpt Card" } else { "导出摘录卡片" })
                            .font(heading(17.))
                            .color(p.ink_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon(
                            ui,
                            p,
                            if self.expanded {
                                Icon::ExitFullscreen
                            } else {
                                Icon::Close
                            },
                            if self.expanded {
                                if is_en { "Exit full preview" } else { "退出大图" }
                            } else if is_en {
                                "Close"
                            } else {
                                "关闭"
                            },
                        ) {
                            if self.expanded {
                                self.expanded = false
                            } else if !self.saving {
                                self.close = true
                            }
                        }
                        if icon(
                            ui,
                            p,
                            if p.dark { Icon::Sun } else { Icon::Moon },
                            if is_en { "Toggle editor theme" } else { "切换编辑器明暗" },
                        ) {
                            self.dark = Some(!p.dark)
                        }
                        if !self.expanded {
                            if icon(
                                ui,
                                p,
                                Icon::Bookmark,
                                if is_en { "Save card or style" } else { "收藏卡片或样式" },
                            ) {
                                self.list = if self.list == List::Save {
                                    List::Home
                                } else {
                                    List::Save
                                };
                            }
                            if icon(
                                ui,
                                p,
                                Icon::RotateCcw,
                                if is_en { "Reset style (keep text)" } else { "恢复默认样式，保留文字" },
                            ) {
                                self.d.look = Design::sample(pack()).look;
                                let msg = self.tr("已恢复默认样式", "Style reset to default").to_owned();
                                self.say(msg);
                            }
                            if icon_button_sized(
                                ui,
                                p,
                                Icon::Undo,
                                Vec2::splat(28.),
                                15.,
                                false,
                                !self.undo.is_empty(),
                                if is_en { "Undo" } else { "撤销" },
                            )
                            .clicked()
                            {
                                undo = true;
                            }
                        }
                    });
                });
                ui.add_space(if dim.y > 500. { 8. } else { 3. });
                let rect = ui.available_rect_before_wrap();
                let right_w = (rect.width() * 0.36).clamp(296., 354.);
                let mut stage = rect;
                if !self.expanded {
                    let right =
                        Rect::from_min_max(Pos2::new(rect.right() - right_w, rect.top()), rect.max);
                    stage.max.x = right.min.x - pad;
                    self.inspector(&mut child(ui, right), p, shelf);
                }
                self.preview_panel(&mut child(ui, stage), p);
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.back();
        } else if response.backdrop_response.clicked() && self.expanded {
            self.expanded = false;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.save(false)
        }
        if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Z))
        {
            undo = true;
        }
        if undo && let Some(prev) = self.undo.pop() {
            self.d = prev;
        }
        if self.d != self.baseline {
            // Allocation-free on idle frames, including documents containing large inline avatars.
            let before = std::mem::replace(&mut self.baseline, self.d.clone());
            let now = Instant::now();
            let group = ctx.input(|i| i.pointer.primary_down()) || ctx.egui_wants_keyboard_input();
            if !undo
                && (self.undo.is_empty()
                    || !group
                    || now.duration_since(self.last_edit) > Duration::from_millis(450))
            {
                if self.undo.len() >= 24 {
                    self.undo.remove(0);
                }
                self.undo.push(before);
            }
            self.last_edit = now;
            self.page = 0;
            self.changed(ctx);
        } else if oldpage != self.page {
            self.changed(ctx)
        }
    }
    fn preview_panel(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let rect = ui.available_rect_before_wrap();
        let stage = Rect::from_min_max(rect.min, rect.max - Vec2::new(0., 36.));
        ui.painter().rect_filled(stage, 15., p.bg_canvas);
        let top = Rect::from_min_size(
            stage.min + Vec2::splat(10.),
            Vec2::new(stage.width() - 20., 30.),
        );
        child(ui, top).horizontal(|ui| {
            for (v, s) in [(false, "横版"), (true, "竖版")] {
                if tab_button(ui, p, s, self.d.look.vertical == v).clicked() {
                    self.d.look.vertical = v;
                    self.zoom = 1.;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(
                    ui,
                    p,
                    if self.expanded {
                        Icon::ExitFullscreen
                    } else {
                        Icon::Fullscreen
                    },
                    "放大查看",
                ) {
                    self.expanded = !self.expanded;
                }
            });
        });
        let issues = self.d.look.issues();
        let warning = !issues.is_empty() && self.ignored.as_ref() != Some(&self.d.look.colors);
        let space = Rect::from_min_max(
            stage.min + Vec2::new(23., 47.),
            stage.max - Vec2::new(23., if warning { 54. } else { 33. }),
        );
        if let Some((tex, _)) = &self.preview {
            let t = tex.size_vec2();
            let fit = (space.width() / t.x).min(space.height() / t.y);
            let size = t * fit * self.zoom;
            let mut view = child(ui, space);
            if self.zoom <= 1. {
                let r = Rect::from_center_size(space.center(), size);
                let shadow = egui::epaint::Shadow {
                    offset: [0, 5],
                    blur: 19,
                    spread: 0,
                    color: Color32::from_black_alpha(if p.dark { 65 } else { 26 }),
                };
                view.painter().add(shadow.as_shape(r, CornerRadius::ZERO));
                image(&view, tex, r, false);
                if view
                    .interact(r, Id::new("paper-detail"), Sense::click())
                    .on_hover_cursor(CursorIcon::ZoomIn)
                    .clicked()
                {
                    self.expanded = !self.expanded;
                }
            } else {
                ScrollArea::both()
                    .id_salt("paper-zoom")
                    .show(&mut view, |ui| {
                        let (r, _) = ui.allocate_exact_size(size.max(space.size()), Sense::hover());
                        image(ui, tex, Rect::from_center_size(r.center(), size), false);
                    });
            }
        } else {
            ui.painter().text(
                space.center(),
                Align2::CENTER_CENTER,
                "正在准备纸张…",
                body(),
                p.ink_muted,
            );
        }
        if warning {
            let (i, r, _) = issues[0];
            let bar = Rect::from_center_size(
                stage.center_bottom() - Vec2::new(0., 26.),
                Vec2::new((stage.width() - 16.).min(305.), 34.),
            );
            ui.painter().rect_filled(bar, 14., p.bg_popover);
            child(ui, bar.shrink2(Vec2::new(8., 2.))).horizontal_centered(|ui| {
                small(
                    ui,
                    p,
                    &format!("{}对比偏低  {r:.2}∶1", ["纸张", "文字", "墨色", "点色"][i]),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, p, Icon::Close, "这组颜色不再提醒") {
                        self.ignored = Some(self.d.look.colors.clone());
                    }
                    if tab_button(ui, p, "一键调整", false).clicked() {
                        self.d.look.fix();
                        self.say("已调整墨色，可撤销");
                    }
                });
            });
        }
        let bottom = Rect::from_min_size(
            rect.left_bottom() - Vec2::new(0., 30.),
            Vec2::new(rect.width(), 30.),
        );
        child(ui, bottom).horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if let Some((_, b)) = &self.preview {
                small(ui, p, &format!("{} × {} px", b.width, b.height));
            }
            if self.pages > 1 {
                if icon(ui, p, Icon::Prev, "上一页") {
                    self.page = self.page.saturating_sub(1);
                }
                small(ui, p, &format!("{}/{}", self.page + 1, self.pages));
                if icon(ui, p, Icon::Next, "下一页") {
                    self.page = (self.page + 1).min(self.pages - 1);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, p, Icon::ZoomIn, "放大") {
                    self.zoom = (self.zoom + 0.25).min(4.);
                }
                if tab_button(ui, p, &format!("{:.0}%", self.zoom * 100.), false).clicked() {
                    self.zoom = 1.;
                }
                if icon(ui, p, Icon::ZoomOut, "缩小") {
                    self.zoom = (self.zoom - 0.25).max(0.5);
                }
            });
        });
        if let Some((s, until)) = &self.notice
            && *until > Instant::now()
        {
            ui.ctx()
                .request_repaint_after(until.saturating_duration_since(Instant::now()));
            let txt = truncate_to_width(ui.painter(), s, &caption(), stage.width() - 42.);
            let gal = ui.painter().layout_no_wrap(txt, caption(), p.bg_popover);
            let r = Rect::from_center_size(
                stage.center_top() + Vec2::new(0., 66.),
                gal.size() + Vec2::new(28., 16.),
            );
            ui.painter().rect_filled(r, 16., p.ink_primary);
            ui.painter()
                .galley(r.center() - gal.size() * 0.5, gal, p.bg_popover);
        }
    }
    fn inspector(&mut self, ui: &mut Ui, p: &ThemePalette, shelf: &mut Shelf) {
        let is_en = self.is_en();
        let all = ui.available_rect_before_wrap();
        let tab_width = (all.width() - 12.) * 0.25;
        ui.spacing_mut().item_spacing = Vec2::new(4., 6.);
        // Stroked top navigation tabs with crisp bottom accent bar under active tab label
        let nav_bar = ui.horizontal(|ui| {
            for (tab, zh, en) in [
                (Tab::Styles, "样式", "Style"),
                (Tab::Layout, "版式", "Layout"),
                (Tab::Art, "装饰", "Art"),
                (Tab::Content, "内容", "Content"),
            ] {
                let label = if is_en { en } else { zh };
                let (r, a) = ui.allocate_exact_size(Vec2::new(tab_width, 32.), Sense::click());
                let active = self.tab == tab;
                if active {
                    ui.painter().rect_filled(r, CONTROL_RADIUS, p.active_gray);
                    ui.painter().rect_stroke(
                        r,
                        CONTROL_RADIUS,
                        Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_strong),
                        StrokeKind::Inside,
                    );
                    let bar = Rect::from_center_size(
                        Pos2::new(r.center().x, r.bottom() - 2.5),
                        Vec2::new(18., 2.2),
                    );
                    ui.painter().rect_filled(bar, 1.1, p.brand_accent);
                } else if a.hovered() {
                    ui.painter().rect_filled(r, CONTROL_RADIUS, p.hover_gray);
                }
                ui.painter().text(
                    r.center() - Vec2::new(0., if active { 1.0 } else { 0.0 }),
                    Align2::CENTER_CENTER,
                    label,
                    body(),
                    if active {
                        p.ink_primary
                    } else {
                        p.ink_secondary
                    },
                );
                if a.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.tab = tab;
                    self.list = List::Home;
                    self.filter.clear();
                }
            }
        });
        let nav_y = nav_bar.response.rect.bottom() + 2.5;
        ui.painter().line_segment(
            [Pos2::new(all.left(), nav_y), Pos2::new(all.right(), nav_y)],
            Stroke::new(crate::theme::HAIRLINE_WIDTH, p.line_hair),
        );
        if self.list != List::Home {
            let show_alt = ui.ctx().input(|i| i.modifiers.alt);
            ui.horizontal(|ui| {
                let back_tip = if show_alt {
                    if is_en { "Back · Esc" } else { "返回上一级 · Esc" }
                } else if is_en {
                    "Back"
                } else {
                    "返回上一级"
                };
                if icon(ui, p, Icon::Back, back_tip)
                    || tab_button(ui, p, if is_en { "Back" } else { "返回" }, false).clicked()
                {
                    self.back();
                }
                small(
                    ui,
                    p,
                    match self.list {
                        List::Styles => if is_en { "All Styles" } else { "所有样式" },
                        List::Palette => if is_en { "Palette" } else { "配色" },
                        List::Paper => if is_en { "Paper" } else { "纸张" },
                        List::Favorite => if is_en { "Saved Styles" } else { "收藏样式" },
                        List::Save => if is_en { "Collections" } else { "我的收藏" },
                        List::Settings => if is_en { "Paper & Ink" } else { "纸墨微调" },
                        List::Fonts => if is_en { "Font" } else { "字体" },
                        List::Edges => if is_en { "Binding" } else { "装订" },
                        _ => "",
                    },
                );
            });
        } else if self.tab == Tab::Art || self.tab == Tab::Layout {
            if self.tab == Tab::Art {
                ui.horizontal(|ui| {
                    if tab_button(
                        ui,
                        p,
                        if self.d.look.pin_art {
                            if is_en { "Pinned · Unlock" } else { "已锁定 · 解除" }
                        } else if is_en {
                            "Follow Layout"
                        } else {
                            "跟随版式"
                        },
                        self.d.look.pin_art,
                    )
                    .on_hover_text(if is_en {
                        "Choosing art locks it; unlock to follow the layout default"
                    } else {
                        "选择装饰会锁定，解除后跟随当前版式"
                    })
                    .clicked()
                    {
                        let l = &mut self.d.look;
                        l.pin_art = !l.pin_art;
                        if !l.pin_art
                            && let Some(lay) = pack().layouts.iter().find(|x| x.id == l.frame)
                        {
                            l.art = lay.default_ornament.clone();
                        }
                    }
                    if tab_button(
                        ui,
                        p,
                        if is_en { "None" } else { "无装饰" },
                        self.d.look.art == "none",
                    )
                    .clicked()
                    {
                        self.d.look.pin_art = true;
                        self.d.look.art = "none".into();
                        self.d.look.style = None;
                    }
                });
            }
            let all_label = if is_en { "All" } else { "全部" };
            let mut groups = vec!["全部"];
            if self.tab == Tab::Art {
                for a in &pack().ornaments {
                    if !groups.contains(&a.group.as_str()) {
                        groups.push(&a.group)
                    }
                }
            } else {
                for l in &pack().layouts {
                    if !groups.contains(&l.group.as_str()) {
                        groups.push(&l.group)
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(1., 2.);
                for group in groups {
                    let disp = if group == "全部" { all_label } else { group };
                    if tab_button(
                        ui,
                        p,
                        disp,
                        self.filter == group || (group == "全部" && self.filter.is_empty()),
                    )
                    .clicked()
                    {
                        self.filter = group.into();
                    }
                }
            });
        }
        let mut body_area = ui.available_rect_before_wrap();
        body_area.max.y -= 48.;
        let mut right = child(ui, body_area);
        ScrollArea::vertical()
            .id_salt(("paper-tabs", self.tab, self.list, self.filter.clone()))
            .auto_shrink([false, false])
            .show(&mut right, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7., 7.);
                ui.set_width((body_area.width() - 11.).max(210.));
                match self.list {
                    List::Home => match self.tab {
                        Tab::Styles => self.styles(ui, p),
                        Tab::Layout => self.grid(ui, p, "layout"),
                        Tab::Art => self.grid(ui, p, "art"),
                        Tab::Content => self.content_panel(ui, p),
                    },
                    List::Styles => self.grid(ui, p, "style"),
                    List::Palette => self.palette_panel(ui, p),
                    List::Paper => self.grid(ui, p, "paper"),
                    List::Save => {
                        for (name, style) in [("收藏当前卡片", false), ("只收藏样式", true)]
                        {
                            if row(
                                ui,
                                p,
                                name,
                                if style {
                                    "保留纸墨与版式"
                                } else {
                                    "含文字与图片"
                                },
                            ) && !self.saving
                            {
                                self.saving = self
                                    .tx
                                    .send(Work::Collect(Box::new(self.d.clone()), style))
                                    .is_ok();
                            }
                        }
                        if row(ui, p, "应用收藏样式", "保留当前文字") {
                            self.favorites = shelf.styles();
                            self.list = List::Favorite;
                        }
                        if row(ui, p, "前往便签墙", "") && !self.saving {
                            self.wall = true;
                        }
                    }
                    List::Favorite => {
                        if self.favorites.is_empty() {
                            small(ui, p, "还没有收藏样式");
                        }
                        for (name, look) in &self.favorites {
                            if row(ui, p, name, if look.vertical { "竖版" } else { "横版" }) {
                                self.d.look = look.clone();
                            }
                        }
                    }
                    List::Settings => {
                        let l = &mut self.d.look;
                        for (name, v, min, max) in [
                            ("字号", &mut l.size, 65, 135),
                            ("装饰", &mut l.ornament, 50, 110),
                            ("纹理", &mut l.grain, 0, 155),
                            ("纤维", &mut l.fibers, 0, 180),
                            ("磨损", &mut l.wear, 0, 190),
                        ] {
                            slider(ui, p, name, v, min, max);
                        }
                        toggle(ui, p, "双色印刷", &mut l.spot);
                        if row(ui, p, "更换纸纹位置", "换一张") {
                            l.seed = l.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        }
                        if row(ui, p, "装订", edge(&l.edge)) {
                            self.list = List::Edges;
                        }
                    }
                    List::Edges => {
                        for k in ["plain", "rule", "thread", "slip"] {
                            if row(
                                ui,
                                p,
                                edge(k),
                                if self.d.look.edge == k {
                                    "使用中"
                                } else {
                                    ""
                                },
                            ) {
                                self.d.look.edge = k.into();
                            }
                        }
                    }
                    List::Fonts => {
                        for f in &pack().fonts {
                            let id = f.web_family.as_ref().unwrap_or(&f.id);
                            if row(
                                ui,
                                p,
                                &f.name,
                                if id == &self.d.look.face {
                                    "使用中"
                                } else {
                                    ""
                                },
                            ) {
                                self.d.look.face = id.clone();
                            }
                        }
                        for (k, t) in [("serif", "系统宋体"), ("sans", "黑体")] {
                            if row(
                                ui,
                                p,
                                t,
                                if k == self.d.look.face {
                                    "使用中"
                                } else {
                                    ""
                                },
                            ) {
                                self.d.look.face = k.into();
                            }
                        }
                    }
                }
            });
        let r = Rect::from_min_size(
            all.left_bottom() - Vec2::new(0., 36.),
            Vec2::new(all.width(), 36.),
        );
        child(ui, r).horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let multi = self.pages > 1;
            let w = (r.width() - if multi { 48. } else { 6. }) * 0.5;
            if button(ui, p, if is_en { "Copy Image" } else { "复制图片" }, w, false) {
                self.copy();
            }
            if button(
                ui,
                p,
                if self.saving {
                    if is_en { "Saving…" } else { "处理中…" }
                } else if multi {
                    if is_en { "Save Page" } else { "保存本页" }
                } else if is_en {
                    "Save PNG"
                } else {
                    "保存 PNG"
                },
                w,
                true,
            ) {
                self.save(false);
            }
            if multi
                && icon(
                    ui,
                    p,
                    Icon::Export,
                    if is_en { "Save all pages as ZIP" } else { "保存全部页为 ZIP" },
                )
            {
                self.save(true);
            }
        });
    }
    fn styles(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let data = pack();
        if row(ui, p, "精选样式", &format!("全部 {}", data.styles.len())) {
            self.list = List::Styles;
        }
        self.grid(ui, p, "featured");
        let title = data
            .palettes
            .iter()
            .find(|v| Some(&v.id) == self.d.look.palette.as_ref())
            .map_or("自定义", |v| v.name.as_str());
        if row(ui, p, "配色", title) {
            self.list = List::Palette;
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 42.) / 7.;
            for col in data.palettes.iter().take(7) {
                let (r, a) = ui.allocate_exact_size(Vec2::new(w, 23.), Sense::click());
                palette_strip(ui, r, col);
                if a.on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(&col.name)
                    .clicked()
                {
                    self.d.look.palette(col);
                }
            }
        });
        let paper = data
            .papers
            .iter()
            .find(|t| t.id == self.d.look.paper)
            .map_or("", |t| t.name.as_str());
        if row(ui, p, "纸张", paper) {
            self.list = List::Paper;
        }
        let font = match self.d.look.face.as_str() {
            "serif" => "系统宋体",
            "sans" => "黑体",
            k => data
                .fonts
                .iter()
                .find(|f| f.web_family.as_deref() == Some(k))
                .map_or("宋体", |f| f.name.as_str()),
        };
        if row(ui, p, "字体", font) {
            self.list = List::Fonts;
        }
        if row(ui, p, "纸墨微调", "纹理 · 装订") {
            self.list = List::Settings;
        }
        if row(ui, p, "经典导出", "原有四款主题") {
            self.classic = true;
        }
    }
    fn palette_panel(&mut self, ui: &mut Ui, p: &ThemePalette) {
        ui.horizontal(|ui| {
            let inks = self.d.look.inks();
            for (i, label) in ["底色", "文字", "墨色", "点色"].iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(54.);
                    let mut rgb = inks[i];
                    ui.spacing_mut().interact_size = Vec2::new(49., 28.);
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        self.d.look.colors[i] = hex(rgb);
                        self.d.look.style = None;
                        self.d.look.palette = None;
                    }
                    small(ui, p, label);
                });
            }
        });
        for group in pack().palettes.chunks(3) {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 14.) / 3.;
                for v in group {
                    let (r, a) = ui.allocate_exact_size(Vec2::new(w, 54.), Sense::click());
                    let bar = Rect::from_min_size(r.min, Vec2::new(w, 32.));
                    palette_strip(ui, bar, v);
                    let sel = Some(&v.id) == self.d.look.palette.as_ref();
                    ui.painter().text(
                        r.center_bottom(),
                        Align2::CENTER_BOTTOM,
                        &v.name,
                        caption(),
                        if sel { p.accent_ink } else { p.ink_secondary },
                    );
                    if a.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.d.look.palette(v);
                    }
                }
            });
        }
    }
    fn grid(&mut self, ui: &mut Ui, p: &ThemePalette, kind: &str) {
        let data = pack();
        let vertical = self.d.look.vertical;
        let compact = matches!(kind, "art" | "paper");
        let featured = kind == "featured";
        let pass = |s: &str| self.filter.is_empty() || self.filter == "全部" || self.filter == s;
        let items: Vec<(&str, &str, bool)> = match kind {
            "layout" => data
                .layouts
                .iter()
                .filter(|l| pass(&l.group))
                .map(|l| {
                    (
                        l.id.as_str(),
                        if vertical {
                            l.vertical_name.as_str()
                        } else {
                            l.name.as_str()
                        },
                        l.id == self.d.look.frame,
                    )
                })
                .collect(),
            "art" => data
                .ornaments
                .iter()
                .filter(|l| pass(&l.group))
                .map(|l| (l.id.as_str(), l.name.as_str(), l.id == self.d.look.art))
                .collect(),
            "paper" => data
                .papers
                .iter()
                .map(|l| (l.id.as_str(), l.name.as_str(), l.id == self.d.look.paper))
                .collect(),
            "featured" => data
                .manifest
                .featured
                .iter()
                .map(|id| (id.as_str(), "", Some(id) == self.d.look.style.as_ref()))
                .collect(),
            _ => data
                .styles
                .iter()
                .map(|s| {
                    let l = data.layouts.iter().find(|l| l.id == s.layout).unwrap();
                    (
                        s.id.as_str(),
                        if vertical {
                            l.vertical_name.as_str()
                        } else {
                            l.name.as_str()
                        },
                        Some(&s.id) == self.d.look.style.as_ref(),
                    )
                })
                .collect(),
        };
        let count: usize = if compact || vertical || featured || kind == "style" {
            3
        } else {
            2
        };
        let w = ((ui.available_width() - (count - 1) as f32 * 7.) / count as f32).floor();
        let h = if compact {
            49.
        } else if vertical {
            if featured { 74. } else { 126. }
        } else {
            w * 0.5
        };
        for chunk in items.chunks(count) {
            ui.horizontal(|ui| {
                for &(id, title, selected) in chunk {
                    let (full, a) = ui.allocate_exact_size(
                        Vec2::new(w, h + if featured { 0. } else { 23. }),
                        Sense::click(),
                    );
                    if !ui.is_rect_visible(full) {
                        continue;
                    }
                    let r = Rect::from_min_size(full.min, Vec2::new(w, h));
                    let key = match kind {
                        "art" => format!("art/{id}/{:?}/{}", self.d.look.colors, self.d.look.spot),
                        "paper" => format!("paper/{id}"),
                        "layout" => format!("layout/{vertical}/{id}/{:?}", self.d.look.colors),
                        _ => format!("style/{vertical}/{id}"),
                    };
                    let mut look = Look::default();
                    match kind {
                        "art" => {
                            look.art = id.into();
                            look.colors = self.d.look.colors.clone();
                            look.spot = self.d.look.spot;
                        }
                        "paper" => look.paper = id.into(),
                        "layout" => {
                            look.vertical = vertical;
                            look.colors = self.d.look.colors.clone();
                            look.layout(data.layouts.iter().find(|v| v.id == id).unwrap());
                        }
                        _ => {
                            look.apply(data, id);
                            look.vertical = vertical;
                        }
                    }
                    let paper = if kind == "art" {
                        color(&look.colors[0])
                    } else if vertical && !compact {
                        p.bg_subtle
                    } else {
                        color(&look.colors[0])
                    };
                    ui.painter().rect_filled(
                        r,
                        7.,
                        if a.hovered() {
                            lerp_color(paper, p.ink_muted, 0.1)
                        } else {
                            paper
                        },
                    );
                    if let Some(t) = self.thumbs.get(&key) {
                        image(
                            ui,
                            t,
                            r.shrink(if kind == "art" {
                                7.
                            } else if vertical && !compact {
                                3.
                            } else {
                                0.
                            }),
                            kind != "art" && (!vertical || compact),
                        );
                    } else if !self.thumb_busy
                        && !self.saving
                        && !self.busy
                        && self.drawn == self.id
                    {
                        self.thumb_busy = self.tx.send(Work::Thumb(key, Box::new(look))).is_ok();
                    }
                    if selected {
                        let center = r.right_top() + Vec2::new(-10., 10.);
                        ui.painter().circle_filled(center, 7.3, p.brand_accent);
                        paint_thin_checkmark(ui.painter(), center, p.on_accent);
                    }
                    if !featured {
                        let label = truncate_to_width(ui.painter(), title, &caption(), w - 1.);
                        ui.painter().text(
                            full.center_bottom(),
                            Align2::CENTER_BOTTOM,
                            label,
                            caption(),
                            if selected {
                                p.accent_ink
                            } else {
                                p.ink_secondary
                            },
                        );
                    }
                    if a.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        let l = &mut self.d.look;
                        match kind {
                            "art" => {
                                l.art = id.into();
                                l.pin_art = true;
                                l.style = None;
                            }
                            "paper" => {
                                l.paper = id.into();
                                l.style = None;
                            }
                            "layout" => {
                                if let Some(lay) = data.layouts.iter().find(|v| v.id == id) {
                                    l.layout(lay);
                                }
                            }
                            _ => l.apply(data, id),
                        }
                    }
                }
            });
        }
    }
    fn content_panel(&mut self, ui: &mut Ui, p: &ThemePalette) {
        let is_en = self.is_en();
        let d = &mut self.d;
        field(ui, p, if is_en { "Quote" } else { "摘录" }, &mut d.body, 20000, 4);
        field(ui, p, if is_en { "Note" } else { "笔记" }, &mut d.note, 12000, 3);
        field(ui, p, if is_en { "Author" } else { "作者" }, &mut d.author, 48, 1);
        field(ui, p, if is_en { "Title" } else { "书名" }, &mut d.book, 96, 1);
        field(ui, p, if is_en { "Page & Source" } else { "页码与出处" }, &mut d.by, 56, 1);
        field(ui, p, if is_en { "Tags" } else { "标签" }, &mut d.tags, 100, 1);
        field(ui, p, if is_en { "Username" } else { "用户名" }, &mut d.username, 24, 1);
        let mut error = false;
        ui.horizontal(|ui| {
            if tab_button(
                ui,
                p,
                if is_en { "Choose Avatar" } else { "选择头像" },
                false,
            )
            .clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter(
                        if is_en { "Images" } else { "图片" },
                        &["png", "jpg", "jpeg", "webp"],
                    )
                    .pick_file()
            {
                match load_picture(&f) {
                    Ok(v) => d.avatar = v,
                    Err(_) => error = true,
                }
            }
            if !d.avatar.is_empty()
                && tab_button(ui, p, if is_en { "Clear" } else { "清除" }, false).clicked()
            {
                d.avatar.clear();
            }
        });
        for (zh, en, flag) in [
            ("摘录", "Quote", &mut d.show_quote),
            ("笔记", "Note", &mut d.show_note),
            ("出处", "Source", &mut d.show_source),
            ("标签 · 随出处显示", "Tags (with source)", &mut d.show_tags),
            ("个人署名", "Signature", &mut d.show_identity),
            ("TocoReader 标记", "TocoReader mark", &mut d.show_brand),
        ] {
            toggle(ui, p, if is_en { en } else { zh }, flag);
        }
        if d.show_brand {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                for (style, zh, en) in [
                    (BrandStyle::Full, "图文", "Icon + Text"),
                    (BrandStyle::Icon, "仅图标", "Icon Only"),
                    (BrandStyle::Text, "仅文字", "Text Only"),
                ] {
                    if tab_button(ui, p, if is_en { en } else { zh }, d.brand_style == style)
                        .clicked()
                    {
                        d.brand_style = style;
                    }
                }
            });
        }
        toggle(
            ui,
            p,
            if is_en { "Fixed height, paginate long text" } else { "固定画幅，超长分页" },
            &mut d.look.fixed,
        );
        if error {
            let msg = self
                .tr(
                    "无法读取图片，请使用小于 20 MB 的图片",
                    "Failed to load image (must be under 20 MB)",
                )
                .to_owned();
            self.say(msg);
        }
        if row(ui, p, if is_en { "Import Preset" } else { "导入参数" }, "JSON") {
            self.parameters(true);
        }
        if row(
            ui,
            p,
            if is_en { "Save Preset" } else { "保存参数" },
            if is_en { "Includes hidden fields" } else { "包含已隐藏的内容" },
        ) {
            self.parameters(false);
        }
    }
}
fn edge(k: &str) -> &str {
    match k {
        "rule" => "细线",
        "thread" => "线装",
        "slip" => "书脊",
        _ => "素面",
    }
}
fn color(raw: &str) -> Color32 {
    let rgb = u32::from_str_radix(raw.trim_start_matches('#'), 16).unwrap_or_default();
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
fn palette_strip(ui: &Ui, r: Rect, c: &tocoreader_card_pack::Palette) {
    ui.painter().rect_filled(r, 7., color(&c.paper));
    let size = (r.width() / 9.).clamp(2.6, 5.3);
    for (i, k) in [&c.text, &c.ink, &c.accent].iter().enumerate() {
        ui.painter().circle_filled(
            r.center() + Vec2::new((i as f32 - 1.) * size * 2.2, 0.),
            size,
            color(k),
        );
    }
}
