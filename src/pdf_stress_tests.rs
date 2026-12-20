//! Real-world adversarial & malformed PDF regression stress suite.
//!
//! Ensures TocoReader never panics, never deadlocks, and never blows up memory on hostile or
//! legacy real-world PDFs:
//! 1. Digitally signed electronic invoices (`/Type /Sig`, `/ByteRange`, PKCS#7 `/Contents`, red seal `/AP`, `/SigFlags 3`)
//! 2. Giant scanned engineering drawings (`24000x18000` pt MediaBox + oversized/corrupted `/JPXDecode` & `/JBIG2Decode` XObjects)
//! 3. Legacy Chinese PDFs without `/ToUnicode` CMap (`Type0` / `Identity-H` raw CIDs + high-byte `WinAnsi`)
//! 4. Interactive AcroForm PDFs (`/Tx`, `/Btn`, `/Ch`, `/Sig` widgets + nested `/Kids` + mixed markup annotations)
//! 5. Corrupted XRef tables, truncated streams, cyclic `/Outlines` & `/Pages` trees, 0-page PDFs, and random garbage.

use crate::annotations::{AnnoColor, Annotation, AnnotationKind};
use crate::native_annots::parse_page_native_annotations;
use crate::pdf_engine::{
    extract_page_image_rects, extract_page_text, parse_all_page_links, parse_outlines,
    rasterize_job, EngineCommand, EngineEvent, PdfEngine, RenderKind,
};
use crate::pdf_export::build_annotated_pdf_bytes;
use crate::settings::PaperTone;
use eframe::egui;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::vello_cpu::Resources;
use hayro::{RenderCache, RenderSettings};
use std::time::{Duration, Instant};

/// Assemble a structurally valid PDF byte stream from a list of `(obj_num, body)` pairs.
fn assemble_pdf(objects: &[(u32, Vec<u8>)], root_obj: u32, extra_trailer: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
    let max_id = objects.iter().map(|(id, _)| *id).max().unwrap_or(0);
    let mut offsets: Vec<Option<usize>> = vec![None; (max_id + 1) as usize];
    for (id, body) in objects {
        offsets[*id as usize] = Some(out.len());
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        if !body.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.extend_from_slice(b"endobj\n");
    }
    let xref_off = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", max_id + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        if let Some(o) = off {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        } else {
            out.extend_from_slice(b"0000000000 65535 f \n");
        }
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {root_obj} 0 R{extra_trailer} >>\nstartxref\n{xref_off}\n%%EOF\n",
            max_id + 1
        )
        .as_bytes(),
    );
    out
}

fn exercise_full_page_pipeline(pdf: &Pdf) {
    let cache = RenderCache::new();
    let interp = InterpreterSettings::default();
    let rsettings = RenderSettings::default();
    let mut resources = Resources::default();

    let _outlines = parse_outlines(pdf);
    let _links = parse_all_page_links(pdf);

    for (idx, page) in pdf.pages().iter().enumerate() {
        let _annots = parse_page_native_annotations(page, idx);
        let _img_rects = extract_page_image_rects(page, &interp);
        let pt = extract_page_text(page, &interp);
        // Extracted text must always be valid UTF-8 without stray NUL bytes
        assert!(!pt.full_text.contains('\0'), "NUL leaked in page {idx} text");

        let thumb = rasterize_job(
            1,
            idx,
            page,
            RenderKind::Thumb,
            &cache,
            &interp,
            &rsettings,
            &mut resources,
            Vec::new(),
            false,
            PaperTone::PureWhite,
            false,
        );
        assert!(thumb.width >= 1 && thumb.width <= 300, "thumb width {} exceeded cap", thumb.width);
        assert!(thumb.height >= 1 && thumb.height <= 300, "thumb height {} exceeded cap", thumb.height);

        let base = rasterize_job(
            1,
            idx,
            page,
            RenderKind::BasePage { scale_milli: 1500 },
            &cache,
            &interp,
            &rsettings,
            &mut resources,
            Vec::new(),
            false,
            PaperTone::NightInvert,
            false,
        );
        assert!(base.width >= 1 && base.width <= 1200, "base width {} exceeded cap", base.width);
        assert!(base.height >= 1 && base.height <= 1200, "base height {} exceeded cap", base.height);
        assert_eq!(base.rgba_premul.len(), base.width * base.height * 4);
    }
}

