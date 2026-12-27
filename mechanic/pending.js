// The pending page (screen.html?page=pending&look=THEME; docs/mechanic-page.md,
// "The pending page"; GitHub issue 240): everything of a theme that waits for
// the owner's verdict on one screen, as `gp theme pending` lists it, so the
// owner looks in one place and answers in words. It reads api/pending every
// 3 seconds, so a picture an agent makes appears by itself, and draws each
// group as a pose sheet does: for each pose the original, each waiting round
// with its label (FL01 R2), the approved picture beside them when there is
// one, the picture at the game's size, what an approval's paste would cut
// when that is large, and the character's approved poses beside the group.
// The newest group is on top. Each pose and element links to the pose
// workspace.
//
// The owner may approve here (the second slice): APPROVE on each waiting
// picture of a pose posts to the approve route the pose editor's button
// posts to (api/poses/CELL/approve) with `by: "page"` and the picture it saw
// approved, so there is one way to approve and a press on a pose that moved
// on is refused. The approval is kept in RUN/verdicts.jsonl, which
// api/pending reads back: the pose goes to its group's folded JUDGED strip
// with whether it is landed in the games repo. That is the page's one
// control on a picture with SEND BACK (below); remakes stay in the editor
// or in chat. An element's
// waiting candidate that its record's steps built has APPROVE too, posting
// to the elements panel's own approve route (api/elements/ID/approve) the
// same way (owner, 2026-12-08: ten elements approved through the editor
// links from this page, and an approval no longer writes an output nothing
// draws into the theme folder, GitHub issue 241). A send-back given in chat and kept with `gp theme pending say` shows
// on its pictures. Landing and committing stay with the agent. A pose whose
// approval the owner took off (`gp theme pose unapprove`) shows the picture
// that was approved sent back with the owner's why and no APPROVE on it, and
// the JUDGED strip says the approval was taken off.
//
// A pose or an element approved, with rounds made since that nobody judged,
// has KEEP: the owner's answer "keep what is approved" (the owner,
// 2026-12-08, of break-burst R2: "i cant seem to do anything with it"). It
// posts to api/pending/keep-approved with the rounds shown and the approved
// picture shown; it approves nothing, and those rounds go to the JUDGED
// strip as turned down. An element's candidate its record's steps could not
// build says so, with the reason, and has no APPROVE, since it can't be
// approved as it is; a reason saved when the record had other steps says it
// is the older record's and keeps APPROVE, which builds from the steps as
// they are (GitHub issue 244).
//
// EDIT A REGION (pose-region.js; GitHub issue 265) is under each waiting
// picture of a pose and under its approved picture: the owner drags a box
// over the place that is wrong and says what it should show, and one paid
// call changes that place alone. Its results wait here as new rounds. A
// pose with nothing waiting is opened by its label in the line under the
// page's head (EDIT A REGION OF: A04).
//
// A refit round (`gp theme pending say --refit`) is an approved pose's pictures
// fitted again with no paid call, put here in place of the theme: the picture
// the theme has now beside the new one, with APPROVE, which writes the new
// ones into the theme (api/pending/refit). A send-back given in chat shows on
// it (GitHub issues 247 and 253).
//
// Where the theme holds a fit of a candidate (the picture its pose picked),
// the pictures that fit made and its frame checks' faults are under it
// (GitHub issue 247).
//
// A clip's candidate (`gp theme pose clip`; GitHub issue 379) plays: each
// take is drawn from its own pictures and their times (clip-play.js), at
// the game's size and larger, with play and pause, a picture back and on,
// the speed and the ground behind it, beside the still it started from.
// Its APPROVE is the pose's own.
//
// A pose drawn in several colour banks shows each other bank's version of it
// (its own cell) beside its candidates (GitHub issue 247).
//
// A pose's or an element's earlier rounds fold under its newest, in a strip
// the owner opens (GitHub issue 247).
//
// The agent's one-line note on a picture (`gp theme pending say --note`) is
// under it, marked YOUR AGENT SAYS: it is the agent's claim, not a verdict
// (GitHub issue 247).
//
// A pose with more than one round shows them side by side under its
// pictures, the newest first and the approved one marked (GitHub issue
// 409): each round's picture, its model, its cost in credits, your words
// where you sent it back, and the prompt it sent with the lines that differ
// from the round before marked. COPY PROMPT copies a round's prompt.
//
// SEND BACK is beside APPROVE on each waiting round of a pose, a still and
// a clip alike (GitHub issue 409; the owner's word: a reject with a reason
// here is fine, and a theme whose characters were started from words has no
// pose workspace to send one back in). The reasons at one press add their
// words to the round's box, a clip has two more, and the owner may type
// their own. The press posts to api/pending/sent-back, the route
// `gp theme pending say --sent-back` and the workspace's SEND BACK write
// through: a sent_back line in RUN/verdicts.jsonl, no call made. The round
// then shows sent back with the words, and the next dry run of its pose
// says them.
//
// What it decides is in the exported functions, tested on made-up replies in
// pending.test.mjs; start() is the page.

import { poseAddress, BACK_REASONS, CLIP_BACK_REASONS, withReason } from "./pose-refs.js";
import { elementAddress } from "./pose-elements.js";
import { openRegionTool } from "./pose-region.js";
import { clipFigure } from "./clip-play.js";

/** How often the page asks the route again, in ms. */
export const EVERY_MS = 3000;
/** The candidate at the game's size is drawn this many times as large, as
 *  the pose sheet draws it. */
export const GAME_ZOOM = 3;

/** What an address's query asks of the pending page: {page, look}. */
export function pendingRoute(search) {
  const q = new URLSearchParams(search);
  return { page: q.get("page") === "pending", look: q.get("look") ?? "" };
}

/** The pending page's address for a theme. */
export function pendingAddress(theme) {
  const q = new URLSearchParams({ page: "pending" });
  if (theme) q.set("look", theme);
  return `?${q}`;
}

const plural = (n, one, many = `${one}S`) => `${n} ${n === 1 ? one : many}`;

/** The line under the page's head: what waits, by count, and what waits on
 *  the agent after the owner's verdicts. */
export function countWords(v) {
  const c = v?.counts ?? {};
  const poses = c.poses ?? 0, elements = c.elements ?? 0, refits = c.refits ?? 0;
  const after = [];
  if (c.sent_back) after.push(`${c.sent_back} SENT BACK`);
  if (c.approved_not_landed) after.push(`${c.approved_not_landed} APPROVED, NOT LANDED YET`);
  const tail = after.length ? ` · ${after.join(" · ")}` : "";
  if (poses + elements + refits === 0) return `NOTHING WAITS FOR YOUR VERDICT${tail}`;
  const parts = [];
  if (poses) parts.push(`${plural(poses, "POSE")} (${plural(c.pose_pictures ?? 0, "CANDIDATE")})`);
  if (elements) parts.push(`${plural(elements, "OTHER PICTURE")} (${plural(c.element_pictures ?? 0, "CANDIDATE")})`);
  if (refits) parts.push(plural(refits, "REFIT"));
  return `${parts.join(" AND ")} WAIT FOR YOUR VERDICT${tail}`;
}

