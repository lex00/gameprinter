// A pose's candidate changed by hand in the pose workspace, with no call
// (GitHub issue 142): NUDGE, UPLOAD, EDIT IN and MARK beside the bar's
// GENERATE and APPROVE. Each button calls the gp command of its name
// through the pose's route (api/poses/CELL/nudge, upload, pixel-edit,
// pixel-back, marks), so an agent does the same with `gp theme picture
// nudge|upload|edit|edited|mark`. Every result is a new candidate with an
// origin (nudge, uploaded, edited) and nothing is approved; MARK keeps a
// request for changes whose words the pose's next call sends.

const $ = (id) => document.getElementById(id);

/** How a candidate was made by hand, in a word for its tile, or "". */
export function handWord(c) {
  if (c?.origin === "nudge") return "NUDGED";
  if (c?.origin === "uploaded") return "UPLOADED";
  if (c?.origin === "edited") return `EDITED${c.file ? ` IN ${c.file.toUpperCase()}` : ""}`;
  return "";
}

/** A candidate's nudge, the whole of it from its source: its one nudge
 *  step, else none. */
export function nudgeOf(c) {
  const s = c?.origin === "nudge" ? (c.step ?? []).find((x) => x.op === "nudge") : null;
  return { by: [...(s?.by ?? [0, 0])], scale: s?.scale ?? 100 };
}

/** One press of a nudge button in the candidate picture's own pixels: one
 *  game pixel of the pose (`size`, the pose in game pixels) as the stage
 *  fits the picture (`natural`, its size), at least one. */
export function nudgeStep(size, natural) {
  const [w, h] = size ?? [0, 0];
  const [nw, nh] = natural ?? [0, 0];
  if (!w || !h || !nw || !nh) return 1;
  const k = Math.min(w / nw, h / nh);
  return Math.max(1, Math.round(1 / k));
}

/** The scale one SMALLER or BIGGER press takes off or puts on, in percent. */
export const SCALE_STEP = 2;

/** The whole nudge a press makes of candidate `c`'s: `what` is left,
 *  right, up, down, smaller, bigger or reset. */
export function pressed(c, what, step) {
  const n = nudgeOf(c);
  if (what === "left") n.by[0] -= step;
  else if (what === "right") n.by[0] += step;
  else if (what === "up") n.by[1] -= step;
  else if (what === "down") n.by[1] += step;
  else if (what === "smaller") n.scale = Math.max(25, n.scale - SCALE_STEP);
  else if (what === "bigger") n.scale = Math.min(400, n.scale + SCALE_STEP);
  else if (what === "reset") return { by: [0, 0], scale: 100 };
  return n;
}

/** The line under the nudge buttons, in the pose's game pixels. */
export function nudgeSays(c, step) {
  if (!c) return "Pick a candidate to nudge it.";
  const n = nudgeOf(c);
  if (n.by[0] === 0 && n.by[1] === 0 && n.scale === 100) {
    return `A press moves round ${c.round} one game pixel, or scales it ${SCALE_STEP}%: each is a new candidate, made with no call.`;
  }
  const g = (v) => (v % step === 0 ? String(v / step) : (v / step).toFixed(1));
  const side = (v, neg, pos) => (v ? `${g(Math.abs(v))} ${v < 0 ? neg : pos}` : "");
  const moved = [side(n.by[0], "left", "right"), side(n.by[1], "up", "down")].filter(Boolean).join(" and ");
  return `Round ${c.round} is its source nudged${moved ? ` ${moved} (game pixels)` : ""}${n.scale !== 100 ? ` at ${n.scale}%` : ""}. A press makes another candidate from the same source.`;
}

/** A point of the mark view (`clientX`, `clientY`) in the candidate's own
 *  pixels, given the view's box on the page and the picture's size. */
export function toPicture(x, y, rect, natural) {
  const [nw, nh] = natural;
  const px = Math.floor(((x - rect.left) * nw) / Math.max(1, rect.width));
  const py = Math.floor(((y - rect.top) * nh) / Math.max(1, rect.height));
  return [Math.max(0, Math.min(nw - 1, px)), Math.max(0, Math.min(nh - 1, py))];
}

/** A drag from `a` to `b` (picture pixels) as a mark: a point when it
 *  moved less than `slop` pixels, else a box. */
export function markOf(a, b, slop = 3) {
  const w = Math.abs(b[0] - a[0]), h = Math.abs(b[1] - a[1]);
  if (w < slop && h < slop) return { at: [a[0], a[1]] };
  return { box: [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(1, w), Math.max(1, h)] };
}

