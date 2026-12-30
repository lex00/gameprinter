// A picture of a large-art frame painted on the canvas (preview.js's
// `drawArt`), kept in here so it runs under Node (art-depth.test.mjs) and
// in the page: one draw of the frame's list, with the transform and the
// per-line layer of a theme on the new format (GitHub issue 297). The
// frame's draws come in the order they are painted, the last on top, so
// depth by place is the module's (gp_present::art::depth) and this paints
// what it is given.
//
// The Rust painter (gp_look::paint) draws the same: a transform about the
// middle of the draw's box, and a layer's line over the same rows and
// columns of the canvas (`lineStrips` here, `line_span` there). A turned
// or scaled draw is held to the Rust painter's pixels in a real browser
// (painters.test.mjs; GitHub issue 321).

// One part in this many of a transform's first four numbers and of a
// line's scale (gp_present::place::ONE).
export const ONE = 1024;

// How wide, in a picture's pixels, a part of it that shows one point is.
const THIN = 1 / 512;

// Has `ctx` weigh the four pixels nearest a point of a picture by how near
// each is, for a picture drawn `sx` by `sy` canvas pixels to each of its own.
// A canvas painted by the graphics card does. One painted by the processor
// weighs in sixteenths of a pixel, rounded down, at the quality a canvas
// starts with, "low": up to 26 of 255 from the other on a picture's sharpest
// pixels, 3.7 on average (GitHub issue 407). At "medium" it weighs as the
// graphics card does. There it also takes a smaller copy of its own making
// once `sx` times `sy` is under a half, which the graphics card's canvas does
// not: so a picture drawn small is halved here first (`halvings`, `copyOf`),
// and what is still under a half, as a picture one pixel long is, stays at
// "low". The tools' painter weighs by how near (`between_pixels`).
function exact(ctx, sx, sy) {
  ctx.imageSmoothingQuality = sx * sy > 0.505 ? "medium" : "low";
}

// Whether the transform `t` leaves a box on whole canvas pixels as it is: it is
// painted as one with none.
const still = (t, box, u) => t.every((v, i) => v === (i === 0 || i === 3 ? ONE : 0)) && box.every((v) => Number.isInteger(v * u));

// Puts the canvas at the top left of a draw's box `[x, y, w, h]`
// (sixteenths of a game pixel, `u` canvas pixels to one) under the
// transform `t`, `[a, b, c, d, e, f]` about the box's middle: a to d in
// 1024ths, e and f in sixteenths of a game pixel. What is drawn after, at
// (0, 0) with the box's size, lands where the transform puts the box.
export function turn(ctx, t, x, y, w, h, u) {
  ctx.translate((x + w / 2) * u, (y + h / 2) * u);
  ctx.transform(t[0] / ONE, t[1] / ONE, t[2] / ONE, t[3] / ONE, t[4] * u, t[5] * u);
  ctx.translate((-w * u) / 2, (-h * u) / 2);
}

// A per-line layer's strips on the canvas: for each line `[row, src,
// scale, shift]` the picture's row `sy` drawn over `dx, dy, dw, dh`. The
// layer's box starts at `x` and is `w` wide (sixteenths of a game pixel),
// `k` canvas pixels to a game pixel, the picture `pw` by `ph`. The
// picture's middle is at the box's middle plus the line's shift.
export function lineStrips(lines, x, w, k, pw, ph) {
  const u = k / 16;
  return lines.map(([row, src, scale, shift]) => {
    const wide = (scale / ONE) * k;
    const mid = (x + w / 2) * u + shift * u;
    return {
      sy: Math.max(0, Math.min(ph - 1, Math.floor(src / 16))),
      dx: mid - (pw * wide) / 2,
      dy: row * k,
      dw: pw * wide,
      dh: k,
    };
  });
}

// One strip of a per-line layer (`lineStrips`), over the whole canvas pixels
// whose middles it covers, as the tools' painter has it: a canvas painted by
// the graphics card smooths a strip's ends that lie between two pixels, and two
// pictures side by side would show what is behind them there (GitHub issue
// 347). So the pixels it covers whole are one image, and one it covers in part
// at an end is an image of its own, of the one point it shows. The canvas
// smooths the picture's row into the rows beside it. A line drawn narrow shows
// a copy of the picture halved across (`halvings`).
function paintStrip(ctx, whole, { sy, dx, dy, dw, dh }) {
  const img = copyOf(whole, [halvings(whole.width / dw, whole.width), 0]);
  const wide = dw / img.width;
  const [first, last] = [Math.round(dx), Math.round(dx + dw)];
  const [a, b] = [Math.max(first, Math.ceil(dx - 1e-6)), Math.min(last, Math.floor(dx + dw + 1e-6))];
  const point = (x) => {
    const u = (x + 0.5 - dx) / wide - THIN / 2;
    ctx.drawImage(img, Math.max(0, Math.min(img.width - THIN, u)), sy, THIN, 1, x, dy, 1, dh);
  };
  exact(ctx, wide, dh);
  for (let x = first; x < Math.min(a, last); x++) point(x);
  if (b > a) {
    const from = Math.max(0, (a - dx) / wide);
    ctx.drawImage(img, from, sy, Math.min(img.width - from, (b - a) / wide), 1, a, dy, b - a, dh);
  }
  for (let x = Math.max(a, b); x < last; x++) point(x);
}

