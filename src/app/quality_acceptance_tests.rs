//! Centralized Quality Acceptance Suite (Q01–Q33 + F01–F08 + Performance Verification).
//!
//! Uses strictly isolated temp directories & synthetic books (`paths::test_root()`),
//! NEVER touching real user library files or AppData settings.

use super::*;
use crate::annotation_resolver::{
    AnnoResolutionStatus, AnnotationResolverCache, build_source_range_from_selection,
};
use crate::annotations::{
    AnnoColor, AnnotationKind, AnnotationStore, compute_pdf_fingerprint, resolve_note_image_path,
    save_note_image_asset,
};
use crate::flow_doc::markdown::{
    TextEncodingChoice, decode_text_bytes, decode_text_bytes_with_override, parse_markdown,
};
use crate::i18n::ResolvedLang;
use crate::locator::{find_all_normalized_matches, find_normalized_matches_limited};
use crate::persistence::*;
use crate::search_index::{BookIndexStatus, LibrarySearchIndex};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

fn qa_dir(key: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("toco_qa_accept_{}", std::process::id()))
        .join(key);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn book(key: &str) -> PathBuf {
    let dir = qa_dir(key);
    let p = dir.join("Lecture.md");
    fs::write(&p, format!("# {key}\n\nThis is a short article about {key}.")).unwrap();
    p
}

fn make_201_page_pdf(dest: &Path) {
    let mut objs: Vec<Vec<u8>> = Vec::with_capacity(3 + 201 * 2);
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: String = (0..201)
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    objs.push(format!("<< /Type /Pages /Kids [{kids}] /Count 201 >>").into_bytes());
    objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    for i in 0..201 {
        let stream = format!("BT /F1 14 Tf 50 720 Td (ChapterNum{}) Tj ET\n", i + 1);
        objs.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + 2 * i
            )
            .into_bytes(),
        );
        objs.push(
            format!(
                "<< /Length {} >>\nstream\n{}endstream",
                stream.len(),
                stream
            )
            .into_bytes(),
        );
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objs.len());
    for (idx, obj) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", idx + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let start_xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Root 1 0 R /Size {} >>\nstartxref\n{start_xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    fs::write(dest, out).unwrap();
}

fn add(st: &mut AnnotationStore, s: &str) {
    st.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Note {
            pos: [0.41, 0.35],
            content: s.to_owned(),
        },
    );
}

fn texts(st: &AnnotationStore) -> Vec<String> {
    st.items
        .iter()
        .filter_map(|n| {
            if let AnnotationKind::Note { content, .. } = &n.kind {
                Some(content.clone())
            } else {
                None
            }
        })
        .collect()
}

fn fresh_tab(app: &mut TocoReaderApp, p: &Path) -> DocTab {
    let mut tab = document(app, 7);
    tab.meta.as_mut().unwrap().path = Some(p.to_owned());
    tab.load_annotations_readonly(p);
    tab
}

fn draft_counts(p: &Path) -> Option<(usize, usize)> {
    match inspect_document_annotations(p) {
        InspectResult::Loaded { newer_draft, .. }
        | InspectResult::CorruptOrUnreadable { newer_draft, .. }
        | InspectResult::RecoverableFromMirror { newer_draft, .. }
        | InspectResult::EditionMismatch { newer_draft, .. } => {
            newer_draft.map(|d| (d.store.items.len(), d.store.bookmarks.len()))
        }
        _ => None,
    }
}

fn mark(ctx: &egui::Context, app: &mut TocoReaderApp) {
    let _ = ctx.run_ui(egui::RawInput::default(), |_| app.toggle_page_bookmark(ctx));
}

fn hits(index: &LibrarySearchIndex, q: &str) -> usize {
    index
        .search_closed_books(q, &HashSet::new(), |_| "test".into(), 28)
        .len()
}

fn wait_index(ctx: &egui::Context, index: &mut LibrarySearchIndex, p: &Path, word: &str) -> bool {
    let paths = vec![p.to_owned()];
    for _ in 0..160 {
        index.ensure_indexing(ctx, &paths);
        thread::sleep(Duration::from_millis(10));
        index.poll();
        if hits(index, word) > 0 {
            return true;
        }
    }
    false
}

