#!/usr/bin/env python3
"""Every gp command the repo's words name is one gp has (GitHub issue 185).

Reads each backticked `gp ...` span, and each line of a fenced code block
that starts with `gp `, in docs/ (docs/guides/ with it), skills/, plugin/,
the site's pages (site/src/content/) and AGENTS.md. The words after `gp`
must lead through gp's command tree: a group's next word is one of its
subcommands, and the first word is a command's. With the commands' flags
at hand (`--commands FILE`, the JSON of `gp --json self commands`, or a gp
to run as $GP_CHECK_BIN or `--gp GP`), each `--flag` in the span is one of
the command's own or a global flag. Without them (a push of words alone,
where nothing is built), the commands are read from CLI.md, which `gp self
docs --check` holds to gp's tree in the full check, and the hidden ones
CLI.md leaves out from the list of what reaches each command
(crates/gp-cli/src/cli_reach.rs), and flags aren't held.

It also holds every format word a doc names (`gp-art 1`, `gp-element 1`)
to one the code reads: the same words in a source file under crates/. And
every file of gp's code a doc names (`crates/gp-cli/src/gate.rs`,
`serve/runner.rs`, a bare `gate.rs`) to one the repo has: a name no file
of the repo ends with is a deleted file, refused even as history (GitHub
issue 291). Not held: a sentence that names game-printer, whose files are
the old repo's; a game's hook crate (`ext/...`, `games/...`), which is in
the games checkout; and the dated reads of game-printer's tree
([`FILE_RECORDS`]).

Planned work lives in GitHub issues: a doc names no command gp lacks, and
links the issue instead.

    scripts/check/gp-commands.py [--commands FILE | --gp GP] [--root DIR] [FILE...]

Exit 0 when every name holds, 1 with each one that doesn't (FILE:LINE: the
span: why), 2 on a usage error. `--self-test` runs its own checks.
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

# Commands gp has today that an issue deletes later: the check passes on
# them while they exist, and the issue's landing removes them from the words
# with the command. Each with the issue that deletes it.
TO_REMOVE_LATER = {}

# Commands deleted in epic #170 (no longer in the tree), for the record:
# the words were cut with them. A doc that names one fails like any other.
DELETED = [
    "tool gate",
    "loop train",
    "loop hand-in",
    "loop hand-out",
    "theme pose land",
    "model gate",
    "theme character",
    "theme cast",
    "theme scenery",
    "theme steps",
    "theme picture propose",
    "theme picture list",
    "theme picture accept",
    "theme picture reject",
    "theme picture undo",
    "theme publish",
    "theme fetch",
    "theme list",
    # Issue 204's prune: commands nothing reached.
    "input-log fork",
    # Issue 276 (from 204): hidden commands only a guide, the site or a
    # skill named.
    "cycles readset",
    "capture schema",
    "capture impact",
    "host speed",
    "catalog",
    "game hash",
    "package hooks",
    "template pack",
    "template font",
    "template cites",
    "self path",
    "agent approve",
    "findings confirm",
    "interp odds",
    "sound decode",
    "sound render",
    "dataset gaps",
    "mechanic import",
    "mechanic compare",
    "mechanic clip-save",
    "sealed leaks",
    "theme schema",
    "theme style list",
    "theme style show",
    "theme formats",
    "theme verdict list",
    "theme verdict check",
    "theme grade files",
    "theme grade pose",
    "theme grade report",
    "theme element adopt-shipped",
    "theme actor lines",
    "theme actor behaviours",
    "theme pose figure-box",
    "theme approve",
    "findings list",
]

# Where the words are, from the repo's root.
SCAN = ["docs", "skills", "plugin", "site/src/content", "AGENTS.md"]
# Left out: docs/research/, the dated reports of what was found or
# proposed then, which name commands as they were (game-printer's, or
# planned); they are records, not how gp works now. docs/shape.md too:
# issue 116's landings as read on one day, its commands as they were then
# (its names of files are held, as below).
SKIP = ["docs/research/", "docs/shape.md"]
SUFFIXES = {".md", ".mdx", ".json", ".txt"}

# Docs whose file names are game-printer's tree as read on one day: the
# research reports, the step 3.1 inventory and the extraction plan kept as
# it was written. Their names of files are not held.
FILE_RECORDS = ["docs/research/", "docs/inventory.md", "docs/plan-extraction-process.md"]
# A file of Rust code a doc names: `crates/gp-cli/src/x.rs`, `serve/x.rs`,
# `../crates/gp-host/src/lib.rs` or a bare `x.rs`.
RUST_FILE = re.compile(r"(?<![\w./-])((?:\.\.?/)*(?:[\w-][\w.-]*/)*[\w-]+\.rs)\b")
# A path into a game's hook crate, which lives in the games checkout.
GAME_CODE = ("ext/", "games/")

# The format words a doc may name: `gp-NAME N`.
FORMAT = re.compile(r"`(gp-[a-z][a-z0-9-]*) (\d+)`")

GLOBALS = {"json", "help", "version", "quiet", "verbose"}


def is_word(w):
    return bool(re.fullmatch(r"[a-z][a-z0-9-]*", w))


class Tree:
    """gp's commands: each runnable path with its flags (None when not
    known), and every group (a proper prefix of a path)."""

    def __init__(self, commands, globals_=None):
        self.flags = dict(commands)
        self.groups = set()
        for p in self.flags:
            parts = p.split(" ")
            for i in range(1, len(parts)):
                self.groups.add(" ".join(parts[:i]))
        self.globals = set(GLOBALS) | set(globals_ or [])

    @classmethod
    def from_json(cls, v):
        cmds = {}
        for c in v.get("commands", []):
            cmds[c["path"]] = {a["long"] for a in c.get("args", []) if a.get("long")}
        t = cls(cmds)
        t.groups |= {g["path"] for g in v.get("groups", [])}
        return t

    @classmethod
    def from_cli_md(cls, text, reach=""):
        """The commands CLI.md lists, and the hidden ones it leaves out,
        from the rows of crates/gp-cli/src/cli_reach.rs (`reach`)."""
        paths = re.findall(r"^\| `gp ([^`]+)` \|", text, re.M)
        paths += re.findall(r'^\s*r\(\s*"([a-z][a-z0-9 -]*)",', reach, re.M)
        return cls({p: None for p in paths})

    def known(self, path):
        return path in self.flags or path in self.groups


# A line that says one of these names a command as history, not as one
# gp has: "`gp sound export` was removed on 2026-11-13", "game-printer's
# `gp capture start`". Its spans are not held.
HISTORY = ("removed", "game-printer")
# A line that links the GitHub issue planning what it names (`#185`,
# issue 185, an issues/185 address): planned work lives in issues, and the
# doc names it with its link.
ISSUE = re.compile(r"(#\d{1,4}\b|[Ii]ssue \d{1,4}\b|/issues/\d+)")


def spans(text):
    """Each (line, words) a text names gp with: a backticked `gp ...`, or a
    code block's line that starts with `gp `; not on a line of history
    ([`HISTORY`])."""
    out = []
    fenced = False
    for n, line in enumerate(text.splitlines(), 1):
        s = line.strip()
        if (any(h in line for h in HISTORY) or ISSUE.search(line)) and not s.startswith("```"):
            continue
        if s.startswith("```"):
            fenced = not fenced
            continue
        if fenced:
            s = s.lstrip("$ ").strip()
            if s.startswith("gp "):
                out.append((n, s[3:]))
            continue
        for m in re.finditer(r"`gp ([^`]+)`", line):
            out.append((n, m.group(1)))
    return out


def faults(words, tree):
    """What is wrong with the words after one `gp`: a command gp hasn't, or
    a flag the command hasn't (when the tree knows its flags)."""
    # A quoted value is one value, whatever it holds (`--clip-agent
    # "claude --model sonnet"`).
    toks = re.sub(r'"[^"]*"|\'[^\']*\'', "VALUE", words).split()
    out = []
    path = []
    i = 0
    # Global flags before the command (`gp --json corpus score`).
    while i < len(toks) and toks[i].startswith("-"):
        i += 1
    while i < len(toks):
        w = toks[i].rstrip(",.;:)'\"")
        if not is_word(w):
            break
        cand = " ".join(path + [w])
        if tree.known(cand) or w == "help":
            path.append(w)
            i += 1
            continue
        here = " ".join(path)
        if not path or (here in tree.groups and here not in tree.flags):
            out.append(f"gp {cand}: no such command")
        break
    if out or not path:
        return out
    here = " ".join(path)
    own = tree.flags.get(here)
    if own is None:
        return out
    for t in toks[i:]:
        if t.lstrip("[(").startswith("--"):
            f = t.lstrip("[(")[2:].split("=")[0].rstrip(",.;:)'\"]|")
            if f and f not in own and f not in tree.globals:
                out.append(f"gp {here} --{f}: gp {here} takes no --{f}")
    return out