/** The body MARK's SEND posts: the marks numbered in order, each a point
 *  or a box with its note. */
export function marksBody(sha, marks, words = "") {
  return { sha256: sha, marks: marks.map((m) => ({ ...(m.at ? { at: m.at } : { box: m.box }), note: m.note })), words };
}

/** One mark in words, for the list under the view. */
export function markWords(m, i) {
  const at = m.at ? `at ${m.at[0]},${m.at[1]}` : `the box ${m.box[0]},${m.box[1]} ${m.box[2]} by ${m.box[3]}`;
  return `${i + 1}. ${at}: ${m.note}`;
}

/** The line that says what the pose's next call adds, from its open
 *  request (the route's `mark_request`), or "". */
export function openSays(v) {
  const m = v?.mark_request;
  if (!m?.request) return "";
  const n = m.request.marks?.length ?? 0;
  return `THE NEXT CALL ALSO SENDS ${n} MARK${n === 1 ? "" : "S"} FROM ROUND ${m.request.pictures?.[0]?.round ?? "?"}:${m.words}`;
}

// The workspace's own state for this module.
let ctx = null;
let marking = { on: false, marks: [], down: null, natural: [0, 0], sha: null, sized: null };
let trip = null; // the folder EDIT IN wrote, for BRING IT BACK
let busy = false;

function button(id, text, title, kind = "btn quiet") {
  const b = document.createElement("button");
  b.type = "button";
  b.id = id;
  b.className = kind;
  b.textContent = text;
  b.title = title;
  return b;
}

/** The bar's group and the mark view, made once, beside the bar's own
 *  controls (not inside them). */
function build() {
  if ($("pose-hand")) return;
  const g = document.createElement("span");
  g.id = "pose-hand";
  g.setAttribute("role", "group");
  g.setAttribute("aria-label", "Change the picked candidate by hand, with no call");
  const nudge = button("pose-nudge-open", "NUDGE", "Shows the nudge buttons for the picked candidate: each press is a new candidate, moved one game pixel or scaled, made with no call (gp theme picture nudge)");
  nudge.setAttribute("aria-expanded", "false");
  const upload = button("pose-upload", "UPLOAD", "Keeps a PNG of yours as a new candidate of this pose, with no call (gp theme picture upload). Nothing is approved");
  const file = document.createElement("input");
  file.type = "file";
  file.accept = "image/png";
  file.id = "pose-upload-file";
  file.hidden = true;
  const editor = document.createElement("select");
  editor.id = "pose-editor-pick";
  editor.className = "field";
  editor.setAttribute("aria-label", "The pixel editor EDIT IN opens");
  for (const e of ["pixelorama", "aseprite", "libresprite"]) editor.append(new Option(e.toUpperCase(), e));
  const edit = button("pose-edit-in", "EDIT IN", "Writes the picked candidate for the pixel editor beside it and opens it there when it is installed (gp theme picture edit --open). Save it over itself, then BRING IT BACK");
  const back = button("pose-edit-back", "BRING IT BACK", "Keeps the picture you saved in the editor as a new candidate, with no call (gp theme picture edited)");
  back.hidden = true;
  const mark = button("pose-mark-open", "MARK", "Marks the picked candidate: a click is a numbered point, a drag a box, each with a note. SEND keeps them as a request for changes that the pose's next call sends (gp theme picture mark)");
  mark.setAttribute("aria-expanded", "false");
  g.append(nudge, upload, file, edit, editor, back, mark);
  $("pose-bar").append(g);
  // The nudge row and the mark view, under the stage.
  const row = document.createElement("div");
  row.id = "pose-nudge";
  row.hidden = true;
  row.append(...[["left", "LEFT"], ["right", "RIGHT"], ["up", "UP"], ["down", "DOWN"], ["smaller", "SMALLER"], ["bigger", "BIGGER"], ["reset", "RESET"]].map(([what, word]) => {
    const b = button(`pose-nudge-${what}`, word, what === "reset" ? "Goes back to the candidate the nudges are made from. No call is made" : `A new candidate, the picked one ${what === "smaller" || what === "bigger" ? `scaled ${SCALE_STEP}% ${what}` : `moved one game pixel ${what}`}. No call is made`);
    b.dataset.nudge = what;
    return b;
  }));
  const says = document.createElement("p");
  says.id = "pose-nudge-says";
  row.append(says);
  const view = document.createElement("div");
  view.id = "pose-mark-panel";
  view.hidden = true;
  const c = document.createElement("canvas");
  c.id = "pose-mark-view";
  c.className = "px";
  c.title = "Click for a numbered point, drag for a box; each asks for its note";
  const list = document.createElement("ol");
  list.id = "pose-mark-list";
  const words = document.createElement("input");
  words.type = "text";
  words.id = "pose-mark-words";
  words.className = "field";
  words.placeholder = "Words for the whole picture (if any)";
  const send = button("pose-mark-send", "SEND", "Keeps these marks as a request for changes: the pose's next call sends their words after its prompt. No call is made now", "btn");
  const clear = button("pose-mark-clear", "TAKE BACK", "Takes the open request back: the next call sends no marks");
  view.append(c, list, words, send, clear);
  const open = document.createElement("p");
  open.id = "pose-marks-open";
  open.className = "pose-line";
  open.hidden = true;
  $("pose-stage").after(row, view, open);
  for (const k of ["keydown", "keyup", "keypress"]) words.addEventListener(k, (ev) => ev.stopPropagation());
  wire();
}