// The most of a picture's pixels a canvas pixel goes over before a copy half
// the size is shown, and how many halvings bring `step` of a picture `size`
// pixels long under it: the tools' painter's (`halvings`). It is under the
// square root of 2, where a canvas painted by the processor starts on a
// smaller copy of its own (`exact`).
const STEP = 1.4;
function halvings(step, size) {
  let n = 0;
  for (; step > STEP && size >> n > 1; n++) step /= 2;
  return n;
}

// A picture's bytes at half its size, rounded down, across or down: each pixel
// the average of the part of the picture it stands on, weighed by opacity, in
// whole numbers as the tools' painter has it (gp_look::paint, `halved`).
export function halved({ data, width, height }, across) {
  const [own, to] = across ? [width, Math.max(1, width >> 1)] : [height, Math.max(1, height >> 1)];
  const [w, h] = across ? [to, height] : [width, to];
  const out = new Uint8ClampedArray(w * h * 4);
  // From one pixel to the next the way that is halved.
  const next = across ? 4 : 4 * width;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const at = across ? x : y;
      const [lo, hi] = [at * own, (at + 1) * own];
      const first = across ? 4 * y * width : 4 * x;
      let [r, g, b, all] = [0, 0, 0, 0];
      for (let n = Math.floor(lo / to); n * to < hi; n++) {
        const from = first + n * next;
        const a = data[from + 3] * (Math.min(hi, (n + 1) * to) - Math.max(lo, n * to));
        r += data[from] * a;
        g += data[from + 1] * a;
        b += data[from + 2] * a;
        all += a;
      }
      const a = Math.max(1, all);
      const half = Math.floor(a / 2);
      const o = 4 * (y * w + x);
      out[o] = Math.floor((r + half) / a);
      out[o + 1] = Math.floor((g + half) / a);
      out[o + 2] = Math.floor((b + half) / a);
      out[o + 3] = Math.floor((all + Math.floor(own / 2)) / own);
    }
  }
  return { data: out, width: w, height: h };
}

// Smaller copies of a ground's picture, each made the first time a strip shows
// it: far off a canvas pixel goes over many of the picture's, and the four
// nearest alone flicker as the camera moves (GitHub issue 360). `by` is how
// many times it is halved across and down: across first, then down, each from
// the one before it.
const copies = new WeakMap();
function copyOf(img, [across, down]) {
  if (!across && !down) return img;
  if (!copies.has(img)) copies.set(img, new Map());
  const made = copies.get(img);
  const bytes = (a, d) => {
    if (!a && !d) {
      const c = new OffscreenCanvas(img.width, img.height).getContext("2d", { willReadFrequently: true });
      c.drawImage(img, 0, 0);
      return c.getImageData(0, 0, img.width, img.height);
    }
    const key = `${a},${d}`;
    if (!made.has(key)) made.set(key, halved(d ? bytes(a, d - 1) : bytes(a - 1, 0), !d));
    return made.get(key);
  };
  const own = bytes(across, down);
  if (!own.canvas) {
    own.canvas = new OffscreenCanvas(own.width, own.height);
    own.canvas.getContext("2d").putImageData(new ImageData(own.data, own.width, own.height), 0, 0);
  }
  return own.canvas;
}

// A turned layer's lines (gp_present::place::Slant; GitHub issue 341): for
// each `[row, x, y, dx, dy, ex, ey, off]` the canvas's box `box` of the line and
// the matrix `m` that puts the picture there, so that the middle of the
// line's left end shows the picture's point `x, y`, a game pixel to the right
// `dx, dy` on, and one down `ex, ey` on, in 65536ths of a picture's pixel. A
// line whose two steps are along one line has no matrix, and is left out.
// The layer's box starts at `x0` and is `w` wide (sixteenths of a game pixel),
// `k` canvas pixels to a game pixel.
//
// A line that says how many rows `off` the horizon is (65536ths) is a plane a
// camera sees, whose steps are not the same all through the line (GitHub issue
// 362): it is a strip for each of the canvas's rows, with the plane's own
// steps there, `ex, ey` the step down at the line's left end. A canvas row
// past the horizon shows what the line's middle does. The tools' painter
// (gp_look::paint, `slant`) has the same steps.
//
// `by` is which copy of the picture, `pw` by `ph`, the strip shows, and the
// matrix is that copy's (`copyOf`).
export function slantStrips(slants, x0, w, k, [pw, ph] = [1, 1]) {
  const one = 65536 * k;
  const left = (x0 * k) / 16;
  const wide = (w * k) / 16;
  const out = [];
  const strip = (top, high, x, y, dx, dy, ex, ey) => {
    // From the canvas to the picture: a and b across, c and d down.
    const by = [halvings(Math.max(Math.abs(dx), Math.abs(ex)) / one, pw), halvings(Math.max(Math.abs(dy), Math.abs(ey)) / one, ph)];
    const [u, v] = [Math.max(1, pw >> by[0]) / pw, Math.max(1, ph >> by[1]) / ph];
    const [a, b, c, d] = [(dx / one) * u, (dy / one) * v, (ex / one) * u, (ey / one) * v];
    const det = a * d - b * c;
    if (det === 0) return;
    const m = { a: d / det, b: -b / det, c: -c / det, d: a / det, e: 0, f: 0 };
    const [px, py] = [(x / 65536) * u, (y / 65536) * v];
    m.e = left - (m.a * px + m.c * py);
    m.f = top + high / 2 - (m.b * px + m.d * py);
    out.push({ box: [left, top, wide, high], m, by });
  };
  for (const [row, x, y, dx, dy, ex, ey, off] of slants) {
    if (!off) {
      strip(row * k, k, x, y, dx, dy, ex, ey);
      continue;
    }
    const far = off / 65536;
    // The step down at the box's middle, for the matrix: a strip's pixels are
    // all on its middle, so only the place there is the plane's to the pixel.
    const mid = w / 32 / far;
    const [mx, my] = [ex - mid * dx, ey - mid * dy];
    for (let i = 0; i < k; i++) {
      const t = (i + 0.5) / k - 0.5;
      const on = (far + t) * far > 0;
      const s = on ? far / (far + t) : 1;
      const down = on ? t * s : 0;
      strip(row * k + i, 1, x + ex * down, y + ey * down, dx * s, dy * s, mx * s * s, my * s * s);
    }
  }
  return out;
}

