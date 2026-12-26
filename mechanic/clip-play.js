// A clip's candidate, played where the owner judges it (the pending page,
// pending.js; GitHub issue 379; docs/theme-kit.md, the owner's review). A
// take is its pictures and the game frames each is shown for
// (api/pending/clip/CELL/SHA, crates/gp-cli/src/mechanic/pending_clip.rs),
// the data the game plays. They are drawn on two canvases by the page's
// own clock, at the game's size and larger at a whole multiple, with no
// smoothing on the large one. Under them: play and pause, a picture back
// and on, the speed (1x, 0.5x, 0.25x) and what is behind the figure, since
// a cut's faults show on one ground and hide on another. Then what the
// take's recipe keeps, and the model's video and the driver where the run
// has them, which are for looking. The verdict stays the page's own
// APPROVE: nothing here approves.

/** A game frame in milliseconds. */
const FRAME_MS = 1000 / 60;

/** The speeds, in the order the button steps through them. */
export const SPEEDS = [1, 0.5, 0.25];

/** What is behind the figure: the page's own ground, then four more. */
export const GROUNDS = ["page", "grey", "black", "white", "checker"];

/** The longest side of the large canvas, about: its pictures are enlarged
 *  by the largest whole number that keeps them within it. */
export const LARGE = 360;

/** The game frames the clip takes. */
const total = (frames) => frames.reduce((a, n) => a + n, 0);

/** The game frame picture `k` starts at. */
export function startOf(frames, k) {
  return total(frames.slice(0, k));
}

/** The picture shown `at` game frames from the start; the clip goes round. */
export function pictureAt(frames, at) {
  const all = total(frames);
  if (!(all > 0)) return 0;
  let t = ((at % all) + all) % all;
  for (let k = 0; k < frames.length; k++) {
    if (t < frames[k]) return k;
    t -= frames[k];
  }
  return frames.length - 1;
}

/** The whole multiple the large canvas enlarges a picture `w` by `h` by. */
export function largeZoom(w, h) {
  return Math.max(1, Math.floor(LARGE / Math.max(w, h, 1)));
}

/** The recipe's line: what is there of the move, its style and rights, the
 *  model, the seconds and the cost. */
export function recipeWords(r) {
  if (!r) return "";
  const cost = r.credits ? `${r.credits} CREDITS${r.dollars ? ` (${r.dollars})` : ""}` : "";
  return [
    r.move && `MOVE ${r.move}`,
    r.style && `STYLE ${r.style}`,
    r.rights && `RIGHTS ${r.rights}`,
    r.model && `MODEL ${r.model}`,
    r.seconds && `${r.seconds} S`,
    cost,
  ].filter(Boolean).join(" · ");
}

/**
 * The clip's clock: `frames` is each picture's game frames, `show(k)` draws
 * picture `k` and is called when the picture changes, `now()` is the time in
 * milliseconds. `tick()` moves it on by the time since the last; `step(d)`
 * stops it and goes a picture back or on. `kept` is a state to go on from.
 */
export function clipClock({ frames, show, now = () => performance.now(), kept = null }) {
  let at = kept?.at ?? 0;
  let playing = kept?.playing ?? true;
  let speed = kept?.speed ?? 1;
  let last = now();
  let shown = -1;
  const draw = () => {
    const k = pictureAt(frames, at);
    if (k !== shown) { shown = k; show(k); }
  };
  draw();
  return {
    tick() {
      const t = now();
      if (playing) at = (at + ((t - last) / FRAME_MS) * speed) % Math.max(total(frames), 1);
      last = t;
      draw();
    },
    play(on) { playing = on; last = now(); },
    step(d) {
      playing = false;
      at = startOf(frames, (shown + d + frames.length) % frames.length);
      draw();
    },
    setSpeed(s) { speed = s; },
    get playing() { return playing; },
    get speed() { return speed; },
    get picture() { return shown; },
    get at() { return at; },
  };
}

// The page ---------------------------------------------------------------

/** What the owner set on each take, by its address, kept while the page
 *  draws its list again. */
const keptBy = new Map();

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function button(text, title, onClick) {
  const b = el("button", "btn s", text);
  b.type = "button";
  b.title = title;
  b.addEventListener("click", onClick);
  return b;
}

function loaded(src) {
  return new Promise((ok, no) => {
    const img = new Image();
    img.onload = () => ok(img);
    img.onerror = () => no(new Error(`${src} couldn't be read`));
    img.src = src;
  });
}

/**
 * A take on the page, from its address `src`. `zoom` is how much the page
 * enlarges a game pixel; `still` adds the still it started from (a page
 * that shows it already leaves it out); `fallback()` gives what to show
 * when the take can't be read.
 */
export function clipFigure(src, { label = "the clip", zoom = 3, still = false, fallback = null } = {}) {
  const root = el("div", "clip-play");
  root.append(el("p", "pend-said", "READING THE CLIP"));
  void (async () => {
    let v, imgs;
    try {
      const r = await fetch(src);
      v = await r.json();
      if (!r.ok || !v.pictures?.length) throw new Error(v.error ?? `${r.status}`);
      imgs = await Promise.all(v.pictures.map((p) => loaded(p.picture)));
    } catch {
      root.replaceChildren(...(fallback?.() ?? [el("p", "pend-gone", "THE CLIP COULDN'T BE READ")]));
      return;
    }
    root.replaceChildren(...playerParts(src, v, imgs, { label, zoom, still }));
    root.dispatchEvent(new CustomEvent("clip-ready"));
  })();
  return root;
}

