// Room pieces and other pictures in the pose workspace (docs/
// mechanic-page.md, "Room pieces and other pictures"; GitHub issue 139): a
// theme's element records, the pictures that are no pose's, listed in the
// rail under OTHER SPRITES and opened in place of a pose's panels at
// ?page=poses&look=THEME&element=ID. One opened shows the picture the
// theme ships, the same picture in place (with the pictures its record
// says it is shown with, the picked candidate beside it, at the game's
// size and enlarged), its candidates, and for a prompt record its words
// in a box with GENERATE and APPROVE. A record no model made shows its
// kind and a line that says it cannot be made again from words.
// Beside the theme's picture it shows THE ORIGINAL, the game's own picture
// of the output (for a room piece, the screen's pixels where its room
// rule first draws it), and that picture's silhouette, or why gp finds
// none. REFERENCES SENT says what the record's next call sends, each
// reference has its own REMOVE, and SEND THE ORIGINAL and SEND ITS
// OUTLINE turn the original and its silhouette on or off; each is one
// change saved to the record (POST api/elements/ID/references). Words
// that name a reference the call does not send are flagged, and GENERATE
// is refused for them.
// GENERATE keeps the words as the record's own and makes it again through
// gp theme element generate (paid, the run's ledger); APPROVE is gp theme
// element approve --write, which writes into the games checkout.
// The routes are gp serve's (mechanic/elements.rs). What the panel
// decides is in the exported functions, tested by pose-elements.test.mjs;
// the editor's pieces come through init.

import { paidLabel, labelInto, MODELS, dangling } from "./pose-refs.js";

const $ = (id) => document.getElementById(id);

/** The rail's head for the theme's elements. */
export const RAIL_HEAD = "ROOM PIECES AND OTHER PICTURES";
/** The rail's filter: only the records no model made. */
export const ONLY_NO_MODEL = "ONLY THOSE NO MODEL MADE";

/** The address of one element of `theme` in the pose workspace. */
export function elementAddress(theme, id) {
  const q = new URLSearchParams({ page: "poses" });
  if (theme) q.set("look", theme);
  if (id) q.set("element", id);
  return `?${q}`;
}

/** The element an address's query names in the pose workspace, or null:
 *  none on another page, on the PROMPTS list, or with a pose named. */
export function elementRoute(search) {
  const q = new URLSearchParams(search);
  if (q.get("page") !== "poses" || q.get("prompts") === "1" || q.get("pose")) return null;
  return q.get("element") || null;
}

/** The rail's head with its count. */
export function railHead(n) {
  return `${RAIL_HEAD} · ${n}`;
}

/** An element's tag on the rail, from its line of api/elements: its kind,
 *  and for a prompt record whether it is approved. {word, tone}, the tone
 *  a tag's of ui.css. A record no model made is marked. */
export function kindTag(e) {
  if (e?.making) return { word: "MAKING", tone: "work" };
  if (e?.kind === "prompt") return e.approved ? { word: "PROMPT · APPROVED", tone: "ok" } : { word: "PROMPT", tone: "" };
  const word = String(e?.kind ?? "").toUpperCase() || "NO RECORD";
  return { word: e?.kept ? `${word} · KEPT` : word, tone: "ask" };
}

/** Whether the rail shows an element: every one, or with `onlyNoModel`
 *  those no model made. */
export function inRail(e, onlyNoModel = false) {
  return !onlyNoModel || !e?.regenerable;
}

/** The line under a candidate: its round, model, credits and fit, and
 *  what is so of it (approved, not built, its picture gone). */
export function candidateLine(c) {
  const fit = c?.fit && typeof c.fit.iou === "number" ? ` · fit ${Math.round(c.fit.iou * 100)}%` : "";
  const made = `r${c?.round} · ${c?.model} · ${c?.credits} cr${fit}`;
  const more = [];
  if (c?.approved) more.push("APPROVED");
  if (c?.not_built) more.push(`NOT BUILT: ${c.not_built}`);
  if (!c?.kept) more.push("PICTURE GONE");
  return more.length ? `${made} · ${more.join(" · ")}` : made;
}

/** Whether a candidate can be picked: its picture is there and the
 *  record's steps built it. */
export function pickable(c) {
  return Boolean(c?.kept) && !c?.not_built;
}

/** The candidate picked when an element opens: the approved one where it
 *  can be picked, else the newest that can, else none. */
