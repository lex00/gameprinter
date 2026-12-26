#!/usr/bin/env bash
# Puts a released version on main: stamps it (chant release stamp) into the
# files chant.config.ts's release.version names, on a fresh worktree of
# origin/main, and pushes that one commit to main. The train stamps the
# version only into its builds, but Claude Code's plugin marketplace reads
# plugin/.claude-plugin/plugin.json and .claude-plugin/marketplace.json from
# main, so without this /plugin install gp@gameprinter gives the previous
# version's plugin beside the new gp. chant's after-release job can't do it:
# it runs with contents: read, and release.workflow.env reaches only the cut
# and publish jobs.
#
# `just release` runs it once the run it dispatched has passed; run it by hand
# (`just release-on-main LABEL`) when that wait was cut short. LABEL is the
# released version (0.1.3) or latest, the newest GitHub release's. The
# version must already be released: a version with no release is refused, so
# main never names a version nobody can install. Main already carrying it is
# no change, and exits 0. Anyone may run it: scripts/release/person-only.sh
# refuses no one since 2026-12-03.
#   scripts/release/version-on-main.sh 0.1.3
#   scripts/release/version-on-main.sh latest
#
# The stamp goes on a fresh fetch of origin/main and is pushed; local main
# is never read for it (GitHub issue 192). Local main is then brought along
# when it is at or behind the stamp (a fast-forward) and left as it is
# otherwise, with a line saying to merge origin/main into it.
#
# Exit codes: 0 main carries the version, 1 refused (no such release, or the
# stamp touched a file it shouldn't), 2 couldn't (git, gh or chant failed,
# or origin's main moved while stamping, twice).
set -euo pipefail
trap 'exit 2' ERR

label="${1:?usage: scripts/release/version-on-main.sh LABEL|latest}"
repo="$(cd "$(dirname "$0")/../.." && pwd)"
# The person's to run: refused in an agent's shell (exit 1).
bash "$repo/scripts/release/person-only.sh" "release-on-main" || exit 1
slug=lex00/gameprinter

if [ "$label" = latest ]; then
  tag="$(gh release view --repo "$slug" --json tagName --jq .tagName)"
else
  tag="v${label#v}"
  if ! gh release view "$tag" --repo "$slug" --json tagName >/dev/null 2>&1; then
    echo "version-on-main: $slug has no release $tag, so main keeps its version" >&2
    exit 1
  fi
fi
version="${tag#v}"

# The files the stamp may change: release.version's in chant.config.ts.
allowed=(
  crates/gp-cli/Cargo.toml
  Cargo.lock
  plugin/.claude-plugin/plugin.json
  .claude-plugin/marketplace.json
)

tree="$(mktemp -d)/main"
cleanup() { git -C "$repo" worktree remove --force "$tree" >/dev/null 2>&1 || true; }
trap cleanup EXIT

# Brings local main forward to $1 when it is at or behind it (a
# fast-forward, in the worktree that has main checked out when one does),
# and says so when it can't. Only after the push: what is pushed never
# depends on local main.
follow_main() {
  local to="$1" main at
  main="$(git -C "$repo" rev-parse -q --verify refs/heads/main || true)"
  [ -n "$main" ] && [ "$main" != "$to" ] || return 0
  if ! git -C "$repo" merge-base --is-ancestor "$main" "$to"; then
    echo "version-on-main: local main has commits origin/main lacks, so it is left as it is: merge origin/main into it (not a rebase)" >&2
    return 0
  fi
  at="$(git -C "$repo" worktree list --porcelain | awk '/^worktree /{w=substr($0,10)} $0=="branch refs/heads/main"{print w}')"
  if [ -n "$at" ]; then
    git -C "$at" merge --ff-only -q "$to" || echo "version-on-main: local main couldn't fast-forward to origin/main; run git merge --ff-only origin/main there" >&2
  else
    git -C "$repo" update-ref refs/heads/main "$to" "$main" || true
  fi
}

# Origin's main may move while this runs: two tries, each from its head.
for try in 1 2; do
  git -C "$repo" fetch -q origin main
  origin="$(git -C "$repo" rev-parse FETCH_HEAD)"
  cleanup
  git -C "$repo" worktree add -q --detach "$tree" "$origin"
  (cd "$tree" && bash scripts/release/chant.sh release stamp "$version" >/dev/null)
  changed="$(git -C "$tree" diff --name-only)"
  if [ -z "$changed" ]; then
    follow_main "$origin"
    echo "version-on-main: main already carries $version"
    exit 0
  fi
  while IFS= read -r path; do
    ok=""
    for a in "${allowed[@]}"; do
      if [ "$path" = "$a" ]; then ok=1; fi
    done
    if [ -z "$ok" ]; then
      echo "version-on-main: chant release stamp $version changed $path, which isn't a version file; nothing pushed" >&2
      exit 1
    fi
  done <<<"$changed"
  # A subject of 72 characters or fewer that ends with an issue number,
  # as the commit-msg hook asks; the detail is the body.
  # The pre-commit hook scans with a built gp, and looks for one in the tree
  # it commits in: this throwaway tree has none, so it is given this
  # checkout's, or the published one.
  if [ -z "${GP:-}" ]; then
    for g in "$repo/target/debug/gp" "${GP_HOME:-$HOME/.gameprinter}/bin/gp"; do
      if [ -x "$g" ]; then export GP="$g"; break; fi
    done
  fi
  git -C "$tree" commit -q -a -m "main carries $version, the version just released (#192)" \
    -m "chant release stamp $version: $(echo "$changed" | paste -sd, - | sed 's/,/, /g'). Claude Code's plugin marketplace reads the plugin from main (scripts/release/version-on-main.sh)."
  stamped="$(git -C "$tree" rev-parse HEAD)"
  if git -C "$tree" push -q origin HEAD:main; then
    git -C "$repo" fetch -q origin main || true
    follow_main "$stamped"
    echo "version-on-main: main carries $version ($(git -C "$tree" rev-parse --short HEAD))"
    exit 0
  fi
  echo "version-on-main: origin's main moved while stamping (try $try)" >&2
done
echo "version-on-main: couldn't push to main; run it again" >&2
exit 2