// A box of a colour (`["fill", [r, g, b]]`) of the frame's list: the draw
// `d` over whole canvas pixels, as the Rust painter has it, one each way at
// least, so a small one that lies between pixels is as strong as it says and
// no edge of it is smoothed. `k` canvas pixels to a game pixel. The canvas is
// left at the draw's strength.
export function paintFill(ctx, d, k) {
  const [src, x, y, w, h, , , alpha] = d;
  const px = (v) => Math.trunc((v * k) / 16);
  ctx.globalAlpha = alpha / 255;
  ctx.fillStyle = `rgb(${src[1].join(",")})`;
  ctx.fillRect(px(x), px(y), Math.max(1, px(w)), Math.max(1, px(h)));
}

// One picture of the frame: `img` over the draw `d`, `[src, x, y, w, h,
// flipX, flipY, alpha, cut, clip, transform, lines, slants]` as the module's
// frame gives it (a module from before the new format gives no transform and
// no lines, and only a turned layer has slants). `k` canvas pixels to a game pixel; `sized(img)` gives the image
// to draw into the box (a smaller copy at a smaller scale).
// A letter of a theme's font (gp_present::font): the module's picture of
// it, `[w, h]` as two little-endian u32s and then how much of each pixel it
// covers, as RGBA in `color`.
export function letterPixels(bytes, color) {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const [w, h] = [v.getUint32(0, true), v.getUint32(4, true)];
  const rgba = new Uint8ClampedArray(w * h * 4);
  for (let i = 0; i < w * h; i++) {
    rgba.set(color, 4 * i);
    rgba[4 * i + 3] = bytes[8 + i];
  }
  return { w, h, rgba };
}

// Puts a letter's picture `img` on the canvas where draw `d` has it, one
// pixel to one: its place is a whole canvas pixel at `k` pixels to a game
// pixel, rounded down (gp_present::art::Src::Letter; the tools' painter,
// gp_look::paint, puts the same picture there).
export function paintLetter(ctx, img, d, k) {
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(img, Math.floor((d[1] * k) / 16), Math.floor((d[2] * k) / 16));
}

// Paints a part of a picture (`["part", file, [x, y, w, h], [W, H]]`, a
// panel's; gp_present::art::panel) in the draw's box, which is on whole
// canvas pixels. The part and the whole picture's size are in one unit, so
// `img` may be the picture at any size. One way it is drawn larger than it
// is, it starts and ends at the middle of its edge pixels where the picture
// goes on past them: a canvas may smooth in what lies beside the box it is
// given. Drawn small it is a part of a smaller copy (`halvings`). The tools'
// painter (gp_look::paint, `part`) takes the same.
export function paintPart(ctx, whole, d, k) {
  const [src, ...rest] = d;
  const [x, y, w, h] = rest.slice(0, 4).map((v) => Math.floor((v * k) / 16));
  if (w < 1 || h < 1) return;
  const step = (i, own, to) => halvings((src[2][i + 2] * own) / src[3][i] / to, own);
  const img = copyOf(whole, [step(0, whole.width, w), step(1, whole.height, h)]);
  const taken = (i, own, to) => {
    const [at, len] = [src[2][i], src[2][i + 2]].map((v) => (v * own) / src[3][i]);
    if (to <= len) return [at, len];
    const [a, b] = [at > 0 ? 0.5 : 0, at + len < own ? 0.5 : 0];
    return [at + a, Math.max(len - a - b, 1 / 1024)];
  };
  const [[sx, sw], [sy, sh]] = [taken(0, img.width, w), taken(1, img.height, h)];
  ctx.imageSmoothingEnabled = true;
  exact(ctx, w / sw, h / sh);
  ctx.drawImage(img, sx, sy, sw, sh, x, y, w, h);
  ctx.imageSmoothingQuality = "low";
}