#[test]
fn q01_and_f01_bookmark_preserves_full_working_draft_both_unwritable_and_writable() {
    let p = book("q01");
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.tabs[0] = fresh_tab(&mut app, &p);
    let sidecar = AnnotationStore::sidecar_path(&p);

    // 1) Make primary unwritable deterministically (directory collision)
    fs::create_dir(&sidecar).unwrap();
    add(&mut app.tabs[0].annotations, "draft A");
    assert!(matches!(app.tabs[0].force_save(), SaveOutcome::DraftOnly { .. }));
    assert_eq!(draft_counts(&p), Some((1, 0)));

    // Add bookmark while unwritable -> recoverable draft MUST hold BOTH the unsaved note AND the bookmark!
    mark(&ctx, &mut app);
    assert_eq!(app.tabs[0].annotations.items.len(), 1);
    assert_eq!(draft_counts(&p), Some((1, 1)));

    // 2) Restore writability -> add another bookmark via bookmark-only commit:
    //    formal sidecar must have (0 notes, 2 bookmarks), while recoverable draft STILL keeps (1 note, 2 bookmarks)!
    fs::remove_dir(&sidecar).unwrap();
    app.tabs[0].annotations.add_bookmark(1, 0.25, "second bm".into());
    assert!(matches!(app.tabs[0].save_bookmarks_silently(), SaveOutcome::Saved { .. }));
    let formal = AnnotationStore::load_for_pdf(&p);
    assert_eq!(formal.items.len(), 0, "uncommitted note must not be silently committed by bookmark");
    assert_eq!(formal.bookmarks.len(), 2, "both bookmarks must be formally persisted");
    assert_eq!(
        draft_counts(&p),
        Some((1, 2)),
        "full working draft with uncommitted note MUST survive bookmark-only commit!"
    );

    // 3) Now complete full save -> formal has (1, 2), and draft is cleanly retired (None)!
    assert!(matches!(app.tabs[0].force_save(), SaveOutcome::Saved { .. }));
    let formal2 = AnnotationStore::load_for_pdf(&p);
    assert_eq!(formal2.items.len(), 1);
    assert_eq!(formal2.bookmarks.len(), 2);
    assert_eq!(draft_counts(&p), None, "completed full save must clear covered session draft");
}

#[test]
fn q02_unsaved_tab_three_way_merge_on_backup_import() {
    let p = book("q02");
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let mut base = AnnotationStore::empty_clean();
    add(&mut base, "A");
    base.save_for_pdf(&p).unwrap();

    app.tabs[0] = fresh_tab(&mut app, &p);
    let mut incoming = base.clone();
    add(&mut incoming, "B");
    let backup = p.with_extension("backup.json");
    export_single_book_backup(Some(&p), "book", &incoming, &backup).unwrap();

    // User writes uncommitted note C in open tab
    add(&mut app.tabs[0].annotations, "C");
    let dirty = app.tabs[0].has_session_edits();
    assert!(dirty);
    let plan = plan_backup_import(
        &backup,
        Some(&p),
        app.tabs[0].annotations.document_id.as_deref(),
        dirty,
    )
    .unwrap();
    app.pending_backup_import = Some(plan);
    app.backup_modal_open = true;

    let size = Vec2::new(1320.0, 860.0);
    settle(&ctx, &mut app, size);
    for _ in 0..4 {
        frame(
            &ctx,
            &mut app,
            size,
            vec![
                Event::PointerMoved(egui::pos2(640.0, 400.0)),
                Event::MouseWheel {
                    phase: egui::TouchPhase::Move,
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -250.0),
                    modifiers: Default::default(),
                },
            ],
        );
    }
    let out = settle(&ctx, &mut app, size);
    let confirm = label(&out, "确认导入").expect("confirm button visible").center();
    click(&ctx, &mut app, size, confirm.x, confirm.y);

    // Formal sidecar has A+B (C not prematurely committed), while open tab & draft hold A+B+C!
    let mut disk = texts(&AnnotationStore::load_for_pdf(&p));
    disk.sort();
    assert_eq!(disk, ["A", "B"]);
    let mut in_tab = texts(&app.tabs[0].annotations);
    in_tab.sort();
    assert_eq!(in_tab, ["A", "B", "C"]);
    assert!(app.tabs[0].has_session_edits(), "C must remain uncommitted until explicit save");
    assert_eq!(draft_counts(&p), Some((3, 0)), "draft must protect A+B+C across crash");

    // Full save -> formal disk now becomes A+B+C cleanly!
    assert!(matches!(app.tabs[0].force_save(), SaveOutcome::Saved { .. }));
    let mut final_disk = texts(&AnnotationStore::load_for_pdf(&p));
    final_disk.sort();
    assert_eq!(final_disk, ["A", "B", "C"]);
}

