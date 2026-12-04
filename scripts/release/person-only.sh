#!/usr/bin/env bash
# Refuses a release step an agent runs (release-refuses-an-agent). Only the
# person releases gp (docs/release.md, docs/workers.md): `just release`,
# `just release-on-main`, scripts/release/version-on-main.sh and
# scripts/release/chant.sh's `release cut --yes` and `release publish` run
# this first, with WHAT the step they are.
#   scripts/release/person-only.sh WHAT
#
# An agent's shell is told by its markers: GP_CALLER (gp mcp sets it on
# every gp it runs), AI_AGENT and CLAUDECODE (agents' shells set them),
# GP_STEP and GP_WORKER (a loop worker's). Each counts when set and not
# empty or 0. With none set, the step goes on.
#
# With one set, it goes on only with the person's go: GP_RELEASE_ASK=ID
# names an ask in $GP_HOME/work/asks/ID.json (crates/gp-mcp/src/asks.rs)
# whose command is `tool release` (or `release`) and that the person
# answered yes. `gp tool release` raises that ask as a card on their page
# and, on their YES, runs `just release` with GP_RELEASE_ASK set to it
# (release-ask-has-no-card). A yes is fresh for 30 minutes after it was
# given, as gp_run's are; the first step that finds it takes it (state
# used, used_ms, used_for), and the same ask then carries the rest of that
# release for 6 hours, so `just release` can put the version on main once
# the run it watched has passed. A yes the loop's runner is running (state
# running, ran.by runner) carries it the same 6 hours from the run's start,
# and is left for the runner to end. Any other ask, an old yes, a no or an
# ask with no file is refused.
#
# The yes guards against a careless agent, not a hostile one: a program that
# can write the home can write a yes (crates/gp-mcp/src/asks.rs).
#
# Exit codes: 0 the step may go on, 1 refused.
set -euo pipefail

# Nothing is refused: an agent cuts a release when the person asks it to
# (the owner, 2026-12-03: "rip it all out"). Kept so its callers still run.
exit 0
