// The demo recorder's check of a recording (scripts/web/demo-check.mjs),
// without ffmpeg. Run with `node --test scripts/web/demo-check.test.mjs`;
// `cargo test` runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { settled, silences, stalls, verdict } from "./demo-check.mjs";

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

test("a picture that stands still after its first frame is named (GitHub issue 255, item 1)", () => {
  // 2026-12-17, a 4096 by 1920 recording started as the clip's loop came
  // round: frames at 0 and 0.003 s, then none until 0.737 s while the page
  // started the model again; 299 of 320 frames.
  const times = [0, 0.003, 0.737, 0.771, 0.804, 0.837];
  assert.deepEqual(stalls(times), [[0.003, 0.737]]);
  const v = verdict({ frames: 320 }, { ...good, frames: 299, stalls: stalls(times) });
  assert.deepEqual(v.says, ["21 of 320 frames are missing (299 in the file)", "the picture stands still from 0.00 to 0.74 s"]);
  // A frame dropped here and there is no stall.
  assert.deepEqual(stalls([0, 0.033, 0.086, 0.12, 0.153]), []);
});

test("the recording waits for the page to draw smoothly before it starts", () => {
  const every = (from, to, step) => Array.from({ length: Math.floor((to - from) / step) + 1 }, (_, i) => from + i * step);
  // The page held 700 ms as it stood the clip at its first frame (the
  // model started again): not ready until a whole second after the hold.
  const held = [...every(0, 500, 16), ...every(1200, 1900, 16)];
  assert.equal(settled(held), false);
  assert.equal(settled([...held, ...every(1916, 2300, 16)]), true);
  // Too little drawn to tell; a page held 200 ms; a busy machine's page,
  // drawing every 100 ms, which waiting makes no smoother.
  assert.equal(settled(every(0, 600, 16)), false);
  assert.equal(settled([...every(0, 1000, 16), ...every(1200, 2000, 16)]), false);
  assert.equal(settled(every(0, 2000, 100)), true);
});

test("a sound track that begins late is named, and its missing start counts as silence", () => {
  // 2026-12-17, GP_LEAD=150: the model stands through the lead and its
  // sound track has nothing until 5.09 s, which silencedetect never sees.
  const v = verdict({ frames: 450 }, { ...good, frames: 450, length: 15, soundFirst: 5.089 });
  assert.deepEqual(v.says, ["the sound starts 5.09 s after the picture", "silent from 0.0 to 5.1 s"]);
  assert.deepEqual(verdict({ frames: 900 }, { ...good, soundFirst: 3, silent: [[3.02, 6]] }).says, ["the sound starts 3.00 s after the picture", "silent from 0.0 to 6.0 s"]);
  // The board's sound queued 50 ms ahead of its clock is no fault.
  assert.equal(verdict({ frames: 900 }, { ...good, soundFirst: 0.051 }).whole, true);
});

test("a file that ends before the time asked is named", () => {
  // 2026-12-17: 10 s asked, both tracks ending at 5.1 s.
  const v = verdict({ frames: 300, seconds: 10 }, { ...good, frames: 106, length: 5.114 });
  assert.deepEqual(v.says, ["194 of 300 frames are missing (106 in the file)", "it ends at 5.11 s of the 10.00 s asked"]);
  assert.equal(verdict({ frames: 900, seconds: 30 }, { ...good, length: 29.98 }).whole, true);
});
