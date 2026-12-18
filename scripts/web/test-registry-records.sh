#!/usr/bin/env bash
# scripts/web/test-registry.sh (which the games checkout's page/live.sh
# runs for its registry copy) leaves the home's published records as they
# were (#276): its registry is a scratch folder, so neither gp registry
# reindex nor publish-game.sh writes $GP_HOME/work/published there.
# Everything is made up and written in a temp folder, the home too; no ROM,
# no network.
#   scripts/web/test-registry-records.sh
# GP names the gp to run (default target/debug/gp).
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
real=$(cd "$here/../.." && pwd)
gp="${GP:-$real/target/debug/gp}"
work=$(mktemp -d "${TMPDIR:-/tmp}/test-registry-records.XXXXXX")
trap 'rm -rf "$work"' EXIT
fail() { echo "test-registry-records: $*" >&2; exit 1; }
export GP_HOME="$work/home" GP="$gp"
unset GP_PAGE_ADDRESS

# The home's records before: one of a game test-registry.sh publishes.
records="$GP_HOME/work/published"
mkdir -p "$records"
printf '{"name": "test/made-up", "version": "9.9.9", "registry": "git:/elsewhere"}\n' > "$records/made-up.json"
printf '{"name": "base/hop", "version": "1.0.0", "registry": "git:/elsewhere"}\n' > "$records/hop.json"

# FROM: a folder registry with the page's own made-up game and its lift.
"$gp" registry init "$work/from" --name from --namespace base > /dev/null 2>&1 || fail "gp registry init failed"
pkg="$work/hop-pkg"
mkdir -p "$pkg/play/lift/hop-a"
printf '[package]\nname = "base/hop"\nversion = "1.0.0"\nkind = "game"\ntitle = "Hop"\n' > "$pkg/package.toml"
printf '{"templates": ["hop-a"]}\n' > "$pkg/play/lift/game.json"
for f in model.toml profiles.toml template.toml asset-map.toml; do echo "# made up" > "$pkg/play/lift/hop-a/$f"; done
printf '{"format": 1, "title": "Hop", "player": "nes", "rom": {"kind": "nes", "game": "hop"}}\n' > "$pkg/play/page.json"
"$gp" registry publish "$work/from" "$pkg" --kind game --title Hop > "$work/out" 2>&1 || fail "publishing the made-up game failed: $(cat "$work/out")"
"$gp" registry reindex "$work/from" --keep base/hop@1.0.0 > "$work/out" 2>&1 || fail "the reindex failed: $(cat "$work/out")"

# GAME_DIR: the page's own game's folder, with the pictures to theme.
game="$work/games/hop"
mkdir -p "$game"
cp "$pkg/package.toml" "$game/"
printf '[test_themes]\npictures = [{name = "frame-{n}-0", n = [0, 1], size = [8, 8]}]\n' > "$game/page-check.toml"

before=$(cd "$records" && ls -la . && cat ./*)
"$here/test-registry.sh" "$work/from" "$work/out-reg" "$game" "$work/games" > "$work/out" 2>&1 \
  || fail "test-registry.sh failed: $(cat "$work/out")"
[ -d "$work/out-reg/index/test/made-up" ] || [ -f "$work/out-reg/by-game/test/made-up.toml" ] || grep -q 'test/made-up' "$work/out-reg/catalog.toml" \
  || fail "test-registry.sh didn't list test/made-up: $(cat "$work/out")"
after=$(cd "$records" && ls -la . && cat ./*)
[ "$before" = "$after" ] || fail "the home's published records changed:
before:
$before
after:
$after"
echo "test-registry-records: test-registry.sh listed its made-up games and left the home's published records as they were"
