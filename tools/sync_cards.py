"""Vendor the native Rust renderer and the offline paper pack. Only needed on asset updates."""
from pathlib import Path
import hashlib
import json
import shutil
import struct
import sys
import zlib

ROOT = Path(__file__).resolve().parents[1]
cards = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT.parent / "TocoReader-Cards"
pack = cards / "pack"
vendor = ROOT / "vendor/card-pack"
out = ROOT / "assets/card-studio"
out.mkdir(parents=True, exist_ok=True)
(vendor / "src").mkdir(parents=True, exist_ok=True)
for src in [cards / "native/Cargo.toml", *(cards / "native/src").glob("*.rs")]:
    target = vendor / src.relative_to(cards / "native")
    if not target.exists() or src.read_bytes() != target.read_bytes():
        shutil.copyfile(src, target)
files = []
data = bytearray()
for src in sorted(pack.rglob("*")):
    if not src.is_file() or src.suffix not in {".json", ".ttf", ".png"}:
        continue
    blob = src.read_bytes()
    if src.suffix == ".ttf":
        blob = zlib.compress(blob, 7)
    files.append((src.relative_to(pack).as_posix(), len(blob)))
    data.extend(blob)
header = json.dumps(files, separators=(",", ":")).encode()
blob = struct.pack("<I", len(header)) + header + data
target = out / "pack.bin"
if not target.exists() or target.read_bytes() != blob:
    target.write_bytes(blob)
shutil.copyfile(pack / "fonts/LICENSE-Huiwen.txt", out / "LICENSE-Huiwen.txt")
version = json.loads((pack / "manifest.json").read_text(encoding="utf-8"))["version"]
meta = {"version": version, "entries": len(files), "sha256": hashlib.sha256(blob).hexdigest()}
(out / "version.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
print(meta)
