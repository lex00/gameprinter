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
// workspace. It has no buttons, notes or verdict marks: the owner answers in
// words, and the agent enters what they say.
//
// What it decides is in the exported functions, tested on made-up replies in
// pending.test.mjs; start() is the page.

import { poseAddress } from "./pose-refs.js";
import { elementAddress } from "./pose-elements.js";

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

/** The line under the page's head: what waits, by count. */
export function countWords(v) {
  const c = v?.counts ?? {};
  const poses = c.poses ?? 0, elements = c.elements ?? 0;
  if (poses + elements === 0) return "NOTHING WAITS FOR YOUR VERDICT";
  const parts = [];
  if (poses) parts.push(`${plural(poses, "POSE")} (${plural(c.pose_pictures ?? 0, "CANDIDATE")})`);
  if (elements) parts.push(`${plural(elements, "OTHER PICTURE")} (${plural(c.element_pictures ?? 0, "CANDIDATE")})`);
  return `${parts.join(" AND ")} WAIT FOR YOUR VERDICT`;
}

/** `ms` since the epoch as the hour and minute here. */
export function clock(ms) {
  if (!ms) return "";
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Why a pose or an element waits, in the page's words. */
export function whyWords(why) {
  return { open: "NOT APPROVED", look: "HIS LOOK POSE, NOT APPROVED", remade: "MADE AGAIN SINCE ITS APPROVAL" }[why] ?? String(why ?? "").toUpperCase();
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

/** The size a candidate is drawn at for the game: the pose's size in game
 *  pixels, from the route, else from its original at 4 pixels a game pixel. */
export function gameSize(pose, original = null) {
  const [w, h] = pose?.game_size ?? [];
  if (w > 0 && h > 0) return [w, h];
  if (original?.width && original?.height) return [Math.max(1, Math.round(original.width / 4)), Math.max(1, Math.round(original.height / 4))];
  return null;
}

/** A group's head: the character and his bank, or the other pictures, with
 *  how many and when its newest was made. */
export function groupHead(g) {
  const n = g.kind === "elements" ? plural(g.elements?.length ?? 0, "OTHER PICTURE") : plural(g.poses?.length ?? 0, "POSE");
  const who = g.kind === "elements"
    ? "ROOM PIECES AND OTHER PICTURES"
    : g.name ? `${g.name.toUpperCase()}${g.bank == null ? "" : ` · BANK ${g.bank}`}` : "POSES OF NO CHARACTER";
  const at = clock(g.newest_ms);
  return `${who} · ${n}${at ? ` · NEWEST ${at}` : ""}`;
}

/** A group's key on the page: the character's, or the elements'. */
export function groupKey(g) {
  return g.kind === "elements" ? "elements" : `character:${g.name ?? ""}`;
}

/**
 * What the page draws of one group, from its line of api/pending: its head;
 * each pose with its link to the editor, its original, its waiting rounds
 * (label, picture, whether it is there, the cut's words and picture when
 * large) and the approved picture; each element the same with its built
 * output; and the character's approved poses beside it.
 */
export function groupParts(g, theme) {
  const approvedOf = (a, label) => a?.picture ? { label: a.round ? `${label} APPROVED (R${a.round})` : `${label} APPROVED`, picture: a.picture } : null;
  return {
    key: groupKey(g),
    head: groupHead(g),
    poses: (g.poses ?? []).map((p) => ({
      cell: p.cell,
      why: whyWords(p.why),
      editor: poseAddress(theme, p.cell),
      original: p.original,
      gameSize: p.game_size ?? null,
      rounds: (p.items ?? []).map((i) => ({
        label: i.label,
        sha256: i.sha256,
        picture: i.picture,
        there: i.there !== false,
        made: clock(i.made_ms),
        outline: typeof i.outline === "number" ? `OUTLINE ${i.outline.toFixed(2)}` : "",
        cut: cutWords(i.cut) ? { words: cutWords(i.cut), picture: i.cut.picture ?? null } : null,
      })),
      approved: approvedOf(p.approved, p.cell),
    })),
    elements: (g.elements ?? []).map((e) => ({
      id: e.id,
      why: whyWords(e.why),
      editor: elementAddress(theme, e.id),
      rounds: (e.items ?? []).map((i) => ({
        label: i.label,
        sha256: i.sha256,
        picture: i.picture,
        built: i.built,
        there: i.there !== false,
        made: clock(i.made_ms),
      })),
      approved: approvedOf(e.approved, e.id),
    })),
    context: g.kind === "elements" || !(g.context ?? []).length ? null : {
      head: `${(g.name || "his").toUpperCase()}'S APPROVED POSES`,
      poses: g.context.map((c) => ({ cell: c.cell, picture: c.picture, editor: poseAddress(theme, c.cell) })),
    },
  };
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

/** The candidate drawn at the game's size, `GAME_ZOOM` times as large,
 *  pixel for pixel: a canvas of the game's size the picture is shrunk
 *  onto, then enlarged by the page without smoothing. */
function atGameSize(src, size, original) {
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

function drawPose(p) {
  const box = el("div", "pend-pose");
  box.dataset.cell = p.cell;
  const head = el("div", "pend-pose-head");
  const link = el("a", "btn s link", "OPEN IN THE EDITOR");
  link.href = p.editor;
  link.title = "The pose in the pose workspace, where it is made again or approved. Opening changes nothing";
  head.append(el("span", "pend-cell", p.cell), el("span", "tag", p.why), link);
  const row = el("div", "pend-row");
  const original = picture(p.original, `${p.cell}, the original`, "on-key");
  row.append(figure("pend-original", `${p.cell} ORIGINAL`, original));
  for (const r of p.rounds) {
    const f = figure("pend-round", r.label);
    f.dataset.sha = r.sha256;
    f.append(r.there ? picture(r.picture, r.label, "on-key") : el("p", "pend-gone", "ITS PICTURE IS NOT HERE"));
    const said = [r.made && `MADE ${r.made}`, r.outline].filter(Boolean).join(" · ");
    if (said) f.append(el("p", "pend-said", said));
    if (r.there) f.append(atGameSize(r.picture, p.gameSize, original));
    if (r.cut) {
      f.append(el("p", "pend-cut", r.cut.words));
      if (r.cut.picture) f.append(picture(r.cut.picture, `${r.label}, what the paste would cut`, "pend-cut-pic"));
    }
    row.append(f);
  }
  if (p.approved) {
    const img = picture(p.approved.picture, p.approved.label, "on-key");
    const f = figure("pend-approved", p.approved.label, img);
    const small = atGameSize(p.approved.picture, p.gameSize, original);
    img.onerror = () => { img.replaceWith(el("p", "pend-gone", "THE APPROVED PICTURE IS NOT IN THIS RUN")); small.remove(); };
    f.append(small);
    row.append(f);
  }
  box.append(head, row);
  return box;
}

function drawElement(e) {
  const box = el("div", "pend-pose pend-element");
  box.dataset.element = e.id;
  const head = el("div", "pend-pose-head");
  const link = el("a", "btn s link", "OPEN IN THE EDITOR");
  link.href = e.editor;
  link.title = "The picture in the pose workspace, where it is made again or approved. Opening changes nothing";
  head.append(el("span", "pend-cell", e.id), el("span", "tag", e.why), link);
  const row = el("div", "pend-row");
  for (const r of e.rounds) {
    const f = figure("pend-round", r.label);
    f.dataset.sha = r.sha256;
    f.append(r.there ? picture(r.picture, r.label, "on-key") : el("p", "pend-gone", "ITS PICTURE IS NOT HERE"));
    if (r.made) f.append(el("p", "pend-said", `MADE ${r.made}`));
    const built = picture(r.built, `${r.label} as its steps build it`, "pend-built");
    built.onerror = () => built.remove();
    f.append(built);
    row.append(f);
  }
  if (e.approved) row.append(figure("pend-approved", e.approved.label, picture(e.approved.picture, e.approved.label)));
  box.append(head, row);
  return box;
}

function drawGroup(g, theme) {
  const parts = groupParts(g, theme);
  const s = el("section", "pend-group panel");
  s.dataset.key = parts.key;
  s.append(el("h3", "pend-head", parts.head));
  const body = el("div", "pend-body");
  const poses = el("div", "pend-poses");
  for (const p of parts.poses) poses.append(drawPose(p));
  for (const e of parts.elements) poses.append(drawElement(e));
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
  s.append(body);
  return s;
}

/** The page: asks the route now and every `EVERY_MS` while it is seen, and
 *  draws the groups again only when the list changed, so a picture shown
 *  is not loaded again. */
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
  let last = "";
  const ask = async () => {
    let r, text;
    try {
      r = await fetch(`api/pending?look=${encodeURIComponent(theme)}`);
      text = await r.text();
    } catch (e) {
      $("pending-says").textContent = `The list couldn't be read: ${e.message ?? e}. It is asked again in a few seconds.`;
      return;
    }
    if (text === last) return;
    last = text;
    let v;
    try { v = JSON.parse(text); } catch (e) { v = { error: text }; }
    if (!r.ok || v.error) { $("pending-says").textContent = v.error ?? `api/pending: ${r.status}`; return; }
    $("pending-says").textContent = `${countWords(v)}. THE NEWEST ON TOP. SAY YOUR VERDICT TO YOUR AGENT BY THE LABELS.`;
    const list = $("pending-groups");
    list.replaceChildren(...(v.groups ?? []).map((g) => drawGroup(g, theme)));
  };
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
