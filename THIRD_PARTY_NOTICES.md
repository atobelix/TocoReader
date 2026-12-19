# Third-Party Notices

TocoReader bundles and builds upon the following open-source libraries and fonts.
Each third-party component remains licensed under its respective original license.

## Bundled Fonts

| Font | License | Source |
| :--- | :--- | :--- |
| **Noto Sans** (Regular, Bold) | SIL Open Font License 1.1 (OFL-1.1) | Google Fonts |
| **Noto Sans SC** (Regular) | SIL Open Font License 1.1 (OFL-1.1) | Google Fonts |
| **JetBrains Mono** (Regular) | SIL Open Font License 1.1 (OFL-1.1) | JetBrains |
| **Huiwen Mincho** (20241203, WNGNXAN, punctuation fixes by bosswnx) | CC0 1.0 | [Huiwen Mincho Improved](https://github.com/bosswnx/huiwenmincho-improved/releases/tag/20241203) |

## Core Rust Dependencies

| Crate | License | Purpose |
| :--- | :--- | :--- |
| **eframe / egui / epaint** | MIT OR Apache-2.0 | Immediate-mode native desktop UI & GPU rendering |
| **hayro / hayro-interpret / hayro-syntax** | Apache-2.0 OR MIT | Pure-Rust PDF parsing and interpretation |
| **vello_cpu / kurbo / peniko** | Apache-2.0 OR MIT | SIMD 2D vector rasterization & Bezier geometry |
| **memmap2** | MIT OR Apache-2.0 | Zero-copy memory-mapped document & archive I/O |
| **flate2** | MIT OR Apache-2.0 | Deflate/zlib stream & ZIP/EPUB/CBZ decompression |
| **encoding_rs** | MIT OR Apache-2.0 | Legacy CJK & Latin plain-text encoding decoding |
| **regex-lite** | MIT OR Apache-2.0 | In-document regular expression search |
| **png** | MIT OR Apache-2.0 | PNG encoding and decoding |
| **rfd** | MIT | Native OS file open/save dialogs |
| **serde / serde_json** | MIT OR Apache-2.0 | Local settings and annotation serialization |
| **ab_glyph** | Apache-2.0 | Native type rasterization |
| **image** | MIT OR Apache-2.0 | Multi-format image decoding, resampling & local avatars |
| **base64** | MIT OR Apache-2.0 | Embedded user pictures |
| **crc32fast** | MIT OR Apache-2.0 | PNG archive integrity checks |

The paper editor uses the bundled Huiwen Mincho font and the reader's fallback fonts. A system serif typeface may be selected if available. The system typeface is not redistributed.
