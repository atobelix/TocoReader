/// Generates a valid, clean 3-page PDF 1.4 document with real Helvetica typography,
/// sharp geometric diagrams, and an embedded `/Outlines` bookmark tree.
/// Used for automated tests and `--demo` visual verification.
pub fn build_demo_pdf() -> Vec<u8> {
    let page1_stream = concat!(
        "0.96 0.96 0.97 rg 48 690 500 92 re f\n",
        "0.85 0.85 0.87 RG 0.8 w 48 690 500 92 re S\n",
        "0.10 0.10 0.11 rg\n",
        "BT /F2 22 Tf 68 742 Td (TocoReader Architectural Specification) Tj ET\n",
        "0.42 0.42 0.46 rg\n",
        "BT /F1 11 Tf 68 712 Td (Pure Rust PDF Reader - Right-Angle Minimalist Edition) Tj ET\n",
        "0.10 0.10 0.11 rg\n",
        "BT /F2 13 Tf 48 648 Td (1. Design Philosophy) Tj ET\n",
        "0.86 0.86 0.88 RG 0.6 w 48 640 m 548 640 l S\n",
        "0.14 0.14 0.16 rg\n",
        "BT /F1 10.5 Tf 48 616 Td (TocoReader eliminates visual clutter through strict right-angle geometry.) Tj ET\n",
        "BT /F1 10.5 Tf 48 598 Td (Every surface is separated exclusively by 1px light-gray hairline borders.) Tj ET\n",
        "BT /F1 10.5 Tf 48 580 Td (Functional controls rely strictly on square-cornered icons without labels.) Tj ET\n",
        "BT /F1 10.5 Tf 48 562 Td (Expandable panels pair clean geometric icons with concise section names.) Tj ET\n",
        "0.10 0.10 0.11 rg\n",
        "BT /F2 13 Tf 48 520 Td (2. Pure Rust Rendering Stack) Tj ET\n",
        "0.86 0.86 0.88 RG 0.6 w 48 512 m 548 512 l S\n",
        "0.14 0.14 0.16 rg\n",
        "BT /F1 10.5 Tf 48 488 Td (- hayro + hayro-interpret + hayro-syntax for 100% pure Rust PDF rendering) Tj ET\n",
        "BT /F1 10.5 Tf 48 470 Td (- Asynchronous HiDPI page rasterization with viewport priority queue) Tj ET\n",
        "BT /F1 10.5 Tf 48 452 Td (- Glyph-level bounding box extraction for crisp text selection and search) Tj ET\n",
        "BT /F1 10.5 Tf 48 434 Td (- Sidecar JSON persistence for highlight, underline, box, ink, and notes) Tj ET\n",
        // Minimalist architectural grid diagram
        "0.97 0.97 0.98 rg 48 250 500 148 re f\n",
        "0.82 0.82 0.85 RG 0.8 w 48 250 500 148 re S\n",
        "1 1 1 rg 72 286 124 76 re f 0.15 0.15 0.18 RG 1.0 w 72 286 124 76 re S\n",
        "1 1 1 rg 236 286 124 76 re f 0.15 0.15 0.18 RG 1.0 w 236 286 124 76 re S\n",
        "1 1 1 rg 400 286 124 76 re f 0.15 0.15 0.18 RG 1.0 w 400 286 124 76 re S\n",
        "0.15 0.15 0.18 RG 1.0 w 196 324 m 236 324 l S 360 324 m 400 324 l S\n",
        "0.10 0.10 0.11 rg\n",
        "BT /F2 10 Tf 95 330 Td (hayro-syntax) Tj ET\n",
        "BT /F1 9 Tf 92 310 Td (PDF Object Tree) Tj ET\n",
        "BT /F2 10 Tf 255 330 Td (hayro-interpret) Tj ET\n",
        "BT /F1 9 Tf 255 310 Td (Render + Text) Tj ET\n",
        "BT /F2 10 Tf 430 330 Td (egui UI) Tj ET\n",
        "BT /F1 9 Tf 420 310 Td (Canvas + Notes) Tj ET\n",
        "0.55 0.55 0.60 rg\n",
        "BT /F1 9 Tf 48 52 Td (Page 1 of 3  |  TocoReader Verification Document) Tj ET\n"
    );

    let page2_stream = concat!(
        "0.10 0.10 0.11 rg\n",
        "BT /F2 16 Tf 48 756 Td (3. Text Selection & Full-Text Search) Tj ET\n",
        "0.86 0.86 0.88 RG 0.6 w 48 746 m 548 746 l S\n",
        "0.14 0.14 0.16 rg\n",
        "BT /F1 10.5 Tf 48 720 Td (Drag across any sentence on this page to select text cleanly.) Tj ET\n",
        "BT /F1 10.5 Tf 48 702 Td (Double-click a word to select it immediately, or press Ctrl+C to copy.) Tj ET\n",
        "BT /F1 10.5 Tf 48 684 Td (Use the floating icon bar above a selection to highlight or underline.) Tj ET\n",
        "BT /F1 10.5 Tf 48 648 Td (Lightweight annotations remain anchored across zoom and 90-degree rotation.) Tj ET\n",
        "BT /F1 10.5 Tf 48 630 Td (All highlights, underlines, boxes, ink strokes, and sticky notes are stored) Tj ET\n",
        "BT /F1 10.5 Tf 48 612 Td (in a clean JSON sidecar file beside your original PDF document.) Tj ET\n",
        "0.10 0.10 0.11 rg\n",
        "BT /F2 13 Tf 48 564 Td (4. Keyboard Navigation Reference) Tj ET\n",
        "0.86 0.86 0.88 RG 0.6 w 48 556 m 548 556 l S\n",
        "0.14 0.14 0.16 rg\n",
        "BT /F1 10.5 Tf 48 532 Td (Ctrl + O        Open PDF file from disk) Tj ET\n",
        "BT /F1 10.5 Tf 48 514 Td (Ctrl + F        Open search panel and focus query) Tj ET\n",
        "BT /F1 10.5 Tf 48 496 Td (Ctrl + Wheel    Zoom in and out smoothly) Tj ET\n",
        "BT /F1 10.5 Tf 48 478 Td (Ctrl + Z / Y    Undo or redo annotation edits) Tj ET\n",
        "BT /F1 10.5 Tf 48 460 Td (Ctrl + S        Save annotations immediately) Tj ET\n",
        "0.55 0.55 0.60 rg\n",
        "BT /F1 9 Tf 48 52 Td (Page 2 of 3  |  TocoReader Verification Document) Tj ET\n"
    );

    let page3_stream = concat!(
        "0.10 0.10 0.11 rg\n",
        "BT /F2 16 Tf 48 756 Td (5. Annotation Color System) Tj ET\n",
        "0.86 0.86 0.88 RG 0.6 w 48 746 m 548 746 l S\n",
        "0.14 0.14 0.16 rg\n",
        "BT /F1 10.5 Tf 48 720 Td (Four restrained tones keep marked pages legible without visual noise:) Tj ET\n",
        "0.92 0.74 0.24 rg 48 666 96 28 re f\n",
        "0.37 0.72 0.52 rg 160 666 96 28 re f\n",
        "0.31 0.64 0.88 rg 272 666 96 28 re f\n",
        "0.88 0.40 0.46 rg 384 666 96 28 re f\n",
        "0.14 0.14 0.16 rg\n",
        "BT /F1 9.5 Tf 48 648 Td (Amber                 Sage                  Sky                   Rose) Tj ET\n",
        "BT /F1 10.5 Tf 48 600 Td (Search keyword check: Rust architecture minimalism right-angle hairline.) Tj ET\n",
        "0.55 0.55 0.60 rg\n",
        "BT /F1 9 Tf 48 52 Td (Page 3 of 3  |  TocoReader Verification Document) Tj ET\n"
    );

    // Build exact PDF objects & xref table
    // 1: Catalog
    // 2: Pages
    // 3: Font Helvetica (/F1)
    // 4: Font Helvetica-Bold (/F2)
    // 5: Page 1, 6: Content 1
    // 7: Page 2, 8: Content 2
    // 9: Page 3, 10: Content 3
    // 11: Outlines root
    // 12: Outline item 1 -> Page 1
    // 13: Outline item 2 -> Page 2
    // 14: Outline item 3 -> Page 3
    let objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /Outlines 11 0 R >>".into(),
        "<< /Type /Pages /Kids [5 0 R 7 0 R 9 0 R] /Count 3 >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents 6 0 R >>".into(),
        format!("<< /Length {} >>\nstream\n{}endstream", page1_stream.len(), page1_stream),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents 8 0 R >>".into(),
        format!("<< /Length {} >>\nstream\n{}endstream", page2_stream.len(), page2_stream),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents 10 0 R >>".into(),
        format!("<< /Length {} >>\nstream\n{}endstream", page3_stream.len(), page3_stream),
        "<< /Type /Outlines /First 12 0 R /Last 14 0 R /Count 3 >>".into(),
        "<< /Title (1. Design Philosophy & Stack) /Parent 11 0 R /Next 13 0 R /Dest [5 0 R /Fit] >>".into(),
        "<< /Title (2. Selection & Navigation) /Parent 11 0 R /Prev 12 0 R /Next 14 0 R /Dest [7 0 R /Fit] >>".into(),
        "<< /Title (3. Annotation Color System) /Parent 11 0 R /Prev 13 0 R /Dest [9 0 R /Fit] >>".into(),
    ];

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize];
    for (idx, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        let obj_num = idx + 1;
        out.extend_from_slice(format!("{obj_num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}