def files(root, named):
    if named:
        return [root / f for f in named]
    out = []
    for s in SCAN:
        p = root / s
        if p.is_file():
            out.append(p)
        elif p.is_dir():
            for f in sorted(p.rglob("*")):
                rel = f.relative_to(root).as_posix()
                if any(rel.startswith(k) for k in SKIP) and any(rel.startswith(k) for k in FILE_RECORDS):
                    continue
                if f.is_file() and f.suffix in SUFFIXES and "node_modules" not in f.parts:
                    out.append(f)
    return out


def code_text(root):
    parts = []
    for f in sorted((root / "crates").rglob("*.rs")):
        if "target" in f.parts:
            continue
        parts.append(f.read_text(errors="replace"))
    return "\n".join(parts)


def rust_files(root):
    """Every .rs file of the repo, as a path from its root."""
    out = set()
    for d, dirs, fs in os.walk(root):
        dirs[:] = [x for x in dirs if x not in ("target", "node_modules", ".git", ".claude")]
        for f in fs:
            if f.endswith(".rs"):
                out.add((Path(d) / f).relative_to(root).as_posix())
    return out


def missing_files(text, doc, root, code):
    """Each (line, name) of a Rust file `text` names that the repo hasn't:
    `doc` is the text's path from the root, `code` [`rust_files`]."""
    names = {c.rsplit("/", 1)[-1] for c in code}
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        for sentence in re.split(r"(?<=[.!?])\s+", line):
            if "game-printer" in sentence:
                continue
            for m in RUST_FILE.finditer(sentence):
                w = m.group(1)
                if w.startswith(GAME_CODE):
                    continue
                if w.startswith("."):
                    ok = (root / Path(doc).parent / w).resolve().is_file()
                elif "/" in w:
                    ok = w in code or any(c.endswith("/" + w) for c in code)
                else:
                    ok = w in names
                if not ok:
                    out.append((n, w))
    return out


