// The screen (screen.html, docs/mechanic-page.md, "The screen"): the
// original and the model on one screen, for a person who talks to their
// agent and watches. The original is the person's ROM in gp_play.wasm, as
// the mechanic page plays it (nesplayer.js); the model is the rebuild's
// preview in control mode in a frame off screen, as CLIPS's PLAY THE MODEL
// drives it (app.js's rbStart, rbPost and drawLiveRebuild): it starts from
// the original's state, translated by the server, and takes the frames the
// original read the pad on, so both get the same presses.
//
// Two ways to watch, three views. Live: the person plays the original with
// the keyboard or a gamepad and the model follows; RECORD sends what they
// played to the open mechanic's session as CLIPS's hand-off does. A clip:
// both games at a frame of a clip of the session, still or playing. The
// views are side by side, the model over the original at a transparency,
// their difference, and the model alone at its own size, which plays from
// its own start live (as the theme's play page did: SEE IT IN THE GAME
// opens it with the theme picked). The pictures are the game's own or one
// of the person's themes for the game.
//
// The agent sets any of it with screen_show (gp mechanic screen): the page
// reads the ask from /api/screen every second and applies it, and reports
// what it shows with POST /api/screen, saying when the person chose it.
// It is the developer's loop: a theme file changed shows within a few
// seconds, and a model changed is built again by itself while the old
// build plays, then swapped in at the same place.
//
// The screen page shows only the screens, YOUR TURN and one status line
// (owner, page-minimal). The loop's page, this same file at
// screen.html?page=loop (LOOP_PAGE), leads with PROGRESS (a line for each
// part on the game's scoreboard: its state and what is being done for it)
// and YOUR TURN, with everything below folded under WHAT THE AGENTS ARE
// DOING (owner, loop-page-progress-first). There it shows the quest log (the rows `gp
// mechanic queue GAME` prints), grouped NEEDS YOU, AGENT WORKING (a row
// marked so, or one a live worker of the runner's is on), UP NEXT, IN LINE
// and DONE (those two folded), the steps, the workers and the clips of every row, and the screens
// only while a clip is open on them. A recording goes to the row outlined: the open one when it
// starts. A row's RECORD INTO THIS ROW moves it there (api/pick when not
// recording); a click elsewhere on the row only opens its details, the
// RAM tests, addresses and hashes. A clip clicked shows on both screens.
//
// The random draws: with a mapping that scores with the original's draws
// (`score_draws` and its `[[draws]]` sites, docs/formats/draws.md), the
// player records each frame's draws at the sites as the original makes
// them, and the model takes them in place of its own generator, as a
// clip's score gives them, so the two make the same random choices live.
// A recording keeps the draws it saw (the clip's NNN.draws), and a clip
// shown gives the model its draws, kept or recorded again from its replay.

import { NesPlayer } from "./nesplayer.js";
import { waitForModel } from "./model-load.js";
import { cardGame, ofThisGame, gamePage } from "./card-game.js";
import { answerBody, answeredNote, argOf, boxHint, boxKey, canSend, cardAge, cardControls, cardKind, cardQuestion, cardSays, commandLine, drawnState, isAsking, messageParts } from "./card-answer.js";
import { watch as themeWatch, changed as themeChanged, reset as themeReset } from "./theme-change.js";
// One level's clips side by side, and a corpus clip's strip of where the
// original and the model differ (GitHub issues 199 and 156).
import { reviewRoute, reviewAddress, levelsOf, levelPick, clipsOfLevel, stripOf, jumpTo, frameAt, stripWords, stateRuns, stateWords, clipWords, showBlock } from "./clip-review.js";
// The controls are read as the public page reads them: controls.js hands
// the keys and gamepads to gp_controls.wasm (crates/gp-controls), which
// decides the buttons each game frame reads (docs/controls.md). The server
// serves both, and the shell's key table controls.js reads, beside this
// page.
import { openControls } from "./controls.js";
// A theme's scenes while the person plays the model alone: the model's
// frame starts them by their rules and paints them on the canvas this page
// copies (scene-play.js, beside controls.js; docs/mechanic-page.md, "A
// theme's scene").
import { screenScenes } from "./scene-play.js";
// What of the game isn't kept yet, with KEEP and DROP (GitHub issue 352).
import { drawWorking } from "./working.js";
import { pendingRoute, start as startPending, wireLink as wirePending } from "./pending.js";
// Point and tell (GitHub issue 211): a report from play naming the asset
// under the pointer, ported from the editor's point.ts.
import { CHOICES, POINT_KEY, askInput, boxFrom, clipStart, modelFraction, reportBody, reportState, reportWorkspace, screenPoint, sideOf, underThings, underWords } from "./point-tell.js";
// RECORD VIDEO and FULL SCREEN (GitHub issue 257).
import { FULL_KEY, RECORD_IN_SOLO, VIDEO_KEY, audioKeeper, clock, pieceSender, startVideo, videoEnding, videoName, videoType } from "./video-record.js";

const $ = (id) => document.getElementById(id);

/** One of ui.css's colours by its name (`--warn`), for what is drawn on a
 * canvas, which takes no var(): the page's files write no colour by number. */
const colours = new Map();
function colour(name) {
  if (!colours.get(name)) colours.set(name, getComputedStyle(document.documentElement).getPropertyValue(name).trim());
  return colours.get(name) || "magenta";
}

/** Whether this is the loop's page (screen.html?page=loop), not the screen. */
const LOOP_PAGE = new URLSearchParams(location.search).get("page") === "loop";
document.body.classList.toggle("loop-page", LOOP_PAGE);
// The pose workspace (screen.html?page=poses, pose-editor.js): this file
// with the pose editor alone in it, a page one window tall. This script
// names the game there and starts nothing else: no player, no ROM, no
// polling, and the keys are the page's own.
const POSE_PAGE = new URLSearchParams(location.search).get("page") === "poses";
document.body.classList.toggle("pose-page", POSE_PAGE);
// The pending page (screen.html?page=pending&look=THEME, pending.js; GitHub
// issue 240): what of a theme waits for the owner's verdict, alone in the
// page as the pose workspace is. This script names the game there and
// starts nothing else.
const PENDING_PAGE = pendingRoute(location.search).page;
document.body.classList.toggle("pending-page", PENDING_PAGE);
/** The loop's page, opened at row `m` when one is given. */
const loopHref = (m) => `screen.html?page=loop${m ? `&row=${encodeURIComponent(m)}` : ""}`;
// The loop's page leads with PROGRESS, then YOUR TURN (the screen page's,
// moved here), then WHAT THE AGENTS ARE DOING, folded.
if (LOOP_PAGE) $("progress").after($("your-turn"));

/** One plain sentence of `text`: the question it asks, else its first
 * sentence, at most `max` characters (cut at a word, with "..."). */
function oneSentence(text, max = 160) {
  const t = String(text ?? "").replace(/\s+/g, " ").trim();
  const sentences = t.match(/[^.!?]+(?:[.!?]+(?=\s|$)|$)/g) ?? [t];
  let s = (sentences.find((x) => isQuestion(x)) ?? sentences[0] ?? "").trim();
  if (s.length > max) s = `${s.slice(0, max - 3).replace(/\s+\S*$/, "")}...`;
  return s;
}

/** A span of `text` cut to one sentence, with SHOW ALL showing the rest
 * (MORE is a card's detail, and nothing else's). */
function shortText(cls, text) {
  const full = String(text ?? "").trim();
  const short = oneSentence(full);
  const s = el("span", cls, short);
  if (short === full) return s;
  s.title = full;
  const more = el("button", "btn s quiet more", "SHOW ALL");
  more.type = "button";
  more.title = "Shows the whole of these words here; nothing else changes";
  more.addEventListener("click", (e) => {
    e.stopPropagation();
    e.currentTarget.blur();
    const open = more.textContent === "SHOW ALL";
    s.firstChild.textContent = open ? full : short;
    more.textContent = open ? "SHOW LESS" : "SHOW ALL";
    more.title = open ? "Shows the first sentence alone again" : "Shows the whole of these words here; nothing else changes";
  });
  s.append(more);
  return s;
}

// Each machine's frame rate and the line under the screens; its keys are
// controls.js's LAYOUTS, the shell's table.
const LAYOUTS = {
  nes: {
    fps: 60.0988,
    footer: "Arrows move, X is A, Z is B, Enter is Start. R records. T points at what is wrong. V records a video, F is full screen. SETTINGS has the sound's switch.",
  },
  lanes: {
    fps: 60.0988,
    footer: "D, F, J and K are the four lanes; on a controller, the d-pad's left, down, up and right, or the face button on that side. Enter is Start. R records. T points at what is wrong. SETTINGS has the sound's switch.",
  },
  arcade: {
    fps: 30,
    footer: "5 drops a coin and 1 starts. Arrows move, X or Space taps. On a controller: Select is the coin, Start starts, any face button or the right stick taps. R records. T points at what is wrong. V records a video, F is full screen. SETTINGS has the sound's switch.",
  },
};
let LAYOUT = LAYOUTS.nes;
let FPS = LAYOUT.fps;
let W = 256, H = 240;

let player = null, rom = null;
// A game with no original (made here, with no ROM): the page is the same
// one, with the model alone on its screen. `alone` is set once, at the
// start, and the views that show an original say why they are off.
let alone = false;
// The game's title as its model gives it (preview.json), for a new game.
let gameTitle = null;
const NO_ORIGINAL = "This game has no original to show beside it";

/** What stands where the original's player would for a game with none:
 * it counts frames and holds a black picture, so the page's own code runs
 * as it does for a port. */
function noOriginal() {
  const at = [0, 0];
  let w = 256, h = 240;
  return {
    x: {},
    info() { return { platform: "nes", width: w, height: h, fps: [39375000, 655171] }; },
    sets() {}, power(slot) { at[slot] = 0; }, replay(slot) { at[slot] = 0; },
    step(slot) { at[slot]++; return true; }, advance(slot) { at[slot]++; },
    runTo(slot, frame) { at[slot] = frame; }, frame(slot) { return at[slot]; },
    rgba() { return new Uint8ClampedArray(w * h * 4); },
    audio() { return new Float32Array(0); }, audioRate() { return 44100; }, audioChannels() { return 1; },
    inputLog() { return ""; }, digest() { return ""; }, hash() { return ""; },
    recordsDraws() { return false; }, drawSites() {}, draws() { return []; },
    save(slot) { return new Uint8Array([at[slot] & 255]); }, restore() {},
  };
}
// The set the page's ROM is (api/rom: its id and MAME system), and the
// other sets' ROMs fetched for clips recorded on them (rom?set=SET).
let romSet = null;
const setRoms = new Map();
let session = null; // api/session: the game and the mechanic open

/** The set an input log was recorded on: an arcade log's `system` line. */
function setOf(log) {
  return /^system (\S+)/m.exec(log ?? "")?.[1] ?? null;
}

/** The ROM a log plays on: the set it was recorded on, whatever set the
 * picker holds; the page's own when it is that set or names none. */
async function romFor(log) {
  const want = setOf(log);
  if (!want || !romSet || want === romSet.set || want === romSet.system) return rom;
  if (!setRoms.has(want)) {
    const r = await fetch(`rom?set=${encodeURIComponent(want)}`);
    if (!r.ok) throw new Error(await r.text());
    setRoms.set(want, new Uint8Array(await r.arrayBuffer()));
  }
  return setRoms.get(want);
}

/** A clip's name on the clip bar, with the set it plays on. */
function clipName(name, log) {
  const set = setOf(log);
  return set ? `${name} (ON ${set.toUpperCase()})` : name;
}
// What is shown. `by` is who chose it last: the agent's ask or the person.
const show = { view: "side", opacity: 0.5, pictures: "game", by: "person" };
let mode = "live"; // live | clip
let clip = null; // the clip shown: {n, mechanic, start, frames, pads, polled, upTo, snaps, f, pos, playing, log}
let applied = 0; // the last ask applied
let recording = null; // {start} while recording
let sending = false;
let askError = null; // why the agent's last ask couldn't be shown
// The quest-log row a recording goes to: the open one when it starts; a
// row clicked while it records moves it there (app.js's clipFor).
let clipFor = null;

// The model in its frame.
const model = {
  ready: false, // the frame said it is loaded
  on: false, // it plays (live) or stands at the clip
  queue: [], // live: the presses for it since the last frame
  visible: null, // the part of the screen it draws
  build: null, // the build it loaded (live.rs's key)
  token: 0, // which start is current
  say: "", // what is drawn over it while it isn't on
  draws: null, // how it took the original's draws ({taken, of, desync}), or null
  // The gate card whose change it plays (ask_look.rs: the model as the
  // card's patch would leave it), or null for main's model.
  ask: null,
  // The card a gate card's LOOK AT IT set up, kept while BEFORE shows
  // main's, so AFTER goes back to it.
  card: null,
  loads: 0, // loads begun, so a switch of model knows one ran
  at: null, // the step it last said it stands at (its "at"), or null
  of: null, // how many steps it was given, as it said
  error: null, // what it last threw, since it was loaded
};

// The original's random draws, recorded in the player's slot 0 at the
// mapping's draw sites once they are known (api/rebuild/start's
// `draw_sites`).
const draws = {
  sites: null, // the sites, a line each, or null: none to record
  from: null, // slot 0's frame when it began recording them
  log: [], // every draw since: [frame, site, value]
  live: null, // the live model's numbering ({base, lags, early, lines}), or null
};

/** The soft sites of a sites text (`... soft`), as a draws script names
 * them. */
function softLines(sites) {
  return (sites ?? "").split("\n").filter((l) => / soft$/.test(l.trim())).map((l) => `soft ${l.trim().split(/\s+/)[0]}\n`).join("");
}

/** One frame of the original's draws in the model's numbering from a
 * start at the original's frame `n.base`: a frame the game didn't read
 * the pad on, which the model doesn't step, puts the original a frame
 * ahead from then on, as a lockstep's draws.lag does. Draws on or before
 * the start are the start's own. */
function drawLines(n, f, polled, ds) {
  if (f <= n.base) return;
  if (!polled) n.lags++;
  for (const [site, v] of ds) n.lines.push(`${f - n.lags} ${site} ${v}\n`);
}

/** After a frame of live play: its draws kept, and handed to the model
 * following it. */
function liveDraws(polled) {
  if (draws.from === null) return;
  const f = player.frame(0);
  const ds = player.draws(0);
  for (const [site, v] of ds) draws.log.push([f, site, v]);
  const n = draws.live;
  if (!n) return;
  if (n.base === null) n.early.push([f, polled, ds]);
  else drawLines(n, f, polled, ds);
}

/** Starts recording the draws at `sites` in slot 0, once. */
function recordLiveDraws(sites) {
  if (!sites || draws.from !== null || !player.recordsDraws()) return false;
  player.drawSites(0, sites);
  draws.sites = sites;
  draws.from = player.frame(0);
  return true;
}

// The pictures of both, the size of the original's screen.
const offA = document.createElement("canvas");
const offB = document.createElement("canvas");

function line(text) { $("line").textContent = text; }
let lineUntil = 0;
/** A line that stays a few seconds, then the next line goes back to the usual. */
function note(text, ms = 4000) {
  line(text);
  lineUntil = performance.now() + ms;
  // The line sits under the screens; scrolled down to the lists, the person
  // wouldn't see it, so it shows at the foot of the window too.
  const r = $("line").getBoundingClientRect();
  if (r.bottom > 0 && r.top < innerHeight) return;
  let t = $("toast");
  if (!t) {
    t = document.createElement("p");
    t.id = "toast";
    t.setAttribute("aria-live", "polite");
    document.body.append(t);
  }
  t.textContent = text;
  t.hidden = false;
  clearTimeout(note.timer);
  note.timer = setTimeout(() => { t.hidden = true; }, Math.min(ms, 8000));
}

// An error shown to the person: noted as any line, and sent to the loop,
// which files it as a tools row of its own trouble (crates/gp-cli/src/
// trouble.rs; the same words within a minute are sent once). A page a
// script drives (navigator.webdriver: a headless browser an agent opens on
// the person's page to check a change) files nothing: what it shows is the
// script's, not the person's. On 2026-11-24 such a check swapped
// **/rebuild/preview.js* for its own copy, which caught preview.json too,
// and its "The model couldn't start" was filed as the person's trouble.
const faultSent = new Map();
function fault(text, ms = 8000, where = "") {
  note(text, ms);
  if (navigator.webdriver) return;
  const now = Date.now();
  if (now - (faultSent.get(text) ?? 0) < 60000) return;
  faultSent.set(text, now);
  fetch("api/trouble", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text, where }) }).catch(() => { /* the server is away: nothing to file it in */ });
}

