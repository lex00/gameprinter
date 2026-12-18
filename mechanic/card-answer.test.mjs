// A card's answers and what the page sends for each (mechanic/card-answer.js),
// checked without a browser. Run with `node --test
// mechanic/card-answer.test.mjs`; `cargo test` runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  answerBody, answeredNote, boxHint, boxKey, canSend, cardAge, cardControls, cardKind, cardQuestion, cardSays,
  commandLine, drawnState, isAsking, messageParts, paidYes, yesWord,
} from "./card-answer.js";

const gate = (o = {}) => ({
  id: "1-aaaa", short: "K7Q2", command: "model gate", game: "rooftop", state: "open", row: "rooftop/chimney",
  argv: ["--patch", "smoke.patch", "--message", "rooftop: The chimney smokes. Expect: smoke rises. Checked: 12 clips. Not checked: the attic", "--see", "Smoke rises from the chimney", "rooftop"],
  says: "What you will see: Smoke rises from the chimney. YES, LAND IT puts this change in rooftop once it passes the game's checks. It changes rooftop/model.toml.",
  ...o,
});

test("a control sends the card's words with its answer, in one request", () => {
  assert.deepEqual(answerBody("yes", "  keep the red roof "), { answer: "yes", words: "keep the red roof" });
  assert.deepEqual(answerBody("no", "the chimney is too tall"), { answer: "no", words: "the chimney is too tall" });
  // KEEP IT AND FIX THIS and NOT NEEDED ANY MORE are answers of their own,
  // not a NO with a flag (DON'T LAND IT YET was {answer: "no", keep_going}).
  assert.deepEqual(answerBody("fix", "only the lower half fades"), { answer: "fix", words: "only the lower half fades" });
  assert.deepEqual(answerBody("not_needed", "I fixed it by hand"), { answer: "not_needed", words: "I fixed it by hand" });
  assert.deepEqual(answerBody("no", "same as the other", { duplicateOf: "ask-2" }), { answer: "no", duplicate_of: "ask-2", words: "same as the other" });
  // No words: the answer alone.
  assert.deepEqual(answerBody("yes"), { answer: "yes" });
  assert.deepEqual(answerBody("not_needed", "   "), { answer: "not_needed" });
});

test("KEEP IT AND FIX THIS needs words: without them nothing is sent and its button is off", () => {
  assert.equal(answerBody("fix"), null);
  assert.equal(answerBody("fix", "  \n "), null);
  assert.equal(canSend("fix", ""), false);
  assert.equal(canSend("fix", "the gate swings the wrong way"), true);
  // The other answers go with or without words.
  for (const a of ["yes", "no", "not_needed"]) assert.equal(canSend(a, ""), true);
});

test("while an answer is on its way no control sends a second one", () => {
  for (const a of ["yes", "no", "fix", "not_needed"]) assert.equal(canSend(a, "words", true), false);
});

test("words alone answer nothing: only a control's answer makes a request", () => {
  // The owner typed "YES" in the box and sent it with no button.
  assert.equal(answerBody(undefined, "YES"), null);
  assert.equal(answerBody("", "acceptable"), null);
  assert.equal(answerBody("words", "acceptable"), null);
  // The old button's answer is no answer now.
  assert.equal(answerBody("keep", "nice"), null);
  // A duplicate is a plain NO.
  for (const a of ["yes", "fix", "not_needed"]) assert.equal(answerBody(a, "x", { duplicateOf: "ask-2" }), null);
});

test("Enter in the box sends nothing", () => {
  assert.equal(boxKey("Enter"), "stay");
  assert.equal(boxKey("NumpadEnter"), "stay");
  assert.equal(boxKey("Escape"), "leave");
  assert.equal(boxKey("KeyY"), null);
});

test("a card's kind and the word on its yes come from the ask", () => {
  assert.equal(cardKind(gate()), "GAME CHANGE");
  assert.equal(cardKind(gate({ approval: { theme: "hilltop" } })), "POSE");
  // The old tool gate's and train's kinds are gone (#276).
  assert.equal(cardKind({ command: "tool gate" }), "TOOL GATE");
  assert.equal(cardKind({ command: "loop train" }), "LOOP TRAIN");
  assert.equal(cardKind({ command: "registry publish" }), "REGISTRY PUBLISH");
  // The server's word wins.
  assert.equal(cardKind({ command: "model gate", kind: "POSE" }), "POSE");
  assert.equal(yesWord("POSE"), "YES, USE IT");
  assert.equal(yesWord("GAME CHANGE"), "YES, LAND IT");
  assert.equal(yesWord("TOOL GATE"), "YES");
  assert.equal(yesWord("REGISTRY PUBLISH"), "YES");
});