#[test]
fn q03_full_library_restore_commits_bound_books_and_separates_unbound() {
    let p1 = book("q03_bound");
    let p2_orig = book("q03_unbound");

    let mut st1 = AnnotationStore::empty_clean();
    add(&mut st1, "local");
    st1.save_for_pdf(&p1).unwrap();
    let mut st1_bak = st1.clone();
    add(&mut st1_bak, "imported");

    let mut st2 = AnnotationStore::empty_clean();
    add(&mut st2, "orphan_book_note");
    // Export backup containing both a bound book (exists on disk with binding) and an unbound book
    let archive = p1.with_extension("library.json");
    export_full_library_backup(
        &[
            (Some(p1.clone()), "bound".into(), st1_bak),
            (Some(p2_orig.clone()), "unbound".into(), st2),
        ],
        &[],
        &archive,
    )
    .unwrap();
    // Remove p2 so it truly cannot be bound on disk
    let _ = fs::remove_file(&p2_orig);

    let known = vec![p1.clone()];
    let plan = plan_backup_import_with_context(&archive, None, None, false, &[], &known).unwrap();
    let sum = execute_backup_import_with_context(
        &plan,
        false,
        ConflictResolution::KeepBoth,
        &[],
        None,
    )
    .unwrap();
    assert_eq!(sum.committed_docs, 1, "only bound book may count as committed");
    assert_eq!(sum.pending_unbound_docs, 1, "unbound book must be staged in pending_imports");

    // Reopening p1 MUST immediately show BOTH "local" and "imported"
    let mut reopened = texts(&AnnotationStore::load_for_pdf(&p1));
    reopened.sort();
    assert_eq!(reopened, ["imported", "local"]);

    // Adding a bookmark afterward keeps both notes intact
    let mut st_after = AnnotationStore::load_for_pdf(&p1);
    st_after.add_bookmark(0, 0.25, "later".into());
    st_after.save_for_pdf(&p1).unwrap();
    let mut reopened2 = texts(&AnnotationStore::load_for_pdf(&p1));
    reopened2.sort();
    assert_eq!(reopened2, ["imported", "local"]);

    // Re-importing same bundle is idempotent (0 new additions)
    let plan2 = plan_backup_import_with_context(&archive, None, None, false, &[], &known).unwrap();
    let sum2 = execute_backup_import_with_context(
        &plan2,
        false,
        ConflictResolution::KeepBoth,
        &[],
        None,
    )
    .unwrap();
    assert_eq!(sum2.annotations_added, 0);
}

#[test]
fn q04_modified_uid_detects_conflict_and_keep_both_is_idempotent() {
    let p = book("q04");
    let mut s = AnnotationStore::empty_clean();
    add(&mut s, "sample");
    s.save_for_pdf(&p).unwrap();

    let mut newer = s.clone();
    newer.items[0].tags = vec!["new_tag".into()];
    if let AnnotationKind::Note { content, .. } = &mut newer.items[0].kind {
        *content = "edited note".into();
    }
    let f = p.with_extension("bak.json");
    export_single_book_backup(Some(&p), "book", &newer, &f).unwrap();

    let plan = plan_backup_import(&f, Some(&p), None, false).unwrap();
    assert_eq!(plan.estimated_conflicts, 1, "edited same-UID record must be detected as conflict");
    assert_eq!(plan.estimated_duplicates, 0, "edited same-UID record must NOT count as duplicate");

    let sum1 = execute_backup_import_plan(&plan, false).unwrap();
    assert_eq!(sum1.conflicts_resolved, 1);
    let reopened = AnnotationStore::load_for_pdf(&p);
    assert_eq!(reopened.items.len(), 2, "KeepBoth preserves original AND edited branch");
    assert!(reopened.items.iter().any(|i| i.tags == ["new_tag"]));

    // Re-importing exact same package MUST NOT create a 3rd copy!
    let plan2 = plan_backup_import(&f, Some(&p), None, false).unwrap();
    let _ = execute_backup_import_plan(&plan2, false).unwrap();
    let reopened2 = AnnotationStore::load_for_pdf(&p);
    assert_eq!(reopened2.items.len(), 2, "re-importing same backup must not create 3rd branch");

    // F03: Stale preview plan MUST be rejected if disk changed between preview and confirm!
    let stale_plan = plan_backup_import(&f, Some(&p), None, false).unwrap();
    let mut external_edit = AnnotationStore::load_for_pdf(&p);
    add(&mut external_edit, "external change after preview");
    external_edit.save_for_pdf(&p).unwrap();
    let stale_sum = execute_backup_import_plan(&stale_plan, false).unwrap();
    assert_eq!(stale_sum.conflict_docs, 1, "stale plan must detect disk token drift");

    // Verify KeepCurrent & UseIncoming resolution modes cleanly
    let mut dst_kc = s.clone();
    let _ = merge_store_semantic(&mut dst_kc, &newer, ConflictResolution::KeepCurrent);
    assert_eq!(texts(&dst_kc), ["sample"]);
    let mut dst_ui = s.clone();
    let _ = merge_store_semantic(&mut dst_ui, &newer, ConflictResolution::UseIncoming);
    assert_eq!(texts(&dst_ui), ["edited note"]);
    assert_eq!(dst_ui.items[0].tags, ["new_tag"]);

    // F06: Deterministic UID migration for legacy files lacking record_uid
    let mut legacy_pf = s.to_persisted_file(None);
    for it in &mut legacy_pf.items {
        it.record_uid.clear();
    }
    let mig1 = AnnotationStore::from_persisted_file(legacy_pf.clone());
    let mig2 = AnnotationStore::from_persisted_file(legacy_pf);
    assert!(!mig1.items[0].record_uid.is_empty());
    assert_eq!(
        mig1.items[0].record_uid, mig2.items[0].record_uid,
        "legacy UID migration must be deterministic across reloads"
    );
}

