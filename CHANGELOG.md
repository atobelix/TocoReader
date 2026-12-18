# Changelog

All notable changes to **TocoReader** are documented in this file.

## [0.1.1]

- Added the native Rust paper editor. It renders textured bookmarks, multi-page reading cards and mixed Chinese/Latin vertical text. Copy, PNG and ZIP use the same rasterizer.
- Moved the note wall into a document tab with separate collections for cards and reusable styles. Styles omit personal content.
- Added optional contrast adjustment, undo, ornament unlocking, case-insensitive palette import and independent metadata controls.
- Kept classic card export and unified TocoReader naming across the application.

## [0.1.0] - 2026-12-17

### Highlights
- **Pure-Rust Vector PDF Engine**: Built on `hayro`, `vello_cpu`, `kurbo`, and `eframe/egui` with 1:1 physical-pixel viewport region rendering up to 2000% zoom, lazy background text extraction, and disk-backed cover caching.
- **Immersive Reading & Multi-Tab Workspace**: Tabbed multi-document reading, single/two-page spread, auto-crop white margins, independent side-by-side split view, immersive fullscreen with top-edge hover bar, smart dark mode, and full session restore.
- **Interactive Citation Mini-PDF Viewer**: Hover internal PDF links to open a floating mini-viewer with automatic single/double-column framing, optical citation centering, cursor-anchored stepless zoom, drag-to-pan, page stepping, pin-to-float (up to 4 pinned windows), and stepless resizing.
- **Annotations, Margin Notes & Excerpt Card Studio**: Highlight, underline, strikeout, rectangle, freehand pen, free text, tactile 4-dimension margin sticky notes, cross-doc Note Wall, and interactive 2x HD Excerpt Card exporter.
- **Electronic Signature & Page Organizer**: Handwritten signature studio with undo/redo/replay smoothing, PNG white-background cutout, native incremental PDF annotation embedding, encrypted PDF unlock with DPAPI remembered passwords, and in-place page delete/reorder/extract/merge.
- **V5 Rounded Icons & Native Layered Motion Engine**: Custom TocoReader toucan branding, 138 UI icons, 80 category icons, 32 parametric layered vector animations with dynamic GPU texture pooling, and Reduce Motion support.
- **Cross-Platform Auto-Updater & Brand Storage**: Built-in GitHub Releases update checker with quiet sidebar notification beside the theme toggle, SHA-256 download verification, native Windows/macOS/Linux image clipboard, and unified `TocoReader` OS data/cache/log directories.
- **Malformed PDF Hardening**: Panic-isolated parsing/rendering, strict raster memory ceilings for giant scanned blueprints, and automated stress tests covering signed e-invoices, oversized JPEG2000/JBIG2 sheets, legacy CJK PDFs without `/ToUnicode`, AcroForm widgets, and corrupted/cyclic XRef trees.
- **Packaging & Cross-Platform Release Automation**: Windows Inno Setup installer & portable ZIP packaging plus GitHub Actions workflows for Windows, macOS (arm64/x64), and Linux (deb/tar.gz).
