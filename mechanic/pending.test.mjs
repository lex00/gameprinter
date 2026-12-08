// node --test mechanic/pending.test.mjs
//
// The pending page (pending.js; GitHub issue 240): what it draws of each
// group of api/pending, on a made-up reply, its address and its words, and
// that the page has its parts.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { pendingRoute, pendingAddress, countWords, whyWords, cutWords, gameSize, groupHead, groupKey, groupParts, EVERY_MS } from "./pending.js";

const SHA = (c) => c.repeat(64);

// A made-up reply of api/pending?look=alook: the guest's group, newest,
// with an open pose of two rounds and an approved pose made again; then the
// other pictures.
const reply = {
  game: "agame",
  theme: "alook",
  counts: { poses: 2, pose_pictures: 3, elements: 1, element_pictures: 1 },
  groups: [
    {
      kind: "character", name: "guest", bank: 2, newest_ms: Date.UTC(2026, 11, 8, 19, 24),
      approved: ["Y02", "Y03"],
      context: [
        { cell: "Y02", picture: "api/poses/Y02/thumb.png?look=alook" },
        { cell: "Y03", picture: "api/poses/Y03/thumb.png?look=alook" },
      ],
      poses: [
        {
          cell: "Y01", why: "open", character: "guest", bank: 2,
          original: "api/poses/Y01/original.png?look=alook", game_size: [16, 32],
          items: [
            { label: "Y01 R1", round: 1, sha256: SHA("1"), made_ms: 1, outline: 0.5, there: true, picture: `api/poses/Y01/${SHA("1")}.png?look=alook`,
              cut: { figure: 900, pockets: 0, pocket_share: 0, ground_left: 0, large: false } },
            { label: "Y01 R2", round: 2, sha256: SHA("2"), made_ms: 2, outline: 0.91, there: true, picture: `api/poses/Y01/${SHA("2")}.png?look=alook`,
              cut: { figure: 900, pockets: 256, pocket_share: 0.2215, ground_left: 12, large: true, picture: `api/pending/cut/Y01/${SHA("2")}.png?look=alook` } },
          ],
        },
        {
          cell: "Y02", why: "remade", character: "guest", bank: 2,
          original: "api/poses/Y02/original.png?look=alook", game_size: null,
          approved: { sha256: SHA("a"), round: 1, at_ms: 1, picture: `api/poses/Y02/${SHA("a")}.png?look=alook` },
          items: [{ label: "Y02 R2", round: 2, sha256: SHA("3"), made_ms: 3, there: false, picture: `api/poses/Y02/${SHA("3")}.png?look=alook` }],
        },
      ],
      elements: [],
    },
    {
      kind: "elements", name: "", newest_ms: 0, approved: [], context: [], poses: [],
      elements: [{
        id: "keg", why: "remade",
        approved: { sha256: SHA("a"), round: 1, at_ms: 1, picture: "api/elements/keg/shipped.png?look=alook" },
        items: [{ label: "keg R2", round: 2, sha256: SHA("4"), made_ms: 4, there: true,
          picture: `api/elements/keg/${SHA("4")}.png?look=alook`, built: `api/elements/keg/built/${SHA("4")}.png?look=alook` }],
      }],
    },
  ],
};

test("the page's address names the page and the theme, and is read back", () => {
  assert.equal(pendingAddress("last-call"), "?page=pending&look=last-call");
  assert.deepEqual(pendingRoute("?page=pending&look=last-call"), { page: true, look: "last-call" });
  assert.deepEqual(pendingRoute("?page=poses&look=x"), { page: false, look: "x" });
  assert.equal(EVERY_MS, 3000, "it asks again every 3 seconds");
});

test("the count line says what waits, and says when nothing does", () => {
  assert.equal(countWords(reply), "2 POSES (3 CANDIDATES) AND 1 OTHER PICTURE (1 CANDIDATE) WAIT FOR YOUR VERDICT");
  assert.equal(countWords({ counts: { poses: 0, elements: 0 } }), "NOTHING WAITS FOR YOUR VERDICT");
  assert.equal(countWords({ counts: { poses: 1, pose_pictures: 2, elements: 0 } }), "1 POSE (2 CANDIDATES) WAIT FOR YOUR VERDICT");
});