/** The line said once under the count: what APPROVE does and what it
 *  leaves to the agent. */
export const APPROVE_SAYS = "APPROVE fits the picture into the theme here. Your agent lands it in the games repo and commits.";

/** A verdict's when and where: "19:24 ON THE PAGE", "DEC 7 19:24 IN
 *  CHAT", "19:24 IN THE EDITOR". */
export function saidWords(s, now = Date.now()) {
  if (!s) return "";
  const where = { page: "ON THE PAGE", chat: "IN CHAT", editor: "IN THE EDITOR" }[s.by] ?? String(s.by ?? "").toUpperCase();
  return [stamp(s.at_ms, now), where].filter(Boolean).join(" ");
}

/** What the approval's fit left of a pose, in plain words, one line each
 *  (the route's `not_written`; GitHub issue 239). */
/** An element approval's outputs kept under the theme's source, not in the
 *  theme folder, since nothing draws or reads them (GitHub issue 241). */
export function unshippedWords(outputs) {
  return (outputs ?? []).filter((o) => o?.unshipped === true)
    .map((o) => `${o.file} IS KEPT UNDER THE THEME'S SOURCE, NOT IN THE THEME: NO LINE DRAWS IT.`);
}

export function notWrittenWords(list) {
  return (list ?? []).map((n) => `THE FIT DID NOT WRITE ${n.picture ?? "A PICTURE"}${n.cell && n.cell !== n.picture ? ` (${n.cell})` : ""}: ${n.why ?? "no reason given"}. THE APPROVAL STANDS; YOUR AGENT CHECKS IT.`);
}

/** What the body of an APPROVE press says: the picture, that it is the
 *  page's, and the picture the page showed approved (none for a pose never
 *  approved), so the route refuses a press on a pose that moved on. */
export function approveBody(item, round) {
  return { sha256: round.sha256, by: "page", seen_approved: item.seenApproved ?? null };
}

/** The plain message of a refused press, from the route's reply. */
export function refusedWords(status, v, what = "NOT APPROVED") {
  const why = v?.error ?? (status ? `the server answered ${status}` : "the server could not be reached");
  return `${what}: ${why}`;
}

/** The reasons SEND BACK offers on a round: the pose workspace's five,
 *  and two more on a clip. */
export function backReasons(round) {
  return round?.clip ? [...BACK_REASONS, ...CLIP_BACK_REASONS] : BACK_REASONS;
}

/** What the body of a SEND BACK press says: the pose, the one round it is
 *  pressed on, and the words. The route keeps it as the page's. */
export function sentBackBody(item, round, words) {
  return { cell: item.cell, sha256s: [round.sha256], words: String(words ?? "").trim() };
}

/** What the body of a KEEP press says: the pose or element, every
 *  round the page showed waiting (what it turns down), the approved picture
 *  it showed (what it keeps) and that it is the page's. */
export function keepBody(item) {
  const body = item.cell != null ? { cell: item.cell } : { element: item.id };
  return { ...body, sha256s: item.rounds.map((r) => r.sha256), seen_approved: item.seenApproved ?? null, by: "page" };
}

/** The mark a KEEP leaves before the strip takes it: what was kept
 *  and what was turned down. */
export function keptMark(item, at) {
  const rounds = item.rounds.map((r) => r.label).join(", ");
  return `KEPT ${item.approved?.label ?? "WHAT IS APPROVED"}${at ? ` ${at}` : ""} · TURNED DOWN ${rounds}`;
}

/** Why an element's candidate can't be approved: its record's steps could
 *  not build it. Null for a reason from an older record of it
 *  (`not_built_old`), which is no present fact: notBuiltOldWords says it. */
export function notBuiltWords(reason, old = false) {
  return reason && !old ? `CAN'T BE BUILT: ${reason}. IT CAN'T BE APPROVED AS IT IS; KEEP TURNS IT DOWN, OR YOUR AGENT FIXES THE RECORD'S STEPS OR MAKES IT AGAIN.` : null;
}

/** A not-built reason saved when the element's record had other steps
 *  (GitHub issue 244: break-burst R2 kept "object 19 is asked for and the
 *  picture has 18" from 22 steps after the record became 3, and the page
 *  refused its APPROVE). Null when the reason holds or there is none. */
export function notBuiltOldWords(reason, old, id) {
  return reason && old ? `ITS RECORD'S STEPS WHEN IT WAS BUILT COULDN'T BUILD IT (${reason}). THEY HAVE CHANGED SINCE, SO THAT MAY NO LONGER HOLD: APPROVE BUILDS IT FROM THE STEPS AS THEY ARE, AND gp theme element candidates GAME THEME ${id} --rebuild --write BUILDS IT AGAIN.` : null;
}

/** A judged pose or element in the folded strip: its label, when and where
 *  it was approved (or its approval taken off), and whether it is entered
 *  and landed. */
export function judgedParts(j, now = Date.now()) {
  if (j.kept) {
    const down = (j.turned_down ?? []).map((p) => `R${p.round}`).join(", ");
    const state = j.what === "element" ? "WRITTEN INTO THE GAMES REPO'S RECORD: YOUR AGENT COMMITS IT"
      : j.landed === true ? "IN THE GAMES REPO'S RECORD TOO: YOUR AGENT COMMITS IT"
      : j.landed === false ? "HERE ALONE: THE GAMES REPO'S RECORD IS NOT APPROVED WITH THAT PICTURE"
      : "KEPT HERE; NO GAMES REPO WAS FOUND";
    return {
      label: j.label,
      picture: j.picture,
      said: `KEPT APPROVED ${saidWords(j, now)}${j.words ? `: "${j.words}"` : ""} · TURNED DOWN ${down}`,
      state,
      landed: j.landed === true,
      takenOff: false,
      kept: true,
      notWritten: [],
    };
  }
  if (j.taken_off) {
    const state = !j.entered ? "NOT ENTERED YET: YOUR AGENT ENTERS IT"
      : j.landed === true ? "TAKEN OFF IN THE GAMES REPO TOO"
      : j.landed === false ? "NOT LANDED YET: YOUR AGENT LANDS IT AND COMMITS"
      : "TAKEN OFF HERE; NO GAMES REPO WAS FOUND TO SAY IF IT IS LANDED";
    return {
      label: j.label,
      picture: j.picture,
      said: `APPROVAL TAKEN OFF ${saidWords(j, now)}${j.words ? `: "${j.words}"` : ""}`,
      state,
      landed: j.landed === true,
      takenOff: true,
      notWritten: [],
    };
  }
  let state;
  if (j.what === "refit") state = "WRITTEN INTO THE THEME HERE: YOUR AGENT LANDS IT IN THE GAMES REPO AND COMMITS";
  else if (!j.entered) state = "APPROVED, NOT ENTERED YET: YOUR AGENT ENTERS IT";
  else if (j.what === "element" && j.unshipped?.length) state = `ITS RECORD IS WRITTEN INTO THE GAMES REPO; ${j.unshipped.join(", ")} ${j.unshipped.length === 1 ? "IS" : "ARE"} KEPT UNDER THE THEME'S SOURCE (elements/unshipped), NOT IN THE THEME, SINCE NOTHING DRAWS ${j.unshipped.length === 1 ? "IT" : "THEM"}: YOUR AGENT COMMITS IT`;
  else if (j.what === "element") state = "WRITTEN INTO THE GAMES REPO'S THEME: YOUR AGENT COMMITS IT";
  else if (j.landed === true) state = "LANDED IN THE GAMES REPO";
  else if (j.landed === false) state = "NOT LANDED YET: YOUR AGENT LANDS IT AND COMMITS";
  else state = "ENTERED; NO GAMES REPO WAS FOUND TO SAY IF IT IS LANDED";
  // Approved again after the approval was taken off: when it was approved
  // again first, then the taking off and its why (GitHub issue 244:
  // "...; 18:42" did not say what 18:42 was).
  const off = j.taken_off_before;
  const before = off ? ` · ITS APPROVAL WAS TAKEN OFF BEFORE, ${saidWords(off, now)}${off.words ? `: "${off.words}"` : ""}` : "";
  return {
    label: j.label,
    picture: j.picture,
    said: `APPROVED${off ? " AGAIN" : ""} ${saidWords(j, now)}${j.words ? `: "${j.words}"` : ""}${before}`,
    state,
    landed: j.landed === true,
    takenOff: false,
    notWritten: notWrittenWords(j.not_written),
  };
}

