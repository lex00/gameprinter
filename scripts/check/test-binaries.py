#!/usr/bin/env python3
"""The workspace's tests, each test binary a process of its own, several at once.

    test-binaries.py --logs DIR [--profile P] [--cargo CARGO] [--jobs N] [--serial FILE]
                     [--parts FILE] [--shard I/N] [--times FILE] [--timing FILE]
    test-binaries.py --split N [--times FILE] < NAMES

`cargo test` runs the test binaries one after another, so its length is
their sum. This builds them once (`cargo test --workspace --no-run`), then
runs each binary cargo built as its own process, up to N at once, and the
doctests as one more run (`cargo test --workspace --doc`), which holds one of
the N places. `just test` runs it.

How many at once: --jobs, else $GP_TEST_JOBS, else the machine's cores less a
quarter of them, and never under 2. A binary named in the --serial file (one
name a line, `#` starts a comment) never runs beside another binary named
there: they share something a test can't have twice. The binaries that took
longest in the last run here (DIR/times.tsv) start first.

A binary runs exactly as cargo would run it. Cargo is asked once what it
would run (the step test-plan): `cargo test --workspace --tests` with this
script as the runner of every target (`target.'cfg(all())'.runner`), which
runs no test and writes down the binary, the folder and the whole
environment cargo started it with (the package's folder, CARGO_MANIFEST_DIR
and the rest of cargo's variables, the toolchain's, the library path). Each
binary is then started in that folder with that environment and `--quiet`.
A binary's name is PACKAGE for a library's unit tests and PACKAGE.TARGET for
a binary's unit tests or a file under tests/, the package named by its
folder.

What it prints, all on stdout: `check-step: test-compile S s` for the build
and `check-step: test-plan S s` for the question, then for each binary as it
ends `check-step: tests/NAME S s`, with ` (failed)` after it and the binary's
whole output before it when it failed (scripts/check/step.sh's line). Each binary's output is kept in
DIR/NAME.log. Every binary runs to its end whatever fails. It exits 1 naming
every failed binary.

Every test runs exactly once, and this fails when that can't be shown:
- the binaries run are the binaries cargo built: the artifacts the build's
  JSON marks as tests and the binaries cargo handed the runner are the same
  files, and each was started once and ended;
- each binary ran what it lists: its `passed`, `failed`, `ignored` and
  `measured` add up to its `--list`'s count, with none filtered out.
The doctests are checked by their run's exit alone.

A binary in parts: a line `NAME PREFIX...` of the --parts file (`#` starts a
comment) runs the binary NAME as several processes at once in place of one:
a part for each PREFIX, the tests it lists whose names start with it (a test
goes to the first PREFIX that fits), and a last part with the rest. The
tests of one binary share its threads, and some slow each other in one
process. A part is the run NAME.KofN: the binary started with `--exact` and
the names of its tests. The parts are cut from the binary's `--list` and
held, before any starts, to be every listed test exactly once; each part
must then run as many tests as it was given, with exactly the other parts'
tests filtered out. A part with no test is left out, and a binary all of
whose tests fall in one part runs whole. A NAME that is no test binary fails
the run. Not with --shard, whose parts are cut by kept names.

A shard: with --shard I/N the build and the question are the same, and of
the runs (the binaries and the doctests) only part I of N is run here; the
other parts are other machines', each with its own --shard. GitHub's check
runs the tests that way, a part a job (.github/workflows/check.yml). The
parts are split() of the runs' names: a function of the names, N and the
--times file alone (NAME, a tab, seconds a line, `#` starts a comment:
scripts/check/test-times.tsv, kept in the repo, never a machine's own
times.tsv), so every machine that built the same commit cuts the same
parts. The longest run goes to the part with the least in it so far, a run
with no time kept counting as one second. Every run is in exactly one part
whatever the names and the times: the script holds the parts it cut to
that before it starts anything, and prints the hash of the whole list, the
same in every part of one commit. With --shard the checks above are of
this part's runs. --split N reads names from stdin, a line each, and
prints each as `I`, a tab, `NAME`, with no cargo: what a test reads.

The timing lane (GitHub issue 193): a test named in the --timing file (a
line `BINARY TEST`, TEST the test's name or the end of it after `::`, `#`
starts a comment) measures time or waits on another process, and failed
on a busy machine with nothing wrong. It is skipped in its binary's run
(`--skip`, and the run must filter out exactly those) and run after every
other run has ended, one test at a time with nothing beside it, as
`BINARY.TEST`; one that fails is run once more, and passes when the second
run does (`(passed on its retry)` is printed). A line that names no test of
its binary, or a test of a binary in parts, fails the run. With --shard a
test goes with its binary's shard.
"""

