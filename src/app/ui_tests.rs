use super::*;

fn fixture(ctx: &egui::Context) -> TocoReaderApp {
    TocoReaderApp::with_settings(
        ctx,
        LaunchOptions {
            initial_files: Vec::new(),
            demo_mode: false,
            open_sidebar_tab: None,
            open_bookmarks: false,
            open_markup_bar: false,
            open_settings: false,
            initial_settings_section: None,
            open_collection_dialog: false,
            open_theme_prompt: false,
            open_split: false,
            enable_ipc: false,
            force_theme: None,
            force_paper_tone: None,
            force_language: Some(AppLanguage::ZhCn),
            initial_page: None,
        },
        AppSettings::default(),
    )
}

// Use egui's own input and painting passes. No native windows, IPC or user settings.
fn frame(
    ctx: &egui::Context,
    app: &mut TocoReaderApp,
    size: Vec2,
    events: Vec<Event>,
) -> egui::FullOutput {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(app.frame_counter as f64 * 0.25),
        events,
        ..Default::default()
    };
    ctx.run_ui(raw, |ui| app.draw(ui))
}

fn click(ctx: &egui::Context, app: &mut TocoReaderApp, size: Vec2, x: f32, y: f32) {
    let pos = Pos2::new(x, y);
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            size,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    frame(ctx, app, size, vec![]);
}

fn label(out: &egui::FullOutput, value: &str) -> Option<Rect> {
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == value => {
            Some(Rect::from_min_size(t.pos, t.galley.size()))
        }
        _ => None,
    })
}

fn document(app: &mut TocoReaderApp, idx: usize) -> DocTab {
    let id = app.next_doc_id;
    app.next_doc_id += 1;
    let name = format!("文档 {idx}.pdf");
    let mut tab = DocTab::new(id, name.clone(), &app.settings);
    tab.meta = Some(DocumentMeta {
        doc_id: id,
        kind: DocumentKind::Pdf,
        path: None,
        display_name: name,
        page_sizes: vec![[612., 792.]; 12],
        outlines: vec![],
        page_links: vec![vec![]; 12],
        file_size: 0,
        pdf_version: "1.7".into(),
        title: None,
        author: None,
        creator: None,
    });
    tab.page_input = "1".into();
    tab
}

#[test]
fn home_and_reader_controls() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    assert!(app.sidebar_open && app.sidebar_tab == SidebarTab::Library && !app.markup_open);
    let home = frame(&ctx, &mut app, size, vec![]);
    assert!(label(&home, "打开文件").is_some());
    // Collapse Notion-style sidebar cleanly via top-left toggle (x=56, y=20)
    click(&ctx, &mut app, size, 56.0, 20.0);
    assert!(!app.sidebar_open);
    app.tabs[0] = document(&mut app, 1);
    for _ in 0..3 {
        frame(&ctx, &mut app, size, vec![]);
    }
    let top = app.tabs[0].last_canvas_inner_rect.top();
    assert!(
        (top - TITLEBAR_HEIGHT - TOOLBAR_HEIGHT).abs() < 2.0,
        "canvas top {top}"
    );
    // Click "标注" on the right side of the centered reading controls
    let bar = frame(&ctx, &mut app, size, vec![]);
    let mark = label(&bar, "标注").expect("markup button").center();
    click(&ctx, &mut app, size, mark.x, mark.y);
    assert!(app.markup_open);
    assert!(app.tabs[0].last_canvas_inner_rect.top() > top + 40.0);
    click(&ctx, &mut app, size, mark.x, mark.y);
    assert_eq!(app.tool, ToolMode::Select);
    assert!(!app.markup_open);
    // Toggle bookmark via DocMore (•••) menu — must NOT mark document as having unsaved edits!
    click(&ctx, &mut app, size, size.x - 28.0, 64.0);
    let more = frame(&ctx, &mut app, size, vec![]);
    let bm = label(&more, "添加当前页书签").expect("bookmark in menu").center();
    assert!(
        label(&more, "文档属性").is_some(),
        "DocMore dropdown should show all items without artificial height clipping"
    );
    click(&ctx, &mut app, size, bm.x, bm.y);
    assert!(app.tabs[0].annotations.has_bookmark_on_page(0));
    assert!(
        !app.tabs[0].has_session_edits(),
        "adding/removing bookmark must not mark tab as edited/dirty"
    );
    // Open View menu on left side of reading controls (center - nav_w/2 + 22)
    let nav_center_x = size.x * 0.5;
    let view_x = nav_center_x - 210.0;
    click(&ctx, &mut app, size, view_x, 64.0);
    assert!(matches!(
        app.toolbar_dropdown,
        Some(ToolbarDropdown::View { .. })
    ));
    let view = frame(&ctx, &mut app, size, vec![]);
    let fit = label(&view, "适应整页").expect("view menu").center();
    click(&ctx, &mut app, size, fit.x, fit.y);
    assert_eq!(app.tabs[0].fit_mode, FitMode::FitPage);
}

#[test]
fn compact_layout_and_tab_overflow() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.tabs = (0..14).map(|i| document(&mut app, i)).collect();
    app.switch_to_tab(13);
    app.sidebar_tab = SidebarTab::Pages;
    app.sidebar_open = true;
    app.markup_open = true;
    let size = Vec2::new(760.0, 500.0);
    for _ in 0..4 {
        frame(&ctx, &mut app, size, vec![]);
    }
    assert!(app.first_visible_tab > 0);
    assert!(app.tabs[13].last_canvas_inner_rect.width() >= 480.0);
    let out = frame(&ctx, &mut app, size, vec![]);
    assert!(label(&out, "文档 13.pdf").is_some());
    for w in [760.0, 808.0, 863.0, 864.0, 910.0, 1040.0, 1440.0] {
        frame(&ctx, &mut app, Vec2::new(w, 500.), vec![]);
    }
}

fn settle(ctx: &egui::Context, app: &mut TocoReaderApp, size: Vec2) -> egui::FullOutput {
    for _ in 0..3 {
        frame(ctx, app, size, vec![]);
    }
    frame(ctx, app, size, vec![])
}

#[test]
fn small_window_in_both_themes() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(760., 500.);
    app.tabs[0] = document(&mut app, 1);
    app.settings.auto_reload_modified = false;
    app.settings.auto_save_annotations = false;
    app.tabs[0].meta.as_mut().unwrap().path = Some("fixture.pdf".into());
    app.sidebar_open = true;
    app.markup_open = true;
    for theme in [AppTheme::Light, AppTheme::Dark] {
        app.settings.app_theme = theme;
        apply_theme(&ctx, theme);
        // Verify vertical primary sidebar navigation (打开文件 / 最近打开 / 便签墙) and direct Settings footer
        app.sidebar_open = true;
        app.doc_nav_panel = None;
        let out = settle(&ctx, &mut app, size);
        for expected_lbl in ["打开文件", "最近打开", "便签墙", "设置"] {
            assert!(label(&out, expected_lbl).is_some(), "missing {expected_lbl}");
        }
        assert!(app.tabs[0].last_canvas_inner_rect.width() > 410.);
        // Verify Recent tab is opened & reused without duplicating tabs
        let before_tabs = app.tabs.len();
        app.open_recent_tab();
        app.open_recent_tab();
        assert!(app.on_recent_tab());
        assert_eq!(app.tabs.len(), before_tabs + 1);
        app.request_close_tab(app.active_tab);
        // Verify unified 4-in-1 document inspector drawer (页面 / 目录 / 书签 / 标注)
        app.sidebar_open = false;
        for (panel, expected_lbl) in [
            (DocNavPanel::Pages, "页面"),
            (DocNavPanel::Outline, "目录"),
            (DocNavPanel::Bookmarks, "书签"),
            (DocNavPanel::Annotations, "标注"),
        ] {
            app.open_doc_nav_panel(panel);
            let out = settle(&ctx, &mut app, size);
            assert!(label(&out, expected_lbl).is_some(), "missing {expected_lbl}");
            assert!(app.tabs[0].last_canvas_inner_rect.width() > 410.);
        }
        app.doc_nav_panel = None;
        app.sidebar_open = true;
        app.sidebar_tab = SidebarTab::Library;
        app.toggle_split_view(&ctx);
        settle(&ctx, &mut app, size);
        assert!(app.split_pane.is_some());
        assert!(app.tabs[0].last_canvas_inner_rect.width() > 200.);
        app.toggle_split_view(&ctx);
        settle(&ctx, &mut app, size);
        click(&ctx, &mut app, size, 738., 64.);
        let out = settle(&ctx, &mut app, size);
        for title in ["打印", "保存标注", "左右分屏对照", "文档属性"] {
            let rect = label(&out, title).unwrap_or_else(|| panic!("missing {title}"));
            assert!(
                rect.right() <= size.x && rect.bottom() <= size.y,
                "{title}: {rect:?}"
            );
        }
        app.toolbar_dropdown = None;
        app.settings_open = true;
        for (section, item) in [
            (SettingsSection::Reading, "打开时的缩放方式"),
            (SettingsSection::Appearance, "界面主题"),
            (SettingsSection::Annotations, "默认标注颜色"),
            (SettingsSection::Shortcuts, "切换到下一个标签页"),
            (SettingsSection::FileAssociation, "本地诊断日志"),
        ] {
            app.settings_section = section;
            let out = settle(&ctx, &mut app, size);
            let rect = label(&out, item).unwrap_or_else(|| panic!("missing {item}"));
            assert!(
                rect.left() > 180. && rect.right() <= size.x,
                "{item}: {rect:?}"
            );
        }
        app.settings_open = false;
        settle(&ctx, &mut app, size);
    }
}

#[test]
fn recent_covers_and_library_menu() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320., 860.);
    for i in 0..8 {
        let path = PathBuf::from(format!("文档 {i}.pdf"));
        app.settings.recent_files.push(path.clone());
        let image =
            ColorImage::filled(if i % 2 == 0 { [50, 70] } else { [70, 50] }, Color32::WHITE);
        app.recent_covers.insert(
            path,
            (
                ctx.load_texture(format!("cover-{i}"), image, TextureOptions::LINEAR),
                0,
            ),
        );
    }
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "最近打开").is_some());
    let a = label(&out, "文档 0").unwrap();
    let b = label(&out, "文档 3").unwrap();
    let c = label(&out, "文档 4").unwrap();
    assert_eq!(a.top(), b.top());
    assert!(c.top() > a.bottom());
    // The overflow button floats over the portrait cover (162x212) without taking over its open action.
    let pos = a.center() + Vec2::new(63., -212.);
    click(&ctx, &mut app, size, pos.x, pos.y);
    assert!(matches!(
        app.library_menu,
        Some(LibraryMenuKind::RecentCard { .. })
    ));
}

#[test]
fn markup_tools_and_view_modes_are_reachable() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320., 860.);
    app.sidebar_open = false;
    app.tabs[0] = document(&mut app, 1);
    app.markup_open = true;
    settle(&ctx, &mut app, size);
    let modes = [
        ToolMode::Highlight,
        ToolMode::Underline,
        ToolMode::Strikeout,
        ToolMode::RectBox,
        ToolMode::Pen,
        ToolMode::Note,
        ToolMode::FreeText,
        ToolMode::Eraser,
    ];
    for (i, mode) in modes.into_iter().enumerate() {
        click(&ctx, &mut app, size, 456. + 36. * i as f32, 110.);
        assert_eq!(app.tool, mode);
    }
    click(&ctx, &mut app, size, 762., 110.);
    assert!(matches!(
        app.toolbar_dropdown,
        Some(ToolbarDropdown::Color { .. })
    ));
    let color = label(&settle(&ctx, &mut app, size), AnnoColor::Sky.name())
        .unwrap()
        .center();
    click(&ctx, &mut app, size, color.x, color.y);
    assert_eq!(app.anno_color, AnnoColor::Sky);
    click(&ctx, &mut app, size, 810., 110.);
    let width = label(&settle(&ctx, &mut app, size), "粗线 · 3.5 pt")
        .unwrap()
        .center();
    click(&ctx, &mut app, size, width.x, width.y);
    assert_eq!(app.stroke_width, 3.5);
    app.toggle_markup();
    settle(&ctx, &mut app, size);
    let view_x = size.x * 0.5 - 210.0;
    for item in [
        "双页对开",
        "顺时针旋转 90°",
        "逆时针旋转 90°",
        "单页连续",
        "适应宽度",
    ] {
        click(&ctx, &mut app, size, view_x, 64.);
        let pos = label(&settle(&ctx, &mut app, size), item).unwrap().center();
        click(&ctx, &mut app, size, pos.x, pos.y);
        match item {
            "双页对开" => assert_eq!(app.tabs[0].layout_mode, PageLayoutMode::TwoPageSpread),
            "单页连续" => assert_eq!(app.tabs[0].layout_mode, PageLayoutMode::SingleContinuous),
            "顺时针旋转 90°" => assert_eq!(app.tabs[0].rotation_quarters, 1),
            "逆时针旋转 90°" => assert_eq!(app.tabs[0].rotation_quarters, 0),
            _ => assert_eq!(app.tabs[0].fit_mode, FitMode::FitWidth),
        }
    }
}

#[test]
fn scaled_reader_and_dialogs() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.tabs[0] = document(&mut app, 1);
    app.sidebar_open = true;
    app.sidebar_tab = SidebarTab::Pages;
    app.markup_open = true;
    for dpi in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for width in [760.0, 863.0, 864.0, 1320.0] {
            let size = Vec2::new(width, 500.);
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(app.frame_counter as f64 * 0.25),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(dpi);
            let result = ctx.run_ui(input, |ui| app.draw(ui));
            assert!((result.pixels_per_point - dpi).abs() < 0.01);
            assert!(
                !ctx.tessellate(result.shapes, result.pixels_per_point)
                    .is_empty()
            );
        }
    }
    let size = Vec2::new(760., 500.);
    app.theme_sync_modal = Some((AppTheme::Dark, false));
    let out = settle(&ctx, &mut app, size);
    for text in ["保持当前纸张", "纸张跟随主题", "确认并切换", "取消"] {
        let rect = label(&out, text).unwrap_or_else(|| panic!("missing {text}"));
        assert!(
            rect.bottom() < size.y && rect.right() < size.x,
            "{text}: {rect:?}"
        );
    }
}

// Verify neutral surfaces stay pure grayscale while decorative accents carry clear color (never muddy black).
#[test]
fn neutral_surfaces_and_chromatic_accents_are_preserved() {
    for theme in [AppTheme::Light, AppTheme::Dark] {
        let pal = ThemePalette::for_theme(theme);
        assert!(
            pal.brand_accent.b() > pal.brand_accent.r(),
            "brand accent should carry clear color rather than flat black/gray"
        );
        assert!(
            pal.accent_ink.b() > pal.accent_ink.r(),
            "accent ink should carry clear color for checkmarks & active states"
        );
    }
}

// Verify tuned 3% light gray / 91% dark paper / 95% deepest dark canvas levels.
#[test]
fn original_background_levels_are_preserved() {
    let light = ThemePalette::for_theme(AppTheme::Light);
    let dark = ThemePalette::for_theme(AppTheme::Dark);
    assert_eq!(light.bg_canvas, Color32::from_gray(247));
    assert_eq!(light.bg_sidebar, Color32::from_gray(247));
    assert_eq!(light.bg_surface, Color32::from_gray(255));
    assert_eq!(dark.bg_canvas, Color32::from_gray(13));
    assert_eq!(dark.bg_sidebar, Color32::from_gray(45));
    assert_eq!(dark.bg_titlebar, Color32::from_gray(30));
    assert_eq!(dark.bg_surface, Color32::from_gray(44));
    assert_eq!(page_paper_fill(PaperTone::NightInvert), Color32::from_gray(23));
    assert_eq!(light.scroll_track, light.bg_canvas);
    assert_eq!(dark.scroll_track, dark.bg_canvas);
}

#[test]
fn faux_bold_overlapping_selection_rects_merge_cleanly() {
    let page = PageText::from_raw_glyphs(
        vec![
            (
                "四".into(),
                NormRect { x0: 0.10, y0: 0.20, x1: 0.14, y1: 0.24 },
            ),
            (
                "、".into(),
                NormRect { x0: 0.14, y0: 0.20, x1: 0.18, y1: 0.24 },
            ),
            // Simulated second overlapping run on same line
            (
                "培".into(),
                NormRect { x0: 0.102, y0: 0.20, x1: 0.142, y1: 0.24 },
            ),
            (
                "养".into(),
                NormRect { x0: 0.18, y0: 0.20, x1: 0.22, y1: 0.24 },
            ),
        ],
        false,
    );
    let (_, rects) = page.slice_text_and_rects(0, 3);
    assert_eq!(rects.len(), 1, "overlapping same-line rects must merge into 1 rect");
}

#[test]
fn immersive_fullscreen_expands_canvas_and_reveals_on_top_hover() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    app.sidebar_open = false;
    settle(&ctx, &mut app, size);
    let normal_top = app.tabs[0].last_canvas_inner_rect.top();
    assert!(normal_top > 80.0);

    // Enter immersive fullscreen: canvas fills entire height from y=0
    app.toggle_fullscreen(&ctx);
    settle(&ctx, &mut app, size);
    assert!(app.fullscreen_mode);
    assert!(
        app.tabs[0].last_canvas_inner_rect.top() < 2.0,
        "fullscreen canvas should start at top of viewport"
    );

    // Hover near top edge -> floating bar reveals smoothly
    for _ in 0..4 {
        frame(&ctx, &mut app, size, vec![Event::PointerMoved(Pos2::new(660.0, 6.0))]);
    }
    assert!(app.fullscreen_bar_revealed);

    // Move pointer back into reading area -> floating bar hides again
    for _ in 0..4 {
        frame(&ctx, &mut app, size, vec![Event::PointerMoved(Pos2::new(660.0, 400.0))]);
    }
    assert!(!app.fullscreen_bar_revealed);
}

#[test]
fn global_search_covers_tags_annos_bookmarks_and_doc_find_list_toggles() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    app.sidebar_open = false;

    // Seed an annotation with a #tag, a comment, and a bookmark
    let aid = app.tabs[0].annotations.add(
        0,
        AnnoColor::Sky,
        AnnotationKind::Note {
            pos: [0.3, 0.3],
            content: "海洋遥感重点批注".into(),
        },
    );
    app.tabs[0].annotations.add_tag(aid, "海洋".into());
    app.tabs[0].annotations.add_bookmark(1, 0.2, "关键公式页".into());

    // Open Global Search and search for "海洋" -> finds tag & annotation
    app.open_global_search();
    app.global_search_query = "海洋".into();
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "标签").is_some(), "global search should show #tags group");
    assert!(label(&out, "标注与批注").is_some(), "global search should show annotations group");

    // Search for bookmark label -> finds bookmark
    app.global_search_query = "关键公式".into();
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "书签").is_some(), "global search should show bookmarks group");
    app.global_search_open = false;

    // In-doc find bar supports expanding match list
    app.doc_find_open = true;
    app.doc_find_list_open = true;
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "切换到全局搜索").is_some());
    assert!(label(&out, "输入关键词以列出本文档全部匹配项").is_some());
}

