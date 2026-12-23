#!/bin/bash
# The scratch game aim (crates/gp-exts/scratch/aim), played with a stick
# and a pointer and no buttons, as the page plays it, for the page check's
# pointer section (check-page.mjs; docs/web.md, "Checks"):
#   scripts/web/aim.sh OUT
#
# OUT gets what gp-web-prep writes for it and gp_web.wasm, the module gp
# game build makes with its hook code, which the page check serves in the
# place of the page's own. The game is made from its authored.toml: no ROM.
# Two made-up themes go into OUT/themes/, each the ball in one colour under
# a view that places what it draws: `tilt` an oblique one of three lanes of
# ground, `hall` a camera over two lanes (GitHub issue 330).
# GP names the gp to run (default target/debug/gp).
# Exit codes: 0 made, 2 couldn't.
set -euo pipefail
trap 'exit 2' ERR
if [ $# -ne 1 ]; then
  echo "usage: scripts/web/aim.sh OUT" >&2
  exit 2
fi
repo="$(cd "$(dirname "$0")/../.." && pwd)"
gp="${GP:-$repo/target/debug/gp}"
target="${CARGO_TARGET_DIR:-$repo/target}"
home="${GP_HOME:-$HOME/.gameprinter}"
game="$repo/crates/gp-exts/scratch/aim"
mkdir -p "$1"
out="$(cd "$1" && pwd)"
"$gp" template build "$game" >/dev/null
(cd "$repo" && cargo build -q --locked -p gp-web --bin gp-web-prep --target-dir "$target")
"$target/debug/gp-web-prep" "$game" "$home/work/assets/aim" "$out" >/dev/null
module="$("$gp" game build "$game" --json | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["module"])')"
cp "$module" "$out/gp_web.wasm"
python3 -I - "$out" <<'PY'
import json, os, struct, sys, zlib
out = sys.argv[1]
def png(path, w, h, rgba):
    raw = b"".join(b"\x00" + bytes(rgba) * w for _ in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
cfg = json.load(open(f"{out}/preview.json"))
ball = "frame-0-0.png"
if ball not in cfg["pictures"]:
    sys.exit(f"aim: the ball's picture is not {ball}")
views = {
    "tilt": ("#+ view oblique 20 170 1024 0 12288 -40960 0 -1024 more 2 1 0\n"
             f"#+ place {ball} band:y:0:64:2,1,0 x 0\n"),
    "hall": ("#+ view perspective 128 80 100 60 -60 less\n"
             "#+ track 0 -80\n#+ track 1 40\n"
             f"#+ place {ball} band:y:0:120:0,1 x 0\n"),
}
index = {"themes": []}
for id_, view in views.items():
    d = f"{out}/themes/{id_}"
    os.makedirs(f"{d}/art", exist_ok=True)
    open(f"{d}/look.txt", "w").write(f"gp-look 1\nid {id_}\ntitle {id_.title()}\nart art.txt\n")
    open(f"{d}/art.txt", "w").write(f"gp-art 1\nscale 2\nlimit off\npic {ball} art/ball.png 16 16 0 0\n{view}")
    png(f"{d}/art/ball.png", 32, 32, [200, 40, 160, 255])
    index["themes"].append({"id": id_, "title": id_.title()})
json.dump(index, open(f"{out}/themes/index.json", "w"))
cfg["looks"] = True
json.dump(cfg, open(f"{out}/preview.json", "w"))
PY
# Its baseline's input and the state after each frame of it as gp plays it,
# which `just scratch` holds to the native build's digest.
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
"$gp" interp run "$game" --input "$log" --assets "$home/work/assets/aim" --module "$module" \
  --frames "$out/runs/main.frames" --hashes "$out/runs/main.hashes" >/dev/null
echo '["main"]' > "$out/runs/index.json"
echo "$out"