#[test]
fn stress_signed_electronic_invoice_pdf() {
    // Realistic Chinese e-invoice structure:
    // - Catalog with /AcroForm << /Fields [6 0 R] /SigFlags 3 >>
    // - Signature widget (/Subtype /Widget /FT /Sig /V 7 0 R /AP << /N 8 0 R >>)
    // - Signature value (/Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange /Contents <3082...>)
    // - Red circular seal Form XObject inside /AP /N
    let page_stream = b"BT /F1 14 Tf 40 340 Td (Electronic VAT Invoice No. 202612170001) Tj 0 -24 Td (Amount: CNY 1,280.00) Tj ET\n";
    let seal_stream = b"q 0.85 0.12 0.12 RG 2 w 10 10 80 80 re S BT /F1 10 Tf 22 46 Td (SEAL) Tj ET Q\n";
    let pkcs7_hex = "3082010A".repeat(64); // 512 bytes mock DER signature payload

    let bytes = assemble_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R] /SigFlags 3 >> >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 610 395] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [6 0 R] >>".to_vec()),
            (4, format!("<< /Length {} >>\nstream\n{}endstream", page_stream.len(), String::from_utf8_lossy(page_stream)).into_bytes()),
            (5, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()),
            (6, b"<< /Type /Annot /Subtype /Widget /FT /Sig /T (TaxAuthoritySeal) /Rect [440 40 540 140] /V 7 0 R /AP << /N 8 0 R >> /P 3 0 R >>".to_vec()),
            (7, format!("<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 400 920 300] /Contents <{pkcs7_hex}> /M (D:20261217120000+08'00') >>").into_bytes()),
            (8, format!("<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /Font << /F1 5 0 R >> >> /Length {} >>\nstream\n{}endstream", seal_stream.len(), String::from_utf8_lossy(seal_stream)).into_bytes()),
        ],
        1,
        "",
    );

    let pdf = Pdf::new(bytes.clone()).expect("signed e-invoice must parse cleanly");
    assert_eq!(pdf.pages().len(), 1);
    exercise_full_page_pipeline(&pdf);

    let pt = extract_page_text(&pdf.pages()[0], &InterpreterSettings::default());
    assert!(pt.full_text.contains("Invoice"), "invoice text missing: {}", pt.full_text);
    // Signature widgets must not be mistakenly imported as user markup annotations
    assert!(parse_page_native_annotations(&pdf.pages()[0], 0).is_empty());

    // Incremental annotation export on top of a signed invoice must still produce valid PDF bytes
    let anno = Annotation {
        id: 1,
        record_uid: String::new(),
        page: 0,
        color: AnnoColor::Amber,
        comment: "Reimbursed".into(),
        tags: vec!["finance".into()],
        images: Vec::new(),
        kind: AnnotationKind::Note {
            pos: [0.2, 0.3],
            content: "Verified receipt".into(),
        },
        native_obj: None,
        flow_span: None,
        source_range: None,
    };
    let exported = build_annotated_pdf_bytes(&bytes, &[anno], &[], None)
        .expect("incremental export on signed PDF should succeed");
    let reparsed = Pdf::new(exported).expect("exported signed PDF must remain readable");
    assert_eq!(reparsed.pages().len(), 1);
}

