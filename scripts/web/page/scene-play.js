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

/** How long a scene that started by itself (a `#+ scene_when` rule) plays
 * before a key or a button can end it, from its first frame painted. A
 * player is pressing as the game gets there: the owner won Last Call's
 * last bonus round on a gamepad on 2026-12-08 and the credits it started
 * were over on their first frames, by a press of the round's own button. */
export const SCENE_CALM_MS = 2000;

/** A scene starting at `now` (milliseconds): `pics` are the numbers of the
 * art files that are its own, and `held` the game's buttons down as it
 * starts, which end nothing until they are let go and pressed again (the
 * button that chose the scene on the settings screen is one). For `calm`
 * milliseconds from its first frame painted, and while it waits for its
 * pictures before that, no key or button ends it, and a button pressed
 * then is held as `held` is: it ends nothing until let go and pressed
 * again. 0 (a scene chosen on the settings screen): none. */
export function startScene(name, pics, now, held, calm = 0) {
  return { name, pics, frame: 0, owed: 0, since: now, mask: held, started: false, calm, paintedAt: null };
}

/** One frame the browser draws, for the scene `s`. `i` holds `now` and
 * `dt` (milliseconds, since the frame before), `tick` (a game frame's
 * milliseconds: a scene's frame lasts as long), `keys` (how many keys or
 * gamepad buttons were pressed since the frame before), `held` (the
 * game's buttons down now) and `ready` (whether picture number N has been
 * read, or can't be).
 *
 * "end": a key or a button was pressed, and the scene is over (never in
 * its calm: keys pressed then are dropped).
 * "wait": its pictures are still being read, so the game's picture stays.
 * "draw": paint frame `s.frame` of the scene. The first frame painted is
 * frame 0; after it the scene moves on one frame for each `tick` that has
 * passed, four at most for one frame of the browser, as the game does. */
