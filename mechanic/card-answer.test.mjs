// How a card's words are sent (mechanic/card-answer.js), checked without a
// browser. Run with `node --test mechanic/card-answer.test.mjs`; `cargo
// test` runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { answerBody, boxKey, boxHint } from "./card-answer.js";

test("a button sends the card's words with its answer, in one request", () => {
  assert.deepEqual(answerBody("yes", "  keep the red roof "), { answer: "yes", words: "keep the red roof" });
  assert.deepEqual(answerBody("no", "the chimney is too tall"), { answer: "no", words: "the chimney is too tall" });
  // DON'T LAND IT YET is a NO that keeps the change.
  assert.deepEqual(answerBody("keep", "only the lower half fades"), { answer: "no", keep_going: true, words: "only the lower half fades" });
  assert.deepEqual(answerBody("no", "same as the other", { duplicateOf: "ask-2" }), { answer: "no", duplicate_of: "ask-2", words: "same as the other" });
  // No words: the answer alone.
  assert.deepEqual(answerBody("yes"), { answer: "yes" });
  assert.deepEqual(answerBody("keep", "   "), { answer: "no", keep_going: true });
});

test("words alone answer nothing: only a button's answer makes a request", () => {
  // The owner typed "YES" in the box and sent it with no button.
  assert.equal(answerBody(undefined, "YES"), null);
  assert.equal(answerBody("", "acceptable"), null);
  assert.equal(answerBody("words", "acceptable"), null);
  // A duplicate is a NO.
  assert.equal(answerBody("yes", "", { duplicateOf: "ask-2" }), null);
});

test("Enter in the box sends nothing", () => {
  assert.equal(boxKey("Enter"), "stay");
  assert.equal(boxKey("NumpadEnter"), "stay");
  assert.equal(boxKey("Escape"), "leave");
  assert.equal(boxKey("KeyY"), null);
});

test("the box says which buttons send its words, and where to write without answering", () => {
  const gate = boxHint(["LAND IT IN THE GAME", "DON'T LAND IT YET", "NO"], "chimney");
  assert.equal(gate, "What you write here goes with LAND IT IN THE GAME, DON'T LAND IT YET or NO; to say something without answering, write on its row (FOR CHIMNEY)");
  assert.equal(boxHint(["YES", "NO"]), "What you write here goes with YES or NO");
  assert.doesNotMatch(gate, /ANSWER\b/);
});

test("the screen page's card has no send of its own", () => {
  const page = readFileSync(new URL("./screen.js", import.meta.url), "utf8");
  // (assert.ok, not assert.match: a failure would print the whole page.)
  assert.ok(page.includes('from "./card-answer.js"'), "screen.js imports card-answer.js");
  // The ANSWER button beside a card's box, and its style.
  assert.ok(!page.includes("ask-words-send"), "screen.js draws no send button beside a card's box");
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.ok(!css.includes("ask-words-send"), "screen.css styles no such button");
  // Each request that answers a card is made by answerBody.
  const posts = page.split("/api/asks/${").length - 1;
  const made = page.split("JSON.stringify(answerBody(").length - 1;
  assert.ok(posts >= 3 && posts === made, `${made} of ${posts} card answers go through answerBody`);
});
