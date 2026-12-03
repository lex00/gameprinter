// The pure decisions of the layered prompt view (pose-layers.js): run with
// `node --test mechanic/pose-layers.test.mjs`. A made-up theme: a baker in
// a yard.
import test from "node:test";
import assert from "node:assert/strict";
import {
  bandLabel, composeWith, draftOf, keysOfSlot, layerName, offChange, replaceChange,
  saveStatement, sentenceDiff, sentences, signature, thingChange, usedBy, wordDiff, SLOTS,
  bandLine, bandOpen, leftOutLine, remembered, FIRST_WORDS,
} from "./pose-layers.js";
import { readFileSync } from "node:fs";

const layered = {
  scene: "yard", character: "baker", pose: "Pose and expression, as in @orig: he kneads.", extra: "",
  off: [], replace: {},
  parts: [
    { slot: "global", layer: "global", own: false, text: "Redraw @orig in chalk.", key: "global", used_by: 3, approved: 1 },
    { slot: "character", layer: "character:baker", own: false, text: "He is a baker: a tall white hat.", key: "character:baker", used_by: 3, approved: 1 },
    { slot: "ref.look", layer: "ref:look", own: false, text: "Match @look's shading (his hat).", key: "ref:look", used_by: 2, approved: 0 },
    { slot: "pose", layer: "pose", own: true, text: "Pose and expression, as in @orig: he kneads.", key: null },
    { slot: "scene.only", layer: "scene:yard", own: false, text: "Only him: no oven.", key: "scene:yard:only", used_by: 3, approved: 1 },
  ],
};

test("a band is labelled with its layer and how many poses use it", () => {
  const [global, character, look, pose, only] = layered.parts;
  assert.equal(bandLabel(global, layered), "GLOBAL · 3 poses");
  assert.equal(bandLabel(character, layered), "BAKER · 3 poses");
  assert.equal(bandLabel(look, layered), "@LOOK · sent · 2 poses");
  assert.equal(bandLabel(only, layered), "SCENE yard · only · 3 poses");
  assert.equal(bandLabel(pose, layered), "THIS POSE · its pose sentence");
  assert.equal(bandLabel({ slot: "extra" }, layered), "THIS POSE · its additions");
  assert.equal(bandLabel({ ...character, own: true }, layered), "THIS POSE'S OWN WORDS · in place of BAKER");
  assert.equal(bandLabel({ ...global, used_by: 1 }, layered), "GLOBAL · 1 pose");
});

test("the composed prompt takes the words typed in the pose's own boxes, in the order sent", () => {
  assert.equal(composeWith(layered), layered.parts.map((p) => p.text).join("\n"));
  const typed = composeWith(layered, "Pose and expression, as in @orig: he rests.", "No flour on the ground.");
  assert.deepEqual(typed.split("\n"), [
    "Redraw @orig in chalk.", "He is a baker: a tall white hat.", "Match @look's shading (his hat).",
    "Pose and expression, as in @orig: he rests.", "Only him: no oven.", "No flour on the ground.",
  ]);
  // An emptied pose sentence leaves no empty line, and the theme's own
  // order is followed when the reply gives one.
  assert.equal(composeWith(layered, "  ", "").includes("\n\n"), false);
  assert.equal(composeWith({ ...layered, order: ["pose", "global"] }, "P.", "x"), "P.\nRedraw @orig in chalk.");
});

test("a slot's words come from these layer keys", () => {
  assert.deepEqual(keysOfSlot("global", layered), ["global"]);
  assert.deepEqual(keysOfSlot("character", layered), ["character:baker"]);
  assert.deepEqual(keysOfSlot("ref.look", layered), ["ref:look", "character:baker:look_features"]);
  assert.deepEqual(keysOfSlot("ref.outline", layered), ["ref:outline"]);
  assert.deepEqual(keysOfSlot("scene.only", layered), ["scene:yard:only"]);
  assert.deepEqual(keysOfSlot("character", { ...layered, character: "" }), []);
  assert.deepEqual(keysOfSlot("pose", layered), []);
  assert.equal(layerName("character:baker:look_features"), "BAKER, LOOK FEATURES");
  assert.equal(layerName("scene:yard:proportions"), "SCENE yard, PROPORTIONS");
  assert.equal(layerName("scene:yard"), "SCENE yard");
  assert.equal(layerName("ref:look"), "@LOOK");
});

test("saving a layer says how many open poses change and how many approved keep their pictures", () => {
  const row = { used_by: ["R01", "R02", "R03"], approved: ["R03"] };
  assert.equal(saveStatement(row), "Saving changes the next call of 2 open poses. 1 approved pose keeps its picture and will be marked as made with older words. Saving makes no call.");
  assert.equal(usedBy(row), "3 poses, 1 approved");
  assert.equal(saveStatement({ used_by: ["R01"], approved: [] }), "Saving changes the next call of 1 open pose. No approved pose uses it. Saving makes no call.");
  assert.match(saveStatement({ used_by: ["a", "b", "c"], approved: ["a", "b"] }), /2 approved poses keep their pictures/);
});