function say(text) { ctx.says(text); }

/** The picked candidate of the pose shown, or null. */
function pickedOne() {
  const v = ctx.shown();
  const sha = ctx.picked();
  return (v?.candidates ?? []).find((c) => c.sha256 === sha && !c.pruned) ?? null;
}

async function send(what, body, words) {
  if (busy) return null;
  busy = true;
  draw();
  try {
    const v = await ctx.post(what, body);
    if (!v) return null;
    if (v.hand?.candidate) ctx.pick(v.hand.candidate);
    ctx.render(v);
    if (v.hand?.says) say(v.hand.says.trim().split("\n").pop());
    else if (words) say(words);
    return v;
  } finally { busy = false; draw(); }
}

function wire() {
  $("pose-nudge-open").addEventListener("click", () => {
    const on = $("pose-nudge").hidden;
    $("pose-nudge").hidden = !on;
    $("pose-nudge-open").setAttribute("aria-expanded", String(on));
    draw();
  });
  for (const b of $("pose-nudge").querySelectorAll("button[data-nudge]")) {
    b.addEventListener("click", () => {
      const c = pickedOne();
      if (!c) return;
      const n = pressed(c, b.dataset.nudge, step());
      void send("nudge", { sha256: c.sha256, ...n });
    });
  }
  $("pose-upload").addEventListener("click", () => $("pose-upload-file").click());
  $("pose-upload-file").addEventListener("change", (ev) => {
    const f = ev.target.files?.[0];
    ev.target.value = "";
    if (!f) return;
    const r = new FileReader();
    r.onload = () => void send("upload", { png: String(r.result), name: f.name });
    r.readAsDataURL(f);
  });
  $("pose-edit-in").addEventListener("click", async () => {
    const c = pickedOne();
    if (!c) return;
    const v = await send("pixel-edit", { sha256: c.sha256, editor: $("pose-editor-pick").value });
    if (v?.hand?.dir) {
      trip = { dir: v.hand.dir, cell: ctx.open() };
      say(`${v.hand.opened}. Save it over itself, then BRING IT BACK.`);
      draw();
    }
  });
  $("pose-edit-back").addEventListener("click", async () => {
    if (!trip) return;
    const v = await send("pixel-back", { dir: trip.dir });
    if (v) { trip = null; draw(); }
  });
  $("pose-mark-open").addEventListener("click", () => {
    marking.on = !marking.on;
    marking.marks = [];
    $("pose-mark-open").setAttribute("aria-expanded", String(marking.on));
    draw();
  });
  const c = $("pose-mark-view");
  c.addEventListener("pointerdown", (ev) => {
    marking.down = toPicture(ev.clientX, ev.clientY, c.getBoundingClientRect(), marking.natural);
    c.setPointerCapture?.(ev.pointerId);
  });
  c.addEventListener("pointerup", (ev) => {
    if (!marking.down) return;
    const m = markOf(marking.down, toPicture(ev.clientX, ev.clientY, c.getBoundingClientRect(), marking.natural));
    marking.down = null;
    const note = (window.prompt(`Mark ${marking.marks.length + 1}: what should change here?`, "") ?? "").trim();
    if (!note) return;
    marking.marks.push({ ...m, note });
    draw();
  });
  $("pose-mark-send").addEventListener("click", async () => {
    const words = $("pose-mark-words").value.trim();
    if (!marking.sha || (!marking.marks.length && !words)) return;
    const v = await send("marks", marksBody(marking.sha, marking.marks, words));
    if (v) { marking.marks = []; $("pose-mark-words").value = ""; marking.on = false; draw(); }
  });
  $("pose-mark-clear").addEventListener("click", () => void send("marks", { clear: true }, "The request is taken back: the next call sends no marks."));
}

