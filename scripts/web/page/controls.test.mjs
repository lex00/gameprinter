// node --test scripts/web/page/controls.test.mjs
// GP_CONTROLS_WASM names gp_controls.wasm (scripts/web/build-preview.sh's
// or build-play.sh's output); without it the test is skipped.
//
// Fixed cases through controls.js and the module as built, the one copy of
// the rules every page that plays a game reads its controls by
// (docs/controls.md): the rules the owner tuned by hand on the screen page
// on 2026-11-22, and the screen page's own measure of the last press.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { AXES, Controls, LAYOUTS, PLACE_ONE, inputLine, inputRows, nearestButton, touchRow } from "./controls.js";

const wasm = process.env.GP_CONTROLS_WASM;
const skip = wasm ? false : "GP_CONTROLS_WASM isn't set";
const open = (layout, options) => new Controls(new WebAssembly.Instance(new WebAssembly.Module(readFileSync(wasm)), {}).exports, layout, options);

/** The gamepads the browser would give: each `{buttons, axes}`. */
let pads = [];
Object.defineProperty(globalThis, "navigator", {
  configurable: true,
  value: {
    getGamepads: () => pads.map((p, index) => ({
      index,
      connected: true,
      buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: (p.buttons ?? []).includes(i), value: p.values?.[i] ?? ((p.buttons ?? []).includes(i) ? 1 : 0) })),
      axes: p.axes ?? [0, 0, 0, 0],
    })),
  },
});

test("each game frame reads the buttons at its own time", { skip }, () => {
  pads = [];
  const c = open("arcade", { leadMs: 0 });
  // Down at 10 ms, up at 40: frames at 0, 33 and 66, all taken late.
  c.x.gp_controls_set(64, 10);
  c.x.gp_controls_set(0, 40);
  assert.equal(c.x.gp_controls_take(0, 100), 0);
  assert.equal(c.x.gp_controls_take(33, 100), 64);
  assert.equal(c.x.gp_controls_take(66, 100), 0);
  // A tap wholly between two frames is read once.
  c.x.gp_controls_set(64, 70);
  c.x.gp_controls_set(0, 75);
  assert.equal(c.x.gp_controls_take(99, 100), 64);
  assert.equal(c.x.gp_controls_take(132, 140), 0);
});

test("the lead reads ahead, never past now; the assist holds a press on", { skip }, () => {
  pads = [];
  let c = open("arcade", { leadMs: 8 });
  c.x.gp_controls_set(1, 5);
  assert.equal(c.x.gp_controls_take(0, 3), 0, "now is before the press");
  c = open("arcade", { leadMs: 8 });
  c.x.gp_controls_set(1, 5);
  assert.equal(c.x.gp_controls_take(0, 20), 1, "inside the lead");
  c = open("arcade", { leadMs: 0, assistMs: 20 });
  c.x.gp_controls_set(1, 0);
  c.x.gp_controls_set(0, 10);
  assert.equal(c.x.gp_controls_take(25, 25), 1, "let go 15 ms before");
  assert.equal(c.x.gp_controls_take(31, 31), 0);
});

test("a lever is let go on the first of its way home", { skip }, () => {
  pads = [{ axes: [0, 0, 0, 0] }];
  const c = open("arcade", { stickTravel: 6 });
  assert.equal(c.now(), 0, "seen at rest");
  pads = [{ axes: [0, 0, 0, -0.9] }];
  assert.equal(c.now(), 64, "pulled up: the button");
  pads = [{ axes: [0, 0, 0, -0.8] }];
  assert.equal(c.now(), 0, "its travel back from the furthest");
  pads = [{ axes: [0, 0, -0.9, 0] }];
  assert.equal(c.now(), 64, "pulled left, from where it stopped");
  pads = [{ buttons: [3] }];
  assert.equal(c.now(), 64, "any face button is the button");
  assert.equal(c.padBits(), 64, "the pad's alone");
  // A trigger reported as an axis resting at -1 is no lever.
  pads = [];
  const t = open("arcade");
  pads = [{ axes: [0, 0, -1, NaN] }];
  assert.equal(t.now(), 0);
});

test("two NES pads are two controllers", { skip }, () => {
  pads = [{ buttons: [0, 9], axes: [0.9, 0, 0, 0] }, { buttons: [2], axes: [0, -0.9, 0.9, 0.9] }];
  const c = open("nes");
  const bits = c.now();
  assert.equal(bits & 0xff, 1 | 8 | 128, "A, Start, right");
  assert.equal(bits >> 8, 2 | 16, "B, up: a second stick is nothing here");
  pads = [{ buttons: [1] }];
  assert.equal(c.now(), 2, "the right button is B");
  // The second controller's keys too.
  pads = [];
  c.keyDown("KeyM", 1);
  assert.equal(c.bits, 1 << 8);
  c.clearKeys(2);
  // A cabinet reads one pad.
  pads = [{}, { buttons: [0] }];
  assert.equal(open("arcade").now(), 0);
});

