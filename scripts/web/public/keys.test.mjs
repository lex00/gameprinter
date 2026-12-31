// The public page's key legend (keys.js) on the two layouts the player has
// (page/controls.js LAYOUTS, from the shell's table): the rows, the keys
// each shows and the key a click presses.
//
//   node --test scripts/web/public/keys.test.mjs

import assert from "node:assert/strict";
import { test } from "node:test";
import { LAYOUTS } from "../page/controls.js";
import { TOUCH_NOTICE, capOf, capsOf, legendOf, padDirs, playGroup, touchOnly, touchPadOf } from "./keys.js";

const row = (rows, id) => rows.find((r) => r.id === id);

test("an arcade game's legend: coin 5, start 1, the arrows and the button", () => {
  const rows = legendOf(LAYOUTS.arcade);
  assert.deepEqual(rows.map((r) => r.id), ["coin", "start", "move", "button"]);
  assert.deepEqual(row(rows, "coin").keys, ["Digit5"]);
  assert.equal(row(rows, "coin").press, "Digit5");
  assert.equal(row(rows, "coin").say, "Coin, key 5");
  assert.deepEqual(row(rows, "start").keys, ["Digit1"]);
  assert.deepEqual(row(rows, "move").keys, ["ArrowLeft", "ArrowUp", "ArrowDown", "ArrowRight"]);
  assert.equal(row(rows, "move").press, null);
  assert.deepEqual(row(rows, "button").keys, ["KeyX", "Space"]);
  assert.equal(row(rows, "button").label, "Action");
  assert.equal(row(rows, "button").say, "Action, key X or Space");
});

test("a pad game's legend: its own buttons, with no coin", () => {
  const rows = legendOf(LAYOUTS.nes);
  assert.deepEqual(rows.map((r) => r.id), ["start", "select", "move", "a", "b"]);
  assert.deepEqual(row(rows, "start").keys, ["Enter"]);
  assert.deepEqual(row(rows, "select").keys, ["ShiftRight", "Tab"]);
  assert.deepEqual(row(rows, "a").keys, ["KeyX", "Space"]);
  assert.deepEqual(row(rows, "b").keys, ["KeyZ", "ShiftLeft"]);
  assert.equal(row(rows, "b").press, "KeyZ");
  // Four lanes: a row each with its own key, named in the model's words
  // where it gives them, and no arrows.
  const lanes = legendOf(LAYOUTS.lanes, { lane1: "the left lane" });
  assert.deepEqual(lanes.map((r) => r.id), ["start", "select", "lane1", "lane2", "lane3", "lane4", "a", "b"]);
  assert.deepEqual(lanes.filter((r) => r.id.startsWith("lane")).map((r) => r.press), ["KeyD", "KeyF", "KeyJ", "KeyK"]);
  assert.equal(row(lanes, "lane1").say, "The left lane, key D");
  assert.equal(row(lanes, "lane2").label, "Lane 2");
  // A controller's button for each, for a legend shown to someone with one.
  assert.deepEqual(lanes.filter((r) => r.id.startsWith("lane")).map((r) => r.pad), ["d-pad left or the left button", "d-pad down or the bottom button", "d-pad up or the top button", "d-pad right or the right button"]);
});

test("every key a row presses is a key of its layout", () => {
  for (const layout of Object.values(LAYOUTS)) {
    const keys = new Set(layout.keys.flat());
    for (const r of legendOf(layout)) {
      if (r.press !== null) assert.ok(keys.has(r.press), `${r.id} presses ${r.press}`);
      for (const k of r.keys) assert.ok(keys.has(k), `${r.id} shows ${k}`);
    }
  }
});

test("a layout with no keys has no rows", () => {
  assert.deepEqual(legendOf({ keys: [], names: null, taken: new Set() }), []);
  assert.deepEqual(legendOf(null), []);
});

test("key caps: letters and digits bare, arrows drawn, Shift by its side", () => {
  assert.deepEqual(capOf("KeyX"), { text: "X", arrow: null, say: "X" });
  assert.deepEqual(capOf("Digit5"), { text: "5", arrow: null, say: "5" });
  assert.equal(capOf("ArrowLeft").arrow, "left");
  assert.equal(capOf("ArrowLeft").say, "Left arrow");
  assert.equal(capOf("ShiftRight").text, "R Shift");
  assert.equal(capOf("Escape").text, "Esc");
  assert.equal(capOf("F8").text, "F8");
});

test("the player's key spans become caps: Shift+1-4 is two, a list one each", () => {
  assert.deepEqual(capsOf("Shift+1-4").map((c) => c.map((x) => x.text)), [["Shift", "1-4"]]);
  assert.deepEqual(capsOf("X, Space").map((c) => c.map((x) => x.text)), [["X"], ["Space"]]);
  assert.deepEqual(capsOf("2-4").map((c) => c.map((x) => x.text)), [["2-4"]]);
});

test("the play group lists every key of each button", () => {
  const g = playGroup(LAYOUTS.arcade);
  assert.equal(g.name, "Play");
  assert.deepEqual(g.rows.map((r) => r.name), ["Coin", "Start", "Right", "Left", "Down", "Up", "Action"]);
  assert.equal(g.rows.at(-1).keys, "KeyX, Space");
  assert.equal(playGroup(LAYOUTS.nes).rows[0].name, "A");
});

test("the touch pad presses the layout's own keys: the arrows and each button the legend presses", () => {
  const nes = touchPadOf(LAYOUTS.nes);
  assert.deepEqual(nes.dirs, { up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight" });
  assert.deepEqual(nes.buttons.map((b) => [b.id, b.code]), [["start", "Enter"], ["select", "ShiftRight"], ["a", "KeyX"], ["b", "KeyZ"]]);
  const arcade = touchPadOf(LAYOUTS.arcade);
  assert.deepEqual(arcade.buttons.map((b) => [b.id, b.code]), [["coin", "Digit5"], ["start", "Digit1"], ["button", "KeyX"]]);
  for (const layout of Object.values(LAYOUTS)) {
    const keys = new Set(layout.keys.flat());
    const t = touchPadOf(layout);
    for (const k of [...Object.values(t.dirs), ...t.buttons.map((b) => b.code)]) assert.ok(keys.has(k), k);
  }
});

test("the pad holds eight directions, none near its middle", () => {
  assert.deepEqual(padDirs(0, 0, 50), []);
  assert.deepEqual(padDirs(5, 5, 50), []);
  assert.deepEqual(padDirs(40, 0, 50), ["right"]);
  assert.deepEqual(padDirs(-40, 0, 50), ["left"]);
  assert.deepEqual(padDirs(0, -40, 50), ["up"]);
  assert.deepEqual(padDirs(0, 40, 50), ["down"]);
  assert.deepEqual(padDirs(30, 30, 50), ["down", "right"]);
  assert.deepEqual(padDirs(-30, -30, 50), ["up", "left"]);
});

test("a touch screen with no mouse is touch only, and the notice says what stands in for the keys", () => {
  const mq = (on) => (q) => on.includes(q);
  assert.equal(touchOnly(mq(["(any-pointer: coarse)"]), 5), true);
  assert.equal(touchOnly(mq(["(any-pointer: coarse)", "(any-pointer: fine)"]), 10), false, "a laptop with a touch screen has a trackpad");
  assert.equal(touchOnly(mq(["(any-pointer: fine)"]), 0), false);
  assert.match(TOUCH_NOTICE, /keyboard or a controller/);
});
