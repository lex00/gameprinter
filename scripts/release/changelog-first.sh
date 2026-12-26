#!/usr/bin/env bash
# The CHANGELOG check, first: before a release's dry run or preflight asks
# GitHub whether the commit is green or builds anything, this says whether
# CHANGELOG.md has the section of the version LABEL would cut. The cut runs
# the same check (scripts/release/changelog.sh) after the green check, so a
# missing section was only said once the commit's checks had passed, and
# the section's own commit then had to pass them again.
#   bash scripts/release/changelog-first.sh [LABEL]
#
# Exit codes: changelog.sh's (0 the section is there, 1 it isn't).
set -euo pipefail

label="${1:-auto}"
# The tree it is run in, so `just release` checks the commit it releases
# (a worktree of origin's main) with the script of the checkout it runs from.
cd "$(git rev-parse --show-toplevel)"
if [ "$label" = auto ]; then
  # The version `chant release next` computes, on its first line.
  label="$(bash scripts/release/chant.sh release next | head -1)"
fi
CHANT_RELEASE_LABEL="$label" bash scripts/release/changelog.sh