test("the layouts' keys", { skip }, () => {
  pads = [];
  const c = open("arcade");
  c.keyDown("Digit5", 1);
  assert.equal(c.bits, 1, "5 drops a coin");
  c.keyUp("Digit5", 2);
  c.keyDown("Space", 3);
  c.keyDown("ArrowUp", 3);
  assert.equal(c.bits, 64 | 32);
  c.clearKeys(4);
  assert.equal(c.bits, 0);
  c.setLayout("nes");
  c.keyDown("KeyX", 5);
  c.keyDown("ArrowRight", 5);
  assert.equal(c.bits, 1 | 128);
  // The four lanes: D, F, J and K, or the arrows left, down, up and right,
  // in the bits of a pad's left, down, up and right; on a controller the
  // d-pad's direction or the face button on that side.
  c.clearKeys(6);
  c.setLayout("lanes");
  for (const [keys, bit] of [[["KeyD", "ArrowLeft"], 64], [["KeyF", "ArrowDown"], 32], [["KeyJ", "ArrowUp"], 16], [["KeyK", "ArrowRight"], 128]]) {
    for (const k of keys) {
      c.keyDown(k, 7);
      assert.equal(c.bits, bit, k);
      c.keyUp(k, 8);
    }
  }
  pads = [{ buttons: [14, 0, 12, 1], axes: [0.9, 0.9, 0, 0] }];
  assert.equal(c.now(), 64 | 32 | 16 | 128);
  pads = [];
  // The page's own buttons on a touch screen: the model's row by the
  // layout's bits, a finger on the nearest, each finger its own press at
  // its own time, with a key held beside them.
  const row = touchRow({ layout: "row", buttons: [{ action: "one", button: "lane1", say: "the left lane" }, { action: "x", button: "up" }, { action: "four", button: "lane4", label: "4" }] }, LAYOUTS.lanes);
  assert.deepEqual(row, [{ bit: 6, button: "lane1", label: "", say: "the left lane" }, { bit: 7, button: "lane4", label: "4", say: "four" }]);
  const boxes = [{ left: 0, right: 64 }, { left: 72, right: 136 }];
  assert.deepEqual([-20, 67, 69, 500].map((x) => nearestButton(boxes, x)), [0, 0, 1, 1]);
  assert.equal(nearestButton([], 5), -1);
  c.clearKeys(9);
  c.x.gp_controls_take(1e5, 1e5);
  assert.equal(c.kind(), "pad", "the newest press was the gamepad's");
  // The sound offset is kept inside its range, and eight presses to a
  // click propose their median.
  assert.equal(c.soundOffset(900), 400);
  assert.equal(c.soundOffset(0), 0);
  c.calibrate(1000, 600);
  [118, 131, 122, 125, -280, 127, 120].forEach((l, i) => assert.equal(c.calibratePress(1000 + 600 * i + l), i + 1));
  assert.equal(c.calibrated(), null);
  c.calibratePress(1000 + 600 * 7 + 124);
  assert.equal(c.calibrated(), 123);
  c.touchDown(row[0].bit, 1, 10);
  c.touchDown(row[1].bit, 2, 12);
  assert.equal(c.kind(), "touch");
  c.keyDown("KeyX", 13);
  assert.equal(c.kind(), "keys");
  assert.equal(c.bits, 64 | 128 | 1);
  assert.equal(c.x.gp_controls_take(1e6, 1e6), 64 | 128 | 1, "one frame reads both fingers and the key");
  c.touchUp(1, 20);
  c.touchUp(1, 21);
  assert.equal(c.bits, 128 | 1);
  assert.equal(c.padBits(), 0, "a finger's button is no gamepad's");
  c.clearTouch(22);
  c.clearKeys(23);
  assert.equal(c.bits, 0);
});

test("the settings are kept inside their ranges", { skip }, () => {
  pads = [];
  const c = open("arcade", { leadMs: 500, assistMs: -3, stickTravel: 0, pollMs: 99 });
  assert.deepEqual(c.opts, { leadMs: 50, assistMs: 0, stickTravel: 1, pollMs: 16 });
  c.setOptions({ leadMs: "4", assistMs: "not a number" });
  assert.deepEqual(c.opts, { leadMs: 4, assistMs: 0, stickTravel: 1, pollMs: 16 }, "one not a number stays");
});

