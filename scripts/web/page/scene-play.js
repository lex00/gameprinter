// The clock and the buttons of a scene a theme adds, as the page plays it
// (docs/formats/theme.md, "Scenes"; docs/mechanic-page.md, "A theme's
// scene"). While a scene plays the page steps no game frame and paints
// the scene's frames in the game's place; this says, for each frame the
// browser draws, whether to go on holding the game's picture, which frame
// of the scene to paint, or that a button ended it. No page and no canvas
// in here, so it runs under Node (scene-play.test.mjs) and in the page.

/** How long a scene waits for its own pictures before it plays without
 * the ones still missing. */
export const SCENE_WAIT_MS = 2000;

/** A scene starting at `now` (milliseconds): `pics` are the numbers of the
 * art files that are its own, and `held` the game's buttons down as it
 * starts, which end nothing until they are let go and pressed again (the
 * button that chose the scene on the settings screen is one). */
export function startScene(name, pics, now, held) {
  return { name, pics, frame: 0, owed: 0, since: now, mask: held, started: false };
}

/** One frame the browser draws, for the scene `s`. `i` holds `now` and
 * `dt` (milliseconds, since the frame before), `tick` (a game frame's
 * milliseconds: a scene's frame lasts as long), `keys` (how many keys or
 * gamepad buttons were pressed since the frame before), `held` (the
 * game's buttons down now) and `ready` (whether picture number N has been
 * read, or can't be).
 *
 * "end": a key or a button was pressed, and the scene is over.
 * "wait": its pictures are still being read, so the game's picture stays.
 * "draw": paint frame `s.frame` of the scene. The first frame painted is
 * frame 0; after it the scene moves on one frame for each `tick` that has
 * passed, four at most for one frame of the browser, as the game does. */
export function stepScene(s, i) {
  s.mask &= i.held;
  if (i.keys > 0 || (i.held & ~s.mask) !== 0) return "end";
  if (!s.started) {
    if (!s.pics.every((n) => i.ready(n)) && i.now - s.since < SCENE_WAIT_MS) return "wait";
    s.started = true;
    s.owed = 0;
    return "draw";
  }
  s.owed = Math.min(s.owed + i.dt, i.tick * 4);
  while (s.owed >= i.tick) {
    s.owed -= i.tick;
    s.frame += 1;
  }
  return "draw";
}
