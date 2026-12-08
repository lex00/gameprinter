// node --test scripts/web/page/resample.test.mjs
//
// The page's scale choices and its lanczos filter (resample.js), on
// made-up pictures: no browser, no game.
import test from "node:test";
import assert from "node:assert/strict";
import { defaultScale, lanczos, pickScale, scalesFor } from "./resample.js";

/** A `w` by `h` picture whose pixel at (x, y) is `at(x, y)`: [r, g, b, a]. */
const picture = (w, h, at) => {
  const data = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) data.set(at(x, y), (y * w + x) * 4);
  return { data, width: w, height: h };
};
const px = (p, x, y) => Array.from(p.data.subarray((y * p.width + x) * 4, (y * p.width + x) * 4 + 4));

test("the scales offered are the theme's own and the powers of two under it", () => {
  assert.deepEqual(scalesFor(8), [8, 4, 2, 1]);
  assert.deepEqual(scalesFor(2), [2, 1]);
  assert.deepEqual(scalesFor(1), [1]);
  assert.deepEqual(scalesFor(6), [6, 4, 2, 1]);
  assert.deepEqual(scalesFor(0), [1]);
});

test("a scale asked for is drawn only when it is whole and no larger than the theme's", () => {
  assert.equal(pickScale(8, 4), 4);
  assert.equal(pickScale(8, "2"), 2);
  assert.equal(pickScale(8, 3), 3);
  assert.equal(pickScale(8, 8), 8);
  // Nothing asked for, or nothing usable: the theme's own scale, as it
  // was made. A theme at 6 that says nothing is drawn at 6.
  for (const bad of [16, 0, -2, 2.5, "fit", null, undefined, ""]) assert.equal(pickScale(8, bad), 8, String(bad));
  assert.equal(pickScale(6, ""), 6);
  assert.equal(pickScale(2, ""), 2);
  assert.equal(pickScale(16, null), 16);
  assert.deepEqual([1, 2, 4, 6, 8, 16].map((own) => defaultScale(own)), [1, 2, 4, 6, 8, 16]);
  // A theme whose rules name the scale it is drawn at (`#+ draw_scale 4`)
  // is drawn at that with nothing asked for, and a pick still wins: 8 is
  // drawn when it is picked.
  for (const bad of [16, 0, 2.5, "fit", null, undefined, ""]) assert.equal(pickScale(8, bad, 4), 4, String(bad));
  assert.equal(pickScale(8, 8, 4), 8);
  assert.equal(pickScale(8, "2", 4), 2);
  assert.equal(defaultScale(8, 4), 4);
  assert.equal(defaultScale(8, 8), 8);
  // What the rules name counts only as a whole number up to the theme's
  // own scale.
  for (const said of [16, 9, 0, -1, 2.5, "four", null, undefined, ""]) assert.equal(defaultScale(8, said), 8, String(said));
  assert.equal(pickScale(2, 4), 2);
  assert.equal(pickScale(2, 1), 1);
});

test("a flat picture stays flat at every size", () => {
  const flat = picture(64, 48, () => [200, 90, 30, 255]);
  for (const [w, h] of [[32, 24], [16, 12], [8, 6], [21, 17], [64, 48]]) {
    const out = lanczos(flat, w, h);
    assert.equal(out.data.length, w * h * 4);
    for (let i = 0; i < out.data.length; i += 4) assert.deepEqual(Array.from(out.data.subarray(i, i + 4)), [200, 90, 30, 255], `${w} by ${h} at ${i / 4}`);
  }
});

test("a picture made its own size comes back as it was", () => {
  const p = picture(9, 7, (x, y) => [x * 28, y * 36, (x * y) % 256, 255 - x * 20]);
  assert.deepEqual(Array.from(lanczos(p, 9, 7).data), Array.from(p.data));
});

test("one pixel bands are averaged, not picked from", () => {
  // Black and white columns a pixel wide: nearest would give all black or
  // all white at half the size.
  const bands = picture(32, 8, (x) => (x % 2 ? [255, 255, 255, 255] : [0, 0, 0, 255]));
  const out = lanczos(bands, 16, 4);
  for (let x = 2; x < 14; x++) {
    const [r, g, b, a] = px(out, x, 2);
    assert.ok(r > 110 && r < 145 && r === g && g === b, `column ${x} is ${r}, ${g}, ${b}`);
    assert.equal(a, 255);
  }
});

test("an edge stays where it is and as sharp as the size allows", () => {
  const half = picture(64, 8, (x) => (x < 32 ? [0, 0, 0, 255] : [255, 255, 255, 255]));
  const out = lanczos(half, 16, 2);
  assert.ok(px(out, 5, 0)[0] < 8, `left of the edge: ${px(out, 5, 0)[0]}`);
  assert.ok(px(out, 10, 0)[0] > 247, `right of the edge: ${px(out, 10, 0)[0]}`);
  assert.ok(px(out, 7, 0)[0] < 64 && px(out, 8, 0)[0] > 191, `at the edge: ${px(out, 7, 0)[0]}, ${px(out, 8, 0)[0]}`);
});

test("a see-through pixel's colour doesn't leak into the edge beside it", () => {
  // Red, fully see-through, beside solid blue: unpremultiplied filtering
  // would turn the edge purple.
  const p = picture(32, 8, (x) => (x < 16 ? [255, 0, 0, 0] : [0, 0, 255, 255]));
  const out = lanczos(p, 8, 2);
  for (let x = 0; x < 8; x++) {
    const [r, , b, a] = px(out, x, 1);
    if (a === 0) continue;
    assert.ok(r <= 2, `column ${x} has red ${r} at alpha ${a}`);
    assert.ok(b >= 253, `column ${x} has blue ${b} at alpha ${a}`);
  }
  assert.equal(px(out, 0, 0)[3], 0);
  assert.equal(px(out, 7, 0)[3], 255);
  // The edge itself is half there.
  const edge = px(lanczos(p, 31, 8), 15, 4)[3];
  assert.ok(edge > 0 && edge < 255, `the edge's alpha is ${edge}`);
});

test("a wholly see-through picture comes out empty", () => {
  const out = lanczos(picture(16, 16, () => [9, 9, 9, 0]), 4, 4);
  assert.ok(out.data.every((v) => v === 0));
});

test("alpha is averaged like a colour", () => {
  const p = picture(16, 16, (x, y) => [40, 80, 120, (x + y) % 2 ? 255 : 0]);
  const out = lanczos(p, 4, 4);
  const [r, g, b, a] = px(out, 2, 2);
  assert.ok(a > 110 && a < 145, `alpha ${a}`);
  assert.deepEqual([r, g, b], [40, 80, 120]);
});

test("a size that can't be made is refused", () => {
  const p = picture(4, 4, () => [0, 0, 0, 255]);
  assert.throws(() => lanczos(p, 0, 4), /can't make/);
  assert.throws(() => lanczos({ data: new Uint8ClampedArray(8), width: 4, height: 4 }, 2, 2), /bytes/);
});

test("a sprite of 256 by 256 is shrunk in a few milliseconds", () => {
  const p = picture(256, 256, (x, y) => [(x * 7) % 256, (y * 5) % 256, (x + y) % 256, x > 40 ? 255 : 0]);
  lanczos(p, 128, 128);
  const t0 = performance.now();
  for (let i = 0; i < 10; i++) lanczos(p, 128, 128);
  const each = (performance.now() - t0) / 10;
  assert.ok(each < 50, `${each.toFixed(1)} ms each`);
});