// A turned layer's strips: the picture repeated without end, a strip of it
// under its own matrix for each line.
function paintSlants(ctx, img, slants, x, w, k) {
  const all = new Map();
  for (const s of slantStrips(slants, x, w, k, [img.width, img.height])) {
    const key = s.by.join();
    if (!all.has(key)) all.set(key, ctx.createPattern(copyOf(img, s.by), "repeat"));
    const own = all.get(key);
    own.setTransform(s.m);
    exact(ctx, Math.hypot(s.m.a, s.m.b), Math.hypot(s.m.c, s.m.d));
    ctx.fillStyle = own;
    ctx.fillRect(...s.box);
  }
}

// Whether the transform `t` only scales a box and moves it: it stays upright.
const upright = (t) => t[1] === 0 && t[2] === 0 && t[0] > 0 && t[3] > 0;

// The canvas pixels a box from `lo`, `len` long, lies on one way, as the parts
// it is painted in: the pixels it covers whole together, and each one it
// covers in part alone. `at` and `n` are a part's first pixel and how many,
// `cover` how much of them the box covers, and `lo` and `len` where a picture
// `own` pixels long is put to paint them. For the whole pixels that is the box.
// For a pixel covered in part it is the picture at its own size with the point
// the pixel's middle shows on that middle, the picture's edge held past it: so
// the picture covers the pixel whole.
function parts(lo, len, own) {
  const hi = lo + len;
  const [first, last] = [Math.floor(lo + 1e-6), Math.ceil(hi - 1e-6)];
  const [a, b] = [Math.ceil(lo - 1e-6), Math.floor(hi + 1e-6)];
  const out = [];
  const point = (p) => {
    const cover = Math.min(p + 1, hi) - Math.max(p, lo);
    const shown = Math.max(0.5, Math.min(own - 0.5, ((p + 0.5 - lo) * own) / len));
    if (cover > 0) out.push({ at: p, n: 1, cover, lo: p + 0.5 - shown, len: own });
  };
  for (let p = first; p < Math.min(a, last); p++) point(p);
  if (b > a) out.push({ at: a, n: b - a, cover: 1, lo, len });
  for (let p = Math.max(a, b); p < last; p++) point(p);
  return out;
}

// A picture scaled and not turned (a body a view makes smaller far off), in
// the box draw `d`'s transform gives it. The box lies between the canvas's
// pixels, and a canvas gives a pixel at the box's top or bottom edge a
// quarter, a half, three quarters or all of the picture where the box covers
// another part of it: a bright foot was an eighth of its colour off (GitHub
// issue 402). So nothing is left to the canvas's edges here. The pixels the
// box covers whole are painted cut to themselves, and each row, column and
// corner it covers in part is painted alone, cut to its whole pixels and as
// strong as the part covered, as the tools' painter has it (gp_look::paint,
// `Turned::back`). Drawn small, a smaller copy of the picture is shown
// (`halvings`).
function paintUpright(ctx, whole, d, u) {
  const [, x, y, w, h, fx, fy, , cut, , tf] = d;
  const [W, H] = [(w * u * tf[0]) / ONE, (h * u * tf[3]) / ONE];
  const img = ctx.imageSmoothingEnabled ? copyOf(whole, [halvings(whole.width / W, whole.width), halvings(whole.height / H, whole.height)]) : whole;
  exact(ctx, W / img.width, H / img.height);
  const [X, Y] = [(x + w / 2 + tf[4]) * u - W / 2, (y + h / 2 + tf[5]) * u - H / 2];
  // The cuts are on the screen, before any flip.
  if (cut?.length) {
    const [kx, ky] = [W / (w / 16), H / (h / 16)];
    ctx.beginPath();
    ctx.rect(X, Y, W, H);
    for (const [cx0, cy0, cw, ch] of cut) ctx.rect(X + cx0 * kx, Y + cy0 * ky, cw * kx, ch * ky);
    ctx.clip("evenodd");
  }
  const strong = ctx.globalAlpha;
  const across = parts(X, W, img.width);
  for (const row of parts(Y, H, img.height))
    for (const col of across) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(col.at, row.at, col.n, row.n);
      ctx.clip();
      ctx.globalAlpha = strong * row.cover * col.cover;
      ctx.translate(col.lo + (fx ? col.len : 0), row.lo + (fy ? row.len : 0));
      ctx.scale(fx ? -1 : 1, fy ? -1 : 1);
      ctx.drawImage(img, 0, 0, col.len, row.len);
      ctx.restore();
    }
}

// A turned box's bounds on the canvas and the lengths its edges are smoothed
// over. `m` puts the box, `W` by `H` from its top left, on the canvas. A
// pixel at an edge takes the part of it the box covers, counted across the
// box and down it by themselves, each from the pixel's middle: all of it half
// a pixel inside the edge, none half a pixel outside, as the tools' painter
// has it (gp_look::paint, `Turned::back`). `steps` are a canvas pixel's
// length across the box and down it, at most.
function turnedBox([a, b, c, d, e, f], W, H) {
  const det = a * d - b * c;
  const xs = [e, a * W + e, c * H + e, a * W + c * H + e];
  const ys = [f, b * W + f, d * H + f, b * W + d * H + f];
  return {
    steps: [Math.hypot(d, c) / Math.abs(det), Math.hypot(b, a) / Math.abs(det)],
    bounds: [Math.floor(Math.min(...xs)), Math.floor(Math.min(...ys)), Math.ceil(Math.max(...xs)), Math.ceil(Math.max(...ys))],
  };
}