async function api(path, body) {
  const r = await fetch(path, body === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  if (!r.ok) {
    const t = await r.text();
    let why = `${path}: ${r.status} ${t}`;
    try { why = JSON.parse(t).error ?? why; } catch (e) { /* not JSON: the status says it */ }
    // 503: gp serve moving onto a new gp refused it unread (serve/mod.rs
    // moving); reach waits through it as through a server away.
    throw Object.assign(new Error(why), { away: r.status === 503 });
  }
  return r.json();
}

/** A file's text from the page's server, a refusal thrown as `api` throws. */
async function apiText(path) {
  const r = await fetch(path);
  if (!r.ok) throw Object.assign(new Error(`${path}: ${r.status}`), { away: r.status === 503 });
  return r.text();
}

/** Says a clip waits for the page's server, away moving onto a new build. */
const clipAway = (w) => note(`The page's server is away, moving onto a new build most likely: the clip waits for it (${Math.round(w / 1000)} s).`, 3000);

// The model beside a clip taken with a lead: run on its own by
// mechanic/clip-model.test.mjs, between the markers.
// <clip-model>
/** Where the model starts beside clip `c` ({start, frames, lead, upTo}):
 * the original's frame it is made from (`frame`), the clip's frame that is
 * (`from`), and the steps the original took before it (`before`). A clip
 * taken from `lead` frames before its own start (&lead=N, GP_LEAD=N) plays
 * those frames on the original alone: the model starts at the clip's own
 * start, the frame gp clip score starts it from, and stands there until
 * the clip reaches it. It was made from the original at the lead's first
 * frame, which no score checks; on a level's end the state made there
 * missed what ends the level, and the model stood on the level's screen
 * all the clip while the original went on to the bonus round.
 *
 * A clip that starts before the game is in play (the boot, a title
 * screen) has no state of the model at its start: the server takes the
 * model's start at the first frame after it that the model stands for
 * (api/rebuild/start with `later`), and `c.joined` is that frame of the
 * original's. The model starts there and stands at it till the clip
 * reaches it. Until 2026-12-17 the page asked for the clip's own start
 * alone, and a clip from the boot showed an error in place of the model
 * (trouble-the-page-showed-the-person-an-error-the-f8e37c). */
function clipModel(c) {
  const lead = Math.max(0, Math.min((c.frames ?? 1) - 1, c.lead ?? 0));
  const from = c.joined == null ? lead : Math.max(lead, Math.min(c.frames ?? 1, c.joined - c.start));
  const before = from > 0 ? c.upTo[from - 1] ?? 0 : 0;
  return { frame: c.start + from, from, before };
}
/** The model's step at the clip's frame `f`: 0 till the clip reaches the
 * model's start, then the steps the original took since. */
function modelStepAt(c, f) {
  return Math.max(0, (c.upTo[f] ?? 0) - clipModel(c).before);
}
// </clip-model>

// The model's start through a server that moves onto a new build: run on
// its own by mechanic/reach.test.mjs, between the markers.
// <reach>
/** Whether an error is the browser failing to reach the page's server
 * (fetch's TypeError: "Failed to fetch" in Chrome, "Load failed" in
 * Safari), or the server refusing it unread while it moves onto a new gp
 * (api's 503, marked `away`), not an answer from it. */
function unreached(e) {
  return e instanceof TypeError || e?.away === true;
}

/** fn() again while the page's server can't be reached: gp serve moves
 * itself onto a new build in place (mechanic/server.rs restart), and a
 * request made in that moment fails to fetch. Tries every `every` ms for
 * `within` ms, telling `away` how long it has waited; then throws. Only
 * for requests that may be sent twice. */
async function reach(fn, { away = () => {}, within = 60000, every = 1000, sleep = (ms) => new Promise((r) => setTimeout(r, ms)) } = {}) {
  let waited = 0;
  for (;;) {
    try {
      return await fn();
    } catch (e) {
      if (!unreached(e) || waited >= within) throw e;
      away(waited);
      await sleep(every);
      waited += every;
    }
  }
}

/** The person's words to a row's talk (POST api/talk with `body`), sent
 * again while the page's server can't be reached, as reach does: a send
 * made while gp serve moves onto a new build failed to fetch and lost the
 * answer (trouble-the-page-showed-the-person-an-error-your-93d9c0). A
 * send that got there before the server went is kept once: the server
 * gives a turn the same as the person's turn before it that turn's number
 * (session.rs turn_once), so `body` is made once, before the first try. */
function sendTalk(api, body, o = {}) {
  return reach(() => api("api/talk", body), o);
}

/** Why words didn't save, in the person's words: a server that didn't
 * answer through all of reach's tries, else what it answered. */
function unsaved(err) {
  return unreached(err)
    ? "the page's server didn't answer for a minute. Your words are still in the box: send them again once it is back"
    : String(err?.message ?? err);
}

/** The rebuild (card `ask`'s look, or main's) built once at least: builds
 * it first when it isn't, telling `say` each status while it builds. A
 * server that moved onto a new build meanwhile forgot the build it ran
 * (its thread went with it): once it answers again neither built nor
 * building, the build is asked for again. Returns the status. */
async function buildModel(api, ask, { say = () => {}, away = () => {}, sleep = (ms) => new Promise((r) => setTimeout(r, ms)), every = 2000 } = {}) {
  const q = ask ? `?ask=${encodeURIComponent(ask)}` : "";
  let lost = false;
  const call = (path, body) => reach(() => api(path, body), { away: (w) => { lost = true; away(w); }, sleep });
  const build = async () => { await call("api/rebuild/build", ask ? { ask } : {}); lost = false; };
  let st = await call(`api/rebuild/status${q}`);
  if (st.built) return st;
  if (!st.model) throw new Error("this game has no model yet");
  await build();
  for (;;) {
    st = await call(`api/rebuild/status${q}`);
    if (st.building == null) {
      if (lost && !st.built && !st.error) { lost = false; await build(); continue; }
      break;
    }
    lost = false;
    say(st);
    await sleep(every);
  }
  if (st.error || !st.built) throw new Error(st.error ?? "the build didn't finish");
  return st;
}

/** A clip's pieces from the page's server, each asked for again while the
 * server moves onto a new build (every one is a GET, safe to send twice):
 * a corpus clip's (`id`) as { meta }, a row's clip `n` of `mechanic` as
 * { meta, log }. `text(path)` gives a file's text, throwing as `api` does. */
async function fetchClip(api, text, { id, n, mechanic }, opts = {}) {
  if (id != null) return { meta: await reach(() => api(`api/screen/work-clip?id=${encodeURIComponent(id)}`), opts) };
  const q = mechanic ? `&mechanic=${encodeURIComponent(mechanic)}` : "";
  const meta = await reach(() => api(`api/screen/clip?n=${n}${q}`), opts);
  const log = await reach(() => text(`api/clips/${n}.log?mechanic=${encodeURIComponent(meta.mechanic)}`), opts);
  return { meta, log };
}
// </reach>

/** sendTalk on this page's api, saying on the page while it waits for the
 * server to come back. */
function talk(body) {
  return sendTalk(api, body, { away: (ms) => note(`Waiting for the page's server to come back to send your words (${Math.round(ms / 1000)} s)...`, 3000) });
}

// Controls -------------------------------------------------------------

/** The first connected gamepad, for the settings screen's own keys. */
function firstPad() {
  for (const g of navigator.getGamepads?.() ?? []) if (g && g.connected) return g;
  return null;
}
/** The controls (controls.js on gp_controls.wasm), once main opened them:
 * the keys and gamepads in, each game frame's buttons out. */
let controls = null;
/** Whether a key is one of the game's in the machine's layout. */
function gameKey(code) {
  const l = controls?.layout;
  return !!l && (l.keys.some((ks) => ks.includes(code)) || l.keys2.some((ks) => ks.includes(code)));
}
// The controls' timing (docs/controls.md): every change of the keys and
// the gamepad is kept with its time, and each game frame reads the buttons
// at its own time. The settings are the person's, kept in this browser;
// the module keeps the lead, the assist and the lever's travel inside
// their ranges, controls.js the poll. The game's speed is this page's.
const INPUT_KEY = "gp-input";
const SPEED = { lo: 25, hi: 100, otherwise: 100 };
const speedOf = (v) => (Number.isFinite(Number(v)) && v !== null && v !== "" ? Math.min(SPEED.hi, Math.max(SPEED.lo, Number(v))) : SPEED.otherwise);
function savedInput() {
  let saved = null;
  try { saved = JSON.parse(localStorage.getItem(INPUT_KEY) ?? "null"); } catch (e) { /* none kept */ }
  const q = new URLSearchParams(location.search);
  const over = {};
  for (const [param, key] of [["lead", "leadMs"], ["assist", "assistMs"], ["poll", "pollMs"], ["stick", "stickTravel"], ["speed", "speed"]]) if (q.has(param)) over[key] = q.get(param);
  return { ...(saved && typeof saved === "object" ? saved : {}), ...over };
}
/** The game's speed when you play it, as a percent of its own. */
let speed = speedOf(savedInput().speed);
/** The settings as kept: the controls' and the speed. */
const inputNow = () => ({ ...(controls?.opts ?? {}), speed });
/** The CONTROLS' TIMING box under the screens: the settings, and how the
 * last press was read. */
function wireInput() {
  controls.start();
  const box = $("input-set");
  if (!box) return;
  const fields = { leadMs: $("input-lead"), assistMs: $("input-assist"), pollMs: $("input-poll"), stickTravel: $("input-stick"), speed: $("input-speed") };
  for (const [k, el] of Object.entries(fields)) {
    if (!el) continue;
    el.value = String(inputNow()[k]);
    el.addEventListener("change", () => {
      if (k === "speed") speed = speedOf(el.value);
      else controls.setOptions({ [k]: el.value });
      el.value = String(inputNow()[k]);
      try { localStorage.setItem(INPUT_KEY, JSON.stringify(inputNow())); } catch (e) { /* not kept */ }
    });
    // A setting's box takes the keys typed in it, not the game.
    el.addEventListener("keydown", (ev) => ev.stopPropagation());
  }
}
let inputShown = "";
/** Says how the last press was read, when it changed. */
function showLastPress() {
  const el = $("input-last");
  const p = controls?.lastPress();
  if (!el || !p) return;
  const says = `Last press: held ${p.ms} ms, read for ${p.frames} ${p.frames === 1 ? "frame" : "frames"} (a frame is ${Math.round(1000 / FPS)} ms).`;
  if (says !== inputShown) { inputShown = says; el.textContent = says; }
}

/** A pad as a frames file's line (app.js's framesLine). */
function framesLine(p) {
  const hex = (b) => b.toString(16).padStart(2, "0");
  return p >> 8 ? `${hex(p & 0xff)} ${hex(p >> 8)}` : hex(p & 0xff);
}

// Play logs ------------------------------------------------------------

/** An input log's header and its frames a line each (app.js's splitLog):
 * an arcade log's runs spelt out a frame a line, `1 C......`. */
function splitLog(text) {
  const lines = text.split("\n").filter((l) => l.length);
  if (lines[0] === "gp-arcade-input 0") {
    const head = lines.filter((l) => /^(gp-arcade-input|system|columns) /.test(l));
    const frames = [];
    for (const l of lines) {
      const m = /^(\d+)\s+(\S+)$/.exec(l.split("#")[0].trim());
      if (m) for (let k = 0; k < Number(m[1]); k++) frames.push(`1 ${m[2]}`);
    }
    return { head: head.join("\n") + "\n", frames };
  }
  return { head: lines.slice(0, 2).join("\n") + "\n", frames: lines.slice(2) };
}

/** A frame line of a log as the player's bits. The NES's fields spell
 * RLDUTSBA from bit 7 down (gp-evidence's input_log), controller 2 in the
 * next byte; an arcade log's letters are its columns from bit 0. */
function padOf(l, columns) {
  if (columns) {
    const f = l.split(/\s+/)[1] ?? "";
    let p = 0;
    for (let i = 0; i < f.length; i++) if (f[i] !== ".") p |= 1 << i;
    return p;
  }
  const fields = l.trim().split(/\s+/).slice(1);
  let p = 0;
  fields.slice(0, 2).forEach((f, c) => {
    for (let i = 0; i < 8 && i < f.length; i++) if (f[i] !== ".") p |= 1 << (7 - i + 8 * c);
  });
  return p;
}

// The play the server holds as a path, so a clip sends only what was
// played since (app.js's sendPath).
let sentPath = null; // {path, text}
async function sendPath(text, warm) {
  const { head } = splitLog(text);
  let p;
  if (sentPath && text === sentPath.text) {
    p = { path: sentPath.path };
    if (warm !== undefined) p = await api("api/paths", { base: sentPath.path, tail: head, warm });
  } else if (sentPath && text.startsWith(sentPath.text)) {
    p = await api("api/paths", { base: sentPath.path, tail: head + text.slice(sentPath.text.length), warm });
  } else {
    p = await api("api/paths", { log: text, warm });
  }
  sentPath = { path: p.path, text };
  return p.path;
}

// The model ------------------------------------------------------------

/** The scene the model's frame plays, if one is: this page holds the game
 * and hands the frame its keys while it plays. */
const scenes = screenScenes();

function modelPost(m) {
  $("model-frame").contentWindow?.postMessage(m, location.origin);
}

// The model's sound plays through this page's one AudioContext, as on the
// public page (page.js's `__gpAudio`): the model's frame takes it
// (preview.js's `shared`), it outlives a frame loaded again, and its way
// to the speakers (`__gpAudioOut`) is where RECORD VIDEO hears the sound.
// It is made or resumed on every key and click of this page.
const audioKeep = audioKeeper(() => new AudioContext({ sampleRate: 44100 }));
window.__gpAudio = (make = true) => audioKeep.context(make);
window.__gpAudioOut = (c) => audioKeep.out(c);
for (const e of ["keydown", "pointerdown", "click", "touchend"]) addEventListener(e, () => audioKeep.context(true), true);

// The model's sound is the frame's own, and so is its switch: the
// settings screen's Sound line (preview.js's `soundSwitch`), kept in this
// browser as `gp-sound`. Read here for what a video says of itself.
function soundOn() {
  try { return localStorage.getItem("gp-sound") !== "off"; } catch (e) { return true; }
}

// A controller's buttons are no gesture to a browser: one who has only
// pressed those has no sound, and nothing a page can do starts it. So
// they are asked, over the screens, for the one click or key that does;
// the ask goes once the sound runs.
let soundAsk = null;
function askForSound() {
  const running = audioKeep.context(false)?.state === "running";
  if (soundAsk && running) { soundAsk.remove(); soundAsk = null; }
  if (soundAsk || running || !controls?.padBits()) return;
  soundAsk = document.createElement("p");
  soundAsk.id = "sound-ask";
  soundAsk.textContent = "Click or press a key to play with sound";
  (document.fullscreenElement ?? document.body).append(soundAsk);
}

// The layout the game's frame said it plays on, and the controls put on
// it: the frame can be ready before the controls are open, so both ask.
let frameLayout = null;
function ownLayout() {
  if (frameLayout !== "lanes" || !controls || controls.layout.id === "lanes") return;
  controls.setLayout("lanes");
  $("keys").textContent = LAYOUTS.lanes.footer;
}

window.addEventListener("message", (e) => {
  if (e.origin !== location.origin || e.source !== $("model-frame").contentWindow) return;
  const m = e.data;
  if (m?.gp === "ready") {
    model.ready = true;
    // The game's own input device, where it is not the machine's pad: a
    // game of four lanes is played on D, F, J and K here too, and F and
    // the rest of its keys are no longer the page's.
    frameLayout = m.layout ?? null;
    ownLayout();
    model.onReady?.();
  }
  else if (m?.gp === "failed") model.onFailed?.(m.message);
  else if (m?.gp === "loading") model.onLoading?.(m.step);
  else if (m?.gp === "at") {
    model.draws = m.draws ?? null;
    document.body.dataset.draws = m.draws ? JSON.stringify(m.draws) : "";
    // Where the model says it stands, of how many steps it has: the
    // report gives them beside the step the page asked for, so a model
    // that stands still while the original plays shows in what the page
    // reports (gp mechanic screen), not only on the person's screen.
    model.at = typeof m.frame === "number" ? m.frame : null;
    model.of = typeof m.of === "number" ? m.of : null;
    showBlock($("clip-block"), mode === "clip" ? m.block : null);
  }
  else if (m?.gp === "error") {
    model.error = String(m.message ?? "");
    fault(`The model: ${m.message}`, 6000);
  }
  else if (m?.gp === "settings") onSettings(m);
  else if (m?.gp === "scene") scenes.heard(m);
  else if (m?.gp === "under" || m?.gp === "played") frameAsks.get(m.id)?.(m);
});

/** What the model's frame was asked and not yet answered, by the ask's id. */
const frameAsks = new Map();
/** Asks the model's frame `m` (with an id added) and resolves its answer,
 * or null after `ms`. */
function askModel(m, ms = 3000) {
  const id = Math.random().toString(36).slice(2);
  return new Promise((res) => {
    const t = setTimeout(() => { frameAsks.delete(id); res(null); }, ms);
    frameAsks.set(id, (a) => { clearTimeout(t); frameAsks.delete(id); res(a); });
    modelPost({ ...m, id });
  });
}

// The game's settings screen (docs/settings.md) ------------------------
//
// Every game draws the same settings screen itself: its modes (retro,
// normal) and every switch of its profiles.toml. It opens in MODEL ONLY,
// where the model plays alone: beside the original the model is always the
// model as written, since that is what is compared and scored.

const settingsScreen = { open: false };
function settingsKey() { return `gp-settings:${model.name ?? ""}`; }
/** The switches the person keeps for this model ("retro", or names joined
 * by +), as app.js's profileName. */
function profileName() {
  try { return localStorage.getItem(settingsKey()) || "retro"; } catch (e) { return "retro"; }
}
/** The profile's part of the model's address: only the model played alone
 * takes one. */
function profileParam() {
  const p = profileName();
  return show.view === "solo" && p !== "retro" ? `&profile=${encodeURIComponent(p)}` : "";
}
// The settings screen's keys while it is open (app.js's SETTINGS_KEYS).
const SETTINGS_KEYS = { ArrowUp: "up", KeyW: "up", ArrowDown: "down", KeyS: "down", ArrowLeft: "left", KeyA: "left", ArrowRight: "right", KeyD: "right", Enter: "choose", Space: "choose", KeyX: "choose", Escape: "back", Backspace: "back", KeyZ: "back", F1: "open" };
const SETTINGS_PAD = [[12, "up"], [13, "down"], [14, "left"], [15, "right"], [0, "choose"], [1, "back"], [11, "open"]];
const settingsPadWas = new Set();
/** The settings keys pressed on the first gamepad since the last look. */
function settingsPadKeys() {
  const g = firstPad();
  const out = [];
  if (!g) return out;
  for (const [i, key] of SETTINGS_PAD) {
    const on = !!g.buttons[i]?.pressed;
    if (on && !settingsPadWas.has(i)) out.push(key);
    if (on) settingsPadWas.add(i); else settingsPadWas.delete(i);
  }
  return out;
}
/** Whether the settings screen can open now: the model playing alone. */
function settingsCan() { return mode === "live" && show.view === "solo" && model.on; }
/** Opens the game's settings screen; from another view, goes to MODEL ONLY
 * first and says so. */
function openSettings() {
  if (mode !== "live") { note("The settings open while you play: BACK TO PLAYING first."); return; }
  if (show.view !== "solo") {
    setView("solo");
    note("The settings are the model's own, so the screen went to MODEL ONLY. Press SETTINGS again once it plays.", 6000);
    return;
  }
  if (!model.on) { note("The model is still starting: press SETTINGS again in a moment."); return; }
  modelPost({ gp: "settings", key: "open", profile: profileName() });
}
/** A settings message from the model: open, or closed with the setting to
 * keep and whether it changes the switches. */
function onSettings(m) {
  settingsScreen.open = !!m.open;
  document.body.dataset.settings = settingsScreen.open ? "open" : "";
  if (m.open) { controls?.clearKeys(); return; }
  if (typeof m.profile !== "string") return;
  try { localStorage.setItem(settingsKey(), m.profile); } catch (e) { /* not kept */ }
  if (m.restart && show.view === "solo") {
    void loadModel(`Settings: ${m.profile.split("+").join(", ")}. The model starts again from power-on.`);
  }
}

/** The theme's part of the model's address: large art is drawn bigger than
 * the board, so it is fitted. */
function lookParam() {
  return show.pictures !== "game" ? `&theme=${encodeURIComponent(show.pictures)}&scale=fit${artScaleAsked ? `&art-scale=${artScaleAsked}` : ""}` : "";
}

/** The scale a link asked for (?art-scale=N): the model's page is opened
 * with it. A pick is made on the model's settings screen (SETTINGS, its
 * Scale line), which keeps it. */
const artScaleAsked = /^[1-9][0-9]?$/.test(new URLSearchParams(location.search).get("art-scale") ?? "") ? new URLSearchParams(location.search).get("art-scale") : "";

/** The rebuild built once at least: builds it first when it isn't, saying
 * how long it has taken. With `ask`, a gate card's look: the model as the
 * card's patch would leave it (ask_look.rs). */
async function ensureBuilt(ask = model.ask) {
  return buildModel(api, ask, {
    say: (st) => {
      model.say = ask ? "BUILDING THE MODEL AFTER THIS CHANGE" : "BUILDING THE MODEL";
      line(ask
        ? `Building the model as this change leaves it: ${Math.round(st.building)} s. Its module builds first, which takes a few minutes.`
        : `Building the playable model: ${Math.round(st.building)} s. The first build takes a few minutes. Play on meanwhile.`);
    },
    away: (w) => line(`The page's server is away, moving onto a new build most likely: waiting for it (${Math.round(w / 1000)} s).`),
  });
}

/** Where the model's page is served: main's build, or a card's look's. */
function modelBase() {
  return model.ask ? `rebuild-ask/${encodeURIComponent(model.ask)}/` : "rebuild/";
}

/** The model the screen plays: card `ask`'s change, or main's (null).
 * Whether that changed; the caller loads it (a clip opening loads it). */
function useModel(ask) {
  ask = ask ?? null;
  const changed = model.ask !== ask;
  model.ask = ask;
  document.body.dataset.modelAsk = ask ?? "";
  beforeButton();
  return changed;
}

/** Set while a gate card's LOOK AT IT opens its clip, which keeps the
 * card's model; any other clip opened goes back to main's. */
let cardOpening = false;

/** Back to main's model, forgetting the card: whether it was on another. */
function toMainModel() {
  model.card = null;
  return useModel(null);
}

/** The clip bar's BEFORE (main's model) or AFTER (the card's change),
 * shown while a gate card's clip is on the screens. */
function beforeButton() {
  const b = $("clip-before");
  if (!b) return;
  b.hidden = !model.card || mode !== "clip";
  b.textContent = model.ask ? "BEFORE" : "AFTER";
  b.title = model.ask ? "The model on main, before this change" : "The model after this change, as the card would land it";
}

/** Loads the model's page into its frame (again), then starts it where
 * the screen is: live at the original's frame, or at the clip's. The last
 * picture of the model stays on screen until the new one is on. With
 * `place`, the model alone goes on from there. */
async function loadModel(why, place = null) {
  const mine = ++model.token;
  // Where the person was in the build before (`modelPlace`), for the
  // preview to take by the rule for a save, else its level.
  window.__gpPlace = place;
  model.placed = !!place;
  model.loads++;
  // How many times the model was loaded, for a check of the page.
  document.body.dataset.loads = String(Number(document.body.dataset.loads ?? 0) + 1);
  model.ready = false;
  model.on = false;
  model.at = model.of = model.error = null;
  stateFor();
  const base = modelBase();
  try {
    const st = await ensureBuilt();
    if (mine !== model.token) return;
    model.build = st.build ?? null;
    try {
      const pj = await api(`${base}preview.json`);
      model.visible = Array.isArray(pj.visible) ? pj.visible : null;
      model.name = typeof pj.model === "string" ? pj.model : model.name ?? "";
      if (typeof pj.title === "string" && pj.title) {
        gameTitle = pj.title.toUpperCase();
        $("new-game-title").textContent = gameTitle;
      }
    } catch (e) { model.visible = null; }
    const f = $("model-frame");
    modelLooks = new Set([...modelLooks, ...Object.keys(themeTimes)]);
    // 30 s from the preview's last word, not from the start (model-load.js).
    // A frame that loads with no preview running in it (gp serve away
    // moving onto a new build) is loaded again: loaded() says whether the
    // preview's script ran (its window.__gp), which a page the browser
    // made for a server it couldn't reach, of no origin, can't show.
    f.onload = () => {
      let ran = false;
      try { ran = Boolean(f.contentWindow?.__gp); } catch (e) { /* not the server's page */ }
      if (mine === model.token) model.onFrameLoad?.(ran);
    };
    const w = waitForModel(() => {
      // A later load has the frame: this one's start again leaves it.
      if (mine !== model.token) return;
      // files=here: the preview reads the build beside it, not the
      // browser's store of installed games.
      f.src = `${base}index.html?control=1&files=here${lookParam()}${profileParam()}${placeParam(place)}&t=${Date.now()}`;
    });
    model.onFrameLoad = w.loaded;
    model.onReady = w.ready;
    model.onFailed = w.failed;
    model.onLoading = w.step;
    await w.done;
    if (mine !== model.token) return;
    await startModel(mine);
    if (why && mine === model.token) note(why);
  } catch (e) {
    if (mine !== model.token) return;
    model.say = model.ask ? "THE MODEL AFTER THIS CHANGE COULDN'T START" : "THE MODEL COULDN'T START";
    fault(model.ask
      ? `The model after this change couldn't start: ${e.message ?? e}. BEFORE shows main's.`
      : `The model couldn't start: ${e.message ?? e}`, 10000);
  }
}

/** Where the person is in the model played alone, for a new build to go on
 * from: the preview's own answer (preview.js `placeNow`). Null beside the
 * original and at a clip, where the model starts from the original's. */
function modelPlace() {
  if (mode !== "live" || show.view !== "solo" || !model.on) return null;
  try { return $("model-frame").contentWindow?.__gp?.placeNow?.() ?? null; } catch (e) { return null; }
}

function placeParam(place) {
  if (!place) return "";
  return `&place=1${place.level ? `&level=${encodeURIComponent(place.level)}` : ""}`;
}

/** Starts the loaded model where the screen is. */
async function startModel(mine = model.token) {
  // A model loaded to go on from a place may start at that level: anywhere
  // else, and at a second start, it is the model as written.
  if (model.placed && !(mode === "live" && show.view === "solo" && window.__gpPlace)) { await loadModel(); return; }
  const place = model.placed;
  window.__gpPlace = null;
  model.on = false;
  scenes.reset();
  if (mode === "clip") { await startModelAtClip(mine); return; }
  model.queue = [];
  if (show.view === "solo") {
    // The model alone, from its own start: it never waits on the
    // original's title screen (app.js's rbStartFree). From power-on, it
    // starts with the high scores this browser keeps (`kept`,
    // docs/shell.md "High scores"); a clip never does.
    // Its scenes start by their rules here alone: a person plays it.
    modelPost({ gp: "frames", text: "gp-frames 1\n", frame: 0, kept: true, scenes: scenes.asks({ mode, view: show.view, recording }), place });
    model.free = true;
    model.on = true;
    return;
  }
  model.free = false;
  const frame = player.frame(0);
  // The draws from here on wait for the start's frame.
  draws.live = draws.from !== null ? { base: null, lags: 0, early: [], lines: [] } : null;
  try {
    const path = await sendPath(player.inputLog(0).split("\n").slice(0, frame + 2).join("\n") + "\n");
    const r = await api("api/rebuild/start", { path, frame, ...(model.ask ? { ask: model.ask } : {}) });
    if (mine !== model.token || mode !== "live" || show.view === "solo") return;
    // The sites first heard of: recording starts now, so the start is
    // taken again from here, with every draw after it.
    if (recordLiveDraws(r.draw_sites ?? null)) { void startModel(mine); return; }
    let given;
    const n = draws.live;
    if (n) {
      n.base = r.original_frame ?? frame;
      for (const [f, polled, ds] of n.early) drawLines(n, f, polled, ds);
      n.early = [];
      given = { base: n.base, lines: softLines(draws.sites) + n.lines.join("") };
      n.lines = [];
    }
    const frames = "gp-frames 1\n" + model.queue.map(framesLine).join("\n");
    model.queue = [];
    modelPost({ gp: "load-state", state: r.state, text: frames + "\n", frame: 1e9, draws: given });
    model.on = true;
  } catch (e) {
    // Not in play yet (the title screen): again in a second.
    if (mine !== model.token || mode !== "live") return;
    model.say = "THE MODEL JOINS ONCE THE GAME IS IN PLAY";
    setTimeout(() => { if (mine === model.token && mode === "live" && !model.on) void startModel(mine); }, 1000);
  }
}

/** The model at the clip's start, with the clip's presses on the frames
 * the original read them, stood at the clip's frame. */
async function startModelAtClip(mine) {
  const c = clip;
  if (!c) return;
  try {
    // Both may be sent twice: through a server moving onto a new build.
    c.path ??= await reach(() => sendPath(c.log));
    // A lead's frames play on the original only (clipModel).
    c.joined = null;
    const asked = clipModel(c);
    // later: a clip from before the game is in play takes the model's
    // start at the first frame after it the model stands for.
    const r = await reach(() => api("api/rebuild/start", { path: c.path, frame: asked.frame, later: true, ...(model.ask ? { ask: model.ask } : {}) }));
    if (mine !== model.token || clip !== c) return;
    const joined = r.started === false ? null : r.original_frame ?? asked.frame;
    if (joined == null || joined - c.start >= c.frames) {
      // The game isn't in play anywhere in the clip: no model to show.
      model.say = "THE GAME ISN'T IN PLAY IN THIS CLIP: NO MODEL TO SHOW";
      return;
    }
    c.joined = joined;
    const m = clipModel(c);
    const text = "gp-frames 1\n" + c.polled.slice(m.before).map(framesLine).join("\n") + "\n";
    let given;
    if (c.draws) {
      const n = { base: r.original_frame ?? m.frame, lags: 0, lines: [] };
      for (const [f, polled] of c.frameDraws.slice(m.from)) drawLines(n, f, polled, c.draws.get(f) ?? []);
      given = { base: n.base, lines: c.soft + n.lines.join("") };
    }
    modelPost({ gp: "load-state", state: r.state, text, frame: modelStepAt(c, c.f), draws: given });
    model.on = true;
  } catch (e) {
    if (mine !== model.token || clip !== c) return;
    model.say = "THE MODEL CAN'T START AT THIS CLIP";
    fault(`The model can't start at the clip's start: ${String(e.message ?? e).slice(0, 160)}`, 8000);
  }
}

/** The model's last picture, in the board's place on its screen. A theme
 * drawn larger than the board is scaled down into it (app.js's
 * drawLiveRebuild). Kept as it was while the model isn't on. */
function grabModel() {
  const c = $("model-frame").contentDocument?.getElementById("game");
  const g = offB.getContext("2d", { willReadFrequently: true });
  if (!model.on || !c || !c.width) {
    if (!model.everOn) {
      g.fillStyle = colour("--bg");
      g.fillRect(0, 0, W, H);
    }
    return false;
  }
  model.everOn = true;
  g.imageSmoothingEnabled = false;
  g.fillStyle = colour("--bg");
  g.fillRect(0, 0, W, H);
  const [vl, vt, vw, vh] = model.visible ?? [0, 0, W, H];
  if (c.width > vw || c.height > vh) {
    g.imageSmoothingEnabled = true;
    g.drawImage(c, vl, vt, vw, vh);
  } else {
    g.drawImage(c, vl, vt);
  }
  return true;
}

// Drawing --------------------------------------------------------------

/** The screens' size: the largest that fits the window, two across side
 * by side, one otherwise. */
let fitKey = "";
function fit() {
  const [w, h] = show.view === "solo" ? [$("a").width, $("a").height] : [W, H];
  const key = `${innerWidth} ${innerHeight} ${w} ${h} ${show.view}`;
  if (key === fitKey) return;
  fitKey = key;
  const two = show.view === "side" && innerWidth > 640;
  const room = Math.min(innerWidth - 32, 1600) - (two ? 12 : 0) - (two ? 8 : 4);
  const high = innerHeight - $("screens").getBoundingClientRect().top - 130;
  const s = Math.max(0.1, Math.min((two ? room / 2 : room) / w, Math.max(120, high) / h));
  document.documentElement.style.setProperty("--cw", `${Math.floor(w * s)}px`);
  document.documentElement.style.setProperty("--ch", `${Math.floor(h * s)}px`);
}
window.addEventListener("resize", () => { fitKey = ""; fit(); });

/** A small label in the corner of a picture. */
function badge(g, text) {
  g.save();
  g.font = `${Math.max(8, Math.round(H / 30))}px monospace`;
  const h = Math.max(10, Math.round(H / 24));
  const y = g.canvas.height - h - 2;
  g.fillStyle = colour("--bg");
  g.globalAlpha = 0.75;
  g.fillRect(2, y, g.measureText(text).width + 8, h);
  g.globalAlpha = 1;
  g.fillStyle = colour("--warn");
  g.fillText(text, 6, y + h - 2);
  g.restore();
}

/** The original's picture (offA) and the model's (offB) in the chosen
 * view (app.js's drawPair): side by side, the model over the original at
 * the chosen transparency, or each colour's distance, black where they
 * match. */
function drawPair(haveModel) {
  const a = $("a").getContext("2d"), b = $("b").getContext("2d");
  const side = show.view === "side";
  $("screens").className = show.view;
  $("fig-b").hidden = !side;
  const pics = show.pictures === "game" ? "" : ` IN ${show.pictures.toUpperCase()}`;
  // A gate card's change on the screen says so; BEFORE (main's model) says
  // that it is main's while the card's clip is up.
  const which = model.ask ? "AFTER THIS CHANGE: " : model.card && mode === "clip" ? "BEFORE THIS CHANGE: " : "";
  $("cap-a").textContent = alone ? `${which}${(URL_GAME ?? "THE GAME").toUpperCase()}${pics}` : side ? "THE ORIGINAL" : show.view === "top" ? `${which}THE MODEL OVER THE ORIGINAL, ${Math.round(show.opacity * 100)}%` : show.view === "solo" ? `${which}THE MODEL ALONE${pics}` : `${which}THE DIFFERENCE: BLACK WHERE THEY MATCH`;
  $("cap-b").textContent = `${which}THE MODEL${pics}`;
  $("fig-b").classList.toggle("after", !!model.ask);
  if (show.view === "solo") {
    // The model at its own size: a theme's large art kept sharp.
    const c = $("model-frame").contentDocument?.getElementById("game");
    const ok = haveModel && c && c.width;
    const [cw, ch] = ok ? [c.width, c.height] : [W, H];
    if ($("a").width !== cw || $("a").height !== ch) { $("a").width = cw; $("a").height = ch; fitKey = ""; }
    fit();
    if (ok) a.drawImage(c, 0, 0);
    else { a.drawImage(offB, 0, 0); if (model.say) badge(a, model.say); }
    return;
  }
  if ($("a").width !== W || $("a").height !== H) { $("a").width = W; $("a").height = H; fitKey = ""; }
  fit();
  a.globalAlpha = 1;
  if (side) {
    a.drawImage(offA, 0, 0);
    b.drawImage(offB, 0, 0);
    if (!haveModel && model.say) badge(b, model.say);
  } else if (show.view === "top") {
    a.drawImage(offA, 0, 0);
    a.globalAlpha = show.opacity;
    a.drawImage(offB, 0, 0);
    a.globalAlpha = 1;
    if (!haveModel && model.say) badge(a, model.say);
  } else {
    const pa = offA.getContext("2d", { willReadFrequently: true }).getImageData(0, 0, W, H).data;
    const pb = offB.getContext("2d", { willReadFrequently: true }).getImageData(0, 0, W, H).data;
    const out = new Uint8ClampedArray(pa.length);
    for (let i = 0; i < pa.length; i += 4) {
      out[i] = Math.abs(pa[i] - pb[i]); out[i + 1] = Math.abs(pa[i + 1] - pb[i + 1]); out[i + 2] = Math.abs(pa[i + 2] - pb[i + 2]); out[i + 3] = 255;
    }
    a.putImageData(new ImageData(out, W, H), 0, 0);
    if (!haveModel && model.say) badge(a, model.say);
  }
  if (recording) badge(a, `RECORDING ${((player.frame(0) - recording.start) / FPS).toFixed(1)} S`);
}

function putOriginal(slot) {
  offA.getContext("2d").putImageData(new ImageData(player.rgba(slot), W, H), 0, 0);
}

// A clip ---------------------------------------------------------------

const SNAP_EVERY = 60;

/** A draws script's draws by the original's frame: [site, value] each. */
function readDraws(text) {
  const by = new Map();
  for (const l of text.split("\n")) {
    const m = /^(\d+)\s+(\S+)\s+(\d+)$/.exec(l.split("#")[0].trim());
    if (!m) continue;
    const f = Number(m[1]);
    if (!by.has(f)) by.set(f, []);
    by.get(f).push([m[2], Number(m[3])]);
  }
  return by;
}
/** A draws script's `soft SITE` lines. */
function softOf(text) {
  return text.split("\n").filter((l) => /^soft\s+\S+$/.test(l.trim())).map((l) => l.trim() + "\n").join("");
}

/** Shows clip `n` of `mechanic` at frame `f`: the original replayed in the
 * player's second console to the clip's start, every frame of the clip
 * played once to learn which frames read the pad, then both games stood at
 * `f`. */
async function openClip(n, mechanic, f) {
  if (video) await stopVideo("A clip opened: your video ended there.");
  if (recording) stopRecording(false);
  const key = `${mechanic ?? ""}/${n}`;
  // Any clip but a gate card's (judgeOn) plays on main's model.
  const back = cardOpening ? false : toMainModel();
  if (clip && clip.key === key) {
    seekClip(f);
    if (back) void loadModel();
    return;
  }
  const { meta, log } = await fetchClip(api, apiText, { n, mechanic }, { away: clipAway });
  if (mode === "clip" && clip) backToClipless();
  await showClipLog({ key, n, mechanic: meta.mechanic, work: null, name: `CLIP ${n} OF ${meta.mechanic.toUpperCase()}`, says: `clip ${n} of ${meta.mechanic}`, note: meta.note ?? "", start: meta.start, frames: meta.frames, log, draws: meta.draws ?? null, drawSites: meta.draw_sites ?? null }, f);
}

/** Shows the corpus clip a refine works on (api/screen/work-clip), looping
 * the window's frames [lo, hi] from the clip's start. */
async function openWorkClip(id, lo, hi, name, lead = 0) {
  // It loads the model again below, on main's unless a gate card opens it.
  if (!cardOpening) toMainModel();
  const { meta } = await fetchClip(api, apiText, { id }, { away: clipAway });
  if (mode === "clip" && clip) backToClipless();
  // A lead: the clip taken from that many frames before its start, as far
  // as its play reaches back, so a sound that begins just before the
  // clip's first frame is heard. Frames then count from the earlier start.
  const early = Math.max(0, Math.min(meta.start ?? 0, Math.round(Number(lead) || 0)));
  await showClipLog({ key: `work/${id}`, n: null, mechanic: null, work: id, name: name ?? `THE CLIP YOUR AGENT REFINES: ${id.toUpperCase()}`, says: `corpus clip ${id}`, note: meta.name ?? "", start: (meta.start ?? 0) - early, frames: meta.frames + early, lead: early, log: meta.log, draws: meta.draws ?? null, drawSites: meta.draw_sites ?? null }, lo);
  // A window past the clip's end stops at its last frame. The clip shows
  // while its model loads (showClipLog awaits loadModel), so the person may
  // have stood it already (a sprite run clicked): it stays where they put
  // it (sprite-run-click-stays-at-its-frame).
  if (clip?.work === id && !clip.held) {
    const last = clip.frames - 1;
    const from = Math.max(0, Math.min(lo, last));
    clip.loop = [from, Math.max(from, Math.min(hi, last))];
    playClip(true);
  }
}

// A clip to judge on: a row asking the person may carry the clip that shows
// what they are to judge (gp mechanic queue --clip N --frames A-B --look
// THEME: row.clip, {n, mechanic?} or {id}, with from, to and look). A click
// on the row, on its item in YOUR TURN or on its card sets it up on the
// screens: the original beside the model, in that theme, at those frames
// (played in a loop, or stood still on one frame).

/** The words for a row's clip: "CLIP 1, FRAMES 200 TO 230, IN DUSK". */
function judgeWords(r) {
  const c = r.clip;
  let s = c.id ? `CLIP ${c.id}` : c.mechanic && c.mechanic !== r.mechanic ? `CLIP ${c.n} OF ${c.mechanic}` : `CLIP ${c.n}`;
  if (typeof c.from === "number") s += c.to > c.from ? `, FRAMES ${c.from} TO ${c.to}` : `, FRAME ${c.from}`;
  if (c.look) s += c.look === "game" ? ", IN THE GAME'S PICTURES" : `, IN ${c.look}`;
  return s.toUpperCase();
}

/** Sets row `r`'s clip up on the screens for the person to judge. */
async function judgeOn(r) {
  const c = r?.clip;
  if (!c) return;
  if (recording || sending) { note("Send the recording first: RECORD (or R)."); return; }
  show.by = "person";
  setView("side");
  if (c.look && c.look !== show.pictures) setPictures(c.look);
  $("screens").scrollIntoView({ behavior: "smooth", block: "start" });
  const lo = typeof c.from === "number" ? c.from : 0;
  const hi = typeof c.to === "number" ? c.to : null;
  // A gate card's clip plays the card's change (r.ask, the card's id: the
  // model as its patch would leave it); a row's own clip plays main's.
  model.card = r.ask ?? null;
  const changed = useModel(r.ask ?? null);
  const loads = model.loads;
  note(`Setting up ${judgeWords(r).toLowerCase()} for ${r.mechanic}${r.ask ? ", the model after this change" : ""}.`, 60000);
  try {
    cardOpening = true;
    try {
      if (c.id) await openWorkClip(c.id, lo, hi ?? lo, `TO JUDGE FOR ${r.mechanic.toUpperCase()}: ${String(c.id).toUpperCase()}`);
      else {
        await openClip(c.n, c.mechanic ?? r.mechanic, lo);
        if (clip) $("clip-name").textContent = clipName(`TO JUDGE FOR ${r.mechanic.toUpperCase()}: CLIP ${c.n} OF ${String(c.mechanic ?? r.mechanic).toUpperCase()}`, clip.log);
      }
    } finally { cardOpening = false; }
    show.by = "person";
    if (!clip) return;
    // The same clip was up already (no load): the other model loads now.
    if (changed && model.loads === loads) void loadModel();
    beforeButton();
    // A clip the person stood while it loaded stays where they put it.
    if (!clip.held) {
      seekClip(lo, true);
      if (hi !== null && hi > lo) { clip.loop = [lo, Math.min(hi, clip.frames - 1)]; playClip(true); }
      else { clip.loop = null; playClip(false); }
    }
    document.body.dataset.judging = r.mechanic;
    note(r.ask
      ? `${r.mechanic}: ${judgeWords(r).toLowerCase()}, the original on the left, the model after this change on the right. BEFORE shows main's.`
      : `${r.mechanic}: ${judgeWords(r).toLowerCase()}, the original on the left. ${r.note ?? ""}`.trim(), 10000);
    drawClips();
    report();
  } catch (e) { fault(`Couldn't set up the clip for ${r.mechanic}: ${e.message ?? e}`, 8000, "LOOK AT IT on the row"); }
}

/** A LOOK AT IT button for row `r`'s clip; with `r.ask` (a gate card's),
 * the model beside the original is the card's change. */
function judgeButton(r, size = "s") {
  const b = el("button", `btn ${size} judge`, `LOOK AT IT: ${judgeWords(r)}`);
  b.type = "button";
  b.title = r.ask
    ? "Sets this clip up on the screens above: the original beside the model after this change, at the frames in question (BEFORE shows main's)"
    : "Sets this clip up on the screens above: the original beside the model, at the frames in question";
  b.addEventListener("click", (e) => { e.stopPropagation(); e.currentTarget.blur(); void judgeOn(r); });
  return b;
}

/** Whether row `r` asks the person to confirm a look a yes locks: asking
 * them, with a clip in the game's own pictures (crate::approved::confirmable). */
const confirmable = (r) => r?.status === "asking you" && !r.confirmed && r.clip?.look === "game"
  && (typeof r.clip.id === "string" || typeof r.clip.n === "number");

/** A CONFIRM button for row `r`, or null: the person's yes to the look,
 * which gp serve's runner locks (gp mechanic approve, through the model
 * gate) with no worker. */
function confirmButton(r) {
  if (!confirmable(r)) return null;
  const b = el("button", "btn s primary judge confirm", "CONFIRM: IT LOOKS RIGHT");
  b.type = "button";
  b.title = "Say it looks right, so no later change can make it look worse";
  b.addEventListener("click", async (e) => {
    e.stopPropagation();
    const btn = e.currentTarget;
    btn.blur();
    btn.disabled = true;
    try {
      await api("api/confirm", { mechanic: r.mechanic });
      note(`${r.mechanic}: you said it looks right. Saving it now.`, 6000);
      turnDrawn = "";
      await refreshLists(true);
    } catch (err) {
      btn.disabled = false;
      fault(`Your yes didn't save: ${err.message ?? err}`, 8000);
    }
  });
  return b;
}

/** MAKE ITS CARD on a row marked iterating (`r.iterating`): the person
 * says to gate it now, as one patch on one card (api/land-it); null for
 * any other row. It lands nothing, so it doesn't say LAND IT: the card's
 * YES, LAND IT does that. */
function landItButton(r) {
  if (!r.iterating) return null;
  const b = el("button", "btn s primary judge confirm", "MAKE ITS CARD");
  b.type = "button";
  b.title = "You are done trying it: a worker gates all of its work as one patch and puts one card up for your YES. Nothing lands before that YES";
  b.addEventListener("click", async (e) => {
    e.stopPropagation();
    const btn = e.currentTarget;
    btn.blur();
    btn.disabled = true;
    try {
      await api("api/land-it", { mechanic: r.mechanic });
      note(`${cardTitle(r.mechanic)}: a worker puts all of it on one card for your YES.`, 6000);
      await refreshLists(true);
    } catch (err) {
      btn.disabled = false;
      fault(`MAKE ITS CARD didn't save: ${err.message ?? err}`, 8000);
    }
  });
  return b;
}

/** A clip's play from power-on on both screens, from `c.start` for
 * `c.frames`, stood at `f`. */
async function showClipLog(c, f) {
  const { log } = c;
  const { head, frames } = splitLog(log);
  const columns = /^columns /m.test(head);
  const start = c.start ?? 0;
  const length = Math.max(1, Math.min(c.frames ?? frames.length - start, frames.length - start));
  const pads = frames.slice(start, start + length).map((l) => padOf(l, columns));
  mode = "clip";
  model.on = false;
  model.say = "THE MODEL IS STARTING";
  const { n, mechanic } = c;
  note(`Loading ${c.says}.`, 60000);
  // The clip plays on the set it was recorded on.
  player.replay(1, await romFor(log), log);
  if (mode !== "clip") return;
  for (let at = player.frame(1); at < start;) {
    player.runTo(1, Math.min(start, at + 600));
    if (player.frame(1) === at) break;
    at = player.frame(1);
    line(`Loading ${c.says}: ${Math.round((100 * at) / Math.max(1, start))}% of the way to its start.`);
    await new Promise((res) => setTimeout(res, 0));
    // The person went back to playing while it loaded.
    if (mode !== "clip") return;
  }
  const snaps = new Map([[0, player.save(1)]]);
  // The original's draws over the clip: those kept with it when it was
  // recorded, else recorded from the replay at the mapping's sites.
  let clipDraws = c.draws ? readDraws(c.draws) : null;
  const sites = c.drawSites ?? draws.sites;
  const recordHere = !clipDraws && !!sites && player.recordsDraws();
  if (recordHere) { player.drawSites(1, sites); clipDraws = new Map(); }
  const polled = [], upTo = [], frameDraws = [];
  for (let i = 0; i < length; i++) {
    const read = player.step(1, pads[i]);
    if (read) polled.push(pads[i]);
    upTo.push(polled.length);
    const f = player.frame(1);
    frameDraws.push([f, read]);
    if (recordHere) {
      const ds = player.draws(1);
      if (ds.length) clipDraws.set(f, ds);
    }
    if ((i + 1) % SNAP_EVERY === 0) snaps.set(i + 1, player.save(1));
  }
  if (recordHere) player.drawSites(1, "");
  clip = {
    // held: the person stood it at a frame (holdClip); nothing that started
    // before sets it playing again.
    key: c.key, n, mechanic, work: c.work, loop: null, held: false, note: c.note, start, frames: length, lead: c.lead ?? 0, log, pads, polled, upTo, snaps, f: 0, pos: length, playing: false, path: null,
    draws: clipDraws, frameDraws, soft: c.draws ? softOf(c.draws) : softLines(sites),
  };
  spriteRunsFor();
  $("clip-scrub").max = String(length - 1);
  $("clip-name").textContent = clipName(c.name, log);
  $("clipbar").hidden = false;
  beforeButton();
  $("record").disabled = true;
  seekClip(f ?? 0, true);
  const says = c.says[0].toUpperCase() + c.says.slice(1);
  note(`${says}${clip.note ? `: ${clip.note}` : ""}.`, 6000);
  await loadModel();
}

/** Both games at frame `f` of the clip: the original from the snapshot at
 * or before it, the model seeked to the steps it had taken by then. */
function seekClip(f, quiet) {
  const c = clip;
  if (!c) return;
  f = Math.max(0, Math.min(c.frames - 1, Math.round(Number(f) || 0)));
  const want = f + 1;
  if (c.pos > want || want - c.pos > SNAP_EVERY) {
    const from = Math.floor(want / SNAP_EVERY) * SNAP_EVERY;
    const at = [...c.snaps.keys()].filter((k) => k <= from).reduce((x, y) => Math.max(x, y), 0);
    player.restore(1, c.snaps.get(at));
    c.pos = at;
  }
  while (c.pos < want) { player.step(1, c.pads[c.pos]); c.pos++; }
  c.f = f;
  putOriginal(1);
  if (model.on) modelPost({ gp: "seek", frame: modelStepAt(c, f) });
  $("clip-scrub").value = String(f);
  $("clip-at").textContent = `frame ${f} of ${c.frames - 1}`;
  drawStrip();
  if (!quiet) report();
}

/** The person stood the clip at frame `f`: it stands there, its loop let go,
 * until BACK TO PLAYING, a game button or another clip. Following the work
 * holds too (holdBy's "looking"), and a load that started before it (the
 * clip shows while its model loads) leaves it there. */
function holdClip(f) {
  if (!clip) return;
  show.by = "person";
  clip.held = true;
  clip.loop = null;
  playClip(false);
  seekClip(f);
}

function playClip(on) {
  if (!clip) return;
  clip.playing = on;
  $("clip-play").textContent = on ? "STAND STILL" : "PLAY";
  report();
}

/** Forgets the clip shown, before another loads. */
function backToClipless() {
  clip = null;
  model.on = false;
  spriteRunsFor();
  stateFor();
}

// A corpus clip's sprite runs ------------------------------------------
//
// SPRITE RUNS on a corpus clip's bar lists, beside the clip, the runs of
// frames where the original shows a sprite the model doesn't draw
// (missing) or the model draws one the original doesn't (extra), from the
// scan gp picture --sprites makes (api/screen/sprite-runs, which scans off
// the server's thread once for a clip and model version). A run clicked
// stands both games at its first frame; while the clip stands in a run,
// the missing sprites are boxed on the original's side.

const RUN_BOX = "--key";
const sprites = { id: null, open: false, runs: null, at: -1, loading: null };

/** The list follows the clip shown: SPRITE RUNS on a corpus clip only,
 * the list closed and forgotten when another clip comes. */
function spriteRunsFor() {
  const id = clip?.work ?? null;
  $("clip-runs").hidden = !id;
  if (sprites.id === id) return;
  Object.assign(sprites, { id, runs: null, at: -1 });
  $("sprite-runs-list").replaceChildren();
  showSpriteRuns(false);
  // The strip under the clip's frames needs its runs: the scan starts as
  // the clip opens, not only when SPRITE RUNS is pressed.
  drawStrip();
  if (id) void loadSpriteRuns(id);
}

function showSpriteRuns(on) {
  sprites.open = on && !!sprites.id;
  $("sprite-runs").hidden = !sprites.open;
  $("clip-runs").textContent = sprites.open ? "HIDE SPRITE RUNS" : "SPRITE RUNS";
  if (sprites.open && !sprites.runs) void loadSpriteRuns(sprites.id);
}

/** Asks for clip `id`'s runs until the scan ends: its list, or why not. */
async function loadSpriteRuns(id) {
  if (sprites.loading === id) return;
  sprites.loading = id;
  const says = $("sprite-runs-says");
  says.textContent = `Scanning the sprites of ${id} on the model as it is now: the list comes when the scan ends.`;
  try {
    for (;;) {
      if (sprites.id !== id) return;
      let v;
      try { v = await api(`api/screen/sprite-runs?id=${encodeURIComponent(id)}`); } catch (e) {
        if (sprites.id === id) says.textContent = `The sprite runs of ${id} couldn't be read: ${e.message ?? e}`;
        return;
      }
      if (sprites.id !== id) return;
      if (v.state === "done") { sprites.runs = v.runs ?? []; drawSpriteRuns(v); return; }
      if (v.state === "failed") { says.textContent = `The scan of ${id}'s sprites failed: ${v.error}`; return; }
      await new Promise((r) => setTimeout(r, 1500));
    }
  } finally { if (sprites.loading === id) sprites.loading = null; }
}

/** A run in words: its frames and what differs on its first frame. */
function runWords(r) {
  const frames = r.to > r.from ? `FRAMES ${r.from} TO ${r.to}` : `FRAME ${r.from}`;
  const parts = [];
  if (r.missing?.length) parts.push(`MISSING FROM THE MODEL: ${r.missing.length} (${[...new Set(r.missing.map((m) => m.code))].join(" ")})`);
  if (r.extra?.length) parts.push(`DRAWN BY THE MODEL ONLY: ${r.extra.length} (${[...new Set(r.extra.map((x) => x.kind))].join(", ")})`);
  return `${frames}: ${parts.join("; ")}`;
}

function drawSpriteRuns(v) {
  const runs = sprites.runs;
  $("sprite-runs-says").textContent = runs.length
    ? `${runs.length} runs of frames where the original and the model differ on sprites (model version ${v.model}). A click stands the clip at a run's first frame, the missing sprites boxed on the original.`
    : `No sprite runs: on each of the ${v.frames} frames scanned the model draws the sprites the original shows, and no others (model version ${v.model}).`;
  $("sprite-runs-list").replaceChildren(...runs.map((r) => {
    const li = el("li");
    const b = el("button", "btn s link sprite-run", runWords(r));
    b.type = "button";
    b.title = "Stands the clip at this run's first frame, the missing sprites boxed on the original: nothing else changes";
    b.dataset.from = String(r.from);
    b.addEventListener("click", (e) => {
      e.currentTarget.blur();
      if (!clip || clip.work !== sprites.id) return;
      holdClip(r.from);
      markSpriteRun();
    });
    li.append(b);
    return li;
  }));
  sprites.at = -1;
  drawStrip();
  drawReviewClips();
}

/** The run the clip stands in, or -1. */
function spriteRunAt() {
  if (!clip || !sprites.runs || clip.work !== sprites.id) return -1;
  return sprites.runs.findIndex((r) => clip.f >= r.from && clip.f <= r.to);
}

function markSpriteRun(i = spriteRunAt()) {
  sprites.at = i;
  [...$("sprite-runs-list").children].forEach((li, k) => li.classList.toggle("at", k === i));
}

/** The missing sprites of the frame the clip stands at, boxed on the
 * original's side, while the list is open. */
function drawSpriteBoxes() {
  if (!sprites.open) return;
  const i = spriteRunAt();
  if (i !== sprites.at) markSpriteRun(i);
  if (i < 0 || show.view === "solo") return;
  const r = sprites.runs[i];
  const g = $("a").getContext("2d");
  g.save();
  g.strokeStyle = colour(RUN_BOX);
  g.lineWidth = 1;
  for (const [x, y, w, h] of r.boxes?.[clip.f - r.from] ?? []) g.strokeRect(x + 0.5, y + 0.5, Math.max(1, w - 1), Math.max(1, h - 1));
  g.restore();
}

// A corpus clip's strip and one level's review ---------------------------
//
// Under a corpus clip's bar a strip of its frames, green where the
// original and the model agree on sprites and red on its sprite runs, a
// mark where the clip stands; PREVIOUS DIFF and NEXT DIFF jump between the
// runs (GitHub issue 156). ?review=LEVEL opens one level's clips from the
// scoreboard, each side by side with its strip (GitHub issue 199).
//
// A session's clip has the strip too, by game state (GitHub issue 396):
// its review (api/clips/N.rebuild.json, the clip played on the model as
// gp clip score plays it) says each frame where the mapped state differs,
// and the line under the strip names the measures that differ at the
// frame shown, with both values.

// `key`, the session clip the review is of (clip.key); `runs` and `diffs`
// (stateRuns) once it came, or `error` with why it didn't.
const state = { key: null, runs: null, diffs: null, error: null };

/** The review of the session clip shown, asked again as the model loads
 *  (the server keeps it until the model changes). A gate card's change
 *  has none: the review is of main's model. */
function stateFor() {
  const c = clip && !clip.work && clip.n != null && !model.ask ? clip : null;
  const key = c?.key ?? null;
  // The same clip asked again keeps its strip until the new one comes.
  if (state.key !== key) Object.assign(state, { key, runs: null, diffs: null, error: null });
  drawStrip();
  if (!c) return;
  const mine = () => state.key === key && clip === c;
  api(`api/clips/${c.n}.rebuild.json?mechanic=${encodeURIComponent(c.mechanic)}`).then(
    (v) => { if (mine()) Object.assign(state, { error: null }, stateRuns(v, c.frameDraws.map((d) => d[0]))); },
    (e) => { if (mine()) Object.assign(state, { runs: null, diffs: null, error: e.message ?? String(e) }); },
  ).then(drawStrip);
}

/** The runs the strip shows and the DIFF buttons jump between: a corpus
 *  clip's sprite runs, a session clip's frames that differ on game state;
 *  null while neither has come. */
function stripRuns() {
  if (!clip) return null;
  if (clip.work) return sprites.id === clip.work ? sprites.runs : null;
  return state.key === clip.key ? state.runs : null;
}

/** The strip of the clip shown, or none when no clip with one is up. */
function drawStrip() {
  const work = !!clip?.work && sprites.id === clip.work;
  const on = mode === "clip" && !!clip && (work || (!clip.work && state.key === clip.key));
  $("clip-strip-box").hidden = !on;
  for (const id of ["clip-diff-prev", "clip-diff-next"]) $(id).hidden = !on;
  if (!on) return;
  const runs = stripRuns();
  $("clip-diff-prev").disabled = !runs || jumpTo(runs, clip.f, -1) === null;
  $("clip-diff-next").disabled = !runs || jumpTo(runs, clip.f, 1) === null;
  const c = $("clip-strip");
  const w = Math.max(1, Math.round(c.clientWidth || 360));
  if (c.width !== w) c.width = w;
  const g = c.getContext("2d");
  g.clearRect(0, 0, c.width, c.height);
  const n = clip.frames;
  const x = (f) => Math.floor((f * c.width) / Math.max(1, n));
  if (runs) {
    for (const s of stripOf(n, runs)) {
      g.fillStyle = colour(s.differ ? "--bad" : "--ok-dark");
      g.fillRect(x(s.from), 0, Math.max(1, x(s.to + 1) - x(s.from)), c.height);
    }
  } else {
    g.fillStyle = colour("--grey-2");
    g.fillRect(0, 0, c.width, c.height);
  }
  g.fillStyle = colour("--fg");
  g.fillRect(Math.min(c.width - 2, x(clip.f)), 0, 2, c.height);
  const says = work ? stripWords(n, runs) : stateWords(n, state, clip.f);
  if ($("clip-strip-says").textContent !== says) $("clip-strip-says").textContent = says;
}

/** Stands the clip at the next difference (`dir` 1) or the one before. */
function jumpDiff(dir) {
  const runs = stripRuns();
  if (!runs) return;
  const f = jumpTo(runs, clip.f, dir);
  if (f === null) return;
  holdClip(f);
  markSpriteRun();
}

// `asked`, the level the address names; `level`, the scoreboard's name of
// it (levelOf), or null while the scoreboard has none of that name or number.
const review = { asked: reviewRoute(location.search), level: null, why: null, lines: [], opened: false, key: "" };

/** The REVIEW LEVEL links under the scoreboard and, at ?review=LEVEL, the
 *  level's clips. The first clip opens by itself once. */
function drawReview(lines) {
  review.lines = lines ?? [];
  const levels = levelsOf(review.lines);
  const pick = levelPick(review.lines, review.asked);
  review.level = pick.level;
  review.why = pick.why;
  const key = JSON.stringify([levels, review.asked, review.level, review.lines.map((l) => [l.clip, l.level, l.sprites])]);
  if (key === review.key) return;
  review.key = key;
  $("review-links").replaceChildren(...levels.map((lv) => {
    const a = el("a", "btn s", `REVIEW LEVEL ${lv}`);
    a.href = reviewAddress(location.search, lv);
    a.title = "Opens this level's clips one by one, the original beside the model, with a strip of where they differ";
    return a;
  }));
  $("review").hidden = review.asked === null;
  if (review.asked === null) return;
  $("review-head").textContent = review.level === null
    ? `LEVEL ${review.asked}: NOT ON THE SCOREBOARD`
    : `LEVEL ${review.level}: EACH CLIP SIDE BY SIDE, THE ORIGINAL BESIDE THE MODEL`;
  $("review-levels").replaceChildren(...levels.map((lv) => {
    const a = el("a", `btn s${lv === review.level ? " on" : ""}`, `LEVEL ${lv}`);
    a.href = reviewAddress(location.search, lv);
    if (lv === review.level) a.setAttribute("aria-current", "page");
    return a;
  }), (() => {
    const a = el("a", "btn s quiet", "CLOSE");
    a.href = reviewAddress(location.search, null);
    a.title = "Leaves the level's review for the screen page as it was";
    return a;
  })());
  drawReviewClips();
  const clips = clipsOfLevel(review.lines, review.level);
  if (!review.opened && clips.length) {
    review.opened = true;
    void openReviewClip(clips[0]);
  }
}

/** At ?review=LEVEL with no scoreboard to read: the review says why. */
function reviewCannot(why) {
  if (review.asked === null) return;
  $("review").hidden = false;
  $("review-head").textContent = `LEVEL ${review.asked}: NO REVIEW`;
  $("review-clips").replaceChildren(el("li", "", `The level's clips come from the scoreboard, and ${why}.`));
  review.key = "";
}

/** The level's clips, the one shown marked, each with what differs. */
function drawReviewClips() {
  if (review.asked === null) return;
  if (review.level === null) {
    $("review-clips").replaceChildren(el("li", "", review.why ?? `The scoreboard has no level ${review.asked}.`));
    return;
  }
  const clips = clipsOfLevel(review.lines, review.level);
  if (!clips.length) {
    $("review-clips").replaceChildren(el("li", "", `The scoreboard has no clip of level ${review.level}.`));
    return;
  }
  $("review-clips").replaceChildren(...clips.map((c) => {
    const li = el("li", clip?.work === c.clip ? "at" : "");
    const shown = clip?.work === c.clip && sprites.id === c.clip;
    const b = el("button", "btn s link", clipWords(c, shown ? sprites.runs : null, shown ? clip.frames : 0));
    b.type = "button";
    b.title = "Opens this clip on the screens, the original beside the model, at its first frame";
    b.addEventListener("click", (e) => { e.currentTarget.blur(); void openReviewClip(c); });
    li.append(b);
    return li;
  }));
}

/** One of the level's clips on the screens, side by side, standing at its
 *  first frame with its strip under it. */
async function openReviewClip(c) {
  if (recording || sending) { note("Send the recording first: RECORD (or R)."); return; }
  show.by = "person";
  setView("side");
  try {
    await openWorkClip(c.clip, 0, 0, `LEVEL ${review.level}: ${c.name.toUpperCase()}, ${String(c.clip).toUpperCase()}`);
    if (clip?.work === c.clip) { clip.held = true; clip.loop = null; playClip(false); seekClip(0); }
    drawReviewClips();
  } catch (e) { fault(`Couldn't open the clip ${c.clip}: ${e.message ?? e}`, 8000); }
}

/** Back to playing the game live, where it was. */
function backToLive() {
  lastPlay = performance.now();
  if (mode === "live") return;
  mode = "live";
  clip = null;
  spriteRunsFor();
  // Live play is main's model.
  toMainModel();
  $("clipbar").hidden = true;
  showBlock($("clip-block"), null);
  $("record").disabled = false;
  model.say = "THE MODEL IS STARTING";
  void loadModel("Playing the game live. The model follows your presses.");
  report();
}

// Following the work ---------------------------------------------------
//
// While a refine runs (gp model refine writes screen-work.json; api/screen
// gives it as `work`), the screens show the clip it works on, the original
// beside the model, looping the frames of the window it fits. The person
// comes first: a recording is never cut off, a game button while it
// follows goes back to playing, and it follows again only after
// QUIET_MS with no press. A clip the person opened stays until they go
// back to playing; one the agent asked for with screen_show holds for
// AGENT_HOLD_MS. FOLLOW THE WORK turns it off and on.

const QUIET_MS = 20000;
const AGENT_HOLD_MS = 60000;
let lastPlay = -QUIET_MS; // the person's last game button
let agentHeldUntil = 0;
const follow = { on: true, work: null, opening: false };
try { follow.on = localStorage.getItem("gp-screen-follow") !== "off"; } catch (e) { /* on */ }

/** The window's frames from the clip's start: [lo, hi]. */
function workRange(w) {
  const last = Math.max(0, (w.frames ?? 1) - 1);
  const at = (x, d) => (typeof x === "number" ? Math.max(0, Math.min(last, x - (w.start ?? 0))) : d);
  const lo = at(w.from, 0);
  return [lo, Math.max(lo, at(w.to, last))];
}

/** Why the screen isn't following the work now, or null when it may. */
function holdBy() {
  if (!follow.on) return "off";
  if (recording || sending || video) return "recording";
  if (mode === "live" && performance.now() - lastPlay < QUIET_MS) return "playing";
  if (mode === "clip" && clip?.work && show.by === "person") return "looking";
  if (mode === "clip" && clip && !clip.work) {
    if (show.by === "person") return "your clip";
    if (performance.now() < agentHeldUntil) return "agent's clip";
  }
  return null;
}

/** The work from api/screen: open its clip, or move to its new window. */
async function followWork(w) {
  follow.work = w && w.live ? w : null;
  drawFollow();
  drawNowWork();
  const wk = follow.work;
  if (!wk || !wk.clip || follow.opening || holdBy()) return;
  const [lo, hi] = workRange(wk);
  if (mode === "clip" && clip?.work === wk.clip) {
    if (!clip.loop || clip.loop[0] !== lo || clip.loop[1] !== hi) {
      clip.loop = [lo, hi];
      seekClip(lo, true);
      playClip(true);
    }
    return;
  }
  follow.opening = true;
  try {
    show.by = "work";
    await openWorkClip(wk.clip, lo, hi);
    drawClips();
    report();
  } catch (e) {
    fault(`Couldn't show the clip your agent refines (${wk.clip}): ${e.message ?? e}`, 8000);
    if (mode === "clip" && !clip) backToLive();
  } finally {
    follow.opening = false;
  }
}

/** The line over the screens: which of the two the screen is doing, the
 * work or the person, and how it changes. */
function drawFollow() {
  const b = $("follow");
  const wk = follow.work;
  const held = holdBy();
  let text, cls;
  if (mode === "clip" && clip?.work) {
    const [lo, hi] = clip.loop ?? [0, clip.frames - 1];
    cls = "following";
    text = `FOLLOWING YOUR AGENT: ${clip.work}, frames ${lo} to ${hi}${wk?.says ? `. ${wk.says}` : wk ? "" : ". The refine has ended"}.${held === "looking" ? " Held where you stepped it." : ""} A game button goes back to playing.`;
  } else if (held === "recording") {
    cls = "you"; text = "RECORDING: the screen stays with you until you send it.";
  } else if (held === "playing") {
    const s = Math.ceil((QUIET_MS - (performance.now() - lastPlay)) / 1000);
    cls = "you"; text = wk ? `YOU ARE PLAYING. Your agent refines ${wk.clip}: the screen follows it after ${s} s with no press.` : "YOU ARE PLAYING.";
  } else if (held === "your clip" || held === "agent's clip") {
    cls = "you"; text = `SHOWING ${held === "your clip" ? "YOUR CHOICE" : "WHAT YOUR AGENT ASKED"}${wk ? `. Your agent refines ${wk.clip}: BACK TO PLAYING, then ${QUIET_MS / 1000} s with no press, follows it` : ""}.`;
  } else if (held === "off") {
    cls = "off"; text = wk ? `FOLLOW IS OFF. Your agent refines ${wk.clip}.` : "FOLLOW IS OFF.";
  } else {
    cls = "idle"; text = wk ? `Opening ${wk.clip}, the clip your agent refines.` : "NO REFINE RUNNING: the screen is yours. It follows your agent's next refine when you aren't playing.";
  }
  if (b.textContent !== text) b.textContent = text;
  b.className = cls;
  const t = $("follow-on");
  t.textContent = follow.on ? "FOLLOW THE WORK: ON" : "FOLLOW THE WORK: OFF";
  t.classList.toggle("on", follow.on);
}

function setFollow(on) {
  follow.on = on;
  try { localStorage.setItem("gp-screen-follow", on ? "on" : "off"); } catch (e) { /* not kept */ }
  if (!on && mode === "clip" && clip?.work) backToLive();
  drawFollow();
}

/** A game button while the screen follows the work: back to playing. */
function personPressed() {
  lastPlay = performance.now();
  if (mode === "clip" && clip?.work) { show.by = "person"; backToLive(); drawClips(); }
}

// Recording ------------------------------------------------------------

let warming = null;
// The last recording saved ({mechanic, n}): said beside RECORD and marked in
// the clips list until the next recording starts.
let saved = null;
function startRecording() {
  if (mode !== "live" || sending) return;
  if (alone) { sayBesideRecord(`${NO_ORIGINAL}, so there is no clip of one to record. RECORD VIDEO records your play.`); return; }
  if (show.view === "solo") { sayBesideRecord(RECORD_IN_SOLO); return; }
  recording = { start: player.frame(0) };
  saved = null;
  drawClips();
  clipFor = session?.mechanic ?? null;
  markTarget();
  $("record").classList.add("on", "danger");
  $("record").classList.remove("primary");
  $("record").textContent = "STOP AND SEND";
  $("record-seal").hidden = false;
  // The play so far goes up as the recording starts, so sending later
  // waits on no replay (app.js's warmPath).
  warming = sendPath(player.inputLog(0), recording.start).catch(() => undefined);
  note(`Recording into ${clipFor ?? "the open row"}. Press RECORD again (or R) to send it to your agent.`, 3000);
}

/** Ends the recording; with `send`, hands the clip to the open mechanic
 * as CLIPS's hand-off does: the play as a path, the clip on it (POST
 * api/clips), then a turn in the talk naming it (POST api/talk). With
 * `seal`, it is a held-out run instead (docs/sealed.md): only the play up
 * to its start goes to the shared paths, the run itself to the sealed
 * store, no row and no agent hears of it, and the scoreboard scores it. */
async function stopRecording(send = true, seal = false) {
  const r = recording;
  recording = null;
  $("record").classList.remove("on", "danger");
  $("record").classList.add("primary");
  $("record").textContent = "RECORD";
  $("record-seal").hidden = true;
  if (!r || !send) { markTarget(); return; }
  const log = player.inputLog(0);
  r.end = player.frame(0);
  const frames = r.end - r.start;
  if (frames < 10) { note("Too short to keep: under 10 frames."); return; }
  if (seal) { await sealRecording(r, log); return; }
  sending = true;
  $("record").disabled = true;
  const mechanic = clipFor ?? session?.mechanic ?? null;
  try {
    const { head, frames: all } = splitLog(log);
    if (warming) { line("Sending your play."); await warming; warming = null; }
    line(`Sending your play (${Math.max(1, Math.round(log.length / 1024))} KB).`);
    const path = await sendPath(log);
    line("Saving the clip.");
    const inputs = head + all.slice(r.start).join("\n") + "\n";
    // The draws the original made over the clip, when they were recorded
    // from before it started: kept with it, so it replays the same.
    const kept = drawsOver(r);
    const { n, again } = await api("api/clips", { path, start: r.start, inputs, note: "", mechanic, draws: kept });
    await api("api/talk", { text: `Here is clip ${n}.`, clips: [n], mechanic });
    saved = { mechanic, n };
    note(again
      ? `Already saved: this is clip ${n} of ${mechanic}, under ${String(mechanic).toUpperCase()} in CLIPS below.`
      : `Saved as clip ${n} of ${mechanic}: it is under ${String(mechanic).toUpperCase()} in CLIPS below, and your agent has it.`, 15000);
    await refreshLists(true);
  } catch (e) {
    fault(`The clip didn't reach your agent: ${e.message ?? e}`, 10000);
  } finally {
    sending = false;
    clipFor = null;
    markTarget();
    $("record").disabled = mode !== "live";
  }
}

/** The draws the original made over a recording, when they were recorded
 * from before it started, as a clip keeps them. */
function drawsOver(r) {
  if (draws.from === null || draws.from > r.start) return undefined;
  return "gp-draws 0\n" + softLines(draws.sites) + draws.log.filter(([f]) => f > r.start && f <= r.end).map(([f, site, v]) => `${f} ${site} ${v}\n`).join("");
}

/** STOP AND SEAL: the recording kept as a held-out run. The person names
 * the part it plays (level 1, say), which the scoreboard shows it as. */
async function sealRecording(r, log) {
  const name = (window.prompt("A held-out run no worker sees. Which part does it play (for example: level 1)?", "") ?? "").trim();
  sending = true;
  $("record").disabled = true;
  try {
    const { head, frames: all } = splitLog(log);
    if (warming) { line("Sealing your run."); await warming; warming = null; }
    line("Sealing your run.");
    const path = await sendPath(head + all.slice(0, r.start).map((l) => l + "\n").join(""));
    const inputs = head + all.slice(r.start).join("\n") + "\n";
    const { n, again } = await api("api/clips", { path, start: r.start, inputs, note: name, sealed: true, draws: drawsOver(r) });
    note(again
      ? `Sealed already as held-out run ${n}: no worker sees it.`
      : `Sealed as held-out run ${n}${name ? ` (${name})` : ""}: no worker sees it, and the scoreboard scores it on the model within a few minutes.`, 15000);
  } catch (e) {
    fault(`The run wasn't sealed: ${e.message ?? e}`, 10000);
  } finally {
    sending = false;
    clipFor = null;
    markTarget();
    $("record").disabled = mode !== "live";
  }
}

// A video of the play (RECORD VIDEO, V) and full screen (F) --------------
//
// GitHub issue 257 (video-record.js): what the person sees and hears as
// they play, in any view, recorded to $GP_HOME/videos/GAME/ through gp
// serve, a piece a second. Beside the original RECORD runs with it and its
// clip is sent as RECORD sends one; in MODEL ONLY, where the original
// stands still and a theme's scenes play, the model's frames from its
// start go beside the video as NAME.frames.

let video = null; // the recording (startVideo's), with name, type, about
let videoSaying = 0; // when the button last said the time

/** Words beside RECORD, in the header where the person pressed, for a while. */
let saysUntil = 0;
function sayBesideRecord(text, ms = 10000) {
  saysUntil = performance.now() + ms;
  $("rec-to").textContent = text;
  $("rec-to").classList.add("says");
  $("rec-to").title = text;
  note(text, ms);
  setTimeout(() => { if (performance.now() >= saysUntil) { $("rec-to").classList.remove("says"); markTarget(); } }, ms + 50);
}

/** The model's frames from its start, as its frame played them. */
function modelPlayed() {
  return askModel({ gp: "played" });
}

/** The screens the person sees now, left to right. */
function videoScreens() {
  return show.view === "side" ? [$("a"), $("b")] : [$("a")];
}

function videoButton() {
  const b = $("record-video");
  b.classList.toggle("on", !!video);
  b.textContent = video ? `STOP VIDEO ${clock(video.seconds())}` : "RECORD VIDEO";
}

/** RECORD VIDEO: starts a video of the play; beside the original RECORD too. */
function startVideoRecording() {
  if (video) return;
  if (mode !== "live") { note("RECORD VIDEO records your play: BACK TO PLAYING first."); return; }
  if (sending) { note("Your clip is still being sent: RECORD VIDEO in a moment."); return; }
  if (typeof MediaRecorder === "undefined" || typeof HTMLCanvasElement.prototype.captureStream !== "function") {
    fault("This browser can't record a video of the page (no MediaRecorder): Chrome, Edge or Firefox can.");
    return;
  }
  const type = videoType((t) => MediaRecorder.isTypeSupported(t));
  const name = videoName(new Date(), show.pictures);
  // The press is a gesture: the sound's context is made or resumed by it.
  const audio = audioKeep.context(true);
  const sender = pieceSender(async (at, bytes) => {
    const r = await fetch(`api/video/piece?name=${name}&at=${at}&type=${encodeURIComponent(type)}`, { method: "POST", headers: { "Content-Type": "application/octet-stream" }, body: bytes });
    if (!r.ok) throw new Error((await r.json().catch(() => null))?.error ?? `${r.status}`);
  });
  try {
    video = startVideo({ screens: videoScreens, audio, bus: audioKeep.out(audio), doc: document, Recorder: MediaRecorder, type, sender });
  } catch (e) {
    fault(`The video couldn't start: ${e.message ?? e}`);
    return;
  }
  video.name = name;
  video.about = { view: show.view, pictures: show.pictures, sound: soundOn() ? "on" : "off", model_frame: model.at, started: new Date().toISOString(), size: [video.width, video.height] };
  // Beside the original the presses are a clip, as RECORD makes one.
  video.clip = show.view !== "solo" && !recording;
  if (video.clip) startRecording();
  videoButton();
  // The themed model alone is played full screen: one press, the press a
  // gesture full screen needs. F or Esc leaves it; the video goes on.
  if (show.view === "solo" && !document.fullscreenElement) toggleFullScreen();
  const where = show.view === "solo"
    ? "your presses go beside it"
    : `your presses go to ${clipFor ?? "the open row"} as a clip`;
  note(`Recording a video of your play${soundOn() ? ", with its sound" : " (the sound is off: SETTINGS turns it on)"}: ${where}. RECORD VIDEO again (or V) stops it. F: full screen.`, 8000);
}

/** Ends the video and keeps it: the file under the home, the presses with it. */
async function stopVideo(why = "") {
  const v = video;
  if (!v) return;
  video = null;
  videoButton();
  $("record-video").disabled = true;
  line("Saving your video.");
  try {
    const end = await v.stop();
    const frames = v.about.view === "solo" ? await modelPlayed() : null;
    if (frames) Object.assign(v.about, { frames_from: frames.from, kept_high_scores: frames.kept });
    if (v.clip && recording) {
      await stopRecording(true);
      if (saved) v.about.clip = saved;
    }
    if (end.error) throw new Error(end.error);
    const r = await api("api/video/done", { name: v.name, type: v.type, frames: frames?.text, about: { ...v.about, seconds: end.seconds, frames_drawn: v.frames } });
    const mb = (r.bytes / 1e6).toFixed(1);
    const presses = frames?.text ? ` Your presses are beside it (${v.name}.frames).` : v.about.clip ? ` Your presses are clip ${v.about.clip.n} of ${v.about.clip.mechanic}.` : "";
    sayBesideRecord(`VIDEO SAVED: ${v.name}.${videoEnding(v.type)}`, 20000);
    note(`${why ? `${why} ` : ""}Your video is saved: ${r.path} (${clock(r.seconds ?? end.seconds)}, ${mb} MB).${presses}`, 20000);
  } catch (e) {
    fault(`Your video wasn't saved whole: ${e.message ?? e}`, 15000);
  } finally {
    $("record-video").disabled = false;
  }
}

// Point and tell (T, POINT AND TELL) -------------------------------------
//
// GitHub issue 211 (point-tell.js, ported from the editor's point.ts): the
// game holds, the person clicks a spot or drags a box on a screen, the
// model's frame says what is under it (preview.js's `under`: each body's
// kind and picture, a theme's art file), and REPORT IT posts the words
// with it to api/report: a report in the games checkout naming the asset,
// and a quest-log row for it that links to the frame (a clip of the play
// up to it, the clip shown, or the model's presses from its start).

let pointing = null; // {frame, view, pictures, clip, box, canvas, under, things, drag, choice, sending}

function startPointing() {
  if (pointing || POSE_PAGE || PENDING_PAGE || !player) return;
  if (mode === "clip") playClip(false);
  controls?.clearKeys();
  pointing = {
    frame: mode === "live" ? player.frame(0) : clip?.f ?? 0,
    view: show.view,
    pictures: show.pictures,
    clip: mode === "clip" && clip ? { mechanic: clip.mechanic ?? null, n: clip.n ?? null, work: clip.work ?? null, f: clip.f } : null,
    box: null, canvas: null, under: null, things: [], drag: null, choice: null, sending: false,
  };
  document.body.classList.add("pointing");
  $("point").classList.add("on");
  $("point-tell").hidden = false;
  $("point-says").textContent = "Paused. Click a spot or drag a box on a screen around what is wrong.";
  drawPointChoices();
  pointSendable();
}

function stopPointing() {
  pointing = null;
  document.body.classList.remove("pointing");
  $("point").classList.remove("on");
  $("point-tell").hidden = true;
  $("point-text").value = "";
  $("point-text").blur();
}

function drawPointChoices() {
  const g = $("point-choices");
  g.replaceChildren();
  for (const c of CHOICES) {
    const b = el("button", `btn s${pointing?.choice === c.key ? " on" : ""}`, c.words.toUpperCase());
    b.type = "button";
    b.setAttribute("aria-pressed", String(pointing?.choice === c.key));
    b.addEventListener("click", (e) => {
      e.currentTarget.blur();
      if (!pointing) return;
      pointing.choice = pointing.choice === c.key ? null : c.key;
      drawPointChoices();
      pointSendable();
    });
    g.append(b);
  }
}

function pointSendable() {
  const p = pointing;
  $("point-send").disabled = !p || !p.box || p.sending || (!p.choice && !$("point-text").value.trim());
  $("point-ask").disabled = !p || !p.box || p.sending;
}

/** The canvas pixels to a game pixel on a screen: more for a theme drawn
 * large in MODEL ONLY. */
function unitOf(c) {
  return show.view === "solo" ? Math.max(1, c.width / W) : 1;
}

/** The box on the screen the person pointed at, as the model's frame
 * takes it: fractions of its canvas. */
function pointFraction(p) {
  const c = $(p.canvas);
  return modelFraction(p.box, c.width, c.height, show.view === "solo" ? null : model.visible);
}

/** The person boxed something: the model's frame says what is under it. */
async function pointed() {
  const p = pointing;
  if (!p?.box) return;
  p.side = sideOf(show.view, p.canvas);
  const asked = (p.asked = (p.asked ?? 0) + 1);
  $("point-says").textContent = "Looking at what is there...";
  const u = model.on ? await askModel({ gp: "under", box: pointFraction(p) }) : null;
  if (pointing !== p || p.asked !== asked) return;
  p.under = u;
  p.things = underThings(u);
  p.modelFrame = typeof u?.at === "number" ? u.at : model.at;
  const where = p.side === "original" ? " (in the model at the same place)" : "";
  $("point-says").textContent = u
    ? `You pointed at ${underWords(p.things)}${where}${p.things.length > 1 ? `, over ${p.things.slice(1, 4).map((t) => t.kind ?? t.art ?? t.picture).join(", ")}` : ""}. Say what is wrong, then REPORT IT.`
    : "The model didn't say what is there (it isn't playing). Say what is wrong, then REPORT IT: the frame and the box are kept.";
  pointSendable();
  $("point-text").focus();
}

function wirePointing() {
  $("point").addEventListener("click", (e) => { e.currentTarget.blur(); if (pointing) stopPointing(); else startPointing(); });
  $("point-cancel").addEventListener("click", (e) => { e.currentTarget.blur(); stopPointing(); });
  $("point-send").addEventListener("click", (e) => { e.currentTarget.blur(); void sendReport(); });
  $("point-ask").addEventListener("click", (e) => { e.currentTarget.blur(); void sendAsk(); });
  $("point-text").addEventListener("input", pointSendable);
  for (const id of ["a", "b"]) {
    const c = $(id);
    const at = (e) => screenPoint(e.clientX, e.clientY, c.getBoundingClientRect(), c.width, c.height);
    c.addEventListener("pointerdown", (e) => {
      if (!pointing) return;
      e.preventDefault();
      pointing.drag = { canvas: id, from: at(e) };
      pointing.canvas = id;
      pointing.box = boxFrom(pointing.drag.from, pointing.drag.from, c.width, c.height, unitOf(c));
      c.setPointerCapture?.(e.pointerId);
    });
    c.addEventListener("pointermove", (e) => {
      const d = pointing?.drag;
      if (d?.canvas !== id) return;
      pointing.box = boxFrom(d.from, at(e), c.width, c.height, unitOf(c));
    });
    c.addEventListener("pointerup", (e) => {
      const d = pointing?.drag;
      if (d?.canvas !== id) return;
      pointing.drag = null;
      pointing.box = boxFrom(d.from, at(e), c.width, c.height, unitOf(c));
      void pointed();
    });
  }
}

/** The box the person drew, over the screen it is on. */
function drawPointBox() {
  const p = pointing;
  if (!p?.box || !p.canvas) return;
  const c = $(p.canvas);
  if (p.canvas === "b" && show.view !== "side") return;
  const g = c.getContext("2d");
  const u = unitOf(c);
  g.save();
  g.lineWidth = Math.max(1, Math.round(u));
  g.strokeStyle = colour("--gold");
  g.strokeRect(p.box.x + 0.5, p.box.y + 0.5, p.box.w - 1, p.box.h - 1);
  g.restore();
}

/** REPORT IT: the words, the box and what is under it to api/report, with
 * the frame's way back. */
async function sendReport() {
  const p = pointing;
  if (!p?.box || p.sending) return;
  p.sending = true;
  pointSendable();
  line("Keeping your report.");
  try {
    const [fx, fy, fw, fh] = pointFraction(p);
    const box = { x: Math.round(fx * W), y: Math.round(fy * H), w: Math.max(1, Math.round(fw * W)), h: Math.max(1, Math.round(fh * H)) };
    let link = {};
    if (p.clip) link = { clip: p.clip };
    else if (mode === "live" && show.view === "solo") {
      const played = model.on ? await askModel({ gp: "played" }) : null;
      if (played?.text) link = { model_frames: played.text };
    } else if (mode === "live") {
      // The play up to the frame pointed at, as a clip of the report's row.
      const log = player.inputLog(0);
      const { head, frames: all } = splitLog(log);
      const start = clipStart(p.frame);
      const path = await sendPath(log);
      const inputs = head + all.slice(start, p.frame).join("\n") + "\n";
      if (p.frame > start) link = { path, start, inputs, draws: drawsOver({ start, end: p.frame }) };
    }
    const body = reportBody({ words: $("point-text").value, choice: p.choice, box, under: p.things, view: p.view, side: p.side ?? sideOf(p.view, p.canvas), pictures: p.pictures, frame: p.frame, modelFrame: p.modelFrame ?? model.at, link });
    const r = await api("api/report", body);
    stopPointing();
    note(`Reported: ${r.report} names ${underWords(body.under)}, and the quest log has ${r.row} for it${r.link?.clip ? `, with clip ${r.link.clip} up to this frame` : ""}.`, 15000);
    await refreshLists(true);
  } catch (e) {
    if (pointing === p) { p.sending = false; pointSendable(); }
    fault(`Your report wasn't kept: ${e.message ?? e}`, 10000);
  }
}

/** WHAT IS THIS?: the person's question about the box, as the editor
 * asks it, to the open row's talk through gp serve (askInput). */
async function sendAsk() {
  const p = pointing;
  const game = session?.game ?? URL_GAME;
  if (!p?.box || p.sending || !game) return;
  p.sending = true;
  pointSendable();
  try {
    const [fx, fy, fw, fh] = pointFraction(p);
    const box = { x: Math.round(fx * W), y: Math.round(fy * H), w: Math.max(1, Math.round(fw * W)), h: Math.max(1, Math.round(fh * H)) };
    const body = askInput({ recording: p.clip?.work ?? null, frame: p.frame, box, side: p.side ?? sideOf(p.view, p.canvas), things: p.things, modelFrame: p.modelFrame ?? model.at });
    const r = await api(`/api/capture/${encodeURIComponent(game)}/input`, body);
    stopPointing();
    note(`Asked your agent what ${underWords(body.data.point.things)} is, in ${r.mechanic}'s talk${r.explain ? `; it answers with ${r.explain}` : ""}.`, 15000);
    await refreshLists(true);
  } catch (e) {
    if (pointing === p) { p.sending = false; pointSendable(); }
    fault(`Your question wasn't sent: ${e.message ?? e}`, 10000);
  }
}

/** F: the screens fill the screen, or the page comes back. */
function toggleFullScreen() {
  const el = $("screens");
  if (document.fullscreenElement) { void document.exitFullscreen?.(); return; }
  if (typeof el.requestFullscreen !== "function") { note("This browser has no full screen for a page."); return; }
  Promise.resolve(el.requestFullscreen({ navigationUI: "hide" })).catch((e) => note(`Full screen was refused: ${e?.message ?? e}`));
}

// The quest log and the clips --------------------------------------------

// What the queue's statuses show as (app.js's LABELS).
const LABELS = { done: "DONE", "asking you": "YOUR MOVE", "agent working": "WORKING ON IT", "in line": "IN LINE", next: "NEXT" };
let rows = []; // the quest log, as api/session gives it
let rowsRead = false; // rows came from the server once
let clipsBy = []; // [{mechanic, clips: [{n, frames, by, note}]}]

const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};

