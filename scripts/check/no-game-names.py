#!/usr/bin/env python3
"""gp's code names no ported game and no theme of one (GitHub issues 85
and 290).

The names are in game-names.txt beside this file; with $GP_GAMES_DIR set,
each folder of it holding a model.toml is added, and each folder under its
themes/ (NAME-src is NAME; kit is the theme kit). A name matches with a
dash, an underscore or nothing between its words in any capitals, and with
a space in capitals only (Title Case or UPPER CASE), and only as a word
of its own or a part of a camel-case one.

Code is every file of the repo, tracked or not ignored, but the words:
docs/, site/ and the *.md at the root may name a game as an example, and
the check counts their lines and prints the count. third_party/ is
upstream's and is not read. game-names.txt and this file are exempt.

A line of code that names one fails the check, named FILE:LINE, unless
game-names.txt's known section lists its file and the name; those are
printed as known.

    scripts/check/no-game-names.py [--root DIR] [--self-test]

Exit 0 when the code names none, 1 with each line that does, 2 on a usage
error.
"""

import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
LIST = "scripts/check/game-names.txt"
SELF = "scripts/check/no-game-names.py"
WORDS = ("docs/", "site/")
SKIPPED = ("third_party/",)


def read_list(path):
    """The names and the known lines (FILE, NAME, REASON) of a list file."""
    names, known, in_known = [], [], False
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line == "# known:":
                in_known = True
                continue
            if not line or line.startswith("#"):
                continue
            if in_known:
                parts = line.split(None, 2)
                if len(parts) < 3:
                    raise ValueError(f"{path}: a known line is FILE NAME REASON: {line}")
                known.append(tuple(parts))
            else:
                names.append(line.lower())
    return names, known


def games_dir_names(games):
    """The games of a games checkout and their themes' names."""
    out = []
    if not games or not os.path.isdir(games):
        return out
    for g in sorted(os.listdir(games)):
        if not os.path.isfile(os.path.join(games, g, "model.toml")):
            continue
        out.append(g)
        themes = os.path.join(games, g, "themes")
        if os.path.isdir(themes):
            for t in sorted(os.listdir(themes)):
                if t == "kit" or not os.path.isdir(os.path.join(themes, t)):
                    continue
                t = t.removesuffix("-src")
                if t not in out:
                    out.append(t)
    return out


def pattern(names):
    """One pattern for every spelling of every name."""
    alts = []
    for n in sorted(set(names), key=len, reverse=True):
        words = n.split("-")
        alts.append("(?i:" + "[-_]?".join(map(re.escape, words)) + ")")
        if len(words) > 1:
            alts.append(" ".join(re.escape(w.capitalize()) for w in words))
            alts.append(" ".join(re.escape(w.upper()) for w in words))
    # A name stands alone: no letter or digit on either side, but for a
    # word joined in camel case (turnipsTheme, LastCallLook).
    before = "(?:(?<![A-Za-z0-9])|(?<=[a-z])(?=[A-Z]))"
    after = "(?:(?![A-Za-z0-9])|(?<=[a-z])(?=[A-Z]))"
    return re.compile(before + "(?:" + "|".join(alts) + ")" + after)


