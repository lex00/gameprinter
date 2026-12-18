// The pose editor (docs/mechanic-page.md, "The pose editor"): for a theme
// whose figures gp theme generate --enhance makes from the game's own
// frames, POSES lists its poses (api/poses?look=THEME); one opened shows
// its original at 4x, the whole prompt its next call sends (editable), every
// candidate with its round, model, credits and outline score, and the
// picked one at the game's own size. GENERATE keeps the edited prompt as
// the pose's and makes it again alone through gp theme generate (the same
// ledger); APPROVE puts the picked candidate into the theme and locks it.
// REFERENCES SENT gives each reference its own REMOVE, and a prompt that
// names a reference the call doesn't send is said before GENERATE
// (pose-refs.js); the picked candidate is also shown cut into the figure's
// parts as the game draws them (pose-parts.js).
// An approved pose says whether the prompt shown made its picture
// (approvedWords); each sentence of the kept prompt is marked by how many
// poses share it (sharedMarks); the prompt box is prose at 16px, as tall as
// its text, with FULL HEIGHT, the references it names, its length and the
// models it is too long for (fitBox, fullBox, boxSays; GitHub issue 95).
// A pose whose prompt is composed from the theme's layers shows it as
// bands in place of the box, and PROMPTS lists the layers (pose-layers.js).
// A button that spends money says so with the count of calls it makes, one
// for each model ticked (paidCounts); REMOVE is the one way to take a
// reference off, and what adds one takes no press while it is sent; an
// approved pose's candidates take no click (GitHub issue 115, landing 2).
// The editor is a window of its own, the pose workspace (GitHub issue 115,
// landing 3): the mechanic page at ?page=poses&look=THEME, with &pose=CELL
// for one pose open and &prompts=1 for the PROMPTS list (pose-refs.js,
// poseAddress). Three panels, each scrolling on its own: the rail of the
// theme's poses by sprite with a status each and a filter; the centre with
// the original beside the picked candidate, the candidates in one strip
// and the bar that stays (the models, GENERATE, APPROVE, UNLOCK, the
// status line); the right with the prompt and the references. The screen
// page has a link here, POSES and PROMPTS, and SEE IN GAME goes back.
// Landing 4: the rail lists the poses with a record by character and every
// other sprite behind OTHER SPRITES (drawRail); the model ticked is the
// pose's own (tickDefault); a pose's head lines are one shut line each;
// the stage draws at a whole scale that fits the centre (stageK); pruned
// candidates stand behind one tile; an approved pose's bar leads with
// UNLOCK; and the whole prompt's box is behind one line (boxFold), as the
// bands are (pose-layers.js, fold).
// The routes are gp serve's (mechanic/server.rs, poses_route).

import { REMAKE_OPEN, references, tagsNamed, danglingWords, cutSentences, anchorParts, anchorAsk, approveWhy, withPicture, candidateWords, boxOnPreview, typedBox, ownControl, recipeOf, buttonClass, sentWhy, LEAVE, paidLabel, labelInto, poseAddress, poseRoute, poseStatus, actorTag, inFilter, stageFit, POSE_FILTERS, MODELS, defaultModel, railParts, railWords, otherHead, sharedPictures, prunedHead, keptParts, keptTitle, builtParts } from "./pose-refs.js";
import { compose, words as partsWords } from "./pose-parts.js";
import * as layers from "./pose-layers.js";
import * as remake from "./pose-remake.js";
import * as elements from "./pose-elements.js";
import * as hand from "./pose-hand.js";

const $ = (id) => document.getElementById(id);

/** The theme the editor is on: ?look=THEME, else the pictures shown. */
function theme() {
  const q = new URLSearchParams(location.search).get("look");
  if (q && q !== "game") return q;
  const p = $("pictures")?.value;
  return p && p !== "game" && p !== "original" ? p : "";
}

const api = (rest = "") => `api/poses${rest}?look=${encodeURIComponent(theme())}`;
/** Whether this is the pose workspace (the address says page=poses), or
 *  the screen page, which only links to it. */
const POSE_PAGE = poseRoute(location.search).page;
let open = null, picked = null, shown = null;
// The prompt box against the server's words for it: an edit the person
// hasn't sent yet (the box differs from the words last loaded for this
// pose) stays through every render, so a reference changed mid-edit
// doesn't throw the edit away.
let boxCell = null, boxServer = "";

function say(text) { $("pose-says").textContent = text; }

/** A pose's picture, for the lists (api/poses/CELL/thumb.png). */
function thumb(cell, h) {
  const img = new Image();
  // A new address each time, so a picture approved since shows (owner
  // 2026-11-29: the approved thumbnail did not update on R01).
  img.src = `${api(`/${encodeURIComponent(cell)}/thumb.png`)}&t=${Date.now()}`;
  img.alt = cell;
  img.loading = "lazy";
  // Its looks are classes of ui.css and screen.css: drawn pixel for pixel on
  // the key ground, at one of the three heights the lists use.
  img.className = `px on-key pose-thumb t${h}`;
  img.onerror = () => { img.classList.add("no-pic"); };
  return img;
}

function card(pic, text, onClick, data = {}, title = "") {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "tile";
  b.title = title;
  const t = document.createElement("span");
  t.textContent = text;
  b.append(pic, t);
  b.addEventListener("click", onClick);
  const li = document.createElement("li");
  Object.assign(li.dataset, data);
  li.append(b);
  return li;
}

let allPoses = [];
// What the list says of the run: its own model, and what its newest
// picture of each model cost (for the remake panel).
let runSays = { run_model: "", credits: {} };
// The rail: the theme's characters (the sprites with a pose that has a
// record in the run) and every other sprite, each with its poses
// (pose-refs.js, railParts); the cells of the approved poses made with
// older words; the group unfolded, by its key; whether OTHER SPRITES is
// open.
let rail = railParts([]), olderCells = new Set(), unfolded = null, otherOpen = false;
// The theme's actors by name, as api/poses gives them with the ladder's
// state of each (GitHub issue 169): a pose of an actor is on its head.
let actorsBy = new Map();
const groupKey = (label, other) => `${other ? "o" : "c"}:${label}`;

/** The theme's poses read again and the rail drawn from them: its sprites
 *  (its figures and objects by their label, the one most worked on first),
 *  each with its poses. False when there is none to show. */
async function list() {
  const ul = $("pose-list");
  const none = (text) => { allPoses = []; rail = railParts([]); ul.replaceChildren(); say(text); return false; };
  if (!theme()) return none("Pick a theme (THEMES, or ?look=THEME) to see its sprites.");
  const r = await fetch(api());
  const v = await r.json().catch(() => ({}));
  if (!r.ok) return none(v.error ?? `api/poses: ${r.status}`);
  allPoses = v.poses ?? [];
  actorsBy = new Map((v.actors ?? []).map((a) => [a.name, a]));
  runSays = { run_model: v.run_model ?? "", credits: v.credits ?? {} };
  if (!allPoses.length) return none(`${theme()} has no sprites yet: its run folder has no sheets (make a first round with gp theme generate --enhance).`);
  // A sprite is a label, split by character where the sheets name one
  // (a pose's words before its first colon, shared by two or more cells:
  // "first room's first guest, the old long-nosed man"), so each guest is
  // his own sprite (owner 2026-11-29: the cowboy's screen held other guests'
  // poses).
  const nameOf = (p) => { const w = String(p.pose ?? ""); const i = w.indexOf(":"); return i > 0 && i < 90 ? w.slice(0, i) : ""; };
  const named = new Map();
  for (const p of allPoses) { const n = nameOf(p); if (n) named.set(n, (named.get(n) ?? 0) + 1); }
  // A pose of an actor is on its actor's head (GitHub issue 169).
  const keyOf = (p) => { if (p.actor) return p.actor; const n = nameOf(p); return n && named.get(n) > 1 ? n : (p.label || p.slot || "other"); };
  for (const p of allPoses) p.group = keyOf(p);
  rail = railParts(allPoses);
  // The approved poses made with older words than their layers hold now
  // (the PROMPTS list's own answer; a theme with no layers has none).
  olderCells = new Set(await layers.olderCells().catch(() => []));
  drawRail();
  // The home's run folder was made from the theme's source by this call:
  // the server's words, once.
  if (v.seeded) say(v.seeded);
  return true;
}

/** The rail: ALL SPRITES; each character's head with its poses that have
 *  a record under it; then one shut head, OTHER SPRITES, and behind it
 *  every other sprite's head with its poses. Each pose is a picture with
 *  its cell and its status (pose-refs.js, poseStatus). Which of them show
 *  is markRail's. */
