// node --test mechanic/pose-region.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { boxFromDrag, shownBox, letter, editBody, notReady, costWords, madeWords } from "./pose-region.js";

const shown = { w: 640, h: 640 }, natural = { w: 1024, h: 1024 };

test("a drag is a box in the picture's own pixels, whichever way it was dragged", () => {
  assert.deepEqual(boxFromDrag({ x: 100, y: 200 }, { x: 300, y: 250 }, shown, natural), [160, 320, 320, 80]);
  assert.deepEqual(boxFromDrag({ x: 300, y: 250 }, { x: 100, y: 200 }, shown, natural), [160, 320, 320, 80]);
});

test("a drag past the picture's edge stops at the edge, and a click is no box", () => {
  assert.deepEqual(boxFromDrag({ x: 600, y: 600 }, { x: 900, y: 900 }, shown, natural), [960, 960, 64, 64]);
  assert.deepEqual(boxFromDrag({ x: -50, y: -50 }, { x: 64, y: 64 }, shown, natural), [0, 0, 103, 103]);
  assert.equal(boxFromDrag({ x: 10, y: 10 }, { x: 12, y: 300 }, shown, natural), null);
  assert.equal(boxFromDrag({ x: 10, y: 10 }, { x: 300, y: 300 }, { w: 0, h: 0 }, natural), null);
});

test("a box is drawn back where it was dragged", () => {
  const box = boxFromDrag({ x: 100, y: 200 }, { x: 300, y: 250 }, shown, natural);
  assert.deepEqual(shownBox(box, shown, natural), { left: 100, top: 200, width: 200, height: 50 });
  assert.equal(letter(0) + letter(1) + letter(2), "ABC");
});

test("the body is what the command takes, and an approved pose carries the owner's word", () => {
  const o = { sha256: "ab", boxes: [[1, 2, 3, 4]], words: "  a thumb  ", count: 2 };
  assert.deepEqual(editBody(o, true), { sha256: "ab", boxes: [[1, 2, 3, 4]], words: "a thumb", count: 2, dry_run: true, redo: false });
  assert.deepEqual(editBody({ ...o, approved: true, palette: "source" }, false),
    { sha256: "ab", boxes: [[1, 2, 3, 4]], words: "a thumb", count: 2, dry_run: false, redo: true, palette: "source" });
});

test("nothing is sent without a box and words", () => {
  assert.match(notReady({ boxes: [], words: "x" }), /DRAG A BOX/);
  assert.match(notReady({ boxes: [[1, 2, 3, 4]], words: "  " }), /SAY WHAT/);
  assert.equal(notReady({ boxes: [[1, 2, 3, 4]], words: "a thumb" }), "");
});

test("the cost and what was made are said from the replies", () => {
  assert.equal(costWords({ credits: 12, model: "ideogram_4_6" }, 2), "12 CREDITS FOR 2 RESULTS ON IDEOGRAM_4_6. THE YELLOW IS WHAT MAY CHANGE.");
  assert.equal(costWords({}, 2), "");
  assert.equal(madeWords({ kept: [{ round: 25 }, { round: 26 }] }), "MADE R25, R26. THEY WAIT BELOW FOR YOUR VERDICT.");
  assert.equal(madeWords({ kept: [{ round: 3 }] }), "MADE R3. IT WAITS BELOW FOR YOUR VERDICT.");
});