#[test]
fn q05_document_replaced_at_same_path_triggers_edition_mismatch_without_mirror() {
    let p = book("q05");
    let mut st = AnnotationStore::empty_clean();
    add(&mut st, "old note");
    st.save_for_pdf(&p).unwrap();
    let old_fp = compute_pdf_fingerprint(&p).unwrap();

    // Delete central mirror to prove detection does NOT depend on mirror existing!
    let mirror = crate::paths::note_index_dir().join(format!("{old_fp}.json"));
    let _ = fs::remove_file(&mirror);

    fs::write(&p, "# Completely different book\n\nUnrelated text in a brand-new edition.").unwrap();
    assert_ne!(Some(old_fp), compute_pdf_fingerprint(&p));

    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let tab = fresh_tab(&mut app, &p);
    assert!(
        tab.annotations.items.is_empty(),
        "old-edition annotations must be isolated and NOT silently bound to new document"
    );
    assert!(matches!(
        tab.inspect_notice,
        Some(InspectResult::EditionMismatch { .. })
    ));
}

#[test]
fn q06_and_f08_stale_writer_blocked_by_baseline_token() {
    let p = book("q06");
    let mut first = AnnotationStore::empty_clean();
    add(&mut first, "base");
    first.save_for_pdf(&p).unwrap();

    // Two independent sessions load the exact same baseline
    let mut w1 = AnnotationStore::load_for_pdf(&p);
    let mut w2 = AnnotationStore::load_for_pdf(&p);
    add(&mut w1, "one");
    add(&mut w2, "two");

    // Writer 1 commits cleanly
    let base1 = CommittedSnapshot::from_store(&w1);
    assert!(matches!(
        commit_document_annotations(&p, &mut w1, &base1, CommitIntent::FullSave, "w1", Some("s1")),
        SaveOutcome::Saved { .. }
    ));

    // Writer 2 attempts stale write -> MUST report Conflict, preserve disk ["base", "one"],
    // AND preserve Writer 2's full working copy in its own session draft!
    let base2 = CommittedSnapshot::from_store(&w2);
    let res2 = commit_document_annotations(
        &p,
        &mut w2,
        &base2,
        CommitIntent::FullSave,
        "w2",
        Some("s2"),
    );
    assert!(
        matches!(res2, SaveOutcome::Conflict { .. }),
        "stale writer must get Conflict instead of silently erasing writer 1"
    );
    let disk_texts = texts(&AnnotationStore::load_for_pdf(&p));
    assert!(disk_texts.contains(&"one".to_string()));
    assert!(!disk_texts.contains(&"two".to_string()));
    // Writer 2's draft is preserved independently!
    assert!(draft_counts(&p).is_some_and(|(n, _)| n == 2));
}

#[test]
fn q07_multiblock_quote_verifies_every_segment_strictly() {
    let source = parse_markdown("第一句保留内容。\n\n第二句将被改写。", None, None);
    let i = source
        .blocks
        .iter()
        .position(|b| b.plain_text().contains("第一句"))
        .unwrap();
    let j = source
        .blocks
        .iter()
        .position(|b| b.plain_text().contains("第二句"))
        .unwrap();
    let sr = build_source_range_from_selection(
        &source,
        i,
        0,
        j,
        source.blocks[j].plain_text().chars().count(),
        &Default::default(),
        None,
        None,
    );
    let mut st = AnnotationStore::empty_clean();
    let id = st.add(
        0,
        AnnoColor::Amber,
        AnnotationKind::Highlight {
            text: sr.quote.exact.clone(),
            rects: vec![],
        },
    );
    assert_eq!(sr.segments.len(), 2);
    st.set_source_range(id, sr);

    // 1) Baseline: both segments match -> Verified
    let mut cache = AnnotationResolverCache::default();
    cache.ensure_resolved(&source, 1, &st.items, 1, false, &Default::default());
    assert!(matches!(cache.status_by_anno.get(&id), Some(AnnoResolutionStatus::Verified)));

    // 2) Second segment altered -> Partial (1/2), NEVER Verified!
    let f_changed = parse_markdown("第一句保留内容。\n\n整段内容已经完全不同。", None, None);
    cache.ensure_resolved(&f_changed, 2, &st.items, 1, false, &Default::default());
    assert!(matches!(
        cache.status_by_anno.get(&id),
        Some(AnnoResolutionStatus::Partial {
            matched_segments: 1,
            total_segments: 2,
            ..
        })
    ));

    // 3) Second segment removed -> Partial (1/2)
    let f_removed = parse_markdown("第一句保留内容。", None, None);
    cache.ensure_resolved(&f_removed, 3, &st.items, 1, false, &Default::default());
    assert!(matches!(
        cache.status_by_anno.get(&id),
        Some(AnnoResolutionStatus::Partial {
            matched_segments: 1,
            total_segments: 2,
            ..
        })
    ));

    // 4) Both removed -> NeedsRelocation
    let f_gone = parse_markdown("原文已删除。", None, None);
    cache.ensure_resolved(&f_gone, 4, &st.items, 1, false, &Default::default());
    assert!(matches!(
        cache.status_by_anno.get(&id),
        Some(AnnoResolutionStatus::NeedsRelocation(_))
    ));
}