/** The strip's head: how many were approved and how many wait to land. */
export function judgedHead(judged) {
  const off = judged.filter((j) => j.taken_off).length;
  const kept = judged.filter((j) => j.kept).length;
  const n = judged.length - off - kept;
  const waiting = judged.filter((j) => !j.kept && j.entered && j.what !== "element" && j.landed !== true).length;
  const offWords = off ? ` · ${plural(off, "APPROVAL", "APPROVALS")} TAKEN OFF` : "";
  const keptWords = kept ? ` · ${kept} KEPT APPROVED` : "";
  return `JUDGED: ${plural(n, "APPROVED", "APPROVED")}${offWords}${keptWords}${waiting ? ` · ${waiting} NOT LANDED YET` : ""}`;
}

/** `ms` since the epoch as the hour and minute here. */
export function clock(ms) {
  if (!ms) return "";
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

const MONTHS = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];

/** `ms` as the hour and minute here, with the day before it when that is
 *  not `now`'s ("DEC 7 00:25"), and the year when that is not now's
 *  either (GitHub issue 244: a round made the day before read "MADE
 *  00:25"). */
export function stamp(ms, now = Date.now()) {
  if (!ms) return "";
  const d = new Date(ms), n = new Date(now);
  if (d.toDateString() === n.toDateString()) return clock(ms);
  const day = `${MONTHS[d.getMonth()]} ${d.getDate()}${d.getFullYear() === n.getFullYear() ? "" : ` ${d.getFullYear()}`}`;
  return `${day} ${clock(ms)}`;
}

/** Why a pose or an element waits, in the page's words. */
export function whyWords(why) {
  return { open: "NOT APPROVED", look: "HIS LOOK POSE, NOT APPROVED", remade: "MADE AGAIN SINCE ITS APPROVAL", taken_off: "ITS APPROVAL WAS TAKEN OFF" }[why] ?? String(why ?? "").toUpperCase();
}

/** What an approval's paste would cut from a candidate, when it is large
 *  enough to show (`cut.large`); null when it is not. */
export function cutWords(cut) {
  if (!cut?.large) return null;
  const said = [];
  if (cut.pockets) said.push(`THE PASTE CLEARS ${cut.pockets} PIXELS INSIDE THE FIGURE (${(100 * (cut.pocket_share ?? 0)).toFixed(1)}%)`);
  if (cut.ground_left) said.push(`${cut.ground_left} PIXELS NEAR THE GROUND'S COLOUR STAY`);
  return said.join("; ");
}

/** The caption under the cut's picture: what its yellow is, and how to
 *  judge it (the owner asked why a candidate had yellow here and not in the
 *  editor: the editor draws the candidate, this draws what approving cuts). */
export const CUT_CAPTION = "YELLOW: WHAT APPROVING CUTS AWAY INSIDE THE FIGURE. RIGHT WHEN IT IS BACKGROUND SEEN THROUGH A GAP, WRONG WHEN IT IS PART OF THE CHARACTER.";

/** The size a candidate is drawn at for the game: the pose's size in game
 *  pixels, from the route, else from its original at 4 pixels a game pixel. */
export function gameSize(pose, original = null) {
  const [w, h] = pose?.game_size ?? [];
  if (w > 0 && h > 0) return [w, h];
  if (original?.width && original?.height) return [Math.max(1, Math.round(original.width / 4)), Math.max(1, Math.round(original.height / 4))];
  return null;
}

/** A group's head: the character and his bank, or the other pictures, with
 *  how many and when its newest waiting picture was made, or, when none
 *  waits, when its last verdict was given (never a verdict's time as a
 *  picture's, GitHub issue 244). */
export function groupHead(g, now = Date.now()) {
  const n = g.kind === "elements" ? plural(g.elements?.length ?? 0, "OTHER PICTURE") : plural(g.poses?.length ?? 0, "POSE");
  const who = g.kind === "elements"
    ? "ROOM PIECES AND OTHER PICTURES"
    : g.name ? `${g.name.toUpperCase()}${g.bank == null ? "" : ` · BANK ${g.bank}`}` : "POSES OF NO CHARACTER";
  const at = stamp(g.newest_ms, now);
  const last = stamp(g.last_verdict_ms, now);
  return `${who} · ${n}${at ? ` · NEWEST ${at}` : last ? ` · LAST VERDICT ${last}` : ""}`;
}

/** A group's key on the page: the character's, or the elements'. */
export function groupKey(g) {
  return g.kind === "elements" ? "elements" : `character:${g.name ?? ""}`;
}

/** A send-back's words on its picture: "SENT BACK 19:24 ON THE PAGE: ...",
 *  "APPROVAL TAKEN OFF 19:24 IN CHAT: ..." for an approval taken off, or
 *  "REJECTED 19:24 IN CHAT: ..." for a rejection (a refuse verdict in the
 *  theme's source; GitHub issue 276). */
function sentBackOf(s, now) {
  if (!s) return null;
  const what = s.taken_off ? "APPROVAL TAKEN OFF" : s.rejected ? "REJECTED" : "SENT BACK";
  return `${what} ${saidWords(s, now)}${s.words ? `: "${s.words}"` : ""}`;
}

/** The agent's note beside a picture (`gp theme pending say --note`;
 *  GitHub issue 247), marked as the agent's claim; null for none. */
export function agentNoteWords(note) {
  const n = String(note ?? "").trim();
  return n ? `YOUR AGENT SAYS: ${n}` : null;
}

