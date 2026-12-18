#!/usr/bin/env python3
"""A demo video of whole clips, with a strip of the original gliding over the theme.

    python3 scripts/web/demo-rooms.py PLAN.toml STAGE     (record | sound | cut)

Where demo-cut.py cuts short shots with words over them, this joins long
recordings whole: each `clip` part is a corpus clip recorded on its first
pass (scripts/web/demo-record.mjs), shown as the theme's picture with a strip
of the original game, a quarter of the picture wide and full height, gliding
from side to side the whole time (half as wide over the clip frames a part
lists as `thin`, a bonus round). A `scene` part is a scene of the theme (a
credits roll) by its name, recorded with its tune from its first frame to its
end (scripts/web/demo-record-scene.mjs) and shown whole. A `card` part is a
still picture and a `recording` part a span of any other recording, shown
whole. The plan is docs/demo-video.md, "A video of whole clips".

record  records each clip and scene part whose recording is not there yet, two
        at a time.
sound   for a clip part with a `board` sound file (the game's own sound over
        the clip's frames, made outside this script), says how well the page's
        recording matches it and writes the parts under 0.75, or with
        6 s of no match at all, to WORK/board-sound.txt: the page has played levels without their tune
        (issue 258), and the cut takes those parts' sound from the board's.
cut     writes the video and WORK/plan.txt, the plan scripts/web/demo-sync-check.py
        reads.

The sound of a recording trails its picture by the lead the recorder logs
(GP_LEADS) plus 0.04 s, so each part's sound is taken that much later.
"""
import os
import subprocess
import sys
import tomllib
from concurrent.futures import ThreadPoolExecutor

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
RECORDER_LATE = 0.04
MATCH_FLOOR = 0.75


def die(msg):
    print(f"demo-rooms: {msg}", file=sys.stderr)
    sys.exit(2)


def strip_place(t, period, travel):
    """The strip's left edge t seconds into the video: from 0 to `travel` and back each `period` seconds."""
    return int(np.floor(travel * (0.5 - 0.5 * np.cos(2 * np.pi * t / period))))


def thin_spans(thin, start, frame_rate):
    """A part's thin stretches, given in clip frames, as seconds of the part cut from `start` seconds in."""
    out = []
    for a, b in thin:
        b = 1e9 if b is None else b / frame_rate - start
        if b > 0:
            out.append((max(a / frame_rate - start, 0.0), b))
    return out


def strip_filter(half, t0, period, thin):
    """The ffmpeg filters, from `[0:v]` trimmed to the part, that lay the strip over the theme's half.

    The recording's left half is the original and its right half the theme,
    each `half` wide. Returns the chain up to an open output (ends with a comma)."""
    wide, narrow = half // 4, half // 8
    travel = half - wide
    xw = f"floor({travel}*(0.5-0.5*cos(2*PI*(t+{t0:.3f})/{period})))"
    xn = f"({xw}+{(wide - narrow) // 2})"
    on = "+".join(f"between(t,{a:.2f},{b:.2f})" for a, b in thin) or "0"
    edge = "drawbox=x=0:y=0:w=4:h=ih:color=white:t=fill,drawbox=x=iw-4:y=0:w=4:h=ih:color=white:t=fill"
    return (f"format=gbrp,split[l][r];[r]crop=iw/2:ih:iw/2:0[a];"
            f"[l]crop=iw/2:ih:0:0,split[b1][b2];[b1]crop=w={wide}:h=ih:x='{xw}':y=0,{edge}[sw];[b2]crop=w={narrow}:h=ih:x='{xn}':y=0,{edge}[sn];"
            f"[a][sw]overlay=x='{xw}':y=0:enable='not({on})'[a1];[a1][sn]overlay=x='{xn}':y=0:enable='{on}',")


def gray(path, start, dur):
    vf = f"crop=iw/2:ih:iw/2:0,fps=30:start_time=0,trim=start={start}:end={start + dur},setpts=PTS-STARTPTS,scale=128:120,format=gray"
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-an", "-vf", vf, "-f", "rawvideo", "-"], check=True, stdout=subprocess.PIPE).stdout
    return np.frombuffer(raw, dtype=np.uint8).reshape(-1, 120, 128).astype(np.float32)


