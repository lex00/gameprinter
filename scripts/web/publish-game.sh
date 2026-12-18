#!/bin/bash
# Publishes a game with its built play files, lists it, and checks what it
# published.
#   scripts/web/publish-game.sh GAME_DIR PLAY_DIR TARGET [KEY] [OPTIONS]
#
# With no KEY the version is published with no signature. OPTIONS:
#   --name NAME       the name you mean to publish; refused when package.toml
#                     says another. The name always comes from package.toml.
#   --version V       the same for the version (2026-12-05: a game was
#                     published as 0.2.5 with a package.toml saying 0.2.4).
#   --list-key FILE   the registry's signing key, for the reindex of a
#                     registry whose list files are signed.
#   --page ADDRESS    the page that plays from this registry, for the
#                     published record's link (default $GP_PAGE_ADDRESS).
#   --games DIR       the games checkout whose page/live.sh runs the live page
#                     check (default $GP_GAMES_DIR). Needed for a publish into
#                     the page's registry.
#   --only REGEX      the live page check's sections (page/live.sh ONLY).
#                     Default: arcade for an arcade game (play/page.json's
#                     player), else every section (about nine minutes).
#   --no-check        publish and list only: for a scratch registry the page
#                     check makes for itself. Refused for the page's registry.
#
# gp is the published one, $GP_HOME/bin/gp, unless GP names another.
#
# The package is the game's folder, roms.toml with it (the ROMs a player
# needs, by hash: no ROM bytes), plus PLAY_DIR as play/. A folder
# themes/NAME-src, how a theme was made (its scripts, prompts and the
# images they cut from), is left out, and so is a theme published as a
# package of its own (themes/NAME holding a package.toml): the page takes a game's themes only
# from their own packages on the registry's list for the game and reads
# only the game package's play/, so a copy in the game's package was a
# second, older download nothing used. themes/kit and a game of its own's
# looks (built into play/themes/ before this) stay.
#
# After the publish it lists the version (gp registry reindex TARGET --keep
# NAME@VERSION), then checks it. The page's registry is sources.toml's
# [registry] url, the raw address of a GitHub repo: a TARGET git:PATH whose
# origin is that repo is it. A publish there changes what the live public
# page serves with no deploy, so the script waits until the raw address
# lists the new version, then runs gp registry check on that address (the
# registry as a visitor's browser reads it: CORS, every file by its hash,
# the game's list) and the live page check, page/live.sh ONLY from the
# games checkout (check-page.mjs --live on the live page's own address, the
# game installed by its name and played). Any other TARGET gets gp registry
# check on itself and no live check. A plain folder that is a checkout of
# the page's registry is refused: nothing would push it, so the checks would
# read the version before.
#
# The checks and their results go in the game's published record,
# $GP_HOME/work/published/GAME.json (which the reindex writes), under
# "checks". A plain folder TARGET is a scratch registry: neither the
# reindex nor this script writes a record for it, so the home's records
# stay as they were. When a check fails the last lines name the gp
# registry yank command that withdraws the version.
#
# Exit codes: 0 published and every check passed; 1 published and a check
# failed (the yank line is printed); 2 nothing published, or the publish or
# the reindex failed.
#
# Sourced, it defines package_facts and stage_package and runs nothing
# (scripts/web/test-publish-stage.sh tests them that way).

# package_facts PACKAGE_TOML: name, version, kind and title, one line,
# tab-separated. Fails, naming the key, when one is missing or empty.
package_facts() {
  python3 -I - "$1" <<'PY'
import sys, tomllib
try:
    p = tomllib.load(open(sys.argv[1], "rb")).get("package", {})
except (OSError, ValueError) as e:
    sys.exit(f"{sys.argv[1]}: {e}")
facts = []
for k in ("name", "version", "kind", "title"):
    v = p.get(k)
    if not isinstance(v, str) or not v.strip() or any(c in v for c in "\t\n\r"):
        sys.exit(f"{sys.argv[1]}: [package] {k} is missing or empty")
    facts.append(v)
print("\t".join(facts))
PY
}