/** The same pose in the board's other colour banks, each its own cell, as
 *  the game draws it now (GitHub issue 247); empty for a theme with no
 *  banks. */
export function bankParts(banks, theme) {
  return (banks ?? []).map((b) => ({
    cell: b.cell,
    label: `${b.cell} · BANK ${b.bank}${b.approved ? " · APPROVED" : ""}`,
    picture: b.picture ?? `api/poses/${encodeURIComponent(b.cell)}/thumb.png?look=${encodeURIComponent(theme)}`,
    editor: poseAddress(theme, b.cell),
  }));
}

/** The theme's pictures fitted from a candidate and what the fit's frame
 *  checks found in each (GitHub issue 247); empty where the theme holds
 *  no fit of it. */
export function fitParts(fit) {
  return (fit ?? []).map((f) => ({
    label: `FITTED ${f.name}`,
    picture: f.picture,
    faults: (f.faults ?? []).map((x) => `FAULT ${x}`),
    says: [(f.faults ?? []).length ? null : "NO FAULT", f.changed ? "THE FILE CHANGED SINCE IT WAS CHECKED" : null].filter(Boolean),
  }));
}

/** A refit round: an approved pose's pictures fitted again with no paid
 *  call, old beside new, waiting for the owner's verdict before they go
 *  into the theme (GitHub issues 247 and 253). */
export function refitParts(r, theme, now = Date.now()) {
  return {
    id: r.id,
    cell: r.cell,
    label: r.label,
    editor: poseAddress(theme, r.cell),
    verdict: r.verdict ?? `api/pending/refit?look=${encodeURIComponent(theme)}`,
    made: stamp(r.at_ms, now),
    words: r.words ? `YOUR AGENT SAYS: ${r.words}` : null,
    files: (r.files ?? []).map((c) => ({
      file: c.file,
      old: { label: `NOW IN THE THEME · ${c.file}`, picture: c.old_picture },
      new: { label: `${r.label} · ${c.file}`, picture: c.new_picture },
    })),
    sentBack: sentBackOf(r.sent_back, now),
  };
}

/** What the body of APPROVE on a refit round says. */
export function refitBody(r, kind = "approved", words = "") {
  return { id: r.id, kind, by: "page", ...(words ? { words } : {}) };
}

/** The fold under a pose's or an element's newest round: how many earlier
 *  rounds it holds, or null when there are none (GitHub issue 247). */
export function earlierHead(rounds) {
  const folded = (rounds ?? []).filter((r) => r.folded);
  const newest = (rounds ?? []).find((r) => !r.folded);
  if (!folded.length) return null;
  return `${plural(folded.length, "EARLIER ROUND")}, FOLDED UNDER ${newest?.label ?? "THE NEWEST"}`;
}

/** What the rounds side by side say above them. */
export const PROMPTS_HEAD = "EVERY ROUND, THE NEWEST FIRST, WITH THE PROMPT IT SENT. + IS A LINE THE ROUND BEFORE DID NOT SEND, - ONE THIS ROUND DROPPED.";

/** A pose's rounds side by side (the route's `rounds`, the newest first):
 *  each with its label, the approved one marked, its picture, its model
 *  and cost, the words it was sent back with, and its prompt's lines, each
 *  marked where it differs from the round before. Null for a pose of
 *  fewer than two rounds. */
export function roundParts(rounds, now = Date.now()) {
  if ((rounds ?? []).length < 2) return null;
  return rounds.map((r) => ({
    label: `${r.label}${r.approved ? " · APPROVED" : ""}`,
    approved: r.approved === true,
    sha256: r.sha256,
    picture: r.picture,
    there: r.there !== false,
    made: [r.model || "NO MODEL KEPT", r.credits == null ? null : plural(r.credits, "CREDIT"), r.made_ms ? `MADE ${stamp(r.made_ms, now)}` : null].filter(Boolean).join(" · "),
    sentBack: sentBackOf(r.sent_back, now),
    prompt: r.prompt ?? "",
    lines: (r.lines ?? []).map((l) => ({ text: `${l.mark} ${l.text}`, added: l.mark === "+", removed: l.mark === "-" })),
  }));
}

/** What a remade pose's newest round answers. */
function beforeOf(s, now) {
  if (!s) return null;
  const what = s.taken_off ? "MADE AGAIN AFTER ITS APPROVAL WAS TAKEN OFF" : s.rejected ? "MADE AGAIN AFTER YOU REJECTED IT" : "MADE AGAIN AFTER YOU SENT IT BACK";
  return `${what} ${saidWords(s, now)}: "${s.words}"`;
}

/**
 * What the page draws of one group, from its line of api/pending: its head;
 * each pose with its link to the editor, its original, its waiting rounds
 * (label, picture, whether it is there, the cut's words and picture when
 * large) and the approved picture; each element the same with its built
 * output; and the character's approved poses beside it. Times say their
 * day when it is not `now`'s.
 */
