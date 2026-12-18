// node --test mechanic/video-record.test.mjs
//
// RECORD VIDEO and full screen on the screen page (video-record.js, GitHub
// issue 257): the video's name, type and size, the page's one sound
// context and its way to the speakers, the pieces sent in order, a
// recording of fake screens with its sound tapped from the first instant,
// the model frame's sound going the way the page offers and its frames
// kept as a frames file, and the screen page's keys and RECORD's words in
// MODEL ONLY.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { PIECE_BYTES, RECORD_IN_SOLO, audioKeeper, clock, fitInto, pieceSender, startVideo, videoEnding, videoName, videoSize, videoType } from "./video-record.js";

const read = (p) => readFileSync(fileURLToPath(new URL(p, import.meta.url)), "utf8");

test("a video's name is the time it began and the theme, in a name the home takes", () => {
  const d = new Date(2026, 11, 17, 9, 5, 7);
  assert.equal(videoName(d, "game"), "play-20261217-090507");
  assert.equal(videoName(d, "Last Call!"), "play-20261217-090507-last-call");
  const long = videoName(d, "x".repeat(80));
  assert.ok(long.length <= 64 && /^[a-z0-9_-]+$/.test(long), long);
});

test("the recorder's type is the first the browser records, and its file's ending follows", () => {
  assert.equal(videoType(() => true), "video/webm;codecs=vp9,opus");
  assert.equal(videoType((t) => t === "video/mp4"), "video/mp4");
  assert.equal(videoType(() => false), "");
  assert.equal(videoEnding("video/mp4"), "mp4");
  assert.equal(videoEnding("video/webm;codecs=vp9,opus"), "webm");
});

test("the video is the screens side by side at their own size, and a screen of another size is fitted in, its shape kept", () => {
  assert.deepEqual(videoSize([{ width: 2048, height: 1920 }]), { width: 2048, height: 1920 });
  assert.deepEqual(videoSize([{ width: 256, height: 240 }, { width: 256, height: 239 }]), { width: 512, height: 240 });
  assert.deepEqual(videoSize([{ width: 255, height: 223 }]), { width: 256, height: 224 });
  assert.deepEqual(fitInto(2048, 1920, 0, 2048, 1920), [0, 0, 2048, 1920]);
  // A scene drawn narrower: centred, as high as the video.
  assert.deepEqual(fitInto(1024, 1920, 0, 2048, 1920), [512, 0, 1024, 1920]);
  assert.deepEqual(fitInto(256, 240, 256, 256, 240), [256, 0, 256, 240]);
  assert.deepEqual(fitInto(0, 0, 0, 10, 10), [0, 0, 0, 0]);
});

test("clock", () => {
  assert.equal(clock(7.9), "0:07");
  assert.equal(clock(760), "12:40");
});

/** A fake AudioContext: nodes record what they connect to. */
function fakeAudio() {
  const node = (kind) => ({ kind, to: [], connect(n) { this.to.push(n); return n; }, disconnect(n) { this.to = this.to.filter((x) => x !== n); }, gain: { value: 1 }, start() { this.on = true; }, stop() { this.on = false; } });
  const track = { kind: "audio", stop() { this.stopped = true; } };
  const c = {
    state: "suspended",
    resumed: 0,
    destination: node("speakers"),
    resume() { this.resumed++; this.state = "running"; return Promise.resolve(); },
    createGain: () => node("gain"),
    createOscillator: () => node("osc"),
    createMediaStreamDestination: () => Object.assign(node("tap"), { stream: { getAudioTracks: () => [track] } }),
  };
  return c;
}

test("the page keeps one sound context, made on a press, and offers its way to the speakers for that context alone", () => {
  let made = 0;
  const k = audioKeeper(() => { made++; return fakeAudio(); });
  assert.equal(k.context(false), null, "no context before a press");
  const c = k.context(true);
  assert.equal(k.context(true), c);
  assert.equal(made, 1);
  assert.ok(c.resumed >= 1, "resumed on the press");
  const bus = k.out(c);
  assert.equal(bus.kind, "gain");
  assert.deepEqual(bus.to, [c.destination], "the way goes on to the speakers");
  assert.equal(k.out(fakeAudio()), null, "another context's sound goes straight to its speakers");
  assert.equal(k.out(null), null);
});

const blob = (n, fill = 1) => ({ size: n, arrayBuffer: async () => new Uint8Array(n).fill(fill).buffer });

test("the pieces go in order, each at the bytes before it, cut to what gp serve takes, and the first failure stops the rest", async () => {
  const got = [];
  const s = pieceSender(async (at, bytes) => { await new Promise((r) => setTimeout(r, bytes.length % 3)); got.push([at, bytes.length]); }, 4);
  s.send(blob(10));
  s.send(blob(3));
  await s.done();
  assert.deepEqual(got, [[0, 4], [4, 4], [8, 2], [10, 3]]);
  assert.equal(s.bytes, 13);
  assert.ok(PIECE_BYTES <= 4 << 20, "under gp serve's largest body");

  let calls = 0;
  const f = pieceSender(async () => { calls++; if (calls === 2) throw new Error("409"); });
  f.send(blob(5));
  f.send(blob(5));
  f.send(blob(5));
  await f.done();
  assert.equal(calls, 2);
  assert.equal(f.bytes, 5);
  assert.equal(f.error, "409");
});

