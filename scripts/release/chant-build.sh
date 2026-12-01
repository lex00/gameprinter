#!/usr/bin/env bash
# A release build job (chant.config.ts, release.workflow.builds): on its own
# GitHub runner, gp for TARGET with the release's version, archived as
# dist/gp-TARGET.tar.gz (dist/gp-TARGET.zip for Windows), the file the job
# hands to the cut. It sets up the tools, builds the editor, stamps the
# version into the files release.version names (chant release stamp), runs
# scripts/release/build.sh, then checks the archive as a person would run it
# (scripts/release/check-archive.sh: gp --version, gp self check and gp game
# kit in an empty home, with the checkout moved out of reach; a Linux gp
# held to the glibc floor), and for
# x86_64 Linux installs the Homebrew formula from it in Homebrew's image
# with brew test (scripts/release/check-formula.sh; docs/release.md):
#   CHANT_RELEASE_LABEL=0.1.2 scripts/release/chant-build.sh TARGET
#
# chant sets CHANT_RELEASE_LABEL in the job. It publishes nothing. At the
# end, and when it stops early, it prints each step's time (build.sh's own
# steps among them), and adds them to the job's summary on GitHub. On a
# workstation, `just release-build OUT` is the same build without the stamp,
# and `just release-check ARCHIVE` the same check.
#
# Exit codes: 0 built and checked, 1 the built gp failed its check, 2
# couldn't build.
set -euo pipefail
trap 'exit 2' ERR

target="${1:?usage: scripts/release/chant-build.sh TARGET}"
label="${CHANT_RELEASE_LABEL:?chant-build: no CHANT_RELEASE_LABEL (the release workflow sets it)}"
version="${label#v}"
repo="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$repo"
windows=""
case "$target" in *windows*) windows=1 ;; esac
tmp="${RUNNER_TEMP:-$(mktemp -d)}"
if [ "${RUNNER_OS:-}" = Windows ]; then tmp="$(cygpath -u "$tmp")"; fi
out="$tmp/gp-release"

# Each step's time, in whole seconds, printed by times() when the script
# ends, however it ends.
times="$tmp/chant-build-times.txt"
: > "$times"
started=$SECONDS
t0=$SECONDS
lap() {
  echo "$1: $((SECONDS - t0)) s" >> "$times"
  echo "chant-build: $1 took $((SECONDS - t0)) s"
  t0=$SECONDS
}
times() {
  local rc=$?
  trap - ERR
  {
    echo "chant-build: the times of gp's build for $target, $((SECONDS - started)) s in all:"
    sed 's/^/  /' "$times"
    if [ -f "$out/times.txt" ]; then
      echo "  of which scripts/release/build.sh's steps:"
      sed 's/^/    /' "$out/times.txt"
    fi
  } || true
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    {
      echo "### gp for $target: $((SECONDS - started)) s"
      echo
      echo '```'
      cat "$times"
      if [ -f "$out/times.txt" ]; then sed 's/^/build.sh: /' "$out/times.txt"; fi
      echo '```'
    } >> "$GITHUB_STEP_SUMMARY" || true
  fi
  exit "$rc"
}
trap times EXIT

# Windows checks out with CRLF line ends by default, which would put CRLF in
# the files gp carries and in the shell scripts: check the tree out again
# with LF.
if [ "${RUNNER_OS:-}" = Windows ]; then
  git config core.autocrlf false
  git rm -rq --cached .
  git reset -q --hard HEAD
  lap "check the tree out again with LF"
fi