export function groupParts(g, theme, now = Date.now()) {
  const keepRoute = `api/pending/keep-approved?look=${encodeURIComponent(theme)}`;
  const approvedOf = (a, label) => a?.picture ? { label: a.round ? `${label} APPROVED (R${a.round})` : `${label} APPROVED`, picture: a.picture, ...(a.clip ? { clip: a.clip } : {}), ...(a.fit?.length ? { fit: fitParts(a.fit) } : {}) } : null;
  const parts = {
    key: groupKey(g),
    head: groupHead(g, now),
    poses: (g.poses ?? []).map((p) => ({
      cell: p.cell,
      why: whyWords(p.why),
      editor: poseAddress(theme, p.cell),
      approve: p.approve ?? `api/poses/${encodeURIComponent(p.cell)}/approve?look=${encodeURIComponent(theme)}`,
      sendBack: `api/pending/sent-back?look=${encodeURIComponent(theme)}`,
      original: p.original,
      gameSize: p.game_size ?? null,
      ...(p.clip ? { clip: true } : {}),
      rounds: (p.items ?? []).map((i) => ({
        label: i.label,
        sha256: i.sha256,
        picture: i.picture,
        ...(i.clip ? { clip: i.clip } : {}),
        there: i.there !== false,
        made: stamp(i.made_ms, now),
        outline: typeof i.outline === "number" ? `OUTLINE ${i.outline.toFixed(2)}` : "",
        cut: cutWords(i.cut) ? { words: cutWords(i.cut), picture: i.cut.picture ?? null } : null,
        sentBack: sentBackOf(i.sent_back, now),
        // The picture whose approval the owner took off: no APPROVE on it.
        takenOff: i.sent_back?.taken_off === true,
        approvedSaid: i.approved_said ? `APPROVED ${saidWords(i.approved_said, now)}, NOT ENTERED YET` : null,
        note: agentNoteWords(i.note),
        folded: i.folded_under != null,
        fit: fitParts(i.fit),
      })),
      approved: approvedOf(p.approved, p.cell),
      seenApproved: p.approved?.sha256 ?? null,
      isApproved: !!p.approved?.sha256,
      banks: bankParts(p.banks, theme),
      keep: p.why === "remade" && p.approved?.sha256 ? keepRoute : null,
      before: beforeOf(p.sent_back_before, now),
      prompts: roundParts(p.rounds, now),
    })),
    elements: (g.elements ?? []).map((e) => ({
      id: e.id,
      why: whyWords(e.why),
      editor: elementAddress(theme, e.id),
      approve: e.approve ?? `api/elements/${encodeURIComponent(e.id)}/approve?look=${encodeURIComponent(theme)}`,
      rounds: (e.items ?? []).map((i) => ({
        label: i.label,
        sha256: i.sha256,
        picture: i.picture,
        built: i.built,
        there: i.there !== false,
        made: stamp(i.made_ms, now),
        sentBack: sentBackOf(i.sent_back, now),
        approvedSaid: i.approved_said ? `APPROVED ${saidWords(i.approved_said, now)}, NOT ENTERED YET` : null,
        notBuilt: notBuiltWords(i.not_built, i.not_built_old),
        notBuiltOld: notBuiltOldWords(i.not_built, i.not_built_old, e.id),
        note: agentNoteWords(i.note),
        folded: i.folded_under != null,
      })),
      approved: approvedOf(e.approved, e.id),
      seenApproved: e.approved?.sha256 ?? null,
      keep: e.why === "remade" && e.approved?.sha256 ? keepRoute : null,
      before: e.sent_back_before ? `MADE AGAIN AFTER YOU SENT IT BACK ${saidWords(e.sent_back_before, now)}: "${e.sent_back_before.words}"` : null,
    })),
    judged: g.judged?.length ? { head: judgedHead(g.judged), items: g.judged.map((j) => judgedParts(j, now)) } : null,
    context: g.kind === "elements" || !(g.context ?? []).length ? null : {
      head: `${(g.name || "his").toUpperCase()}'S APPROVED POSES`,
      poses: g.context.map((c) => ({ cell: c.cell, picture: c.picture, editor: poseAddress(theme, c.cell) })),
    },
  };
  for (const x of [...parts.poses, ...parts.elements]) x.earlier = earlierHead(x.rounds);
  parts.refits = (g.refits ?? []).map((r) => refitParts(r, theme, now));
  return parts;
}

// The page ---------------------------------------------------------------

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function picture(src, alt, cls = "") {
  const img = el("img", cls || null);
  img.src = src;
  img.alt = alt;
  img.loading = "lazy";
  return img;
}

/** A figure with its label over it: the label as the owner says it. */
function figure(cls, label, ...kids) {
  const f = el("figure", cls);
  f.append(el("figcaption", "pend-label", label), ...kids);
  return f;
}

/** A clip's take, played from its own pictures (clip-play.js); where they
 *  can't be read, the animated picture as it is and at the game's size. */
function clipTake(p, src, picked, label, original) {
  return clipFigure(src, {
    label, zoom: GAME_ZOOM,
    fallback: () => [picture(picked, label, "on-key"), atGameSize(picked, p.gameSize, original, true)],
  });
}

/** The candidate drawn at the game's size, `GAME_ZOOM` times as large,
 *  pixel for pixel: a canvas of the game's size the picture is shrunk
 *  onto, then enlarged by the page without smoothing. A clip is an
 *  animated picture, which a canvas would stop at its first, so it is
 *  shown as it is, at that size and at the game's speed. */
function atGameSize(src, size, original, clip = false) {
  if (clip && size) {
    const i = picture(src, "the clip at the game's size and speed", "pend-game");
    i.style.width = `${size[0] * GAME_ZOOM}px`;
    i.style.height = `${size[1] * GAME_ZOOM}px`;
    return i;
  }
  const c = el("canvas", "pend-game px");
  const draw = (img) => {
    const wh = gameSize({ game_size: size }, original?.complete ? { width: original.naturalWidth, height: original.naturalHeight } : null);
    if (!wh) return;
    [c.width, c.height] = wh;
    c.style.width = `${wh[0] * GAME_ZOOM}px`;
    c.style.height = `${wh[1] * GAME_ZOOM}px`;
    const g = c.getContext("2d");
    g.imageSmoothingEnabled = true;
    g.imageSmoothingQuality = "high";
    g.clearRect(0, 0, wh[0], wh[1]);
    g.drawImage(img, 0, 0, wh[0], wh[1]);
  };
  const img = new Image();
  img.onload = () => {
    if (!size && original && !original.complete) original.addEventListener("load", () => draw(img), { once: true });
    else draw(img);
  };
  img.src = src;
  return c;
}

// What the page holds between its redraws: the presses in flight, the
// messages a refused press left, and the strips opened. While a press is
// held the list is not drawn again, so its mark is not lost to the next
// reply.
const held = new Set();
const notes = new Map();
const opened = new Set();
let inFlight = 0;
let redraw = () => {};
/** The theme the page shows, for EDIT A REGION. */
let pageTheme = "";

function note(key, text, cls = "pend-note") {
  notes.set(key, { text, cls, until: Date.now() + 60_000 });
}

function noteOf(key) {
  const n = notes.get(key);
  if (!n) return null;
  if (n.until < Date.now()) { notes.delete(key); return null; }
  return el("p", n.cls, n.text);
}

/** Every verdict button on the page, off while a press is in flight. */
function setBusy(on) {
  inFlight += on ? 1 : -1;
  for (const b of document.querySelectorAll("button.pend-act")) b.disabled = inFlight > 0;
}

async function postJson(url, body) {
  const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  const v = await r.json().catch(() => ({}));
  return { ok: r.ok, status: r.status, v };
}

function button(text, title, onClick, cls = "") {
  const b = el("button", `btn s pend-act ${cls}`.trim(), text);
  b.type = "button";
  b.title = title;
  b.disabled = inFlight > 0;
  b.addEventListener("click", onClick);
  return b;
}

/** APPROVE on one round: the press, the mark it leaves, and the redraw. */
async function approveRound(item, r, f, box, key) {
  setBusy(true);
  held.add(key);
  let res;
  try { res = await postJson(item.approve, approveBody(item, r)); } catch (e) { res = { ok: false, status: 0, v: { error: String(e?.message ?? e) } }; }
  setBusy(false);
  if (res.ok) {
    for (const b of box.querySelectorAll("button.pend-act")) b.remove();
    box.classList.add("pend-done");
    const mark = el("p", "pend-mark pend-ok", `APPROVED ${clock(res.v.verdict?.at_ms ?? Date.now())}`);
    f.append(mark);
    for (const w of notWrittenWords(res.v.not_written)) f.append(el("p", "pend-cut", w));
    for (const w of unshippedWords(res.v.approved_now?.outputs)) f.append(el("p", "pend-cut", w));
    if (res.v.verdict_error) f.append(el("p", "pend-cut", `THE VERDICT WAS NOT KEPT: ${res.v.verdict_error}`));
    opened.add(box.closest(".pend-group")?.dataset.key ?? "");
    // The pose moves to its group's JUDGED strip on the next reply, a
    // moment after the mark is seen.
    setTimeout(() => { held.delete(key); redraw(true); }, 1500);
  } else {
    note(key, refusedWords(res.status, res.v), "pend-note pend-bad");
    held.delete(key);
    redraw(true);
  }
}