test("a video records the screens it began with and the sound from its first instant, and its end waits for every piece", async () => {
  const screen = { width: 256, height: 240 };
  const drawn = [];
  const canvas = {
    getContext: () => ({ fillRect() {}, drawImage: (c, ...at) => drawn.push(at), set fillStyle(v) {}, set imageSmoothingEnabled(v) {} }),
    captureStream(fps) {
      const tracks = [{ kind: "video", stop() {} }];
      return { fps, addTrack: (t) => tracks.push(t), getAudioTracks: () => tracks.filter((t) => t.kind === "audio"), getTracks: () => tracks };
    },
  };
  const doc = { createElement: () => canvas };
  const recs = [];
  class Recorder {
    constructor(stream, opts) { this.stream = stream; this.opts = opts; this.state = "inactive"; recs.push(this); }
    start(ms) { this.state = "recording"; this.ms = ms; this.ondataavailable({ data: blob(7) }); }
    stop() { this.state = "inactive"; this.ondataavailable({ data: blob(5) }); this.onstop(); }
  }
  const audio = fakeAudio();
  const bus = audio.createGain();
  const sent = [];
  const sender = pieceSender(async (at, b) => sent.push([at, b.length]));
  let t = 1000;
  const v = startVideo({ screens: () => [screen, screen], audio, bus, doc, Recorder, type: "video/webm", sender, now: () => t });
  assert.deepEqual([v.width, v.height, v.sound], [512, 240, true]);
  const [r] = recs;
  assert.equal(r.opts.mimeType, "video/webm");
  assert.equal(r.stream.getAudioTracks().length, 1, "the sound track is in the stream before it starts");
  const tap = bus.to[0];
  assert.equal(tap.kind, "tap", "the page's way to the speakers is tapped");
  v.draw();
  assert.deepEqual(drawn.slice(-2), [[0, 0, 256, 240], [256, 0, 256, 240]], "both screens, each in its place");
  t = 3500;
  assert.equal(v.seconds(), 2.5);
  const end = await v.stop();
  assert.deepEqual(sent, [[0, 7], [7, 5]]);
  assert.deepEqual(end, { bytes: 12, error: null, seconds: 2.5 });
  assert.equal(bus.to.length, 0, "the tap is let go at the end");
});

test("the model's frame plays its sound the way the page around offers, and gives the frames it played as a frames file", () => {
  const src = read("../scripts/web/page/preview.js");
  assert.equal((src.match(/src\.connect\(audio\.destination\)/g) ?? []).length, 0, "no sound goes straight to the speakers");
  assert.equal((src.match(/src\.connect\(speakers\(audio\)\)/g) ?? []).length, 2);
  assert.match(src, /parent\.__gpAudioOut\(audio\)/);
  const fn = (name) => src.slice(src.indexOf(`function ${name}(`)).match(/^[\s\S]*?\n}\n/)[0];
  const { parseFrames, framesText } = new Function(`${fn("parseFrames")}\n${fn("framesText")}\nreturn { parseFrames, framesText };`)();
  const text = "gp-frames 1\n00\n81\n04 02\n00 r\n10 01 r\n";
  assert.equal(framesText(parseFrames(text)), text);
  assert.match(src, /m\.gp === "played"[\s\S]{0,400}framesText\(steps\.slice\(0, watched\.at\)\)/);
});

test("the screen page offers its sound context, records a video on V or RECORD VIDEO, goes full screen on F, and RECORD in MODEL ONLY says what it does", () => {
  const page = read("screen.js");
  const html = read("screen.html");
  assert.match(page, /window\.__gpAudio = /);
  assert.match(page, /window\.__gpAudioOut = /);
  assert.match(html, /id="record-video"/);
  assert.match(html, /id="full-screen"/);
  assert.match(page, /e\.code === VIDEO_KEY && !gameKey\(e\.code\)/);
  assert.match(page, /e\.code === FULL_KEY && !gameKey\(e\.code\)/);
  // RECORD is pressable in MODEL ONLY, and pressed there it says why it records nothing, beside itself.
  assert.doesNotMatch(page, /\$\("record"\)\.disabled = [^;]*solo/);
  assert.match(page, /if \(show\.view === "solo"\) \{ sayBesideRecord\(RECORD_IN_SOLO\); return; \}/);
  assert.match(RECORD_IN_SOLO, /RECORD VIDEO \(V\)/);
  // A video holds the screen from the agent's asks and the work followed.
  assert.match(page, /recording \|\| sending \|\| video\) return "recording"/);
  assert.match(page, /a\.seq > applied && !video\) await applyAsk/);
});