test("the newest press: the ms held and the frames that read it", { skip }, () => {
  pads = [];
  const c = open("arcade", { leadMs: 0 });
  assert.equal(c.lastPress(), null);
  c.x.gp_controls_set(64, 10);
  c.x.gp_controls_take(0, 5);
  c.x.gp_controls_take(33, 40);
  c.x.gp_controls_take(66, 70);
  c.x.gp_controls_set(0, 80.4);
  assert.deepEqual(c.lastPress(), { ms: 70, frames: 2 });
  // A tap let go before the next frame reads it: that frame counts it.
  c.x.gp_controls_set(1, 105);
  c.x.gp_controls_set(0, 110);
  assert.deepEqual(c.lastPress(), { ms: 5, frames: 0 });
  c.x.gp_controls_take(132, 133);
  assert.deepEqual(c.lastPress(), { ms: 5, frames: 1 });
});

const AIM = {
  axes: { left_x: "rolls the ball", left_y: "rolls the ball", right_x: "looks", right_trigger: "rolls it twice as fast" },
  pointer: { hint: "sends the ball there", pad: "roll it with the left stick" },
};

test("a game that reads sticks takes them as whole numbers, and no other's", { skip }, () => {
  pads = [{ axes: [0, 0, 0, 0] }];
  const c = open("nes", { leadMs: 0 });
  pads = [{ axes: [0.58, 0, 0.58, 0.58], values: { 6: 1, 7: 1 } }];
  c.poll(1);
  assert.deepEqual(c.takeInput(performance.now())[1], null, "a game of buttons takes none");
  c.declare(AIM);
  const [, axes, spot] = c.takeInput(performance.now());
  assert.equal(axes[0], 64, "half of what is past the dead zone");
  assert.ok(axes[2] > 0, "the right stick across, read");
  assert.equal(axes[3], 0, "up and down, not read by this game");
  assert.deepEqual(axes.slice(4), [0, 127], "the right trigger alone");
  assert.equal(spot, null);
  assert.ok(axes.every(Number.isInteger));
});

test("held keys stand in for the sticks and the triggers", { skip }, () => {
  pads = [];
  const c = open("nes", { leadMs: 0 });
  c.keyDown("KeyL", 1);
  assert.equal(c.bits >> 8, 128, "the second controller's right, for a game with no right stick");
  c.declare(AIM);
  assert.equal(c.now() >> 8, 0, "the right stick's now");
  c.takeInput(performance.now());
  c.keyDown("ArrowLeft", 2);
  c.keyDown("KeyE", 2);
  c.keyDown("KeyQ", 2);
  const [b, axes] = c.takeInput(performance.now());
  assert.equal(b, 64, "left is pressed too");
  assert.deepEqual(axes, [-127, 0, 127, 0, 0, 127]);
  c.clearKeys();
  assert.equal(c.takeInput(performance.now())[1], null, "at rest");
});

test("the pointer is the same spot at any size of the picture, and a click is read once", { skip }, () => {
  pads = [];
  const c = open("nes", { leadMs: 0 });
  c.declare(AIM);
  const at = (k) => {
    c.point(64 * k, 60 * k, 256 * k, 240 * k, 2, 1);
    return c.takeInput(performance.now())[2];
  };
  const one = at(1);
  assert.deepEqual(one, { x: PLACE_ONE / 4, y: PLACE_ONE / 4, down: true });
  for (const k of [2, 2.5, 3.37]) assert.deepEqual(at(k), one);
  c.point(0, 0, 1, 1, 0, performance.now());
  assert.equal(c.takeInput(performance.now())[2], null, "gone");
  c.point(64, 60, 256, 240, 2, performance.now());
  c.point(64, 60, 256, 240, 1, performance.now());
  assert.equal(c.takeInput(performance.now())[2].down, true, "pressed and let go between two frames");
  assert.equal(c.takeInput(performance.now())[2].down, false);
});

test("the hint is made from the game's own words, and a game of buttons has none", () => {
  assert.equal(AXES.length, 6);
  assert.deepEqual(inputRows(null), []);
  assert.deepEqual(inputRows(AIM).map(inputLine), [
    "left stick or the arrows: rolls the ball",
    "right stick across or J, L: looks",
    "right trigger or E: rolls it twice as fast",
    "a press on the picture: sends the ball there (with a pad: roll it with the left stick)",
  ]);
  // A button the model says the use of: the controller's, its keys, the words.
  assert.deepEqual(inputRows(null, LAYOUTS.lanes, { lane1: "the left lane", up: "nothing here" }).map(inputLine), ["d-pad left or the left button or D, left arrow: the left lane"]);
  const needs = inputRows({ axes: {}, pointer: { hint: "fires", pad: null } });
  assert.deepEqual(needs.map(inputLine), ["a press on the picture: fires (needs a mouse or a finger)"]);
});
