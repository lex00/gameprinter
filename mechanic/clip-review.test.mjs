// node --test mechanic/clip-review.test.mjs
//
// One level's clips side by side and a corpus clip's strip (clip-review.js;
// GitHub issues 199 and 156): the address, the levels and clips from a
// made-up scoreboard, the strip's stretches, the DIFF jumps, and that the
// screen page has the parts.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { reviewRoute, reviewAddress, levelsOf, levelOf, levelPick, clipsOfLevel, stripOf, differing, jumpTo, frameAt, stripWords, stateRuns, stateWords, clipWords, showBlock } from "./clip-review.js";

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8");

// A made-up scoreboard of api/scoreboard/GAME.
const lines = [
  { name: "level 2", clip: "mosshop.clear-2.001", level: "2", sprites: { matched: 300, total: 336 } },
  { name: "level 1", clip: "mosshop.clear-1.001", level: "1", sprites: { matched: 330, total: 336 } },
  { name: "level 1 own draws", clip: "mosshop.clear-1.001", level: "1", own_draws: true },
  { name: "level 1 hop", clip: "mosshop.hop.001", level: "1", sprites: null },
  { name: "level 10", clip: "mosshop.clear-10.001", level: "10" },
  { name: "the demo", clip: "mosshop.demo.001", level: "" },
  { name: "the title", clip: "mosshop.title.001", level: "title" },
];

test("a level's review has its own address, and back", () => {
  assert.equal(reviewRoute("?review=1"), "1");
  assert.equal(reviewRoute("?game=x"), null);
  assert.equal(reviewRoute("?review="), null);
  assert.equal(reviewAddress("?game=x", 2), "?game=x&review=2");
  assert.equal(reviewAddress("?game=x&review=2", null), "?game=x");
  assert.equal(reviewAddress("?review=2", null), "?");
});

test("the levels and a level's clips come from the scoreboard", () => {
  assert.deepEqual(levelsOf(lines), ["1", "2", "10", "title"]);
  const one = clipsOfLevel(lines, "1");
  assert.deepEqual(one.map((c) => c.clip), ["mosshop.clear-1.001", "mosshop.hop.001"], "an own-draws line is its clip once");
  assert.deepEqual(clipsOfLevel(lines, 2).map((c) => c.name), ["level 2"]);
  assert.equal(clipWords(one[0]), "level 1: mosshop.clear-1.001 (330 of 336 frames agree on sprites)");
  assert.equal(clipWords(one[1]), "level 1 hop: mosshop.hop.001 (not measured yet)");
  assert.match(clipWords(one[0], [{ from: 3, to: 4 }], 10), /; 2 frames differ now\)$/);
});

test("a review finds a level by its scoreboard name or by its number in order", () => {
  // Levels named as words: a number is the Nth level in order.
  const words = [
    { name: "bar one", clip: "mosshop.bar-1.001", level: "bar1" },
    { name: "street", clip: "mosshop.street.001", level: "street" },
    { name: "the title", clip: "mosshop.title.001", level: "title" },
  ];
  assert.deepEqual(levelsOf(words), ["bar1", "street", "title"]);
  assert.equal(levelOf(words, "street"), "street", "by its name");
  assert.equal(levelOf(words, "1"), "bar1", "by its number in order");
  assert.equal(levelOf(words, "3"), "title");
  assert.deepEqual(clipsOfLevel(words, levelOf(words, "2")).map((c) => c.clip), ["mosshop.street.001"]);
  for (const none of ["0", "4", "bar2", "-1", "1.5", null]) assert.equal(levelOf(words, none), null, String(none));
  assert.match(levelPick(words, "4").why, /4 is not a number from 1 to 3: its levels are bar1, street, title/);
  assert.match(levelPick(words, "bar2").why, /no level named bar2/);
  // Levels named by numbers (some with a leading zero, GitHub issue 276):
  // a number is a level's name, never a place in order.
  const named = [
    { name: "bar one", clip: "mosshop.bar-1.001", level: "bar1" },
    { name: "second", clip: "mosshop.two.001", level: "02" },
    { name: "fifth", clip: "mosshop.five.001", level: "05" },
  ];
  assert.equal(levelOf(named, "05"), "05");
  assert.equal(levelOf(named, "2"), "02", "the level named 2");
  assert.equal(levelOf(named, "bar1"), "bar1");
  assert.equal(levelOf(named, "1"), null, "not the first in order");
  assert.match(levelPick(named, "1").why, /no level 1, and its levels are named by numbers/);
  // With levels 1, 2, 10 and title: ?review=4 opens nothing, and says so.
  assert.equal(levelOf(lines, "10"), "10");
  assert.equal(levelOf(lines, "2"), "2");
  assert.equal(levelOf(lines, "4"), null);
  assert.match(levelPick(lines, "4").why, /no level 4/);
  // Two levels read as one number: neither opens.
  const twice = [{ clip: "a", level: "2" }, { clip: "b", level: "02" }, { clip: "c", level: "x" }];
  assert.equal(levelOf(twice, "002"), null);
  assert.match(levelPick(twice, "002").why, /Levels 2 and 02 both read as 002/);
});