export function pickDefault(v) {
  const cands = Array.isArray(v?.candidates) ? v.candidates : [];
  const ok = cands.filter(pickable);
  return (ok.find((c) => c.approved) ?? ok.at(-1))?.sha256 ?? null;
}

/** The route of a candidate's picture under api/elements/ID: what the
 *  record's steps built of it, else what the model made. */
export function candidatePicture(c, output = null) {
  if (c?.not_built || !(c?.outputs ?? []).length) return { rest: `/${c?.sha256}.png`, more: "" };
  // A nudge builds the same candidate's outputs again: the built picture's
  // own hash keeps the browser from showing the one before it.
  const built = (c.outputs.find((o) => o.file === output) ?? c.outputs[0])?.sha256;
  const t = c.nudge && built ? `&t=${built.slice(0, 12)}` : "";
  return { rest: `/built/${c.sha256}.png`, more: `${output ? `&output=${encodeURIComponent(output)}` : ""}${t}` };
}

/** One press of a nudge button in pixels of the output: one pixel of the
 *  game's own picture, when the record knows it, else one. */
export function nudgeStep(o) {
  const g = o?.original?.size?.[0];
  const w = o?.size?.[0];
  return g && w ? Math.max(1, Math.round(w / g)) : 1;
}

/** The scale one SMALLER or BIGGER press takes off or puts on, in percent. */
export const NUDGE_SCALE_STEP = 2;

/** The nudge a press makes of the candidate's: `what` is left, right, up,
 *  down, smaller, bigger or reset. The whole nudge, as the route takes it. */
export function nudged(c, what, step) {
  const n = { by: [...(c?.nudge?.by ?? [0, 0])], scale: c?.nudge?.scale ?? 100 };
  if (what === "left") n.by[0] -= step;
  else if (what === "right") n.by[0] += step;
  else if (what === "up") n.by[1] -= step;
  else if (what === "down") n.by[1] += step;
  else if (what === "smaller") n.scale = Math.max(25, n.scale - NUDGE_SCALE_STEP);
  else if (what === "bigger") n.scale = Math.min(400, n.scale + NUDGE_SCALE_STEP);
  else if (what === "reset") return { by: [0, 0], scale: 100 };
  return n;
}

/** The line under the nudge buttons, in the game's pixels. */
export function nudgeWords(c, step) {
  const n = c?.nudge;
  if (!c) return "Pick a candidate to nudge it.";
  if (!n) return `Round ${c.round} is where the record's steps put it. A press moves it one game pixel, or scales it ${NUDGE_SCALE_STEP}%; APPROVE takes it as nudged.`;
  const g = (v) => (v % step === 0 ? String(v / step) : (v / step).toFixed(1));
  const side = (v, neg, pos) => (v ? `${g(Math.abs(v))} ${v < 0 ? neg : pos}` : "");
  const moved = [side(n.by[0], "left", "right"), side(n.by[1], "up", "down")].filter(Boolean).join(" and ");
  return `Round ${c.round} is nudged${moved ? ` ${moved} (game pixels)` : ""}${n.scale !== 100 ? `${moved ? "," : ""} at ${n.scale}%` : ""}. APPROVE takes it as nudged.`;
}

/** Why APPROVE can't be pressed, or "" when it can: `v` is api/elements/
 *  ID's reply and `picked` the candidate picked. */
export function approveWhy(v, picked) {
  if (v?.kind !== "prompt") return "Only a picture a model made has candidates to approve.";
  if (v?.making?.state === "making") return "It is being made: wait for the new candidate.";
  const cands = Array.isArray(v?.candidates) ? v.candidates : [];
  if (!cands.length) return "It has no candidate yet: GENERATE makes one.";
  const c = cands.find((x) => x.sha256 === picked);
  if (!c) return "Pick a candidate first.";
  if (!pickable(c)) return "The picked candidate has no picture built by the record's steps.";
  if (c.approved) return "The picked candidate is the approved one already.";
  return "";
}

/** What GENERATE posts: the words in the box, the model and how many. */
export function generateBody(words, model, count = 1) {
  const body = { words: String(words ?? ""), count: Number(count) || 1 };
  if (model) body.models = [model];
  return body;
}

/** The line that says where an output is seen: the room piece it is and
 *  the rules that place it, and the pictures it is shown with. */