def duration(path):
    # A recording has no length in its header: its last packet's time.
    out = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts_time", "-of", "csv=p=0", path],
                         capture_output=True, text=True).stdout.split()
    return float(out[-1].strip(","))


def width(path):
    out = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width", "-of", "csv=p=0", path],
                         capture_output=True, text=True).stdout.strip()
    return int(out)


def first_drawn(path):
    """Seconds into a recording at which its room is drawn (its first second can be black), plus a fifth."""
    h = gray(path, 0.0, 5.0).mean((1, 2))
    ok = h > 0.8 * float(np.median(h[90:150]))
    return next((i for i in range(15, 90) if ok[i:i + 10].all()), 30) / 30 + 0.2


def spectro(f):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", f, "-vn", "-af", "aresample=8000:async=1000:first_pts=0", "-ac", "1", "-f", "s16le", "-"],
                         stdout=subprocess.PIPE).stdout
    x = np.frombuffer(raw, dtype=np.int16).astype(np.float32)
    n, h = 512, 80
    return np.log1p(np.array([np.abs(np.fft.rfft(x[i:i + n] * np.hanning(n))) for i in range(0, len(x) - n, h)])[:, 3:130])


def corr(a, b):
    a = a - a.mean()
    b = b - b.mean()
    return float((a * b).sum() / np.sqrt((a * a).sum() * (b * b).sum() + 1e-9))


def rms(f, a0, a1):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-ss", str(max(0, a0)), "-t", str(a1 - a0), "-i", f, "-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"],
                         stdout=subprocess.PIPE).stdout
    x = np.frombuffer(raw, dtype=np.int16).astype(np.float32)
    return float(np.sqrt((x ** 2).mean())) + 1e-6