/** The words typed or pressed into a round's SEND BACK box, by its
 *  picture, so a redraw of the list does not lose them. */
const drafts = new Map();

/** SEND BACK on one round: the press, the mark it leaves, and the redraw.
 *  With no words nothing is sent, and the round says what to do. */
async function sendBackRound(item, r, f, box, key, says) {
  const body = sentBackBody(item, r, drafts.get(r.sha256));
  if (!body.words) { says.textContent = "SAY WHAT IS WRONG: PRESS A REASON OR TYPE IT. NOTHING WAS SENT."; return; }
  setBusy(true);
  held.add(key);
  let res;
  try { res = await postJson(item.sendBack, body); } catch (e) { res = { ok: false, status: 0, v: { error: String(e?.message ?? e) } }; }
  setBusy(false);
  if (res.ok) {
    drafts.delete(r.sha256);
    f.querySelector(".pend-back")?.remove();
    f.classList.add("pend-sent");
    f.append(el("p", "pend-mark pend-bad", `SENT BACK ${clock(res.v.verdict?.at_ms ?? Date.now())} ON THE PAGE: "${res.v.verdict?.words ?? body.words}"`));
    held.delete(key);
    redraw(true);
  } else {
    note(key, refusedWords(res.status, res.v, "NOT SENT BACK"), "pend-note pend-bad");
    held.delete(key);
    redraw(true);
  }
}

/** SEND BACK under a round's APPROVE: the reasons at one press, the box
 *  for the owner's own words, and the button. */
function backControls(item, r, f, box, key) {
  const wrap = el("div", "pend-back");
  const words = el("input", "field pend-back-words");
  words.type = "text";
  words.placeholder = "what is wrong with it";
  words.setAttribute("aria-label", `What is wrong with ${r.label}: SEND BACK keeps these words`);
  words.value = drafts.get(r.sha256) ?? "";
  words.addEventListener("input", () => drafts.set(r.sha256, words.value));
  const reasons = el("div", "pend-back-reasons");
  for (const reason of backReasons(r)) {
    const b = el("button", "btn s pend-reason", reason.toUpperCase());
    b.type = "button";
    b.title = `Adds "${reason}" to the words SEND BACK keeps for ${r.label}. Nothing is sent until SEND BACK`;
    b.addEventListener("click", () => {
      words.value = withReason(words.value, reason);
      drafts.set(r.sha256, words.value);
    });
    reasons.append(b);
  }
  const says = el("p", "pend-mark pend-bad pend-back-says");
  const send = button("SEND BACK", `Sends ${r.label} back with your words: kept as your verdict in the run's verdicts.jsonl, for your agent to read, and said in the next dry run of ${item.cell}. No call is made`,
    () => void sendBackRound(item, r, f, box, key, says), "pend-send-back");
  send.setAttribute("aria-label", `SEND BACK ${r.label}`);
  wrap.append(reasons, words, send, says);
  return wrap;
}

/** KEEP on a pose or an element: the press, the mark it leaves,
 *  and the redraw, as APPROVE has them. */
async function keepApproved(item, box, key) {
  setBusy(true);
  held.add(key);
  let res;
  try { res = await postJson(item.keep, keepBody(item)); } catch (e) { res = { ok: false, status: 0, v: { error: String(e?.message ?? e) } }; }
  setBusy(false);
  if (res.ok) {
    for (const b of box.querySelectorAll("button.pend-act")) b.remove();
    box.classList.add("pend-done");
    box.append(el("p", "pend-mark pend-ok", keptMark(item, clock(res.v.verdict?.at_ms ?? Date.now()))));
    opened.add(box.closest(".pend-group")?.dataset.key ?? "");
    // It moves to its group's JUDGED strip on the next reply.
    setTimeout(() => { held.delete(key); redraw(true); }, 1500);
  } else {
    note(key, refusedWords(res.status, res.v, "NOTHING WAS TURNED DOWN"), "pend-note pend-bad");
    held.delete(key);
    redraw(true);
  }
}

/** EDIT A REGION under one picture of a pose. It is no verdict, so it stays
 *  on while a verdict is in flight. */
function regionButton(p, sha256, pictureSrc, label) {
  const b = el("button", "btn s pend-region", "EDIT A REGION");
  b.type = "button";
  b.title = `Mark the place of ${label} that is wrong and say what it should show: one paid call changes that place and leaves the rest. Its results wait here as new rounds. Opening changes nothing`;
  b.addEventListener("click", () => openRegionTool({
    theme: pageTheme, cell: p.cell, sha256, picture: pictureSrc, label, approved: p.isApproved === true,
    onMade: () => redraw(true),
  }));
  return b;
}

/** The line under the page's head that opens EDIT A REGION for a pose by
 *  its label, for one with nothing waiting: its picked picture is read from
 *  the pose's own route. */
function regionOpener(theme) {
  const form = el("form", "pend-region-open");
  const input = el("input", "pend-region-cell");
  input.placeholder = "A04";
  input.size = 6;
  input.setAttribute("aria-label", "The pose's label");
  const go = el("button", "btn s", "OPEN");
  go.type = "submit";
  const says = el("span", "pend-said");
  form.append(el("span", "pend-said", "EDIT A REGION OF:"), input, go, says);
  form.addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const cell = input.value.trim().toUpperCase();
    if (!cell) return;
    says.textContent = "";
    let v = null;
    try {
      const r = await fetch(`api/poses/${encodeURIComponent(cell)}?look=${encodeURIComponent(theme)}`);
      v = r.ok ? await r.json() : null;
    } catch { v = null; }
    if (!v?.picked) { says.textContent = `${cell} HAS NO PICKED PICTURE HERE`; return; }
    openRegionTool({
      theme, cell, sha256: v.picked, label: cell, approved: v.approved === true,
      picture: `api/poses/${encodeURIComponent(cell)}/${v.picked}.png?look=${encodeURIComponent(theme)}`,
      onMade: () => redraw(true),
    });
  });
  return form;
}

/** A candidate's fit under it: each picture the theme's fit made from it,
 *  at its size, with its faults. Nothing for a candidate with none. */
function drawFit(f, fit) {
  for (const x of fit ?? []) {
    const img = picture(x.picture, x.label, "pend-fitted px");
    img.onerror = () => img.remove();
    f.append(el("p", "pend-said", x.label), img);
    for (const w of x.faults) f.append(el("p", "pend-cut", w));
    for (const w of x.says) f.append(el("p", "pend-said", w));
  }
}

/** A pose's rounds side by side with what each sent, and COPY PROMPT on
 *  each. It is no verdict, so it stays on while one is in flight. */