/** The row a recording goes to, outlined, and said beside RECORD. */
function markTarget() {
  const to = recording || sending ? clipFor : session?.mechanic ?? null;
  for (const li of $("queue").querySelectorAll("li[data-mechanic]")) {
    const on = li.dataset.mechanic === to;
    li.classList.toggle("target", on);
    li.classList.toggle("recording", on && (!!recording || sending));
    const here = li.querySelector(".qhere");
    if (here) here.hidden = on;
    li.querySelector(".qto").textContent = on ?(recording ? "RECORDING INTO THIS ROW" : sending ? "SENDING TO THIS ROW" : "RECORD GOES HERE") : "";
  }
  if (performance.now() < saysUntil) return;
  const done = !recording && !sending && saved;
  $("rec-to").textContent = done
    ? `SAVED: CLIP ${saved.n} OF ${String(saved.mechanic).toUpperCase()}`
    : to ? `${recording ? "INTO" : "TO"}: ${to.toUpperCase()}` : "";
  $("rec-to").title = done
    ? `Your last recording is clip ${saved.n} of ${saved.mechanic}, in CLIPS below; the next recording goes to ${to ?? "the open row"}`
    : "The quest-log row a recording goes to: RECORD INTO THIS ROW on another row changes it";
  $("rec-to").classList.toggle("on", !!recording);
  $("rec-to").classList.toggle("saved", !!done);
}