function drawRail() {
  const ul = $("pose-list");
  ul.replaceChildren();
  const all = card(document.createTextNode("<"), "ALL SPRITES", () => void visit(null), {}, "Back to the list of the theme's sprites, with no pose open: nothing changes");
  all.className = "rail-all";
  ul.append(all);
  const group = (label, ps, other) => {
    const key = groupKey(label, other);
    const done = ps.filter((p) => p.approved).length;
    const head = document.createElement("li");
    head.className = "rail-group";
    head.dataset.group = label;
    head.dataset.key = key;
    head.dataset.other = other ? "1" : "";
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn s quiet rail-head";
    b.textContent = `${label} · ${ps.length}${done ? ` · ${done} approved` : ""}`;
    b.title = `${label}: ${ps.length === 1 ? "1 pose" : `${ps.length} poses`} with ${other ? "no" : "a"} record in the run${done ? `, ${done} approved` : ""}. Shows them here; nothing changes`;
    // An actor's head says its state, the ladder's, and its press puts
    // the actor in the address (the open pose stays as it is).
    const tag = actorTag(actorsBy.get(label)?.state);
    if (tag) {
      const t = document.createElement("span");
      t.className = `tag ${tag.tone}`.trim();
      t.textContent = tag.word;
      b.append(" ", t);
      b.title += `. Actor ${label}: ${tag.word.toLowerCase()}`;
    }
    b.addEventListener("click", () => { unfolded = key; markRail(); if (actorsBy.has(label)) history.replaceState(null, "", poseAddress(theme(), open, false, { actor: label })); });
    head.append(b);
    ul.append(head);
    // A character's poses can be made again together (pose-remake.js).
    if (!other) {
      const li = document.createElement("li");
      li.className = "rail-remake";
      li.dataset.key = key;
      const r = document.createElement("button");
      r.type = "button";
      r.className = "btn s quiet";
      r.textContent = REMAKE_OPEN;
      r.title = `Opens the remake panel for ${label}'s ${ps.length === 1 ? "pose" : `${ps.length} poses`}: which to make again, the model and how many each. Nothing is sent until its paid button is pressed`;
      r.addEventListener("click", () => void visit(null, false, { remake: "new", of: label }));
      li.append(r);
      ul.append(li);
    }
    for (const p of ps) {
      const s = poseStatus(p, olderCells);
      const li = card(thumb(p.cell, 48), p.cell, () => void visit(p.cell), { cell: p.cell, of: label, key, other: other ? "1" : "", status: s.key },
        `Open ${p.cell} (${s.word.toLowerCase()}${p.candidates ? `, ${p.candidates} tried` : ""}): its original, its prompt, its candidates and its result. Opening changes nothing.${keptTitle(p)}`);
      li.className = "rail-pose";
      li.dataset.find = `${p.cell} ${label} ${p.label ?? ""} ${p.pose ?? ""} ${s.word}`.toLowerCase();
      const tag = document.createElement("span");
      tag.className = `tag ${s.tone}`.trim();
      tag.textContent = s.word;
      li.querySelector("button").append(tag);
      ul.append(li);
    }
  };
  for (const [label, ps] of rail.characters) group(label, ps, false);
  if (rail.others.length) {
    const li = document.createElement("li");
    li.className = "rail-other";
    const b = document.createElement("button");
    b.type = "button";
    b.id = "pose-other";
    b.className = "btn s quiet rail-head";
    b.addEventListener("click", () => { otherOpen = !otherOpen; markRail(); });
    li.append(b);
    ul.append(li);
    for (const [label, ps] of rail.others) group(label, ps, true);
  }
  // Room pieces and other pictures, under OTHER SPRITES (pose-elements.js).
  elements.rail(ul);
  markRail();
}

/** Which of the rail shows: the poses the filter lets through, of every
 *  sprite while no pose is open or a filter is set, else of the sprite
 *  unfolded (the open pose's, or the one whose head was pressed); the
 *  other sprites only while OTHER SPRITES is open; the open pose marked. */
function markRail() {
  const ul = $("pose-list"), filter = $("pose-filter").value;
  const everySprite = !open || filter !== "all";
  const counts = new Map();
  let n = 0, rest = 0;
  for (const li of ul.querySelectorAll("li.rail-pose")) {
    const other = li.dataset.other === "1";
    const passes = inFilter({ key: li.dataset.status, record: !other }, filter);
    if (passes) { n += 1; if (other) rest += 1; counts.set(li.dataset.key, (counts.get(li.dataset.key) ?? 0) + 1); }
    li.hidden = !passes || (other && !otherOpen) || !(everySprite || li.dataset.key === unfolded);
    li.querySelector("button").classList.toggle("on", li.dataset.cell === open);
  }
  for (const li of ul.querySelectorAll("li.rail-group")) {
    li.hidden = !counts.get(li.dataset.key) || (li.dataset.other === "1" && !otherOpen);
    li.querySelector("button").setAttribute("aria-expanded", String(everySprite || li.dataset.key === unfolded));
  }
  // REMAKE... stands under its character's head while the character's
  // poses show.
  for (const li of ul.querySelectorAll("li.rail-remake")) li.hidden = !counts.get(li.dataset.key) || !(everySprite || li.dataset.key === unfolded);
  const o = $("pose-other");
  if (o) {
    o.parentElement.hidden = !rest;
    o.textContent = otherHead(rest);
    o.setAttribute("aria-expanded", String(otherOpen));
    o.title = `${rest} ${rest === 1 ? "pose" : "poses"} of the game's sprites with no record in this theme's run${filter === "all" ? "" : ", of those the filter shows"}. ${otherOpen ? "Shuts" : "Opens"} them here; nothing changes`;
  }
  searchRail();
  const word = POSE_FILTERS.find(([k]) => k === filter)?.[1] ?? "";
  if (allPoses.length) say(`${railWords(theme(), rail.counts)}${filter === "all" ? "" : `; ${n} ${word}`}`);
}

/** The search box over the rail: with words typed, the rail shows every
 *  pose and picture whose cell, sprite, pose words or name holds each of
 *  them, whatever is folded, and nothing else. Empty, the rail is as it
 *  was. */
function searchRail() {
  const words = ($("pose-search")?.value ?? "").toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return;
  let n = 0;
  for (const li of $("pose-list").children) {
    const item = li.classList.contains("rail-pose") || li.classList.contains("rail-element");
    const hay = item ? (li.dataset.find ?? `${li.textContent} ${li.querySelector("button")?.title ?? ""}`.toLowerCase()) : "";
    const hit = item && words.every((w) => hay.includes(w));
    li.hidden = !hit && !li.classList.contains("rail-all");
    if (hit) n += 1;
  }
  $("pose-search-says").textContent = `${n} found`;
}

/** The models GENERATE can send a pose to; each ticked makes its own
 *  candidate, side by side. The one ticked when a pose opens is the pose's
 *  own (tickDefault). */
function modelBoxes() {
  let box = $("pose-models");
  if (box) return box;
  box = document.createElement("span");
  box.id = "pose-models";
  for (const m of MODELS) {
    const l = document.createElement("label");
    const c = document.createElement("input");
    c.type = "checkbox";
    c.value = m;
    l.dataset.model = m;
    const why = document.createElement("span");
    why.className = "why";
    l.append(c, ` ${m}`, why);
    c.addEventListener("change", () => boxSays());
    box.append(l);
  }
  $("pose-generate").before(box);
  return box;
}
const ticked = () => [...modelBoxes().querySelectorAll("input:checked")].map((c) => c.value);

// The pose whose own model the bar last ticked: the ticks are set when a
// pose opens and are the person's from then on.
let tickedFor = null;

/** Ticks the pose's own model, alone, when the pose opens (pose-refs.js,
 *  defaultModel): its approved recipe's, else its picked or last
 *  candidate's, else the run's. One over its prompt limit is unticked and
 *  disabled by boxSays, as ever. */
function tickDefault(v) {
  if (tickedFor === v.cell) return;
  tickedFor = v.cell;
  const m = defaultModel(v);
  for (const c of modelBoxes().querySelectorAll("input")) c.checked = c.value === m;
}

/** Every button that spends money says how many paid calls it makes now:
 *  one for each model ticked (`data-paid` holds what the button does). The
 *  line that stands for the models on a locked pose names them. */
function paidCounts() {
  const models = ticked();
  for (const b of document.querySelectorAll("button[data-paid]")) labelInto(b, paidLabel(b.dataset.paid, models.length));
  const fold = $("pose-models-fold");
  if (fold) fold.textContent = `MODELS: ${models.join(", ") || "none ticked"}`;
}

/** How many page pixels a game pixel of the pose takes in the stage: a
 *  whole number, the largest at which its pictures (the original, the
 *  picked one, and the one as the game draws it for a pose of several
 *  parts) stand side by side inside the stage's width and height
 *  (pose-refs.js, stageFit). */
function stageK(v) {
  const stage = $("pose-stage");
  const [w, h] = Array.isArray(v.size) ? v.size : [32, 32];
  const n = 1 + (v.original ? 1 : 0) + ((v.parts ?? []).length > 1 ? 1 : 0);
  const css = getComputedStyle(stage);
  return stageFit(w, h, n, stage.clientWidth, parseFloat(css.getPropertyValue("--stage-h")), parseFloat(css.columnGap) || 12);
}

/** Whether the picked tile shows the model's raw output in place of the
 *  picture gp snapped to the theme's palette and grid (GitHub issue 181). */
let showRaw = false;

/** The toggle on the picked tile's caption, for a candidate gp snapped: RAW
 *  shows the model's own output, SNAPPED what gp kept. One button on the
 *  caption's line, so the stage keeps its size. */
function rawToggle(v, sha) {
  const cap = $("pose-result").querySelector("figcaption");
  cap?.querySelector("#pose-raw")?.remove();
  const c = (v.candidates ?? []).find((x) => x.sha256 === sha);
  const raw = c?.settings?.raw;
  if (!cap || !raw) return null;
  const b = document.createElement("button");
  b.id = "pose-raw";
  b.type = "button";
  b.textContent = showRaw ? "RAW (SHOW SNAPPED)" : "SNAPPED (SHOW RAW)";
  b.title = c.settings.snap ?? "";
  b.onclick = () => {
    showRaw = !showRaw;
    drawResult(v);
  };
  cap.append(" ", b);
  return showRaw ? raw : null;
}

