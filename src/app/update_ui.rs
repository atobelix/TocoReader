//! Software Update modal matching TocoReader's serene neutral design language.
use super::*;
use crate::updater::{format_bytes, launch_installer, UpdateStatus, RELEASES_PAGE_URL};

impl TocoReaderApp {
    pub(super) fn show_update_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.updater.modal_open {
            return;
        }
        let lang = self.lang();
        let is_en = lang == ResolvedLang::EnUs;
        let t = strings(lang);
        let screen = ctx.content_rect();

        let mut close_modal = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut do_download = false;
        let mut do_cancel_dl = false;
        let mut do_install: Option<PathBuf> = None;
        let mut do_skip_ver: Option<String> = None;
        let mut do_open_url: Option<String> = None;
        let mut do_recheck = false;

        // Soft dimmed backdrop
        egui::Area::new(Id::new("tocoreader_update_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, pal.modal_backdrop);
                if resp.clicked() {
                    close_modal = true;
                }
            });

        let modal_w = (screen.width() - 48.0).clamp(320.0, 468.0);
        let current_ver = env!("CARGO_PKG_VERSION");
        let status = self.updater.status.clone();

        egui::Area::new(Id::new("tocoreader_update_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                Frame::NONE
                    .fill(pal.bg_popover)
                    .corner_radius(MODAL_RADIUS)
                    .stroke(Stroke::new(1.0, pal.line_hair))
                    .shadow(pal.popover_shadow)
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        let inner_w = (modal_w - 44.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = 12.0;

                        // 1) Header: BrandMark + Title + Close button
                        ui.horizontal(|ui| {
                            let (br, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                br,
                                Icon::BrandMark,
                                if pal.dark {
                                    Color32::WHITE
                                } else {
                                    Color32::from_gray(20)
                                },
                            );
                            ui.add_space(4.0);
                            let title = match &status {
                                UpdateStatus::Available(_)
                                | UpdateStatus::Downloading { .. }
                                | UpdateStatus::ReadyToInstall { .. } => {
                                    if is_en {
                                        "Update Available"
                                    } else {
                                        "发现新版本"
                                    }
                                }
                                UpdateStatus::Checking => {
                                    if is_en {
                                        "Checking for Updates"
                                    } else {
                                        "正在检查更新"
                                    }
                                }
                                UpdateStatus::UpToDate => {
                                    if is_en {
                                        "You're Up to Date"
                                    } else {
                                        "已是最新版本"
                                    }
                                }
                                _ => {
                                    if is_en {
                                        "Software Update"
                                    } else {
                                        "软件更新"
                                    }
                                }
                            };
                            ui.label(
                                RichText::new(title)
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
                                    t.close,
                                )
                                .clicked()
                                {
                                    close_modal = true;
                                }
                            });
                        });

                        // 2) Body based on current update state
                        if let Some(release) = status.release() {
                            // Version summary strip: v0.1.0 -> v0.2.0  |  date · size
                            let (strip_r, _) = ui.allocate_exact_size(
                                Vec2::new(inner_w, 36.0),
                                Sense::hover(),
                            );
                            let p = ui.painter();
                            p.rect_filled(strip_r, CONTROL_RADIUS, pal.bg_input);
                            let cur_lbl = format!("v{current_ver}");
                            let new_lbl = format!("v{}", release.version);
                            let g_cur = p.layout_no_wrap(cur_lbl, tabular_caption(), pal.ink_muted);
                            let g_arr =
                                p.layout_no_wrap("  →  ".to_owned(), caption(), pal.ink_muted);
                            let g_new =
                                p.layout_no_wrap(new_lbl, tabular_caption(), pal.accent_ink);
                            let mut lx = strip_r.left() + 12.0;
                            let cy = strip_r.center().y;
                            p.galley(Pos2::new(lx, cy - g_cur.size().y * 0.5), g_cur.clone(), pal.ink_muted);
                            lx += g_cur.size().x;
                            p.galley(Pos2::new(lx, cy - g_arr.size().y * 0.5), g_arr.clone(), pal.ink_muted);
                            lx += g_arr.size().x;
                            p.galley(Pos2::new(lx, cy - g_new.size().y * 0.5), g_new, pal.accent_ink);

                            let mut meta_parts = Vec::new();
                            if !release.published_date.is_empty() {
                                meta_parts.push(release.published_date.clone());
                            }
                            if let Some(ref asset) = release.asset
                                && asset.size > 0
                            {
                                meta_parts.push(format_bytes(asset.size));
                            }
                            if !meta_parts.is_empty() {
                                p.text(
                                    Pos2::new(strip_r.right() - 12.0, cy),
                                    Align2::RIGHT_CENTER,
                                    meta_parts.join("  ·  "),
                                    tabular_caption(),
                                    pal.ink_muted,
                                );
                            }

                            // Release notes inset card
                            let notes_bg = if pal.dark {
                                Color32::from_gray(34)
                            } else {
                                pal.bg_canvas
                            };
                            Frame::NONE
                                .fill(notes_bg)
                                .corner_radius(POPOVER_ITEM_RADIUS)
                                .stroke(Stroke::new(crate::theme::HAIRLINE_WIDTH, pal.line_hair))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 28.0).max(180.0));
                                    ScrollArea::vertical()
                                        .id_salt("tocoreader_update_notes_scroll")
                                        .max_height(208.0)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 5.0;
                                            let body_txt = extract_in_app_release_notes(&release.body);
                                            if body_txt.is_empty() {
                                                ui.label(
                                                    RichText::new(if is_en {
                                                        "Bug fixes and performance improvements."
                                                    } else {
                                                        "包含性能优化与问题修复。"
                                                    })
                                                    .font(body())
                                                    .color(pal.ink_secondary),
                                                );
                                            } else {
                                                render_release_notes_markdown(ui, pal, &body_txt);
                                            }
                                        });
                                });

                            // Download progress or ready-to-install badge
                            match &status {
                                UpdateStatus::Downloading {
                                    downloaded, total, ..
                                } => {
                                    let frac = if *total > 0 {
                                        (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    let pct = (frac * 100.0).round() as u32;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(if is_en {
                                                "Downloading update…"
                                            } else {
                                                "正在下载安装包…"
                                            })
                                            .font(caption())
                                            .color(pal.ink_secondary),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let prog_txt = if *total > 0 {
                                                    format!(
                                                        "{} / {}  ·  {pct}%",
                                                        format_bytes(*downloaded),
                                                        format_bytes(*total)
                                                    )
                                                } else {
                                                    format_bytes(*downloaded)
                                                };
                                                ui.label(
                                                    RichText::new(prog_txt)
                                                        .font(tabular_caption())
                                                        .color(pal.ink_muted),
                                                );
                                            },
                                        );
                                    });
                                    let (bar_r, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 5.0),
                                        Sense::hover(),
                                    );
                                    let p = ui.painter();
                                    p.rect_filled(bar_r, PILL_RADIUS, pal.bg_subtle);
                                    let fill_w = (bar_r.width() * frac).max(6.0).min(bar_r.width());
                                    let fill_r = Rect::from_min_size(
                                        bar_r.min,
                                        Vec2::new(fill_w, bar_r.height()),
                                    );
                                    p.rect_filled(fill_r, PILL_RADIUS, pal.brand_accent);
                                    ctx.request_repaint();
                                }
                                UpdateStatus::ReadyToInstall { .. } => {
                                    let ready_msg = if cfg!(target_os = "windows") {
                                        if is_en {
                                            "Click Install & Restart to update."
                                        } else {
                                            "点击下方「安装并重启」即可完成更新。"
                                        }
                                    } else if is_en {
                                        "Click Open Installer to update."
                                    } else {
                                        "点击下方「打开安装包」即可完成更新。"
                                    };
                                    ui.label(
                                        RichText::new(ready_msg)
                                            .font(caption())
                                            .color(pal.ink_secondary),
                                    );
                                }
                                _ => {}
                            }

                            // 3) Footer actions
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                // Left quiet link: Skip version or View on GitHub
                                if matches!(status, UpdateStatus::Available(_)) {
                                    let skip_lbl = if is_en {
                                        "Skip this version"
                                    } else {
                                        "跳过此版本"
                                    };
                                    let resp = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(skip_lbl)
                                                    .font(caption())
                                                    .color(pal.ink_muted),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        do_skip_ver = Some(release.version.clone());
                                        close_modal = true;
                                    }
                                } else {
                                    let gh_lbl = if is_en {
                                        "Release page"
                                    } else {
                                        "发布说明页"
                                    };
                                    let resp = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(gh_lbl)
                                                    .font(caption())
                                                    .color(pal.ink_muted),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        do_open_url = Some(release.html_url.clone());
                                    }
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    match &status {
                                        UpdateStatus::Available(_) => {
                                            let primary_lbl = if release.asset.is_some() {
                                                if is_en { "Download Update" } else { "下载更新" }
                                            } else if is_en {
                                                "Open Download Page"
                                            } else {
                                                "前往下载"
                                            };
                                            if paint_modal_pill_btn(ui, pal, primary_lbl, true, true)
                                            {
                                                if release.asset.is_some() {
                                                    do_download = true;
                                                } else {
                                                    do_open_url = Some(release.html_url.clone());
                                                }
                                            }
                                            let later_lbl = if is_en { "Later" } else { "稍后" };
                                            if paint_modal_pill_btn(ui, pal, later_lbl, false, true)
                                            {
                                                close_modal = true;
                                            }
                                        }
                                        UpdateStatus::Downloading { .. } => {
                                            let cancel_lbl =
                                                if is_en { "Cancel" } else { "取消下载" };
                                            if paint_modal_pill_btn(
                                                ui, pal, cancel_lbl, false, true,
                                            ) {
                                                do_cancel_dl = true;
                                            }
                                        }
                                        UpdateStatus::ReadyToInstall { installer_path, .. } => {
                                            let inst_lbl = if cfg!(target_os = "windows") {
                                                if is_en {
                                                    "Install & Restart"
                                                } else {
                                                    "安装并重启"
                                                }
                                            } else if is_en {
                                                "Open Installer"
                                            } else {
                                                "打开安装包"
                                            };
                                            if paint_modal_pill_btn(ui, pal, inst_lbl, true, true) {
                                                do_install = Some(installer_path.clone());
                                            }
                                            let later_lbl = if is_en { "Later" } else { "稍后" };
                                            if paint_modal_pill_btn(ui, pal, later_lbl, false, true)
                                            {
                                                close_modal = true;
                                            }
                                        }
                                        _ => {}
                                    }
                                });
                            });
                        } else {
                            // Checking / UpToDate / Error view
                            let msg = match &status {
                                UpdateStatus::Checking => {
                                    ctx.request_repaint_after(std::time::Duration::from_millis(120));
                                    if is_en {
                                        format!("Checking GitHub Releases (current v{current_ver})…")
                                    } else {
                                        format!("正在连接 GitHub 检查新版本（当前 v{current_ver}）…")
                                    }
                                }
                                UpdateStatus::UpToDate => {
                                    if is_en {
                                        format!("TocoReader v{current_ver} is the latest version.")
                                    } else {
                                        format!("当前 TocoReader v{current_ver} 已是最新版本。")
                                    }
                                }
                                UpdateStatus::Error(err) => {
                                    if is_en {
                                        format!("Update check failed: {err}")
                                    } else {
                                        format!("更新检查失败：{err}")
                                    }
                                }
                                _ => format!("TocoReader v{current_ver}"),
                            };
                            ui.label(
                                RichText::new(msg)
                                    .font(body())
                                    .color(if matches!(status, UpdateStatus::Error(_)) {
                                        Color32::from_rgb(220, 74, 82)
                                    } else {
                                        pal.ink_secondary
                                    }),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let gh_lbl = if is_en {
                                    "GitHub Releases"
                                } else {
                                    "查看发布页"
                                };
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(gh_lbl)
                                                .font(caption())
                                                .color(pal.ink_muted),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    do_open_url = Some(RELEASES_PAGE_URL.to_owned());
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if paint_modal_pill_btn(
                                        ui,
                                        pal,
                                        t.close,
                                        !matches!(status, UpdateStatus::Error(_)),
                                        true,
                                    ) {
                                        close_modal = true;
                                    }
                                    if matches!(status, UpdateStatus::Error(_)) {
                                        let retry = if is_en { "Retry" } else { "重试" };
                                        if paint_modal_pill_btn(ui, pal, retry, true, true) {
                                            do_recheck = true;
                                        }
                                    }
                                });
                            });
                        }
                    });
            });

        if let Some(ver) = do_skip_ver {
            self.settings.skipped_update_version = Some(ver);
            self.settings.save();
        }
        if do_download {
            self.updater.start_download(ctx);
        }
        if do_cancel_dl {
            self.updater.cancel_download();
        }
        if do_recheck {
            self.updater.start_check(ctx, true);
        }
        if let Some(url) = do_open_url {
            let _ = crate::sys_integration::open_external_url(&url);
        }
        if let Some(path) = do_install {
            match launch_installer(&path) {
                Ok(should_exit) => {
                    self.updater.modal_open = false;
                    if should_exit {
                        self.allow_window_close = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
                Err(e) => {
                    self.show_toast(ctx, e);
                }
            }
        } else if close_modal {
            self.updater.modal_open = false;
        }
    }
}

