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
// The routes are gp serve's (mechanic/server.rs, poses_route).

import { references, tagsNamed, danglingWords, cutSentences, anchorWords, anchorAsk, approveWhy, withPicture, candidateWords, boxOnPreview, typedBox, ownControl, recipeOf } from "./pose-refs.js";
import { compose, words as partsWords } from "./pose-parts.js";
import * as layers from "./pose-layers.js";

const $ = (id) => document.getElementById(id);

/** The theme the editor is on: ?look=THEME, else the pictures shown. */
function theme() {
  const q = new URLSearchParams(location.search).get("look");
  if (q && q !== "game") return q;
  const p = $("pictures")?.value;
  return p && p !== "game" && p !== "original" ? p : "";
}

const api = (rest = "") => `api/poses${rest}?look=${encodeURIComponent(theme())}`;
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
  img.style.cssText = `height:${h}px;image-rendering:pixelated;display:block;margin:0 auto;background:#f0f`;
  img.onerror = () => { img.style.visibility = "hidden"; };
  return img;
}

function card(pic, text, onClick, data = {}) {
  const b = document.createElement("button");
  b.type = "button";
  b.style.cssText = "display:inline-flex;flex-direction:column;align-items:center;gap:4px;margin:4px;padding:6px;min-width:96px;vertical-align:top";
  const t = document.createElement("span");
  t.textContent = text;
  b.append(pic, t);
  b.addEventListener("click", onClick);
  const li = document.createElement("li");
  li.style.display = "inline-block";
  Object.assign(li.dataset, data);
  li.append(b);
  return li;
}

let allPoses = [];

/** The theme's sprites, one picture each: its figures and objects by
 *  their label, the one most worked on first. */
async function list() {
  const ul = $("pose-list");
  ul.replaceChildren();
  ul.style.cssText = "list-style:none;padding:0";
  $("pose-panel").hidden = true;
  if (!theme()) { say("Pick a theme (THEMES, or ?look=THEME) to see its sprites."); return; }
  const r = await fetch(api());
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { say(v.error ?? `api/poses: ${r.status}`); return; }
  allPoses = v.poses ?? [];
  if (!allPoses.length) { say(`${theme()} has no sprites yet: its run folder has no sheets (make a first round with gp theme generate --enhance).`); return; }
  // A sprite is a label, split by character where the sheets name one
  // (a pose's words before its first colon, shared by two or more cells:
  // "first room's first guest, the old long-nosed man"), so each guest is
  // his own sprite (owner 2026-11-29: the cowboy's screen held other guests'
  // poses).
  const nameOf = (p) => { const w = String(p.pose ?? ""); const i = w.indexOf(":"); return i > 0 && i < 90 ? w.slice(0, i) : ""; };
  const named = new Map();
  for (const p of allPoses) { const n = nameOf(p); if (n) named.set(n, (named.get(n) ?? 0) + 1); }
  const keyOf = (p) => { const n = nameOf(p); return n && named.get(n) > 1 ? n : (p.label || p.slot || "other"); };
  for (const p of allPoses) p.group = keyOf(p);
  const groups = new Map();
  for (const p of allPoses) {
    const k = p.group;
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(p);
  }
  const worked = (ps) => ps.reduce((n, p) => n + (p.candidates ?? 0), 0);
  const order = [...groups].sort((a, b) => worked(b[1]) - worked(a[1]) || a[1].length - b[1].length);
  say(`${theme()}: ${groups.size} sprites. Pick one to see its poses.`);
  for (const [label, ps] of order) {
    const first = ps.find((p) => p.candidates) ?? ps[0];
    const done = ps.filter((p) => p.approved).length;
    ul.append(card(thumb(first.cell, 96), `${label} · ${ps.length} pose${ps.length === 1 ? "" : "s"}${done ? ` · ${done} approved` : ""}`, () => void poses(label, ps), { group: label }));
  }
}

