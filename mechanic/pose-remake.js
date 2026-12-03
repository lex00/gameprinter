// The remake panel of the pose workspace (docs/mechanic-page.md, "The
// remake panel"; GitHub issue 115, landing 5): a character's poses made
// again beside what they have, through POST api/poses/remake, and each
// pose's approved picture beside its new candidate while the remake runs
// and after (GET api/poses/remake/ID). At ?page=poses&look=THEME&remake=new
// (with &of=CHARACTER, or &pose=CELL for one pose) nothing has been sent:
// the panel lists the poses with a tick each, the model and how many
// pictures of each, and its paid button says the poses and the calls. At
// &remake=ID it shows that remake, so a reload or a later visit shows the
// same one. Nothing is approved from here: OPEN THIS POSE goes to the
// pose with the new candidate selected, where UNLOCK and APPROVE are.
// What it decides is pose-refs.js's (remakeTicks, remakeModel,
// remakeLabel, remakeCost, remakeBody, remakeState, remakeWords,
// remakeSays), tested by pose-refs.test.mjs; the editor's pieces come
// through init.

import { remakeTicks, remakeModel, remakeLabel, remakeCost, remakeBody, remakeState, remakeWords, remakeSays, labelInto, poseStatus, MODELS } from "./pose-refs.js";

const $ = (id) => document.getElementById(id);

// The editor's pieces: api(rest), theme(), thumb(cell, h), poses() (the
// lines of api/poses, each with its sprite as `group`), run() ({run_model,
// credits}), visit(pose, more) and relist().
let ed = null;
// Before anything is sent: the poses with their ticks, and the pose the
// panel was opened on (null: on a character).
let ticks = [], from = null;
// The remake shown, by its id, what was last drawn of it, and the rows
// the person said to keep as they are.
let showing = null, drawn = "", kept = new Set();

const says = (text) => { $("remake-says").textContent = text; };
const each = () => Number($("remake-each").value) || 1;
const on = () => ticks.filter((t) => t.ticked && !t.off);

/** Shows the panel in place of a pose's panels; the rail stays. */
function frame(setup) {
  $("pose-remake").hidden = false;
  document.body.classList.add("pose-open");
  $("remake-setup").hidden = !setup;
  for (const id of ["remake-model", "remake-each"]) $(id).closest("label").hidden = !setup;
  for (const id of ["remake-go", "remake-cost"]) $(id).hidden = !setup;
  if (setup) $("remake-rows").replaceChildren();
}

/** The panel put away (the address no longer names a remake). */
export function hide() {
  showing = null;
  $("pose-remake").hidden = true;
}

/** The paid button and the words beside it, from the ticks, the model and
 *  how many each: nothing is sent by a tick. */
function counts() {
  const n = on().length, calls = n * each(), model = $("remake-model").value;
  const go = $("remake-go");
  labelInto(go, remakeLabel(n, each()));
  go.disabled = !n || !model;
  go.title = go.disabled
    ? "REMAKE can't be pressed: tick at least one pose and choose a model"
    : `Makes the ${n === 1 ? "pose" : `${n} poses`} ticked again on ${model}: ${calls === 1 ? "1 paid call" : `${calls} paid calls`}, in the run's ledger. Each result is a new candidate beside what the pose has; no pose is approved or unlocked by it`;
  $("remake-cost").textContent = remakeCost(calls, model, ed.run().credits);
}

/** Before anything is sent: a character's poses, each with its tick. */
function setup(at) {
  const all = ed.poses();
  from = at.pose && all.some((p) => p.cell === at.pose) ? at.pose : null;
  const group = at.of ?? all.find((p) => p.cell === from)?.group ?? null;
  const mine = all.filter((p) => p.record && p.group === group);
  frame(true);
  showing = null;
  $("remake-head").textContent = from ? `REMAKE ${from}` : `REMAKE ${group ?? ""}'s poses`;
  document.title = `Remake · ${ed.theme()} poses`;
  ticks = remakeTicks(mine, from);
  const ol = $("remake-poses");
  ol.replaceChildren();
  for (const t of ticks) {
    const p = mine.find((x) => x.cell === t.cell);
    const li = document.createElement("li");
    li.dataset.cell = t.cell;
    li.dataset.anchor = t.anchor ? "1" : "";
    const l = document.createElement("label");
    l.title = t.why || `Ticked, ${t.cell} is made again: one paid call for each picture of it. Ticking sends nothing`;
    const c = document.createElement("input");
    c.type = "checkbox";
    c.checked = t.ticked;
    c.disabled = t.off;
    c.addEventListener("change", () => { t.ticked = c.checked; counts(); });
    const name = document.createElement("span");
    name.className = "cell";
    name.textContent = t.cell;
    const s = poseStatus(p);
    const tag = document.createElement("span");
    tag.className = `tag ${s.tone}`.trim();
    tag.textContent = s.word;
    l.append(c, ed.thumb(t.cell, 48), name, tag);
    if (t.anchor) {
      const a = document.createElement("span");
      a.className = "tag ask";
      a.textContent = "LOOK ANCHOR";
      l.append(a);
    }
    li.append(l);
    ol.append(li);
  }
  const model = $("remake-model");
  if (!model.options.length) for (const m of MODELS) model.append(new Option(m, m));
  const tickedPoses = mine.filter((p) => ticks.some((t) => t.cell === p.cell && t.ticked));
  model.value = remakeModel(tickedPoses, ed.run().run_model);
  $("remake-each").value = "1";
  says(mine.length ? "" : `${ed.theme()} has no pose with a record${group ? ` of ${group}` : ""} to make again.`);
  counts();
}

