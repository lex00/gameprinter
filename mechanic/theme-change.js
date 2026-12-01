// When the screen shows a theme again because it changed (GitHub issue 90).
// The page polled the theme's stamp and loaded the model again on every
// change, with a 2 s floor. A theme being made is written many times a
// minute, so the model on the screen started again from its beginning every
// few seconds for as long as a run went on. A change is now taken once it
// has settled: the stamp differs from the one shown and has stayed the same
// for `wait` ms. The stamp is of what the screen draws (gp serve's
// api/screen, `themes`), so a run's ledgers and records don't move it.

/** How long a changed stamp must stay the same before it is shown, in ms. */
export const SETTLE_MS = 4000;

/** A theme's watch: the stamp shown, and the changed stamp waiting to settle. */
export function watch() {
  return { seen: null, pending: null, since: 0 };
}

/**
 * Takes one poll's stamp `t` at time `now` (ms). Returns true when the theme
 * is to be shown again: its stamp changed from the one shown and has been
 * the same for `wait` ms. The first stamp seen is the one shown. A stamp
 * that goes back to the one shown before it settles is no change.
 */
export function changed(w, t, now, wait = SETTLE_MS) {
  if (t === undefined || t === null) return false;
  if (w.seen === null) { w.seen = t; return false; }
  if (t === w.seen) { w.pending = null; return false; }
  if (w.pending !== t) { w.pending = t; w.since = now; return false; }
  if (now - w.since < wait) return false;
  w.seen = t;
  w.pending = null;
  return true;
}

/** The watch starts over (another theme is picked): the next stamp is the one shown. */
export function reset(w) {
  w.seen = null;
  w.pending = null;
  w.since = 0;
}
