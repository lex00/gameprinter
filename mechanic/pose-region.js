// EDIT A REGION (GitHub issue 265): the owner marks the place of a pose's
// picture that is wrong, says what it should show, and one paid call
// changes that place and leaves the rest. It is `gp theme pose edit` from
// the page: the boxes dragged on the picture are its --box, the words its
// --words, and the route (api/poses/CELL/edit) runs that command. CHECK
// first asks with `dry_run`: the cost, and the picture with the region
// tinted as the model will be told it, with the part the game draws through
// left out. MAKE · 1 CALL · PAID is the owner's yes to that cost. Each result waits as a
// new round on the pending page; nothing is approved here.
//
// The region is marked on the picture, never said in words of left and
// right (the owner, 2026-12-15, after "his right hand" was taken for the
// wrong hand twice: a lettered picture settled it). Each box is lettered
// A, B, C on the picture, and the words may name the letters' places.
//
// What it decides is in the exported functions, tested in
// pose-region.test.mjs; openRegionTool() is the page.

/** The most boxes one edit takes. */
export const MOST_BOXES = 6;
/** The results a call may be asked for from the page. */
export const COUNTS = [1, 2, 3, 4];

/** A drag on the shown picture as a box in the picture's own pixels:
 *  [x, y, w, h], inside the picture, or null for a drag too small to be
 *  meant (under 4 shown pixels either way). `shown` and `natural` are
 *  {w, h}; the points are in shown pixels from the picture's top left. */
export function boxFromDrag(a, b, shown, natural) {
  if (!shown?.w || !shown?.h || !natural?.w || !natural?.h) return null;
  const clamp = (v, most) => Math.min(Math.max(v, 0), most);
  const x0 = clamp(Math.min(a.x, b.x), shown.w), x1 = clamp(Math.max(a.x, b.x), shown.w);
  const y0 = clamp(Math.min(a.y, b.y), shown.h), y1 = clamp(Math.max(a.y, b.y), shown.h);
  if (x1 - x0 < 4 || y1 - y0 < 4) return null;
  const sx = natural.w / shown.w, sy = natural.h / shown.h;
  const x = Math.floor(x0 * sx), y = Math.floor(y0 * sy);
  const w = Math.max(1, Math.min(natural.w - x, Math.ceil((x1 - x0) * sx)));
  const h = Math.max(1, Math.min(natural.h - y, Math.ceil((y1 - y0) * sy)));
  return [x, y, w, h];
}

/** A box of the picture's pixels as CSS for the shown picture:
 *  {left, top, width, height} in shown pixels. */
export function shownBox(box, shown, natural) {
  const sx = shown.w / natural.w, sy = shown.h / natural.h;
  return { left: box[0] * sx, top: box[1] * sy, width: box[2] * sx, height: box[3] * sy };
}

/** The letter of the n-th box: A, B, C. */
export function letter(n) {
  return String.fromCharCode(65 + n);
}

/** What the route is sent. `approved` is whether the pose is approved:
 *  the press on the owner's page is then their word to make it again. */
export function editBody({ sha256, boxes, words, count, palette, approved }, dryRun) {
  const body = { sha256, boxes, words: words.trim(), count, dry_run: dryRun === true, redo: approved === true };
  if (palette) body.palette = palette;
  return body;
}

/** Why the form can't be sent yet, or "" when it can. */
export function notReady({ boxes, words }) {
  if (!boxes.length) return "DRAG A BOX OVER THE PLACE TO CHANGE";
  if (!words.trim()) return "SAY WHAT THAT PLACE SHOULD SHOW";
  return "";
}

/** What a dry run's reply says of the cost. */
export function costWords(v, count) {
  const credits = v?.credits;
  if (typeof credits !== "number") return "";
  return `${credits} CREDIT${credits === 1 ? "" : "S"} FOR ${count} RESULT${count === 1 ? "" : "S"} ON ${String(v.model ?? "").toUpperCase()}. THE YELLOW IS WHAT MAY CHANGE.`;
}

/** What a made edit's reply says. */
export function madeWords(v) {
  const rounds = (v?.kept ?? v?.rounds ?? []).map((k) => `R${k.round}`);
  if (!rounds.length) return (v?.says ?? "MADE").trim().split("\n").slice(-2).join(" ");
  return `MADE ${rounds.join(", ")}. ${rounds.length === 1 ? "IT WAITS" : "THEY WAIT"} BELOW FOR YOUR VERDICT.`;
}

// The page ---------------------------------------------------------------

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

/** Opens the tool over the page for one picture of a pose.
 *  {theme, cell, sha256, picture, label, approved, onMade}. */