/** The picked candidate drawn at the game's size, standing on the bottom. */
function drawResult(v) {
  const box = $("pose-result");
  const [w, h] = Array.isArray(v.size) ? v.size : [32, 32];
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  c.dataset.size = `${w}x${h}`;
  // Its size on the page is the pose's own, 4 to a game pixel or the
  // largest whole number the stage takes: a number, not a look, so it is
  // set here, and the original's beside it to the same.
  const S = stageK(v);
  c.className = "px";
  c.style.width = `${w * S}px`;
  c.style.height = `${h * S}px`;
  $("pose-stage").dataset.scale = S;
  const o = $("pose-original").querySelector("img");
  o.style.width = `${w * S}px`;
  o.style.height = `${h * S}px`;
  for (const old of box.querySelectorAll("canvas, #pose-parts-says")) old.remove();
  box.append(c);
  // A pose nobody has picked for yet has "" as its picked: its newest
  // candidate is drawn (with ?? the empty word won, and the figure stayed
  // blank until the pose was approved).
  const sha = picked || v.picked || withPicture(v).at(-1)?.sha256;
  if (!sha) return;
  const raw = rawToggle(v, sha);
  const img = new Image();
  img.onload = () => {
    const g = c.getContext("2d");
    const k = Math.min(w / img.naturalWidth, h / img.naturalHeight);
    const dw = img.naturalWidth * k, dh = img.naturalHeight * k;
    g.imageSmoothingEnabled = true;
    g.drawImage(img, (w - dw) / 2, h - dh, dw, dh);
    drawParts(v, img, box);
  };
  img.src = raw
    ? api(`/${encodeURIComponent(v.cell)}/raw/${raw}.png`)
    : api(`/${encodeURIComponent(v.cell)}/${sha}.png`);
}

/** The picked candidate beside itself as the game will draw it: cut into
 *  the figure's parts, a part that is another's picture flipped drawn from
 *  that part mirrored (pose-parts.js), with words when the picture's own
 *  pixels there differ. Placed as the picture above is, 4 picture pixels to
 *  a game pixel; nothing for a pose of one part. */
function drawParts(v, img, box) {
  const parts = Array.isArray(v.parts) ? v.parts : [];
  if (parts.length < 2) return;
  const [w, h] = Array.isArray(v.size) ? v.size : [32, 32];
  const K = 4;
  const c = document.createElement("canvas");
  c.id = "pose-as-drawn";
  c.width = w * K;
  c.height = h * K;
  const S = stageK(v);
  c.className = "px";
  c.style.width = `${w * S}px`;
  c.style.height = `${h * S}px`;
  const g = c.getContext("2d", { willReadFrequently: true });
  const k = Math.min(c.width / img.naturalWidth, c.height / img.naturalHeight);
  const dw = img.naturalWidth * k, dh = img.naturalHeight * k;
  g.drawImage(img, (c.width - dw) / 2, c.height - dh, dw, dh);
  // Its words are one line, opened by a click, unless they say a part
  // doesn't match.
  const says = document.createElement("div");
  says.id = "pose-parts-says";
  says.className = "pose-line one-line";
  says.addEventListener("click", () => says.classList.toggle("one-line"));
  try {
    const data = g.getImageData(0, 0, c.width, c.height);
    const r = compose(data.data, c.width, c.height, parts, (v.part_size ?? [32])[0], K);
    data.data.set(r.pixels);
    g.putImageData(data, 0, 0);
    says.textContent = partsWords(parts, r.derived);
    says.title = `${says.textContent} (click to show or shut the whole line)`;
    says.dataset.mismatch = r.derived.some((d) => d.mismatch) ? "1" : "";
    if (says.dataset.mismatch) says.className = "ask line strong";
  } catch (e) {
    says.textContent = `AS THE GAME DRAWS IT: could not be drawn here (${e.message ?? e})`;
  }
  box.append(c, says);
}

/** The whole prompt the box stands for: a character's pose's box holds its
 *  pose line alone, after the character's shared words. */
function wholePrompt() {
  if (shown?.layered) return layers.composedNow(shown);
  const box = $("pose-prompt").value;
  return shown?.character_record ? `${shown.shared ?? ""}\n${box}` : box;
}

/** Says, before GENERATE, a reference the prompt names and the call
 *  doesn't send. It stops nothing. */
function flagDangling() {
  let d = $("pose-dangling");
  if (!d) {
    d = document.createElement("div");
    d.id = "pose-dangling";
    d.setAttribute("aria-live", "polite");
    d.className = "ask line strong";
    $("pose-refs").before(d);
  }
  const text = shown?.refs ? danglingWords(wholePrompt(), shown.refs) : "";
  d.textContent = text;
  d.hidden = !text;
}

/** One change to the pose's references, sent alone (the server leaves
 *  every other as kept), the pose shown again from the reply. `gone` is
 *  the tags it takes off: where the prompt still names one, the person is
 *  asked first whether its sentence goes too. */
async function changeRefs(body, gone = []) {
  $("pose-ref-ask")?.remove();
  const named = gone.filter((t) => tagsNamed(wholePrompt()).includes(t));
  if (named.length && !("sentence" in body)) {
    const ask = document.createElement("div");
    ask.id = "pose-ref-ask";
    ask.className = "ask";
    const names = named.map((t) => `@${t}`).join(", ");
    ask.append(`The prompt names ${names}. `);
    const button = (text, title, then, kind = "") => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = text;
      b.title = title;
      b.className = buttonClass(text, kind);
      b.addEventListener("click", then);
      ask.append(b);
      return b;
    };
    button("REMOVE IT AND ITS SENTENCE", `Stops sending ${names} and takes each sentence that names it out of this pose's prompt`, () => void changeRefs({ ...body, sentence: true }, gone)).dataset.sentence = "1";
    button("REMOVE IT, KEEP THE SENTENCE", `Stops sending ${names} and leaves the prompt as it is: it then names a reference the call doesn't send`, () => void changeRefs({ ...body, sentence: false }, gone));
    button(LEAVE, `${names} stays sent and the prompt stays as it is: nothing is sent`, () => { ask.remove(); if (shown) render(shown); }, "quiet");
    $("pose-refs").after(ask);
    return;
  }
  const { sentence, ...change } = body;
  const r = await post("refs", sentence ? { ...change, sentence: true } : change);
  if (!r) return;
  const p = $("pose-prompt");
  // An edited box keeps its edit and loses only the sentences taken out.
  if (r.removed_sentences?.length && p.value !== boxServer) p.value = cutSentences(p.value, r.removed_sentences);
  render(r);
  if (r.sentence_kept) $("pose-making").textContent = `the reference is off; its sentence stays: ${r.sentence_kept}`;
  else if (r.removed_sentences?.length) $("pose-making").textContent = `taken out of the prompt: ${r.removed_sentences.join(" ")}`;
}

