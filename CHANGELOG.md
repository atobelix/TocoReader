# Changelog

All notable changes to **TocoReader** are documented in this file.

## [0.1.2] - 2026-12-19

### 更新内容 / What's New
- **升级为全功能离线桌面阅读器（PDF · EPUB · Markdown · TXT · CBZ · 图片）**：新增原生流式排版引擎与零拷贝 `mmap` 后台加载管线，全面支持 EPUB（含 `<ruby>` 注音、上标脚注链接、TOC 段内 `#fragment` 精确定位与封面提取）、Markdown（YAML Frontmatter、Callout、LaTeX 数学公式、代码块、脚注、安全沙箱化的本地文档/Wikilink 互跳与图片）、TXT（智能打分识别 UTF-8 / UTF-16 / GB18030 / Big5 / Shift-JIS / Windows-1252，逐行忠实还原排版）、CBZ 漫画与常见位图；全平台安装包同步扩展多格式文件关联。
- **无损混合 PDF 阅读模式与高质感 `Aa` 排版面板**：PDF 支持一键切换无损阅读模式（正文按行带聚簇重排、图表与公式高清原版切片保护、与原版位置双向精准同步）；`Aa` 面板升级为统一分段控件，支持自选系统字体、字号、行距、段距、页边距、单/双栏、段落首行缩进、自动隐藏顶栏与独立四色纸张；底栏平时静默、悬停呼出可拖拽进度条。
- **极简气泡批注、当页伴读与蓝框内文字直编**：统一单行横向选词胶囊（1 色快标 + 可展开色板与样式抽屉），新增笔记不篡改已有下划线或高亮；默认改为带指向小啾啾的大圆角对话气泡卡片（批注与文内脚注统一呈现）；「右侧伴读」彻底去掉彩色竖细线，仅显示当前页批注与脚注并按段落纵向位置精准对齐、空页零干扰；PDF 页面文字改为单击显顶部样式条、双击直接在蓝框内原位编辑。
- **分屏对照、检索、上下文记忆与键盘流增强**：修复流式文档分屏白屏，支持拖拽分隔线调宽并持久记忆、标题下拉选文档与分屏内划词高亮；`Ctrl+F` 新增区分大小写（`Aa`）/ 全词（`W`）/ 正则（`.*`）与语法校验提示；`Ctrl+K` 覆盖离线资料库批注跳转；便签墙支持纯高亮开关、异步扫盘主动重绘与跨文档 Markdown 汇总导出；单文档完整状态记忆、资料库「待读 / 在读 / 已读」标记、50 条最近历史，以及 `Ctrl+G` / `Ctrl+B` / `Ctrl+1–9` / 单键标注工具快捷键。
- **Toco v7 双态原生矢量图标与动效升级**：全面同步最新 218 枚定稿矢量图标（线性 + 原生实色双态），所有激活态改用干净的原生实色图标（移除右下角对号角标），并精调桌面端 Hover 悬停微动效节奏与时钟双态连续走时。

## [0.1.1] - 2026-12-18

### 更新内容 / What's New
- **全新原生纸墨摘录卡片工作室**：支持质感纸纹、横/竖排平滑滑动切换与单张自然长卡排版（不再拆页）；极简细线导航、一体化蓝色返回、装饰图标点击开关、单色 TocoReader 标记（图文 / 仅图标 / 仅文字）与中英双语界面；素材包外置按需映射加载，主程序体积减半。
- **更清爽的侧边栏与单行便签墙**：纵向主导航（打开文件 / 最近打开独立标签页 / 便签墙标签页）、精简三键快捷栏、底部直达「设置」+ 右对齐展开菜单，新版本提示移至顶部置顶按钮左侧；便签墙顶栏与搜索筛选收拢为单行；全软件快捷键改为按住 `Alt` 时显示。
- **专注反馈体验与更新日志优化**：全新「反馈」弹窗支持类型选择、问题描述、一键附带诊断日志、添加或粘贴截图与本地反馈记录；更新弹窗支持轻量 Markdown 更新日志排版并自动过滤网页下载表；重复点击快捷方式直接唤起已有窗口。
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
