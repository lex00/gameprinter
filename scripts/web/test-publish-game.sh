#!/usr/bin/env bash
# The checks of scripts/web/publish-game.sh against a throwaway registry made
# here, standing in for the page's registry: a git checkout whose origin is
# configured as a made-up GitHub repo (test/made-up-registry) and rewritten,
# for git only, to a bare repo in WORK_DIR. The script runs from a copy of
# the repo's scripts/web with a sources.toml naming that repo's raw address.
# Stubs on PATH stand in for the network: curl reads the bare repo's
# catalog.toml, and gp registry check of the raw address reads a fresh clone
# of it. The live page check is a stub page/live.sh in a made-up games
# checkout that passes or fails as told. Nothing reaches the network and
# nothing is written outside WORK_DIR but $GP_HOME there.
#   scripts/web/test-publish-game.sh [WORK_DIR]
# GP names the gp to run (default target/debug/gp).
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
real=$(cd "$here/../.." && pwd)
real_gp="${GP:-$real/target/debug/gp}"
work=${1:-$(mktemp -d "${TMPDIR:-/tmp}/test-publish-game.XXXXXX")}
mkdir -p "$work"
work=$(mktemp -d "$(cd "$work" && pwd)/run.XXXXXX")
fail() { echo "test-publish-game: $*" >&2; exit 1; }
# gp refuses a home inside a git work tree, and the folder given may be
# under this checkout's target/, so the home is a folder of its own.
home=$(mktemp -d "${TMPDIR:-/tmp}/test-publish-game-home.XXXXXX")
trap 'rm -rf "$home"' EXIT
export GP_HOME="$home" GIT_TERMINAL_PROMPT=0 GP_PUBLISH_WAIT=30
unset GP_GAMES_DIR GP_PAGE_ADDRESS
github=https://github.com/test/made-up-registry.git
raw=https://raw.githubusercontent.com/test/made-up-registry/main

# The repo copy the script runs from, with its own sources.toml.
mkdir -p "$work/repo/scripts/web"
cp "$here/publish-game.sh" "$work/repo/scripts/web/"
printf '[registry]\nname = "made-up"\nurl = "%s"\n' "$raw" > "$work/repo/scripts/web/sources.toml"
script="$work/repo/scripts/web/publish-game.sh"

# The registry: made by gp registry init, committed, pushed to a bare repo.
git init -q --bare -b main "$work/origin.git"
"$real_gp" registry init "$work/registry" --name made-up --namespace test > /dev/null || fail "gp registry init failed"
git -C "$work/registry" init -q -b main
git -C "$work/registry" add -A
git -C "$work/registry" -c user.name=test -c user.email=test@example.invalid commit -qm "A made-up registry"
git -C "$work/registry" remote add origin "$github"
git -C "$work/registry" config url."$work/origin.git".insteadOf "$github"
git -C "$work/registry" config user.name test
git -C "$work/registry" config user.email test@example.invalid
git -C "$work/registry" push -q origin main || fail "couldn't push to the bare repo"
git -C "$work/registry" branch -q --set-upstream-to=origin/main main

