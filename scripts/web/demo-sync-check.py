#!/usr/bin/env python3
"""Check that a cut video's sound sits where its picture does.

    demo-sync-check.py VIDEO PLAN

PLAN is a text file, one part of the video a line:

    VIDEO_START SOURCE CROP SOURCE_START DURATION [SOUND_LATE]

VIDEO_START is where the part begins in VIDEO (seconds), SOURCE the recording
it was cut from (demo-record.mjs's webm), CROP 1 when the part shows the
recording's right half, SOURCE_START the recording time the part begins at,
DURATION the part's length. SOUND_LATE is how far the recording's own sound
trails its picture (0 when left out): the lead demo-record.mjs prints ("the
sound was queued ... ahead of its clock") plus the recorder's own 0.04 s
(GP_CLAP: the beep lands 0.04 s after the flash). The cut must take the
sound that much later from the recording, so the video's sound is with its
picture.

For a window near each part's start and one near its end, the script finds
where the video's picture sits in the recording and where the video's sound
sits in the recording. The picture must be the place the plan says and the
sound SOUND_LATE after it, within a frame and a half (0.05 s). A cut that moves the picture and not the sound (the
a ported game theme's longplay of 2026-12-10: 0.62 s at every level) fails here.

Needs ffmpeg and numpy. Exits 1 when a window fails.
"""
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import numpy as np

FPS = 30          # picture frames a second
HOP = 100         # sound feature frames a second
WIN = 10.0        # seconds of the video compared in a window
SLACK = 1.5       # seconds searched either side
TOL = 0.05        # seconds a picture or sound may sit from its place
BOX = "crop=2048:1920:(iw-2048)/2:(ih-1920)/2,"  # the game's screen inside the video's frame
SMALL = "scale=64:60,format=gray"


def run(args):
    return subprocess.run(["ffmpeg", "-v", "error", *args], check=True, stdout=subprocess.PIPE).stdout


def picture(path, start, dur, pre):
    # Frames on the clock of the file's own timestamps: a gap holds the frame before it.
    vf = f"{pre}fps={FPS}:start_time=0,trim=start={start}:end={start + dur},setpts=PTS-STARTPTS,{SMALL}"
    raw = run(["-i", path, "-an", "-vf", vf, "-f", "rawvideo", "-"])
    return np.frombuffer(raw, dtype=np.uint8).reshape(-1, 60, 64).astype(np.float32)


def sound(path, start, dur):
    af = f"aresample=8000:async=1000:first_pts=0,atrim=start={start}:end={start + dur},asetpts=PTS-STARTPTS"
    raw = run(["-i", path, "-vn", "-af", af, "-ac", "1", "-f", "s16le", "-"])
    x = np.frombuffer(raw, dtype=np.int16).astype(np.float32)
    n, h = 256, 8000 // HOP
    k = max(0, (len(x) - n) // h)
    idx = np.arange(n)[None, :] + h * np.arange(k)[:, None]
    return np.log1p(np.abs(np.fft.rfft(x[idx] * np.hanning(n), axis=1)))


def picture_place(v, s):
    """Seconds the video's picture sits after its place in the recording, and how sure."""
    pad = int(SLACK * FPS)
    n = min(len(v), len(s) - 2 * pad)
    if n < FPS:
        return None, "too short"
    if np.abs(np.diff(v[:n], axis=0)).mean() < 0.02:
        return None, "still picture"
    err = [float(np.abs(v[:n] - s[pad + lag: pad + lag + n]).mean()) for lag in range(-pad, pad + 1)]
    best = int(np.argmin(err))
    return -(best - pad) / FPS, f"diff {err[best]:.2f}"


def sound_place(v, s):
    pad = int(SLACK * HOP)
    n = min(len(v), len(s) - 2 * pad)
    if n < HOP:
        return None, "too short"
    a = v[:n] - v[:n].mean(0)
    if float((a * a).mean()) < 1e-3:
        return None, "silent"
    best, at = -2.0, 0
    for lag in range(-pad, pad + 1):
        b = s[pad + lag: pad + lag + n]
        b = b - b.mean(0)
        d = float(np.sqrt((a * a).sum() * (b * b).sum()))
        c = float((a * b).sum() / d) if d > 0 else 0.0
        if c > best:
            best, at = c, lag
    if best < 0.5:
        return None, f"no match ({best:.2f})"
    return -at / HOP, f"match {best:.2f}"


def window(video, part, off):
    vstart, src, crop, sstart, dur, _late = part
    pre = "crop=iw/2:ih:iw/2:0," if crop else ""
    s0 = sstart + off - SLACK
    lead = max(0.0, -s0)           # the recording has nothing before its start
    s0 = max(0.0, s0)
    vp = picture(video, vstart + off + lead, WIN - lead, BOX)
    sp = picture(src, s0, WIN - lead + 2 * SLACK, pre)
    va = sound(video, vstart + off + lead, WIN - lead)
    sa = sound(src, s0, WIN - lead + 2 * SLACK)
    return picture_place(vp, sp), sound_place(va, sa)


def main():
    video, plan = sys.argv[1], sys.argv[2]
    parts = []
    for line in open(plan):
        f = line.split()
        if not f or f[0].startswith("#"):
            continue
        parts.append((float(f[0]), f[1], f[2] == "1", float(f[3]), float(f[4]), float(f[5]) if len(f) > 5 else 0.0))
    jobs = []
    for p in parts:
        offs = [0.0] if p[4] < 2 * WIN + 2 else [0.0, p[4] - WIN - 0.5]
        for off in offs:
            jobs.append((p, off))
    with ThreadPoolExecutor(6) as ex:
        res = list(ex.map(lambda j: window(video, *j), jobs))
    bad = 0
    for (p, off), ((pv, pw), (sv, sw)) in zip(jobs, res):
        t = p[0] + off
        late = p[5]
        # Sound taken `late` further on in the recording reads here as -late.
        sv = None if sv is None else sv + late
        fails = [v for v in (pv, sv) if v is not None and abs(v) > TOL]
        apart = pv is not None and sv is not None and abs(pv - sv) > TOL
        verdict = "FAIL" if fails or apart else ("PASS" if pv is not None and sv is not None else "PASS (one side not measured)")
        if verdict == "FAIL":
            bad += 1
        show = lambda v, w: (f"{v:+.3f} s ({w})" if v is not None else f"not measured: {w}")
        print(f"{int(t // 60)}:{t % 60:04.1f} {p[1].split('/')[-1]:16s} picture {show(pv, pw)}  sound {show(sv, sw)}  {verdict}")
    print(f"{len(jobs) - bad} of {len(jobs)} windows in place" + ("" if not bad else f", {bad} FAIL"))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