/** Talk turns of a row (from api/screen/clips), oldest first. */
function talkOf(m) {
  return clipsBy.find((g) => g.mechanic === m)?.talk ?? [];
}

/** The person's words with what they were watching when they wrote them:
 * the clip on the screens and its frame, so "wrong here" says where. */
function withSeen(text) {
  if (mode !== "clip" || !clip) return text;
  const what = clip.work ? `corpus clip ${clip.work}` : `clip ${clip.n}${clip.mechanic ? ` of ${clip.mechanic}` : ""}`;
  return `${text} (written while watching ${what}, frame ${clip.f}${model.ask ? ", the card's change" : ""})`;
}

/** A COMMENT button that opens a line under `host`; what is typed goes to
 * the row's talk as the person's turn (POST api/talk), naming `clips`. */
function commentBox(host, mechanic, clips, label, word = "COMMENT") {
  const b = el("button", "btn s quiet comment-open", word);
  b.type = "button";
  b.title = label;
  b.addEventListener("click", (e) => {
    e.stopPropagation();
    e.currentTarget.blur();
    if (host.querySelector("form.comment")) return;
    const f = el("form", "comment");
    f.autocomplete = "off";
    const t = el("input", "field comment-text");
    t.placeholder = label;
    const go = el("button", "btn s", "SEND");
    go.type = "submit";
    go.title = `Sends these words to your agent in ${mechanic}'s talk${clips.length ? `, naming clip ${clips[0]}` : ""}`;
    f.append(t, go);
    for (const x of [f, t, go]) x.addEventListener("click", (ev) => ev.stopPropagation());
    t.addEventListener("keydown", (ev) => { ev.stopPropagation(); if (ev.code === "Escape") f.remove(); });
    f.addEventListener("submit", async (ev) => {
      ev.preventDefault();
      const text = t.value.trim();
      if (!text) return;
      go.disabled = true;
      try {
        await talk({ text: withSeen(text), clips, mechanic });
        f.remove();
        note(clips.length ? `Your comment on clip ${clips[0]} of ${mechanic} went to your agent.` : `Your comment on ${mechanic} went to your agent.`, 5000);
        await refreshLists(true);
      } catch (err) {
        go.disabled = false;
        fault(`Your comment didn't save: ${unsaved(err)}`, 8000);
      }
    });
    host.append(f);
    t.focus();
  });
  return b;
}

/** The last few turns of a row's talk, or those naming clip `n`. */
function talkLines(turns, n) {
  const box = el("div", "talk");
  const shown = turns.filter((t) => n === undefined || (t.clips ?? []).includes(n)).slice(-3);
  for (const t of shown) {
    const who = t.by === "player" ? "YOU" : "AGENT";
    box.append(el("div", `talk-line talk-${t.by === "player" ? "you" : "agent"}`, `${who}: ${t.text ?? ""}`));
  }
  return box;
}

/** A press held in the quest log or the clips: the lists aren't drawn
 * again until it is let go, since a row rebuilt between the press and the
 * release takes no click (the refresh every 3 s rebuilds them whenever a
 * status line changes). */
let pressing = false;
function holdWhilePressed(box) {
  box.addEventListener("pointerdown", () => { pressing = true; });
}
for (const ev of ["pointerup", "pointercancel"]) {
  addEventListener(ev, () => {
    if (!pressing) return;
    // After the click the release makes, which is dispatched next.
    setTimeout(() => { pressing = false; drawQueue(); drawClips(); }, 0);
  });
}

// The quest log's groups, in the order they show: what waits for the person
// first. A row's group is said in words in its heading and on its badge.
// IN LINE (parked behind a card or another row) and DONE stay folded until
// opened.
const GROUPS = [
  ["you", "NEEDS YOU"],
  ["working", "AGENT WORKING"],
  ["next", "UP NEXT"],
  ["inline", "IN LINE"],
  ["done", "DONE"],
];
const FOLDED = { inline: "Rows parked behind a card or another row", done: "Finished rows, archived here" };
// Whether a row is being worked: marked agent working, or a live worker of
// the runner's is on it while its status stays next (the runner's worker
// leaves the row's status as it was).
function worked(r) {
  return r.status === "agent working" || (r.status !== "done" && r.status !== "asking you" && !!workerOn(r));
}
// A row's group and badge come from its status and the runner's live
// workers; the triage's mark (NEEDS YOU, THE TOOLS TRY) only counts on a
// row that isn't done or worked.
function groupOf(r) {
  if (r.status === "done") return "done";
  if (r.status === "asking you" || (r.triage?.by === "you" && !worked(r))) return "you";
  if (worked(r)) return "working";
  if (r.status === "in line") return "inline";
  return "next";
}
function badgeOf(r) {
  if (worked(r)) return LABELS["agent working"];
  if (r.status !== "done") {
    if (r.triage?.by === "you") return "NEEDS YOU";
    if (r.triage?.by === "tools") return "THE TOOLS TRY";
  }
  return LABELS[r.status] ?? String(r.status ?? "").toUpperCase();
}

// The words in a note that are for the tools, not the person: RAM tests,
// addresses ($00A3, 0x1F2), hashes and commits. A sentence holding one is
// folded under DETAILS.
const TECH = /\bRAM\b|\$[0-9a-f]{2,}\b|\b0x[0-9a-f]+\b|\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7,64}\b|\bsha\d*\b|\bblake3\b/i;
function splitNote(text) {
  const plain = [], tech = [];
  for (const s of String(text ?? "").split(/(?<=[.;])\s+/)) {
    if (!s.trim()) continue;
    (TECH.test(s) ? tech : plain).push(s);
  }
  return { plain: plain.join(" "), tech: tech.join(" ") };
}

/** One note of a row, with who wrote it, its tools' words folded. */
function noteLine(who, text, cls) {
  const box = el("div", `qnote ${cls ?? ""}`);
  const { plain, tech } = splitNote(text);
  box.append(el("span", "qwho", `${who}: `), plain || (tech ? "(details only)" : ""));
  if (tech) {
    const d = el("details", "qtech");
    d.append(el("summary", "", "DETAILS"), el("span", "", tech));
    d.addEventListener("click", (e) => e.stopPropagation());
    box.append(d);
  }
  return box;
}

