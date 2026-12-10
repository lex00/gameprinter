// node --test scripts/web/page/scene-play.test.mjs
//
// A theme's scene on the page (scene-play.js): it waits for its pictures,
// moves on a frame for each game frame's time, and ends on a key or a
// button, but never on one held since it started.
import assert from "node:assert/strict";
import { test } from "node:test";
import { SCENE_CALM_MS, SCENE_WAIT_MS, rowsOf, sceneTune, startScene, stepScene, tunePlayer, tuneWrites } from "./scene-play.js";

// A whole number of milliseconds, so the sums here are exact.
const TICK = 16;
const input = (o = {}) => ({ now: 0, dt: TICK, tick: TICK, keys: 0, held: 0, ready: () => true, ...o });

test("a scene paints frame 0 first and then a frame for each tick", () => {
  const s = startScene("credits", [], 0, 0);
  assert.equal(stepScene(s, input()), "draw");
  assert.equal(s.frame, 0);
  assert.equal(stepScene(s, input()), "draw");
  assert.equal(s.frame, 1);
  // Half a tick owes nothing yet; the next half does.
  assert.equal(stepScene(s, input({ dt: TICK / 2 })), "draw");
  assert.equal(s.frame, 1);
  assert.equal(stepScene(s, input({ dt: TICK / 2 })), "draw");
  assert.equal(s.frame, 2);
  // A late browser frame catches up four frames at most.
  assert.equal(stepScene(s, input({ dt: 1000 })), "draw");
  assert.equal(s.frame, 6);
});

test("a scene waits for its own pictures, but not for ever", () => {
  const read = new Set([7]);
  const ready = (n) => read.has(n);
  const s = startScene("credits", [7, 8], 100, 0);
  assert.equal(stepScene(s, input({ now: 120, ready })), "wait");
  assert.equal(s.frame, 0);
  read.add(8);
  assert.equal(stepScene(s, input({ now: 140, ready })), "draw");
  assert.equal(s.frame, 0);
  assert.equal(stepScene(s, input({ now: 156, ready })), "draw");
  assert.equal(s.frame, 1);
  // A picture that never comes: played without it after the wait.
  const late = startScene("credits", [9], 0, 0);
  assert.equal(stepScene(late, input({ now: SCENE_WAIT_MS - 1, ready })), "wait");
  assert.equal(stepScene(late, input({ now: SCENE_WAIT_MS, ready })), "draw");
});

test("any key or button ends a scene, while it waits too", () => {
  const s = startScene("credits", [], 0, 0);
  stepScene(s, input());
  assert.equal(stepScene(s, input({ keys: 1 })), "end");
  const b = startScene("credits", [], 0, 0);
  stepScene(b, input());
  assert.equal(stepScene(b, input({ held: 0b1000 })), "end");
  const w = startScene("credits", [3], 0, 0);
  assert.equal(stepScene(w, input({ ready: () => false })), "wait");
  assert.equal(stepScene(w, input({ ready: () => false, keys: 1 })), "end");
});

test("a button held as the scene starts ends nothing until pressed again", () => {
  // Start is down as the settings screen closes on the scene's line.
  const s = startScene("credits", [], 0, 0b1000);
  assert.equal(stepScene(s, input({ held: 0b1000 })), "draw");
  assert.equal(stepScene(s, input({ held: 0b1000 })), "draw");
  // Let go: still playing. Another button: over.
  assert.equal(stepScene(s, input({ held: 0 })), "draw");
  assert.equal(stepScene(s, input({ held: 0b0001 })), "end");
  // Let go and pressed again: over.
  const again = startScene("credits", [], 0, 0b1000);
  stepScene(again, input({ held: 0b1000 }));
  stepScene(again, input({ held: 0 }));
  assert.equal(stepScene(again, input({ held: 0b1000 })), "end");
});

test("a scene its rule started ends on nothing in its calm, counted from its first frame", () => {
  // The round's button is being mashed as the scene starts: down, up,
  // down, and keys too, while it waits for its pictures and after.
  let ready = false;
  const s = startScene("credits", [5], 1000, 0b1000000, SCENE_CALM_MS);
  assert.equal(stepScene(s, input({ now: 1016, held: 0b1000000, keys: 1, ready: () => ready })), "wait");
  assert.equal(stepScene(s, input({ now: 1032, held: 0, keys: 2, ready: () => ready })), "wait");
  ready = true;
  assert.equal(stepScene(s, input({ now: 1500, held: 0b1000000, keys: 1 })), "draw");
  assert.equal(s.frame, 0);
  assert.equal(stepScene(s, input({ now: 1500 + SCENE_CALM_MS - 16, held: 0b0000100, keys: 1 })), "draw");
  // After the calm: a button pressed in it and still down ends nothing...
  assert.equal(stepScene(s, input({ now: 1500 + SCENE_CALM_MS, held: 0b0000100 })), "draw");
  assert.equal(stepScene(s, input({ now: 1516 + SCENE_CALM_MS, held: 0 })), "draw");
  // ...and a press after it ends the scene, a key or a button.
  assert.equal(stepScene(s, input({ now: 1532 + SCENE_CALM_MS, keys: 1 })), "end");
  const b = startScene("credits", [], 0, 0, SCENE_CALM_MS);
  stepScene(b, input({ now: 0 }));
  assert.equal(stepScene(b, input({ now: SCENE_CALM_MS, held: 0b0000001 })), "end");
});

