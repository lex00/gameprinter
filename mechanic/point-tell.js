// Point and tell on the screen page (GitHub issue 211; docs/mechanic-page.md,
// "Point and tell"), ported from the editor's editor/src/point.ts: the
// person pauses, clicks a spot or drags a box on a screen, sees what is
// there in plain words and says what is wrong. The report names the asset
// under the pointer (its kind, its picture, a theme's art file) as the
// model's frame says it (preview.js's `under`), so no agent guesses which
// picture the words are about. The DOM-free parts are here so node tests
// them (point-tell.test.mjs).

import { poseAddress } from "./pose-refs.js";

/** T starts pointing; Esc puts it away. */
export const POINT_KEY = "KeyT";

/** A click is a box this big around the spot, in game pixels: about one
 * level cell. */
export const CLICK = 16;

/** A drag shorter than this, in game pixels, is a click. */
export const CLICK_SLOP = 3;

/** The quick choices, as the editor's point and tell has them. */
export const CHOICES = [
  { key: "missing", words: "this is missing" },
  { key: "position", words: "wrong position" },
  { key: "look", words: "wrong look" },
  { key: "sound", words: "wrong sound" },
  { key: "react", words: "should react when I hit it" },
];

/** How many frames before the pointed one the clip of the play starts. */
export const LEAD_FRAMES = 300;

/** Where a pointer is on a canvas `w` by `h`, from where the canvas is
 * drawn on the page (its bounding box `r`). The picture keeps its shape
 * in the box (full screen draws it with object-fit: contain), so a box of
 * another shape has bars beside or above it that are no part of it. */
export function screenPoint(clientX, clientY, r, w, h) {
  const s = Math.min(Math.max(1, r.width) / w, Math.max(1, r.height) / h);
  const [pw, ph] = [w * s, h * s];
  const left = r.left + (r.width - pw) / 2;
  const top = r.top + (r.height - ph) / 2;
  const x = Math.floor(((clientX - left) / pw) * w);
  const y = Math.floor(((clientY - top) / ph) * h);
  return { x: Math.max(0, Math.min(w - 1, x)), y: Math.max(0, Math.min(h - 1, y)) };
}

/** The box from a drag's two ends on a canvas `w` by `h`, in whole canvas
 * pixels; a click is a CLICK-sized box around the spot. `unit` is the
 * canvas pixels to a game pixel (a theme drawn large has more). */
export function boxFrom(a, b, w, h, unit = 1) {
  const slop = CLICK_SLOP * unit;
  if (Math.abs(a.x - b.x) < slop && Math.abs(a.y - b.y) < slop) {
    const c = Math.round(CLICK * unit);
    const x = Math.max(0, Math.min(w - c, a.x - c / 2));
    const y = Math.max(0, Math.min(h - c, a.y - c / 2));
    return { x: Math.round(x), y: Math.round(y), w: Math.min(c, w), h: Math.min(c, h) };
  }
  const x = Math.max(0, Math.min(a.x, b.x));
  const y = Math.max(0, Math.min(a.y, b.y));
  return { x, y, w: Math.min(w, Math.max(a.x, b.x) + 1) - x, h: Math.min(h, Math.max(a.y, b.y) + 1) - y };
}

/** A box on a screen as fractions of the model's canvas, `[x, y, w, h]`.
 * The model alone fills its screen (`visible` null); beside the original
 * the model's picture is in the board's place `visible` ([left, top,
 * width, height] of the screen), as the page draws it. */
export function modelFraction(box, sw, sh, visible = null) {
  const [vl, vt, vw, vh] = visible ?? [0, 0, sw, sh];
  const clamp = (n) => Math.max(0, Math.min(1, n));
  const x = clamp((box.x - vl) / vw);
  const y = clamp((box.y - vt) / vh);
  return [x, y, clamp((box.x + box.w - vl) / vw) - x, clamp((box.y + box.h - vt) / vh) - y];
}

/** Which game a box is on: the original or the model beside it, both one
 * over the other (ON TOP, DIFFERENCE), or the model alone. */