function drawQueue() {
  const q = $("queue");
  if (pressing) return;
  const cardClips = asksNow.filter((a) => a.clip && !a.ran && ofPage(a)).map((a) => [askRow(a), a.clip]);
  const shown = rows.filter((r) => r.mechanic && !String(r.mechanic).startsWith("sealed"));
  const live = shown.map((r) => workerOn(r)?.worker ?? null);
  const key = JSON.stringify([session?.mechanic, rows, live, clipsBy.map((g) => [g.mechanic, (g.talk ?? []).length]), cardClips]);
  drawAgentsHead();
  if (q.dataset.key === key) { markTarget(); return; }
  // Held still while the person reads or types in it.
  if (agentsHeld()) { $("agents-held").hidden = false; return; }
  $("agents-held").hidden = true;
  // Cards opened stay open when the log is drawn again.
  const opened = new Set([...q.querySelectorAll("li.expanded[data-mechanic]")].map((li) => li.dataset.mechanic));
  q.dataset.key = key;
  q.textContent = "";
  for (const g of Object.keys(FOLDED)) {
    try { q.classList.toggle(`${g}-open`, localStorage.getItem(`gp-${g}-open`) === "1"); } catch (e) { /* no storage */ }
  }
  for (const [g, title] of GROUPS) {
    const of = shown.filter((r) => groupOf(r) === g);
    if (!of.length) continue;
    const head = el("li", `qgroup qgroup-${g}${FOLDED[g] ? " qgroup-folded" : ""}`, `${title} (${of.length})`);
    if (FOLDED[g]) {
      head.title = FOLDED[g];
      head.addEventListener("click", () => {
        q.classList.toggle(`${g}-open`);
        try { localStorage.setItem(`gp-${g}-open`, q.classList.contains(`${g}-open`) ? "1" : ""); } catch (e) { /* no storage */ }
      });
    }
    q.append(head);
    for (const r of of) q.append(queueRow(r, g, opened.has(r.mechanic)));
  }
  if (!q.children.length) q.append(el("li", "row", "No rows yet: tell your agent what to put in the quest log."));
  markTarget();
}

/** A card's short title: a row's name in words, its trailing hash left
 * off (trouble-...-9e73e7). */
function cardTitle(name) {
  return String(name ?? "").replace(/-[0-9a-f]{6,}$/, "").replace(/[-_]+/g, " ");
}

/** A card's one line of what: the first sentence of its words, the loop's
 * "Proposed by the loop:" left off. */
function cardLine(text) {
  return oneSentence(String(text ?? "").replace(/^\s*Proposed by the loop:\s*/i, ""), 120);
}

/** A row's one line for a person: its `plain` sentence (gp mechanic queue
 * or propose --plain), else one made from the person's words or the note,
 * the loop's "Proposed by the loop:" and "(from ...)" and every sentence
 * for the tools (addresses, hashes, RAM tests) left off. The note itself
 * stays in the opened card. */
function plainLine(r) {
  if (r.plain) return oneSentence(r.plain, 160);
  const src = String(r.asked || r.note || r.target_says || "")
    .replace(/^\s*Proposed by the loop:\s*/i, "")
    .replace(/\s*\(from [^()]*\)\.?\s*$/, "");
  return cardLine(splitNote(src).plain);
}

/** A quest-log row as a small card: its badge, a short title, who is on it
 * and one line of what; a click shows the rest (its notes, target, talk,
 * RECORD INTO THIS ROW and COMMENT). Only RECORD INTO THIS ROW moves where
 * the next recording goes. LOOK AT IT and CONFIRM stay on the card. */
function queueRow(r, g, open) {
  const li = el("li", `row qcard qrow-${g}`);
  li.dataset.mechanic = r.mechanic;
  const status = g === "working" ? "agent working" : String(r.status ?? "");
  const head = el("div", "qhead");
  const name = el("span", "qname", cardTitle(r.mechanic));
  name.title = r.mechanic;
  head.append(el("span", `tag st st-${status.replace(/ /g, "-")}`, badgeOf(r)), name);
  if (g === "working") {
    li.classList.add("active");
    const who = r.worker ?? workerOn(r)?.worker;
    head.append(el("span", "qworker", who ? String(who).toUpperCase() : "AGENT"));
  }
  head.append(el("span", "qto", ""));
  li.append(head);
  const what = plainLine(r);
  if (what) li.append(el("div", "qline", what));
  // A report from play: open or closed with its row, and a link to the
  // workspace of what it names (point-tell.js).
  const rs = reportState(r);
  if (rs) {
    const rep = el("div", "qline qreport");
    rep.append(el("span", `tag ${rs === "closed" ? "ok" : "warn"}`, rs === "closed" ? "REPORT CLOSED" : "REPORT OPEN"), ` ${r.report} `);
    const ws = reportWorkspace(r);
    if (ws) {
      const a = el("a", "btn s link", "OPEN ITS WORKSPACE");
      a.href = ws;
      a.title = `The poses of ${r.look}${r.asset?.actor ? `, ${r.asset.actor}'s unfolded` : ""}: where the reported picture is made`;
      a.addEventListener("click", (e) => e.stopPropagation());
      rep.append(a);
    }
    li.append(rep);
  }
  const judge = rowToJudge(r);
  const yes = confirmButton(r);
  const land = landItButton(r);
  // COMMENT is on the card's face, as it was before the cards: the person
  // can say something about any row without opening it.
  const face = el("div", "qacts qface");
  if (judge) face.append(judgeButton(judge));
  if (yes) face.append(yes);
  if (land) face.append(land);
  face.append(commentBox(face, r.mechanic, [], `A comment on ${r.mechanic} for your agent`));
  li.append(face);
  const more = el("div", "qmore");
  more.append(el("div", "qnote qfull", r.mechanic));
  // Its target closes it when the scoreboard's measure gets there.
  if (r.target_says) more.append(noteLine("TARGET", r.target_says, "qscore"));
  else if (r.measure_needed) more.append(noteLine("NO MEASURE YET", `what would measure it: ${r.measure_needed}`, "qscore"));
  // Parked on another row: the runner moves it to next when that one lands.
  if (r.waits_on && r.status === "in line") more.append(noteLine("WAITS ON", `${r.waits_on}: the loop takes it up when that lands or is done`, "qscore"));
  // Iterating: nothing of it is gated until the person's MAKE ITS CARD.
  if (r.iterating) more.append(noteLine("ITERATING", `${r.iterating}: nothing lands until you press MAKE ITS CARD and then YES, LAND IT on the card${r.iterating_on?.length ? ` (its work: ${r.iterating_on.join(", ")})` : ""}`, "qscore"));
  // Who wrote it: the person's words from the page (by: person) stay theirs
  // (asked) once the agent's note takes the row over.
  if (r.asked) more.append(noteLine("YOU ASKED", r.asked));
  if (r.note) more.append(noteLine(r.by === "person" && !r.asked ? "YOU WROTE" : "AGENT WROTE", r.note));
  const turns = talkOf(r.mechanic);
  if (turns.length) more.append(talkLines(turns));
  const acts = el("div", "qacts");
  const here = el("button", "btn s quiet qhere", "RECORD INTO THIS ROW");
  here.type = "button";
  here.title = "Recordings go to this row from now on: RECORD (or R) sends what you play to it";
  here.addEventListener("click", (e) => { e.stopPropagation(); e.currentTarget.blur(); void pickRow(r.mechanic); });
  acts.append(here);
  more.append(acts);
  // The person's words on the row, open once the card is: they go to its
  // talk as the person's turn, which its worker hears.
  more.append(answerBox(r.mechanic, [], {
    kind: "row",
    placeholder: `Your words on ${cardTitle(r.mechanic)}, for its agent`,
    word: "SEND",
    sent: `Your words went to ${cardTitle(r.mechanic)}'s talk.`,
  }));
  li.append(more);
  if (r.mechanic === session?.mechanic) li.classList.add("open");
  li.classList.toggle("expanded", open);
  for (const d of li.querySelectorAll("details")) d.open = open;
  li.title = r.clip
    ? `Click: set up ${judgeWords(r).toLowerCase()} on the screens above, and show or hide the rest`
    : "Click: show or hide the rest";
  li.addEventListener("click", (e) => {
    if (e.target.closest("form, button, summary")) return;
    const to = !li.classList.contains("expanded");
    li.classList.toggle("expanded", to);
    for (const d of li.querySelectorAll("details")) d.open = to;
    // A row with a clip to judge on sets it up on the screens.
    if (r.clip && to) void judgeOn(r);
  });
  return li;
}

function drawClips() {
  const box = $("clips");
  if (pressing || agentsHeld()) return;
  const shown = clip ? `${clip.mechanic}/${clip.n}` : "";
  const key = JSON.stringify([clipsBy, shown, saved]);  // talk included
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.textContent = "";
  const fps = FPS || 60;
  for (const g of clipsBy) {
    if (!g.clips.length) continue;
    box.append(el("h3", "", g.mechanic.toUpperCase()));
    const ul = el("ul");
    for (const c of g.clips) {
      const just = saved && saved.mechanic === g.mechanic && Number(saved.n) === Number(c.n);
      const li = el("li", [`${g.mechanic}/${c.n}` === shown ? "on" : "", just ? "saved" : ""].join(" ").trim());
      if (just) li.append(el("span", "csaved", "JUST SAVED"));
      li.append(el("span", "cn", `CLIP ${c.n}`), `${((c.frames ?? 0) / fps).toFixed(1)} s `, el("span", "cby", `by ${c.by ?? "?"}${c.note ? `: ${c.note}` : ""}`));
      // A handed-off clip checked against its row's goal (its triage test,
      // GitHub issue 155): one that misses it is marked, and filed as trouble.
      if (c.goal === "missed") {
        const miss = el("span", "clip-missed", "MISSED ITS GOAL");
        miss.title = `This clip doesn't show what ${g.mechanic} is after: ${c.goal_test ?? "its goal"} never came to hold in its frames. Play it again from its start point`;
        li.append(" ", miss);
      }
      li.append(commentBox(li, g.mechanic, [c.n], `A comment on clip ${c.n} of ${g.mechanic}`));
      const said = (g.talk ?? []).filter((t) => (t.clips ?? []).includes(c.n) && !/^Here is clip \d+\.$/.test(t.text ?? ""));
      if (said.length) li.append(talkLines(said, c.n));
      li.title = "Show it on both screens: Left and Right step, Space plays, Esc goes back to playing";
      li.addEventListener("click", () => {
        show.by = "person";
        // Marked at once, and the screens it shows on brought into view.
        for (const o of box.querySelectorAll("li.on")) o.classList.remove("on");
        li.classList.add("on");
        $("screens").scrollIntoView({ behavior: "smooth", block: "start" });
        note(`Opening clip ${c.n} of ${g.mechanic}.`, 60000);
        void openClip(c.n, g.mechanic, 0).then(() => { drawClips(); report(); }).catch((e) => fault(`Couldn't open clip ${c.n}: ${e.message ?? e}`, 8000));
      });
      ul.append(li);
    }
    box.append(ul);
  }
  if (!box.children.length) box.append(el("p", "empty", "No clips yet. RECORD makes one; your agent's clips show here too."));
}

/** The quest log at row `m`: on the screen page, the loop's page opened
 * there; on the loop's page, the row opened and brought into view. */
function toQuestLog(m) {
  if (!LOOP_PAGE) { location.href = loopHref(m); return; }
  openAgents(true);
  if (m) void pickRow(m);
  $("quest").scrollIntoView({ behavior: "smooth", block: "start" });
}

/** A row's RECORD INTO THIS ROW: while recording (or sending) the clip goes
 * there; otherwise the row opens (api/pick), and the next recording goes to
 * it. */
async function pickRow(m) {
  if (sending) { note(`This clip goes to ${clipFor}. Wait for it to send.`); return; }
  if (recording) { clipFor = m; markTarget(); note(`This recording goes to ${m}.`); return; }
  if (m === session?.mechanic) { note(`Recordings go to ${m}.`); return; }
  // Marked at once; the server's answer then draws it for good.
  for (const li of $("queue").querySelectorAll("li[data-mechanic]")) li.classList.toggle("open", li.dataset.mechanic === m);
  note(`Opening ${m}.`);
  try {
    await api("api/pick", { mechanic: m });
    await refreshLists(true);
    note(`Recordings go to ${m} now.`);
  } catch (e) { fault(`Couldn't open ${m}: ${e.message ?? e}`, 8000); }
}

/** The quest log and the clips, again from the server. */
let listing = false;
async function refreshLists(force) {
  if (listing && !force) return;
  listing = true;
  try {
    const [s, c] = await Promise.all([api("api/session"), api("api/screen/clips")]);
    session = s;
    const noAgent = document.getElementById("no-agent");
    noAgent.hidden = !s.no_agent;
    noAgent.textContent = s.no_agent ?? "";
    rows = s.queue ?? [];
    rowsRead = true;
    clipsBy = c.mechanics ?? [];
    drawQueue();
    drawClips();
    drawNowWork();
    drawYourTurn();
    drawProgress();
    showNamedClip();
  } catch (e) { /* the next look */ }
  finally { listing = false; }
}

/** The box's words as a new quest-log row (POST api/screen/row). */
async function newRow() {
  const t = $("tell-text").value.trim();
  if (!t) { note("Say what the item is first."); return; }
  $("tell-row").disabled = true;
  try {
    const { mechanic } = await api("api/screen/row", { text: t });
    $("tell-text").value = "";
    $("tell-text").blur();
    note(`New item in the quest log: ${mechanic}.`, 6000);
    await refreshLists(true);
  } catch (err) { fault(`The item didn't save: ${err.message ?? err}`, 8000); }
  finally { $("tell-row").disabled = false; }
}

/** The box under the quest log: a turn to the open row's agent. */
async function tell(e) {
  e.preventDefault();
  const t = $("tell-text").value.trim();
  if (!t) return;
  $("tell-send").disabled = true;
  try {
    await talk({ text: t, clips: [], mechanic: session?.mechanic ?? null });
    $("tell-text").value = "";
    $("tell-text").blur();
    note("Sent to your agent.");
  } catch (err) { fault(`Your agent didn't get it: ${unsaved(err)}`, 8000); }
  finally { $("tell-send").disabled = false; }
}

// What the agent waits for the person's yes on -------------------------
//
// The asks gp_run left (gp_mcp::asks, GET /api/asks), as cards in YOUR
// TURN, built to the mock the owner approved on 2026-12-01 (GitHub issue
// 85: "every button got bolted on"). A card still asking has, top to
// bottom: its short id (a chip; a click copies it), its kind, its row and
// its age; one question in large type; a short paragraph on what yes does
// and what it pays for; what there is to look at (LOOK AT IT); the two
// primary answers, YES worded for its kind and NO; and a quieter line:
// KEEP IT AND FIX THIS... (opens the words box, whose own button sends
// it), NOT NEEDED ANY MORE, and MORE, which opens the detail (what
// changes, the checks, the command in full, DUPLICATE OF). What each
// control is and what it posts is card-answer.js's. A yes'd card leaves
// YOUR TURN for CARDS YOU ANSWERED under WHAT THE AGENTS ARE DOING
// (#asks-said): a smaller card in the runner's turn (RUNNING NOW, WAITS n
// OF m), and one the runner finished says LANDED, DONE or FAILED with why,
// then leaves a minute later.

/** How long a card the runner finished stays on the strip. */
const ASK_DONE_SHOWS_MS = 60 * 1000;
// What the person has open on each card, and what they typed, kept here
// and not in the page's elements: the cards are drawn again whenever a
// poll finds one changed, and each is built from these, so a redraw loses
// neither an open words box, nor its text, nor an open MORE.
const asksOpen = new Set(); // MORE is open
const asksWording = new Set(); // the words box is open
const askWords = new Map(); // what is typed in it
const askDuplicate = new Map(); // the other card chosen under A DUPLICATE OF...
// The cards whose answer is on its way to the server: their controls are
// off until it comes back, through a redraw too, so a second press is not
// a second answer (the server refuses one all the same).
const asksSending = new Set();
// Why an answer to a card didn't save (the server refused it, or wasn't
// there), by card: drawn on the card until an answer to it saves. It was
// written into the card and wiped by the redraw right after, so a refused
// answer left the card as it was with no word why (2026-11-25: "answered
// cards, one of them does not go away").
const askRefused = new Map();
let asksDrawn = "";
let asksShown = 0; // the yes cards in YOUR TURN now
let asksNow = []; // those cards, as /api/asks last gave them
let asksGiven = []; // every card /api/asks last gave, before any is left out
// The rows' questions /api/asks last gave (`of` "question": the one ask
// record of a row's question, GitHub issue 210), open or put off (later).
let questionsNow = [];

/** The quest-log row card `a` is for: the server's `row` (GAME/ROW, from
 * the step's worker record, even after the step closed), else its open
 * step's row:GAME/ROW; null for a card raised outside the loop. */
function askRow(a) {
  if (a.row) return a.row.split("/").slice(1).join("/");
  const step = a.step ? openSteps.find((x) => x.id === a.step) : null;
  return (step?.touches ?? []).find((t) => t.startsWith("row:"))?.split("/").slice(1).join("/") ?? null;
}

/** Whether card `a` lands a change to a game: a model gate. */
function isGate(a) {
  return a?.command === "model gate";
}

/** An answer to card `id` that didn't save, and why: kept on the card
 * (askRefused) and said at once. */
function refused(id, why) {
  const text = `Your answer didn't save: ${String(why).replace(/\.$/, "")}. The card is as it was.`;
  askRefused.set(id, text);
  fault(text, 8000);
}

/** The card whose change a LOOK AT IT on card `a` plays (its id), when it
 * lands a change to a game (a model gate's, ask_look.rs); null for any
 * other card, whose clip plays main's model. */
function cardAsk(a) {
  return a?.command === "model gate" && !a.ran ? a.id : null;
}

/** Whether card `a` is this page's game's: api/asks lists every game's
 * cards, and another game's clip and change play only on its own page. */
const ofPage = (a) => ofThisGame(a, session?.game);

/** Row `r` with the clip to judge it on: its own (on main's model), else
 * that of an open card for it (a gate's clip and frames, on the card's
 * change), else null. */
function rowToJudge(r) {
  if (r.clip) return r;
  const a = asksNow.find((x) => x.clip && !x.ran && ofPage(x) && askRow(x) === r.mechanic);
  return a ? { ...r, clip: a.clip, ask: cardAsk(a) } : null;
}

/** Sends the answer `answer` (card-answer.js ANSWERS) to card `a`, with
 * the words typed in its box, in one request; `o.duplicateOf` names the
 * card a NO refuses it as a duplicate of. This is the one place a card is
 * answered from. Nothing is sent while an answer to the card is on its
 * way, or when the answer can't be sent as it is (KEEP IT AND FIX THIS
 * with no words). A refused answer keeps the card, its open box and its
 * words, and says why on the card. Resolves to whether it saved. */
async function sendAnswer(a, answer, o = {}) {
  if (asksSending.has(a.id)) return false;
  const typed = (askWords.get(a.id) ?? "").trim();
  const words = typed ? withSeen(typed) : "";
  if (!answerBody(answer, words, o)) return false;
  asksSending.add(a.id);
  drawAsks();
  let saved = false;
  try {
    const r = await fetch(`/api/asks/${encodeURIComponent(a.id)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(answerBody(answer, words, o)),
    });
    const out = await r.json().catch(() => ({}));
    if (!r.ok) refused(a.id, `${out.error ?? r.status}`);
    else {
      saved = true;
      askRefused.delete(a.id);
      askWords.delete(a.id);
      asksWording.delete(a.id);
      asksOpen.delete(a.id);
      if (out.talk_error) fault(`Your answer saved, but your words didn't reach the row: ${out.talk_error}`, 8000);
      else if (!o.quiet) {
        const said = o.duplicateOf && !out.on_main
          ? "NO, as a duplicate: its row waits for the other card."
          : answeredNote(answer, out, !!words, isGate(a));
        if (said) note(said, 7000);
      }
    }
  } catch (err) {
    refused(a.id, "the page's server didn't answer (it may be restarting): try again in a minute");
  } finally {
    asksSending.delete(a.id);
  }
  if (!o.quiet) void refreshAsks();
  else drawAsks();
  return saved;
}

/** A card's button: `word`, what it does as its title, and its class.
 * `control` names it on its card, so the redraw gives the cursor back to
 * the same control. */
function cardButton(cls, word, title, control) {
  const b = el("button", `btn ${cls}`, word);
  b.type = "button";
  // A paid word in its parts: what it does, and the filled tab (ui.css,
  // .btn.paid); its text is still the word whole.
  const paid = /^(.*\S) · PAID$/.exec(word);
  if (paid) {
    b.textContent = "";
    b.append(el("span", "what", paid[1]), el("span", "sep", " · "), el("span", "paid-tab", "PAID"));
  }
  if (title) b.title = title;
  b.dataset.control = control;
  // A press with the mouse leaves no cursor on the button (the game's
  // keys, Enter among them, would press it again); one from the keyboard
  // keeps it there, through the redraw too.
  b.addEventListener("click", (e) => { if (e.detail > 0) b.blur(); });
  return b;
}

/** The head of a row's open cards `members` that differ by one argument
 * (`g`, asks.rs mark_groups): how many, the row, the argument, and one
 * YES TO ALL (LAND ALL for gates) that answers each of them yes in turn;
 * each card under it keeps its own answers (card-first-lines-say-what-differs). */
function groupHead(g, members) {
  const head = el("div", "ask-group");
  const row = String(g.row ?? "").split("/").slice(1).join("/");
  head.append(el("span", "ask-head", `${members.length} CARDS FOR ${row.toUpperCase()}, ALIKE BUT FOR ${String(g.by).toUpperCase()}`));
  const gate = members.every(isGate);
  const all = cardButton("l primary card-yes", gate ? `LAND ALL ${members.length}` : `YES TO ALL ${members.length}`, gate
    ? "Land each of these cards' changes, one after another: the checks run for each"
    : "Say YES to each of these cards; each still has its own answers below", `all:${g.id}`);
  all.disabled = members.some((x) => asksSending.has(x.id));
  all.addEventListener("click", async () => {
    all.disabled = true;
    let said = 0;
    // One at a time, each its own request; a card's own words stay its own.
    for (const x of members) if (await sendAnswer(x, "yes", { quiet: true })) said += 1;
    if (said) note(`YES to ${said} of ${members.length} cards for ${row}.`, 6000);
    void refreshAsks();
  });
  head.append(all);
  return head;
}

async function refreshAsks() {
  try {
    const r = await fetch("/api/asks");
    if (r.ok) {
      const all = (await r.json()).asks ?? [];
      asksGiven = all.filter((a) => a.of !== "question");
      questionsNow = all.filter((a) => a.of === "question");
    }
  } catch (e) {
    // The last list stays (gp serve restarts onto each new build): a card
    // being answered, its open box and its words don't blink away.
  }
  drawAsks();
}

/** Draws the cards /api/asks last gave, when they or what the person has
 * open on them changed. */
function drawAsks() {
  const now = Date.now();
  let list = asksGiven.filter((a) => a.ran
    ? a.ran.state === "running" || now - (a.ran.done_ms ?? a.ran.at_ms ?? 0) < ASK_DONE_SHOWS_MS
    : a.state === "open" || a.state === "yes");
  // YOUR TURN holds only the cards still asking; one said yes to, running
  // or finished is under WHAT THE AGENTS ARE DOING (#asks-said).
  const asking = isAsking;
  asksShown = list.filter(asking).length;
  asksNow = list;
  drawNowWork();
  drawProgress();
  // The runner's turn: what it runs now, then the yeses in the order they
  // were said, which it runs one at a time.
  const turn = [
    ...list.filter((a) => a.ran?.state === "running").sort((x, y) => (x.ran.at_ms ?? 0) - (y.ran.at_ms ?? 0)),
    ...list.filter((a) => !a.ran && a.state === "yes").sort((x, y) => (x.answered_ms ?? 0) - (y.answered_ms ?? 0)),
  ];
  // Open questions first, then the runner's turn, then what it finished.
  const rank = (a) => (asking(a) ? 0 : turn.includes(a) ? 1 : 2);
  list.sort((x, y) => rank(x) - rank(y) || (rank(x) === 1 ? turn.indexOf(x) - turn.indexOf(y) : 0));
  // A row's open cards that differ by one argument (asks.rs mark_groups)
  // stand together, where the first of them stands.
  const groupAt = new Map();
  list.forEach((a, i) => { if (a.group && !groupAt.has(a.group.id)) groupAt.set(a.group.id, i); });
  const placed = (a, i) => (a.group ? groupAt.get(a.group.id) : i);
  list = list.map((a, i) => [a, i]).sort(([x, i], [y, j]) => placed(x, i) - placed(y, j) || i - j).map(([a]) => a);
  const held = { wording: asksWording, open: asksOpen, sending: asksSending };
  const since = (a) => Math.max(a.made_ms ?? 0, a.came_back?.at_ms ?? 0);
  const key = JSON.stringify([session?.game ?? null, list.map((a) => [a.id, a.state, a.row, a.came_back?.at_ms ?? null, a.ran?.state, (a.ran?.lines ?? []).length, turn.indexOf(a), drawnState(a.id, held), askRefused.get(a.id) ?? null, asking(a) ? cardAge(since(a), now) : null, a.overlap_says ?? null, a.group?.id ?? null, a.group?.n ?? null]), rows.filter((r) => r.clip).map((r) => [r.mechanic, r.clip])]);
  if (key === asksDrawn) { drawYourTurn(); return; }
  asksDrawn = key;
  const box = $("asks");
  const said = $("asks-said");
  // The control the person's cursor is on keeps it through the redraw,
  // with its place in the words box.
  const at = document.activeElement;
  const focused = at?.dataset?.control && at.closest?.(".qcard, .ask-group")
    ? { card: at.closest(".qcard")?.dataset.ask ?? null, control: at.dataset.control, from: at.selectionStart ?? null, to: at.selectionEnd ?? null }
    : null;
  box.textContent = "";
  said.textContent = "";
  box.hidden = asksShown === 0;
  $("cards-said").hidden = asksShown === list.length;
  drawYourTurn();
  const groupsDrawn = new Set();
  for (const a of list) {
    const grouped = a.group && asking(a);
    if (grouped && !groupsDrawn.has(a.group.id)) {
      groupsDrawn.add(a.group.id);
      box.append(groupHead(a.group, list.filter((x) => x.group?.id === a.group.id && asking(x))));
    }
    (asking(a) ? box : said).append(drawCard(a, { list, turn, grouped, now }));
  }
  if (focused) {
    const scope = focused.card ? [...document.querySelectorAll(".qcard")].find((c) => c.dataset.ask === focused.card) : document;
    const again = [...(scope?.querySelectorAll("[data-control]") ?? [])].find((x) => x.dataset.control === focused.control && !x.disabled);
    if (again) {
      again.focus({ preventScroll: true });
      if (focused.from !== null && again.setSelectionRange) again.setSelectionRange(focused.from, focused.to ?? focused.from);
    }
  }
}

/** One card, `a`, drawn from what is kept of it (asksOpen, asksWording,
 * askWords, asksSending): `c.list` is every card shown, `c.turn` the
 * runner's turn, `c.grouped` whether it stands under a group's head. */