// GitHub issue 115, landing 2: the yes of a card that pays read only YES.
test("the yes of a card that pays for pictures says what it pays, and PAID", () => {
  const paid = { id: "7-p", command: "theme generate", kind: "PAID PICTURES", state: "open", cost: "about $1.20 for 6 pictures", buttons: [{ word: "YES", answer: "yes", title: "t" }, { word: "NO", answer: "no", title: "n" }] };
  assert.equal(paidYes(paid), "YES, PAY ABOUT $1.20 FOR 6 PICTURES · PAID");
  // The page's word for it, whatever the server's list says the yes is.
  const c = cardControls(paid);
  assert.equal(c.yes.word, "YES, PAY ABOUT $1.20 FOR 6 PICTURES · PAID");
  assert.equal(c.yes.answer, "yes");
  assert.match(c.yes.title, /paid call.*about \$1\.20 for 6 pictures/);
  assert.equal(c.no.word, "NO");
  // With no cost on the card it still says it pays.
  assert.equal(paidYes({ command: "theme generate" }), "YES, PAY FOR THEM · PAID");
  assert.equal(yesWord("PAID PICTURES"), "YES, PAY FOR THEM · PAID");
  assert.equal(cardControls({ id: "8-q", command: "theme generate", state: "open" }).yes.word, "YES, PAY FOR THEM · PAID");
  // No other kind's yes says PAID.
  for (const k of ["POSE", "GAME CHANGE", "YOUR YES"]) assert.ok(!/PAID/.test(yesWord(k)), k);
});

test("an asking card offers YES and NO, then KEEP IT AND FIX THIS, NOT NEEDED ANY MORE and MORE", () => {
  const c = cardControls(gate());
  assert.deepEqual([c.yes.word, c.no.word, c.fix.word, c.notNeeded.word], ["YES, LAND IT", "NO", "KEEP IT AND FIX THIS", "NOT NEEDED ANY MORE"]);
  assert.deepEqual([c.yes.answer, c.no.answer, c.fix.answer, c.notNeeded.answer], ["yes", "no", "fix", "not_needed"]);
  assert.equal(c.more, true);
  // The server's words for the buttons are the ones shown.
  const pose = cardControls(gate({ buttons: [{ word: "YES, USE IT", answer: "yes", title: "t" }] }));
  assert.equal(pose.yes.word, "YES, USE IT");
  assert.equal(pose.no.word, "NO");
  // A card with no row has no worker to take words up: no KEEP IT AND FIX
  // THIS. It can still be closed.
  const rowless = cardControls({ id: "2-b", command: "registry publish", state: "open" });
  assert.equal(rowless.fix, null);
  assert.equal(rowless.yes.word, "YES");
  assert.equal(rowless.notNeeded.answer, "not_needed");
  // A card whose yes came back unrun asks again, with every answer.
  assert.ok(cardControls(gate({ came_back: { at_ms: 5 } })).notNeeded);
});

test("a card answered, running or finished offers no answer, only MORE", () => {
  for (const a of [gate({ state: "yes" }), gate({ state: "running", ran: { state: "running" } }), gate({ state: "used", ran: { state: "landed" } }), gate({ state: "no" })]) {
    assert.equal(isAsking(a), false);
    assert.deepEqual(cardControls(a), { yes: null, no: null, fix: null, notNeeded: null, more: true });
  }
});

test("the card asks one question, and says under it what yes does and pays", () => {
  assert.equal(cardQuestion(gate()), "Land in rooftop: Smoke rises from the chimney?");
  assert.equal(cardQuestion(gate({ kind: "POSE" })), "Use in rooftop: Smoke rises from the chimney?");
  // Answered, it says what it is.
  assert.equal(cardQuestion(gate({ state: "yes" })), "Smoke rises from the chimney.");
  // A first line of its own (a paid generate's).
  assert.equal(cardQuestion({ state: "open", line: "Pay for picture attic on gen4_image, about 4 credits" }), "Pay for picture attic on gen4_image, about 4 credits?");
  assert.equal(cardQuestion({ state: "open", command: "registry publish", game: "hilltop", argv: ["--message", "hilltop: a new theme. More"] }), "Publish in hilltop: a new theme?");
  // What yes does, without the sentence the question already asks.
  assert.equal(cardSays(gate()), "YES, LAND IT puts this change in rooftop once it passes the game's checks. It changes rooftop/model.toml. Nothing is paid for by answering.");
  assert.equal(cardSays({ state: "open", line: "Pay for picture attic", says: "Pay for a picture.", cost: "about 4 credits" }), "Pay for a picture. Yes pays: about 4 credits.");
  // A card whose question is its own sentence doesn't say it twice.
  assert.equal(cardSays({ state: "open", says: "Pay for a picture." }), "Nothing is paid for by answering.");
});

test("the open box says what its button does and that the other answers take the words too", () => {
  const hint = boxHint(cardControls(gate()));
  assert.equal(hint, "Nothing lands. A worker takes up what you wrote. Words are sent only by a button. YES, LAND IT, NO and NOT NEEDED ANY MORE take these words too.");
});

