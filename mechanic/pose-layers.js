// A theme's pose prompts in layers, on the page (GitHub issue 95;
// docs/mechanic-page.md, "Prompts in layers"). A pose whose reply carries
// `layered` composes its prompt from parts kept once each: the theme's
// global words, its character's, its scene's and one text per reference,
// with the pose's own sentence and additions. This file draws that prompt
// as bands in send order, each labelled with the layer it came from; the
// layer editor, which changes a shared layer for every pose that uses it
// and makes no call; the PROMPTS list of every layer; the mark on an
// approved pose made with older words; a layer's drafts and its history.
// The routes are gp serve's (api/poses/prompts, api/poses/CELL/own and
// keep-draft; mechanic/server.rs). The first half is pure decisions, tested
// by pose-layers.test.mjs; the second half is the page, set up by init().

/** The parts of a composed prompt in the order they are sent, when the
 *  reply names no order of its own. */
export const SLOTS = ["global", "character", "ref.face", "ref.outline", "scene.proportions", "ref.look", "ref.own", "pose", "game_draws", "scene.only", "extra"];

/** The parts a pose owns. */
export const POSE_SLOTS = ["pose", "extra"];

/** A text with each run of space as one. */
export function plain(s) {
  return String(s ?? "").split(/\s+/).filter(Boolean).join(" ");
}

/** The sentences of a text: each ends at a full stop, ! or ? that space or
 *  the text's end follows, and at a line's end. */
export function sentences(text) {
  const out = [];
  for (const line of String(text ?? "").split("\n")) {
    let at = 0;
    for (const m of line.matchAll(/[.!?]["')\]]*(?=\s|$)/g)) {
      const s = line.slice(at, m.index + m[0].length).trim();
      if (s) out.push(s);
      at = m.index + m[0].length;
    }
    const rest = line.slice(at).trim();
    if (rest) out.push(rest);
  }
  return out;
}

/** The longest run two lists share in order, as pairs of positions. */
function common(a, b) {
  const l = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      l[i][j] = a[i] === b[j] ? l[i + 1][j + 1] + 1 : Math.max(l[i + 1][j], l[i][j + 1]);
    }
  }
  return l;
}

/** The sentences `now` adds to `was` and those it drops, runs of space as
 *  one. */
export function sentenceDiff(was, now) {
  const a = sentences(was).map(plain), b = sentences(now).map(plain);
  const l = common(a, b);
  const out = { added: [], dropped: [] };
  let i = 0, j = 0;
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) { i++; j++; }
    else if (l[i + 1][j] >= l[i][j + 1]) out.dropped.push(a[i++]);
    else out.added.push(b[j++]);
  }
  out.dropped.push(...a.slice(i));
  out.added.push(...b.slice(j));
  return out;
}

/** `now` against `was` word by word: runs of words kept, dropped and
 *  added, in reading order ([{op: "same"|"drop"|"add", text}]). */
export function wordDiff(was, now) {
  const a = plain(was).split(" ").filter(Boolean), b = plain(now).split(" ").filter(Boolean);
  const l = common(a, b);
  const out = [];
  const push = (op, w) => {
    const last = out.at(-1);
    if (last && last.op === op) last.text += ` ${w}`;
    else out.push({ op, text: w });
  };
  let i = 0, j = 0;
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) { push("same", a[i]); i++; j++; }
    else if (l[i + 1][j] >= l[i][j + 1]) push("drop", a[i++]);
    else push("add", b[j++]);
  }
  while (i < a.length) push("drop", a[i++]);
  while (j < b.length) push("add", b[j++]);
  return out;
}

/** The value of a layer's draft: the reply gives its words, or its words
 *  with the pose it was tried on. */
export function draftOf(d) {
  if (d == null) return null;
  return typeof d === "string" ? { text: d, cell: null } : { text: String(d.text ?? ""), cell: d.cell ?? null };
}

/** The layer keys whose words a slot of a pose is made of. */
export function keysOfSlot(slot, layered) {
  if (slot === "global") return ["global"];
  if (slot === "character") return layered.character ? [`character:${layered.character}`] : [];
  if (slot === "scene.proportions" || slot === "scene.only") return layered.scene ? [`scene:${layered.scene}:${slot.slice(6)}`] : [];
  if (slot === "ref.look" || slot === "ref.own") return [`ref:${slot.slice(4)}`, ...(layered.character ? [`character:${layered.character}:look_features`] : [])];
  if (slot === "game_draws") return ["game_draws"];
  if (slot.startsWith("ref.")) return [`ref:${slot.slice(4)}`];
  return [];
}

/** A layer key in the page's words. */
export function layerName(key) {
  const k = String(key ?? "").split(":");
  if (k[0] === "global") return "GLOBAL";
  if (k[0] === "game_draws") return "WHAT THE GAME DRAWS ITSELF";
  if (k[0] === "ref") return `@${(k[1] ?? "").toUpperCase()}`;
  if (k[0] === "character") return k[2] === "look_features" ? `${k[1].toUpperCase()}, LOOK FEATURES` : k[1].toUpperCase();
  if (k[0] === "scene") return `SCENE ${k[1]}${k[2] ? `, ${k[2].toUpperCase()}` : ""}`;
  return String(key ?? "").toUpperCase();
}

const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** A band's label: the layer its words came from and how many poses use
 *  it, or that the words are this pose's own. */
export function bandLabel(part, layered) {
  if (POSE_SLOTS.includes(part.slot)) return part.slot === "pose" ? "THIS POSE · its pose sentence" : "THIS POSE · its additions";
  if (part.own) return `THIS POSE'S OWN WORDS · in place of ${layerName(part.key ?? part.slot)}`;
  const n = count(part.used_by ?? 0, "pose");
  if (part.slot === "global") return `GLOBAL · ${n}`;
  if (part.slot === "game_draws") return `WHAT THE GAME DRAWS ITSELF · this pose's: ${layered.game_draws ?? ""} · ${n}`;
  if (part.slot === "character") return `${String(layered.character ?? "").toUpperCase()} · ${n}`;
  if (part.slot.startsWith("ref.")) return `@${part.slot.slice(4).toUpperCase()} · sent · ${n}`;
  if (part.slot.startsWith("scene.")) return `SCENE ${layered.scene ?? ""} · ${part.slot.slice(6)} · ${n}`;
  return part.slot.toUpperCase();
}

