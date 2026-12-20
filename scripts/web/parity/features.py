#!/usr/bin/env python3
"""Makes the web parity check's made-up model (docs/web.md, "Parity"):
    scripts/web/parity/features.py TEMPLATE OUT

Copies the template's folder TEMPLATE to OUT, adds the `scenes` system to
its model's systems and appends scripts/web/parity/features.toml, a
made-up use of the scene, rule and counter features.
"""
import pathlib
import shutil
import sys


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(src, out)
    model = out / "model.toml"
    text = model.read_text()
    lines = text.split("\n")
    at = [i for i, line in enumerate(lines) if line.startswith("systems = [")]
    before = '"platformer.contact", '
    if len(at) != 1 or lines[at[0]].count(before) != 1 or '"scenes"' in lines[at[0]]:
        print(f"features: {model}'s systems aren't as expected", file=sys.stderr)
        return 2
    lines[at[0]] = lines[at[0]].replace(before, before + '"scenes", ')
    text = "\n".join(lines)
    more = pathlib.Path(__file__).with_name("features.toml").read_text()
    model.write_text(text + "\n" + more)
    return 0


if __name__ == "__main__":
    sys.exit(main())
