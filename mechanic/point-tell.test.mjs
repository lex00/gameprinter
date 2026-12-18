// node --test mechanic/point-tell.test.mjs
//
// Point and tell on the screen page (point-tell.js, GitHub issue 211): a
// click or a drag is a box on the screen, the box goes to the model's
// frame as fractions of its canvas, what is under it is named as the
// report names it, and the screen page wires the key, the box and REPORT
// IT to api/report; the model's frame answers `under` and `played`.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { ASK_WORDS, CHOICES, CLICK, LEAD_FRAMES, POINT_KEY, askInput, boxFrom, choiceWords, clipStart, modelFraction, reportBody, reportState, reportWorkspace, screenPoint, sideOf, underThings, underWords } from "./point-tell.js";

const read = (p) => readFileSync(fileURLToPath(new URL(p, import.meta.url)), "utf8");

test("a pointer is a pixel of the canvas, wherever the page draws it", () => {
  const r = { left: 100, top: 50, width: 512, height: 480 };
  assert.deepEqual(screenPoint(100, 50, r, 256, 240), { x: 0, y: 0 });
  assert.deepEqual(screenPoint(356, 290, r, 256, 240), { x: 128, y: 120 });
  assert.deepEqual(screenPoint(9999, -5, r, 256, 240), { x: 255, y: 0 });
  // Full screen: the picture fitted in a wider box, bars at its sides.
  const full = { left: 0, top: 0, width: 1920, height: 960 };
  assert.deepEqual(screenPoint(448, 0, full, 256, 240), { x: 0, y: 0 });
  assert.deepEqual(screenPoint(960, 480, full, 256, 240), { x: 128, y: 120 });
});

test("a click is a cell-sized box around the spot, a drag its own box, both kept on the canvas", () => {
  assert.deepEqual(boxFrom({ x: 100, y: 100 }, { x: 101, y: 100 }, 256, 240), { x: 92, y: 92, w: CLICK, h: CLICK });
  assert.deepEqual(boxFrom({ x: 2, y: 2 }, { x: 2, y: 2 }, 256, 240), { x: 0, y: 0, w: CLICK, h: CLICK });
  assert.deepEqual(boxFrom({ x: 50, y: 60 }, { x: 10, y: 20 }, 256, 240), { x: 10, y: 20, w: 41, h: 41 });
  // A theme drawn four times the game: the click's box is four times too.
  assert.deepEqual(boxFrom({ x: 400, y: 400 }, { x: 405, y: 400 }, 1024, 960, 4), { x: 368, y: 368, w: 64, h: 64 });
});

test("the box goes to the model's frame as fractions of its canvas, in the board's place beside the original", () => {
  assert.deepEqual(modelFraction({ x: 64, y: 60, w: 32, h: 30 }, 256, 240), [0.25, 0.25, 0.125, 0.125]);
  // The model drawn in a part of the screen (its visible box).
  const f = modelFraction({ x: 8, y: 0, w: 120, h: 120 }, 256, 240, [8, 8, 240, 224]);
  assert.deepEqual(f, [0, 0, 0.5, 0.5]);
});

test("the side is the screen pointed at, and what is under it is named topmost first", () => {
  assert.equal(sideOf("side", "a"), "original");
  assert.equal(sideOf("side", "b"), "model");
  assert.equal(sideOf("solo", "a"), "model");
  assert.equal(sideOf("top", "a"), "both");
  const u = { hits: [{ body: 3, kind: "frog", picture: "sprites/frog_0.png", art: "art/frog.png", x: 1, y: 2 }, { body: 1, kind: "fly", picture: "sprites/fly.png", art: null }], art: [{ file: "art/frog.png" }] };
  const things = underThings(u);
  assert.equal(things.length, 2);
  assert.deepEqual(things[0], { what: "body", kind: "frog", picture: "sprites/frog_0.png", art: "art/frog.png", body: 3, x: 1, y: 2 });
  assert.equal(underWords(things), "the frog (art/frog.png)");
  assert.deepEqual(underThings({ hits: [], art: [{ file: "art/sky.png" }] }), [{ what: "art", art: "art/sky.png" }]);
  assert.equal(underWords([]), "nothing the model draws there (the level or the background)");
  assert.equal(underWords(underThings(null)), "nothing the model draws there (the level or the background)");
});

test("the report's body has the words, the box, what is under it and the frame's way back", () => {
  const b = reportBody({ words: " too dark ", choice: "look", box: { x: 1, y: 2, w: 3, h: 4 }, under: [], view: "side", side: "model", pictures: "moss-paper", frame: 400, modelFrame: 399, link: { path: "abc", start: 100, inputs: "x" } });
  assert.deepEqual(b, { words: "too dark", choice: "look", box: [1, 2, 3, 4], under: [], view: "side", side: "model", pictures: "moss-paper", frame: 400, model_frame: 399, path: "abc", start: 100, inputs: "x" });
  assert.equal(reportBody({ box: { x: 0, y: 0, w: 1, h: 1 }, frame: NaN }).frame, null);
  assert.equal(clipStart(1000), 1000 - LEAD_FRAMES);
  assert.equal(clipStart(10), 0);
  assert.equal(choiceWords("look"), "wrong look");
  assert.deepEqual(CHOICES.map((c) => c.key), ["missing", "position", "look", "sound", "react"]);
});