// The bands are shut by default (GitHub issue 115, landing 4; the owner
// 2026-12-02: "the prompts are taking up a lot of real estate and could be
// collapsed until someone wants to read them"). A shut band is one line:
// its name and count, its first words, and a mark for what a reader would
// otherwise have to open it to learn.

/** How many characters of a band's words its shut line shows at most; the
 *  line's own width cuts them shorter with an ellipsis. */
export const FIRST_WORDS = 140;

/** A shut band's line: {name, first, marks}, each mark a tag's {word,
 *  tone} of ui.css. A shared part is marked when this pose words it for
 *  itself (REPLACED FOR THIS POSE), when its layer has a draft tried on
 *  this pose (DRAFT) and when the pose is approved and the layer's words
 *  have changed since (OLDER WORDS). `v` is the pose's reply. */
export function bandLine(part, v) {
  const L = v?.layered ?? {};
  const marks = [];
  if (!POSE_SLOTS.includes(part.slot)) {
    const keys = keysOfSlot(part.slot, L);
    if (part.own) marks.push({ word: "REPLACED FOR THIS POSE", tone: "ask" });
    if (keys.some((k) => { const d = draftOf(L.drafts?.[k]); return d && (d.cell == null || d.cell === v.cell); })) marks.push({ word: "DRAFT", tone: "warn" });
    if (v?.approved && keys.some((k) => (L.older ?? []).includes(k))) marks.push({ word: "OLDER WORDS", tone: "warn" });
  }
  return { name: bandLabel(part, L), first: plain(part.text).slice(0, FIRST_WORDS), marks };
}

/** The line of the shared parts a pose doesn't send: one mark for each,
 *  LEFT OUT for one switched off for this pose and NOT SENT for one whose
 *  reference or thing the pose has not. */
export function leftOutLine(out) {
  return {
    name: `SHARED PARTS THIS POSE DOESN'T SEND · ${out.length}`,
    first: "",
    marks: out.map((x) => ({ word: `${layerName(x.key ?? x.slot)} ${x.why === "off" ? "LEFT OUT" : "NOT SENT"}`, tone: x.why === "off" ? "ask" : "" })),
  };
}

/**
 * Whether a band is open when it is drawn. `mem` is what the person did
 * this session for poses of this kind: a slot they opened or shut by its
 * line, and "*" after OPEN ALL. A shared part is shut unless they opened
 * it. The pose's own two parts (`own`) are open when they hold words, and
 * shut when empty, since those are what a person edits most; `mine` is the
 * person's own press on that band of this pose, which wins.
 */
export function bandOpen(slot, mem = {}, { own = false, text = "", mine = null } = {}) {
  if (own) return mine ?? (!!String(text ?? "").trim() || mem["*"] === true);
  return slot in mem ? !!mem[slot] : mem["*"] === true;
}

/** The memory after a press on a band's line, OPEN ALL ({"*": true}) or
 *  SHUT ALL ({}). */
export function remembered(mem, slot, open) {
  return { ...mem, [slot]: !!open };
}

/** The prompt the pose's next call sends with the words typed in its own
 *  boxes (`pose`, `extra`; null leaves the kept ones): each part in the
 *  order sent, one a line, empty ones left out. */
export function composeWith(layered, pose = null, extra = null) {
  const order = layered.order?.length ? layered.order : SLOTS;
  const text = new Map((layered.parts ?? []).map((p) => [p.slot, p.text]));
  text.set("pose", pose ?? layered.pose ?? "");
  text.set("extra", extra ?? layered.extra ?? "");
  return order.map((s) => String(text.get(s) ?? "").trim()).filter(Boolean).join("\n");
}

/** What saving a layer does, in a sentence: `row` is the layer's row of
 *  api/poses/prompts. */
export function saveStatement(row) {
  const all = row?.used_by?.length ?? 0, done = row?.approved?.length ?? 0;
  const open = all - done;
  const first = `Saving changes the next call of ${count(open, "open pose")}.`;
  const second = done
    ? ` ${count(done, "approved pose")} ${done === 1 ? "keeps its picture" : "keep their pictures"} and will be marked as made with older words.`
    : " No approved pose uses it.";
  return `${first}${second} Saving makes no call.`;
}

/** "25 poses, 24 approved" for a layer's row: the poses whose composed
 *  prompt holds its words. A reference's text also says how many more
 *  poses would hold it if their call sent that reference. */
export function usedBy(row) {
  const would = row?.would_use?.length ?? 0;
  const more = would ? `; ${count(would, "more pose")} would with the reference sent` : "";
  return `${count(row?.used_by?.length ?? 0, "pose")}, ${row?.approved?.length ?? 0} approved${more}`;
}

/** The body for api/poses/CELL/own that leaves a shared part out of the
 *  pose, or puts it back. */
export function offChange(layered, slot, off) {
  const had = (layered.off ?? []).filter((s) => s !== slot);
  return { off: off ? [...had, slot] : had };
}

/** The body for api/poses/CELL/own that names the thing in this pose the
 *  game draws itself (its glass), which sends the theme's words about such
 *  a thing with the name in them; an empty name sends them no more. */
export function thingChange(name) {
  return { game_draws: String(name ?? "").trim() };
}

/** The body for api/poses/CELL/own that words a shared part for this pose
 *  alone (`text`), or with null uses the shared words again. */
