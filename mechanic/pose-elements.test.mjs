// node --test mechanic/pose-elements.test.mjs
//
// Room pieces and other pictures in the pose workspace (pose-elements.js;
// GitHub issue 139): what the rail's group and one element's panel decide,
// on made-up replies of api/elements, and that the page has their parts.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { RAIL_HEAD, ONLY_NO_MODEL, elementAddress, elementRoute, railHead, kindTag, inRail, candidateLine, pickable, pickDefault, candidatePicture, nudgeStep, nudged, nudgeWords, NUDGE_SCALE_STEP, approveWhy, generateBody, placeWords, placeCaption, sendsWords, originalCaption, referenceWhat, sentLine, removeControl, sendControl, wordsDangling, danglingSays } from "./pose-elements.js";
import { poseAddress, poseRoute } from "./pose-refs.js";

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8");

// Made-up lines of api/elements?look=alook.
const barrel = { id: "wall-barrel", class: "item", kind: "prompt", regenerable: true, approved: false, kept: false, candidates: 2, making: false, outputs: [{ file: "pieces/wall-barrel.png", size: [32, 32], there: true, room_piece: true }] };
const sign = { id: "sign", class: "block", kind: "derived", regenerable: false, approved: false, kept: false, candidates: 0, making: false, outputs: [{ file: "art/sign.png", size: [32, 32], there: true, room_piece: false }] };
const crank = { ...sign, id: "crank", kind: "script" };
const plaque = { ...sign, id: "plaque", kind: "adopted", class: "unknown", kept: true };

// Made-up candidates of api/elements/wall-barrel, oldest first.
const sha = (c) => c.repeat(64);
const cands = [
  { sha256: sha("a"), round: 1, model: "seedream5.5", credits: 2, kept: true, approved: true, outputs: [{ file: "pieces/wall-barrel.png" }], fit: { iou: 0.914 } },
  { sha256: sha("b"), round: 2, model: "gpt_image_2", credits: 8, kept: false, approved: false, outputs: [{ file: "pieces/wall-barrel.png" }] },
  { sha256: sha("c"), round: 3, model: "seedream5.5", credits: 2, kept: true, approved: false, outputs: [], not_built: "no object was found" },
  { sha256: sha("d"), round: 4, model: "seedream5.5", credits: 2, kept: true, approved: false, outputs: [{ file: "pieces/wall-barrel.png" }], fit: { iou: 0.8 } },
];
const one = { ...barrel, candidates: cands, making: null };

test("an element's address names it, and back, forward and reload read it from the address", () => {
  assert.equal(elementAddress("alook", "wall-barrel"), "?page=poses&look=alook&element=wall-barrel");
  assert.equal(elementAddress("alook", null), "?page=poses&look=alook");
  assert.equal(elementRoute("?page=poses&look=alook&element=wall-barrel"), "wall-barrel");
  assert.equal(elementRoute("?page=poses&look=alook"), null);
  assert.equal(elementRoute("?look=alook&element=wall-barrel"), null, "the screen page opens none");
  assert.equal(elementRoute("?page=poses&look=alook&prompts=1&element=wall-barrel"), null, "the PROMPTS list is not an element's");
  assert.equal(elementRoute("?page=poses&look=alook&pose=R01&element=wall-barrel"), null, "a pose named is a pose's address");
  // A pose's address names no element, and the pose workspace reads an
  // element's address as its own page with no pose open.
  assert.equal(elementRoute(poseAddress("alook", "R01")), null);
  const at = poseRoute(elementAddress("alook", "wall-barrel"));
  assert.deepEqual([at.page, at.look, at.pose, at.prompts, at.remake], [true, "alook", null, false, null]);
});

test("the rail's group says how many pictures it holds, and each entry its kind", () => {
  assert.equal(railHead(76), "ROOM PIECES AND OTHER PICTURES · 76");
  assert.equal(RAIL_HEAD, "ROOM PIECES AND OTHER PICTURES");
  assert.deepEqual(kindTag(barrel), { word: "PROMPT", tone: "" });
  assert.deepEqual(kindTag({ ...barrel, approved: true }), { word: "PROMPT · APPROVED", tone: "ok" });
  assert.deepEqual(kindTag({ ...barrel, making: true }), { word: "MAKING", tone: "work" });
  assert.deepEqual(kindTag(sign), { word: "DERIVED", tone: "ask" });
  assert.deepEqual(kindTag(crank), { word: "SCRIPT", tone: "ask" });
  assert.deepEqual(kindTag(plaque), { word: "ADOPTED · KEPT", tone: "ask" });
});