fn paint_modal_pill_btn(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    primary: bool,
    enabled: bool,
) -> bool {
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), body(), pal.ink_primary)
        .size()
        .x;
    let w = (text_w + 28.0).ceil().max(72.0);
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(w, 32.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let p = ui.painter();
    let bg = if primary {
        if !enabled {
            pal.brand_accent_disabled_bg
        } else if resp.is_pointer_button_down_on() {
            with_alpha_factor(pal.brand_accent, 0.85)
        } else if resp.hovered() {
            with_alpha_factor(pal.brand_accent, 0.92)
        } else {
            pal.brand_accent
        }
    } else if resp.is_pointer_button_down_on() {
        pal.active_gray
    } else if resp.hovered() {
        pal.hover_gray
    } else {
        pal.bg_subtle
    };
    p.rect_filled(r, PILL_RADIUS, bg);
    let fg = if primary {
        if enabled {
            pal.on_accent
        } else {
            pal.brand_accent_disabled_fg
        }
    } else {
        pal.ink_primary
    };
    p.text(r.center(), Align2::CENTER_CENTER, label, body(), fg);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

/// Extract only the human-readable release notes for the in-app updater, stripping GitHub web-only
/// download guides (`<!-- DOWNLOAD_GUIDE -->` / `### 📥 ...`) and auto-generated commit/compare tails.
pub(super) fn extract_in_app_release_notes(raw: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut skipping_download_section = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.contains("<!-- DOWNLOAD_GUIDE -->") {
            skipping_download_section = true;
            continue;
        }
        if trimmed.contains("<!-- END_DOWNLOAD_GUIDE -->") {
            skipping_download_section = false;
            continue;
        }
        if trimmed.starts_with('#')
            && (trimmed.contains("我该下载哪个文件")
                || trimmed.contains("Which file should I download")
                || trimmed.contains("下载指南"))
        {
            skipping_download_section = true;
            continue;
        }
        if skipping_download_section {
            if trimmed.starts_with('#')
                && !trimmed.contains("下载")
                && !trimmed.contains("Download")
            {
                skipping_download_section = false;
            } else {
                continue;
            }
        }
        if trimmed.starts_with("**Full Changelog**:") || trimmed.starts_with("Full Changelog:") {
            continue;
        }
        kept.push(line);
    }
    kept.join("\n").trim().to_owned()
}