import argparse
import hashlib
import json
import os
import re
import signal
import subprocess
import sys
import threading
import time

RESULT = re.compile(
    r"^test result: (\S+)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out"
)
# The lines `cargo -q` leaves out.
QUIET = re.compile(
    r"^\s*(Compiling|Finished|Fresh|Blocking|Building|Running|Executable|Locking|Downloading|Downloaded)\b"
)
DOCTESTS = "doctests"
# Where the runner writes what cargo handed it.
RECORD = "GP_TEST_RECORD"


def say(text):
    print(text, flush=True)


def record(exe):
    """The runner: writes down what cargo would run and runs nothing."""
    env = dict(os.environ)
    out = env.pop(RECORD)
    line = json.dumps({"exe": exe, "cwd": os.getcwd(), "env": env})
    with open(out, "a", encoding="utf-8") as f:
        f.write(line + "\n")


def jobs_of(arg):
    """How many binaries run at once, and where the number came from."""
    if arg is not None:
        return max(1, arg), "--jobs"
    env = os.environ.get("GP_TEST_JOBS", "").strip()
    if env:
        if not env.isdigit() or int(env) < 1:
            sys.exit(f"tests: GP_TEST_JOBS={env} is not a count of 1 or more")
        return int(env), "GP_TEST_JOBS"
    cores = os.cpu_count() or 2
    return max(2, cores - max(1, cores // 4)), f"{cores} cores less a quarter"


def serial_names(path):
    if not path or not os.path.isfile(path):
        return []
    names = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            name = line.split("#", 1)[0].strip()
            if name:
                names.append(name)
    return names


def kept_times(path):
    """The seconds kept for each run in the --times file."""
    out = {}
    if not path:
        return out
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.split("#", 1)[0].rstrip()
            name, tab, secs = line.partition("\t")
            if not tab:
                continue
            try:
                out[name.strip()] = float(secs)
            except ValueError:
                sys.exit(f"tests: {path}: {secs!r} is no number of seconds")
    return out


def weight(times, name):
    """What a run counts for in a part: its kept seconds, else one."""
    secs = times.get(name, 1.0)
    return secs if secs > 0 else 1.0


def split(names, times, n):
    """The names in n parts, each name in exactly one.

    The longest by `times` first (the same length by name), each to the
    part with the least so far, the first such part. Nothing else is read,
    so the same names, times and n give the same parts on any machine.
    """
    if n < 1:
        raise ValueError("no parts")
    if len(set(names)) != len(names):
        raise ValueError("a name is there twice")
    parts = [[] for _ in range(n)]
    load = [0.0] * n
    for name in sorted(names, key=lambda x: (-weight(times, x), x)):
        i = min(range(n), key=lambda k: (load[k], k))
        parts[i].append(name)
        load[i] += weight(times, name)
    return parts


def shard_of(arg):
    """--shard's I and N."""
    m = re.fullmatch(r"(\d+)/(\d+)", arg or "")
    if not m or not 1 <= int(m.group(1)) <= int(m.group(2)):
        sys.exit(f"tests: --shard {arg} is not I/N with I from 1 to N")
    return int(m.group(1)), int(m.group(2))


def held(parts, names):
    """Whether the parts are the names, each once."""
    flat = [name for part in parts for name in part]
    return sorted(flat) == sorted(names) and len(set(flat)) == len(flat)


def step(name, start, ok=True):
    say(f"check-step: {name} {time.monotonic() - start:.1f} s" + ("" if ok else " (failed)"))


def build(cargo, profile):
    """Builds the tests; gives the artifacts cargo's JSON marks as tests."""
    cmd = [cargo, "test", "--workspace", "--profile", profile, "--no-run",
           "--message-format=json-render-diagnostics"]
    start = time.monotonic()
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                         errors="replace")

    def read_err():
        for line in p.stderr:
            if not QUIET.match(line):
                say(line.rstrip("\n"))

    t = threading.Thread(target=read_err)
    t.start()
    built = []
    for line in p.stdout:
        if not line.startswith("{"):
            continue
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if (m.get("reason") == "compiler-artifact" and m.get("executable")
                and (m.get("profile") or {}).get("test")):
            built.append(m)
    rc = p.wait()
    t.join()
    if rc != 0:
        step("test-compile", start, False)
        say("tests: the tests didn't build")
        sys.exit(rc or 1)
    step("test-compile", start)
    return built


def plan(cargo, profile, logs):
    """What cargo would run: each test binary with its folder and environment."""
    out = os.path.join(logs, "plan.jsonl")
    if os.path.exists(out):
        os.remove(out)
    runner = [sys.executable, "-I", "-B", os.path.abspath(__file__), "--record"]
    # `--tests` is every target cargo test runs but the doctests, and builds
    # nothing the build above didn't.
    cmd = [cargo, "test", "-q", "--workspace", "--profile", profile, "--tests",
           "--config", "target.'cfg(all())'.runner=" + json.dumps(runner)]
    start = time.monotonic()
    env = dict(os.environ)
    env[RECORD] = out
    o = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                       stderr=subprocess.STDOUT, text=True, errors="replace")
    if o.returncode != 0:
        sys.stdout.write(o.stdout)
        step("test-plan", start, False)
        say("tests: cargo didn't say what it would run")
        sys.exit(o.returncode or 1)
    step("test-plan", start)
    plans = {}
    if os.path.isfile(out):
        with open(out, encoding="utf-8") as f:
            for line in f:
                r = json.loads(line)
                key = os.path.realpath(r["exe"] if os.path.isabs(r["exe"])
                                       else os.path.join(r["cwd"], r["exe"]))
                if key in plans:
                    say(f"tests: cargo would run {r['exe']} twice")
                    sys.exit(1)
                plans[key] = r
    return plans


