#!/usr/bin/env bash
# The tests that read the repo's words, for a push of words alone
# (check.yml, scripts/check/what-changed.sh; issue 64). Each source file in
# scripts/check/doc-readers.txt reads a Markdown file of the repo (an
# include_str!, a docs/ path, CHANGELOG.md, a skill's SKILL.md, README.md,
# AGENTS.md or ARCHITECTURE.md), and its tests run: a file under a crate's
# src/ by its module path (src/a/b.rs is a::b::, src/a/mod.rs a::), one under
# tests/ as that test target. gp-cli's
# tool_gate::tests::the_doc_readers_list_is_every_reader_of_the_repo_s_words
# holds the list to what crates/ reads, so a new reader can't be left out.
#   scripts/check/doc-tests.sh [CARGO TEST ARGS...]
set -euo pipefail

# A test's thread has 2 MB of stack, and building gp's whole command tree
# in a dev build takes nearly all of it. `just test` gives its runs 8 MB
# (see the justfile); this script ran its cargo test without, and on
# 2026-12-03 two tests that parse a command line overflowed on GitHub's
# runners (hints::tests, then theme_element::tests), each ending its whole
# test binary. The same 8 MB here.
export RUST_MIN_STACK="${RUST_MIN_STACK:-8388608}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
declare -A filters=()
declare -a order=()
while IFS= read -r f; do
  f="${f%%#*}"
  f="$(printf '%s' "$f" | tr -d '[:space:]')"
  [ -z "$f" ] && continue
  [ -f "$f" ] || { echo "doc-tests: $f is in doc-readers.txt and isn't here" >&2; exit 1; }
  crate_dir="$(printf '%s' "$f" | cut -d/ -f1-2)"
  crate="$(basename "$crate_dir")"
  rest="${f#"$crate_dir"/}"
  case "$rest" in
    tests/*)
      t="$(basename "$rest" .rs)"
      key="$crate --test $t"
      filter=""
      ;;
    src/*)
      if [ -f "$crate_dir/src/lib.rs" ]; then kind="--lib"; else kind="--bins"; fi
      key="$crate $kind"
      m="${rest#src/}"
      m="${m%.rs}"
      m="${m%/mod}"
      case "$m" in
        lib | main) filter="" ;;
        *) filter="${m//\//::}::" ;;
      esac
      ;;
    *) echo "doc-tests: $f is neither under src/ nor tests/" >&2; exit 1 ;;
  esac
  if [ -z "${filters[$key]+set}" ]; then
    order+=("$key")
    filters[$key]=""
  fi
  # An empty filter (a whole test target, or lib.rs) runs every test there.
  if [ -z "$filter" ]; then
    filters[$key]="*"
  elif [ "${filters[$key]}" != "*" ]; then
    filters[$key]="${filters[$key]} $filter"
  fi
done < scripts/check/doc-readers.txt
for key in "${order[@]}"; do
  read -r crate kind target <<< "$key"
  args=(-p "$crate" "$kind")
  [ -n "${target:-}" ] && args+=("$target")
  f="${filters[$key]}"
  echo "doc-tests: cargo test ${args[*]} ${f/#\*/(all)}"
  if [ "$f" = "*" ]; then
    cargo test -q "${args[@]}" "$@"
  else
    # shellcheck disable=SC2086
    cargo test -q "${args[@]}" "$@" -- $f
  fi
done