/// Render lightweight Markdown (`#` headings, `-`/`*`/`1.` lists, `> ` quotes, `---` dividers,
/// inline `**bold**`, `*italic*`, `` `code` ``, `[text](url)`, and simple tables) cleanly in egui.
fn render_release_notes_markdown(ui: &mut Ui, pal: &ThemePalette, body_txt: &str) {
    let lines: Vec<&str> = body_txt.lines().collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        let raw = lines[idx];
        let line = raw.trim();
        if line.is_empty() {
            ui.add_space(4.0);
            idx += 1;
            continue;
        }
        if line == "---" || line == "***" || line == "___" {
            hairline_h(ui, pal);
            idx += 1;
            continue;
        }
        // Simple Markdown table support (renders rows cleanly instead of raw pipe symbols)
        if line.starts_with('|') && line.ends_with('|') {
            let mut rows: Vec<Vec<String>> = Vec::new();
            while idx < lines.len() {
                let tl = lines[idx].trim();
                if !(tl.starts_with('|') && tl.ends_with('|')) {
                    break;
                }
                let cells: Vec<String> = tl
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_owned())
                    .collect();
                let is_sep = !cells.is_empty()
                    && cells
                        .iter()
                        .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
                if !is_sep {
                    rows.push(cells);
                }
                idx += 1;
            }
            for (ri, cells) in rows.iter().enumerate() {
                if ri == 0 && rows.len() > 1 {
                    let hdr = cells.join("  ·  ");
                    ui.label(inline_markdown_job(&hdr, pal, caption(), pal.ink_primary));
                    hairline_h(ui, pal);
                } else {
                    let row_txt = cells.join("  —  ");
                    ui.label(inline_markdown_job(&row_txt, pal, caption(), pal.ink_secondary));
                }
            }
            continue;
        }
        if let Some(h) = line
            .strip_prefix("### ")
            .or_else(|| line.strip_prefix("## "))
            .or_else(|| line.strip_prefix("# "))
        {
            ui.add_space(2.0);
            ui.label(
                RichText::new(strip_markdown_links(h.trim()))
                    .font(heading(13.5))
                    .color(pal.ink_primary),
            );
            idx += 1;
            continue;
        }
        if let Some(quote) = line.strip_prefix("> ") {
            let mut job = egui::text::LayoutJob::default();
            append_inline_markdown(&mut job, quote.trim(), pal, caption(), pal.ink_muted);
            Frame::NONE
                .inner_margin(Margin {
                    left: 8,
                    right: 2,
                    top: 2,
                    bottom: 2,
                })
                .show(ui, |ui| {
                    let r = ui.label(job).rect;
                    ui.painter().line_segment(
                        [
                            Pos2::new(r.left() - 6.0, r.top() + 2.0),
                            Pos2::new(r.left() - 6.0, r.bottom() - 2.0),
                        ],
                        Stroke::new(2.0, pal.line_strong),
                    );
                });
            idx += 1;
            continue;
        }
        if let Some(item) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("• "))
        {
            let indent = raw.len().saturating_sub(raw.trim_start().len());
            let mut job = egui::text::LayoutJob::default();
            job.append(
                if indent >= 2 { "    ◦  " } else { "•  " },
                0.0,
                egui::TextFormat {
                    font_id: caption(),
                    color: pal.ink_muted,
                    ..Default::default()
                },
            );
            append_inline_markdown(&mut job, item.trim(), pal, caption(), pal.ink_secondary);
            ui.label(job);
            idx += 1;
            continue;
        }
        ui.label(inline_markdown_job(line, pal, caption(), pal.ink_secondary));
        idx += 1;
    }
}