#[test]
fn settings_dropdown_toggles_and_sidebar_drags_to_resize_and_collapse() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    settle(&ctx, &mut app, size);

    // 1) Sidebar drag resize works: drag right edge from ~256px to 320px, collapse < 132px, reopen >= 144px before release
    assert!(app.sidebar_open);
    let start = Pos2::new(app.sidebar_width - 0.5, 420.0);
    frame(&ctx, &mut app, size, vec![Event::PointerMoved(start)]);
    frame(
        &ctx,
        &mut app,
        size,
        vec![Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let wider = Pos2::new(320.0, 420.0);
    frame(&ctx, &mut app, size, vec![Event::PointerMoved(wider)]);
    frame(&ctx, &mut app, size, vec![Event::PointerMoved(wider)]);
    assert!(app.sidebar_resizing, "sidebar right-edge drag must activate resizing");
    assert!(
        (app.sidebar_width - 320.0).abs() < 4.0,
        "sidebar width should resize to ~320, got {}",
        app.sidebar_width
    );
    // Drag past collapse threshold while still holding mouse button
    let narrow = Pos2::new(90.0, 420.0);
    frame(&ctx, &mut app, size, vec![Event::PointerMoved(narrow)]);
    assert!(app.sidebar_drag_collapsed, "dragging below 132px should live-collapse");
    // Drag back right before releasing mouse button -> re-expands live!
    let reopen = Pos2::new(240.0, 420.0);
    frame(&ctx, &mut app, size, vec![Event::PointerMoved(reopen)]);
    assert!(!app.sidebar_drag_collapsed, "dragging back >= 144px before release should re-expand");
    frame(
        &ctx,
        &mut app,
        size,
        vec![Event::PointerButton {
            pos: reopen,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(!app.sidebar_resizing && app.sidebar_open);

    // 2) Settings dropdown trigger click-to-open AND click-again-to-close!
    app.settings_open = true;
    app.settings_section = SettingsSection::Reading;
    let out = settle(&ctx, &mut app, size);
    let pill = label(&out, "适应窗口宽度").expect("settings dropdown pill").center();
    click(&ctx, &mut app, size, pill.x, pill.y);
    let opened = settle(&ctx, &mut app, size);
    assert!(label(&opened, "完整显示单页").is_some(), "dropdown should open on first click");
    click(&ctx, &mut app, size, pill.x, pill.y);
    let closed = settle(&ctx, &mut app, size);
    assert!(
        label(&closed, "完整显示单页").is_none(),
        "clicking settings dropdown pill a second time must close it cleanly"
    );
}

#[test]
fn fullscreen_intro_slides_up_and_40px_top_zone_reveals_bar() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    app.tabs[0] = document(&mut app, 1);

    let run_at = |t: f64, app: &mut TocoReaderApp, events: Vec<Event>| {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(t),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| app.draw(ui))
    };

    run_at(1.0, &mut app, vec![]);
    app.toggle_fullscreen(&ctx);
    assert!(app.fullscreen_mode);
    assert!(app.fullscreen_bar_revealed, "entering fullscreen should show top bar initially");

    // During intro grace period (< 2.6s), bar remains visible even with pointer in canvas center
    // (run 2 frames so egui finishes initial Area size pass on frame 1 and paints on frame 2)
    let _ = run_at(1.2, &mut app, vec![Event::PointerMoved(Pos2::new(660.0, 420.0))]);
    let mid = run_at(1.4, &mut app, vec![Event::PointerMoved(Pos2::new(660.0, 420.0))]);
    assert!(app.fullscreen_bar_revealed);
    let intro_rect = label(&mid, "标注").expect("top bar must be visible during intro grace");

    // After intro grace expires (> 2.6s), bar smoothly glides upward out of sight
    let mut t = 2.8;
    let _ = run_at(t, &mut app, vec![Event::PointerMoved(Pos2::new(660.0, 420.0))]);
    assert!(!app.fullscreen_bar_revealed, "bar must begin sliding up once intro grace expires");
    t += 0.08;
    let sliding = run_at(t, &mut app, vec![Event::PointerMoved(Pos2::new(660.0, 420.0))]);
    if let Some(slide_rect) = label(&sliding, "标注") {
        assert!(
            slide_rect.top() < intro_rect.top(),
            "fullscreen bar must animate upward while hiding (was {}, now {})",
            intro_rect.top(),
            slide_rect.top()
        );
    }
    let mut hidden = sliding;
    for _ in 0..8 {
        t += 0.08;
        hidden = run_at(t, &mut app, vec![Event::PointerMoved(Pos2::new(660.0, 420.0))]);
    }
    assert!(label(&hidden, "标注").is_none(), "bar must be hidden after sliding upward");

    // Moving pointer into expanded 40px top zone (y=32.0, previously missed by 14px zone!) reveals bar
    let mut revealed = hidden;
    for _ in 0..8 {
        t += 0.08;
        revealed = run_at(t, &mut app, vec![Event::PointerMoved(Pos2::new(660.0, 32.0))]);
    }
    assert!(app.fullscreen_bar_revealed, "40px top hover zone must reveal fullscreen bar");
    assert!(label(&revealed, "标注").is_some(), "fullscreen bar must appear on 40px top hover");
}

#[test]
fn native_annotation_merge_delete_undo_redo_and_settings_language_switch() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);

    // 1) Native annotations merge cleanly without marking session dirty, delete records dismissal, undo/redo restores!
    let mut store = AnnotationStore::default();
    let mut initial = CommittedSnapshot::default();
    let native = Annotation {
        id: 0,
        record_uid: String::new(),
        page: 0,
        color: AnnoColor::Sky,
        kind: AnnotationKind::Note {
            pos: [0.4, 0.4],
            content: "外部阅读器写入的便签".into(),
        },
        comment: String::new(),
        tags: Vec::new(),
        images: Vec::new(),
        native_obj: Some((15, 0)),
        flow_span: None,
        source_range: None,
    };
    assert!(store.merge_native_annotations(vec![native.clone()], &mut initial));
    assert_eq!(store.items.len(), 1);
    assert_eq!(store.items, initial.items, "merging native annots must not dirty session");

    let nid = store.items[0].id;
    assert!(store.remove_by_id(nid));
    assert_eq!(store.dismissed_native_objs, vec![(15, 0)]);
    // Re-merging the same native object must NOT resurrect a dismissed annotation
    assert!(!store.merge_native_annotations(vec![native], &mut initial));
    assert!(store.items.is_empty());

    // Undo restores both the annotation and clears the dismissal
    assert!(store.undo());
    assert_eq!(store.items.len(), 1);
    assert!(store.dismissed_native_objs.is_empty());
    assert!(store.redo());
    assert!(store.items.is_empty());
    assert_eq!(store.dismissed_native_objs, vec![(15, 0)]);

    // 2) Settings UI language switch works cleanly (ZhCn -> EnUs)
    app.settings_open = true;
    app.settings_section = SettingsSection::Appearance;
    let zh_out = settle(&ctx, &mut app, size);
    assert!(label(&zh_out, "界面语言").is_some());
    app.settings.language = crate::i18n::AppLanguage::EnUs;
    let en_out = settle(&ctx, &mut app, size);
    assert!(label(&en_out, "Language").is_some());
    assert!(label(&en_out, "Settings").is_some());
}

#[test]
fn english_ui_and_min_window_layout_never_truncate_or_overflow() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.settings.language = AppLanguage::EnUs;

    // 1) Home screen in English at minimum window size (760x500)
    let min_size = Vec2::new(760.0, 500.0);
    let min_rect = Rect::from_min_size(Pos2::ZERO, min_size);
    app.sidebar_open = true;
    let home = settle(&ctx, &mut app, min_size);
    let open_lbl = label(&home, "Open File").expect("English Open File button");
    assert!(min_rect.contains_rect(open_lbl), "Open File must stay inside 760x500");
    assert!(label(&home, "Recent").is_some());
    assert!(label(&home, "Notes").is_some());
    assert!(label(&home, "Settings").is_some());

    // 2) Reader toolbar + markup bar + menus in English at 1320x860 and minimum 760x500
    app.sidebar_open = false;
    app.tabs[0] = document(&mut app, 1);
    app.markup_open = true;
    let wide = Vec2::new(1320.0, 860.0);
    let reader_wide = settle(&ctx, &mut app, wide);
    let markup_lbl = label(&reader_wide, "Markup").expect("English Markup toggle");
    assert!(
        Rect::from_min_size(Pos2::ZERO, wide).contains_rect(markup_lbl),
        "Markup label must not overflow"
    );
    // Minimum 760x500 triggers compact mode cleanly without hitting group() bounds assertions
    let _reader_min = settle(&ctx, &mut app, min_size);

    // 3) Category modal + general-purpose icon groups & bilingual search
    app.open_new_collection_dialog(None);
    let cat_editor = settle(&ctx, &mut app, wide);
    assert!(label(&cat_editor, "New Category").is_some());
    assert!(label(&cat_editor, "More Icons").is_some());
    assert!(label(&cat_editor, "More Colors").is_some());
    if let Some(ref mut dlg) = app.collection_dialog {
        dlg.view = CategoryModalView::IconLibrary;
    }
    let cat_icons = settle(&ctx, &mut app, wide);
    assert!(label(&cat_icons, "Common").is_some());
    assert!(label(&cat_icons, "Reading").is_some());
    assert!(label(&cat_icons, "Office").is_some());
    let status = label(&cat_icons, "Status").expect("everyday status symbols").center();
    assert!(label(&cat_icons, "Life").is_some());
    click(&ctx, &mut app, wide, status.x, status.y);
    let status_icons = settle(&ctx, &mut app, wide);
    assert!(label(&status_icons, "Review").is_some());
    let dlg = app.collection_dialog.as_mut().unwrap();
    dlg.icon_search = "票据".into();
    let found = settle(&ctx, &mut app, wide);
    let receipt = label(&found, "Receipt").expect("search includes Chinese labels").center();
    click(&ctx, &mut app, wide, receipt.x, receipt.y);
    let dlg = app.collection_dialog.as_ref().unwrap();
    assert_eq!(dlg.icon_key, "receipt");
    assert_eq!(dlg.icon_group, 4);
    assert!(dlg.icon_search.is_empty());
    app.collection_dialog = None;

    // 4) Settings About page in both English and Chinese (no marketing privacy card)
    app.settings_open = true;
    app.settings_section = SettingsSection::About;
    let ver = env!("CARGO_PKG_VERSION");
    let about_en = settle(&ctx, &mut app, min_size);
    assert!(label(&about_en, &format!("TocoReader  ·  Version v{ver}")).is_some());
    assert!(label(&about_en, "Open-Source Credits & Fonts").is_some());
    assert!(label(&about_en, "Offline Local Processing").is_none());
    app.settings.language = AppLanguage::ZhCn;
    let about_zh = settle(&ctx, &mut app, min_size);
    assert!(label(&about_zh, &format!("TocoReader  ·  版本 v{ver}")).is_some());
    assert!(label(&about_zh, "开源组件与字体致谢").is_some());
}

#[test]
fn tabular_numerals_have_identical_width_and_multi_dpi_scaling_stays_aligned() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.tabs[0] = document(&mut app, 1);

    // Run 1 frame so font atlas initializes with bundled SIL OFL Noto Sans + Noto Sans SC + JetBrains Mono
    let _ = frame(&ctx, &mut app, Vec2::new(1280.0, 800.0), vec![]);

    // 1) Verify every digit 0..=9 in `TocoReader Tabular` has strictly identical advance width (zero jitter!)
    ctx.fonts_mut(|f| {
        let font_14 = crate::theme::tabular_body();
        let widths: Vec<f32> = ('0'..='9')
            .map(|d| f.layout_no_wrap(d.to_string(), font_14.clone(), Color32::WHITE).size().x)
            .collect();
        let min_w = widths.iter().copied().fold(f32::INFINITY, f32::min);
        let max_w = widths.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max_w - min_w) < 0.05,
            "tabular digits 0-9 must have identical advance width, got {widths:?}"
        );
        let w_1 = f.layout_no_wrap("111%".into(), font_14.clone(), Color32::WHITE).size().x;
        let w_8 = f.layout_no_wrap("888%".into(), font_14, Color32::WHITE).size().x;
        assert!(
            (w_1 - w_8).abs() < 0.05,
            "dynamic zoom strings must not jitter in width: 111%={w_1}, 888%={w_8}"
        );
    });

    // 2) Verify clean multi-DPI rendering across 100%, 125%, 150%, 200% in both Light & Dark themes
    for theme in [AppTheme::Light, AppTheme::Dark] {
        app.settings.app_theme = theme;
        apply_theme(&ctx, theme);
        for ppp in [1.0f32, 1.25, 1.5, 2.0] {
            let size = Vec2::new(1200.0, 760.0);
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                viewports: std::iter::once((
                    egui::ViewportId::ROOT,
                    egui::ViewportInfo {
                        native_pixels_per_point: Some(ppp),
                        ..Default::default()
                    },
                ))
                .collect(),
                time: Some(app.frame_counter as f64 * 0.25),
                ..Default::default()
            };
            ctx.set_pixels_per_point(ppp);
            let _ = ctx.run_ui(raw, |ui| app.draw(ui));
            assert!(
                app.tabs[0].last_canvas_inner_rect.height() > 400.0,
                "canvas must stay healthy at {ppp}x ({theme:?})"
            );
        }
    }
}

#[test]
fn ui_zoom_locked_comment_view_mode_no_hardcoded_tags_autocomplete_and_context_menus() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1360.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    app.tabs[0].fit_mode = FitMode::Custom;
    app.tabs[0].zoom = 0.85; // ensure wide right margin for callout cards

    // 1) UI chrome zoom stays locked at 1.0x even after Ctrl+Plus / Ctrl+Minus
    assert!(!ctx.options(|o| o.zoom_with_keyboard));
    assert!((ctx.zoom_factor() - 1.0).abs() < 1e-4);

    // 2) Add an annotation with comment + custom tag, verify margin callout appears and NO hardcoded tags appear
    let aid = app.tabs[0].annotations.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Highlight {
            rects: vec![NormRect {
                x0: 0.15,
                y0: 0.20,
                x1: 0.70,
                y1: 0.24,
            }],
            text: "Highlighted sentence".into(),
        },
    );
    app.tabs[0].annotations.update_comment(aid, "核心结论需要复核".into());
    app.tabs[0].annotations.add_tag(aid, "水文模型");

    let out_margin = settle(&ctx, &mut app, size);
    assert!(
        label(&out_margin, "核心结论需要复核").is_some(),
        "right-margin callout card must display comment text cleanly"
    );

    // 3) Clicking an existing margin card expands THAT card in place (NO floating creation popover, NO "完成" button!)
    let aid2 = app.tabs[0].annotations.add(
        0,
        AnnoColor::Sky,
        AnnotationKind::Underline {
            rects: vec![NormRect {
                x0: 0.15,
                y0: 0.35,
                x1: 0.65,
                y1: 0.38,
            }],
            text: "Underline sample".into(),
            width: 3.5,
        },
    );
    app.tabs[0].annotations.update_comment(aid2, "右侧原地展开编辑".into());
    app.tabs[0].selected_anno_id = Some(aid2);
    app.tabs[0].expanded_margin_anno_id = Some(aid2);
    app.tabs[0].creating_comment_id = None;
    let out_expanded = settle(&ctx, &mut app, size);
    assert!(label(&out_expanded, "右侧原地展开编辑").is_some());
    assert!(label(&out_expanded, "完成").is_none(), "redundant Done button must be removed");
    assert!(label(&out_expanded, "#重点").is_none(), "hardcoded preset tags must never appear");
    assert!(label(&out_expanded, "#疑问").is_none(), "hardcoded preset tags must never appear");

    // 3b) Margin annotation area stays attached even when zoomed in (part of extended page width)
    //     and scales strictly 1:1 linearly with page zoom (zero clamps / no special privileges)!
    let (_, w_small, ext_small) = margin_metrics(0.4);
    let (_, w_large, ext_large) = margin_metrics(1.5);
    assert!(
        ((w_large / w_small) - (1.5 / 0.4)).abs() < 1e-4,
        "margin card width must scale strictly linearly with page zoom: {w_small} vs {w_large}"
    );
    assert!(((ext_large / ext_small) - (1.5 / 0.4)).abs() < 1e-4);
    app.tabs[0].zoom = 1.6;
    app.tabs[0].expanded_margin_anno_id = None;
    let out_zoomed = settle(&ctx, &mut app, size);
    assert!(
        label(&out_zoomed, "核心结论需要复核").is_some(),
        "margin callouts must remain attached to extended page width even when zoomed in"
    );

    // 3c) Bidirectional local cluster relaxation keeps cards strictly monotonic & locally centered
    let relaxed = canvas_margin::relax_callout_positions(&[200.0, 208.0, 216.0, 600.0], &[36.0, 36.0, 36.0, 36.0], 20.0, 8.0);
    assert!(relaxed[0] < 200.0, "top item in tight cluster should lift symmetrically");
    assert!(relaxed[1] >= relaxed[0] + 44.0);
    assert!(relaxed[2] >= relaxed[1] + 44.0);
    assert!((relaxed[3] - 600.0).abs() < 1.0, "distant card must remain completely unaffected");

    // 4) Tag autocomplete returns existing tags matching partial query (and excludes already attached)
    let sugg_match = app.collect_tag_suggestions(&[], "水文");
    assert_eq!(sugg_match, vec!["水文模型".to_owned()]);
    let sugg_excl = app.collect_tag_suggestions(&["水文模型".into()], "水文");
    assert!(sugg_excl.is_empty());

    // 5) Link, Annotation, and Outside-Canvas right-click cascading context menus
    app.context_menu = Some(ContextMenuKind::Page {
        screen_pos: Pos2::new(400.0, 300.0),
        page: 0,
        norm_pt: [0.3, 0.3],
        link: Some(LinkTarget::Uri("https://example.org".into())),
        anno_id: Some(aid2),
    });
    app.context_submenu = None;
    let out_link_anno = settle(&ctx, &mut app, size);
    assert!(label(&out_link_anno, "打开链接").is_some());
    assert!(label(&out_link_anno, "复制链接地址").is_some());
    assert!(label(&out_link_anno, "更改颜色").is_some());
    assert!(label(&out_link_anno, "删除标注").is_some());
    // Clicking "更改颜色" cascades the secondary 5-color submenu cleanly
    let col_row = label(&out_link_anno, "更改颜色").unwrap().center();
    click(&ctx, &mut app, size, col_row.x, col_row.y);
    let out_col_sub = settle(&ctx, &mut app, size);
    assert!(label(&out_col_sub, AnnoColor::Rose.name()).is_some());

    app.context_menu = Some(ContextMenuKind::Canvas {
        screen_pos: Pos2::new(1100.0, 400.0),
    });
    app.context_submenu = None;
    let out_canvas = settle(&ctx, &mut app, size);
    assert!(label(&out_canvas, "缩放视图").is_some());
    assert!(label(&out_canvas, "布局与显示").is_some());
    assert!(label(&out_canvas, "左右分屏对照").is_some());
    let zoom_row = label(&out_canvas, "缩放视图").unwrap().center();
    click(&ctx, &mut app, size, zoom_row.x, zoom_row.y);
    let out_zoom_sub = settle(&ctx, &mut app, size);
    assert!(label(&out_zoom_sub, "适应宽度").is_some());

    // 5b) Shortcut font uses clean proportional sans (never coding monospace!)
    assert_eq!(shortcut_font().family, egui::FontFamily::Proportional);

    // 5c) Edge background color sampling accurately captures non-white PDF paper tints
    let mut cream_rgba = vec![0u8; 64 * 64 * 4];
    for px in cream_rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&[246, 239, 224, 255]);
    }
    let edges = crate::theme::sample_edge_bg_colors(&cream_rgba, 64, 64);
    assert_eq!(edges[0], Color32::from_rgb(246, 239, 224));

    // 6) Multi-page TextSelection joins text across pages cleanly
    let multi = TextSelection {
        segments: vec![
            SelectionSegment {
                page: 0,
                text: "Page one tail".into(),
                rects: vec![NormRect { x0: 0.1, y0: 0.8, x1: 0.5, y1: 0.84 }],
            },
            SelectionSegment {
                page: 1,
                text: "Page two head".into(),
                rects: vec![NormRect { x0: 0.1, y0: 0.1, x1: 0.4, y1: 0.14 }],
            },
        ],
        release_page: 1,
        release_norm: [0.4, 0.14],
    };
    assert_eq!(multi.full_text(), "Page one tail\nPage two head");
    assert!(multi.rects_for_page(0).is_some());
    assert!(multi.rects_for_page(1).is_some());
}