function drawCard(a, c) {
  const asking = isAsking(a);
  const sending = asksSending.has(a.id);
  const open = asksOpen.has(a.id);
  const controls = cardControls(a);
  const card = el("div", `card ${asking ? "ask" : "done"} qcard${asking ? "" : " ran"}${c.grouped ? " in-group" : ""}${sending ? " sending" : ""}`);
  card.dataset.ask = a.id;
  const redraw = () => drawAsks();

  // The top line: its short id, its kind, its row, its age.
  const top = el("div", "card-top");
  const short = String(a.short ?? "");
  if (short) {
    const chip = cardButton("s primary card-id", short, `Card ${short}: click to copy its id. Say "card ${short}" to your agent`, "id");
    chip.addEventListener("click", () => {
      navigator.clipboard?.writeText(short).then(() => note(`Copied: card ${short}.`, 2500), () => {});
    });
    top.append(chip);
  }
  top.append(el("span", "card-kind", cardKind(a)));
  // Another game's card says so: the owner asked why a card about another
  // game was on this one's page.
  const other = ofPage(a) ? null : cardGame(a);
  if (other) top.append(el("span", "card-kind card-other", `FOR ${other.toUpperCase()}`));
  // The quest-log row it is for (the server's `row`, else its open
  // step's), which a click opens: where to write without answering.
  const row = askRow(a);
  if (row && !other) {
    const go = cardButton("s link card-row", `row: ${row}`, "Open this quest-log item. Write there to say something without answering the card", "row");
    go.addEventListener("click", (e) => { e.currentTarget.blur(); toQuestLog(row); });
    top.append(go);
  } else if (row) top.append(el("span", "card-norow", `row: ${row}`));
  // How it stands: asking (its age), or its place in the runner's turn,
  // or how its run ended.
  const RAN = { landed: "LANDED", passed: "DONE", failed: "FAILED" };
  const at = c.turn.indexOf(a);
  if (asking) top.append(el("span", "card-age", cardAge(Math.max(a.made_ms ?? 0, a.came_back?.at_ms ?? 0), c.now)));
  else {
    // A yes the gate or the loop said itself names who said it (a pose
    // approval's card, approval-cards-one-a-pose-on-the-loops-yes).
    const stands = at >= 0
      ? (a.ran ? `RUNNING NOW, ${at + 1} OF ${c.turn.length}` : `${a.answered_by ? String(a.answered_by).toUpperCase() : "YOU"} SAID YES: WAITS, ${at + 1} OF ${c.turn.length}`)
      : a.ran ? RAN[a.ran.state] ?? String(a.ran.state).toUpperCase() : "ANSWERED";
    top.append(el("span", `card-stands${a.ran ? ` ask-ran-${a.ran.state}` : ""}`, stands));
  }
  card.append(top);
  // A yes nothing ran is asked again (asks.rs reopen_unrun_yeses), with why.
  if (a.came_back && asking) {
    card.append(el("div", "card-back", "YOUR YES WAS NOT RUN: ANSWER AGAIN"));
    if (a.came_back.why) card.append(el("p", "card-warn", a.came_back.why));
  }

  // The one question (card-answer.js cardQuestion). A failed run says why
  // first: its last line. A card under its group's head leads with its
  // own value of the argument its group's cards differ by.
  let question = cardQuestion(a);
  const why = a.ran?.state === "failed" ? String((a.ran.lines ?? []).filter((l) => String(l).trim()).at(-1) ?? "").trim() : "";
  if (why) question = `${why} (${question})`;
  if (c.grouped) question = `${a.group.by} ${a.differs ?? ""}: ${question}`;
  const q = el("h3", "card-question", question);
  card.append(q);

  // What there is to look at, beside what yes does.
  const body = el("div", "card-body");
  const r = rows.find((x) => x.mechanic === row);
  if (other) {
    // Another game's card: its row is in that game's quest log, its clip
    // in that game's corpus and its change on that game's model, so none
    // of them opens here; its page has the card with its LOOK AT IT.
    const href = gamePage(other, location.pathname, location.search);
    if (href) {
      const go = el("a", "btn l card-look", `${a.clip ? "LOOK AT IT" : "OPEN IT"} ON ${other.toUpperCase()}'S PAGE`);
      go.href = href;
      go.dataset.control = "look";
      go.title = `Open ${other}'s page, where this card ${a.clip ? "sets its clip up on the screens" : "is"}`;
      body.append(go);
    }
  } else if (a.clip && (row || a.clip.id)) {
    // The clip the card's change is seen in (a gate's clip and frames):
    // it plays the card's change beside the original.
    body.append(cardLook({ ...(r ?? { mechanic: row ?? a.game ?? "the change" }), clip: a.clip, ask: cardAsk(a) }));
  } else if (r?.clip) body.append(cardLook(r));
  if (asking) body.append(el("p", "card-says", cardSays(a)));
  if (body.childNodes.length) card.append(body);
  // While it runs, what its run says stays in sight.
  if (a.ran?.state === "running") for (const l of a.ran.lines ?? []) card.append(el("p", "card-line", l));
  if (askRefused.has(a.id)) card.append(el("p", "card-warn", askRefused.get(a.id)));

  if (asking) {
    // The two primary answers. Each sends the words in the box too, when
    // the box is open with words in it (answerBody).
    const answers = el("div", "card-answers");
    for (const b of [controls.yes, controls.no]) {
      // A yes that spends money is of the paid kind, and its word says
      // what it pays (card-answer.js, paidYes).
      const btn = cardButton(b.answer === "yes" ? `l ${/\bPAID\b/.test(b.word) ? "paid" : "primary"} card-yes` : "l card-no", b.word, b.title, b.answer);
      btn.disabled = sending;
      btn.addEventListener("click", () => void sendAnswer(a, b.answer));
      answers.append(btn);
    }
    card.append(answers);
    // KEEP IT AND FIX THIS, open: the words box and its own send. Enter
    // sends nothing (boxKey); the send stays off until there are words.
    if (controls.fix && asksWording.has(a.id)) {
      const fix = el("div", "card-fix");
      const label = el("label", "card-fix-label", controls.fix.word);
      const t = el("textarea", "field quiet card-words");
      t.id = `card-words-${a.id}`;
      label.htmlFor = t.id;
      t.rows = 2;
      t.dataset.control = "words";
      t.placeholder = "What should be fixed, in your words";
      t.value = askWords.get(a.id) ?? "";
      t.disabled = sending;
      // ANSWER: the card's answer with these words. SEND is words to an
      // agent's talk, which answers no card.
      const send = cardButton("l primary card-fix-send", `ANSWER: ${controls.fix.word}`, controls.fix.title, "fix");
      send.disabled = !canSend("fix", t.value, sending);
      t.addEventListener("input", () => {
        askWords.set(a.id, t.value);
        send.disabled = !canSend("fix", t.value, asksSending.has(a.id));
      });
      t.addEventListener("keydown", (ev) => {
        ev.stopPropagation();
        const does = boxKey(ev.code);
        if (does === "leave") t.blur();
        if (does === "stay" && !ev.shiftKey) ev.preventDefault();
      });
      send.addEventListener("click", () => void sendAnswer(a, "fix"));
      const close = cardButton("l quiet card-quiet", "CLOSE THE BOX", "Closes the box and keeps what you wrote; nothing is sent", "fix-close");
      close.addEventListener("click", () => { asksWording.delete(a.id); redraw(); });
      const line = el("div", "card-fix-line");
      line.append(send, close, el("span", "card-hint", boxHint(controls)));
      fix.append(label, t, line);
      card.append(fix);
    }
  }

  // MORE: the detail that crowded the card.
  if (open) card.append(moreOf(a, c, { row, other, asking, sending }));

  // The quieter line: KEEP IT AND FIX THIS..., NOT NEEDED ANY MORE, MORE.
  const second = el("div", "card-second");
  if (asking && controls.fix && !asksWording.has(a.id)) {
    const b = cardButton("l card-fix-open", `${controls.fix.word}...`, `${controls.fix.title}. Opens a box for your words; nothing is sent until you press its ANSWER`, "fix-open");
    b.disabled = sending;
    b.addEventListener("click", () => {
      asksWording.add(a.id);
      redraw();
      [...document.querySelectorAll(".qcard")].find((x) => x.dataset.ask === a.id)?.querySelector(".card-words")?.focus();
    });
    second.append(b);
  }
  if (asking && controls.notNeeded) {
    const b = cardButton("l quiet card-quiet", controls.notNeeded.word, controls.notNeeded.title, "not_needed");
    b.disabled = sending;
    b.addEventListener("click", () => void sendAnswer(a, "not_needed"));
    second.append(b);
    if (asksWording.has(a.id) || open) second.append(el("span", "card-hint", row
      ? "Closes the card and its row with your words. No worker starts."
      : "Closes the card with your words. Nothing is done."));
  }
  const more = cardButton("l link card-more-toggle", open ? "LESS" : "MORE", open ? "Close the detail" : "What changes, the checks, what was not checked and the command in full", "more");
  more.setAttribute("aria-expanded", String(open));
  more.addEventListener("click", () => {
    if (asksOpen.has(a.id)) asksOpen.delete(a.id); else asksOpen.add(a.id);
    redraw();
  });
  second.append(more);
  card.append(second);
  return card;
}

/** LOOK AT IT for a card: the row's clip set up on the screens. */
function cardLook(r) {
  const b = judgeButton(r, "l");
  b.dataset.control = "look";
  return b;
}

/** A card's MORE: what changes, the checks and what was not checked (a
 * gate's message in its parts), another card or hand-in on the same
 * lines, what the person wrote, what its run said, where it came from,
 * the command in full and, on a card still asking, DUPLICATE OF. */
function moreOf(a, c, o) {
  const more = el("div", "card-more");
  more.append(el("span", "card-more-label", "MORE"));
  const line = (label, text, cls = "") => {
    const l = el("span", `card-more-line${cls ? ` ${cls}` : ""}`);
    if (label) l.append(el("b", "", `${label}: `));
    l.append(text);
    more.append(l);
  };
  const parts = messageParts(argOf(a, "--message") || argOf(a, "-m"));
  for (const [label, text] of parts) line(label, text, label === "Not checked" ? "muted" : "");
  if (!parts.length && a.says) line("What it does", a.says);
  // Another row's card or hand-in changes the same lines (serve/overlap.rs).
  if (a.overlap_says) line("", a.overlap_says, "gold");
  if (a.words) line("You wrote", a.words);
  // A yes the gate said itself, with why (serve/runner.rs clips_only_yes).
  if (a.answered_why) line("Not asked", `${a.answered_why}.`);
  if (a.ran && a.ran.state !== "running") for (const l of a.ran.lines ?? []) line("", l, "muted");
  else if (!a.ran && a.state === "yes") line("", "The loop's runner runs the yeses one at a time, in the order you said them, while it is on.", "muted");
  if (o.other) line("", `This card is for ${o.other}${o.row ? `, item ${o.row}` : ""}: ${a.clip ? "its clip plays" : "it opens"} on ${o.other}'s page, not on ${session?.game ?? "this game"}'s.`, "muted");
  else if (!o.row) line("", a.step ? `For step ${a.step}, no longer open.` : "Raised outside the loop: no quest-log item, no step.", "muted");
  line("The command", commandLine(a), "muted");
  line("Its whole id", a.id, "muted");
  // DUPLICATE OF: a NO that names the other open card of the game this
  // one makes again. Its row then waits on that card's row instead of
  // going back to make the same card a third time (serve/runner.rs,
  // duplicate_of).
  const others = o.asking ? c.list.filter((x) => x.id !== a.id && !x.ran && (x.state === "open" || x.state === "yes") && (x.game ?? "") === (a.game ?? "")) : [];
  if (others.length) {
    const d = el("select", "field quiet card-duplicate");
    d.title = "The other card that already makes this change. Choosing sends nothing: ANSWER: NO, A DUPLICATE beside it does";
    d.setAttribute("aria-label", "The card this one is a duplicate of");
    d.dataset.control = "duplicate";
    d.disabled = o.sending;
    d.append(new Option("A DUPLICATE OF...", ""));
    for (const x of others) {
      const xs = argOf(x, "--message") || String(x.says ?? "");
      const xw = xs.replace(new RegExp(`^${x.game ?? ""}\\s*:\\s*`, "i"), "").split(" Expect:")[0].trim();
      const xr = askRow(x);
      d.append(new Option(`${x.short ? `${x.short} ` : ""}${xr ? `${xr}: ` : ""}${xw.length > 70 ? `${xw.slice(0, 70)}...` : xw}`, x.id));
    }
    // Choosing a card sends nothing (a list that answered a card as it
    // was chosen looked like one that only changes the view): the button
    // beside it sends the NO, once a card is chosen. What is chosen stays
    // through a redraw.
    if (others.some((x) => x.id === askDuplicate.get(a.id))) d.value = askDuplicate.get(a.id);
    const go = cardButton("l card-duplicate-send", "ANSWER: NO, A DUPLICATE", "Says NO to this card because the chosen card already makes its change: this card's row waits for that one", "duplicate-send");
    go.disabled = o.sending || !d.value;
    d.addEventListener("change", () => {
      if (d.value) askDuplicate.set(a.id, d.value); else askDuplicate.delete(a.id);
      go.disabled = asksSending.has(a.id) || !d.value;
    });
    go.addEventListener("click", () => { if (d.value) void sendAnswer(a, "no", { duplicateOf: d.value }); });
    const dup = el("div", "card-duplicate-line");
    dup.append(d, go);
    more.append(dup);
  }
  return more;
}

// Your turn ------------------------------------------------------------
//
// Right under the screens, only what the person can do now, each with a
// button that does it: the yes cards still asking (#asks; one answered is
// under WHAT THE AGENTS ARE DOING, #asks-said), the loop's steps for
// this game that are the person's and have a button (PLAY FROM HERE: the
// row's start point, recording into the row), and the rows' questions,
// each the one ask record of it (/api/asks, `of` "question": GitHub
// issues 210 and 125) with the clip that shows it, LATER and an ANSWER box
// open, whose words go to the row's talk. A question put off with LATER
// waits folded under LATER at the foot, with ASK ME NOW. A question with
// nothing to look at, or about the work and not what the person sees, is
// never raised (issue 199): it stays in the row's talk for its agent. A
// row that says to press YES shows only with its card; once the card is
// gone the row follows it (serve/runner.rs, settle_card_rows). With none
// of them, NOTHING NEEDS YOU.

/** Whether words ask something: a `?` ending a sentence. */
const isQuestion = (t) => /\?(?=$|[\s"')*_])/.test(String(t ?? ""));

/** The question ask of row `m` of the open game in state `state`, or null. */
function questionOf(m, state = "open") {
  const game = session?.game ?? "";
  return questionsNow.find((a) => a.row === `${game}/${m}` && a.state === state) ?? null;
}

/** What row `r` asks the person now, or null: its question ask, open. Its
 * clip is the row's (LOOK AT IT), else the one the ask names. */
function askOf(r) {
  if (!r.mechanic || r.status === "done") return null;
  const a = questionOf(r.mechanic);
  if (!a) return null;
  const c = a.look?.clip;
  const n = typeof c?.n === "number" && !c.mechanic ? c.n : null;
  return { id: a.id, says: a.says, from: confirmable(r) ? "confirm" : "ask", clip: n === null ? null : { n, frame: typeof c.from === "number" ? c.from : 0 } };
}

/** Puts question `a` off (LATER) or brings it back (`now`): the route the
 * command gp mechanic queue GAME ROW --later / --ask-now is the twin of. */
async function putOff(a, answer) {
  try {
    const r = await fetch(`/api/asks/${encodeURIComponent(a.id)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ answer }),
    });
    const out = await r.json().catch(() => ({}));
    if (!r.ok) { fault(`That didn't save: ${out.error ?? r.status}`, 8000); return; }
    note(answer === "later" ? "Put off: it waits under LATER, below." : "Back in YOUR TURN.", 4000);
  } catch (err) {
    fault("The page's server didn't answer (it may be restarting): try again in a minute", 8000);
    return;
  }
  turnDrawn = "";
  await refreshAsks();
}

/** A LATER button on question `a`: it leaves YOUR TURN and waits, folded. */
function laterButton(a) {
  const b = el("button", "btn s turn-later-btn", "LATER");
  b.type = "button";
  b.title = "Not now: this question waits under LATER at the foot of YOUR TURN until you bring it back, or its row moves on";
  b.addEventListener("click", (e) => { e.stopPropagation(); e.currentTarget.blur(); void putOff(a, "later"); });
  return b;
}

/** What is typed in a words box not sent yet, by its row (and kind), kept
 * across the lists' redraws. */
const typedWords = new Map();

/** A box for words with its SEND, open: the person's words go into row
 * `m`'s talk, which a worker waiting on the row hears (SEND is words to an
 * agent's talk wherever it stands; ANSWER is a card's). `o` names it otherwise: its words
 * (`placeholder`), its button (`word`) and what the page says once sent
 * (`sent`); `o.kind` keeps its typed words apart from another box's. */
function answerBox(m, clips, o = {}) {
  const f = el("form", "comment answer");
  f.autocomplete = "off";
  f.dataset.mechanic = m;
  const keep = `${o.kind ?? "answer"}:${m}`;
  const t = el("input", "field comment-text");
  t.placeholder = o.placeholder ?? `Your answer on ${cardTitle(m)}`;
  t.setAttribute("aria-label", t.placeholder);
  t.value = typedWords.get(keep) ?? "";
  t.addEventListener("input", () => { if (t.value) typedWords.set(keep, t.value); else typedWords.delete(keep); });
  const go = el("button", "btn s primary", o.word ?? "SEND");
  go.type = "submit";
  go.title = `Sends these words to ${cardTitle(m)}'s talk, where its agent reads them`;
  f.append(t, go);
  for (const x of [f, t, go]) x.addEventListener("click", (ev) => ev.stopPropagation());
  t.addEventListener("keydown", (ev) => { ev.stopPropagation(); if (ev.code === "Escape") t.blur(); });
  f.addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const text = t.value.trim();
    if (!text) { t.focus(); return; }
    go.disabled = true;
    try {
      await talk({ text: withSeen(text), clips, mechanic: m });
      t.value = "";
      typedWords.delete(keep);
      t.blur();
      note(o.sent ?? `Your answer on ${m} went to its agent.`, 5000);
    } catch (err) {
      fault(`Your answer didn't save: ${unsaved(err)}`, 8000);
      go.disabled = false;
      return;
    }
    // The lists drawn again once it saved: a server that goes away just
    // after doesn't make the page say the answer didn't save.
    turnDrawn = "";
    try { await refreshLists(true); } catch (err) { /* the lists' own timer draws them again */ }
    finally { go.disabled = false; }
  });
  return f;
}

/** A SHOW CLIP button for a clip a turn of the talk names: the clip as it
 * is, on the screens (LOOK AT IT sets up a row's or a card's judged clip
 * at its frames, with the card's change). */
function lookButton(m, c) {
  const b = el("button", "btn s judge", `SHOW CLIP ${c.n}${c.frame ? `, FRAME ${c.frame}` : ""}`);
  b.type = "button";
  b.title = "Shows this clip on the screens above, the original beside the model: nothing else changes";
  b.addEventListener("click", (e) => {
    e.stopPropagation();
    e.currentTarget.blur();
    show.by = "person";
    setView("side");
    $("screens").scrollIntoView({ behavior: "smooth", block: "start" });
    void openClip(c.n, m, c.frame ?? 0).then(() => { drawClips(); report(); }).catch((err) => fault(`Couldn't open clip ${c.n}: ${err.message ?? err}`, 8000));
  });
  return b;
}

let turnDrawn = "";
// The row PROGRESS's READY FOR YOU pointed at: outlined in YOUR TURN.
let turnFocus = null;
function drawYourTurn() {
  const list = $("turn");
  // An answer being typed stays until it is sent or left empty.
  if ([...list.querySelectorAll("input")].some((i) => i.value.trim() || i === document.activeElement)) return;
  const game = session?.game ?? "";
  const plays = openSteps.filter((s) => s.who === "person" && s.act?.do === "play_from"
    && (!game || (s.touches ?? []).includes(`row:${game}/${s.act.row}`)));
  const played = new Set(plays.map((s) => s.act.row));
  const asking = rows.filter((r) => !played.has(r.mechanic)).map((r) => [r, askOf(r)]).filter(([, q]) => q);
  const later = questionsNow.filter((a) => a.state === "later" && a.row?.startsWith(`${game}/`));
  const key = JSON.stringify([plays.map((s) => [s.id, s.says]), asking.map(([r, q]) => [r.mechanic, q, r.clip ?? null]), later.map((a) => [a.id, a.says]), asksShown, turnFocus]);
  if (key === turnDrawn) return;
  turnDrawn = key;
  list.textContent = "";
  for (const s of plays) {
    const li = el("li", "turn-item");
    li.dataset.step = s.id;
    li.append(el("span", "turn-row", s.act.row.toUpperCase()), shortText("turn-says", s.says));
    const b = el("button", "btn s primary turn-play", "PLAY FROM HERE");
    b.type = "button";
    b.title = `Plays from ${s.act.row}'s start point and records into it: play the stretch, then RECORD (or R) sends it`;
    b.addEventListener("click", (e) => { e.currentTarget.blur(); void playFrom(s.act.row); });
    li.append(b);
    list.append(li);
  }
  for (const [r, q] of asking) {
    const li = el("li", "turn-item turn-ask");
    if (r.mechanic === turnFocus) li.classList.add("turn-focus");
    li.dataset.mechanic = r.mechanic;
    const says = shortText("turn-says", q.says);
    if (q.was) says.title = `The row said: ${q.was}`;
    const who = el("span", "turn-row", cardTitle(r.mechanic).toUpperCase());
    who.title = r.mechanic;
    li.append(who, says);
    // The clip it is about: the row's clip to judge, else the one its
    // agent's question names.
    let clips = [];
    if (r.clip) {
      li.append(judgeButton(r));
      const yes = confirmButton(r);
      if (yes) li.append(yes);
      li.title = `Click: set up ${judgeWords(r).toLowerCase()} on the screens above`;
      li.addEventListener("click", () => void judgeOn(r));
      if (!r.clip.id && !r.clip.mechanic) clips = [r.clip.n];
    } else if (q.clip) {
      li.append(lookButton(r.mechanic, q.clip));
      clips = [q.clip.n];
    }
    const a = questionOf(r.mechanic);
    if (a) li.append(laterButton(a));
    li.append(answerBox(r.mechanic, clips, q.from === "confirm" ? { placeholder: "Not right? Say what is wrong" } : {}));
    list.append(li);
  }
  // The questions put off, folded at the foot, each with ASK ME NOW.
  if (later.length) {
    const li = el("li", "turn-item turn-later");
    const fold = el("details");
    fold.append(el("summary", "", `LATER (${later.length})`));
    for (const a of later) {
      const row = el("div", "turn-later-row");
      const m = String(a.row).split("/").slice(1).join("/");
      const back = el("button", "btn s", "ASK ME NOW");
      back.type = "button";
      back.title = "Brings this question back to YOUR TURN";
      back.addEventListener("click", (e) => { e.stopPropagation(); e.currentTarget.blur(); void putOff(a, "now"); });
      row.append(el("span", "turn-row", cardTitle(m).toUpperCase()), shortText("turn-says", a.says), back);
      fold.append(row);
    }
    li.append(fold);
    list.append(li);
  }
  $("turn-none").hidden = asksShown + plays.length + asking.length > 0;
}

/** A step's PLAY FROM HERE (app.js's playFrom): opens the row, plays its
 * request's path to its frame, starts the model there and records into
 * the row, so the person plays only the stretch it asks for. */
let starting = null;
async function playFrom(m) {
  if (starting) { note("Still loading the start point."); return; }
  if (recording || sending) { note("Send the recording first: RECORD (or R)."); return; }
  if (m !== session?.mechanic) {
    await pickRow(m);
    if (session?.mechanic !== m) return;
  }
  const r = rows.find((q) => q.mechanic === m)?.triage?.request ?? null;
  if (show.view === "solo") setView("side");
  if (mode === "clip") { clip = null; $("clipbar").hidden = true; showBlock($("clip-block"), null); drawClips(); }
  $("screens").scrollIntoView({ behavior: "smooth", block: "start" });
  starting = m;
  mode = "loading";
  model.on = false;
  model.say = "THE MODEL JOINS AT THE START POINT";
  try {
    if (r?.path) {
      const res = await fetch(`api/paths/${r.path}`);
      if (!res.ok) throw new Error(await res.text());
      // The start point plays on the set its path was recorded on.
      const text = await res.text();
      player.replay(0, await romFor(text), text);
      const target = r.frame ?? 0;
      while (player.frame(0) < target) {
        const before = player.frame(0);
        player.runTo(0, Math.min(target, before + 300));
        if (player.frame(0) === before) break;
        line(`Loading the start point: frame ${player.frame(0)} of ${target}.`);
        await new Promise((t) => setTimeout(t, 0));
      }
    } else {
      player.power(0, rom);
    }
    mode = "live";
    $("record").disabled = false;
    if (model.ready) void startModel(++model.token); else void loadModel();
    startRecording();
    clipFor = m;
    markTarget();
    note(`Recording into ${m} from its start point. ${r?.stop ? `Stop: ${r.stop}. ` : ""}RECORD (or R) sends it.`, 8000);
  } catch (e) {
    fault(`Couldn't load the start point: ${e.message ?? e}`, 8000);
  } finally {
    if (mode === "loading") mode = "live";
    starting = null;
  }
}

// Now ------------------------------------------------------------------
//
// One status line under YOUR TURN: the quest-log items being worked on
// (status "agent working"), by whom, with each row's status line (its busy
// text), then the loop: THE LOOP RUNS, or, with no worker running and no
// step able to start, why in plain words: THE LOOP WAITS ON YOU (a click
// goes to YOUR TURN), THE LOOP IS STOPPED: THE RUNNER IS OFF, THE LOOP IS
// HALTED, or THE LOOP HAS NOTHING TO DO. The loop's switches (runner,
// workers, steps required) are on the loop's page, which the line links.

/** "12 s ago", "4 min ago", "3 h ago", "2 days ago" from ms since the epoch. */
function ago(ms) {
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  if (s < 60) return `${s} s ago`;
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86400)} days ago`;
}

let loopNow = null; // /api/steps as last seen: the runner and its workers

/** The live worker on row `r` of the open game, if one runs. */
function workerOn(r) {
  const game = session?.game ?? "";
  return (loopNow?.workers ?? []).find((w) => LIVE.includes(w.state)
    && ((r.worker && w.worker === r.worker) || (w.step?.touches ?? []).includes(`row:${game}/${r.mechanic}`))) ?? null;
}

/** Whether the loop is still: no live worker, no yes'd card running or
 * waiting for the runner, and no open step the runner could start. Then
 * the words for NOW (head, why) and what waits on the person, each with
 * a click to it: the open cards and this game's rows asking them, and
 * the steps that are theirs. null while anything moves or before the
 * first /api/steps. */
function loopIdle() {
  const v = loopNow;
  if (!v) return null;
  if ((v.workers ?? []).some((w) => LIVE.includes(w.state))) return null;
  if (asksNow.some((a) => a.ran?.state === "running" || (!a.ran && a.state === "yes"))) return null;
  const run = v.settings?.runner ?? {};
  const open = v.open ?? [];
  const theirs = open.filter((s) => s.who !== "person");
  if (!v.halted && run.on && theirs.length) return null;
  const waits = [];
  for (const a of asksNow.filter((x) => !x.ran && x.state === "open")) {
    const what = a.game ? `CARD ${a.short ?? ""}: ${a.game.toUpperCase()} ${a.command ?? ""}` : `CARD ${a.short ?? ""}: ${a.command ?? "a yes"}`;
    waits.push({ label: what.replace(/\s+/g, " ").trim(), title: `${a.says ?? ""}\nClick to go to the card`, go: () => {
      $("your-turn")?.scrollIntoView({ behavior: "smooth", block: "start" });
    } });
  }
  for (const r of rows.filter((x) => x.status === "asking you" && x.mechanic)) {
    waits.push({ label: r.mechanic.toUpperCase(), title: `${r.note ?? ""}\nClick to open this item${r.clip ? ` and set up ${judgeWords(r).toLowerCase()} on the screens` : ""}`, go: () => {
      void pickRow(r.mechanic);
      if (r.clip) { void judgeOn(r); return; }
      $("your-turn")?.scrollIntoView({ behavior: "smooth", block: "start" });
    } });
  }
  const game = session?.game ?? "";
  for (const s of open.filter((x) => x.who === "person" && (!game || (x.touches ?? []).some((t) => t.startsWith(`row:${game}/`))))) {
    const row = (s.touches ?? []).find((t) => t.startsWith("row:"))?.split("/").slice(1).join("/") ?? null;
    if (row && waits.some((x) => x.label === row.toUpperCase())) continue;
    waits.push({ label: row ? row.toUpperCase() : `STEP ${s.id}`, title: `${s.says ?? ""}${row ? "\nClick to open this item" : ""}`, go: () => {
      if (row) void pickRow(row);
      $("your-turn")?.scrollIntoView({ behavior: "smooth", block: "start" });
    } });
  }
  const n = theirs.length;
  const steps = `${n} step${n === 1 ? "" : "s"}`;
  if (v.halted) {
    return { kind: "halted", head: "THE LOOP IS HALTED", why: `No step starts until a change to the tool answers your WRONG: ${v.halted.says ?? ""}`.trim(), waits };
  }
  if (!run.on && n) {
    return { kind: "off", head: "THE LOOP IS STOPPED: THE RUNNER IS OFF", why: `${steps} wait${n === 1 ? "s" : ""} for an agent, and no worker starts while the runner is off.`, waits };
  }
  if (waits.length) {
    return { kind: "you", head: "THE LOOP IS WAITING ON YOU", why: `No worker runs and no step can start until you answer${waits.length > 1 ? " one of these" : " this"}:`, waits };
  }
  return { kind: "nothing", head: "THE LOOP HAS NOTHING TO DO", why: "No worker runs, no step is open and nothing waits on you.", waits };
}

function drawNowWork() {
  const box = $("now-work");
  const working = rows.filter((r) => r.mechanic && worked(r));
  const wk = follow.work;
  // Whether an agent is there for each row, and when it last acted: a row
  // marked working with no live worker says so, with the runner's state.
  const lines = working.map((r) => {
    const w = workerOn(r);
    const times = [w ? w.last_ms ?? w.started_ms : null, r.mechanic === session?.mechanic ? session?.agent_ms : null].filter((t) => typeof t === "number");
    const last = times.length ? `last acted ${ago(Math.max(...times))}` : "no time of its last act";
    const there = w
      ? `YOUR AGENT IS THERE (${w.worker ?? w.step?.id ?? "a worker"})`
      : `NO AGENT IS RUNNING FOR IT${loopNow && !loopNow.settings?.runner?.on ? ": THE RUNNER IS OFF" : ""}`;
    return { r, w: !!w, there, last };
  });
  const idle = loopIdle();
  // The tools log's, where the loop files them (session.trouble), not the game's rows.
  const trouble = (session?.trouble ?? []).filter((r) => r.mechanic && r.status !== "done");
  const busyOf =(m) => clipsBy.find((g) => g.mechanic === m)?.busy ?? (m === session?.mechanic ? session?.busy : null) ?? null;
  const key = JSON.stringify([lines.map((l) => [l.r.mechanic, l.r.worker, l.there, l.last, busyOf(l.r.mechanic)]), wk && [wk.clip, wk.from, wk.to, wk.says],
    idle && [idle.kind, idle.head, idle.waits.length], loopNow?.halted?.says ?? null, loopNow?.settings?.runner?.on ?? null, trouble.map((r) => r.mechanic)]);
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.textContent = "";
  // One line (owner, page-one-design): what is being worked on and by
  // whom, then whether the loop runs or waits on the person. The rest is
  // on the loop's page, which the line ends with a link to.
  const line = el("div", "now-line");
  const part = (cls, text, title) => { const s = el("span", cls, text); if (title) s.title = title; line.append(s); return s; };
  const sep = () => part("now-sep", " · ");
  const work = [];
  if (wk) {
    const [lo, hi] = workRange(wk);
    work.push(() => { part("now-label", "REFINING "); part("now-what", `${wk.clip}, frames ${lo} to ${hi}`, wk.says ?? ""); });
  }
  for (const { r, w, there, last } of lines) {
    work.push(() => {
      part(`now-label${w ? "" : " now-absent"}`, w ? "WORKING ON " : "MARKED WORKING, NO AGENT: ");
      const name = el("button", "btn s link now-row", r.mechanic.toUpperCase());
      name.type = "button";
      name.title = `${there}, ${last}. Click to open it in the quest log`;
      name.addEventListener("click", (e) => { e.currentTarget.blur(); toQuestLog(r.mechanic); });
      line.append(name);
      const by = w ? ` by ${workerOn(r)?.worker ?? r.worker ?? "an agent"}, ${last}` : "";
      const b = busyOf(r.mechanic);
      part("now-who", `${by}${b ? `: ${oneSentence(b, 120)}` : ""}`, b ?? "");
    });
  }
  if (!work.length) part("now-idle", "NOBODY IS WORKING ON AN ITEM");
  work.forEach((f, i) => { if (i) sep(); f(); });
  sep();
  // The loop: runs, or why it is still, from loopIdle.
  if (idle) {
    const s = part(`now-loop-state now-stopped-${idle.kind}`, idle.kind === "you" ? `THE LOOP WAITS ON YOU (${idle.waits.length} IN YOUR TURN)` : idle.head, idle.why);
    if (idle.kind === "you") {
      s.classList.add("now-click");
      s.addEventListener("click", () => $("your-turn").scrollIntoView({ behavior: "smooth", block: "start" }));
    }
  } else if (loopNow) {
    part("now-loop-state now-runs", loopNow.halted ? "THE LOOP IS HALTED" : loopNow.settings?.runner?.on ? "THE LOOP RUNS" : "THE RUNNER IS OFF", loopNow.runner?.says ?? "");
  }
  // The loop's own trouble it filed as rows (crates/gp-cli/src/trouble.rs),
  // not done yet: how many, opening the first on the loop's page.
  if (trouble.length) {
    sep();
    const t = el("a", "now-trouble", `${trouble.length} ROW${trouble.length === 1 ? "" : "S"} OF THE LOOP'S OWN TROUBLE`);
    t.href = loopHref(null);
    t.title = `Errors and hand fixes the loop filed itself, in the tools log (gp mechanic show tools ROW): ${trouble.map((r) => r.mechanic).join(", ")}`;
    line.append(t);
  }
  // Everything else is on the loop's page.
  sep();
  const to = el("a", "now-page", "THE LOOP'S PAGE");
  to.href = loopHref(null);
  to.title = "The quest log, the steps, the workers and the clips";
  line.append(to);
  box.append(line);
}

