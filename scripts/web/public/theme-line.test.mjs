// The page check's theme line rule (theme-line.mjs), as check-page.mjs
// uses it: since the check reads the themes the source offers from the
// source, a page that offers a theme the source doesn't must still fail.
//   node --test scripts/web/public/theme-line.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { offeredIn, themeLineWrong, wanted } from "./theme-line.mjs";

// A by-game list as lex00/gp-registry signs it, two themes for the game.
const byGame = `format = "1"
registry = "gp-registry"

[[line]]
package = "lex00/paper"
version = "1.0.2"
title = "Paper"

[[line]]
package = "acme/harbor-lights"
version = "0.9.0"
title = "Harbor Lights"

[[line]]
package = "lex00/paper"
version = "1.0.1"
title = "Paper"
`;

test("reads each theme the source offers once, by its name after the namespace", () => {
  assert.deepEqual(offeredIn(byGame), ["paper", "harbor-lights"]);
  assert.deepEqual(wanted(offeredIn(byGame)), ["harbor-lights", "original", "paper"]);
});

test("passes a theme line of Original and every theme the source offers, in any order", () => {
  assert.equal(themeLineWrong(["paper", "original", "harbor-lights"], offeredIn(byGame)), null);
});

test("fails a page that offers a theme the source doesn't", () => {
  const said = themeLineWrong(["original", "paper", "harbor-lights"], ["paper"]);
  assert.equal(said, "the page offers harbor-lights, which the source doesn't");
  assert.notEqual(themeLineWrong(["original", "paper", "somebody-else"], offeredIn(byGame)), null);
});

test("fails a page that leaves out a theme the source offers, or Original", () => {
  assert.equal(themeLineWrong(["original", "paper"], offeredIn(byGame)), "the page doesn't offer harbor-lights, which the source does");
  assert.equal(themeLineWrong(["paper", "harbor-lights"], offeredIn(byGame)), "the page doesn't offer original, which the source does");
});