def named(built):
    """Each artifact as {name, exe, package}; the names are unique."""
    out = []
    for m in built:
        target = m.get("target") or {}
        package = os.path.basename(os.path.dirname(m.get("manifest_path") or ""))
        kinds = target.get("kind") or []
        if "lib" in kinds or "rlib" in kinds or "proc-macro" in kinds or "cdylib" in kinds:
            name = package
        else:
            name = f"{package}.{target.get('name')}"
        out.append({"name": name, "exe": os.path.realpath(m["executable"]), "package": package,
                    "kind": (kinds or ["test"])[0]})
    seen = {}
    for b in out:
        seen.setdefault(b["name"], []).append(b)
    for same in seen.values():
        if len(same) > 1:
            for b in same:
                b["name"] = f"{b['name']}.{b['kind']}"
    names = [b["name"] for b in out]
    twice = sorted({n for n in names if names.count(n) > 1})
    if twice:
        say(f"tests: two test binaries are both named {', '.join(twice)}")
        sys.exit(1)
    return out


def names_listed(b):
    """The tests the binary lists, by name, or None and why it can't say."""
    try:
        o = subprocess.run([b["exe"], "--list", "--format", "terse"], cwd=b["cwd"], env=b["env"],
                           stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace")
    except OSError as e:
        return None, f"it can't be run: {e}"
    if o.returncode != 0:
        return None, f"its --list exited {o.returncode}: {o.stderr.strip()[-300:]}"
    return [l.rsplit(": ", 1)[0] for l in o.stdout.splitlines()
            if l.endswith((": test", ": benchmark"))], ""


def listed(b):
    """How many tests the binary lists, or why it can't say."""
    names, why = names_listed(b)
    return (None if names is None else len(names)), why


def parts_named(path):
    """The --parts file: each binary named there with its prefixes, in order."""
    out = {}
    if not path or not os.path.isfile(path):
        return out
    with open(path, encoding="utf-8") as f:
        for line in f:
            words = line.split("#", 1)[0].split()
            if not words:
                continue
            if len(words) < 2 or words[0] in out or len(set(words[1:])) != len(words) - 1:
                sys.exit(f"tests: {path}: `{line.strip()}` is not a binary's name, once, "
                         "and one or more prefixes, each once")
            out[words[0]] = words[1:]
    return out


def timing_named(path):
    """The --timing file: each binary named there with the tests it names."""
    out = {}
    if not path or not os.path.isfile(path):
        return out
    with open(path, encoding="utf-8") as f:
        for line in f:
            words = line.split("#", 1)[0].split()
            if not words:
                continue
            if len(words) != 2:
                sys.exit(f"tests: {path}: `{line.strip()}` is not a binary's name and one test's")
            out.setdefault(words[0], []).append(words[1])
    return out


def timing_tests(names, wanted):
    """The binary's tests (`names`, its --list) each of `wanted` names: the
    test of that name or whose name ends `::NAME`. None and the name when
    one names no test or several."""
    out = []
    for w in wanted:
        hit = [n for n in names if n == w or n.endswith("::" + w)]
        if len(hit) != 1:
            return None, w
        out.append(hit[0])
    return out, ""


def cut(names, prefixes):
    """The names in len(prefixes) + 1 parts: for each prefix the names that
    start with it and with no prefix before it, then the rest."""
    parts = [[] for _ in range(len(prefixes) + 1)]
    for name in names:
        at = next((i for i, p in enumerate(prefixes) if name.startswith(p)), len(prefixes))
        parts[at].append(name)
    return parts


def counts(log):
    """The sums of the log's `test result:` lines, or None when it has none."""
    got = None
    with open(log, encoding="utf-8", errors="replace") as f:
        for line in f:
            m = RESULT.match(line)
            if m:
                nums = [int(x) for x in m.groups()[1:]]
                got = nums if got is None else [a + b for a, b in zip(got, nums)]
    return got


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "--record":
        record(sys.argv[2])
        return
    ap = argparse.ArgumentParser()
    ap.add_argument("--logs")
    ap.add_argument("--profile", default="dev")
    ap.add_argument("--cargo", default="cargo")
    ap.add_argument("--jobs", type=int)
    ap.add_argument("--serial")
    ap.add_argument("--parts")
    ap.add_argument("--shard")
    ap.add_argument("--times")
    ap.add_argument("--timing")
    ap.add_argument("--split", type=int)
    a = ap.parse_args()

    if a.split is not None:
        names = [l.strip() for l in sys.stdin if l.strip()]
        try:
            parts = split(names, kept_times(a.times), a.split)
        except ValueError as e:
            sys.exit(f"tests: --split {a.split}: {e}")
        for i, part in enumerate(parts):
            for name in part:
                say(f"{i + 1}\t{name}")
        return
    if not a.logs:
        ap.error("--logs is required")
    shard = shard_of(a.shard) if a.shard else None
    if shard and a.parts:
        sys.exit("tests: --parts is not for a shard, whose parts are cut by the kept names")

    jobs, why_jobs = jobs_of(a.jobs)
    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, lambda *_: sys.exit(143))
    a.logs = os.path.abspath(a.logs)
    os.makedirs(a.logs, exist_ok=True)
    for f in os.listdir(a.logs):
        if f.endswith(".log"):
            os.remove(os.path.join(a.logs, f))

    bins = named(build(a.cargo, a.profile))
    if not bins:
        say("tests: cargo built no test binary")
        sys.exit(1)
    # What cargo built as tests and what it would run must be the same files.
    plans = plan(a.cargo, a.profile, a.logs)
    built = {b["exe"] for b in bins}
    if built != set(plans):
        only_built = sorted(os.path.basename(e) for e in built - set(plans))
        only_run = sorted(os.path.basename(e) for e in set(plans) - built)
        say("tests: the test binaries cargo built are not the ones it would run: "
            f"built and not run {only_built or 'none'}, run and not built {only_run or 'none'}")
        sys.exit(1)
    for b in bins:
        b["cwd"], b["env"] = plans[b["exe"]]["cwd"], plans[b["exe"]]["env"]

    serial = serial_names(a.serial)
    unknown = sorted(set(serial) - {b["name"] for b in bins})
    if unknown:
        say(f"tests: {a.serial} names {', '.join(unknown)}, which cargo built no test binary for")
        sys.exit(1)

    last = {}
    times_file = os.path.join(a.logs, "times.tsv")
    if os.path.isfile(times_file):
        with open(times_file, encoding="utf-8") as f:
            for line in f:
                name, _, secs = line.rstrip("\n").partition("\t")
                try:
                    last[name] = float(secs)
                except ValueError:
                    pass
    # A binary named in the --parts file runs as its parts, each a run.
    in_parts = parts_named(a.parts)
    unknown = sorted(set(in_parts) - {b["name"] for b in bins})
    if unknown:
        say(f"tests: {a.parts} names {', '.join(unknown)}, which cargo built no test binary for")
        sys.exit(1)
    # The timing lane's tests, cut out of their binaries' runs.
    in_timing = timing_named(a.timing)
    unknown = sorted(set(in_timing) - {b["name"] for b in bins})
    if unknown:
        say(f"tests: {a.timing} names {', '.join(unknown)}, which cargo built no test binary for")
        sys.exit(1)
    both = sorted(set(in_timing) & set(in_parts))
    if both:
        say(f"tests: {', '.join(both)} is in parts and has tests in the timing lane: one or the other")
        sys.exit(1)
    timed = []
    runs = []
    for b in bins:
        b = dict(b, serial=b["name"] in serial)
        if b["name"] in in_timing:
            names, why = names_listed(b)
            if names is None:
                say(f"tests: {b['name']}'s timing tests can't be found: {why}")
                sys.exit(1)
            tests, bad = timing_tests(names, in_timing[b["name"]])
            if tests is None:
                say(f"tests: {a.timing}: {b['name']} has no one test named {bad}")
                sys.exit(1)
            # Skipped by name in the binary's own run, which must filter out
            # exactly the tests those names reach.
            reach = [n for n in names if any(t in n for t in tests)]
            b = dict(b, skip=tests, skipped=len(reach), lists=len(names))
            for t in tests:
                timed.append(dict(b, name=f"{b['name']}.{t}", test=t, serial=True))
        if b["name"] not in in_parts:
            runs.append(b)
            continue
        names, why = names_listed(b)
        if names is None:
            say(f"tests: {b['name']} can't be cut in parts: {why}")
            sys.exit(1)
        parts = cut(names, in_parts[b["name"]])
        if not held(parts, names):
            say(f"tests: the parts of {b['name']} are not the {len(names)} tests it lists, each once")
            sys.exit(1)
        parts = [p for p in parts if p]
        if len(parts) < 2:
            runs.append(b)
            continue
        say(f"tests: {b['name']} runs as {len(parts)} parts at once, of "
            + ", ".join(str(len(p)) for p in parts) + f" of its {len(names)} tests")
        for k, part in enumerate(parts):
            runs.append(dict(b, name=f"{b['name']}.{k + 1}of{len(parts)}", part=part,
                             others=len(names) - len(part)))
    names = [r["name"] for r in runs]
    if len(set(names)) != len(names):
        say("tests: two runs have one name: " + ", ".join(sorted({n for n in names if names.count(n) > 1})))
        sys.exit(1)
    runs.append({"name": DOCTESTS, "exe": None, "serial": False})
    # A shard runs its part of the runs and leaves the rest to the others.
    whole = len(runs)
    if shard:
        names = [r["name"] for r in runs]
        times = kept_times(a.times)
        parts = split(names, times, shard[1])
        if not held(parts, names):
            say(f"tests: the {shard[1]} parts are not the {whole} runs, each once")
            sys.exit(1)
        mine = parts[shard[0] - 1]
        runs = [r for r in runs if r["name"] in mine]
        timed = [t for t in timed if any(r.get("exe") == t["exe"] for r in runs)]
        digest = hashlib.sha256("\n".join(sorted(names)).encode()).hexdigest()[:12]
        say(f"tests: shard {shard[0]}/{shard[1]}: {len(runs)} of the {whole} runs "
            f"(the whole list is {digest}, the same in every shard of this commit); "
            "kept seconds a shard: "
            + ", ".join(f"{sum(weight(times, n) for n in p):.0f}" for p in parts))
        say(f"tests: shard {shard[0]}/{shard[1]} runs: {', '.join(mine) or 'nothing'}")
    # A binary with no time on record is new: it goes first, in cargo's order.
    runs.sort(key=lambda r: -last.get(r["name"], float("inf")))

    if shard:
        what = (f"{sum(1 for r in runs if r['exe'])} test binaries"
                + (" and the doctests" if DOCTESTS in mine else ""))
    else:
        what = (f"{len(bins)} test binaries"
                + (f" ({len(runs) - 1} runs)" if len(runs) - 1 != len(bins) else "")
                + " and the doctests")
    say(f"tests: {what}, {jobs} at once ({why_jobs})"
        + (f"; one at a time among themselves: {', '.join(serial)}" if serial else ""))

    started = {}
    done = []
    running = []
    pending = list(runs)
    t0 = time.monotonic()

    def start(r):
        log = os.path.join(a.logs, r["name"] + ".log")
        r["log"] = log
        if r["exe"] is None:
            cmd = [a.cargo, "test", "-q", "--workspace", "--profile", a.profile, "--doc"]
            cwd, env = None, None
            r["want"], r["why"] = None, ""
        elif "part" in r:
            cmd = [r["exe"], "--quiet", "--exact"] + r["part"]
            cwd, env = r["cwd"], r["env"]
            r["want"], r["why"] = len(r["part"]), ""
        elif "test" in r:
            cmd = [r["exe"], "--quiet", "--exact", r["test"]]
            cwd, env = r["cwd"], r["env"]
            r["want"], r["why"] = 1, ""
        else:
            cmd = [r["exe"], "--quiet"]
            for t in r.get("skip", []):
                cmd += ["--skip", t]
            cwd, env = r["cwd"], r["env"]
            if "skip" in r:
                r["want"], r["why"] = r["lists"] - r["skipped"], ""
            else:
                r["want"], r["why"] = listed(r)
        started[r["name"]] = started.get(r["name"], 0) + 1
        r["t"] = time.monotonic()
        with open(log, "wb") as out:
            try:
                r["p"] = subprocess.Popen(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                          stdout=out, stderr=subprocess.STDOUT)
            except OSError as e:
                r["p"], r["why"] = None, f"it can't be run: {e}"

    def end(r, rc):
        r["secs"] = time.monotonic() - r["t"]
        got = counts(r["log"]) if os.path.isfile(r["log"]) else None
        r["got"] = got
        why = ""
        if rc != 0:
            why = r["why"] or f"exit {rc}"
        elif r["exe"] is not None:
            if r["want"] is None:
                why = r["why"]
            elif got is None:
                why = "it printed no `test result:` line"
            elif "part" in r and (got[4] != r["others"] or got[0] + got[1] + got[2] + got[3] != r["want"]):
                why = (f"it was given {r['want']} tests by name, the other parts {r['others']}, and ran "
                       f"{got[0]} passed, {got[1]} failed, {got[2]} ignored, {got[3]} measured, "
                       f"{got[4]} filtered out")
            elif "test" in r and (got[0] + got[1] + got[2] + got[3] != 1):
                why = (f"it was given 1 test by name and ran {got[0]} passed, {got[1]} failed, "
                       f"{got[2]} ignored, {got[3]} measured")
            elif "skip" in r and "test" not in r and (got[4] != r["skipped"] or got[0] + got[1] + got[2] + got[3] != r["want"]):
                why = (f"it lists {r['lists']} tests, {r['skipped']} of them for the timing lane, and ran "
                       f"{got[0]} passed, {got[1]} failed, {got[2]} ignored, {got[3]} measured, "
                       f"{got[4]} filtered out")
            elif "part" not in r and "test" not in r and "skip" not in r and (got[4] != 0 or got[0] + got[1] + got[2] + got[3] != r["want"]):
                why = (f"it lists {r['want']} tests and ran {got[0]} passed, {got[1]} failed, "
                       f"{got[2]} ignored, {got[3]} measured, {got[4]} filtered out")
        r["failed"] = why
        if why:
            say(f"tests: {r['name']} failed ({why}); its output:")
            if os.path.isfile(r["log"]):
                with open(r["log"], encoding="utf-8", errors="replace") as f:
                    sys.stdout.write(f.read())
                sys.stdout.flush()
            say(f"check-step: tests/{r['name']} {r['secs']:.1f} s (failed)")
        else:
            say(f"check-step: tests/{r['name']} {r['secs']:.1f} s")
        done.append(r)

    try:
        while pending or running:
            i = 0
            while i < len(pending) and len(running) < jobs:
                r = pending[i]
                if r["serial"] and any(o["serial"] for o in running):
                    i += 1
                    continue
                pending.pop(i)
                start(r)
                if r["p"] is None:
                    end(r, 127)
                else:
                    running.append(r)
            for r in list(running):
                rc = r["p"].poll()
                if rc is not None:
                    running.remove(r)
                    end(r, rc)
            if running:
                time.sleep(0.02)
    finally:
        for r in running:
            r["p"].kill()

    # The timing lane: each test alone, after every other run, with one
    # retry when it fails.
    if timed:
        say(f"tests: the timing lane, one at a time: {', '.join(t['name'] for t in timed)}")
    for t in timed:
        for attempt in (1, 2):
            start(t)
            if t["p"] is None:
                rc = 127
            else:
                rc = t["p"].wait()
            first = attempt == 1
            if rc == 0 or not first:
                if not first and rc == 0:
                    say(f"tests: {t['name']} (passed on its retry)")
                started[t["name"]] = 1
                end(t, rc)
                break
            say(f"tests: {t['name']} failed once (exit {rc}); running it again, alone")

    with open(times_file, "w", encoding="utf-8") as f:
        for r in done:
            f.write(f"{r['name']}\t{r['secs']:.1f}\n")

    # Each binary cargo built was started once and ended, and nothing else ran.
    want = sorted([r["name"] for r in runs] + [t["name"] for t in timed])
    ran = sorted(r["name"] for r in done)
    if ran != want or any(n != 1 for n in started.values()):
        say(f"tests: the binaries run are not the binaries cargo built: built {len(want)}, "
            f"ended {len(ran)}; not run {sorted(set(want) - set(ran)) or 'none'}, "
            f"run more than once {sorted(n for n, k in started.items() if k != 1) or 'none'}")
        sys.exit(1)

    total = [0, 0, 0, 0, 0]
    for r in done:
        if r.get("got"):
            total = [x + y for x, y in zip(total, r["got"])]
    secs = time.monotonic() - t0
    longest = sorted(done, key=lambda r: -r["secs"])[:5]
    say("tests: the longest: " + ", ".join(f"{r['name']} {r['secs']:.1f} s" for r in longest))
    failed = [r for r in done if r["failed"]]
    if failed:
        for r in failed:
            say(f"tests: {r['name']} failed ({r['failed']}); the end of its output, kept whole in {r['log']}:")
            if os.path.isfile(r["log"]):
                with open(r["log"], encoding="utf-8", errors="replace") as f:
                    for line in [l for l in f.read().splitlines() if l.strip()][-12:]:
                        say(line)
        say(f"tests: {len(failed)} of {len(done)} runs failed: " + ", ".join(r["name"] for r in failed))
        sys.exit(1)
    say(f"tests: {what} passed in {secs:.1f} s: "
        f"{total[0]} passed, {total[2]} ignored"
        + (f" (shard {shard[0]}/{shard[1]}; the other shards run the other "
           f"{whole - len(runs)} runs)" if shard else ""))


if __name__ == "__main__":
    main()