test("the filter leaves only the pictures no model made", () => {
  const all = [barrel, sign, crank, plaque];
  assert.deepEqual(all.filter((e) => inRail(e)).map((e) => e.id), ["wall-barrel", "sign", "crank", "plaque"]);
  assert.deepEqual(all.filter((e) => inRail(e, true)).map((e) => e.id), ["sign", "crank", "plaque"]);
  assert.equal(ONLY_NO_MODEL, "ONLY THOSE NO MODEL MADE");
});

test("a candidate's line gives its round, model, credits and fit, and what is so of it", () => {
  assert.equal(candidateLine(cands[0]), "r1 · seedream5.5 · 2 cr · fit 91% · APPROVED");
  assert.equal(candidateLine(cands[1]), "r2 · gpt_image_2 · 8 cr · PICTURE GONE");
  assert.equal(candidateLine(cands[2]), "r3 · seedream5.5 · 2 cr · NOT BUILT: no object was found");
  assert.equal(candidateLine(cands[3]), "r4 · seedream5.5 · 2 cr · fit 80%");
});

test("a candidate is picked only with a picture the steps built, and the approved one is picked first", () => {
  assert.deepEqual(cands.map(pickable), [true, false, false, true]);
  assert.equal(pickDefault(one), sha("a"), "the approved one");
  assert.equal(pickDefault({ candidates: cands.slice(1) }), sha("d"), "else the newest that can be picked");
  assert.equal(pickDefault({ candidates: cands.slice(1, 3) }), null);
  assert.equal(pickDefault({}), null);
});

test("a candidate's picture is what the steps built, else what the model made", () => {
  assert.deepEqual(candidatePicture(cands[0], "pieces/wall-barrel.png"), { rest: `/built/${sha("a")}.png`, more: "&output=pieces%2Fwall-barrel.png" });
  assert.deepEqual(candidatePicture(cands[0]), { rest: `/built/${sha("a")}.png`, more: "" });
  assert.deepEqual(candidatePicture(cands[2], "pieces/wall-barrel.png"), { rest: `/${sha("c")}.png`, more: "" });
});

test("APPROVE says why it can't be pressed, and is free for a picked candidate that is not the approved one", () => {
  assert.equal(approveWhy(one, sha("d")), "");
  assert.match(approveWhy(one, sha("a")), /approved one already/);
  assert.match(approveWhy(one, sha("b")), /no picture built/);
  assert.match(approveWhy(one, null), /Pick a candidate first/);
  assert.match(approveWhy({ ...one, candidates: [] }, null), /no candidate yet/);
  assert.match(approveWhy({ ...one, making: { state: "making" } }, sha("d")), /being made/);
  assert.match(approveWhy({ ...sign, candidates: [] }, null), /Only a picture a model made/);
});

test("GENERATE posts the words in the box, one model and one picture", () => {
  assert.deepEqual(generateBody("A barrel.", "seedream5.5"), { words: "A barrel.", count: 1, models: ["seedream5.5"] });
  assert.deepEqual(generateBody("A barrel.", ""), { words: "A barrel.", count: 1 });
});

test("the line under the picture in place says the room piece, its rules and what it is shown with", () => {
  const o = { file: "pieces/wall-barrel.png", placed: { piece: "barrel", size: [32, 32], rules: ["#+ room_at tap barrel -6 2"] }, shown_with: [{ picture: "pieces/handle.png", at: [-6, 10], over: true }, { picture: "pieces/plate.png", at: [4, 0], over: false }], missing: [] };
  assert.equal(placeWords(o), "Room piece barrel, 32 by 32, placed by #+ room_at tap barrel -6 2. Shown with pieces/handle.png at -6, 10 and pieces/plate.png at 4, 0 (under it).");
  assert.equal(placeWords({ file: "art/sign.png", placed: null, shown_with: [], missing: [] }), "Its record names nothing it is shown with ([[shown_with]]), so it is drawn alone.");
  assert.match(placeWords({ ...o, shown_with: [], missing: ["pieces/handle.png is not in the theme, so pieces/wall-barrel.png is shown without it"] }), /handle\.png is not in the theme/);
  assert.equal(placeCaption(one, sha("d")), "IN PLACE, LEFT TO RIGHT: THE GAME'S OWN WHERE GP HAS IT, THE THEME'S, r4; AT THE GAME'S SIZE AND ENLARGED");
  assert.equal(placeCaption(one, null), "IN PLACE, AT THE GAME'S SIZE AND ENLARGED");
});

test("the line under the words says the model, the ratio, the quality, the credits and a call that would be refused", () => {
  assert.equal(sendsWords({ model: "seedream5.5", ratio: "1:1", quality: "none", credits: 2, plan_problems: [] }), "seedream5.5 · 1:1 · quality none · 2 credits a picture");
  assert.match(sendsWords({ model: "m", ratio: "1:1", quality: "none", plan_problems: ["@style: it is not there"] }), /the call would be refused: @style: it is not there$/);
  assert.equal(sendsWords(null), "");
});