export function stepScene(s, i) {
  const calm = s.calm > 0 && (s.paintedAt === null || i.now - s.paintedAt < s.calm);
  if (calm) s.mask |= i.held;
  else {
    s.mask &= i.held;
    if (i.keys > 0 || (i.held & ~s.mask) !== 0) return "end";
  }
  if (!s.started) {
    if (!s.pics.every((n) => i.ready(n)) && i.now - s.since < SCENE_WAIT_MS) return "wait";
    s.started = true;
    s.paintedAt = i.now;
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

// Where a scene plays ------------------------------------------------
//
// The ways preview.js runs, read from its address, and whether a theme's
// scenes start by their rules in each. Every page a person plays the model
// on is one of them: the play page (gp serve's rebuild/index.html and a
// game's play/ folder), the public page's game frame (keyboard and gamepad
// play, `play`) and the screen page, which steps the model in a frame off
// screen (`control`). scene-modes.test.mjs holds every word of the address
// preview.js reads to this table or to PAGE_WORDS, so a new way to run
// can't come in without saying whether scenes play in it.

/** Each way the page runs: `on` (the look's start rules are given to the
 * module and its scenes play), `asked` (only while the page around says
 * a person plays the model alone from power-on) or `off`, and why. */
export const PAGE_MODES = {
  play: { scenes: "on", why: "keyboard and gamepad play: the play page, a game's play/ folder and the public page's game frame" },
  control: {
    scenes: "asked",
    why: "the screen page steps the model in a frame off screen and copies its canvas: scenes play while it says the person plays the model alone from power-on (MODEL ONLY); beside the original, over it, its difference, a clip shown, a recording and a followed refine never ask, since a scene would hold the model off the frames compared",
  },
  run: { scenes: "off", why: "run= replays a recorded script frame by frame for a check, and a scene would hold it" },
  test: { scenes: "off", why: "the page's own checks step the game and compare its hashes, and a scene would hold it" },
};

/** Every other word of its address preview.js reads: none is a way to run. */
export const PAGE_WORDS = {
  files: "where the game's files are read from",
  profile: "the settings played",
  level: "the level to start on",
  theme: "the look drawn",
  "own-look": "the game's own pictures, whatever look was kept",
  scale: "the large art's fit",
  "art-scale": "the large art's scale",
  keys: "the keys read by the page around (the public page)",
  from: "run= from this frame",
  to: "run= to this frame",
};

/** The way the page runs, from its address's `q` (URLSearchParams). */
export function pageMode(q) {
  if (q.has("test")) return "test";
  if (q.has("run")) return "run";
  if (q.has("control")) return "control";
  return "play";
}

/** Whether a look's scenes are read, and listed on the settings screen,
 * in `mode`. */
export const scenesPlayIn = (mode) => (PAGE_MODES[mode]?.scenes ?? "off") !== "off";

/** Whether the module is given the look's start rules in `mode`: always
 * in play, in control once the page around `asked`. */
export function scenesStart(mode, asked = false) {
  const s = PAGE_MODES[mode]?.scenes;
  return s === "on" || (s === "asked" && asked === true);
}

/** The scenes of a model the page around steps (control mode: the screen
 * page). `host` is preview.js's: `rules(on)` gives the module the look's
 * start rules or takes them away, `due()` is the scene a rule fired on the
 * last step (or null), `start(name, held, byRule)` starts it (false when
 * the look has no such scene), `frame(now, dt, keys, held)` paints one of
 * its frames ("draw", "wait" or "end"), `stop()` ends it and gives back
 * the buttons to keep from the game, and `tell(m)` posts to the page
 * around. That page says, with each start of the model, whether the
 * person plays it alone (`{gp: "frames", scenes: true}`); while a scene
 * plays it sends no frames and sends `{gp: "scene-frame", keys, held}`
 * for each frame it draws, and hears `{gp: "scene", name}` when one
 * starts and `{gp: "scene", name: null, held}` when it ends. */
export function controlScenes(host) {
  let asked = false;
  let playing = null;
  let last = null;
  const end = () => {
    const held = host.stop();
    playing = null;
    host.tell({ gp: "scene", name: null, held });
  };
  const begin = (name) => {
    playing = name;
    last = null;
    host.tell({ gp: "scene", name });
    return true;
  };
  return {
    get asked() {
      return asked;
    },
    get playing() {
      return playing;
    },
    /** A start of the watched model (`{gp: "frames"}` or `{gp:
     * "load-state"}`): its scenes start by their rules only in free play
     * from power-on the page asked them for. */
    started(m) {
      if (playing) end();
      asked = m?.gp === "frames" && m.scenes === true;
      host.rules(asked);
    },
    /** After one step of the watched model with buttons `held`: true when
     * a rule fired and its scene started, so no further step runs. */
    stepped(held) {
      if (!asked || playing) return false;
      const name = host.due();
      return !!name && host.start(name, held, true) && begin(name);
    },
    /** After a step the person didn't play now (a seek, a replay): a
     * rule that fired on it is let go. */
    passed() {
      if (asked && !playing) host.due();
    },
    /** A scene chosen on the settings screen's line. */
    chosen(name) {
      if (!asked || playing || !name) return false;
      return host.start(name, 0, false) && begin(name);
    },
    /** One frame the page around drew while the scene plays. */
    frame(m, now) {
      if (!playing) return;
      const dt = last === null ? 0 : now - last;
      last = now;
      if (host.frame(now, dt, Number(m?.keys) || 0, Number(m?.held) || 0) === "end") end();
    },
  };
}

/** The screen page's side (mechanic/screen.js): whether it asks the
 * model's frame for scenes, the buttons it pushes while one plays and
 * after, and what it sends for each frame it draws. */
export function screenScenes() {
  let playing = null;
  let mask = 0;
  let keys = 0;
  return {
    get playing() {
      return playing;
    },
    /** Whether a start of the model asks for scenes: the person plays the
     * model alone (live, MODEL ONLY). A clip, the original beside it, over
     * it or its difference, and a recording (only of the original) don't. */
    asks: ({ mode, view, recording = false }) => mode === "live" && view === "solo" && !recording,
    /** The model started again: no scene plays. */
    reset() {
      playing = null;
      mask = 0;
      keys = 0;
    },
    /** A message of the model's frame (`{gp: "scene"}`). */
    heard(m) {
      if (m?.gp !== "scene") return;
      playing = typeof m.name === "string" ? m.name : null;
      if (!playing) mask = Number(m.held) || 0;
      keys = 0;
    },
    /** A key pressed (not a repeat) while a scene plays: counted. */
    key() {
      if (playing) keys += 1;
    },
    /** A game frame's buttons: those to push to the model, or null while
     * a scene plays (the game holds). A button held since the scene
     * ended it is kept from the game until let go, as the play page does. */
    buttons(pad) {
      if (playing) return null;
      mask &= pad;
      return pad & ~mask;
    },
    /** The message for one frame drawn while a scene plays, or null. */
    frameMessage(held) {
      if (!playing) return null;
      const m = { gp: "scene-frame", keys, held };
      keys = 0;
      return m;
    },
  };
}
