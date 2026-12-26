#!/bin/bash
# The module PLAY uses while a game is tuned (`gp game build --tuning`,
# docs/originals.md, "Tuning it by playing"), checked on a scratch game with
# hook code (`just scratch`):
#   scripts/check-tuning.sh GP GAME_DIR [LIMIT_S]
#
# 1. The same game: each of GAME_DIR's baselines gives its digest through
#    the tuning module, as it does through the module that is published.
# 2. Quick: with a first build done, one changed line of hook code is a new
#    tuning module within LIMIT_S seconds (default 10, the limit the docs
#    state) of the build's own processor time. The published module takes
#    about 25, so a tuning build that fell back to its way fails here. Not
#    the clock's time: under just check's other lanes the same build took
#    20 s by the clock and failed the check with nothing wrong.
#
# Exit codes: 0 both hold, 1 one doesn't, 2 couldn't run.
set -euo pipefail
trap 'exit 2' ERR
if [ $# -lt 2 ]; then
  echo "usage: scripts/check-tuning.sh GP GAME_DIR [LIMIT_S]" >&2
  exit 2
fi
gp="$1" dir="$2" limit="${3:-10}"
export GP_NO_HINTS=1
field() { python3 -I -c 'import json, sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"; }
# Runs a command and prints the processor seconds it and its children used.
spent() {
  python3 -I -c 'import resource, subprocess, sys
subprocess.run(sys.argv[1:], stdout=subprocess.DEVNULL, check=True)
u = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"{u.ru_utime + u.ru_stime:.1f}")' "$@"
}

tuning="$("$gp" --json game build "$dir" --tuning | field module)"
release="$("$gp" --json game build "$dir" | field module)"
if [ "$tuning" = "$release" ] || cmp -s "$tuning" "$release"; then
  echo "check-tuning: --tuning gave the published module ($release)" >&2
  exit 1
fi
for module in "$release" "$tuning"; do
  if ! "$gp" interp baselines "$dir" --module "$module"; then
    echo "check-tuning: $dir's baselines differ through $module" >&2
    exit 1
  fi
done

# A copy with one more line of hook code, new on every run so that no kept
# module answers. One folder, written over by each run.
copy="${GP_HOME:-$HOME/.gameprinter}/work/check-tuning/$(basename "$dir")"
mkdir -p "$copy"
cp -R "$dir/." "$copy/"
lib="$(find "$copy/ext/src" -name lib.rs)"
printf '\n/// Changed at %s.\npub const CHANGED: u64 = %s;\n' "$(date +%s)" "$(date +%s)$RANDOM" >> "$lib"
took="$(spent "$gp" --json game build "$copy" --tuning)"
if python3 -I -c 'import sys; sys.exit(float(sys.argv[1]) <= float(sys.argv[2]))' "$took" "$limit"; then
  echo "check-tuning: a changed line of hook code took $took s of processor time to build; the limit is $limit s" >&2
  exit 1
fi
echo "check-tuning: same digests as the published module; a changed line of hook code built in $took s of processor time"
