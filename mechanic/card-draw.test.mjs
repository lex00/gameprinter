// A card as the screen page draws it (mechanic/screen.js: drawAsks,
// drawCard, sendAnswer), run without a browser: the part of screen.js that
// draws the cards, between its two section headings, is run here over a
// small stand-in for the page (elements that keep their children, their
// listeners and which one has the cursor) and for gp serve (/api/asks).
// It checks what card-answer.test.mjs can't: that a redraw keeps an open
// words box, its words, the cursor and an open MORE, that a second press
// while an answer is on its way sends nothing, and that each control
// posts its own answer. Run with `node --test mechanic/card-draw.test.mjs`;
// `cargo test` runs it too. It is not a browser: layout, CSS and real
// events are not checked here.
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const here = new URL("./", import.meta.url).href;
const screen = readFileSync(new URL("./screen.js", import.meta.url), "utf8");
const from = screen.indexOf("// What the agent waits for the person's yes on ---");
const to = screen.indexOf("// Your turn ---");
assert.ok(from > 0 && to > from, "screen.js has its cards between these two headings");

// What the cards' code reads of the rest of the page, stood in for.
const pre = `
import { cardGame, ofThisGame, gamePage } from "${here}card-game.js";
import { answerBody, answeredNote, argOf, boxHint, boxKey, canSend, cardAge, cardControls, cardKind, cardQuestion, cardSays, commandLine, drawnState, isAsking, messageParts } from "${here}card-answer.js";
class Node {
  constructor(tag) { this.tag = tag; this.children = []; this.dataset = {}; this.listeners = {}; this.className = ""; this._text = ""; this.disabled = false; this.attrs = {}; this.parent = null; this.value = ""; }
  set textContent(t) { this._text = String(t); for (const c of this.children) c.parent = null; this.children = []; }
  get textContent() { return this._text + this.children.map((c) => (typeof c === "string" ? c : c.textContent)).join(""); }
  append(...xs) { for (const x of xs) { if (x && typeof x !== "string") x.parent = this; this.children.push(x); } }
  get childNodes() { return this.children; }
  addEventListener(n, f) { (this.listeners[n] ??= []).push(f); }
  setAttribute(k, v) { this.attrs[k] = v; }
  get classList() { const self = this; return { contains: (c) => self.className.split(" ").includes(c) }; }
  matches(sel) { return sel.split(",").map((s) => s.trim()).some((s) => s === "[data-control]" ? this.dataset.control !== undefined : s.startsWith(".") ? this.className.split(" ").includes(s.slice(1)) : this.tag === s); }
  closest(sel) { let n = this; while (n) { if (n.matches(sel)) return n; n = n.parent; } return null; }
  all() { const out = []; for (const c of this.children) if (typeof c !== "string") { out.push(c); out.push(...c.all()); } return out; }
  querySelectorAll(sel) { return this.all().filter((n) => n.matches(sel)); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] ?? null; }
  focus() { document.activeElement = this; }
  blur() { if (document.activeElement === this) document.activeElement = null; }
  setSelectionRange(a, b) { this.selectionStart = a; this.selectionEnd = b; }
  async click(detail = 1) { for (const f of this.listeners.click ?? []) await f({ currentTarget: this, detail, stopPropagation() {} }); }
  type(text) { this.value = text; for (const f of this.listeners.input ?? []) f({}); }
  async change(v) { this.value = v; for (const f of this.listeners.change ?? []) await f({}); }
}
const ids = { asks: new Node("div"), "asks-said": new Node("div"), "cards-said": new Node("section"), "your-turn": new Node("section") };
export const page = new Node("body"); page.append(...Object.values(ids));
globalThis.document = { activeElement: null, createElement: (t) => new Node(t), querySelectorAll: (s) => page.querySelectorAll(s) };
const $ = (id) => ids[id];
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
globalThis.Option = function (text, value) { const o = new Node("option"); o.textContent = text; o.value = value; return o; };
export const said = [];
const note = (t) => said.push(["note", t]);
const fault = (t) => said.push(["fault", t]);
const withSeen = (t) => t;
const judgeButton = (r) => { const b = el("button", "judge", "LOOK AT IT: " + r.mechanic); return b; };
const toQuestLog = () => {};
let rows = []; let session = { game: "rooftop" }; let openSteps = [];
const drawNowWork = () => {}; const drawProgress = () => {}; const drawYourTurn = () => {};
globalThis.location = { pathname: "/mechanic/rooftop/", search: "" };
export const net = { asks: [], posts: [], reply: () => ({ ok: true, body: {} }), hold: null };
globalThis.fetch = async (url, o) => {
  if (!o) return { ok: true, json: async () => ({ asks: net.asks }) };
  net.posts.push([url, JSON.parse(o.body)]);
  if (net.hold) await net.hold;
  const r = net.reply(url, JSON.parse(o.body));
  return { ok: r.ok, status: r.ok ? 200 : 400, json: async () => r.body };
};
`;
const post = `
export { refreshAsks, drawAsks, sendAnswer, asksWording, askWords, asksOpen, asksSending };
`;
const built = join(mkdtempSync(join(tmpdir(), "gp-card-draw-")), "cards.mjs");
writeFileSync(built, pre + screen.slice(from, to) + post);
const m = await import(pathToFileURL(built).href);
const { page, net, said } = m;
const now = Date.now();
const settle = () => new Promise((r) => setTimeout(r, 5));
const cards = () => page.querySelectorAll(".qcard");
const ctl = (card, name) => card.querySelectorAll("[data-control]").find((x) => x.dataset.control === name);
const gate = (o = {}) => ({ id: "1-a", short: "K7Q2", kind: "GAME CHANGE", command: "model gate", game: "rooftop", state: "open", made_ms: now - 240000, row: "rooftop/chimney",
  argv: ["--patch", "p", "--message", "rooftop: Smoke. Expect: smoke. Checked: 3 clips. Not checked: attic", "--see", "Smoke rises", "rooftop"], says: "What you will see: Smoke rises. YES, LAND IT puts this change in rooftop once it passes the game's checks.",
  buttons: [{ word: "YES, LAND IT", answer: "yes", title: "y" }, { word: "NO", answer: "no", title: "n" }, { word: "KEEP IT AND FIX THIS", answer: "fix", title: "f" }, { word: "NOT NEEDED ANY MORE", answer: "not_needed", title: "x" }], ...o });