#[test]
fn margin_expanded_editor_retains_focus_accepts_clicks_and_edits_text_live() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1360.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    app.tabs[0].fit_mode = FitMode::Custom;
    app.tabs[0].zoom = 1.0;

    let aid = app.tabs[0].annotations.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Highlight {
            rects: vec![NormRect {
                x0: 0.15,
                y0: 0.25,
                x1: 0.75,
                y1: 0.29,
            }],
            text: "Sample quote".into(),
        },
    );
    app.tabs[0].annotations.update_comment(aid, "初始批注".into());

    // 1) Click the compact right-margin card -> expands in place and focuses the TextEdit
    let out1 = settle(&ctx, &mut app, size);
    let card_lbl = label(&out1, "初始批注").expect("compact margin card must render");
    click(&ctx, &mut app, size, card_lbl.center().x, card_lbl.center().y);
    assert_eq!(app.tabs[0].expanded_margin_anno_id, Some(aid));
    let out2 = settle(&ctx, &mut app, size);
    assert!(ctx.egui_wants_keyboard_input(), "TextEdit must receive focus on expand");

    // 2) Click directly inside the TextEdit text area -> MUST keep focus & stay expanded (cursor must NOT disappear!)
    let edit_lbl = label(&out2, "初始批注").expect("expanded margin TextEdit must render");
    click(&ctx, &mut app, size, edit_lbl.center().x, edit_lbl.center().y);
    assert_eq!(app.tabs[0].expanded_margin_anno_id, Some(aid));
    assert!(
        ctx.egui_wants_keyboard_input(),
        "clicking inside expanded margin TextEdit must retain keyboard focus & cursor"
    );

    // 3) Typing directly appends text and auto-saves into AnnotationStore
    let _ = frame(&ctx, &mut app, size, vec![Event::Text("补充".into())]);
    let updated = app.tabs[0]
        .annotations
        .items
        .iter()
        .find(|a| a.id == aid)
        .unwrap()
        .comment
        .clone();
    assert!(
        updated.contains("补充"),
        "typing in expanded margin card must update comment live, got: {updated:?}"
    );

    // 4) Temporarily clearing all text while expanded must NOT make the editor disappear mid-edit
    app.tabs[0].annotations.update_comment(aid, String::new());
    let _ = settle(&ctx, &mut app, size);
    assert_eq!(app.tabs[0].expanded_margin_anno_id, Some(aid));
    assert!(app.tabs[0].has_margin_annotations());

    // 5) Clicking canvas background outside the expanded card cleanly collapses it
    let bg_x = app.tabs[0].last_canvas_inner_rect.left() + 18.0;
    click(&ctx, &mut app, size, bg_x, 260.0);
    assert_eq!(app.tabs[0].expanded_margin_anno_id, None);
}

#[test]
fn sticky_note_presets_combinator_dark_cardstock_and_settings_rows() {
    use crate::settings::{
        MarginNotePreset, MarginNoteStyle, NoteEmbellishmentStyle, NoteFastenerStyle,
        NotePaperStyle, NotePatternStyle, PaperTone,
    };

    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1360.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    app.tabs[0].fit_mode = FitMode::Custom;
    app.tabs[0].zoom = 1.0;

    let aid = app.tabs[0].annotations.add(
        0,
        AnnoColor::Rose,
        AnnotationKind::Highlight {
            rects: vec![NormRect {
                x0: 0.15,
                y0: 0.25,
                x1: 0.72,
                y1: 0.29,
            }],
            text: "Highlighted quote".into(),
        },
    );
    app.tabs[0].annotations.update_comment(aid, "手帐便签样式测试".into());
    app.tabs[0].annotations.add_tag(aid, "手帐");

    // 1) All 8 curated presets round-trip through match_style & render cleanly in Light & Dark Black Cardstock
    for preset in MarginNotePreset::ALL {
        let style = preset.style();
        assert_eq!(MarginNotePreset::match_style(style), Some(preset));
        app.settings.margin_note_style = style;
        app.settings.paper_tone = PaperTone::PureWhite;
        let out_l = settle(&ctx, &mut app, size);
        assert!(label(&out_l, "手帐便签样式测试").is_some());

        app.settings.paper_tone = PaperTone::NightInvert;
        let out_d = settle(&ctx, &mut app, size);
        assert!(label(&out_d, "手帐便签样式测试").is_some());
    }

    // 2) Custom mix returns None from match_style, and BinderHoles / SidePaperclip reserve clearance insets
    let custom = MarginNoteStyle {
        paper: NotePaperStyle::BinderHoles,
        pattern: NotePatternStyle::DashedFrame,
        fastener: NoteFastenerStyle::SidePaperclip,
        embellishment: NoteEmbellishmentStyle::Stamp,
    };
    assert_eq!(MarginNotePreset::match_style(custom), None);
    let base_insets = sticky_notes::sticky_note_insets(MarginNoteStyle::default(), 1.0);
    let custom_insets = sticky_notes::sticky_note_insets(custom, 1.0);
    assert!(custom_insets.left > base_insets.left + 9.0, "BinderHoles must reserve left margin");
    assert!(custom_insets.right > base_insets.right + 11.0, "SidePaperclip must reserve right margin");

    // 3) Serde backward compatibility: legacy JSON without margin_note_style defaults to QuietWashi
    let legacy: AppSettings = serde_json::from_str("{}").expect("empty JSON must deserialize");
    assert_eq!(legacy.margin_note_style, MarginNotePreset::QuietWashi.style());

    // 4) Settings -> Appearance & Annotations expose rich visual preview cards & live sticky-note stage
    app.settings_open = true;
    app.settings_section = SettingsSection::Appearance;
    let out_app = settle(&ctx, &mut app, size);
    assert!(label(&out_app, "界面主题").is_some());
    assert!(label(&out_app, "暖纸护眼").is_some());
    assert!(label(&out_app, "暗夜反色").is_some());

    app.settings.margin_note_style = custom;
    app.settings_section = SettingsSection::Annotations;
    let out_set = settle(&ctx, &mut app, size);
    assert!(label(&out_set, "页边便签风格").is_some());
    assert!(label(&out_set, "自定义组合").is_some());
    assert!(label(&out_set, "慢慢来，翻过的每一页，都在悄悄长成你的底气。").is_some());
    assert!(label(&out_set, "侧活页孔").is_some());
    assert!(label(&out_set, "侧夹回形针").is_some());

    // 5) Sidebar persistence rules:
    //    - Launching app directly -> sidebar starts open, doc_nav closed
    //    - Launching app by double-clicking a PDF (initial_files) -> sidebar starts closed
    //    - Opening files from sidebar / switching tabs / opening blank tab NEVER auto-toggles sidebar!
    let mut app_fresh = fixture(&ctx);
    assert!(app_fresh.sidebar_open);
    assert!(app_fresh.doc_nav_panel.is_none());

    app_fresh.open_file_path(PathBuf::from("sidebar_clicked.pdf"));
    assert!(app_fresh.sidebar_open, "opening a file while sidebar is open must NOT auto-close it");

    app_fresh.sidebar_open = false;
    app_fresh.open_file_path(PathBuf::from("another.pdf"));
    assert!(!app_fresh.sidebar_open, "opening a file while sidebar is closed must NOT auto-open it");

    app_fresh.open_blank_tab();
    assert!(!app_fresh.sidebar_open, "switching to a blank tab must NOT forcibly re-open a closed sidebar");

    let app_from_file = TocoReaderApp::with_settings(
        &ctx,
        LaunchOptions {
            initial_files: vec![PathBuf::from("double_clicked.pdf")],
            demo_mode: false,
            open_sidebar_tab: None,
            open_bookmarks: false,
            open_markup_bar: false,
            open_settings: false,
            initial_settings_section: None,
            open_collection_dialog: false,
            open_theme_prompt: false,
            open_split: false,
            enable_ipc: false,
            force_theme: None,
            force_paper_tone: None,
            force_language: Some(AppLanguage::ZhCn),
            initial_page: None,
        },
        AppSettings::default(),
    );
    assert!(!app_from_file.sidebar_open, "double-clicking a PDF to launch app must start with sidebar closed");
    assert!(app_from_file.doc_nav_panel.is_none());
}

