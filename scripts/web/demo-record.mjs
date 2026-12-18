// Records a corpus clip from the screen page (gp serve's
// /mechanic/GAME/screen.html) as one video with sound: the original on the
// left and the model on the right, in the pictures asked for, each frame of
// both drawn into one picture so the two halves can't drift apart. A demo
// video's side by side, its fade between the two and its wipe are all cut
// from this one file (docs/demo-video.md).
//
//   node scripts/web/demo-record.mjs SCREEN_URL CLIP FROM TO PICTURES OUT.webm
//
// SCREEN_URL  http://127.0.0.1:7796/mechanic/GAME/screen.html
// CLIP        a clip of the game's corpus, by its id
// FROM TO     the clip's frames to record, from 0 at its start
// PICTURES    `game` for the game's own pictures, or a theme's id
//
// GP_LEAD=N takes the clip from N frames before its start (FROM and TO then
// count from there): the lead plays on the original alone, the model
// standing at the clip's start until it comes (docs/demo-video.md).
//
// It opens the page with ?work=CLIP&from=FROM&to=TO, waits for the clip to
// be up, stands it at FROM, and once the page draws smoothly again starts
// the recording and lets the clip go in the same moment, so the file's
// first picture and first sound are FROM's (MediaRecorder on a canvas it
// draws both screens into, with the sound tapped where it reaches the
// speakers). GP_FPS is the game's frames a second (30). GP_MBIT is the
// video's megabits a second (20): a theme drawn at eight times the game is
// 4096 by 1920 for the two screens, and 20 smears its fine patterns. At the
// end the file is written again with its length and checked
// (demo-check.mjs): frames missing, a late first picture, a picture
// standing still or 5 s of silence are named with NOT WHOLE, and it exits
// 1. The file shows the person's ROM's pictures and sound: never commit it.
import { appendFileSync, existsSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { homedir } from "node:os";
import { finish, settled } from "./demo-check.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const { chromium } = await import(join(here, "node_modules/playwright-core/index.mjs"));

const [url, clip, from, to, pictures, out] = process.argv.slice(2);
if (!out) {
  console.error("usage: node scripts/web/demo-record.mjs SCREEN_URL CLIP FROM TO PICTURES OUT.webm");
  process.exit(2);
}
const fps = Number(process.env.GP_FPS || 30);
const mbit = Number(process.env.GP_MBIT || 20);
const [lo, hi] = [Number(from), Number(to)];
const ms = Math.round(((hi - lo) / fps) * 1000);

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
// Whatever a frame connects to its speakers is connected to a stream too.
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
  // How far ahead of the context's clock each piece of sound is queued.
  const start = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (when = 0, ...rest) {
    if (window.__leads) window.__leads.push([performance.timeOrigin + performance.now(), when - this.context.currentTime]);
    return start.call(this, when, ...rest);
  };
});
writeFileSync(out, "");
await ctx.exposeFunction("__piece", (b64) => appendFileSync(out, Buffer.from(b64, "base64")));
const p = await ctx.newPage();
const said = [];
p.on("pageerror", (e) => said.push(String(e).slice(0, 200)));
const q = new URLSearchParams({ work: clip, from: String(lo), to: String(hi), pictures, view: "side" });
if (Number(process.env.GP_LEAD) > 0) q.set("lead", String(Number(process.env.GP_LEAD)));
await p.goto(`${url}?${q}`, { waitUntil: "load" });
try {
  await p.waitForFunction((id) => document.body.dataset.work === id, clip, { timeout: 180000 });
} catch (e) {
  console.error(`the page didn't set the clip up: ${(await p.evaluate(() => document.getElementById("line")?.textContent)) ?? ""} ${said.join(" ; ")}`);
  await b.close();
  process.exit(1);
}
// The model's first frames in a theme arrive after its pictures do.
await p.waitForTimeout(Number(process.env.GP_SETTLE_MS || 6000));

