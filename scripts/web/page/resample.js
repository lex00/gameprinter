// The scale a large-art theme is drawn at on the page, and the lanczos
// filter its pictures are shrunk with for a scale under the theme's own
// (docs/mechanic-page.md, "The scale"; GitHub issue 228). No page and no
// canvas in here: pixels in, pixels out, so it runs under Node
// (resample.test.mjs), in the page, and as the page's Worker (the last
// lines), which keeps the filter off the thread that draws.

/** The scales offered for a theme whose pictures are at `own` to a game
 * pixel: its own, then each power of two under it, largest first. */
export function scalesFor(own) {
  const s = Math.floor(Number(own));
  if (!(s >= 1)) return [1];
  const out = [s];
  let k = 1;
  while (k * 2 < s) k *= 2;
  for (; k >= 1 && k < s; k /= 2) out.push(k);
  return out;
}

/** The scale drawn when none is asked for: the one the theme's rules name
 * (`#+ draw_scale N`, `said`) when it is a whole number from 1 to `own`,
 * else the theme's own. A theme at 8 that says 4 is drawn at 4, and 8 is a
 * pick for full screen; a theme that says nothing is drawn as it was
 * made. */
export function defaultScale(own, said) {
  const k = Number(said);
  return Number.isInteger(k) && k >= 1 && k <= own ? k : own;
}

/** The scale drawn: `asked` when it is a whole number from 1 to `own`,
 * else the default (`defaultScale`, with what the theme's rules said). */
export function pickScale(own, asked, said) {
  const k = Number(asked);
  return Number.isInteger(k) && k >= 1 && k <= own ? k : defaultScale(own, said);
}

const sinc = (x) => {
  if (x === 0) return 1;
  const p = Math.PI * x;
  return Math.sin(p) / p;
};

/** For each of `to` pixels, the first of the `from` pixels it is made of
 * and their weights (summing to 1): lanczos with `a` lobes, widened by
 * the shrink so every source pixel counts. The edge is the edge pixel
 * again. */
function taps(from, to, a) {
  const ratio = from / to;
  const wide = Math.max(1, ratio);
  const reach = a * wide;
  const out = [];
  for (let i = 0; i < to; i++) {
    const mid = (i + 0.5) * ratio;
    const first = Math.floor(mid - reach);
    const last = Math.ceil(mid + reach);
    const at = [];
    const w = [];
    let sum = 0;
    for (let j = first; j <= last; j++) {
      const x = (j + 0.5 - mid) / wide;
      if (x <= -a || x >= a) continue;
      const v = sinc(x) * sinc(x / a);
      if (v === 0) continue;
      at.push(Math.min(from - 1, Math.max(0, j)));
      w.push(v);
      sum += v;
    }
    out.push({ at: Int32Array.from(at), w: Float32Array.from(w, (v) => v / sum) });
  }
  return out;
}

/** An RGBA picture (`data` of 4 bytes a pixel, not premultiplied, as a
 * canvas's ImageData holds them) made `dw` by `dh` with a lanczos filter
 * of `a` lobes: `{ data, width, height }`, the same kind of bytes. The
 * colours are multiplied by their alpha while they are filtered, so a
 * see-through pixel's colour never leaks into the edge beside it. */
export function lanczos(src, dw, dh, a = 3) {
  const { data, width: sw, height: sh } = src;
  if (!(sw > 0 && sh > 0 && dw > 0 && dh > 0)) throw new Error(`can't make a ${sw} by ${sh} picture ${dw} by ${dh}`);
  if (data.length !== sw * sh * 4) throw new Error(`a ${sw} by ${sh} picture is ${sw * sh * 4} bytes, not ${data.length}`);
  // Across: sw by sh to dw by sh, premultiplied on the way in.
  const tx = taps(sw, dw, a);
  const mid = new Float32Array(dw * sh * 4);
  const row = new Float32Array(sw * 4);
  for (let y = 0; y < sh; y++) {
    const from = y * sw * 4;
    for (let i = 0; i < sw * 4; i += 4) {
      const al = data[from + i + 3];
      const m = al / 255;
      row[i] = data[from + i] * m;
      row[i + 1] = data[from + i + 1] * m;
      row[i + 2] = data[from + i + 2] * m;
      row[i + 3] = al;
    }
    let o = y * dw * 4;
    for (let x = 0; x < dw; x++) {
      const { at, w } = tx[x];
      let [r, g, b, al] = [0, 0, 0, 0];
      for (let k = 0; k < w.length; k++) {
        const s = at[k] * 4;
        const v = w[k];
        r += row[s] * v;
        g += row[s + 1] * v;
        b += row[s + 2] * v;
        al += row[s + 3] * v;
      }
      mid[o++] = r;
      mid[o++] = g;
      mid[o++] = b;
      mid[o++] = al;
    }
  }
  // Down: dw by sh to dw by dh, the alpha divided out again.
  const ty = taps(sh, dh, a);
  const out = new Uint8ClampedArray(dw * dh * 4);
  const line = dw * 4;
  const acc = new Float32Array(line);
  for (let y = 0; y < dh; y++) {
    const { at, w } = ty[y];
    acc.fill(0);
    for (let k = 0; k < w.length; k++) {
      const s = at[k] * line;
      const v = w[k];
      for (let i = 0; i < line; i++) acc[i] += mid[s + i] * v;
    }
    const o = y * line;
    for (let i = 0; i < line; i += 4) {
      const al = Math.min(255, Math.max(0, acc[i + 3]));
      if (al < 0.5) continue;
      const m = 255 / al;
      // A Uint8ClampedArray rounds and clamps what it is given.
      out[o + i] = acc[i] * m;
      out[o + i + 1] = acc[i + 1] * m;
      out[o + i + 2] = acc[i + 2] * m;
      out[o + i + 3] = al;
    }
  }
  return { data: out, width: dw, height: dh };
}

// As a Worker (the page opens this file as one): each message is a
// picture to shrink, `{ id, data, width, height, dw, dh }`, answered with
// `{ id, data }` or `{ id, error }`. The bytes are moved, not copied.
if (typeof WorkerGlobalScope !== "undefined" && globalThis instanceof WorkerGlobalScope) {
  globalThis.onmessage = (e) => {
    const { id, data, width, height, dw, dh } = e.data;
    try {
      const out = lanczos({ data, width, height }, dw, dh);
      globalThis.postMessage({ id, data: out.data }, [out.data.buffer]);
    } catch (err) {
      globalThis.postMessage({ id, error: String(err?.message ?? err) });
    }
  };
}
