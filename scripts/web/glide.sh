#!/bin/bash
# The scratch game glide (crates/gp-exts/scratch/glide), whose hook flies a
# camera over a field with the left stick (GitHub issue 326), as the page
# plays it:
#   scripts/web/glide.sh OUT
#
# OUT gets what gp-web-prep writes for it and gp_web.wasm, the module gp
# game build makes with its hook code. The game is made from its
# authored.toml: no ROM. One made-up theme goes into OUT/themes/flight: the
# rules crates/gp-exts/scratch/glide/flight.txt, which
# crates/gp-web/tests/camera.rs measures, and pictures drawn here, a disc on
# the field under each of the three posts. OUT/runs/main.frames is the
# game's baseline, played by the page with ?run=main.
# GP names the gp to run (default target/debug/gp).
# Exit codes: 0 made, 2 couldn't.
set -euo pipefail
trap 'exit 2' ERR
if [ $# -ne 1 ]; then
  echo "usage: scripts/web/glide.sh OUT" >&2
  exit 2
fi
repo="$(cd "$(dirname "$0")/../.." && pwd)"
gp="${GP:-$repo/target/debug/gp}"
target="${CARGO_TARGET_DIR:-$repo/target}"
home="${GP_HOME:-$HOME/.gameprinter}"
game="$repo/crates/gp-exts/scratch/glide"
mkdir -p "$1"
out="$(cd "$1" && pwd)"
"$gp" template build "$game" >/dev/null
(cd "$repo" && cargo build -q --locked -p gp-web --bin gp-web-prep --target-dir "$target")
"$target/debug/gp-web-prep" "$game" "$home/work/assets/glide" "$out" >/dev/null
module="$("$gp" game build "$game" --json | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["module"])')"
cp "$module" "$out/gp_web.wasm"
python3 -I - "$out" "$game" <<'PY'
import json, math, os, shutil, struct, sys, tomllib, zlib
out, game = sys.argv[1:]
def png(path, w, h, at):
    raw = b"".join(b"\x00" + b"".join(bytes(at(x, y)) for x in range(w)) for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
model = tomllib.load(open(f"{game}/model.toml", "rb"))
posts = [(s["x"], s["y"]) for s in model["levels"]["main"]["spawn"] if s["entity"] == "post"]
d = f"{out}/themes/flight"
os.makedirs(f"{d}/art", exist_ok=True)
open(f"{d}/look.txt", "w").write("gp-look 1\nid flight\ntitle Flight\nart art.txt\n")
shutil.copyfile(f"{game}/flight.txt", f"{d}/art.txt")
# The field: a pixel a step, its middle at 0 across and its bottom edge at 0
# along. Fields of colour 64 steps a side with a path round each, and a disc
# where each post stands.
SIDE = 1024
FIELDS = [(66, 150, 74), (92, 166, 74), (150, 160, 84), (74, 134, 92)]
def field(x, y):
    across, along = x - SIDE // 2, SIDE - 1 - y
    for px, py in posts:
        r = math.hypot((across - px + 512) % 1024 - 512 + 0.5, (along - py + 512) % 1024 - 512 + 0.5)
        if r < 14:
            return (*((230, 60, 50) if r < 4 else (244, 236, 214) if r < 11 else (40, 50, 60)), 255)
    if x % 64 < 3 or y % 64 < 3:
        return (206, 190, 140, 255)
    return (*FIELDS[(x // 64 * 7 + y // 64 * 5 + (x // 64) * (y // 64)) % 4], 255)
png(f"{d}/art/field.png", SIDE, SIDE, field)
# Clouds that come round with no seam, on a flat blue.
def clouds(x, y):
    a = 2 * math.pi / 256
    v = math.sin(a * 3 * x + 2 * math.sin(a * 2 * y)) + math.sin(a * 4 * y + 1.5 * math.sin(a * 3 * x)) + 0.5 * math.sin(a * (9 * x + 7 * y))
    t = min(1, max(0, (v - 0.4) / 1.2))
    return (*(round(p + (q - p) * t) for p, q in zip((96, 160, 226), (246, 250, 254))), 255)
png(f"{d}/art/clouds.png", 256, 256, clouds)
def hills(x, y):
    top = 20 - 9 * math.sin(x * math.pi / 128 * 1) - 5 * math.sin(x * math.pi / 128 * 5)
    return (70, 104, 128, 255) if y > top else (0, 0, 0, 0)
png(f"{d}/art/hills.png", 256, 40, hills)
# The posts' sides, each its own colour, with an arrow the way the post faces.
SIDES = {"front": ((224, 70, 60), None), "corner": ((232, 140, 60), 1), "side": ((240, 214, 80), 1), "far-corner": ((110, 180, 90), 1), "back": ((70, 110, 200), None)}
for name, (colour, arrow) in SIDES.items():
    def post(x, y):
        if arrow and 8 <= y < 24 and x >= 48 and abs(y - 16) < (64 + 28 - x) / 5 and x < 88:
            return (30, 30, 40, 255)
        if name == "front" and math.hypot(x - 48, y - 40) < 10:
            return (250, 246, 230, 255)
        if not 32 <= x < 64:
            return (0, 0, 0, 0)
        return (30, 30, 40, 255) if x < 36 or x >= 60 or y < 4 or y >= 188 else (*colour, 255)
    png(f"{d}/art/{name}.png", 96, 192, post)
json.dump({"themes": [{"id": "flight", "title": "Flight"}]}, open(f"{out}/themes/index.json", "w"))
cfg = json.load(open(f"{out}/preview.json"))
missing = {"frame-0-0.png", "frame-1-0.png"} - set(cfg["pictures"])
if missing:
    sys.exit(f"glide: no picture {missing}")
cfg["looks"] = True
json.dump(cfg, open(f"{out}/preview.json", "w"))
PY
mkdir -p "$out/runs"
base="$game/baselines/main.toml"
log="$out/main.input"
python3 -I - "$base" > "$out/main.args" <<'PY'
import sys, tomllib
b = tomllib.load(open(sys.argv[1], "rb"))
print("--frames", b["frames"], *(w for h in b["holds"] for w in ("--hold", h)), sep="\n")
PY
args=()
while read -r a; do args+=("$a"); done < "$out/main.args"
"$gp" input-log generate "${args[@]}" --out "$log" >/dev/null
"$gp" interp run "$game" --input "$log" --assets "$home/work/assets/glide" --module "$module" \
  --frames "$out/runs/main.frames" --hashes "$out/runs/main.hashes" >/dev/null
echo '["main"]' > "$out/runs/index.json"
echo "$out"