export function placeWords(o) {
  const parts = [];
  if (o?.placed) {
    const rules = (o.placed.rules ?? []).length ? `, placed by ${o.placed.rules.join("; ")}` : "";
    parts.push(`Room piece ${o.placed.piece}, ${o.placed.size[0]} by ${o.placed.size[1]}${rules}.`);
  }
  const withs = o?.shown_with ?? [];
  if (withs.length) parts.push(`Shown with ${withs.map((w) => `${w.picture} at ${w.at[0]}, ${w.at[1]}${w.over ? "" : " (under it)"}`).join(" and ")}.`);
  for (const m of o?.missing ?? []) parts.push(`${m}.`);
  if (!parts.length) parts.push("Its record names nothing it is shown with ([[shown_with]]), so it is drawn alone.");
  return parts.join(" ");
}

/** The caption of the picture in place. */
export function placeCaption(v, picked) {
  const c = (v?.candidates ?? []).find((x) => x.sha256 === picked);
  return c ? `IN PLACE, LEFT TO RIGHT: THE GAME'S OWN WHERE GP HAS IT, THE THEME'S, r${c.round}; AT THE GAME'S SIZE AND ENLARGED` : "IN PLACE, AT THE GAME'S SIZE AND ENLARGED";
}

/** The line under the words box: what the next call sends. */
export function sendsWords(p) {
  if (!p) return "";
  const parts = [`${p.model} · ${p.ratio} · quality ${p.quality}`];
  if (typeof p.credits === "number") parts.push(`${p.credits} credits a picture`);
  const problems = p.plan_problems ?? [];
  if (problems.length) parts.push(`the call would be refused: ${problems.join("; ")}`);
  return parts.join(" · ");
}

/** The caption over an output's original, from its entry of the reply
 *  (`o.original`): its size and where it was cut, or that there is none. */
export function originalCaption(o) {
  const g = o?.original;
  if (!g) return "THE ORIGINAL";
  if (!g.there) return "NO ORIGINAL";
  return `THE ORIGINAL · ${g.size[0]} by ${g.size[1]} · the game's own pixels: ${g.says}${g.stale ? ` · ${g.stale}` : ""}`;
}

/** What a reference is, in the words REFERENCES SENT and its own line
 *  use: the original, its silhouette, a silhouette of another picture, or
 *  the picture its `from` names. */
export function referenceWhat(r) {
  if (r?.original) return r.outline ? "the original's silhouette" : "the original";
  return r?.outline ? `the silhouette of ${String(r.from).replace(/^outline:/, "")}` : String(r?.from ?? "");
}

/** The line that says which references the record's next call sends. */
export function sentLine(p) {
  const refs = p?.references ?? [];
  if (!refs.length) return "REFERENCES SENT: none. The call sends the words alone.";
  return `REFERENCES SENT: ${refs.map((r) => `@${r.tag} (${referenceWhat(r)}${r.there ? "" : ", NOT THERE"})`).join(" · ")}`;
}

/** What a reference's REMOVE posts, and its title. */
export function removeControl(r) {
  return {
    label: "REMOVE",
    body: { remove: r.tag },
    title: `Stops sending @${r.tag} with this picture's calls and takes it out of the record. The picture itself stays where it is. Nothing is sent now`,
  };
}

/** SEND THE ORIGINAL (`what` "orig") or SEND ITS OUTLINE ("outline") for
 *  the output `o` of the reply `v`: whether it is on, whether it takes a
 *  press, what a press posts and its title. It is on when the record has
 *  the reference, and takes no press to turn on with no original. */
export function sendControl(v, o, what) {
  const g = o?.original ?? {};
  const tag = what === "orig" ? g.sent_as : g.outline_sent_as;
  const on = Boolean(tag);
  const thing = what === "orig" ? "the game's own picture of it" : "the silhouette of the game's own picture of it";
  const making = v?.making?.state === "making";
  let why = "";
  if (v?.kind !== "prompt") why = "Only a picture a model made sends references.";
  else if (making) why = "It is being made: wait for the call to end.";
  else if (!on && !g.there) why = `There is no original to send: ${g.why ?? "gp found none"}`;
  return {
    pressed: on,
    disabled: Boolean(why),
    body: { output: o?.file, [what]: !on },
    title: why || (on
      ? `Its calls send ${thing} as @${tag}. A press stops that and takes the reference out of the record. Nothing is sent now`
      : `A press has its calls send ${thing} as @${what === "orig" ? "orig" : "outline"}, saved to the record. The picture stays in the run folder and is named in the record by its hash. Nothing is sent now`),
  };
}

