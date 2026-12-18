// Records a theme's scene (a credits roll, any `#+ scene NAME FILE` of the
// theme's rules) by its name, with its tune, as one video: the scene from
// its first frame to its end, as a person playing the model sees and hears
// it. A theme's scene plays only where a person plays the model, never in a
// clip shown or while recording (docs/mechanic-page.md, "A theme's scene"),
// so demo-record.mjs can't reach it (GitHub issue 256).
//
//   node scripts/web/demo-record-scene.mjs SCREEN_URL SCENE THEME OUT.webm
//
// SCREEN_URL  http://127.0.0.1:7796/mechanic/GAME/screen.html (gp serve, the
//             person's ROM chosen on its page)
// SCENE       the scene's name, as its `#+ scene` line gives it
// THEME       the theme's id
//
// It opens a page of the game's folder that keeps the person's ROM (as the
// screen page does, for the game's sound board) around the model's play
// page in the theme (demo-scene.mjs), starts the scene there by its name
// (`__gp.playScene`, as a settings screen's line for it does), lets its
// pictures be read and ends it with a key, then starts it again and
// records it until it ends by itself: each picture the scene paints is
// copied to the recording's canvas, so the game's picture before and after
// it isn't in the file. The sound is the model's frame's, tapped where it
// reaches the speakers. GP_LEADS, GP_MBIT (20), GP_BROWSER and
// GP_SETTLE_MS (6000) as for demo-record.mjs; GP_SCENE_MAX_S (600) is the
// longest it waits for the scene to end. The file is written again with its
// length and checked (demo-check.mjs), and the scene's run is checked too
// (demo-scene.mjs sceneVerdict): NOT WHOLE and exit 1 on a fault. The file
// shows the person's ROM's pictures and plays its sound: never commit it.
import { appendFileSync, existsSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { homedir } from "node:os";
import { finish } from "./demo-check.mjs";
import { END_KEY, HOST_HEADERS, hostPage, scenePages, sceneVerdict } from "./demo-scene.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const { chromium } = await import(join(here, "node_modules/playwright-core/index.mjs"));

const [url, scene, theme, out] = process.argv.slice(2);
if (!out) {
  console.error("usage: node scripts/web/demo-record-scene.mjs SCREEN_URL SCENE THEME OUT.webm");
  process.exit(2);
}
const pages = scenePages(url, theme);
// The model's play page is served once the model is built: the screen page
// builds it as it opens.
const built = await fetch(new URL("api/rebuild/status", pages.host)).then((r) => r.json()).catch((e) => ({ error: String(e) }));
if (!built.built) {
  console.error(`the model isn't built here (${JSON.stringify(built)}): open ${url} once, which builds it`);
  process.exit(1);
}
const mbit = Number(process.env.GP_MBIT || 20);
const maxMs = Number(process.env.GP_SCENE_MAX_S || 600) * 1000;

/** Chrome Headless Shell under $GP_HOME/work, as gp theme look play fetches it. */
function browser() {
  if (process.env.GP_BROWSER) return process.env.GP_BROWSER;
  const root = join(process.env.GP_HOME || join(homedir(), ".gameprinter"), "work/chrome-headless-shell");
  for (const v of existsSync(root) ? readdirSync(root).sort().reverse() : []) {
    for (const d of readdirSync(join(root, v))) {
      const f = join(root, v, d, "chrome-headless-shell");
      if (existsSync(f)) return f;
    }
  }
  throw new Error(`no Chrome Headless Shell under ${root}: gp theme look play --shots fetches one, or name one in GP_BROWSER`);
}

const b = await chromium.launch({ executablePath: browser(), args: ["--autoplay-policy=no-user-gesture-required"] });
const ctx = await b.newContext({ viewport: { width: 1600, height: 1400 } });
// Whatever a frame connects to its speakers is connected to a stream too,
// and how far ahead of its clock each piece of sound is queued is logged.
await ctx.addInitScript(() => {
  const connect = AudioNode.prototype.connect;
  AudioNode.prototype.connect = function (to, ...rest) {
    if (to instanceof AudioDestinationNode) {
      const c = to.context;
      c.__tap ??= c.createMediaStreamDestination();
      (window.__taps ??= new Set()).add(c.__tap);
      connect.call(this, c.__tap);
    }
    return connect.call(this, to, ...rest);
  };
  const start = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (when = 0, ...rest) {
    if (window.__leads) window.__leads.push([performance.timeOrigin + performance.now(), when - this.context.currentTime]);
    return start.call(this, when, ...rest);
  };
});
// Served with the headers gp serve gives its pages: the model's module runs
// with its limits only in a page isolated from other sites.
await ctx.route(pages.host, (r) =>
  r.fulfill({ status: 200, contentType: "text/html", headers: HOST_HEADERS, body: hostPage(pages.play) }),
);
writeFileSync(out, "");
await ctx.exposeFunction("__piece", (b64) => appendFileSync(out, Buffer.from(b64, "base64")));
const p = await ctx.newPage();
const said = [];
p.on("pageerror", (e) => said.push(String(e).slice(0, 200)));
const stop = async (why) => {
  console.error(`${why}${said.length ? ` (the page said: ${said.slice(0, 4).join(" ; ")})` : ""}`);
  await b.close();
  process.exit(1);
};
await p.goto(pages.host, { waitUntil: "load" });
try {
  await p.waitForFunction(() => {
    const t = document.getElementById("model")?.contentWindow?.__gp;
    return !!t && ("first-frame" in t.marks || !!t.error);
  }, null, { timeout: 180000 });
} catch {
  await stop(`the model's play page didn't start: ${pages.play}`);
}
const up = await p.evaluate(() => {
  const t = document.getElementById("model").contentWindow.__gp;
  return { error: t.error ? String(t.error) : null, scenes: typeof t.playScene === "function", sound: !!t.boardSound, theme: t.theme ?? null };
});
if (up.error) await stop(`the model's play page failed: ${up.error}`);
if (!up.scenes) await stop("this build of the model's page plays no scenes (no __gp.playScene)");
// The theme's pictures arrive after the model is up.
await p.waitForTimeout(Number(process.env.GP_SETTLE_MS || 6000));

// A first pass, not recorded: the scene's own pictures are read as it
// starts (2 s at most before it plays without them), and its tune's sound
// connects the frame's speakers, so the tap exists before the recording
// begins. It is ended with a key, which ends a scene not started by its rule.
const warm = await p.evaluate(async ({ scene, key }) => {
  const w = document.getElementById("model").contentWindow;
  const t = w.__gp;
  t.unlockAudio?.();
  if (!t.playScene(scene)) return { started: false };
  await new Promise((r) => setTimeout(r, 4000));
  w.dispatchEvent(new KeyboardEvent("keydown", { code: key, key }));
  w.dispatchEvent(new KeyboardEvent("keyup", { code: key, key }));
  const t0 = performance.now();
  while (t.scene && performance.now() - t0 < 5000) await new Promise((r) => setTimeout(r, 50));
  return { started: true, over: !t.scene, audio: t.audioState?.() ?? "none", tune: t.lastTune ? t.lastTune.frames : null };
}, { scene, key: END_KEY });
if (!warm.started) {
  const v = sceneVerdict({ name: scene, started: false });
  await b.close();
  console.log(`NOT WHOLE: ${v.says[0]}`);
  process.exit(1);
}
if (!warm.over) await stop(`the scene ${scene} didn't end on a key`);
console.log(`the scene's first pass: sound ${warm.audio}, the board ${up.sound ? `played ${warm.tune ?? "no"} tune frames` : "silent (no romset reached the frame)"}`);
await p.waitForTimeout(1000);

const started = await p.evaluate(async ({ scene, mbit, maxMs }) => {
  const w = document.getElementById("model").contentWindow;
  const t = w.__gp;
  const src = w.document.getElementById("game");
  const pic = document.createElement("canvas");
  pic.width = src.width;
  pic.height = src.height;
  const g = pic.getContext("2d");
  g.imageSmoothingEnabled = false;
  const stream = pic.captureStream(30);
  // The tap is fed silence from now, so its track has sound from the
  // recording's first instant and the board's sound joins it as it comes.
  for (const tap of w.__taps ?? []) {
    const hush = tap.context.createGain();
    hush.gain.value = 0;
    const osc = tap.context.createOscillator();
    osc.connect(hush);
    hush.connect(tap);
    osc.start();
    for (const tr of tap.stream.getAudioTracks()) stream.addTrack(tr);
  }
  const rec = new MediaRecorder(stream, { mimeType: "video/webm;codecs=vp9,opus", videoBitsPerSecond: mbit * 1_000_000 });
  let sent = Promise.resolve();
  rec.ondataavailable = (e) => {
    sent = sent.then(async () => {
      const buf = new Uint8Array(await e.data.arrayBuffer());
      let s = "";
      for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
      await window.__piece(btoa(s));
    });
  };
  const run = (window.__scene = { drawn: 0, ended: null, ms: 0, tune: null, done: null });
  run.done = new Promise((res) => {
    rec.onstop = () => sent.then(() => res(true));
  });
  w.__leads = [];
  if (!t.playScene(scene)) return "the scene didn't start the second time";
  // The scene paints from the page's next frame of the browser, its
  // pictures read on the first pass; this script's frame may come before
  // the page's in that one, so the copies and the recording start a frame
  // later, and the file's first picture is the scene's.
  let skip = 2;
  let t0 = 0;
  // Each frame of the browser while the scene plays, its picture is
  // copied; the frame it is over in, the recording stops.
  const copy = () => {
    if (skip > 0) {
      skip--;
      if (t.scene) {
        requestAnimationFrame(copy);
        return;
      }
    }
    if (!t.scene || (t0 && performance.now() - t0 > maxMs)) {
      run.ended = t.scene ? "time" : "itself";
      run.ms = t0 ? performance.now() - t0 : 0;
      run.tune = t.lastTune ? { frames: t.lastTune.frames } : null;
      if (t0) rec.stop();
      else run.done = Promise.resolve(true);
      return;
    }
    // The recording's size is the scene's first picture's (an NES game's
    // canvas narrows to its own screen for a scene).
    if (!t0 && (src.width !== pic.width || src.height !== pic.height)) {
      pic.width = src.width;
      pic.height = src.height;
      g.imageSmoothingEnabled = false;
    }
    if (src.width !== pic.width || src.height !== pic.height) g.drawImage(src, 0, 0, pic.width, pic.height);
    else g.drawImage(src, 0, 0);
    run.drawn++;
    if (!t0) {
      // A piece each quarter second: each is turned to text for the script
      // on the page's one thread, and a second's piece at 80 megabits a
      // second held it long enough to lose a frame each second.
      rec.start(250);
      t0 = performance.now();
    }
    requestAnimationFrame(copy);
  };
  requestAnimationFrame(copy);
  return `recording the scene ${scene} from its first picture, with ${stream.getAudioTracks().length} sound track(s)`;
}, { scene, mbit, maxMs });
console.log(started);
if (!started.startsWith("recording")) await stop(started);
await p.waitForFunction(() => window.__scene.ended !== null, null, { timeout: maxMs + 60000, polling: 500 });
await p.evaluate(() => window.__scene.done);
const run = await p.evaluate(() => ({ drawn: window.__scene.drawn, ended: window.__scene.ended, ms: window.__scene.ms, tune: window.__scene.tune }));
const leadLog = await p.evaluate(() => document.getElementById("model").contentWindow.__leads ?? []);
if (process.env.GP_LEADS && leadLog.length) {
  // Each second's middle lead, for a cut that moves the sound back by it.
  const t0 = leadLog[0][0];
  const bySecond = new Map();
  for (const [t, l] of leadLog) bySecond.set(Math.floor((t - t0) / 1000), [...(bySecond.get(Math.floor((t - t0) / 1000)) ?? []), l]);
  writeFileSync(process.env.GP_LEADS, [...bySecond].map(([sec, ls]) => `${sec} ${ls.sort((x, y) => x - y)[ls.length >> 1].toFixed(3)}`).join("\n") + "\n");
}
if (said.length) console.log(`the page said: ${said.slice(0, 4).join(" ; ")}`);
// The game's frames a second (preview.json's frame_rate), for the scene's
// frames against its time.
const fps = await p.evaluate(async (u) => {
  const r = await fetch(new URL("preview.json", u)).then((x) => x.json()).catch(() => null);
  return Array.isArray(r?.frame_rate) ? r.frame_rate[0] / r.frame_rate[1] : null;
}, pages.play);
await b.close();
const ms = Math.round(run.ms);
const sv = sceneVerdict({ name: scene, started: true, ended: run.ended, seconds: ms / 1000, drawn: run.drawn, tune: run.tune, fps: Number(process.env.GP_FPS) || fps || 30 });
const check = finish(out, ms, 30);
console.log(`wrote ${out}: ${statSync(out).size} bytes, the scene ${scene} of ${theme}`);
for (const line of sv.says) console.log(sv.whole ? line : `NOT WHOLE: ${line}`);
if (!check) console.log("not checked: no ffmpeg");
else for (const line of check.says) console.log(check.whole ? line : `NOT WHOLE: ${line}`);
if (!sv.whole || (check && !check.whole)) process.exitCode = 1;