def files(root):
    """The repo's files: tracked or not ignored, else every file under root."""
    try:
        out = subprocess.run(
            ["git", "-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            capture_output=True, check=True,
        ).stdout.decode()
        listed = sorted(set(p for p in out.split("\0") if p))
    except (OSError, subprocess.CalledProcessError):
        listed = []
        for d, dirs, fs in os.walk(root):
            dirs[:] = [x for x in dirs if x not in (".git", "node_modules", "target")]
            for f in fs:
                listed.append(os.path.relpath(os.path.join(d, f), root))
        listed.sort()
    return listed


def is_words(rel):
    return rel.startswith(WORDS) or ("/" not in rel and rel.endswith(".md"))


def run(root, extra_names=()):
    """(failures, known hits, words lines) of the repo at root."""
    names, known = read_list(os.path.join(root, LIST))
    pat = pattern(names + list(extra_names))
    fails, knowns, words = [], [], 0
    for rel in files(root):
        if rel in (LIST, SELF) or rel.startswith(SKIPPED):
            continue
        path = os.path.join(root, rel)
        if not os.path.isfile(path):
            continue
        try:
            with open(path, "rb") as f:
                data = f.read()
        except OSError:
            continue
        if b"\0" in data[:8192]:
            continue
        text = data.decode("utf-8", "replace")
        for i, line in enumerate(text.splitlines(), 1):
            m = pat.search(line)
            if not m:
                continue
            if is_words(rel):
                words += 1
                continue
            said = m.group(0).lower().replace("_", "-").replace(" ", "-")
            k = [r for f, n, r in known if f == rel and re.sub("[-_ ]", "", n) == re.sub("[-_ ]", "", said)]
            hit = f"{rel}:{i}: {line.strip()[:160]}"
            (knowns if k else fails).append(hit + (f"  (known: {k[0]})" if k else ""))
    return fails, knowns, words


def report(root, extra_names=()):
    fails, knowns, words = run(root, extra_names)
    for k in knowns:
        print(f"known  {k}")
    print(f"no-game-names: docs/, site/ and the root's *.md name a ported game or its theme on {words} lines (allowed as examples)")
    if fails:
        for f in fails:
            print(f)
        print(
            f"no-game-names: gp's code names a ported game or its theme on {len(fails)} lines above: "
            "use Moss Hop (moss-hop, its themes dusk, crt, paper) or a made-up name, and say "
            "\"a ported game\" in a comment that tells history (names in scripts/check/game-names.txt)",
            file=sys.stderr,
        )
        return 1
    print("no-game-names: gp's code, tests, scripts and checks name no ported game and no theme of one")
    return 0


def self_test():
    with tempfile.TemporaryDirectory() as d:
        os.makedirs(os.path.join(d, "scripts/check"))
        with open(os.path.join(d, LIST), "w") as f:
            f.write("tapper\nlast-call\n# known:\ncrates/known.rs tapper the board's ROM set\n")
        os.makedirs(os.path.join(d, "crates"))
        os.makedirs(os.path.join(d, "docs"))
        def put(rel, text):
            with open(os.path.join(d, rel), "w") as f:
                f.write(text)
        put("crates/a.rs", "// the last call of the day\nlet x = 1;\n")
        put("docs/a.md", "Last Call is a theme of a ported game.\nlast_call\n")
        put("README.md", "TAPPER\n")
        put("crates/known.rs", "match set { \"tapper\" => 1 }\n")
        fails, knowns, words = run(d)
        assert fails == [], fails
        assert words == 3, words
        assert len(knowns) == 1, knowns
        for planted in ("Last Call", "last-call", "LAST_CALL", "LastCall", "Tapper", "tapper_x", "lastCallLook"):
            put("crates/b.rs", f"// {planted}\n")
            fails, _, _ = run(d)
            assert len(fails) == 1 and fails[0].startswith("crates/b.rs:1:"), (planted, fails)
        for clean in ("tappers", "untapper", "the last call", "Last call", "QbATAPPERx", "TAPPERS"):
            put("crates/b.rs", f"// {clean}\n")
            fails, _, _ = run(d)
            assert fails == [], (clean, fails)
        put("crates/b.rs", "let a = \"dusk\";\n")
        put(SELF, "tapper\n")
        assert run(d)[0] == []
        assert run(d, ["dusk"])[0] != []
    print("no-game-names: self-test passed")
    return 0


def main(argv):
    root = os.path.normpath(os.path.join(HERE, "..", ".."))
    args = list(argv)
    if "--self-test" in args:
        return self_test()
    if args[:1] == ["--root"] and len(args) == 2:
        root = args[1]
    elif args:
        print("usage: scripts/check/no-game-names.py [--root DIR] [--self-test]", file=sys.stderr)
        return 2
    return report(root, games_dir_names(os.environ.get("GP_GAMES_DIR")))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