class Plan:
    def __init__(self, path):
        self.dir = os.path.dirname(os.path.abspath(path))
        p = tomllib.load(open(path, "rb"))
        self.url, self.theme = p.get("url"), p.get("theme")
        self.out, self.work = self.at(p["out"]), self.at(p["work"])
        self.size = p.get("size", [3840, 2160])
        self.period = p.get("strip_period", 48)
        self.frame_rate = p.get("frame_rate", 30)
        self.mbit = str(p.get("mbit", 80))
        self.browser = p.get("browser")
        self.parts = p.get("part", [])
        if not self.parts:
            die("the plan has no [[part]]")
        for n, part in enumerate(self.parts):
            kinds = [k for k in ("card", "clip", "scene", "recording") if k in part]
            if len(kinds) != 1:
                die(f"part {n + 1} must be one of card, clip, scene or recording")
            part["kind"], part["name"] = kinds[0], f"part-{n + 1:02d}"
        os.makedirs(self.work, exist_ok=True)

    def at(self, path):
        return os.path.join(self.dir, os.path.expanduser(path))

    def clips(self):
        return [p for p in self.parts if p["kind"] == "clip"]

    def recorded(self):
        """The parts this script records: clips and scenes."""
        return [p for p in self.parts if p["kind"] in ("clip", "scene")]

    def key(self, part):
        """A recorded part's name in the work folder: its clip's id, or scene-NAME."""
        return part["clip"] if part["kind"] == "clip" else f"scene-{part['scene']}"

    def rec(self, part):
        return f"{self.work}/{self.key(part)}.webm"

    def lead(self, part):
        vals = sorted(float(line.split()[1]) for line in open(f"{self.work}/{self.key(part)}.leads"))
        return vals[len(vals) // 2] + RECORDER_LATE


def record_command(plan, part, out):
    """The recorder's command for a clip part (demo-record.mjs, the clip whole) or a scene part (demo-record-scene.mjs)."""
    if part["kind"] == "scene":
        return ["node", "scripts/web/demo-record-scene.mjs", plan.url, part["scene"], plan.theme, out]
    return ["node", "scripts/web/demo-record.mjs", plan.url, part["clip"], "0", str(part["frames"] - 1), plan.theme, out]


def record(plan, part):
    out, key = plan.rec(part), plan.key(part)
    env = dict(os.environ, GP_LEADS=f"{plan.work}/{key}.leads", GP_MBIT=plan.mbit, GP_FIRST_PASS="1")
    if plan.browser:
        env["GP_BROWSER"] = os.path.expanduser(plan.browser)
    for _ in range(3):
        r = subprocess.run(record_command(plan, part, out), cwd=REPO, env=env, capture_output=True, text=True)
        # A page not set up when the recording starts gives a small file of the page's bar alone;
        # a scene's recorder says NOT WHOLE and exits 1 for a scene it didn't record start to end.
        if part["kind"] == "scene" and r.returncode == 0:
            break
        if part["kind"] == "clip" and "recording " in r.stdout and os.path.exists(out) and os.path.getsize(out) > 5_000_000:
            break
    open(f"{plan.work}/{key}.log", "w").write(r.stdout + r.stderr)
    return key, ((r.stdout + r.stderr).strip().splitlines() or ["no output"])[-1][:110]


def stage_record(plan):
    todo = [p for p in plan.recorded() if not os.path.exists(plan.rec(p))]
    for p in plan.recorded():
        if p not in todo:
            print(plan.key(p), "is recorded already:", plan.rec(p))
    with ThreadPoolExecutor(2) as ex:
        for key, last in ex.map(lambda p: record(plan, p), todo):
            print(key, last, flush=True)


def match(plan, part):
    """How well the page's recording of a clip matches the game's own board sound over the same frames."""
    x, y = spectro(plan.at(part["board"])), spectro(plan.rec(part))
    m = min(len(x), len(y)) - 320
    vals = [corr(x[k:k + 300], y[k + 4:k + 304]) for k in range(0, m, 300)]
    return part["clip"], float(np.median(vals)), [round(v, 1) for v in vals]


def stage_sound(plan):
    with_board = [p for p in plan.clips() if "board" in p]
    bad = []
    with ThreadPoolExecutor(4) as ex:
        for clip, mid, vals in ex.map(lambda p: match(plan, p), with_board):
            print(f"{clip}: the page's sound matches the board's at {mid:.2f}", vals)
            # Under the floor as a whole, or two 3 s windows running with no
            # match at all (the page silent while the board plays: the space
            # bar's first 15 s on 2026-12-11, in a part that matched at 0.80).
            if mid < MATCH_FLOOR or any(a < 0.2 and b < 0.2 for a, b in zip(vals, vals[1:])):
                bad.append(clip)
    open(f"{plan.work}/board-sound.txt", "w").write(" ".join(bad) + "\n")
    print("clips whose sound the cut takes from the board:", bad or "none")


def encode(plan, job):
    name, src, strip, start, end, late, board = job
    W, H = plan.size
    v = f"[0:v]fps=30:start_time=0,trim=start={start}:end={end},setpts=PTS-STARTPTS,"
    if strip:
        v += strip_filter(width(src) // 2, strip[0], plan.period, strip[1])
    ins = ["-i", src] + (["-i", board] if board else [])
    if board:
        # How much later the recording's sound is than the board's, to 0.01 s:
        # the board's is then taken that much earlier than the recording's,
        # at the recording's loudness.
        xa, xb = spectro(board), spectro(src)
        n0 = min(len(xa), len(xb)) // 2
        seg = xa[n0:n0 + 2500]
        back = max(range(-10, 31), key=lambda k: corr(seg, xb[n0 + k:n0 + k + len(seg)])) / 100
        print(f"{name}: the recording's sound is {back:.2f} s later than the board's")
        gain = rms(src, start + late, end + late) / rms(board, start + late - back, end + late - back)
        fa = f"[1:a]aresample=48000,atrim=start={start + late - back}:end={end + late - back},asetpts=PTS-STARTPTS,volume={gain:.4f},apad[a]"
    else:
        fa = f"[0:a]aresample=48000:async=1000:first_pts=0,atrim=start={start + late}:end={end + late},asetpts=PTS-STARTPTS,apad[a]"
    fc = v + f"pad={W}:{H}:(ow-iw)/2:(oh-ih)/2:black,format=yuv420p[v];" + fa
    out = f"{plan.work}/{name}.mp4"
    subprocess.run(["ffmpeg", "-v", "error", "-y", *ins, "-filter_complex", fc, "-map", "[v]", "-map", "[a]", "-shortest",
                    "-c:v", "h264_videotoolbox", "-b:v", "45M", "-g", "30", "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2",
                    "-video_track_timescale", "30000", out], check=True)
    d = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=duration", "-of", "csv=p=0", out],
                       capture_output=True, text=True).stdout.strip()
    return name, float(d)


def card(plan, part):
    W, H = plan.size
    out, seconds = f"{plan.work}/{part['name']}.mp4", part.get("seconds", 7)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-loop", "1", "-t", str(seconds), "-i", plan.at(part["card"]), "-f", "lavfi", "-t", str(seconds),
                    "-i", "anullsrc=r=48000:cl=stereo", "-vf", f"fps=30,scale={W}:{H},format=yuv420p", "-c:v", "h264_videotoolbox",
                    "-b:v", "45M", "-g", "30", "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2", "-shortest",
                    "-video_track_timescale", "30000", out], check=True)
    return part["name"], float(seconds)