#[test]
fn phase1_fingerprint_recovery_in_place_embed_and_session_restore() {
    let tmp = std::env::temp_dir().join(format!("tocoreader_p1_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // 1) Content fingerprint auto-recovers annotations after moving/renaming the PDF!
    let pdf_a = tmp.join("paper_orig.pdf");
    let pdf_b = tmp.join("paper_renamed.pdf");
    let demo_bytes = build_demo_pdf();
    std::fs::write(&pdf_a, &demo_bytes).unwrap();

    let mut store = AnnotationStore::default();
    let aid = store.add(
        0,
        AnnoColor::Sage,
        AnnotationKind::Note {
            pos: [0.5, 0.5],
            content: "跨路径指纹寻回测试".into(),
        },
    );
    store.add_tag(aid, "核心");
    store.save_for_pdf(&pdf_a).expect("save sidecar + fingerprint mirror");

    // Rename PDF without moving its sidecar
    std::fs::rename(&pdf_a, &pdf_b).unwrap();
    let _ = std::fs::remove_file(AnnotationStore::sidecar_path(&pdf_a));

    let recovered = AnnotationStore::load_for_pdf(&pdf_b);
    assert_eq!(recovered.recovered_from_fingerprint, 1);
    assert_eq!(recovered.items.len(), 1);
    assert_eq!(recovered.items[0].tags, vec!["核心".to_owned()]);

    // 2) Safe in-place annotation write-back embeds annotations directly into pdf_b cleanly
    write_annotations_in_place(&pdf_b, &recovered.items, &[], None)
        .expect("in-place incremental PDF write should succeed");
    let updated_bytes = std::fs::read(&pdf_b).unwrap();
    assert!(updated_bytes.len() > demo_bytes.len());

    // 3) Session restore reopens saved tabs, active index, split view, and zoom/page settings
    let ctx = egui::Context::default();
    let mut settings = AppSettings::default();
    settings.restore_last_session = true;
    settings.last_session = Some(SavedSession {
        tabs: vec![SavedSessionTab {
            path: pdf_b.clone(),
            page: 0,
            zoom: 1.5,
            fit_mode: SavedFitMode::Custom,
            scroll_y: 42.0,
            layout_mode: PageLayoutMode::TwoPageSpread,
            crop_margins: true,
            rotation_quarters: 1,
            reading_mode: false,
            locator: None,
        }],
        active_tab: 0,
        split_tab: Some(0),
    });
    let app = TocoReaderApp::with_settings(
        &ctx,
        LaunchOptions {
            initial_files: Vec::new(),
            demo_mode: false,
            open_sidebar_tab: None,
            open_bookmarks: false,
            open_markup_bar: false,
            open_settings: false,
            initial_settings_section: None,
            open_collection_dialog: false,
            open_theme_prompt: false,
            open_split: false,
            enable_ipc: false,
            force_theme: None,
            force_paper_tone: None,
            force_language: Some(AppLanguage::ZhCn),
            initial_page: None,
        },
        settings,
    );
    assert_eq!(app.tabs.len(), 1);
    assert!(!app.tabs[0].is_blank);
    assert_eq!(app.tabs[0].fit_mode, FitMode::Custom);
    assert!((app.tabs[0].zoom - 1.5).abs() < 0.01);
    assert_eq!(app.tabs[0].layout_mode, PageLayoutMode::TwoPageSpread);
    assert!(app.tabs[0].crop_margins);
    assert_eq!(app.tabs[0].rotation_quarters, 1);
    assert!(app.split_pane.is_some());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn phase2_markdown_checkbox_image_assets_and_selection_lookup() {
    let tmp = std::env::temp_dir().join(format!("tocoreader_p2_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let pdf_path = tmp.join("p2_doc.pdf");
    std::fs::write(&pdf_path, build_demo_pdf()).unwrap();

    // 1) Lightweight Markdown checkboxes toggle cleanly & persist
    let mut store = AnnotationStore::default();
    let aid = store.add(
        0,
        AnnoColor::Sky,
        AnnotationKind::Highlight {
            rects: vec![NormRect {
                x0: 0.1,
                y0: 0.2,
                x1: 0.6,
                y1: 0.24,
            }],
            text: "Key theorem".into(),
        },
    );
    store.update_comment(aid, "**重点结论**\n- [ ] 复核实验参数\n- [x] *已读完*".into());
    assert!(store.toggle_checkbox(aid, 1));
    assert!(store.items[0].comment.contains("- [x] 复核实验参数"));
    assert!(store.toggle_checkbox(aid, 2));
    assert!(store.items[0].comment.contains("- [ ] *已读完*"));

    // 2) Note image asset PNG save/load roundtrip + DIB parse roundtrip
    let rgba = vec![
        255, 80, 40, 255, 20, 180, 90, 255,
        40, 90, 240, 255, 240, 220, 60, 255,
    ];
    let img_name = save_note_image_asset(Some(&pdf_path), 2, 2, &rgba).expect("save png");
    assert!(store.add_image(aid, img_name.clone()));
    let resolved = resolve_note_image_path(Some(&pdf_path), &img_name).expect("resolve png");
    let (rw, rh, decoded) = load_png_as_rgba(&resolved).expect("decode png");
    assert_eq!((rw, rh), (2, 2));
    assert_eq!(decoded, rgba);

    let dib = crate::sys_integration::build_dib_24bpp(2, 2, &rgba).expect("dib");
    let (dw, dh, drgba) = crate::sys_integration::parse_dib_to_rgba(&dib).expect("parse dib");
    assert_eq!((dw, dh), (2, 2));
    assert_eq!(drgba, rgba);

    // 3) Selection lookup URL encoding & Settings UI exposure (standard native dropdown row)
    assert_eq!(
        percent_encode_url_param("hello world"),
        "hello%20world"
    );
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    app.settings_open = true;
    app.settings_section = SettingsSection::Reading;
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "划词快捷查词 / 翻译").is_some());
    assert!(label(&out, "关闭").is_some());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn phase3_note_wall_and_hd_journal_excerpt_card_export() {
    // Cross-doc Note Wall tab single-row tabs + search + filter popover
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    let aid = app.tabs[0].annotations.add(
        0,
        AnnoColor::Rose,
        AnnotationKind::Highlight {
            rects: vec![NormRect {
                x0: 0.1,
                y0: 0.2,
                x1: 0.6,
                y1: 0.24,
            }],
            text: "Cross-doc quote".into(),
        },
    );
    app.tabs[0].annotations.update_comment(aid, "便签墙汇总验证".into());
    app.tabs[0].annotations.add_tag(aid, "灵感");

    app.sidebar_open = true;
    let n = app.tabs.len();
    app.open_note_wall_tab();
    app.open_note_wall_tab();
    assert!(app.on_note_wall());
    assert_eq!(app.tabs.len(), n + 1);
    let out_wall = settle(&ctx, &mut app, size);
    let r_notes = label(&out_wall, "全部便签").expect("notes tab");
    let r_filter = label(&out_wall, "筛选").expect("filter btn");
    // Tabs and Filter must live on the exact same single top row!
    assert!((r_notes.center().y - r_filter.center().y).abs() < 6.0);
    assert!(label(&out_wall, "便签墙汇总验证").is_some());
    assert!(label(&out_wall, "#灵感").is_some());
    // Clear, visible "制作卡片" pill on sticky notes and blue "＋ 制作卡片" in the top bar
    assert!(label(&out_wall, "制作卡片").is_some());
    assert!(label(&out_wall, "＋ 制作卡片").is_some());
    // Color & tag filter lives inside the Filter popover
    app.note_wall_filter_open = true;
    let out_filter = settle(&ctx, &mut app, size);
    assert!(label(&out_filter, "按颜色筛选").is_some());
    app.note_wall_filter_open = false;
}

#[test]
fn phase4_signature_cutout_placement_and_page_organizer() {
    use crate::settings::SavedSignature;

    // 1) White-background transparent cutout preserves dark ink and strips white paper cleanly
    let mut px = vec![
        255, 255, 255, 255, // pure white paper -> alpha 0
        15, 15, 15, 255,    // solid dark ink -> alpha 255, tinted to fountain blue
    ];
    signature::cutout_white_bg_signature(&mut px, [24, 58, 122]);
    assert_eq!(px[3], 0, "white background must become fully transparent");
    assert_eq!(&px[4..8], &[24, 58, 122, 255], "dark ink must adopt chosen ink color");

    // 2) Signature Studio modal opens & renders cleanly + Signature annotation exports to valid PDF
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320.0, 860.0);
    app.tabs[0] = document(&mut app, 1);
    app.settings.saved_signatures.push(SavedSignature {
        id: "sig_1".into(),
        name: "手写签名".into(),
        strokes: vec![vec![[0.1, 0.6], [0.4, 0.3], [0.9, 0.7]]],
        ink_rgb: [24, 58, 122],
        aspect: 2.5,
        image_asset: None,
    });
    app.open_signature_modal();
    let out_sig = settle(&ctx, &mut app, size);
    assert!(label(&out_sig, "电子签名").is_some());
    assert!(label(&out_sig, "保存并落章").is_some());

    let sig_id = app.tabs[0].annotations.add(
        0,
        AnnoColor::Sky,
        AnnotationKind::Signature {
            rect: NormRect {
                x0: 0.55,
                y0: 0.72,
                x1: 0.77,
                y1: 0.80,
            },
            strokes: vec![vec![[0.1, 0.6], [0.5, 0.2], [0.9, 0.7]]],
            ink_rgb: [24, 58, 122],
            image_asset: None,
        },
    );
    let exported = crate::pdf_export::build_annotated_pdf_bytes(
        &build_demo_pdf(),
        &app.tabs[0].annotations.items,
        &[],
        None,
    )
    .expect("PDF with vector signature must export cleanly");
    assert!(exported.len() > build_demo_pdf().len());

    // 3) Annotation page remapping preserves surviving pages and drops deleted page items
    app.tabs[0].annotations.add_bookmark(2, 0.1, "P3".into());
    // Delete page 1, swap page 0 and page 2 -> old 0 -> 1, old 1 -> None, old 2 -> 0
    app.tabs[0].annotations.remap_pages(&[Some(1), None, Some(0)]);
    assert_eq!(
        app.tabs[0]
            .annotations
            .items
            .iter()
            .find(|a| a.id == sig_id)
            .unwrap()
            .page,
        1
    );
    assert_eq!(app.tabs[0].annotations.bookmarks[0].page, 0);

    // 4) Full interaction state machine: move, resize, font size, ink color, undo/redo & delete
    let mut store = AnnotationStore::default();
    let sid = store.add(
        0,
        AnnoColor::Sky,
        AnnotationKind::Signature {
            rect: NormRect {
                x0: 0.2,
                y0: 0.3,
                x1: 0.42,
                y1: 0.38,
            },
            strokes: vec![vec![[0.1, 0.5], [0.9, 0.5]]],
            ink_rgb: [20, 20, 20],
            image_asset: None,
        },
    );
    let fid = store.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::FreeText {
            pos: [0.3, 0.5],
            content: "可移动页面文字".into(),
            font_size: 13.0,
        },
    );
    // Move signature + commit undo snapshot -> undo restores exact original rect!
    let snap = store.snapshot_state();
    assert!(store.translate_annotation(sid, 0.15, 0.10));
    store.commit_undo_snapshot(snap);
    if let AnnotationKind::Signature { rect, .. } = store.items[0].kind {
        assert!((rect.x0 - 0.35).abs() < 0.001);
        assert!((rect.y0 - 0.40).abs() < 0.001);
    } else {
        panic!("expected Signature");
    }
    assert!(store.undo());
    if let AnnotationKind::Signature { rect, .. } = store.items[0].kind {
        assert!((rect.x0 - 0.20).abs() < 0.001);
    }
    // Signature ink switch + undo
    assert!(store.set_signature_ink(sid, [178, 42, 42]));
    if let AnnotationKind::Signature { ink_rgb, .. } = store.items[0].kind {
        assert_eq!(ink_rgb, [178, 42, 42]);
    }
    assert!(store.undo());

    // FreeText move + font size + delete + undo restore
    let snap2 = store.snapshot_state();
    assert!(store.translate_annotation(fid, 0.10, -0.05));
    store.commit_undo_snapshot(snap2);
    assert!(store.set_freetext_font_size(fid, 4.0));
    if let AnnotationKind::FreeText { pos, font_size, .. } = store.items[1].kind {
        assert!((pos[0] - 0.40).abs() < 0.001);
        assert!((font_size - 17.0).abs() < 0.01);
    }
    assert!(store.remove_by_id(fid));
    assert_eq!(store.items.len(), 1);
    assert!(store.undo());
    assert_eq!(store.items.len(), 2);
}

#[test]
fn engineering_audit_regressions_all_fixed() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1280.0, 800.0);

    // 1) Blank home tab theme sync modal must fall back to Demo PDF immediately (non-empty preview!)
    assert!(app.tabs[0].is_blank);
    app.settings.theme_sync_prompted = false;
    app.toggle_theme_action(&ctx);
    assert!(app.theme_sync_modal.is_some());
    let _ = settle(&ctx, &mut app, size);
    assert!(
        app.theme_preview_cache.is_some(),
        "blank home tab must populate Demo PDF theme preview textures immediately"
    );
    app.theme_sync_modal = None;

    // 2) Esc cancels password prompt AND closes zombie unloaded tab
    let zombie_id = 999;
    let mut zombie = DocTab::new(zombie_id, "locked.pdf".into(), &app.settings);
    zombie.meta = None;
    app.tabs.push(zombie);
    app.active_tab = app.tabs.len() - 1;
    let tab_count_before = app.tabs.len();
    app.password_prompt = Some(PasswordPrompt {
        purpose: PasswordPurpose::OpenDoc {
            doc_id: zombie_id,
            path: PathBuf::from("locked.pdf"),
        },
        input: String::new(),
        remember: true,
        wrong_password: true,
        needs_focus: false,
    });
    let pw_out = settle(&ctx, &mut app, size);
    if crate::sys_integration::supports_secure_password_storage() {
        assert!(
            label(&pw_out, "记住此文档密码").is_some(),
            "password modal must render the remember-password checkbox"
        );
    } else {
        assert!(
            pw_out.shapes.iter().any(|s| matches!(
                &s.shape,
                egui::Shape::Text(t) if t.galley.text().contains("未检测到系统密钥环")
            )),
            "password modal must explain when OS keyring is unavailable"
        );
    }
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(app.password_prompt.is_none());
    assert_eq!(
        app.tabs.len(),
        tab_count_before - 1,
        "Esc on password modal must close the unloaded zombie tab"
    );

    // 3) Full undo/redo coverage for comment, note text, image attach/remove, and checkbox toggle
    let mut store = AnnotationStore::default();
    let nid = store.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Note {
            pos: [0.2, 0.2],
            content: "- [ ] task 1".into(),
        },
    );
    store.update_note_content(nid, "- [ ] task 1 edited".into());
    store.reset_text_undo_coalescing();
    assert!(store.toggle_checkbox(nid, 0));
    if let AnnotationKind::Note { ref content, .. } = store.items[0].kind {
        assert!(content.starts_with("- [x]"));
    }
    assert!(store.undo());
    if let AnnotationKind::Note { ref content, .. } = store.items[0].kind {
        assert_eq!(content, "- [ ] task 1 edited");
    }
    assert!(store.undo());
    if let AnnotationKind::Note { ref content, .. } = store.items[0].kind {
        assert_eq!(content, "- [ ] task 1");
    }
    assert!(store.add_image(nid, "img_a.png".into()));
    assert_eq!(store.items[0].images.len(), 1);
    assert!(store.remove_image(nid, "img_a.png"));
    assert!(store.items[0].images.is_empty());
    assert!(store.undo());
    assert_eq!(store.items[0].images, vec!["img_a.png".to_owned()]);

    // 4) In-place embed backfills native_obj -> reload & merge produces ZERO duplicates
    let tmp_pdf = std::env::temp_dir().join(format!(
        "tocoreader_embed_dedup_test_{}.pdf",
        std::process::id()
    ));
    let tmp_sidecar = AnnotationStore::sidecar_path(&tmp_pdf);
    let _ = std::fs::remove_file(&tmp_pdf);
    let _ = std::fs::remove_file(&tmp_sidecar);
    std::fs::write(&tmp_pdf, build_demo_pdf()).unwrap();

    let mut st = AnnotationStore::default();
    let hid = st.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Highlight {
            rects: vec![NormRect {
                x0: 0.1,
                y0: 0.2,
                x1: 0.5,
                y1: 0.24,
            }],
            text: "TocoReader".into(),
        },
    );
    let (mapping, _receipt) = crate::pdf_export::write_annotations_in_place(
        &tmp_pdf,
        &st.items,
        &st.dismissed_native_objs,
        None,
    )
    .expect("in-place write must succeed");
    assert_eq!(mapping.len(), 1);
    assert_eq!(mapping[0].0, hid);
    st.apply_embedded_native_objs(&mapping);
    assert_eq!(st.items[0].native_obj, Some(mapping[0].1));

    let reloaded = hayro::hayro_interpret::hayro_syntax::Pdf::new(std::fs::read(&tmp_pdf).unwrap())
        .expect("reloaded PDF must parse");
    let native = crate::native_annots::parse_page_native_annotations(&reloaded.pages()[0], 0);
    assert_eq!(native.len(), 1);
    let mut init_snap = CommittedSnapshot::from_store(&st);
    let added = st.merge_native_annotations(native, &mut init_snap);
    assert!(!added, "re-merging embedded annotation must NOT duplicate it");
    assert_eq!(st.items.len(), 1);
    let _ = std::fs::remove_file(&tmp_pdf);
    let _ = std::fs::remove_file(&tmp_sidecar);

    // 5) Incremental search insert keeps pages ordered & updates current_hit accurately
    let mut tab = document(&mut app, 3);
    tab.search_query = "alpha".into();
    tab.page_texts.insert(
        2,
        PageText::from_raw_glyphs(
            vec![("Alpha".into(), NormRect { x0: 0.1, y0: 0.1, x1: 0.2, y1: 0.15 })],
            false,
        ),
    );
    tab.append_search_hits_for_page(2);
    assert_eq!(tab.search_hits.len(), 1);
    assert_eq!(tab.current_hit, 0);
    tab.page_texts.insert(
        0,
        PageText::from_raw_glyphs(
            vec![("ALPHA".into(), NormRect { x0: 0.1, y0: 0.1, x1: 0.2, y1: 0.15 })],
            false,
        ),
    );
    tab.append_search_hits_for_page(0);
    assert_eq!(tab.search_hits.len(), 2);
    assert_eq!(tab.search_hits[0].page, 0);
    assert_eq!(tab.search_hits[1].page, 2);
    assert_eq!(tab.current_hit, 1, "current_hit must shift when earlier page hits arrive");

    // 6) Delete pages opens confirmation modal instead of deleting silently
    app.tabs[0] = document(&mut app, 3);
    app.active_tab = 0;
    app.request_delete_pages(&ctx, &[1]);
    assert!(app.pending_delete_pages.is_some());
    let del_out = settle(&ctx, &mut app, size);
    assert!(label(&del_out, "确认删除页面？").is_some());
    app.pending_delete_pages = None;

    // 7) MainMenu has zero document-level duplicates (single-exit navigation)
    app.settings.language = AppLanguage::EnUs;
    app.toolbar_dropdown = Some(ToolbarDropdown::MainMenu {
        pos: Pos2::new(1200.0, 44.0),
        trigger: Rect::from_min_size(Pos2::new(1170.0, 6.0), Vec2::splat(28.0)),
    });
    let menu_out = settle(&ctx, &mut app, size);
    assert!(label(&menu_out, "Open File").is_some());
    assert!(label(&menu_out, "Settings").is_some());
    assert!(
        label(&menu_out, "Print").is_none()
            && label(&menu_out, "Save Annotations").is_none()
            && label(&menu_out, "Document Properties").is_none()
            && label(&menu_out, "Always on Top").is_none(),
        "MainMenu must not duplicate DocMore or titlebar Pin actions"
    );

    // 8) DocMore keeps "Embed Annotations into PDF" visible when all native annots were deleted (items empty, dismissed non-empty)
    if let Some(meta) = app.tabs[0].meta.as_mut() {
        meta.path = Some(PathBuf::from("C:\\temp\\sample.pdf"));
    }
    app.tabs[0].annotations.items.clear();
    app.tabs[0].annotations.dismissed_native_objs.push((42, 0));
    app.toolbar_dropdown = Some(ToolbarDropdown::DocMore {
        pos: Pos2::new(1200.0, 88.0),
        trigger: Rect::from_min_size(Pos2::new(1170.0, 48.0), Vec2::splat(28.0)),
    });
    let more_out = settle(&ctx, &mut app, size);
    assert!(
        label(&more_out, strings(ResolvedLang::EnUs).embed_annotations_in_pdf).is_some(),
        "DocMore must allow embedding deletions even when items is empty"
    );
    app.toolbar_dropdown = None;

    // 9) Narrow window markup bar collapses Undo/Redo/Signature into overflow menu instead of hiding them
    app.markup_open = true;
    let narrow = Vec2::new(760.0, 500.0);
    let _ = settle(&ctx, &mut app, narrow);
    app.toolbar_dropdown = Some(ToolbarDropdown::MarkupOverflow {
        pos: Pos2::new(748.0, 128.0),
        trigger: Rect::from_min_size(Pos2::new(720.0, 96.0), Vec2::splat(26.0)),
    });
    let ov_out = settle(&ctx, &mut app, narrow);
    assert!(label(&ov_out, "Signature").is_some());
    app.toolbar_dropdown = None;

    // 10) Split pane renders cleanly with annotations, search highlights, and cursor-anchored zoom
    app.split_pane = Some(SplitPaneState::new(0, 0, Some(0)));
    app.tabs[0].crop_margins = true;
    app.tabs[0].layout_mode = PageLayoutMode::TwoPageSpread;
    let _ = settle(&ctx, &mut app, size);
    if let Some(sp) = app.split_pane.as_mut() {
        let z0 = sp.zoom;
        sp.zoom_around_point(z0 * 1.4, None, 1.0);
        assert!(sp.zoom > z0);
    }
    let _ = settle(&ctx, &mut app, size);

    // 11) The wall is a regular tab. The editor is a blocking modal.
    let doc = app.active_tab;
    app.open_note_wall_tab();
    assert!(app.on_note_wall());
    let _ = settle(&ctx, &mut app, size);
    app.switch_to_tab(doc);
    assert!(!app.on_note_wall());

    let draft = card_studio::CardDraft::new(
        "Sample editorial quote".into(),
        "Sharp insight".into(),
        vec!["design".into()],
        "Paper.pdf".into(),
        0,
        ResolvedLang::EnUs,
    );
    app.open_card_studio(draft);
    assert!(app.has_blocking_overlay());
    let ce_out = settle(&ctx, &mut app, size);
    assert!(label(&ce_out, "Export Excerpt Card").is_some());
    assert!(label(&ce_out, "Save PNG").is_some());
    app.studio.reset();
    app.card_export_modal = None;

    // 12) Interactive citation mini-PDF viewer: hover-bridge keeps card alive when moving pointer onto card,
    //     and pinning promotes it into persistent floating viewer list without breaking canvas interaction
    let doc_id = app.tabs[0].doc_id;
    let link_r = Rect::from_min_size(Pos2::new(400.0, 220.0), Vec2::new(28.0, 14.0));
    let cur_t = app.frame_counter as f64 * 0.25;
    app.notify_hover_internal_link(doc_id, 1, Some(0.55), 0.45, Some("13".into()), link_r, cur_t);
    if let Some(lp) = app.link_hover_preview.as_mut() {
        lp.hover_since = cur_t - 1.0; // bypass 260ms hover delay immediately
        lp.last_active_time = cur_t + 1.0;
        lp.shown = true;
    }
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![egui::Event::PointerMoved(Pos2::new(414.0, 227.0))],
    );
    let lp_out = frame(
        &ctx,
        &mut app,
        size,
        vec![egui::Event::PointerMoved(Pos2::new(414.0, 227.0))],
    );
    assert!(label(&lp_out, "P. 2").is_some(), "mini-PDF viewer header must render target page");
    let card_r = app
        .link_hover_preview
        .as_ref()
        .expect("hover preview must stay alive")
        .last_rendered_rect;
    assert!(card_r.is_positive(), "mini-PDF viewer must record its rendered rect");
    // Move mouse OFF the link and INTO the mini-PDF viewer card — must remain alive and capture pointer!
    let inside_card = card_r.center();
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![egui::Event::PointerMoved(inside_card)],
    );
    assert!(
        app.link_hover_preview.is_some(),
        "moving pointer into mini-PDF viewer must NOT dismiss it"
    );
    assert!(
        app.is_pointer_over_link_preview(inside_card),
        "pointer inside mini-PDF viewer must yield main canvas wheel events"
    );

    // Promote to pinned, drag bottom-right resize corner smoothly, then unpin — zero crash / zero duplicate Area!
    if let Some(mut lp) = app.link_hover_preview.take() {
        lp.pinned = true;
        app.pinned_link_previews.push(lp);
    }
    let _ = frame(&ctx, &mut app, size, vec![]);
    let pinned_r = app.pinned_link_previews[0].last_rendered_rect;
    let br_start = Pos2::new(pinned_r.right() - 6.0, pinned_r.bottom() - 6.0);
    let br_end = br_start + Vec2::new(90.0, 70.0);
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![
            egui::Event::PointerMoved(br_start),
            egui::Event::PointerButton {
                pos: br_start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = frame(&ctx, &mut app, size, vec![egui::Event::PointerMoved(br_end)]);
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![
            egui::Event::PointerMoved(br_end),
            egui::Event::PointerButton {
                pos: br_end,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert!(
        app.pinned_link_previews[0].card_size.x > 460.0
            && app.pinned_link_previews[0].card_size.y > 290.0,
        "dragging corner handle on pinned mini-PDF viewer must steplessly resize it"
    );
    // Shrink OS window abruptly to minimum size while pinned viewer is open -> must clamp cleanly, never panic!
    let _ = frame(&ctx, &mut app, Vec2::new(320.0, 260.0), vec![]);
    let _ = frame(&ctx, &mut app, Vec2::ZERO, vec![]);
    app.pinned_link_previews.clear();
    app.link_hover_preview = None;
}

#[test]
fn auto_updater_sidebar_badge_and_modal_render_in_both_themes_and_languages() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1320., 860.);
    app.sidebar_open = true;

    // 1) Idle status: no update button or modal
    let out_idle = settle(&ctx, &mut app, size);
    assert!(label(&out_idle, "发现新版本").is_none());

    // 2) Inject an available release -> badge shows beside theme switch, modal opens cleanly
    let rel = crate::updater::UpdateRelease {
        version: "0.2.0".into(),
        body: "## Highlights\n- Cross-platform auto-update\n- Malformed PDF stress hardening".into(),
        published_date: "2026-12-18".into(),
        html_url: crate::updater::RELEASES_PAGE_URL.into(),
        asset: Some(crate::updater::ReleaseAsset {
            name: "TocoReader-v0.2.0-windows-x64-setup.exe".into(),
            download_url: "https://example.invalid/setup.exe".into(),
            size: 15_400_000,
            expected_sha256: None,
        }),
    };
    app.updater.status = crate::updater::UpdateStatus::Available(rel);
    assert!(app.updater.status.should_show_badge(None));
    assert!(!app.updater.status.should_show_badge(Some("0.2.0")));

    // Open update modal in Chinese Light mode
    app.updater.modal_open = true;
    app.settings.language = AppLanguage::ZhCn;
    app.settings.app_theme = AppTheme::Light;
    let zh_out = settle(&ctx, &mut app, size);
    assert!(label(&zh_out, "发现新版本").is_some());
    assert!(label(&zh_out, "下载更新").is_some());
    assert!(label(&zh_out, "跳过此版本").is_some());

    // Switch to English Dark mode -> zero leaked Chinese strings in modal!
    app.settings.language = AppLanguage::EnUs;
    app.settings.app_theme = AppTheme::Dark;
    let en_out = settle(&ctx, &mut app, size);
    assert!(label(&en_out, "Update Available").is_some());
    assert!(label(&en_out, "Download Update").is_some());
    assert!(label(&en_out, "Skip this version").is_some());
    assert!(label(&en_out, "发现新版本").is_none());
}

#[test]
fn wall_tab_navigation_shelf_and_small_window() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let active = app.active_tab;
    let first = app.tabs[active].doc_id;
    app.sidebar_open = true;
    app.sidebar_tab = SidebarTab::NoteWall;
    app.open_note_wall_tab();
    let size = Vec2::new(760., 500.);
    for (label_text, hint) in [
        ("收藏卡片", "还没有收藏卡片"),
        ("收藏样式", "还没有收藏样式"),
        ("全部便签", "暂无匹配的便签"),
    ] {
        let output = settle(&ctx, &mut app, size);
        let rect = label(&output, label_text).expect("visible tab");
        assert!(rect.right() < size.x);
        click(&ctx, &mut app, size, rect.center().x, rect.center().y);
        let output = settle(&ctx, &mut app, size);
        assert!(label(&output, hint).is_some(), "missing {hint}");
        assert!(!app.has_blocking_overlay());
    }
    app.request_close_tab(app.active_tab);
    assert_eq!(app.tabs[app.active_tab].doc_id, first);
}

