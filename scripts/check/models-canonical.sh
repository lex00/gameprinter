#!/bin/bash
# Rule E11 of the policy audit (docs/research/skills-memory-audit.md): a
# model is in its canonical form. Nothing ran gp model fmt --check before a
# change landed since the model gate went (GitHub issue 195), and just
# check held Moss Hop's model only. This holds every model in this repo:
# each templates/*/model.toml. The games' own models are in the games
# repo, which this repo's check doesn't read.
#
#   models-canonical.sh GP              check every template's model
#   models-canonical.sh --self-test GP  a canonical model passes and one
#                                       with blank lines added fails
set -euo pipefail
cd "$(dirname "$0")/../.."

check() {
    local gp="$1" root="$2" bad=0 n=0
    for m in "$root"/*/model.toml; do
        [ -f "$m" ] || continue
        n=$((n + 1))
        if ! "$gp" model fmt --check "$(dirname "$m")" >/dev/null 2>&1; then
            echo "models-canonical: $m is not in canonical form: run gp model fmt $(dirname "$m")" >&2
            bad=1
        fi
    done
    if [ "$n" -eq 0 ]; then
        echo "models-canonical: no model under $root" >&2
        return 1
    fi
    [ "$bad" -eq 0 ] && echo "models-canonical: $n model(s) under $root in canonical form"
    return "$bad"
}

if [ "${1:-}" = "--self-test" ]; then
    gp="${2:?models-canonical.sh --self-test GP}"
    t="$(mktemp -d)"
    trap 'rm -rf "$t"' EXIT
    mkdir -p "$t/made-up"
    cp templates/mosshop/model.toml "$t/made-up/model.toml"
    check "$gp" "$t" >/dev/null || { echo "models-canonical self-test: a canonical model failed" >&2; exit 1; }
    printf '\n\n\n' >>"$t/made-up/model.toml"
    if check "$gp" "$t" 2>/dev/null; then
        echo "models-canonical self-test: a model out of canonical form passed" >&2
        exit 1
    fi
    echo "models-canonical self-test: passed"
    exit 0
fi

check "${1:?models-canonical.sh GP}" templates