# rustup 1.28 and later install the toolchain file's Rust only when asked.
rustup toolchain install
rustup show
rustup target add wasm32-unknown-unknown "$target"
lap "set up Rust"
# cargo-about 0.9.2 from its publisher's prebuilt archive for this runner,
# checked against the SHA-256 in scripts/release/cargo-about.sha256, in
# place of building it (35 to 57 s a job); a runner with no archive builds
# it with --features cli, as before. Every archive up to 0.1.10 went out
# with no THIRD-PARTY.md because cargo install had installed no binary and
# still exited 0 (homebrew-tap issue 1), so it must be on PATH after.
bash scripts/release/install-cargo-about.sh
command -v cargo-about > /dev/null || { echo "chant-build: no cargo-about on PATH after installing it" >&2; exit 2; }
lap "install cargo-about"
if [ "${RUNNER_OS:-}" = Linux ]; then
  sudo apt-get -o Acquire::Retries=5 update -qq
  # bubblewrap: gp self check --strict builds a module from the kit in
  # gp game build's sandbox (scripts/release/check-archive.sh).
  sudo apt-get -o Acquire::Retries=5 install -y -qq zip bubblewrap
  # Ubuntu 24.04 keeps unprivileged user namespaces from programs with no
  # AppArmor profile, bwrap among them: allow them on this runner, or the
  # sandboxed module build fails at "setting up uid map".
  sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0 || true
  lap "install zip and bubblewrap"
  # The Linux gp is built against the oldest glibc the install page names
  # (scripts/release/glibc-floor), not the runner's: 0.1.10's, built here
  # on Ubuntu 24.04, needed glibc 2.39 and failed to start on Homebrew's
  # 22.04 image (linux-archives-run-on-older-glibc). build.sh builds it
  # with cargo zigbuild, which links with zig against that glibc's symbols;
  # zig comes from PyPI's ziglang in a venv of its own, whose python3
  # cargo-zigbuild runs (python3 -m ziglang). python3-venv: Ubuntu's
  # python3 makes no venv without it, and nothing here says the runner's
  # image keeps it.
  sudo apt-get -o Acquire::Retries=5 install -y -qq python3-venv
  python3 -m venv "$tmp/zig-venv"
  "$tmp/zig-venv/bin/pip" install -q ziglang==0.13.0
  export PATH="$tmp/zig-venv/bin:$PATH"
  # 0.24.1: from 0.23 it drops rustc's -Wl,--fix-cortex-a53-843419, which
  # zig's linker refuses ("unsupported linker arg"); with 0.19.8 gp 0.1.11's
  # first run failed its aarch64 build there (run 46530525272).
  cargo install --locked cargo-zigbuild --version 0.24.1
  command -v cargo-zigbuild > /dev/null || { echo "chant-build: cargo install left no cargo-zigbuild on PATH" >&2; exit 2; }
  GP_RELEASE_GLIBC="$(tr -d '[:space:]' < scripts/release/glibc-floor)"
  export GP_RELEASE_GLIBC
  lap "install zig and cargo-zigbuild (glibc $GP_RELEASE_GLIBC)"
fi

(cd editor && npm ci --silent --no-audit --no-fund && npm run --silent build)
lap "build the editor"

# Every crate Cargo.lock names, for every target: the module kit (gp-kit,
# in build.sh) vendors them --offline, and a fresh runner's cargo cache
# holds only what the gp build itself fetched.
cargo fetch --locked
lap "fetch the crates"

# chant reads chant.config.ts through tsx (release stamp below); a runner
# has none, and Windows' Node can't load the file without it.
npm install --no-save --no-package-lock --silent --no-audit --no-fund tsx@4.19.2

# The version gp says it is, in the files the cut stamps too.
bash scripts/release/chant.sh release stamp "$label"
lap "stamp the version"

# The runner has no page that passed the release check, so this gp carries
# none; gp theme look play then needs --page.
GP_HOME="$tmp/gp-home" scripts/release/build.sh "$out" --target "$target"
lap "build gp (scripts/release/build.sh)"

if [ -n "$windows" ]; then ext=zip; else ext=tar.gz; fi
mkdir -p dist
built=("$out"/gp-*-"$target".$ext)
cp "${built[0]}" "dist/gp-$target.$ext"

# The archive, run as a person runs it, away from the checkout, which is put
# back before the job uploads dist/.
status=0
bash scripts/release/check-archive.sh "dist/gp-$target.$ext" --version "$version" --move-checkout || status=$?
lap "check the archive"
if [ "$status" != 0 ]; then
  echo "chant-build: the built gp failed its check away from its source" >&2
  exit "$status"
fi

# The formula as the tap will have it, installed from this archive in a
# clean container of Homebrew's image (Ubuntu 22.04) with brew test: the
# tap's formula failed on a missing THIRD-PARTY.md for nine releases, and
# 0.1.10's gp installed there and couldn't start, with no install tried
# (homebrew-tap issue 1, linux-archives-run-on-older-glibc). The amd64
# job runs it, the Linux Homebrew supports first; the arm64 archive, built
# the same way, is held to the same glibc floor by check-archive.sh.
if [ "$target" = x86_64-unknown-linux-gnu ]; then
  status=0
  bash scripts/release/check-formula.sh "dist/gp-$target.$ext" "$version" || status=$?
  lap "install the formula in Homebrew's image (brew test)"
  if [ "$status" != 0 ]; then
    echo "chant-build: the Homebrew formula failed to install or test from dist/gp-$target.$ext" >&2
    exit "$status"
  fi
fi
echo "chant-build: dist/gp-$target.$ext"