// A made-up output with the game's own picture of it, and one with none.
const cut = { there: true, size: [32, 16], sha256: sha("e"), says: "32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel", stale: null, sent_as: null, outline_sent_as: null };
const withOriginal = { file: "pieces/wall-barrel.png", original: cut };
const noOriginal = { file: "art/sign.png", original: { there: false, why: "art/sign.png is no room piece", sent_as: null, outline_sent_as: null } };
const style = { tag: "style", from: "theme:pieces/handle.png", sha256: "unknown", outline: false, original: false, there: true };
const orig = { tag: "orig", from: "orig:pieces/wall-barrel.png", sha256: "unknown", outline: false, original: true, there: true };
const outline = { tag: "outline", from: "outline:orig:pieces/wall-barrel.png", sha256: "unknown", outline: true, original: true, there: true };

test("the original's caption says its size and where it was cut, or that there is none", () => {
  assert.equal(originalCaption(withOriginal), "THE ORIGINAL · 32 by 16 · the game's own pixels: 32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel");
  assert.match(originalCaption({ original: { ...cut, stale: "art.txt's room rules changed since this was cut" } }), / · art\.txt's room rules changed since this was cut$/);
  assert.equal(originalCaption(noOriginal), "NO ORIGINAL");
  assert.equal(originalCaption({ file: "a.png" }), "THE ORIGINAL", "left out of the reply while it is being made");
});

test("REFERENCES SENT names each reference the next call sends, and each has a REMOVE that posts its tag alone", () => {
  assert.equal(sentLine({ references: [] }), "REFERENCES SENT: none. The call sends the words alone.");
  assert.equal(sentLine({ references: [orig, outline, style] }), "REFERENCES SENT: @orig (the original) · @outline (the original's silhouette) · @style (theme:pieces/handle.png)");
  assert.equal(sentLine({ references: [{ ...style, there: false }] }), "REFERENCES SENT: @style (theme:pieces/handle.png, NOT THERE)");
  assert.equal(referenceWhat({ tag: "outline", from: "outline:theme:art/barrel.png", outline: true, original: false }), "the silhouette of theme:art/barrel.png");
  for (const r of [orig, outline, style]) {
    const c = removeControl(r);
    assert.equal(c.label, "REMOVE");
    assert.deepEqual(c.body, { remove: r.tag });
    assert.ok(c.title.includes(`@${r.tag}`) && c.title.includes("Nothing is sent now"));
  }
});

test("SEND THE ORIGINAL and SEND ITS OUTLINE are on while the record sends them, and take no press to turn on with no original", () => {
  const v = { kind: "prompt", making: null };
  const off = sendControl(v, withOriginal, "orig");
  assert.deepEqual([off.pressed, off.disabled, off.body], [false, false, { output: "pieces/wall-barrel.png", orig: true }]);
  assert.match(off.title, /as @orig, saved to the record/);
  const on = sendControl(v, { ...withOriginal, original: { ...cut, sent_as: "orig" } }, "orig");
  assert.deepEqual([on.pressed, on.disabled, on.body], [true, false, { output: "pieces/wall-barrel.png", orig: false }]);
  const line = sendControl(v, { ...withOriginal, original: { ...cut, outline_sent_as: "outline" } }, "outline");
  assert.deepEqual([line.pressed, line.body], [true, { output: "pieces/wall-barrel.png", outline: false }]);
  assert.deepEqual(sendControl(v, withOriginal, "outline").body, { output: "pieces/wall-barrel.png", outline: true });
  const none = sendControl(v, noOriginal, "orig");
  assert.deepEqual([none.pressed, none.disabled], [false, true]);
  assert.equal(none.title, "There is no original to send: art/sign.png is no room piece");
  // One the record sends can be turned off though its original is gone.
  assert.equal(sendControl(v, { ...noOriginal, original: { ...noOriginal.original, sent_as: "orig" } }, "orig").disabled, false);
  assert.equal(sendControl({ kind: "prompt", making: { state: "making" } }, withOriginal, "orig").disabled, true);
  assert.equal(sendControl({ kind: "adopted" }, withOriginal, "orig").disabled, true);
});

test("words that name a reference the call does not send are flagged, and GENERATE is said to be refused", () => {
  const p = { references: [orig], dangling: [] };
  assert.deepEqual(wordsDangling("Draw it like @orig.", p), []);
  assert.deepEqual(wordsDangling("Match @style's planks, as @orig.", p), ["style"]);
  // What the server found in the whole prompt counts while the box holds
  // the record's words.
  assert.deepEqual(wordsDangling("A barrel.", { references: [], dangling: ["look"] }), ["look"]);
  assert.deepEqual(wordsDangling("A barrel.", { references: [], dangling: ["look"] }, false), []);
  assert.equal(danglingSays([]), "");
  assert.equal(danglingSays(["style"]), "THE WORDS NAME @style, WHICH IS NOT SENT: take its sentence out of the words, or send it. GENERATE is refused until then.");
  assert.equal(danglingSays(["style", "look"]), "THE WORDS NAME @style, @look, WHICH ARE NOT SENT: take their sentences out of the words, or send them. GENERATE is refused until then.");
});

test("the page has the panel's parts, the editor hooks the module in, and the server serves it", () => {
  const html = read("screen.html");
  for (const id of ["pose-element", "element-head", "element-kind", "element-why", "element-output", "element-shipped", "element-place", "element-place-says", "element-placed", "element-candidates", "element-none", "element-words", "element-prompt", "element-sends", "element-composed", "element-refs", "element-original", "element-original-why", "element-outline", "element-sent", "element-dangling", "element-send-orig", "element-send-outline", "element-model", "element-generate", "element-approve", "element-close", "element-says"]) {
    assert.ok(html.includes(`id="${id}"`), `screen.html has #${id}`);
  }
  // The panel is in the pose workspace's section, after the remake panel.
  const poses = html.slice(html.indexOf('<section id="poses"'), html.indexOf('<section id="prompts"'));
  assert.ok(poses.indexOf('id="pose-element"') > poses.indexOf('id="pose-remake"'));
  // Every id the module asks the page for is in the page, or is one the
  // module makes itself.
  const js = read("pose-elements.js");
  const made = new Set(["element-rail"]);
  for (const m of js.matchAll(/\$\("([a-z-]+)"\)/g)) {
    assert.ok(made.has(m[1]) || html.includes(`id="${m[1]}"`), `#${m[1]} is in screen.html`);
  }
  const editor = read("pose-editor.js");
  assert.ok(editor.includes('import * as elements from "./pose-elements.js";'));
  assert.ok(editor.includes("elements.rail(ul);"), "the rail draws the group");
  assert.ok(editor.includes("elements.elementRoute(location.search)"), "the address opens an element");
  assert.ok(editor.includes("elements.init({"));
  // The group stands under OTHER SPRITES: it is drawn after the others.
  assert.ok(editor.indexOf("elements.rail(ul);") > editor.indexOf("for (const [label, ps] of rail.others) group(label, ps, true);"));
  const css = read("screen.css");
  for (const rule of ["#pose-element {", "#pose-element[hidden]", "#element-bar {", "#pose-list .rail-element-filter .btn"]) assert.ok(css.includes(rule), `screen.css has ${rule}`);
  // The entries keep classes of their own, so the poses' filter and count
  // leave them be.
  assert.ok(!/className = "[^"]*\brail-(pose|group|remake|other)\b/.test(js));
});

