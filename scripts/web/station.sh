#!/bin/bash
# The scratch game station (crates/gp-exts/scratch/station), whose hook walks
# six bodies out and back on six rows, as the page plays it, its rows laid out
# as six lanes round a centre (GitHub issue 342):
#   scripts/web/station.sh OUT
#
# OUT gets what gp-web-prep writes for it and gp_web.wasm, the module gp
# game build makes with its hook code. The game is made from its
# authored.toml: no ROM. Two made-up themes go into OUT/themes: `upright`,
# whose rules are crates/gp-exts/scratch/station/station.txt, and `turned`,
# turned.txt. crates/gp-web/tests/radial.rs measures both. Their pictures are
# drawn here, from the solids that test works from. OUT/runs/main.frames is
# the game's baseline, played by the page with ?run=main.
# GP names the gp to run (default target/debug/gp).
# Exit codes: 0 made, 2 couldn't.
set -euo pipefail
trap 'exit 2' ERR
if [ $# -ne 1 ]; then
  echo "usage: scripts/web/station.sh OUT" >&2
  exit 2
fi
repo="$(cd "$(dirname "$0")/../.." && pwd)"
gp="${GP:-$repo/target/debug/gp}"
target="${CARGO_TARGET_DIR:-$repo/target}"
home="${GP_HOME:-$HOME/.gameprinter}"
game="$repo/crates/gp-exts/scratch/station"
mkdir -p "$1"
out="$(cd "$1" && pwd)"
"$gp" template build "$game" >/dev/null
(cd "$repo" && cargo build -q --locked -p gp-web --bin gp-web-prep --target-dir "$target")
"$target/debug/gp-web-prep" "$game" "$home/work/assets/station" "$out" >/dev/null
module="$("$gp" game build "$game" --json | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["module"])')"
cp "$module" "$out/gp_web.wasm"
python3 -I - "$out" "$game" <<'PY'
import json, math, os, re, shutil, struct, sys, zlib
out, game = sys.argv[1:]
def png(path, w, h, at):
    raw = b"".join(b"\x00" + b"".join(bytes(at(x, y)) for x in range(w)) for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
SCALE = 4
CLEAR, DARK = (0, 0, 0, 0), (34, 30, 44, 255)
LANES = [(222, 84, 74), (232, 152, 60), (236, 212, 84), (104, 178, 96), (82, 140, 214), (166, 108, 200)]
def ground(k, r, s=0):
    a = math.radians(60 * k)
    return r * math.sin(a) + s * math.cos(a), r * math.cos(a) - s * math.sin(a)
# Each piece's outline on the ground from the centre, how tall it is, and its
# top's colour.
solids = {"hub": ([(14 * math.cos(i * math.pi / 16), 14 * math.sin(i * math.pi / 16)) for i in range(32)], 22, (214, 206, 190))}
for k in range(6):
    solids[f"bar-{k}"] = ([ground(k, r, s) for r, s in ((30, 9), (70, 9), (70, 17), (30, 17))], 10, LANES[k])
    x, y = ground(k, 50, -12)
    solids[f"post-{k}"] = ([(x - 2, y - 2), (x + 2, y - 2), (x + 2, y + 2), (x - 2, y + 2)], 14, (240, 236, 220))
    p, q = ground(k, 88), ground(k + 1, 88)
    n = ((q[1] - p[1]) / 88, (p[0] - q[0]) / 88)
    solids[f"rail-{k}"] = ([(p[0] + n[0], p[1] + n[1]), (q[0] + n[0], q[1] + n[1]), (q[0] - n[0], q[1] - n[1]), (p[0] - n[0], p[1] - n[1])], 8, (150, 196, 214))
def solid(outline, tall, colour, left, top):
    def at(px, py):
        x, y = left + (px + 0.5) / SCALE, top + (py + 0.5) / SCALE
        rows = [a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]) for a, b in zip(outline, outline[1:] + outline[:1]) if (a[0] <= x) != (b[0] <= x)]
        if not rows or not min(rows) - tall <= y < max(rows):
            return CLEAR
        if y < max(rows) - tall:
            return (*colour, 255)
        return DARK if y > max(rows) - 1 else (*(v * 6 // 10 for v in colour), 255)
    return at
def floor(px, py):
    x, y = (px + 0.5) / SCALE - 128, (py + 0.5) / SCALE - 120
    for k in range(6):
        a = math.radians(60 * k)
        r, s = x * math.sin(a) + y * math.cos(a), x * math.cos(a) - y * math.sin(a)
        if 12 <= r < 92 and abs(s) < 7:
            return (*((v * 2 + 190) // 5 if int(r) % 8 else (v + 120) // 3 for v in LANES[k]), 255)
    return (58, 60, 78, 255) if (int(x + 512) // 16 + int(y + 512) // 16) % 2 else (52, 54, 70, 255)
# A walker from the front, two sides and the back: a round body with a face on
# the side it shows, its foot at the middle of the bottom.
def walker(face):
    def at(px, py):
        x, y = (px + 0.5) / SCALE - 6, (py + 0.5) / SCALE
        if y >= 18:
            return DARK if 1 <= abs(x) < 4 else CLEAR
        if y < 8:
            r = math.hypot(x, y - 4.5)
            if r >= 4.5:
                return CLEAR
            if r >= 3.8:
                return DARK
            if face is not None and abs(y - 4.5) < 1 and any(abs(x - face - e) < 0.7 for e in (-1.4, 1.4)):
                return DARK
            return (244, 206, 170, 255) if face is not None and y > 2.5 else (120, 76, 50, 255)
        if abs(x) >= 5:
            return CLEAR
        return DARK if abs(x) >= 4.3 or y >= 17.3 else (246, 244, 238, 255)
    return at
# The lane it is drawn for says which side: straight down, down and to the
# right, up and to the right, straight up.
FACES = {"walk-0": 0, "walk-60": 1.8, "walk-120": 3.4, "walk-180": None}
def bar(px, py):
    x, y = (px + 0.5) / SCALE, (py + 0.5) / SCALE
    return DARK if min(x, 8 - x, y, 40 - y) < 0.7 else (232, 152, 60, 255) if y > 34 else (214, 206, 190, 255)
names = {"upright": "station.txt", "turned": "turned.txt"}
for name, rules in names.items():
    d = f"{out}/themes/{name}"
    os.makedirs(f"{d}/art", exist_ok=True)
    open(f"{d}/look.txt", "w").write(f"gp-look 1\nid {name}\ntitle {name.title()}\nart art.txt\n")
    text = open(f"{game}/{rules}").read()
    open(f"{d}/art.txt", "w").write(text)
    # Where a piece's picture is from the centre: its place, and the piece's
    # own offset from it, as its line has them.
    for piece, w, h, x, y, lane, along in re.findall(r"^#\+ piece - \S+ art/(\S+)\.png (\S+) (\S+) (\S+) (\S+) (\S+) (\S+)", text, re.M):
        if piece in solids:
            fx, fy = (math.floor(v + 0.5) for v in (round(v, 6) for v in ground(int(lane), 12 + int(along))))
            png(f"{d}/art/{piece}.png", int(w) * SCALE, int(h) * SCALE, solid(*solids[piece], fx + int(x), fy + int(y)))
    png(f"{d}/art/floor.png", 256 * SCALE, 240 * SCALE, floor)
    png(f"{d}/art/bar.png", 8 * SCALE, 40 * SCALE, bar)
    for n, face in FACES.items():
        png(f"{d}/art/{n}.png", 12 * SCALE, 20 * SCALE, walker(face))
json.dump({"themes": [{"id": n, "title": n.title()} for n in names]}, open(f"{out}/themes/index.json", "w"))
cfg = json.load(open(f"{out}/preview.json"))
missing = {"frame-0-0.png", "frame-1-0.png"} - set(cfg["pictures"])
if missing:
    sys.exit(f"station: no picture {missing}")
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
"$gp" interp run "$game" --input "$log" --assets "$home/work/assets/station" --module "$module" \
  --frames "$out/runs/main.frames" --hashes "$out/runs/main.hashes" >/dev/null
echo '["main"]' > "$out/runs/index.json"
echo "$out"