test("after an answer the page says what was done, in the answer's own words", () => {
  assert.match(answeredNote("not_needed", { row: "rooftop/chimney", row_status: "done" }), /^Closed as not needed any more: the card and chimney\. Nothing lands and no worker starts\.$/);
  assert.match(answeredNote("not_needed", {}), /^Closed as not needed any more\. Nothing lands\.$/);
  assert.match(answeredNote("fix", { row: "rooftop/chimney", row_status: "next" }, true), /^Kept, and nothing lands\. chimney goes to a worker with what you wrote\.$/);
  // Its worker is still on it: it goes once that one stops.
  assert.match(answeredNote("fix", { row: "rooftop/chimney", row_status: "agent working" }, true), /once the one on it stops/);
  assert.match(answeredNote("no", { row: "rooftop/chimney" }, true), /goes back to a worker/);
  assert.match(answeredNote("yes", {}, false, true), /^Landing it/);
  // Its change was on main already: closed, whatever was pressed.
  assert.match(answeredNote("fix", { on_main: "its change is on main" }, true), /^Nothing to land/);
});

test("the card's age reads in minutes, hours and days", () => {
  const now = 10_000_000_000;
  assert.equal(cardAge(now - 20_000, now), "asked just now");
  assert.equal(cardAge(now - 4 * 60_000, now), "asked 4 min ago");
  assert.equal(cardAge(now - 3 * 3_600_000, now), "asked 3 h ago");
  assert.equal(cardAge(now - 3 * 86_400_000, now), "asked 3 days ago");
});

test("MORE shows a gate's message in its parts, and the command in full", () => {
  assert.deepEqual(messageParts("rooftop: The chimney smokes. Expect: smoke rises. Checked: 12 clips. Not checked: the attic"), [
    ["What changes", "rooftop: The chimney smokes."],
    ["What to expect", "smoke rises."],
    ["Checks", "12 clips."],
    ["Not checked", "the attic"],
  ]);
  // "Not checked:" is not read as "Checked:".
  assert.deepEqual(messageParts("A fix. Not checked: a browser"), [["What changes", "A fix."], ["Not checked", "a browser"]]);
  assert.deepEqual(messageParts("Just words"), [["What changes", "Just words"]]);
  assert.deepEqual(messageParts(""), []);
  assert.equal(commandLine({ command: "model gate", argv: ["--patch", "a.patch", "-m", "it's a fix"] }), "gp model gate --patch a.patch -m 'it'\\''s a fix'");
});

test("a redraw is asked for when a card's box, its MORE or its sending changes, and keeps them", () => {
  const s = { wording: new Set(["a"]), open: new Set(), sending: new Set() };
  assert.deepEqual(drawnState("a", s), [true, false, false]);
  assert.deepEqual(drawnState("b", s), [false, false, false]);
  s.open.add("a");
  s.sending.add("a");
  assert.deepEqual(drawnState("a", s), [true, true, true]);
});

test("the screen page answers a card in one place, with the body card-answer.js makes", () => {
  const page = readFileSync(new URL("./screen.js", import.meta.url), "utf8");
  // (assert.ok, not assert.match: a failure would print the whole page.)
  assert.ok(page.includes('from "./card-answer.js"'), "screen.js imports card-answer.js");
  // The ANSWER button beside a card's box, and its style.
  assert.ok(!page.includes("ask-words-send"), "screen.js draws no send button beside a card's box");
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.ok(!css.includes("ask-words-send"), "screen.css styles no such button");
  // One request answers a card, made by answerBody, in sendAnswer; every
  // control and YES TO ALL go through it. The one other request to the
  // route is a question's LATER and its way back (putOff, issue 210),
  // which sends only `later` or `now` and never a card's words.
  const posts = page.split("/api/asks/${").length - 1;
  const made = page.split("JSON.stringify(answerBody(").length - 1;
  assert.ok(posts === 2 && made === 1, `${made} of ${posts - 1} card answers go through answerBody`);
  const putOff = page.slice(page.indexOf("async function putOff("), page.indexOf("function laterButton("));
  assert.ok(putOff.includes("/api/asks/${") && putOff.includes("body: JSON.stringify({ answer }),"), "putOff posts only its answer");
  const offs = [...page.matchAll(/putOff\(a, "([a-z_]+)"\)/g)].map((m) => m[1]).sort();
  assert.deepEqual(offs, ["later", "now"], "putOff sends only later and now");
  assert.ok(page.split("sendAnswer(").length - 1 >= 6, "the card's controls call sendAnswer");
  // The state a redraw must keep lives outside the cards' elements.
  for (const kept of ["asksWording", "askWords", "askDuplicate", "asksOpen", "asksSending"]) assert.ok(page.includes(`const ${kept} = new `), `${kept} is kept across redraws`);
  // Every control of a card is at least 44px tall.
  assert.ok(/\.asks \.qcard button,[^{]*\{[^}]*min-height: 44px/.test(css), "a card's buttons are at least 44px tall");
});
