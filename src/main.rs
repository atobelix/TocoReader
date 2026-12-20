#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod annotations;
mod annotation_resolver;
mod app;
mod category_catalog;
mod cover_cache;
mod doc_workers;
mod flow_doc;
mod formats;
mod i18n;
mod icon_anim;
mod icon_motion_data;
mod icons;
mod locator;
mod logger;
mod native_annots;
mod paths;
mod pdf_crypto;
mod pdf_engine;
mod pdf_export;
mod pdf_pages;
#[cfg(test)]
mod pdf_stress_tests;
mod persistence;
mod sample_pdf;
mod search_index;
mod settings;
mod settings_ui;
mod sys_integration;
mod theme;
mod updater;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    #[cfg(not(test))]
    std::panic::set_hook(Box::new(|info| {
        let log_path = logger::log_file_path();
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("panic");
        logger::write_entry(&log_path, "PANIC", &loc, msg);
    }));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut initial_files: Vec<PathBuf> = Vec::new();
    let mut demo_mode = false;
    let mut card_studio = false;
    let mut open_sidebar_tab: Option<app::SidebarTab> = None;
    let open_bookmarks = false;
    let mut open_markup_bar = false;
    let mut open_settings = false;
    let mut initial_settings_section: Option<settings_ui::SettingsSection> = None;
    let mut open_collection_dialog = false;
    let mut open_theme_prompt = false;
    let mut open_split = false;
    let mut new_instance = false;
    let mut force_theme: Option<settings::AppTheme> = None;
    let mut force_paper_tone: Option<settings::PaperTone> = None;
    let mut force_language: Option<i18n::AppLanguage> = None;
    let mut initial_page: Option<usize> = None;
    let mut win_w: f32 = 1320.0;
    let mut win_h: f32 = 860.0;

    for arg in &args {
        match arg.as_str() {
            "--demo" => demo_mode = true,
            "--card-studio" => card_studio = true,
            "--panel=notes" => open_sidebar_tab = Some(app::SidebarTab::NoteWall),
            "--panel=library" => open_sidebar_tab = Some(app::SidebarTab::Library),
            "--panel=pages" => open_sidebar_tab = Some(app::SidebarTab::Pages),
            "--panel=outline" => open_sidebar_tab = Some(app::SidebarTab::Outline),
            "--panel=bookmarks" => open_sidebar_tab = Some(app::SidebarTab::Bookmarks),
            "--panel=annotations" => open_sidebar_tab = Some(app::SidebarTab::Annotations),
            "--panel=search" => open_sidebar_tab = Some(app::SidebarTab::Search),
            "--markup" => open_markup_bar = true,
            "--settings" => open_settings = true,
            "--settings=reading" => {
                open_settings = true;
                initial_settings_section = Some(settings_ui::SettingsSection::Reading);
            }
            "--settings=appearance" => {
                open_settings = true;
                initial_settings_section = Some(settings_ui::SettingsSection::Appearance);
            }
            "--settings=annotations" => {
                open_settings = true;
                initial_settings_section = Some(settings_ui::SettingsSection::Annotations);
            }
            "--settings=files" => {
                open_settings = true;
                initial_settings_section = Some(settings_ui::SettingsSection::FileAssociation);
            }
            "--settings=about" => {
                open_settings = true;
                initial_settings_section = Some(settings_ui::SettingsSection::About);
            }
            "--collection-dialog" => open_collection_dialog = true,
            "--theme-prompt" => open_theme_prompt = true,
            "--split" => open_split = true,
            "--new-instance" => new_instance = true,
            "--dark" => force_theme = Some(settings::AppTheme::Dark),
            "--night" => {
                force_theme = Some(settings::AppTheme::Dark);
                force_paper_tone = Some(settings::PaperTone::NightInvert);
            }
            "--light" => force_theme = Some(settings::AppTheme::Light),
            "--lang=en" => force_language = Some(i18n::AppLanguage::EnUs),
            "--lang=zh" => force_language = Some(i18n::AppLanguage::ZhCn),
            other if other.starts_with("--width=") => {
                if let Ok(v) = other["--width=".len()..].parse::<f32>() {
                    win_w = v.clamp(760.0, 2560.0);
                }
            }
            other if other.starts_with("--height=") => {
                if let Ok(v) = other["--height=".len()..].parse::<f32>() {
                    win_h = v.clamp(500.0, 1600.0);
                }
            }
            other if other.starts_with("--page=") => {
                if let Ok(p) = other["--page=".len()..].parse::<usize>()
                    && p >= 1
                {
                    initial_page = Some(p - 1);
                }
            }
            other if !other.starts_with('-') => {
                initial_files.push(PathBuf::from(other));
            }
            _ => {}
        }
    }

    // Single-instance handoff: opening a PDF from Explorer merges seamlessly into the running window!
    if !new_instance
        && !card_studio
        && open_sidebar_tab != Some(app::SidebarTab::NoteWall)
        && !demo_mode
        && !open_settings
        && !open_theme_prompt
        && !open_split
        && sys_integration::try_forward_to_existing_instance(&initial_files)
    {
        return Ok(());
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TocoReader")
            .with_icon(std::sync::Arc::new(icons::build_app_window_icon()))
            .with_decorations(false)
            .with_inner_size([win_w, win_h])
            .with_min_inner_size([760.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "TocoReader",
        native_options,
        Box::new(move |cc| {
            let mut reader = app::TocoReaderApp::new(
                cc,
                app::LaunchOptions {
                    initial_files,
                    demo_mode,
                    open_sidebar_tab,
                    open_bookmarks,
                    open_markup_bar,
                    open_settings,
                    initial_settings_section,
                    open_collection_dialog,
                    open_theme_prompt,
                    open_split,
                    enable_ipc: !new_instance,
                    force_theme,
                    force_paper_tone,
                    force_language,
                    initial_page,
                },
            );
            if card_studio {
                reader.new_paper_card();
            }
            Ok(Box::new(reader))
        }),
    )
}
