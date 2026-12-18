#!/usr/bin/env python3
"""A commit's subject is 72 characters or fewer; the detail goes in the body.

  commit-subjects.py --message FILE   checks one message (.githooks/commit-msg)
  commit-subjects.py [BASE]           checks the commits HEAD has that BASE
                                      and FLOOR don't (just check, GitHub's check)

BASE is also read from $GP_COMMIT_BASE. With no BASE, or one this clone
doesn't have (all zeros on a new branch, or a force push's old head), it
checks every commit after FLOOR. Old history is never checked: FLOOR is the
parent of the commit that added this check (GitHub issue 194). When FLOOR
is not in HEAD's history (the commit was cherry-picked onto another
branch), the floor is the parent of the oldest commit there that added
this file.

Exits 1 and names each commit whose subject is too long.
"""

import os
import subprocess
import sys

LIMIT = 72
FLOOR = "16c3ecdd"
HERE = "scripts/check/commit-subjects.py"


def subject(message: str) -> str:
    """The message's first line that isn't empty or a git comment."""
    for line in message.splitlines():
        if line.startswith("#"):
            continue
        if line.strip():
            return line.rstrip()
    return ""


def too_long(message: str) -> str | None:
    s = subject(message)
    if len(s) > LIMIT:
        return f"the subject is {len(s)} characters, more than {LIMIT}"
    return None


def git(*args: str) -> tuple[int, str]:
    p = subprocess.run(["git", *args], capture_output=True, text=True)
    return p.returncode, p.stdout


def has(rev: str) -> bool:
    if not rev or set(rev) == {"0"}:
        return False
    code, _ = git("rev-parse", "--verify", "--quiet", f"{rev}^{{commit}}")
    return code == 0


def floor() -> str | None:
    if has(FLOOR) and git("merge-base", "--is-ancestor", FLOOR, "HEAD")[0] == 0:
        return FLOOR
    code, out = git("log", "--diff-filter=A", "--format=%H", "HEAD", "--", HERE)
    added = out.split()
    if code != 0 or not added:
        return None
    first = added[-1]
    return f"{first}^" if has(f"{first}^") else None


def check_range(base: str) -> int:
    revs = ["HEAD"]
    f = floor()
    if f:
        revs.append(f"^{f}")
    if has(base):
        revs.append(f"^{base}")
    code, out = git("rev-list", *revs)
    if code != 0:
        print("commit subjects: git rev-list failed", file=sys.stderr)
        return 1
    bad = 0
    for sha in out.split():
        _, message = git("log", "-1", "--format=%B", sha)
        why = too_long(message)
        if why:
            print(f"commit subjects: {sha[:10]}: {why}: {subject(message)[:80]}...", file=sys.stderr)
            bad += 1
    if bad:
        print(
            f"commit subjects: {bad} commit(s) with a subject over {LIMIT} characters. "
            "Write a short subject and the detail in the body (git commit --amend, or rebase to reword).",
            file=sys.stderr,
        )
        return 1
    return 0


def main(argv: list[str]) -> int:
    if argv[:1] == ["--message"]:
        if len(argv) != 2:
            print("usage: commit-subjects.py --message FILE", file=sys.stderr)
            return 2
        with open(argv[1], encoding="utf-8", errors="replace") as f:
            why = too_long(f.read())
        if why:
            print(
                f"commit-msg: refusing the commit: {why}. "
                "Write a subject of 72 characters or fewer, a blank line, then the detail in the body.",
                file=sys.stderr,
            )
            return 1
        return 0
    base = argv[0] if argv else os.environ.get("GP_COMMIT_BASE", "")
    return check_range(base)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