# stage_package GAME_DIR PLAY_DIR ROOT: the package staged in a new folder
# of its own under ROOT, whose path it prints. Two publishes at once never
# share one. A staging that fails takes its folder away: the caller has no
# path to remove then.
stage_package() {
  local game="$1" play="$2" root="$3" stage t
  local own=()
  mkdir -p "$root" || return 1
  stage="$(mktemp -d "$root/publish-stage.XXXXXX")" || return 1
  for t in "$game"/themes/*/package.toml; do
    [ -f "$t" ] && own+=(--exclude "/themes/$(basename "$(dirname "$t")")")
  done
  if ! rsync -a --exclude target --exclude .DS_Store --exclude "/themes/*-src" ${own[@]+"${own[@]}"} "$game/" "$stage/" \
    || ! rsync -a "$play/" "$stage/play/"; then
    rm -rf "$stage"
    return 1
  fi
  echo "$stage"
}

if [ "${BASH_SOURCE[0]}" != "$0" ]; then
  return 0
fi
set -euo pipefail
trap 'exit 2' ERR
usage() { echo "usage: scripts/web/publish-game.sh GAME_DIR PLAY_DIR TARGET [KEY] [--name NAME] [--version V] [--list-key FILE] [--page ADDRESS] [--games DIR] [--only REGEX] [--no-check]" >&2; exit 2; }
say() { echo "publish-game: $*"; }
refuse() { echo "publish-game: $*" >&2; exit 2; }
real="$(cd "$(dirname "$0")/../.." && pwd)"
home="${GP_HOME:-$HOME/.gameprinter}"
gp="${GP:-$home/bin/gp}"
args=()
want_name="" want_version="" list_key="" page="" games="${GP_GAMES_DIR:-}" only="" only_given=0 check=1
while [ $# -gt 0 ]; do
  case "$1" in
    --name) [ $# -ge 2 ] || usage; want_name="$2"; shift 2 ;;
    --version) [ $# -ge 2 ] || usage; want_version="$2"; shift 2 ;;
    --list-key) [ $# -ge 2 ] || usage; list_key="$2"; shift 2 ;;
    --page) [ $# -ge 2 ] || usage; page="$2"; shift 2 ;;
    --games) [ $# -ge 2 ] || usage; games="$2"; shift 2 ;;
    --only) [ $# -ge 2 ] || usage; only="$2"; only_given=1; shift 2 ;;
    --no-check) check=0; shift ;;
    --*) usage ;;
    *) args+=("$1"); shift ;;
  esac
done
[ ${#args[@]} -ge 3 ] && [ ${#args[@]} -le 4 ] || usage
[ -x "$gp" ] || command -v "$gp" >/dev/null 2>&1 || refuse "no gp at $gp: install the published one (gp self publish) or give GP"
game="$(cd "${args[0]}" && pwd)"; play="$(cd "${args[1]}" && pwd)"; target="${args[2]}"; key="${args[3]:-}"
[ -f "$game/package.toml" ] || refuse "$game has no package.toml"

# Name, version, kind and title come from package.toml alone.
facts="$(package_facts "$game/package.toml")" || refuse "nothing published: package.toml's facts are incomplete"
IFS=$'\t' read -r name version kind title <<< "$facts"
[ -n "$name" ] && [ -n "$version" ] && [ -n "$kind" ] && [ -n "$title" ] || refuse "nothing published: $game/package.toml lacks a name, version, kind or title"
[ -z "$want_name" ] || [ "$want_name" = "$name" ] || refuse "--name $want_name, but $game/package.toml names $name: the name comes from package.toml; change it there or drop --name"
[ -z "$want_version" ] || [ "$want_version" = "$version" ] || refuse "--version $want_version, but $game/package.toml says $version: the version comes from package.toml; change it there or drop --version"

# Is TARGET the page's registry?
address="$(python3 -I -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["registry"]["url"])' "$real/scripts/web/sources.toml")"
page_repo=""
case "$address" in
  https://raw.githubusercontent.com/*/*/*)
    rest="${address#https://raw.githubusercontent.com/}"
    page_repo="$(echo "$rest" | cut -d/ -f1-2)" ;;
esac
origin_repo() {
  # The OWNER/REPO a folder's origin names on GitHub, as configured (not
  # rewritten by url.*.insteadOf), or nothing.
  local u
  u="$(git -C "$1" config --get remote.origin.url 2>/dev/null)" || return 0
  u="${u%.git}"
  case "$u" in
    https://github.com/*) echo "${u#https://github.com/}" ;;
    git@github.com:*) echo "${u#git@github.com:}" ;;
    ssh://git@github.com/*) echo "${u#ssh://git@github.com/}" ;;
  esac
}
is_page=0
folder=""
case "$target" in
  git:*) folder="${target#git:}" ;;
  s3://*|https://*) ;;
  *) folder="$target" ;;
esac
if [ -n "$page_repo" ] && [ -n "$folder" ] && [ -d "$folder" ] && [ "$(origin_repo "$folder")" = "$page_repo" ]; then
  case "$target" in
    git:*) is_page=1 ;;
    *) refuse "$target is a checkout of $page_repo, the page's registry, given as a plain folder: nothing would push the publish, so the checks would read the version before. Give git:$target" ;;
  esac
fi
if [ "$is_page" = 1 ]; then
  [ "$check" = 1 ] || refuse "--no-check is for a scratch registry; $target is the page's registry ($address), and a publish there is checked"
  [ -n "$games" ] && [ -x "$games/page/live.sh" ] || refuse "the live page check is the games checkout's page/live.sh: give --games DIR (or GP_GAMES_DIR) with it${games:+ ($games has none)}"
  games="$(cd "$games" && pwd)"
  if [ "$only_given" = 0 ]; then
    player="$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1])).get("player", ""))' "$play/page.json" 2>/dev/null || true)"
    [ "$player" = arcade ] && only=arcade
  fi
fi

# The package, staged in a folder of this run's own.
stage=""
trap '[ -z "$stage" ] || rm -rf "$stage"' EXIT
stage="$(stage_package "$game" "$play" "$real/target")"
"$gp" registry publish "$target" "$stage" --name "$name" --version "$version" --kind "$kind" --title "$title" ${key:+--key "$key"}
rm -rf "$stage"
"$gp" registry reindex "$target" --keep "$name@$version" ${list_key:+--key "$list_key"} ${page:+--page "$page"}
say "published and listed $name $version in $target"
if [ "$check" = 0 ]; then
  say "no checks run (--no-check: a scratch registry)"
  exit 0
fi

# The checks after the publish. Each adds a line to $checks: NAME<TAB>ok or
# FAILED or skipped<TAB>COMMAND<TAB>WHY.
trap - ERR
set +e
checks="$(mktemp "${TMPDIR:-/tmp}/publish-checks.XXXXXX")"
logs="$(mktemp -d "${TMPDIR:-/tmp}/publish-logs.XXXXXX")"
failed=0
record() { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >> "$checks"; }
run_check() {
  # run_check NAME LOG COMMAND...: runs it, shows its output, records it.
  local what="$1" log="$2"
  shift 2
  say "$what: $*"
  "$@" > "$log" 2>&1
  local status=$?
  cat "$log"
  if [ "$status" = 0 ]; then
    record "$what" ok "$*" ""
  else
    record "$what" FAILED "$*" "exit $status; $(tail -3 "$log" | tr '\t\n' '  ')"
    failed=1
  fi
}
if [ "$is_page" = 1 ]; then
  # The raw address is cached for a few minutes: wait until its catalog
  # lists the version, so the checks read what was just published.
  waited=0 listed=0
  while [ "$waited" -le "${GP_PUBLISH_WAIT:-600}" ]; do
    if curl -fsSL --max-time 30 "$address/catalog.toml" 2>/dev/null | python3 -I -c '
import sys, tomllib
cat = tomllib.loads(sys.stdin.read())
sys.exit(0 if any(p.get("name") == sys.argv[1] and p.get("latest") == sys.argv[2] for p in cat.get("package", [])) else 1)
' "$name" "$version"; then
      listed=1
      break
    fi
    sleep 15
    waited=$((waited + 15))
  done
  if [ "$listed" = 1 ]; then
    record "listed at the raw address" ok "curl $address/catalog.toml" "after ${waited}s"
    run_check "registry check" "$logs/registry-check.log" "$gp" registry check "$address"
    run_check "live page check" "$logs/live.log" env GP="$gp" bash -c 'cd "$1" && shift && exec page/live.sh "$@"' live "$games" ${only:+"$only"}
  else
    record "listed at the raw address" FAILED "curl $address/catalog.toml" "its catalog.toml didn't list $name $version after ${GP_PUBLISH_WAIT:-600}s"
    record "registry check" skipped "$gp registry check $address" "the raw address doesn't list the version yet"
    record "live page check" skipped "page/live.sh${only:+ $only}" "the raw address doesn't list the version yet"
    failed=1
  fi
else
  case "$target" in
    git:*) check_at="${target#git:}" ;;
    *) check_at="$target" ;;
  esac
  run_check "registry check" "$logs/registry-check.log" "$gp" registry check "$check_at"
  record "live page check" skipped "" "$target isn't the page's registry ($address)"
fi

# The published record carries the checks and their results; a scratch
# registry (a plain folder) has none.
game_id="${name##*/}"
published="$home/work/published/$game_id.json"
case "$target" in
  git:*|s3://*|https://*) ;;
  *) published="$logs/checks.json"; say "no published record: $target is a folder on this computer, a scratch registry" ;;
