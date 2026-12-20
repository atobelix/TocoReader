<p align="center">
  <img src="assets/toco-color-512.png" width="96" height="96" alt="TocoReader Logo" />
</p>

<h1 align="center">TocoReader</h1>

<p align="center">
  <strong>纯 Rust 构建的全功能离线桌面阅读与批注工具</strong><br/>
  Pure-Rust All-in-One Offline Desktop Reader &amp; Annotator · PDF · EPUB · Markdown · TXT · CBZ · Images · Zero Telemetry
</p>

<p align="center">
  <a href="#安装与下载">下载安装包</a> ·
  <a href="#核心特性">核心特性</a> ·
  <a href="#快捷键一览">快捷键</a> ·
  <a href="#从源码构建">源码构建</a> ·
  <a href="#许可协议">许可协议</a>
</p>

---

## 核心特性

### 全格式原生阅读引擎
* **一站式多格式支持**：原生支持 **PDF、EPUB 电子书、Markdown（含 YAML Frontmatter、Callout、LaTeX 数学公式、代码块、脚注、Wikilink 与内嵌图片）、TXT 纯文本（自动识别 UTF-8 / UTF-16 / GB18030 / Big5 / Shift-JIS / Windows-1252，并支持在文档菜单按文件手动切换与记忆编码，不改动原文件）、CBZ 漫画包与常见位图（PNG / JPEG / WebP / BMP / GIF / TIFF）**。
* **纯 Rust 矢量渲染与零拷贝加载**：基于 `hayro` + `vello_cpu` + `kurbo` + `eframe/egui`，无 Electron / WebView 运行时开销；PDF 支持高达 **2000%** 无损物理像素视口缩放，大体积 PDF / CBZ / EPUB 均采用零拷贝内存映射（`mmap`）与按需解码缓存。
* **混合 PDF 阅读模式与深度个性化排版**：PDF 一键切换无损「阅读模式」（正文智能重排、图表与数学公式高清原版切片保留，位置双向精准同步）；EPUB / Markdown / TXT 原生支持桌面双栏书页与单栏连续阅读；点击 `Aa` 面板可精细调节**阅读字体**（自动发现系统宋体、霞鹜文楷、思源宋体、楷体、仿宋等）、**字号、行距、段距、页边距、单/双栏、段落首行缩进、自动隐藏顶栏与四色纸张**（纯白 / 暖纸 / 柔灰 / 夜间，书籍与 PDF 纸色独立记忆）。
* **智能暗色阅读与交互式引用小窗**：深色纸张下反转文字保持舒适对比度，同时保留彩色照片、图表与插画原色；悬停 PDF 文内引用或图表链接、或在阅读模式选中段落点击「看原文」弹出可交互小窗（Mini-PDF Viewer），自动居中对齐引用条目，支持无极缩放、抓手平移、翻页、同页多段并排钉住（最多同时钉住 4 个对照窗）与一键停靠分屏。

### 多文档工作台、分屏与检索
* **多标签页与单文档上下文记忆**：单实例多标签页（拖拽排序、`Ctrl+1–9` 切标签、`Ctrl+Shift+T` 恢复关闭标签），自动按文件记住页码、滚动位置、缩放比例、单双页、裁边、旋转、阅读模式、独立纸色与「待读 / 在读 / 已读」阅读进度；宽屏下资料库与文档目录可同时展开。
* **左右独立分屏对照（`Ctrl+\`）**：支持 PDF 与流式文档（EPUB / Markdown / TXT）同窗对照、拖拽分隔线自由调宽并持久化、顶部标题下拉快切已打开文档，以及分屏内直接划词高亮与复制。
* **高级文档内查找与持久化本地全文搜索**：文档内查找（`Ctrl+F`）支持**区分大小写（`Aa`）、全词匹配（`W`）与正则表达式（`.*`）**；全局搜索（`Ctrl+K`）内置持久化后台增量索引（完整覆盖长 PDF、超大单页 Markdown 及 EPUB/Markdown 脚注，打开与闭合文档共享同一规范化匹配内核），覆盖文档、分类、`#标签`、书签、批注与正文，并可在「设置 → 文件与系统」随时一键清理可重建索引缓存。