/** One sprite's poses, a picture each. */
function poses(label, ps) {
  const ul = $("pose-list");
  ul.replaceChildren();
  $("pose-panel").hidden = true;
  say(`${label}: ${ps.length} poses. Pick one to edit it.`);
  ul.append(card(document.createTextNode("<"), "ALL SPRITES", () => void list()));
  for (const p of ps) {
    const pair = document.createElement("span");
    pair.style.cssText = "display:flex;gap:6px";
    const o = new Image();
    o.src = api(`/${encodeURIComponent(p.cell)}/orig.png`);
    o.alt = `${p.cell} original`;
    o.loading = "lazy";
    o.style.cssText = "height:128px;image-rendering:pixelated;background:#f0f";
    o.onerror = () => { o.style.visibility = "hidden"; };
    pair.append(o, thumb(p.cell, 128));
    ul.append(card(pair, `${p.cell}: old | new${p.approved ? " · approved" : ""}${p.candidates ? ` · ${p.candidates} tried` : ""}`, () => void openPose(p.cell), { cell: p.cell }));
  }
}

/** The models GENERATE can send a pose to; each ticked makes its own
 *  candidate, side by side. */
const MODELS = ["gpt_image_2", "nano_banana_2.1", "seedream5.5", "gemini_image3.1_flash", "gen4_image", "gen4_image_turbo"];
function modelBoxes() {
  let box = $("pose-models");
  if (box) return box;
  box = document.createElement("span");
  box.id = "pose-models";
  for (const m of MODELS) {
    const l = document.createElement("label");
    l.style.marginRight = "10px";
    const c = document.createElement("input");
    c.type = "checkbox";
    c.value = m;
    c.checked = m === "gpt_image_2";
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

/** The picked candidate drawn at the game's size, standing on the bottom. */
function drawResult(v) {
  const box = $("pose-result");
  const [w, h] = Array.isArray(v.size) ? v.size : [32, 32];
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  c.dataset.size = `${w}x${h}`;
  c.style.width = `${w * 4}px`;
  c.style.height = `${h * 4}px`;
  c.style.imageRendering = "pixelated";
  for (const old of box.querySelectorAll("canvas, #pose-parts-says")) old.remove();
  box.append(c);
  // A pose nobody has picked for yet has "" as its picked: its newest
  // candidate is drawn (with ?? the empty word won, and the figure stayed
  // blank until the pose was approved).
  const sha = picked || v.picked || withPicture(v).at(-1)?.sha256;
  if (!sha) return;
  const img = new Image();
  img.onload = () => {
    const g = c.getContext("2d");
    const k = Math.min(w / img.naturalWidth, h / img.naturalHeight);
    const dw = img.naturalWidth * k, dh = img.naturalHeight * k;
    g.imageSmoothingEnabled = true;
    g.drawImage(img, (w - dw) / 2, h - dh, dw, dh);
    drawParts(v, img, box);
  };
  img.src = api(`/${encodeURIComponent(v.cell)}/${sha}.png`);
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
  c.style.cssText = `width:${w * K}px;height:${h * K}px;image-rendering:pixelated;margin-left:12px`;
  const g = c.getContext("2d", { willReadFrequently: true });
  const k = Math.min(c.width / img.naturalWidth, c.height / img.naturalHeight);
  const dw = img.naturalWidth * k, dh = img.naturalHeight * k;
  g.drawImage(img, (c.width - dw) / 2, c.height - dh, dw, dh);
  const says = document.createElement("div");
  says.id = "pose-parts-says";
  says.style.cssText = "display:block;margin:6px 0";
  try {
    const data = g.getImageData(0, 0, c.width, c.height);
    const r = compose(data.data, c.width, c.height, parts, (v.part_size ?? [32])[0], K);
    data.data.set(r.pixels);
    g.putImageData(data, 0, 0);
    says.textContent = partsWords(parts, r.derived);
    says.dataset.mismatch = r.derived.some((d) => d.mismatch) ? "1" : "";
    if (says.dataset.mismatch) says.style.cssText += ";font-weight:bold;border-left:4px solid #f80;padding-left:6px";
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
    d.style.cssText = "display:block;margin:6px 0;font-weight:bold;border-left:4px solid #f80;padding-left:6px";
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
    ask.style.cssText = "display:block;margin:8px 0;padding:8px;border:2px solid #f80";
    const names = named.map((t) => `@${t}`).join(", ");
    ask.append(`The prompt names ${names}. `);
    const button = (text, then) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = text;
      b.style.marginRight = "8px";
      b.addEventListener("click", then);
      ask.append(b);
      return b;
    };
    button("REMOVE IT AND ITS SENTENCE", () => void changeRefs({ ...body, sentence: true }, gone)).dataset.sentence = "1";
    button("REMOVE IT, KEEP THE SENTENCE", () => void changeRefs({ ...body, sentence: false }, gone));
    button("CANCEL", () => { ask.remove(); if (shown) render(shown); });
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
  $("pose-cell").textContent = `${v.cell}${v.approved ? ": APPROVED, locked" : ""}`;
  // A game picture several poses share is one pose's: the first in the
  // sheet, the only pose whose APPROVE draws it; APPROVE of another leaves
  // it (row shared-picture-has-one-pose).
  $("pose-shared-pictures")?.remove();
  if ((v.shared_pictures ?? []).length) {
    const s = document.createElement("div");
    s.id = "pose-shared-pictures";
    s.style.cssText = "display:block;margin:6px 0";
    s.textContent = "SHARED PICTURES: " + v.shared_pictures.map((x) => {
      const others = x.poses.filter((c) => c !== x.owner).join(", ");
      return x.owner === v.cell
        ? `${x.picture} is this pose's (also in ${others})`
        : `${x.picture} is ${x.owner}'s (this pose's APPROVE leaves it${x.owner_approved ? "" : `; ${x.owner} isn't approved yet`})`;
    }).join("; ");
    $("pose-cell").after(s);
  }
  // A look anchor says so, with the poses that take their look from it
  // (GitHub issue 106).
  $("pose-anchor")?.remove();
  if ($("pose-anchor-ask")?.dataset.cell !== v.cell) $("pose-anchor-ask")?.remove();
  const anchor = anchorWords(v);
  if (anchor) {
    const s = document.createElement("div");
    s.id = "pose-anchor";
    s.style.cssText = "display:block;margin:6px 0";
    s.textContent = anchor;
    $("pose-cell").after(s);
  }
  // An approved pose's recipe: one line that opens all that made its
  // picture, read-only (GitHub issue 114).
  const recipe = recipeOf(v);
  if ($("pose-recipe")?.dataset.of !== `${v.cell} ${recipe?.text ?? ""}`) $("pose-recipe")?.remove();
  if (recipe && !$("pose-recipe")) {
    const d = document.createElement("details");
    d.id = "pose-recipe";
    d.dataset.of = `${v.cell} ${recipe.text}`;
    d.style.cssText = "display:block;margin:6px 0";
    const sum = document.createElement("summary");
    sum.textContent = recipe.line;
    const pre = document.createElement("pre");
    pre.textContent = recipe.text;
    pre.style.whiteSpace = "pre-wrap";
    d.append(sum, pre);
    $("pose-cell").after(d);
  }
  const o = $("pose-original").querySelector("img");
  if (v.original) {
    o.src = `${api(`/${encodeURIComponent(v.cell)}/original.png`)}&t=${Date.now()}`;
    o.hidden = false;
  } else o.hidden = true;
  drawFigureBox(v);
  const p = $("pose-prompt");
  // A character's pose (character-description-in-every-pose): its shared
  // words are its character's, shown here and not edited per pose; the box
  // holds its own pose line alone, and the description is changed once for
  // every pose of the character.
  const ch = v.character_record;
  sharedBox(v);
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
    s.style.cssText = "display:block;margin:6px 0";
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
    f.style.cssText = "display:inline-block;margin:0 10px 0 0;text-align:center;vertical-align:top";
    const i = new Image();
    i.src = `${api(`/${encodeURIComponent(v.cell)}/ref/${encodeURIComponent(t)}`)}&t=${Date.now()}`;
    i.alt = `@${t}`;
    i.style.cssText = "height:160px;image-rendering:pixelated;display:block;margin:0 auto";
    const c = document.createElement("figcaption");
    c.textContent = `@${t}: ${ref.what}`;
    f.append(i, c);
    if (ref.remove) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "pose-ref-remove";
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
  opts.style.cssText = "display:block;margin:8px 0";
  const box = (label, on, key, tags) => {
    const l = document.createElement("label");
    l.style.marginRight = "16px";
    const c = document.createElement("input");
    c.type = "checkbox";
    c.checked = !!on;
    c.disabled = !!v.approved;
    c.addEventListener("change", () => void changeRefs({ [key]: c.checked }, c.checked ? [] : tags));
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
    l.style.marginRight = "16px";
    l.title = mineOwn.why;
    const c = document.createElement("input");
    c.type = "checkbox";
    c.id = "pose-own-on";
    c.checked = mineOwn.on;
    c.disabled = mineOwn.disabled;
    c.addEventListener("change", () => void changeRefs(mineOwn.body(c.checked), c.checked ? [] : mineOwn.tags));
    l.append(c, ` ${mineOwn.label}${mineOwn.why && !v.approved ? ` (${mineOwn.why})` : ""}`);
    opts.append(l);
  }
  refs.after(opts);
  // MATCH THE LOOK OF: another pose's picked result sent as @look. The
  // dropdown chooses one; REMOVE on @look above takes it off.
  const lookable = allPoses.filter((x) => x.cell !== v.cell && mine && x.group === mine.group && (x.candidates ?? 0) > 0);
  if (lookable.length || v.look) {
    const l = document.createElement("label");
    l.style.marginLeft = "16px";
    const sel = document.createElement("select");
    sel.id = "pose-look";
    sel.disabled = !!v.approved;
    sel.append(new Option(v.look ? "no look (the same as REMOVE on @look)" : "no look sent", ""));
    for (const x of lookable) sel.append(new Option(`${x.cell}${x.approved ? " (approved)" : ""}`, x.cell));
    if (v.look && !lookable.some((x) => x.cell === v.look)) sel.append(new Option(v.look, v.look));
    sel.value = v.look ?? "";
    sel.addEventListener("change", () => void (sel.value ? changeRefs({ look: sel.value }) : changeRefs({ look: null }, ["look"])));
    l.append("MATCH THE LOOK OF (its picked result goes as @look): ", sel);
    opts.append(l);
  }
  // THE FACE: a picture in the run's refs folder sent as @face.
  if ((v.ref_files ?? []).length || v.face) {
    const l = document.createElement("label");
    l.style.marginLeft = "16px";
    const sel = document.createElement("select");
    sel.id = "pose-face";
    sel.disabled = !!v.approved;
    sel.append(new Option(v.face ? "no face (the same as REMOVE on @face)" : "no face sent", ""));
    for (const n of v.ref_files ?? []) sel.append(new Option(n, n));
    sel.value = v.face ?? "";
    sel.addEventListener("change", () => void (sel.value ? changeRefs({ face: sel.value }) : changeRefs({ face: null }, ["face"])));
    l.append("THE FACE (a picture in the run's refs folder, sent as @face): ", sel);
    opts.append(l);
  }
  $("pose-more-refs")?.remove();
  if (same.length) {
    const row = document.createElement("div");
    row.id = "pose-more-refs";
    row.style.cssText = "display:block;margin:10px 0;padding:8px;border:1px solid #666";
    const h = document.createElement("div");
    h.textContent = "ADD ANOTHER ORIGINAL POSE AS A REFERENCE: click one to send it too (as @pose_CELL; say in the prompt what it is for), click again to stop";
    h.style.marginBottom = "6px";
    row.append(h);
    for (const x of same) {
      const b = document.createElement("button");
      b.type = "button";
      b.title = chosen.has(x.cell) ? `${x.cell}: sent as @pose_${x.cell}; click to stop sending it` : `send ${x.cell}'s original as @pose_${x.cell}`;
      b.style.cssText = `padding:3px;margin:3px;vertical-align:top;${chosen.has(x.cell) ? "outline:4px solid #ff0" : ""}`;
      const i = new Image();
      i.src = api(`/${encodeURIComponent(x.cell)}/orig.png`);
      i.style.cssText = "height:96px;image-rendering:pixelated;display:block";
      b.append(i, x.cell);
      // One pose added or taken off, by name: never the whole list as
      // this page read it earlier.
      b.disabled = !!v.approved;
      b.addEventListener("click", () => void (chosen.has(x.cell)
        ? changeRefs({ remove_pose: x.cell }, [`pose_${x.cell}`])
        : changeRefs({ add_pose: x.cell })));
      row.append(b);
    }
    opts.after(row);
  }
  modelBoxes();
  fitBox();
  boxSays();
  const ol = $("pose-candidates");
  ol.replaceChildren();
  ol.style.cssText = "list-style:none;padding:0;display:flex;flex-wrap:wrap;gap:10px;align-items:flex-start";
  // The original first, at the same height as every candidate and in the
  // same frame: gp pads the piece it sends, centred, to the output's shape,
  // so a result's figure stands where the original stands in that frame
  // (owner 2026-11-29: side by side, not lined up).
  if (v.original) {
    const li = document.createElement("li");
    const frame = document.createElement("div");
    frame.style.cssText = "height:256px;aspect-ratio:9/16;background:#f0f;display:flex;justify-content:center;align-items:center";
    const img = new Image();
    img.src = api(`/${encodeURIComponent(v.cell)}/original.png`);
    img.style.cssText = "max-height:100%;max-width:100%;image-rendering:pixelated;display:block";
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
  for (const c of v.candidates ?? []) {
    const li = document.createElement("li");
    li.dataset.sha = c.sha256;
    li.dataset.round = c.round;
    li.dataset.model = c.model;
    li.dataset.credits = c.credits;
    li.dataset.outline = c.outline ?? "";
    const t = document.createElement("span");
    t.textContent = candidateWords(c);
    // A candidate `gp theme pose prune` took: its line with no picture,
    // and nothing to pick (GitHub issue 113).
    if (c.pruned) {
      li.dataset.pruned = "1";
      li.title = "Its picture was pruned as older than the approved one. Its prompt is still in the pose's candidates.";
      li.style.cssText = "max-width:200px;font-size:12px;opacity:0.6";
      const gone = document.createElement("div");
      gone.style.cssText = "height:64px;width:96px;border:1px dashed currentColor;display:flex;align-items:center;justify-content:center";
      gone.textContent = "NO PICTURE";
      li.append(gone, t);
      ol.append(li);
      continue;
    }
    li.tabIndex = 0;
    li.classList.toggle("on", c.sha256 === (picked ?? v.picked));
    const img = new Image();
    img.src = api(`/${encodeURIComponent(v.cell)}/${c.sha256}.png`);
    img.alt = `round ${c.round}`;
    img.style.cssText = "height:256px;display:block";
    li.style.cssText = "cursor:pointer;max-width:200px;font-size:12px";
    li.style.outline = c.sha256 === (picked ?? v.picked) ? "3px solid #ff0" : "";
    li.append(img, t);
    li.addEventListener("click", () => { picked = c.sha256; render(shown); });
    ol.append(li);
  }
  drawResult(v);
  const m = v.making;
  $("pose-making").textContent = m?.state === "making" ? "MAKING..." : m?.state === "failed" ? `the last GENERATE failed: ${m.why ?? ""}` : "";
  $("pose-generate").disabled = !!v.approved || m?.state === "making";
  const why = approveWhy(v, picked);
  $("pose-approve").disabled = !!why;
  // UNLOCK opens an approved pose again, to redo it.
  let u = $("pose-unlock");
  if (!u) {
    u = document.createElement("button");
    u.type = "button";
    u.id = "pose-unlock";
    u.textContent = "UNLOCK";
    u.title = "Open this approved pose again to redo it: its history and its picture in the theme stay until you approve another";
    u.addEventListener("click", async () => {
      if (!open) return;
      const r = await post("unlock", {});
      if (r) render(r);
    });
    $("pose-approve").after(u);
  }
  u.hidden = !v.approved;
  // A disabled APPROVE says why beside it (GitHub issue 107: pressed on an
  // approved pose it did nothing and read as broken).
  $("pose-approve-why")?.remove();
  if (why) {
    const w = document.createElement("span");
    w.id = "pose-approve-why";
    w.textContent = why;
    u.after(w);
  }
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
    f.title = v.approved ? "UNLOCK the pose to change its figure box" : "";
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
    l.title = over ? `${c.value} takes ${num(limit)} characters and this prompt has ${num(n)}: shorten it to tick ${c.value}` : "";
  }
  const takes = ticked().filter((m) => limits[m] != null).map((m) => `${m} takes ${num(limits[m])}`);
  const len = $("pose-length");
  len.dataset.n = n;
  len.textContent = [`${num(n)} characters`, ...takes].join(" · ");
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
    pre.style.cssText = "white-space:pre-wrap;opacity:.8;border-left:3px solid #888;padding-left:6px";
    const d = document.createElement("textarea");
    d.id = "pose-description";
    for (const k of ["keydown", "keyup", "keypress"]) d.addEventListener(k, (ev) => ev.stopPropagation());
    const save = document.createElement("button");
    save.type = "button";
    save.id = "pose-description-save";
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
  const q = anchorAsk(shown);
  if (!q) return void go({});
  const ask = document.createElement("div");
  ask.id = "pose-anchor-ask";
  ask.dataset.cell = shown.cell;
  ask.style.cssText = "display:block;margin:8px 0;padding:8px;border:2px solid #f80";
  ask.append(q.question);
  const button = (text, then) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = text;
    b.style.marginRight = "8px";
    b.addEventListener("click", then);
    ask.append(b);
  };
  button(q.yes, () => { ask.remove(); void go(q.body); });
  button(q.no, () => ask.remove());
  at.after(ask);
}

async function fetchPose(cell) {
  const r = await fetch(api(`/${encodeURIComponent(cell)}`));
  return r.json();
}

async function openPose(cell) {
  if ($("pose-box").classList.contains("full")) fullBox(false);
  open = cell;
  picked = null;
  $("pose-ref-ask")?.remove();
  $("pose-anchor-ask")?.remove();
  render(await fetchPose(cell));
}

/** Follows a GENERATE until it ends, then shows its new candidate. */
async function follow(cell) {
  for (;;) {
    await new Promise((r) => setTimeout(r, 1000));
    if (open !== cell) return;
    const v = await fetchPose(cell);
    render(v);
    if (v.making?.state !== "making") return;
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

$("poses-open").addEventListener("click", () => {
  const s = $("poses");
  s.hidden = !s.hidden;
  if (!s.hidden) void list();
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
    if (v) { render(v); void follow(open); }
  });
});
$("pose-original").querySelector("img").addEventListener("load", placeFigureRect);
window.addEventListener("resize", placeFigureRect);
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
  const v = await post("approve", { sha256: picked ?? withPicture(shown).at(-1)?.sha256 });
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
  // A pose opened from the PROMPTS list: the pose editor shown, its list
  // read (the poses of one sprite are known from it), then the pose.
  showPose: async (cell) => {
    $("poses").hidden = false;
    await list();
    await openPose(cell);
    $("pose-panel").scrollIntoView({ block: "start" });
  },
});
