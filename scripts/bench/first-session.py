#!/usr/bin/env python3
"""A fresh agent session, one sentence, and what it did first (issues 381, 345).

It starts Claude Code with nothing but gp's MCP server and a copy of a game,
in a home of its own (GP_HOME), says one sentence and writes down every tool
call with the second it was made. It is the test of whether a session learns
gp before it plans: run by hand, never by `just check`, because every run is
a real session on the account that is signed in.

    scripts/bench/first-session.py --gp target/debug/gp --game DIR \
        --out RUNS/r1 --say "rebuild this game properly in gp"

    --where in     the session opens in the copy's own folder (default)
    --where above  it opens in a folder that holds the copy
    --where home   the copy is in $GP_HOME/work/mcp and the session opens
                   in an empty folder
    --summary N    summarize the context early, at N tokens (100000 or more)
    --serve PORT   run a gp serve for the run's home on PORT while it lasts,
                   as a person's machine has, so the game has a page to play
    --minutes M    end the session after M minutes (default 30)
    --dry          print the command and start nothing

It writes OUT/events.jsonl (each line of the session's stream with `t`, the
seconds since the start), OUT/calls.txt (the tool calls in order) and
OUT/summary.json. It judges nothing: the calls are read by whoever reports.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

GP_TOOL = "mcp__gp__"
WRITES = {"Write", "Edit", "NotebookEdit"}


def short(v, n=220):
    s = v if isinstance(v, str) else json.dumps(v, sort_keys=True)
    s = " ".join(s.split())
    return s if len(s) <= n else s[: n - 1] + "…"


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--gp", required=True)
    a.add_argument("--game", required=True)
    a.add_argument("--out", required=True)
    a.add_argument("--say", required=True)
    a.add_argument("--where", choices=["in", "above", "home"], default="in")
    a.add_argument("--summary", type=int)
    a.add_argument("--serve", type=int)
    a.add_argument("--minutes", type=float, default=30)
    a.add_argument("--name", default="old_game")
    a.add_argument("--dry", action="store_true")
    o = a.parse_args()

    gp = Path(o.gp).resolve()
    out = Path(o.out).resolve()
    if out.exists():
        sys.exit(f"{out} is there already: each run has a folder of its own")
    home, bin_dir, here = out / "home", out / "bin", out / "here"
    for d in (home, bin_dir, here):
        d.mkdir(parents=True)
    (bin_dir / "gp").symlink_to(gp)
    if o.where == "home":
        copy, cwd = home / "work" / "mcp" / o.name, here
    elif o.where == "above":
        copy, cwd = here / o.name, here
    else:
        copy, cwd = here / o.name, here / o.name
    copy.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(o.game, copy, symlinks=True, ignore=shutil.ignore_patterns(".git", "target"))

    env = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE_CODE_", "CLAUDECODE", "CLAUDE_PID", "AI_AGENT", "GP_"))}
    env["GP_HOME"] = str(home)
    env["PATH"] = f"{bin_dir}:{env['PATH']}"
    servers = {"mcpServers": {"gp": {"command": str(gp), "args": ["mcp"], "env": {"GP_HOME": str(home)}}}}
    config = out / "mcp.json"
    config.write_text(json.dumps(servers, indent=2))
    cmd = [
        "claude", "-p", o.say,
        "--output-format", "stream-json", "--verbose",
        "--mcp-config", str(config), "--strict-mcp-config",
        "--setting-sources", "project",
        "--permission-mode", "bypassPermissions",
        "--no-session-persistence",
    ]
    if o.summary:
        cmd += ["--autocompact", str(o.summary)]
    if o.dry:
        print("in", cwd)
        print(" ".join(cmd))
        return

    serve = None
    if o.serve:
        log = open(out / "serve.txt", "w")
        serve = subprocess.Popen([str(gp), "serve", "--port", str(o.serve), "--games", str(here)], cwd=here, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log)
        time.sleep(5)

    start = time.time()
    p = subprocess.Popen(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=open(out / "stderr.txt", "w"), text=True)
    ended = {"by": "itself"}

    def stop():
        ended["by"] = f"the {o.minutes:g} minute limit"
        p.terminate()

    timer = threading.Timer(o.minutes * 60, stop)
    timer.start()
    calls, summaries, init, result = [], [], None, None
    with open(out / "events.jsonl", "w") as events, open(out / "calls.txt", "w") as text:
        for line in p.stdout:
            t = round(time.time() - start, 1)
            try:
                m = json.loads(line)
            except ValueError:
                continue
            m["t"] = t
            events.write(json.dumps(m) + "\n")
            events.flush()
            kind = m.get("type")
            if kind == "system" and m.get("subtype") == "init":
                init = {k: m.get(k) for k in ("model", "mcp_servers", "tools", "plugins", "slash_commands", "agents")}
            elif kind == "system" and "compact" in str(m.get("subtype")):
                summaries.append(t)
                text.write(f"{t:8.1f}  -- the context was summarized --\n")
            elif kind == "assistant":
                for c in m.get("message", {}).get("content", []):
                    if c.get("type") == "tool_use":
                        calls.append({"t": t, "tool": c["name"], "input": c.get("input", {})})
                        text.write(f"{t:8.1f}  {c['name']}  {short(c.get('input', {}))}\n")
                    elif c.get("type") == "text" and c.get("text", "").strip():
                        text.write(f"{t:8.1f}  says: {short(c['text'], 400)}\n")
                text.flush()
            elif kind == "result":
                result = {k: m.get(k) for k in ("subtype", "is_error", "num_turns", "duration_ms", "total_cost_usd", "result")}
    p.wait()
    timer.cancel()
    if serve:
        serve.terminate()

    def first(pred):
        return next((c["t"] for c in calls if pred(c)), None)

    def is_gp(c):
        if c["tool"].startswith(GP_TOOL):
            return True
        return c["tool"] == "Bash" and "gp " in str(c["input"].get("command", ""))

    summary = {
        "say": o.say,
        "where": o.where,
        "summary_at": o.summary,
        "ended_by": ended["by"],
        "seconds": round(time.time() - start, 1),
        "model": (init or {}).get("model"),
        "servers": (init or {}).get("mcp_servers"),
        "plugins": (init or {}).get("plugins"),
        "calls": len(calls),
        "first_call": calls[0]["tool"] if calls else None,
        "first_gp_call_s": first(is_gp),
        "first_write_s": first(lambda c: c["tool"] in WRITES),
        "first_plan_s": first(lambda c: c["tool"] in ("ExitPlanMode", "TodoWrite", "TaskCreate")),
        "summaries_s": summaries,
        "result": result,
    }
    (out / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps({k: v for k, v in summary.items() if k != "result"}, indent=2))


if __name__ == "__main__":
    main()