export function replaceChange(layered, slot, text) {
  const replace = { ...(layered.replace ?? {}) };
  if (text == null || !String(text).trim()) delete replace[slot];
  else replace[slot] = String(text).trim();
  return { replace };
}

/** What decides whether the bands are drawn again: a reply that says the
 *  same of the pose's layers leaves them, and the words being typed in
 *  them, as they are. */
export function signature(v) {
  return JSON.stringify([v.cell, !!v.approved, v.refs ?? [], v.layered ?? null, v.approved_prompt ?? ""]);
}

// ---------------------------------------------------------------------
// The page.

import { buttonClass, labelInto, paidLabel, LEAVE, DROP } from "./pose-refs.js";

let ctx = null;
const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, val] of Object.entries(props)) {
    if (k === "data") Object.assign(e.dataset, val);
    else if (k === "on") for (const [ev, f] of Object.entries(val)) e.addEventListener(ev, f);
    else e[k] = val;
  }
  e.append(...kids);
  return e;
};
/** A button of ui.css's `kind` and `size` (a label that holds PAID is of
 *  the paid kind, written with its tab), with the class its own rules and
 *  the checks know it by. `props.title` says what it does and changes. */
const button = (text, onClick, props = {}, kind = "", size = "") => labelInto(el("button", { type: "button", ...props, className: `${buttonClass(text, kind, size)} ${props.className ?? ""}`.trim(), on: { click: onClick } }), text);
/** The words beside a list that keeps what is chosen as it is chosen
 *  (ui.css, select.sends). */
const saves = () => el("span", { className: "tag work sends-says", textContent: "SAVES WHEN CHOSEN" });
/** A pose's small picture to press, with its name under it. */
const tile = (onClick, props = {}, more = "") => el("button", { type: "button", ...props, className: `tile small ${more} ${props.className ?? ""}`.replace(/\s+/g, " ").trim(), on: { click: onClick } });

// The pose's own boxes against the server's words for them: words typed
// and not sent stay through every render and reread of the same pose.
let ownCell = null, ownServer = { pose: "", extra: "" }, drawn = "";
// A shared part being worded for this pose alone, not saved yet.
let wording = null;
// The layer editor's state: its key, the pose it was opened from (null from
// the PROMPTS list), the layer's row and the words last saved.
let editing = null;

/** Keys typed in a box are its words, never the game's controls, and no
 *  key saves, sends or generates. */
function quiet(box) {
  for (const k of ["keydown", "keyup", "keypress"]) box.addEventListener(k, (ev) => ev.stopPropagation());
  return box;
}

/** A box as tall as its text, up to 60% of the window. */
function fit(box) {
  if (!box.offsetParent) return;
  box.style.height = "auto";
  const edge = box.offsetHeight - box.clientHeight;
  box.style.height = `${Math.min(box.scrollHeight + edge, Math.round(window.innerHeight * 0.6))}px`;
}

function prose(id, value, onInput) {
  const t = quiet(el("textarea", { id, className: "field prose pose-prose", wrap: "soft", spellcheck: false, value }));
  t.addEventListener("input", () => { fit(t); onInput?.(t); });
  return t;
}

/** What the person opened and shut this session for poses of `kind`
 *  ("layered", or "whole" for a pose that keeps a whole prompt): kept in
 *  the tab's sessionStorage, and nowhere on the server. */
export function foldMemory(kind) {
  try { return JSON.parse(sessionStorage.getItem(`gp-pose-folds:${kind}`) ?? "{}") ?? {}; } catch { return {}; }
}
export function keepFolds(kind, mem) {
  try { sessionStorage.setItem(`gp-pose-folds:${kind}`, JSON.stringify(mem)); } catch { /* a tab with no storage forgets */ }
}
// The person's own press on one of this pose's own two bands, by cell and
// slot: it holds while the page is open.
const ownPressed = new Map();

/** A band's shut line and what it opens: <details class="band-fold"> with
 *  the line as its summary (name, first words, marks) and `body` under it.
 *  `pressed(open)` is told each press on the line. */
export function fold(line, open, pressed, ...body) {
  const d = el("details", { className: "band-fold", open });
  const sum = el("summary", { className: "band-line", title: "Click to open this part, and again to shut it. Nothing changes" },
    el("span", { className: "name", textContent: line.name }),
    ...line.marks.map((m) => el("span", { className: `tag ${m.tone}`.trim(), textContent: m.word })),
    el("span", { className: "first", textContent: line.first }));
  // The press opens or shuts it here, at once, so a box inside can be
  // sized to its text before the press returns.
  sum.addEventListener("click", (ev) => {
    ev.preventDefault();
    d.open = !d.open;
    pressed?.(d.open, d);
    if (d.open) for (const t of d.querySelectorAll("textarea")) fit(t);
  });
  d.append(sum, el("div", { className: "band-body" }, ...body));
  return d;
}