#[test]
fn q08_same_bytes_different_dimensions_produce_distinct_assets() {
    let p = book("q08");
    let pixels = [127u8; 24];
    let a = save_note_image_asset(Some(&p), 2, 3, &pixels).unwrap();
    let b = save_note_image_asset(Some(&p), 3, 2, &pixels).unwrap();
    assert_ne!(a, b);
    assert_eq!(
        image::image_dimensions(resolve_note_image_path(Some(&p), &a).unwrap()).unwrap(),
        (2, 3)
    );
    assert_eq!(
        image::image_dimensions(resolve_note_image_path(Some(&p), &b).unwrap()).unwrap(),
        (3, 2)
    );
    // Identical dimensions & bytes reuse cleanly
    assert_eq!(save_note_image_asset(Some(&p), 2, 3, &pixels).unwrap(), a);
}

#[test]
fn q09_page_reorder_cuts_undo_boundary() {
    let mut s = AnnotationStore::empty_clean();
    add(&mut s, "before");
    add(&mut s, "newer");
    s.remap_pages(&[Some(1), Some(0)]);
    assert!(s.items.iter().all(|x| x.page == 1));
    assert!(!s.undo(), "undo must be cleared across page-structure mutations");
    assert!(s.items.iter().all(|x| x.page == 1));
}

#[test]
fn q10_and_q11_close_guard_and_future_schema_protection() {
    let p10 = book("q10");
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.tabs[0] = fresh_tab(&mut app, &p10);
    fs::create_dir(AnnotationStore::sidecar_path(&p10)).unwrap();
    add(&mut app.tabs[0].annotations, "do not lose");
    let id = app.tabs[0].doc_id;
    app.request_close_tab(0);
    assert!(app.pending_close.is_some());
    app.resolve_pending_close_save(&ctx, vec![id], false);
    assert!(app.pending_close.is_some());
    assert!(app.tabs.iter().any(|t| t.doc_id == id && t.has_session_edits()));
    assert_eq!(draft_counts(&p10), Some((1, 0)));

    let p11 = book("q11");
    let sc = AnnotationStore::sidecar_path(&p11);
    fs::write(&sc, "{\"version\":99}").unwrap();
    let mut a = AnnotationStore::load_for_pdf(&p11);
    add(&mut a, "new note");
    assert!(matches!(a.save_for_pdf_verified(&p11, "manual"), SaveOutcome::DraftOnly { .. }));
    assert_eq!(fs::read_to_string(&sc).unwrap(), "{\"version\":99}");
    assert_eq!(draft_counts(&p11), Some((1, 0)));
}

