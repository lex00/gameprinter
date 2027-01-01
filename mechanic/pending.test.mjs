// node --test mechanic/pending.test.mjs
//
// The pending page (pending.js; GitHub issue 240): what it draws of each
// group of api/pending, on a made-up reply, its address and its words, and
// that the page has its parts.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { pendingRoute, pendingAddress, countWords, whyWords, cutWords, gameSize, groupHead, groupKey, groupParts, EVERY_MS,
  APPROVE_SAYS, CUT_CAPTION, approveBody, refusedWords, notWrittenWords, judgedParts, judgedHead, saidWords,
  keepBody, keptMark, notBuiltWords, notBuiltOldWords, unshippedWords, stamp, agentNoteWords, earlierHead, bankParts, fitParts, refitParts, refitBody, roundParts, sentBackBody, backReasons } from "./pending.js";
import { BACK_REASONS, withReason } from "./pose-refs.js";

import { clipClock, pictureAt, largeZoom, recipeWords, SPEEDS } from "./clip-play.js";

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
  assert.equal(pendingAddress("dusk"), "?page=pending&look=dusk");
  assert.deepEqual(pendingRoute("?page=pending&look=dusk"), { page: true, look: "dusk" });
  assert.deepEqual(pendingRoute("?page=poses&look=x"), { page: false, look: "x" });
  assert.equal(EVERY_MS, 3000, "it asks again every 3 seconds");
});

test("the count line says what waits, and says when nothing does", () => {
  assert.equal(countWords(reply), "2 POSES (3 CANDIDATES) AND 1 OTHER PICTURE (1 CANDIDATE) WAIT FOR YOUR VERDICT");
  assert.equal(countWords({ counts: { poses: 0, elements: 0 } }), "NOTHING WAITS FOR YOUR VERDICT");
  assert.equal(countWords({ counts: { poses: 1, pose_pictures: 2, elements: 0 } }), "1 POSE (2 CANDIDATES) WAIT FOR YOUR VERDICT");
});