/** The references the words name that the call does not send: those of
 *  the words in the box, and, while the box holds the record's words,
 *  those the server found in the whole composed prompt. */
export function wordsDangling(words, p, unchanged = true) {
  const sent = (p?.references ?? []).map((r) => r.tag);
  const out = dangling(words, sent);
  if (unchanged) for (const t of p?.dangling ?? []) if (!out.includes(t)) out.push(t);
  return out;
}

/** The words that flag them, or "" with none. */
export function danglingSays(tags) {
  if (!tags.length) return "";
  const one = tags.length === 1;
  return `THE WORDS NAME ${tags.map((t) => `@${t}`).join(", ")}, WHICH ${one ? "IS" : "ARE"} NOT SENT: take ${one ? "its sentence" : "their sentences"} out of the words, or send ${one ? "it" : "them"}. GENERATE is refused until then.`;
}

// The editor's pieces: theme(), route() (the workspace drawn as its
// address says) and relist() (the rail read again).
let ed = null;
// The theme's elements as api/elements last gave them (null: not read
// yet), whether the rail's group is open, and its filter.
let all = null, railOpen = false, onlyNoModel = false;
// The element open, its last reply, the candidate picked and the output
// shown.
let open = null, shown = null, picked = null, output = null;
// A nudge on its way to the server: the buttons wait for its reply.
let nudging = false;

const api = (rest = "", more = "") => `api/elements${rest}?look=${encodeURIComponent(ed.theme())}${more}`;
const says = (text) => { $("element-says").textContent = text; };

/** Goes to an element (null: the rail alone): a new entry in the
 *  browser's history, so back returns to where this was pressed. */
function visit(id) {
  const to = elementAddress(ed.theme(), id);
  if (to !== location.search) history.pushState(null, "", to);
  return ed.route();
}

/** The theme's elements read again, then the rail's group drawn. */
async function read() {
  if (!ed.theme()) { all = []; return; }
  const r = await fetch(api());
  const v = await r.json().catch(() => ({}));
  all = r.ok ? v.elements ?? [] : [];
}

/** The rail's group: its head, its filter and one entry for each
 *  element, its shipped picture, its id and its kind. Called by the
 *  editor each time it draws the rail. */
export function rail(ul) {
  for (const li of ul.querySelectorAll("li.rail-elements, li.rail-element-filter, li.rail-element")) li.remove();
  if (all === null) { void read().then(() => rail(ul)); return; }
  if (!all.length) return;
  const head = document.createElement("li");
  head.className = "rail-elements";
  const b = document.createElement("button");
  b.type = "button";
  b.id = "element-rail";
  b.className = "btn s quiet rail-head";
  b.textContent = railHead(all.length);
  b.setAttribute("aria-expanded", String(railOpen));
  b.title = `${all.length} ${all.length === 1 ? "picture" : "pictures"} of the theme that are no pose's, each with a record: room pieces, objects, pictures cut from others or drawn by a script. ${railOpen ? "Shuts" : "Opens"} them here; nothing changes`;
  b.addEventListener("click", () => { railOpen = !railOpen; rail(ul); });
  head.append(b);
  ul.append(head);
  if (!railOpen) return;
  const f = document.createElement("li");
  f.className = "rail-element-filter";
  const only = document.createElement("button");
  only.type = "button";
  only.className = "btn s quiet";
  only.textContent = ONLY_NO_MODEL;
  only.setAttribute("aria-pressed", String(onlyNoModel));
  only.title = "Shows only the pictures no model made: adopted as shipped, drawn by a script or by gp, or cut from other pictures. They cannot be made again from words. It changes only the list";
  only.addEventListener("click", () => { onlyNoModel = !onlyNoModel; rail(ul); });
  f.append(only);
  ul.append(f);
  for (const e of all.filter((x) => inRail(x, onlyNoModel))) {
    const li = document.createElement("li");
    li.className = "rail-element";
    li.dataset.element = e.id;
    li.dataset.find = `${e.id} ${e.kind ?? ""} ${e.class ?? ""} ${e.note ?? ""} ${JSON.stringify(e.outputs ?? e.files ?? "")}`.toLowerCase();
    const t = document.createElement("button");
    t.type = "button";
    t.className = "tile";
    t.classList.toggle("on", e.id === open);
    t.title = `Open ${e.id} (${e.kind}${e.candidates ? `, ${e.candidates} tried` : ""}): the picture the theme ships, its candidates and its words. Opening changes nothing`;
    const img = new Image();
    img.src = `${api(`/${encodeURIComponent(e.id)}/shipped.png`)}&t=${Date.now()}`;
    img.alt = e.id;
    img.loading = "lazy";
    img.className = "px on-key pose-thumb t48";
    img.onerror = () => { img.classList.add("no-pic"); };
    const name = document.createElement("span");
    name.textContent = e.id;
    const k = kindTag(e);
    const tag = document.createElement("span");
    tag.className = `tag ${k.tone}`.trim();
    tag.textContent = k.word;
    t.append(img, name, tag);
    t.addEventListener("click", () => void visit(e.id));
    li.append(t);
    ul.append(li);
  }
}