#[test]
fn q12_q13_q22_q23_q29_q30_search_index_reliability_suite() {
    let ctx = egui::Context::default();

    // Q12: Same-session edit refresh (including equal-length rewrite)
    let md = book("q12");
    fs::write(&md, "# 本机资料\n\n测试**初稿**内容。").unwrap();
    let mut idx = LibrarySearchIndex::default();
    assert!(wait_index(&ctx, &mut idx, &md, "测试初稿内容"));
    // Equal-length rewrite with new unique keyword
    fs::write(&md, "# 本机资料\n\n测试**新稿**内容。").unwrap();
    assert!(wait_index(&ctx, &mut idx, &md, "测试新稿内容"));
    assert_eq!(hits(&idx, "初稿"), 0, "stale term must disappear immediately after edit");
    assert_eq!(hits(&idx, "新稿"), 1);

    // Q13: 201-page PDF indexes page 201 completely (and background batching continues cleanly)
    let pdf201 = qa_dir("q13").join("book201.pdf");
    make_201_page_pdf(&pdf201);
    let mut idx13 = LibrarySearchIndex::default();
    let b13 = idx13.index_file_now(&pdf201).unwrap();
    assert_eq!(b13.status, BookIndexStatus::Complete);
    assert_eq!(b13.indexed_pages, 201);
    assert_eq!(hits(&idx13, "ChapterNum200"), 1);
    assert_eq!(hits(&idx13, "ChapterNum201"), 1);
    // Also verify background multi-batch continuation reaches page 201
    let mut idx13_bg = LibrarySearchIndex::default();
    assert!(wait_index(&ctx, &mut idx13_bg, &pdf201, "ChapterNum201"));

    // Q22: Over-2MiB single-paragraph Markdown is chunked with overlap — start, end, and mid-boundary all searchable!
    let md22 = book("q22");
    let big_body = format!(
        "UniqueStart {} CrossBoundaryPhrase {} UniqueEnding",
        "甲".repeat(350_000),
        "乙".repeat(350_000)
    );
    fs::write(&md22, big_body).unwrap();
    let mut idx22 = LibrarySearchIndex::default();
    let b22 = idx22.index_file_now(&md22).unwrap();
    assert!(b22.pages.len() >= 2, "huge single page must be split into overlapping chunks");
    assert_eq!(hits(&idx22, "UniqueStart"), 1);
    assert_eq!(hits(&idx22, "CrossBoundaryPhrase"), 1);
    assert_eq!(hits(&idx22, "UniqueEnding"), 1);

    // Q23: 64 zero-byte files ahead of 65th real book MUST NOT starve the 65th book!
    let p23 = book("q23");
    let mut paths23 = Vec::new();
    for i in 0..64 {
        let empty = p23.with_file_name(format!("empty_{i}.md"));
        fs::write(&empty, []).unwrap();
        paths23.push(empty);
    }
    paths23.push(p23.clone());
    let mut idx23 = LibrarySearchIndex::default();
    let mut found23 = false;
    for _ in 0..80 {
        idx23.ensure_indexing(&ctx, &paths23);
        thread::sleep(Duration::from_millis(12));
        idx23.poll();
        if hits(&idx23, "q23") > 0 {
            found23 = true;
            break;
        }
    }
    assert!(found23, "64 empty files must not starve book #65");

    // Q29: Clearing index removes readable text from BOTH memory AND disk cache
    let p29 = book("q29");
    fs::write(&p29, "UniquePrivacyToken29").unwrap();
    let mut idx29 = LibrarySearchIndex::default();
    idx29.index_file_now(&p29).unwrap();
    assert_eq!(hits(&idx29, "UniquePrivacyToken29"), 1);
    idx29.clear_book_index(&p29);
    assert_eq!(hits(&idx29, "UniquePrivacyToken29"), 0);
    assert!(!LibrarySearchIndex::cache_file_for(&p29).exists());

    // Q30: Renamed/deleted file immediately pruned from hits & stats stay consistent
    let p30 = book("q30");
    let mut idx30 = LibrarySearchIndex::default();
    assert!(wait_index(&ctx, &mut idx30, &p30, "q30"));
    fs::rename(&p30, p30.with_file_name("renamed.md")).unwrap();
    let paths30 = vec![p30.clone()];
    idx30.ensure_indexing(&ctx, &paths30);
    let st30 = idx30.stats(&paths30);
    assert_eq!(hits(&idx30, "q30"), 0);
    assert!(st30.indexed_books <= st30.total_books);
}

#[test]
fn q14_q21_q33_matching_equivalence_and_zero_redraw_search_work() {
    // Q33: 280 equivalence checks across fullwidth, combining marks, zero-width, overlaps
    for text in [
        "aaAaA",
        "Ｈｅｌｌｏ　World\nHello   world  ",
        "我的  文字\u{200b}的  的的的",
        "İiＩ",
        "a\u{00ad}a a—b",
        "👋🏼 café e\u{0301}",
        "",
    ] {
        for q in [
            "",
            "aa",
            "hello world",
            "的",
            "a-b",
            "i",
            "👋🏼",
            "文字",
            "e\u{0301}",
            "未知词",
        ] {
            let full = find_all_normalized_matches(text, q);
            for k in [0, 1, 3, 15] {
                assert_eq!(
                    find_normalized_matches_limited(text, q, Some(k)),
                    full.iter().copied().take(k).collect::<Vec<_>>()
                );
            }
        }
    }

    // Q14: Scaling curve across 3k / 6k / 12k / 24k chars + Q21 zero-redraw work
    let md = book("q14_perf");
    for n in [300usize, 600, 1200, 2400] {
        fs::write(&md, "今天的文字内容测试。".repeat(n)).unwrap();
        let mut idx = LibrarySearchIndex::default();
        idx.index_file_now(&md).unwrap();
        let mut samples = Vec::new();
        for _ in 0..7 {
            let t = Instant::now();
            let found = hits(&idx, "的");
            assert_eq!(found, 3);
            samples.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "PERF_Q14 chars={} median_ms={:.3}",
            n * 10,
            samples[3]
        );
        if n == 2400 {
            assert!(
                samples[3] < 25.0,
                "24k-char capped high-frequency query must be fast (got median {:.2} ms)",
                samples[3]
            );
        }
    }

    // Q21: Repeated egui frames with unchanged query MUST execute ZERO extra search computations!
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.settings.library_default_files.push(md.clone());
    app.library_search_index.index_file_now(&md).unwrap();
    app.open_global_search();
    app.global_search_query = "的".into();
    let size = Vec2::new(1320.0, 860.0);
    let _ = frame(&ctx, &mut app, size, vec![]);
    let after_first = app.global_search_cache.compute_count;
    let mut draw_samples = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        let _ = frame(&ctx, &mut app, size, vec![]);
        draw_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    draw_samples.sort_by(f64::total_cmp);
    println!(
        "PERF_Q21 50_draws median_ms={:.3} p95_ms={:.3} extra_searches={}",
        draw_samples[25],
        draw_samples[47],
        app.global_search_cache.compute_count - after_first
    );
    assert_eq!(
        app.global_search_cache.compute_count, after_first,
        "50 repeated egui draws with unchanged query/index must do ZERO redundant search work"
    );
}

