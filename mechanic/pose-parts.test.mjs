// node --test mechanic/pose-parts.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { sources, compose, words } from "./pose-parts.js";

// A made-up figure of 2 by 2 parts, each 2 game pixels square: its top
// right is its top left's picture flipped.
const parts = [
  { at: [0, 0], picture: "sprite-baker-01" },
  { at: [2, 0], picture: "sprite-baker-01", flip: true },
  { at: [0, 2], picture: "sprite-baker-02" },
  { at: [2, 2], picture: "sprite-baker-03" },
];
const [W, H, SIDE] = [4, 4, 2];

/** A picture from rows of letters, each letter a colour. */
function picture(rows) {
  const px = new Uint8ClampedArray(W * H * 4);
  rows.join("").split("").forEach((c, i) => {
    const v = c.charCodeAt(0);
    px.set(c === "." ? [0, 0, 0, 0] : [v, (v * 7) % 256, (v * 13) % 256, 255], i * 4);
  });
  return px;
}
const box = (px, x0, y0) => {
  const out = [];
  for (let y = 0; y < SIDE; y++) for (let x = 0; x < SIDE; x++) out.push([...px.slice(((y0 + y) * W + x0 + x) * 4, ((y0 + y) * W + x0 + x) * 4 + 4)].join(","));
  return out;
};
const mirrored = (cells) => [cells[1], cells[0], cells[3], cells[2]];

test("a flipped part's pixels come from the part drawn as it is, mirrored", () => {
  assert.deepEqual(sources(parts), [
    { from: 0, mirrored: false },
    { from: 0, mirrored: true },
    { from: 2, mirrored: false },
    { from: 3, mirrored: false },
  ]);
  // Listed flipped first, the part drawn as it is still gives the pixels.
  assert.deepEqual(sources([parts[1], parts[0]]), [{ from: 1, mirrored: true }, { from: 1, mirrored: false }]);
});

test("the top right is the top left mirrored, and a picture that differs there is said", () => {
  // The picture's own top right (W X / Y Z) is no mirror of its top left.
  const px = picture(["abWX", "cdYZ", "efgh", "ijkl"]);
  const r = compose(px, W, H, parts, SIDE);
  assert.deepEqual(box(r.pixels, 2, 0), mirrored(box(px, 0, 0)));
  // Every other part keeps its own pixels.
  for (const [x, y] of [[0, 0], [0, 2], [2, 2]]) assert.deepEqual(box(r.pixels, x, y), box(px, x, y));
  assert.equal(r.derived.length, 1);
  assert.deepEqual(
    { part: r.derived[0].part, from: r.derived[0].from, mirrored: r.derived[0].mirrored, share: r.derived[0].share, mismatch: r.derived[0].mismatch },
    { part: 1, from: 0, mirrored: true, share: 1, mismatch: true },
  );
  assert.match(words(parts, r.derived), /the part at 2,0 is the part at 0,0 mirrored, and THE PICTURE DOES NOT MATCH THERE: 100%/);
});

test("a picture whose top right is the mirror is not flagged", () => {
  const px = picture(["abba", "cddc", "efgh", "ijkl"]);
  const r = compose(px, W, H, parts, SIDE);
  assert.deepEqual([...r.pixels], [...px]);
  assert.equal(r.derived[0].mismatch, false);
  assert.match(words(parts, r.derived), /the picture matches there/);
});

test("picture pixels to a game pixel scale the boxes, and clear against solid differs", () => {
  // 2 picture pixels to a game pixel: one part 1 game pixel square beside its flip.
  const two = [{ at: [0, 0], picture: "p" }, { at: [1, 0], picture: "p", flip: true }];
  const px = new Uint8ClampedArray(4 * 2 * 4);
  // Left box: a solid column then a clear one, on both rows; right box: all clear.
  for (const y of [0, 1]) px.set([200, 10, 10, 255], (y * 4 + 0) * 4);
  const r = compose(px, 4, 2, two, 1, 2);
  // Mirrored, the solid column is the right box's outer column.
  for (const y of [0, 1]) assert.deepEqual([...r.pixels.slice((y * 4 + 3) * 4, (y * 4 + 3) * 4 + 4)], [200, 10, 10, 255]);
  assert.equal(r.derived[0].share, 0.5);
});

test("a figure of one part says nothing, and one with no shared part how it is cut", () => {
  assert.equal(words([parts[0]], []), "");
  const own = [parts[0], parts[2]];
  assert.equal(compose(picture(["abcd", "efgh", "ijkl", "mnop"]), W, H, own, SIDE).derived.length, 0);
  assert.match(words(own, []), /cut into its 2 parts/);
});
