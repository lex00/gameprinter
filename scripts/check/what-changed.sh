#!/usr/bin/env bash
# What kind of change a push or pull request is, for check.yml (issue 64):
#   scripts/check/what-changed.sh BASE [HEAD]   prints docs, version or full
#   scripts/check/what-changed.sh --files       the kind of the file names on
#                                               stdin, docs or full (the tests)
#
# docs: every changed file is words, by the tool gate's rule (tool_gate.rs
# docs_only): Markdown or a page of the docs site, and never CLI.md, which
# gp's commands generate. check.yml then runs the prose lint and the tests
# that read the repo's words (scripts/check/doc-tests.sh).
# version: every changed file is one chant.config.ts's release.version names
# (crates/gp-cli/Cargo.toml, Cargo.lock and the plugin's two manifests) and
# every changed line in them is a version line, as the release's stamp commit
# is. check.yml then runs cargo check -p gp-cli and the version tests.
# full: anything else, and a BASE that is no commit here (a first push's all
# zeros, or a history rewritten under it), or no changed file at all.
#
# Why is said on stderr. Exit 0, or 2 on a usage error.
set -euo pipefail

# Whether every name on stdin is words alone; none at all is not.
docs_only() {
  local any=0 f
  while IFS= read -r f; do
    [ -z "$f" ] && continue
    any=1
    [ "$f" = CLI.md ] && return 1
    case "$f" in
      *.md | site/src/content/* | site/public/*) ;;
      *) return 1 ;;
    esac
  done
  [ "$any" = 1 ]
}

if [ "${1:-}" = --files ]; then
  if docs_only; then echo docs; else echo full; fi
  exit 0
fi
[ $# -ge 1 ] && [ $# -le 2 ] || { echo "usage: what-changed.sh BASE [HEAD] | --files" >&2; exit 2; }
base="$1"
head="${2:-HEAD}"

if [ -z "$base" ] || [[ "$base" =~ ^0+$ ]] || ! git rev-parse --verify -q "$base^{commit}" > /dev/null; then
  echo "what-changed: ${base:-no base} is no commit here, so the whole check runs" >&2
  echo full
  exit 0
fi
files="$(git diff --name-only "$base" "$head")"
if [ -z "$files" ]; then
  echo "what-changed: no file changed between $base and $head, so the whole check runs" >&2
  echo full
  exit 0
fi
if printf '%s\n' "$files" | docs_only; then
  echo "what-changed: words alone: $(printf '%s ' $files)" >&2
  echo docs
  exit 0
fi

# The version lines of the files chant stamps, and nothing else.
version_only() {
  local f lines
  while IFS= read -r f; do
    case "$f" in
      crates/gp-cli/Cargo.toml | Cargo.lock) pat='^[-+]version = "[^"]*"$' ;;
      plugin/.claude-plugin/plugin.json | .claude-plugin/marketplace.json) pat='^[-+][[:space:]]*"version": "[^"]*",?$' ;;
      *) return 1 ;;
    esac
    lines="$(git diff -U0 "$base" "$head" -- "$f" | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' || true)"
    [ -n "$lines" ] || return 1
    if printf '%s\n' "$lines" | grep -qvE "$pat"; then
      return 1
    fi
  done <<< "$files"
}
if version_only; then
  echo "what-changed: the version alone, in $(printf '%s ' $files)" >&2
  echo version
  exit 0
fi
echo full
