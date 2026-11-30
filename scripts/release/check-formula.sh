#!/usr/bin/env bash
# The Homebrew formula as a person installs it, before the tap gets it:
# renders scripts/release/homebrew/gp.rb as the release's publish does, with
# this Linux archive's file and SHA-256 in place of its download, and in a
# clean container of Homebrew's own image runs brew install, brew test and
# gp --version from a tap of its own:
#   bash scripts/release/check-formula.sh ARCHIVE VERSION [IMAGE]
#
# ARCHIVE is dist/gp-TARGET.tar.gz as a build job names it
# (scripts/release/chant-build.sh runs this for x86_64-unknown-linux-gnu).
# IMAGE defaults to homebrew/brew:latest, Homebrew's image on Ubuntu 22.04
# (glibc 2.35), where 0.1.10's gp installed and then failed to start
# (GLIBC_2.39 not found), and whose brew failed on the missing THIRD-PARTY.md
# (homebrew-tap issue 1): nine releases went out with no install tried.
# Needs docker. The other archives' URLs in the formula are left as stand-ins,
# which brew on Linux never reads.
#
# Exit codes: 0 installed and tested, 1 brew failed, 2 couldn't check.
set -euo pipefail
trap 'exit 2' ERR

archive="${1:?usage: bash scripts/release/check-formula.sh ARCHIVE VERSION [IMAGE]}"
version="${2:?usage: bash scripts/release/check-formula.sh ARCHIVE VERSION [IMAGE]}"
image="${3:-homebrew/brew:latest}"
repo="$(cd "$(dirname "$0")/../.." && pwd)"
[ -f "$archive" ] || { echo "check-formula: no archive $archive" >&2; exit 2; }
command -v docker > /dev/null || { echo "check-formula: no docker to run $image in" >&2; exit 2; }
name="$(basename "$archive")"
case "$name" in
  gp-*-linux-gnu.tar.gz) ;;
  *) echo "check-formula: $name isn't a Linux archive named gp-TARGET.tar.gz" >&2; exit 2 ;;
esac

tmp="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/gp-check-formula.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
cp "$archive" "$tmp/$name"
if command -v sha256sum > /dev/null; then
  sum="$(sha256sum "$tmp/$name" | cut -d' ' -f1)"
else
  sum="$(shasum -a 256 "$tmp/$name" | cut -d' ' -f1)"
fi
stand_in="0000000000000000000000000000000000000000000000000000000000000000"
sed -e "s|{{version}}|$version|g" \
  -e "s|{{url:$name}}|file:///gp/$name|g" \
  -e "s|{{sha256:$name}}|$sum|g" \
  -e "s|{{url:\([^}]*\)}}|https://example.invalid/\1|g" \
  -e "s|{{sha256:[^}]*}}|$stand_in|g" \
  "$repo/scripts/release/homebrew/gp.rb" > "$tmp/gp.rb"
if grep -n '{{' "$tmp/gp.rb" >&2; then
  echo "check-formula: the formula has a field this script doesn't fill (above)" >&2
  exit 2
fi
# The image's user (linuxbrew) reads the folder.
chmod 755 "$tmp"
chmod 644 "$tmp/$name" "$tmp/gp.rb"

echo "check-formula: brew install and brew test of gp $version from $name in $image"
status=0
docker run --rm -v "$tmp:/gp:ro" \
  -e HOMEBREW_NO_AUTO_UPDATE=1 -e HOMEBREW_NO_ANALYTICS=1 -e HOMEBREW_NO_ENV_HINTS=1 \
  "$image" bash -euc '
    brew tap-new --no-git gp-release/check > /dev/null
    cp /gp/gp.rb "$(brew --repository gp-release/check)/Formula/gp.rb"
    brew install --formula gp-release/check/gp
    brew test gp-release/check/gp
    gp --version
    ls "$(brew --prefix gp-release/check/gp)/share/doc/gp/THIRD-PARTY.md"
  ' || status=$?
if [ "$status" != 0 ]; then
  echo "check-formula: brew failed on the formula for $name in $image (exit $status)" >&2
  exit 1
fi
echo "check-formula: the formula installs and tests in $image"