#[test]
fn q15_responsive_selection_bar_zero_overflow_at_all_split_widths() {
    let ctx = egui::Context::default();
    let _app = fixture(&ctx);
    let pal = crate::theme::ThemePalette::for_theme(crate::settings::AppTheme::Light);
    for lang in [ResolvedLang::ZhCn, ResolvedLang::EnUs] {
        for (peek, lookup) in [(false, false), (true, true)] {
            for w in [208.0f32, 300.0, 380.0, 440.0] {
                let bounds =
                    egui::Rect::from_min_size(egui::pos2(1000.0 - w, 80.0), egui::vec2(w, 620.0));
                for k in 0..4 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1000.0, 700.0),
                        )),
                        time: Some((k + 1) as f64),
                        ..Default::default()
                    };
                    let _ = ctx.run_ui(input, |ui| {
                        let _ = crate::app::selection_bar::show_selection_capsule(
                            ui.ctx(),
                            &crate::app::selection_bar::SelectionCapsuleSpec {
                                id_salt: "qa_sel_bar",
                                anchor_pos: bounds.center(),
                                bounds_rect: bounds,
                                prefer_above: true,
                                active_color: AnnoColor::Amber,
                                show_peek_pdf: peek,
                                show_lookup: lookup,
                                lang,
                                pal: &pal,
                            },
                        );
                    });
                }
                let r = ctx
                    .memory(|m| m.area_rect(egui::Id::new("qa_sel_bar")))
                    .unwrap();
                let overflow =
                    (bounds.left() - r.left()).max(0.0) + (r.right() - bounds.right()).max(0.0);
                assert!(
                    overflow <= 0.5,
                    "overflow={overflow} for lang={lang:?} w={w} peek={peek} lookup={lookup} rect={r:?}"
                );
            }
        }
    }
}

#[test]
fn q16_q17_q24_q28_backlinks_self_contained_markdown_and_bookmarks_only_export() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);

    // Q16: Two unsaved same-named documents in different dirs produce DISTINCT personal backlinks
    let mut uris = Vec::new();
    let mut tabs = Vec::new();
    for key in ["q16_A", "q16_B"] {
        let p = book(key);
        let mut t = fresh_tab(&mut app, &p);
        t.meta.as_mut().unwrap().display_name = "Lecture.md".into();
        add(&mut t.annotations, key);
        let text =
            t.annotations
                .export_markdown_with_source("Lecture.md", Some(&p), ResolvedLang::ZhCn);
        let pos = text.find("tocoreader://").unwrap();
        uris.push(text[pos..].split(')').next().unwrap().to_string());
        tabs.push(t);
    }
    assert_ne!(uris[0], uris[1], "unsaved same-name files must have unique bound backlinks");
    app.tabs = tabs;
    app.active_tab = 0;
    assert!(app.handle_deep_link(&uris[1]));
    assert_eq!(app.active_tab, 1, "clicking link for book B must open tab 1, never tab 0");

    // Q17: Shareable Markdown export bundles & verifies images into portable sibling `<stem>.assets/`
    let p17 = book("q17");
    let mut s17 = AnnotationStore::empty_clean();
    add(&mut s17, "non-private");
    let img = save_note_image_asset(Some(&p17), 2, 2, &[223u8; 16]).unwrap();
    s17.items[0].images.push(img.clone());
    app.tabs[0] = fresh_tab(&mut app, &p17);
    app.tabs[0].annotations = s17;
    app.active_tab = 0;
    let out_dir = qa_dir("q17_export");
    let out_md = out_dir.join("shared_notes.md");
    let copied = app
        .export_current_annotations_md_to_path(&ctx, &out_md, true)
        .unwrap();
    assert_eq!(copied, 1);
    let md_txt = fs::read_to_string(&out_md).unwrap();
    assert!(!md_txt.contains("tocoreader://"), "shareable export must strip private links");
    assert!(md_txt.contains(&format!("./shared_notes.assets/{img}")));
    let exported_img = out_dir.join("shared_notes.assets").join(&img);
    assert!(exported_img.is_file());
    assert_eq!(image::image_dimensions(&exported_img).unwrap(), (2, 2));

    // Q28: Bookmarks-only document exports cleanly through the real app export entry point!
    let p28 = book("q28");
    app.tabs[0] = fresh_tab(&mut app, &p28);
    app.tabs[0]
        .annotations
        .add_bookmark(0, 0.35, "unique bookmark".into());
    let out_bm = qa_dir("q28_export").join("bm_only.md");
    app.export_current_annotations_md_to_path(&ctx, &out_bm, true)
        .unwrap();
    let bm_md = fs::read_to_string(&out_bm).unwrap();
    assert!(bm_md.contains("unique bookmark"));
}

