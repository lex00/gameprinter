#!/usr/bin/env bash
# The words lint (GitHub issues 193 and 185): every check of the repo's
# words that needs no build, in one fast run. `just check`'s Rust lane runs
# it, and so does check.yml's job for a push of words alone, so a doc edit
# is held by the lint and not by a Rust test:
#   - no ported game or theme of one named in gp's code, and the lines of
#     the docs and site that name one counted (no-game-names.py);
#   - every gp command, flag and format word the docs, skills, plugin, site
#     and AGENTS.md name is gp's (gp-commands.py; with $GP_CHECK_BIN the
#     commands' flags too, else the commands from CLI.md);
#   - the theme skill's rules said in its words (skill-rules.py).
# Each check runs; it exits 1 when any failed, naming each.
#   scripts/check/words.sh
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
failed=()
run() {
    local name=$1
    shift
    if ! "$@"; then
        failed+=("$name")
    fi
}
run game-names-self-test python3 -I -B "$here/no-game-names.py" --self-test
run game-names python3 -I -B "$here/no-game-names.py"
run gp-commands-self-test python3 -I -B "$here/gp-commands.py" --self-test
run gp-commands python3 -I -B "$here/gp-commands.py"
run skill-rules python3 -I -B "$here/skill-rules.py"
if [ "${#failed[@]}" -gt 0 ]; then
    echo "words: failed: ${failed[*]}" >&2
    exit 1
fi
echo "words: passed"