// A picture with its edge held past it: `pad` more pixels a side, each the
// edge pixel nearest it. Made once for a picture and a pad.
const held = new WeakMap();
function heldPast(img, pad) {
  if (!held.has(img)) held.set(img, new Map());
  const made = held.get(img);
  if (!made.has(pad)) {
    const [w, h] = [img.width, img.height];
    const c = new OffscreenCanvas(w + 2 * pad, h + 2 * pad);
    const g = c.getContext("2d");
    g.imageSmoothingEnabled = false;
    const ends = (n) => [
      [0, 1, 0, pad],
      [0, n, pad, n],
      [n - 1, 1, pad + n, pad],
    ];
    for (const [sy, sh, dy, dh] of ends(h)) for (const [sx, sw, dx, dw] of ends(w)) g.drawImage(img, sx, sy, sw, sh, dx, dy, dw, dh);
    made.set(pad, c);
  }
  return made.get(pad);
}

// A picture under a transform that turns it (or flips it by a scale under
// 0), `from.img` drawn over the box `W` by `H` that `m` puts on the canvas.
// Its edges are not left to the canvas. One painted by the processor counts
// a pixel's cover on four lines across it, so a box's edge that lies nearly
// level has only quarters of a pixel there, up to an eighth of one off: 32 of
// 255 where a dark edge is over white (GitHub issue 405). One painted by the
// graphics card has the area. So the picture is painted on a sheet with its
// edge held past the box, each edge is faded over the one pixel the tools'
// painter fades it over (`turnedBox`), by a gradient, which a canvas works
// out for each pixel's middle, and the sheet is laid on the canvas pixel for
// pixel. `from.img` is the picture with `from.pad` of its pixels more a side,
// its own `from.w` by `from.h`. `flip` is `[fx, fy]` and `cut` the draw's cuts
// in the box's units, `k` to a game pixel.
function paintTurned(ctx, from, m, W, H, flip, cut, k) {
  const { steps, bounds } = turnedBox(m, W, H);
  if (!steps.every(Number.isFinite)) return;
  const [x0, y0] = [Math.max(0, bounds[0]), Math.max(0, bounds[1])];
  const [w, h] = [Math.min(ctx.canvas.width, bounds[2]) - x0, Math.min(ctx.canvas.height, bounds[3]) - y0];
  if (w < 1 || h < 1) return;
  const on = sheetOf(1, w, h);
  const [kx, ky] = [W / from.w, H / from.h];
  // How far past the box the sheet is painted, in the box's units.
  const [rx, ry] = [from.pad * kx, from.pad * ky];
  // And how far its edges are cleared: past the canvas's own edge of it.
  const [fx, fy] = [rx + 2 * steps[0], ry + 2 * steps[1]];
  on.setTransform(m[0], m[1], m[2], m[3], m[4] - x0, m[5] - y0);
  on.globalCompositeOperation = "source-over";
  on.imageSmoothingEnabled = ctx.imageSmoothingEnabled;
  exact(on, Math.hypot(m[0], m[1]) * kx, Math.hypot(m[2], m[3]) * ky);
  on.save();
  on.translate(flip[0] ? W : 0, flip[1] ? H : 0);
  on.scale(flip[0] ? -1 : 1, flip[1] ? -1 : 1);
  on.drawImage(from.img, 0, 0, from.w + 2 * from.pad, from.h + 2 * from.pad, -rx, -ry, W + 2 * rx, H + 2 * ry);
  on.restore();
  // Each edge fades what is on the sheet out, from half a step inside it to
  // half a step outside, and takes all that is further out. A band goes on
  // past its fade, where it takes nothing: the canvas fills a pixel at the
  // band's own edge only in part.
  on.globalCompositeOperation = "destination-out";
  const [ex, ey] = [m[4] - x0, m[5] - y0];
  for (const down of [false, true]) {
    const [len, step, far] = down ? [H, steps[1], fy] : [W, steps[0], fx];
    // The sheet with the edge at 0 and a step 1 long, the box toward more.
    const edge = (end) => {
      const [i, j, s] = [down ? 2 : 0, down ? 3 : 1, end ? -step : step];
      const to = [m[0], m[1], m[2], m[3], ex + (end ? m[i] * len : 0), ey + (end ? m[j] * len : 0)];
      [to[i], to[j]] = [m[i] * s, m[j] * s];
      on.setTransform(...to);
    };
    const band = (lo, hi) => (down ? on.fillRect(-fx, lo, W + 2 * fx, hi - lo) : on.fillRect(lo, -fy, hi - lo, H + 2 * fy));
    edge(false);
    if (len < step) {
      // A box thinner than a pixel is nowhere whole: one fade, up to its
      // middle and down again.
      const g = down ? on.createLinearGradient(0, -0.5, 0, len / step + 0.5) : on.createLinearGradient(-0.5, 0, len / step + 0.5, 0);
      [1, 0.5 - len / (2 * step), 1].forEach((a, n) => g.addColorStop(n / 2, `rgba(0,0,0,${a})`));
      on.fillStyle = g;
      band(-far / step, (len + far) / step);
      continue;
    }
    on.fillStyle = fades(on)[+down];
    band(-far / step, 2);
    edge(true);
    band(-far / step, 2);
  }
  // The cuts are on the screen, before any flip.
  if (cut?.length) {
    ctx.setTransform(...m);
    ctx.beginPath();
    ctx.rect(-fx, -fy, W + 2 * fx, H + 2 * fy);
    for (const [cx0, cy0, cw, ch] of cut) ctx.rect(cx0 * k, cy0 * k, cw * k, ch * k);
    ctx.clip("evenodd");
  }
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(on.canvas, 0, 0, w, h, x0, y0, w, h);
}

