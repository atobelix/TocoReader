use crate::annotations::AnnoColor;
use crate::app::sticky_notes::{
    paint_sticky_note_backdrop, paint_sticky_note_foreground, sticky_note_insets,
    sticky_note_palette,
};
use crate::i18n::{strings, AppLanguage, ResolvedLang};
use crate::icons::{paint_icon, paint_icon_animated, Icon, IconVisualState};
use crate::logger;
use crate::settings::{
    AppSettings, AppTheme, DefaultFit, MarginNotePreset, MarginNoteStyle, NoteEmbellishmentStyle,
    NoteFastenerStyle, NotePaperStyle, NotePatternStyle, PageGapPreset, PageLayoutMode, PaperTone,
    ReadingLayout, ReadingNoteDisplay,
};
use crate::sys_integration::reveal_in_explorer;
#[cfg(target_os = "windows")]
use crate::sys_integration::{open_windows_default_apps, register_pdf_association};
use crate::theme::{
    body, caption, ease_out_cubic, heading, lerp_color, page_paper_fill, shortcut_font,
    with_alpha_factor, ThemePalette, CONTROL_RADIUS, HAIRLINE_WIDTH, MICRO_RADIUS, MODAL_RADIUS,
    PILL_RADIUS, POPOVER_ITEM_RADIUS, POPOVER_RADIUS,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Key, Layout, Margin,
    Order, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    Reading,
    Appearance,
    Annotations,
    FileAssociation,
    Shortcuts,
    About,
}

impl SettingsSection {
    const GROUP_PRIMARY: [(Self, Icon); 3] = [
        (Self::Reading, Icon::Reading),
        (Self::Appearance, Icon::Palette),
        (Self::Annotations, Icon::Annotations),
    ];

    const GROUP_SYSTEM: [(Self, Icon); 3] = [
        (Self::FileAssociation, Icon::FileAssociation),
        (Self::Shortcuts, Icon::Keyboard),
        (Self::About, Icon::Info),
    ];

    fn title(self, lang: ResolvedLang) -> &'static str {
        let t = strings(lang);
        match self {
            Self::Reading => t.sec_reading,
            Self::Appearance => t.sec_appearance,
            Self::Annotations => t.sec_annotations,
            Self::FileAssociation => t.sec_file_system,
            Self::Shortcuts => t.sec_shortcuts,
            Self::About => t.sec_about,
        }
    }
}

pub struct SettingsOutcome {
    pub theme_changed: bool,
    pub tone_changed: bool,
    pub layout_changed: bool,
    pub settings_dirty: bool,
    pub check_updates: bool,
    pub clear_search_index: bool,
    pub toast: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsDropdownKind {
    DefaultFit,
    DefaultLayout,
    ReadingLayout,
    ReadingFont,
    ReadingFontSize,
    ReadingNoteDisplay,
    AppLanguage,
    PageGap,
    StrokeWidth,
    SelectionLookup,
}

#[derive(Clone, Debug)]
struct ActiveSettingsDropdown {
    kind: SettingsDropdownKind,
    anchor_right_bottom: Pos2,
    trigger_rect: Rect,
    min_width: f32,
}

/// Truncate a string cleanly with `…` so it never exceeds `max_width` pixels.
pub fn truncate_to_width(
    painter: &egui::Painter,
    text: &str,
    font: &FontId,
    max_width: f32,
) -> String {
    if max_width <= 8.0 {
        return String::new();
    }
    let full_w = painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::BLACK)
        .size()
        .x;
    if full_w <= max_width {
        return text.to_owned();
    }
    let ellipsis = "…";
    let ellipsis_w = painter
        .layout_no_wrap(ellipsis.to_owned(), font.clone(), Color32::BLACK)
        .size()
        .x;
    let target = (max_width - ellipsis_w).max(0.0);

    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect();
        let w = painter
            .layout_no_wrap(candidate, font.clone(), Color32::BLACK)
            .size()
            .x;
        if w <= target {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('…');
    out
}

pub fn show_settings_modal(
    ctx: &egui::Context,
    pal: &ThemePalette,
    open: &mut bool,
    section: &mut SettingsSection,
    settings: &mut AppSettings,
    modal_pos_state: &mut Option<Pos2>,
) -> SettingsOutcome {
    let mut outcome = SettingsOutcome {
        theme_changed: false,
        tone_changed: false,
        layout_changed: false,
        settings_dirty: false,
        check_updates: false,
        clear_search_index: false,
        toast: None,
    };

    let lang = settings.language.resolve();
    let t = strings(lang);
    let is_en = lang == ResolvedLang::EnUs;

    let dd_mem_id = Id::new("tocoreader_settings_dropdown_state");
    let query_mem_id = Id::new("tocoreader_settings_search_query");
    let drag_grab_id = Id::new("tocoreader_settings_drag_grab");

    let anim_t = ctx.animate_bool_with_time(Id::new("settings_modal_anim"), *open, 0.16);
    if anim_t <= 0.01 {
        *modal_pos_state = None;
        ctx.data_mut(|d| {
            d.remove::<ActiveSettingsDropdown>(dd_mem_id);
            d.remove::<String>(query_mem_id);
            d.remove::<Vec2>(drag_grab_id);
        });
        return outcome;
    }
    let ease = ease_out_cubic(anim_t);
    let rise_y = (1.0 - ease) * 10.0;

    let mut active_dd: Option<ActiveSettingsDropdown> = ctx.data(|d| d.get_temp(dd_mem_id));
    let mut search_query: String = ctx.data(|d| d.get_temp(query_mem_id)).unwrap_or_default();
    let mut drag_grab: Option<Vec2> = ctx.data(|d| d.get_temp(drag_grab_id));

    let screen = ctx.content_rect();

    egui::Area::new(Id::new("settings_backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                with_alpha_factor(pal.modal_backdrop, ease),
            );
            if resp.clicked() {
                if active_dd.is_some() {
                    active_dd = None;
                } else {
                    *open = false;
                }
            }
        });

    let modal_w = 920.0f32.min(screen.width() - 40.0).max(620.0);
    let modal_h = 656.0f32.min(screen.height() - 48.0).max(440.0);
    let default_pos = Pos2::new(
        (screen.center().x - modal_w * 0.5).round(),
        (screen.center().y - modal_h * 0.5).round(),
    );

    // Zero-lag 1:1 cursor-locked dragging: compute live modal position BEFORE submitting Area::fixed_pos!
    if let Some(grab_off) = drag_grab {
        let (down, latest) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        if down {
            if let Some(ptr) = latest {
                *modal_pos_state = Some(ptr - grab_off);
                active_dd = None;
            }
            ctx.request_repaint();
        } else {
            drag_grab = None;
        }
    }

    let base_pos = modal_pos_state.unwrap_or(default_pos);
    let clamped_base = Pos2::new(
        base_pos.x.clamp(
            screen.left() + 12.0,
            (screen.right() - modal_w - 12.0).max(screen.left() + 12.0),
        ),
        base_pos.y.clamp(
            screen.top() + 12.0,
            (screen.bottom() - modal_h - 12.0).max(screen.top() + 12.0),
        ),
    );
    let modal_pos = Pos2::new(clamped_base.x.round(), (clamped_base.y + rise_y).round());

    let mut dd_trigger: Option<ActiveSettingsDropdown> = None;

