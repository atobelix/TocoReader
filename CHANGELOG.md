# Changelog

All notable changes to **TocoReader** are documented in this file.

## [0.1.1] - 2026-12-18

### 更新内容 / What's New
- **全新原生纸墨摘录卡片工作室**：支持质感纸纹、横/竖排混排与多页长卡导出；新增单色 TocoReader 标记（图文 / 仅图标 / 仅文字）、同心胶囊操作按钮与中英双语界面；素材包外置按需映射加载，主程序体积减半。
- **更清爽的侧边栏与便签墙**：纵向主导航（打开文件 / 最近打开独立标签页 / 便签墙标签页）、精简三键快捷栏、底部直达「设置」+ 右对齐展开菜单（主题切换 / 检查更新 / 帮助与反馈），新版本提示移至顶部置顶按钮左侧；便签墙筛选收进独立筛选弹窗；全软件快捷键改为按住 `Alt` 时显示。
- **更新弹窗与单实例体验优化**：支持轻量 Markdown 更新日志排版（粗体、斜体、行内代码、引用、表格）并自动隐藏网页下载表；重复点击快捷方式直接唤起已有窗口；精简就绪提示去除冗余校验措辞。
- **安全性与数据稳定性加固**：自动更新强制校验官方来源与完整性；批注采用原子写入防止断电损坏；离线/未挂载的资料库文件不再被静默移除；修复跨平台密钥环存储与密码学随机 IV。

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
