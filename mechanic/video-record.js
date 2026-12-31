// RECORD VIDEO and full screen on the screen page (GitHub issue 257;
// docs/mechanic-page.md, "A video of your play"): a person presses one
// button (or V) on the page they play on, plays, and gets a video file of
// what they saw and heard, a theme's scenes included, at the size the
// screens draw (the theme's own in MODEL ONLY). The presses are kept with
// it: beside the original RECORD runs at the same time and sends its clip
// as it always does; in MODEL ONLY the model's frames from its start go
// beside the video as a frames file its page plays again (`run=`).
//
// The picture is a canvas of the page's own, drawn from the screens each
// frame the page draws, recorded with MediaRecorder (captureStream). The
// sound is the model's: the screen page keeps the AudioContext the model's
// frame plays through (`__gpAudio`, as the public page does) and offers
// the frame a node on the way to the speakers (`__gpAudioOut`, preview.js's
// `speakers`), which the recording taps. One context for the page, so a
// model loaded again mid-recording sounds on in the same track. The pieces
// go to gp serve as they come (api/video/piece), so a long play is never
// held in the browser, and the end (api/video/done) writes the file again
// with its length, under $GP_HOME/videos/GAME/. Lessons of the demo
// recorder (scripts/web/demo-record.mjs, issue 255): silence runs into the
// tap from the first instant, so the sound track has sound from the
// file's first picture.
//
// The DOM-free parts are here so node tests them (video-record.test.mjs).

/** V starts and stops a video; F puts the screens in full screen and back. */
export const VIDEO_KEY = "KeyV";
export const FULL_KEY = "KeyF";
/** The largest piece sent in one request: gp serve takes 4 MB at most. */
export const PIECE_BYTES = 2 << 20;
/** The video's megabits a second and frames a second (the demo
 * recorder's: a theme drawn at eight times the game smears under 20). */
export const VIDEO_MBIT = 20;
export const VIDEO_FPS = 30;
/** How often, in ms, the recorder hands over a piece. */
export const PIECE_MS = 1000;

/** A video's name: play, the date and time, and the pictures when they
 * are a theme's (`play-20261217-153012-a-theme`), in the letters a name
 * under the home takes, 64 at most. */
export function videoName(date, pictures) {
  const two = (n) => String(n).padStart(2, "0");
  const stamp = `${date.getFullYear()}${two(date.getMonth() + 1)}${two(date.getDate())}-${two(date.getHours())}${two(date.getMinutes())}${two(date.getSeconds())}`;
  const look = pictures && pictures !== "game" ? `-${String(pictures).toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "")}` : "";
  return `play-${stamp}${look}`.slice(0, 64).replace(/-+$/, "");
}

/** The recorder's type: the first of these the browser records. */
export function videoType(supported) {
  for (const t of ["video/webm;codecs=vp9,opus", "video/webm;codecs=vp8,opus", "video/webm", "video/mp4"]) if (supported(t)) return t;
  return "";
}

/** The file's ending for a type. */
export const videoEnding = (type) => (String(type).startsWith("video/mp4") ? "mp4" : "webm");

/** The video's size for the screens it shows, each `{width, height}`, side
 * by side: their widths together, the tallest's height, each even (a
 * video's encoder wants even sides). */
export function videoSize(screens) {
  const even = (n) => Math.max(2, Math.ceil(n / 2) * 2);
  return { width: even(screens.reduce((s, c) => s + c.width, 0)), height: even(Math.max(0, ...screens.map((c) => c.height))) };
}

/** Where a picture `w` by `h` goes in a box `bw` by `bh` at `bx`: as large
 * as fits, its shape kept, centred: [x, y, width, height]. A screen whose
 * size changes mid-recording (a scene drawn at another size, the model
 * started again) is fitted into the size the video began at. */
export function fitInto(w, h, bx, bw, bh) {
  if (!w || !h) return [bx, 0, 0, 0];
  const s = Math.min(bw / w, bh / h);
  const [dw, dh] = [Math.round(w * s), Math.round(h * s)];
  return [bx + Math.floor((bw - dw) / 2), Math.floor((bh - dh) / 2), dw, dh];
}

/** The page's one AudioContext, as the public page keeps it (page.js's
 * `__gpAudio`), and the node on the way to its speakers that a recording
 * taps (`out`, preview.js's `speakers`). `make` makes a context. */
export function audioKeeper(make) {
  let ctx = null;
  let bus = null;
  let ear = null;
  let peak = 0;
  return {
    /** The context, made (and resumed) when `want` is set; null else until it is. */
    context(want = true) {
      if (!want) return ctx;
      try {
        if (!ctx) {
          ctx = make();
          bus = ctx.createGain();
          bus.connect(ctx.destination);
          // What goes to the speakers is listened to, for `heard`.
          if (typeof ctx.createAnalyser === "function") {
            ear = ctx.createAnalyser();
            ear.fftSize = 2048;
            bus.connect(ear);
          }
        }
        if (ctx.state !== "running") Promise.resolve(ctx.resume?.()).catch(() => {});
      } catch (e) {
        // A browser with no audio output: the game plays on in silence.
      }
      return ctx;
    },
    /** The sound as the page has it, for its report: the context's state
     * (`none` before the first key or click), and the loudest sample that
     * went to the speakers since the last ask, 0 to 1. A page whose
     * context runs and whose `peak` is over 0 is playing sound: silence
     * then is the browser's, the tab's or the machine's. */
    heard() {
      if (ear) {
        const b = new Float32Array(ear.fftSize);
        ear.getFloatTimeDomainData(b);
        for (const x of b) peak = Math.max(peak, Math.abs(x));
      }
      const v = { context: ctx?.state ?? "none", peak: Math.round(peak * 1000) / 1000 };
      peak = 0;
      return v;
    },
    /** Listens once more; the page calls it each frame it draws. */
    listen() {
      if (!ear || ctx.state !== "running") return;
      const b = new Float32Array(256);
      ear.getFloatTimeDomainData(b);
      for (const x of b) peak = Math.max(peak, Math.abs(x));
    },
    /** The way to the speakers for `c`, when `c` is this page's context. */
    out(c) {
      return c && c === ctx ? bus : null;
    },
  };
}