test("a card draws to the mock's order, and its box, words and MORE survive redraws", async () => {
  net.asks = [gate(), gate({ id: "2-b", short: "M3TX", row: "rooftop/gutter" })];
  await m.refreshAsks();
  let [c] = cards();
  assert.equal(cards().length, 2);
  const order = c.all().filter((n) => n.dataset.control).map((n) => n.dataset.control);
  assert.deepEqual(order, ["id", "row", "yes", "no", "fix-open", "not_needed", "more"]);
  assert.equal(c.querySelector(".card-id").textContent, "K7Q2");
  assert.equal(c.querySelector(".card-kind").textContent, "GAME CHANGE");
  assert.equal(c.querySelector(".card-age").textContent, "asked 4 min ago");
  assert.equal(c.querySelector(".card-question").textContent, "Land in rooftop: Smoke rises?");
  assert.match(c.querySelector(".card-says").textContent, /^YES, LAND IT puts.*Nothing is paid for by answering\.$/);
  // Open the box, type, open MORE.
  await ctl(c, "fix-open").click();
  [c] = cards();
  const box = ctl(c, "words");
  assert.equal(document.activeElement, box, "the cursor is in the box");
  assert.equal(ctl(c, "fix").disabled, true, "no words: the send is off");
  box.type("only the lower half fades");
  assert.equal(ctl(c, "fix").disabled, false);
  box.selectionStart = box.selectionEnd = 4;
  await ctl(c, "more").click(0);
  [c] = cards();
  assert.ok(c.querySelector(".card-more"));
  assert.match(c.querySelector(".card-more").textContent, /What changes: rooftop: Smoke\..*Checks: 3 clips\..*Not checked: attic.*The command: gp model gate --patch p/);
  assert.ok(ctl(c, "duplicate"), "DUPLICATE OF is under MORE");
  assert.equal(ctl(c, "words").value, "only the lower half fades");
  // A poll that changes the cards (a third arrives) draws them again.
  ctl(c, "words").focus();
  ctl(c, "words").selectionStart = ctl(c, "words").selectionEnd = 4;
  net.asks = [...net.asks, gate({ id: "3-c", short: "R9BD", row: "rooftop/attic" })];
  await m.refreshAsks();
  assert.equal(cards().length, 3);
  c = cards().find((x) => x.dataset.ask === "1-a");
  assert.equal(ctl(c, "words").value, "only the lower half fades", "the words survive");
  assert.equal(document.activeElement, ctl(c, "words"), "so does the cursor");
  assert.equal(ctl(c, "words").selectionStart, 4);
  assert.ok(c.querySelector(".card-more"), "MORE stays open");
  assert.equal(ctl(c, "fix").disabled, false);
  // A failed fetch keeps the cards.
  const real = globalThis.fetch;
  globalThis.fetch = async () => { throw new Error("down"); };
  await m.refreshAsks();
  globalThis.fetch = real;
  assert.equal(cards().length, 3);
});