// What takes an edge out, across and down: all of what is half a pixel
// outside 0, none of what is half a pixel inside. Made once.
let faded = null;
function fades(ctx) {
  faded ??= [ctx.createLinearGradient(-0.5, 0, 0.5, 0), ctx.createLinearGradient(0, -0.5, 0, 0.5)].map((g) => {
    g.addColorStop(0, "rgba(0,0,0,1)");
    g.addColorStop(1, "rgba(0,0,0,0)");
    return g;
  });
  return faded;
}

// How many pixels past its edge a picture is held for `paintTurned`, where
// `step` of the box's units are a canvas pixel and `k` one of the picture's:
// to where the fade ends and a canvas pixel on, and half a pixel for the
// smoothing. A power of two, so a picture has few copies, and 64 at most: a
// picture drawn under a fortieth of its size has an edge pixel a little
// clearer than the tools' painter has it.
function padOf(step, k) {
  let pad = 1;
  while (pad < 64 && pad < (1.5 * step) / k + 0.5) pad *= 2;
  return pad;
}

// The canvas `m` gives a draw's box `[x, y, w, h]` under its transform `t`,
// `u` canvas pixels to a sixteenth of a game pixel: what `turn` sets.
function turned(t, x, y, w, h, u) {
  const [a, b, c, d] = [t[0] / ONE, t[1] / ONE, t[2] / ONE, t[3] / ONE];
  const [W, H] = [w * u, h * u];
  return [a, b, c, d, (x + w / 2 + t[4]) * u - (a * W + c * H) / 2, (y + h / 2 + t[5]) * u - (b * W + d * H) / 2];
}

// Whether the transform `t` leaves the box on whole canvas pixels with its
// sides along them, a quarter turn or a flip: no edge of it covers a pixel
// in part.
function square(t, [x, y, w, h], u) {
  if ((t[1] || t[2]) && (t[0] || t[3])) return false;
  const [W, H] = [w * u, h * u];
  const m = turned(t, x, y, w, h, u);
  // Two corners across the box from each other.
  return [m[4], m[5], m[0] * W + m[2] * H + m[4], m[1] * W + m[3] * H + m[5]].every((v) => Math.abs(v - Math.round(v)) < 1e-9);
}

// The canvases a turned picture is painted on before it is laid, clear over
// `w` by `h`, each as large as the largest asked for: `n` 0 a leaning layer
// painted level, 1 what `paintTurned` lays.
const sheets = [null, null];
function sheetOf(n, w, h) {
  const had = sheets[n];
  if (!had || had.canvas.width < w || had.canvas.height < h) {
    const side = (v, old) => Math.max(Math.ceil(v), old ?? 0);
    sheets[n] = new OffscreenCanvas(side(w, had?.canvas.width), side(h, had?.canvas.height)).getContext("2d");
  }
  const sheet = sheets[n];
  sheet.setTransform(1, 0, 0, 1, 0, 0);
  sheet.clearRect(0, 0, w, h);
  return sheet;
}

// The picture `img` with every colour `white` of 255 of the way to white,
// each pixel as covered as it was: a body in a burst of light (GitHub issue
// 447; the fourteenth of a draw). The tools' painter makes the same
// (`whitened`, gp_look::paint).
export function whitened(img, white) {
  const on = new OffscreenCanvas(img.width, img.height).getContext("2d");
  on.drawImage(img, 0, 0);
  on.globalCompositeOperation = "source-atop";
  on.globalAlpha = white / 255;
  on.fillStyle = "#fff";
  on.fillRect(0, 0, img.width, img.height);
  return on.canvas;
}

