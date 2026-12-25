// node --test scripts/web/page/module-age.test.mjs
//
// A module built by an older gp than the page is named as one (module-age.js,
// GitHub issue 367).
import assert from "node:assert/strict";
import { test } from "node:test";
import { olderModule } from "./module-age.js";

const TEXT = "gp-present 23\n256 240 1 1 0 0 0 0\nsaid 0 0\n";

test("a section the module doesn't know, or a newer first line, is an older gp's module", () => {
  const says = /^this game was made with an older gp than this page; its maker has to publish it again/;
  assert.match(olderModule("present text: `said` after the end", TEXT), says);
  // A reader with a list there takes the section's name for its length.
  assert.match(olderModule("present text: `said` isn't a number", TEXT), says);
  assert.match(olderModule("present text doesn't start with `gp-present 22`", TEXT), says);
});

test("anything else stays in the module's own words", () => {
  // The module is the newer one.
  assert.equal(olderModule("present text doesn't start with `gp-present 24`", TEXT), null);
  // Not a presentation text at all (a server's 404).
  assert.equal(olderModule("present text doesn't start with `gp-present 23`", "Not found"), null);
  // A file cut short.
  assert.equal(olderModule("present text ends early", TEXT), null);
});