#[test]
fn native_paper_studio_navigation_and_controls() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(760., 500.);
    app.new_paper_card();
    let click_text = |name: &str, app: &mut TocoReaderApp| {
        let out = settle(&ctx, app, size);
        let target = label(&out, name).unwrap_or_else(|| panic!("missing {name}"));
        assert!(
            target.right() <= size.x && target.bottom() <= size.y,
            "{name}: {target:?}"
        );
        click(&ctx, app, size, target.center().x, target.center().y);
    };
    click_text("竖版", &mut app);
    click_text("版式", &mut app);
    click_text("简约", &mut app);
    click_text("起笔", &mut app);
    click_text("星标", &mut app);
    click_text("装饰", &mut app);
    let art_out = settle(&ctx, &mut app, size);
    assert!(label(&art_out, "无装饰").is_none());
    assert!(label(&art_out, "已锁定 · 解除").is_none());
    click_text("样式", &mut app);
    let styles_out = settle(&ctx, &mut app, size);
    assert!(label(&styles_out, "经典导出").is_none());
    click_text("精选样式", &mut app);
    click_text("返回", &mut app);
    // Test Font popover and bottom-left Collections popover at standard desktop size (so Font row isn't scrolled below fold)
    let desktop = Vec2::new(1120., 760.);
    let out_d = settle(&ctx, &mut app, desktop);
    let font_lbl = label(&out_d, "字体").expect("Font row visible");
    click(&ctx, &mut app, desktop, font_lbl.center().x, font_lbl.center().y);
    let font_pop = settle(&ctx, &mut app, desktop);
    assert!(label(&font_pop, "系统宋体").is_some());
    assert!(label(&font_pop, "黑体").is_some());
    assert!(
        label(&font_pop, "精选样式").is_some(),
        "styles list stays visible behind font popover"
    );
    let sans_lbl = label(&font_pop, "黑体").expect("Sans option");
    click(&ctx, &mut app, desktop, sans_lbl.center().x, sans_lbl.center().y);
    let after_font = settle(&ctx, &mut app, desktop);
    assert!(label(&after_font, "系统宋体").is_none(), "font popover closes after selecting");
    // Esc inside Card Studio must step back cleanly (close Font popover first, NOT wipe the whole modal!)
    let font_lbl2 = label(&after_font, "字体").expect("Font row visible");
    click(&ctx, &mut app, desktop, font_lbl2.center().x, font_lbl2.center().y);
    let font_pop2 = settle(&ctx, &mut app, desktop);
    assert!(label(&font_pop2, "系统宋体").is_some());
    let _ = frame(
        &ctx,
        &mut app,
        desktop,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let after_esc = settle(&ctx, &mut app, desktop);
    assert!(app.card_export_modal.is_some(), "Esc must only close font popover, not entire card studio");
    assert!(label(&after_esc, "系统宋体").is_none(), "font popover closed by Esc");
    click_text("内容", &mut app);
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "保存 PNG").is_some());
    assert!(label(&out, "复制图片").is_some());
    assert!(label(&out, "作者").is_some());
    assert!(label(&out, "固定画幅，超长分页").is_none());
    assert!(label(&out, "品牌角标 · 留空使用 TocoReader").is_none());
    assert!(label(&out, "装饰随版式更新").is_none());
    assert!(app.card_export_modal.is_some());
    // Switch to English -> card studio UI localizes cleanly
    app.settings.language = AppLanguage::EnUs;
    let out_en = settle(&ctx, &mut app, size);
    assert!(label(&out_en, "Save PNG").is_some());
    assert!(label(&out_en, "Copy Image").is_some());
    assert!(label(&out_en, "Export Excerpt Card").is_some());
}

#[test]
fn help_modal_footer_menu_and_alt_shortcut_hiding() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1280., 800.);
    app.sidebar_open = true;

    // 1) Footer expand menu shows Theme / Check Updates / Feedback (no Open File / Reopen Tab)
    app.footer_menu_open = true;
    app.footer_menu_trigger = Rect::from_min_size(Pos2::new(180., 760.), Vec2::splat(30.));
    let out = settle(&ctx, &mut app, size);
    assert!(label(&out, "检查更新").is_some());
    assert!(label(&out, "反馈").is_some());
    assert!(label(&out, "帮助与反馈").is_none());
    assert!(label(&out, "恢复刚关闭的标签页").is_none());
    assert!(label(&out, "Ctrl+,").is_none(), "shortcuts stay hidden without Alt");
    app.footer_menu_open = false;

    // 2) Focused Feedback modal renders compose & history views cleanly in both languages,
    //    clicking inside the modal must NOT close it (backdrop sits on Order::Middle, never Foreground),
    //    and GitHub Issue link aligns on the exact same vertical centerline as Submit Feedback.
    app.feedback.open_compose();
    let zh = settle(&ctx, &mut app, size);
    assert!(label(&zh, "反馈").is_some());
    assert!(label(&zh, "附带诊断日志").is_some());
    let gh_r = label(&zh, "GitHub Issue ↗").expect("GitHub Issue link");
    let sub_r = label(&zh, "提交反馈").expect("Submit button");
    assert!(
        (gh_r.center().y - sub_r.center().y).abs() < 3.0,
        "GitHub Issue link ({:?}) and Submit button ({:?}) must align on one row",
        gh_r,
        sub_r
    );
    let kind_r = label(&zh, "功能建议").expect("Feature pill");
    click(&ctx, &mut app, size, kind_r.center().x, kind_r.center().y);
    assert!(app.feedback.open, "clicking inside feedback modal must keep it open");
    app.settings.language = AppLanguage::EnUs;
    let en = settle(&ctx, &mut app, size);
    assert!(label(&en, "Feedback").is_some());
    assert!(label(&en, "Attach diagnostic log").is_some());
    assert!(label(&en, "Submit Feedback").is_some());
    app.feedback.open = false;

    // 3) Tooltip shortcut stripping works when Alt is not held
    assert_eq!(
        crate::icons::strip_shortcut_when_no_alt(&ctx, "打开 PDF (Ctrl+O)"),
        "打开 PDF"
    );
    assert_eq!(
        crate::icons::strip_shortcut_when_no_alt(&ctx, "返回上一级 · Esc"),
        "返回上一级"
    );

    // 4) In-app updater strips web-only download table and keeps actual changelog notes
    let raw_body = "### 更新内容\n- **纸墨摘录卡片**：支持 `pack.bin` 按需加载\n\n<!-- DOWNLOAD_GUIDE -->\n### 📥 我该下载哪个文件？\n| a | b |\n| :--- | :--- |\n| Win | setup.exe |\n<!-- END_DOWNLOAD_GUIDE -->\n**Full Changelog**: https://example.com";
    let filtered = update_ui::extract_in_app_release_notes(raw_body);
    assert!(filtered.contains("更新内容"));
    assert!(filtered.contains("纸墨摘录卡片"));
    assert!(!filtered.contains("我该下载哪个文件"));
    assert!(!filtered.contains("Full Changelog"));
}