#[test]
fn q18_q19_utf_and_legacy_encodings_with_manual_override() {
    for s in [
        "批注属于原文。",
        "A short English paragraph.",
        "日本語の文書と注釈",
        "👋🏼 café e\u{0301}",
    ] {
        assert_eq!(decode_text_bytes(s.as_bytes()), s);
        let mut le = vec![0xFF, 0xFE];
        let mut be = vec![0xFE, 0xFF];
        for n in s.encode_utf16() {
            le.extend(n.to_le_bytes());
            be.extend(n.to_be_bytes());
        }
        assert_eq!(decode_text_bytes(&le), s);
        assert_eq!(decode_text_bytes(&be), s);
    }

    for (enc, choice, s) in [
        (encoding_rs::GB18030, TextEncodingChoice::Gb18030, "文档阅读器的第一章，笔记和插图。"),
        (encoding_rs::BIG5, TextEncodingChoice::Big5, "繁體中文閱讀，第一章的筆記。"),
        (encoding_rs::SHIFT_JIS, TextEncodingChoice::ShiftJis, "これは日本語のテストです。縦書きの本。"),
        (encoding_rs::WINDOWS_1252, TextEncodingChoice::Windows1252, "Café Noël — naïve résumé."),
        (encoding_rs::BIG5, TextEncodingChoice::Big5, "臺北車站"),
        (encoding_rs::GB18030, TextEncodingChoice::Gb18030, "北京西站"),
        (encoding_rs::SHIFT_JIS, TextEncodingChoice::ShiftJis, "東京都市"),
    ] {
        let (bytes, _, bad) = enc.encode(s);
        assert!(!bad);
        assert_eq!(decode_text_bytes(&bytes), s);
        assert_eq!(decode_text_bytes_with_override(&bytes, choice), s);
    }
}

#[test]
fn q20_pin_two_separate_passages_on_same_page_and_reuse_same_passage() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.tabs[0] = document(&mut app, 11);
    let id = app.tabs[0].doc_id;
    let r1 = crate::annotations::NormRect { x0: 0.1, y0: 0.11, x1: 0.4, y1: 0.14 };
    let r2 = crate::annotations::NormRect { x0: 0.1, y0: 0.71, x1: 0.4, y1: 0.74 };
    app.open_peek_original_pdf(id, 1, r1, egui::pos2(420.0, 300.0), Some("p1".into()), 20.0);
    app.open_peek_original_pdf(id, 1, r2, egui::pos2(420.0, 300.0), Some("p2".into()), 21.0);
    assert_eq!(app.pinned_link_previews.len(), 2, "distinct passages on same page must coexist");

    // Re-triggering the exact same passage reuses the existing pin instead of duplicating!
    app.open_peek_original_pdf(id, 1, r1, egui::pos2(420.0, 300.0), Some("p1".into()), 22.0);
    assert_eq!(app.pinned_link_previews.len(), 2, "same passage must reuse its existing pin");
}

#[test]
fn q31_and_q32_real_pdf_jump_return_and_reflow_toggle_stability() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let size = Vec2::new(1220.0, 820.0);
    let pdf = qa_dir("q31_32").join("book201.pdf");
    make_201_page_pdf(&pdf);
    app.open_file_path(pdf);
    for _ in 0..180 {
        frame(&ctx, &mut app, size, vec![]);
        if app.current_tab().is_some_and(|t| t.page_count() == 201) {
            break;
        }
        thread::sleep(Duration::from_millis(12));
    }
    let _ = settle(&ctx, &mut app, size);
    assert_eq!(app.current_tab().unwrap().page_count(), 201);

    let tab = app.current_tab_mut().unwrap();
    let start = tab.current_page;
    let top = tab.last_scroll_offset.y;
    tab.arm_return_prompt(ReturnPromptKind::JumpOrigin, 20, ctx.input(|s| s.time), false);
    tab.jump_to_target_with_history(20, 0.5);
    let _ = settle(&ctx, &mut app, size);
    assert_eq!(app.current_tab().unwrap().current_page, 20);

    assert!(app.current_tab_mut().unwrap().execute_return_from_prompt());
    let _ = settle(&ctx, &mut app, size);
    assert_eq!(app.current_tab().unwrap().current_page, start);
    assert!((app.current_tab().unwrap().last_scroll_offset.y - top).abs() < 2.0);

    // Toggle into Reading Mode after returning and ensure position stays anchored at `start`
    app.toggle_reading_mode();
    assert!(app.current_tab().unwrap().reading_mode);
    for _ in 0..36 {
        frame(&ctx, &mut app, size, vec![]);
        thread::sleep(Duration::from_millis(14));
    }
    let tab = app.current_tab().unwrap();
    let pending = tab.pending_nav.as_ref().map(|n| n.destination.page);
    assert!(!tab.pdf_reflow_pages.is_empty());
    assert!(pending.is_none_or(|p| p == start) && tab.last_flow_anchor.0.abs_diff(start) <= 1);
}
