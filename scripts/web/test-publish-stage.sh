#!/usr/bin/env bash
# The fact reading and the staging of scripts/web/publish-game.sh, by its
# functions alone: the script is sourced, so nothing is published anywhere
# and no gp runs. Everything is written in a temp folder.
#   scripts/web/test-publish-stage.sh
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/test-publish-stage.XXXXXX")
trap 'rm -rf "$work"' EXIT
fail() { echo "test-publish-stage: $*" >&2; exit 1; }
# shellcheck source=publish-game.sh
source "$here/publish-game.sh" || fail "sourcing publish-game.sh failed"

# 1. Whole facts come back tab-separated, a title with spaces kept.
game="$work/rooftop"
mkdir -p "$game/themes/kit" "$game/themes/dusk" "$game/themes/dusk-src" "$work/play"
printf '[package]\nname = "test/rooftop"\nversion = "0.1.0"\nkind = "game"\ntitle = "Rooftop Run"\n' > "$game/package.toml"
facts=$(package_facts "$game/package.toml") || fail "whole facts were refused"
IFS=$'\t' read -r name version kind title <<< "$facts"
[ "$name|$version|$kind|$title" = "test/rooftop|0.1.0|game|Rooftop Run" ] || fail "facts read as $name|$version|$kind|$title"

# 2. A key missing or empty stops it, naming the key.
for bad in 'name = "test/rooftop"\nversion = "0.1.0"\nkind = "game"\n' \
           'name = "test/rooftop"\nversion = ""\nkind = "game"\ntitle = "Rooftop Run"\n' \
           'name = "test/rooftop"\nversion = "0.1.0"\nkind = "  "\ntitle = "Rooftop Run"\n'; do
  printf "[package]\n$bad" > "$work/bad.toml"
  if out=$(package_facts "$work/bad.toml" 2>&1); then fail "facts with a key missing or empty were read: $out"; fi
  echo "$out" | grep -q "is missing or empty" || fail "the refusal doesn't name the key: $out"
done
printf 'not toml [' > "$work/bad.toml"
package_facts "$work/bad.toml" > /dev/null 2>&1 && fail "a package.toml that doesn't parse was read"

# 3. The script itself stops on an empty fact before any gp runs.
mkdir -p "$work/empty"
printf '[package]\nname = "test/rooftop"\nversion = "0.1.0"\nkind = "game"\ntitle = ""\n' > "$work/empty/package.toml"
printf '#!/bin/sh\necho called >> "%s/gp-calls"\n' "$work" > "$work/gp" && chmod +x "$work/gp"
GP="$work/gp" GP_HOME="$work/home" bash "$here/publish-game.sh" "$work/empty" "$work/play" "$work/nowhere" > "$work/out" 2>&1
[ $? = 2 ] || fail "an empty title wasn't refused: $(cat "$work/out")"
grep -q "title is missing or empty" "$work/out" || fail "the refusal doesn't name the title: $(cat "$work/out")"
[ ! -e "$work/gp-calls" ] || fail "gp ran for a package with an empty fact"

# 4. Two stagings get two folders; each holds the package and play/, with
#    the theme sources and own-package themes left out.
printf '[package]\nname = "test/dusk"\n' > "$game/themes/dusk/package.toml"
echo kit > "$game/themes/kit/kit.toml"
echo how > "$game/themes/dusk-src/prompt.txt"
echo '{}' > "$work/play/page.json"
a=$(stage_package "$game" "$work/play" "$work/target") || fail "the first staging failed"
b=$(stage_package "$game" "$work/play" "$work/target") || fail "the second staging failed"
[ -n "$a" ] && [ -n "$b" ] && [ "$a" != "$b" ] || fail "two stagings shared one folder: $a and $b"
for s in "$a" "$b"; do
  case "$s" in "$work/target/"*) ;; *) fail "staged outside the root: $s" ;; esac
  [ -f "$s/package.toml" ] && [ -f "$s/play/page.json" ] && [ -f "$s/themes/kit/kit.toml" ] || fail "$s lacks the package or play/"
  [ ! -e "$s/themes/dusk" ] && [ ! -e "$s/themes/dusk-src" ] || fail "$s holds a theme that is left out"
done
rm -rf "$a"
[ -f "$b/package.toml" ] || fail "clearing one staging touched the other"

# 5. A staging that fails part way leaves no folder behind.
before=$(find "$work/target" -maxdepth 1 -name 'publish-stage.*' | wc -l)
if stage_package "$game" "$work/no-play" "$work/target" > /dev/null 2>&1; then fail "a staging with no play/ passed"; fi
after=$(find "$work/target" -maxdepth 1 -name 'publish-stage.*' | wc -l)
[ "$before" = "$after" ] || fail "a failed staging left its folder in the root"

echo "test-publish-stage: a failed staging leaves no folder; facts read whole or refused by key, the script stops on an empty fact, and each staging has a folder of its own"
