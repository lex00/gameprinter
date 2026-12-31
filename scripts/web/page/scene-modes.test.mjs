// node --test scripts/web/page/scene-modes.test.mjs
//
// Where a theme's scenes play (scene-play.js's PAGE_MODES, controlScenes
// and screenScenes). On 2026-12-08 the owner played a ported game's theme on the
// screen page (mechanic/screen.html, MODEL ONLY) through the space bar's
// bonus round and watched the attract loop whole, and no credits rolled:
// the screen page runs the model in control mode, where preview.js gave
// the module no scene rules at all, while every check of the credits ran
// on the play page (rebuild/index.html). These tests hold each page a
// person plays the model on to the scenes playing there, and the screen
// page's other modes to none.
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { PAGE_MODES, PAGE_WORDS, SCENE_CALM_MS, controlScenes, pageMode, scenesPlayIn, scenesStart, screenScenes, startScene, stepScene } from "./scene-play.js";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../../..");
const read = (f) => readFileSync(join(root, f), "utf8");
const preview = read("scripts/web/page/preview.js");
const screen = read("mechanic/screen.js");

// The screen page and the model's frame, run together ---------------------
//
// The model's frame is preview.js's control mode as it uses controlScenes;
// the page around is screen.js's loop as it uses screenScenes: a game
// frame's buttons pushed (or held back while a scene plays), one
// scene-frame message for each frame it draws, the keys it counts, and the
// frame's canvas copied to the one the person sees.

const TICK = 1000 / 30;

/** A made-up game module: frame by frame, with the look's start rules
 * given or not, and a rule that fires on frame `fireAt` of a game. */
function fakeModule(fireAt) {
  return { frame: 0, rules: false, due: null, steps: [], step(b) { this.frame += 1; this.steps.push(b); if (this.rules && this.frame === fireAt) this.due = "credits"; } };
}

/** The model's frame (preview.js, control mode): its canvas holds what it
 * painted last. */
function modelFrame(mod, tell) {
  const canvas = { painted: "game 0" };
  let play = null;
  const scenes = controlScenes({
    rules: (on) => { mod.rules = on; },
    due: () => { const d = mod.due; mod.due = null; return d; },
    start: (name, held, byRule) => { play = startScene(name, [], performance.now(), held, byRule ? SCENE_CALM_MS : 0); return true; },
    frame: (now, dt, keys, held) => {
      const s = stepScene(play, { now, dt, tick: TICK, keys, held, ready: () => true });
      if (s === "end") return "end";
      canvas.painted = `credits ${play.frame}`;
      return s;
    },
    stop: () => { const held = play?.mask ?? 0; play = null; canvas.painted = `game ${mod.frame}`; return held; },
    tell,
  });
  return {
    canvas,
    scenes,
    // A message from the page around, as control()'s handle takes it.
    post(m, now) {
      if (m.gp === "frames" || m.gp === "load-state") { scenes.started(m); return; }
      if (m.gp === "scene-frame") { scenes.frame(m, now); return; }
      if (m.gp === "push") {
        if (scenes.playing) return;
        for (const b of m.frames) {
          mod.step(b);
          canvas.painted = `game ${mod.frame}`;
          if (scenes.stepped(b)) break;
        }
      }
    },
  };
}

/** The screen page around it, in `mode` and `view`, `recording` or not. */
function screenPage({ mode = "live", view = "solo", recording = false, fireAt = 100 } = {}) {
  const mod = fakeModule(fireAt);
  const side = screenScenes();
  const visible = { shown: null };
  const frame = modelFrame(mod, (m) => side.heard(m));
  let now = 0;
  side.reset();
  // startModel: free play asks for scenes; any other start is a state loaded.
  frame.post(mode === "live" && view === "solo" ? { gp: "frames", kept: true, scenes: side.asks({ mode, view, recording }) } : { gp: "load-state" }, now);
  return {
    mod, side, frame, visible,
    /** One browser frame of the screen page: a game frame's buttons, keys pressed, the buttons held. */
    tick(pad = 0, keys = 0) {
      now += TICK;
      for (let i = 0; i < keys; i++) side.key();
      const b = side.buttons(pad);
      if (b !== null) frame.post({ gp: "push", frames: [b] }, now);
      const m = side.frameMessage(pad);
      if (m) frame.post(m, now);
      // grabModel: the frame's canvas to the person's.
      visible.shown = frame.canvas.painted;
    },
    get now() { return now; },
  };
}