test("a reference's text counts the poses that send the reference, and says how many more would", () => {
  const face = { key: "ref:face", used_by: ["R02"], approved: [], would_use: ["R01", "C01"] };
  assert.equal(usedBy(face), "1 pose, 0 approved; 2 more poses would with the reference sent");
  assert.equal(usedBy({ used_by: ["R02"], approved: ["R02"], would_use: ["R01"] }), "1 pose, 1 approved; 1 more pose would with the reference sent");
  assert.equal(usedBy({ used_by: ["R01"], approved: [], would_use: [] }), "1 pose, 0 approved");
  assert.equal(saveStatement(face), "Saving changes the next call of 1 open pose. No approved pose uses it. Saving makes no call.");
});

test("words and sentences are compared with runs of space as one", () => {
  assert.deepEqual(sentences("One. Two!\nThree (as in @orig.) four"), ["One.", "Two!", "Three (as in @orig.)", "four"]);
  assert.deepEqual(sentenceDiff("Draw him.  Keep the green ground. He rests.", "Draw him. He rests. No glow."), { added: ["No glow."], dropped: ["Keep the green ground."] });
  assert.deepEqual(wordDiff("a tall white hat", "a tall  white hat"), [{ op: "same", text: "a tall white hat" }]);
  assert.deepEqual(wordDiff("a tall white hat", "a short white hat, floury"), [
    { op: "same", text: "a" }, { op: "drop", text: "tall" }, { op: "add", text: "short" },
    { op: "same", text: "white" }, { op: "drop", text: "hat" }, { op: "add", text: "hat, floury" },
  ]);
});

test("leaving a part out and wording it for one pose change only that field", () => {
  const l = { ...layered, off: ["scene.only"], replace: { character: "He is a baker, older." } };
  assert.deepEqual(offChange(l, "ref.look", true), { off: ["scene.only", "ref.look"] });
  assert.deepEqual(offChange(l, "scene.only", false), { off: [] });
  assert.deepEqual(replaceChange(l, "global", " Redraw it in ink. "), { replace: { character: "He is a baker, older.", global: "Redraw it in ink." } });
  assert.deepEqual(replaceChange(l, "character", null), { replace: {} });
  assert.deepEqual(replaceChange(l, "character", "  "), { replace: {} });
});

test("a draft is its words, with the pose it was tried on when the reply says", () => {
  assert.equal(draftOf(null), null);
  assert.deepEqual(draftOf("new words"), { text: "new words", cell: null });
  assert.deepEqual(draftOf({ text: "new words", cell: "R02" }), { text: "new words", cell: "R02" });
});

test("the bands are drawn again only when the reply says something else of the pose's layers", () => {
  const v = { cell: "R01", approved: false, refs: ["orig"], layered, making: { state: "making" } };
  assert.equal(signature(v), signature({ ...v, making: { state: "done" }, candidates: [1] }));
  assert.notEqual(signature(v), signature({ ...v, refs: ["orig", "look"] }));
  assert.notEqual(signature(v), signature({ ...v, layered: { ...layered, extra: "x" } }));
});

// GitHub issue 110: what the game draws itself is one shared part, sent by
// the poses that name their thing, right after the pose sentence.
test("the words for what the game draws are a shared band with the pose's thing, and its own picture's words another", () => {
  assert.equal(SLOTS[SLOTS.indexOf("pose") + 1], "game_draws");
  assert.equal(SLOTS[SLOTS.indexOf("ref.look") + 1], "ref.own");
  assert.deepEqual(keysOfSlot("game_draws", layered), ["game_draws"]);
  assert.deepEqual(keysOfSlot("ref.own", layered), ["ref:own", "character:baker:look_features"]);
  assert.deepEqual(keysOfSlot("ref.look", layered), ["ref:look", "character:baker:look_features"]);
  assert.equal(layerName("game_draws"), "WHAT THE GAME DRAWS ITSELF");
  assert.equal(layerName("ref:own"), "@OWN");
  const draws = { slot: "game_draws", layer: "game_draws", own: false, text: "Leave the tray out: the game puts it there.", key: "game_draws", used_by: 2, approved: 1 };
  const l = { ...layered, game_draws: "tray", parts: [...layered.parts.slice(0, 4), draws, layered.parts[4]] };
  assert.equal(bandLabel(draws, l), "WHAT THE GAME DRAWS ITSELF · this pose's: tray · 2 poses");
  assert.equal(bandLabel({ ...draws, own: true }, l), "THIS POSE'S OWN WORDS · in place of WHAT THE GAME DRAWS ITSELF");
  assert.equal(bandLabel({ slot: "ref.own", used_by: 1 }, l), "@OWN · sent · 1 pose");
  // With no order of the theme's own, it is sent after the pose sentence.
  const lines = composeWith(l).split("\n");
  assert.equal(lines[lines.indexOf(layered.pose) + 1], draws.text);
  assert.equal(lines.at(-1), "Only him: no oven.");
  // Naming the thing changes that one field of the pose's own parts.
  assert.deepEqual(thingChange("  tray "), { game_draws: "tray" });
  assert.deepEqual(thingChange(""), { game_draws: "" });
  assert.deepEqual(thingChange(null), { game_draws: "" });
  assert.notEqual(signature({ cell: "R01", layered }), signature({ cell: "R01", layered: l }));
});

