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
// GENERATE keeps the words as the record's own and makes it again through
// gp theme element generate (paid, the run's ledger); APPROVE is gp theme
// element approve --write, which writes into the games checkout.
// The routes are gp serve's (mechanic/elements.rs). What the panel
// decides is in the exported functions, tested by pose-elements.test.mjs;
// the editor's pieces come through init.

import { paidLabel, labelInto, MODELS } from "./pose-refs.js";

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
  return { rest: `/built/${c.sha256}.png`, more: output ? `&output=${encodeURIComponent(output)}` : "" };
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
  return c ? `IN PLACE: THE THEME'S ON THE LEFT, r${c.round} ON THE RIGHT, AT THE GAME'S SIZE AND ENLARGED` : "IN PLACE, AT THE GAME'S SIZE AND ENLARGED";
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

// The editor's pieces: theme(), route() (the workspace drawn as its
// address says) and relist() (the rail read again).
let ed = null;
// The theme's elements as api/elements last gave them (null: not read
// yet), whether the rail's group is open, and its filter.
let all = null, railOpen = false, onlyNoModel = false;
// The element open, its last reply, the candidate picked and the output
// shown.
let open = null, shown = null, picked = null, output = null;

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
  // The words, for a prompt record: the box keeps what the person typed
  // through a reply that brings the same record again.
  const words = $("element-words");
  words.hidden = v.kind !== "prompt";
  if (v.kind === "prompt") {
    const box = $("element-prompt");
    if (first || box.dataset.server === box.value) box.value = v.prompt?.words ?? "";
    box.dataset.server = v.prompt?.words ?? "";
    $("element-sends").textContent = sendsWords(v.prompt);
    const composed = v.prompt?.composed;
    $("element-composed").hidden = !composed || composed === v.prompt?.words;
    $("element-composed").textContent = composed ? `The whole prompt its call sends: ${composed}` : "";
    const refs = $("element-refs");
    refs.replaceChildren();
    for (const r of v.prompt?.references ?? []) {
      const li = document.createElement("li");
      if (r.there) {
        const pic = new Image();
        pic.src = api(`/${encodeURIComponent(v.id)}/ref/${encodeURIComponent(r.tag)}`);
        pic.alt = `@${r.tag}`;
        pic.loading = "lazy";
        pic.className = "px on-key pose-thumb t96";
        li.append(pic);
      }
      const t = document.createElement("span");
      t.textContent = `@${r.tag} · ${r.from}${r.outline ? " · sent as its outline" : ""}${r.there ? "" : " · NOT THERE"}`;
      li.append(t);
      refs.append(li);
    }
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
  $("element-close").addEventListener("click", () => void visit(null));
  $("element-generate").addEventListener("click", async () => {
    if (!open || shown?.kind !== "prompt") return;
    says("starting...");
    const v = await post("generate", generateBody($("element-prompt").value, $("element-model").value));
    if (v) { $("element-prompt").dataset.server = $("element-prompt").value; render(v); void follow(open); }
  });
  $("element-approve").addEventListener("click", async () => {
    if (!open || approveWhy(shown, picked)) return;
    says("APPROVING: writing it into the theme...");
    const v = await post("approve", { sha256: picked });
    if (v) { render(v); await read(); void ed.relist(); }
  });
}