esac
mkdir -p "$(dirname "$published")"
python3 -I - "$published" "$checks" "$name" "$version" "$target" <<'PY'
import datetime, json, os, sys
path, checks, name, version, target = sys.argv[1:]
rec = {}
if os.path.exists(path):
    try:
        rec = json.load(open(path))
    except ValueError:
        rec = {}
if rec.get("name") != name or rec.get("version") != version:
    rec = {"name": name, "version": version, "registry": target, "link": rec.get("link") if rec.get("name") == name else None}
now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
rec["checks"] = [
    {"check": c, "result": r, "command": cmd, "why": why, "at": now}
    for c, r, cmd, why in (line.rstrip("\n").split("\t") for line in open(checks) if line.strip())
]
open(path, "w").write(json.dumps(rec, indent=2, sort_keys=True) + "\n")
PY
rm -f "$checks"

if [ "$failed" = 1 ]; then
  say "FAILED: a check after publishing $name $version failed (logs in $logs; the published record $published says which)" >&2
  say "the version is live; to withdraw it: $gp registry yank $target $name@$version --severity security --reason \"a check after its publish failed\"" >&2
  exit 1
fi
if [ "$published" = "$logs/checks.json" ]; then
  say "checked $name $version: every check passed"
else
  say "checked $name $version: every check passed (the published record $published lists them)"
fi
rm -rf "$logs"