function render(v) {
  shown = v;
  $("pose-panel").hidden = false;
  document.body.classList.add("pose-open");
  $("pose-cell").textContent = `${v.cell}${v.approved ? ": APPROVED, locked" : ""}`;
  // A game picture several poses share is one pose's: the first in the
  // sheet, the only pose whose APPROVE draws it; APPROVE of another leaves
  // it (row shared-picture-has-one-pose).
  // Each head line of a pose is one line, shut, that a click opens
  // (landing 4): on a look anchor the lines pushed the candidates under
  // the bar. A line the person opened stays open while the pose is shown.
  const headLine = (id, line, body) => {
    const was = $(id);
    const wasOpen = !!was?.open && was.dataset.cell === v.cell;
    was?.remove();
    if (!line) return;
    const d = document.createElement("details");
    d.id = id;
    d.dataset.cell = v.cell;
    d.className = "pose-line pose-head-line";
    d.open = wasOpen;
    const sum = document.createElement("summary");
    sum.textContent = line;
    sum.title = "Click to show the rest of this line, and again to shut it. Nothing changes";
    const rest = document.createElement("div");
    rest.className = "rest";
    rest.textContent = body;
    d.append(sum, rest);
    $("pose-cell").after(d);
  };
  // What is built from the pose: the theme's pictures of it and the
  // element records that take it, with the ones that wait for a rebuild
  // (GitHub issue 129). The words are the server's.
  // While the pose is being made the reply has no `built` (the server
  // leaves the read out of a reply asked for once a second): the lines
  // the pose's last whole reply gave stay.
  if (v.built !== undefined) lastBuilt = { cell: v.cell, built: v.built };
  const built = builtParts(lastBuilt.cell === v.cell ? lastBuilt : v);
  headLine("pose-built", built?.line, built?.rest);
  if ($("pose-built")) $("pose-built").dataset.waiting = String(built?.waiting ?? 0);
  const sharedLine = sharedPictures(v);
  headLine("pose-shared-pictures", sharedLine?.line, sharedLine?.lines.join("\n"));
  // A look anchor says so, with the poses that take their look from it
  // (GitHub issue 106).
  if ($("pose-anchor-ask")?.dataset.cell !== v.cell) $("pose-anchor-ask")?.remove();
  const anchor = anchorParts(v);
  headLine("pose-anchor", anchor?.line, anchor?.rest);
  // The decision that the approved picture stays (gp theme pose keep):
  // who, the day, and whether it still stands; opened, the why, what it
  // was decided against and what moved (GitHub issue 129). Drawn last of
  // the head lines, so it stands first under the pose's name.
  const kept = keptParts(v);
  headLine("pose-kept", kept?.line, kept?.rest.join("\n"));
  if ($("pose-kept")) $("pose-kept").dataset.stands = kept.stands ? "1" : "";
  // An approved pose's recipe: one line that opens all that made its
  // picture, read-only (GitHub issue 114).
  const recipe = recipeOf(v);
  if ($("pose-recipe")?.dataset.of !== `${v.cell} ${recipe?.text ?? ""}`) $("pose-recipe")?.remove();
  if (recipe && !$("pose-recipe")) {
    const d = document.createElement("details");
    d.id = "pose-recipe";
    d.dataset.of = `${v.cell} ${recipe.text}`;
    d.className = "pose-line pose-head-line";
    const sum = document.createElement("summary");
    sum.textContent = recipe.line;
    const pre = document.createElement("pre");
    pre.textContent = recipe.text;
    d.append(sum, pre);
    $("pose-cell").after(d);
  }
  const o = $("pose-original").querySelector("img");
  if (v.original) {
    o.src = `${api(`/${encodeURIComponent(v.cell)}/original.png`)}&t=${Date.now()}`;
    o.hidden = false;
  } else o.hidden = true;
  // Why there is no original, in words (GitHub issue 140).
  const origBox = $("pose-original");
  const origWhy = origBox.querySelector(".pose-original-why") ?? origBox.appendChild(Object.assign(document.createElement("p"), { className: "pose-original-why" }));
  origWhy.textContent = v.original ? "" : (v.original_why ?? "");
  origWhy.hidden = !!v.original || !v.original_why;
  drawFigureBox(v);
  const p = $("pose-prompt");
  // A character's pose (character-description-in-every-pose): its shared
  // words are its character's, shown here and not edited per pose; the box
  // holds its own pose line alone, and the description is changed once for
  // every pose of the character.
  const ch = v.character_record;
  sharedBox(v);
  castBox(v);
  const serverWords = (ch ? v.pose_line : v.prompt) ?? "";
  const edited = boxCell === v.cell && p.value !== boxServer && !v.approved;
  if (!edited) p.value = serverWords;
  if (boxCell !== v.cell) fitted = null;
  boxCell = v.cell;
  boxServer = serverWords;
  // Where the prompt came from: its character's approved prompt, the pose
  // sentence its own (GitHub issue 91).
  $("pose-copied")?.remove();
  const from = v.copied_from || v.starts_from;
  if (from) {
    const s = document.createElement("div");
    s.id = "pose-copied";
    s.className = "pose-line";
    s.textContent = v.copied_from
      ? `THIS PROMPT IS ${from}'S APPROVED PROMPT WITH ITS OWN POSE SENTENCE${v.copied_behind ? `; ${from}'s prompt has changed since it was copied` : ""}`
      : `STARTED FROM ${from}'S APPROVED PROMPT: change the pose sentence, or any word you like`;
    $("pose-box").before(s);
  }
  // A pose composed from the theme's layers shows its bands in place of
  // the whole-prompt box (pose-layers.js); any other pose is as it was.
  const layered = layers.renderPose(v);
  $("pose-box").querySelector("label").hidden = layered;
  $("pose-full").hidden = layered;
  if (layered) {
    $("pose-approved-words")?.remove();
    if ($("pose-marks")) $("pose-marks").hidden = true;
  } else {
    approvedWords(v);
    sharedMarks(v);
  }
  p.closest("label").firstChild.textContent = ch
    ? `THIS POSE'S OWN LINE (the rest is ${ch.name}'s, the same in every pose)`
    : "THE WHOLE PROMPT THIS POSE'S NEXT CALL SENDS";
  // A locked pose's prompt stays selectable and copyable, only not
  // editable (owner 2026-11-29: copy a prompt from a locked one).
  p.disabled = false;
  p.readOnly = !!v.approved;
  if (!$("pose-copy")) {
    const b = document.createElement("button");
    b.type = "button";
    b.id = "pose-copy";
    b.className = "btn";
    b.textContent = "COPY PROMPT";
    b.title = "Copy this pose's whole prompt, to paste into another pose";
    b.addEventListener("click", async () => {
      const t = shown?.layered ? wholePrompt() : $("pose-prompt").value;
      try { await navigator.clipboard.writeText(t); }
      catch { if (!shown?.layered) { $("pose-prompt").select(); document.execCommand("copy"); } }
      $("pose-making").textContent = "prompt copied";
    });
    $("pose-generate").before(b);
  }
  // The pictures the call sends, each by its tag, as the prompt names
  // them, and each with its own REMOVE (pose-refs.js): one change sent
  // alone, so no control sends a value read earlier for another reference.
  const refs = $("pose-refs");
  refs.replaceChildren(`REFERENCES SENT: `);
  for (const ref of references(v)) {
    const t = ref.tag;
    const f = document.createElement("figure");
    f.dataset.ref = t;
    f.className = "pose-ref";
    const i = new Image();
    i.src = `${api(`/${encodeURIComponent(v.cell)}/ref/${encodeURIComponent(t)}`)}&t=${Date.now()}`;
    i.alt = `@${t}`;
    i.className = "px";
    const c = document.createElement("figcaption");
    c.textContent = `@${t}: ${ref.what}`;
    f.append(i, c);
    if (ref.remove) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `${buttonClass(ref.remove.label, "quiet")} pose-ref-remove`;
      b.dataset.body = JSON.stringify(ref.remove.body);
      b.textContent = ref.remove.label;
      b.disabled = !!v.approved;
      b.title = v.approved ? "UNLOCK the pose to change its references" : `Stop sending @${t} with this pose's calls`;
      b.addEventListener("click", () => void changeRefs(ref.remove.body, ref.remove.tags));
      f.append(b);
    }
    refs.append(f);
  }
  flagDangling();
  // Other original poses of the same sprite, sent as references too
  // (@pose_R01): click one to add it, click an added one to take it off.
  const chosen = new Set(v.pose_refs ?? []);
  const mine = allPoses.find((x) => x.cell === v.cell);
  const same = allPoses.filter((x) => x.cell !== v.cell && mine && x.group === mine.group);
  // This pose's own references: each pose keeps its own (owner
  // 2026-11-29: the references sent should be individualized per pose).
  $("pose-ref-opts")?.remove();
  const opts = document.createElement("div");
  opts.id = "pose-ref-opts";
  // A box adds its reference. While the reference is sent the box is
  // ticked and takes no press: REMOVE under its picture is the one way to
  // take it off.
  const box = (label, on, key, tags) => {
    const l = document.createElement("label");
    l.className = "opt";
    const c = document.createElement("input");
    c.type = "checkbox";
    c.checked = !!on;
    c.disabled = !!v.approved || !!on;
    l.title = v.approved ? "UNLOCK the pose to change its references" : on ? sentWhy(tags[0]) : `Send ${tags.map((t) => `@${t}`).join(", ")} with this pose's calls: kept at once, no call is made`;
    c.addEventListener("change", () => { if (c.checked) void changeRefs({ [key]: true }); });
    l.append(c, ` ${label}`);
    opts.append(l);
  };
  opts.append("THIS POSE SENDS: @orig always; ");
  box("@outline (its silhouette)", v.outline_on, "outline", ["outline"]);
  if ((v.run_tags ?? []).length) box(`the run's pictures (${v.run_tags.map((t) => "@" + t).join(", ")})`, v.run_refs_on, "run_refs", v.run_tags);
  // A look anchor's own picked picture as @own (GitHub issue 110).
  const mineOwn = ownControl(v);
  if (mineOwn) {
    const l = document.createElement("label");
    l.className = "opt";
    l.title = mineOwn.why;
    const c = document.createElement("input");
    c.type = "checkbox";
    c.id = "pose-own-on";
    c.checked = mineOwn.on;
    c.disabled = mineOwn.disabled;
    c.addEventListener("change", () => { if (c.checked) void changeRefs(mineOwn.body(true)); });
    l.append(c, ` ${mineOwn.label}${mineOwn.why && !v.approved ? ` (${mineOwn.why})` : ""}`);
    opts.append(l);
  }
  refs.after(opts);
  // MATCH THE LOOK OF: another pose's picked result sent as @look. The
  // list chooses one, and what is chosen is kept as it is chosen, which
  // its edge and the words beside it say (ui.css, select.sends); REMOVE
  // on @look above is the one way to take it off, so the list of a pose
  // that sends a look has no empty line.
  const saves = () => {
    const t = document.createElement("span");
    t.className = "tag work sends-says";
    t.textContent = "SAVES WHEN CHOSEN";
    return t;
  };
  const lookable = allPoses.filter((x) => x.cell !== v.cell && mine && x.group === mine.group && (x.candidates ?? 0) > 0);
  if (lookable.length || v.look) {
    const l = document.createElement("label");
    l.className = "opt-pick";
    const sel = document.createElement("select");
    sel.id = "pose-look";
    sel.className = "field sends";
    sel.disabled = !!v.approved;
    sel.title = v.approved ? "UNLOCK the pose to change its references" : "The pose whose picked result this pose's calls send as @look. It is kept as soon as it is chosen; no call is made";
    if (!v.look) sel.append(new Option("no look sent", ""));
    for (const x of lookable) sel.append(new Option(`${x.cell}${x.approved ? " (approved)" : ""}`, x.cell));
    if (v.look && !lookable.some((x) => x.cell === v.look)) sel.append(new Option(v.look, v.look));
    sel.value = v.look ?? "";
    sel.addEventListener("change", () => { if (sel.value) void changeRefs({ look: sel.value }); });
    l.append("MATCH THE LOOK OF (its picked result goes as @look): ", sel, " ", saves());
    opts.append(l);
  }
  // THE FACE: a picture in the run's refs folder sent as @face.
  if ((v.ref_files ?? []).length || v.face) {
    const l = document.createElement("label");
    l.className = "opt-pick";
    const sel = document.createElement("select");
    sel.id = "pose-face";
    sel.className = "field sends";
    sel.disabled = !!v.approved;
    sel.title = v.approved ? "UNLOCK the pose to change its references" : "The picture of the run's refs folder this pose's calls send as @face. It is kept as soon as it is chosen; no call is made";
    if (!v.face) sel.append(new Option("no face sent", ""));
    for (const n of v.ref_files ?? []) sel.append(new Option(n, n));
    if (v.face && !(v.ref_files ?? []).includes(v.face)) sel.append(new Option(v.face, v.face));
    sel.value = v.face ?? "";
    sel.addEventListener("change", () => { if (sel.value) void changeRefs({ face: sel.value }); });
    l.append("THE FACE (a picture in the run's refs folder, sent as @face): ", sel, " ", saves());
    opts.append(l);
  }
  $("pose-more-refs")?.remove();
  if (same.length) {
    const row = document.createElement("div");
    row.id = "pose-more-refs";
    const h = document.createElement("div");
    h.textContent = "ADD ANOTHER ORIGINAL POSE AS A REFERENCE: click one to send it too (as @pose_CELL; say in the prompt what it is for). REMOVE under its picture above stops it";
    h.className = "head";
    row.append(h);
    for (const x of same) {
      const b = document.createElement("button");
      b.type = "button";
      b.title = v.approved ? "UNLOCK the pose to change its references" : chosen.has(x.cell) ? sentWhy(`pose_${x.cell}`) : `Send ${x.cell}'s original as @pose_${x.cell} with this pose's calls: kept at once, no call is made`;
      b.className = `tile small${chosen.has(x.cell) ? " on" : ""}`;
      const i = new Image();
      i.src = api(`/${encodeURIComponent(x.cell)}/orig.png`);
      i.className = "px";
      b.append(i, x.cell);
      // One pose added, by name: never the whole list as this page read
      // it earlier. One that is sent takes no press.
      b.disabled = !!v.approved || chosen.has(x.cell);
      b.addEventListener("click", () => void changeRefs({ add_pose: x.cell }));
      row.append(b);
    }
    opts.after(row);
  }
  modelBoxes();
  tickDefault(v);
  boxFold(v);
  fitBox();
  boxSays();
  const ol = $("pose-candidates");
  ol.replaceChildren();
  // The candidates `gp theme pose prune` took have no picture: they stand
  // behind one tile, N PRUNED, which opens their lines under the strip
  // (landing 4; GitHub issue 113 listed each as an empty tile).
  const prunedOnes = (v.candidates ?? []).filter((c) => c.pruned);
  const wasShown = $("pose-pruned")?.dataset.cell === v.cell && !$("pose-pruned").hidden;
  $("pose-pruned")?.remove();
  const prunedList = document.createElement("ol");
  prunedList.id = "pose-pruned";
  prunedList.dataset.cell = v.cell;
  prunedList.hidden = !wasShown || !prunedOnes.length;
  for (const c of prunedOnes) {
    const li = document.createElement("li");
    li.dataset.sha = c.sha256;
    li.dataset.round = c.round;
    li.dataset.pruned = "1";
    li.textContent = candidateWords(c);
    li.title = "Its picture was pruned as older than the approved one. Its prompt is still in the pose's candidates.";
    prunedList.append(li);
  }
  ol.after(prunedList);
  // The original first, at the same height as every candidate and in the
  // same frame: gp pads the piece it sends, centred, to the output's shape,
  // so a result's figure stands where the original stands in that frame
  // (owner 2026-11-29: side by side, not lined up).
  if (v.original) {
    const li = document.createElement("li");
    const frame = document.createElement("div");
    frame.className = "cand-frame on-key";
    const img = new Image();
    img.src = api(`/${encodeURIComponent(v.cell)}/original.png`);
    img.className = "px";
    frame.append(img);
    const t = document.createElement("span");
    t.textContent = "THE ORIGINAL";
    li.append(frame, t);
    ol.append(li);
    // The frame takes the shape of the newest result's picture.
    const last = withPicture(v).at(-1);
    if (last) {
      const probe = new Image();
      probe.onload = () => { frame.style.aspectRatio = `${probe.naturalWidth}/${probe.naturalHeight}`; };
      probe.src = api(`/${encodeURIComponent(v.cell)}/${last.sha256}.png`);
    }
  }
  if (prunedOnes.length) {
    const li = document.createElement("li");
    li.className = "cand-pruned";
    const b = document.createElement("button");
    b.type = "button";
    b.id = "pose-pruned-open";
    b.className = "tile";
    b.textContent = prunedHead(prunedOnes.length);
    b.setAttribute("aria-expanded", String(!prunedList.hidden));
    b.title = `${prunedOnes.length === 1 ? "1 older candidate's picture was" : `${prunedOnes.length} older candidates' pictures were`} pruned; the words are kept. Shows ${prunedOnes.length === 1 ? "its line" : "their lines"} (round, model, credits) under the strip, and shuts them again. Nothing changes`;
    b.addEventListener("click", () => { prunedList.hidden = !prunedList.hidden; b.setAttribute("aria-expanded", String(!prunedList.hidden)); });
    li.append(b);
    ol.append(li);
  }
  for (const c of withPicture(v)) {
    const li = document.createElement("li");
    li.dataset.sha = c.sha256;
    li.dataset.round = c.round;
    li.dataset.model = c.model;
    li.dataset.credits = c.credits;
    li.dataset.outline = c.outline ?? "";
    const t = document.createElement("span");
    t.textContent = candidateWords(c);
    // The picked one has ui.css's pick outline (.tile.on). An approved
    // pose is locked: its candidates take no click and no key, so the
    // outline stays on the approved one until UNLOCK.
    li.className = `cand tile${v.approved ? " locked" : ""}${c.sha256 === (picked ?? v.picked) ? " on" : ""}`;
    const img = new Image();
    img.src = api(`/${encodeURIComponent(v.cell)}/${c.sha256}.png`);
    img.alt = `round ${c.round}`;
    li.append(img, t);
    if (v.approved) li.title = "This pose is approved and locked: UNLOCK it to pick another candidate";
    else {
      li.tabIndex = 0;
      li.title = "Pick this candidate: APPROVE then takes it. Picking changes nothing yet";
      li.addEventListener("click", () => { picked = c.sha256; render(shown); });
    }
    ol.append(li);
  }
  drawResult(v);
  // REMAKE... is for a pose the run has a record of.
  $("pose-remake-open").hidden = !allPoses.some((p) => p.cell === v.cell && p.record);
  const m = v.making;
  $("pose-making").textContent = m?.state === "making" ? "MAKING..." : m?.state === "failed" ? `the last GENERATE failed: ${m.why ?? ""}` : "";
  $("pose-generate").disabled = !!v.approved || m?.state === "making";
  $("pose-generate").title = v.approved
    ? "This pose is approved and locked: UNLOCK it to make it again"
    : "Keeps this prompt as the pose's and makes the pose again, alone, through gp theme generate: one paid call for each model ticked, in the run's ledger. Its result is a new candidate";
  const why = approveWhy(v, picked);
  $("pose-approve").disabled = !!why;
  $("pose-approve").title = why
    ? `APPROVE can't be pressed: ${why}`
    : "Puts the picked candidate into the theme and locks the pose: no later round or fit changes it. No call is made";
  // UNLOCK opens an approved pose again, to redo it.
  let u = $("pose-unlock");
  if (!u) {
    u = document.createElement("button");
    u.type = "button";
    u.id = "pose-unlock";
    u.className = "btn quiet";
    u.textContent = "UNLOCK";
    u.title = "Open this approved pose again to redo it: its history and its picture in the theme stay until you approve another";
    u.addEventListener("click", async () => {
      if (!open) return;
      const r = await post("unlock", {});
      // The server's sentence that the change is in the home alone.
      if (r) { render(r); await list(); if (r.home_only) say(r.home_only); }
    });
    $("pose-approve").after(u);
  }
  u.hidden = !v.approved;
  // An approved pose's bar is one row with UNLOCK first, its only live
  // action (landing 4): GENERATE and APPROVE, which take no press until
  // UNLOCK, are not shown, and the models are behind one line that names
  // those ticked (they count once the pose is unlocked) and opens them.
  let fold = $("pose-models-fold");
  if (!fold) {
    fold = document.createElement("button");
    fold.type = "button";
    fold.id = "pose-models-fold";
    fold.className = "btn quiet";
    fold.title = "Shows the models, and shuts them again: those ticked are the ones GENERATE sends this pose to once it is unlocked. Nothing changes";
    fold.addEventListener("click", () => {
      const on = $("pose-bar").classList.toggle("models-open");
      fold.setAttribute("aria-expanded", String(on));
    });
    u.after(fold);
  }
  fold.hidden = !v.approved;
  $("pose-bar").classList.toggle("locked", !!v.approved);
  if (!v.approved) $("pose-bar").classList.remove("models-open");
  fold.setAttribute("aria-expanded", String($("pose-bar").classList.contains("models-open")));
  paidCounts();
  // A disabled APPROVE says why beside it (GitHub issue 107: pressed on an
  // approved pose it did nothing and read as broken).
  $("pose-approve-why")?.remove();
  if (why) {
    const w = document.createElement("span");
    w.id = "pose-approve-why";
    w.textContent = why;
    u.after(w);
  }
  // NUDGE, UPLOAD, EDIT IN and MARK (pose-hand.js) follow the pick.
  hand.render();
}

