// The frames a jump draws (preview.js's control mode, `seek`), kept in
// here so it runs under Node (seek-draw.test.mjs) and in the page.
//
// A picture can hang on the frame drawn before it: an arcade board's
// sprites are a frame behind its state, so the page's board drawing
// (gp_look::board::SpriteLag) draws a frame's sprites from the bodies of
// the frame it drew last, when that is the frame before. A jump drew only
// the frame jumped to, with no frame before it, so its sprites came from
// its own bodies: a frame ahead of what playing through to it draws
// (GitHub issue 276, C5b). A jump now draws the frame before first.

// The frames to draw, in order, to show frame `to` when the frame drawn
// last on this run of the model is `drawn` (null for none since it
// started again): the frame alone when it is the start, the same frame
// again or the next one; else the frame before it, then it.
export function framesToDraw(drawn, to) {
  if (to <= 0 || drawn === to || drawn === to - 1) return [to];
  return [to - 1, to];
}

// Shows frame `to` of a model kept as { at, drawn }: `stepTo(f)` steps it
// to frame f (setting `at`), `draw()` draws it where it is, and
// `stop()`, asked after each step, says to draw nothing more (a scene
// started that paints itself). `drawn` is the frame drawn last after.
export function seekDraw(m, to, { stepTo, draw, stop = () => false }) {
  for (const f of framesToDraw(m.drawn ?? null, to)) {
    stepTo(f);
    if (stop()) return;
    draw();
    m.drawn = m.at;
    // A step cut short (a scene's rule fired) draws where it stopped.
    if (m.at < f) return;
  }
}
