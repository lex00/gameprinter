// node --test mechanic/pose-refs.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { removal, references, tagsNamed, dangling, danglingWords, cutSentences, anchorWords, anchorAsk, approveWhy, withPicture, candidateWords, boxOnPreview, typedBox, ownControl, recipeOf, paidLabel, paidParts, labelInto, sentWhy, buttonClass, LEAVE, DROP, poseAddress, poseRoute, poseStatus, inFilter, stageFit, POSE_FILTERS, MODELS, defaultModel, railParts, railWords, otherHead, anchorParts, sharedPictures, prunedHead } from "./pose-refs.js";
import { readFileSync } from "node:fs";

// A made-up pose as api/poses/CELL gives it.
const pose = {
  cell: "R02",
  refs: ["orig", "outline", "hat", "look", "face", "grip", "pose_R01"],
  look: "R01",
  face: "baker-head.png",
  extra: ["grip=hand-on-spoon.png"],
  pose_refs: ["R01"],
  run_tags: ["hat"],
  run_refs_on: true,
};

test("every reference but @orig has a control that takes it off", () => {
  const list = references(pose);
  assert.deepEqual(list.map((r) => r.tag), pose.refs);
  assert.equal(list[0].remove, null, "@orig is always sent");
  for (const r of list.slice(1)) assert.ok(r.remove, `@${r.tag} has a REMOVE`);
});

test("the face's control sends {face: null}, the look's {look: null}", () => {
  assert.deepEqual(removal("face", pose).body, { face: null });
  assert.deepEqual(removal("look", pose).body, { look: null });
  assert.deepEqual(removal("outline", pose).body, { outline: false });
});

test("a control changes its own reference and names no other", () => {
  assert.deepEqual(removal("pose_R01", pose).body, { remove_pose: "R01" });
  assert.deepEqual(removal("grip", pose).body, { remove_extra: "grip" });
  assert.deepEqual(removal("hat", pose).body, { run_refs: false });
  for (const tag of pose.refs.slice(1)) {
    assert.equal(Object.keys(removal(tag, pose).body).length, 1, `@${tag} sends one field`);
  }
  assert.equal(removal("pose_R09", pose), null, "a pose that isn't sent has no control");
});

test("a prompt naming a reference that isn't sent is flagged", () => {
  const prompt = "Redraw @orig in chalk. Match @look's shading. Give him the face in @face: the same eyes.";
  assert.deepEqual(tagsNamed(prompt), ["orig", "look", "face"]);
  assert.deepEqual(dangling(prompt, pose.refs), []);
  assert.equal(danglingWords(prompt, pose.refs), "");
  // The look is taken off: its sentence is left behind.
  const after = pose.refs.filter((t) => t !== "look");
  assert.deepEqual(dangling(prompt, after), ["look"]);
  assert.match(danglingWords(prompt, after), /@look, WHICH IS NOT SENT/);
  // A longer tag is another reference, and an address is none.
  assert.deepEqual(dangling("See @pose_R011 and me@place.example.", ["pose_R01"]), ["pose_R011"]);
});

test("the sentences the server took out go from an edited box, the edit kept", () => {
  const box = "Redraw @orig in chalk, my new words. Match @look's shading. Keep the green ground.";
  assert.equal(
    cutSentences(box, ["Match @look's shading."]),
    "Redraw @orig in chalk, my new words. Keep the green ground.",
  );
  assert.equal(cutSentences("One.\nMatch @look.\nThree.", ["Match @look."]), "One.\nThree.");
  assert.equal(cutSentences(box, ["A sentence it hasn't."]), box);
});