test("on the screen page, playing the model alone, a rule's scene starts and its frames reach the screen", () => {
  const s = screenPage({ fireAt: 100 });
  assert.equal(s.mod.rules, true, "the module is given the look's start rules");
  for (let i = 0; i < 100; i++) s.tick(i % 7 === 0 ? 64 : 0);
  assert.equal(s.mod.frame, 100);
  assert.equal(s.side.playing, "credits", "the page hears the scene start");
  // The game holds while it plays: no frame is pushed, whatever is pressed.
  for (let i = 0; i < 30; i++) s.tick(0);
  assert.equal(s.mod.frame, 100);
  assert.match(s.visible.shown, /^credits \d+$/, "the scene's frames are on the person's screen");
  const at = Number(s.visible.shown.split(" ")[1]);
  assert.ok(at >= 25, `the scene moves on a frame a game frame (at ${at})`);
});

test("on the screen page a scene keeps its calm, then a key or a button ends it and the game goes on", () => {
  const s = screenPage({ fireAt: 10 });
  // The bonus round's button is still held as the scene starts.
  for (let i = 0; i < 10; i++) s.tick(64);
  assert.equal(s.side.playing, "credits");
  const from = s.now;
  // Within the calm, a key and the button pressed again end nothing.
  s.tick(64, 1);
  s.tick(0);
  s.tick(64);
  s.tick(0, 1);
  assert.equal(s.side.playing, "credits");
  while (s.now < from + SCENE_CALM_MS + 200) s.tick(0);
  assert.equal(s.side.playing, "credits", "it plays on with nothing pressed");
  s.tick(0, 1);
  assert.equal(s.side.playing, null, "a key after the calm ends it");
  s.tick(0);
  assert.equal(s.mod.frame, 11, "the game steps on from where it held");
  assert.equal(s.visible.shown, "game 11");

  const p = screenPage({ fireAt: 5 });
  for (let i = 0; i < 5; i++) p.tick(0);
  const pFrom = p.now;
  while (p.now < pFrom + SCENE_CALM_MS + 200) p.tick(0);
  p.tick(64);
  assert.equal(p.side.playing, null, "a game button pressed after the calm ends it");
});

for (const [why, opts] of [
  ["side by side with the original", { view: "side" }],
  ["over the original", { view: "top" }],
  ["the difference", { view: "diff" }],
  ["a clip shown (one recorded, reviewed, or a refine followed)", { mode: "clip", view: "solo" }],
  ["a clip shown beside the original", { mode: "clip", view: "side" }],
]) {
  test(`on the screen page no scene starts in ${why}`, () => {
    const s = screenPage({ ...opts, fireAt: 3 });
    assert.equal(s.mod.rules, false, "the module is given no start rules");
    for (let i = 0; i < 20; i++) s.tick(0);
    assert.equal(s.side.playing, null);
    assert.equal(s.mod.frame, 20);
  });
}

test("the screen page asks for scenes only while the person plays the model alone", () => {
  const side = screenScenes();
  assert.equal(side.asks({ mode: "live", view: "solo" }), true);
  for (const view of ["side", "top", "diff"]) assert.equal(side.asks({ mode: "live", view }), false, view);
  assert.equal(side.asks({ mode: "clip", view: "solo" }), false);
  // A recording is of the original, never in MODEL ONLY; if one ever were, no scene.
  assert.equal(side.asks({ mode: "live", view: "solo", recording: { start: 0 } }), false);
});