    egui::Area::new(Id::new("settings_modal"))
        .order(Order::Foreground)
        .fixed_pos(modal_pos)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(pal.bg_popover)
                .corner_radius(MODAL_RADIUS)
                .stroke(Stroke::new(1.0, pal.line_hair))
                .shadow(pal.popover_shadow)
                .inner_margin(Margin::ZERO)
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(modal_w, modal_h));
                    ui.set_max_size(Vec2::new(modal_w, modal_h));
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    let nav_w = if modal_w < 780.0 { 188.0 } else { 216.0 };
                    let content_w = modal_w - nav_w;

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // Navigation stays fixed while settings scroll independently.
                        let nav_frame = Frame::NONE
                            .fill(pal.bg_modal_nav)
                            .corner_radius(CornerRadius {
                                nw: 26,
                                sw: 26,
                                ne: 0,
                                se: 0,
                            })
                            .inner_margin(Margin {
                                left: 14,
                                right: 14,
                                top: 20,
                                bottom: 18,
                            });

                        ui.allocate_ui_with_layout(
                            Vec2::new(nav_w, modal_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                let nav_outer = ui.max_rect();
                                nav_frame.show(ui, |ui| {
                                    let inner_w = nav_w - 28.0;
                                    ui.set_min_size(Vec2::new(inner_w, modal_h - 38.0));

                                    // Draggable title row
                                    let (title_r, title_drag) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 30.0),
                                        Sense::drag(),
                                    );
                                    ui.painter().text(
                                        Pos2::new(title_r.left() + 8.0, title_r.center().y),
                                        Align2::LEFT_CENTER,
                                        t.settings,
                                        heading(18.0),
                                        pal.ink_primary,
                                    );
                                    if title_drag.drag_started_by(egui::PointerButton::Primary)
                                        && let Some(ptr) = ui.input(|i| i.pointer.latest_pos())
                                    {
                                        drag_grab = Some(ptr - clamped_base);
                                        active_dd = None;
                                        ui.ctx().request_repaint();
                                    }

                                    ui.add_space(12.0);

                                    // Search input aligned with navigation labels
                                    let (sr, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 32.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(sr, CONTROL_RADIUS, pal.bg_input);
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            Pos2::new(sr.left() + 16.0, sr.center().y),
                                            Vec2::splat(13.5),
                                        ),
                                        Icon::Search,
                                        pal.ink_muted,
                                    );
                                    let inner_h = 20.0f32;
                                    let edit_r = Rect::from_min_size(
                                        Pos2::new(
                                            sr.left() + 28.0,
                                            (sr.center().y - inner_h * 0.5).round(),
                                        ),
                                        Vec2::new((sr.width() - 38.0).max(20.0), inner_h),
                                    );
                                    ui.scope_builder(
                                        egui::UiBuilder::new()
                                            .max_rect(edit_r)
                                            .layout(Layout::left_to_right(Align::Center)),
                                        |ui| {
                                            ui.add_sized(
                                                edit_r.size(),
                                                TextEdit::singleline(&mut search_query)
                                                    .id_salt("settings_search_edit")
                                                    .frame(Frame::NONE)
                                                    .margin(Margin::ZERO)
                                                    .vertical_align(Align::Center)
                                                    .font(body())
                                                    .text_color(pal.ink_primary)
                                                    .hint_text(
                                                        RichText::new(t.settings_search_hint)
                                                            .font(body())
                                                            .color(pal.ink_muted),
                                                    ),
                                            );
                                        },
                                    );

                                    ui.add_space(18.0);
                                    ui.spacing_mut().item_spacing.y = 2.0;

                                    nav_group_label(ui, pal, t.settings_group_app);
                                    for (sec, icon) in SettingsSection::GROUP_PRIMARY {
                                        if nav_item_row(
                                            ui,
                                            pal,
                                            inner_w,
                                            icon,
                                            sec.title(lang),
                                            search_query.trim().is_empty() && *section == sec,
                                        ) {
                                            *section = sec;
                                            search_query.clear();
                                            active_dd = None;
                                        }
                                    }

                                    ui.add_space(16.0);
                                    nav_group_label(ui, pal, t.settings_group_system);
                                    for (sec, icon) in SettingsSection::GROUP_SYSTEM {
                                        if nav_item_row(
                                            ui,
                                            pal,
                                            inner_w,
                                            icon,
                                            sec.title(lang),
                                            search_query.trim().is_empty() && *section == sec,
                                        ) {
                                            *section = sec;
                                            search_query.clear();
                                            active_dd = None;
                                        }
                                    }
                                });

                                // Whisper-thin vertical edge line separating nav & content
                                let rx = (nav_outer.left() + nav_w).round() - 0.5;
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(rx, nav_outer.top()),
                                        Pos2::new(rx, nav_outer.bottom()),
                                    ],
                                    Stroke::new(HAIRLINE_WIDTH, pal.line_hair),
                                );
                            },
                        );

                        // Settings content.
                        ui.allocate_ui_with_layout(
                            Vec2::new(content_w, modal_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                Frame::NONE
                                    .inner_margin(Margin {
                                        left: 38,
                                        right: 34,
                                        top: 22,
                                        bottom: 20,
                                    })
                                    .show(ui, |ui| {
                                        let hdr_w = content_w - 72.0;
                                        let (h_rect, h_drag) = ui.allocate_exact_size(
                                            Vec2::new(hdr_w, 34.0),
                                            Sense::drag(),
                                        );
                                        if h_drag.drag_started_by(egui::PointerButton::Primary)
                                            && let Some(ptr) = ui.input(|i| i.pointer.latest_pos())
                                        {
                                            drag_grab = Some(ptr - clamped_base);
                                            active_dd = None;
                                            ui.ctx().request_repaint();
                                        }

                                        let section_name = if search_query.trim().is_empty() {
                                            section.title(lang).to_owned()
                                        } else if is_en {
                                            format!("Search \"{}\"", search_query.trim())
                                        } else {
                                            format!("搜索 “{}”", search_query.trim())
                                        };
                                        let title = truncate_to_width(
                                            ui.painter(),
                                            &section_name,
                                            &heading(20.0),
                                            hdr_w - 44.0,
                                        );
                                        ui.painter().text(
                                            Pos2::new(h_rect.left(), h_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            title,
                                            heading(20.0),
                                            pal.ink_primary,
                                        );

                                        // Minimal borderless close button
                                        let close_rect = Rect::from_center_size(
                                            Pos2::new(h_rect.right() - 14.0, h_rect.center().y),
                                            Vec2::splat(30.0),
                                        );
                                        let close_tip = if is_en { "Close (Esc)" } else { "关闭 (Esc)" };
                                        let close_resp = ui
                                            .interact(
                                                close_rect,
                                                Id::new("settings_close_btn"),
                                                Sense::click(),
                                            )
                                            .on_hover_text(close_tip);
                                        let close_hov = ui.ctx().animate_bool_with_time(
                                            Id::new("settings_close_hov"),
                                            close_resp.hovered(),
                                            0.10,
                                        );
                                        if close_hov > 0.01 {
                                            ui.painter().rect_filled(
                                                close_rect,
                                                CONTROL_RADIUS,
                                                with_alpha_factor(pal.hover_gray, close_hov),
                                            );
                                        }
                                        paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(
                                                close_rect.center(),
                                                Vec2::splat(14.5),
                                            ),
                                            Icon::Close,
                                            lerp_color(
                                                pal.ink_secondary,
                                                pal.ink_primary,
                                                close_hov,
                                            ),
                                        );
                                        if close_resp.clicked() {
                                            *open = false;
                                        }

                                        ui.add_space(10.0);
                                        flat_divider(ui, pal);

                                        let q = search_query.trim().to_lowercase();

                                        ScrollArea::vertical()
                                            .id_salt((
                                                "settings_content_scroll",
                                                *section as u8,
                                                !q.is_empty(),
                                            ))
                                            .animated(false)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                                                let inner_w =
                                                    (ui.available_width() - 8.0).max(240.0);
                                                ui.set_width(inner_w);
                                                ui.spacing_mut().item_spacing = Vec2::ZERO;

                                                if !q.is_empty() {
                                                    show_filtered_settings(
                                                        ui,
                                                        pal,
                                                        settings,
                                                        lang,
                                                        &mut outcome,
                                                        &q,
                                                        active_dd.as_ref().map(|d| d.kind),
                                                        &mut dd_trigger,
                                                    );
                                                } else {
                                                    match *section {
                                                        SettingsSection::Reading => {
                                                            show_reading_settings(
                                                                ui,
                                                                pal,
                                                                settings,
                                                                lang,
                                                                &mut outcome,
                                                                active_dd.as_ref().map(|d| d.kind),
                                                                &mut dd_trigger,
                                                            );
                                                        }
                                                        SettingsSection::Appearance => {
                                                            show_appearance_settings(
                                                                ui,
                                                                pal,
                                                                settings,
                                                                lang,
                                                                &mut outcome,
                                                                active_dd.as_ref().map(|d| d.kind),
                                                                &mut dd_trigger,
                                                            );
                                                        }
                                                        SettingsSection::Annotations => {
                                                            show_annotation_settings(
                                                                ui,
                                                                pal,
                                                                settings,
                                                                lang,
                                                                &mut outcome,
                                                                active_dd.as_ref().map(|d| d.kind),
                                                                &mut dd_trigger,
                                                            );
                                                        }
                                                        SettingsSection::FileAssociation => {
                                                            show_file_association_settings(
                                                                ui,
                                                                pal,
                                                                settings,
                                                                lang,
                                                                &mut outcome,
                                                            );
                                                        }
                                                        SettingsSection::Shortcuts => {
                                                            show_shortcuts_reference(ui, pal, lang);
                                                        }
                                                        SettingsSection::About => {
                                                            show_about_section(
                                                                ui,
                                                                pal,
                                                                settings,
                                                                lang,
                                                                &mut outcome,
                                                            );
                                                        }
                                                    }
                                                }
                                                ui.add_space(16.0);
                                            });
                                    });
                            },
                        );
                    });
                });
        });

    let triggered_this_frame = dd_trigger.is_some();
    if let Some(trig) = dd_trigger {
        if active_dd.as_ref().is_some_and(|d| d.kind == trig.kind) {
            active_dd = None;
        } else {
            active_dd = Some(trig);
        }
    }

    if let Some(dd) = active_dd.clone() {
        let mut close_dd = ctx.input(|i| i.key_pressed(Key::Escape));
        let dd_w = dd.min_width.max(204.0);
        let item_count: usize = match dd.kind {
            SettingsDropdownKind::DefaultFit => 3,
            SettingsDropdownKind::DefaultLayout => 2,
            SettingsDropdownKind::ReadingLayout => 3,
            SettingsDropdownKind::ReadingFont => reading_font_choices(lang).len(),
            SettingsDropdownKind::ReadingFontSize => 5,
            SettingsDropdownKind::ReadingNoteDisplay => 2,
            SettingsDropdownKind::AppLanguage => AppLanguage::ALL.len(),
            SettingsDropdownKind::PageGap => PageGapPreset::ALL.len(),
            SettingsDropdownKind::StrokeWidth => 3,
            SettingsDropdownKind::SelectionLookup => lookup_presets(lang).len() + 1,
        };
        let row_h = 36.0f32;
        let row_gap = 2.0f32;
        let content_h = item_count as f32 * row_h + item_count.saturating_sub(1) as f32 * row_gap;
        let desired_h = content_h + 16.0;

        // Smart adaptive direction: open downward by default, flip cleanly upward above trigger if below space is tight
        let avail_below = (screen.bottom() - dd.trigger_rect.bottom() - 18.0).max(0.0);
        let avail_above = (dd.trigger_rect.top() - screen.top() - 18.0).max(0.0);
        let open_upward = desired_h > avail_below && avail_above > avail_below;
        let max_box_h = if open_upward {
            avail_above.max(120.0)
        } else {
            avail_below.max(120.0)
        };
        let actual_h = desired_h.min(max_box_h);
        let pos_y = if open_upward {
            (dd.trigger_rect.top() - 6.0 - actual_h).max(screen.top() + 12.0)
        } else {
            (dd.trigger_rect.bottom() + 6.0)
                .min((screen.bottom() - actual_h - 12.0).max(screen.top() + 12.0))
        };
        let pos = Pos2::new(
            (dd.anchor_right_bottom.x - dd_w)
                .clamp(12.0, (screen.right() - dd_w - 12.0).max(12.0)),
            pos_y.round(),
        );
        let needs_scroll = desired_h > max_box_h + 1.0;

        let area_resp = egui::Area::new(Id::new("tocoreader_settings_dd_popover"))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                Frame::NONE
                    .fill(pal.bg_dropdown)
                    .corner_radius(POPOVER_RADIUS)
                    .shadow(pal.popover_shadow)
                    .stroke(Stroke::new(1.0, pal.dropdown_border))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(dd_w - 16.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, row_gap);

                        let mut render_items = |ui: &mut Ui| match dd.kind {
                            SettingsDropdownKind::DefaultFit => {
                                for (val, lbl) in [
                                    (DefaultFit::FitWidth, t.fit_width_full),
                                    (DefaultFit::FitPage, t.fit_page_full),
                                    (DefaultFit::ActualSize, t.fit_actual_full),
                                ] {
                                    if dropdown_option_row(
                                        ui,
                                        pal,
                                        lbl,
                                        None,
                                        settings.default_fit == val,
                                    ) {
                                        settings.default_fit = val;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::DefaultLayout => {
                                for (val, lbl) in [
                                    (PageLayoutMode::SingleContinuous, t.layout_single_full),
                                    (PageLayoutMode::TwoPageSpread, t.layout_spread_full),
                                ] {
                                    if dropdown_option_row(
                                        ui,
                                        pal,
                                        lbl,
                                        None,
                                        settings.default_layout == val,
                                    ) {
                                        settings.default_layout = val;
                                        outcome.layout_changed = true;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::ReadingLayout => {
                                for val in [
                                    ReadingLayout::Auto,
                                    ReadingLayout::Single,
                                    ReadingLayout::TwoColumn,
                                ] {
                                    if dropdown_option_row(
                                        ui,
                                        pal,
                                        reading_layout_label(val, lang),
                                        None,
                                        settings.reading_typography.layout == val,
                                    ) {
                                        settings.reading_typography.layout = val;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::ReadingFont => {
                                let cur_fam = settings
                                    .reading_typography
                                    .resolved_font_family()
                                    .to_owned();
                                for (id, lbl) in reading_font_choices(lang) {
                                    if dropdown_option_row(ui, pal, &lbl, None, cur_fam == id) {
                                        settings.reading_typography.font_family = id.clone();
                                        settings.reading_typography.serif = id == "serif";
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::ReadingFontSize => {
                                for sz in [14.0f32, 16.0, 18.0, 20.0, 22.0] {
                                    let lbl = reading_font_size_label(sz, lang);
                                    let active =
                                        (settings.reading_typography.font_size - sz).abs() < 1.0;
                                    if dropdown_option_row(ui, pal, &lbl, None, active) {
                                        settings.reading_typography.font_size = sz;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::ReadingNoteDisplay => {
                                for val in [
                                    ReadingNoteDisplay::ClickPopup,
                                    ReadingNoteDisplay::RightMargin,
                                ] {
                                    if dropdown_option_row(
                                        ui,
                                        pal,
                                        reading_note_display_label(val, lang),
                                        None,
                                        settings.reading_typography.note_display == val,
                                    ) {
                                        settings.reading_typography.note_display = val;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::AppLanguage => {
                                for opt in AppLanguage::ALL {
                                    if dropdown_option_row(
                                        ui,
                                        pal,
                                        opt.label(lang),
                                        None,
                                        settings.language == opt,
                                    ) {
                                        settings.language = opt;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::PageGap => {
                                for preset in PageGapPreset::ALL {
                                    if dropdown_option_row(
                                        ui,
                                        pal,
                                        preset.label_for(lang),
                                        None,
                                        settings.page_gap == preset,
                                    ) {
                                        settings.page_gap = preset;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::StrokeWidth => {
                                for (val, lbl) in [
                                    (1.0f32, t.stroke_thin_px),
                                    (2.0f32, t.stroke_standard_px),
                                    (3.5f32, t.stroke_thick_px),
                                ] {
                                    let active = (settings.default_stroke_width - val).abs() < 0.45;
                                    if dropdown_option_row(ui, pal, lbl, None, active) {
                                        settings.default_stroke_width = val;
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                            }
                            SettingsDropdownKind::SelectionLookup => {
                                let presets = lookup_presets(lang);
                                let cur_url = settings.selection_lookup_url.trim().to_owned();
                                let matched_preset = presets.iter().any(|(_, u)| *u == cur_url.as_str());
                                for (lbl, url) in presets {
                                    let active = cur_url.as_str() == url;
                                    if dropdown_option_row(ui, pal, lbl, None, active) {
                                        settings.selection_lookup_url = url.to_owned();
                                        settings.selection_lookup_label = if url.is_empty() {
                                            String::new()
                                        } else {
                                            lbl.to_owned()
                                        };
                                        outcome.settings_dirty = true;
                                        close_dd = true;
                                    }
                                }
                                let custom_lbl = if is_en { "Custom URL…" } else { "自定义网址…" };
                                if dropdown_option_row(
                                    ui,
                                    pal,
                                    custom_lbl,
                                    None,
                                    !cur_url.is_empty() && !matched_preset,
                                ) {
                                    if cur_url.is_empty() || matched_preset {
                                        settings.selection_lookup_url =
                                            "https://www.google.com/search?q={text}".to_owned();
                                        settings.selection_lookup_label =
                                            if is_en { "Lookup" } else { "查词" }.to_owned();
                                    }
                                    outcome.settings_dirty = true;
                                    close_dd = true;
                                }
                            }
                        };

                        if needs_scroll {
                            let scroll_h = (actual_h - 16.0).max(80.0);
                            ScrollArea::vertical()
                                .id_salt(("settings_dd_scroll", dd.kind as u8))
                                .min_scrolled_height(scroll_h)
                                .max_height(scroll_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| render_items(ui));
                        } else {
                            render_items(ui);
                        }
                    });
            });

        if !close_dd && ctx.input(|i| i.pointer.any_pressed()) {
            let ptr = ctx.input(|i| i.pointer.interact_pos());
            let clicked_inside = ptr.is_some_and(|p| {
                area_resp.response.rect.contains(p) || dd.trigger_rect.contains(p)
            });
            if !clicked_inside && !triggered_this_frame {
                close_dd = true;
            }
        }
        if close_dd {
            active_dd = None;
        }
    }

    ctx.data_mut(|d| {
        if let Some(dd) = active_dd {
            d.insert_temp(dd_mem_id, dd);
        } else {
            d.remove::<ActiveSettingsDropdown>(dd_mem_id);
        }
        d.insert_temp(query_mem_id, search_query);
        if let Some(g) = drag_grab {
            d.insert_temp(drag_grab_id, g);
        } else {
            d.remove::<Vec2>(drag_grab_id);
        }
    });

    if outcome.settings_dirty {
        settings.save();
    }
    outcome
}

fn nav_group_label(ui: &mut Ui, pal: &ThemePalette, label: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(
        Pos2::new(r.left() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        caption(),
        pal.ink_muted,
    );
}

fn nav_item_row(
    ui: &mut Ui,
    pal: &ThemePalette,
    w: f32,
    icon: Icon,
    label: &str,
    active: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(
        Id::new(("snav_hov", label)),
        resp.hovered() && !active,
        0.10,
    );
    let p = ui.painter();
    if active {
        p.rect_filled(rect, CONTROL_RADIUS, pal.bg_settings_selected);
    } else if hov_t > 0.01 {
        p.rect_filled(
            rect,
            CONTROL_RADIUS,
            with_alpha_factor(pal.hover_gray, hov_t),
        );
    }
    let ink = if active {
        pal.ink_primary
    } else {
        lerp_color(pal.ink_secondary, pal.ink_primary, hov_t)
    };
    paint_icon_animated(
        p,
        Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::splat(16.0)),
        Id::new(("snav_ico", label)),
        icon,
        IconVisualState {
            active,
            hovered: resp.hovered(),
            down: resp.is_pointer_button_down_on(),
            value: None,
        },
        ink,
    );
    let shown = truncate_to_width(p, label, &body(), (w - 46.0).max(40.0));
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        body(),
        ink,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn flat_divider(ui: &mut Ui, pal: &ThemePalette) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    let y = r.center().y.round() + 0.5;
    ui.painter().line_segment(
        [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
        Stroke::new(HAIRLINE_WIDTH, pal.line_hair),
    );
}

fn paint_thin_checkmark(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.line(
        vec![
            Pos2::new(center.x - 5.0, center.y + 0.2),
            Pos2::new(center.x - 1.3, center.y + 3.8),
            Pos2::new(center.x + 5.4, center.y - 3.6),
        ],
        Stroke::new(1.6, color),
    );
}

fn dropdown_option_row(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    swatch: Option<Color32>,
    selected: bool,
) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.09);
    let p = ui.painter();
    if hov > 0.01 {
        p.rect_filled(
            rect,
            POPOVER_ITEM_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    let text_x = if let Some(col) = swatch {
        let c = Pos2::new(rect.left() + 16.0, rect.center().y);
        p.circle_filled(c, 5.5, col);
        p.circle_stroke(c, 5.5, Stroke::new(1.0, pal.line_hair));
        rect.left() + 30.0
    } else {
        rect.left() + 12.0
    };
    p.text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(),
        pal.ink_primary,
    );
    if selected {
        paint_thin_checkmark(
            p,
            Pos2::new(rect.right() - 14.0, rect.center().y),
            pal.accent_ink,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Measure copy after reserving room for the actual control. Long descriptions wrap cleanly.
fn setting_row(ui: &mut Ui, pal: &ThemePalette, title: &str, desc: &str, trailing: f32) -> Rect {
    let width = ui.available_width();
    let text_width = (width - trailing - 20.0).max(60.0);
    let title = ui.painter().layout(
        title.to_owned(),
        FontId::proportional(14.0),
        pal.ink_primary,
        text_width,
    );
    let detail = (!desc.is_empty()).then(|| {
        ui.painter()
            .layout(desc.to_owned(), caption(), pal.ink_muted, text_width)
    });
    let text_height = title.size().y + detail.as_ref().map_or(0.0, |d| d.size().y + 4.0);
    let height = (text_height + 24.0).max(if detail.is_some() { 64.0 } else { 52.0 });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let top = Pos2::new(rect.left(), (rect.center().y - text_height * 0.5).round());
    let next = top + Vec2::new(0.0, title.size().y + 4.0);
    ui.painter().galley(top, title, pal.ink_primary);
    if let Some(text) = detail {
        ui.painter().galley(next, text, pal.ink_muted);
    }
    rect
}

#[allow(clippy::too_many_arguments)]
fn dropdown_row(
    ui: &mut Ui,
    pal: &ThemePalette,
    kind: SettingsDropdownKind,
    title: &str,
    desc: &str,
    current_label: &str,
    swatch: Option<Color32>,
    is_open: bool,
    dd_trigger: &mut Option<ActiveSettingsDropdown>,
) {
    let font = body();
    let tw = ui
        .painter()
        .layout_no_wrap(current_label.to_owned(), font.clone(), pal.ink_primary)
        .size()
        .x;
    let extra = if swatch.is_some() { 18.0 } else { 0.0 };
    let pill_w = (tw + extra + 46.0).clamp(96.0, 240.0);
    let rect = setting_row(ui, pal, title, desc, pill_w);
    let pill_rect = Rect::from_center_size(
        Pos2::new(rect.right() - pill_w * 0.5, rect.center().y),
        Vec2::new(pill_w, 32.0),
    );
    let resp = ui
        .interact(pill_rect, Id::new(("s_dd_pill", kind as u8)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = ui.ctx().animate_bool_with_time(
        Id::new(("s_dd_hov", kind as u8)),
        resp.hovered() || is_open,
        0.10,
    );
    let p = ui.painter();
    let pill_r = PILL_RADIUS;
    let base_fill = if pal.dark {
        pal.bg_surface
    } else {
        pal.bg_popover
    };
    p.rect_filled(pill_rect, pill_r, base_fill);
    if hov > 0.01 {
        p.rect_filled(
            pill_rect,
            pill_r,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
    p.rect_stroke(
        pill_rect,
        pill_r,
        Stroke::new(
            1.0,
            if is_open {
                with_alpha_factor(pal.brand_accent, 0.45)
            } else {
                lerp_color(pal.line_hair, pal.line_strong, hov * 0.6)
            },
        ),
        StrokeKind::Inside,
    );

    let text_x = if let Some(col) = swatch {
        let c = Pos2::new(pill_rect.left() + 15.0, pill_rect.center().y);
        p.circle_filled(c, 5.2, col);
        p.circle_stroke(c, 5.2, Stroke::new(1.0, pal.line_hair));
        pill_rect.left() + 27.0
    } else {
        pill_rect.left() + 14.0
    };
    p.text(
        Pos2::new(text_x, pill_rect.center().y),
        Align2::LEFT_CENTER,
        current_label,
        font,
        pal.ink_primary,
    );
    paint_icon(
        p,
        Rect::from_center_size(
            Pos2::new(pill_rect.right() - 14.0, pill_rect.center().y),
            Vec2::splat(11.5),
        ),
        Icon::ChevronDown,
        pal.ink_secondary,
    );

    if resp.clicked() {
        *dd_trigger = Some(ActiveSettingsDropdown {
            kind,
            anchor_right_bottom: Pos2::new(pill_rect.right(), pill_rect.bottom()),
            trigger_rect: pill_rect,
            min_width: pill_w.max(188.0),
        });
    }
}

fn toggle_row(
    ui: &mut Ui,
    pal: &ThemePalette,
    id_salt: &str,
    title: &str,
    desc: &str,
    value: &mut bool,
) -> bool {
    let rect = setting_row(ui, pal, title, desc, 40.0);

    let toggle_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::new(40.0, 22.0),
    );
    let resp = ui
        .interact(toggle_rect, Id::new(("toggle_row", id_salt)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let anim = ui
        .ctx()
        .animate_bool_with_time(Id::new(("toggle", id_salt)), *value, 0.14);
    let off_bg = pal.bg_switch_off;
    let track_bg = lerp_color(off_bg, pal.brand_accent, anim);
    let p = ui.painter();
    p.rect_filled(toggle_rect, PILL_RADIUS, track_bg);
    if !*value && resp.hovered() {
        p.rect_filled(toggle_rect, PILL_RADIUS, pal.hover_gray);
    }
    let knob_r = 8.0;
    let cx = toggle_rect.left() + 11.0 + anim * (toggle_rect.width() - 22.0);
    p.circle_filled(
        Pos2::new(cx, toggle_rect.center().y),
        knob_r,
        lerp_color(Color32::WHITE, pal.on_accent, anim),
    );
    if resp.clicked() {
        *value = !*value;
        true
    } else {
        false
    }
}

fn pill_action_row(
    ui: &mut Ui,
    pal: &ThemePalette,
    id_salt: &str,
    title: &str,
    desc: &str,
    btn_label: &str,
) -> bool {
    let font = body();
    let tw = ui
        .painter()
        .layout_no_wrap(btn_label.to_owned(), font.clone(), pal.ink_primary)
        .size()
        .x;
    let bw = (tw + 30.0).max(88.0);
    let rect = setting_row(ui, pal, title, desc, bw);
    let br = Rect::from_center_size(
        Pos2::new(rect.right() - bw * 0.5, rect.center().y),
        Vec2::new(bw, 32.0),
    );
    let resp = ui
        .interact(br, Id::new(("pill_act", id_salt)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = ui
        .ctx()
        .animate_bool_with_time(Id::new(("pill_act_h", id_salt)), resp.hovered(), 0.10);
    let p = ui.painter();
    p.rect_filled(br, PILL_RADIUS, pal.bg_input);
    if hov > 0.01 {
        p.rect_filled(br, PILL_RADIUS, with_alpha_factor(pal.hover_gray, hov));
    }
    p.text(
        br.center(),
        Align2::CENTER_CENTER,
        btn_label,
        font,
        pal.ink_primary,
    );
    resp.clicked()
}

fn default_fit_label(fit: DefaultFit, lang: ResolvedLang) -> &'static str {
    let t = strings(lang);
    match fit {
        DefaultFit::FitWidth => t.fit_width_full,
        DefaultFit::FitPage => t.fit_page_full,
        DefaultFit::ActualSize => t.fit_actual_full,
    }
}

fn default_layout_label(layout: PageLayoutMode, lang: ResolvedLang) -> &'static str {
    let t = strings(lang);
    match layout {
        PageLayoutMode::SingleContinuous => t.layout_single_full,
        PageLayoutMode::TwoPageSpread => t.layout_spread_full,
    }
}

fn stroke_width_label(w: f32, lang: ResolvedLang) -> &'static str {
    let t = strings(lang);
    if w < 1.5 {
        t.stroke_thin_px
    } else if w > 2.7 {
        t.stroke_thick_px
    } else {
        t.stroke_standard_px
    }
}

fn reading_layout_label(layout: ReadingLayout, lang: ResolvedLang) -> &'static str {
    let is_en = lang == ResolvedLang::EnUs;
    match layout {
        ReadingLayout::Auto => if is_en { "Auto Columns" } else { "自适应分栏" },
        ReadingLayout::Single => if is_en { "Single Column" } else { "单栏连续" },
        ReadingLayout::TwoColumn => if is_en { "Two Columns" } else { "双栏翻页" },
    }
}

fn reading_font_choices(lang: ResolvedLang) -> Vec<(String, String)> {
    let is_en = lang == ResolvedLang::EnUs;
    let choices = crate::theme::available_reading_fonts();
    if choices.len() <= 2 {
        vec![
            ("sans".into(), if is_en { "Noto Sans".into() } else { "默认黑体".into() }),
            ("serif".into(), if is_en { "System Serif".into() } else { "系统宋体".into() }),
        ]
    } else {
        choices
            .iter()
            .map(|c| {
                (
                    c.id.clone(),
                    if is_en { c.label_en.clone() } else { c.label_zh.clone() },
                )
            })
            .collect()
    }
}

fn reading_font_current_label(settings: &AppSettings, lang: ResolvedLang) -> String {
    let cur = settings.reading_typography.resolved_font_family();
    for (id, lbl) in reading_font_choices(lang) {
        if id == cur {
            return lbl;
        }
    }
    if lang == ResolvedLang::EnUs {
        "Noto Sans".into()
    } else {
        "默认黑体".into()
    }
}

fn reading_font_size_label(sz: f32, lang: ResolvedLang) -> String {
    let pt = sz.round() as i32;
    if pt == 18 {
        if lang == ResolvedLang::EnUs {
            "18 pt (Default)".into()
        } else {
            "18 pt（标准）".into()
        }
    } else {
        format!("{pt} pt")
    }
}

fn reading_note_display_label(mode: ReadingNoteDisplay, lang: ResolvedLang) -> &'static str {
    let is_en = lang == ResolvedLang::EnUs;
    match mode {
        ReadingNoteDisplay::ClickPopup => if is_en { "Floating Popup" } else { "气泡浮窗" },
        ReadingNoteDisplay::RightMargin => if is_en { "Right Margin" } else { "右侧伴读" },
    }
}

fn settings_sub_group(ui: &mut Ui, pal: &ThemePalette, title: &str, top_space: f32) {
    if top_space > 0.0 {
        ui.add_space(top_space);
    }
    ui.label(RichText::new(title).font(caption()).color(pal.ink_muted));
    ui.add_space(4.0);
}

#[allow(clippy::too_many_arguments)]
fn show_reading_settings(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
    open_dd: Option<SettingsDropdownKind>,
    dd_trigger: &mut Option<ActiveSettingsDropdown>,
) {
    let t = strings(lang);
    let is_en = lang == ResolvedLang::EnUs;

    // Group 1: PDF / Fixed-Layout Defaults
    settings_sub_group(ui, pal, if is_en { "PDF & Layout" } else { "PDF 与原版视图" }, 0.0);
    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::DefaultFit,
        t.set_default_fit,
        "",
        default_fit_label(settings.default_fit, lang),
        None,
        open_dd == Some(SettingsDropdownKind::DefaultFit),
        dd_trigger,
    );
    flat_divider(ui, pal);

    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::DefaultLayout,
        t.set_default_layout,
        "",
        default_layout_label(settings.default_layout, lang),
        None,
        open_dd == Some(SettingsDropdownKind::DefaultLayout),
        dd_trigger,
    );
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "cover_alone",
        t.set_cover_alone,
        t.set_cover_alone_desc,
        &mut settings.cover_page_alone,
    ) {
        outcome.layout_changed = true;
        outcome.settings_dirty = true;
    }

    // Group 2: Reading Mode Defaults (concise & scannable)
    settings_sub_group(ui, pal, if is_en { "Reading Mode" } else { "阅读模式默认排版" }, 14.0);
    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::ReadingLayout,
        if is_en { "Default Column Layout" } else { "阅读模式分栏" },
        "",
        reading_layout_label(settings.reading_typography.layout, lang),
        None,
        open_dd == Some(SettingsDropdownKind::ReadingLayout),
        dd_trigger,
    );
    flat_divider(ui, pal);

    let font_lbl = reading_font_current_label(settings, lang);
    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::ReadingFont,
        if is_en { "Default Typeface" } else { "默认阅读字体" },
        "",
        &font_lbl,
        None,
        open_dd == Some(SettingsDropdownKind::ReadingFont),
        dd_trigger,
    );
    flat_divider(ui, pal);

    let fs_lbl = reading_font_size_label(settings.reading_typography.font_size, lang);
    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::ReadingFontSize,
        if is_en { "Default Text Size" } else { "默认阅读字号" },
        "",
        &fs_lbl,
        None,
        open_dd == Some(SettingsDropdownKind::ReadingFontSize),
        dd_trigger,
    );
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "auto_immersive",
        if is_en { "Auto-Immersive Reading" } else { "自动沉浸式阅读" },
        if is_en {
            "Smoothly hide top tabs and toolbar while reading; hover the top edge to reveal"
        } else {
            "开始阅读翻页时平滑收起顶部标签栏与工具栏，鼠标移至顶部唤出"
        },
        &mut settings.auto_immersive,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "first_line_indent",
        if is_en { "First-Line Paragraph Indent" } else { "段落首行缩进" },
        if is_en {
            "Indent the first line of each body paragraph by 2 em in Reading Mode"
        } else {
            "在阅读模式中为正文段落自动添加两字首行缩进"
        },
        &mut settings.reading_typography.first_line_indent,
    ) {
        outcome.settings_dirty = true;
    }

    // Group 3: Session, Copy & Workspace Behavior
    settings_sub_group(ui, pal, if is_en { "Behavior & Files" } else { "会话与交互" }, 14.0);
    if toggle_row(
        ui,
        pal,
        "remember_page",
        t.set_remember_page,
        t.set_remember_page_desc,
        &mut settings.remember_last_page,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "restore_session",
        t.set_restore_session,
        t.set_restore_session_desc,
        &mut settings.restore_last_session,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "smart_copy",
        t.set_smart_copy,
        t.set_smart_copy_desc,
        &mut settings.smart_copy_text,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    selection_lookup_block(ui, pal, settings, lang, outcome, open_dd, dd_trigger);
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "auto_reload",
        t.set_auto_reload,
        t.set_auto_reload_desc,
        &mut settings.auto_reload_modified,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "default_sidebar",
        t.set_open_sidebar,
        "",
        &mut settings.open_sidebar_by_default,
    ) {
        outcome.settings_dirty = true;
    }
}

fn lookup_presets(lang: ResolvedLang) -> [(&'static str, &'static str); 4] {
    let is_en = lang == ResolvedLang::EnUs;
    [
        (if is_en { "Off" } else { "关闭" }, ""),
        ("DeepL", "https://www.deepl.com/translator#en/zh/{text}"),
        (
            if is_en { "Cambridge" } else { "剑桥词典" },
            "https://dictionary.cambridge.org/dictionary/english-chinese-simplified/{text}",
        ),
        ("Google Scholar", "https://scholar.google.com/scholar?q={text}"),
    ]
}

fn selection_lookup_current_label(settings: &AppSettings, lang: ResolvedLang) -> &'static str {
    let is_en = lang == ResolvedLang::EnUs;
    let url = settings.selection_lookup_url.trim();
    for (lbl, preset_url) in lookup_presets(lang) {
        if url == preset_url {
            return lbl;
        }
    }
    if is_en { "Custom URL" } else { "自定义网址" }
}

#[allow(clippy::too_many_arguments)]
fn selection_lookup_block(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
    open_dd: Option<SettingsDropdownKind>,
    dd_trigger: &mut Option<ActiveSettingsDropdown>,
) {
    let t = strings(lang);
    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::SelectionLookup,
        t.set_selection_lookup,
        t.set_selection_lookup_desc,
        selection_lookup_current_label(settings, lang),
        None,
        open_dd == Some(SettingsDropdownKind::SelectionLookup),
        dd_trigger,
    );

    if !settings.selection_lookup_url.trim().is_empty() {
        let w = ui.available_width();
        let (box_r, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
        ui.painter().rect_filled(box_r, CONTROL_RADIUS, pal.bg_input);
        ui.painter().rect_stroke(
            box_r,
            CONTROL_RADIUS,
            Stroke::new(0.75, pal.line_hair),
            StrokeKind::Inside,
        );
        let inner = box_r.shrink2(Vec2::new(10.0, 4.0));
        let edit = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add_sized(
                        inner.size(),
                        TextEdit::singleline(&mut settings.selection_lookup_url)
                            .id_salt("settings_sel_lookup_url")
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .vertical_align(Align::Center)
                            .font(caption())
                            .text_color(pal.ink_primary)
                            .hint_text(if lang == ResolvedLang::EnUs {
                                "URL template with {text} placeholder, e.g. https://…?q={text}"
                            } else {
                                "支持 {text} 占位符，例如 https://…?q={text}"
                            }),
                    )
                },
            )
            .inner;
        if edit.changed() {
            outcome.settings_dirty = true;
        }
        ui.add_space(12.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn show_appearance_settings(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
    open_dd: Option<SettingsDropdownKind>,
    dd_trigger: &mut Option<ActiveSettingsDropdown>,
) {
    let t = strings(lang);
    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::AppLanguage,
        t.set_language,
        t.set_language_desc,
        settings.language.label(lang),
        None,
        open_dd == Some(SettingsDropdownKind::AppLanguage),
        dd_trigger,
    );
    flat_divider(ui, pal);

    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::PageGap,
        t.set_page_gap,
        "",
        settings.page_gap.label_for(lang),
        None,
        open_dd == Some(SettingsDropdownKind::PageGap),
        dd_trigger,
    );
    flat_divider(ui, pal);

    visual_theme_cards(ui, pal, settings, lang, outcome);
    flat_divider(ui, pal);

    // Unified Paper Tone & Theme Sync block: toggling Follow Theme locks & reflects on the Paper Tone cards directly below
    if toggle_row(
        ui,
        pal,
        "page_follows_theme",
        t.set_paper_follows_theme,
        t.set_paper_follows_theme_desc,
        &mut settings.page_follows_theme,
    ) {
        settings.theme_sync_prompted = true;
        if settings.page_follows_theme {
            settings.paper_tone = match settings.app_theme {
                AppTheme::Light => PaperTone::PureWhite,
                AppTheme::Dark => PaperTone::NightInvert,
            };
            outcome.tone_changed = true;
        }
        outcome.settings_dirty = true;
    }

    visual_paper_tone_cards(ui, pal, settings, lang, outcome);
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "reduce_motion",
        t.set_reduce_motion,
        t.set_reduce_motion_desc,
        &mut settings.reduce_motion,
    ) {
        outcome.settings_dirty = true;
    }
}

fn section_block_header(ui: &mut Ui, pal: &ThemePalette, title: &str, desc: &str) {
    ui.add_space(10.0);
    ui.label(
        RichText::new(title)
            .font(FontId::proportional(14.0))
            .color(pal.ink_primary),
    );
    if !desc.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new(desc).font(caption()).color(pal.ink_muted));
    }
    ui.add_space(8.0);
}

fn paint_visual_card_shell(
    ui: &mut Ui,
    pal: &ThemePalette,
    rect: Rect,
    selected: bool,
    hov: f32,
) {
    let p = ui.painter();
    // Inactive: transparent (no fill color, no border stroke).
    // Hover: subtle neutral gray fill only (no stroke).
    // Selected: subtle gray fill + delicate blue accent stroke.
    if selected {
        p.rect_filled(rect, CONTROL_RADIUS, pal.hover_gray);
        p.rect_stroke(
            rect,
            CONTROL_RADIUS,
            Stroke::new(1.15, with_alpha_factor(pal.brand_accent, 0.72)),
            StrokeKind::Inside,
        );
    } else if hov > 0.01 {
        p.rect_filled(
            rect,
            CONTROL_RADIUS,
            with_alpha_factor(pal.hover_gray, hov),
        );
    }
}

fn visual_theme_cards(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
) {
    let t = strings(lang);
    section_block_header(ui, pal, t.set_theme, "");
    let w = ui.available_width();
    let gap = 10.0;
    let card_w = ((w - gap) * 0.5).max(120.0);
    let card_h = 84.0;
    let (row_r, _) = ui.allocate_exact_size(Vec2::new(w, card_h), Sense::hover());

    for (idx, (theme, lbl)) in [
        (AppTheme::Light, t.set_theme_light),
        (AppTheme::Dark, t.set_theme_dark),
    ]
    .into_iter()
    .enumerate()
    {
        let cr = Rect::from_min_size(
            Pos2::new(row_r.left() + idx as f32 * (card_w + gap), row_r.top()),
            Vec2::new(card_w, card_h),
        );
        let resp = ui
            .interact(cr, Id::new(("vis_theme_card", idx)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hov = ui.ctx().animate_bool_with_time(
            Id::new(("vis_theme_hov", idx)),
            resp.hovered(),
            0.10,
        );
        let selected = settings.app_theme == theme;
        paint_visual_card_shell(ui, pal, cr, selected, hov);

        // Miniature window preview inside card
        let is_dark = theme == AppTheme::Dark;
        let win_r = Rect::from_min_max(
            Pos2::new(cr.left() + 10.0, cr.top() + 9.0),
            Pos2::new(cr.right() - 10.0, cr.bottom() - 26.0),
        );
        let p = ui.painter();
        let win_bg = if is_dark {
            Color32::from_gray(20)
        } else {
            Color32::from_gray(244)
        };
        let sb_bg = if is_dark {
            Color32::from_gray(34)
        } else {
            Color32::from_gray(236)
        };
        let sheet_bg = if is_dark {
            Color32::from_gray(28)
        } else {
            Color32::WHITE
        };
        let line_ink = if is_dark {
            Color32::from_gray(165)
        } else {
            Color32::from_gray(135)
        };
        p.rect_filled(win_r, CONTROL_RADIUS, win_bg);
        let sb_r = Rect::from_min_max(
            win_r.min,
            Pos2::new(win_r.left() + win_r.width() * 0.25, win_r.bottom()),
        );
        p.rect_filled(sb_r, CONTROL_RADIUS, sb_bg);
        let page_r = Rect::from_min_max(
            Pos2::new(sb_r.right() + 8.0, win_r.top() + 6.0),
            Pos2::new(win_r.right() - 8.0, win_r.bottom() - 5.0),
        );
        p.rect_filled(page_r, MICRO_RADIUS, sheet_bg);
        for li in 0..3 {
            let ly = page_r.top() + 7.0 + li as f32 * 7.5;
            if ly < page_r.bottom() - 3.0 {
                let lw = page_r.width() * if li == 2 { 0.48 } else { 0.72 };
                p.line_segment(
                    [Pos2::new(page_r.left() + 7.0, ly), Pos2::new(page_r.left() + 7.0 + lw, ly)],
                    Stroke::new(1.5, line_ink),
                );
            }
        }
        p.rect_stroke(
            win_r,
            CONTROL_RADIUS,
            Stroke::new(0.75, pal.line_hair),
            StrokeKind::Inside,
        );

        // Label + active indicator
        p.text(
            Pos2::new(cr.left() + 12.0, cr.bottom() - 13.5),
            Align2::LEFT_CENTER,
            lbl,
            caption(),
            if selected { pal.ink_primary } else { pal.ink_secondary },
        );
        if selected {
            paint_thin_checkmark(
                p,
                Pos2::new(cr.right() - 15.0, cr.bottom() - 13.5),
                pal.accent_ink,
            );
        }

        if resp.clicked() {
            settings.app_theme = theme;
            if settings.page_follows_theme {
                settings.paper_tone = match theme {
                    AppTheme::Light => PaperTone::PureWhite,
                    AppTheme::Dark => PaperTone::NightInvert,
                };
                outcome.tone_changed = true;
            }
            outcome.theme_changed = true;
            outcome.settings_dirty = true;
        }
    }
    ui.add_space(10.0);
}

fn visual_paper_tone_cards(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
) {
    let t = strings(lang);
    let is_en = lang == ResolvedLang::EnUs;
    let locked = settings.page_follows_theme;
    let auto_tone = match settings.app_theme {
        AppTheme::Light => PaperTone::PureWhite,
        AppTheme::Dark => PaperTone::NightInvert,
    };
    let effective_tone = if locked { auto_tone } else { settings.paper_tone };
    if locked {
        ui.add_space(2.0);
    } else {
        section_block_header(ui, pal, t.set_paper_tone, t.set_paper_tone_desc);
    }
    let w = ui.available_width();
    let gap = 8.0;
    let card_w = ((w - gap * 3.0) / 4.0).max(76.0);
    let card_h = 84.0;
    let (row_r, _) = ui.allocate_exact_size(Vec2::new(w, card_h), Sense::hover());

    for (idx, tone) in PaperTone::ALL.into_iter().enumerate() {
        let cr = Rect::from_min_size(
            Pos2::new(row_r.left() + idx as f32 * (card_w + gap), row_r.top()),
            Vec2::new(card_w, card_h),
        );
        let resp = if locked {
            ui.interact(cr, Id::new(("vis_tone_card", idx)), Sense::hover())
        } else {
            ui.interact(cr, Id::new(("vis_tone_card", idx)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
        };
        let hov = ui.ctx().animate_bool_with_time(
            Id::new(("vis_tone_hov", idx)),
            !locked && resp.hovered(),
            0.10,
        );
        let selected = effective_tone == tone;
        let dim = if locked && !selected { 0.48 } else if locked { 0.82 } else { 1.0 };
        if locked {
            let p = ui.painter();
            if selected {
                p.rect_filled(cr, CONTROL_RADIUS, with_alpha_factor(pal.hover_gray, 0.7));
                p.rect_stroke(
                    cr,
                    CONTROL_RADIUS,
                    Stroke::new(1.0, with_alpha_factor(pal.brand_accent, 0.42)),
                    StrokeKind::Inside,
                );
            }
        } else {
            paint_visual_card_shell(ui, pal, cr, selected, hov);
        }

        let paper_r = Rect::from_min_max(
            Pos2::new(cr.left() + 8.0, cr.top() + 8.0),
            Pos2::new(cr.right() - 8.0, cr.bottom() - 25.0),
        );
        let fill = with_alpha_factor(page_paper_fill(tone), dim);
        let is_night = tone == PaperTone::NightInvert;
        let heading_ink = with_alpha_factor(
            if is_night {
                Color32::from_gray(236)
            } else {
                Color32::from_gray(38)
            },
            dim,
        );
        let body_ink = with_alpha_factor(
            if is_night {
                Color32::from_gray(146)
            } else {
                Color32::from_gray(152)
            },
            dim,
        );
        let p = ui.painter();
        p.rect_filled(paper_r, MICRO_RADIUS, fill);
        p.rect_stroke(
            paper_r,
            MICRO_RADIUS,
            Stroke::new(HAIRLINE_WIDTH, pal.line_hair),
            StrokeKind::Inside,
        );
        // Simulated typography lines + subtle highlight accent
        p.line_segment(
            [
                Pos2::new(paper_r.left() + 8.0, paper_r.top() + 9.0),
                Pos2::new(paper_r.left() + paper_r.width() * 0.56, paper_r.top() + 9.0),
            ],
            Stroke::new(2.0, heading_ink),
        );
        let hl_r = Rect::from_min_size(
            Pos2::new(paper_r.left() + 8.0, paper_r.top() + 15.5),
            Vec2::new(paper_r.width() * 0.68, 5.0),
        );
        p.rect_filled(
            hl_r,
            MICRO_RADIUS,
            with_alpha_factor(
                Color32::from_rgba_unmultiplied(245, 194, 66, if is_night { 72 } else { 96 }),
                dim,
            ),
        );
        for li in 0..2 {
            let ly = paper_r.top() + 25.0 + li as f32 * 6.5;
            if ly < paper_r.bottom() - 3.0 {
                let lw = paper_r.width() * if li == 1 { 0.52 } else { 0.74 };
                p.line_segment(
                    [
                        Pos2::new(paper_r.left() + 8.0, ly),
                        Pos2::new(paper_r.left() + 8.0 + lw, ly),
                    ],
                    Stroke::new(1.3, body_ink),
                );
            }
        }

        let label_col = if locked {
            if selected {
                pal.ink_secondary
            } else {
                with_alpha_factor(pal.ink_muted, 0.72)
            }
        } else if selected {
            pal.ink_primary
        } else {
            pal.ink_secondary
        };
        p.text(
            Pos2::new(cr.left() + 9.0, cr.bottom() - 13.0),
            Align2::LEFT_CENTER,
            tone.label_for(lang),
            caption(),
            label_col,
        );
        if selected {
            if locked {
                let tag = if is_en { "Auto" } else { "跟随" };
                p.text(
                    Pos2::new(cr.right() - 8.0, cr.bottom() - 13.0),
                    Align2::RIGHT_CENTER,
                    tag,
                    FontId::proportional(10.5),
                    with_alpha_factor(pal.accent_ink, 0.85),
                );
            } else {
                paint_thin_checkmark(
                    p,
                    Pos2::new(cr.right() - 12.0, cr.bottom() - 13.0),
                    pal.accent_ink,
                );
            }
        }

        if !locked && resp.clicked() {
            settings.paper_tone = tone;
            outcome.tone_changed = true;
            outcome.settings_dirty = true;
        }
    }
    ui.add_space(10.0);
}

#[allow(clippy::too_many_arguments)]
fn show_annotation_settings(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
    open_dd: Option<SettingsDropdownKind>,
    dd_trigger: &mut Option<ActiveSettingsDropdown>,
) {
    let t = strings(lang);
    let r = setting_row(
        ui,
        pal,
        t.set_default_anno_color,
        t.set_default_anno_color_desc,
        168.0,
    );
    let swatch_area = Rect::from_min_max(Pos2::new(r.right() - 168.0, r.top()), r.max);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(swatch_area)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            for color in AnnoColor::ALL.into_iter().rev() {
                let (cr, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                let hov = ui.ctx().animate_bool_with_time(
                    Id::new(("s_col", color.name())),
                    resp.hovered(),
                    0.10,
                );
                let active = settings.default_anno_color == color;
                let rad = 6.5 + hov * 1.3;
                if active {
                    ui.painter()
                        .circle_stroke(cr.center(), 10.0, Stroke::new(1.5, color.stroke()));
                }
                ui.painter().circle_filled(cr.center(), rad, color.swatch());
                if resp.on_hover_text(color.name_for(lang)).clicked() {
                    settings.default_anno_color = color;
                    outcome.settings_dirty = true;
                }
            }
        },
    );
    flat_divider(ui, pal);

    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::StrokeWidth,
        t.set_default_stroke,
        t.set_default_stroke_desc,
        stroke_width_label(settings.default_stroke_width, lang),
        None,
        open_dd == Some(SettingsDropdownKind::StrokeWidth),
        dd_trigger,
    );
    flat_divider(ui, pal);

    dropdown_row(
        ui,
        pal,
        SettingsDropdownKind::ReadingNoteDisplay,
        if lang == ResolvedLang::EnUs {
            "Reading Mode Note Display"
        } else {
            "阅读模式批注展示"
        },
        if lang == ResolvedLang::EnUs {
            "Choose floating popups or quiet right-margin notes while reading"
        } else {
            "选择在阅读模式中以气泡浮窗或右侧伴读栏显示批注"
        },
        reading_note_display_label(settings.reading_typography.note_display, lang),
        None,
        open_dd == Some(SettingsDropdownKind::ReadingNoteDisplay),
        dd_trigger,
    );
    flat_divider(ui, pal);

    // Put high-frequency toggles ABOVE the long sticky-note style customizer so users see them immediately!
    if toggle_row(
        ui,
        pal,
        "sel_pop",
        t.set_selection_popover,
        t.set_selection_popover_desc,
        &mut settings.show_selection_popover,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    if toggle_row(
        ui,
        pal,
        "auto_save",
        t.set_auto_save,
        t.set_auto_save_desc,
        &mut settings.auto_save_annotations,
    ) {
        outcome.settings_dirty = true;
    }
    flat_divider(ui, pal);

    visual_sticky_note_customizer(ui, pal, settings, lang, outcome);
}

fn visual_sticky_note_customizer(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
) {
    let t = strings(lang);
    let is_en = lang == ResolvedLang::EnUs;
    let color = settings.default_anno_color;
    let style = settings.margin_note_style;

    // Header + active preset badge + Light/Black-Cardstock paper preview switch
    ui.add_space(10.0);
    let preview_dark_id = Id::new("settings_note_preview_dark");
    let mut preview_dark: bool = ui
        .ctx()
        .data(|d| d.get_temp(preview_dark_id))
        .unwrap_or(settings.paper_tone == PaperTone::NightInvert);

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new(t.set_note_preset)
                        .font(FontId::proportional(14.0))
                        .color(pal.ink_primary),
                );
                let badge_lbl = MarginNotePreset::match_style(style)
                    .map(|p| p.short_label_for(lang))
                    .unwrap_or(t.note_preset_custom);
                let bw = ui
                    .painter()
                    .layout_no_wrap(badge_lbl.to_owned(), caption(), pal.accent_ink)
                    .size()
                    .x
                    + 14.0;
                let (br, _) = ui.allocate_exact_size(Vec2::new(bw, 20.0), Sense::hover());
                ui.painter()
                    .rect_filled(br, CONTROL_RADIUS, pal.brand_accent_soft);
                ui.painter().text(
                    br.center(),
                    Align2::CENTER_CENTER,
                    badge_lbl,
                    caption(),
                    pal.accent_ink,
                );
            });
            if !t.set_note_preset_desc.is_empty() {
                ui.label(
                    RichText::new(t.set_note_preset_desc)
                        .font(caption())
                        .color(pal.ink_muted),
                );
            }
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let sw_w = if is_en { 112.0 } else { 96.0 };
            let (sr, _) = ui.allocate_exact_size(Vec2::new(sw_w, 24.0), Sense::hover());
            ui.painter()
                .rect_filled(sr, POPOVER_ITEM_RADIUS, pal.bg_subtle);
            let half_w = (sr.width() - 4.0) * 0.5;
            for (bi, (is_d, lbl)) in [
                (false, if is_en { "Light" } else { "白纸" }),
                (true, if is_en { "Card" } else { "黑卡" }),
            ]
            .into_iter()
            .enumerate()
            {
                let br = Rect::from_min_size(
                    Pos2::new(sr.left() + 2.0 + bi as f32 * half_w, sr.top() + 2.0),
                    Vec2::new(half_w, sr.height() - 4.0),
                );
                let resp = ui
                    .interact(br, Id::new(("note_prev_tone", bi)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if preview_dark == is_d {
                    ui.painter().rect_filled(
                        br,
                        CONTROL_RADIUS,
                        if pal.dark { pal.bg_surface } else { pal.bg_popover },
                    );
                }
                ui.painter().text(
                    br.center(),
                    Align2::CENTER_CENTER,
                    lbl,
                    caption(),
                    if preview_dark == is_d {
                        pal.ink_primary
                    } else {
                        pal.ink_muted
                    },
                );
                if resp.clicked() {
                    preview_dark = is_d;
                    ui.ctx().data_mut(|d| d.insert_temp(preview_dark_id, preview_dark));
                }
            }
        });
    });

    ui.add_space(8.0);

    // 1) Pure Live Sticky-Note Stage (ONLY the sticky note + encouraging quote inside!)
    let stage_w = ui.available_width();
    let stage_h = 108.0;
    let (stage_r, _) = ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());
    let paper_bg = if preview_dark {
        Color32::from_rgb(23, 23, 23)
    } else {
        Color32::WHITE
    };
    {
        let p = ui.painter();
        p.rect_filled(stage_r, POPOVER_ITEM_RADIUS, paper_bg);
        p.rect_stroke(
            stage_r,
            POPOVER_ITEM_RADIUS,
            Stroke::new(0.75, pal.line_hair),
            StrokeKind::Inside,
        );

        let z = 1.08;
        let insets = sticky_note_insets(style, z);
        let np = sticky_note_palette(color, preview_dark);
        let font_sz = 11.5 * z;
        let line_height = font_sz * 1.40;
        let note_w = 252.0f32.min(stage_w - 44.0);
        let text_max_w = (note_w - insets.left - insets.right).max(40.0);

        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = text_max_w;
        job.append(
            t.note_preview_quote,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(font_sz),
                color: np.ink_primary,
                line_height: Some(line_height),
                ..Default::default()
            },
        );
        let galley = p.layout_job(job);
        let note_h = (insets.top + insets.bottom + galley.size().y).max(52.0);
        let note_rect = Rect::from_center_size(stage_r.center(), Vec2::new(note_w, note_h));

        paint_sticky_note_backdrop(
            p,
            note_rect,
            42,
            color,
            style,
            z,
            paper_bg,
            preview_dark,
            0.0,
            false,
            false,
            line_height,
        );
        p.galley(
            Pos2::new(note_rect.left() + insets.left, note_rect.top() + insets.top),
            galley,
            np.ink_primary,
        );
        paint_sticky_note_foreground(p, note_rect, color, style, z, preview_dark);
    }

    ui.add_space(10.0);

    // 2) 8 Curated Preset Visual Cards (4 cols x 2 rows, synced to White Paper / Black Cardstock!)
    let cols = 4usize;
    let gap = 8.0;
    let card_w = ((stage_w - gap * (cols as f32 - 1.0)) / cols as f32).max(72.0);
    let card_h = 68.0;
    for row in 0..2 {
        let (rr, _) = ui.allocate_exact_size(Vec2::new(stage_w, card_h), Sense::hover());
        for col_idx in 0..cols {
            let idx = row * cols + col_idx;
            let preset = MarginNotePreset::ALL[idx];
            let p_style = preset.style();
            let cr = Rect::from_min_size(
                Pos2::new(rr.left() + col_idx as f32 * (card_w + gap), rr.top()),
                Vec2::new(card_w, card_h),
            );
            let resp = ui
                .interact(cr, Id::new(("vis_note_preset", idx)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(preset.label_for(lang));
            let hov = ui.ctx().animate_bool_with_time(
                Id::new(("vis_note_preset_hov", idx)),
                resp.hovered(),
                0.10,
            );
            let selected = style == p_style;
            paint_mini_note_card(
                ui,
                pal,
                cr,
                p_style,
                color,
                preview_dark,
                selected,
                hov,
                0.58,
                7.2,
                true,
                idx as u64 + 7,
                preset.short_label_for(lang),
            );
            if resp.clicked() {
                settings.margin_note_style = p_style;
                outcome.settings_dirty = true;
            }
        }
        if row == 0 {
            ui.add_space(6.0);
        }
    }

    ui.add_space(12.0);

    // 3) 4-Dimension True Visual Miniature Grids (each option rendered with real sticky-note engine!)
    visual_note_dim_cards(
        ui,
        pal,
        "paper",
        t.set_note_paper,
        &NotePaperStyle::ALL,
        5,
        settings.margin_note_style.paper,
        color,
        preview_dark,
        0.66,
        7.8,
        false,
        |opt| opt.label_for(lang),
        |opt| MarginNoteStyle {
            paper: opt,
            pattern: NotePatternStyle::Blank,
            fastener: NoteFastenerStyle::None,
            embellishment: NoteEmbellishmentStyle::None,
        },
        |opt| {
            settings.margin_note_style.paper = opt;
            outcome.settings_dirty = true;
        },
    );
    ui.add_space(10.0);

    visual_note_dim_cards(
        ui,
        pal,
        "pattern",
        t.set_note_pattern,
        &NotePatternStyle::ALL,
        4,
        settings.margin_note_style.pattern,
        color,
        preview_dark,
        0.66,
        7.5,
        false,
        |opt| opt.label_for(lang),
        |opt| MarginNoteStyle {
            paper: NotePaperStyle::Flat,
            pattern: opt,
            fastener: NoteFastenerStyle::None,
            embellishment: NoteEmbellishmentStyle::None,
        },
        |opt| {
            settings.margin_note_style.pattern = opt;
            outcome.settings_dirty = true;
        },
    );
    ui.add_space(10.0);

    visual_note_dim_cards(
        ui,
        pal,
        "fastener",
        t.set_note_fastener,
        &NoteFastenerStyle::ALL,
        3,
        settings.margin_note_style.fastener,
        color,
        preview_dark,
        0.74,
        8.0,
        false,
        |opt| opt.label_for(lang),
        |opt| MarginNoteStyle {
            paper: NotePaperStyle::Flat,
            pattern: NotePatternStyle::Blank,
            fastener: opt,
            embellishment: NoteEmbellishmentStyle::None,
        },
        |opt| {
            settings.margin_note_style.fastener = opt;
            outcome.settings_dirty = true;
        },
    );
    ui.add_space(10.0);

    visual_note_dim_cards(
        ui,
        pal,
        "embellish",
        t.set_note_embellishment,
        &NoteEmbellishmentStyle::ALL,
        3,
        settings.margin_note_style.embellishment,
        color,
        preview_dark,
        0.86,
        8.5,
        false,
        |opt| opt.label_for(lang),
        |opt| MarginNoteStyle {
            paper: NotePaperStyle::Flat,
            pattern: NotePatternStyle::Blank,
            fastener: NoteFastenerStyle::None,
            embellishment: opt,
        },
        |opt| {
            settings.margin_note_style.embellishment = opt;
            outcome.settings_dirty = true;
        },
    );
    ui.add_space(10.0);
}

#[allow(clippy::too_many_arguments)]
fn paint_mini_note_card(
    ui: &mut Ui,
    pal: &ThemePalette,
    cr: Rect,
    sample_style: MarginNoteStyle,
    color: AnnoColor,
    preview_dark: bool,
    selected: bool,
    hov: f32,
    mz: f32,
    line_height: f32,
    show_text_lines: bool,
    seed: u64,
    label: &str,
) {
    paint_visual_card_shell(ui, pal, cr, selected, hov);

    // Subtle recessed paper stage inside card so Black Cardstock & Light Washi both read authentically
    let well_r = Rect::from_min_max(
        Pos2::new(cr.left() + 6.0, cr.top() + 6.0),
        Pos2::new(cr.right() - 6.0, cr.bottom() - 22.0),
    );
    let well_bg = if preview_dark {
        Color32::from_rgb(24, 24, 24)
    } else {
        Color32::from_rgb(252, 252, 252)
    };
    let p = ui.painter();
    p.rect_filled(well_r, MICRO_RADIUS, well_bg);
    if preview_dark != pal.dark {
        p.rect_stroke(
            well_r,
            MICRO_RADIUS,
            Stroke::new(0.6, pal.line_hair),
            StrokeKind::Inside,
        );
    }

    let mini_w = (well_r.width() - 18.0).clamp(44.0, 96.0);
    let mini_h = (well_r.height() - 10.0).clamp(24.0, 32.0);
    let mini_r = Rect::from_center_size(well_r.center(), Vec2::new(mini_w, mini_h));

    paint_sticky_note_backdrop(
        p,
        mini_r,
        seed,
        color,
        sample_style,
        mz,
        well_bg,
        preview_dark,
        hov,
        selected,
        false,
        line_height,
    );
    if show_text_lines {
        let m_insets = sticky_note_insets(sample_style, mz);
        let m_np = sticky_note_palette(color, preview_dark);
        let tx0 = mini_r.left() + m_insets.left;
        let tx1 = (mini_r.right() - m_insets.right).max(tx0 + 8.0);
        let ty0 = mini_r.top() + m_insets.top + 2.5;
        p.line_segment(
            [Pos2::new(tx0, ty0), Pos2::new(tx1, ty0)],
            Stroke::new(1.1, with_alpha_factor(m_np.ink_primary, 0.55)),
        );
        if ty0 + 5.5 < mini_r.bottom() - m_insets.bottom {
            p.line_segment(
                [
                    Pos2::new(tx0, ty0 + 5.5),
                    Pos2::new(tx0 + (tx1 - tx0) * 0.65, ty0 + 5.5),
                ],
                Stroke::new(1.0, with_alpha_factor(m_np.ink_secondary, 0.45)),
            );
        }
    }
    paint_sticky_note_foreground(p, mini_r, color, sample_style, mz, preview_dark);

    let shown = truncate_to_width(p, label, &caption(), (cr.width() - 10.0).max(20.0));
    p.text(
        Pos2::new(cr.center().x, cr.bottom() - 11.0),
        Align2::CENTER_CENTER,
        shown,
        caption(),
        if selected { pal.ink_primary } else { pal.ink_secondary },
    );
}

#[allow(clippy::too_many_arguments)]
fn visual_note_dim_cards<T: Copy + PartialEq>(
    ui: &mut Ui,
    pal: &ThemePalette,
    id_ns: &str,
    group_label: &str,
    options: &[T],
    cols: usize,
    current: T,
    color: AnnoColor,
    preview_dark: bool,
    mz: f32,
    line_height: f32,
    show_text_lines: bool,
    label_fn: impl Fn(T) -> &'static str,
    style_fn: impl Fn(T) -> MarginNoteStyle,
    mut on_pick: impl FnMut(T),
) {
    ui.label(
        RichText::new(group_label)
            .font(caption())
            .color(pal.ink_secondary),
    );
    ui.add_space(5.0);
    let w = ui.available_width();
    let gap = 8.0;
    let card_w = ((w - gap * (cols as f32 - 1.0)) / cols as f32).max(64.0);
    let card_h = 64.0;
    let rows = options.len().div_ceil(cols);

    for row in 0..rows {
        let (rr, _) = ui.allocate_exact_size(Vec2::new(w, card_h), Sense::hover());
        for col_idx in 0..cols {
            let idx = row * cols + col_idx;
            let Some(&opt) = options.get(idx) else {
                break;
            };
            let lbl = label_fn(opt);
            let cr = Rect::from_min_size(
                Pos2::new(rr.left() + col_idx as f32 * (card_w + gap), rr.top()),
                Vec2::new(card_w, card_h),
            );
            let resp = ui
                .interact(cr, Id::new(("vis_dim_card", id_ns, idx)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(lbl);
            let hov = ui.ctx().animate_bool_with_time(
                Id::new(("vis_dim_card_hov", id_ns, idx)),
                resp.hovered(),
                0.10,
            );
            let selected = current == opt;
            paint_mini_note_card(
                ui,
                pal,
                cr,
                style_fn(opt),
                color,
                preview_dark,
                selected,
                hov,
                mz,
                line_height,
                show_text_lines,
                idx as u64 + 31,
                lbl,
            );
            if resp.clicked() {
                on_pick(opt);
            }
        }
        if row + 1 < rows {
            ui.add_space(6.0);
        }
    }
}

fn show_file_association_settings(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
) {
    let t = strings(lang);
    #[cfg(target_os = "windows")]
    {
        if pill_action_row(
            ui,
            pal,
            "reg_pdf",
            t.set_register_openwith,
            t.set_register_openwith_desc,
            t.set_btn_register,
        ) {
            match register_pdf_association() {
                Ok(()) => {
                    let _ = open_windows_default_apps();
                    outcome.toast = Some(t.toast_registered_ok.to_owned());
                }
                Err(e) => outcome.toast = Some(e),
            }
        }
        flat_divider(ui, pal);

        if pill_action_row(
            ui,
            pal,
            "open_default_apps",
            t.set_win_default_app,
            t.set_win_default_app_desc,
            t.set_btn_open_settings,
        ) {
            if let Err(e) = open_windows_default_apps() {
                outcome.toast = Some(e);
            }
        }
        flat_divider(ui, pal);
    }

    if pill_action_row(
        ui,
        pal,
        "open_log_file",
        t.set_open_log_dir,
        t.set_open_log_dir_desc,
        t.set_btn_open_log,
    ) {
        let log_path = logger::log_file_path();
        if !log_path.exists() {
            logger::write_entry(&log_path, "INFO", "settings", "Diagnostic log initialized");
        }
        if let Err(e) = reveal_in_explorer(&log_path) {
            outcome.toast = Some(e);
        }
    }
    flat_divider(ui, pal);

    let pw_n = settings.saved_passwords.len();
    let (pw_title, pw_desc) = if lang == ResolvedLang::EnUs {
        (
            "Saved PDF Passwords",
            if pw_n == 0 {
                "No saved passwords yet".to_owned()
            } else if cfg!(target_os = "windows") {
                format!("{pw_n} encrypted document password(s) saved locally via Windows DPAPI")
            } else {
                format!("{pw_n} encrypted document password(s) saved locally")
            },
        )
    } else {
        (
            "已记住的文档密码",
            if pw_n == 0 {
                "暂无已记住的加密 PDF 密码".to_owned()
            } else {
                format!("已本地保存 {pw_n} 个加密文档密码")
            },
        )
    };
    if pill_action_row(
        ui,
        pal,
        "clear_saved_pws",
        pw_title,
        &pw_desc,
        t.set_btn_clear,
    ) {
        let cleared = settings.clear_saved_passwords();
        outcome.settings_dirty = true;
        outcome.toast = Some(if lang == ResolvedLang::EnUs {
            if cleared > 0 {
                format!("Cleared {cleared} saved password(s)")
            } else {
                "No saved passwords to clear".to_owned()
            }
        } else if cleared > 0 {
            format!("已清除 {cleared} 个已保存的文档密码")
        } else {
            "当前没有已保存的文档密码".to_owned()
        });
    }
    flat_divider(ui, pal);

    let (idx_title, idx_desc) = if lang == ResolvedLang::EnUs {
        (
            "Local Full-Text Search Index",
            "Clears regenerable local text search caches only; notes, bookmarks and history stay untouched",
        )
    } else {
        (
            "本地全文搜索索引",
            "仅清理可重建的本地文本检索缓存，不会影响批注、书签或版本历史",
        )
    };
    if pill_action_row(
        ui,
        pal,
        "clear_search_index",
        idx_title,
        idx_desc,
        t.set_btn_clear,
    ) {
        outcome.clear_search_index = true;
    }
}

fn show_shortcuts_reference(ui: &mut Ui, pal: &ThemePalette, lang: ResolvedLang) {
    let pairs: &[(&str, &str)] = if lang == ResolvedLang::EnUs {
        &[
            ("Ctrl + Scroll", "Smooth zoom anchored to cursor (15% – 2000%)"),
            ("Side Buttons / Alt+← →", "Navigate back / forward across jump history"),
            ("Click PDF Link", "Jump to internal citations, TOC, or open external URLs"),
            ("Middle Click", "Toggle smooth gesture auto-scroll"),
            ("Middle / Space + Drag", "Hand-pan across the canvas"),
            ("Drag Top Tabs", "Reorder open document tabs freely"),
            ("Ctrl + O", "Open local documents (PDF / EPUB / MD / TXT / CBZ / Image)"),
            ("Ctrl + K", "Global search (files, categories, #tags, notes & text)"),
            ("Ctrl + F", "Find in current document (Case / Whole Word / Regex)"),
            ("Ctrl + G", "Jump to page number"),
            ("Ctrl + B", "Toggle left library sidebar"),
            ("Ctrl + 1–9", "Jump directly to tab 1–9"),
            ("Ctrl + Tab", "Switch to next tab"),
            ("Ctrl + D", "Toggle bookmark on current page"),
            ("Ctrl + Shift + A", "Show or hide Markup toolbar"),
            ("V / H / U / N / P / E / T / R", "Quick-switch PDF markup tools"),
            ("Ctrl + S", "Save annotations immediately"),
            ("Ctrl + Shift + S", "Capture HD region snapshot to clipboard"),
            ("Ctrl + \\", "Toggle side-by-side Split View"),
            ("Ctrl + M", "Toggle Auto-Crop White Margins"),
            ("Ctrl + 0", "Reset zoom to 100%"),
            ("Ctrl + Shift + T", "Reopen last closed tab"),
            ("Ctrl + P / Ctrl + I", "Print document / View document properties"),
            ("Ctrl + Z / Ctrl + Y", "Undo / Redo annotation"),
            ("F11 / Ctrl + ,", "Immersive Fullscreen / Open Settings"),
        ]
    } else {
        &[
            ("Ctrl + 鼠标滚轮", "以光标为锚点平滑缩放（15% ~ 2000%）"),
            ("鼠标侧键 / Alt + ← →", "在跳转过的阅读位置之间后退 / 前进"),
            ("点击文档内链接", "跳转文内交叉引用、脚注、目录或打开外部网页"),
            ("鼠标中键单击", "手势无级自动滚动（按上下距离调速）"),
            ("鼠标中键 / Space 拖拽", "抓手平移画布"),
            ("拖动顶部标签页", "自由调整多文档标签顺序"),
            ("Ctrl + O", "打开本地文档（PDF / EPUB / MD / TXT / CBZ / 图片）"),
            ("Ctrl + K", "全局搜索（文档、分类、#标签、批注与全文）"),
            ("Ctrl + F", "在本文档中搜索（支持区分大小写 / 全词 / 正则）"),
            ("Ctrl + G", "快速跳转页码"),
            ("Ctrl + B", "展开 / 收起左侧资料库边栏"),
            ("Ctrl + 1–9", "直接切换第 1–9 个标签页"),
            ("Ctrl + Tab", "切换到下一个标签页"),
            ("Ctrl + D", "添加 / 取消当前页书签"),
            ("Ctrl + Shift + A", "展开或收起标注工具"),
            ("V / H / U / N / P / E / T / R", "PDF 画布单键切换标注工具"),
            ("Ctrl + S", "立即保存标注"),
            ("Ctrl + Shift + S", "截取高清区域并复制到剪贴板"),
            ("Ctrl + \\", "开启 / 关闭同窗口左右分屏对照"),
            ("Ctrl + M", "一键裁切 / 恢复页面白边"),
            ("Ctrl + 0", "恢复到 100%"),
            ("Ctrl + Shift + T", "恢复刚关闭的标签页"),
            ("Ctrl + P / Ctrl + I", "打印当前文档 / 查看文档属性"),
            ("Ctrl + Z / Ctrl + Y", "撤销 / 重做标注"),
            ("F11 / Ctrl + ,", "沉浸全屏阅读 / 打开设置"),
        ]
    };
    let keys_font = shortcut_font();
    for (idx, &(key, desc)) in pairs.iter().enumerate() {
        if idx > 0 {
            flat_divider(ui, pal);
        }
        let disp_key = if cfg!(target_os = "macos") {
            key.replace("Ctrl", "Cmd").replace("Alt", "Option")
        } else {
            key.to_owned()
        };
        let w = ui.available_width();
        let key_width = ui
            .painter()
            .layout_no_wrap(disp_key.clone(), keys_font.clone(), pal.ink_muted)
            .size()
            .x;
        let details = ui.painter().layout(
            desc.to_owned(),
            body(),
            pal.ink_primary,
            (w - key_width - 18.0).max(80.0),
        );
        let h = (details.size().y + 20.0).max(42.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter();
        p.galley(
            rect.left_center() - Vec2::new(0.0, details.size().y * 0.5),
            details,
            pal.ink_primary,
        );
        p.text(
            Pos2::new(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            disp_key,
            keys_font.clone(),
            pal.ink_muted,
        );
    }
}

fn show_about_section(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
) {
    let t = strings(lang);
    let is_en = lang == ResolvedLang::EnUs;
    let version = env!("CARGO_PKG_VERSION");

    ui.add_space(16.0);
    // Brand header row
    let avail_w = ui.available_width();
    let (hdr, _) = ui.allocate_exact_size(Vec2::new(avail_w, 56.0), Sense::hover());
    let p = ui.painter();
    paint_icon(
        p,
        Rect::from_center_size(Pos2::new(hdr.left() + 20.0, hdr.center().y), Vec2::splat(34.0)),
        Icon::BrandMark,
        if pal.dark {
            Color32::WHITE
        } else {
            Color32::from_gray(20)
        },
    );
    p.text(
        Pos2::new(hdr.left() + 50.0, hdr.center().y - 10.0),
        Align2::LEFT_CENTER,
        format!("TocoReader  ·  {} v{version}", t.about_version_label),
        heading(16.0),
        pal.ink_primary,
    );
    p.text(
        Pos2::new(hdr.left() + 50.0, hdr.center().y + 12.0),
        Align2::LEFT_CENTER,
        t.about_tagline,
        caption(),
        pal.ink_secondary,
    );

    ui.add_space(12.0);
    flat_divider(ui, pal);

    // Software Update controls
    if pill_action_row(
        ui,
        pal,
        "about_check_updates",
        if is_en { "Software Update" } else { "检查软件更新" },
        &if is_en {
            format!("Current version v{version}")
        } else {
            format!("当前版本 v{version}")
        },
        if is_en { "Check Now" } else { "立即检查" },
    ) {
        outcome.check_updates = true;
    }
    flat_divider(ui, pal);
    if toggle_row(
        ui,
        pal,
        "about_auto_check_updates",
        if is_en {
            "Check for updates automatically"
        } else {
            "启动时自动检查更新"
        },
        if is_en {
            "Notify in the top bar when a new version is available"
        } else {
            "有新版本时在顶部栏提示"
        },
        &mut settings.auto_check_updates,
    ) {
        outcome.settings_dirty = true;
    }

    ui.add_space(12.0);
    flat_divider(ui, pal);
    ui.add_space(14.0);
    ui.label(
        RichText::new(t.about_licenses_title)
            .font(heading(13.5))
            .color(pal.ink_primary),
    );
    ui.add_space(8.0);

    let credits: &[(&str, &str)] = &[
        ("eframe / egui", "MIT / Apache-2.0"),
        ("hayro / vello_cpu", "Apache-2.0 / MIT"),
        ("memmap2 / flate2 / rfd / serde", "MIT / Apache-2.0"),
        ("Noto Sans & Noto Sans SC", "SIL OFL 1.1"),
        ("JetBrains Mono", "SIL OFL 1.1"),
    ];
    for (idx, &(name, lic)) in credits.iter().enumerate() {
        if idx > 0 {
            flat_divider(ui, pal);
        }
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
        let p = ui.painter();
        p.text(
            Pos2::new(r.left(), r.center().y),
            Align2::LEFT_CENTER,
            name,
            body(),
            pal.ink_primary,
        );
        p.text(
            Pos2::new(r.right(), r.center().y),
            Align2::RIGHT_CENTER,
            lic,
            shortcut_font(),
            pal.ink_muted,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn show_filtered_settings(
    ui: &mut Ui,
    pal: &ThemePalette,
    settings: &mut AppSettings,
    lang: ResolvedLang,
    outcome: &mut SettingsOutcome,
    q: &str,
    open_dd: Option<SettingsDropdownKind>,
    dd_trigger: &mut Option<ActiveSettingsDropdown>,
) {
    let t = strings(lang);
    let matches = |haystack: &str| haystack.to_lowercase().contains(q);
    let mut count = 0usize;

    if matches("打开时的缩放方式 缩放 适应宽度 单页 100% default zoom fit width page actual") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::DefaultFit,
            t.set_default_fit,
            "",
            default_fit_label(settings.default_fit, lang),
            None,
            open_dd == Some(SettingsDropdownKind::DefaultFit),
            dd_trigger,
        );
        count += 1;
    }
    if matches("默认页面布局 排版 单页 双页 对开 default page layout continuous spread") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::DefaultLayout,
            t.set_default_layout,
            "",
            default_layout_label(settings.default_layout, lang),
            None,
            open_dd == Some(SettingsDropdownKind::DefaultLayout),
            dd_trigger,
        );
        count += 1;
    }
    if matches("阅读模式分栏 单栏 双栏 自适应 reading mode column layout single two") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::ReadingLayout,
            if lang == ResolvedLang::EnUs { "Default Column Layout" } else { "阅读模式分栏" },
            "",
            reading_layout_label(settings.reading_typography.layout, lang),
            None,
            open_dd == Some(SettingsDropdownKind::ReadingLayout),
            dd_trigger,
        );
        count += 1;
    }
    if matches("默认阅读字体 字体 宋体 黑体 楷体 仿宋 typeface font serif sans") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        let fl = reading_font_current_label(settings, lang);
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::ReadingFont,
            if lang == ResolvedLang::EnUs { "Default Typeface" } else { "默认阅读字体" },
            "",
            &fl,
            None,
            open_dd == Some(SettingsDropdownKind::ReadingFont),
            dd_trigger,
        );
        count += 1;
    }
    if matches("默认阅读字号 字体大小 字号 text font size pt") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        let fsl = reading_font_size_label(settings.reading_typography.font_size, lang);
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::ReadingFontSize,
            if lang == ResolvedLang::EnUs { "Default Text Size" } else { "默认阅读字号" },
            "",
            &fsl,
            None,
            open_dd == Some(SettingsDropdownKind::ReadingFontSize),
            dd_trigger,
        );
        count += 1;
    }
    if matches("自动沉浸式阅读 隐藏顶栏 auto immersive chrome hide bar") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_imm",
            if lang == ResolvedLang::EnUs { "Auto-Immersive Reading" } else { "自动沉浸式阅读" },
            "",
            &mut settings.auto_immersive,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("段落首行缩进 首行缩进 first line paragraph indent") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_indent",
            if lang == ResolvedLang::EnUs { "First-Line Paragraph Indent" } else { "段落首行缩进" },
            "",
            &mut settings.reading_typography.first_line_indent,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("阅读模式批注展示 伴读 气泡 reading mode note display margin popup") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::ReadingNoteDisplay,
            if lang == ResolvedLang::EnUs { "Reading Mode Note Display" } else { "阅读模式批注展示" },
            "",
            reading_note_display_label(settings.reading_typography.note_display, lang),
            None,
            open_dd == Some(SettingsDropdownKind::ReadingNoteDisplay),
            dd_trigger,
        );
        count += 1;
    }
    if matches("封面单独显示 封面 cover page separately") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_cover",
            t.set_cover_alone,
            t.set_cover_alone_desc,
            &mut settings.cover_page_alone,
        ) {
            outcome.layout_changed = true;
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("记住阅读位置 记住上次阅读页码 remember reading position page") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_rem",
            t.set_remember_page,
            t.set_remember_page_desc,
            &mut settings.remember_last_page,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("启动时恢复上次打开的文档 恢复会话 标签页 restore last session tabs launch") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_sess",
            t.set_restore_session,
            t.set_restore_session_desc,
            &mut settings.restore_last_session,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("复制时整理文字 断行 连字符 smart copy text hyphen") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_copy",
            t.set_smart_copy,
            t.set_smart_copy_desc,
            &mut settings.smart_copy_text,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("划词 查词 翻译 deepl 词典 scholar lookup translate") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        selection_lookup_block(ui, pal, settings, lang, outcome, open_dd, dd_trigger);
        count += 1;
    }
    if matches("自动刷新文档 文件更新 自动重载 auto reload modified") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_reload",
            t.set_auto_reload,
            t.set_auto_reload_desc,
            &mut settings.auto_reload_modified,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("打开文档时显示缩略图 侧栏 thumbnails sidebar open") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_sidebar",
            t.set_open_sidebar,
            "",
            &mut settings.open_sidebar_by_default,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("界面语言 语言 中文 英文 跟随系统 language english chinese system") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::AppLanguage,
            t.set_language,
            t.set_language_desc,
            settings.language.label(lang),
            None,
            open_dd == Some(SettingsDropdownKind::AppLanguage),
            dd_trigger,
        );
        count += 1;
    }
    if matches("界面主题 浅色 深色 暗色 夜间 appearance theme light dark") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        visual_theme_cards(ui, pal, settings, lang, outcome);
        count += 1;
    }
    if matches("纸张跟随主题 夜间 反色 paper follows theme") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_follow",
            t.set_paper_follows_theme,
            t.set_paper_follows_theme_desc,
            &mut settings.page_follows_theme,
        ) {
            settings.theme_sync_prompted = true;
            if settings.page_follows_theme {
                settings.paper_tone = match settings.app_theme {
                    AppTheme::Light => PaperTone::PureWhite,
                    AppTheme::Dark => PaperTone::NightInvert,
                };
                outcome.tone_changed = true;
            }
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("纸张颜色 纸张滤镜 护眼 暖纸 白纸 暗夜 paper tone warm night invert") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        visual_paper_tone_cards(ui, pal, settings, lang, outcome);
        count += 1;
    }
    if matches("页面间距 间距 page spacing gap compact comfortable airy") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::PageGap,
            t.set_page_gap,
            "",
            settings.page_gap.label_for(lang),
            None,
            open_dd == Some(SettingsDropdownKind::PageGap),
            dd_trigger,
        );
        count += 1;
    }
    if matches("减弱动态效果 动画 动效 图标 reduce motion animation") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_reduce_motion",
            t.set_reduce_motion,
            t.set_reduce_motion_desc,
            &mut settings.reduce_motion,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("画笔与框线粗细 线宽 标注 stroke width pen") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        dropdown_row(
            ui,
            pal,
            SettingsDropdownKind::StrokeWidth,
            t.set_default_stroke,
            t.set_default_stroke_desc,
            stroke_width_label(settings.default_stroke_width, lang),
            None,
            open_dd == Some(SettingsDropdownKind::StrokeWidth),
            dd_trigger,
        );
        count += 1;
    }
    if matches("页边便签风格 便签 手帐 和纸 胶带 回形针 书钉 活页 印章 折角 note sticky washi journal") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        visual_sticky_note_customizer(ui, pal, settings, lang, outcome);
        count += 1;
    }
    if matches("选中文字后显示快捷工具 划词 浮条 selection floating bar popover") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_selpop",
            t.set_selection_popover,
            t.set_selection_popover_desc,
            &mut settings.show_selection_popover,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    if matches("自动保存标注与书签 自动保存 json auto save annotations") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if toggle_row(
            ui,
            pal,
            "f_autosave",
            t.set_auto_save,
            t.set_auto_save_desc,
            &mut settings.auto_save_annotations,
        ) {
            outcome.settings_dirty = true;
        }
        count += 1;
    }
    #[cfg(target_os = "windows")]
    if matches("打开方式 注册 默认 pdf 关联 register open with default apps") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if pill_action_row(
            ui,
            pal,
            "f_reg",
            t.set_register_openwith,
            t.set_register_openwith_desc,
            t.set_btn_register,
        ) {
            match register_pdf_association() {
                Ok(()) => {
                    let _ = open_windows_default_apps();
                    outcome.toast = Some(t.toast_registered_ok.to_owned());
                }
                Err(e) => outcome.toast = Some(e),
            }
        }
        count += 1;
    }
    if matches("更新 检查更新 自动更新 版本 update release version check") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        let is_en = lang == ResolvedLang::EnUs;
        if pill_action_row(
            ui,
            pal,
            "f_check_updates",
            if is_en { "Software Update" } else { "检查软件更新" },
            if is_en {
                "Check GitHub Releases for a newer version"
            } else {
                "检查 GitHub Releases 是否有新版本"
            },
            if is_en { "Check Now" } else { "立即检查" },
        ) {
            outcome.check_updates = true;
        }
        count += 1;
    }
    if matches("日志 诊断 报错 log diagnostic error") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        if pill_action_row(
            ui,
            pal,
            "f_log",
            t.set_open_log_dir,
            t.set_open_log_dir_desc,
            t.set_btn_open_log,
        ) {
            let log_path = logger::log_file_path();
            if !log_path.exists() {
                logger::write_entry(&log_path, "INFO", "settings", "Diagnostic log initialized");
            }
            if let Err(e) = reveal_in_explorer(&log_path) {
                outcome.toast = Some(e);
            }
        }
        count += 1;
    }
    if matches("密码 加密 记住 清除 password encrypted saved remember clear") {
        if count > 0 {
            flat_divider(ui, pal);
        }
        let pw_n = settings.saved_passwords.len();
        let (pw_title, pw_desc) = if lang == ResolvedLang::EnUs {
            (
                "Saved PDF Passwords",
                if pw_n == 0 {
                    "No saved passwords yet".to_owned()
                } else if cfg!(target_os = "windows") {
                    format!("{pw_n} encrypted document password(s) saved locally via Windows DPAPI")
                } else {
                    format!("{pw_n} encrypted document password(s) saved locally")
                },
            )
        } else {
            (
                "已记住的文档密码",
                if pw_n == 0 {
                    "暂无已记住的加密 PDF 密码".to_owned()
                } else {
                    format!("已本地保存 {pw_n} 个加密文档密码")
                },
            )
        };
        if pill_action_row(
            ui,
            pal,
            "f_clear_pws",
            pw_title,
            &pw_desc,
            t.set_btn_clear,
        ) {
            let cleared = settings.clear_saved_passwords();
            outcome.settings_dirty = true;
            outcome.toast = Some(if lang == ResolvedLang::EnUs {
                if cleared > 0 {
                    format!("Cleared {cleared} saved password(s)")
                } else {
                    "No saved passwords to clear".to_owned()
                }
            } else if cleared > 0 {
                format!("已清除 {cleared} 个已保存的文档密码")
            } else {
                "当前没有已保存的文档密码".to_owned()
            });
        }
        count += 1;
    }
    if count == 0 {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(t.no_matching_settings)
                    .font(body())
                    .color(pal.ink_muted),
            );
        });
    }
}
