#!/usr/bin/env python3
"""The rules the theme skill and docs/theme-kit.md must say, read from their
words (GitHub issue 193: a test of the repo's words is a lint, not a Rust
test, so a doc edit runs only the lint). They were tests of
crates/gp-mcp/src/prompts.rs until 2026-12-17.

- Step 9 is done by the ship check: the maker names the tools in
  theme/made-from.txt (`made-with TOOL...` or `made-with none`), its Done
  when is `gp theme look check ... --ship`, and it says gp registry publish
  runs the same check (row theme-skill-step-9-ship-check).
- A deny list only for an original game: a ported game's words file has
  none, which gp refuses (row theme-skill-deny-only-made-here).
- What goes to an image model differs by game: an original game's theme
  sends only our own files, a ported game's may send a small piece of the
  original's sprites (`gp theme generate --enhance`), its characters
  enhanced on the enhance model's default and unturned; the skill and
  docs/theme-kit.md say each by game (row stale-theme-prose).

    scripts/check/skill-rules.py [--root DIR]

Exit 0 when every rule is said, 1 with each one that isn't.
"""

import sys
from pathlib import Path

SKILL = "skills/theme-generation/SKILL.md"
KIT = "docs/theme-kit.md"


def body(text):
    """The text without its front matter."""
    if text.startswith("---\n"):
        end = text.find("\n---\n", 4)
        if end >= 0:
            return text[end + 5:].lstrip("\n")
    return text


def section(text, head):
    """The section from `head` to the next `## `, without the head."""
    start = text.find(head)
    if start < 0:
        return None
    rest = text[start + len(head):]
    end = rest.find("\n## ")
    return rest if end < 0 else rest[:end]


def step9(skill):
    out = []
    start = skill.find("## 9. ")
    if start < 0:
        return ["the theme skill has no step 9"]
    rest = skill[start:]
    end = rest.find("\n## ", 1)
    s9 = rest if end < 0 else rest[:end]
    if not all(w in s9 for w in ["theme/made-from.txt", "made-with TOOL", "made-with none"]):
        out.append("step 9 doesn't have the maker name the tools in theme/made-from.txt")
    done = next((l for l in s9.splitlines() if l.startswith("Done when") or l.startswith("- Done when")), None)
    if done is None:
        out.append("step 9 has no Done when line")
    elif not ("gp theme look check" in done and "--ship" in done):
        out.append(f"step 9's Done when isn't the ship check: {done}")
    if not ("gp registry publish" in s9 and "same check" in s9):
        out.append("step 9 doesn't say gp registry publish runs the same check")
    return out


def deny_list(skill):
    out = []
    deny = lambda t: [l for l in t.splitlines() if "deny" in l]
    for l in deny(skill):
        if "original game" not in l:
            out.append(f"a line on the deny list doesn't keep it to an original game: {l}")
    rules = section(skill, "## The owner's rules")
    if rules is None or not any("ported game" in l and "no `deny` list" in l for l in deny(rules)):
        out.append("the owner's rules don't say a ported game's words file has no deny list")
    s4 = section(skill, "## 4. ")
    if s4 is None or not any("original game" in l and "ported game's has none" in l for l in deny(s4)):
        out.append("step 4 doesn't keep the deny list to an original game")
    return out


def what_is_sent(skill, kit):
    out = []
    rules = section(skill, "## The owner's rules") or ""
    sent = next((l for l in rules.splitlines() if "image model" in l), None)
    if sent is None:
        out.append("the owner's rules say nothing of what goes to an image model")
    else:
        for w in ["original game", "ported game", "small piece", "--enhance"]:
            if w not in sent:
                out.append(f"the rule on what is sent lacks `{w}`: {sent}")
    s6 = section(skill, "## 6. ")
    if s6 is None:
        return out + ["the theme skill has no step 6"]
    paras = s6.split("\n\n")
    para = lambda key: next((p for p in paras if key in p), None)
    board = para("style board")
    if board is None or not board.startswith("Order for an original game"):
        out.append("step 6's paragraph on the style board isn't the order for an original game")
    ported = para("ported game (one with a `roms.toml`)")
    if ported is None:
        out.append("step 6 has no paragraph on a ported game (one with a `roms.toml`)")
    else:
        for w in ["--enhance", "--character", "seedream5.5 by default", "`--rotate` stays 0"]:
            if w not in ported:
                out.append(f"step 6's ported game lacks `{w}`")
    for l in s6.splitlines():
        if "gen4_image_turbo" in l and "original game" not in l:
            out.append(f"turbo isn't kept to an original game: {l}")
    if "never an image reference for new art" in kit:
        out.append(f"{KIT} still says the local part is never sent, for every game")
    local = next((l for l in kit.splitlines() if l.startswith("| The local part |")), None)
    at = kit.find("### What is sent")
    sent_kit = None
    if at >= 0:
        rest = kit[at:]
        end = rest.find("\n### Tests")
        sent_kit = rest if end < 0 else rest[:end]
    for what, text in [("the local part", local), ("What is sent", sent_kit)]:
        if text is None:
            out.append(f"{KIT} has no {what}")
            continue
        for w in ["original game", "ported game", "256"]:
            if w not in text:
                out.append(f"{KIT}'s {what} lacks `{w}`")
    return out


def main(argv):
    root = Path(__file__).resolve().parents[2]
    if "--root" in argv:
        root = Path(argv[argv.index("--root") + 1]).resolve()
    skill = body((root / SKILL).read_text())
    kit = (root / KIT).read_text()
    bad = step9(skill) + deny_list(skill) + what_is_sent(skill, kit)
    if bad:
        for b in bad:
            print(f"skill-rules: {b}", file=sys.stderr)
        return 1
    print("skill-rules: the theme skill and docs/theme-kit.md say their rules")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