// Both screens drawn into one canvas, each frame the page draws.
const setUp = await p.evaluate(() => {
  const a = document.getElementById("a");
  const frame = [...document.querySelectorAll("iframe")].find((f) => f.contentDocument?.getElementById("game"));
  const m = frame?.contentDocument.getElementById("game") ?? document.getElementById("b");
  if (!a || !m) return "the page has no two screens";
  const [w, h] = [m.width, m.height];
  const both = document.createElement("canvas");
  both.width = w * 2;
  both.height = h;
  const g = both.getContext("2d");
  g.imageSmoothingEnabled = false;
  const r = (window.__rec = { both, frame, clap: 0, drawn: [] });
  const draw = (t) => {
    g.drawImage(a, 0, 0, w, h);
    g.drawImage(m, w, 0, w, h);
    if (r.clap > 0) {
      r.clap -= 1;
      g.fillStyle = "#fff";
      g.fillRect(0, 0, both.width, both.height);
    }
    r.drawn.push(t ?? performance.now());
    if (r.drawn.length > 600) r.drawn.splice(0, 300);
    requestAnimationFrame(draw);
  };
  draw();
  return "";
});
if (setUp) {
  console.log(setUp);
  await b.close();
  process.exit(1);
}

// The clip stood at its first frame (its frame bar moved there, as a person
// drags it), and the recording started once the page draws smoothly again,
// with the clip let go at the same moment. Until 2026-12-17 the recording
// started as the clip's loop came round to its first frame, the moment the
// page starts the model again (its board's sound booted, 240 frames and
// more of the model run at once): the page stood still for 0.7 s or more
// while the sound track ran on, and the clip's first frames were lost
// (GitHub issue 255, item 1). It also no longer waits round a pass first.
const at = () => p.evaluate(() => Number(document.body.innerText.match(/frame\s+(\d+)/i)?.[1] ?? -1));
const waitFrom = Date.now();
const stood = await p.evaluate((lo) => {
  const bar = document.getElementById("clip-scrub");
  if (!bar) return false;
  window.__rec.stoodAt = performance.now();
  bar.value = String(lo);
  bar.dispatchEvent(new Event("input"));
  return true;
}, lo);
// The moment the clip was stood and the frames drawn since: the model's
// start comes after, and a hold from that moment on is a gap too.
const drawnSince = () => p.evaluate(() => [window.__rec.stoodAt, ...window.__rec.drawn.filter((t) => t > window.__rec.stoodAt)]);
if (!stood) console.log("the page has no clip bar: recording from now");
else if ((await at()) !== lo) console.log(`the clip stands at frame ${await at()}, not ${lo}`);
while (stood && Date.now() - waitFrom < 60000) {
  if (settled(await drawnSince())) break;
  await p.waitForTimeout(200);
}
if (stood && !settled(await drawnSince())) console.log("the page didn't draw smoothly within a minute: recording anyway");
else if (stood) console.log(`the clip stood at frame ${lo}; the page drew smoothly again ${((Date.now() - waitFrom) / 1000).toFixed(1)} s later`);

