#!/bin/bash
# The scratch game words (crates/gp-exts/scratch/words), played with four
# lane buttons the page draws on a touch screen (its model's
# `[input.touch]`), as the page plays it, for the page check's touch
# section (check-page.mjs; docs/web.md, "Phones"):
#   scripts/web/words.sh OUT [GAME]
#
# OUT gets what gp-web-prep writes for it and gp_web.wasm, the module gp
# game build makes with its hook code, which the page check serves in the
# place of the page's own. The game is made from its authored.toml: no ROM.
# GP names the gp to run (default target/debug/gp).
# Exit codes: 0 made, 2 couldn't.
set -euo pipefail
trap 'exit 2' ERR
if [ $# -lt 1 ] || [ $# -gt 2 ]; then
  echo "usage: scripts/web/words.sh OUT [GAME]" >&2
  exit 2
fi
repo="$(cd "$(dirname "$0")/../.." && pwd)"
gp="${GP:-$repo/target/debug/gp}"
target="${CARGO_TARGET_DIR:-$repo/target}"
home="${GP_HOME:-$HOME/.gameprinter}"
# GAME is another scratch game of crates/gp-exts/scratch: routine, which
# has the same four lanes and row of buttons, and a song.
name="${2:-words}"
game="$repo/crates/gp-exts/scratch/$name"
mkdir -p "$1"
out="$(cd "$1" && pwd)"
"$gp" template build "$game" >/dev/null
(cd "$repo" && cargo build -q --locked -p gp-web --bin gp-web-prep --target-dir "$target")
"$target/debug/gp-web-prep" "$game" "$home/work/assets/$name" "$out" >/dev/null
module="$("$gp" game build "$game" --json | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["module"])')"
cp "$module" "$out/gp_web.wasm"
echo "$out"
