// node --test scripts/web/page/art-depth.test.mjs
//
// The page's painter on a theme of the new format (art-depth.js; GitHub
// issue 297), on a canvas made here that keeps its pixels: the same
// frames the Rust painter's tests paint (crates/gp-look/src/paint.rs),
// held to the same pixels. Each actor on its side of a piece, a
// transform about the middle of its box, a per-line layer line by line,
// and a draw with neither painted by the calls it always was.
import { test } from "node:test";
import assert from "node:assert/strict";
import { halved, lineStrips, paintPicture, slantStrips } from "./art-depth.js";

const RED = "red";
const GREEN = "green";
const BLUE = "blue";
const GREY = "grey";

// A picture: `at(x, y)` is its colour there.
const flat = (width, height, c) => ({ width, height, at: () => c });

// A canvas context that paints into a grid of colours, with the calls it
// was given. A pixel takes the picture's nearest pixel.
function canvas(W, H) {
  const px = Array.from({ length: H }, () => Array(W).fill(GREY));
  let m = [1, 0, 0, 1, 0, 0];
  let clips = [];
  let path = [];
  const stack = [];
  const calls = [];
  const mul = (n) => {
    const [a, b, c, d, e, f] = m;
    m = [a * n[0] + c * n[1], b * n[0] + d * n[1], a * n[2] + c * n[3], b * n[2] + d * n[3], a * n[4] + c * n[5] + e, b * n[4] + d * n[5] + f];
  };
  // The point of the canvas in the space of matrix `k`.
  const back = (k, x, y) => {
    const [a, b, c, d, e, f] = k;
    const det = a * d - b * c;
    return [(d * (x - e) - c * (y - f)) / det, (a * (y - f) - b * (x - e)) / det];
  };
  const ctx = {
    globalAlpha: 1,
    save: () => stack.push([m, clips]),
    restore: () => ([m, clips] = stack.pop()),
    translate: (x, y) => (calls.push(["translate", x, y]), mul([1, 0, 0, 1, x, y])),
    scale: (x, y) => (calls.push(["scale", x, y]), mul([x, 0, 0, y, 0, 0])),
    transform: (...n) => (calls.push(["transform", ...n]), mul(n)),
    beginPath: () => (path = []),
    rect: (x, y, w, h) => path.push([x, y, w, h]),
    clip: (rule) => (calls.push(["clip", rule ?? "nonzero", path.length]), (clips = [...clips, { k: m, rects: path, odd: rule === "evenodd" }])),
    drawImage(img, ...r) {
      calls.push(["drawImage", ...r]);
      const [sx, sy, sw, sh, dx, dy, dw, dh] = r.length === 4 ? [0, 0, img.width, img.height, ...r] : r;
      for (let y = 0; y < H; y++) {
        for (let x = 0; x < W; x++) {
          const inside = clips.every(({ k, rects, odd }) => {
            const [ux, uy] = back(k, x + 0.5, y + 0.5);
            const n = rects.filter(([rx, ry, rw, rh]) => ux >= rx && uy >= ry && ux < rx + rw && uy < ry + rh).length;
            return odd ? n % 2 === 1 : n > 0;
          });
          if (!inside) continue;
          const [ux, uy] = back(m, x + 0.5, y + 0.5);
          if (ux < dx || uy < dy || ux >= dx + dw || uy >= dy + dh) continue;
          const cx = Math.min(sw - 1, Math.floor(((ux - dx) / dw) * sw));
          const cy = Math.min(sh - 1, Math.floor(((uy - dy) / dh) * sh));
          px[y][x] = img.at(sx + cx, sy + cy);
        }
      }
    },
  };
  return { ctx, px, calls, at: (x, y) => px[y][x] };
}

// A draw as the module's frame gives it, in game pixels here.
const draw = (x, y, w, h, more = {}) => [["art", 0], x * 16, y * 16, w * 16, h * 16, more.fx ?? false, more.fy ?? false, 255, more.cut ?? [], more.clip ?? null, ...(more.tf || more.lines ? [more.tf ?? null, more.lines ?? []] : [])];

