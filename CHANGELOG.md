# Changelog

All notable changes to **TocoReader** are documented in this file.

## [0.1.3] - 2026-12-21

### 更新内容 / What's New
- **批注保存、并发保护与可恢复备份全面加固**：重构为统一加锁提交管线与写后内容校验，支持多窗口/多进程冲突检测、按会话隔离草稿（仅保存书签绝不覆盖未提交笔记草稿）、版本历史快照、损坏/高版本随书文件只读保护，以及同路径换书自动版本隔离与显式迁移；PDF 写回与页面整理升级为可恢复配对事务，中断重启可继续完成或安全回退，改页后自动切断旧页码撤销边界。
- **逐书预览导入与三方合并**：单书与整库备份包支持先预览差异、冲突项与资源完整性再确认导入；当前打开文档存在未保存编辑时自动执行三方合并（正式落盘与窗口未提交草稿分离保全），按每本书独立恢复自用图片附件、严格区分未绑定待处理材料，并补全无笔记集合成员的便携归属描述。
- **逐段原文锚定、原版多段对照与自适应选区工具条**：跨段/跨页高亮改为逐段严格核验（部分原文变动或删页时准确标注部分定位而不误报完整）；PDF 阅读模式下「看原文」支持同页不同段落/公式并排钉住（最多 4 窗）及停靠分屏精准定位；重写自适应双行选区工具条，在窄分屏、多档 DPI 缩放与中英双语下自动折叠色板与「更多」展开项，彻底消除越界截断。
- **持久化本地全文搜索与性能大幅跃升**：本地书库搜索索引升级为分批后台续扫与安全分块架构（完整覆盖长 PDF 与超大单页 Markdown、自动纳入 EPUB/Markdown 脚注、精确区分扫描件/加密/损坏文件、等长改写即时刷新、改名/移出同步清盘，并在「设置 → 文件与系统」提供一键清理可重建索引缓存）；引入预规范化 O(N) 限量匹配内核与暖帧零重复匹配缓存，百本 2.4 万字书库全局搜索暖重绘与变词查询提速约 25–30 倍。
- **记录级回链、可移动 Markdown 交付与旧编码手动切换**：单书（支持仅书签导出与无路径分享版）与便签墙导出统一打包校验图片至独立资源目录，发布失败绝不改动旧成品；个人版导出附带文档绑定 ID 与记录级 `tocoreader://` 回链（换书时自动拦截防误切）；Markdown / TXT 文档更多菜单新增按文件记忆的「文字编码」切换（自动识别 / UTF-8 / GB18030 / Big5 / Shift-JIS / Windows-1252），不改动原文件字节且搜索同步生效。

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
