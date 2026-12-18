#!/usr/bin/env bash
# The words lint (GitHub issue 193): every check of the repo's
# words that needs no build, in one fast run. `just check`'s Rust lane runs
# it, and so does check.yml's job for a push of words alone, so a doc edit
# is held by the lint and not by a Rust test:
#   - no ported game named in the tools (no-game-names.sh);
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
run game-names bash "$here/no-game-names.sh"
run skill-rules python3 -I -B "$here/skill-rules.py"
if [ "${#failed[@]}" -gt 0 ]; then
    echo "words: failed: ${failed[*]}" >&2
    exit 1
fi
echo "words: passed"