test("the strip is green where they agree and red on the runs", () => {
  const runs = [{ from: 7, to: 8 }, { from: 2, to: 4 }, { from: 9, to: 40 }];
  assert.deepEqual(stripOf(12, runs), [
    { from: 0, to: 1, differ: false },
    { from: 2, to: 4, differ: true },
    { from: 5, to: 6, differ: false },
    { from: 7, to: 8, differ: true },
    { from: 9, to: 11, differ: true },
  ]);
  assert.deepEqual(stripOf(5, []), [{ from: 0, to: 4, differ: false }]);
  assert.equal(differing(12, runs), 8);
  assert.match(stripWords(12, runs), /^8 of 12 frames differ on sprites, in 3 runs/);
  assert.match(stripWords(12, []), /All 12 frames agree/);
  assert.match(stripWords(12, null), /Scanning/);
});

test("a session clip's strip is red where the game state differs, and its line names what differs at the frame", () => {
  // The clip's frames 0 to 5 are the original's 101 to 106; the review
  // compared 100 (the start, no frame of the clip) to 105.
  const review = { frames: [
    { f: 100, together: true, diffs: [] },
    { f: 101, together: true, diffs: [] },
    { f: 102, together: false, diffs: [["player.x", "120", "118"]] },
    { f: 103, together: false, diffs: [["player.x", "121", "118"], ["player.vy", "-2", "0"]] },
    { f: 104, together: true, diffs: [] },
    { f: 105, together: false, diffs: [] },
  ] };
  const st = stateRuns(review, [101, 102, 103, 104, 105, 106]);
  assert.deepEqual(st.runs, [{ from: 1, to: 2 }, { from: 4, to: 4 }]);
  assert.equal(stateWords(6, st, 0), "3 of 6 frames differ on game state, first at frame 1. Frame 0 agrees.");
  assert.match(stateWords(6, st, 2), /Frame 2: player\.x is 121 on the original and 118 on the model; player\.vy is -2 on the original and 0 on the model\.$/);
  assert.match(stateWords(6, st, 4), /Frame 4 differs\.$/);
  assert.match(stateWords(6, stateRuns({ frames: [] }, [1, 2]), 0), /All 6 frames agree on game state/);
  assert.match(stateWords(6, { runs: null }, 0), /^Playing the clip on the model/);
  assert.match(stateWords(6, { error: "no ROM" }, 0), /couldn't be compared on the model: no ROM/);
});

test("DIFF jumps go from run to run, and a click on the strip is a frame", () => {
  const runs = [{ from: 2, to: 4 }, { from: 7, to: 8 }];
  assert.equal(jumpTo(runs, 0, 1), 2);
  assert.equal(jumpTo(runs, 2, 1), 7);
  assert.equal(jumpTo(runs, 7, 1), null);
  assert.equal(jumpTo(runs, 8, -1), 7, "back from inside a run is its own start");
  assert.equal(jumpTo(runs, 7, -1), 2);
  assert.equal(jumpTo(runs, 2, -1), null);
  assert.equal(frameAt(0, 360, 100), 0);
  assert.equal(frameAt(180, 360, 100), 50);
  assert.equal(frameAt(400, 360, 100), 99);
});

test("the screen page has the strip, the jumps and the review", () => {
  const html = read("screen.html");
  for (const id of ["clip-strip", "clip-strip-says", "clip-diff-prev", "clip-diff-next", "review", "review-head", "review-levels", "review-clips", "review-links"]) {
    assert.match(html, new RegExp(`id="${id}"`), id);
  }
  const js = read("screen.js");
  assert.match(js, /from "\.\/clip-review\.js"/);
  assert.match(js, /drawReview\(lines\)/);
});

// A game's own block of state (docs/modules.md): gp can't read it, so a
// clip's page shows its size and hash, and nothing for a game with none.
test("a clip shows the size and hash of the block a game's own code keeps", () => {
  const line = { hidden: true, textContent: "" };
  showBlock(line, { bytes: 328, hash: "96b293a074652374", version: 1 });
  assert.equal(line.hidden, false);
  assert.equal(line.textContent, "THE GAME'S OWN BLOCK ON THE MODEL: 328 BYTES, HASH 96b293a074652374, VERSION 1");
  showBlock(line, undefined);
  assert.deepEqual(line, { hidden: true, textContent: "" });
  assert.match(read("screen.html"), /<p id="clip-block" hidden/);
  assert.match(read("screen.js"), /showBlock\(\$\("clip-block"\), mode === "clip" \? m\.block : null\)/);
  const preview = readFileSync(new URL("../scripts/web/page/preview.js", import.meta.url), "utf8");
  assert.match(preview, /gp: "at",.*block: watched\.p\.state\(\)\.block \?\? null/);
});