### 批注、气泡笔记、便签墙与纸墨摘录
* **克制优雅的自适应划词与气泡批注**：阅读模式与 PDF 画布统一为双行自适应选词工具条（色板与高亮 / 下划线 / 删除线解耦，窄分屏下自动折叠颜色条与「更多」展开项零越界），新增笔记绝不篡改已有下划线或高亮样式；跨段高亮采用逐段原文锚定，点击已有批注或文内脚注均弹出带指向小啾啾的**大圆角对话气泡卡片**，亦可在 `Aa` 中切换按当前页段落位置严格对齐的「右侧伴读」（空页零干扰）。
* **全套 PDF 批注与蓝框原地文字编辑**：支持高亮、下划线、删除线、矩形框、自由画笔、页面自由文本（单击显样式条、双击直接在蓝框内等比例原位输入）、电子签名室（平滑手写 + 白底 PNG 抠图）与 4 维度可自由组合的页边便签。
* **便签墙、可靠备份与可移动 Markdown 导出**：跨文档「便签墙」支持后台异步扫盘、筛选「显示纯高亮划线」、按颜色/标签筛选与一键跨文档 Markdown 汇总导出；单书（含纯书签）与便签墙导出均自动校验并打包图片至同级独立资源目录，支持「带记录级 `tocoreader://` 回链的个人版」与「去本机路径的分享版」；内置版本历史快照、多进程冲突保护与逐书预览三方合并备份恢复。
* **纸墨摘录卡片工作室**：在选文或批注上右键「制作摘录卡片…」，或在便签墙「收藏卡片 / 收藏样式」中复用。内置 132 套样式、30 种横竖版式、42 套配色、15 种纸张与 234 枚装饰，支持单页 PNG 保存、复制位图、多页 ZIP 打包与 JSON 参数导入导出。
* **原生 PDF 写回与页面整理**：支持标准 PDF 增量写回批注（兼容 Adobe / Edge / Preview）、加密 PDF 解锁及 DPAPI 记住密码、页面删除/重排/提取/合并。
* **Toco v7 原生双态矢量图标与动效**：218 枚纯 Rust 分层矢量图标全面支持 **Hover 悬停微动效 + Active 原生实色激活态**，内置「减弱动态效果」与 GitHub Releases 自动更新检查（SHA-256 校验、无遥测、无强制弹窗）。

---

## 安装与下载