function drawPrompts(p) {
  const wrap = el("div", "pend-prompts");
  wrap.append(el("p", "pend-said pend-prompts-head", PROMPTS_HEAD));
  const row = el("div", "pend-row");
  for (const r of p.prompts) {
    const f = figure(`pend-prompt${r.approved ? " pend-approved" : ""}`, r.label);
    f.append(r.there ? picture(r.picture, r.label, "on-key") : el("p", "pend-gone", "ITS PICTURE IS NOT HERE"));
    f.append(el("p", "pend-said", r.made));
    if (r.sentBack) f.append(el("p", "pend-mark pend-bad", r.sentBack));
    const text = el("div", "pend-prompt-text");
    for (const l of r.lines) text.append(el("p", l.added ? "pend-added" : l.removed ? "pend-removed" : null, l.text));
    const copy = el("button", "btn s pend-copy", "COPY PROMPT");
    copy.type = "button";
    copy.title = `Copies the prompt ${r.label} sent, as it was sent. It changes nothing`;
    copy.addEventListener("click", async () => {
      let ok = true;
      try { await navigator.clipboard.writeText(r.prompt); } catch { ok = false; }
      copy.textContent = ok ? "COPIED" : "COULDN'T COPY: SELECT THE TEXT";
      setTimeout(() => { copy.textContent = "COPY PROMPT"; }, 1500);
    });
    f.append(text, copy);
    row.append(f);
  }
  wrap.append(row);
  return wrap;
}

function drawItem(p, kind) {
  const key = `${kind}:${p.cell ?? p.id}`;
  const box = el("div", kind === "pose" ? "pend-pose" : "pend-pose pend-element");
  if (kind === "pose") box.dataset.cell = p.cell; else box.dataset.element = p.id;
  const head = el("div", "pend-pose-head");
  const link = el("a", "btn s link", "OPEN IN THE EDITOR");
  link.href = p.editor;
  link.title = "In the pose workspace, where it is made again or approved. Opening changes nothing";
  head.append(el("span", "pend-cell", p.cell ?? p.id), el("span", "tag", p.why), link);
  if (p.keep && p.rounds.length) {
    head.append(button("KEEP", `Keeps ${p.approved?.label ?? "what is approved"} and turns down ${p.rounds.map((r) => r.label).join(", ")}. It approves nothing and changes no picture; a round made after it waits as usual`,
      () => void keepApproved(p, box, key), "pend-keep"));
  }
  box.append(head);
  if (p.before) box.append(el("p", "pend-before", p.before));
  const n = noteOf(key);
  if (n) box.append(n);
  const row = el("div", "pend-row");
  let original = null;
  if (kind === "pose") {
    original = picture(p.original, `${p.cell}, ${p.clip ? "the still it started from" : "the original"}`, "on-key");
    row.append(figure("pend-original", `${p.cell} ${p.clip ? "STILL" : "ORIGINAL"}`, original));
  }
  // The earlier rounds fold under the newest, opened by the owner.
  const fold = el("details", "pend-earlier");
  const foldKey = `${key}:earlier`;
  fold.open = opened.has(foldKey);
  fold.addEventListener("toggle", () => { if (fold.open) opened.add(foldKey); else opened.delete(foldKey); });
  if (p.earlier) fold.append(el("summary", null, p.earlier));
  const foldRow = el("div", "pend-row");
  fold.append(foldRow);
  for (const r of p.rounds) {
    const f = figure("pend-round", r.label);
    f.dataset.sha = r.sha256;
    if (r.sentBack) f.classList.add("pend-sent");
    const plays = kind === "pose" && r.there && r.clip;
    if (plays) f.append(clipTake(p, r.clip, r.picture, r.label, original));
    else f.append(r.there ? picture(r.picture, r.label, "on-key") : el("p", "pend-gone", "ITS PICTURE IS NOT HERE"));
    const said = [r.made && `MADE ${r.made}`, r.outline].filter(Boolean).join(" · ");
    if (said) f.append(el("p", "pend-said", said));
    if (kind === "pose" && r.there && !plays) f.append(atGameSize(r.picture, p.gameSize, original, p.clip));
    if (kind === "element") {
      const built = picture(r.built, `${r.label} as its steps build it`, "pend-built");
      built.onerror = () => built.remove();
      f.append(built);
    }
    if (r.cut) {
      f.append(el("p", "pend-cut", r.cut.words));
      if (r.cut.picture) f.append(picture(r.cut.picture, `${r.label}, what the paste would cut`, "pend-cut-pic"), el("p", "pend-said pend-cut-caption", CUT_CAPTION));
    }
    drawFit(f, r.fit);
    if (r.note) f.append(el("p", "pend-said pend-agent", r.note));
    if (r.sentBack) f.append(el("p", "pend-mark pend-bad", r.sentBack));
    if (r.approvedSaid) f.append(el("p", "pend-mark", r.approvedSaid));
    if (r.notBuilt) f.append(el("p", "pend-mark pend-bad", r.notBuilt));
    if (r.notBuiltOld) f.append(el("p", "pend-mark", r.notBuiltOld));
    if (kind === "pose" && r.there && !r.takenOff) {
      f.append(button(`APPROVE ${r.label}`, `Approves ${r.label} as the editor's APPROVE does: fits it into the theme here and locks the pose. Your agent lands it in the games repo and commits`,
        () => void approveRound(p, r, f, box, key), "pend-approve"));
    }
    if (kind === "pose" && r.there && !r.takenOff && !r.sentBack) f.append(backControls(p, r, f, box, key));
    if (kind === "pose" && r.there) f.append(regionButton(p, r.sha256, r.picture, r.label));
    if (kind === "element" && r.there && !r.notBuilt) {
      f.append(button(`APPROVE ${r.label}`, `Approves ${r.label} as the elements panel's APPROVE does: its record's steps build it again and write it into the games repo's theme with the record. Your agent commits it`,
        () => void approveRound(p, r, f, box, key), "pend-approve"));
    }
    (r.folded ? foldRow : row).append(f);
  }
  if (p.earlier) row.append(fold);
  if (p.approved) {
    const img = picture(p.approved.picture, p.approved.label, "on-key");
    const f = figure("pend-approved", p.approved.label, img);
    if (kind === "pose" && p.approved.clip) {
      img.replaceWith(clipTake(p, p.approved.clip, p.approved.picture, p.approved.label, original));
    } else if (kind === "pose") {
      const small = atGameSize(p.approved.picture, p.gameSize, original, p.clip);
      const edit = regionButton(p, p.seenApproved, p.approved.picture, p.approved.label);
      img.onerror = () => { img.replaceWith(el("p", "pend-gone", "THE APPROVED PICTURE IS NOT IN THIS RUN")); small.remove(); edit.remove(); };
      f.append(small, edit);
      drawFit(f, p.approved.fit);
    }
    row.append(f);
  }
  for (const b of p.banks ?? []) {
    const a = el("a", "pend-bank");
    a.href = b.editor;
    a.title = `${b.cell}, this pose in another colour bank, as the game draws it now; opens it in the pose workspace`;
    const img = picture(b.picture, b.label, "on-key");
    img.onerror = () => img.replaceWith(el("p", "pend-gone", "NO PICTURE YET"));
    a.append(img);
    row.append(figure("pend-approved pend-bank-of", b.label, a));
  }
  box.append(row);
  if (p.prompts) box.append(drawPrompts(p));
  return box;
}