test("the screen page holds the game while pointing, takes the box and posts the report; the model's frame answers under and played", () => {
  const page = read("screen.js");
  const html = read("screen.html");
  assert.equal(POINT_KEY, "KeyT");
  assert.match(html, /id="point"/);
  assert.match(html, /id="point-tell"/);
  assert.match(html, /id="point-send"/);
  assert.match(page, /if \(pointing\) acc = 0;/);
  assert.match(page, /e\.code === POINT_KEY && !gameKey\(e\.code\)/);
  assert.match(page, /api\("api\/report", body\)/);
  assert.match(page, /askModel\(\{ gp: "under", box: pointFraction\(p\) \}\)/);
  const preview = read("../scripts/web/page/preview.js");
  assert.match(preview, /m\.gp === "under"[\s\S]{0,600}t\.under/);
  assert.match(preview, /m\.gp === "played"[\s\S]{0,400}framesText\(steps\.slice\(0, watched\.at\)\)/);
  const fn = (name) => preview.slice(preview.indexOf(`function ${name}(`)).match(/^[\s\S]*?\n}\n/)[0];
  const { parseFrames, framesText, artUnder, mostOver } = new Function(`${fn("parseFrames")}\n${fn("framesText")}\n${fn("artUnder")}\n${fn("mostOver")}\nreturn { parseFrames, framesText, artUnder, mostOver };`)();
  const text = "gp-frames 1\n00\n81\n04 02\n00 r\n10 01 r\n";
  assert.equal(framesText(parseFrames(text)), text);
  // A large-art frame 256 by 240 game pixels; places in sixteenths.
  const a = { size: [256, 240], draws: [[["stage", 0], 0, 0, 4096, 3840], [["art", "art/frog.png"], 1024, 960, 512, 512], [["art", "art/fly.png"], 1200, 1000, 128, 128], [["art", "art/far.png"], 3000, 3000, 64, 64]] };
  const under = artUnder(a, [0.25, 0.25, 0.125, 0.125]);
  assert.deepEqual(under.map((x) => x.file), ["art/fly.png", "art/frog.png"], "topmost first, the stage and what is outside left out");
  assert.equal(mostOver(under, [0.25, 0.25, 0.125, 0.13]), "art/frog.png");
  assert.equal(mostOver([], [0, 0, 1, 1]), null);
});

// GitHub issue 276 (from 211): a report opens the workspace of what it
// names, closes with its row, and the editor's "what is this?" ask is on
// the screen page.
test("a report's link opens the workspace of the theme's pictures it names, the actor's poses unfolded", () => {
  const row = { mechanic: "report-frog", status: "next", report: "mosshop/themes/moss-paper-src/reports/001.toml", look: "moss-paper", asset: { kind: "frog", actor: "hopper" } };
  assert.equal(reportWorkspace(row), "screen.html?page=poses&look=moss-paper&actor=hopper");
  assert.equal(reportWorkspace({ ...row, asset: { kind: "frog", art: "art/frog.png" } }), "screen.html?page=poses&look=moss-paper");
  assert.equal(reportWorkspace({ ...row, look: undefined }), null, "the game's own pictures have no workspace");
  assert.equal(reportWorkspace({ mechanic: "walk", look: "moss-paper" }), null, "a row that is no report");
  const page = read("screen.js");
  assert.match(page, /const ws = reportWorkspace\(r\);[\s\S]{0,200}a\.href = ws;/);
});

test("a report shows as closed once its row is done", () => {
  const row = { mechanic: "report-frog", status: "next", report: "mosshop/reports/001.toml" };
  assert.equal(reportState(row), "open");
  assert.equal(reportState({ ...row, status: "agent working" }), "open");
  assert.equal(reportState({ ...row, status: "done" }), "closed");
  assert.equal(reportState({ mechanic: "walk", status: "done" }), null);
  const page = read("screen.js");
  assert.match(page, /const rs = reportState\(r\);[\s\S]{0,300}"REPORT CLOSED" : "REPORT OPEN"/);
});

test("WHAT IS THIS? is on the screen page and asks as the editor asks", () => {
  const b = askInput({ recording: "mosshop.walk.001", frame: 412, box: { x: 96, y: 120, w: 16, h: 16 }, side: "model", things: [{ what: "body", kind: "frog" }], modelFrame: 410 });
  assert.equal(ASK_WORDS, "what is this?");
  assert.deepEqual(b, {
    v: 1, actor: "person", kind: "request", text: "what is this?",
    data: { ask: "explain", side: "model", frame: 412, recording: "mosshop.walk.001", choice: null, label: null,
      rect: { x: 96, y: 120, w: 16, h: 16 },
      point: { rect: { x: 96, y: 120, w: 16, h: 16 }, things: [{ what: "body", kind: "frog" }], model_frame: 410 } },
  });
  assert.equal(askInput({ recording: null, frame: NaN, box: { x: 0, y: 0, w: 1, h: 1 }, side: "both" }).data.frame, null);
  // The editor's question is the same turn (editor/src/point.ts questionInput).
  const editor = read("../editor/src/point.ts");
  assert.match(editor, /ask: "explain"/);
  assert.match(editor, /export const ASK_WORDS = "what is this\?";/);
  const html = read("screen.html");
  const page = read("screen.js");
  assert.match(html, /id="point-ask"[^>]*>WHAT IS THIS\?</);
  assert.match(page, /\$\("point-ask"\)\.addEventListener\("click"[^\n]*sendAsk\(\)/);
  assert.match(page, /api\(`\/api\/capture\/\$\{encodeURIComponent\(game\)\}\/input`, body\)/);
});
