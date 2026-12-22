#!/bin/bash
# The scratch game aim (crates/gp-exts/scratch/aim), played with a stick
# and a pointer and no buttons, as the page plays it, for the page check's
# pointer section (check-page.mjs; docs/web.md, "Checks"):
#   scripts/web/aim.sh OUT
#
# OUT gets what gp-web-prep writes for it and gp_web.wasm, the module gp
# game build makes with its hook code, which the page check serves in the
# place of the page's own. The game is made from its authored.toml: no ROM.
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