test("a look anchor says how many poses follow it, and its GENERATE asks first", () => {
  // A pose no other follows says nothing and is sent as ever.
  assert.equal(anchorWords(pose), "");
  assert.equal(anchorAsk(pose), null);
  assert.equal(anchorAsk({ cell: "R02", anchor_of: [] }), null);
  const anchor = { cell: "R01", anchor_of: ["R02", "R03"] };
  assert.match(anchorWords(anchor), /^LOOK ANCHOR: 2 poses take their look from this \(R02, R03\)\./);
  assert.match(anchorWords({ cell: "R01", anchor_of: ["R02"] }), /^LOOK ANCHOR: 1 pose takes its look from this \(R02\)\./);
  const ask = anchorAsk(anchor);
  assert.match(ask.question, /R01 is the look anchor of 2 poses: R02, R03\./);
  assert.deepEqual(ask.body, { anchor: true }, "the yes sends what the server asks for");
  // Its yes is a paid label with the count of calls, one for each model
  // ticked; its no is the one word for declining what the page asks.
  assert.deepEqual([ask.yes, ask.no], ["MAKE THE ANCHOR AGAIN · 1 CALL · PAID", "NO, LEAVE IT"]);
  assert.equal(anchorAsk(anchor, 3).yes, "MAKE THE ANCHOR AGAIN · 3 CALLS · PAID");
  assert.equal(ask.no, LEAVE);
});

// GitHub issue 115, landing 3: the pose workspace, a window of its own.
test("the pose workspace's address names the look and the pose, and reads back as it was written", () => {
  assert.equal(poseAddress("chalk"), "?page=poses&look=chalk");
  assert.equal(poseAddress("chalk", "R02"), "?page=poses&look=chalk&pose=R02");
  assert.equal(poseAddress("chalk", "R02", true), "?page=poses&look=chalk&prompts=1");
  assert.equal(poseAddress("", null), "?page=poses");
  // A name with a space or an ampersand is one value.
  assert.deepEqual(poseRoute(poseAddress("soft chalk & slate", "R 1")), { page: true, look: "soft chalk & slate", pose: "R 1", prompts: false });
  assert.deepEqual(poseRoute("?page=poses&look=chalk&pose=R02"), { page: true, look: "chalk", pose: "R02", prompts: false });
  assert.deepEqual(poseRoute("?page=poses&look=chalk"), { page: true, look: "chalk", pose: null, prompts: false });
  // The PROMPTS list has no pose open.
  assert.deepEqual(poseRoute("?page=poses&look=chalk&pose=R02&prompts=1"), { page: true, look: "chalk", pose: null, prompts: true });
  // The screen page and the loop's page are not the workspace.
  assert.equal(poseRoute("?look=chalk").page, false);
  assert.equal(poseRoute("?page=loop").page, false);
  assert.equal(poseRoute("").page, false);
});

test("a pose's status on the rail is making, older words, approved or open, and the filter shows one of them", () => {
  const older = new Set(["R03"]);
  assert.deepEqual(poseStatus({ cell: "R01" }, older), { key: "open", word: "OPEN", tone: "" });
  assert.deepEqual(poseStatus({ cell: "R02", approved: true }, older), { key: "approved", word: "APPROVED", tone: "ok" });
  assert.deepEqual(poseStatus({ cell: "R03", approved: true }, older), { key: "older", word: "OLDER WORDS", tone: "warn" });
  // Older words are an approved pose's: an open pose of that cell is open.
  assert.equal(poseStatus({ cell: "R03", approved: false }, older).key, "open");
  // Being made wins over the rest.
  assert.deepEqual(poseStatus({ cell: "R03", approved: true, making: true }, older), { key: "making", word: "MAKING", tone: "work" });
  assert.equal(poseStatus({ cell: "R01", making: true }).key, "making");
  assert.equal(poseStatus({ cell: "R01" }).key, "open");
  // The filter: every status has its choice, and all shows all.
  const each = [{ cell: "a" }, { cell: "b", approved: true }, { cell: "R03", approved: true }, { cell: "d", making: true }].map((p) => poseStatus(p, older));
  assert.deepEqual(POSE_FILTERS.map(([k]) => k), ["all", "record", "open", "approved", "older", "making"]);
  // HAS A RECORD shows the poses the run keeps a record of, whatever
  // their status.
  assert.equal(inFilter({ key: "open", record: true }, "record"), true);
  assert.equal(inFilter({ key: "approved", record: false }, "record"), false);
  assert.equal(inFilter({ key: "open" }, "record"), false);
  const shown = (f) => each.filter((s) => inFilter(s, f)).map((s) => s.key);
  assert.deepEqual(shown("all"), ["open", "approved", "older", "making"]);
  assert.deepEqual(shown("open"), ["open"]);
  // A pose made with older words is approved too.
  assert.deepEqual(shown("approved"), ["approved", "older"]);
  assert.deepEqual(shown("older"), ["older"]);
  assert.deepEqual(shown("making"), ["making"]);
});

