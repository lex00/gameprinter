#!/usr/bin/env bash
# cargo-about 0.9.2, which writes a release archive's THIRD-PARTY.md
# (build.sh), from its publisher's prebuilt archive for this runner, in
# place of cargo install, which built it from source in 35 to 57 s a release
# job (issue 64, row cargo-about-from-a-pinned-archive):
#   scripts/release/install-cargo-about.sh [BIN [HOST]]
#
# BIN is where the binary goes (CARGO_HOME/bin when left out, which is on a
# runner's PATH); HOST is the archive's target (by uname when left out:
# aarch64-apple-darwin, x86_64- or aarch64-unknown-linux-musl,
# x86_64-pc-windows-msvc). The archive comes from EmbarkStudios/cargo-about's
# release (GP_CARGO_ABOUT_FROM, a URL or file:// folder holding the archives,
# is for the tests) and must have the SHA-256 that cargo-about.sha256 beside
# this script pins for its name, taken from the publisher's .sha256 files;
# any other stops the job. The binary must then say it is cargo-about 0.9.2.
# cargo-about's binary requires its cli feature ("bin cargo-about requires
# the features: cli"), so a binary that runs was built with it: what went
# wrong up to gp 0.1.10 was no binary at all. A HOST with no pinned archive
# builds it with cargo install as before (into cargo's own bin).
#
# Exit codes: 0 installed, 2 couldn't.
set -euo pipefail
trap 'exit 2' ERR

version=0.9.2
here="$(cd "$(dirname "$0")" && pwd)"
bin="${1:-${CARGO_HOME:-$HOME/.cargo}/bin}"
host="${2:-}"
from="${GP_CARGO_ABOUT_FROM:-https://github.com/EmbarkStudios/cargo-about/releases/download/$version}"

if [ -z "$host" ]; then
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) host=aarch64-apple-darwin ;;
    Linux-x86_64) host=x86_64-unknown-linux-musl ;;
    Linux-aarch64) host=aarch64-unknown-linux-musl ;;
    MINGW*-x86_64 | MSYS*-x86_64) host=x86_64-pc-windows-msvc ;;
  esac
fi
name="cargo-about-$version-$host"
sha=""
if [ -n "$host" ]; then
  sha="$(awk -v n="$name.tar.gz" '$2 == n { print $1 }' "$here/cargo-about.sha256")"
fi

if [ -z "$sha" ]; then
  echo "install-cargo-about: no pinned archive of cargo-about $version for ${host:-$(uname -s)-$(uname -m)}: building it"
  # --features cli: without it cargo builds the library, installs no binary
  # and still exits 0 (homebrew-tap issue 1).
  cargo install --locked cargo-about --version "$version" --features cli
  command -v cargo-about > /dev/null || {
    echo "install-cargo-about: cargo install left no cargo-about on PATH" >&2
    exit 2
  }
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/$name.tar.gz" "$from/$name.tar.gz"
if command -v sha256sum > /dev/null; then
  got="$(sha256sum "$work/$name.tar.gz" | cut -d' ' -f1)"
else
  got="$(shasum -a 256 "$work/$name.tar.gz" | cut -d' ' -f1)"
fi
if [ "$got" != "$sha" ]; then
  echo "install-cargo-about: $name.tar.gz has SHA-256 $got, not the pinned $sha" >&2
  exit 2
fi

exe=cargo-about
case "$host" in *windows*) exe=cargo-about.exe ;; esac
tar -xzf "$work/$name.tar.gz" -C "$work"
if [ ! -f "$work/$name/$exe" ]; then
  echo "install-cargo-about: $name.tar.gz holds no $name/$exe" >&2
  exit 2
fi
mkdir -p "$bin"
cp "$work/$name/$exe" "$bin/$exe"
chmod 755 "$bin/$exe"

said="$("$bin/$exe" --version 2>&1)" || said=""
case "$said" in
  "cargo-about $version"*) ;;
  *)
    rm -f "$bin/$exe"
    echo "install-cargo-about: $bin/$exe says '$said', not cargo-about $version" >&2
    exit 2
    ;;
esac
echo "install-cargo-about: $said from $name.tar.gz (SHA-256 $sha) in $bin"
