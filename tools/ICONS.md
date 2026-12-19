# TocoReader 图标同步

图标形状、动作和配色在相邻的 TocoReader-UI-Preview/work/toco-v7 维护。阅读器使用线性样式，主题颜色由 egui 决定。程序运行和普通 Cargo 构建都不需要连接浏览器。

## 更新资源

在 toco-v7 运行 `py -3.13 build_v7.py` 并检查 dist/gate_report.json。然后回到 TocoReader-Source 执行以下命令。维护工具使用 Python 3.13、Playwright 和 Chrome。非默认路径可以通过 `--library` 和 `--chrome` 传入。

```powershell
py -3.13 tools/sync_v7_icons.py
py -3.13 tools/sync_v7_icons.py --check
py -3.13 tools/check_v7_render.py
cargo test --locked
cargo build --release --locked
```

同步读取已构建的图标库，用内置播放器按原时长每秒采样 60 次。输出 assets/icons 下的界面 SVG 和 assets/toco-v7.bin。二者要一起更新。程序按需解压矢量路径、变换、线宽、裁切、图层和遮罩指令，再按屏幕实际像素绘制。品牌标志沿用原生实现。

分类键仍使用原有设置值，导入时解析同名键的别名。新增界面角色请更新 src/icons.rs 的 icon_set。现有分类使用 src/category_catalog.rs 的 ICONS，历史分类保留单独的路径。同步器遇到找不到的角色应当报错，不能静默回退到近似图形。

## 验收

- --check 会重新生成并比对每个文件，发现差异后以非零状态退出。
- check_v7_render.py 在临时目录保存浏览器静态和六个时刻的透明度数据，再由 Rust 在 48 像素下逐像素比对。检查值为两图透明度之差的绝对值之和除以逐点较大透明度之和。7% 是回归检查边界，细线的抗锯齿会产生小幅差异。
- Cargo 测试独立覆盖每个动作帧、常用工具栏尺寸、命令区分、分类键和时钟联动。浏览器比对覆盖导入的矢量数据。实际交互还保留 60 毫秒悬停防抖、时钟连续走时、图钉切换触发和减少动态效果偏好。
- 发布程序前同时检查阅读器与图标库。程序版本、已安装副本以及已有安装包不由同步脚本改动。