export function openRegionTool(o) {
  document.querySelector(".region-tool")?.remove();
  const state = { boxes: [], words: "", count: 2, checked: null, busy: false };
  const back = el("div", "region-tool");
  const pane = el("div", "region-pane");
  back.append(pane);
  const head = el("h3", "region-head", `EDIT A REGION OF ${o.label}`);
  const how = el("p", "region-how", "Drag a box over each place that is wrong. Say what each place should show, by where it is in the picture. The rest of the picture stays as it is.");
  const stage = el("div", "region-stage");
  const img = el("img", "region-pic on-key");
  img.src = o.picture;
  img.alt = `${o.label}, to mark`;
  img.draggable = false;
  const marks = el("div", "region-marks");
  stage.append(img, marks);
  const words = el("textarea", "region-words");
  words.rows = 4;
  words.placeholder = "At the left side of the can: the tips of four fingers wrapping around its edge. At the right side: his thumb.";
  words.setAttribute("aria-label", "What the marked place should show");
  const row = el("div", "region-row");
  const count = el("select", "region-count");
  count.title = "How many results the one call makes: each is a round to pick from";
  for (const n of COUNTS) { const op = el("option", null, `${n} RESULT${n === 1 ? "" : "S"}`); op.value = String(n); op.selected = n === state.count; count.append(op); }
  const clear = el("button", "btn s", "CLEAR BOXES");
  const check = el("button", "btn s", "CHECK THE REGION AND COST");
  const make = el("button", "btn s paid region-make", "MAKE · 1 CALL · PAID");
  const close = el("button", "btn s", "CLOSE");
  for (const b of [clear, check, make, close]) b.type = "button";
  check.title = "Shows what may change, tinted, and what the call would cost. Makes no call";
  make.title = "One paid call: your press is the yes to the cost shown. Each result waits as a new round; nothing is approved";
  row.append(count, clear, check, make, close);
  const says = el("p", "region-says");
  says.setAttribute("aria-live", "polite");
  const shown = el("img", "region-preview on-key");
  shown.alt = "The region as the model is told it";
  shown.hidden = true;
  pane.append(head, how, stage, words, row, says, shown);
  document.body.append(back);

  const sizes = () => ({ shown: { w: img.clientWidth, h: img.clientHeight }, natural: { w: img.naturalWidth, h: img.naturalHeight } });
  const draw = () => {
    const { shown: s, natural: n } = sizes();
    marks.replaceChildren(...state.boxes.map((b, i) => {
      const m = el("div", "region-mark");
      const c = shownBox(b, s, n);
      Object.assign(m.style, { left: `${c.left}px`, top: `${c.top}px`, width: `${c.width}px`, height: `${c.height}px` });
      m.append(el("span", "region-letter", letter(i)));
      return m;
    }));
    const why = notReady({ boxes: state.boxes, words: words.value });
    check.disabled = state.busy || !!why;
    // MAKE only after a check of this very region and these very words.
    const same = state.checked === JSON.stringify(editBody({ ...o, boxes: state.boxes, words: words.value, count: state.count }, false));
    make.disabled = state.busy || !same;
    if (why && !state.busy) says.textContent = why;
  };
  const stale = () => { state.checked = null; shown.hidden = true; draw(); };

  let from = null, ghost = null;
  const at = (ev) => { const r = img.getBoundingClientRect(); return { x: ev.clientX - r.left, y: ev.clientY - r.top }; };
  stage.addEventListener("pointerdown", (ev) => {
    if (state.busy || state.boxes.length >= MOST_BOXES) return;
    from = at(ev);
    ghost = el("div", "region-mark region-ghost");
    marks.append(ghost);
    stage.setPointerCapture(ev.pointerId);
    ev.preventDefault();
  });
  stage.addEventListener("pointermove", (ev) => {
    if (!from || !ghost) return;
    const p = at(ev);
    Object.assign(ghost.style, { left: `${Math.min(from.x, p.x)}px`, top: `${Math.min(from.y, p.y)}px`, width: `${Math.abs(p.x - from.x)}px`, height: `${Math.abs(p.y - from.y)}px` });
  });
  stage.addEventListener("pointerup", (ev) => {
    if (!from) return;
    const { shown: s, natural: n } = sizes();
    const box = boxFromDrag(from, at(ev), s, n);
    from = null; ghost = null;
    if (box) state.boxes.push(box);
    stale();
  });
  img.addEventListener("load", draw);
  words.addEventListener("input", stale);
  count.addEventListener("change", () => { state.count = Number(count.value); stale(); });
  clear.addEventListener("click", () => { state.boxes = []; stale(); });
  close.addEventListener("click", () => back.remove());
  back.addEventListener("click", (ev) => { if (ev.target === back && !state.busy) back.remove(); });

  const send = async (dryRun) => {
    const body = editBody({ ...o, boxes: state.boxes, words: words.value, count: state.count }, dryRun);
    state.busy = true; draw();
    says.textContent = dryRun ? "CHECKING." : "MAKING. THIS TAKES A MINUTE OR TWO; KEEP THE PAGE OPEN.";
    let r, v;
    try {
      r = await fetch(`api/poses/${encodeURIComponent(o.cell)}/edit?look=${encodeURIComponent(o.theme)}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
      v = await r.json().catch(() => ({}));
    } catch (e) { r = { ok: false, status: 0 }; v = { error: String(e?.message ?? e) }; }
    state.busy = false;
    if (!r.ok) {
      says.textContent = `NOT ${dryRun ? "CHECKED" : "MADE"}: ${v.error ?? r.status}`;
      draw();
      return;
    }
    if (dryRun) {
      state.checked = JSON.stringify(editBody({ ...o, boxes: state.boxes, words: words.value, count: state.count }, false));
      if (v.preview) { shown.src = v.preview; shown.hidden = false; }
      says.textContent = costWords(v, state.count);
    } else {
      state.checked = null;
      says.textContent = madeWords(v);
      o.onMade?.(v);
    }
    draw();
  };
  check.addEventListener("click", () => void send(true));
  make.addEventListener("click", () => void send(false));
  draw();
  words.focus();
  return back;
}