/** For the rail's search: every element is in the list, whatever was
 *  folded or filtered. */
export function unfoldAll(ul) {
  if (railOpen && !onlyNoModel) return;
  railOpen = true;
  onlyNoModel = false;
  rail(ul);
}

/** The panel put away (the address names no element). */
export function hide() {
  open = null;
  shown = null;
  picked = null;
  output = null;
  $("pose-element").hidden = true;
  $("pose-list").querySelector("li.rail-element .tile.on")?.classList.remove("on");
}

/** The picture in place, for the output shown and the candidate picked. */
function drawPlace(v) {
  const more = `${picked ? `&candidate=${picked}` : ""}${output ? `&output=${encodeURIComponent(output)}` : ""}&t=${Date.now()}`;
  const img = $("element-place").querySelector("img");
  img.src = api(`/${encodeURIComponent(v.id)}/in-place.png`, more);
  $("element-place-says").textContent = placeCaption(v, picked);
  const o = (v.outputs ?? []).find((x) => x.file === output) ?? v.outputs?.[0];
  $("element-placed").textContent = placeWords(o);
}

/** The flag over the references: what the words name and the call does
 *  not send. */
// The whole prompt the next call sends, with the words in the box as
// they are typed in place of the record's saved ones: the server's
// composed text holds the saved words, and showed them until the next
// GENERATE saved the box (the owner, 2026-12-03: "still has old shit").
function showComposed(v) {
  const p = (v?.prompt ? v : shown)?.prompt;
  const el = $("element-composed");
  const typed = $("element-prompt").value;
  const own = (p?.parts ?? []).find((x) => x.own && x.slot === "element");
  let composed = p?.composed;
  if (composed && own) composed = composed.slice(0, own.start) + typed.trim() + composed.slice(own.end);
  el.hidden = !composed || composed === typed;
  el.textContent = composed ? `The whole prompt its call sends: ${composed}` : "";
}

function flagDangling() {
  const box = $("element-prompt");
  const text = shown?.kind === "prompt" ? danglingSays(wordsDangling(box.value, shown.prompt, box.dataset.server === box.value)) : "";
  const d = $("element-dangling");
  d.textContent = text;
  d.hidden = !text;
}

/** One change to the record's references, the element drawn again from
 *  the reply. */
async function changeReferences(body) {
  says("saving...");
  const v = await post("references", body);
  if (v) { render(v); says(`${v.references_now}.`); }
}

/** THE ORIGINAL and its silhouette for the output shown, and the two
 *  controls that send them. */
function drawOriginal(v, o) {
  const g = o?.original;
  const fig = $("element-original");
  fig.querySelector("figcaption").textContent = originalCaption(o);
  const img = fig.querySelector("img");
  const why = $("element-original-why");
  img.hidden = !g?.there;
  why.hidden = !g || Boolean(g.there);
  why.textContent = g && !g.there ? `gp finds no original of ${o.file}: ${g.why}` : "";
  const sil = $("element-outline");
  sil.hidden = !g?.there;
  if (g?.there) {
    const more = `&output=${encodeURIComponent(o.file)}&t=${encodeURIComponent(g.sha256)}`;
    img.src = api(`/${encodeURIComponent(v.id)}/original.png`, more);
    sil.querySelector("img").src = api(`/${encodeURIComponent(v.id)}/original-outline.png`, more);
  }
  for (const [id, what] of [["element-send-orig", "orig"], ["element-send-outline", "outline"]]) {
    const b = $(id);
    const c = sendControl(v, o, what);
    b.setAttribute("aria-pressed", String(c.pressed));
    b.disabled = c.disabled;
    b.title = c.title;
    b.dataset.body = JSON.stringify(c.body);
  }
}