test("a state loaded into the model takes its scenes away, and ends one playing", () => {
  const told = [];
  const mod = fakeModule(2);
  const f = modelFrame(mod, (m) => told.push(m));
  f.post({ gp: "frames", kept: true, scenes: true }, 0);
  f.post({ gp: "push", frames: [0, 0] }, 0);
  assert.equal(f.scenes.playing, "credits");
  f.post({ gp: "load-state" }, 10);
  assert.equal(f.scenes.playing, null);
  assert.equal(mod.rules, false);
  assert.deepEqual(told.map((m) => m.name), ["credits", null]);
});

test("a rule that fires on a replay (a seek, a model loaded again) starts nothing", () => {
  const mod = fakeModule(2);
  const f = modelFrame(mod, () => {});
  f.post({ gp: "frames", kept: true, scenes: true }, 0);
  mod.step(0);
  mod.step(0);
  f.scenes.passed();
  mod.step(0);
  assert.equal(f.scenes.stepped(0), false);
  assert.equal(f.scenes.playing, null);
});

// Every page a person plays the model on -----------------------------------

test("every word preview.js reads from its address is a way to run or another word, and each way says whether scenes play", () => {
  const words = new Set();
  for (const m of preview.matchAll(/\bq\.(?:has|get)\("([^"]+)"\)/g)) words.add(m[1]);
  for (const m of preview.matchAll(/new URLSearchParams\(location\.search\)\.(?:has|get)\("([^"]+)"\)/g)) words.add(m[1]);
  for (const m of preview.matchAll(/\bget\("([^"]+)"\)\s*\?\?\s*new URLSearchParams/g)) words.add(m[1]);
  assert.ok(words.has("control") && words.has("test") && words.has("run"), [...words].join(" "));
  for (const w of words) {
    assert.ok(w in PAGE_MODES || w in PAGE_WORDS, `preview.js reads "${w}" from its address: put it in scene-play.js's PAGE_MODES (scenes on, asked or off, and why) or PAGE_WORDS`);
  }
  for (const [mode, m] of Object.entries(PAGE_MODES)) {
    assert.ok(["on", "asked", "off"].includes(m.scenes), mode);
    assert.ok(m.why.length > 20, `${mode} says why`);
    if (mode !== "play") assert.equal(pageMode(new URLSearchParams(`${mode}=1`)), mode);
  }
  assert.equal(pageMode(new URLSearchParams("files=here&theme=dusk")), "play");
});

test("preview.js decides its scenes by the table, and control mode hands them to the page around", () => {
  assert.match(preview, /scenePlayer\.pageMode\(q\)/, "preview.js reads its way to run with pageMode");
  assert.match(preview, /scenePlayer\.scenesPlayIn\(pageMode\)/);
  assert.match(preview, /scenePlayer\.scenesStart\(pageMode\)/);
  assert.match(preview, /const starts = scenesLive && /, "the rules go to the module where they start");
  assert.match(preview, /scenePlayer\.controlScenes\(\{/, "control mode builds its scenes");
  assert.match(preview, /control\([^)]*, scenes\);/, "and gives them to control()");
  assert.match(preview, /scenes\?\.started\(m\)/, "each start of the watched model says whether they play");
  assert.match(preview, /live && scenes\?\.stepped\(b\)/, "each step the person plays asks the rules");
  assert.match(preview, /m\.gp === "scene-frame"/, "a scene's frames are painted for the page around");
  // Each start of either model loads the art again (an arcade game's
  // board, shared by both, forgets its scenes then): the scenes go with it,
  // or a scene a rule starts has no frame and ends at once.
  assert.match(preview, /artHost\(m\.p\)\.loadArt\(look\.art\);\s*(\/\/[^\n]*\n\s*)*look\.scenes\?\.\(\);/, "control's reset gives the scenes again after the art");
  assert.match(preview, /scenes: giveScenes \}\)/, "lookNow carries giveScenes");
});

/** Every page's source that opens the model's page (preview.js's
 * index.html) by an address: the file and the address's words. */
function previewAddresses() {
  const out = [];
  const walk = (d) => {
    for (const n of readdirSync(d)) {
      const p = join(d, n);
      if (["node_modules", "target", ".git", "dist"].includes(n)) continue;
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.(js|mjs|rs)$/.test(n) && !/\.test\.mjs$/.test(n)) {
        const text = readFileSync(p, "utf8");
        for (const m of text.matchAll(/(?:index\.html|\$\{FRAME\})\?([A-Za-z0-9_=&${}().-]*)/g)) out.push([relative(root, p), m[1]]);
      }
    }
  };
  for (const d of ["mechanic", "scripts/web/public", "scripts/web/page", "crates/gp-cli/src/serve"]) walk(join(root, d));
  return out;
}

/** Each file that opens the model's page by an address, the way it runs
 * it, and whether a person plays the model there (`person`) or a check
 * does. A new one fails the test until it is put here. */
const OPENED_BY = {
  "mechanic/screen.js": { mode: "control", person: true, how: "the screen page: MODEL ONLY asks for scenes (screenScenes.asks)" },
  "scripts/web/public/page.js": { mode: "play", person: true, how: "the public page's game frame (game/index.html), keys from the page around" },
  "crates/gp-cli/src/serve/journeys.rs": { mode: "play", person: true, how: "a game's own play/ page, linked from the first screen" },
  "scripts/web/public/check-page.mjs": { mode: ["run", "play", "test", "control"], person: false, how: "the public page's check replays a script with run=, runs the recorded ones with test, plays with a pointer and a pad of its own (its section pointer), and steps it as a page around it does (control=1) to hear a look's sound after a start" },
};

test("each page a person plays the model on plays its scenes", () => {
  const found = previewAddresses();
  assert.ok(found.length >= 3, JSON.stringify(found));
  for (const [file, words] of found) {
    const page = OPENED_BY[file];
    assert.ok(page, `${file} opens the model's page (index.html?${words}): say in OPENED_BY whether a person plays there and in which way`);
    const q = new URLSearchParams(words.replace(/\$\{[^}]*\}/g, ""));
    const mode = /^control=/.test(words) ? "control" : pageMode(q);
    assert.ok([page.mode].flat().includes(mode), `${file}: index.html?${words} is ${mode}`);
    if (!page.person) continue;
    assert.ok(scenesPlayIn(mode), `a person plays the model on ${file} in ${mode}, where no scene plays`);
    if (PAGE_MODES[mode].scenes === "on") assert.equal(scenesStart(mode), true);
    else assert.equal(scenesStart(mode, true), true, `${file}: scenes start in ${mode} once asked`);
  }
  for (const file of Object.keys(OPENED_BY)) assert.ok(found.some(([f]) => f === file), `${file} no longer opens the model's page: take it out of OPENED_BY`);
});

test("the screen page asks for scenes in MODEL ONLY and gives a scene the game's keys", () => {
  assert.match(screen, /import \{ screenScenes \} from "\.\/scene-play\.js";/);
  assert.match(screen, /gp: "frames", text: "gp-frames 1\\n", frame: 0, kept: true, scenes: scenes\.asks\(\{ mode, view: show\.view, recording \}\)/, "MODEL ONLY's start asks for scenes");
  assert.match(screen, /m\?\.gp === "scene"\) scenes\.heard\(m\)/, "it hears a scene start and end");
  assert.match(screen, /const pad = scenes\.buttons\(take\(now - acc\)\);/, "the game holds while one plays");
  assert.match(screen, /scenes\.frameMessage\(/, "each frame drawn goes to the scene");
  assert.match(screen, /if \(scenes\.playing\) \{[^}]*scenes\.key\(\)/s, "a key while one plays is the scene's");
  // A start of any other mode loads a state, which takes scenes away.
  const loads = [...screen.matchAll(/modelPost\(\{ gp: "frames"[^}]*\}/g)].map((m) => m[0]);
  for (const l of loads) assert.match(l, /scenes: /, `every free-play start says whether scenes play: ${l}`);
});