/** Sends a recording's pieces in order: each blob cut into PIECE_BYTES
 * parts, posted at the bytes sent before it. `post(at, bytes)` resolves
 * once the server has written them. The first failure stops the rest and
 * is kept (`error`). */
export function pieceSender(post, max = PIECE_BYTES) {
  let at = 0;
  let chain = Promise.resolve();
  const s = {
    error: null,
    get bytes() { return at; },
    send(blob) {
      chain = chain.then(async () => {
        if (s.error) return;
        const buf = new Uint8Array(await blob.arrayBuffer());
        for (let i = 0; i < buf.length && !s.error; i += max) {
          const part = buf.subarray(i, i + max);
          try {
            await post(at, part);
            at += part.length;
          } catch (e) {
            s.error = String(e?.message ?? e);
          }
        }
      });
      return chain;
    },
    done() { return chain; },
  };
  return s;
}

/** A recording of `screens()` (the canvases the person sees, left to
 * right) with the sound that goes through `bus` of `audio`, sent by
 * `sender`. `doc` makes the canvas, `Recorder` is MediaRecorder. The page
 * calls `draw()` each frame it draws, and `stop()` at the end, which
 * resolves once every piece is sent. */
export function startVideo({ screens, audio, bus, doc, Recorder, type, sender, mbit = VIDEO_MBIT, fps = VIDEO_FPS, now = () => performance.now() }) {
  const first = screens();
  const { width, height } = videoSize(first);
  const slots = [];
  let x = 0;
  for (const c of first) {
    slots.push([x, c.width]);
    x += c.width;
  }
  const pic = doc.createElement("canvas");
  pic.width = width;
  pic.height = height;
  const g = pic.getContext("2d");
  const paint = () => {
    g.imageSmoothingEnabled = false;
    g.fillStyle = "black";
    g.fillRect(0, 0, width, height);
    screens().forEach((c, i) => {
      const [bx, bw] = slots[i] ?? [0, 0];
      const [dx, dy, dw, dh] = fitInto(c.width, c.height, bx, bw, height);
      // A screen at the size the video began draws pixel for pixel; one
      // fitted into it is smoothed.
      g.imageSmoothingEnabled = dw !== c.width || dh !== c.height;
      if (dw && dh) g.drawImage(c, dx, dy, dw, dh);
    });
  };
  paint();
  const stream = pic.captureStream(fps);
  // The sound: silence into the tap from now, so the track has sound from
  // the first picture (a track with nothing yet starts the file late).
  let hush = null;
  let tap = null;
  if (audio && bus) {
    tap = audio.createMediaStreamDestination();
    bus.connect(tap);
    const quiet = audio.createGain();
    quiet.gain.value = 0;
    hush = audio.createOscillator();
    hush.connect(quiet);
    quiet.connect(tap);
    hush.start();
    for (const tr of tap.stream.getAudioTracks()) stream.addTrack(tr);
  }
  const rec = new Recorder(stream, { mimeType: type, videoBitsPerSecond: mbit * 1_000_000 });
  const v = { width, height, type, sound: stream.getAudioTracks().length > 0, fault: null, started: now(), frames: 0 };
  rec.ondataavailable = (e) => { if (e.data?.size) sender.send(e.data); };
  rec.onerror = (e) => (v.fault = `the recorder failed: ${e.error?.message ?? e.error ?? e}`);
  const ended = new Promise((res) => { rec.onstop = () => res(); });
  rec.start(PIECE_MS);
  v.draw = () => {
    paint();
    v.frames++;
  };
  v.seconds = () => (now() - v.started) / 1000;
  v.stop = async () => {
    if (rec.state !== "inactive") rec.stop();
    await ended;
    await sender.done();
    try { hush?.stop(); } catch (e) { /* stopped */ }
    try { if (tap) bus.disconnect(tap); } catch (e) { /* gone */ }
    for (const tr of stream.getTracks()) tr.stop();
    return { bytes: sender.bytes, error: sender.error ?? v.fault, seconds: v.seconds() };
  };
  return v;
}

/** The time a video has run, as the button says it: 0:07, 12:40. */
export function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** What RECORD says when it is pressed in MODEL ONLY, where it records
 * nothing: the original holds there, and RECORD sends the original's
 * presses (the owner, issue 257: RECORD was off there and nobody saw why). */
export const RECORD_IN_SOLO = "RECORD saves what you play on THE ORIGINAL, which stands still in MODEL ONLY. RECORD VIDEO (V) records this play: a video with its sound, your presses beside it.";