/** The nudge buttons for the picked candidate (GitHub issue 142). */
function drawNudge(v) {
  const bar = $("element-nudge");
  const c = (v.candidates ?? []).find((x) => x.sha256 === picked);
  // A prompt record shows the bar with no candidate too, for its UPLOAD.
  bar.hidden = v.kind !== "prompt";
  const can = !!c && pickable(c);
  const o = (v.outputs ?? []).find((x) => x.file === output) ?? v.outputs?.[0];
  $("element-nudge-says").textContent = nudgeWords(can ? c : null, nudgeStep(o));
  for (const b of bar.querySelectorAll("button")) b.disabled = nudging || v.making?.state === "making" || (b.dataset.nudge && !can) || (b.dataset.nudge === "reset" && !c?.nudge);
}

/** One press: the whole nudge posted, the element drawn again from the reply. */
async function nudge(what) {
  const c = (shown?.candidates ?? []).find((x) => x.sha256 === picked);
  if (!open || !c || nudging) return;
  const o = (shown.outputs ?? []).find((x) => x.file === output) ?? shown.outputs?.[0];
  nudging = true;
  drawNudge(shown);
  const v = await post("nudge", { sha256: c.sha256, ...nudged(c, what, nudgeStep(o)) });
  nudging = false;
  if (v) {
    render(v);
    const g = v.nudged_now?.grown;
    says(g ? `The border grew ${g.grow.map((n, i) => (n ? `${n} game pixel${n === 1 ? "" : "s"} ${["left", "up", "right", "down"][i]}` : "")).filter(Boolean).join(" and ")} to keep the nudged picture whole: ${g.size[0]} by ${g.size[1]} now, and art.txt places it to match.` : "");
  } else if (shown) drawNudge(shown);
}

/** GENERATE and APPROVE as they stand for the reply and the pick. */
function drawBar(v) {
  const prompt = v.kind === "prompt";
  const making = v.making?.state === "making";
  for (const id of ["element-generate", "element-approve"]) $(id).hidden = !prompt;
  $("element-model").closest("label").hidden = !prompt;
  const go = $("element-generate");
  labelInto(go, paidLabel("GENERATE", 1));
  go.disabled = making;
  const why = approveWhy(v, picked);
  const ok = $("element-approve");
  ok.disabled = Boolean(why);
  ok.title = why || "Takes the picked candidate into the theme, as gp theme element approve --write does: its output and the record are written into the games checkout. No card is raised and no call is made";
}

