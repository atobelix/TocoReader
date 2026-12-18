<p align="center">
  <img src="assets/toco-color-512.png" width="96" height="96" alt="TocoReader Logo" />
</p>

<h1 align="center">TocoReader</h1>

<p align="center">
  <strong>纯 Rust 构建的高性能离线桌面 PDF 阅读与批注工具</strong><br/>
  Pure-Rust Offline Desktop PDF Reader &amp; Annotator · Zero Telemetry · Native Vector Engine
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

### 渲染与阅读体验
* **纯 Rust 矢量渲染管线**：基于 `hayro` + `vello_cpu` + `kurbo` + `eframe/egui`，无 Electron / WebView 运行时开销，支持高达 **2000%** 无损物理像素视口缩放。
* **多文档与分屏对照**：单实例多标签页（支持拖拽排序与 `Ctrl+Shift+T` 恢复关闭标签）、单页连续 / 双页对开（封面独立）、自动白边裁切（`Ctrl+M`）、同窗口左右独立分屏对照（`Ctrl+\`）与沉浸全屏模式（`F11`）。
* **智能暗色阅读模式**：区分文字与插图，在深色纸张下反转文字保持舒适对比度，同时保留彩色照片、图表与公式色彩。
* **交互式引用小窗（Mini-PDF Viewer）**：悬停文内引用或图表链接自动弹出可交互小窗，自动识别单/双栏布局并将引用条目垂直居中；支持小窗内 `Ctrl+滚轮` 无极缩放、抓手平移、翻页、一键钉住（最多同时钉住 4 个对照窗）及无极调尺寸。
* **高效检索与导航**：文档内查找（`Ctrl+F`）与全局搜索（`Ctrl+K`，覆盖文档、分类、#标签、批注与正文），命中片段自动围绕关键词居中裁切并高亮；支持历史跳转前进/后退（`Alt+←/→` 或鼠标侧键）。

### 批注、便签与工作流
* **全套批注与页边便签**：支持高亮、下划线、删除线、矩形框、自由画笔、文本框与批注便签；内置 4 维度可自由组合的页边便签样式与全文档汇总「便签墙」。
* **纸墨摘录卡片**　在选文或批注上右键选择「制作摘录卡片…」，也可在便签墙从示例开始。可选 132 套样式、30 种横竖版式、42 套配色、15 种纸张和 234 枚装饰。设置面板保持打开，可连续试选。Esc 逐级返回。
* **便签墙标签页**　在「全部便签」「收藏卡片」「收藏样式」之间切换。点击书签图标可保存整张卡片，也可以只保存样式。整卡包含隐藏字段与用户图片。样式使用固定示例生成缩略图，不带摘录、笔记、署名或头像。新摘录在收藏菜单选择「应用收藏样式」。
* **本地导出**　保存当前页 PNG、复制位图或将多页 PNG 汇总到 ZIP。关闭出处也会隐藏标签。关闭品牌角标会同时隐藏文字和图标。支持导入导出 JSON 参数，分享完整参数前请检查个人信息。原有四套主题保留在「样式 → 经典导出」。
* **电子签名室**：支持手写平滑签名（含撤回、重做与笔画回放）及白底 PNG 签名自动抠图，随时落章、缩放与调整墨色。
* **原生 PDF 写回与页面整理**：支持标准 PDF 增量写回批注（兼容 Adobe / Edge / Preview 等阅读器）、支持加密 PDF 解锁及记住密码（Windows 下采用原生 DPAPI 加密保护），并支持页面删除、重排、提取与合并。
* **原生分层矢量图标动效与自动更新**：内置纯 Rust 分层矢量动画引擎与「减弱动态效果」开关；支持检查 GitHub Releases 新版本（有更新时在左下角主题按钮旁静默提示，支持 SHA-256 校验与一键下载安装），无遥测、无强制弹窗。

---

## 安装与下载

前往 [GitHub Releases](https://github.com/atobelix/TocoReader/releases) 下载对应平台的安装包：

| 平台 | 推荐安装包 | 说明 |
| :--- | :--- | :--- |
| **Windows (x64)** | `TocoReader-vX.Y.Z-windows-x64-setup.exe` | 标准安装程序，支持可选一键注册 `.pdf` 打开方式与桌面快捷方式 |
| **Windows (x64 绿色版)** | `TocoReader-vX.Y.Z-windows-x64-portable.zip` | 解压即用，无需安装 |
| **macOS (Apple Silicon / Intel)** | `TocoReader-vX.Y.Z-macos-arm64.dmg` / `x64.dmg` | 拖入 Applications 即可运行（由 GitHub Actions 自动构建） |
| **Linux (x64)** | `TocoReader-vX.Y.Z-linux-x64.deb` / `.tar.gz` | Debian/Ubuntu `.deb` 安装包与通用压缩包（由 GitHub Actions 自动构建） |

---

## 快捷键一览

| 快捷键 | 功能 |
| :--- | :--- |
| `Ctrl + O` | 打开本地 PDF 文件 |
| `Ctrl + K` | 全局搜索（文档、分类、`#标签`、批注与正文） |
| `Ctrl + F` | 在当前文档中查找 |
| `Ctrl + 滚轮` / `Ctrl + 0` | 光标锚点平滑缩放（15%–2000%）/ 恢复 100% |
| `鼠标中键单击` / `Space + 拖拽` | 手势无级自动滚动 / 抓手平移画布 |
| `Alt + ← / →` 或鼠标侧键 | 在跳转历史之间后退 / 前进 |
| `Ctrl + Shift + A` | 展开或收起标注工具栏 |
| `Ctrl + D` / `Ctrl + S` | 添加或取消当前页书签 / 立即保存标注 |
| `Ctrl + Shift + S` | 高清区域截图到剪贴板 |
| `Ctrl + \` / `Ctrl + M` | 开启或关闭左右分屏对照 / 自动裁切白边 |
| `Ctrl + Z` / `Ctrl + Y` | 撤销 / 重做标注 |
| `Ctrl + Tab` / `Ctrl + Shift + T` | 切换标签页 / 恢复刚关闭的标签页 |
| `F11` / `Ctrl + ,` | 沉浸全屏阅读 / 打开设置 |

---

## 从源码构建

需要 Rust 工具链（Edition 2024，本版在 Rust 1.94 上验证）：

```bash
# 运行全部单元测试
cargo test