test("each actor is painted on its side of a piece", () => {
  // The frame's order, as the module sorts it by place: the mug before
  // the door end, the door end, the server past it.
  const c = canvas(128, 128);
  for (const [img, d] of [
    [flat(16, 16, BLUE), draw(40, 100, 16, 16)],
    [flat(16, 48, GREEN), draw(50, 80, 16, 48)],
    [flat(16, 16, RED), draw(60, 100, 16, 16)],
  ])
    paintPicture(c.ctx, img, d, 1);
  assert.equal(c.at(42, 105), BLUE);
  assert.equal(c.at(52, 105), GREEN);
  assert.equal(c.at(62, 105), RED);
  assert.equal(c.at(70, 105), RED);
  assert.equal(c.at(55, 85), GREEN);
  assert.equal(c.at(10, 10), GREY);
});

// 2 by 1: red on the left, blue on the right, in a box 8 by 4 at (8, 6).
const twoTone = { width: 2, height: 1, at: (x) => (x === 0 ? RED : BLUE) };

test("a draw with no transform is painted by the calls it always was", () => {
  const c = canvas(24, 16);
  paintPicture(c.ctx, twoTone, draw(8, 6, 8, 4, { fx: true, cut: [[0, 0, 2, 2]], clip: [0, 0, 384, 256] }), 2);
  assert.deepEqual(c.calls, [
    ["clip", "nonzero", 1],
    ["translate", 16, 12],
    ["clip", "evenodd", 2],
    ["translate", 16, 0],
    ["scale", -1, 1],
    ["drawImage", 0, 0, 16, 8],
  ]);
  // A module from before the new format gives ten numbers a draw.
  assert.equal(draw(8, 6, 8, 4).length, 10);
});

test("a transform turns the box about its middle, and the identity changes nothing", () => {
  const plain = canvas(24, 16);
  paintPicture(plain.ctx, twoTone, draw(8, 6, 8, 4), 1);
  assert.equal(plain.at(8, 6), RED);
  assert.equal(plain.at(15, 9), BLUE);
  assert.equal(plain.at(16, 6), GREY);
  const same = canvas(24, 16);
  paintPicture(same.ctx, twoTone, draw(8, 6, 8, 4, { tf: [1024, 0, 0, 1024, 0, 0] }), 1);
  assert.deepEqual(same.px, plain.px);

  // A quarter turn: the left end is up. 10..14 by 4..12.
  const turned = canvas(24, 16);
  paintPicture(turned.ctx, twoTone, draw(8, 6, 8, 4, { tf: [0, 1024, -1024, 0, 0, 0] }), 1);
  for (const [x, y, want] of [
    [10, 4, RED],
    [13, 7, RED],
    [10, 8, BLUE],
    [13, 11, BLUE],
    [9, 8, GREY],
    [14, 8, GREY],
    [12, 3, GREY],
    [12, 12, GREY],
  ])
    assert.equal(turned.at(x, y), want, `${x},${y}`);

  // Half the size, 2 game pixels right: 12..16 by 7..9.
  const small = canvas(24, 16);
  paintPicture(small.ctx, twoTone, draw(8, 6, 8, 4, { tf: [512, 0, 0, 512, 32, 0] }), 1);
  for (const [x, y, want] of [
    [12, 7, RED],
    [13, 8, RED],
    [14, 7, BLUE],
    [15, 8, BLUE],
    [11, 7, GREY],
    [16, 8, GREY],
    [12, 6, GREY],
    [12, 9, GREY],
  ])
    assert.equal(small.at(x, y), want, `${x},${y}`);
});

test("a per-line layer is painted line by line", () => {
  // 4 by 2: the top row red then green, the bottom row blue.
  const floor = { width: 4, height: 2, at: (x, y) => (y === 1 ? BLUE : x < 2 ? RED : GREEN) };
  const lines = [
    [4, 0, 1024, 0],
    [5, 16, 2048, 0],
    [6, 0, 1024, -64],
  ];
  // The Rust painter's spans of the same lines (line_span).
  assert.deepEqual(lineStrips(lines, 0, 24 * 16, 1, 4, 2), [
    { sy: 0, dx: 10, dy: 4, dw: 4, dh: 1 },
    { sy: 1, dx: 8, dy: 5, dw: 8, dh: 1 },
    { sy: 0, dx: 6, dy: 6, dw: 4, dh: 1 },
  ]);
  const c = canvas(24, 16);
  paintPicture(c.ctx, floor, draw(0, 4, 24, 3, { lines }), 1);
  const want = (at, cells) => {
    const r = Array(24).fill(GREY);
    cells.forEach((v, i) => (r[at + i] = v));
    return r;
  };
  assert.deepEqual(c.px[3], want(0, []));
  assert.deepEqual(c.px[4], want(10, [RED, RED, GREEN, GREEN]));
  assert.deepEqual(c.px[5], want(8, Array(8).fill(BLUE)));
  assert.deepEqual(c.px[6], want(6, [RED, RED, GREEN, GREEN]));
  assert.deepEqual(c.px[7], want(0, []));
  // At three canvas pixels to a game pixel the strips are three times as
  // large, and no pixel is read back from the canvas.
  assert.deepEqual(lineStrips(lines.slice(1, 2), 0, 24 * 16, 3, 4, 2), [{ sy: 1, dx: 24, dy: 15, dw: 24, dh: 3 }]);
});