function playerParts(src, v, imgs, { label, zoom, still }) {
  const frames = v.pictures.map((p) => Math.max(1, p.frames | 0));
  const kept = keptBy.get(src) ?? { ground: "page" };
  keptBy.set(src, kept);
  const [w, h] = [imgs[0].naturalWidth, imgs[0].naturalHeight];
  const stage = el("div", "clip-stage");
  const canvases = [];
  if (v.size) {
    const small = el("canvas", "clip-game px");
    [small.width, small.height] = v.size;
    small.style.width = `${v.size[0] * zoom}px`;
    small.style.height = `${v.size[1] * zoom}px`;
    small.title = `${label} at the game's size, ${zoom} times as large`;
    canvases.push({ c: small, smooth: true });
  }
  const k = largeZoom(w, h);
  const large = el("canvas", "clip-large px");
  [large.width, large.height] = [w, h];
  large.style.width = `${w * k}px`;
  large.style.height = `${h * k}px`;
  large.title = `${label}, each of its pixels ${k} of the page's`;
  canvases.push({ c: large, smooth: false });
  stage.append(...canvases.map((x) => x.c));
  if (still && v.still) {
    const img = el("img", "clip-still px on-key");
    img.src = v.still;
    img.alt = "the still it started from";
    img.title = "The still the clip started from";
    stage.append(img);
  }
  const says = el("span", "pend-said clip-at");
  const show = (n) => {
    for (const { c, smooth } of canvases) {
      const g = c.getContext("2d");
      g.imageSmoothingEnabled = smooth;
      if (smooth) g.imageSmoothingQuality = "high";
      g.clearRect(0, 0, c.width, c.height);
      g.drawImage(imgs[n], 0, 0, c.width, c.height);
    }
    stage.dataset.picture = String(n);
    says.textContent = `PICTURE ${n + 1} OF ${frames.length} · SHOWN FOR ${frames[n]} OF THE CLIP'S ${total(frames)} GAME FRAMES`;
  };
  const clock = clipClock({ frames, show, kept });
  const keep = () => Object.assign(kept, { at: clock.at, playing: clock.playing, speed: clock.speed });

  const play = button("", "Plays the clip, or stops it on the picture shown", () => { clock.play(!clock.playing); mark(); });
  const back = button("◀", "Stops and goes one picture back", () => { clock.step(-1); mark(); });
  const on = button("▶", "Stops and goes one picture on", () => { clock.step(1); mark(); });
  const speed = button("", "The speed: the game's, a half, a quarter", () => {
    clock.setSpeed(SPEEDS[(SPEEDS.indexOf(clock.speed) + 1) % SPEEDS.length]);
    mark();
  });
  play.classList.add("clip-toggle");
  back.setAttribute("aria-label", "One picture back");
  on.setAttribute("aria-label", "One picture on");
  const grounds = el("span", "seg clip-grounds");
  const setGround = (name) => {
    kept.ground = name;
    for (const g of GROUNDS) stage.classList.toggle(`clip-on-${g}`, g === name);
    for (const b of grounds.children) b.classList.toggle("on", b.dataset.ground === name);
  };
  if (v.clear) {
    for (const g of GROUNDS) {
      const b = button(g.toUpperCase(), `Shows the clip on ${g === "page" ? "the page's own ground" : g === "checker" ? "a checker" : g}`, () => setGround(g));
      b.dataset.ground = g;
      grounds.append(b);
    }
    setGround(kept.ground);
  } else {
    stage.classList.add("clip-on-key");
  }
  function mark() {
    play.textContent = clock.playing ? "PAUSE" : "PLAY";
    speed.textContent = `${clock.speed}x`;
    keep();
  }
  mark();
  const controls = el("div", "clip-controls");
  controls.append(play, back, on, speed, says);

  const loop = () => {
    if (!stage.isConnected) return;
    clock.tick();
    keep();
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);

  const out = [stage, controls];
  if (v.clear) out.push(grounds);
  else out.push(el("p", "pend-said", "AN OLDER TAKE: ITS PICTURES ARE KEPT ON THE KEY COLOUR ONLY."));
  const recipe = recipeWords(v.recipe);
  if (recipe) out.push(el("p", "pend-said clip-recipe", recipe));
  if (v.videos?.length) {
    const row = el("div", "clip-videos");
    for (const x of v.videos) {
      const f = el("figure", "clip-video");
      const vid = el("video");
      vid.src = x.src;
      vid.controls = true;
      vid.loop = true;
      vid.muted = true;
      vid.preload = "none";
      f.append(el("figcaption", "pend-said", x.what.toUpperCase()), vid);
      row.append(f);
    }
    out.push(row, el("p", "pend-said", "THE VIDEOS ARE FOR LOOKING. APPROVE APPROVES THE CLIP ABOVE."));
  }
  return out;
}
