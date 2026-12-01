// node --test mechanic/theme-change.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { watch, changed, reset, SETTLE_MS } from "./theme-change.js";

test("the first stamp is the one shown, and the same stamp is no change", () => {
  const w = watch();
  assert.equal(changed(w, 10, 0), false);
  assert.equal(changed(w, 10, 5000), false);
  assert.equal(changed(w, undefined, 6000), false);
});

test("a theme written again and again is shown once, after the writes stop", () => {
  const w = watch();
  changed(w, 1, 0);
  let shown = 0;
  // A run writes every second for 20 s: the stamp moves on every poll.
  for (let s = 1; s <= 20; s++) if (changed(w, 1 + s, s * 1000)) shown++;
  assert.equal(shown, 0, "nothing is shown while it is still being written");
  // The writes stop: the same stamp on each poll.
  for (let ms = 21000; ms <= 21000 + SETTLE_MS + 2000; ms += 1000) if (changed(w, 21, ms)) shown++;
  assert.equal(shown, 1, "shown once, when it has settled");
  assert.equal(changed(w, 21, 60000), false);
});

test("a stamp that goes back before it settles is no change", () => {
  const w = watch();
  changed(w, 1, 0);
  assert.equal(changed(w, 2, 1000), false);
  assert.equal(changed(w, 1, 2000), false);
  assert.equal(changed(w, 1, 2000 + SETTLE_MS * 2), false);
});

test("another theme picked starts the watch over", () => {
  const w = watch();
  changed(w, 1, 0);
  reset(w);
  assert.equal(changed(w, 99, 1000), false, "the new theme's first stamp is the one shown");
  assert.equal(changed(w, 99, 1000 + SETTLE_MS * 2), false);
});