test("a picture is halved by what each pixel stands on", () => {
  // The tools' painter's (gp_look::paint, `halved`), on the same picture.
  const px = [0, 100, 200, 50, 250].flatMap((v, x) => [v, v, v, x === 4 ? 0 : 255]);
  const five = { data: Uint8ClampedArray.from(px), width: 5, height: 1 };
  const own = halved(five, true);
  assert.deepEqual([own.width, own.height, ...own.data], [2, 1, 80, 80, 80, 255, 100, 100, 100, 153]);
  // A far line shows a copy halved each way as far as a pixel goes over it.
  const [far] = slantStrips([[0, 0, 0, 10 * 65536, 0, 0, 40 * 65536]], 0, 16, 1, [64, 64]);
  assert.deepEqual(far.by, [3, 5]);
});

test("a turned layer's line is a strip under its own matrix", () => {
  // Two game pixels down the picture for each to the right, one across it
  // for each down, from (3, 5): at 4 canvas pixels to a game pixel, in a box
  // that starts 2 game pixels in.
  const one = 65536;
  const [s] = slantStrips([[7, 3 * one, 5 * one, 0, 2 * one, one, 0]], 32, 24 * 16, 4);
  assert.deepEqual(s.box, [8, 28, 96, 4]);
  // Each sample is a 512th of a picture's pixel over (GitHub issue 364).
  const over = 1 / 512;
  const at = (x, y) => [s.m.a * (x + over) + s.m.c * (y + over) + s.m.e, s.m.b * (x + over) + s.m.d * (y + over) + s.m.f];
  // The left end of the line's middle, a game pixel right, and one down.
  assert.deepEqual(at(3, 5), [8, 30]);
  assert.deepEqual(at(3, 7), [12, 30]);
  assert.deepEqual(at(4, 5), [8, 34]);
  // One that knows how far off its horizon is, here two rows over it, is a
  // strip for each of the canvas's rows, the step across less the lower it is.
  const own = slantStrips([[7, 0, 0, one, 0, 0, one, 2 * one]], 0, 16, 2);
  assert.deepEqual(own.map((s) => s.box), [[0, 14, 2, 1], [0, 15, 2, 1]]);
  const wide = own.map(({ m }) => m.a / 2);
  assert.ok(Math.abs(wide[0] - 1.75 / 2) < 1e-12 && Math.abs(wide[1] - 2.25 / 2) < 1e-12, `${wide}`);
  // At one canvas pixel to a game pixel it is the line's own middle.
  const [single] = slantStrips([[7, 0, 0, one, 0, 0, one, 2 * one]], 0, 16, 1);
  assert.deepEqual(single.box, [0, 7, 1, 1]);
  assert.equal(single.m.a, 1);
  // Both steps along one line: no matrix, and no strip.
  assert.deepEqual(slantStrips([[7, 0, 0, one, one, 2 * one, 2 * one]], 0, 16, 1), []);
  // The picture is a pattern over each strip's box, with nothing read back.
  const calls = [];
  const all = { setTransform: (m) => calls.push(["matrix", m.e]) };
  const ctx = { save() {}, restore() {}, createPattern: (img, how) => (calls.push(["pattern", how]), all), fillRect: (...r) => calls.push(["fill", ...r]) };
  const lines = [0, 1].map((r) => [r, 0, 0, one, 0, 0, one]);
  paintPicture(ctx, { width: 8, height: 8 }, [...draw(0, 0, 8, 2, { lines: [] }), lines], 2);
  assert.equal(ctx.fillStyle, all);
  assert.deepEqual(calls, [["pattern", "repeat"], ["matrix", -2 * over], ["fill", 0, 0, 16, 2], ["matrix", -2 * over], ["fill", 0, 2, 16, 2]]);
});
