// The model beside a clip taken with a lead, checked without a browser:
// the block between "// <clip-model>" and "// </clip-model>" in screen.js
// is run on its own. Run with `node --test mechanic/clip-model.test.mjs`;
// `cargo test` runs it too.
import fs from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";

const src = fs.readFileSync(new URL("./screen.js", import.meta.url), "utf8");
const block = src.slice(src.indexOf("// <clip-model>"), src.indexOf("// </clip-model>"));
const { clipModel, modelStepAt } = new Function(`${block}; return { clipModel, modelStepAt };`)();

/** A clip as showClipLog keeps it: `read[i]` whether the original read the
 * pad on the clip's frame i. */
function clipOf(start, lead, read) {
  const upTo = [];
  let n = 0;
  for (const r of read) { if (r) n++; upTo.push(n); }
  return { start, frames: read.length, lead, upTo };
}

test("a clip with no lead starts the model at its start and steps it from its first frame", () => {
  const c = clipOf(1000, 0, [true, true, false, true]);
  assert.deepEqual(clipModel(c), { frame: 1000, from: 0, before: 0 });
  assert.deepEqual([0, 1, 2, 3].map((f) => modelStepAt(c, f)), [1, 2, 2, 3]);
});

// The screen page recorded a corpus clip with &lead=200 (GP_LEAD=200): the
// model was started from the original's state 200 frames before the
// clip's start, on the level's end, which gp clip score never starts it
// from, and it stood on the level's screen all the clip.
test("a clip's lead plays on the original alone: the model starts at the clip's own start", () => {
  const read = [true, false, true, true, true, false, true];
  const c = clipOf(12165, 3, read);
  assert.deepEqual(clipModel(c), { frame: 12168, from: 3, before: 2 });
  // It stands at its start through the lead, then takes each step the
  // original takes from the clip's own start.
  assert.deepEqual(read.map((_, f) => modelStepAt(c, f)), [0, 0, 0, 1, 2, 2, 3]);
});

// The screen page showed a clip that starts at frame 94, in the boot: the
// model has no state there, and the page showed "The model can't start at
// the clip's start" in place of it. The server now takes the start at the
// first frame the game is in play (`joined`), and the model joins there.
test("a clip that starts before the game is in play starts the model where the game is", () => {
  const read = [false, false, true, true, false, true];
  const c = { ...clipOf(94, 0, read), joined: 97 };
  assert.deepEqual(clipModel(c), { frame: 97, from: 3, before: 1 });
  // It stands at its start till the clip reaches it, then takes each step
  // the original takes from there.
  assert.deepEqual(read.map((_, f) => modelStepAt(c, f)), [0, 0, 0, 1, 1, 2]);
});

test("a start the server took inside a clip's lead is the clip's own start", () => {
  const c = { ...clipOf(12165, 3, [true, false, true, true, true]), joined: 12166 };
  assert.deepEqual(clipModel(c), { frame: 12168, from: 3, before: 2 });
});

test("a lead longer than the clip stops at its last frame", () => {
  const c = clipOf(50, 9, [true, true]);
  assert.deepEqual(clipModel(c), { frame: 51, from: 1, before: 1 });
});