test("a second press while the first is on its way sends nothing, and a refusal keeps the words", async () => {
  let c = cards().find((x) => x.dataset.ask === "1-a");
  net.posts.length = 0;
  let release;
  net.hold = new Promise((r) => { release = r; });
  net.reply = () => ({ ok: false, body: { error: "KEEP IT AND FIX THIS needs your words" } });
  const first = ctl(c, "fix").click();
  await Promise.resolve();
  c = cards().find((x) => x.dataset.ask === "1-a");
  for (const name of ["yes", "no", "fix", "not_needed", "words"]) assert.equal(ctl(c, name).disabled, true, `${name} is off while it sends`);
  await ctl(c, "yes").click();
  assert.equal(await m.sendAnswer(net.asks[0], "not_needed"), false);
  release();
  await first;
  net.hold = null;
  assert.equal(net.posts.length, 1, "one request");
  assert.deepEqual(net.posts[0], ["/api/asks/1-a", { answer: "fix", words: "only the lower half fades" }]);
  await new Promise((r) => setTimeout(r, 5));
  c = cards().find((x) => x.dataset.ask === "1-a");
  assert.equal(ctl(c, "words").value, "only the lower half fades", "refused: the words stay");
  assert.match(c.querySelector(".card-warn").textContent, /didn't save: KEEP IT AND FIX THIS needs your words/);
  assert.equal(ctl(c, "yes").disabled, false);
});

test("each control posts its own answer, and the page says what was done", async () => {
  net.posts.length = 0; said.length = 0;
  net.reply = (url, body) => ({ ok: true, body: { row: "rooftop/chimney", row_status: body.answer === "fix" ? "next" : "done" } });
  let c = cards().find((x) => x.dataset.ask === "1-a");
  await ctl(c, "fix").click(); await settle();
  assert.deepEqual(net.posts.at(-1)[1], { answer: "fix", words: "only the lower half fades" });
  assert.match(said.at(-1)[1], /^Kept, and nothing lands\. chimney goes to a worker/);
  assert.equal(m.askWords.has("1-a"), false);
  c = cards().find((x) => x.dataset.ask === "2-b");
  await ctl(c, "not_needed").click(); await settle();
  assert.deepEqual(net.posts.at(-1), ["/api/asks/2-b", { answer: "not_needed" }]);
  assert.match(said.at(-1)[1], /^Closed as not needed any more/);
  c = cards().find((x) => x.dataset.ask === "3-c");
  await ctl(c, "more").click();
  c = cards().find((x) => x.dataset.ask === "3-c");
  // Choosing the other card sends nothing: the button beside the list
  // does, and it is off until a card is chosen (GitHub issue 115).
  const sentBefore = net.posts.length;
  assert.equal(ctl(c, "duplicate-send").disabled, true, "no card chosen: the answer is off");
  assert.equal(ctl(c, "duplicate-send").textContent, "ANSWER: NO, A DUPLICATE");
  await ctl(c, "duplicate").change("2-b"); await settle();
  assert.equal(net.posts.length, sentBefore, "choosing a card sends nothing");
  assert.equal(ctl(c, "duplicate-send").disabled, false);
  // What is chosen stays through a redraw.
  m.drawAsks();
  c = cards().find((x) => x.dataset.ask === "3-c");
  assert.equal(ctl(c, "duplicate").value, "2-b");
  assert.equal(ctl(c, "duplicate-send").disabled, false);
  await ctl(c, "duplicate-send").click(); await settle();
  assert.deepEqual(net.posts.at(-1), ["/api/asks/3-c", { answer: "no", duplicate_of: "2-b" }]);
  c = cards().find((x) => x.dataset.ask === "3-c");
  await ctl(c, "no").click(); await settle();
  assert.deepEqual(net.posts.at(-1), ["/api/asks/3-c", { answer: "no" }]);
});

test("answered, running, came-back, rowless and grouped cards draw", async () => {
  const group = { id: "5-e", n: 2, by: "--only", row: "rooftop/tiles" };
  net.asks = [
    gate({ id: "4-d", short: "AAAA", state: "yes", answered_ms: now }),
    gate({ id: "5-e", short: "BBBB", row: "rooftop/tiles", group, differs: "a" }),
    gate({ id: "6-f", short: "CCCC", row: "rooftop/tiles", group, differs: "b" }),
    gate({ id: "7-g", short: "DDDD", state: "running", ran: { state: "running", at_ms: now, lines: ["checking"] } }),
    gate({ id: "8-h", short: "EEEE", state: "used", ran: { state: "failed", done_ms: now, lines: ["FAIL (tests)"] } }),
    gate({ id: "9-i", short: "FFFF", came_back: { at_ms: now, why: "Your yes to this was not run." } }),
    { id: "10-j", short: "GGGG", kind: "REGISTRY PUBLISH", command: "registry publish", state: "open", made_ms: now, says: "Publish 3 themes.", argv: [] },
    gate({ id: "11-k", short: "HHHH", game: "hilltop", row: "hilltop/gate", clip: { id: "hilltop.a.001" } }),
    { id: "12-l", short: "JJJJ", kind: "PAID PICTURES", command: "theme generate", game: "rooftop", state: "open", made_ms: now, line: "Pay for 6 pictures of rooftop", says: "Pay for 6 pictures.", cost: "about $1.20 for 6 pictures", argv: [],
      buttons: [{ word: "YES", answer: "yes", title: "y" }, { word: "NO", answer: "no", title: "n" }, { word: "KEEP IT AND FIX THIS", answer: "fix", title: "f" }, { word: "NOT NEEDED ANY MORE", answer: "not_needed", title: "x" }] },
  ];
  net.posts.length = 0;
  net.reply = () => ({ ok: true, body: {} });
  await m.refreshAsks();
  const by = (id) => cards().find((x) => x.dataset.ask === id);
  assert.equal(cards().length, 9);
  assert.match(by("4-d").querySelector(".card-stands").textContent, /YOU SAID YES: WAITS, 2 OF 2/);
  assert.equal(ctl(by("4-d"), "yes"), undefined);
  assert.ok(ctl(by("4-d"), "more"));
  assert.equal(by("7-g").querySelector(".card-line").textContent, "checking");
  assert.match(by("8-h").querySelector(".card-question").textContent, /^FAIL \(tests\) \(/);
  assert.equal(by("9-i").querySelector(".card-back").textContent, "YOUR YES WAS NOT RUN: ANSWER AGAIN");
  assert.ok(ctl(by("9-i"), "not_needed") && ctl(by("9-i"), "yes"));
  assert.equal(ctl(by("10-j"), "fix-open"), undefined, "no row: no KEEP IT AND FIX THIS");
  assert.equal(ctl(by("10-j"), "yes").textContent, "YES");
  assert.ok(ctl(by("10-j"), "yes").classList.contains("primary") && !ctl(by("10-j"), "yes").classList.contains("paid"));
  // A card that pays for pictures: its yes says what it pays, is of the
  // paid kind, and is written as what it does and the tab.
  const yes = ctl(by("12-l"), "yes");
  assert.equal(yes.textContent, "YES, PAY ABOUT $1.20 FOR 6 PICTURES · PAID");
  assert.ok(yes.classList.contains("paid") && !yes.classList.contains("primary"), yes.className);
  assert.deepEqual(yes.children.map((x) => [x.className, x.textContent]), [["what", "YES, PAY ABOUT $1.20 FOR 6 PICTURES"], ["sep", " · "], ["paid-tab", "PAID"]]);
  assert.equal(ctl(by("12-l"), "no").textContent, "NO");
  assert.ok(ctl(by("10-j"), "not_needed"));
  assert.match(by("11-k").querySelector(".card-other").textContent, /FOR HILLTOP/);
  assert.match(by("5-e").querySelector(".card-question").textContent, /^--only a: /);
  const head = page.querySelector(".ask-group");
  assert.match(head.textContent, /2 CARDS FOR TILES, ALIKE BUT FOR --ONLY/);
  await head.querySelector("button").click(); await settle();
  assert.deepEqual(net.posts.map(([u, b]) => [u, b.answer]), [["/api/asks/5-e", "yes"], ["/api/asks/6-f", "yes"]]);
});