export function sideOf(view, canvasId) {
  if (view === "side") return canvasId === "b" ? "model" : "original";
  if (view === "solo") return "model";
  return "both";
}

/** What is under the box (the model frame's `under` answer), as the
 * report names it: one thing a body, topmost and nearest first, with its
 * kind, its picture's file and a theme's art file over it; else the art
 * drawn there; else nothing. */
export function underThings(u) {
  const out = [];
  for (const h of u?.hits ?? []) {
    out.push({ what: "body", kind: h.kind ?? null, picture: h.picture ?? null, art: h.art ?? null, body: h.body, x: h.x, y: h.y });
  }
  if (!out.length) for (const a of u?.art ?? []) out.push({ what: "art", art: a.file });
  return out;
}

/** The plain words for what the pointer is on. */
export function underWords(things) {
  const t = things?.[0];
  if (!t) return "nothing the model draws there (the level or the background)";
  const pic = t.art ?? t.picture;
  if (t.kind && pic) return `the ${t.kind} (${pic})`;
  if (t.kind) return `the ${t.kind}`;
  return pic ? `the picture ${pic}` : "something the model draws";
}

/** The words of a quick choice. */
export function choiceWords(key) {
  return CHOICES.find((c) => c.key === key)?.words;
}

/** Where the clip of the live play up to frame `frame` starts. */
export function clipStart(frame, lead = LEAD_FRAMES) {
  return Math.max(0, frame - lead);
}

/** What POST api/report takes: the words, the box, what is under it and
 * where the person was. `link` holds the frame's way back: the live
 * play's `path`, `start` and `inputs`, the clip shown, or the model's
 * frames from its start. */
export function reportBody({ words, choice, box, under, view, side, pictures, frame, modelFrame, link = {} }) {
  return {
    words: String(words ?? "").trim(),
    choice: choice ?? null,
    box: [box.x, box.y, box.w, box.h],
    under,
    view,
    side,
    pictures,
    frame: Number.isFinite(frame) ? frame : null,
    model_frame: Number.isFinite(modelFrame) ? modelFrame : null,
    ...link,
  };
}

/** The words of the ask beside REPORT IT, as the editor's point and tell
 * has them (editor/src/point.ts ASK_WORDS). */
export const ASK_WORDS = "what is this?";

/** WHAT IS THIS?: the person's question about the box, as the editor's
 * point and tell asks it (editor/src/point.ts questionInput), for gp
 * serve's `POST /api/capture/GAME/input`. It becomes the person's turn in
 * the open mechanic's talk with `point.ask` "explain", and the server
 * names the `gp element explain` call that answers it (serve/edits.rs).
 * `recording` is the corpus clip shown, else null; `box` is in game pixels. */
export function askInput({ recording, frame, box, side, things, modelFrame }) {
  const rect = { x: box.x, y: box.y, w: box.w, h: box.h };
  return {
    v: 1,
    actor: "person",
    kind: "request",
    text: ASK_WORDS,
    data: {
      ask: "explain",
      side,
      frame: Number.isFinite(frame) ? frame : null,
      recording: recording ?? null,
      choice: null,
      label: null,
      rect,
      point: { rect, things: things ?? [], model_frame: Number.isFinite(modelFrame) ? modelFrame : null },
    },
  };
}

/** A report row's workspace (a quest-log row with `report`): the pose
 * workspace of the theme whose pictures were reported (the row's `look`),
 * with the actor's poses unfolded when the report names one. Null for a
 * report on the game's own pictures, which no workspace edits. */
export function reportWorkspace(row) {
  if (!row?.report || !row.look) return null;
  const actor = row.asset?.actor ?? null;
  return `screen.html${poseAddress(row.look, null, false, actor ? { actor } : {})}`;
}

/** Whether a report row's report is open or closed: closed once its row
 * is done (play_report.rs closes the report file then too); null for a
 * row that is no report. */
export function reportState(row) {
  if (!row?.report) return null;
  return row.status === "done" ? "closed" : "open";
}