// The agent's turns that name a clip (say --show N, with --frame F, or
// words like "clip 3, frame 120"): the newest new one opens on the screens
// there, held like an ask of the agent's. Turns from before the page opened
// aren't replayed.
let agentTurnSeen = null; // [mechanic, n] of the newest agent turn looked at
function showNamedClip() {
  const m = session?.mechanic;
  const talk = session?.talk ?? [];
  const t = [...talk].reverse().find((x) => x.by === "agent");
  if (!m) return;
  const seen = agentTurnSeen;
  agentTurnSeen = [m, t?.n ?? 0];
  if (!t || !seen || seen[0] !== m || (t.n ?? 0) <= seen[1]) return;
  const words = String(t.text ?? "");
  const n = typeof t.show === "number" ? t.show : Number(/\bclip\s+(\d+)/i.exec(words)?.[1] ?? NaN);
  if (!Number.isFinite(n)) return;
  const f = typeof t.frame === "number" ? t.frame : Number(/\bframe\s+(\d+)/i.exec(words)?.[1] ?? 0);
  if (recording || sending) return;
  show.by = "agent";
  agentHeldUntil = performance.now() + AGENT_HOLD_MS;
  note(`Your agent is showing clip ${n} of ${m}, frame ${f}.`, 8000);
  void openClip(n, m, f).then(() => { show.by = "agent"; drawClips(); drawFollow(); report(); })
    .catch((e) => {
      if (mode === "clip" && !clip) backToLive();
      fault(`Couldn't show clip ${n} your agent named: ${e.message ?? e}`, 8000);
    });
}

function drawNowLoop(v) {
  const box = $("now-loop");
  const st = v.settings ?? {};
  const run = st.runner ?? {};
  const parts = [
    v.halted ? `LOOP HALTED: ${v.halted.says ?? ""}` : "LOOP RUNNING",
    `RUNNER ${run.on ? `ON (at most ${run.max_workers ?? "?"} workers, ${v.workers_kept ?? (v.workers ?? []).length} now)` : "OFF"}`,
    `STEPS REQUIRED ${st.steps_required ? "ON" : "OFF"}`,
  ];
  const text = parts.join("  ·  ");
  if (box.textContent !== text) box.textContent = text;
  box.classList.toggle("halted", !!v.halted);
  box.title = v.runner?.says ?? "";
}

// The loop's steps -----------------------------------------------------
//
// The open steps of the home (GET /api/steps: crate::steps, docs/loop.md),
// each a small card with who does it and one line of its words; a click
// shows all its words, its id and OBJECT TO THIS STEP (the page's WRONG):
// the person's words on why, sent as POST /api/steps/ID/wrong, which halts the loop
// until a change to the tool that names the objection lands. While it is
// halted the list is empty and the halt says why.

let stepsDrawn = "";
let openSteps = []; // the open steps as /api/steps last gave them
let stepsWriting = false; // a WRONG box is open: don't redraw under it
let stepsAsking = false; // an ask of /api/steps has no answer yet
// The scoreboard (docs/loop.md, "The scoreboard"): the game's parts, each
// with its game state, background and sprites as gp serve last measured
// them and how each moved since the measure before.
let scoreDrawn = "";
// The page's game from its address (/mechanic/GAME/screen.html), so the
// scoreboard is asked for before the session and the page's other polls.
const URL_GAME = decodeURIComponent(location.pathname.match(/\/mechanic\/([^/]+)\//)?.[1] ?? "") || null;
async function refreshScoreboard() {
  const game = session?.game ?? URL_GAME;
  if (!game) return;
  let v = null;
  let why = null;
  try {
    const r = await fetch(`/api/scoreboard/${encodeURIComponent(game)}`);
    if (r.ok) v = await r.json();
    else why = `the server answered ${r.status} for the scoreboard: ${(await r.text()).slice(0, 200)}`;
  } catch (e) { why = `the scoreboard couldn't be asked for: ${e.message ?? e}`; }
  const lines = v?.lines ?? [];
  if (v) { board = v; drawProgress(); drawAgentsHead(); drawReview(lines); }
  else if (why) reviewCannot(why);
  const key = JSON.stringify([v?.error ?? null, lines, v?.held_out ?? [], v?.playable ?? null]);
  if (key === scoreDrawn) return;
  scoreDrawn = key;
  $("scoreboard").hidden = !v || (lines.length === 0 && !v.error);
  const body = $("score-lines");
  body.textContent = "";
  if (v?.error) {
    const tr = body.insertRow();
    const td = tr.insertCell();
    td.colSpan = 5;
    td.textContent = `The scoreboard can't be read: ${v.error}`;
    return;
  }
  const cell = (tr, text, moved, title) => {
    const td = tr.insertCell();
    td.textContent = text;
    if (title) td.title = title;
    if (moved) {
      const m = document.createElement("span");
      m.className = `mv ${moved}`;
      m.textContent = moved;
      td.append(m);
    }
    return td;
  };
  const frames = (x) => (x ? `${x.matched} of ${x.total}` : "not measured yet");
  for (const l of lines) {
    const tr = body.insertRow();
    const when = l.measured_ms ? `measured ${ago(l.measured_ms)}` : "not measured yet";
    const why = l.error ? `; the last measure failed: ${l.error}` : l.measuring ? "; being measured now" : l.stale ? "; out of date, measured again soon" : "";
    cell(tr, l.name, "", `clip ${l.clip}${l.level ? `, level ${l.level}` : ""}; ${when}${why}`);
    cell(tr, l.state ? `${l.state.pct}%` : "no score", l.state?.moved ?? "", l.state ? `of ${l.state.frames} frames` : "the gate has no score for this clip yet");
    if (l.own_draws) {
      // The model on its own random draws: frames together straight
      // through, in place of the pictures.
      const td = cell(tr, `own draws: ${frames(l.own)}`, l.own?.moved ?? "", "frames together straight through with none of the original's random draws handed over (gp clip score --own-draws)");
      td.colSpan = 2;
      if (l.stale || l.measuring) td.classList.add("old");
    } else {
      for (const k of ["background", "sprites"]) {
        const td = cell(tr, frames(l[k]), l[k]?.moved ?? "", "frames matched of the clip's frames");
        if (l.stale || l.measuring) td.classList.add("old");
      }
    }
    cell(tr, l.approved?.length ? l.approved.join(", ") : "none", "");
  }
  // The held-out runs: sealed plays the model is never tuned on, each with
  // its game state straight through and with resync (gp sealed score).
  const held = v?.held_out ?? [];
  if (!held.length) {
    const td = body.insertRow().insertCell();
    td.colSpan = 5;
    td.className = "held-none";
    td.textContent = "HELD OUT: no sealed runs yet. While recording a whole level, STOP AND SEAL keeps it as one no worker sees.";
  }
  for (const r of held) {
    const tr = body.insertRow();
    tr.className = "held";
    const when = r.measured_ms ? `scored ${ago(r.measured_ms)}` : "not scored yet";
    const why = r.error ? `; the last score failed: ${r.error}` : r.measuring ? "; being scored now" : r.stale ? "; out of date, scored again soon" : "";
    cell(tr, `HELD OUT: ${r.name}`, "", `sealed run ${r.run}, never seen by a worker; ${when}${why}`);
    const st = cell(tr, r.straight ? `${r.straight.pct}%` : "not scored yet", r.straight?.moved ?? "", r.straight ? `${r.straight.together} of ${r.straight.frames} frames together straight through` : "");
    if (r.stale || r.measuring) st.classList.add("old");
    const rest = cell(tr, r.resync ? `with resync ${r.resync.pct}%${r.longest ? `, longest together ${r.longest} s` : ""}` : "", r.resync?.moved ?? "", "frames together when the model is put back on the original after each split; a sealed run's pictures aren't checked");
    rest.colSpan = 3;
  }
  // How many of the game's tests are presses a person could make (gp clip
  // feasible): a script's one-frame presses prove the model, not that a
  // person can play that way.
  const p = v?.playable;
  if (p) {
    const td = body.insertRow().insertCell();
    td.colSpan = 5;
    td.className = "held-none";
    td.textContent = `A PERSON COULD PLAY: ${p.could} of ${p.measured} of the game's tests, by how long each press is held, how long between two presses and how many a second.`;
    td.title = "the floor: a press of at least 50 ms, at least 50 ms let go between two presses of one control, at most 8 presses a second on one control (gp clip feasible GAME for each clip)";
  }
}

// Progress ---------------------------------------------------------------
//
// The top of the loop's page (owner, loop-page-progress-first): a line for
// each part of the game on its scoreboard, in its order: its name, its
// state (LOCKED with the day the person said yes; READY FOR YOU while its
// confirm row asks them; else the background and the sprites as bars, the
// frames matched of the clip's), and one plain sentence of what is being
// done for it now, from the open rows whose target names the line. A
// number that moved since the page was opened says by how much.

let board = null; // /api/scoreboard/GAME as last read
// Each line's numbers when the page first read them, by name.
const firstSeen = new Map();
let progressDrawn = "";

/** A row's cards (asksNow) by what they wait on: the person's YES, or the
 * runner landing it. */
function cardState(m) {
  const cards = cardsOf(m);
  if (cards.some((a) => !a.ran && a.state === "open")) return "yes";
  if (cards.some((a) => a.ran?.state === "running" || (!a.ran && a.state === "yes"))) return "landing";
  return null;
}

/** N and the word, a plural for any N but 1: "3 fixes", "1 fix". */
const count = (n, one, many) => `${n} ${n === 1 ? one : many}`;

/** The one sentence of what is being done for line `l` now. */
function partSays(l, state) {
  // The scoreboard can come before the quest log: say so, not "nothing".
  if (!rowsRead && state !== "locked") return "Reading what is being done for it.";
  const name = String(l.name ?? "").toLowerCase();
  const open = rows.filter((r) => r.mechanic && r.status !== "done" && r.target_line === name);
  // A row parked in line is worked only when it says so: a worker the
  // runner left on it isn't working it (every game row parked while the
  // game's work is held read as being worked on).
  const busy = (r) => (r.status === "in line" ? false : worked(r));
  const rest = open.filter((r) => !busy(r));
  const working = open.length - rest.length;
  const yes = rest.filter((r) => cardState(r.mechanic) === "yes").length;
  const landing = rest.filter((r) => cardState(r.mechanic) === "landing").length;
  const after = rest.filter((r) => !cardState(r.mechanic));
  const measuring = after.filter((r) => r.awaiting_measure).length;
  const idle = after.filter((r) => !r.awaiting_measure);
  // Only a row up next waits for an agent; one in line is parked, and one
  // asking the person waits for them.
  const parked = idle.filter((r) => r.status === "in line").length;
  const asking = idle.filter((r) => r.status === "asking you").length;
  const waiting = idle.length - parked - asking;
  const parts = [];
  if (working) parts.push(`${count(working, "fix is", "fixes are")} being worked on`);
  if (yes) parts.push(`${count(yes, "fix waits", "fixes wait")} for your YES`);
  if (landing) parts.push(`${count(landing, "fix is", "fixes are")} landing`);
  if (measuring) parts.push(`${count(measuring, "fix has", "fixes have")} landed and ${measuring === 1 ? "is" : "are"} being measured`);
  if (waiting) parts.push(`${count(waiting, "fix waits", "fixes wait")} for an agent`);
  if (asking) parts.push(`${count(asking, "fix asks", "fixes ask")} you to look`);
  if (parked) parts.push(`${count(parked, "fix is", "fixes are")} parked`);
  if (parts.length) return `${parts.join(", ")}.`.replace(/^./, (c) => c.toUpperCase());
  if (state === "locked") return "You said it looks right, so no change can make it look worse.";
  if (state === "ready") return "It measures near full: watch it beside the original and say if it looks right.";
  if (l.measuring) return "Being measured now.";
  return "Nothing is being done for it right now.";
}

/** A bar: what it measures, the frames matched of the total, and how far
 * it moved since the page was opened. */
function bar(label, x, since) {
  const box = el("div", "pbar");
  box.append(el("span", "pbar-label", label));
  const track = el("span", "pbar-track");
  const fill = el("span", "pbar-fill");
  const share = x && x.total ? x.matched / x.total : 0;
  fill.style.width = `${(share * 100).toFixed(1)}%`;
  if (x && x.total && x.matched >= x.total) fill.classList.add("full");
  track.append(fill);
  box.append(track, el("span", "pbar-n", x ? `${x.matched} of ${x.total} frames` : "not measured yet"));
  if (x && typeof since === "number" && x.matched !== since) {
    const d = x.matched - since;
    box.append(el("span", `pmoved ${d > 0 ? "up" : "down"}`, `${d > 0 ? "+" : ""}${d} since you opened this page`));
  }
  return box;
}

function drawProgress() {
  if (!LOOP_PAGE) return;
  const list = $("parts");
  const none = $("parts-none");
  const lines = board?.lines ?? [];
  for (const l of lines) {
    if (!firstSeen.has(l.name) && (l.background || l.sprites || l.own)) {
      firstSeen.set(l.name, { background: l.background?.matched, sprites: l.sprites?.matched, own: l.own?.matched });
    }
  }
  const of = (l) => {
    const confirm = rows.find((r) => r.mechanic === l.confirm_row && r.status === "asking you");
    const state = l.locked ? "locked" : confirm ? "ready" : "measure";
    return { l, state, confirm, says: partSays(l, state) };
  };
  const parts = lines.map(of);
  const key = JSON.stringify([board?.error ?? null, parts.map((p) => [p.l, p.state, p.says]), [...firstSeen]]);
  if (key === progressDrawn) return;
  progressDrawn = key;
  list.textContent = "";
  none.hidden = !(board?.error || !lines.length);
  // No answer yet is not "no scoreboard": that is said only once an answer
  // came with no lines.
  none.textContent = !board
    ? "Reading the game's progress."
    : board.error
      ? `The scoreboard can't be read: ${board.error}`
      : "This game has no scoreboard yet: its parts show here once it has one.";
  for (const { l, state, confirm, says } of parts) {
    const li = el("li", `row part part-${state}`);
    const head = el("div", "phead");
    const name = String(l.name ?? "").replace(/^./, (c) => c.toUpperCase());
    head.append(el("span", "pname", name));
    if (state === "locked") {
      head.append(el("span", "pstate plocked", `LOCKED ${l.locked.day ?? ""}`.trim()));
    } else if (state === "ready") {
      const b = el("button", "btn s primary pstate pready", "READY FOR YOU");
      b.type = "button";
      b.title = "It measures near full: it waits for you in YOUR TURN, below";
      b.addEventListener("click", (e) => {
        e.currentTarget.blur();
        turnFocus = confirm.mechanic;
        turnDrawn = "";
        drawYourTurn();
        $("your-turn").scrollIntoView({ behavior: "smooth", block: "start" });
      });
      head.append(b);
    }
    li.append(head);
    if (state !== "locked") {
      const seen = firstSeen.get(l.name) ?? {};
      const bars = el("div", "pbars");
      if (l.own_draws) bars.append(bar("ON ITS OWN", l.own, seen.own));
      else bars.append(bar("BACKGROUND", l.background, seen.background), bar("SPRITES", l.sprites, seen.sprites));
      if (l.stale || l.measuring) bars.classList.add("old");
      bars.title = l.measuring ? "Being measured now" : l.stale ? "Out of date: measured again soon" : l.measured_ms ? `Measured ${ago(l.measured_ms)}` : "";
      li.append(bars);
    }
    li.append(el("div", "psays", says));
    list.append(li);
  }
}

// What the agents are doing: the quest log, the steps, the workers and the
// clips, folded under one heading with counts. Open, it doesn't redraw or
// reorder while the person reads it (the pointer on it) or types in it,
// and catches up once they move away.

/** Whether the person reads or types in WHAT THE AGENTS ARE DOING. */
function agentsHeld() {
  const d = $("agents");
  if (!LOOP_PAGE || !d?.open) return false;
  const f = document.activeElement;
  return d.matches(":hover") || (!!f && f !== d && d.contains(f) && f.tagName !== "SUMMARY");
}

function openAgents(on) {
  const d = $("agents");
  if (d) d.open = on;
}

/** The heading's counts: rows in work, rows waiting, rows done today. */
function drawAgentsHead() {
  if (!LOOP_PAGE) return;
  const open = rows.filter((r) => r.mechanic && !String(r.mechanic).startsWith("sealed") && r.status !== "done");
  const working = open.filter((r) => worked(r)).length;
  const waiting = open.length - working;
  const midnight = new Date().setHours(0, 0, 0, 0);
  const done = (board?.done_ms ?? []).filter((t) => t >= midnight).length;
  const text = `(${working} in work, ${waiting} waiting, ${done} done today)`;
  if ($("agents-counts").textContent !== text) $("agents-counts").textContent = text;
}

/** The lists drawn again once the person moved away from them. */
function agentsCatchUp() {
  if (agentsHeld()) return;
  $("agents-held").hidden = true;
  drawQueue();
  drawClips();
  stepsDrawn = "";
  workersDrawn = "";
  void refreshSteps();
}

if (LOOP_PAGE) {
  const d = $("agents");
  try { d.open = localStorage.getItem("gp-agents-open") === "1"; } catch (e) { /* no storage */ }
  d.addEventListener("toggle", () => {
    try { localStorage.setItem("gp-agents-open", d.open ? "1" : ""); } catch (e) { /* no storage */ }
    if (d.open) agentsCatchUp();
  });
  d.addEventListener("pointerleave", () => setTimeout(agentsCatchUp, 0));
  d.addEventListener("focusout", () => setTimeout(agentsCatchUp, 0));
}

async function refreshSteps() {
  // One ask at a time: the page looks every 3 s, and an answer that takes
  // longer had the next asks pile up behind it, each one worked out in
  // full by gp serve (GitHub issue 230).
  if (stepsWriting || stepsAsking) return;
  let v = null;
  stepsAsking = true;
  try {
    const r = await fetch("/api/steps");
    if (r.ok) v = await r.json();
  } catch (e) { /* the next look */ } finally { stepsAsking = false; }
  if (!v) return;
  openSteps = v.open ?? [];
  loopNow = v;
  drawWorkers(v);
  drawQueue();
  drawNowWork();
  drawYourTurn();
  drawProgress();
  const key = JSON.stringify([v.halted?.id ?? null, (v.open ?? []).map((s) => [s.id, s.waits ?? null])]);
  if (key === stepsDrawn || agentsHeld()) return;
  stepsDrawn = key;
  const halt = $("halt");
  halt.hidden = !v.halted;
  halt.textContent = v.halted?.says ?? "";
  const list = $("steps");
  // Cards opened stay open when the steps are drawn again.
  const opened = new Set([...list.querySelectorAll("li.expanded[data-step]")].map((li) => li.dataset.step));
  list.textContent = "";
  const WHO = { person: "YOU", agent: "YOUR AGENT", tools: "THE TOOLS" };
  const game = session?.game ?? "";
  const mine = (v.open ?? []).filter((s) => !game || (s.touches ?? []).some((t) => t === `game:${game}` || t.startsWith(`row:${game}/`)) || s.subject === game);
  for (const s of mine) {
    // A small card: who, the row it is for and one line of what; a click
    // shows all its words, its id, OPEN THE ROW and OBJECT TO THIS STEP.
    const li = el("li", "row scard");
    li.dataset.step = s.id;
    const row = (s.touches ?? []).find((t) => t.startsWith(`row:${game}/`))?.slice(`row:${game}/`.length) ?? null;
    const head = el("div", "shead");
    head.append(el("span", `tag swho swho-${s.who}`, WHO[s.who] ?? (s.who ?? "").toUpperCase()));
    if (row) {
      const name = el("span", "srow", cardTitle(row));
      name.title = row;
      head.append(name);
    }
    li.append(head);
    const says = String(s.says ?? "");
    // "Work on ROW: WORDS" says the row twice beside its title: the words.
    const lead = `Work on ${row ?? ""}`;
    const rest = row && says.startsWith(lead) ? says.slice(lead.length).replace(/^[.:]\s*/, "") : says;
    li.append(el("div", "ssays", cardLine(rest || "Work on it.")));
    // A row a live worker holds back says which, and what it holds.
    if (s.waits) li.append(el("div", "swaits", s.waits));
    const more = el("div", "smore");
    more.append(el("div", "sfull", says), el("div", "sid", `step ${s.id}`));
    const acts = el("div", "sacts");
    if (row) {
      const open = el("button", "btn s quiet sopen", "OPEN THE ROW");
      open.type = "button";
      open.title = `Opens ${row} in the quest log: nothing changes`;
      open.addEventListener("click", (e) => { e.stopPropagation(); toQuestLog(row); });
      acts.append(open);
    }
    li.classList.toggle("expanded", opened.has(s.id));
    li.title = "Click: show or hide the rest";
    li.addEventListener("click", (e) => {
      if (e.target.closest("form, button")) return;
      li.classList.toggle("expanded");
    });
    const b = el("button", "btn s danger swrong", "OBJECT TO THIS STEP");
    b.type = "button";
    b.title = "Say why this step is wrong: the loop halts until a change to the tool fixes the rule";
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      if (li.querySelector("form")) return;
      stepsWriting = true;
      const f = el("form");
      const why = el("input", "field");
      why.placeholder = "What is wrong with this step?";
      why.setAttribute("aria-label", "What is wrong with this step");
      const send = el("button", "btn s danger", "HALT THE LOOP");
      send.type = "submit";
      send.title = "Halts the loop with your reason: no step starts until a change to the tool that names your objection lands";
      const keep = el("button", "btn s", "NO, LEAVE IT");
      keep.type = "button";
      keep.title = "Closes this box: the step stays as it is and the loop goes on. Nothing is sent";
      keep.addEventListener("click", () => { f.remove(); stepsWriting = false; });
      f.addEventListener("submit", async (e) => {
        e.preventDefault();
        if (!why.value.trim()) { why.focus(); return; }
        send.disabled = true;
        try {
          await api(`/api/steps/${encodeURIComponent(s.id)}/wrong`, { why: why.value });
          note("The loop is halted: no step starts until a change to the tool that names your objection lands.", 8000);
        } catch (err) { fault(`It didn't save: ${err.message ?? err}`, 8000); }
        stepsWriting = false;
        stepsDrawn = "";
        void refreshSteps();
      });
      f.append(why, send, keep);
      more.append(f);
      why.focus();
    });
    acts.append(b);
    more.append(acts);
    li.append(more);
    list.append(li);
  }
  if (mine.length === 0 && !v.halted) list.append(el("li", "row", "Nothing open for this game."));
  drawNowLoop(v);
}

// The runner's workers (serve/runner.rs): each with its step, its state
// and its last log line, and STOP while it works.
const LIVE = ["working", "attempting", "waiting for a yes", "retrying"];
let workersDrawn = "";
function drawWorkers(v) {
  const shown = (v.workers ?? []).filter((w, i) => LIVE.includes(w.state) || i < 5);
  const key = JSON.stringify([v.runner?.says, shown.map((w) => [w.step?.id, w.state, w.last, w.why])]);
  if (key === workersDrawn || agentsHeld()) return;
  workersDrawn = key;
  $("runner").textContent = [v.runner?.says, v.runner?.spending ? `Spending: ${v.runner.spending}.` : ""].filter(Boolean).join(" ");
  const list = $("workers");
  list.textContent = "";
  for (const w of shown) {
    const live = LIVE.includes(w.state);
    const li = el("li", live ? "row live" : "row");
    li.append(el("span", "tag wstate", (w.state ?? "").toUpperCase()));
    const st = w.step ?? {};
    li.append(el("span", "wsays", st.subject ? `${st.subject}: ${st.says}` : st.says ?? ""));
    li.append(el("span", "sid", st.id ?? ""));
    if (live) {
      const b = el("button", "btn s danger wstop", "STOP");
      b.type = "button";
      b.title = "Stop this worker and what it started";
      b.addEventListener("click", async () => {
        b.disabled = true;
        try { await api(`/api/loop/workers/${encodeURIComponent(st.id)}/stop`, {}); }
        catch (err) { fault(`It didn't stop: ${err.message ?? err}`, 8000); }
        workersDrawn = "";
        void refreshSteps();
      });
      li.append(b);
    }
    const last = [w.why, w.last].filter(Boolean).join(". ");
    if (last) li.append(el("span", "wlast", last));
    list.append(li);
  }
}

// What is shown, and the agent's asks -----------------------------------

