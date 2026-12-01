// Which game a card is for (mechanic/card-game.js), checked without a
// browser. Run with `node --test mechanic/card-game.test.mjs`; `cargo test`
// runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { cardGame, ofThisGame, gamePage } from "./card-game.js";

test("a card names its game, or its row does", () => {
  assert.equal(cardGame({ game: "hilltop", row: "rooftop/walk" }), "hilltop");
  assert.equal(cardGame({ row: "rooftop/walk" }), "rooftop");
  assert.equal(cardGame({ row: "walk" }), null);
  assert.equal(cardGame({}), null);
  assert.equal(cardGame(null), null);
});

test("another game's card is not this page's, so its clip isn't offered here", () => {
  // A model gate card raised outside the loop for another game, with a
  // corpus clip of that game: rooftop's page can't play it.
  const card = { game: "hilltop", command: "model gate", clip: { id: "hilltop.walk.001", from: 0, to: 120, look: "game" } };
  assert.equal(ofThisGame(card, "rooftop"), false);
  assert.equal(ofThisGame(card, "hilltop"), true);
  assert.equal(ofThisGame({ row: "hilltop/walk", clip: { n: 1 } }, "rooftop"), false);
  // A card naming no game, or a page that hasn't its session yet, keeps it.
  assert.equal(ofThisGame({ clip: { id: "x" } }, "rooftop"), true);
  assert.equal(ofThisGame(card, null), true);
});

test("another game's page is beside this one under gp serve", () => {
  assert.equal(gamePage("hilltop", "/mechanic/rooftop/", "?page=loop"), "/mechanic/hilltop/?page=loop");
  assert.equal(gamePage("hilltop", "/mechanic/rooftop", ""), "/mechanic/hilltop/");
  assert.equal(gamePage("hill top", "/mechanic/rooftop/screen.html"), "/mechanic/hill%20top/");
  // gp mechanic start serves one game at its root: no other game's page.
  assert.equal(gamePage("hilltop", "/", ""), null);
  assert.equal(gamePage(null, "/mechanic/rooftop/"), null);
});
