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

what="${1:?usage: scripts/release/person-only.sh WHAT}"

marker=""
for k in GP_CALLER AI_AGENT CLAUDECODE GP_STEP GP_WORKER; do
  v="${!k-}"
  if [ -n "$v" ] && [ "$v" != 0 ]; then
    marker="$k"
    break
  fi
done
[ -z "$marker" ] && exit 0

ask="${GP_RELEASE_ASK-}"
if [ -z "$ask" ]; then
  echo "release: $what is the person's to run, and this shell is an agent's ($marker is set), so nothing ran. The person runs it in their own terminal, or gives their go as an ask they said yes to: GP_RELEASE_ASK=ID (docs/release.md)" >&2
  exit 1
fi

home="${GP_HOME:-$HOME/.gameprinter}"
why="$(python3 -I - "$home" "$ask" "$what" <<'PY'
import json, os, re, sys, time

home, ask, what = sys.argv[1:4]
YES_FOR_MS = 30 * 60 * 1000
CARRIES_MS = 6 * 60 * 60 * 1000

if not re.fullmatch(r"[A-Za-z0-9-]{1,64}", ask):
    print(f"{ask!r} isn't an ask's id")
    sys.exit(0)
path = os.path.join(home, "work", "asks", ask + ".json")
try:
    with open(path) as f:
        v = json.load(f)
except (OSError, ValueError) as e:
    print(f"no ask {ask} in {os.path.dirname(path)} ({e.__class__.__name__})")
    sys.exit(0)
now = int(time.time() * 1000)
ran = v.get("ran") if isinstance(v.get("ran"), dict) else {}
if v.get("command") not in ("tool release", "release"):
    print(f"ask {ask} is for {v.get('command')!r}, not release")
elif v.get("state") == "running" and ran.get("by") == "runner":
    if now - int(ran.get("at_ms") or 0) > CARRIES_MS:
        print(f"ask {ask} has run for a release for more than 6 hours")
elif v.get("state") == "yes":
    if now - int(v.get("answered_ms") or 0) > YES_FOR_MS:
        print(f"the yes of ask {ask} was given more than 30 minutes ago")
    else:
        v.update(state="used", used_ms=now, used_for=what)
        tmp = path + ".partial"
        with open(tmp, "w") as f:
            json.dump(v, f, indent=2)
        os.replace(tmp, path)
elif v.get("state") == "used":
    if now - int(v.get("used_ms") or 0) > CARRIES_MS:
        print(f"ask {ask} was used for a release more than 6 hours ago")
else:
    print(f"ask {ask} is {v.get('state')!r}, not a yes")
PY
)"
if [ -n "$why" ]; then
  echo "release: $what is the person's to run, and this shell is an agent's ($marker is set); GP_RELEASE_ASK doesn't give their go: $why. Nothing ran (docs/release.md)" >&2
  exit 1
fi
echo "release: $what runs on the person's go (ask $ask)" >&2
