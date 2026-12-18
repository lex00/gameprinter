// node --test mechanic/pose-hand.test.mjs
//
// A pose's candidate changed by hand (pose-hand.js; GitHub issue 142): the
// nudge a press makes, the step in the candidate's pixels, a mark from a
// click or a drag, and the words the page shows, on made-up candidates.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { handWord, nudgeOf, nudgeStep, pressed, nudgeSays, toPicture, markOf, marksBody, markWords, openSays, SCALE_STEP } from "./pose-hand.js";
import { candidateWords } from "./pose-refs.js";

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8");
const sha = (c) => c.repeat(64);
const made = { sha256: sha("a"), round: 1, model: "seedream5.5", credits: 2, origin: "generate" };
const nudged = { sha256: sha("b"), round: 2, model: "seedream5.5", credits: 0, origin: "nudge", from: sha("a"), step: [{ op: "nudge", by: [8, -4], scale: 100 }] };

test("a hand candidate says how it was made", () => {
  assert.equal(handWord(made), "");
  assert.equal(handWord(nudged), "NUDGED");
  assert.equal(handWord({ origin: "uploaded" }), "UPLOADED");
  assert.equal(handWord({ origin: "edited", file: "aseprite" }), "EDITED IN ASEPRITE");
  assert.match(candidateWords(nudged), /^NUDGED · round 2 · no call · from aaaaaaaa/);
  assert.match(candidateWords({ ...made, outline: 0.9 }), /seedream5.5 · round 1/);
});

test("a press is the whole nudge from the source, one game pixel at a time", () => {
  assert.deepEqual(nudgeOf(made), { by: [0, 0], scale: 100 });
  assert.deepEqual(nudgeOf(nudged), { by: [8, -4], scale: 100 });
  // A pose 32 game pixels wide in a picture 128 wide: 4 a game pixel.
  assert.equal(nudgeStep([32, 32], [128, 128]), 4);
  assert.equal(nudgeStep([32, 16], [128, 128]), 8, "the picture is fitted by its tighter side");
  assert.equal(nudgeStep(null, null), 1);
  assert.deepEqual(pressed(made, "left", 4), { by: [-4, 0], scale: 100 });
  assert.deepEqual(pressed(nudged, "down", 4), { by: [8, 0], scale: 100 });
  assert.deepEqual(pressed(nudged, "bigger", 4), { by: [8, -4], scale: 100 + SCALE_STEP });
  assert.deepEqual(pressed(nudged, "reset", 4), { by: [0, 0], scale: 100 });
  assert.match(nudgeSays(nudged, 4), /2 right and 1 up \(game pixels\)/);
  assert.match(nudgeSays(made, 4), /no call/);
  assert.equal(nudgeSays(null, 4), "Pick a candidate to nudge it.");
});

test("a click is a point and a drag a box, in the candidate's pixels", () => {
  const rect = { left: 100, top: 50, width: 256, height: 256 };
  assert.deepEqual(toPicture(100, 50, rect, [1024, 1024]), [0, 0]);
  assert.deepEqual(toPicture(228, 178, rect, [1024, 1024]), [512, 512]);
  assert.deepEqual(toPicture(999, 999, rect, [1024, 1024]), [1023, 1023], "kept inside the picture");
  assert.deepEqual(markOf([10, 10], [11, 12]), { at: [10, 10] });
  assert.deepEqual(markOf([40, 50], [10, 20]), { box: [10, 20, 30, 30] });
  const marks = [{ at: [10, 10], note: "the hat" }, { box: [1, 2, 3, 4], note: "boots" }];
  assert.deepEqual(marksBody(sha("a"), marks, "smile"), {
    sha256: sha("a"),
    marks: [{ at: [10, 10], note: "the hat" }, { box: [1, 2, 3, 4], note: "boots" }],
    words: "smile",
  });
  assert.equal(markWords(marks[1], 1), "2. the box 1,2 3 by 4: boots");
});

test("the open request says what the next call adds", () => {
  assert.equal(openSays({ mark_request: null }), "");
  const v = { mark_request: { request: { marks: [{ n: 1 }], pictures: [{ round: 3 }] }, words: "\n1. at the top: x.\n" } };
  assert.match(openSays(v), /^THE NEXT CALL ALSO SENDS 1 MARK FROM ROUND 3:/);
});

test("the module is served, loaded by the workspace and posts to the pose's routes", () => {
  const server = readFileSync(new URL("../crates/gp-cli/src/mechanic/server.rs", import.meta.url), "utf8");
  assert.match(server, /"\/pose-hand\.js"/);
  assert.match(server, /"nudge" \| "upload" \| "pixel-edit" \| "pixel-back" \| "marks"/);
  assert.match(read("pose-editor.js"), /import \* as hand from "\.\/pose-hand\.js"/);
  const js = read("pose-hand.js");
  for (const what of ["nudge", "upload", "pixel-edit", "pixel-back", "marks"]) assert.match(js, new RegExp(`send\\("${what}"`));
  // The buttons sit at the work size (plain .btn) beside the bar's own.
  assert.match(js, /\$\("pose-bar"\)\.append\(g\)/);
});