def stage_cut(plan):
    bs = f"{plan.work}/board-sound.txt"
    patched = set(open(bs).read().split()) if os.path.exists(bs) else set()
    jobs, done = {}, {}
    t = 0.0
    for part in plan.parts:
        name = part["name"]
        if part["kind"] == "card":
            t += part.get("seconds", 7)
        elif part["kind"] == "clip":
            src = plan.rec(part)
            s0, e0 = first_drawn(src), duration(src) - 0.2
            thin = thin_spans([(ab[0], ab[1] if len(ab) > 1 else None) for ab in part.get("thin", [])], s0, plan.frame_rate)
            board = plan.at(part["board"]) if part["clip"] in patched else None
            jobs[name] = (name, src, (t, thin), s0, e0, plan.lead(part), board)
            t += e0 - s0
        elif part["kind"] == "scene":
            # The scene's recording is its first frame to its last: shown
            # whole, its sound taken the recorder's lead later.
            src = plan.rec(part)
            s0, e0 = part.get("start", 0.0), part.get("end") or duration(src)
            jobs[name] = (name, src, None, s0, e0, plan.lead(part), None)
            t += e0 - s0
        else:
            src = plan.at(part["recording"])
            s0, e0 = part.get("start", 0.0), part.get("end") or duration(src)
            jobs[name] = (name, src, None, s0, e0, part.get("sound_late", 0.0), None)
            t += e0 - s0
    with ThreadPoolExecutor(5) as ex:
        done.update(ex.map(lambda j: encode(plan, j), jobs.values()))
    for part in plan.parts:
        if part["kind"] == "card":
            done.update([card(plan, part)])
    t = 0.0
    lines = []
    with open(f"{plan.work}/list.txt", "w") as f:
        for part in plan.parts:
            name = part["name"]
            f.write(f"file '{plan.work}/{name}.mp4'\n")
            if name in jobs:
                _, src, strip, s, e, late, _ = jobs[name]
                lines.append(f"{t:.3f} {src} {1 if strip else 0} {s:.3f} {done[name]:.3f} {late:.3f}")
            print(f"{int(t // 60)}:{t % 60:05.2f} {name} {part.get('clip') or part.get('scene') or part.get('card') or part.get('recording')} {done[name]:.2f} s")
            t += done[name]
    open(f"{plan.work}/plan.txt", "w").write("\n".join(lines) + "\n")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", f"{plan.work}/list.txt", "-c", "copy", "-movflags", "+faststart", plan.out], check=True)
    print("wrote", plan.out, f"{t:.1f} s; the sync test's plan is {plan.work}/plan.txt")


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[2] not in ("record", "sound", "cut"):
        die("usage: demo-rooms.py PLAN.toml record|sound|cut")
    {"record": stage_record, "sound": stage_sound, "cut": stage_cut}[sys.argv[2]](Plan(sys.argv[1]))