test("a group's head names the character and his bank, or the other pictures", () => {
  assert.match(groupHead(reply.groups[0]), /^GUEST · BANK 2 · 2 POSES · NEWEST \d\d:\d\d$/);
  assert.equal(groupHead(reply.groups[1]), "ROOM PIECES AND OTHER PICTURES · 1 OTHER PICTURE");
  assert.equal(groupHead({ kind: "character", name: "", poses: [{}] }), "POSES OF NO CHARACTER · 1 POSE");
  assert.equal(groupKey(reply.groups[0]), "character:guest");
  assert.equal(groupKey(reply.groups[1]), "elements");
});

test("each pose is drawn as a sheet's column: its original, each round by its label, the approved one beside them, and a link to the editor", () => {
  const g = groupParts(reply.groups[0], "alook");
  assert.equal(g.key, "character:guest");
  const [y01, y02] = g.poses;
  assert.equal(y01.cell, "Y01");
  assert.equal(y01.why, "NOT APPROVED");
  assert.equal(y01.editor, "?page=poses&look=alook&pose=Y01");
  assert.equal(y01.original, "api/poses/Y01/original.png?look=alook");
  assert.deepEqual(y01.gameSize, [16, 32]);
  assert.deepEqual(y01.rounds.map((r) => r.label), ["Y01 R1", "Y01 R2"]);
  assert.deepEqual(y01.rounds.map((r) => r.outline), ["OUTLINE 0.50", "OUTLINE 0.91"]);
  assert.equal(y01.rounds[1].picture, `api/poses/Y01/${SHA("2")}.png?look=alook`);
  assert.equal(y01.approved, null, "a pose never approved has no approved picture");
  // The cut is shown only where it is large.
  assert.equal(y01.rounds[0].cut, null);
  assert.deepEqual(y01.rounds[1].cut, {
    words: "THE PASTE CLEARS 256 PIXELS INSIDE THE FIGURE (22.1%); 12 PIXELS NEAR THE GROUND'S COLOUR STAY",
    picture: `api/pending/cut/Y01/${SHA("2")}.png?look=alook`,
  });
  // A remake: the new round beside the approved one, old against new.
  assert.equal(y02.why, "MADE AGAIN SINCE ITS APPROVAL");
  assert.deepEqual(y02.approved, { label: "Y02 APPROVED (R1)", picture: `api/poses/Y02/${SHA("a")}.png?look=alook` });
  assert.equal(y02.rounds[0].there, false, "a picture not in the run is said so");
  // The character's approved poses beside the group, each a link.
  assert.deepEqual(g.context, {
    head: "GUEST'S APPROVED POSES",
    poses: [
      { cell: "Y02", picture: "api/poses/Y02/thumb.png?look=alook", editor: "?page=poses&look=alook&pose=Y02" },
      { cell: "Y03", picture: "api/poses/Y03/thumb.png?look=alook", editor: "?page=poses&look=alook&pose=Y03" },
    ],
  });
});

test("an element is drawn with its candidate, its output as built and the picture the theme ships", () => {
  const g = groupParts(reply.groups[1], "alook");
  assert.equal(g.poses.length, 0);
  assert.equal(g.context, null);
  const [keg] = g.elements;
  assert.equal(keg.editor, "?page=poses&look=alook&element=keg");
  assert.deepEqual(keg.rounds.map((r) => [r.label, r.built]), [["keg R2", `api/elements/keg/built/${SHA("4")}.png?look=alook`]]);
  assert.deepEqual(keg.approved, { label: "keg APPROVED (R1)", picture: "api/elements/keg/shipped.png?look=alook" });
});

test("the words for why a pose waits, the cut, and the game size from the original when the route has none", () => {
  assert.equal(whyWords("look"), "HIS LOOK POSE, NOT APPROVED");
  assert.equal(cutWords({ large: false, pockets: 900 }), null);
  assert.equal(cutWords({ large: true, pockets: 0, ground_left: 70 }), "70 PIXELS NEAR THE GROUND'S COLOUR STAY");
  assert.deepEqual(gameSize({ game_size: null }, { width: 64, height: 128 }), [16, 32]);
  assert.equal(gameSize({}, null), null);
});

test("the page has the parts pending.js draws into, and nothing on it approves or spends", () => {
  const html = readFileSync(new URL("./screen.html", import.meta.url), "utf8");
  for (const id of ["pending", "pending-says", "pending-groups", "pending-open"]) assert.ok(html.includes(`id="${id}"`), `#${id}`);
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(!/approve"|generate"|method: "POST"/.test(js), "the page posts nothing");
  const screen = readFileSync(new URL("./screen.js", import.meta.url), "utf8");
  assert.ok(screen.includes('from "./pending.js"'), "screen.js loads it");
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.ok(css.includes("body.pending-page main > :not(#pending)"), "the page shows the list alone");
});