test("a pose is drawn in the stage at 4 to a game pixel, or at the largest whole step its pictures fit the stage at", () => {
  // Two pictures of a 32px pose in a wide stage: the editor's own 4.
  assert.equal(stageFit(32, 32, 2, 620, 256), 4);
  assert.equal(stageFit(64, 64, 2, 620, 256), 4);
  // The height takes whole steps: 128px at 2, and 64px in 176px at 2,
  // where a share of a pixel gave 2.75.
  assert.equal(stageFit(128, 128, 2, 2000, 256), 2);
  assert.equal(stageFit(64, 64, 2, 2000, 176), 2);
  // The width too: three pictures 64 wide with two gaps of 12 are 792 at
  // 4, which a centre of 620 cuts, and 600 at 3, which it holds.
  assert.equal(stageFit(64, 64, 3, 620, 256), 3);
  assert.equal(stageFit(64, 64, 3, 599, 256), 2);
  assert.equal(stageFit(64, 64, 3, 792, 256), 4);
  assert.equal(stageFit(64, 64, 3, 791, 256), 3);
  // Never under 1, and with no stage to read, the editor's own 4.
  assert.equal(stageFit(400, 64, 3, 620, 256), 1);
  assert.equal(stageFit(64, 64, 3, NaN, NaN), 4);
  assert.equal(stageFit(0, 0, 2, 620, 256), 4);
});