const started = await p.evaluate(async ({ ms, mbit, clapOn }) => {
  const r = window.__rec;
  const { both, frame } = r;
  const stream = both.captureStream(30);
  // The model's sound when it plays its own, else the page's.
  const taps = [...(frame?.contentWindow.__taps ?? [])];
  const from = taps.length ? "the model's" : "the page's";
  for (const t of taps.length ? taps : [...(window.__taps ?? [])]) for (const tr of t.stream.getAudioTracks()) stream.addTrack(tr);
  const rec = new MediaRecorder(stream, { mimeType: "video/webm;codecs=vp9,opus", videoBitsPerSecond: mbit * 1_000_000 });
  // Each second's piece goes to the file as it comes (window.__piece, the
  // script's own function), in order: a long take is many gigabytes, more
  // than a page can hold or hand back in one piece.
  let sent = Promise.resolve();
  rec.ondataavailable = (e) => {
    sent = sent.then(async () => {
      const buf = new Uint8Array(await e.data.arrayBuffer());
      let s = "";
      for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
      await window.__piece(btoa(s));
    });
  };
  window.__recDone = new Promise((res) => {
    rec.onstop = () => sent.then(() => res(true));
  });
  // A recorder that stops early (a track ended, an error) says when and why.
  const t0 = performance.now();
  rec.onerror = (e) => (r.fault = `the recorder failed at ${((performance.now() - t0) / 1000).toFixed(1)} s: ${e.error?.message ?? e.error ?? e}`);
  for (const tr of stream.getTracks()) tr.addEventListener("ended", () => (r.fault ??= `its ${tr.kind} track ended at ${((performance.now() - t0) / 1000).toFixed(1)} s`));
  rec.start(1000);
  // The clip let go as the recording starts: its first frame is the
  // file's first picture, its first sound the file's first sound.
  const play = document.getElementById("clip-play");
  if (play && /play/i.test(play.textContent) && !/still/i.test(play.textContent)) play.click();
  setTimeout(() => rec.stop(), ms);
  // GP_CLAP: a white picture and a beep at the same instant, twice, to
  // measure how far the file's sound sits from its picture.
  const tapList = taps.length ? taps : [...(window.__taps ?? [])];
  (frame?.contentWindow ?? window).__leads = [];
  window.__leadsOf = () => (frame?.contentWindow ?? window).__leads;
  if (clapOn) {
    const beep = () => {
      r.clap = 4;
      for (const t of tapList) {
        const o = t.context.createOscillator();
        o.frequency.value = 3000;
        o.connect(t);
        o.start();
        o.stop(t.context.currentTime + 0.15);
      }
    };
    setTimeout(beep, 3000);
    setTimeout(beep, ms - 2000);
  }
  return `recording ${both.width}x${both.height} for ${ms} ms with ${stream.getAudioTracks().length} sound track(s), ${from}`;
}, { ms, mbit, clapOn: !!process.env.GP_CLAP });
console.log(started);
if (!started.startsWith("recording")) {
  await b.close();
  process.exit(1);
}
await p.waitForTimeout(ms + 2000);
await p.evaluate(() => window.__recDone);
const fault = await p.evaluate(() => window.__rec.fault ?? null);
if (fault) console.log(fault);
const leadLog = await p.evaluate(() => window.__leadsOf?.() ?? []);
if (process.env.GP_LEADS && leadLog.length) {
  // Each second's middle lead, for a cut that moves the sound back by it.
  const t0 = leadLog[0][0];
  const bySecond = new Map();
  for (const [t, l] of leadLog) bySecond.set(Math.floor((t - t0) / 1000), [...(bySecond.get(Math.floor((t - t0) / 1000)) ?? []), l]);
  writeFileSync(process.env.GP_LEADS, [...bySecond].map(([sec, ls]) => `${sec} ${ls.sort((x, y) => x - y)[ls.length >> 1].toFixed(3)}`).join("\n") + "\n");
}
const leads = leadLog.map((l) => l[1]).sort((x, y) => x - y);
if (leads.length) console.log(`the sound was queued ${leads[0].toFixed(3)} to ${leads[leads.length - 1].toFixed(3)} s ahead of its clock, ${leads[leads.length >> 1].toFixed(3)} in the middle (${leads.length} pieces): the sound trails the picture by that much`);
if (said.length) console.log(`the page said: ${said.slice(0, 4).join(" ; ")}`);
await b.close();
// The file written again with its length, and checked (demo-check.mjs):
// a recording missing frames, late in its picture or silent for a stretch
// says so and exits 1.
const check = finish(out, ms, 30);
const bytes = { length: statSync(out).size };
console.log(`wrote ${out}: ${bytes.length} bytes, ${clip} frames ${lo} to ${hi} in ${pictures}`);
if (!check) console.log("not checked: no ffmpeg");
else {
  for (const line of check.says) console.log(check.whole ? line : `NOT WHOLE: ${line}`);
  if (!check.whole) process.exitCode = 1;
}
