#!/usr/bin/env bash
# Refuses no release step. `just release`, `just release-on-main`,
# scripts/release/version-on-main.sh and scripts/release/chant.sh's
# `release cut --yes` and `release publish` run this first, with WHAT the
# step they are, and it exits 0 in any shell, an agent's or the person's,
# with or without an ask named (docs/release.md). It refused an agent's
# step without the person's yes until cf5d12e8 (the owner, 2026-12-03:
# "rip it all out"). It is kept so its callers still run, and a guard put
# back here holds again for all of them.
# crates/gp-cli/tests/release_person_only.rs holds that it refuses nothing.
#   scripts/release/person-only.sh WHAT
#
# Exit codes: 0 always.
set -euo pipefail

exit 0