export function paintPicture(ctx, img, d, k, sized = (i) => i) {
  const [, x, y, w, h, fx, fy, , cut, clip, tf, lines, slants] = d;
  const u = k / 16;
  ctx.save();
  if (clip) {
    ctx.beginPath();
    ctx.rect(clip[0] * u, clip[1] * u, clip[2] * u, clip[3] * u);
    ctx.clip();
  }
  if (lines?.length) {
    // Each line is a strip of an image, never a pixel read back.
    for (const s of lineStrips(lines, x, w, k, img.width, img.height)) paintStrip(ctx, img, s);
    ctx.restore();
    return;
  }
  if (slants?.length) {
    if (tf) {
      // One seen by a camera that leans (GitHub issue 326) is painted level
      // on a sheet of its own, which is turned as a picture is: turned strip
      // by strip, each strip's smoothed edges would let what is behind through.
      const [W, H] = [w * u, h * u];
      const [across, down] = [Math.ceil(W), Math.ceil(H)];
      const m = turned(tf, x, y, w, h, u);
      const { steps } = turnedBox(m, W, H);
      const pad = Math.max(padOf(steps[0], 1), padOf(steps[1], 1));
      const [wide, high] = [across + 2 * pad, down + 2 * pad];
      const on = sheetOf(0, wide, high);
      on.globalCompositeOperation = "source-over";
      on.setTransform(1, 0, 0, 1, pad - x * u, pad - y * u);
      on.imageSmoothingEnabled = ctx.imageSmoothingEnabled;
      paintSlants(on, img, slants, x, w, k);
      // Its edge rows and columns once more past them: a canvas smooths in
      // what lies beside the part it is given, and the sheet is kept from one
      // layer to the next, so an older layer showed at this one's edge
      // (GitHub issue 401). The tools' painter holds the edge too (`smooth`).
      on.setTransform(1, 0, 0, 1, 0, 0);
      on.imageSmoothingEnabled = false;
      on.drawImage(on.canvas, 0, pad, wide, 1, 0, 0, wide, pad);
      on.drawImage(on.canvas, 0, pad + down - 1, wide, 1, 0, pad + down, wide, pad);
      on.drawImage(on.canvas, pad, 0, 1, high, 0, 0, pad, high);
      on.drawImage(on.canvas, pad + across - 1, 0, 1, high, pad + across, 0, pad, high);
      paintTurned(ctx, { img: on.canvas, pad, w: W, h: H }, m, W, H, [false, false], null, k);
    } else paintSlants(ctx, img, slants, x, w, k);
    ctx.restore();
    return;
  }
  if (tf && upright(tf) && !still(tf, [x, y, w, h], u)) {
    paintUpright(ctx, sized(img), d, u);
    ctx.restore();
    return;
  }
  if (tf && !still(tf, [x, y, w, h], u) && !square(tf, [x, y, w, h], u)) {
    const m = turned(tf, x, y, w, h, u);
    const { steps } = turnedBox(m, w * u, h * u);
    const whole = sized(img);
    const by = [(steps[0] * whole.width) / (w * u), (steps[1] * whole.height) / (h * u)];
    const own = ctx.imageSmoothingEnabled ? copyOf(whole, [halvings(by[0], whole.width), halvings(by[1], whole.height)]) : whole;
    const pad = Math.max(padOf(steps[0], (w * u) / own.width), padOf(steps[1], (h * u) / own.height));
    paintTurned(ctx, { img: heldPast(own, pad), pad, w: own.width, h: own.height }, m, w * u, h * u, [fx, fy], cut, k);
    ctx.restore();
    return;
  }
  if (tf) turn(ctx, tf, x, y, w, h, u);
  else ctx.translate(x * u, y * u);
  // The cuts are on the screen, before any flip.
  if (cut?.length) {
    ctx.beginPath();
    ctx.rect(0, 0, w * u, h * u);
    for (const [cx0, cy0, cw, ch] of cut) ctx.rect(cx0 * k, cy0 * k, cw * k, ch * k);
    ctx.clip("evenodd");
  }
  ctx.translate(fx ? w * u : 0, fy ? h * u : 0);
  ctx.scale(fx ? -1 : 1, fy ? -1 : 1);
  const own = sized(img);
  if (tf && !still(tf, [x, y, w, h], u)) exact(ctx, (w * u) / own.width, (h * u) / own.height);
  ctx.drawImage(own, 0, 0, w * u, h * u);
  ctx.restore();
}

// A large-art look's frame `a` (the module's `art_frame`) on the canvas, `k`
// canvas pixels to a game pixel: the frame's own colour, then every draw in
// the order it comes, each `alpha` strong. This is the one order the page
// (preview.js, `drawArt`) and `gp theme look painters` (painters.js) paint a
// frame in (GitHub issue 401). `from` gives the pictures, none for one that
// isn't here yet: `art(n)` the theme's file, `own(n)` the game's own picture,
// `tint(n, colour)` that one in a colour, `letter(src)` a letter's, `stage(n)`
// a built stage's, `board()` an arcade board's, and `small(img, w, h)` a copy
// of `img` that size, for a look drawn smaller than it was made.
export function paintFrame(ctx, a, k, from) {
  const less = k < a.scale;
  const u = k / 16;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = 1;
  ctx.fillStyle = `rgb(${a.clear.join(",")})`;
  ctx.fillRect(0, 0, a.size[0] * k, a.size[1] * k);
  for (const d of a.draws) {
    const [src, x, y, w, h, , , alpha, , clip] = d;
    const kind = src[0];
    ctx.globalAlpha = alpha / 255;
    const boxed = (i) => (less ? from.small(i, Math.round(w * u), Math.round(h * u)) : i);
    if (kind === "fill") paintFill(ctx, d, k);
    else if (kind === "backdrop") {
      ctx.fillStyle = gradient(ctx, a.backdrop.slice(0, 2), a.backdrop[2] * u, a.backdrop[3] * u);
      ctx.fillRect(x * u, y * u, w * u, h * u);
    } else if (kind === "letter") paintLetter(ctx, from.letter(src), d, k);
    else if (kind === "part") {
      // A panel's part, of the picture made smaller whole when the look is
      // drawn smaller, so its corners stay one pixel to one.
      const img = from.art(src[1]);
      if (img) paintPart(ctx, less ? from.small(img, ...src[3].map((v) => Math.round((v * k) / 1024))) : img, d, k);
    } else if (kind === "board") {
      const img = from.board?.();
      if (!img) continue;
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(img, x * u, y * u, w * u, h * u);
    } else if (kind === "stage") {
      const room = from.stage(src[1]);
      if (!room) continue;
      ctx.imageSmoothingEnabled = true;
      // A room's front boxes draw it again, cut to each box.
      ctx.save();
      if (clip) {
        ctx.beginPath();
        ctx.rect(clip[0] * u, clip[1] * u, clip[2] * u, clip[3] * u);
        ctx.clip();
      }
      ctx.drawImage(boxed(room), x * u, y * u, w * u, h * u);
      ctx.restore();
    } else {
      const img = kind === "art" ? from.art(src[1]) : kind === "tint" ? from.tint(src[1], src[2]) : from.own(src[1]);
      if (!img) continue;
      // A body in a burst of light (GitHub issue 447): the picture it is
      // drawn from, at the size it is drawn, toward white.
      const lit = d[13] ? (i) => whitened(i, d[13]) : (i) => i;
      // The build's own pictures stay sharp; art is smoothed.
      ctx.imageSmoothingEnabled = kind === "art";
      // The picture in its box, cut, flipped, and for a theme on the new
      // format turned by its transform or drawn line by line.
      paintPicture(ctx, img, d, k, kind === "art" ? (i) => lit(boxed(i)) : lit);
    }
  }
  ctx.globalAlpha = 1;
}

