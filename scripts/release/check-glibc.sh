#!/usr/bin/env bash
# The newest glibc a Linux gp needs, held to the release's floor
# (scripts/release/glibc-floor, the oldest glibc the install page says a
# Linux gp starts on):
#   bash scripts/release/check-glibc.sh GP [FLOOR]
#
# It reads the GLIBC_X.Y version names the binary asks the loader for (the
# names in its dynamic string table) and prints the highest. 0.1.10's Linux
# gp, built on Ubuntu 24.04, needed GLIBC_2.39, so Homebrew's own image
# (Ubuntu 22.04, glibc 2.35) installed it and it failed to start
# (linux-archives-run-on-older-glibc). scripts/release/check-archive.sh runs
# this on a Linux archive's gp; scripts/release/build.sh builds it against
# the floor's glibc when GP_RELEASE_GLIBC is set (chant-build.sh sets it).
# It reads the bytes with grep, so it runs on a Mac too.
#
# Exit codes: 0 at or below the floor, 1 above it, 2 couldn't check (no
# file, or no GLIBC version in it: not a glibc Linux binary).
set -euo pipefail
trap 'exit 2' ERR

gp="${1:?usage: bash scripts/release/check-glibc.sh GP [FLOOR]}"
floor="${2:-}"
if [ -z "$floor" ]; then
  floor="$(tr -d '[:space:]' < "$(dirname "$0")/glibc-floor")"
fi
[ -f "$gp" ] || { echo "check-glibc: no file $gp" >&2; exit 2; }

# above A B: A is a newer version than B (numbers by dots, 2.2.5 < 2.17).
above() {
  local IFS=.
  local -a a=($1) b=($2)
  local i
  for i in 0 1 2; do
    if [ "${a[i]:-0}" -gt "${b[i]:-0}" ]; then return 0; fi
    if [ "${a[i]:-0}" -lt "${b[i]:-0}" ]; then return 1; fi
  done
  return 1
}

highest=""
while read -r name; do
  v="${name#GLIBC_}"
  if [ -z "$highest" ] || above "$v" "$highest"; then highest="$v"; fi
done < <(LC_ALL=C grep -aoE 'GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?' "$gp" | sort -u || true)

if [ -z "$highest" ]; then
  echo "check-glibc: $gp names no GLIBC version: not a glibc Linux binary" >&2
  exit 2
fi
if above "$highest" "$floor"; then
  echo "check-glibc: $gp needs glibc $highest, above the floor $floor: it won't start on a Linux with glibc $floor (build it with GP_RELEASE_GLIBC=$floor, scripts/release/build.sh)" >&2
  exit 1
fi
echo "check-glibc: $gp needs glibc $highest, at or below the floor $floor"