test("a group's head names the character and his bank, or the other pictures", () => {
  assert.match(groupHead(reply.groups[0], reply.groups[0].newest_ms), /^GUEST · BANK 2 · 2 POSES · NEWEST \d\d:\d\d$/);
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
  // A pose's clip says it moves; a still says nothing.
  const wave = { cell: "clip-guest-wave", why: "open", clip: true, game_size: [16, 32], items: [] };
  assert.equal(groupParts({ ...reply.groups[0], poses: [wave] }, "alook").poses[0].clip, true);
  assert.equal(y01.clip, undefined);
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

test("the page has the parts pending.js draws into; APPROVE and SEND BACK on a round and KEEP APPROVED are its controls, and it never generates or spends", () => {
  const html = readFileSync(new URL("./screen.html", import.meta.url), "utf8");
  for (const id of ["pending", "pending-says", "pending-how", "pending-groups", "pending-open"]) assert.ok(html.includes(`id="${id}"`), `#${id}`);
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(!/generate|remake/.test(js.replace(/\/\/.*$/gm, "")), "the page asks for no picture to be made");
  const code = js.replace(/\/\/.*$/gm, "").replace(/\/\*\*[\s\S]*?\*\//g, "");
  assert.ok(!/APPROVE ALL/.test(code), "no APPROVE ALL SHOWN");
  // SEND BACK on a pose's waiting round, beside its APPROVE (GitHub issue
  // 409): one button, the route the workspace's SEND BACK posts to, and
  // the round, the words and nothing else in its body.
  assert.equal((code.match(/button\("SEND BACK"/g) ?? []).length, 1, "one SEND BACK, on a pose's round");
  assert.ok(code.includes('if (kind === "pose" && r.there && !r.takenOff && !r.sentBack) f.append(backControls(p, r, f, box, key));'), "on a round that waits, not one sent back already");
  const pose = groupParts(reply.groups[0], "alook").poses[0];
  assert.equal(pose.sendBack, "api/pending/sent-back?look=alook");
  assert.deepEqual(sentBackBody(pose, pose.rounds[0], " wrong pose, his hat "), { cell: pose.cell, sha256s: [pose.rounds[0].sha256], words: "wrong pose, his hat" });
  assert.deepEqual(backReasons({}), BACK_REASONS, "a still: the workspace's five");
  assert.deepEqual(backReasons({ clip: "c" }).slice(5), ["loop jumps", "wrong size"], "a clip: two more");
  assert.equal((code.match(/button\(`APPROVE \$\{r\.label\}`/g) ?? []).length, 3, "one APPROVE on a pose's round, one on an element's, one on a refit round's (GitHub issue 247)");
  assert.ok(code.includes('if (kind === "element" && r.there && !r.notBuilt) {'), "an element's APPROVE only on a round its steps built");
  assert.equal((code.match(/approveRound\(p, r, f, box, key\)/g) ?? []).length, 2, "both through the one press, in flight and redrawn alike");
  assert.equal((code.match(/button\("KEEP"/g) ?? []).length, 1, "one KEEP (the verdict kind keep, GitHub issue 209), on a pose or element approved and made again");
  const screen = readFileSync(new URL("./screen.js", import.meta.url), "utf8");
  assert.ok(screen.includes('from "./pending.js"'), "screen.js loads it");
  const css = readFileSync(new URL("./screen.css", import.meta.url), "utf8");
  assert.ok(css.includes("body.pending-page main > :not(#pending)"), "the page shows the list alone");
});

// The verdicts (the second slice) ----------------------------------------

// The guest's group with verdicts: Y01 R1 sent back on the page, R2 made
// before that; Y02 R2 waiting on its approved R1; Y05's every round sent
// back; and the strip: Y03 approved on the page and not landed, Y04 landed,
// Y06 approved in chat and not entered.
const judgedReply = {
  kind: "character", name: "guest", bank: null, newest_ms: 5, approved: [], context: [],
  poses: [
    { cell: "Y01", why: "open", original: "o", game_size: [8, 8], approve: "api/poses/Y01/approve?look=alook",
      items: [
        { label: "Y01 R1", round: 1, sha256: SHA("1"), made_ms: 1, there: true, picture: "p1",
          sent_back: { at_ms: Date.UTC(2026, 11, 8, 19, 24), words: "his hat", by: "page" } },
        { label: "Y01 R2", round: 2, sha256: SHA("2"), made_ms: 2, there: true, picture: "p2" },
      ] },
    { cell: "Y02", why: "remade", original: "o", approve: "api/poses/Y02/approve?look=alook",
      approved: { sha256: SHA("a"), round: 1, at_ms: 1, picture: "pa" },
      sent_back_before: { at_ms: 1, words: "too dark", by: "chat" },
      items: [{ label: "Y02 R2", round: 2, sha256: SHA("3"), made_ms: 3, there: true, picture: "p3" }] },
    { cell: "Y05", why: "open", original: "o", approve: "api/poses/Y05/approve?look=alook",
      items: [{ label: "Y05 R1", round: 1, sha256: SHA("5"), made_ms: 3, there: true, picture: "p5", sent_back: { at_ms: 4, words: "no", by: "page" } }] },
  ],
  elements: [],
  judged: [
    { of: "Y03", what: "pose", label: "Y03 R2", round: 2, sha256: SHA("6"), at_ms: 9, by: "page", entered: true, landed: false, picture: "p6",
      not_written: [{ cell: "Y03", picture: "sprite-guest-d8", why: "the theme draws it from a file of its own" }] },
    { of: "Y04", what: "pose", label: "Y04 R1", round: 1, sha256: SHA("7"), at_ms: 8, by: "page", entered: true, landed: true, picture: "p7" },
    { of: "Y06", what: "pose", label: "Y06 R1", round: 1, sha256: SHA("8"), at_ms: 7, by: "chat", words: "Y06 is good", entered: false, picture: "p8" },
  ],
};

test("APPROVE names its picture, the page, and the picture it saw approved", () => {
  const g = groupParts(judgedReply, "alook");
  const [y01, y02] = g.poses;
  assert.deepEqual(approveBody(y01, y01.rounds[1]), { sha256: SHA("2"), by: "page", seen_approved: null });
  assert.deepEqual(approveBody(y02, y02.rounds[0]), { sha256: SHA("3"), by: "page", seen_approved: SHA("a") }, "a remake's press says the approved picture it was shown beside");
  assert.equal(y01.approve, "api/poses/Y01/approve?look=alook", "the editor's own approve route");
  assert.equal(refusedWords(409, { error: "Y01 was approved meanwhile with another picture (R1), so R2 was not approved." }), "NOT APPROVED: Y01 was approved meanwhile with another picture (R1), so R2 was not approved.");
  assert.equal(refusedWords(0, null), "NOT APPROVED: the server could not be reached");
});

test("a round sent back in chat carries the owner's words, a remade pose the words it answers", () => {
  // "Now" is the send-back's own time, so the line reads its hour and
  // minute alone in any time zone and on any day the test is run.
  const g = groupParts(judgedReply, "alook", Date.UTC(2026, 11, 8, 19, 24));
  assert.match(g.poses[0].rounds[0].sentBack, /^SENT BACK \d\d:\d\d ON THE PAGE: "his hat"$/);
  assert.equal(g.poses[0].rounds[1].sentBack, null);
  assert.match(g.poses[1].before, /^MADE AGAIN AFTER YOU SENT IT BACK .*IN CHAT: "too dark"$/);
  assert.equal(saidWords({ at_ms: 0, by: "chat" }), "IN CHAT");
});

test("the JUDGED strip says what was approved, where, and whether it is landed, with what the fit left", () => {
  const g = groupParts(judgedReply, "alook");
  assert.equal(g.judged.head, "JUDGED: 3 APPROVED · 1 NOT LANDED YET");
  const [y03, y04, y06] = g.judged.items;
  assert.equal(y03.state, "NOT LANDED YET: YOUR AGENT LANDS IT AND COMMITS");
  assert.deepEqual(y03.notWritten, ["THE FIT DID NOT WRITE sprite-guest-d8 (Y03): the theme draws it from a file of its own. THE APPROVAL STANDS; YOUR AGENT CHECKS IT."]);
  assert.equal(y04.state, "LANDED IN THE GAMES REPO");
  assert.equal(y04.landed, true);
  assert.equal(y06.state, "APPROVED, NOT ENTERED YET: YOUR AGENT ENTERS IT");
  assert.match(y06.said, /IN CHAT: "Y06 is good"$/);
  assert.equal(judgedHead([]), "JUDGED: 0 APPROVED");
  assert.equal(groupParts(reply.groups[0], "alook").judged, null);
  assert.deepEqual(notWrittenWords(undefined), []);
});

test("the count line names what waits on the agent, and the page says once who lands", () => {
  assert.equal(countWords({ counts: { poses: 1, pose_pictures: 1, elements: 0, sent_back: 2, approved_not_landed: 3 } }),
    "1 POSE (1 CANDIDATE) WAIT FOR YOUR VERDICT · 2 SENT BACK · 3 APPROVED, NOT LANDED YET");
  assert.equal(countWords({ counts: { poses: 0, elements: 0, approved_not_landed: 1 } }), "NOTHING WAITS FOR YOUR VERDICT · 1 APPROVED, NOT LANDED YET");
  assert.equal(APPROVE_SAYS, "APPROVE fits the picture into the theme here. Your agent lands it in the games repo and commits.");
});

test("the cut's picture is captioned with what its yellow is and how to judge it", () => {
  assert.equal(CUT_CAPTION, "YELLOW: WHAT APPROVING CUTS AWAY INSIDE THE FIGURE. RIGHT WHEN IT IS BACKGROUND SEEN THROUGH A GAP, WRONG WHEN IT IS PART OF THE CHARACTER.");
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(/"pend-cut-pic"\), el\("p", "pend-said pend-cut-caption", CUT_CAPTION\)/.test(js), "drawn under the cut's picture");
});

// An approval taken off (`gp theme pose unapprove`): the picture that was
// approved is sent back with the owner's why and has no APPROVE; the round
// made after it waits with one; the strip says the approval was taken off.
const takenOffReply = {
  kind: "character", name: "bartender", bank: null, newest_ms: 5, approved: [], context: [],
  poses: [
    { cell: "W02", why: "taken_off", original: "o", approve: "api/poses/W02/approve?look=alook",
      items: [
        { label: "W02 R15", round: 15, sha256: SHA("f"), made_ms: 1, there: true, picture: "pf",
          sent_back: { at_ms: Date.UTC(2026, 11, 8, 21, 0), words: "the earlier picture reads better", by: "chat", taken_off: true } },
        { label: "W02 R16", round: 16, sha256: SHA("e"), made_ms: 2, there: true, picture: "pe" },
      ] },
    { cell: "W03", why: "taken_off", original: "o", approve: "api/poses/W03/approve?look=alook",
      sent_back_before: { at_ms: 1, words: "too dark", by: "chat", taken_off: true },
      items: [{ label: "W03 R10", round: 10, sha256: SHA("d"), made_ms: 3, there: true, picture: "pd" }] },
  ],
  elements: [],
  judged: [
    { of: "W02", what: "pose", label: "W02 R15", round: 15, sha256: SHA("f"), at_ms: 9, by: "chat", words: "the earlier picture reads better", entered: true, landed: false, taken_off: true, picture: "pf" },
    { of: "W04", what: "pose", label: "W04 R1", round: 1, sha256: SHA("c"), at_ms: 8, by: "chat", words: "no", entered: true, landed: true, taken_off: true, picture: "pc" },
    { of: "Y04", what: "pose", label: "Y04 R1", round: 1, sha256: SHA("7"), at_ms: 8, by: "page", entered: true, landed: true, picture: "p7" },
  ],
};

// GitHub issue 276: a candidate the owner rejected (candidate_review's
// reject, a refuse verdict) says REJECTED, not SENT BACK.
test("a rejected picture says rejected, with the owner's words", () => {
  const reply = {
    kind: "character", name: "guest", bank: null, newest_ms: 5, approved: [], context: [],
    poses: [
      { cell: "Y01", why: "open", original: "o", approve: "api/poses/Y01/approve?look=alook",
        sent_back_before: { at_ms: 1, words: "rejected: too dark", by: "chat", rejected: true },
        items: [
          { label: "Y01 R2", round: 2, sha256: SHA("f"), made_ms: 1, there: true, picture: "pf",
            sent_back: { at_ms: Date.UTC(2026, 11, 8, 21, 0), words: "rejected: not him", by: "chat", rejected: true } },
          { label: "Y01 R3", round: 3, sha256: SHA("e"), made_ms: 2, there: true, picture: "pe",
            sent_back: { at_ms: Date.UTC(2026, 11, 8, 21, 0), words: "a smaller hat", by: "chat" } },
        ] },
    ],
    elements: [], judged: [],
  };
  const [y01] = groupParts(reply, "alook", Date.UTC(2026, 11, 8, 21, 0)).poses;
  assert.match(y01.rounds[0].sentBack, /^REJECTED \d\d:\d\d IN CHAT: "rejected: not him"$/);
  assert.match(y01.rounds[1].sentBack, /^SENT BACK /);
  assert.match(y01.before, /^MADE AGAIN AFTER YOU REJECTED IT .*IN CHAT: "rejected: too dark"$/);
});

test("an approval taken off is sent back with the owner's why and no APPROVE, and the strip says so", () => {
  const g = groupParts(takenOffReply, "alook", Date.UTC(2026, 11, 8, 21, 0));
  const [w02, w03] = g.poses;
  assert.equal(w02.why, "ITS APPROVAL WAS TAKEN OFF");
  assert.match(w02.rounds[0].sentBack, /^APPROVAL TAKEN OFF \d\d:\d\d IN CHAT: "the earlier picture reads better"$/);
  assert.equal(w02.rounds[0].takenOff, true);
  assert.equal(w02.rounds[1].takenOff, false);
  assert.equal(w02.rounds[1].sentBack, null);
  assert.match(w03.before, /^MADE AGAIN AFTER ITS APPROVAL WAS TAKEN OFF .*IN CHAT: "too dark"$/);
  assert.equal(g.poses[0].seenApproved, null);
  // A plain send-back keeps its words and its APPROVE.
  assert.equal(groupParts(judgedReply, "alook").poses[0].rounds[0].takenOff, false);
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(js.includes('if (kind === "pose" && r.there && !r.takenOff) {'), "no APPROVE on a picture whose approval was taken off");
  assert.equal(g.judged.head, "JUDGED: 1 APPROVED · 2 APPROVALS TAKEN OFF · 1 NOT LANDED YET");
  const [off, landed, y04] = g.judged.items;
  assert.match(off.said, /^APPROVAL TAKEN OFF .*IN CHAT: "the earlier picture reads better"$/);
  assert.equal(off.state, "NOT LANDED YET: YOUR AGENT LANDS IT AND COMMITS");
  assert.equal(off.takenOff, true);
  assert.equal(landed.state, "TAKEN OFF IN THE GAMES REPO TOO");
  assert.equal(y04.takenOff, false);
  assert.equal(judgedHead([{ taken_off: true, entered: true, landed: true }]), "JUDGED: 0 APPROVED · 1 APPROVAL TAKEN OFF");
});

test("a pose approved again in the editor after its approval was taken off keeps the taking off and its why in the strip", () => {
  // A ported game's theme's W02 and W03, 2026-12-08: taken off in chat at 18:41,
  // approved again in the pose editor at 18:42, with no verdict line.
  const at = new Date(2026, 11, 8, 18, 42).getTime();
  const j = { of: "W02", what: "pose", label: "W02 R3", round: 3, sha256: SHA("c"), at_ms: at, by: "", entered: true, landed: false,
    taken_off_before: { at_ms: at - 60_000, by: "chat", words: "the earlier picture", taken_off: true } };
  const parts = judgedParts(j);
  // When it was approved again comes first, then the taking off (issue 244).
  assert.match(parts.said, /^APPROVED AGAIN (DEC 8 (2026 )?)?18:42 · ITS APPROVAL WAS TAKEN OFF BEFORE, (DEC 8 (2026 )?)?18:41 IN CHAT: "the earlier picture"$/);
  // Approved again in the editor, which keeps a verdict line since.
  assert.match(judgedParts({ ...j, by: "editor" }).said, /^APPROVED AGAIN (DEC 8 (2026 )?)?18:42 IN THE EDITOR · ITS APPROVAL WAS TAKEN OFF BEFORE/);
  assert.equal(parts.state, "NOT LANDED YET: YOUR AGENT LANDS IT AND COMMITS");
  assert.equal(parts.takenOff, false);
  assert.equal(judgedHead([j]), "JUDGED: 1 APPROVED · 1 NOT LANDED YET");
});

// KEEP APPROVED: the owner's answer "keep what is approved" on a pose or an
// element approved with rounds made since that nobody judged (break-burst R2,
// 2026-12-08), and an element's round that can't be built.
const keepReply = {
  kind: "elements", name: "", newest_ms: 5, approved: [], context: [], poses: [],
  elements: [
    { id: "break-burst", why: "remade",
      approved: { sha256: SHA("a"), round: 1, at_ms: 1, picture: "api/elements/break-burst/shipped.png?look=dusk" },
      items: [{ label: "break-burst R2", round: 2, sha256: SHA("2"), made_ms: 3, there: true, picture: "p2", built: "b2",
        not_built: "step 20 (cut): object 19 is asked for and the picture has 18" }] },
    { id: "sign", why: "open", items: [{ label: "sign R1", round: 1, sha256: SHA("1"), made_ms: 2, there: true, picture: "p1", built: "b1" }] },
  ],
  judged: [
    { of: "keg", what: "element", label: "keg R1", round: 1, sha256: SHA("a"), at_ms: 9, by: "page", entered: true, kept: true,
      turned_down: [{ sha256: SHA("3"), round: 2 }, { sha256: SHA("4"), round: 3 }], picture: "pk" },
    { of: "Y02", what: "pose", label: "Y02 R1", round: 1, sha256: SHA("b"), at_ms: 8, by: "chat", words: "R1 stays", entered: true, landed: true, kept: true,
      turned_down: [{ sha256: SHA("5"), round: 2 }], picture: "py" },
  ],
};

test("KEEP APPROVED is offered on what is approved and made again, and names what it keeps and turns down", () => {
  const g = groupParts(keepReply, "dusk");
  const [burst, sign] = g.elements;
  assert.equal(burst.keep, "api/pending/keep-approved?look=dusk");
  assert.equal(sign.keep, null, "an element never approved has nothing to keep");
  assert.deepEqual(keepBody(burst), { element: "break-burst", sha256s: [SHA("2")], seen_approved: SHA("a"), by: "page" });
  const y02 = groupParts(judgedReply, "alook").poses[1];
  assert.equal(y02.keep, "api/pending/keep-approved?look=alook", "a pose approved and made again has it too");
  assert.deepEqual(keepBody(y02), { cell: "Y02", sha256s: [SHA("3")], seen_approved: SHA("a"), by: "page" });
  assert.equal(groupParts(judgedReply, "alook").poses[0].keep, null, "an open pose has none");
  assert.equal(keptMark(burst, "23:52"), "KEPT break-burst APPROVED (R1) 23:52 · TURNED DOWN break-burst R2");
  assert.equal(refusedWords(409, { error: "break-burst was approved meanwhile with another picture, so nothing was turned down." }, "NOTHING WAS TURNED DOWN"),
    "NOTHING WAS TURNED DOWN: break-burst was approved meanwhile with another picture, so nothing was turned down.");
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(js.includes("if (p.keep && p.rounds.length) {"), "the button is drawn only where there is something to keep");
  assert.ok(/async function keepApproved[\s\S]*?setBusy\(true\);\n  held\.add\(key\);/.test(js), "in flight as APPROVE is: every button off and no redraw");
});

test("an element's APPROVE posts to the elements panel's own route as the page's press", () => {
  const [burst, sign] = groupParts(keepReply, "dusk").elements;
  assert.equal(sign.approve, "api/elements/sign/approve?look=dusk", "the panel's route: one way to approve");
  assert.deepEqual(approveBody(sign, sign.rounds[0]), { sha256: SHA("1"), by: "page", seen_approved: null });
  assert.deepEqual(approveBody(burst, { sha256: SHA("2") }), { sha256: SHA("2"), by: "page", seen_approved: SHA("a") });
  assert.equal(groupParts({ ...keepReply, elements: [{ id: "x", approve: "api/elements/x/approve?look=l", items: [] }] }, "l").elements[0].approve, "api/elements/x/approve?look=l");
  assert.deepEqual(unshippedWords([{ file: "art/a.png", unshipped: false }, { file: "pieces/b-sample.png", unshipped: true }]),
    ["pieces/b-sample.png IS KEPT UNDER THE THEME'S SOURCE, NOT IN THE THEME: NO LINE DRAWS IT."]);
  assert.equal(refusedWords(409, { error: "sign was approved meanwhile with another picture (R1), so R2 was not approved. The page shows the element as it is now." }),
    "NOT APPROVED: sign was approved meanwhile with another picture (R1), so R2 was not approved. The page shows the element as it is now.");
});

test("an element's round that can't be built says why, with no APPROVE", () => {
  const [burst, sign] = groupParts(keepReply, "dusk").elements;
  assert.equal(burst.rounds[0].notBuilt, "CAN'T BE BUILT: step 20 (cut): object 19 is asked for and the picture has 18. IT CAN'T BE APPROVED AS IT IS; KEEP TURNS IT DOWN, OR YOUR AGENT FIXES THE RECORD'S STEPS OR MAKES IT AGAIN.");
  assert.equal(sign.rounds[0].notBuilt, null);
  assert.equal(notBuiltWords(""), null);
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(js.includes('if (r.notBuilt) f.append(el("p", "pend-mark pend-bad", r.notBuilt));'), "drawn on its round");
});

test("the JUDGED strip says what was kept, where, and what was turned down", () => {
  const g = groupParts(keepReply, "dusk");
  assert.equal(g.judged.head, "JUDGED: 0 APPROVED · 2 KEPT APPROVED");
  const [keg, y02] = g.judged.items;
  assert.match(keg.said, /^KEPT APPROVED DEC 31 1969 \d\d:\d\d ON THE PAGE · TURNED DOWN R2, R3$|^KEPT APPROVED JAN 1 1970 \d\d:\d\d ON THE PAGE · TURNED DOWN R2, R3$/);
  assert.equal(keg.state, "WRITTEN INTO THE GAMES REPO'S RECORD: YOUR AGENT COMMITS IT");
  assert.equal(keg.kept, true);
  assert.match(y02.said, /IN CHAT: "R1 stays" · TURNED DOWN R2$/);
  assert.equal(y02.state, "IN THE GAMES REPO'S RECORD TOO: YOUR AGENT COMMITS IT");
});

// GitHub issue 244, the browser check of the pending page of 2026-12-08.
test("a time of another day says its day, and the group head never gives a verdict's time as NEWEST", () => {
  const now = new Date(2026, 11, 8, 10, 0).getTime();
  assert.equal(stamp(new Date(2026, 11, 8, 0, 25).getTime(), now), "00:25");
  assert.equal(stamp(new Date(2026, 11, 7, 0, 25).getTime(), now), "DEC 7 00:25");
  assert.equal(stamp(new Date(2025, 11, 7, 0, 25).getTime(), now), "DEC 7 2025 00:25");
  assert.equal(stamp(0, now), "");
  const verdict = new Date(2026, 11, 8, 9, 30).getTime();
  assert.equal(groupHead({ kind: "elements", elements: [], newest_ms: 0, last_verdict_ms: verdict }, now), "ROOM PIECES AND OTHER PICTURES · 0 OTHER PICTURES · LAST VERDICT 09:30");
  assert.equal(groupHead({ kind: "elements", elements: [{}], newest_ms: new Date(2026, 11, 7, 23, 0).getTime(), last_verdict_ms: verdict }, now),
    "ROOM PIECES AND OTHER PICTURES · 1 OTHER PICTURE · NEWEST DEC 7 23:00");
  assert.equal(saidWords({ at_ms: verdict, by: "editor" }, now), "09:30 IN THE EDITOR");
});

test("a can't-be-built reason from an older record of the element says so and keeps APPROVE", () => {
  const reason = "step 20 (cut): object 19 is asked for and the picture has 18";
  const old = { ...keepReply, elements: [{ ...keepReply.elements[0], items: [{ ...keepReply.elements[0].items[0], not_built_old: true }] }] };
  const r = groupParts(old, "dusk").elements[0].rounds[0];
  assert.equal(r.notBuilt, null, "not shown as a present fact, and APPROVE is drawn");
  assert.equal(r.notBuiltOld, `ITS RECORD'S STEPS WHEN IT WAS BUILT COULDN'T BUILD IT (${reason}). THEY HAVE CHANGED SINCE, SO THAT MAY NO LONGER HOLD: APPROVE BUILDS IT FROM THE STEPS AS THEY ARE, AND gp theme element candidates GAME THEME break-burst --rebuild --write BUILDS IT AGAIN.`);
  assert.equal(notBuiltOldWords(reason, false, "x"), null);
  assert.equal(groupParts(keepReply, "dusk").elements[0].rounds[0].notBuiltOld, null);
  const js = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.ok(js.includes('if (r.notBuiltOld) f.append(el("p", "pend-mark", r.notBuiltOld));'), "drawn on its round");
});

test("an element approval whose outputs went under the source does not say it was written into the theme", () => {
  const j = { of: "glow", what: "element", label: "glow R2", round: 2, sha256: SHA("e"), at_ms: 9, by: "page", entered: true, unshipped: ["pieces/glow-sample.png"] };
  assert.equal(judgedParts(j).state, "ITS RECORD IS WRITTEN INTO THE GAMES REPO; pieces/glow-sample.png IS KEPT UNDER THE THEME'S SOURCE (elements/unshipped), NOT IN THE THEME, SINCE NOTHING DRAWS IT: YOUR AGENT COMMITS IT");
  assert.equal(judgedParts({ ...j, unshipped: [] }).state, "WRITTEN INTO THE GAMES REPO'S THEME: YOUR AGENT COMMITS IT");
});

test("the agent's note is under its picture, marked as the agent's, and a picture with none has none", () => {
  const g = structuredClone(reply.groups[0]);
  g.poses[0].items[1].note = "the left half is cut again from the approved picture";
  const e = structuredClone(reply.groups[1]);
  e.elements[0].items[0].note = "  ";
  const [y01] = groupParts(g, "alook").poses;
  assert.equal(y01.rounds[0].note, null);
  assert.equal(y01.rounds[1].note, "YOUR AGENT SAYS: the left half is cut again from the approved picture");
  assert.equal(groupParts(e, "alook").elements[0].rounds[0].note, null, "a blank note is none");
  assert.equal(agentNoteWords(undefined), null);
  const src = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.match(src, /if \(r\.note\) f\.append\(el\("p", "pend-said pend-agent", r\.note\)\)/, "the page draws it beside the picture");
});

test("earlier rounds of a pose fold under its newest, and a pose of one round folds nothing", () => {
  const g = structuredClone(reply.groups[0]);
  g.poses[0].items[0].folded_under = 2;
  const [y01, y02] = groupParts(g, "alook").poses;
  assert.deepEqual(y01.rounds.map((r) => [r.label, r.folded]), [["Y01 R1", true], ["Y01 R2", false]]);
  assert.equal(y01.earlier, "1 EARLIER ROUND, FOLDED UNDER Y01 R2");
  assert.equal(y02.earlier, null);
  assert.deepEqual(keepBody({ cell: "Y01", rounds: y01.rounds }).sha256s, [SHA("1"), SHA("2")], "KEEP still turns down every round, folded or not");
  assert.equal(earlierHead([{ label: "keg R3", folded: false }, { label: "keg R1", folded: true }, { label: "keg R2", folded: true }]), "2 EARLIER ROUNDS, FOLDED UNDER keg R3");
  const src = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.match(src, /\(r\.folded \? foldRow : row\)\.append\(f\)/, "a folded round is drawn in the fold");
});

test("a pose of a two-bank figure shows the other bank's version beside its candidates; a theme with no banks shows none", () => {
  const g = structuredClone(reply.groups[0]);
  g.poses[0].banks = [{ cell: "Z01", bank: 1, approved: true, picked: SHA("z"), picture: "api/poses/Z01/thumb.png?look=alook" }];
  const [y01, y02] = groupParts(g, "alook").poses;
  assert.deepEqual(y01.banks, [{ cell: "Z01", label: "Z01 · BANK 1 · APPROVED", picture: "api/poses/Z01/thumb.png?look=alook", editor: "?page=poses&look=alook&pose=Z01" }]);
  assert.deepEqual(y02.banks, []);
  assert.deepEqual(bankParts([{ cell: "Z02", bank: 0, approved: false }], "alook"),
    [{ cell: "Z02", label: "Z02 · BANK 0", picture: "api/poses/Z02/thumb.png?look=alook", editor: "?page=poses&look=alook&pose=Z02" }]);
  const src = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.match(src, /for \(const b of p\.banks \?\? \[\]\)/, "the page draws each bank's version in the pose's row");
});

test("a candidate the theme holds a fit of shows the fitted pictures and their faults; one with none shows nothing", () => {
  const g = structuredClone(reply.groups[0]);
  g.poses[1].approved.fit = [
    { name: "sprite-guest-a@2", file: "sprites/guest-a.png", faults: ["rim: a light rim at 3,4-5,6"], picture: "api/pending/fit/Y02/0.png?look=alook" },
    { name: "sprite-guest-b@2", file: "sprites/guest-b.png", faults: [], changed: true, picture: "api/pending/fit/Y02/1.png?look=alook" },
  ];
  const [y01, y02] = groupParts(g, "alook").poses;
  assert.deepEqual(y02.approved.fit, [
    { label: "FITTED sprite-guest-a@2", picture: "api/pending/fit/Y02/0.png?look=alook", faults: ["FAULT rim: a light rim at 3,4-5,6"], says: [] },
    { label: "FITTED sprite-guest-b@2", picture: "api/pending/fit/Y02/1.png?look=alook", faults: [], says: ["NO FAULT", "THE FILE CHANGED SINCE IT WAS CHECKED"] },
  ]);
  assert.deepEqual(y01.rounds.map((r) => r.fit), [[], []], "no fit, nothing shown");
  assert.deepEqual(fitParts(undefined), []);
  const src = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.match(src, /drawFit\(f, r\.fit\)/, "the page draws a round's fit beside it");
  assert.match(src, /drawFit\(f, p\.approved\.fit\)/, "and the approved picture's");
});

test("a refit round shows the theme's picture beside the new one, with APPROVE, and a send-back says so", () => {
  const g = structuredClone(reply.groups[0]);
  g.refits = [{
    id: "Y03-5", cell: "Y03", label: "Y03 REFIT 1", round: 1, at_ms: Date.UTC(2026, 11, 8, 19, 24), words: "the left half cut again",
    verdict: "api/pending/refit?look=alook",
    files: [{ file: "sprites/guest-a.png", old: SHA("5"), new: SHA("6"),
      old_picture: `api/pending/refit/${SHA("5")}.png?look=alook`, new_picture: `api/pending/refit/${SHA("6")}.png?look=alook` }],
  }];
  const now = Date.UTC(2026, 11, 8, 20, 0);
  const [r] = groupParts(g, "alook", now).refits;
  assert.equal(r.label, "Y03 REFIT 1");
  assert.equal(r.words, "YOUR AGENT SAYS: the left half cut again");
  assert.deepEqual(r.files, [{
    file: "sprites/guest-a.png",
    old: { label: "NOW IN THE THEME · sprites/guest-a.png", picture: `api/pending/refit/${SHA("5")}.png?look=alook` },
    new: { label: "Y03 REFIT 1 · sprites/guest-a.png", picture: `api/pending/refit/${SHA("6")}.png?look=alook` },
  }]);
  assert.equal(r.sentBack, null);
  assert.deepEqual(refitBody(r), { id: "Y03-5", kind: "approved", by: "page" });
  assert.deepEqual(refitBody(r, "sent_back", "the seam"), { id: "Y03-5", kind: "sent_back", by: "page", words: "the seam" });
  g.refits[0].sent_back = { at_ms: now, words: "the seam shows", by: "chat" };
  assert.match(groupParts(g, "alook", now).refits[0].sentBack, /^SENT BACK \d\d:\d\d IN CHAT: "the seam shows"$/);
  assert.deepEqual(groupParts(reply.groups[0], "alook").refits, [], "a group with none has none");
  assert.equal(countWords({ counts: { poses: 0, elements: 0, refits: 1 } }), "1 REFIT WAIT FOR YOUR VERDICT");
  const j = judgedParts({ what: "refit", label: "Y03 REFIT 1", entered: true, at_ms: now, by: "page" }, now);
  assert.equal(j.state, "WRITTEN INTO THE THEME HERE: YOUR AGENT LANDS IT IN THE GAMES REPO AND COMMITS");
  const src = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.match(src, /for \(const r of parts\.refits\) poses\.append\(drawRefit\(r\)\)/, "the page draws each round");
});

test("a clip's take draws its first picture and goes to the next on the clock, at the speed set, and steps a picture when stopped", () => {
  // The list gives each take's address, and the page plays it from there.
  const g = { kind: "character", name: "guest", poses: [{ cell: "clip-wave", why: "open", clip: true, original: "o", game_size: [8, 8],
    items: [{ label: "clip-wave R1", round: 1, sha256: SHA("1"), there: true, picture: "p1", clip: "api/pending/clip/clip-wave/1?look=alook" }] }] };
  assert.equal(groupParts(g, "alook").poses[0].rounds[0].clip, "api/pending/clip/clip-wave/1?look=alook");
  // Two pictures, for 6 and 3 game frames: 100 ms and 50 ms.
  const frames = [6, 3];
  const drawn = [];
  let ms = 0;
  const clock = clipClock({ frames, show: (k) => drawn.push(k), now: () => ms });
  assert.deepEqual(drawn, [0], "the first picture at once");
  ms = 90; clock.tick();
  assert.deepEqual(drawn, [0], "still the first before its time is up");
  ms = 110; clock.tick();
  assert.deepEqual(drawn, [0, 1], "the next on the clock");
  ms = 160; clock.tick();
  assert.deepEqual(drawn, [0, 1, 0], "and round again");
  // A quarter of the speed: the first picture lasts 400 ms.
  clock.setSpeed(SPEEDS[2]);
  ms = 500; clock.tick();
  assert.equal(clock.picture, 0);
  ms = 580; clock.tick();
  assert.equal(clock.picture, 1);
  // A step stops it on the picture before, and the clock leaves it there.
  clock.step(-1);
  ms = 5000; clock.tick();
  assert.deepEqual([clock.playing, clock.picture], [false, 0]);
  clock.step(-1);
  assert.equal(clock.picture, 1, "back from the first is the last");
  assert.equal(pictureAt(frames, 8), 1);
  assert.equal(largeZoom(46, 44), 7, "a whole multiple");
  assert.equal(recipeWords({ move: "a-step", model: "a-model", seconds: "5", credits: 50, dollars: "$0.50" }), "MOVE a-step · MODEL a-model · 5 S · 50 CREDITS ($0.50)", "what is there, and no more");
});

test("a pose of two rounds shows both prompts side by side, the newest first, with the changed line marked and the words it was sent back with", () => {
  const g = structuredClone(reply.groups[0]);
  const now = Date.UTC(2026, 11, 8, 19, 24);
  g.poses[0].rounds = [
    { label: "Y01 R2", round: 2, sha256: SHA("2"), made_ms: 2, model: "model-b", credits: 2, there: true, approved: true, picture: "p2",
      prompt: "A figure.\nIt stands upright.",
      lines: [{ mark: " ", text: "A figure." }, { mark: "-", text: "It sits." }, { mark: "+", text: "It stands upright." }] },
    { label: "Y01 R1", round: 1, sha256: SHA("1"), made_ms: 1, model: "model-a", there: true, picture: "p1",
      prompt: "A figure.\nIt sits.", lines: [{ mark: " ", text: "A figure." }, { mark: " ", text: "It sits." }],
      sent_back: { at_ms: now, words: "wrong pose", by: "page" } },
  ];
  const [y01, y02] = groupParts(g, "alook", now).poses;
  assert.deepEqual(y01.prompts.map((r) => [r.label, r.prompt]), [["Y01 R2 · APPROVED", "A figure.\nIt stands upright."], ["Y01 R1", "A figure.\nIt sits."]]);
  assert.deepEqual(y01.prompts[0].lines, [
    { text: "  A figure.", added: false, removed: false },
    { text: "- It sits.", added: false, removed: true },
    { text: "+ It stands upright.", added: true, removed: false },
  ]);
  assert.match(y01.prompts[0].made, /^model-b · 2 CREDITS · MADE /);
  assert.match(y01.prompts[1].made, /^model-a · MADE /, "no cost where the round's line keeps none");
  assert.match(y01.prompts[1].sentBack, /^SENT BACK \d\d:\d\d ON THE PAGE: "wrong pose"$/);
  assert.equal(y02.prompts, null, "a pose the route gives no rounds for shows none");
  assert.equal(roundParts([g.poses[0].rounds[0]]), null, "nor does a pose of one round");
  const src = readFileSync(new URL("./pending.js", import.meta.url), "utf8");
  assert.match(src, /navigator\.clipboard\.writeText\(r\.prompt\)/, "COPY PROMPT copies the prompt as it was sent");
  // The reasons SEND BACK offers are added to its words, once each.
  assert.equal(withReason(withReason("", BACK_REASONS[0]), BACK_REASONS[0]), "wrong pose");
  assert.equal(withReason("his hat", "cut fault"), "his hat, cut fault");
});
