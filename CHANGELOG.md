# Changelog

All notable changes to **TocoReader** are documented in this file.

## [0.1.1] - 2026-12-18

### Highlights
- **Native Rust Excerpt Card Studio (External Lazy `pack.bin`)**: Full paper & ink card studio with monochrome TocoReader mark styles (Icon + Text / Icon Only / Text Only), stroked top navigation bar, concentric capsule export buttons, cross-platform serif font probing, and full EN/ZH UI — now loaded lazily from external `assets/card-studio/pack.bin` via OS mmap so `TocoReader.exe` stays ~15 MB.
- **Streamlined Sidebar, Note Wall & Help Modal**: Clean vertical primary sidebar navigation (Open File / Recent tab / Note Wall tab), 3-action library toolbar, direct Settings footer + expandable popover (Theme / Check Updates / Help & Feedback / Shortcuts), top-bar update badge left of Pin, cleaner Note Wall with collapsible Filter popover, and Alt-only keyboard shortcut hints.
- **Security & Data Integrity Hardening**: Fail-closed SHA-256 verification and GitHub HTTPS host allowlist for auto-updates; authenticated per-user single-instance IPC (random token / 0600 Unix socket, UNC rejection); OS keyring-backed password storage on macOS/Linux (never plaintext hex); OS CSPRNG IVs in `pdf_crypto`; atomic sidecar saves; LRU reading history (200 docs); offline/unmounted library paths preserved safely.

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