test("a nudge press moves one game pixel of the output, scales a step, and RESET takes it away", () => {
  const o = { file: "pieces/cask.png", size: [96, 128], original: { size: [48, 64] } };
  assert.equal(nudgeStep(o), 2);
  assert.equal(nudgeStep({ size: [32, 32] }), 1);
  const c = { sha256: sha("a"), round: 4 };
  assert.deepEqual(nudged(c, "left", 2), { by: [-2, 0], scale: 100 });
  const n = { ...c, nudge: { by: [-2, 0], scale: 100 } };
  assert.deepEqual(nudged(n, "down", 2), { by: [-2, 2], scale: 100 });
  assert.deepEqual(nudged(n, "bigger", 2), { by: [-2, 0], scale: 100 + NUDGE_SCALE_STEP });
  assert.deepEqual(nudged(n, "reset", 2), { by: [0, 0], scale: 100 });
  assert.match(nudgeWords(c, 2), /where the record's steps put it/);
  assert.match(nudgeWords({ ...c, nudge: { by: [-4, 2], scale: 96 } }, 2), /nudged 2 left and 1 down \(game pixels\), at 96%/);
  assert.match(nudgeWords(null, 2), /Pick a candidate/);
});

test("a nudged candidate's built picture is asked for by its own hash", () => {
  const c = { sha256: sha("a"), outputs: [{ file: "pieces/wall-barrel.png", sha256: sha("e") }], nudge: { by: [2, 0], scale: 100 } };
  assert.deepEqual(candidatePicture(c, "pieces/wall-barrel.png"), { rest: `/built/${sha("a")}.png`, more: `&output=pieces%2Fwall-barrel.png&t=${sha("e").slice(0, 12)}` });
});