// The figure box the server last gave for the pose shown: the four fields
// are filled from it when the pose or its box changes, and what the person
// is typing stays through a redraw of the same pose.
let boxShown = null;
const boxFields = () => ["x", "y", "w", "h"].map((k) => $(`pose-fb-${k}`));

/** The rectangle of the pose's figure box over the original's picture. */
function placeFigureRect() {
  const rect = $("pose-figure-rect");
  const img = $("pose-original").querySelector("img");
  const at = shown?.original && !img.hidden ? boxOnPreview(shown.figure_box, img.naturalWidth, img.clientWidth, [img.offsetLeft, img.offsetTop]) : null;
  rect.hidden = !at;
  if (!at) return;
  for (const k of ["left", "top", "width", "height"]) rect.style[k] = `${at[k]}px`;
}

/** The pose's figure box (GitHub issue 109): its four numbers under the
 *  original with SET and CLEAR, and the box drawn on the original. */
function drawFigureBox(v) {
  const key = `${v.cell}:${JSON.stringify(v.figure_box ?? null)}`;
  if (key !== boxShown) {
    boxShown = key;
    boxFields().forEach((f, k) => { f.value = v.figure_box ? String(v.figure_box[k]) : ""; });
    $("pose-fb-says").textContent = v.figure_box
      ? "the result's figure is fitted onto this box"
      : "none: the figure is placed by the whole original";
  }
  const off = !!v.approved || !v.original;
  for (const f of boxFields()) {
    f.disabled = off;
    f.title = v.approved ? "UNLOCK the pose to change its figure box" : "A whole number, in the original's own pixels";
  }
  $("pose-fb-set").disabled = off;
  $("pose-fb-clear").disabled = off || !v.figure_box;
  placeFigureRect();
}