test("a scene chosen on the settings screen has no calm", () => {
  const s = startScene("credits", [], 0, 0);
  assert.equal(stepScene(s, input({ now: 0 })), "draw");
  assert.equal(stepScene(s, input({ now: 16, keys: 1 })), "end");
});

// A scene's tune (`tune LATCH=VALUE...`): read as gp_present::scene reads
// it, its bytes taken from the game's lifted rows and the latch's own
// byte, written to the board on the scene's first frame, and the board
// put back when the scene ends.
test("a tune line is read as the module reads it, and a bad one is none", () => {
  const body = "gp-scene 1\nbefore 30\n# the game's tune\ntune 1=music:0x11B 2=music:320 3=0 0=^0x80\nroll 0 64 8\ntext HI\n";
  assert.deepEqual(sceneTune(body), [
    { latch: 1, rows: "music", index: 0x11b },
    { latch: 2, rows: "music", index: 320 },
    { latch: 3, byte: 0 },
    { latch: 0, turn: 0x80 },
  ]);
  assert.equal(sceneTune("gp-scene 1\nbefore 30\n"), null);
  for (const bad of ["tune", "tune 4=0", "tune 1=256", "tune 1", "tune 1=Music:3", "tune 1=:3", "tune 1=music:x", "tune 0=^256", "tune 1=2\ntune 1=3"]) {
    assert.equal(sceneTune(`gp-scene 1\n${bad}\n`), null, bad);
  }
});

test("a lifted rows file is read as its numbers in order, notes left out", () => {
  const file = '# Rows of 1 bytes each: asset "music", lifted from the player\'s romset.\nrows = [\n  [0x0E], # 0\n  [2, 3], # 1 [not a row]\n  [0xC9], # 2\n]\nafter = [9]\n';
  assert.deepEqual(rowsOf(file), [0x0e, 2, 3, 0xc9]);
  assert.equal(rowsOf("names = [1]\n"), null);
});

test("a tune's bytes come from the game's rows and the latch it turns", () => {
  const tune = sceneTune("gp-scene 1\ntune 1=music:1 2=music:3 3=0 0=^0x80\n");
  const rows = (n) => (n === "music" ? [7, 5, 9, 0x31] : null);
  assert.deepEqual(tuneWrites(tune, rows, (n) => (n === 0 ? 0x80 : 0x55)), [[1, 5], [2, 0x31], [3, 0], [0, 0]]);
  assert.deepEqual(tuneWrites(tune, rows, () => 0)[3], [0, 0x80]);
  assert.throws(() => tuneWrites(sceneTune("gp-scene 1\ntune 1=music:4\n"), rows, () => 0), /music holds 4 numbers, and the tune reads number 4/);
  assert.throws(() => tuneWrites(sceneTune("gp-scene 1\ntune 1=other:0\n"), rows, () => 0), /no byte-rows asset other/);
});

// A board made up: its state is the frames it ran and the writes it heard;
// keep and back copy it.
function madeUpBoard() {
  const b = { state: { frames: 0, heard: [] }, kept: null };
  b.keep = () => (b.kept = structuredClone(b.state));
  b.back = () => {
    if (!b.kept) throw new Error("no sound board kept");
    b.state = b.kept;
    b.kept = null;
  };
  b.frame = (writes) => {
    b.state.frames += 1;
    b.state.heard.push(...writes);
    return [b.state.frames];
  };
  return b;
}

test("a tune writes on the scene's first frame, runs the board a frame a scene frame, and puts it back", () => {
  const board = madeUpBoard();
  board.frame([[1, 5]]);
  const before = structuredClone(board.state);
  const queued = [];
  const stopped = [];
  const queue = (f) => {
    queued.push(f[0]);
    return { stop: () => stopped.push(f[0]) };
  };
  const t = tunePlayer(board, [[1, 5], [2, 0x31]], queue);
  t.step(0);
  assert.deepEqual(board.state.heard, [[1, 5], [1, 5], [2, 0x31]]);
  assert.equal(t.frames, 1);
  // A frame of the scene owes one board frame; a late one catches up four at most.
  t.step(1);
  t.step(1);
  assert.equal(t.frames, 2);
  t.step(20);
  assert.equal(t.frames, 6);
  assert.deepEqual(queued, [2, 3, 4, 5, 6, 7]);
  assert.deepEqual(board.state.heard.length, 3, "no write after the first frame");
  assert.equal(t.end(), true);
  assert.deepEqual(board.state, before, "the board is as it was before the scene");
  assert.ok(stopped.length > 0, "what was still to be heard is stopped");
  // Over: no more frames, and no second put back.
  t.step(30);
  assert.equal(t.frames, 6);
  assert.equal(t.end(), false);
});
