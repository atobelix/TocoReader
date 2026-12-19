//! Focused in-app Feedback modal: type selector, description, diagnostic log attachment,
//! screenshot upload/paste, local submission history, and subtle GitHub Issue link.

use super::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SCREENSHOTS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum FeedbackKind {
    #[default]
    Bug,
    Feature,
    Rendering,
    Other,
}

impl FeedbackKind {
    const ALL: [Self; 4] = [Self::Bug, Self::Feature, Self::Rendering, Self::Other];

    fn label(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::Bug, true) => "Bug",
            (Self::Bug, false) => "功能异常",
            (Self::Feature, true) => "Suggestion",
            (Self::Feature, false) => "功能建议",
            (Self::Rendering, true) => "PDF / Card",
            (Self::Rendering, false) => "排版与渲染",
            (Self::Other, true) => "Other",
            (Self::Other, false) => "其他",
        }
    }

    fn gh_label(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Feature => "enhancement",
            Self::Rendering => "rendering",
            Self::Other => "feedback",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum FeedbackView {
    #[default]
    Compose,
    History,
}

#[derive(Clone)]
pub(super) struct FeedbackAttachment {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct FeedbackRecord {
    pub id: String,
    pub created_unix: u64,
    pub kind: FeedbackKind,
    pub description: String,
    pub attached_log: bool,
    pub screenshot_count: usize,
    pub bundle_dir: PathBuf,
}

pub(super) struct FeedbackState {
    pub open: bool,
    pub view: FeedbackView,
    pub kind: FeedbackKind,
    pub description: String,
    pub include_log: bool,
    pub screenshots: Vec<FeedbackAttachment>,
    pub history: Vec<FeedbackRecord>,
    pub history_loaded: bool,
    pub focus_input: bool,
}

impl Default for FeedbackState {
    fn default() -> Self {
        Self {
            open: false,
            view: FeedbackView::Compose,
            kind: FeedbackKind::Bug,
            description: String::new(),
            include_log: true,
            screenshots: Vec::new(),
            history: Vec::new(),
            history_loaded: false,
            focus_input: false,
        }
    }
}

impl FeedbackState {
    pub fn open_compose(&mut self) {
        self.open = true;
        self.view = FeedbackView::Compose;
        self.focus_input = true;
        self.ensure_history_loaded();
    }

    fn ensure_history_loaded(&mut self) {
        if self.history_loaded {
            return;
        }
        self.history_loaded = true;
        let path = history_file_path();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(items) = serde_json::from_str::<Vec<FeedbackRecord>>(&raw)
        {
            self.history = items;
        }
    }

    fn save_history(&self) {
        let path = history_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.history) {
            let tmp = path.with_extension(format!("json.tmp_{}", std::process::id()));
            if std::fs::write(&tmp, &json).is_ok() {
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::write(&path, &json);
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
    }
}

fn history_file_path() -> PathBuf {
    crate::paths::feedback_dir().join("history.json")
}

fn format_feedback_markdown(
    kind: FeedbackKind,
    description: &str,
    theme: AppTheme,
    attached_log: bool,
    screenshot_count: usize,
) -> String {
    let mut md = String::new();
    md.push_str(&format!("### [{}] 反馈 / Feedback\n\n", kind.gh_label()));
    md.push_str(description.trim());
    md.push_str("\n\n---\n");
    md.push_str(&format!(
        "- **Version**: TocoReader v{}\n- **OS**: {} ({})\n- **Theme**: {:?}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        theme,
    ));
    if attached_log || screenshot_count > 0 {
        md.push_str(&format!(
            "- **Attachments**: log={}, screenshots={}\n",
            if attached_log { "included" } else { "none" },
            screenshot_count
        ));
    }
    md
}

fn read_recent_log_tail(max_bytes: usize) -> Option<String> {
    let path = crate::logger::log_file_path();
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let slice = if bytes.len() > max_bytes {
        &bytes[bytes.len() - max_bytes..]
    } else {
        &bytes[..]
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

fn load_screenshot_file(path: &Path) -> Result<FeedbackAttachment, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let (w, h, rgba) = if ext == "png" {
        crate::sys_integration::load_png_as_rgba(path)?
    } else {
        // Fallback: support JPG / WebP via card_pack's `image` decoder if needed, or load_png_as_rgba
        let data_url = tocoreader_card_pack::design::load_picture(path)
            .map_err(|e| format!("Failed to read image: {e}"))?;
        let img = tocoreader_card_pack::design::picture(&data_url)
            .map_err(|e| format!("Failed to decode image: {e}"))?;
        (img.width() as usize, img.height() as usize, img.into_raw())
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "screenshot.png".into());
    Ok(FeedbackAttachment {
        name,
        width: w,
        height: h,
        rgba,
    })
}

fn format_unix_short(unix_secs: u64) -> String {
    // Compact UTC-based day/hour display without pulling chrono
    let days = unix_secs / 86_400;
    let rem = unix_secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm)
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

impl TocoReaderApp {
    pub(super) fn show_feedback_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.feedback.open {
            return;
        }
        self.feedback.ensure_history_loaded();
        let is_en = self.lang() == ResolvedLang::EnUs;
        let screen = ctx.content_rect();
        let w = 492.0f32.min(screen.width() - 40.0);

        // Allow Ctrl+V to paste a clipboard screenshot directly inside Feedback compose view
        if self.feedback.view == FeedbackView::Compose
            && self.feedback.screenshots.len() < MAX_SCREENSHOTS
            && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V))
            && let Some((iw, ih, rgba)) = read_clipboard_image_rgba()
        {
            let idx = self.feedback.screenshots.len() + 1;
            self.feedback.screenshots.push(FeedbackAttachment {
                name: format!("clipboard-{idx}.png"),
                width: iw,
                height: ih,
                rgba,
            });
        }

        let mut close_now = false;
        let mut do_submit = false;
        let mut do_add_screenshot = false;
        let mut do_paste_screenshot = false;
        let mut remove_shot_idx: Option<usize> = None;
        let mut open_issue_direct = false;
        let mut reveal_dir: Option<PathBuf> = None;
        let mut copy_report: Option<String> = None;
        let mut delete_hist_id: Option<String> = None;

        egui::Area::new(Id::new("feedback_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    close_now = true;
                }
            });

        let hist_count = self.feedback.history.len();

        egui::Area::new(Id::new("feedback_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        let inner_w = (w - 44.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 12.0);

                        // 1) Header: Title + quiet History switch + Close
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_en { "Feedback" } else { "反馈" })
                                    .font(heading(16.5))
                                    .color(pal.ink_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button_sized(
                                    ui,
                                    pal,
                                    Icon::Close,
                                    Vec2::splat(28.0),
                                    13.0,
                                    false,
                                    true,
                                    if is_en { "Close" } else { "关闭" },
                                )
                                .clicked()
                                {
                                    close_now = true;
                                }
                                let toggle_lbl = match self.feedback.view {
                                    FeedbackView::Compose => {
                                        if hist_count > 0 {
                                            if is_en {
                                                format!("History ({hist_count})")
                                            } else {
                                                format!("反馈记录 ({hist_count})")
                                            }
                                        } else if is_en {
                                            "History".into()
                                        } else {
                                            "反馈记录".into()
                                        }
                                    }
                                    FeedbackView::History => {
                                        if is_en { "New Feedback".into() } else { "写反馈".into() }
                                    }
                                };
                                let tw = ui
                                    .painter()
                                    .layout_no_wrap(toggle_lbl.clone(), caption(), pal.ink_secondary)
                                    .size()
                                    .x;
                                let (hr, hresp) = ui.allocate_exact_size(
                                    Vec2::new(tw + 16.0, 26.0),
                                    Sense::click(),
                                );
                                if hresp.hovered() {
                                    ui.painter().rect_filled(hr, CONTROL_RADIUS, pal.hover_gray);
                                }
                                ui.painter().text(
                                    hr.center(),
                                    Align2::CENTER_CENTER,
                                    toggle_lbl,
                                    caption(),
                                    if hresp.hovered() {
                                        pal.ink_primary
                                    } else {
                                        pal.ink_secondary
                                    },
                                );
                                if hresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.feedback.view = match self.feedback.view {
                                        FeedbackView::Compose => FeedbackView::History,
                                        FeedbackView::History => FeedbackView::Compose,
                                    };
                                }
                            });
                        });

                        match self.feedback.view {
                            FeedbackView::Compose => {
                                // 2) Type selector pills
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    for kind in FeedbackKind::ALL {
                                        let active = self.feedback.kind == kind;
                                        let lbl = kind.label(is_en);
                                        let tw = ui
                                            .painter()
                                            .layout_no_wrap(lbl.to_owned(), caption(), pal.ink_primary)
                                            .size()
                                            .x;
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(tw + 22.0, 28.0),
                                            Sense::click(),
                                        );
                                        let bg = if active {
                                            pal.brand_accent_soft
                                        } else if resp.hovered() {
                                            pal.hover_gray
                                        } else {
                                            pal.bg_subtle
                                        };
                                        ui.painter().rect_filled(r, 14.0, bg);
                                        if active {
                                            ui.painter().rect_stroke(
                                                r,
                                                14.0,
                                                Stroke::new(1.0, pal.brand_accent),
                                                StrokeKind::Inside,
                                            );
                                        }
                                        ui.painter().text(
                                            r.center(),
                                            Align2::CENTER_CENTER,
                                            lbl,
                                            caption(),
                                            if active {
                                                pal.accent_ink
                                            } else {
                                                pal.ink_secondary
                                            },
                                        );
                                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                            self.feedback.kind = kind;
                                        }
                                    }
                                });

                                // 3) Description multiline box
                                let edit_resp = Frame::NONE
                                    .fill(pal.bg_input)
                                    .corner_radius(POPOVER_ITEM_RADIUS)
                                    .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.add_sized(
                                            Vec2::new((inner_w - 24.0).max(200.0), 116.0),
                                            TextEdit::multiline(&mut self.feedback.description)
                                                .id_salt("feedback_desc_edit")
                                                .frame(Frame::NONE)
                                                .font(body())
                                                .text_color(pal.ink_primary)
                                                .hint_text(
                                                    RichText::new(if is_en {
                                                        "Describe the issue or suggestion…"
                                                    } else {
                                                        "描述遇到的问题或建议…"
                                                    })
                                                    .color(pal.ink_muted),
                                                ),
                                        )
                                    })
                                    .inner;
                                // Allow Ctrl+Enter / Cmd+Enter to submit feedback directly from the text box
                                if edit_resp.has_focus()
                                    && !self.feedback.description.trim().is_empty()
                                    && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Enter))
                                {
                                    do_submit = true;
                                }
                                if self.feedback.focus_input {
                                    edit_resp.request_focus();
                                    self.feedback.focus_input = false;
                                }

                                // 4) Attachments strip: diagnostic log toggle + add/paste screenshots
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    // Log attachment toggle pill
                                    let log_lbl = if is_en {
                                        "Attach diagnostic log"
                                    } else {
                                        "附带诊断日志"
                                    };
                                    let ltw = ui
                                        .painter()
                                        .layout_no_wrap(log_lbl.to_owned(), caption(), pal.ink_primary)
                                        .size()
                                        .x;
                                    let (lr, lresp) = ui.allocate_exact_size(
                                        Vec2::new(ltw + 32.0, 28.0),
                                        Sense::click(),
                                    );
                                    let log_on = self.feedback.include_log;
                                    ui.painter().rect_filled(
                                        lr,
                                        CONTROL_RADIUS,
                                        if log_on {
                                            pal.active_gray
                                        } else if lresp.hovered() {
                                            pal.hover_gray
                                        } else {
                                            pal.bg_subtle
                                        },
                                    );
                                    let box_c = Pos2::new(lr.left() + 13.0, lr.center().y);
                                    if log_on {
                                        ui.painter().circle_filled(box_c, 6.5, pal.brand_accent);
                                        paint_thin_checkmark(ui.painter(), box_c, pal.on_accent);
                                    } else {
                                        ui.painter().circle_stroke(
                                            box_c,
                                            6.0,
                                            Stroke::new(1.2, pal.ink_muted),
                                        );
                                    }
                                    ui.painter().text(
                                        Pos2::new(lr.left() + 25.0, lr.center().y),
                                        Align2::LEFT_CENTER,
                                        log_lbl,
                                        caption(),
                                        if log_on {
                                            pal.ink_primary
                                        } else {
                                            pal.ink_secondary
                                        },
                                    );
                                    if lresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.feedback.include_log = !self.feedback.include_log;
                                    }

                                    let can_add = self.feedback.screenshots.len() < MAX_SCREENSHOTS;
                                    if can_add {
                                        if feedback_chip_btn(
                                            ui,
                                            pal,
                                            Icon::PasteImage,
                                            if is_en { "Add Screenshot" } else { "添加截图" },
                                        ) {
                                            do_add_screenshot = true;
                                        }
                                        if feedback_chip_btn(
                                            ui,
                                            pal,
                                            Icon::Copy,
                                            if is_en { "Paste Image" } else { "粘贴截图" },
                                        ) {
                                            do_paste_screenshot = true;
                                        }
                                    }
                                });

                                // Attached screenshots preview chips
                                if !self.feedback.screenshots.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                        for (idx, shot) in self.feedback.screenshots.iter().enumerate() {
                                            let lbl = format!(
                                                "{} ({}×{}) ×",
                                                truncate_to_width(
                                                    ui.painter(),
                                                    &shot.name,
                                                    &caption(),
                                                    110.0,
                                                ),
                                                shot.width,
                                                shot.height
                                            );
                                            let tw = ui
                                                .painter()
                                                .layout_no_wrap(lbl.clone(), caption(), pal.ink_secondary)
                                                .size()
                                                .x;
                                            let (sr, sresp) = ui.allocate_exact_size(
                                                Vec2::new(tw + 16.0, 24.0),
                                                Sense::click(),
                                            );
                                            ui.painter().rect_filled(
                                                sr,
                                                CONTROL_RADIUS,
                                                if sresp.hovered() {
                                                    pal.hover_gray
                                                } else {
                                                    pal.bg_subtle
                                                },
                                            );
                                            ui.painter().text(
                                                sr.center(),
                                                Align2::CENTER_CENTER,
                                                lbl,
                                                caption(),
                                                pal.ink_secondary,
                                            );
                                            if sresp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                            {
                                                remove_shot_idx = Some(idx);
                                            }
                                        }
                                    });
                                }

                                // 5) Footer: low-emphasis GitHub Issue link on left + Submit capsule on right (exact vertical center alignment)
                                ui.add_space(2.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(inner_w, 34.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        let gh_lbl = if is_en {
                                            "GitHub Issues ↗"
                                        } else {
                                            "GitHub Issue ↗"
                                        };
                                        let gh_resp = ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(gh_lbl)
                                                        .font(caption())
                                                        .color(with_alpha_factor(pal.ink_muted, 0.85)),
                                                )
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if gh_resp.clicked() {
                                            open_issue_direct = true;
                                        }

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let can_submit =
                                                !self.feedback.description.trim().is_empty();
                                            let submit_lbl =
                                                if is_en { "Submit Feedback" } else { "提交反馈" };
                                            let tw = ui
                                                .painter()
                                                .layout_no_wrap(
                                                    submit_lbl.to_owned(),
                                                    body(),
                                                    pal.on_accent,
                                                )
                                                .size()
                                                .x;
                                            let (br, bresp) = ui.allocate_exact_size(
                                                Vec2::new((tw + 32.0).max(96.0), 34.0),
                                                if can_submit {
                                                    Sense::click()
                                                } else {
                                                    Sense::hover()
                                                },
                                            );
                                            let bg = if !can_submit {
                                                pal.brand_accent_disabled_bg
                                            } else if bresp.hovered() {
                                                with_alpha_factor(pal.brand_accent, 0.92)
                                            } else {
                                                pal.brand_accent
                                            };
                                            ui.painter().rect_filled(br, 17.0, bg);
                                            ui.painter().text(
                                                br.center(),
                                                Align2::CENTER_CENTER,
                                                submit_lbl,
                                                body(),
                                                if can_submit {
                                                    pal.on_accent
                                                } else {
                                                    pal.brand_accent_disabled_fg
                                                },
                                            );
                                            if can_submit
                                                && bresp
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                            {
                                                do_submit = true;
                                            }
                                        });
                                    },
                                );
                            }
                            FeedbackView::History => {
                                if self.feedback.history.is_empty() {
                                    ui.add_space(28.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(if is_en {
                                                "No feedback submitted yet"
                                            } else {
                                                "暂无反馈记录"
                                            })
                                            .font(body())
                                            .color(pal.ink_muted),
                                        );
                                    });
                                    ui.add_space(28.0);
                                } else {
                                    ScrollArea::vertical()
                                        .id_salt("feedback_history_scroll")
                                        .max_height(300.0)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 8.0;
                                            for rec in &self.feedback.history {
                                                Frame::NONE
                                                    .fill(pal.bg_subtle)
                                                    .corner_radius(POPOVER_ITEM_RADIUS)
                                                    .stroke(Stroke::new(
                                                        crate::theme::HAIRLINE_WIDTH,
                                                        pal.line_hair,
                                                    ))
                                                    .inner_margin(Margin::same(12))
                                                    .show(ui, |ui| {
                                                        ui.set_width((inner_w - 28.0).max(200.0));
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(
                                                                    rec.kind.label(is_en),
                                                                )
                                                                .font(caption())
                                                                .color(pal.accent_ink),
                                                            );
                                                            ui.label(
                                                                RichText::new(format_unix_short(
                                                                    rec.created_unix,
                                                                ))
                                                                .font(tabular_caption())
                                                                .color(pal.ink_muted),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if icon_button_sized(
                                                                        ui,
                                                                        pal,
                                                                        Icon::Trash,
                                                                        Vec2::splat(22.0),
                                                                        12.0,
                                                                        false,
                                                                        true,
                                                                        if is_en { "Delete" } else { "删除" },
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        delete_hist_id =
                                                                            Some(rec.id.clone());
                                                                    }
                                                                    if icon_button_sized(
                                                                        ui,
                                                                        pal,
                                                                        Icon::FolderOpen,
                                                                        Vec2::splat(22.0),
                                                                        12.5,
                                                                        false,
                                                                        true,
                                                                        if is_en {
                                                                            "Open attachments folder"
                                                                        } else {
                                                                            "打开附件目录"
                                                                        },
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        reveal_dir = Some(
                                                                            rec.bundle_dir.clone(),
                                                                        );
                                                                    }
                                                                    if icon_button_sized(
                                                                        ui,
                                                                        pal,
                                                                        Icon::Copy,
                                                                        Vec2::splat(22.0),
                                                                        12.5,
                                                                        false,
                                                                        true,
                                                                        if is_en {
                                                                            "Copy feedback text"
                                                                        } else {
                                                                            "复制反馈内容"
                                                                        },
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        copy_report = Some(
                                                                            format_feedback_markdown(
                                                                                rec.kind,
                                                                                &rec.description,
                                                                                self.settings
                                                                                    .app_theme,
                                                                                rec.attached_log,
                                                                                rec.screenshot_count,
                                                                            ),
                                                                        );
                                                                    }
                                                                },
                                                            );
                                                        });
                                                        let summary = truncate_to_width(
                                                            ui.painter(),
                                                            &rec.description.replace('\n', " "),
                                                            &body(),
                                                            (inner_w - 40.0).max(160.0),
                                                        );
                                                        ui.label(
                                                            RichText::new(summary)
                                                                .font(body())
                                                                .color(pal.ink_primary),
                                                        );
                                                        let mut tags = Vec::new();
                                                        if rec.attached_log {
                                                            tags.push(if is_en {
                                                                "Log".to_owned()
                                                            } else {
                                                                "含日志".to_owned()
                                                            });
                                                        }
                                                        if rec.screenshot_count > 0 {
                                                            tags.push(if is_en {
                                                                format!(
                                                                    "{} screenshot(s)",
                                                                    rec.screenshot_count
                                                                )
                                                            } else {
                                                                format!(
                                                                    "{} 张截图",
                                                                    rec.screenshot_count
                                                                )
                                                            });
                                                        }
                                                        if !tags.is_empty() {
                                                            ui.label(
                                                                RichText::new(tags.join(" · "))
                                                                    .font(caption())
                                                                    .color(pal.ink_muted),
                                                            );
                                                        }
                                                    });
                                            }
                                        });
                                }
                            }
                        }
                    });
            });

        if let Some(idx) = remove_shot_idx
            && idx < self.feedback.screenshots.len()
        {
            self.feedback.screenshots.remove(idx);
        }
        if do_add_screenshot {
            let filter_lbl = if is_en { "Images" } else { "图片" };
            if let Some(files) = rfd::FileDialog::new()
                .add_filter(filter_lbl, &["png", "jpg", "jpeg", "webp"])
                .pick_files()
            {
                for p in files {
                    if self.feedback.screenshots.len() >= MAX_SCREENSHOTS {
                        break;
                    }
                    match load_screenshot_file(&p) {
                        Ok(att) => self.feedback.screenshots.push(att),
                        Err(e) => self.show_toast(ctx, e),
                    }
                }
            }
        }
        if do_paste_screenshot {
            if let Some((iw, ih, rgba)) = read_clipboard_image_rgba() {
                let idx = self.feedback.screenshots.len() + 1;
                self.feedback.screenshots.push(FeedbackAttachment {
                    name: format!("clipboard-{idx}.png"),
                    width: iw,
                    height: ih,
                    rgba,
                });
            } else {
                self.show_toast(
                    ctx,
                    if is_en {
                        "No image found in clipboard"
                    } else {
                        "剪贴板中暂无截图"
                    },
                );
            }
        }
        if open_issue_direct {
            let _ = open_external_url("https://github.com/atobelix/TocoReader/issues/new/choose");
        }
        if let Some(dir) = reveal_dir {
            let target = dir.join("report.md");
            let p = if target.exists() { target } else { dir };
            let _ = reveal_in_explorer(&p);
        }
        if let Some(text) = copy_report {
            ctx.copy_text(text);
            self.show_toast(
                ctx,
                if is_en {
                    "Feedback summary copied"
                } else {
                    "已复制反馈内容"
                },
            );
        }
        if let Some(id) = delete_hist_id {
            if let Some(pos) = self.feedback.history.iter().position(|r| r.id == id) {
                let rec = self.feedback.history.remove(pos);
                let _ = std::fs::remove_dir_all(&rec.bundle_dir);
                self.feedback.save_history();
            }
        }
        if do_submit {
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let id = format!("fb-{now_secs}-{}", std::process::id());
            let bundle_dir = crate::paths::feedback_dir().join(&id);
            let _ = std::fs::create_dir_all(&bundle_dir);

            let mut attached_log = false;
            if self.feedback.include_log
                && let Some(log_txt) = read_recent_log_tail(64 * 1024)
            {
                if std::fs::write(bundle_dir.join("tocoreader.log"), &log_txt).is_ok() {
                    attached_log = true;
                }
            }

            let mut saved_shots = 0usize;
            for (i, shot) in self.feedback.screenshots.iter().enumerate() {
                let dst = bundle_dir.join(format!("screenshot-{}.png", i + 1));
                if crate::sys_integration::save_rgba_as_png(&dst, shot.width, shot.height, &shot.rgba)
                    .is_ok()
                {
                    saved_shots += 1;
                }
            }

            let md = format_feedback_markdown(
                self.feedback.kind,
                &self.feedback.description,
                self.settings.app_theme,
                attached_log,
                saved_shots,
            );
            let _ = std::fs::write(bundle_dir.join("report.md"), &md);
            ctx.copy_text(md.clone());

            let rec = FeedbackRecord {
                id,
                created_unix: now_secs,
                kind: self.feedback.kind,
                description: self.feedback.description.trim().to_owned(),
                attached_log,
                screenshot_count: saved_shots,
                bundle_dir: bundle_dir.clone(),
            };
            self.feedback.history.insert(0, rec);
            self.feedback.history.truncate(50);
            self.feedback.save_history();

            let first_line: String = self
                .feedback
                .description
                .lines()
                .next()
                .unwrap_or("Feedback")
                .chars()
                .take(60)
                .collect();
            let title_enc = percent_encode_url_param(&format!(
                "[{}] {}",
                self.feedback.kind.gh_label(),
                first_line.trim()
            ));
            let body_preview: String = md.chars().take(1200).collect();
            let body_enc = percent_encode_url_param(&body_preview);
            let issue_url = format!(
                "https://github.com/atobelix/TocoReader/issues/new?title={title_enc}&body={body_enc}&labels={}",
                self.feedback.kind.gh_label()
            );
            let _ = open_external_url(&issue_url);
            if attached_log || saved_shots > 0 {
                let _ = reveal_in_explorer(&bundle_dir.join("report.md"));
            }

            self.feedback.description.clear();
            self.feedback.screenshots.clear();
            self.feedback.view = FeedbackView::History;
            self.show_toast(
                ctx,
                if is_en {
                    "Feedback saved & copied; opened submission page"
                } else {
                    "已保存反馈记录并复制内容，正在打开提交页"
                },
            );
        }
        if close_now {
            self.feedback.open = false;
        }
    }
}

fn feedback_chip_btn(ui: &mut Ui, pal: &ThemePalette, icon: Icon, label: &str) -> bool {
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), caption(), pal.ink_secondary)
        .size()
        .x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(tw + 30.0, 28.0), Sense::click());
    ui.painter().rect_filled(
        r,
        CONTROL_RADIUS,
        if resp.hovered() {
            pal.hover_gray
        } else {
            pal.bg_subtle
        },
    );
    let ink = if resp.hovered() {
        pal.ink_primary
    } else {
        pal.ink_secondary
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(r.left() + 13.0, r.center().y), Vec2::splat(13.5)),
        icon,
        ink,
    );
    ui.painter().text(
        Pos2::new(r.left() + 24.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        caption(),
        ink,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
