"""Import the reader's icon roles (Outline + Solid rest & motion) from the built Toco v7 site.

Supports Playwright when installed, and automatically falls back to zero-dependency
Node.js + local Chrome CDP (`tools/cdp_eval.mjs`) when Playwright is unavailable.
The Windows app embeds the compiled vector commands and has no web runtime.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
LATEST_P0_LIBRARY = ROOT.parent / "TocoReader-UI-Preview/work/v7-p0-6a933262/toco"
FALLBACK_LIBRARY = ROOT.parent / "TocoReader-UI-Preview/work/toco-v7"
DEFAULT_LIBRARY = LATEST_P0_LIBRARY if (LATEST_P0_LIBRARY / "dist/图标库.html").exists() else FALLBACK_LIBRARY


def role_map(root: Path, library: Path) -> dict[str, str]:
    ui = (root / "src/icons.rs").read_text("utf8").split("icon_set! {", 1)[1].split("}", 1)[0]
    roles = {k: k for k in re.findall(r"\w+", ui) if k != "BrandMark"}
    catalog = (root / "src/category_catalog.rs").read_text("utf8")
    catalog = catalog.split("pub const ICONS:", 1)[1].split("const LEGACY_ICONS:", 1)[0]
    aliases = json.loads((library / "data/baseline_meta.json").read_text("utf8"))["legacyAliases"]
    for key in re.findall(r'key:\s*"([^"]+)"', catalog):
        roles["category/" + key] = aliases.get(key, key)
    if not roles or len(set(roles.values())) != len(roles):
        raise ValueError("Missing roles or ambiguous aliases")
    return roles


def evaluate_in_chrome(site: Path, chrome: str, script_path: Path, keys: list[str]) -> list[dict]:
    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        sync_playwright = None

    if sync_playwright is not None:
        script = script_path.read_text("utf8")
        out: list[dict] = []
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True, executable_path=chrome)
            page = browser.new_page()
            page.goto(site.as_uri(), timeout=60000)
            for i in range(0, len(keys), 12):
                out.extend(page.evaluate(script, keys[i : i + 12]))
            browser.close()
        return out

    # Zero-dependency fallback: Node 24 native WebSocket + headless Chrome CDP
    cdp_runner = Path(__file__).with_name("cdp_eval.mjs")
    with tempfile.TemporaryDirectory(prefix="toco-sync-") as tmp:
        keys_file = Path(tmp) / "keys.json"
        out_file = Path(tmp) / "out.json"
        keys_file.write_text(json.dumps(keys), encoding="utf-8")
        subprocess.run(
            ["node", str(cdp_runner), chrome, site.as_uri(), str(script_path), str(keys_file), str(out_file)],
            check=True,
        )
        return json.loads(out_file.read_text("utf-8"))


def build(root: Path, library: Path, chrome: str) -> dict[Path, bytes]:
    roles = role_map(root, library)
    site = library / "dist/图标库.html"
    gate = json.loads((library / "dist/gate_report.json").read_text("utf8"))
    if not gate["ok"] or gate["errors"]:
        raise ValueError("The v7 library did not pass its quality gate")
    source = hashlib.sha256(site.read_bytes()).digest()
    script_path = Path(__file__).with_name("compile_icons.js")

    items = list(roles.items())
    results = evaluate_in_chrome(site, chrome, script_path, [key for _, key in items])

    # A small index is read at startup. Curves are decompressed only on first use.
    bundle = bytearray(b"TOCO7\0")
    outputs: dict[Path, bytes] = {}
    samples = 0
    solid_rest_count = 0
    solid_motion_count = 0

    for (role, key), result in zip(items, results, strict=True):
        scene = result["scene"]
        if not scene["idle"] or not all(scene["frames"]) or not scene["ms"]:
            raise ValueError("Incomplete icon " + key)
        if not scene.get("solid_idle"):
            raise ValueError("Missing solid_idle for " + key)
        solid_rest_count += 1
        if scene.get("solid_frames"):
            solid_motion_count += 1
        samples += len(scene["frames"]) + len(scene.get("solid_frames", []))
        raw = json.dumps(scene, allow_nan=False, separators=(",", ":")).encode()
        data = zlib.compress(raw, 9)
        name = role.encode("ascii")
        bundle.extend(struct.pack("<HI", len(name), len(data)) + name + data)
        if not role.startswith("category/"):
            svg = result["source"].strip().replace("\r\n", "\n") + "\n"
            outputs[Path("assets/icons") / (role + ".svg")] = svg.encode()

    if source != hashlib.sha256(site.read_bytes()).digest():
        raise RuntimeError("Library changed while importing")
    outputs[Path("assets/toco-v7.bin")] = bytes(bundle)
    print(
        f"{len(roles)} roles (solid_rest={solid_rest_count}, solid_motion={solid_motion_count}), "
        f"{samples} samples, {len(bundle):,} compressed bytes, site {source.hex()}"
    )
    return outputs


def main() -> None:
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--library", type=Path, default=DEFAULT_LIBRARY)
    cli.add_argument("--project", type=Path, default=ROOT)
    cli.add_argument("--out", type=Path)
    cli.add_argument("--check", action="store_true")
    cli.add_argument(
        "--chrome",
        default=os.environ.get("CHROME_PATH")
        or (r"C:\Program Files\Google\Chrome\Application\chrome.exe" if os.name == "nt" else None),
    )
    args = cli.parse_args()
    outputs = build(args.project, args.library.resolve(), args.chrome)
    target = args.out or args.project
    changed = []
    for name, buf in outputs.items():
        path = target / name
        if path.exists() and path.read_bytes() == buf:
            continue
        changed.append(name)
        if not args.check:
            path.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
                tmp.write(buf)
            os.replace(tmp.name, path)
    print(f"{len(changed)} changed assets")
    if args.check and changed:
        raise SystemExit("Run sync_v7_icons.py to update the icon assets")


if __name__ == "__main__":
    main()