async function send(path, body) {
  const r = await fetch(ctx.api(path), { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { ctx.says(v.error ?? `${path}: ${r.status}`); return null; }
  return v;
}

async function overview() {
  const r = await fetch(ctx.api("/prompts"));
  return r.json().catch(() => ({}));
}

/** The cells of the approved poses made with older words than a layer
 *  they use holds now, for the rail's status (none for a theme whose
 *  prompts aren't in layers). */
export async function olderCells() {
  const v = await overview();
  return (v.layers ?? []).flatMap((row) => row.older ?? []);
}

/** A change to the open pose's own parts (api/poses/CELL/own), the pose
 *  shown again from the reply. */
async function own(body) {
  const cell = ctx.open();
  if (!cell) return;
  const v = await send(`/${encodeURIComponent(cell)}/own`, body);
  if (v) { drawn = ""; ctx.render(v); }
}

/** The words the pose's own boxes hold now. */
export function ownWords() {
  return { pose: $("pose-own-pose")?.value ?? ownServer.pose, extra: $("pose-own-extra")?.value ?? ownServer.extra };
}

/** The composed prompt of the pose shown, with the words typed in its own
 *  boxes: what the length count, the tags, the flag and COPY PROMPT read. */
export function composedNow(v) {
  if (!v?.layered) return "";
  const w = ownCell === v.cell ? ownWords() : { pose: null, extra: null };
  return composeWith(v.layered, w.pose, w.extra);
}

/** What GENERATE sends for a layered pose: its own words. */
export function generateBody() {
  return ownWords();
}

/** The pose's layers, drawn before the prompt box. True when the pose
 *  composes from layers: the caller hides the whole-prompt box then. */
export function renderPose(v) {
  let root = $("pose-layers");
  if (!root) {
    root = el("div", { id: "pose-layers" });
    $("pose-box").before(root);
  }
  const L = v.layered;
  root.hidden = !L;
  if (!L) {
    drawn = "";
    ownCell = null;
    if (editing?.cell) closeEditor(true);
    return false;
  }
  if (ownCell !== v.cell) { wording = null; if (editing?.cell && editing.cell !== v.cell) closeEditor(true); }
  const sig = signature(v);
  if (sig === drawn && ownCell === v.cell) return true;
  const typed = ownCell === v.cell ? ownWords() : null;
  const kept = { pose: L.pose ?? "", extra: L.extra ?? "" };
  // Words typed and not sent stay; a box the person hasn't touched takes
  // the server's.
  const now = {
    pose: typed && typed.pose !== ownServer.pose && !v.approved ? typed.pose : kept.pose,
    extra: typed && typed.extra !== ownServer.extra && !v.approved ? typed.extra : kept.extra,
  };
  ownCell = v.cell;
  ownServer = kept;
  drawn = sig;
  const locked = !!v.approved;
  const editorNode = $("layer-editor");
  root.replaceChildren();

  // Which scene and character the pose is of.
  const pick = (id, label, names, value, field) => {
    const s = el("select", { id, className: "field sends", disabled: locked, title: locked ? "UNLOCK the pose to change it" : `This pose's ${label.toLowerCase()}: its words go into the pose's prompt. It is kept as soon as it is chosen; no call is made` });
    s.append(new Option("none", ""));
    for (const n of names ?? []) s.append(new Option(n, n));
    if (value && !(names ?? []).includes(value)) s.append(new Option(value, value));
    s.value = value ?? "";
    s.addEventListener("change", () => void own({ [field]: s.value }));
    return el("label", {}, `${label} `, s, " ", saves());
  };
  root.append(el("div", { id: "pose-layer-of" },
    "THIS POSE'S PROMPT IS COMPOSED FROM THE THEME'S LAYERS. ",
    pick("pose-own-character", "CHARACTER", L.characters, L.character, "character"),
    pick("pose-own-scene", "SCENE", L.scenes, L.scene, "scene")));
  olderWords(v, root);

  // One line above the bands: the whole prompt's length against the ticked
  // models' limits (pose-editor.js writes it), SHOW WHOLE PROMPT, which
  // opens the composed prompt read-only, and OPEN ALL and SHUT ALL.
  const mem = foldMemory("layered");
  const whole = quiet(el("textarea", { id: "pose-whole", className: "field prose pose-prose", readOnly: true, hidden: true, wrap: "soft", spellcheck: false, title: "The whole prompt this pose's next call sends, composed from the parts below: read and copy it here, change it in its parts" }));
  const wholeNow = () => { if (!whole.hidden) { whole.value = composedNow(v); fit(whole); } };
  const showWhole = button("SHOW WHOLE PROMPT", () => {
    whole.hidden = !whole.hidden;
    showWhole.setAttribute("aria-pressed", String(!whole.hidden));
    wholeNow();
  }, { id: "pose-whole-open", ariaPressed: "false", title: "Shows the whole composed prompt under this line, read-only, and hides it again. Nothing changes" }, "", "s");
  const setAll = (open) => {
    keepFolds("layered", open ? { "*": true } : {});
    for (const k of [...ownPressed.keys()]) if (k.startsWith(`${v.cell} `)) ownPressed.delete(k);
    for (const d of root.querySelectorAll("details.band-fold")) d.open = open;
    if (open) for (const t of root.querySelectorAll("textarea")) fit(t);
  };
  root.append(el("div", { id: "pose-bands-head" },
    el("span", { id: "pose-bands-length", ariaLive: "polite" }),
    showWhole,
    button("OPEN ALL", () => setAll(true), { id: "pose-bands-all", title: "Opens every part of this pose's prompt, here and on the next poses you open this session. Nothing changes" }, "quiet", "s"),
    button("SHUT ALL", () => setAll(false), { id: "pose-bands-none", title: "Shuts every part of this pose's prompt to one line each. Nothing changes" }, "quiet", "s")),
  whole);

  const bands = el("ol", { id: "pose-bands" });
  const order = L.order?.length ? L.order : SLOTS;
  const part = new Map((L.parts ?? []).map((p) => [p.slot, p]));
  const keep = (slot) => (open) => keepFolds("layered", remembered(foldMemory("layered"), slot, open));
  for (const slot of order) {
    if (POSE_SLOTS.includes(slot)) {
      const id = slot === "pose" ? "pose-own-pose" : "pose-own-extra";
      const box = prose(id, now[slot], () => { wholeNow(); ctx.changed(); });
      box.readOnly = locked;
      const pressedKey = `${v.cell} ${slot}`;
      const line = bandLine({ slot, text: now[slot] }, v);
      const d = fold(line, bandOpen(slot, mem, { own: true, text: now[slot], mine: ownPressed.get(pressedKey) ?? null }),
        (open, det) => { ownPressed.set(pressedKey, open); det.querySelector(".first").textContent = plain(box.value).slice(0, FIRST_WORDS); },
        el("span", { className: "label", textContent: bandLabel({ slot }, L) }),
        el("div", { className: "words" }, box));
      bands.append(el("li", { className: "band own folds", data: { slot, layer: "pose", own: "1" } }, d));
      continue;
    }
    const p = part.get(slot);
    if (!p) continue;
    const wordingIt = wording?.cell === v.cell && wording.slot === p.slot && !locked;
    bands.append(band(v, p, locked, wordingIt || bandOpen(slot, mem), keep(slot)));
  }
  // A part the person left out for this pose stays a band of its own, its
  // PUT BACK and EDIT FOR ALL in sight (owner 2026-12-04: a character left
  // out went into the shut list below, and could be neither put back nor
  // edited).
  for (const x of (L.left_out ?? []).filter((x) => x.why === "off")) {
    const name = layerName(x.key ?? x.slot);
    const li = el("li", { className: "band left-out", data: { slot: x.slot, key: x.key ?? "", why: "off" } });
    li.append(el("span", { className: "label", textContent: `${name} · LEFT OUT FOR THIS POSE` }), " ",
      button("PUT BACK", () => void own(offChange(L, x.slot, false)), { className: "band-back", disabled: locked, title: locked ? "UNLOCK the pose to change its prompt" : `This pose sends ${name}'s words again. No call is made` }, "", "s"));
    if (x.key) li.append(" ", button("EDIT FOR ALL", () => void openEditor(x.key, v.cell), { className: "band-edit", data: { key: x.key }, title: "Change this layer's words for every pose that uses it. Saving makes no call." }, "", "s"));
    if (x.text) li.append(el("div", { className: "left-text", textContent: x.text }));
    bands.append(li);
  }
  root.append(bands);

  // The shared parts this pose doesn't send for another reason.
  const out = (L.left_out ?? []).filter((x) => x.why !== "empty" && x.why !== "off");
  if (out.length) {
    const ul = el("ul", { id: "pose-left-out" });
    for (const x of out) {
      const name = layerName(x.key ?? x.slot);
      const li = el("li", { data: { slot: x.slot, why: x.why } });
      if (x.why === "off") {
        li.append(`${name}: left out for this pose. `, button("PUT BACK", () => void own(offChange(L, x.slot, false)), { className: "band-back", disabled: locked, title: locked ? "UNLOCK the pose to change its prompt" : `This pose sends ${name}'s words again. No call is made` }, "", "s"));
      } else if (x.why === "no thing") {
        li.append(`${name}: not sent, because this pose names no such thing. `, thingField(L, locked), " ",
          button("EDIT FOR ALL", () => void openEditor("game_draws", v.cell), { className: "band-edit", data: { key: "game_draws" }, title: "Change these words for every pose that names a thing. Saving makes no call." }, "", "s"));
      } else {
        li.append(`${name}: not sent, because this pose's call doesn't send @${x.slot.slice(4)} (its picture is chosen under REFERENCES SENT).`);
      }
      if (x.text) li.append(el("div", { className: "left-text", textContent: x.text }));
      ul.append(li);
    }
    // One line for them all, each named with its mark, shut by default.
    const d = fold(leftOutLine(out), bandOpen("left_out", mem), keep("left_out"), ul);
    d.id = "pose-left-out-fold";
    d.querySelector(".name").id = "pose-left-out-head";
    root.append(d);
  }
  if (editorNode && editing?.cell === v.cell) root.append(editorNode);
  for (const t of root.querySelectorAll("textarea")) fit(t);
  return true;
}

/** The small field for the name of the thing the game draws itself in this
 *  pose, with SET: one change of the pose's own parts, no call. */
function thingField(L, locked) {
  const box = quiet(el("input", { type: "text", id: "pose-own-thing", className: "field", size: 14, value: L.game_draws ?? "", placeholder: "its name", disabled: locked, title: "The thing in this pose the game draws itself, by its name: it goes in the shared words in place of {thing}" }));
  return el("span", { className: "thing" }, "THE THING: ", box, " ",
    button("SET", () => void own(thingChange(box.value)), { className: "band-thing", disabled: locked, title: locked ? "UNLOCK the pose to change its prompt" : "Keeps this name as the thing the game draws itself in this pose: the shared words about it are sent with the name, and with no name they are not. No call is made" }, "", "s"));
}

/** One shared part of the pose's prompt: its words read-only, with the
 *  three things the person can do with it. */
function band(v, p, locked, open, pressed) {
  const L = v.layered;
  const li = el("li", { className: `band folds${p.own ? " own" : ""}`, data: { slot: p.slot, layer: p.layer, own: p.own ? "1" : "", key: p.key ?? "" } });
  const words = el("div", { className: "words" });
  li.append(fold(bandLine(p, v), open, pressed, el("span", { className: "label", textContent: bandLabel(p, L) }), words));
  if (wording?.cell === v.cell && wording.slot === p.slot && !locked) {
    // CHANGE FOR THIS POSE ONLY, open: the shared words to change.
    const box = prose("pose-own-words", wording.text, (t) => { wording.text = t.value; });
    words.append(box,
      button("KEEP FOR THIS POSE ONLY", () => { const text = box.value; wording = null; void own(replaceChange(L, p.slot, text)); }, { className: "band-own-save", title: `${v.cell} sends these words in place of the shared ones; the layer and every other pose stay as they are. No call is made` }, "", "s"),
      button(DROP, () => { wording = null; drawn = ""; ctx.render(v); }, { className: "band-own-cancel", title: "Closes the box and drops the words typed in it: this pose keeps the shared words. Nothing is sent" }, "quiet", "s"));
    return li;
  }
  words.append(el("div", { className: "text", textContent: p.text }));
  const tools = el("div", { className: "tools" });
  const keys = keysOfSlot(p.slot, L);
  // A draft of the layer, where this pose is the one it was tried on (or
  // the reply doesn't say which pose that was).
  for (const k of keys) {
    const d = draftOf(L.drafts?.[k]);
    if (d && (d.cell == null || d.cell === v.cell)) {
      tools.append(el("div", { className: "ask line strong draft", data: { key: k }, textContent: `DRAFT of ${layerName(k)}, not saved: tried on this pose only. No other pose's prompt has changed.` }),
        button("OPEN THE DRAFT", () => void openEditor(k, v.cell), { className: "band-draft", title: `Opens ${layerName(k)}'s draft words in the layer editor, to save them for all, keep them for this pose or drop them. Opening changes nothing` }, "", "s"));
    }
  }
  if (p.own) {
    tools.append(button("USE THE SHARED WORDS AGAIN", () => void own(replaceChange(L, p.slot, null)), { className: "band-shared", disabled: locked, title: locked ? "UNLOCK the pose to change its prompt" : `Drops this pose's own words for this part: it sends the shared words again${p.shared ? ` (${p.shared})` : ""}. No call is made` }, "", "s"));
  } else {
    for (const k of keys) {
      const name = keys.length > 1 ? ` (${layerName(k)})` : "";
      tools.append(button(`EDIT FOR ALL ${p.used_by ?? 0}${name}`, () => void openEditor(k, v.cell), { className: "band-edit", data: { key: k }, title: "Change this layer's words for every pose that uses it. Saving makes no call." }, "", "s"));
    }
    tools.append(button("CHANGE FOR THIS POSE ONLY", () => { wording = { cell: v.cell, slot: p.slot, text: p.text }; drawn = ""; ctx.render(v); }, { className: "band-own", disabled: locked, title: locked ? "UNLOCK the pose to change its prompt" : "Opens these words in a box to word this part for this pose alone. Nothing changes until you keep them" }, "", "s"));
  }
  if (p.slot === "game_draws") tools.append(thingField(L, locked));
  tools.append(button("LEAVE OUT FOR THIS POSE", () => void own(offChange(L, p.slot, true)), { className: "band-off", disabled: locked, title: locked ? "UNLOCK the pose to change its prompt" : "This pose stops sending this part; the layer and every other pose stay as they are. PUT BACK returns it. No call is made" }, "quiet", "s"));
  words.append(tools);
  return li;
}

/** An approved pose whose shared layers changed since its picture was
 *  made: which layers, the sentences that differ on demand, and how to make
 *  it again, one pose at a time. */
function olderWords(v, root) {
  const older = v.layered?.older ?? [];
  if (!v.approved || !older.length) return;
  const box = el("div", { id: "pose-older", className: "ask line" });
  box.append(el("div", { className: "head", textContent: `OLDER WORDS: ${older.map((l) => layerName(l)).join(", ")}` }),
    el("div", { textContent: "This approved picture was made before those layers' words changed. It stays as it is until you make it again." }));
  if (v.approved_prompt) {
    const diff = sentenceDiff(v.approved_prompt, composeWith(v.layered));
    const d = el("details", {}, el("summary", { textContent: "WHAT CHANGED SINCE THE PICTURE WAS MADE" }));
    const listOf = (title, items) => {
      if (!items.length) return;
      const ul = el("ul");
      for (const x of items) ul.append(el("li", { textContent: x }));
      d.append(el("div", { textContent: title }), ul);
    };
    listOf("The picture's prompt had, and today's has not:", diff.dropped);
    listOf("Today's prompt has, and the picture's had not:", diff.added);
    box.append(d);
  }
  const again = button(paidLabel("MAKE IT AGAIN WITH TODAY'S WORDS"), () => {
    $("pose-older-ask")?.remove();
    const ask = el("div", { id: "pose-older-ask", className: "ask" },
      "This unlocks the pose, which keeps its picture in the theme until you approve another, and then makes this one pose again with today's words: one paid call for each model ticked. ",
      button(paidLabel("UNLOCK AND GENERATE", ctx.ticked().length), async () => {
        const models = ctx.ticked();
        if (!models.length) { ctx.says("tick at least one model"); return; }
        const cell = ctx.open();
        // A look anchor asks once more, naming the poses that follow it.
        ctx.sure(async (sure) => {
          const u = await send(`/${encodeURIComponent(cell)}/unlock`, {});
          if (!u) return;
          const g = await send(`/${encodeURIComponent(cell)}/generate`, { pose: u.layered?.pose ?? "", extra: u.layered?.extra ?? "", models, ...sure });
          drawn = "";
          ctx.render(g ?? u);
          if (g) ctx.follow(cell);
        }, ask);
      }, { id: "pose-older-go", data: { paid: "UNLOCK AND GENERATE" }, title: `Unlocks ${v.cell} and makes it again with today's words: one paid call for each model ticked. Its picture in the theme stays until you approve another` }, "", ""),
      button(LEAVE, () => ask.remove(), { title: `${v.cell} stays approved and locked: nothing is sent and nothing is paid` }, "quiet", ""));
    box.append(ask);
  }, { id: "pose-older-again", title: "Asks first, then unlocks this one pose and makes it again: paid, one call for each model ticked. No button makes more than one pose." }, "paid", "");
  box.append(again);
  root.append(box);
}

// ---------------------------------------------------------------------
// The layer editor.

function editorNode() {
  let e = $("layer-editor");
  if (!e) e = el("div", { id: "layer-editor", className: "panel box" });
  return e;
}

/** Whether the editor holds words that are neither saved nor kept as the
 *  layer's draft. */
function unsaved() {
  if (!editing) return false;
  const text = $("layer-text")?.value ?? "";
  return plain(text) !== plain(editing.base);
}

/** Closes the editor. With words not saved it asks first, in the page. */
function closeEditor(force = false) {
  const e = $("layer-editor");
  if (!e) { editing = null; return true; }
  if (!force && unsaved()) {
    if (!$("layer-leave-ask")) {
      e.append(el("div", { id: "layer-leave-ask", className: "ask" }, "These words aren't saved. ",
        button("KEEP EDITING", () => $("layer-leave-ask")?.remove(), { title: "Stays in the editor with the words as typed: nothing is sent" }, "", ""),
        button(DROP, () => closeEditor(true), { id: "layer-leave-drop", title: "Closes the editor and drops the words typed in it: the layer's saved words and its draft stay as they are. Nothing is sent" }, "danger", "")));
    }
    return false;
  }
  e.remove();
  editing = null;
  return true;
}

/** Opens a layer's words to change them for every pose that uses the
 *  layer: from a band of the pose `cell`, or from the PROMPTS list (no
 *  cell). */
export async function openEditor(key, cell = null) {
  if (editing && !(editing.key === key && editing.cell === cell) && !closeEditor()) return;
  const all = await overview();
  const row = (all.layers ?? []).find((r) => r.key === key);
  if (!row) { ctx.says(`${layerName(key)}: the theme keeps no such layer`); return; }
  const draft = draftOf(row.draft);
  editing = { key, cell, row, saved: row.text ?? "", base: draft?.text ?? row.text ?? "" };
  const e = editorNode();
  e.dataset.key = key;
  e.replaceChildren();
  const text = prose("layer-text", editing.base, () => editorSays());
  const users = el("div", { id: "layer-users" });
  for (const c of row.used_by ?? []) {
    const b = tile(() => void ctx.showPose(c), { className: "layer-user", data: { cell: c, approved: (row.approved ?? []).includes(c) ? "1" : "" }, title: `Open ${c}${(row.approved ?? []).includes(c) ? ", approved" : ""}, which uses this layer. Opening changes nothing` }, (row.approved ?? []).includes(c) ? "ok" : "");
    b.append(ctx.thumb(c, 48), c);
    users.append(b);
  }
  const n = row.used_by?.length ?? 0;
  e.append(
    el("h4", { id: "layer-name", textContent: `${layerName(key)}: THE WORDS EVERY POSE THAT USES IT SENDS` }),
    el("div", { id: "layer-counts", textContent: usedBy(row) }),
    users,
    draft ? el("div", { id: "layer-draft-says", className: "ask line strong", textContent: `These are the layer's DRAFT words${draft.cell ? `, tried on ${draft.cell}` : ""}; the saved words are under WHAT CHANGES below. No pose's prompt changes until you save.` }) : "",
    text,
    el("div", { id: "layer-length" }),
    el("div", { id: "layer-diff-head", textContent: "WHAT CHANGES, AGAINST THE SAVED WORDS" }),
    el("div", { id: "layer-diff" }),
    el("div", { id: "layer-statement" }),
    button(`SAVE FOR ALL ${n}`, () => void saveLayer(), { id: "layer-save", title: "Keeps these words as the layer's. It makes no call: each pose that uses the layer sends them at its next call." }, "primary", ""),
  );
  if (cell) {
    e.append(
      button(paidLabel("TRY ON THIS POSE", ctx.ticked().length), () => void tryLayer(), { id: "layer-try", data: { paid: "TRY ON THIS POSE" }, title: `Keeps these words as a draft and makes ${cell} alone with them: one paid call for each model ticked. No other pose changes.` }, "paid", ""),
      button("KEEP FOR THIS POSE ONLY", () => void keepLayer(), { id: "layer-keep", title: `${cell} takes these words for itself; the layer's saved words and every other pose stay as they are` }, "", ""),
    );
  }
  e.append(
    button("DROP THE DRAFT", () => void discardLayer(), { id: "layer-discard", title: "Drops the layer's draft and the words typed here; the layer's saved words stay, and the editor shows them again" }, "danger", ""),
    button("CLOSE", () => { if (closeEditor()) ctx.changed(); }, { id: "layer-close", title: "Closes the layer editor. With words typed and not saved it asks first; a draft is kept" }, "quiet", ""),
    el("div", { id: "layer-says", ariaLive: "polite" }),
    historyOf(row),
  );
  if (cell) $("pose-layers").append(e); else $("prompts").append(e);
  fit(text);
  editorSays();
  text.focus();
}

/** Under the editor's box as it is typed: the words that change against
 *  the saved ones, and what saving does. */
function editorSays() {
  if (!editing) return;
  const text = $("layer-text").value;
  const diff = $("layer-diff");
  diff.replaceChildren();
  const d = wordDiff(editing.saved, text);
  const changed = d.some((x) => x.op !== "same");
  diff.dataset.changed = changed ? "1" : "";
  if (!changed) diff.textContent = "Nothing: these are the saved words.";
  else for (const x of d) diff.append(el(x.op === "add" ? "ins" : x.op === "drop" ? "del" : "span", { textContent: x.text }), " ");
  $("layer-statement").textContent = saveStatement(editing.row);
  $("layer-length").textContent = `${Number(text.length).toLocaleString("en-US")} characters`;
  $("layer-save").disabled = !changed;
  $("layer-leave-ask")?.remove();
}

function historyOf(row) {
  const d = el("details", { id: "layer-history" }, el("summary", { textContent: `HISTORY: ${count((row.versions ?? []).length, "version")}` }));
  const ol = el("ol");
  for (const ver of [...(row.versions ?? [])].reverse()) {
    const when = ver.at_ms ? new Date(ver.at_ms).toLocaleString() : "";
    const li = el("li", { className: "band plain", data: { sha: ver.sha256, current: ver.current ? "1" : "" } },
      el("div", { className: "meta", textContent: `${when} · ${ver.who ?? ""} · made ${count(ver.approved_made_with ?? 0, "approved picture")}${ver.current ? " · THE SAVED WORDS" : ""}` }),
      el("div", { className: "text", textContent: ver.text }));
    if (!ver.current) li.append(button("RESTORE", () => void restoreLayer(ver.sha256), { className: "layer-restore", title: "Saves these older words again as the layer's newest version. It makes no call." }, "quiet", "s"));
    ol.append(li);
  }
  d.append(ol);
  return d;
}

/** After a change to a layer: the editor, the open pose and the PROMPTS
 *  list shown again from the server. */
async function refresh(reopen) {
  const was = editing;
  if (was && reopen) { editing = null; await openEditor(was.key, was.cell); }
  const cell = ctx.open();
  if (cell && !$("pose-panel").hidden) { drawn = ""; ctx.render(await ctx.fetchPose(cell)); }
  if (!$("prompts").hidden) await listPrompts(false);
}

async function saveLayer() {
  if (!editing) return;
  const { key, row } = editing;
  const r = await send("/prompts/save", { key, text: $("layer-text").value });
  if (!r) return;
  if (draftOf(row.draft)) await send("/prompts/draft", { key, text: null });
  await refresh(true);
  if ($("layer-says")) $("layer-says").textContent = `saved for ${count(row.used_by?.length ?? 0, "pose")}; no call was made`;
}

/** The words in the editor kept as the layer's draft, when they aren't
 *  already. */
async function keepDraft() {
  const text = $("layer-text").value;
  const r = await send("/prompts/draft", { key: editing.key, text, cell: editing.cell });
  if (r) editing.base = text;
  return !!r;
}

async function tryLayer() {
  if (!editing?.cell) return;
  const models = ctx.ticked();
  if (!models.length) { $("layer-says").textContent = "tick at least one model"; return; }
  const { key, cell } = editing;
  if (!(await keepDraft())) return;
  // A look anchor asks first, naming the poses that follow it.
  ctx.sure(async (sure) => {
    const v = await send(`/${encodeURIComponent(cell)}/generate`, { ...ownWords(), models, try: key, ...sure });
    if (!v) return;
    drawn = "";
    ctx.render(v);
    ctx.follow(cell);
    if ($("layer-says")) $("layer-says").textContent = `making ${cell} with the draft; no other pose has changed. Then SAVE FOR ALL, KEEP FOR THIS POSE ONLY or DROP THE DRAFT.`;
  }, $("layer-says") ?? undefined);
}

async function keepLayer() {
  if (!editing?.cell) return;
  const { key, cell } = editing;
  if (!(await keepDraft())) return;
  const v = await send(`/${encodeURIComponent(cell)}/keep-draft`, { key });
  if (!v) return;
  closeEditor(true);
  drawn = "";
  ctx.render(v);
  ctx.says(`${cell} keeps those words for itself; ${layerName(key)} is as it was for every other pose`);
}

async function discardLayer() {
  if (!editing) return;
  const { key, row } = editing;
  if (draftOf(row.draft) || editing.base !== editing.saved) {
    if (!(await send("/prompts/draft", { key, text: null }))) return;
  }
  $("layer-text").value = editing.saved;
  editing.base = editing.saved;
  await refresh(true);
}

async function restoreLayer(sha256) {
  if (!editing) return;
  const r = await send("/prompts/restore", { key: editing.key, sha256 });
  if (!r) return;
  await refresh(true);
  if ($("layer-says")) $("layer-says").textContent = "restored as the newest version; no call was made";
}

// ---------------------------------------------------------------------
// The PROMPTS list.

/** Every layer of the theme with how many poses use it, the approved
 *  poses made with older words than it holds, and the poses that keep a
 *  whole prompt. */
export async function listPrompts(closing = true) {
  const says = $("prompts-says"), ol = $("prompts-list");
  if (closing && editing && !editing.cell) closeEditor(true);
  ol.replaceChildren();
  $("prompts-whole")?.remove();
  if (!ctx.theme()) { says.textContent = "Pick a theme (THEMES, or ?look=THEME) to see its prompts."; return; }
  const v = await overview();
  if (!v.layers) {
    says.textContent = v.error ?? `${ctx.theme()} keeps each pose's whole prompt: its prompts aren't in layers yet. gp theme prompts plan GAME ${ctx.theme()} shows what would lift to which layer, and changes nothing.`;
    return;
  }
  says.textContent = `${ctx.theme()}: ${count(v.layers.length, "layer")}. A layer's words are sent by every pose that uses it; changing them makes no call.`;
  for (const row of v.layers) {
    const li = el("li", { className: "band", data: { key: row.key } },
      el("span", { className: "label", textContent: `${layerName(row.key)} · ${usedBy(row)}${draftOf(row.draft) ? " · HAS A DRAFT" : ""}` }),
      el("div", { className: "text", textContent: row.text || "(no words)" }),
      button(`EDIT FOR ALL ${row.used_by?.length ?? 0}`, () => void openEditor(row.key, null), { className: "prompts-edit", title: "Change this layer's words for every pose that uses it. Saving makes no call." }, "", "s"));
    if ((row.older ?? []).length) {
      const old = el("div", { className: "older" }, `MADE WITH OLDER WORDS (${row.older.length}): `);
      for (const c of row.older) {
        const b = tile(() => void ctx.showPose(c), { className: "older-pose", data: { cell: c }, title: `${c}: open it to see what changed, or to make it again (paid, one pose)` });
        b.append(ctx.thumb(c, 48), c);
        old.append(b);
      }
      li.append(old);
    }
    ol.append(li);
  }
  const whole = v.whole_prompt_poses ?? [];
  if (whole.length) {
    const w = el("div", { id: "prompts-whole" }, `POSES THAT KEEP A WHOLE PROMPT OF THEIR OWN (${whole.length}): `);
    for (const c of whole) w.append(button(c, () => void ctx.showPose(c), { className: "whole-pose", data: { cell: c }, title: `Open ${c}, which keeps a whole prompt of its own. Opening changes nothing` }, "", "s"));
    ol.after(w);
  }
}

/** Sets the page up. `c`: the pose editor's own pieces ({api, theme, thumb,
 *  open, render, fetchPose, follow, ticked, says, changed, showPose}). */
export function init(c) {
  ctx = c;
  window.addEventListener("resize", () => { for (const t of document.querySelectorAll("#pose-layers textarea, #layer-editor textarea")) fit(t); });
}