// The height fitBox last gave the prompt box: a box the person dragged to
// another height since is left at theirs until another pose opens.
let fitted = null;

/** The prompt box as tall as its text, from its 6 lines (the style's
 *  least) to 60% of the window, where it scrolls. */
function fitBox() {
  const p = $("pose-prompt");
  if ($("pose-box").classList.contains("full") || !p.offsetParent) return;
  if (fitted != null && Math.abs(p.offsetHeight - fitted) > 1) return;
  p.style.height = "auto";
  const edge = p.offsetHeight - p.clientHeight;
  p.style.height = `${Math.min(p.scrollHeight + edge, Math.round(window.innerHeight * 0.6))}px`;
  fitted = p.offsetHeight;
}

/** The whole-prompt box of a pose that is not layered is shut to one line
 *  by default, as a layered pose's bands are (landing 4): what it is, its
 *  length, its first words, and a mark when the approved picture was made
 *  with other words. A click opens the box as it was and another shuts it;
 *  which it is stays for the session (pose-layers.js, foldMemory). */
function boxFold(v) {
  const box = $("pose-box"), p = $("pose-prompt");
  let d = $("pose-box-fold");
  if (!d) {
    d = layers.fold({ name: "", first: "", marks: [] }, false, (open) => {
      layers.keepFolds("whole", layers.remembered(layers.foldMemory("whole"), "box", open));
      box.classList.toggle("shut", !open);
      if (open) { fitted = null; fitBox(); }
    });
    d.id = "pose-box-fold";
    box.prepend(d);
  }
  d.hidden = !!v.layered;
  // A layered pose's length stands on the line above its bands.
  $("pose-length").hidden = !!v.layered;
  if (v.layered) { box.classList.remove("shut"); return; }
  const open = layers.bandOpen("box", layers.foldMemory("whole")) || box.classList.contains("full");
  d.open = open;
  box.classList.toggle("shut", !open);
  for (const t of d.querySelectorAll("summary .tag")) t.remove();
  if (v.approved && v.approved_differs) {
    const t = document.createElement("span");
    t.className = "tag warn";
    t.textContent = "OTHER WORDS THAN THE PICTURE'S";
    d.querySelector(".name").after(t);
  }
  d.querySelector(".first").textContent = layers.plain(p.value).slice(0, layers.FIRST_WORDS);
}

/** FULL HEIGHT: the box over the pose panel's part of the window, and
 *  back. The text, an unsent edit and the caret's box stay. */
function fullBox(on) {
  const box = $("pose-box"), p = $("pose-prompt");
  box.classList.toggle("full", on);
  $("pose-full").setAttribute("aria-pressed", String(on));
  $("pose-full").textContent = on ? "BACK (ESC)" : "FULL HEIGHT";
  if (on) {
    const r = $("poses").getBoundingClientRect();
    const top = Math.max(r.top, 0), bottom = Math.min(r.bottom, window.innerHeight);
    // A panel scrolled mostly off the window still gives the box room.
    const tall = bottom - top >= 240;
    box.style.top = `${tall ? top : 0}px`;
    box.style.left = `${Math.max(r.left, 0)}px`;
    box.style.width = `${Math.min(r.width, window.innerWidth - Math.max(r.left, 0))}px`;
    box.style.height = `${tall ? bottom - top : window.innerHeight}px`;
  } else {
    for (const k of ["top", "left", "width", "height"]) box.style[k] = "";
    fitted = null;
    fitBox();
  }
  p.focus();
}

/** Under the box, for the words it holds now (an unsent edit too): each
 *  reference they name as sent or not, their length against each ticked
 *  model's limit, and a model whose limit they pass disabled with why. The
 *  limits are the server's (the reply's limits). */
function boxSays() {
  const text = wholePrompt();
  const tags = $("pose-tags");
  tags.replaceChildren();
  for (const t of tagsNamed(text)) {
    const s = document.createElement("span");
    const sent = shown?.refs ? shown.refs.includes(t) : null;
    s.dataset.tag = t;
    s.dataset.sent = sent == null ? "" : sent ? "1" : "0";
    s.textContent = sent == null ? `@${t}` : `@${t} ${sent ? "sent" : "NOT SENT"}`;
    tags.append(s);
  }
  const n = text.length;
  const num = (x) => Number(x).toLocaleString("en-US");
  const limits = shown?.limits ?? {};
  for (const l of modelBoxes().querySelectorAll("label")) {
    const c = l.querySelector("input"), limit = limits[c.value];
    const over = limit != null && n > limit;
    l.dataset.over = over ? "1" : "";
    if (over) c.checked = false;
    c.disabled = over;
    const why = over ? `over its ${num(limit)} characters` : "";
    l.querySelector(".why").textContent = why ? ` (${why})` : "";
    l.title = over ? `${c.value} takes ${num(limit)} characters and this prompt has ${num(n)}: shorten it to tick ${c.value}` : `Ticked, GENERATE sends this pose to ${c.value} too: one more paid call`;
  }
  const takes = ticked().filter((m) => limits[m] != null).map((m) => `${m} takes ${num(limits[m])}`);
  const len = $("pose-length");
  len.dataset.n = n;
  len.textContent = [`${num(n)} characters`, ...takes].join(" · ");
  // The same count on the line above a layered pose's bands, and on the
  // shut line of a whole prompt's box.
  if ($("pose-bands-length")) $("pose-bands-length").textContent = len.textContent;
  const name = $("pose-box-fold")?.querySelector(".name");
  if (name) name.textContent = `${shown?.character_record ? "THIS POSE'S OWN LINE" : "THE WHOLE PROMPT"} · ${num(n)} characters`;
  paidCounts();
}

/** For an approved pose, the words that made its picture (the picked
 *  candidate's own, kept at APPROVE) against the prompt in the box: one line
 *  when they are the same, else the sentences that differ and the whole
 *  approved prompt to open and copy. It refuses and hides nothing. */
function approvedWords(v) {
  $("pose-approved-words")?.remove();
  if (!v.approved || !v.approved_prompt) return;
  const s = document.createElement("div");
  s.id = "pose-approved-words";
  s.dataset.differs = v.approved_differs ? "1" : "";
  if (!v.approved_differs) {
    s.textContent = "THIS IS THE PROMPT THAT MADE THE APPROVED PICTURE";
  } else {
    const h = document.createElement("div");
    h.className = "head";
    h.textContent = "THE APPROVED PICTURE WAS MADE WITH OTHER WORDS THAN THE PROMPT BELOW";
    s.append(h);
    const list = (title, items) => {
      if (!items?.length) return;
      const t = document.createElement("div");
      t.textContent = title;
      const ul = document.createElement("ul");
      for (const x of items) { const li = document.createElement("li"); li.textContent = x; ul.append(li); }
      s.append(t, ul);
    };
    list("The picture's prompt had, and the prompt below has not:", v.approved_diff?.dropped);
    list("The prompt below has, and the picture's prompt had not:", v.approved_diff?.added);
    const d = document.createElement("details");
    const sum = document.createElement("summary");
    sum.textContent = "THE WHOLE PROMPT THAT MADE THE APPROVED PICTURE";
    const pre = document.createElement("pre");
    pre.textContent = v.approved_prompt;
    d.append(sum, pre);
    s.append(d);
  }
  $("pose-box").before(s);
}

/** Under the prompt box, each sentence of the pose's kept prompt with how
 *  many poses send the same one (the reply's marks). Read-only: it shows
 *  what a change to one pose's words leaves different from the others. The
 *  marks are of the kept prompt, and the summary says so while the box
 *  holds words that haven't been sent. */
function sharedMarks(v) {
  let d = $("pose-marks");
  if (!d) {
    d = document.createElement("details");
    d.id = "pose-marks";
    d.append(document.createElement("summary"), document.createElement("ol"));
    $("pose-box").after(d);
  }
  const marks = v.marks ?? [];
  d.hidden = !marks.length;
  const ol = d.querySelector("ol");
  ol.replaceChildren();
  for (const m of marks) {
    const li = document.createElement("li");
    li.className = "band";
    li.dataset.poses = m.poses;
    li.dataset.own = m.poses > 1 ? "" : "1";
    const label = document.createElement("span");
    label.className = "mark";
    label.textContent = m.mark;
    const text = document.createElement("span");
    text.className = "text";
    text.textContent = m.text;
    li.append(label, text);
    ol.append(li);
  }
  marksSummary();
}