#[test]
fn stress_oversized_scanned_jpx_and_jbig2_blueprint_never_ooms() {
    // 24000x18000 pt engineering sheet with hostile/truncated JPXDecode & JBIG2Decode XObjects
    // claiming 30000x30000 pixels. Must bound memory strictly and never panic!
    let content = b"q 24000 0 0 18000 0 0 cm /ImJPX Do /ImJB2 Do Q\n";
    // Minimal truncated JPEG2000 codestream header + malformed JBIG2 segment bytes
    let bad_jpx: Vec<u8> = vec![0xFF, 0x4F, 0xFF, 0x51, 0x00, 0x2F, 0x00, 0x00, 0x00, 0x00, 0x75, 0x30];
    let bad_jbig2: Vec<u8> = vec![0x00, 0x00, 0x00, 0x00, 0x30, 0x01, 0x00, 0x00, 0x00, 0x13, 0xFF, 0xFF];

    let mut obj5 = format!(
        "<< /Type /XObject /Subtype /Image /Width 30000 /Height 30000 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /JPXDecode /Length {} >>\nstream\n",
        bad_jpx.len()
    )
    .into_bytes();
    obj5.extend_from_slice(&bad_jpx);
    obj5.extend_from_slice(b"\nendstream");

    let mut obj6 = format!(
        "<< /Type /XObject /Subtype /Image /Width 30000 /Height 30000 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode /Length {} >>\nstream\n",
        bad_jbig2.len()
    )
    .into_bytes();
    obj6.extend_from_slice(&bad_jbig2);
    obj6.extend_from_slice(b"\nendstream");

    let bytes = assemble_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 24000 18000] /Resources << /XObject << /ImJPX 5 0 R /ImJB2 6 0 R >> >> /Contents 4 0 R >>".to_vec()),
            (4, format!("<< /Length {} >>\nstream\n{}endstream", content.len(), String::from_utf8_lossy(content)).into_bytes()),
            (5, obj5),
            (6, obj6),
        ],
        1,
        "",
    );

    let pdf = Pdf::new(bytes).expect("giant scanned blueprint PDF must parse");
    exercise_full_page_pipeline(&pdf);
}

#[test]
fn stress_legacy_chinese_pdf_without_tounicode_cmap() {
    // Legacy Type0 / Identity-H CIDFont WITHOUT /ToUnicode + high-byte WinAnsi string.
    // Must render & extract text gracefully without panicking or emitting NUL/corrupt UTF-8.
    let content = b"BT /F0 14 Tf 50 700 Td <0001000200030041> Tj /F1 12 Tf 0 -24 Td (Legacy ASCII + \x80\xA5\xFE) Tj ET\n";
    let bytes = assemble_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F0 5 0 R /F1 8 0 R >> >> /Contents 4 0 R >>".to_vec()),
            (4, {
                let mut v = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
                v.extend_from_slice(content);
                v.extend_from_slice(b"endstream");
                v
            }),
            (5, b"<< /Type /Font /Subtype /Type0 /BaseFont /SimSun /Encoding /Identity-H /DescendantFonts [6 0 R] >>".to_vec()),
            (6, b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /SimSun /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> /FontDescriptor 7 0 R /DW 1000 >>".to_vec()),
            (7, b"<< /Type /FontDescriptor /FontName /SimSun /Flags 4 /FontBBox [0 -140 1000 860] /ItalicAngle 0 /Ascent 860 /Descent -140 /CapHeight 700 /StemV 80 >>".to_vec()),
            (8, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec()),
        ],
        1,
        "",
    );

    let pdf = Pdf::new(bytes).expect("legacy CJK PDF without /ToUnicode must parse");
    exercise_full_page_pipeline(&pdf);
    let pt = extract_page_text(&pdf.pages()[0], &InterpreterSettings::default());
    assert!(pt.full_text.contains("Legacy ASCII"), "fallback ASCII should still extract");
}

#[test]
fn stress_acroform_interactive_widgets_and_mixed_annotations() {
    // PDF containing /Tx text field, /Btn checkbox, /Ch dropdown, nested /Kids radio group,
    // missing /AP, plus one genuine /Highlight markup annotation.
    let content = b"BT /F1 12 Tf 48 740 Td (Application Form) Tj ET\n";
    let bytes = assemble_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R 7 0 R 8 0 R 9 0 R] /NeedAppearances true >> >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [6 0 R 7 0 R 8 0 R 10 0 R 11 0 R] >>".to_vec()),
            (4, format!("<< /Length {} >>\nstream\n{}endstream", content.len(), String::from_utf8_lossy(content)).into_bytes()),
            (5, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()),
            (6, b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (FullName) /V (Alice) /Rect [48 680 260 704] /DA (/F1 11 Tf 0 g) >>".to_vec()),
            (7, b"<< /Type /Annot /Subtype /Widget /FT /Btn /T (AgreeTerms) /V /Yes /AS /Yes /Rect [48 640 64 656] >>".to_vec()),
            (8, b"<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (Country) /Opt [(China) (Japan) (USA)] /V (Japan) /Rect [48 590 200 614] >>".to_vec()),
            (9, b"<< /FT /Btn /Ff 49152 /T (PlanRadio) /Kids [10 0 R] >>".to_vec()),
            (10, b"<< /Type /Annot /Subtype /Widget /Parent 9 0 R /Rect [48 550 64 566] /AS /Off >>".to_vec()),
            (11, b"<< /Type /Annot /Subtype /Highlight /Rect [48 735 180 755] /QuadPoints [48 755 180 755 48 735 180 735] /C [1 0.85 0.2] /Contents (Check field) >>".to_vec()),
        ],
        1,
        "",
    );

    let pdf = Pdf::new(bytes).expect("AcroForm PDF must parse");
    exercise_full_page_pipeline(&pdf);
    let annots = parse_page_native_annotations(&pdf.pages()[0], 0);
    assert_eq!(annots.len(), 1, "only real markup annotation should be imported, not form widgets");
    assert_eq!(annots[0].comment, "Check field");
}

