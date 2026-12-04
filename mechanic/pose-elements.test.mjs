// node --test mechanic/pose-elements.test.mjs
//
// Room pieces and other pictures in the pose workspace (pose-elements.js;
// GitHub issue 139): what the rail's group and one element's panel decide,
// on made-up replies of api/elements, and that the page has their parts.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { RAIL_HEAD, ONLY_NO_MODEL, elementAddress, elementRoute, railHead, kindTag, inRail, candidateLine, pickable, pickDefault, candidatePicture, approveWhy, generateBody, placeWords, placeCaption, sendsWords } from "./pose-elements.js";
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
  assert.equal(placeCaption(one, sha("d")), "IN PLACE: THE THEME'S ON THE LEFT, r4 ON THE RIGHT, AT THE GAME'S SIZE AND ENLARGED");
  assert.equal(placeCaption(one, null), "IN PLACE, AT THE GAME'S SIZE AND ENLARGED");
});

test("the line under the words says the model, the ratio, the quality, the credits and a call that would be refused", () => {
  assert.equal(sendsWords({ model: "seedream5.5", ratio: "1:1", quality: "none", credits: 2, plan_problems: [] }), "seedream5.5 · 1:1 · quality none · 2 credits a picture");
  assert.match(sendsWords({ model: "m", ratio: "1:1", quality: "none", plan_problems: ["@style: it is not there"] }), /the call would be refused: @style: it is not there$/);
  assert.equal(sendsWords(null), "");
});

test("the page has the panel's parts, the editor hooks the module in, and the server serves it", () => {
  const html = read("screen.html");
  for (const id of ["pose-element", "element-head", "element-kind", "element-why", "element-output", "element-shipped", "element-place", "element-place-says", "element-placed", "element-candidates", "element-none", "element-words", "element-prompt", "element-sends", "element-composed", "element-refs", "element-model", "element-generate", "element-approve", "element-close", "element-says"]) {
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