/** One game pixel in the picked candidate's own pixels. */
function step() {
  const v = ctx.shown();
  return nudgeStep(v?.size, marking.natural[0] ? marking.natural : null);
}

/** Draws the group's state for the pose shown and its picked candidate. */
function draw() {
  if (!ctx || !$("pose-hand")) return;
  const v = ctx.shown();
  const c = pickedOne();
  const locked = !!v?.approved;
  const making = v?.making?.state === "making";
  const off = locked || making || busy;
  for (const id of ["pose-nudge-open", "pose-edit-in", "pose-mark-open"]) $(id).disabled = off || !c;
  $("pose-upload").disabled = off;
  $("pose-edit-back").hidden = !trip || trip.cell !== ctx.open();
  $("pose-edit-back").disabled = off;
  if (locked) $("pose-hand").title = "This pose is approved and locked: UNLOCK it to change a candidate by hand";
  else $("pose-hand").removeAttribute("title");
  for (const b of $("pose-nudge").querySelectorAll("button")) b.disabled = off || !c || (b.dataset.nudge === "reset" && c?.origin !== "nudge");
  $("pose-nudge-says").textContent = nudgeSays(c, step());
  if (locked || !c) { $("pose-nudge").hidden = true; marking.on = false; }
  // The open request, and the mark view.
  const o = openSays(v);
  $("pose-marks-open").hidden = !o;
  $("pose-marks-open").textContent = o;
  $("pose-mark-clear").hidden = !o;
  $("pose-mark-panel").hidden = !marking.on;
  if (!marking.on || !c) return;
  if (marking.sha !== c.sha256) { marking.sha = c.sha256; marking.marks = []; }
  const view = $("pose-mark-view");
  const img = new Image();
  img.onload = () => {
    marking.natural = [img.naturalWidth, img.naturalHeight];
    view.width = img.naturalWidth;
    view.height = img.naturalHeight;
    const g = view.getContext("2d");
    g.drawImage(img, 0, 0);
    const css = getComputedStyle(view);
    g.strokeStyle = css.getPropertyValue("--pick").trim() || css.color;
    g.fillStyle = g.strokeStyle;
    g.lineWidth = Math.max(1, Math.round(img.naturalWidth / 128));
    g.font = `bold ${Math.max(10, Math.round(img.naturalWidth / 16))}px sans-serif`;
    marking.marks.forEach((m, i) => {
      const [x, y] = m.at ?? m.box;
      if (m.box) g.strokeRect(m.box[0], m.box[1], m.box[2], m.box[3]);
      else { g.beginPath(); g.arc(x, y, g.lineWidth * 3, 0, 2 * Math.PI); g.stroke(); }
      g.fillText(String(i + 1), x + g.lineWidth * 3, y - g.lineWidth * 2);
    });
  };
  img.src = ctx.api(`/${encodeURIComponent(v.cell)}/${c.sha256}.png`);
  $("pose-mark-list").replaceChildren(...marking.marks.map((m, i) => {
    const li = document.createElement("li");
    li.textContent = markWords(m, i);
    const x = button(`pose-mark-x-${i}`, "REMOVE", "Takes this mark off; the others are numbered again", "btn s quiet");
    x.addEventListener("click", () => { marking.marks.splice(i, 1); draw(); });
    li.append(x);
    return li;
  }));
}

/** The workspace's hooks: `api`, `shown` (the pose's last reply), `open`
 *  (its cell), `picked` (the picked candidate's sha256), `pick(sha)`,
 *  `post(what, body)`, `render(v)` and `says(text)`. */
export function init(hooks) {
  ctx = hooks;
  build();
}

/** Called after each render of a pose. */
export function render() {
  if (!ctx) return;
  // A candidate's picture size is read again for the step.
  const c = pickedOne();
  if (c && marking.sized !== c.sha256) {
    marking.sized = c.sha256;
    const img = new Image();
    img.onload = () => { marking.natural = [img.naturalWidth, img.naturalHeight]; draw(); };
    img.src = ctx.api(`/${encodeURIComponent(ctx.open())}/${c.sha256}.png`);
  }
  draw();
}