function marksSummary() {
  const d = $("pose-marks");
  if (!d) return;
  const unsent = boxCell === shown?.cell && $("pose-prompt").value !== boxServer;
  d.querySelector("summary").textContent = unsent
    ? "WHICH SENTENCES ARE SHARED (of the kept prompt; the words in the box haven't been sent)"
    : "WHICH SENTENCES ARE SHARED (of the kept prompt)";
}

/** The CHARACTER section: what the pose's character keeps for all its
 *  poses. Its look is chosen by clicking one of its finished pictures;
 *  every other pose of the character then sends it as @look (as the hint
 *  sheet shown, when the theme sends sheets). Its ground is the flat
 *  colour its poses are sent and drawn on. Each is kept as it is chosen
 *  and no call is made. Hidden for a pose of no kept character. */
let castOpen = false;
function castBox(v) {
  let box = $("pose-cast");
  if (!box) {
    box = document.createElement("div");
    box.id = "pose-cast";
    // Last in the panel: above the prompt it pushed the references out of
    // the window (the page's own check).
    $("pose-box").parentElement.append(box);
  }
  const c = v.cast;
  box.hidden = !c;
  box.replaceChildren();
  if (!c) return;
  const send = async (body, said) => {
    const r = await fetch(api(`/${encodeURIComponent(v.cell)}/cast`), {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
    });
    const w = await r.json().catch(() => ({}));
    $("pose-making").textContent = r.ok ? said : (w.error ?? `${r.status}`);
    if (r.ok) render(w);
  };
  const NAME = c.name.toUpperCase();
  // Shut it is one line, so the references below stay in the window; a
  // click opens the pictures to choose from, and it stays as left.
  const fold = document.createElement("details");
  fold.open = castOpen;
  fold.addEventListener("toggle", () => { castOpen = fold.open; });
  const head = document.createElement("summary");
  head.className = "cast-head";
  head.title = "Click to open: choose the character's look and background, once for all its poses";
  head.textContent = `${NAME} · LOOK ${c.look ?? "NONE"} · BACKGROUND ${c.ground.toUpperCase()}`;
  const says = document.createElement("div");
  says.className = "cast-says";
  const what = c.look_sheet ? `a hint sheet of it (${c.look_sheet_form})` : "its picture";
  says.textContent = c.look
    ? `Every other pose of ${c.name} sends ${what} as @look at its next call. Click another picture to change it.`
    : `No look is kept. Click one of ${c.name}'s finished pictures: every other pose of ${c.name} then sends ${what} as @look.`;
  const row = document.createElement("div");
  row.className = "cast-row";
  for (const p of c.poses.filter((x) => x.picture)) {
    // A picture with its own button under it (a button of ui.css is one
    // line tall).
    const on = p.cell === c.look;
    const cellBox = document.createElement("div");
    cellBox.className = `cast-pick${on ? " on" : ""}`;
    const i = document.createElement("img");
    i.src = api(`/${encodeURIComponent(p.cell)}/picked.png`);
    i.alt = p.cell;
    const b = document.createElement("button");
    b.type = "button";
    b.className = on ? "btn primary" : "btn";
    b.disabled = on;
    b.textContent = on ? `${p.cell} IS THE LOOK` : `USE ${p.cell}`;
    b.title = on ? `${p.cell} is ${c.name}'s look` : `Make ${p.cell} the look of ${c.name}'s other poses. Kept at once; no call is made`;
    if (!on) b.addEventListener("click", () => void send({ look: p.cell }, `${p.cell} is now the look of ${c.name}'s other poses`));
    cellBox.append(i, b);
    row.append(cellBox);
  }
  if (!row.children.length) row.textContent = `${c.name} has no finished picture yet: make and pick one pose first.`;
  fold.append(head, says, row);
  box.append(fold);
  const foot = document.createElement("div");
  foot.className = "cast-foot";
  if (c.look) {
    const off = document.createElement("button");
    off.type = "button";
    off.className = "btn";
    off.textContent = "KEEP NO LOOK";
    off.title = `${c.name}'s poses send no @look, except one that names a look of its own below`;
    off.addEventListener("click", () => void send({ look: null }, `${c.name} keeps no look now`));
    foot.append(off);
    if (c.look_sheet) {
      const h = document.createElement("img");
      h.className = "cast-hint";
      h.src = `${api(`/${encodeURIComponent(c.look)}/hint.png`)}&t=${Date.now()}`;
      h.alt = `the hint sheet cut from ${c.look}`;
      h.title = "What the model is shown as @look";
      foot.append(h);
    }
  }
  const gl = document.createElement("label");
  gl.className = "opt-pick";
  const g = document.createElement("select");
  g.id = "pose-ground";
  g.className = "field sends";
  g.title = `The flat background colour behind ${c.name} in the picture sent and the picture made. It is cut away afterwards and is not ${c.name}'s own colour. Use one far from ${c.name}'s colours: green for a purple or pink character`;
  for (const n of c.grounds) g.append(new Option(n, n));
  g.value = c.ground;
  g.addEventListener("change", () => void send({ ground: g.value }, `${c.name}'s poses are sent on a ${g.value} background from the next call`));
  gl.append("BACKGROUND (cut away after): ", g);
  foot.append(gl);
  fold.append(foot);
}

/** A character's shared words for the pose shown: read-only, and its
 *  description, saved once for all the character's poses. Hidden for a
 *  pose of no character. */
function sharedBox(v) {
  let box = $("pose-shared");
  if (!box) {
    box = document.createElement("div");
    box.id = "pose-shared";
    const pre = document.createElement("pre");
    pre.id = "pose-shared-words";
    const d = document.createElement("textarea");
    d.id = "pose-description";
    d.className = "field prose";
    for (const k of ["keydown", "keyup", "keypress"]) d.addEventListener(k, (ev) => ev.stopPropagation());
    const save = document.createElement("button");
    save.type = "button";
    save.id = "pose-description-save";
    save.className = "btn primary";
    save.title = "Keeps this description for the character: every pose of the character sends it at its next call. No call is made";
    save.addEventListener("click", async () => {
      const name = shown?.character_record?.name;
      if (!name) return;
      const r = await fetch(api(`/characters/${encodeURIComponent(name)}`), {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ description: $("pose-description").value }),
      });
      const w = await r.json().catch(() => ({}));
      $("pose-making").textContent = r.ok ? `${name}'s description saved: every pose of his sends it` : (w.error ?? `${r.status}`);
      if (r.ok && open) render(await fetchPose(open));
    });
    box.append(pre, d, save);
    $("pose-box").before(box);
  }
  const ch = v.character_record;
  box.hidden = !ch;
  if (!ch) return;
  $("pose-shared-words").textContent = `${ch.name.toUpperCase()}'S WORDS, SENT BY EVERY POSE OF HIS:\n${v.shared ?? ""}`;
  const d = $("pose-description");
  if (document.activeElement !== d) d.value = ch.description ?? "";
  $("pose-description-save").textContent = `SAVE THE DESCRIPTION FOR ALL ${ch.name.toUpperCase()}'S POSES`;
}

/** Runs `go(extra)` with what a GENERATE's body needs besides its words.
 *  For a pose no other follows that is nothing, at once. For a look anchor
 *  the person is asked first, inline after `at`, with the poses that follow
 *  it named, and only their yes runs it, with `{anchor: true}`. */
function whenSure(go, at = $("pose-making")) {
  $("pose-anchor-ask")?.remove();
  const q = anchorAsk(shown, ticked().length);
  if (!q) return void go({});
  const ask = document.createElement("div");
  ask.id = "pose-anchor-ask";
  ask.dataset.cell = shown.cell;
  ask.className = "ask";
  ask.append(q.question);
  const button = (text, title, then, kind = "") => {
    const b = document.createElement("button");
    b.type = "button";
    labelInto(b, text);
    b.title = title;
    b.className = buttonClass(text, kind);
    b.addEventListener("click", then);
    ask.append(b);
    return b;
  };
  button(q.yes, `Makes ${shown.cell} again: one paid call for each model ticked. The poses that follow it copy its new picture once you approve it`, () => { ask.remove(); void go(q.body); }).dataset.paid = "MAKE THE ANCHOR AGAIN";
  button(q.no, `${shown.cell} is not made again: nothing is sent and nothing is paid`, () => ask.remove(), "quiet");
  at.after(ask);
}

/** What the last reply that said it gave as built from a pose. */
let lastBuilt = { cell: null, built: undefined };

async function fetchPose(cell) {
  const r = await fetch(api(`/${encodeURIComponent(cell)}`));
  return r.json();
}

async function openPose(cell, pick = null) {
  if ($("pose-box").classList.contains("full")) fullBox(false);
  remake.hide();
  open = cell;
  picked = null;
  $("pose-ref-ask")?.remove();
  $("pose-anchor-ask")?.remove();
  // Its sprite unfolds in the rail; a pose with no record is behind OTHER
  // SPRITES, which opens for it.
  const mine = allPoses.find((p) => p.cell === cell);
  if (mine) { unfolded = groupKey(mine.group, !mine.record); if (!mine.record) otherOpen = true; }
  markRail();
  document.title = `${cell} · ${theme()} poses`;
  const v = await fetchPose(cell);
  // The address may name one of its candidates (OPEN THIS POSE of a
  // remake's row): it is the one selected, as a click on it would make
  // it, where it still has a picture.
  if (pick && withPicture(v).some((c) => c.sha256 === pick)) picked = pick;
  render(v);
  for (const id of ["pose-work", "pose-right"]) $(id).scrollTop = 0;
  $("pose-list").querySelector("li.rail-pose button.on")?.scrollIntoView({ block: "nearest" });
}