# 运行开发版
cargo run

# 编译发布版
cargo build --release
```

### 维护纸墨资源

编辑器、字体栅格化、纸张取样与图片导出均在 Rust 端运行。资源目录为 `assets/card-studio`，原生库快照在 `vendor/card-pack`。构建只需本仓库。更新素材时在同级 TocoReader-Cards 仓库校验并测试资源，再在阅读器根目录执行 `python tools/sync_cards.py`。可传入另一个资源仓库路径。脚本只复制原生源码和图片、字体、JSON 数据。

- `TocoReader.exe --new-instance --demo --card-studio` 直接打开试排。使用 `--panel=notes` 打开便签墙。
- 收藏位于 `%APPDATA%\TocoReader\cards`，每份收藏是一个独立文件。删除收藏不会改动 PDF 批注。
- 进入编辑器后才加载排版字体并在后台按需生成位图。预览可见项依次加载，控制参数变化会合并，过期结果自动丢弃。长文按页渲染，导出 ZIP 时逐页写入。

### 本地打包 Windows 安装包与绿色版

在 Windows 上运行一键打包脚本（若本机已安装 Inno Setup 6，将同时生成 `.exe` 安装程序、便携 `.zip` 与 `SHA256SUMS` 校验文件）：

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build_release.ps1
```

产物输出位于 `dist/` 目录。推送形如 `v0.1.0` 的 Git Tag 至 GitHub 后，`.github/workflows/release.yml` 会自动构建 **Windows / macOS (arm64 & x64) / Linux (.deb & .tar.gz)** 全平台安装包并创建 GitHub Release。

---

## 许可协议

本项目采用 **TocoReader Noncommercial Source-Available License (v1.0)** 协议发布，详见 [`LICENSE`](LICENSE)：

* **个人、学习、学术研究等非商业用途**：完全免费，允许查看、编译、修改与非商业再分发（需保留版权与署名声明）。
* **商业用途需作者书面授权**：任何企业部署、商业集成、收费分发或营利性使用均需事先联系作者获取书面商业授权。
  * 作者：atolix（GitHub [@atobelix](https://github.com/atobelix)）
  * 仓库：[https://github.com/atobelix/TocoReader](https://github.com/atobelix/TocoReader)

第三方开源依赖与内置字体的许可信息请参阅 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。