// GitHub issue 115, landing 4: the bands are shut by default.
test("a shut band's line has its name, its first words and a mark for a draft, older words or this pose's own wording", () => {
  const [global, character, look, pose] = layered.parts;
  const v = { cell: "R01", approved: false, layered };
  assert.deepEqual(bandLine(global, v), { name: "GLOBAL · 3 poses", first: "Redraw @orig in chalk.", marks: [] });
  assert.deepEqual(bandLine(pose, v), { name: "THIS POSE · its pose sentence", first: "Pose and expression, as in @orig: he kneads.", marks: [] });
  // Long words are cut, and runs of space are one.
  const long = bandLine({ ...global, text: `one\n\ntwo   ${"word ".repeat(80)}` }, v);
  assert.equal(long.first.length, FIRST_WORDS);
  assert.ok(long.first.startsWith("one two word word"));
  // Worded for this pose alone.
  assert.deepEqual(bandLine({ ...character, own: true }, v).marks, [{ word: "REPLACED FOR THIS POSE", tone: "ask" }]);
  // A draft of the layer tried on this pose, or on no pose named; one
  // tried on another pose is not this band's.
  const drafted = (d) => bandLine(character, { ...v, layered: { ...layered, drafts: { "character:baker": d } } }).marks.map((m) => m.word);
  assert.deepEqual(drafted({ text: "He is a baker.", cell: "R01" }), ["DRAFT"]);
  assert.deepEqual(drafted("He is a baker."), ["DRAFT"]);
  assert.deepEqual(drafted({ text: "He is a baker.", cell: "R02" }), []);
  // The look's band also holds the character's look features.
  assert.deepEqual(bandLine(look, { ...v, layered: { ...layered, drafts: { "character:baker:look_features": "hat" } } }).marks.map((m) => m.word), ["DRAFT"]);
  // Older words are an approved pose's, for the layers that changed.
  const older = { ...layered, older: ["character:baker"] };
  assert.deepEqual(bandLine(character, { cell: "R03", approved: true, layered: older }).marks, [{ word: "OLDER WORDS", tone: "warn" }]);
  assert.deepEqual(bandLine(global, { cell: "R03", approved: true, layered: older }).marks, []);
  assert.deepEqual(bandLine(character, { cell: "R03", approved: false, layered: older }).marks, []);
  // The parts a pose doesn't send: one line, each named with its mark.
  assert.deepEqual(leftOutLine([{ slot: "scene.only", key: "scene:yard:only", why: "off" }, { slot: "ref.face", key: "ref:face", why: "not sent" }]), {
    name: "SHARED PARTS THIS POSE DOESN'T SEND · 2", first: "",
    marks: [{ word: "SCENE yard, ONLY LEFT OUT", tone: "ask" }, { word: "@FACE NOT SENT", tone: "" }],
  });
});

test("a shared band is shut until the person opens it, and the pose's own two are open when they hold words", () => {
  // Nothing remembered: every shared part is shut.
  for (const slot of ["global", "character", "ref.look", "scene.only", "game_draws", "left_out", "box"]) assert.equal(bandOpen(slot, {}), false, slot);
  // The pose's own sentence and additions: open with words, shut empty.
  assert.equal(bandOpen("pose", {}, { own: true, text: "Pose: he kneads." }), true);
  assert.equal(bandOpen("extra", {}, { own: true, text: "" }), false);
  assert.equal(bandOpen("extra", {}, { own: true, text: "  \n" }), false);
  // A press on a band's line is remembered for that part, on every pose
  // of the kind; OPEN ALL is "*", and SHUT ALL forgets.
  let mem = remembered({}, "character", true);
  assert.deepEqual(mem, { character: true });
  assert.equal(bandOpen("character", mem), true);
  assert.equal(bandOpen("global", mem), false);
  mem = remembered(mem, "character", false);
  assert.equal(bandOpen("character", mem), false);
  const all = { "*": true };
  assert.equal(bandOpen("global", all), true);
  assert.equal(bandOpen("extra", all, { own: true, text: "" }), true);
  assert.equal(bandOpen("global", remembered(all, "global", false)), false, "one shut after OPEN ALL stays shut");
  // The person's press on an own band of this pose wins over its words.
  assert.equal(bandOpen("pose", {}, { own: true, text: "Pose: he kneads.", mine: false }), false);
  assert.equal(bandOpen("extra", {}, { own: true, text: "", mine: true }), true);
  // What is remembered is the tab's, never sent: the page's half names
  // sessionStorage and no route for it.
  const js = readFileSync(new URL("./pose-layers.js", import.meta.url), "utf8");
  assert.ok(js.includes("sessionStorage.setItem(`gp-pose-folds:${kind}`"));
  const fold = js.slice(js.indexOf("export function foldMemory"), js.indexOf("async function send"));
  assert.ok(!fold.includes("fetch("), "opening a band sends nothing");
});
