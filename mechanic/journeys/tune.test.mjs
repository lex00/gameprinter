// PLAY's fast loop for a new game (tune.js), checked without a browser.
// Run with `node --test mechanic/journeys/tune.test.mjs`; `cargo test`
// runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { tuneStep, playsNow, playSrc, placeSays } from "./tune.js";
import { workingLines, workingSays } from "../working.js";

test("a change made since the build is built once, and a failed build isn't tried again", () => {
  const at = { shown: 100, tried: 0 };
  // Nothing built yet: the first build is the person's press.
  assert.equal(tuneStep({ changed_ms: 50 }, { state: "never" }, at), "");
  // As built: nothing to do.
  assert.equal(tuneStep({ changed_ms: 90, play_built_ms: 100 }, { state: "done" }, at), "");
  // Changed since: build it, once.
  assert.equal(tuneStep({ changed_ms: 120, play_built_ms: 100 }, { state: "done" }, at), "build");
  at.tried = 120;
  assert.equal(tuneStep({ changed_ms: 120, play_built_ms: 100 }, { state: "done" }, at), "");
  // While it builds nothing else starts.
  assert.equal(tuneStep({ changed_ms: 130, play_built_ms: 100 }, { state: "running" }, at), "");
  // A build of this change that failed (started after it, in another tab
  // say) isn't started again; the next change is.
  const fresh = { shown: 100, tried: 0 };
  assert.equal(tuneStep({ changed_ms: 120, play_built_ms: 100 }, { state: "failed", started_ms: 125 }, fresh), "");
  assert.equal(tuneStep({ changed_ms: 140, play_built_ms: 100 }, { state: "failed", started_ms: 125 }, fresh), "build");
});

test("a build newer than the one played is ready, and the first one just plays", () => {
  assert.equal(tuneStep({ changed_ms: 120, play_built_ms: 150 }, { state: "done" }, { shown: 100, tried: 120 }), "ready");
  assert.equal(tuneStep({ changed_ms: 120, play_built_ms: 150 }, { state: "done" }, { shown: 150, tried: 120 }), "");
  // No frame yet: there is nothing to be newer than.
  assert.equal(tuneStep({ changed_ms: 120, play_built_ms: 150 }, { state: "done" }, { shown: 0, tried: 0 }), "");
});

test("a new build loads by itself over a game that doesn't play", () => {
  // A game being played waits for the press, or for "at once".
  assert.equal(playsNow("ready", false, { error: null }), false);
  assert.equal(playsNow("ready", true, { error: null }), true);
  // One that never started, or stopped, has nothing to interrupt.
  assert.equal(playsNow("ready", false, { error: "Error: this build is missing code" }), true);
  // Not before there is a newer build, and not over a frame still loading.
  assert.equal(playsNow("", false, { error: "Error" }), false);
  assert.equal(playsNow("ready", false, null), false);
});

test("what isn't kept is a line a file, with each value that moved", () => {
  const lines = workingLines([
    { file: "model.toml", how: "changed", values: [{ path: "entities.player.run.walk_speed", was: "1", is: "2" }], more: 0 },
    { file: "ext/src/lib.rs", how: "changed", values: [], more: 0 },
    { file: "notes.txt", how: "added", values: [], more: 3 },
  ]);
  assert.deepEqual(lines, [
    "changed model.toml",
    "  entities.player.run.walk_speed: 1 -> 2",
    "changed ext/src/lib.rs",
    "added notes.txt",
    "  and 3 more values",
  ]);
  assert.deepEqual(workingLines(undefined), []);
});

test("the last KEEP or DROP says what it did once nothing differs", () => {
  const when = (ms) => `at ${ms}`;
  const same = { differs: false, files: [] };
  assert.deepEqual(workingSays(same, { keep: { state: "never" }, drop: { state: "never" } }, when), []);
  const kept = { state: "done", ended_ms: 5, json: { kept: true, commit: "abc1234", baselines: { has: true, differ: [{}] } } };
  assert.match(workingSays(same, { keep: kept, drop: { state: "never" } }, when)[0].text, /^Kept at 5 as the commit abc1234\. 1 baseline no longer replays/);
  const dropped = { state: "done", ended_ms: 9, json: { dropped: true, saved_as: "refs/gp/dropped/g/9" } };
  assert.match(workingSays(same, { keep: kept, drop: dropped }, when)[0].text, /^Dropped at 9: .* saved as refs\/gp\/dropped\/g\/9/);
  // Something differs again: what was done before is no longer news.
  assert.deepEqual(workingSays({ differs: true, files: [{}] }, { keep: kept, drop: dropped }, when), []);
  const failed = { state: "failed", ended_ms: 3, error: "git commit: no\nmore" };
  assert.deepEqual(workingSays({ differs: true, files: [{}] }, { keep: failed, drop: { state: "never" } }, when), [{ bad: true, text: "KEEP didn't work, at 3: git commit: no" }]);
});

test("the frame plays the build at the level, in the game's own look", () => {
  const link = "/api/journeys/new/g/file/play/index.html?files=here";
  assert.equal(playSrc(link, 7, null, null), `${link}&b=7`);
  assert.equal(playSrc(link, 7, "two b", { themes: [] }), `${link}&b=7&level=two%20b`);
  assert.equal(
    playSrc(link, 7, "main", { themes: [{ id: "plain", title: "Plain" }, { id: "other" }] }),
    `${link}&b=7&level=main&theme=plain`,
  );
});

test("a new build is handed the person's place, and the page says whether it was kept", () => {
  const link = "/play/index.html?files=here";
  assert.equal(playSrc(link, 7, "two", null, true), `${link}&b=7&level=two&place=1`);
  assert.equal(placeSays({ kept: true, level: null }), "It went on from where you were.");
  assert.match(placeSays({ kept: false, level: "two", why: "Can't load a save from another version" }), /^It started two again: /);
  assert.match(placeSays({ kept: false, level: "two", why: "Can't load a save made by other game code (1, 2)" }), /the game's code changed what it keeps/);
  // Nothing was handed over, or the frame is still loading: nothing said.
  assert.equal(placeSays({ kept: false, level: null, why: null }), "");
  assert.equal(placeSays(undefined), "");
});
