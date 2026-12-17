// The demo recorder's check of a recording (scripts/web/demo-check.mjs),
// without ffmpeg. Run with `node --test scripts/web/demo-check.test.mjs`;
// `cargo test` runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { silences, verdict } from "./demo-check.mjs";

const good = { frames: 900, first: 0.0, length: 30, sound: true, silent: [] };

test("a recording with every frame, its picture from the start and sound throughout is whole", () => {
  const v = verdict({ frames: 900 }, good);
  assert.equal(v.whole, true);
  assert.match(v.says[0], /^whole: 900 frames/);
});

test("each fault of 2026-12-10's recordings is named (GitHub issue 255)", () => {
  // 962 frames asked, 947 in the file, the first at 0.47 s; silent from 5
  // to 10 s (a level's tune not heard).
  const v = verdict({ frames: 962 }, { frames: 947, first: 0.47, length: 32, sound: true, silent: [[5.02, 10.4]] });
  assert.equal(v.whole, false);
  assert.deepEqual(v.says, ["15 of 962 frames are missing (947 in the file)", "the picture starts 0.47 s after the sound", "silent from 5.0 to 10.4 s"]);
});

test("a recording silent to its end, or with no sound track, is not whole", () => {
  assert.deepEqual(verdict({ frames: 900 }, { ...good, silent: [[0, null]] }).says, ["silent from 0.0 to 30.0 s"]);
  assert.deepEqual(verdict({ frames: 900 }, { ...good, sound: false, silent: [] }).says, ["it has no sound track"]);
});

test("a short quiet and a frame or two short are not faults", () => {
  assert.equal(verdict({ frames: 900 }, { ...good, frames: 895, first: 0.033, silent: [[3, 6]] }).whole, true);
});

test("silencedetect's lines are read as stretches", () => {
  const log = [
    "[silencedetect @ 0x1] silence_start: 5.02",
    "[silencedetect @ 0x1] silence_end: 10.4 | silence_duration: 5.38",
    "size=N/A time=00:00:31.00",
    "[silencedetect @ 0x1] silence_start: -0.002",
  ].join("\n");
  assert.deepEqual(silences(log), [[5.02, 10.4], [0, null]]);
});