/** One element drawn from api/elements/ID's reply. */
function render(v) {
  const first = shown?.id !== v.id;
  shown = v;
  if (first) {
    output = v.outputs?.[0]?.file ?? null;
    picked = pickDefault(v);
  } else if (picked && !(v.candidates ?? []).some((c) => c.sha256 === picked)) picked = pickDefault(v);
  $("pose-element").hidden = false;
  document.body.classList.add("pose-open");
  $("element-head").textContent = v.id;
  document.title = `${v.id} · ${ed.theme()} pictures`;
  const k = kindTag(v);
  $("element-kind").textContent = `${k.word} · ${v.class}${v.note ? ` · ${v.note}` : ""}`;
  $("element-why").hidden = !v.why_not;
  $("element-why").textContent = [v.why_not, v.kept_says ? `Kept as shipped ${v.kept_says}.` : ""].filter(Boolean).join(" ");
  // The outputs: one is shown, and a record that writes several has a
  // choice of them.
  const pick = $("element-output");
  pick.replaceChildren(...(v.outputs ?? []).map((o) => new Option(`${o.file} · ${o.size[0]} by ${o.size[1]}`, o.file)));
  pick.value = output ?? "";
  pick.closest("label").hidden = (v.outputs ?? []).length < 2;
  const o = (v.outputs ?? []).find((x) => x.file === output);
  const shipped = $("element-shipped");
  shipped.querySelector("figcaption").textContent = o?.there ? `THE THEME'S PICTURE · ${o.file} · ${o.size[0]} by ${o.size[1]}` : `THE THEME HAS NO ${o?.file ?? "PICTURE"} YET`;
  const img = shipped.querySelector("img");
  img.hidden = !o?.there;
  if (o?.there) img.src = api(`/${encodeURIComponent(v.id)}/shipped.png`, `&output=${encodeURIComponent(o.file)}&t=${Date.now()}`);
  // While it is being made the reply leaves the original out: what is
  // drawn stays.
  if (o?.original || first) drawOriginal(v, o);
  drawPlace(v);
  // The candidates, oldest first; a click picks one.
  const ol = $("element-candidates");
  ol.replaceChildren();
  for (const c of v.candidates ?? []) {
    const li = document.createElement("li");
    li.dataset.sha = c.sha256;
    const b = document.createElement("button");
    b.type = "button";
    b.className = "tile cand";
    b.classList.toggle("on", c.sha256 === picked);
    b.classList.toggle("ok", Boolean(c.approved));
    b.classList.toggle("gone", !pickable(c));
    b.disabled = !pickable(c);
    b.title = pickable(c)
      ? `Picks round ${c.round}: it is drawn in place beside the theme's picture, and APPROVE takes it. Picking changes nothing`
      : `Round ${c.round} can't be picked: ${c.kept ? "the record's steps built no picture of it" : "its picture is gone"}`;
    if (c.kept) {
      const p = candidatePicture(c, output);
      const pic = new Image();
      pic.src = api(`/${encodeURIComponent(v.id)}${p.rest}`, p.more);
      pic.alt = `${v.id}, round ${c.round}`;
      pic.loading = "lazy";
      pic.className = "px on-key";
      b.append(pic);
    }
    const t = document.createElement("span");
    t.textContent = candidateLine(c);
    b.append(t);
    b.addEventListener("click", () => { picked = c.sha256; render(shown); });
    li.append(b);
    ol.append(li);
  }
  $("element-none").hidden = v.kind !== "prompt" || (v.candidates ?? []).length > 0;
  drawNudge(v);
  // The words, for a prompt record: the box keeps what the person typed
  // through a reply that brings the same record again.
  const words = $("element-words");
  words.hidden = v.kind !== "prompt";
  if (v.kind === "prompt") {
    const box = $("element-prompt");
    if (first || box.dataset.server === box.value) box.value = v.prompt?.words ?? "";
    box.dataset.server = v.prompt?.words ?? "";
    $("element-sends").textContent = sendsWords(v.prompt);
    showComposed(v);
    $("element-sent").textContent = sentLine(v.prompt);
    const making = v.making?.state === "making";
    const refs = $("element-refs");
    refs.replaceChildren();
    for (const r of v.prompt?.references ?? []) {
      const li = document.createElement("li");
      li.dataset.ref = r.tag;
      if (r.there) {
        const pic = new Image();
        // The silhouette of the game's own picture is drawn by gp, not a
        // file: show the shape that is sent, not the picture it is of.
        const ofOriginal = r.outline && String(r.from).startsWith("outline:orig:");
        pic.src = ofOriginal
          ? api(`/${encodeURIComponent(v.id)}/original-outline.png`, `&t=${encodeURIComponent(r.sha256)}`)
          : api(`/${encodeURIComponent(v.id)}/ref/${encodeURIComponent(r.tag)}`, `&t=${encodeURIComponent(r.sha256)}`);
        pic.alt = `@${r.tag}`;
        pic.loading = "lazy";
        pic.className = ofOriginal ? "px pose-thumb t96 element-sil" : "px on-key pose-thumb t96";
        li.append(pic);
      }
      const t = document.createElement("span");
      t.textContent = `@${r.tag} · ${referenceWhat(r)}${r.original ? ` · ${r.from}` : ""}${r.there ? "" : " · NOT THERE"}`;
      li.append(t);
      // Each reference has its own REMOVE: one change, saved to the
      // record.
      const c = removeControl(r);
      const b = document.createElement("button");
      b.type = "button";
      b.className = "btn s quiet element-ref-remove";
      b.textContent = c.label;
      b.title = making ? "It is being made: wait for the call to end" : c.title;
      b.disabled = making;
      b.addEventListener("click", () => void changeReferences(c.body));
      li.append(b);
      refs.append(li);
    }
    flagDangling();
    const model = $("element-model");
    if (!model.options.length) for (const m of MODELS) model.append(new Option(m, m));
    if (first) model.value = MODELS.includes(v.prompt?.model) ? v.prompt.model : MODELS[0];
  }
  drawBar(v);
  const m = v.making;
  if (m?.state === "making") says("MAKING: one paid call, its new candidate shows here when it ends...");
  else if (m?.state === "failed") says(`The last GENERATE failed: ${m.why}`);
  else if (v.landed) says(`APPROVED: ${v.landed}.`);
  else if ((v.problems ?? []).length) says(`Its record has something wrong: ${v.problems.join("; ")}`);
  else says("");
}