// GitHub issue 115, landing 4: six things seen on a real theme.
test("the model ticked for a pose is its approved recipe's, else its picked or last candidate's, else the run's", () => {
  const cands = [{ sha256: "aa", model: "gen4_image" }, { sha256: "bb", model: "nano_banana_2.1" }, { sha256: "cc", model: "gemini_image3.1_flash" }];
  const v = { cell: "R01", approved: true, approved_recipe: { model: "seedream5.5" }, picked: "bb", candidates: cands, run_model: "gpt_image_2" };
  assert.equal(defaultModel(v), "seedream5.5");
  // An open pose has no recipe to go by: its picked candidate's model.
  assert.equal(defaultModel({ ...v, approved: false }), "nano_banana_2.1");
  assert.equal(defaultModel({ ...v, approved: true, approved_recipe: null }), "nano_banana_2.1");
  // Nothing picked: the last candidate's.
  assert.equal(defaultModel({ ...v, approved: false, picked: "" }), "gemini_image3.1_flash");
  // No candidate: the run's own; and with none of them, no tick.
  assert.equal(defaultModel({ cell: "R09", candidates: [], run_model: "seedream5.5" }), "seedream5.5");
  assert.equal(defaultModel({ cell: "R09", candidates: [] }), "");
  assert.equal(defaultModel(null), "");
  // A model the bar doesn't offer is passed over for the next.
  assert.equal(defaultModel({ ...v, approved_recipe: { model: "unknown" } }), "nano_banana_2.1");
  // It is never the list's first for being first.
  assert.equal(MODELS[0], "gpt_image_2");
  assert.notEqual(defaultModel({ ...v, run_model: "" }), MODELS[0]);
  const js = readFileSync(new URL("./pose-editor.js", import.meta.url), "utf8");
  assert.ok(!/checked = m === "/.test(js), "no model is ticked by its name");
  assert.ok(js.includes("c.checked = c.value === m"), "the tick is the pose's own model");
});

test("the rail lists the poses with a record by character, and every other sprite behind one head", () => {
  const p = (cell, group, record, more = {}) => ({ cell, group, record, ...more });
  const poses = [
    p("V01", "pieces", false), p("R01", "mason", true, { candidates: 3, approved: true }), p("R02", "mason", true, { candidates: 1 }),
    p("A01", "pieces", true, { candidates: 9 }), p("T01", "lamp", false), p("T02", "lamp", false), p("R03", "mason", false),
  ];
  const r = railParts(poses);
  // The characters: a sprite with a pose that has a record, the one most
  // worked on first, each with its recorded poses only.
  assert.deepEqual(r.characters.map(([label, ps]) => [label, ps.map((x) => x.cell)]), [["pieces", ["A01"]], ["mason", ["R01", "R02"]]]);
  // The rest, by sprite: a character's pose with no record is among them.
  assert.deepEqual(r.others.map(([label, ps]) => [label, ps.map((x) => x.cell)]), [["pieces", ["V01"]], ["mason", ["R03"]], ["lamp", ["T01", "T02"]]]);
  assert.deepEqual(r.counts, { recorded: 3, characters: 2, rest: 4, sprites: 3 });
  assert.equal(railWords("chalk", r.counts), "chalk: 3 poses with a record, of 2 characters; 4 other poses of 3 sprites");
  assert.equal(otherHead(r.counts.rest), "OTHER SPRITES · 4");
  // A theme whose every pose has a record has no other sprites to say.
  const all = railParts([p("R01", "mason", true)]);
  assert.deepEqual(all.others, []);
  assert.equal(railWords("chalk", all.counts), "chalk: 1 pose with a record, of 1 character");
  assert.deepEqual(railParts([]).counts, { recorded: 0, characters: 0, rest: 0, sprites: 0 });
});

test("a pose's head lines are one line each, with the rest for when the line is opened", () => {
  const anchor = { cell: "A01", anchor_of: ["A02", "A03"], own_on: true };
  const a = anchorParts(anchor);
  assert.equal(a.line, "LOOK ANCHOR: 2 poses take their look from this (A02, A03).");
  assert.match(a.rest, /^It sends no @look itself/);
  assert.equal(`${a.line} ${a.rest}`, anchorWords(anchor), "the two parts are the whole line");
  assert.equal(anchorParts({ cell: "R02", anchor_of: [] }), null);
  const shared = sharedPictures({ cell: "A01", shared_pictures: [
    { picture: "sprite-4e", owner: "A01", poses: ["A01", "A02", "A03"] },
    { picture: "sprite-6a", owner: "A02", owner_approved: false, poses: ["A01", "A02"] },
  ] });
  assert.equal(shared.line, "SHARED PICTURES: 2, 1 this pose's");
  assert.deepEqual(shared.lines, ["sprite-4e is this pose's (also in A02, A03)", "sprite-6a is A02's (this pose's APPROVE leaves it; A02 isn't approved yet)"]);
  assert.equal(sharedPictures({ cell: "A01", shared_pictures: [{ picture: "s", owner: "A01", poses: ["A01", "A02"] }] }).line, "SHARED PICTURES: 1, this pose's");
  assert.equal(sharedPictures({ cell: "A01", shared_pictures: [] }), null);
  assert.equal(sharedPictures({ cell: "A01" }), null);
  // The page writes each as a line that opens, and cuts no picture.
  const js = readFileSync(new URL("./pose-editor.js", import.meta.url), "utf8");
  for (const id of ["pose-shared-pictures", "pose-anchor"]) assert.ok(js.includes(`headLine("${id}"`), `#${id} is a head line`);
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.match(css, /\.pose-head-line > summary \{[^}]*white-space: nowrap;[^}]*text-overflow: ellipsis/);
  assert.match(css, /#pose-stage figcaption, #pose-parts-says \{ width: 0; min-width: 100%;/);
});

test("the pruned candidates stand behind one tile, and an approved pose's bar leads with UNLOCK", () => {
  assert.equal(prunedHead(1), "1 PRUNED");
  assert.equal(prunedHead(12), "12 PRUNED");
  const js = readFileSync(new URL("./pose-editor.js", import.meta.url), "utf8");
  assert.ok(js.includes("for (const c of withPicture(v)) {"), "the strip draws the candidates that have a picture");
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.match(css, /#pose-bar\.locked #pose-unlock \{ order: 0; \}/);
  assert.match(css, /#pose-bar\.locked #pose-generate, #pose-bar\.locked #pose-approve, #pose-bar\.locked #pose-approve-why \{ display: none; \}/);
  assert.match(css, /#pose-bar\.locked:not\(\.models-open\) #pose-models \{ display: none; \}/);
});

test("the workspace keeps every control of the pose editor by its id, and the screen page only links to it", () => {
  const html = readFileSync(new URL("./screen.html", import.meta.url), "utf8");
  const ids = (text) => [...text.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]);
  const section = html.slice(html.indexOf('<section id="poses"'), html.indexOf("</section>", html.indexOf('<section id="poses"')));
  // What the page writes of the editor, each once and inside the workspace.
  for (const id of ["pose-says", "pose-list", "pose-panel", "pose-cell", "pose-original", "pose-figure-rect", "pose-figure-box", "pose-fb-x", "pose-fb-y", "pose-fb-w", "pose-fb-h", "pose-fb-set", "pose-fb-clear", "pose-fb-says", "pose-box", "pose-prompt", "pose-box-tools", "pose-full", "pose-length", "pose-tags", "pose-refs", "pose-generate", "pose-making", "pose-candidates", "pose-result", "pose-approve"]) {
    assert.equal(ids(html).filter((x) => x === id).length, 1, `#${id} is written once`);
    assert.ok(ids(section).includes(id), `#${id} is inside the workspace`);
  }
  // The frame: the rail, the centre with its scrolling part and its bar,
  // the right; the pictures side by side in the stage; the bar holds
  // GENERATE, APPROVE and the status line, and the right the prompt and
  // the references.
  const inside = (outer, inner) => { const at = section.indexOf(`id="${outer}"`), end = section.indexOf(`id="${inner}"`); return at >= 0 && end > at; };
  for (const [outer, inner] of [["pose-rail", "pose-filter"], ["pose-rail", "pose-list"], ["pose-centre", "pose-work"], ["pose-work", "pose-stage"], ["pose-stage", "pose-original"], ["pose-stage", "pose-result"], ["pose-work", "pose-candidates"], ["pose-bar", "pose-generate"], ["pose-bar", "pose-approve"], ["pose-bar", "pose-making"], ["pose-right", "pose-box"], ["pose-right", "pose-refs"]]) assert.ok(inside(outer, inner), `#${inner} is in #${outer}`);
  assert.ok(section.indexOf('id="pose-candidates"') < section.indexOf('id="pose-bar"') && section.indexOf('id="pose-bar"') < section.indexOf('id="pose-right"'), "the strip, then the bar, then the right panel");
  // POSES and PROMPTS are links to the workspace, and SEE IN GAME is there.
  for (const id of ["poses-open", "prompts-open", "pose-see"]) assert.match(html, new RegExp(`<a id="${id}" class="btn pose-nav[^"]*" href="[^"]*"`), `#${id} is a link`);
  // The workspace is one window: its page never scrolls, its panels do.
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.match(css, /body\.pose-page \{[^}]*height: 100vh;[^}]*overflow: hidden/);
  assert.match(css, /body\.pose-page main > :not\(#poses\):not\(#prompts\) \{ display: none; \}/);
  assert.match(css, /#pose-candidates \{[^}]*flex-wrap: nowrap;[^}]*overflow-x: auto/);
  assert.match(css, /#pose-bar \{ flex: none;/);
  // The editor's script opens no editor on the screen page: it routes
  // only where the address says page=poses.
  const js = readFileSync(new URL("./pose-editor.js", import.meta.url), "utf8");
  assert.match(js, /if \(POSE_PAGE\) \{\n  window\.addEventListener\("popstate"/);
  assert.ok(js.includes("history.pushState(null, \"\", to)"), "a pose opened is a new entry in the browser's history");
});

// GitHub issue 115, landing 2: what spends money says so, with the count.
test("a paid button's label says what it does, how many calls it makes and PAID, in one form", () => {
  assert.equal(paidLabel("GENERATE", 1), "GENERATE · 1 CALL · PAID");
  assert.equal(paidLabel("GENERATE", 2), "GENERATE · 2 CALLS · PAID");
  assert.equal(paidLabel("UNLOCK AND GENERATE", 6), "UNLOCK AND GENERATE · 6 CALLS · PAID");
  // No model ticked: the count says so, and the form is the same.
  assert.equal(paidLabel("GENERATE", 0), "GENERATE · 0 CALLS · PAID");
  // A button that only leads to the paid one makes no call and counts none.
  assert.equal(paidLabel("MAKE IT AGAIN WITH TODAY'S WORDS"), "MAKE IT AGAIN WITH TODAY'S WORDS · PAID");
  // Each is of the paid kind whatever kind was asked for, and its parts
  // are what it does and the tab's word.
  for (const n of [0, 1, 2]) {
    const label = paidLabel("TRY ON THIS POSE", n);
    assert.equal(buttonClass(label, "primary"), "btn paid");
    assert.deepEqual(paidParts(label), [label.slice(0, -" · PAID".length), "PAID"]);
  }
  assert.deepEqual(paidParts("GENERATE · 2 CALLS · PAID"), ["GENERATE · 2 CALLS", "PAID"]);
  assert.equal(paidParts("COPY PROMPT"), null);
  assert.equal(paidParts("UNPAID"), null);
  assert.equal(paidParts(null), null);
});

test("a paid label is written as what it does and a tab, its text the label whole", () => {
  class Node {
    constructor(tag) { this.tag = tag; this.children = []; this.className = ""; this.text = ""; }
    set textContent(t) { this.text = String(t); this.children = []; }
    get textContent() { return this.text + this.children.map((c) => c.textContent).join(""); }
    replaceChildren(...xs) { this.text = ""; this.children = xs; }
  }
  const was = globalThis.document;
  globalThis.document = { createElement: (t) => new Node(t) };
  try {
    const b = labelInto(new Node("button"), paidLabel("GENERATE", 2));
    assert.equal(b.textContent, "GENERATE · 2 CALLS · PAID");
    assert.deepEqual(b.children.map((c) => [c.className, c.textContent]), [["what", "GENERATE · 2 CALLS"], ["sep", " · "], ["paid-tab", "PAID"]]);
    // Written again with another count, it has the three parts once.
    labelInto(b, paidLabel("GENERATE", 1));
    assert.equal(b.textContent, "GENERATE · 1 CALL · PAID");
    assert.equal(b.children.length, 3);
    const plain = labelInto(new Node("button"), "APPROVE");
    assert.equal(plain.textContent, "APPROVE");
    assert.equal(plain.children.length, 0);
  } finally { globalThis.document = was; }
});

test("REMOVE is the one way to take a reference off: what adds one takes no press while it is sent", () => {
  assert.equal(sentWhy("outline"), "@outline is sent: REMOVE under its picture takes it off");
  const anchor = { cell: "R01", anchor_of: ["R02"], refs: ["orig", "own"], own_on: true, own_can: true };
  const on = ownControl(anchor);
  assert.equal(on.on, true);
  assert.equal(on.disabled, true);
  assert.equal(on.why, sentWhy("own"));
  // Off, it can be turned on; and its REMOVE is the reference's own.
  assert.equal(ownControl({ ...anchor, own_on: false, refs: ["orig"] }).disabled, false);
  assert.deepEqual(removal("own", anchor).body, { own: false });
  // The two words the page's asks share.
  assert.equal(LEAVE, "NO, LEAVE IT");
  assert.equal(DROP, "DROP MY CHANGES");
});

test("a disabled APPROVE says why, and an enabled one says nothing", () => {
  assert.equal(approveWhy({ approved: true, candidates: [{}] }), "already approved: UNLOCK first");
  assert.equal(approveWhy({ approved: false, candidates: [] }), "no candidate yet");
  assert.equal(approveWhy({ approved: false }), "no candidate yet");
  assert.equal(approveWhy({ approved: false, candidates: [{}] }), "");
});

test("a pruned candidate keeps its line and can be neither drawn nor approved", () => {
  const old = { sha256: "aa", round: 1, model: "seedream5.5", credits: 2, outline: 0.91, pruned: true };
  const kept = { sha256: "bb", round: 2, model: "seedream5.5", credits: 2, outline: null };
  const v = { approved: false, candidates: [old, kept] };
  assert.deepEqual(withPicture(v), [kept]);
  assert.deepEqual(withPicture({}), []);
  assert.equal(candidateWords(old), "seedream5.5 · round 1 · 2 cr · outline 91% · PICTURE PRUNED: its words are kept");
  assert.equal(candidateWords(kept), "seedream5.5 · round 2 · 2 cr · outline -");
  assert.equal(approveWhy(v), "");
  assert.equal(approveWhy(v, "bb"), "");
  assert.equal(approveWhy(v, "aa"), "that candidate's picture was pruned: pick another");
  assert.equal(approveWhy({ approved: false, candidates: [old] }), "every candidate's picture was pruned: GENERATE a new one");
});

test("a pose's figure box is drawn on the original's preview and read from its four fields", () => {
  // The original 64 by 192 pixels, shown 128 wide at 10,20 of its frame.
  assert.deepEqual(boxOnPreview([0, 64, 64, 64], 64, 128, [10, 20]), { left: 10, top: 148, width: 128, height: 128 });
  assert.equal(boxOnPreview(null, 64, 128), null);
  assert.equal(boxOnPreview([0, 64, 64, 64], 0, 0), null, "no picture loaded yet");
  assert.deepEqual(typedBox(["0", " 64", "64", "64"]), [0, 64, 64, 64]);
  assert.equal(typedBox(["0", "", "64", "64"]), null);
  assert.equal(typedBox(["0", "6.5", "64", "64"]), null);
  assert.equal(typedBox(["0", "64", "0", "64"]), null, "a box needs a width");
});

// GitHub issue 110: a look anchor can send its own picked picture as @own.
test("a look anchor can send its own picked picture, which is a reference with its own REMOVE", () => {
  const anchor = { cell: "R01", anchor_of: ["R02", "R03"], refs: ["orig"], own_on: false, own_can: true };
  // A pose no other follows, and that sends none, has no such control.
  assert.equal(ownControl({ cell: "R02", refs: ["orig"], own_on: false, own_can: true }), null);
  const c = ownControl(anchor);
  assert.equal(c.on, false);
  assert.equal(c.disabled, false);
  assert.deepEqual(c.body(true), { own: true });
  assert.deepEqual(c.body(false), { own: false });
  assert.match(c.label, /^@own/);
  // Nothing picked yet: it can't be turned on, and says why.
  const none = ownControl({ ...anchor, own_can: false });
  assert.equal(none.disabled, true);
  assert.match(none.why, /approve one first/);
  // An approved pose changes no reference until UNLOCK.
  assert.match(ownControl({ ...anchor, approved: true }).why, /UNLOCK/);
  // Sent: listed with the references, taken off by one change of its own.
  const on = { ...anchor, own_on: true, refs: ["orig", "own"] };
  const ref = references(on).find((r) => r.tag === "own");
  assert.equal(ref.what, "this pose's own picked picture");
  assert.deepEqual(ref.remove.body, { own: false });
  assert.deepEqual(removal("own", on).tags, ["own"]);
  // A pose that sends it keeps the control after its followers are gone.
  assert.equal(ownControl({ ...on, anchor_of: [] }).on, true);
  // The anchor's line says which of the two holds its style.
  assert.match(anchorWords(anchor), /only its words steer its style/);
  assert.match(anchorWords(on), /goes as @own and holds its style/);
});

// GitHub issue 114: an approved pose has one line that opens its recipe.
test("an approved pose shows the line of its recipe, and an open one none", () => {
  const v = { cell: "R01", approved: true, approved_recipe_line: "made with seedream5.5, 3 references", approved_recipe_text: "model: seedream5.5\n" };
  assert.deepEqual(recipeOf(v), { line: "made with seedream5.5, 3 references", text: "model: seedream5.5\n" });
  assert.equal(recipeOf({ ...v, approved: false }), null);
  assert.equal(recipeOf({ cell: "R02", approved: true }), null);
  assert.equal(recipeOf(null), null);
});