fn strip_markdown_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open_b) = rest.find('[') {
        out.push_str(&rest[..open_b]);
        let after_b = &rest[open_b + 1..];
        if let Some(close_b) = after_b.find("](") {
            let label = &after_b[..close_b];
            let after_p = &after_b[close_b + 2..];
            if let Some(close_p) = after_p.find(')') {
                out.push_str(label);
                rest = &after_p[close_p + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after_b;
    }
    out.push_str(rest);
    out
}

fn inline_markdown_job(
    text: &str,
    pal: &ThemePalette,
    base_font: FontId,
    base_color: Color32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    append_inline_markdown(&mut job, text, pal, base_font, base_color);
    job
}

fn append_inline_markdown(
    job: &mut egui::text::LayoutJob,
    raw: &str,
    pal: &ThemePalette,
    base_font: FontId,
    base_color: Color32,
) {
    let text = strip_markdown_links(raw);
    let mut rest = text.as_str();
    let code_bg = if pal.dark {
        Color32::from_gray(48)
    } else {
        pal.bg_subtle
    };
    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_code = rest.find('`');
        let next_em = rest.find('*').filter(|&i| next_bold != Some(i));

        let next_pos = [next_bold, next_code, next_em]
            .into_iter()
            .flatten()
            .min();
        let Some(pos) = next_pos else {
            job.append(
                rest,
                0.0,
                egui::TextFormat {
                    font_id: base_font.clone(),
                    color: base_color,
                    ..Default::default()
                },
            );
            break;
        };
        if pos > 0 {
            job.append(
                &rest[..pos],
                0.0,
                egui::TextFormat {
                    font_id: base_font.clone(),
                    color: base_color,
                    ..Default::default()
                },
            );
            rest = &rest[pos..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            job.append(
                &after[..end],
                0.0,
                egui::TextFormat {
                    font_id: heading(base_font.size),
                    color: pal.ink_primary,
                    ..Default::default()
                },
            );
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && end > 0
        {
            job.append(
                &format!(" {} ", &after[..end]),
                0.0,
                egui::TextFormat {
                    font_id: shortcut_font(),
                    color: pal.ink_primary,
                    background: code_bg,
                    ..Default::default()
                },
            );
            rest = &after[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('*')
            && let Some(end) = after.find('*')
            && end > 0
        {
            job.append(
                &after[..end],
                0.0,
                egui::TextFormat {
                    font_id: base_font.clone(),
                    color: base_color,
                    italics: true,
                    ..Default::default()
                },
            );
            rest = &after[end + 1..];
            continue;
        }
        // Unmatched delimiter: emit one char safely
        let ch_len = rest.chars().next().map_or(1, char::len_utf8);
        job.append(
            &rest[..ch_len],
            0.0,
            egui::TextFormat {
                font_id: base_font.clone(),
                color: base_color,
                ..Default::default()
            },
        );
        rest = &rest[ch_len..];
    }
}