async function fetchElement(id) {
  const r = await fetch(api(`/${encodeURIComponent(id)}`));
  const v = await r.json().catch(() => ({}));
  return r.ok ? v : { error: v.error ?? `api/elements/${id}: ${r.status}` };
}

/** Follows a GENERATE until it ends, then shows its new candidate. */
async function follow(id) {
  for (;;) {
    await new Promise((r) => setTimeout(r, 1000));
    if (open !== id) return;
    const v = await fetchElement(id);
    if (open !== id || v.error) return;
    render(v);
    if (v.making?.state !== "making") {
      picked = pickDefault({ candidates: (v.candidates ?? []).filter((c) => !c.approved) }) ?? picked;
      render(v);
      await read();
      void ed.relist();
      return;
    }
  }
}

/** The panel for the element the address names, in place of a pose's
 *  panels; the rail stays, its group open. */
export async function show(id) {
  open = id;
  railOpen = true;
  const v = await fetchElement(id);
  if (open !== id) return;
  if (v.error) {
    hide();
    $("pose-says").textContent = `${v.error}. Pick one of these.`;
    return;
  }
  render(v);
  rail($("pose-list"));
  $("element-work").scrollTop = 0;
  $("pose-list").querySelector("li.rail-element .tile.on")?.scrollIntoView({ block: "nearest" });
  if (v.making?.state === "making") void follow(id);
}

async function post(what, body) {
  const id = open;
  const r = await fetch(api(`/${encodeURIComponent(id)}/${what}`), {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { says(v.error ?? `${what}: ${r.status}`); return null; }
  return open === id ? v : null;
}

export function init(editor) {
  ed = editor;
  // Keys typed in the words are the words', not the game's controls.
  for (const k of ["keydown", "keyup", "keypress"]) $("element-prompt").addEventListener(k, (ev) => ev.stopPropagation());
  $("element-output").addEventListener("change", (ev) => { output = ev.target.value; if (shown) render(shown); });
  $("element-prompt").addEventListener("input", flagDangling);
  $("element-prompt").addEventListener("input", () => showComposed());
  for (const id of ["element-send-orig", "element-send-outline"]) {
    $(id).addEventListener("click", (ev) => {
      const b = ev.currentTarget;
      if (!open || b.disabled || !b.dataset.body) return;
      void changeReferences(JSON.parse(b.dataset.body));
    });
  }
  $("element-close").addEventListener("click", () => void visit(null));
  for (const b of $("element-nudge").querySelectorAll("button[data-nudge]")) b.addEventListener("click", () => void nudge(b.dataset.nudge));
  // UPLOAD: a PNG of the person's as a candidate, with no call (GitHub
  // issues 142 and 157).
  $("element-upload").addEventListener("click", () => $("element-upload-file").click());
  $("element-upload-file").addEventListener("change", (ev) => {
    const file = ev.target.files?.[0];
    ev.target.value = "";
    if (!file || !open) return;
    const r = new FileReader();
    r.onload = async () => {
      const v = await post("upload", { png: String(r.result), name: file.name });
      if (v) { if (v.uploaded_now?.candidate) picked = v.uploaded_now.candidate; render(v); says(String(v.uploaded_now?.says ?? "").trim().split("\n").pop()); }
    };
    r.readAsDataURL(file);
  });
  $("element-generate").addEventListener("click", async () => {
    if (!open || shown?.kind !== "prompt") return;
    says("starting...");
    const v = await post("generate", generateBody($("element-prompt").value, $("element-model").value));
    if (v) { $("element-prompt").dataset.server = $("element-prompt").value; render(v); void follow(open); }
  });
  $("element-approve").addEventListener("click", async () => {
    if (!open || approveWhy(shown, picked)) return;
    says("APPROVING: writing it into the theme...");
    const v = await post("approve", { sha256: picked, by: "editor" });
    if (v) { render(v); await read(); void ed.relist(); }
  });
}