/** A refit round on the page, old beside new, with APPROVE. */
function drawRefit(r) {
  const key = `refit:${r.id}`;
  const box = el("div", "pend-pose pend-refit");
  box.dataset.cell = r.cell;
  const head = el("div", "pend-pose-head");
  const link = el("a", "btn s link", "OPEN IN THE EDITOR");
  link.href = r.editor;
  head.append(el("span", "pend-cell", r.label), el("span", "tag", "ITS APPROVED PICTURE FITTED AGAIN"), link);
  box.append(head);
  if (r.words) box.append(el("p", "pend-said pend-agent", r.words));
  const n = noteOf(key);
  if (n) box.append(n);
  const row = el("div", "pend-row");
  for (const c of r.files) {
    row.append(figure("pend-approved", c.old.label, picture(c.old.picture, c.old.label, "on-key px")));
    row.append(figure("pend-round", c.new.label, picture(c.new.picture, c.new.label, "on-key px")));
  }
  box.append(row);
  if (r.made) box.append(el("p", "pend-said", `PUT ${r.made}`));
  if (r.sentBack) box.append(el("p", "pend-mark pend-bad", r.sentBack));
  else {
    box.append(button(`APPROVE ${r.label}`, `Writes the new pictures of ${r.label} into the theme here, in place of those it has now. Your agent lands them in the games repo and commits`, async () => {
      setBusy(true);
      held.add(key);
      let res;
      try { res = await postJson(r.verdict, refitBody(r)); } catch (e) { res = { ok: false, status: 0, v: { error: String(e?.message ?? e) } }; }
      setBusy(false);
      if (res.ok) {
        for (const b of box.querySelectorAll("button.pend-act")) b.remove();
        box.classList.add("pend-done");
        box.append(el("p", "pend-mark pend-ok", `APPROVED ${clock(res.v.verdict?.at_ms ?? Date.now())} · WRITTEN INTO THE THEME`));
        opened.add(box.closest(".pend-group")?.dataset.key ?? "");
        setTimeout(() => { held.delete(key); redraw(true); }, 1500);
      } else {
        note(key, refusedWords(res.status, res.v), "pend-note pend-bad");
        held.delete(key);
        redraw(true);
      }
    }, "pend-approve"));
  }
  return box;
}

function drawJudged(parts) {
  const d = el("details", "pend-judged");
  d.open = opened.has(parts.key);
  d.addEventListener("toggle", () => { if (d.open) opened.add(parts.key); else opened.delete(parts.key); });
  d.append(el("summary", null, parts.judged.head));
  for (const j of parts.judged.items) {
    const row = el("div", `pend-judged-row${j.landed ? " pend-landed" : ""}`);
    const img = picture(j.picture, j.label, "on-key");
    img.onerror = () => img.remove();
    const words = el("div", "pend-judged-words");
    words.append(el("span", "pend-label", j.label), el("p", "pend-said", j.said), el("p", `pend-mark ${j.landed ? "pend-ok" : ""}`.trim(), j.state));
    for (const w of j.notWritten) words.append(el("p", "pend-cut", w));
    row.append(img, words);
    d.append(row);
  }
  return d;
}

function drawGroup(g, theme) {
  const parts = groupParts(g, theme);
  const s = el("section", "pend-group panel");
  s.dataset.key = parts.key;
  const head = el("div", "pend-group-head");
  head.append(el("h3", "pend-head", parts.head));
  s.append(head);
  const body = el("div", "pend-body");
  const poses = el("div", "pend-poses");
  for (const p of parts.poses) poses.append(drawItem(p, "pose"));
  for (const e of parts.elements) poses.append(drawItem(e, "element"));
  for (const r of parts.refits) poses.append(drawRefit(r));
  body.append(poses);
  if (parts.context) {
    const c = el("aside", "pend-context");
    c.append(el("h4", null, parts.context.head));
    for (const p of parts.context.poses) {
      const a = el("a", "pend-context-pose");
      a.href = p.editor;
      a.title = `${p.cell} as the game draws it now; opens it in the pose workspace`;
      a.append(picture(p.picture, p.cell), el("span", null, p.cell));
      c.append(a);
    }
    body.append(c);
  }
  if (parts.poses.length || parts.elements.length || parts.refits.length) s.append(body);
  if (parts.judged) s.append(drawJudged(parts));
  return s;
}

/** The page: asks the route now and every `EVERY_MS` while it is seen, and
 *  draws the groups again only when the list changed, so a picture shown
 *  is not loaded again, and never while a press is held. */
export function start({ theme, game }) {
  const $ = (id) => document.getElementById(id);
  const root = $("pending");
  root.hidden = false;
  const see = $("pose-see");
  if (see) see.href = `?look=${encodeURIComponent(theme)}&pictures=${encodeURIComponent(theme)}`;
  $("pending-open")?.setAttribute("aria-current", "page");
  document.title = `${theme || "No theme"} pending`;
  $("title").textContent = `${game ?? ""} PENDING · ${(theme || "NO THEME").toUpperCase()}`;
  if (!theme) { $("pending-says").textContent = "Say which theme: add &look=THEME to the address."; return; }
  const how = $("pending-how");
  if (how) how.textContent = APPROVE_SAYS;
  pageTheme = theme;
  if (how && !document.querySelector(".pend-region-open")) how.after(regionOpener(theme));
  let last = "";
  const ask = async (force = false) => {
    let r, text;
    try {
      r = await fetch(`api/pending?look=${encodeURIComponent(theme)}`);
      text = await r.text();
    } catch (e) {
      $("pending-says").textContent = `The list couldn't be read: ${e.message ?? e}. It is asked again in a few seconds.`;
      return;
    }
    if (held.size || inFlight) return;
    if (text === last && !force) return;
    last = text;
    let v;
    try { v = JSON.parse(text); } catch (e) { v = { error: text }; }
    if (!r.ok || v.error) { $("pending-says").textContent = v.error ?? `api/pending: ${r.status}`; return; }
    $("pending-says").textContent = `${countWords(v)}. THE NEWEST ON TOP.`;
    const list = $("pending-groups");
    list.replaceChildren(...(v.groups ?? []).map((g) => drawGroup(g, theme)));
  };
  redraw = (force) => void ask(force);
  void ask();
  setInterval(() => { if (!document.hidden) void ask(); }, EVERY_MS);
}

/** PENDING in the header: on the screen page and the pose workspace a link
 *  to the pending page of the theme shown. */
export function wireLink(theme) {
  const a = document.getElementById("pending-open");
  if (!a) return;
  a.addEventListener("click", (ev) => {
    ev.preventDefault();
    location.href = pendingAddress(theme());
  });
}
