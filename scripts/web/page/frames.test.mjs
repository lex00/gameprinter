// node --test scripts/web/page/frames.test.mjs
//
// The frames file on the page (frames.js), as crates/gp-runtime's
// frames.rs reads and writes it (GitHub issues 322 and 330).
import test from "node:test";
import assert from "node:assert/strict";
import { framesText, parseFrames } from "./frames.js";

test("frames of buttons alone are the file they were", () => {
  const text = "gp-frames 1\n00\n81\n04 02\n00 r\n10 01 r\n";
  const steps = parseFrames(text);
  assert.deepEqual(steps[2], [0x204, false, null]);
  assert.equal(framesText(steps), text);
});

test("an axis and a pointer make the second version", () => {
  const text = "gp-frames 2\n00 a:52,0,-127,0,0,9\n01 02 p:-3,88! r\n00 a:1,0,0,0,0,0 p:120,88\n00\n";
  const steps = parseFrames(text);
  assert.deepEqual(steps[0], [0, false, { axes: [52, 0, -127, 0, 0, 9], pointer: null }]);
  assert.deepEqual(steps[1], [0x201, true, { axes: null, pointer: [-3, 88, true] }]);
  assert.equal(framesText(steps), text);
});

test("an axis under the first version, or a part of one, is refused", () => {
  assert.throws(() => parseFrames("gp-frames 1\n00 a:52,0,0,0,0,0\n"), /gp-frames 2/);
  assert.throws(() => parseFrames("gp-frames 2\n00 a:52,0\n"), /not an axis/);
  assert.throws(() => parseFrames("gp-frames 2\n00 p:1.5,2\n"), /not an axis/);
  assert.throws(() => parseFrames("gp-frames 3\n00\n"), /not a frames file/);
});