/** One row of a remake: the approved picture beside the new one at one
 *  height, each with its outline score, the state, and where to go. */
function row(p) {
  const li = document.createElement("li");
  li.dataset.cell = p.cell;
  li.dataset.state = p.state;
  li.dataset.kept = kept.has(p.cell) ? "1" : "";
  const s = remakeState(p);
  const head = document.createElement("div");
  head.className = "head";
  const name = document.createElement("span");
  name.className = "cell";
  name.textContent = p.cell;
  const tag = document.createElement("span");
  tag.className = `tag ${s.tone}`.trim();
  tag.textContent = s.word;
  head.append(name, tag);
  const picture = (kind, what, pic) => {
    const f = document.createElement("figure");
    f.className = kind;
    if (pic) {
      const img = new Image();
      img.src = ed.api(`/${encodeURIComponent(p.cell)}/${pic.sha256}.png`);
      img.alt = `${p.cell}, ${what.toLowerCase()}`;
      img.className = "px on-key pose-thumb t96";
      f.append(img);
      f.dataset.sha = pic.sha256;
    }
    const cap = document.createElement("figcaption");
    cap.textContent = remakeWords(what, pic);
    f.append(cap);
    return f;
  };
  const tools = document.createElement("div");
  tools.className = "tools";
  if (s.why) {
    const why = document.createElement("p");
    why.className = "why";
    why.textContent = s.why;
    tools.append(why);
  }
  if (p.approved && p.new) {
    const keep = document.createElement("button");
    keep.type = "button";
    keep.className = "btn s quiet remake-keep";
    keep.textContent = "KEEP THE APPROVED";
    keep.setAttribute("aria-pressed", String(kept.has(p.cell)));
    keep.title = `${p.cell} stays approved on the picture it has, which is so without this press too: nothing is sent, and the new picture stays one of its candidates. The press only marks the row as looked at`;
    keep.addEventListener("click", () => {
      if (kept.has(p.cell)) kept.delete(p.cell); else kept.add(p.cell);
      li.dataset.kept = kept.has(p.cell) ? "1" : "";
      keep.setAttribute("aria-pressed", String(kept.has(p.cell)));
    });
    tools.append(keep);
  }
  const go = document.createElement("button");
  go.type = "button";
  go.className = "btn s remake-open";
  go.textContent = "OPEN THIS POSE";
  go.title = p.new
    ? `Goes to ${p.cell} with its new candidate selected: UNLOCK and APPROVE are there. Nothing is sent by this press`
    : `Goes to ${p.cell}, which has no new candidate from this remake yet. Nothing is sent by this press`;
  go.addEventListener("click", () => void ed.visit(p.cell, p.new ? { pick: p.new.sha256 } : {}));
  tools.append(go);
  li.append(head, picture("approved", "THE APPROVED", p.approved), picture("new", "THE NEW ONE", p.new), tools);
  return li;
}

/** A remake as the server has it now, drawn when it changed. True while
 *  it still runs. */
async function read(id) {
  const r = await fetch(ed.api(`/remake/${encodeURIComponent(id)}`));
  const v = await r.json().catch(() => ({}));
  if (showing !== id) return false;
  if (!r.ok) {
    says(v.error ?? `api/poses/remake/${id}: ${r.status}`);
    $("remake-rows").replaceChildren();
    return false;
  }
  const now = JSON.stringify(v);
  if (now !== drawn) {
    drawn = now;
    says(remakeSays(v));
    $("remake-rows").replaceChildren(...(v.poses ?? []).map(row));
  }
  return v.state === "making";
}

/** A remake that was started, by its id: its rows, read again each second
 *  until it ends, then the rail's counts read again. */
async function follow(id) {
  frame(false);
  if (showing !== id) { drawn = ""; kept = new Set(); }
  showing = id;
  $("remake-head").textContent = `REMAKE ${id}`;
  document.title = `Remake ${id} · ${ed.theme()} poses`;
  let ran = false;
  while (showing === id && (await read(id))) {
    ran = true;
    await new Promise((r) => setTimeout(r, 1000));
  }
  if (ran && showing === id) void ed.relist();
}

/** The panel as the address says: `remake` is "new" before anything is
 *  sent, else a remake's id. */
export function show(at) {
  if (at.remake === "new") setup(at);
  else void follow(at.remake);
}

export function init(editor) {
  ed = editor;
  $("remake-model").addEventListener("change", counts);
  $("remake-each").addEventListener("change", counts);
  $("remake-close").addEventListener("click", () => void ed.visit(from));
  $("remake-go").addEventListener("click", async () => {
    const model = $("remake-model").value;
    if (!on().length || !model) return;
    const go = $("remake-go");
    go.disabled = true;
    says("starting...");
    const r = await fetch(ed.api("/remake"), { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(remakeBody(ticks, model, each())) });
    const v = await r.json().catch(() => ({}));
    if (!r.ok || !v.id) { says(v.error ?? `api/poses/remake: ${r.status}`); counts(); return; }
    void ed.relist();
    void ed.visit(null, { remake: v.id });
  });
}