def check(root, tree, named=()):
    bad = []
    code = None
    rs = None
    for f in files(root, named):
        try:
            text = f.read_text(errors="replace")
        except OSError:
            continue
        rel = f.relative_to(root) if f.is_absolute() else f
        record = any(rel.as_posix().startswith(k) for k in SKIP)
        for n, words in [] if record else spans(text):
            for why in faults(words, tree):
                bad.append(f"{rel}:{n}: `gp {words}`: {why}")
        for n, line in enumerate([] if record else text.splitlines(), 1):
            for m in FORMAT.finditer(line):
                if code is None:
                    code = code_text(root)
                word = f"{m.group(1)} {m.group(2)}"
                if word not in code:
                    bad.append(f"{rel}:{n}: `{word}`: no source file under crates/ reads this format word")
        if not any(rel.as_posix().startswith(k) for k in FILE_RECORDS):
            if rs is None:
                rs = rust_files(root)
            for n, w in missing_files(text, rel.as_posix(), root, rs):
                bad.append(f"{rel}:{n}: `{w}`: no file of the repo is this; say what the code does now")
    return bad


def load_tree(root, args):
    if "--commands" in args:
        v = json.loads(Path(args[args.index("--commands") + 1]).read_text())
        return Tree.from_json(v)
    gp = None
    if "--gp" in args:
        gp = args[args.index("--gp") + 1]
    elif os.environ.get("GP_CHECK_BIN") and Path(os.environ["GP_CHECK_BIN"]).is_file():
        gp = os.environ["GP_CHECK_BIN"]
    if gp:
        out = subprocess.run([gp, "--json", "self", "commands"], capture_output=True, text=True, check=True)
        return Tree.from_json(json.loads(out.stdout))
    reach = root / "crates/gp-cli/src/cli_reach.rs"
    return Tree.from_cli_md(
        (root / "CLI.md").read_text(), reach.read_text() if reach.is_file() else ""
    )