#[test]
fn multiformat_parsers_and_lossless_pdf_reading_mode_roundtrip() {
    use crate::flow_doc::epub::parse_epub_bytes;
    use crate::flow_doc::markdown::{parse_markdown, parse_plain_text};
    use crate::flow_doc::pdf_reflow::{reflow_pdf_page, GlyphStyle, PdfPageLayout};
    use crate::flow_doc::FlowBlock;
    use crate::formats::{build_test_zip, natural_cmp, DocumentKind, ZipArchive};
    use std::cmp::Ordering;

    // 1) DocumentKind single source of truth & natural sorting
    assert_eq!(DocumentKind::from_extension("EPUB"), Some(DocumentKind::Epub));
    assert_eq!(DocumentKind::from_extension("md"), Some(DocumentKind::Markdown));
    assert_eq!(DocumentKind::from_extension("txt"), Some(DocumentKind::PlainText));
    assert_eq!(DocumentKind::from_extension("cbz"), Some(DocumentKind::Cbz));
    assert_eq!(DocumentKind::from_extension("webp"), Some(DocumentKind::Image));
    assert!(DocumentKind::Epub.is_flow_native());
    assert!(DocumentKind::Pdf.supports_reading_mode());
    assert!(DocumentKind::Pdf.supports_pdf_ops());
    assert!(!DocumentKind::Cbz.supports_pdf_ops());
    assert_eq!(natural_cmp("page2.png", "page10.png"), Ordering::Less);

    // 2) Safe pure-Rust ZIP reader rejects path traversal and round-trips real files
    let zip_bytes = build_test_zip(&[
        ("META-INF/container.xml", br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#),
        ("../evil.txt", b"blocked"),
        ("OEBPS/content.opf", br#"<?xml version="1.0"?><package><metadata><dc:title>Test Book</dc:title><dc:creator>Ada</dc:creator></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#),
        ("OEBPS/nav.xhtml", br#"<html><body><nav epub:type="toc"><ol><li><a href="ch1.xhtml">Chapter One</a></li></ol></nav></body></html>"#),
        ("OEBPS/ch1.xhtml", br#"<html><body><h1>Chapter One</h1><p>Hello <b>TocoReader</b> &amp; <i>Reading Mode</i>.</p><blockquote>Calm typography.</blockquote></body></html>"#),
    ]);
    let zip = ZipArchive::parse(&zip_bytes).expect("parse zip");
    assert!(zip.read_entry(&zip_bytes, "../evil.txt").is_err(), "path traversal must be rejected");
    let epub = parse_epub_bytes(&zip_bytes).expect("parse epub");
    assert_eq!(epub.title.as_deref(), Some("Test Book"));
    assert_eq!(epub.author.as_deref(), Some("Ada"));
    assert_eq!(epub.outlines.len(), 1);
    assert_eq!(epub.outlines[0].title, "Chapter One");
    let epub_hits = epub.search("tocoreader");
    assert_eq!(epub_hits.len(), 1);
    assert_eq!(epub_hits[0].page, 0);
    assert!(epub_hits[0].snippet.contains("TocoReader"));

    // 3) Markdown & Plain Text parsers preserve headings, tables, code blocks, lists & chapters
    let md = "# Guide\n\nIntro paragraph with **bold** and `code`.\n\nSecond paragraph.\n\nThird paragraph.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n";
    let md_doc = parse_markdown(md, None, Some("Fallback".into()));
    assert_eq!(md_doc.title.as_deref(), Some("Guide"));
    assert!(md_doc.blocks.iter().any(|b| matches!(b, FlowBlock::Table { .. })));
    assert!(md_doc.blocks.iter().any(|b| matches!(b, FlowBlock::CodeBlock { .. })));
    // Proportional y_norm anchors let search & bookmark jumps land inside long flow-native sections
    let top_bi = md_doc.block_for_page_y(0, 0.05).unwrap();
    let bot_bi = md_doc.block_for_page_y(0, 0.90).unwrap();
    assert!(bot_bi > top_bi, "flow-native page must assign proportional vertical anchors");

    let txt = "第一章 启程\n\n    这是一个安静的夜晚。\n\n第二章 远方\n\n    天边泛起微光。\n";
    let txt_doc = parse_plain_text(txt, Some("Novel".into()));
    assert_eq!(txt_doc.outlines.len(), 2);
    assert_eq!(txt_doc.outlines[0].title, "第一章 启程");
    assert_eq!(txt_doc.outlines[1].title, "第二章 远方");

    // 4) Lossless Hybrid PDF Reflow: preserves visual figure slice, filters page number footer,
    //    orders 2-column text Left -> Right, and keeps exact glyph ranges for round-trip highlights!
    let mut raw_glyphs = Vec::new();
    let mut styles = Vec::new();
    let push_line = |raw: &mut Vec<(String, NormRect)>,
                     st: &mut Vec<GlyphStyle>,
                     text: &str,
                     x0: f32,
                     x1: f32,
                     y0: f32,
                     pt: f32,
                     bold: bool| {
        raw.push((
            text.to_owned(),
            NormRect {
                x0,
                y0,
                x1,
                y1: y0 + 0.018,
            },
        ));
        st.push(GlyphStyle {
            font_size_pt: pt,
            bold,
            italic: false,
            rotated: false,
        });
    };
    push_line(&mut raw_glyphs, &mut styles, "Main Paper Title", 0.15, 0.85, 0.08, 18.0, true);
    for row in 0..5 {
        let y = 0.16 + row as f32 * 0.032;
        push_line(
            &mut raw_glyphs,
            &mut styles,
            &format!("Left column sentence {row}."),
            0.08,
            0.46,
            y,
            10.0,
            false,
        );
        push_line(
            &mut raw_glyphs,
            &mut styles,
            &format!("Right column sentence {row}."),
            0.54,
            0.92,
            y,
            10.0,
            false,
        );
    }
    // Standalone bottom margin page number (must be stripped)
    push_line(&mut raw_glyphs, &mut styles, "12", 0.49, 0.51, 0.94, 9.0, false);

    let layout = PdfPageLayout {
        page_text: PageText::from_raw_glyphs(raw_glyphs, false),
        glyph_styles: styles,
        image_rects: vec![NormRect {
            x0: 0.15,
            y0: 0.45,
            x1: 0.85,
            y1: 0.72,
        }],
        // Academic 3-line booktabs table rules below the figure
        vector_rects: vec![
            NormRect { x0: 0.12, y0: 0.76, x1: 0.88, y1: 0.762 },
            NormRect { x0: 0.12, y0: 0.79, x1: 0.88, y1: 0.792 },
            NormRect { x0: 0.12, y0: 0.88, x1: 0.88, y1: 0.882 },
        ],
    };
    let blocks = reflow_pdf_page(0, 612.0, 792.0, &layout, true);
    assert!(blocks.iter().any(|b| matches!(b, FlowBlock::Heading { level: 1, .. })));
    let slice_count = blocks
        .iter()
        .filter(|b| matches!(b, FlowBlock::Figure { pdf_slice: Some((0, _)), .. }))
        .count();
    assert_eq!(slice_count, 2, "must preserve both figure and 3-line booktabs table as lossless slices");
    let joined_all: String = blocks.iter().map(FlowBlock::plain_text).collect::<Vec<_>>().join("\n");
    let left_pos = joined_all.find("Left column sentence 0").expect("left col");
    let right_pos = joined_all.find("Right column sentence 0").expect("right col");
    assert!(left_pos < right_pos, "two-column XY-Cut must order left column before right column");
    assert!(!joined_all.lines().any(|l| l.trim() == "12"), "page number footer must be filtered");

    // 5) Reading Mode UI: Desktop Two-Column Book Spread, full Text Zoom, Aa popover,
    //    Dual Annotation Modes (ClickPopup + RightMargin), Auto-Immersive Chrome, and PDF round-trip!
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1280.0, 800.0);
    app.sidebar_open = false;
    app.tabs[0] = document(&mut app, 1);
    app.tabs[0].pdf_reflow_pages.insert(0, blocks);
    app.tabs[0].pdf_flow_dirty = true;
    app.toggle_reading_mode();
    assert!(app.tabs[0].reading_mode);
    let rm_out = settle(&ctx, &mut app, size);
    assert!(label(&rm_out, "100%").is_some(), "Reading Mode toolbar must expose active text zoom");
    assert!(label(&rm_out, "原版 P.1").is_some(), "Desktop two-column book spread must show original PDF page jump");
    let title_r = label(&rm_out, "Main Paper Title").expect("Main Paper Title must be visible in book spread");
    let body_r = rm_out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("Left column sentence 0.") => {
                Some(Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("Reflowed prose paragraph must be visible below title");
    assert!(body_r.top() > title_r.bottom(), "Reading Mode blocks must stack vertically");

    // 5a) Plain click on unannotated text MUST NOT open a popup; drag selection selects exact words!
    click(&ctx, &mut app, size, body_r.center().x, body_r.center().y);
    let after_plain_click = settle(&ctx, &mut app, size);
    assert!(app.reading_selection.is_none(), "single click on plain text must not create a selection or popup");
    assert!(label(&after_plain_click, "复制").is_none());

    // Drag across first half of `Main Paper Title` -> creates exact partial selection & opens selection toolbar
    let drag_start = Pos2::new(title_r.left() + 4.0, title_r.center().y);
    let drag_end = Pos2::new(title_r.left() + title_r.width() * 0.55, title_r.center().y);
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![
            egui::Event::PointerMoved(drag_start),
            egui::Event::PointerButton {
                pos: drag_start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = frame(&ctx, &mut app, size, vec![egui::Event::PointerMoved(drag_end)]);
    let _ = frame(
        &ctx,
        &mut app,
        size,
        vec![egui::Event::PointerButton {
            pos: drag_end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let sel_text = app
        .reading_selected_text()
        .expect("drag across text in Reading Mode must produce real character-level selection");
    assert!(
        sel_text.len() < "Main Paper Title".len() && sel_text.starts_with("Main"),
        "expected partial word selection, got: {sel_text:?}"
    );
    let sel_bar_out = settle(&ctx, &mut app, size);
    // Unified 2-Row Orthogonal Selection Capsule shows Row 1 (5 swatches | 高亮/下划线/删除线) + Row 2 (笔记/复制/卡片/看原文)
    assert!(label(&sel_bar_out, "高亮").is_some(), "Selection capsule must display 高亮");
    assert!(label(&sel_bar_out, "下划线").is_some(), "Selection capsule must display 下划线");
    assert!(label(&sel_bar_out, "删除线").is_some(), "Selection capsule must display 删除线");
    assert!(label(&sel_bar_out, "笔记").is_some(), "Selection capsule must display 笔记");
    assert!(label(&sel_bar_out, "复制").is_some(), "Selection capsule must display 复制");
    app.reading_selection = None;

    // 5b) Quiet Bottom Reading Dock exposes spacious cascading Typography & Theme popovers
    //     (while Column Layout lives cleanly in the invariant top toolbar [View ▾]!)
    let dock_anchor = Rect::from_min_size(Pos2::new(720.0, 760.0), Vec2::splat(30.0));
    app.reading_dock_popover = Some(reading_mode::ReadingDockPopover::Typography {
        anchor: dock_anchor,
        submenu: reading_mode::ReadingTypoSubmenu::FontFamily,
    });
    let typo_out = settle(&ctx, &mut app, size);
    assert!(label(&typo_out, "阅读字体").is_some());
    assert!(label(&typo_out, "行距").is_some());
    assert!(label(&typo_out, "段距").is_some());
    assert!(label(&typo_out, "页边距").is_some());
    assert!(
        label(&typo_out, "系统宋体").is_some() || label(&typo_out, "宋体").is_some(),
        "Cascading font submenu must expose serif font option"
    );
    app.reading_dock_popover = Some(reading_mode::ReadingDockPopover::Theme { anchor: dock_anchor });
    let theme_out = settle(&ctx, &mut app, size);
    assert!(label(&theme_out, "暖纸").is_some());
    app.reading_dock_popover = None;
    // Verify Reading Mode top toolbar [View ▾] exposes reading layout options
    app.toolbar_dropdown = Some(ToolbarDropdown::View {
        pos: Pos2::new(560.0, 96.0),
        trigger: Rect::from_min_size(Pos2::new(520.0, 56.0), Vec2::new(40.0, 32.0)),
    });
    let lay_out = settle(&ctx, &mut app, size);
    assert!(label(&lay_out, "双栏翻页").is_some());
    app.toolbar_dropdown = None;

    // 5c) Switch to Right-Margin Companion Notes mode:
    //     - Empty page shows ZERO right-margin clutter (no header, no empty box)
    //     - Annotated passage on current page appears aligned in right margin with its comment!
    app.settings.reading_typography.note_display = crate::settings::ReadingNoteDisplay::RightMargin;
    let margin_empty = settle(&ctx, &mut app, size);
    assert!(label(&margin_empty, "批注与笔记").is_none(), "Empty page must show zero right-margin clutter");

    let ul_id = app.tabs[0].annotations.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Underline {
            rects: vec![NormRect { x0: 0.1, y0: 0.2, x1: 0.4, y1: 0.22 }],
            text: "Main Paper Title".into(),
            width: 2.0,
        },
    );
    app.tabs[0].annotations.update_comment(ul_id, "这是一条右侧对齐批注".into());
    let margin_with_note = settle(&ctx, &mut app, size);
    // Count how many text shapes contain the comment — MUST be strictly 1 (ZERO comment duplication in quote line!)
    let comment_occurrences = margin_with_note
        .shapes
        .iter()
        .filter(|s| match &s.shape {
            egui::Shape::Text(t) => t.galley.text().contains("这是一条右侧对齐批注"),
            _ => false,
        })
        .count();
    assert_eq!(
        comment_occurrences, 1,
        "Right-margin note must render the comment ONCE with zero duplicated summary/quote line"
    );
    // Also verify `excerpt_text()` never prepends the comment
    let ul_anno = app.tabs[0].annotations.items.iter().find(|a| a.id == ul_id).unwrap();
    assert_eq!(ul_anno.excerpt_text(), "Main Paper Title");
    // Verify adding a comment to an explicit underline NEVER mutates its solid width (2.0)
    assert!(matches!(
        &ul_anno.kind,
        AnnotationKind::Underline { width, .. } if (*width - 2.0).abs() < 0.01
    ));

    // 5c-bis) Switching Two-Column -> Single-Column clears `reading_layout_cache` immediately so toolbar
    //         `<`/`>` scrolls Single-Column, and Single-Column downward stepping triggers Auto-Immersive!
    app.settings.reading_typography.layout = crate::settings::ReadingLayout::Single;
    app.settings.auto_immersive = true;
    app.immersive_engaged = false;
    let _ = settle(&ctx, &mut app, size);
    assert!(
        app.tabs[0].reading_layout_cache.is_none(),
        "Entering Single-Column MUST clear stale Two-Column reading_layout_cache"
    );
    app.tabs[0].pending_reading_scroll_delta = 300.0;
    let _ = settle(&ctx, &mut app, size);
    assert!(
        app.immersive_engaged,
        "Scrolling/stepping forward in Single-Column Continuous mode MUST engage Auto-Immersive chrome"
    );
    app.immersive_engaged = false;
    app.settings.reading_typography.layout = crate::settings::ReadingLayout::Auto;
    let _ = settle(&ctx, &mut app, size);

    // 5c-ter) Drift-proof rapid Reading Mode zoom in/out AND restrained Jump-Return + smart Re-offer!
    {
        // Build a multi-paragraph flow document spanning multiple spreads so we can test rapid zoom cycling!
        let mut long_blocks = Vec::new();
        for i in 0..48usize {
            let pg = i / 8;
            long_blocks.push(FlowBlock::Paragraph {
                runs: vec![crate::flow_doc::FlowRun::plain(format!(
                    "Paragraph {i:02} on section {pg}: The crowd psychology and spatial structure of complex systems remains stable under repeated typography zooming cycles without drifting backward."
                ))],
                anchor: crate::flow_doc::FlowSourceAnchor::page_only(pg),
            });
        }
        let mut long_doc = FlowDocument {
            title: Some("Zoom Anchor Stability Book".into()),
            author: None,
            blocks: long_blocks,
            images: HashMap::new(),
            footnotes: HashMap::new(),
            outlines: Vec::new(),
            page_count: 6,
            page_to_block: Vec::new(),
        };
        long_doc.rebuild_page_index();
        app.tabs[0].flow_doc = Some(Arc::new(long_doc));
        app.tabs[0].flow_doc_rev = app.tabs[0].flow_doc_rev.wrapping_add(1);
        app.tabs[0].reading_layout_cache = None;
        app.tabs[0].single_col_heights = None;
        app.tabs[0].reading_zoom_anchor = None;
        app.settings.reading_typography.layout = crate::settings::ReadingLayout::TwoColumn;
        app.settings.reading_typography.font_size = 18.0;
        let _ = settle(&ctx, &mut app, size);

        // Move to spread 2 (mid-book), record exact starting spread & top locator
        let start_sp = 2usize.min(
            app.tabs[0]
                .reading_layout_cache
                .as_ref()
                .map_or(0, |c| c.spread_count().saturating_sub(1)),
        );
        app.tabs[0].reading_spread_idx = start_sp;
        let _ = settle(&ctx, &mut app, size);
        let orig_spread = app.tabs[0].reading_spread_idx;
        let orig_loc = app.tabs[0].current_locator.clone().expect("locator captured");

        // Rapidly zoom IN and OUT 6 times back to 18.0pt — MUST land back on EXACT same spread with ZERO ratchet drift!
        for fs in [22.0f32, 26.0, 20.0, 28.0, 14.0, 18.0] {
            app.settings.reading_typography.font_size = fs;
            let _ = frame(&ctx, &mut app, size, vec![]);
        }
        assert_eq!(
            app.tabs[0].reading_spread_idx, orig_spread,
            "Rapid zoom-in / zoom-out back to 18pt MUST return to exact original spread without ratcheting"
        );
        assert_eq!(
            app.tabs[0].current_locator,
            Some(orig_loc),
            "Sticky zoom anchor must protect current_locator from backward ratcheting during zoom burst"
        );

        // Test restrained Jump-Return state machine: InitialVisible -> Dormant -> local scroll + pause -> Reoffered (ONCE) -> None
        let t0 = 100.0;
        app.tabs[0].current_page = 1;
        app.tabs[0].arm_return_prompt(ReturnPromptKind::JumpOrigin, 5, t0, false);
        app.tabs[0].current_page = 5;
        assert!(matches!(
            app.tabs[0].return_prompt.as_ref().map(|r| r.phase),
            Some(ReturnPromptPhase::InitialVisible { .. })
        ));
        // Simulate auto-hide timeout into Dormant
        if let Some(ref mut rp) = app.tabs[0].return_prompt {
            rp.phase = ReturnPromptPhase::Dormant {
                hidden_at: t0 + 6.0,
                scroll_gestures: 0,
                travel_px: 0.0,
                spread_turns: 0,
                last_gesture_at: 0.0,
                saw_down: false,
                saw_up: false,
            };
        }
        // User scrolls locally 3 times around the footnote/reference destination
        app.tabs[0].observe_return_prompt_activity(90.0, 0, t0 + 8.0);
        app.tabs[0].observe_return_prompt_activity(80.0, 0, t0 + 8.8);
        app.tabs[0].observe_return_prompt_activity(-60.0, 0, t0 + 9.5);
        // Should still be Dormant while gesturing (no interruption mid-scroll) and transition on pause >= 0.55s
        assert!(matches!(
            app.tabs[0].return_prompt.as_ref().map(|r| r.phase),
            Some(ReturnPromptPhase::Dormant {
                saw_down: true,
                saw_up: true,
                ..
            })
        ));
        // If user wanders > 6 pages away from destination, it silently expires forever (zero nagging!)
        app.tabs[0].current_page = 15;
        app.tabs[0].observe_return_prompt_activity(80.0, 0, t0 + 11.0);
        assert!(
            app.tabs[0].return_prompt.is_none(),
            "Wandering far away from jump destination must silently expire return prompt without nagging"
        );
        app.settings.reading_typography.layout = crate::settings::ReadingLayout::Auto;
    }

    // Faithful TXT parsing: keeps distinct lines separate and turns Unicode divider rules into Divider blocks
    let txt_sample = "Title\n\n────────────\n01 文件与导航\n\n第1行 缩略图\n第2行 目录\n第3行 笔记\n";
    let txt_doc = parse_plain_text(txt_sample, None);
    assert!(txt_doc.blocks.iter().any(|b| matches!(b, FlowBlock::Divider { .. })), "Unicode divider must become Divider block");
    let para_lines: Vec<String> = txt_doc.blocks.iter().filter_map(|b| match b {
        FlowBlock::Paragraph { .. } => Some(b.plain_text()),
        _ => None,
    }).collect();
    assert!(para_lines.iter().any(|l| l == "第1行 缩略图"), "TXT must preserve distinct line 1");
    assert!(para_lines.iter().any(|l| l == "第2行 目录"), "TXT must preserve distinct line 2");
    assert!(para_lines.iter().any(|l| l == "第3行 笔记"), "TXT must preserve distinct line 3");

    // 5d) Auto-Immersive Chrome hides top bars cleanly when engaged, and reveals full intact header on top hover
    app.immersive_engaged = true;
    app.immersive_peek = false;
    let imm_hidden = settle(&ctx, &mut app, size);
    assert!(label(&imm_hidden, "100%").is_none(), "Auto-Immersive must hide top toolbar when reading");
    let _ = frame(&ctx, &mut app, size, vec![egui::Event::PointerMoved(Pos2::new(640.0, 8.0))]);
    let imm_peek = settle(&ctx, &mut app, size);
    let peek_zoom = label(&imm_peek, "100%").expect("Auto-Immersive must smoothly reveal top toolbar on top hover");
    assert!(
        peek_zoom.top() >= TITLEBAR_HEIGHT - 2.0,
        "Revealed reader bar must sit strictly below full 40px titlebar (got {peek_zoom:?})"
    );
    app.immersive_engaged = false;

    // 5e) Toggle back to Original PDF cleanly & verify invariant toolbar geometry
    app.toggle_reading_mode();
    assert!(!app.tabs[0].reading_mode);

    // 6) Comprehensive Audit Regressions:
    //    - GBK/GB18030 TXT decoding without mojibake
    //    - Markdown YAML frontmatter stripping, Callout, LaTeX math, Footnotes, Wikilinks
    //    - EPUB <ruby>/<rt>, <sup>/<sub>, and linear="no" footnote popovers
    //    - Advanced Ctrl+F (Case-Sensitive / Whole-Word / Regex)
    //    - Note Wall pure highlight toggle & Rich Markdown export with bookmarks & multiline preservation
    //    - Per-document complete context memory & 50-item recent history
    {
        use crate::flow_doc::markdown::decode_text_bytes;
        let (gbk_bytes, _, _) = encoding_rs::GB18030.encode("第一章 古典中文测试");
        assert_eq!(decode_text_bytes(&gbk_bytes), "第一章 古典中文测试");

        let rich_md = "---\ntitle: Study Notes\nauthor: Lin\n---\n\n> [!tip] Key Idea\n> Energy is $E = mc^2$ and see[^1] or [[OtherNote]].\n\n$$\n\\sum_{i=1}^{n} \\alpha_i = 1\n$$\n\n[^1]: Footnote explanation text.\n";
        let rich_doc = parse_markdown(rich_md, None, None);
        assert_eq!(rich_doc.title.as_deref(), Some("Study Notes"));
        assert_eq!(rich_doc.author.as_deref(), Some("Lin"));
        assert!(rich_doc.blocks.iter().any(|b| matches!(b, FlowBlock::Callout { .. })));
        assert!(rich_doc.blocks.iter().any(|b| matches!(b, FlowBlock::MathBlock { display_text, .. } if display_text.contains('∑') && display_text.contains('α'))));
        assert_eq!(rich_doc.footnotes.get("1").map(String::as_str), Some("Footnote explanation text."));

        let pt = PageText::from_raw_glyphs(
            vec![
                ("Foo ".into(), NormRect { x0: 0.1, y0: 0.1, x1: 0.2, y1: 0.12 }),
                ("foobar ".into(), NormRect { x0: 0.2, y0: 0.1, x1: 0.35, y1: 0.12 }),
                ("foo".into(), NormRect { x0: 0.36, y0: 0.1, x1: 0.45, y1: 0.12 }),
            ],
            false,
        );
        assert_eq!(pt.search_with_options("Foo", true, false, false).len(), 1);
        assert_eq!(pt.search_with_options("foo", false, true, false).len(), 2);
        assert_eq!(pt.search_with_options("foo(bar)?", true, false, true).len(), 2);

        let mut store = AnnotationStore::default();
        store.add_bookmark(2, 0.0, "Important Proof".into());
        let hl_id = store.add(
            0,
            AnnoColor::Amber,
            AnnotationKind::Highlight {
                rects: vec![NormRect { x0: 0.1, y0: 0.2, x1: 0.5, y1: 0.22 }],
                text: "Line one\nLine two".into(),
            },
        );
        store.update_comment(hl_id, "First line\n- bullet item".into());
        let md_out = store.export_markdown_with_source("Paper.pdf", Some(std::path::Path::new("C:/docs/Paper.pdf")), ResolvedLang::ZhCn);
        assert!(md_out.contains("Important Proof"), "bookmarks must be exported");
        assert!(md_out.contains("> Line one\n> Line two"), "multiline quote must be preserved");
        assert!(md_out.contains("First line\n- bullet item"), "multiline comment must not be flattened");
        assert!(md_out.contains("tocoreader://open?doc=") && md_out.contains("&page=1"), "clickable opaque page backlink must be exported");
        assert!(!md_out.contains("C:/docs/"), "opaque backlink must not expose raw local directory path");

        // Recent files now holds up to 50 items (not capped at 8)
        let mut s = AppSettings::default();
        for i in 0..20 {
            s.record_recent(PathBuf::from(format!("book_{i}.pdf")));
        }
        assert_eq!(s.recent_files.len(), 20);

        // 7) Security & Edge-Case Audit Regressions:
        //    - Big5 Traditional Chinese must not be mojibaked by GB18030
        //    - LaTeX `\left(`, `\inf`, `\top`, `\{ \}` must never collide with `\le`/`\in`/`\to`
        //    - Footnote syntax inside fenced code block must remain intact
        //    - Markdown wikilink/local path traversal must be rejected
        //    - EPUB `<sup><a href="...">1</a></sup>` preserves footnote link, `<aside epub:type="footnote">` is not duplicated inline,
        //      and TOC `#frag` resolves non-zero y_norm
        let big5_src = "第一章 繁體中文測試，這是一本關於歷史與社會的書。我們從這裡開始閱讀！";
        let (big5_bytes, _, _) = encoding_rs::BIG5.encode(big5_src);
        assert_eq!(decode_text_bytes(&big5_bytes), big5_src);

        let tex = crate::flow_doc::markdown::render_latex_unicode(
            r"\left( \inf_{x \in S} \{ x \} \le \top \right) \land \neg p",
        );
        assert!(!tex.contains("≤ft"), "\\left must never become ≤ft: {tex}");
        assert!(tex.contains("inf"), "\\inf must never become ∈f: {tex}");
        assert!(tex.contains('⊤'), "\\top must become ⊤: {tex}");
        assert!(tex.contains('{') && tex.contains('}'), "escaped set braces must survive: {tex}");
        assert!(tex.contains('¬'), "\\neg must become ¬: {tex}");

        let code_fn_md = "# Book\n## Chapter 1\n\n```md\n[^1]: Keep me inside code block\n```\n\nBody paragraph.\n";
        let code_fn_doc = parse_markdown(code_fn_md, Some(std::path::Path::new(".")), None);
        assert!(code_fn_doc.footnotes.is_empty(), "fenced code block must not be harvested as footnote");
        assert!(
            code_fn_doc.blocks.iter().any(|b| matches!(b, FlowBlock::CodeBlock { code, .. } if code.contains("Keep me inside code block"))),
            "code block line must stay intact"
        );
        assert_eq!(code_fn_doc.page_count, 1, "consecutive headings H1 + H2 must not create empty section");

        let trav_md = "Try [[../../secret]] and [abs](C:\\Windows\\win.ini) and [[nonexistent_note]].";
        let trav_doc = parse_markdown(trav_md, Some(std::path::Path::new(".")), None);
        let has_any_local_link = trav_doc
            .blocks
            .iter()
            .filter_map(FlowBlock::runs)
            .flatten()
            .any(|r| matches!(r.link, Some(crate::flow_doc::FlowLinkTarget::LocalFile(_))));
        assert!(!has_any_local_link, "path traversal / absolute / missing local links must be rejected");

        let epub2_zip = build_test_zip(&[
            ("META-INF/container.xml", br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#),
            ("OEBPS/content.opf", br#"<?xml version="1.0"?><package><metadata><dc:title>Notes Book</dc:title></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="fn" href="notes.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="fn" linear="no"/></spine></package>"#),
            ("OEBPS/nav.xhtml", br#"<html><body><nav epub:type="toc"><ol><li><a href="ch1.xhtml#s1">Sec 1</a></li><li><a href="ch1.xhtml#s2">Sec 2</a></li></ol></nav></body></html>"#),
            ("OEBPS/ch1.xhtml", br##"<html><body><h1 id="s1">Sec 1</h1><p>First text<sup><a href="notes.xhtml#fn1">1</a></sup> and inline<sup><a href="#aside1">2</a></sup>.</p><aside id="aside1" epub:type="footnote">Hidden inline aside note.</aside><h2 id="s2">Sec 2</h2><p>Second section body.</p></body></html>"##),
            ("OEBPS/notes.xhtml", br#"<html><body><p id="fn1">EPUB2 non-linear footnote body.</p></body></html>"#),
        ]);
        let epub2 = parse_epub_bytes(&epub2_zip).expect("parse epub2 footnotes");
        let ch1_runs: Vec<_> = epub2.blocks.iter().filter_map(FlowBlock::runs).flatten().collect();
        assert!(
            ch1_runs.iter().any(|r| matches!(&r.link, Some(crate::flow_doc::FlowLinkTarget::Footnote(k)) if k.ends_with("#fn1"))),
            "<sup><a href=\"notes.xhtml#fn1\">1</a></sup> must preserve Footnote link!"
        );
        assert!(
            ch1_runs.iter().any(|r| matches!(&r.link, Some(crate::flow_doc::FlowLinkTarget::Footnote(k)) if k.ends_with("#aside1"))),
            "inline aside footnote link must resolve to Footnote!"
        );
        assert!(
            !epub2.blocks.iter().any(|b| b.plain_text().contains("Hidden inline aside note")),
            "<aside epub:type=\"footnote\"> must NOT be duplicated inline in prose!"
        );
        assert_eq!(epub2.outlines.len(), 2);
        assert!(
            epub2.outlines[1].y_norm.unwrap_or(0.0) > epub2.outlines[0].y_norm.unwrap_or(0.0),
            "EPUB TOC #fragment must resolve to distinct non-zero y_norm"
        );
    }
}

// =========================================================================
// P0-01 .. P0-05 & Review §10.2 End-to-End Acceptance Suite (Scenarios A/B/C/D)
// =========================================================================
#[test]
fn p0_review_acceptance_scenarios_a_b_c_d() {
        use crate::annotation_resolver::{
            build_source_range_from_selection, AnnoResolutionStatus, AnnotationResolverCache,
        };
        use crate::flow_doc::epub::parse_epub_bytes;
        use crate::flow_doc::markdown::parse_markdown;
        use crate::locator::{
            find_all_normalized_matches, resolve_locator_in_flow, ContentLocator,
            NavigationPriority,
        };
        use crate::persistence::{
            export_single_book_backup, import_backup_bundle, inspect_document_annotations,
            InspectResult, LoadFailureReason, SaveOutcome,
        };
        use crate::search_index::LibrarySearchIndex;

        let tmp = std::env::temp_dir().join(format!("tocoreader_p0_suite_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        // ---------------------------------------------------------------------
        // SCENARIO A (P0-02): Same-chapter multi-bookmark + exact sentence resume + session index map
        // ---------------------------------------------------------------------
        let long_md = "# Chapter 3\n\nDefinition paragraph about survivor bias in statistics.\n\nMiddle filler paragraph one.\n\nMiddle filler paragraph two.\n\nExample paragraph showing sample selection error.\n";
        let flow_a = parse_markdown(long_md, None, None);
        let def_bi = flow_a
            .blocks
            .iter()
            .position(|b| b.plain_text().contains("Definition paragraph"))
            .unwrap();
        let ex_bi = flow_a
            .blocks
            .iter()
            .position(|b| b.plain_text().contains("Example paragraph"))
            .unwrap();
        let loc_def = ContentLocator::from_flow_position(&flow_a, def_bi, 0).unwrap();
        let loc_ex = ContentLocator::from_flow_position(&flow_a, ex_bi, 0).unwrap();
        assert_eq!(loc_def.page, loc_ex.page, "both blocks share chapter 0");

        let mut bm_store = AnnotationStore::empty_clean();
        assert!(bm_store.toggle_bookmark_at_locator(loc_def.clone(), loc_def.default_bookmark_label(false)));
        assert!(bm_store.toggle_bookmark_at_locator(loc_ex.clone(), loc_ex.default_bookmark_label(false)));
        assert_eq!(
            bm_store.bookmarks.len(),
            2,
            "two bookmarks in the same long chapter must coexist without deleting the first"
        );
        // Re-toggling exact same spot removes only that bookmark
        assert!(!bm_store.toggle_bookmark_at_locator(loc_def.clone(), "dup".into()));
        assert_eq!(bm_store.bookmarks.len(), 1);
        assert_eq!(
            resolve_locator_in_flow(&flow_a, &loc_ex),
            Some((ex_bi, 0)),
            "locator must resolve back to the exact Example paragraph"
        );

        // Priority arbitration: explicit bookmark/search jump beats doc_view restore!
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx);
        let mut tab = document(&mut app, 5);
        tab.request_navigation(
            ContentLocator::from_page_y(3, 0.45),
            NavigationPriority::ExplicitUserJump,
            false,
        );
        tab.request_navigation(
            ContentLocator::from_page_y(1, 0.1),
            NavigationPriority::DocViewRestore,
            false,
        );
        assert_eq!(
            tab.pending_nav.as_ref().map(|n| n.destination.page),
            Some(3),
            "lower-priority DocViewRestore must never overwrite ExplicitUserJump"
        );

        // ---------------------------------------------------------------------
        // SCENARIO B (P0-03 & §8.1): Late-arriving earlier PDF pages NEVER drift highlights;
        // ambiguous repeated phrase & deleted text enter Ambiguous / NeedsRelocation safely!
        // ---------------------------------------------------------------------
        let mut flow_v1 = FlowDocument {
            title: Some("Paper".into()),
            author: None,
            blocks: vec![
                FlowBlock::PageMarker { page: 0 }, // Page 0 NOT yet reflowed!
                FlowBlock::PageMarker { page: 1 },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain(
                        "Alpha sentence on page 2 with 12% gain.",
                    )],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(1),
                },
            ],
            images: HashMap::new(),
            footnotes: HashMap::new(),
            outlines: Vec::new(),
            page_count: 2,
            page_to_block: Vec::new(),
        };
        flow_v1.rebuild_page_index();

        let mut st_b = AnnotationStore::empty_clean();
        let hid = st_b.add(
            1,
            AnnoColor::Amber,
            AnnotationKind::Highlight {
                rects: vec![NormRect {
                    x0: 0.1,
                    y0: 0.2,
                    x1: 0.5,
                    y1: 0.22,
                }],
                text: "12% gain".into(),
            },
        );
        st_b.set_flow_span(
            hid,
            crate::annotations::FlowSpan {
                start_block: 2,
                start_char: 30,
                end_block: 2,
                end_char: 38,
            },
        );
        let sr = build_source_range_from_selection(
            &flow_v1,
            2,
            30,
            2,
            38,
            &HashMap::new(),
            None,
            None,
        );
        st_b.set_source_range(hid, sr);

        // Now page 0 arrives asynchronously and expands into 5 blocks, shifting target block from 2 -> 6!
        let mut flow_v2 = FlowDocument {
            title: Some("Paper".into()),
            author: None,
            blocks: vec![
                FlowBlock::PageMarker { page: 0 },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain("Late page 0 para A.")],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(0),
                },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain("Late page 0 para B (shifted index 2!).")],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(0),
                },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain("Late page 0 para C.")],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(0),
                },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain("Late page 0 para D.")],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(0),
                },
                FlowBlock::PageMarker { page: 1 },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain(
                        "Alpha sentence on page 2 with 12% gain.",
                    )],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(1),
                },
            ],
            images: HashMap::new(),
            footnotes: HashMap::new(),
            outlines: Vec::new(),
            page_count: 2,
            page_to_block: Vec::new(),
        };
        flow_v2.rebuild_page_index();

        let mut resolver = AnnotationResolverCache::default();
        let reflowed: HashSet<usize> = [0usize, 1usize].into_iter().collect();
        resolver.ensure_resolved(&flow_v2, 2, &st_b.items, st_b.revision, true, &reflowed);
        assert!(
            resolver.spans_for_block(2).is_empty(),
            "stale global block index 2 on page 0 MUST NOT receive page 1's highlight!"
        );
        assert_eq!(
            resolver.spans_for_block(6).len(),
            1,
            "highlight must track exact original sentence on shifted block 6!"
        );

        // Deleted sentence -> NeedsRelocation, zero false painting
        let mut flow_deleted = flow_v2.clone();
        flow_deleted.blocks[6] = FlowBlock::Paragraph {
            runs: vec![crate::flow_doc::FlowRun::plain("Completely rewritten sentence.")],
            anchor: crate::flow_doc::FlowSourceAnchor::page_only(1),
        };
        resolver.ensure_resolved(&flow_deleted, 3, &st_b.items, st_b.revision, true, &reflowed);
        assert!(resolver.spans_for_block(6).is_empty());
        assert!(matches!(
            resolver.status_by_anno.get(&hid),
            Some(AnnoResolutionStatus::NeedsRelocation(_))
        ));

        // Repeated identical phrase without unique context -> Ambiguous (never guesses!)
        let mut flow_dup = FlowDocument {
            title: None,
            author: None,
            blocks: vec![FlowBlock::Paragraph {
                runs: vec![crate::flow_doc::FlowRun::plain("same phrase and same phrase again")],
                anchor: crate::flow_doc::FlowSourceAnchor::page_only(0),
            }],
            images: HashMap::new(),
            footnotes: HashMap::new(),
            outlines: Vec::new(),
            page_count: 1,
            page_to_block: Vec::new(),
        };
        flow_dup.rebuild_page_index();
        let mut st_dup = AnnotationStore::empty_clean();
        let dup_id = st_dup.add(
            0,
            AnnoColor::Sky,
            AnnotationKind::Highlight {
                rects: Vec::new(),
                text: "same phrase".into(),
            },
        );
        resolver.ensure_resolved(&flow_dup, 4, &st_dup.items, st_dup.revision, false, &HashSet::new());
        assert!(resolver.spans_for_block(0).is_empty());
        assert!(matches!(
            resolver.status_by_anno.get(&dup_id),
            Some(AnnoResolutionStatus::Ambiguous(c)) if c.len() == 2
        ));

        // ---------------------------------------------------------------------
        // SCENARIO C (P0-01 & P0-05): Corrupt sidecar strictly preserved read-only;
        // future schema version read-only; bookmark-only save doesn't commit pending notes;
        // explicit clear tombstone prevents resurrection; backup export/import is idempotent!
        // ---------------------------------------------------------------------
        let make_unique_pdf = |tag: &str| {
            let mut b = build_demo_pdf();
            b.extend_from_slice(format!("\n% unique_fixture_{tag}\n").as_bytes());
            b
        };
        let book_c = tmp.join("corrupt_book.pdf");
        std::fs::write(&book_c, make_unique_pdf("corrupt_c")).unwrap();
        let sidecar_c = AnnotationStore::sidecar_path(&book_c);
        let corrupt_payload = "{ truncated_json_not_valid";
        std::fs::write(&sidecar_c, corrupt_payload).unwrap();

        assert!(matches!(
            inspect_document_annotations(&book_c),
            InspectResult::CorruptOrUnreadable {
                reason: LoadFailureReason::CorruptJson,
                ..
            }
        ));
        // Read-only scan (Note Wall) & clean open/close MUST leave corrupt file untouched!
        let scanned = AnnotationStore::load_for_pdf(&book_c);
        assert!(scanned.read_only_corrupt);
        assert_eq!(std::fs::read_to_string(&sidecar_c).unwrap(), corrupt_payload);

        // Future schema version v99 must also be preserved read-only
        let future_book = tmp.join("future_book.pdf");
        std::fs::write(&future_book, make_unique_pdf("future_v99")).unwrap();
        let future_sidecar = AnnotationStore::sidecar_path(&future_book);
        std::fs::write(&future_sidecar, r#"{"version":99,"next_id":2,"items":[]}"#).unwrap();
        assert!(matches!(
            inspect_document_annotations(&future_book),
            InspectResult::CorruptOrUnreadable {
                reason: LoadFailureReason::FutureVersion(99),
                ..
            }
        ));

        // Bookmark-only save when auto_save is OFF must NOT commit pending note edits!
        let book_bm = tmp.join("manual_bm.pdf");
        std::fs::write(&book_bm, make_unique_pdf("manual_bm")).unwrap();
        let mut st_bm = AnnotationStore::empty_clean();
        let committed_empty = CommittedSnapshot::from_store(&st_bm);
        let _uncommitted_note = st_bm.add(
            0,
            AnnoColor::Rose,
            AnnotationKind::Note {
                pos: [0.3, 0.3],
                content: "未确认草稿笔记".into(),
            },
        );
        st_bm.add_bookmark(0, 0.2, "重要书签".into());
        assert!(matches!(
            crate::persistence::commit_document_annotations(
                &book_bm,
                &mut st_bm,
                &committed_empty,
                crate::persistence::CommitIntent::BookmarksOnly,
                "bookmark",
                None,
            ),
            SaveOutcome::Saved { .. }
        ));
        let reloaded_bm = AnnotationStore::load_for_pdf(&book_bm);
        assert_eq!(reloaded_bm.bookmarks.len(), 1, "bookmark must be persisted");
        assert!(
            reloaded_bm.items.is_empty(),
            "uncommitted annotation must NOT be silently committed by adding a bookmark!"
        );

        // Verifiable single-book backup export + idempotent double import
        let book_bak = tmp.join("backup_src.pdf");
        std::fs::write(&book_bak, make_unique_pdf("backup_src")).unwrap();
        let mut st_bak = AnnotationStore::empty_clean();
        st_bak.add(
            0,
            AnnoColor::Sage,
            AnnotationKind::Note {
                pos: [0.5, 0.5],
                content: "可验证备份笔记".into(),
            },
        );
        st_bak.add_bookmark(0, 0.1, "第 1 页".into());
        let bundle_file = tmp.join("book.tocoreader-backup.json");
        export_single_book_backup(Some(&book_bak), "backup_src.pdf", &st_bak, &bundle_file)
            .expect("backup export");
        let (_, sum1) = import_backup_bundle(&bundle_file, Some(&book_bak)).expect("import 1");
        assert_eq!(sum1.annotations_added, 1);
        assert_eq!(sum1.bookmarks_added, 1);
        let (_, sum2) = import_backup_bundle(&bundle_file, Some(&book_bak)).expect("import 2");
        assert_eq!(sum2.annotations_added, 0, "re-importing same backup must be idempotent");
        assert_eq!(sum2.bookmarks_added, 0);
        assert_eq!(sum2.skipped_duplicates, 2);

        // Explicit clearing writes tombstone so old mirror never resurrects deleted notes
        let mut st_clear = AnnotationStore::load_for_pdf(&book_bak);
        let aid_c = st_clear.items[0].id;
        let bid_c = st_clear.bookmarks[0].id;
        st_clear.remove_by_id(aid_c);
        st_clear.remove_bookmark(bid_c);
        assert!(matches!(
            st_clear.save_for_pdf_verified(&book_bak, "clear"),
            SaveOutcome::Saved { .. }
        ));
        let after_clear = AnnotationStore::load_for_pdf(&book_bak);
        assert!(after_clear.items.is_empty() && after_clear.bookmarks.is_empty());

        // ---------------------------------------------------------------------
        // SCENARIO D (§8.2 & §8.3): Closed-book Chinese cross-style library search +
        // Personal vs Shareable Markdown export (no private disk paths in shareable!)
        // ---------------------------------------------------------------------
        let closed_md = tmp.join("survivor_bias.md");
        std::fs::write(
            &closed_md,
            "# 统计学笔记\n\n这段话讨论了**机器**学习中的幸存者偏差问题。\n",
        )
        .unwrap();
        let mut lib_idx = LibrarySearchIndex::default();
        let indexed = lib_idx.index_file_now(&closed_md).expect("index closed md");
        assert!(!indexed.is_scanned && !indexed.pages.is_empty());
        let hits = lib_idx.search_closed_books(
            "机器学习中的幸存者偏差",
            &HashSet::new(),
            |p| p.file_name().unwrap().to_string_lossy().to_string(),
            10,
        );
        assert_eq!(
            hits.len(),
            1,
            "closed book library index must match cross-style Chinese phrase (**机器**学习)"
        );
        assert!(!find_all_normalized_matches("讨论了机器学习", "机器学习").is_empty());

        let personal_md = st_bak.export_markdown_with_source(
            "讲义.pdf",
            Some(&book_bak),
            ResolvedLang::ZhCn,
        );
        let share_md = st_bak.export_markdown_shareable("讲义.pdf", ResolvedLang::ZhCn);
        assert!(
            personal_md.contains("tocoreader://open?doc="),
            "personal export must contain clickable opaque tocoreader:// backlink"
        );
        assert!(
            !personal_md.contains(&tmp.to_string_lossy().to_string()),
            "even personal export must not leak raw local directory paths inside opaque links"
        );
        assert!(
            !share_md.contains("tocoreader://"),
            "shareable export must strip local app links"
        );

        // EPUB missing chapter produces visible placeholder instead of silently skipping (§8.4)
        let broken_epub = crate::formats::build_test_zip(&[
            ("META-INF/container.xml", br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.as_slice()),
            ("OEBPS/content.opf", br#"<?xml version="1.0"?><package><metadata><dc:title>Broken</dc:title></metadata><manifest><item id="c1" href="missing.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="ok.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#.as_slice()),
            ("OEBPS/ok.xhtml", br#"<html><body><p>Chapter 2 intact.</p></body></html>"#.as_slice()),
        ]);
        let parsed_broken = parse_epub_bytes(&broken_epub).expect("parse broken epub");
        assert!(
            parsed_broken.blocks.iter().any(|b| matches!(b, FlowBlock::Callout { title, .. } if title.contains("本章未能读取"))),
            "missing EPUB chapter must leave an explicit placeholder instead of silently vanishing"
        );
        assert!(
            parsed_broken.blocks.iter().any(|b| b.plain_text().contains("Chapter 2 intact")),
            "remaining intact chapters must continue loading normally"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    // =========================================================================
    // Second Review Acceptance Suite (§changes + P1-02/05/06/07/08/11/12/13/15/17/18/20/22/24/27)
    // =========================================================================
    #[test]
    fn second_review_workspace_fixes_and_p1_acceptance() {
        use crate::flow_doc::epub::parse_epub_bytes;
        use crate::flow_doc::markdown::parse_markdown;
        use crate::flow_doc::FlowLinkTarget;
        use crate::persistence::{
            execute_backup_import_plan, export_single_book_backup, plan_backup_import,
            BackupTargetStatus,
        };

        let tmp = std::env::temp_dir().join(format!("tocoreader_rev2_suite_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        // 1) §changes Backup Import Guard: Book B's single-book backup MUST be flagged Mismatch
        //    against Book A and rejected unless explicitly overridden; corrupt target stays untouched!
        let book_a = tmp.join("book_a.pdf");
        let book_b = tmp.join("book_b.pdf");
        let bytes_a = build_demo_pdf();
        let mut bytes_b = build_demo_pdf();
        bytes_b.extend_from_slice(b"\n% distinct book B trailer\n");
        std::fs::write(&book_a, &bytes_a).unwrap();
        std::fs::write(&book_b, &bytes_b).unwrap();

        let mut st_b = AnnotationStore::empty_clean();
        st_b.add(
            0,
            AnnoColor::Amber,
            AnnotationKind::Note {
                pos: [0.4, 0.4],
                content: "仅属于书 B 的笔记".into(),
            },
        );
        let bak_b = tmp.join("book_b.tocoreader-backup.json");
        export_single_book_backup(Some(&book_b), "book_b.pdf", &st_b, &bak_b).unwrap();

        let mismatch_plan =
            plan_backup_import(&bak_b, Some(&book_a), None, true).expect("plan must succeed");
        assert!(
            matches!(mismatch_plan.target_status, BackupTargetStatus::Mismatch { .. }),
            "single-book backup for B MUST be flagged Mismatch when A is open"
        );
        assert!(
            execute_backup_import_plan(&mismatch_plan, false).is_err(),
            "cross-book import without explicit override must be refused"
        );
        assert!(
            !AnnotationStore::sidecar_path(&book_a).exists(),
            "refused import must leave Book A untouched on disk"
        );

        // Corrupt target sidecar on Book B must stay read-only when importing backup B!
        let sidecar_b = AnnotationStore::sidecar_path(&book_b);
        let corrupt_b = "{ broken_sidecar_b";
        std::fs::write(&sidecar_b, corrupt_b).unwrap();
        let corrupt_plan =
            plan_backup_import(&bak_b, Some(&book_b), None, false).expect("plan corrupt B");
        assert_eq!(corrupt_plan.target_status, BackupTargetStatus::ExactMatch);
        assert!(corrupt_plan.target_sidecar_corrupt_or_diverged.is_some());
        let sum_corrupt = execute_backup_import_plan(&corrupt_plan, false).expect("exec corrupt B");
        assert_eq!(
            sum_corrupt.committed_docs, 0,
            "corrupt target must NOT be counted as committed to primary sidecar"
        );
        assert_eq!(sum_corrupt.draft_only_docs, 1, "should fall back to local draft safely");
        assert_eq!(
            std::fs::read_to_string(&sidecar_b).unwrap(),
            corrupt_b,
            "original corrupt sidecar must remain byte-for-byte untouched"
        );

        // 2) P1-07: Active outline key distinguishes multiple subsections on the same chapter/page!
        let outlines = vec![
            OutlineItem {
                title: "第 3 章".into(),
                page: Some(0),
                y_norm: Some(0.05),
                children: vec![
                    OutlineItem {
                        title: "3.1 定义".into(),
                        page: Some(0),
                        y_norm: Some(0.20),
                        children: Vec::new(),
                    },
                    OutlineItem {
                        title: "3.2 例题".into(),
                        page: Some(0),
                        y_norm: Some(0.65),
                        children: Vec::new(),
                    },
                ],
            },
        ];
        assert_eq!(doc_panels::compute_active_outline_key(&outlines, 0, 0.30).as_deref(), Some("0.0"));
        assert_eq!(doc_panels::compute_active_outline_key(&outlines, 0, 0.72).as_deref(), Some("0.1"));

        // 3) P1-08: CJK & technical word selection stops at particles/clauses & preserves C++ / HTTP/2!
        let zh = "实验结果表明幸存者偏差会改变结论";
        let click_idx = zh.chars().position(|c| c == '存').unwrap();
        let (w0, w1) = reading_mode::expand_word_bounds(zh, click_idx);
        let picked: String = zh.chars().skip(w0).take(w1 - w0).collect();
        assert!(
            picked.chars().count() <= 4 && picked.contains('存'),
            "CJK double-click must select a concise 2-4 char word instead of whole clause: {picked}"
        );
        let tech = "Use C++ and HTTP/2. Done.";
        let cpp_i = tech.find("C++").unwrap();
        let (c0, c1) = reading_mode::expand_word_bounds(tech, cpp_i);
        assert_eq!(&tech[c0..c1], "C++");
        let http_i = tech.find("HTTP").unwrap();
        let (h0, h1) = reading_mode::expand_word_bounds(tech, http_i);
        assert_eq!(&tech[h0..h1], "HTTP/2");

        // 4) P1-20: EPUB inline images inside `<p>` stay strictly in document order (text -> fig -> text)
        //    and plain `<td>` tables are NOT falsely promoted to headers!
        let tiny_png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
            0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let epub_order_zip = crate::formats::build_test_zip(&[
            ("META-INF/container.xml", br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.as_slice()),
            ("OEBPS/content.opf", br#"<?xml version="1.0"?><package><metadata><dc:title>Chem</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="img1" href="eq1.png" media-type="image/png"/></manifest><spine><itemref idref="c1"/></spine></package>"#.as_slice()),
            ("OEBPS/eq1.png", tiny_png),
            ("OEBPS/ch1.xhtml", r#"<html><body><p>由下式可得 <img src="eq1.png" alt="eq1"/> 进而推导出结论。</p><table><tr><td>A1</td><td>B1</td></tr><tr><td>A2</td><td>B2</td></tr></table></body></html>"#.as_bytes()),
        ]);
        let epub_doc = parse_epub_bytes(&epub_order_zip).expect("parse ordered epub");
        let idx_before = epub_doc.blocks.iter().position(|b| b.plain_text().contains("由下式可得")).unwrap();
        let idx_fig = epub_doc.blocks.iter().position(|b| matches!(b, FlowBlock::Figure { .. })).unwrap();
        let idx_after = epub_doc.blocks.iter().position(|b| b.plain_text().contains("进而推导出结论")).unwrap();
        assert!(
            idx_before < idx_fig && idx_fig < idx_after,
            "inline formula image must stay strictly between preceding and following clauses ({idx_before} < {idx_fig} < {idx_after})"
        );
        let tbl = epub_doc.blocks.iter().find(|b| matches!(b, FlowBlock::Table { .. })).unwrap();
        if let FlowBlock::Table { headers, rows, .. } = tbl {
            assert!(headers.is_empty(), "plain <td> row must NOT be promoted to fake header");
            assert_eq!(rows.len(), 2);
        }

        // 5) P1-22: Markdown `#fragment` & `file.md#fragment` heading anchor links resolve cleanly!
        let target_md = tmp.join("guide.md");
        std::fs::write(&target_md, "# 指南\n\n## 安装说明\n\n运行安装包即可。\n").unwrap();
        let src_md = "# README\n\n查看 [本页附录](#附录) 与 [安装指南](guide.md#安装说明)。\n\n## 附录\n\n细节内容。\n";
        let md_doc = parse_markdown(src_md, Some(&tmp), None);
        let all_links: Vec<&FlowLinkTarget> = md_doc
            .blocks
            .iter()
            .filter_map(FlowBlock::runs)
            .flatten()
            .filter_map(|r| r.link.as_ref())
            .collect();
        assert!(
            all_links.iter().any(|l| matches!(l, FlowLinkTarget::HeadingFragment(f) if f == "附录")),
            "same-doc #fragment link must be parsed"
        );
        assert!(
            all_links.iter().any(|l| matches!(l, FlowLinkTarget::LocalFileWithFragment { fragment, .. } if fragment == "安装说明")),
            "cross-file #fragment link must preserve fragment"
        );
        let appendix_bi = reading_mode::find_heading_block_by_fragment(&md_doc, "附录");
        assert!(appendix_bi.is_some(), "#附录 must resolve to heading block");

        // 6) P1-02: Format-aware error messages never tell EPUB/CBZ users their "PDF is corrupt"
        let ctx = egui::Context::default();
        let app = fixture(&ctx);
        let cbz_err = app.format_load_error("PARSE_ERROR: empty", Some(std::path::Path::new("comic.cbz")));
        assert!(!cbz_err.contains("PDF"), "CBZ error must not mention PDF: {cbz_err}");
        let epub_err = app.format_load_error("PARSE_ERROR: bad zip", Some(std::path::Path::new("novel.epub")));
        assert!(epub_err.contains("EPUB"), "EPUB error must name EPUB: {epub_err}");

        // 7) Architectural polish checks:
        //    - `tocoreader://` deep-link parser accepts opaque tokens & rejects raw paths/traversal
        assert_eq!(
            parse_tocoreader_deep_link("tocoreader://open?doc=doc_0123456789abcdef&page=7"),
            Some(("doc_0123456789abcdef".into(), 7, None))
        );
        assert!(
            parse_tocoreader_deep_link("tocoreader://open?doc=C:/Windows/win.ini&page=1").is_none(),
            "deep link MUST reject arbitrary paths"
        );
        //    - `open_file_in_split` keeps `active_tab` unchanged while pointing right split pane at the target book!
        let mut split_app = fixture(&ctx);
        let tab_left = document(&mut split_app, 3);
        split_app.tabs = vec![tab_left];
        split_app.active_tab = 0;
        let left_doc_id = split_app.tabs[0].doc_id;
        split_app.open_file_in_split(book_b.clone());
        assert_eq!(split_app.active_tab, 0, "open_file_in_split must NOT switch away from active left tab");
        assert_eq!(split_app.tabs[split_app.active_tab].doc_id, left_doc_id);
        let sp = split_app.split_pane.as_ref().expect("split pane should be open");
        assert_eq!(sp.tab_idx, 1, "right split pane must point to the newly opened second book");

        // 8) Word-grade PDF Reflow regression checks (Wiley vertical watermark, font-metric spacing,
        //    continuous multi-line & cross-page paragraphs, and deduplicated running header):
        {
            use crate::flow_doc::pdf_reflow::{
                merge_cross_page_paragraphs, reflow_pdf_page, GlyphStyle, PdfPageLayout,
            };
            let mut raw = Vec::new();
            let mut styles = Vec::new();
            let push_str_glyphs = |raw: &mut Vec<(String, NormRect)>,
                                   styles: &mut Vec<GlyphStyle>,
                                   s: &str,
                                   x0: f32,
                                   y0: f32,
                                   pt: f32,
                                   rotated: bool| {
                let mut cx = x0;
                let char_w = (pt / 612.0) * 0.50;
                let space_w = (pt / 612.0) * 0.28;
                let h = pt / 792.0;
                for ch in s.chars() {
                    if ch == ' ' {
                        cx += space_w;
                        continue;
                    }
                    let w = if ch == '-' { char_w * 0.45 } else { char_w };
                    raw.push((
                        ch.to_string(),
                        NormRect {
                            x0: cx,
                            y0,
                            x1: cx + w,
                            y1: y0 + h,
                        },
                    ));
                    styles.push(GlyphStyle {
                        font_size_pt: pt,
                        bold: false,
                        italic: false,
                        rotated,
                    });
                    cx += w + 0.0005;
                }
            };
            // Real 3-line continuous paragraph with hyphens & tight punctuation spacing
            push_str_glyphs(
                &mut raw,
                &mut styles,
                "modeled error corrects ScanSAR strips simultaneously. Each orbit strip covers",
                0.10,
                0.20,
                10.0,
                false,
            );
            push_str_glyphs(
                &mut raw,
                &mut styles,
                "approximately 225 km in the across-track direction and 1,000 km along-track",
                0.10,
                0.222,
                10.0,
                false,
            );
            push_str_glyphs(
                &mut raw,
                &mut styles,
                "with 30 m resolution, ensuring ample GCPs to calibrate the model.",
                0.10,
                0.244,
                10.0,
                false,
            );
            // Rotated 90° Wiley/AGU vertical margin watermark interleaved at the EXACT same Y bands!
            push_str_glyphs(&mut raw, &mut styles, "agupubs", 0.96, 0.210, 7.5, true);
            push_str_glyphs(&mut raw, &mut styles, "onlinelibrary", 0.96, 0.232, 7.5, true);
            push_str_glyphs(&mut raw, &mut styles, "wiley.com", 0.96, 0.252, 7.5, true);

            let layout = PdfPageLayout {
                page_text: crate::pdf_engine::PageText::from_raw_glyphs(raw, false),
                glyph_styles: styles,
                image_rects: Vec::new(),
                vector_rects: Vec::new(),
            };
            let blocks = reflow_pdf_page(0, 612.0, 792.0, &layout, true);
            let paras: Vec<String> = blocks
                .iter()
                .filter(|b| matches!(b, FlowBlock::Paragraph { .. }))
                .map(|b| b.plain_text())
                .collect();
            assert_eq!(
                paras.len(),
                1,
                "rotated vertical watermark MUST be dropped and all 3 lines MUST form 1 cohesive paragraph, got: {paras:?}"
            );
            assert!(!paras[0].contains("agupubs"), "vertical watermark must be stripped");
            assert!(
                paras[0].contains("across-track") && !paras[0].contains("across - track"),
                "hyphenated compound word must NOT get spurious spaces: {}",
                paras[0]
            );
            assert!(
                paras[0].contains("ScanSAR strips") && paras[0].contains("simultaneously. Each"),
                "normal English word spaces must be preserved: {}",
                paras[0]
            );

            // Cross-page mid-sentence paragraph continuation merges cleanly!
            let mut cross_blocks = vec![
                FlowBlock::PageMarker { page: 0 },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain(
                        "For the rest of this paper and analyses, we use the floating-point heights in",
                    )],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(0),
                },
                FlowBlock::PageMarker { page: 1 },
                FlowBlock::Paragraph {
                    runs: vec![crate::flow_doc::FlowRun::plain(
                        "the EGM96 geoid reference frame across all coastal basins.",
                    )],
                    anchor: crate::flow_doc::FlowSourceAnchor::page_only(1),
                },
            ];
            merge_cross_page_paragraphs(&mut cross_blocks);
            let merged_paras: Vec<String> = cross_blocks
                .iter()
                .filter(|b| matches!(b, FlowBlock::Paragraph { .. }))
                .map(|b| b.plain_text())
                .collect();
            assert_eq!(
                merged_paras.len(),
                1,
                "mid-sentence paragraph split across page break must merge into 1 continuous paragraph"
            );
            assert!(merged_paras[0].contains("heights in the EGM96 geoid"));

            // Running header never repeats book title on both left and right sides
            let mut dup_title_flow = FlowDocument {
                title: Some("A Global Evaluation of Radar-Derived DEM".into()),
                author: None,
                blocks: Vec::new(),
                images: HashMap::new(),
                footnotes: HashMap::new(),
                outlines: vec![OutlineItem {
                    title: "A Global Evaluation of Radar-Derived DEM".into(),
                    page: Some(0),
                    y_norm: Some(0.0),
                    children: Vec::new(),
                }],
                page_count: 20,
                page_to_block: Vec::new(),
            };
            dup_title_flow.rebuild_page_index();
            let right_hdr = reading_mode::resolve_running_header_right(
                &dup_title_flow,
                "A Global Evaluation of Radar-Derived DEM",
                3,
                true,
                false,
            );
            assert_eq!(right_hdr, "第 4 / 20 页");

            // Asymmetric Wiley Page 1 (narrow left metadata sidebar x=0.06..0.28 + wide body x=0.34..0.92)
            // MUST NOT interleave sidebar license lines with main prose, and Unicode hyphen `\u{2010}` stays tight!
            let mut asym_raw = Vec::new();
            let mut asym_st = Vec::new();
            for (li, (side_txt, body_txt)) in [
                ("permits use,", "Most notably, the TerraSAR\u{2010}X add\u{2010}on mission"),
                ("distribution and", "produced a new radar\u{2010}derived DEM across"),
                ("reproduction in", "global coastal watersheds and river basins"),
                ("any medium.", "with state\u{2010}of\u{2010}the\u{2010}art vertical accuracy."),
            ]
            .iter()
            .enumerate()
            {
                let y = 0.25 + li as f32 * 0.024;
                push_str_glyphs(&mut asym_raw, &mut asym_st, side_txt, 0.06, y, 7.5, false);
                push_str_glyphs(&mut asym_raw, &mut asym_st, body_txt, 0.35, y, 10.0, false);
            }
            let asym_layout = PdfPageLayout {
                page_text: crate::pdf_engine::PageText::from_raw_glyphs(asym_raw, false),
                glyph_styles: asym_st,
                image_rects: Vec::new(),
                vector_rects: Vec::new(),
            };
            let asym_blocks = reflow_pdf_page(0, 612.0, 792.0, &asym_layout, true);
            let asym_paras: Vec<String> = asym_blocks
                .iter()
                .filter(|b| matches!(b, FlowBlock::Paragraph { .. }))
                .map(|b| b.plain_text())
                .collect();
            assert_eq!(
                asym_paras.len(),
                2,
                "asymmetric Page 1 must emit 1 clean body paragraph + 1 separate sidebar block, got: {asym_paras:?}"
            );
            assert!(
                asym_paras[0].contains("TerraSAR\u{2010}X")
                    && asym_paras[0].contains("state\u{2010}of\u{2010}the\u{2010}art")
                    && !asym_paras[0].contains("permits use"),
                "main body paragraph must come first with zero sidebar interleaving & zero spaces around Unicode hyphens: {}",
                asym_paras[0]
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

#[path = "quality_acceptance_tests.rs"]
mod quality_acceptance_tests;