function setView(v, by = "person") {
  if (!["side", "top", "diff", "solo"].includes(v)) return;
  if (alone) v = "solo";
  const was = show.view;
  // A video is of one view: another ends it, kept.
  if (video && v !== was) void stopVideo("The view changed: your video ended there.");
  show.view = v;
  // Live, the model alone plays from its own start and beside the
  // original it follows the original's presses: a change starts it again.
  if (mode === "live" && model.ready && (was === "solo") !== (v === "solo")) {
    model.say = "THE MODEL IS STARTING";
    // The model alone plays with the person's settings and beside the
    // original it is the model as written: with switches kept, going to or
    // from MODEL ONLY loads the model again in the right one. Before, the
    // switches a person had kept only took after the settings screen
    // itself started the model again.
    if (profileName() !== "retro") void loadModel();
    else void startModel(++model.token);
  }
  $("record").disabled = mode !== "live" || sending;
  show.by = by;
  for (const b of document.querySelectorAll("#views button")) b.classList.toggle("on", b.dataset.view === v);
  $("opacity-pick").hidden = v !== "top";
  fitKey = "";
  keep();
}
function setOpacity(o, by = "person") {
  show.opacity = Math.min(1, Math.max(0, Number(o)));
  show.by = by;
  $("opacity").value = String(Math.round(show.opacity * 100));
  $("opacity-at").textContent = `${Math.round(show.opacity * 100)}%`;
  keep();
}
/** The model drawn in the game's own pictures or a theme: at once, no restart. */
function setPictures(p, by = "person") {
  const sel = $("pictures");
  if (![...sel.options].some((o) => o.value === p) && !(p in themeTimes && addPictures([p]))) {
    note(`No theme ${p} for this game.`);
    return false;
  }
  show.pictures = p;
  show.by = by;
  sel.value = p;
  themeReset(themeShown);
  // The model's page lists the themes as it opens: one the server offered
  // only since (a row naming its folder) needs the page opened again.
  if (p !== "game" && !modelLooks.has(p)) void loadModel(`The theme ${p}.`);
  else modelPost({ gp: "theme", id: p === "game" ? "original" : p });
  keep();
  return true;
}

/** The themes the model's page was opened with (api/screen's, then). */
let modelLooks = new Set();

/** Adds to PICTURES each theme it hasn't got; true when one was added. */
function addPictures(ids) {
  const sel = $("pictures");
  let added = false;
  for (const id of ids) {
    if (id === "game" || [...sel.options].some((o) => o.value === id)) continue;
    const o = document.createElement("option");
    o.value = id;
    o.textContent = `THEME: ${id.toUpperCase()}`;
    sel.append(o);
    added = true;
  }
  return added;
}

function keep() {
  try { localStorage.setItem("gp-screen", JSON.stringify({ view: show.view, opacity: show.opacity, pictures: show.pictures })); } catch (e) { /* not kept */ }
}

/** The picture of the screen an ask of the agent's wants (screen_show's
 *  picture: true): the original and the model side by side, as one PNG
 *  data address; null when a canvas can't be read. */
let snapWanted = false;
function snapshot() {
  const a = $("a"), b = $("b");
  if (!a || !b) return null;
  try {
    const c = document.createElement("canvas");
    c.width = a.width + 8 + b.width;
    c.height = Math.max(a.height, b.height);
    const g = c.getContext("2d");
    g.drawImage(a, 0, 0);
    g.drawImage(b, a.width + 8, 0);
    return c.toDataURL("image/png");
  } catch (e) {
    console.error(e);
    return null;
  }
}

/** Says what the screen shows (POST api/screen), for screen_show. */
let lastReport = 0;
function report() {
  lastReport = performance.now();
  const frame = snapWanted ? snapshot() : null;
  snapWanted = false;
  const v = {
    applied, by: show.by, mode, view: show.view, opacity: show.opacity, pictures: show.pictures,
    clip: clip?.n ?? null, mechanic: clip?.mechanic ?? null, frame: clip ? clip.f : null,
    work_clip: clip?.work ?? null, follow: follow.on,
    playing: clip ? clip.playing : mode === "live", recording: !!recording, error: askError,
    model: model.on ? "showing" : "starting",
    // The gate card whose change the model plays (its ask id), or null
    // for main's model.
    model_ask: model.ask,
    // How the model took the original's random draws: taken of the
    // script's, and the first desync; null while it rolls its own.
    draws: model.draws,
    // The model's own word on where it stands: the step it is at, of how
    // many it was given, and on a clip the step the page asked for there;
    // its last error. A model that stays at one step while the clip plays
    // on, or that throws, is read here (gp-mcp's screen.rs says it in words).
    model_step: model.at,
    model_steps: model.of,
    model_asked: clip && model.on ? modelStepAt(clip, clip.f) : null,
    model_error: model.error,
    // The sound as this browser has it: the context's state, the loudest
    // sample sent to the speakers since the last report, whether the
    // settings screen's Sound line is on, and the browser. A person who
    // hears nothing is read here, since no other machine has their browser.
    sound: { ...audioKeep.heard(), on: soundOn(), pads: [...(navigator.getGamepads?.() ?? [])].filter((g) => g?.connected).length, browser: navigator.userAgent },
  };
  if (frame) v.frame_png = frame;
  void api("api/screen", v).catch(() => undefined);
}

/** Applies an ask of the agent's: only the parts it set. */
async function applyAsk(a) {
  applied = a.seq;
  askError = null;
  if (a.snapshot) snapWanted = true;
  if (a.view) setView(a.view, "agent");
  if (typeof a.opacity === "number") setOpacity(a.opacity, "agent");
  if (a.pictures) setPictures(a.pictures, "agent");
  show.by = "agent";
  try {
    if ("clip" in a && a.clip === null) backToLive();
    else if (typeof a.clip === "number") {
      agentHeldUntil = performance.now() + AGENT_HOLD_MS;
      await openClip(a.clip, a.mechanic, a.frame ?? 0);
    }
    else if (typeof a.frame === "number" && clip) seekClip(a.frame, true);
  } catch (e) {
    console.error(e);
    askError = String(e.message ?? e);
    // A clip that failed half way: back to live play.
    if (mode === "clip" && !clip) backToLive();
    fault(`Couldn't show what your agent asked: ${e.message ?? e}`, 15000);
  }
  show.by = "agent";
  report();
}

// A theme's newest file time, from the server: a change reloads the model
// in the theme as it is now.
let themeTimes = {};
const themeShown = themeWatch();
let asking = false;
async function poll() {
  if (asking) return;
  asking = true;
  try {
    const s = await api("api/screen");
    themeTimes = s.themes ?? {};
    addPictures(Object.keys(themeTimes));
    const a = s.ask;
    // A video recording keeps the screen as it is: the ask waits for its end.
    if (a && typeof a.seq === "number" && a.seq > applied && !video) await applyAsk(a);
    void followWork(s.work);
    const t = themeTimes[show.pictures];
    // A changed theme is shown once its change has settled
    // (theme-change.js), and a clip keeps the frame it was on: a theme
    // being made no longer starts the model again on each file it writes
    // (GitHub issue 90).
    if (show.pictures !== "game" && themeChanged(themeShown, t, performance.now())) {
      const at = mode === "clip" && clip ? clip.f : null;
      note(`The theme ${show.pictures} changed: showing it again.`, 8000);
      void loadModel(`The theme ${show.pictures} as it is now.`).then(() => {
        if (at !== null && mode === "clip" && clip) seekClip(at, true);
      });
    }
  } catch (e) { /* the next poll */ }
  finally { asking = false; }
  if (performance.now() - lastReport > 5000) report();
}

// The model changed: built again by itself, the old build playing until
// the new one is ready, then swapped in where the screen is.
let building = null; // seconds, while a build runs
let buildAskedAt = 0;
/** A game that is still gp's starter: its title and that nothing is made
 * yet, where it would play, and NEW beside its name. From the game's
 * first change the screen shows the game. */
let newGame = null;
function drawNewGame(is) {
  if (is === newGame) return;
  newGame = is;
  const name = session?.game ?? URL_GAME ?? "";
  document.body.classList.toggle("new-game", is);
  document.body.dataset.newGame = is ? "1" : "";
  $("new-game").hidden = !is;
  $("new-game-title").textContent = gameTitle ?? name.replaceAll("_", " ").toUpperCase();
  $("title").textContent = is ? `${name} · NEW` : name;
}

async function watchBuild() {
  let st;
  try { st = await api("api/rebuild/status"); } catch (e) { return; }
  drawNewGame(Boolean(st.starter));
  if (!st.built) return;
  building = st.building;
  if (st.stale && st.building === null && performance.now() - buildAskedAt > (st.error ? 60000 : 5000)) {
    buildAskedAt = performance.now();
    await api("api/rebuild/build", {}).catch((e) => fault(`The model couldn't be built again: ${e.message ?? e}`, 8000));
    return;
  }
  // A gate card's change on the screen is kept: main's new build shows
  // once the screen is back on main's model.
  if (!model.ask && st.building === null && st.build && model.build && st.build !== model.build && model.ready) {
    model.build = st.build;
    await loadModel("The new version of the model is showing.", modelPlace());
  }
  if (st.error && st.building === null && st.stale) fault(`The new model didn't build: ${st.error.split("\n").pop()}`, 8000);
}

// The game's folder as a working copy (GitHub issue 352): an agent changes
// its files, the build above shows the change, and nothing is committed
// until the person says so here.
let workingDrawn = "";
async function watchWorking() {
  let v;
  try { v = await api("api/rebuild/working"); } catch (e) { return; }
  drawWorkingBox(v);
}
function drawWorkingBox({ working, jobs }) {
  const box = $("working");
  const pressed = Object.values(jobs).some((j) => j.state !== "never");
  box.hidden = !working?.differs && !working?.error && !pressed;
  const key = JSON.stringify([working, jobs]);
  if (key === workingDrawn) return;
  workingDrawn = key;
  box.textContent = "";
  const act = (label, about, which, cls) => {
    const running = jobs[which]?.state === "running";
    const b = el("button", cls, running ? `${label}: RUNNING` : label);
    b.type = "button";
    b.title = about;
    b.dataset.act = which;
    b.disabled = Object.values(jobs).some((j) => j.state === "running");
    b.addEventListener("click", async () => {
      b.blur();
      try { drawWorkingBox(await api(`api/rebuild/working/${which}`, {})); } catch (e) { note(`${label} didn't work: ${e.message ?? e}`, 8000); }
    });
    return b;
  };
  drawWorking(box, working, jobs, act, ago);
}

/** The usual line under the screens. */
function usualLine() {
  if (performance.now() < lineUntil) return;
  if (building !== null) { line(`The model changed: building the new version, ${Math.round(building)} s. The old one shows until it is ready.`); return; }
  if (sending) return;
  if (mode === "clip") { line(""); return; }
  if (alone) { line(model.on ? "Playing the game from its start." : ""); return; }
  if (show.view === "solo") { line(model.on ? "Playing the model alone, from its own start." : ""); return; }
  line(recording ? "Recording. Press RECORD again (or R) to send it to your agent." : model.on ? "Playing live: the model follows your presses." : "");
}

// The loop -------------------------------------------------------------

let acc = 0, last = performance.now();
function frame(now) {
  // A game frame's length: the game's own, or longer when the person plays
  // it slowed (CONTROLS' TIMING's GAME SPEED). A clip plays at its own.
  const step = (1000 / FPS) * (mode === "live" ? 100 / speed : 1);
  const take = (t) => (controls ? controls.take(t, performance.now()) : 0);
  acc = Math.min(acc + (now - last), step * 4);
  last = now;
  // Pointing: the game holds where the person paused it.
  if (pointing) acc = 0;
  try {
    while (acc >= step) {
      acc -= step;
      if (mode === "live" && show.view === "solo") {
        // The model alone takes every frame; the original holds. While a
        // scene plays the game holds too, and after it a button held
        // since then is kept from the game until let go.
        const pad = scenes.buttons(take(now - acc));
        if (pad !== null && model.on && model.free && !settingsScreen.open) model.queue.push(pad);
      } else if (mode === "live") {
        // The buttons at this game frame's own time, not at whatever
        // moment the browser ran it: a late frame's catch-up steps each
        // read their own.
        const pad = take(now - acc);
        if (pad) lastPlay = now;
        // The model takes the frames the original read the pad on; while
        // it starts they wait in the queue. Their draws go with them.
        const read = player.step(0, pad);
        liveDraws(read);
        if (read) model.queue.push(pad);
      } else if (clip?.playing) {
        // A followed refine's window loops; any other clip loops whole.
        const [lo, hi] = clip.loop ?? [0, clip.frames - 1];
        seekClip(clip.f + 1 > hi || clip.f < lo ? lo : clip.f + 1, true);
      }
    }
    // A scene playing: the frame paints its next frame, given the keys
    // pressed since the last and the buttons held, which end it.
    const sceneFrame = scenes.frameMessage(controls?.now() ?? 0);
    if (sceneFrame) modelPost(sceneFrame);
    askForSound();
    audioKeep.listen();
    // A controller's button while the screen follows the work.
    if (mode === "clip" && clip?.work && controls?.padBits()) personPressed();
    if (mode === "live" && show.view === "solo" && controls?.now()) lastPlay = now;
    // The settings screen from a controller: the right stick's press opens
    // it, and while it is open the d-pad, A and B are its keys.
    if (settingsCan() || settingsScreen.open) {
      const keys = settingsPadKeys();
      if (settingsScreen.open) for (const key of keys) modelPost({ gp: "settings", key });
      else if (keys.includes("open")) openSettings();
    }
    if (mode === "live") {
      const n = draws.live;
      const more = n && n.base !== null && n.lines.length ? n.lines.join("") : undefined;
      if (model.on && (model.queue.length || more !== undefined)) {
        if (more !== undefined) n.lines = [];
        modelPost({ gp: "push", text: "gp-frames 1\n" + model.queue.map(framesLine).join("\n") + "\n", draws: more });
        model.queue = [];
      }
      if (show.view !== "solo") putOriginal(0);
    }
    const have = grabModel();
    drawPair(have);
    drawPointBox();
    if (video) {
      video.draw();
      if (now - videoSaying > 500) { videoSaying = now; videoButton(); }
    }
    drawSpriteBoxes();
    usualLine();
    showLastPress();
    document.body.dataset.frame = String(mode === "live" ? player.frame(0) : clip?.f ?? 0);
    document.body.dataset.model = model.on ? "on" : "off";
    // The scene the model plays, for the checks.
    document.body.dataset.scene = scenes.playing ?? "";
  } catch (e) {
    line(String(e));
  }
  requestAnimationFrame(frame);
}

// Keys and buttons -----------------------------------------------------

window.addEventListener("keydown", (e) => {
  // The pose workspace and the pending page play no game: every key is
  // the page's own.
  if (POSE_PAGE || PENDING_PAGE) return;
  // Typing to the agent: the keys are the box's.
  if (e.target?.id === "tell-text") {
    if (e.code === "Escape") e.target.blur();
    return;
  }
  // Typing in any box (a field, a list, a text box such as the pose
  // editor's prompt) keeps its keys; owner 2026-11-29: typing in the
  // prompt box lost the game's keys.
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || e.target instanceof HTMLTextAreaElement) {
    if (e.code !== "Escape") return;
  }
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  // Pointing: Esc puts it away, and no key plays while the game holds.
  if (pointing) {
    if (e.target?.id === "point-text" && e.code !== "Escape") return;
    if (e.code === "Escape") { e.preventDefault(); stopPointing(); return; }
    if (e.code === POINT_KEY && !e.repeat) { e.preventDefault(); stopPointing(); return; }
    if (gameKey(e.code)) e.preventDefault();
    return;
  }
  // T: point and tell, unless the game plays on it.
  if (e.code === POINT_KEY && !gameKey(e.code) && !scenes.playing && !settingsScreen.open) {
    e.preventDefault();
    if (!e.repeat) startPointing();
    return;
  }
  // A scene playing: any key ends it once its calm is over (the model's
  // frame decides), and none is the page's or opens the settings.
  if (scenes.playing) {
    e.preventDefault();
    if (!e.repeat) scenes.key();
    controls?.keyDown(e.code, e.timeStamp);
    return;
  }
  // The game's settings screen: while it is open its keys go to it and
  // nothing else; F1 opens it.
  if (settingsScreen.open) {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!e.repeat && SETTINGS_KEYS[e.code]) modelPost({ gp: "settings", key: SETTINGS_KEYS[e.code] });
    return;
  }
  if (e.code === "F1") { e.preventDefault(); if (!e.repeat) openSettings(); return; }
  // F: full screen; V: RECORD VIDEO. A game that plays on them keeps them.
  if (e.code === FULL_KEY && !gameKey(e.code)) {
    e.preventDefault();
    if (!e.repeat) toggleFullScreen();
    return;
  }
  if (e.code === VIDEO_KEY && !gameKey(e.code)) {
    e.preventDefault();
    if (!e.repeat) { if (video) void stopVideo(); else startVideoRecording(); }
    return;
  }
  if (e.code === "KeyR" && !e.repeat) {
    e.preventDefault();
    // Following the work, R takes the screen back and records.
    if (mode === "clip" && clip?.work) personPressed();
    if (mode !== "live") return;
    if (recording) void stopRecording(true); else startRecording();
    return;
  }
  // Following the work, a game button other than the clip's own keys
  // (Esc, Space, Enter, Left, Right) goes back to playing.
  const clipKeys = ["Escape", "Space", "Enter", "ArrowLeft", "ArrowRight"];
  if (mode === "clip" && clip?.work && !clipKeys.includes(e.code) && gameKey(e.code)) {
    e.preventDefault();
    personPressed();
    controls?.keyDown(e.code, e.timeStamp);
    return;
  }
  if (mode === "clip") {
    // Stepping or pausing a followed clip: the person is looking at it.
    if (clip?.work && e.code !== "Escape") show.by = "person";
    if (e.code === "Escape") { e.preventDefault(); show.by = "person"; backToLive(); drawClips(); }
    else if (e.code === "Space" || e.code === "Enter") { e.preventDefault(); if (!e.repeat) playClip(!clip?.playing); }
    else if (e.code === "ArrowLeft" || e.code === "ArrowRight") { e.preventDefault(); if (clip) clip.held = true; playClip(false); seekClip((clip?.f ?? 0) + (e.code === "ArrowLeft" ? -1 : 1)); }
    return;
  }
  if (gameKey(e.code)) e.preventDefault();
  controls?.keyDown(e.code, e.timeStamp);
}, { capture: true });
window.addEventListener("keyup", (e) => controls?.keyUp(e.code, e.timeStamp));
window.addEventListener("blur", () => controls?.clearKeys());

function wire() {
  for (const b of document.querySelectorAll("#views button")) {
    b.addEventListener("click", () => { b.blur(); setView(b.dataset.view); report(); });
  }
  $("opacity").addEventListener("input", (e) => setOpacity(Number(e.target.value) / 100));
  $("opacity").addEventListener("change", (e) => { e.target.blur(); report(); });
  $("pictures").addEventListener("change", (e) => { e.target.blur(); if (setPictures(e.target.value)) report(); });
  $("record").addEventListener("click", (e) => {
    e.currentTarget.blur();
    if (recording) void stopRecording(true); else startRecording();
  });
  $("record-video").addEventListener("click", (e) => {
    e.currentTarget.blur();
    if (video) void stopVideo(); else startVideoRecording();
  });
  $("full-screen").addEventListener("click", (e) => { e.currentTarget.blur(); toggleFullScreen(); });
  $("record-seal").addEventListener("click", (e) => {
    e.currentTarget.blur();
    if (recording) void stopRecording(true, true);
  });
  wirePointing();
  $("clip-play").addEventListener("click", (e) => { e.currentTarget.blur(); playClip(!clip?.playing); });
  $("clip-scrub").addEventListener("input", (e) => { if (clip) clip.held = true; playClip(false); seekClip(Number(e.target.value), true); });
  $("clip-scrub").addEventListener("change", (e) => { e.target.blur(); show.by = "person"; report(); });
  $("clip-live").addEventListener("click", (e) => { e.currentTarget.blur(); show.by = "person"; backToLive(); drawClips(); });
  $("clip-runs").addEventListener("click", (e) => { e.currentTarget.blur(); showSpriteRuns(!sprites.open); });
  $("clip-diff-prev").addEventListener("click", (e) => { e.currentTarget.blur(); jumpDiff(-1); });
  $("clip-diff-next").addEventListener("click", (e) => { e.currentTarget.blur(); jumpDiff(1); });
  $("clip-strip").addEventListener("click", (e) => {
    if (!clip) return;
    const r = e.currentTarget.getBoundingClientRect();
    holdClip(frameAt(e.clientX - r.left, r.width, clip.frames));
  });
  // BEFORE: main's model at the card's clip; AFTER: the card's change again.
  $("clip-before").addEventListener("click", (e) => {
    e.currentTarget.blur();
    if (!model.card || mode !== "clip") return;
    show.by = "person";
    useModel(model.ask ? null : model.card);
    void loadModel(model.ask ? "The model after this change, as the card would land it." : "Main's model, before this change.");
  });
  $("follow-on").addEventListener("click", (e) => { e.currentTarget.blur(); setFollow(!follow.on); report(); });
  // The quest log's box: Enter (NEW ITEM) makes a new item; SEND comments.
  $("tell").addEventListener("submit", (e) => { e.preventDefault(); void newRow(); });
  $("tell-send").addEventListener("click", (e) => { e.currentTarget.blur(); void tell(e); });
  holdWhilePressed($("queue"));
  holdWhilePressed($("clips"));
}

async function setUpPictures() {
  let themes = [];
  try { themes = (await api("rebuild/themes/index.json")).themes ?? []; } catch (e) { /* the game's own only */ }
  addPictures(themes.map((t) => t.id));
  modelLooks = new Set(themes.map((t) => t.id));
}

async function main() {
  wire();
  // PENDING in the header: the pending page of the theme the address
  // names, else of the pictures shown.
  wirePending(() => {
    const q = new URLSearchParams(location.search).get("look");
    if (q && q !== "game") return q;
    const p = $("pictures")?.value;
    return p && p !== "game" && p !== "original" ? p : "";
  });
  if (PENDING_PAGE) {
    session = await api("api/session").catch(() => null);
    startPending({ theme: pendingRoute(location.search).look, game: session?.game ?? "" });
    return;
  }
  if (POSE_PAGE) {
    session = await api("api/session").catch(() => null);
    $("title").textContent = `${session?.game ?? ""} POSES`;
    return;
  }
  // PROGRESS first (progress-shows-at-once): it says it is reading until
  // the scoreboard's first answer, asked for now, while the player, the
  // ROM and the session load.
  if (LOOP_PAGE) {
    drawProgress();
    void refreshScoreboard();
    setInterval(() => { if (!document.hidden) void refreshScoreboard(); }, 20000);
  }
  line("Loading the game.");
  const r = await fetch("rom");
  if (!r.ok) throw new Error(`the ROM: ${await r.text()}`);
  rom = new Uint8Array(await r.arrayBuffer());
  alone = rom.length === 0;
  document.body.dataset.alone = alone ? "1" : "";
  player = alone ? noOriginal() : await NesPlayer.load("gp_play.wasm");
  // The model's frame sounds an arcade model through the board from the
  // ROM this page holds (preview.js asks parent.__gpRom).
  window.__gpRom = () => rom;
  if (player.x.gp_sets_load) {
    const sets = await fetch("roms.toml");
    if (sets.ok) player.sets(await sets.text());
  }
  player.power(0, rom);
  const info = player.info(0);
  LAYOUT = LAYOUTS[info.platform] ?? LAYOUTS.nes;
  FPS = info.fps ? info.fps[0] / info.fps[1] : LAYOUT.fps;
  W = info.width ?? 256;
  H = info.height ?? 240;
  for (const c of [$("a"), $("b"), offA, offB]) { c.width = W; c.height = H; }
  $("model-frame").style.width = `${W}px`;
  $("model-frame").style.height = `${H}px`;
  $("keys").textContent = LAYOUT.footer;
  controls = await openControls("gp_controls.wasm", info.platform === "arcade" ? "arcade" : "nes", savedInput());
  ownLayout();
  wireInput();
  $("settings-open")?.addEventListener("click", (ev) => { ev.currentTarget.blur(); openSettings(); });
  session = await api("api/session").catch(() => null);
  // The set the page plays live; a clip plays on its own (romFor).
  const sets = await api("api/rom").catch(() => null);
  if (sets?.set) romSet = { set: sets.set, system: (sets.sets ?? []).find((s) => s.id === sets.set)?.system ?? sets.set };
  $("title").textContent = session?.game ?? URL_GAME ?? "";
  if (romSet && session?.game) {
    $("title").textContent = `${session.game} ON ${romSet.set}`;
    $("title").title = "The set the screens play live; a clip plays on the set it was recorded on, named on the clip bar";
  }
  document.title = `${session?.game ?? URL_GAME ?? "Game"} ${LOOP_PAGE ? "loop" : "screen"}`;
  // A new game says so at once, before its starter would show.
  void watchBuild();
  await setUpPictures();
  await refreshLists(true);
  // The loop's page opened at a row (the status line's or a card's link).
  const at = LOOP_PAGE ? new URLSearchParams(location.search).get("row") : null;
  if (at) toQuestLog(at);
  // The view kept in this browser, then the agent's last ask when no page
  // has shown it yet and it is recent (asked before the page opened); one
  // shown already or old is taken as seen.
  try {
    const k = JSON.parse(localStorage.getItem("gp-screen") ?? "null");
    if (k) {
      setView(k.view ?? "side");
      setOpacity(k.opacity ?? 0.5);
      if (k.pictures && [...$("pictures").options].some((o) => o.value === k.pictures)) { show.pictures = k.pictures; $("pictures").value = k.pictures; }
    } else setView("side");
  } catch (e) { setView("side"); }
  if (alone) {
    // One view, so no choice of views to show.
    $("views").style.display = "none";
    $("record").title = `${NO_ORIGINAL}, so there is no clip of one to record. RECORD VIDEO records your play.`;
  }
  // A link's own choice wins (THEMES's SEE IT IN THE GAME opens the model
  // alone in the theme): ?pictures=ID&view=solo.
  const asked = new URLSearchParams(location.search);
  if (asked.get("view")) setView(asked.get("view"));
  if (asked.get("pictures") && [...$("pictures").options].some((o) => o.value === asked.get("pictures"))) {
    show.pictures = asked.get("pictures");
    $("pictures").value = show.pictures;
  }
  setOpacity(show.opacity);
  const first = await api("api/screen").catch(() => null);
  themeTimes = first?.themes ?? {};
  themeReset(themeShown);
  drawFollow();
  const a = first?.ask;
  requestAnimationFrame(frame);
  if (a && typeof a.seq === "number") {
    const unseen = (first?.shown?.applied ?? 0) < a.seq;
    if (unseen && Date.now() - (a.at_ms ?? 0) < 10 * 60 * 1000) await applyAsk(a);
    else applied = a.seq;
  }
  if (mode === "live") await loadModel();
  // A link's own clip (?work=ID&from=A&to=B): the corpus clip ID set up on
  // the screens with frames A to B of it played in a loop, as a card's
  // LOOK AT IT sets one up, for a script that records the screens
  // (scripts/web/demo-record.mjs). The page says when it is up:
  // document.body.dataset.work is the clip's id.
  if (asked.get("work")) {
    const lo = Number(asked.get("from") ?? 0) || 0;
    const hi = Number(asked.get("to") ?? lo) || lo;
    try {
      // &lead=N: the clip from N frames before its start.
      await openWorkClip(asked.get("work"), lo, hi, undefined, Number(asked.get("lead") ?? 0) || 0);
      show.by = "person";
      document.body.dataset.work = asked.get("work");
    } catch (e) { fault(`Couldn't open the clip ${asked.get("work")}: ${e.message ?? e}`, 15000); }
  }
  report();
  setInterval(() => void poll(), 1000);
  setInterval(() => void watchBuild(), 4000);
  if (!LOOP_PAGE) {
    void watchWorking();
    setInterval(() => { if (!document.hidden) void watchWorking(); }, 4000);
  }
  setInterval(() => { if (!document.hidden) void refreshLists(); }, 3000);
  void refreshAsks();
  setInterval(() => { if (!document.hidden) void refreshAsks(); }, 2000);
  void refreshSteps();
  setInterval(() => { if (!document.hidden) void refreshSteps(); }, 3000);
  // The loop's page asked at the start; one with no game in its address
  // asks again now the session names it.
  if (!LOOP_PAGE || !URL_GAME) void refreshScoreboard();
  if (!LOOP_PAGE) setInterval(() => { if (!document.hidden) void refreshScoreboard(); }, 20000);
}

main().catch((e) => {
  const why = e instanceof Error ? e.message : String(e);
  line(`The screen couldn't start: ${why}`);
  document.body.dataset.failed = why;
});