/** No pose open: the rail alone, every sprite's poses in it. */
function closePose() {
  if ($("pose-box").classList.contains("full")) fullBox(false);
  open = null;
  picked = null;
  shown = null;
  $("pose-panel").hidden = true;
  document.body.classList.remove("pose-open");
  document.title = `${theme() || "No theme"} poses`;
  markRail();
}

/** The workspace as its address says: the PROMPTS list, a pose open, or
 *  the rail alone. Called when the page loads, when a press changes the
 *  address (visit) and when the browser goes back or forward. */
async function route() {
  const at = poseRoute(location.search);
  $("pose-see").href = `?look=${encodeURIComponent(theme())}&pictures=${encodeURIComponent(theme())}`;
  $("poses-open").href = poseAddress(theme(), at.pose ?? open);
  $("prompts").hidden = !at.prompts;
  $("poses").hidden = at.prompts;
  $("prompts-open").setAttribute("aria-pressed", String(at.prompts));
  $("poses-open").setAttribute("aria-current", at.prompts ? "false" : "page");
  if (at.prompts) { document.title = `${theme() || "No theme"} prompts`; await layers.listPrompts(); return; }
  if (!allPoses.length && !(await list())) { remake.hide(); closePose(); return; }
  // An actor named in the address: its poses unfolded on the rail.
  if (at.actor && actorsBy.has(at.actor)) { unfolded = groupKey(at.actor, false); markRail(); }
  // A room piece or another picture (pose-elements.js), in place of a
  // pose's panels; the rail stays.
  const element = elements.elementRoute(location.search);
  if (!element) elements.hide();
  else { remake.hide(); closePose(); await elements.show(element); return; }
  // The remake panel, in place of a pose's panels; the rail stays.
  if (at.remake) { closePose(); remake.show(at); return; }
  if (at.pose && allPoses.some((p) => p.cell === at.pose)) await openPose(at.pose, at.pick);
  else {
    remake.hide();
    closePose();
    if (at.pose) say(`${theme()} has no pose ${at.pose}. Pick one of these.`);
  }
}

/** Goes to a pose (null: the rail alone) or to the PROMPTS list: a new
 *  entry in the browser's history, so back returns to where this was
 *  pressed. */
function visit(pose, prompts = false, more = {}) {
  const to = poseAddress(theme(), pose, prompts, more);
  if (to !== location.search) history.pushState(null, "", to);
  return route();
}

/** Follows a GENERATE until it ends, then shows its new candidate. */
async function follow(cell) {
  for (;;) {
    await new Promise((r) => setTimeout(r, 1000));
    if (open !== cell) return;
    const v = await fetchPose(cell);
    render(v);
    if (v.making?.state !== "making") { void list(); return; }
  }
}

async function post(what, body) {
  const r = await fetch(api(`/${encodeURIComponent(open)}/${what}`), {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { $("pose-making").textContent = v.error ?? `${what}: ${r.status}`; return null; }
  return v;
}

/** The open pose read again from the server. A page left open while the
 *  pose changed elsewhere (another page, an agent's call) showed and then
 *  acted on what it had loaded: on 2026-12-01 a look cleared on a pose came
 *  back from such a page. Coming back to the page reads the pose again; an
 *  edit in the prompt box that hasn't been sent stays. */
async function reread() {
  if (!open || $("poses").hidden || $("pose-panel").hidden) return;
  const cell = open;
  const v = await fetchPose(cell);
  if (open === cell) render(v);
}
window.addEventListener("focus", () => void reread());
document.addEventListener("visibilitychange", () => { if (!document.hidden) void reread(); });

// Keys typed in the prompt are the prompt's, not the game's controls
// (owner 2026-11-29: typing in the prompt box was broken; screen.js reads
// every key on the window).
for (const k of ["keydown", "keyup", "keypress"]) {
  $("pose-prompt").addEventListener(k, (ev) => ev.stopPropagation());
}
// The flag follows the prompt as it is typed.
$("pose-prompt").addEventListener("input", () => { flagDangling(); marksSummary(); fitBox(); boxSays(); });
// Esc leaves FULL HEIGHT. The listeners above keep it, like every key typed
// here, from the game's controls; Enter stays a new line, and no key sends
// or saves.
$("pose-prompt").addEventListener("keydown", (ev) => {
  if (ev.key === "Escape" && $("pose-box").classList.contains("full")) { ev.preventDefault(); fullBox(false); }
});
$("pose-full").addEventListener("click", () => fullBox(!$("pose-box").classList.contains("full")));
window.addEventListener("resize", () => { if ($("pose-box").classList.contains("full")) fullBox(true); else { fitted = null; fitBox(); } });

// POSES and PROMPTS. On the screen page they are links to the workspace,
// for the theme the page shows when they are pressed; in the workspace
// they go between its poses and its PROMPTS list.
$("poses-open").addEventListener("click", (ev) => {
  ev.preventDefault();
  if (POSE_PAGE) void visit(open);
  else location.href = poseAddress(theme());
});
$("prompts-open").addEventListener("click", (ev) => {
  ev.preventDefault();
  if (!POSE_PAGE) location.href = poseAddress(theme(), null, true);
  else if (poseRoute(location.search).prompts) void visit(open);
  else void visit(null, true);
});
for (const [key, word] of POSE_FILTERS) $("pose-filter").append(new Option(word, key));
$("pose-filter").addEventListener("change", (ev) => { ev.target.blur(); markRail(); });
$("pose-search").addEventListener("input", () => {
  if ($("pose-search").value.trim()) { elements.unfoldAll($("pose-list")); searchRail(); }
  else { $("pose-search-says").textContent = ""; drawRail(); }
});
$("pose-generate").addEventListener("click", async () => {
  if (!open) return;
  const models = ticked();
  if (!models.length) { $("pose-making").textContent = "tick at least one model"; return; }
  const words = shown?.layered
    ? layers.generateBody()
    : shown?.character_record
      ? { character: shown.character_record.name, pose_line: $("pose-prompt").value }
      : { prompt: $("pose-prompt").value };
  whenSure(async (extra) => {
    const v = await post("generate", { ...words, models, ...extra });
    if (v) { render(v); void list(); void follow(open); }
  });
});
$("pose-original").querySelector("img").addEventListener("load", placeFigureRect);
// A window of another size takes the stage's pictures at another scale.
window.addEventListener("resize", () => { if (shown && !$("pose-panel").hidden) drawResult(shown); placeFigureRect(); });
// Keys typed in the box's fields are theirs, as in the prompt.
for (const f of boxFields()) {
  for (const k of ["keydown", "keyup", "keypress"]) f.addEventListener(k, (ev) => ev.stopPropagation());
}
/** Sends the pose's figure box (null clears it); no call is made. */
async function sendFigureBox(box) {
  if (!open) return;
  const v = await post("figure-box", { box });
  if (v) render(v);
  else $("pose-fb-says").textContent = $("pose-making").textContent;
}
$("pose-fb-set").addEventListener("click", () => {
  const box = typedBox(boxFields().map((f) => f.value));
  if (!box) { $("pose-fb-says").textContent = "four whole numbers: left, top, width and height, in the original's pixels"; return; }
  void sendFigureBox(box);
});
$("pose-fb-clear").addEventListener("click", () => void sendFigureBox(null));
$("pose-approve").addEventListener("click", async () => {
  if (!open) return;
  $("pose-making").textContent = "APPROVING: fitting it into the theme...";
  const v = await post("approve", { sha256: picked ?? withPicture(shown).at(-1)?.sha256, by: "editor" });
  if (v) { render(v); void list(); }
});

// Prompts in layers (pose-layers.js): the bands of a layered pose, the
// layer editor and the PROMPTS list use the editor's own pieces.
layers.init({
  api, theme, thumb, ticked,
  sure: whenSure,
  open: () => open,
  render: (v) => render(v),
  fetchPose,
  follow: (cell) => void follow(cell),
  says: (text) => { $("pose-making").textContent = text; },
  changed: () => { flagDangling(); boxSays(); },
  // A pose opened from the PROMPTS list: its address in the workspace.
  showPose: (cell) => visit(cell),
});

// The remake panel (pose-remake.js): a character's poses made again
// beside what they have. REMAKE... in a pose's bar opens it on that pose.
remake.init({
  api, theme, thumb,
  poses: () => allPoses,
  run: () => runSays,
  visit: (pose, more = {}) => visit(pose, false, more),
  relist: () => list(),
});
$("pose-remake-open").addEventListener("click", () => { if (open) void visit(open, false, { remake: "new" }); });

// A candidate changed by hand, with no call (pose-hand.js; GitHub issue
// 142): its buttons in the bar, beside GENERATE and APPROVE.
hand.init({
  api,
  shown: () => shown,
  open: () => open,
  picked: () => picked ?? shown?.picked ?? withPicture(shown).at(-1)?.sha256 ?? null,
  pick: (sha) => { picked = sha; },
  post,
  render: (v) => render(v),
  says: (text) => { $("pose-making").textContent = text; },
});

// Room pieces and other pictures (pose-elements.js): the theme's element
// records, in the rail and in a panel of their own.
elements.init({ theme, route: () => route(), relist: () => list() });

// The first route, after every module above has what it uses from this
// one: a page opened at &prompts=1 goes straight to the PROMPTS list
// (pose-layers.js), which reads what layers.init gave it.
if (POSE_PAGE) {
  window.addEventListener("popstate", () => void route());
  void route();
}