// Makes the sky's pixels clear in a level's picture (`#+ sky`; GitHub issue
// 359): in `data`, RGBA bytes `width` pixels a row, each pixel of the colour
// `color` in one of the boxes `[x, y, w, h]`. What the module's `skies` give,
// and as gp_present::art::far::Sky::clear does. Returns how many.
export function clearSky({ data, width }, color, boxes) {
  let n = 0;
  for (const [x, y, w, h] of boxes)
    for (let j = y; j < y + h; j++)
      for (let i = 4 * (j * width + x), end = i + 4 * w; i < end; i += 4)
        if (data[i + 3] && data[i] === color[0] && data[i + 1] === color[1] && data[i + 2] === color[2]) {
          data.fill(0, i, i + 4);
          n++;
        }
  return n;
}

// A gradient on `g` from the top color at y0 to the bottom at y1.
export function gradient(g, [top, bottom], y0, y1) {
  const gr = g.createLinearGradient(0, y0, 0, y1);
  gr.addColorStop(0, `rgb(${top.join(",")})`);
  gr.addColorStop(1, `rgb(${bottom.join(",")})`);
  return gr;
}

// A room piece's picture `img` in its shade, thousandths of its brightness:
// each colour times it, rounded down and 255 at most, as the tools' painter
// has it (gp_look::paint, `stage`). Worked out here and not with the canvas's
// `filter`, which Safari leaves off (GitHub issue 346).
export function shaded(img, shade) {
  const c = new OffscreenCanvas(img.width, img.height);
  const g = c.getContext("2d", { willReadFrequently: true });
  g.drawImage(img, 0, 0);
  const own = g.getImageData(0, 0, img.width, img.height);
  const by = Uint8ClampedArray.from({ length: 256 }, (_, v) => Math.floor((v * shade) / 1000));
  const d = own.data;
  for (let i = 0; i < d.length; i += 4) {
    d[i] = by[d[i]];
    d[i + 1] = by[d[i + 1]];
    d[i + 2] = by[d[i + 2]];
  }
  g.putImageData(own, 0, 0);
  return c;
}

// A stage's draws (stage pixels) painted once into its own canvas, the art
// by its number in `art`.
export function paintStage(st, art) {
  const S = st.scale;
  const c = new OffscreenCanvas(st.size[0] * S, st.size[1] * S);
  const g = c.getContext("2d");
  const back = gradient(g, st.backdrop, 0, st.size[1] * S);
  g.fillStyle = back;
  g.fillRect(0, 0, c.width, c.height);
  g.imageSmoothingEnabled = true;
  g.imageSmoothingQuality = "high";
  // Each piece in each shade a draw has it in, made once.
  const shades = new Map();
  const inShade = (n, shade) => {
    if (shade === 1000 || !art[n]) return art[n];
    const key = `${n} ${shade}`;
    if (!shades.has(key)) shades.set(key, shaded(art[n], shade));
    return shades.get(key);
  };
  for (const [src, part, x, y, w, h, flip, shade, clip] of st.draws) {
    g.save();
    if (clip) {
      g.beginPath();
      g.rect(...clip);
      g.clip();
    }
    if (src[0] === "backdrop") {
      g.fillStyle = back;
      g.fillRect(x, y, w, h);
    } else {
      const img = inShade(src[1], shade);
      if (img) {
        const [sx, sw] = [(part[0] * img.width) / 1000, (part[1] * img.width) / 1000];
        if (flip) {
          g.translate(x + w, 0);
          g.scale(-1, 1);
          g.drawImage(img, sx, 0, sw, img.height, 0, y, w, h);
        } else {
          g.drawImage(img, sx, 0, sw, img.height, x, y, w, h);
        }
      }
    }
    g.restore();
  }
  return c;
}