前往 [GitHub Releases](https://github.com/atobelix/TocoReader/releases) 下载对应平台的安装包：

| 平台 | 推荐安装包 | 说明 |
| :--- | :--- | :--- |
| **Windows (x64)** | `TocoReader-vX.Y.Z-windows-x64-setup.exe` | 标准安装程序，支持可选一键注册 `.pdf / .epub / .md / .txt / .cbz` 打开方式与软件内自动更新 |
| **Windows (x64 绿色版)** | `TocoReader-vX.Y.Z-windows-x64-portable.zip` | 解压即用，无需安装（保留同级 `assets` 目录即可） |
| **macOS (Apple Silicon / Intel)** | `TocoReader-vX.Y.Z-macos-arm64.dmg` / `x64.dmg` | 拖入 Applications 即可运行，支持多格式文档打开（由 GitHub Actions 自动构建） |
| **Linux (x64)** | `TocoReader-vX.Y.Z-linux-x64.deb` / `.tar.gz` | Debian/Ubuntu `.deb` 安装包与通用压缩包（由 GitHub Actions 自动构建） |

---

## 快捷键一览

| 快捷键 | 功能 |
| :--- | :--- |
| `Ctrl + O` | 打开本地文档（PDF / EPUB / Markdown / TXT / CBZ / 图片） |
| `Ctrl + K` | 全局搜索（文档、分类、`#标签`、书签、批注与正文） |
| `Ctrl + F` | 当前文档查找（支持 `Aa` 区分大小写 / `W` 全词 / `.*` 正则） |
| `Ctrl + G` | 快速跳转页码 |
| `Ctrl + B` | 展开 / 收起左侧资料库边栏 |
| `Ctrl + 1–9` / `Ctrl + Tab` | 直接切换第 1–9 个标签页 / 下一个标签页 |
| `Ctrl + Shift + T` | 恢复刚关闭的标签页 |
| `Ctrl + 滚轮` / `Ctrl + 0` | 光标锚点平滑缩放（15%–2000%）/ 恢复 100% |
| `鼠标中键单击` / `Space + 拖拽` | 手势无级自动滚动 / 抓手平移画布 |
| `Alt + ← / →` 或鼠标侧键 | 在跳转历史之间后退 / 前进 |
| `Ctrl + Shift + A` | 展开或收起标注工具栏 |
| `V / H / U / N / P / E / T / R` | PDF 画布单键切换工具（选择 / 高亮 / 下划线 / 便签 / 画笔 / 橡皮 / 文字 / 矩形） |
| `Ctrl + D` / `Ctrl + S` | 添加或取消当前页书签 / 立即保存标注 |
| `Ctrl + Shift + S` | 高清区域截图到剪贴板 |
| `Ctrl + \` / `Ctrl + M` | 开启或关闭左右分屏对照 / 自动裁切白边 |
| `Ctrl + Z` / `Ctrl + Y` | 撤销 / 重做标注 |
| `F11` / `Ctrl + ,` | 沉浸全屏阅读 / 打开设置 |

---

## 从源码构建

需要 Rust 工具链（Edition 2024，本版在 Rust 1.94 上验证）：

```bash
# 运行全部单元测试
cargo test --locked

# 运行开发版
cargo run

# 编译发布版
cargo build --release --locked
```

### 维护纸墨与图标资源

* **纸墨摘录卡片**：编辑器、字体栅格化、纸张取样与图片导出均在 Rust 端运行。资源目录为 `assets/card-studio`，原生库快照在 `vendor/card-pack`。更新素材时执行 `python tools/sync_cards.py`。
  * `TocoReader.exe --new-instance --demo --card-studio` 直接打开试排；`--panel=notes` 打开便签墙。
  * 收藏位于 `%APPDATA%\TocoReader\cards`，每份收藏为独立文件，删除收藏不会影响文档批注。
* **Toco v7 矢量图标**：使用 `python tools/sync_v7_icons.py`（支持 Playwright 或内置 Node + 本机 Chrome CDP）一键同步全部 218 枚角色的线性 + 实色双态矢量包至 `assets/toco-v7.bin`。

### 本地打包 Windows 安装包与绿色版

在 Windows 上运行一键打包脚本（若本机已安装 Inno Setup 6，将同时生成 `.exe` 安装程序、便携 `.zip` 与 `SHA256SUMS` 校验文件）：

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build_release.ps1
```

产物输出位于 `dist/` 目录。推送形如 `v0.1.3` 的 Git Tag 至 GitHub 后，`.github/workflows/release.yml` 会自动构建 **Windows / macOS (arm64 & x64) / Linux (.deb & .tar.gz)** 全平台安装包并创建 GitHub Release。

---

## 许可协议

本项目采用 **TocoReader Noncommercial Source-Available License (v1.0)** 协议发布，详见 [`LICENSE`](LICENSE)：

* **个人、学习、学术研究等非商业用途**：完全免费，允许查看、编译、修改与非商业再分发（需保留版权与署名声明）。
* **商业用途需作者书面授权**：任何企业部署、商业集成、收费分发或营利性使用均需事先联系作者获取书面商业授权。
  * 作者：atolix（GitHub [@atobelix](https://github.com/atobelix)）
  * 仓库：[https://github.com/atobelix/TocoReader](https://github.com/atobelix/TocoReader)

第三方开源依赖与内置字体的许可信息请参阅 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。
