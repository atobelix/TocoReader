#!/usr/bin/env python3
"""
Sync TocoReader v5 rounded icons (88 UI SVGs + 80 Category SVGs) into the Rust repository.

- Preserves the 50 original uncovered UI SVGs in `assets/icons/`.
- Updates 78 existing UI SVGs and adds the 10 new v5 UI SVGs (`AnnotationsActive`, `BookmarkActive`,
  `Filter`, `FilterActive`, `LibraryActive`, `NoteWallActive`, `RecentActive`, `SortCount`,
  `SortName`, `SortRecent`).
- Updates all 80 category icons in `src/category_catalog.rs` while keeping every key, bilingual label,
  search keyword, group, and LEGACY_ICONS untouched. Converts `<circle>` to standard SVG arc `d`
  so `BezPath::from_svg` renders 100% natively without extra primitives.
"""

from pathlib import Path
import re
import shutil
import sys

V5_ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("design/v5")
REPO_ROOT = Path(__file__).resolve().parent.parent
ASSETS_ICONS = REPO_ROOT / "assets" / "icons"
CAT_CATALOG = REPO_ROOT / "src" / "category_catalog.rs"


def svg_to_combined_path_d(svg_text: str) -> str:
    """Convert a 24x24 category SVG (containing <path> and optional <circle>) to a single SVG path `d`."""
    parts = []
    # Walk tags in document order so layering matches SVG exactly
    for m in re.finditer(r"<(path|circle)\b([^>]*)>", svg_text):
        tag, attrs = m.group(1), m.group(2)
        if tag == "path":
            dm = re.search(r'\bd="([^"]+)"', attrs)
            if dm:
                parts.append(dm.group(1).strip())
        elif tag == "circle":
            cx = float(re.search(r'\bcx="([^"]+)"', attrs).group(1))
            cy = float(re.search(r'\bcy="([^"]+)"', attrs).group(1))
            r = float(re.search(r'\br="([^"]+)"', attrs).group(1))
            x0 = cx - r
            parts.append(f"M{x0:g} {cy:g}a{r:g} {r:g} 0 1 0 {2*r:g} 0a{r:g} {r:g} 0 1 0 {-2*r:g} 0Z")
    return "".join(parts)


def sync_ui_icons() -> tuple[int, int]:
    ui_dir = V5_ROOT / "SVG" / "界面"
    updated, added = 0, 0
    for src in sorted(ui_dir.glob("*.svg")):
        dst = ASSETS_ICONS / src.name
        if dst.exists():
            updated += 1
        else:
            added += 1
        shutil.copy2(src, dst)
    return updated, added


def sync_category_icons() -> int:
    cat_dir = V5_ROOT / "SVG" / "分类"
    cat_paths = {}
    for src in sorted(cat_dir.glob("*.svg")):
        cat_paths[src.stem] = svg_to_combined_path_d(src.read_text(encoding="utf-8"))

    text = CAT_CATALOG.read_text(encoding="utf-8")
    replaced = 0

    def repl(m: re.Match) -> str:
        nonlocal replaced
        prefix, key, mid, old_d, suffix = m.group(1), m.group(2), m.group(3), m.group(4), m.group(5)
        if key in cat_paths:
            replaced += 1
            return f'{prefix}{key}{mid}{cat_paths[key]}{suffix}'
        return m.group(0)

    # Match CatIconDef entries inside `pub const ICONS` (stops before LEGACY_ICONS)
    split_marker = "const LEGACY_ICONS:"
    head, tail = text.split(split_marker, 1)
    pattern = re.compile(r'(CatIconDef\s*\{\s*key:\s*")([^"]+)(".*?path_d:\s*")([^"]+)(")', re.DOTALL)
    new_head = pattern.sub(repl, head)
    CAT_CATALOG.write_text(new_head + split_marker + tail, encoding="utf-8")
    return replaced


if __name__ == "__main__":
    u, a = sync_ui_icons()
    c = sync_category_icons()
    print(f"Synced v5 UI icons: {u} updated, {a} added (total in v5: {u + a})")
    print(f"Synced v5 Category icons in category_catalog.rs: {c} updated")