def self_test(root):
    tree = Tree(
        {"corpus score": {"run", "reuse"}, "model gate": {"patch", "dry-run"}, "serve": {"port"}},
    )
    assert faults("corpus score g --run g", tree) == [], "a command gp has"
    assert faults("--json corpus score g", tree) == [], "a global flag first"
    assert faults("serve --port 7796", tree) == []
    assert faults("corpus", tree) == [], "a group alone"
    assert faults("frobnicate it", tree) == ["gp frobnicate: no such command"], "a made-up command"
    assert faults("corpus scroe g", tree) == ["gp corpus scroe: no such command"]
    assert faults("corpus score g --rnu g", tree) == ["gp corpus score --rnu: gp corpus score takes no --rnu"]
    assert faults("corpus score GAME", tree) == [], "a placeholder"
    md = Tree.from_cli_md("| `gp corpus score` | x |\n| `gp serve` | y |\n")
    assert faults("corpus score g --anything", md) == [], "no flags known from CLI.md"
    assert faults("corpus prune", md) == ["gp corpus prune: no such command"]
    hid = Tree.from_cli_md("| `gp serve` | y |\n", '    r("store gc", Gp, "x.rs"),\n')
    assert faults("store gc", hid) == [], "a hidden command, from cli_reach.rs"
    got = spans("Run `gp corpus score g` and `gp-cli`.\n```sh\n$ gp serve --port 1\n```\n")
    assert got == [(1, "corpus score g"), (3, "serve --port 1")], got
    assert spans("`gp sound export` was removed on 2026-11-13.\n") == [], "history"
    assert spans("`gp scene find` is planned (#39).\n") == [], "an issue's link"
    for name in TO_REMOVE_LATER:
        assert name not in DELETED
    code = {"crates/gp-cli/src/serve/runner.rs", "crates/gp-host/src/lib.rs"}
    assert missing_files("`crates/gp-cli/src/serve/runner.rs`, `serve/runner.rs`, `runner.rs:40`.\n", "docs/a.md", root, code) == [], "files the repo has"
    assert missing_files("`crates/gp-cli/src/gate.rs`\nthe gate (`gate.rs`, removed in #195)\n`cli/serve/runner.rs`\n", "docs/a.md", root, code) == [
        (1, "crates/gp-cli/src/gate.rs"),
        (2, "gate.rs"),
        (3, "cli/serve/runner.rs"),
    ], "a deleted file, even named as history"
    assert missing_files("game-printer's `gate.rs` held it. The `gate.rs` did not.\n", "docs/a.md", root, code) == [(1, "gate.rs")], "game-printer's sentence alone"
    assert missing_files("The hook (`ext/src/sound.rs`, `games/g/ext/src/play.rs`).\n", "docs/a.md", root, code) == [], "a game's hook crate"
    assert missing_files("[it](../crates/gp-host/src/lib.rs) and [gone](../crates/gp-host/src/gone.rs)\n", "docs/a.md", root, rust_files(root)) == [(1, "../crates/gp-host/src/gone.rs")], "a link from the doc"
    assert missing_files("https://docs.rs/serde and `serde_json`\n", "docs/a.md", root, code) == [], "no file named"
    print("gp-commands: self-test passed")


def main(argv):
    root = Path(__file__).resolve().parents[2]
    if "--root" in argv:
        root = Path(argv[argv.index("--root") + 1]).resolve()
    if "--self-test" in argv:
        self_test(root)
        return 0
    named = []
    skip = False
    for a in argv:
        if skip:
            skip = False
            continue
        if a in ("--commands", "--gp", "--root"):
            skip = True
            continue
        if a.startswith("-"):
            print(f"gp-commands: no option {a}", file=sys.stderr)
            return 2
        named.append(a)
    tree = load_tree(root, argv)
    for name, issue in TO_REMOVE_LATER.items():
        if not tree.known(name):
            print(f"gp-commands: gp {name} is gone ({issue}): take it off TO_REMOVE_LATER", file=sys.stderr)
            return 1
    bad = check(root, tree, named)
    if bad:
        print("\n".join(bad), file=sys.stderr)
        print(f"gp-commands: {len(bad)} name(s) of a command, flag or format gp doesn't have: fix the words or link the issue that plans it", file=sys.stderr)
        return 1
    print("gp-commands: every gp command, flag and format word the words name is gp's")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