#[test]
fn stress_corrupted_xref_cyclic_trees_and_worker_graceful_errors() {
    // 1) Cyclic /Outlines (/Next loops back to itself) + cyclic /Names /Dests /Kids
    let cyclic_outlines = assemble_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R /Names << /Dests 8 0 R >> >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_vec()),
            (4, b"<< /Length 0 >>\nstream\nendstream".to_vec()),
            (6, b"<< /Type /Outlines /First 7 0 R /Last 7 0 R /Count 1 >>".to_vec()),
            (7, b"<< /Title (Looping Chapter) /Parent 6 0 R /Next 7 0 R /First 7 0 R /Dest [3 0 R /Fit] >>".to_vec()),
            (8, b"<< /Kids [8 0 R] /Names [(LoopDest) [3 0 R /Fit]] >>".to_vec()),
        ],
        1,
        "",
    );
    let pdf = Pdf::new(cyclic_outlines).expect("cyclic outlines PDF must parse");
    let outlines = parse_outlines(&pdf);
    assert_eq!(outlines.len(), 1, "cycle guard must terminate cleanly");
    exercise_full_page_pipeline(&pdf);

    // 2) Hostile/corrupted payloads fed through the real async `PdfEngine` worker thread:
    //    must all terminate cleanly with `LoadFailed` (or bounded `Loaded`), NEVER hang or panic!
    let zero_page_pdf = assemble_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec()),
        ],
        1,
        "",
    );
    let broken_xref_pdf = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\nxref\n0 9999999\nGARBAGE\ntrailer << /Size 999 /Root 1 0 R >>\nstartxref\n999999999\n%%EOF\n".to_vec();
    let truncated_stream_pdf = b"%PDF-1.5\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >> endobj\n4 0 obj << /Filter /FlateDecode /Length 9999 >>\nstream\n\x78\x9C\x01\x02".to_vec();
    let random_garbage = b"NOT A PDF AT ALL \x00\xFF\xFE\x89PNG\r\n".to_vec();
    let empty_bytes: Vec<u8> = Vec::new();

    let ctx = egui::Context::default();
    let mut engine = PdfEngine::spawn(ctx);
    let hostile_cases: Vec<(&str, Vec<u8>)> = vec![
        ("zero_page.pdf", zero_page_pdf),
        ("broken_xref.pdf", broken_xref_pdf),
        ("truncated_stream.pdf", truncated_stream_pdf),
        ("garbage.pdf", random_garbage),
        ("empty.pdf", empty_bytes),
    ];

    for (idx, (name, bytes)) in hostile_cases.into_iter().enumerate() {
        let doc_id = 9000 + idx as u64;
        engine.send(EngineCommand::LoadBytes {
            doc_id,
            name: name.to_owned(),
            bytes,
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut resolved = false;
        while Instant::now() < deadline {
            for ev in engine.poll_events() {
                match ev {
                    EngineEvent::LoadFailed { doc_id: d, error } if d == doc_id => {
                        assert!(!error.is_empty(), "{name} should produce a descriptive error");
                        resolved = true;
                    }
                    EngineEvent::Loaded(meta) if meta.doc_id == doc_id => {
                        // If hayro recovered a partial PDF, it must have at least 1 valid page
                        assert!(!meta.page_sizes.is_empty(), "{name} loaded with 0 pages");
                        resolved = true;
                    }
                    _ => {}
                }
            }
            if resolved {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(resolved, "hostile PDF '{name}' hung or panicked worker thread!");
        engine.send(EngineCommand::CloseDoc { doc_id });
    }
}
