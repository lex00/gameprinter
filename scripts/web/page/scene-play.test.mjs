// node --test scripts/web/page/scene-play.test.mjs
//
// A theme's scene on the page (scene-play.js): it waits for its pictures,
// moves on a frame for each game frame's time, and ends on a key or a
// button, but never on one held since it started.
import assert from "node:assert/strict";
import { test } from "node:test";
import { SCENE_CALM_MS, SCENE_WAIT_MS, startScene, stepScene } from "./scene-play.js";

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