# Stubs: curl reads the bare repo; gp checks the raw address on a clone.
mkdir -p "$work/bin"
cat > "$work/bin/curl" <<EOF
#!/bin/bash
for a in "\$@"; do url="\$a"; done
case "\$url" in
  $raw/*) git -C "$work/origin.git" show "main:\${url#$raw/}" ;;
  *) exit 7 ;;
esac
EOF
cat > "$work/bin/gp" <<EOF
#!/bin/bash
echo "\$*" >> "$work/calls"
if [ "\$1 \$2 \$3" = "registry check $raw" ]; then
  rm -rf "$work/served" && git clone -q "$work/origin.git" "$work/served" && exec "$real_gp" registry check "$work/served"
fi
exec "$real_gp" "\$@"
EOF
chmod +x "$work/bin/curl" "$work/bin/gp"
export PATH="$work/bin:$PATH" GP="$work/bin/gp"

# A made-up game with its own pictures and no ROM.
game="$work/rooftop"
mkdir -p "$game" "$work/play"
printf '[package]\nname = "test/rooftop"\nversion = "0.1.0"\nkind = "game"\ntitle = "Rooftop Run"\n' > "$game/package.toml"
printf '{"format": 1, "title": "Rooftop Run", "player": "own", "rom": {"kind": "none", "game": "rooftop"}}\n' > "$work/play/page.json"

# A made-up games checkout whose page/live.sh passes unless told to fail.
mkdir -p "$work/games/page"
cat > "$work/games/page/live.sh" <<EOF
#!/bin/bash
echo "live \$*" >> "$work/calls"
[ ! -e "$work/live-fails" ] || { echo "the made-up live check failed"; exit 1; }
echo "the made-up live check passed"
EOF
chmod +x "$work/games/page/live.sh"
listed() { git -C "$work/origin.git" show main:catalog.toml 2>/dev/null | grep -q "latest = \"$1\""; }

# 1. A --version package.toml doesn't say is refused, nothing published.
bash "$script" "$game" "$work/play" "git:$work/registry" --games "$work/games" --version 0.2.0 > "$work/out" 2>&1
[ $? = 2 ] || fail "a --version package.toml doesn't say wasn't refused: $(cat "$work/out")"
grep -q "package.toml says 0.1.0" "$work/out" || fail "the refusal doesn't name package.toml's version: $(cat "$work/out")"
[ ! -e "$work/calls" ] || fail "gp was called for a refused publish: $(cat "$work/calls")"

# 2. The page's registry as a plain folder is refused: nothing would push it.
bash "$script" "$game" "$work/play" "$work/registry" --games "$work/games" > "$work/out" 2>&1
[ $? = 2 ] || fail "a plain folder checkout of the page's registry wasn't refused: $(cat "$work/out")"
grep -q "Give git:" "$work/out" || fail "the refusal doesn't say to give git:PATH: $(cat "$work/out")"

# 3. The page's registry with no games checkout, or with --no-check, is refused.
bash "$script" "$game" "$work/play" "git:$work/registry" > "$work/out" 2>&1
[ $? = 2 ] || fail "a publish into the page's registry with no games checkout wasn't refused: $(cat "$work/out")"
bash "$script" "$game" "$work/play" "git:$work/registry" --games "$work/games" --no-check > "$work/out" 2>&1
[ $? = 2 ] || fail "--no-check on the page's registry wasn't refused: $(cat "$work/out")"
[ ! -e "$work/calls" ] || fail "gp was called for a refused publish: $(cat "$work/calls")"

# 4. One command: published, listed, pushed, both checks passing, recorded.
bash "$script" "$game" "$work/play" "git:$work/registry" --games "$work/games" --only made-up --version 0.1.0 > "$work/out" 2>&1 \
  || fail "the publish failed: $(cat "$work/out")"
listed 0.1.0 || fail "the bare repo's catalog.toml doesn't list 0.1.0"
grep -q "^registry reindex git:$work/registry --keep test/rooftop@0.1.0" "$work/calls" || fail "no reindex --keep of the version: $(cat "$work/calls")"
grep -q "^registry check $raw" "$work/calls" || fail "no gp registry check of the raw address: $(cat "$work/calls")"
grep -q "^live made-up$" "$work/calls" || fail "page/live.sh wasn't run with --only's sections: $(cat "$work/calls")"
python3 -I - "$GP_HOME/work/published/rooftop.json" <<'PY' || fail "the published record doesn't carry the checks: $(cat "$GP_HOME/work/published/rooftop.json")"
import json, sys
r = json.load(open(sys.argv[1]))
got = {c["check"]: c["result"] for c in r["checks"]}
assert r["version"] == "0.1.0", r
assert got == {"listed at the raw address": "ok", "registry check": "ok", "live page check": "ok"}, got
PY

# 5. A failing live check: exit 1 and the yank line for the version.
version() { printf '[package]\nname = "test/rooftop"\nversion = "%s"\nkind = "game"\ntitle = "Rooftop Run"\n' "$1" > "$game/package.toml"; }
version 0.1.1
touch "$work/live-fails"
bash "$script" "$game" "$work/play" "git:$work/registry" --games "$work/games" > "$work/out" 2>&1
[ $? = 1 ] || fail "a publish whose live check failed didn't exit 1: $(cat "$work/out")"
grep -q "gp registry yank git:$work/registry test/rooftop@0.1.1 --severity security" "$work/out" || fail "no yank line for the version: $(cat "$work/out")"
python3 -I -c 'import json, sys; r = json.load(open(sys.argv[1])); assert r["version"] == "0.1.1" and {c["check"]: c["result"] for c in r["checks"]}["live page check"] == "FAILED", r' "$GP_HOME/work/published/rooftop.json" \
  || fail "the published record doesn't say the live check failed: $(cat "$GP_HOME/work/published/rooftop.json")"

# 6. A scratch registry that isn't the page's: checked on itself, no live check.
"$real_gp" registry init "$work/scratch" --name scratch --namespace test > /dev/null || fail "gp registry init failed"
version 0.1.2
: > "$work/calls"
bash "$script" "$game" "$work/play" "$work/scratch" > "$work/out" 2>&1 || fail "the scratch publish failed: $(cat "$work/out")"
grep -q "^registry check $work/scratch" "$work/calls" || fail "no gp registry check of the scratch registry: $(cat "$work/calls")"
! grep -q "^live" "$work/calls" || fail "page/live.sh ran for a registry that isn't the page's"

echo "test-publish-game: refused a disagreeing version and an unpushed page registry; published, listed and checked in one command; a failed check exits 1 with the yank line"
