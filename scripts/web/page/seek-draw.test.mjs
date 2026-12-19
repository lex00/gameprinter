// node --test scripts/web/page/seek-draw.test.mjs
//
// A jump to a frame draws what playing through to it draws (seek-draw.js),
// on a made-up model whose drawing keeps a one-frame sprite lag as the
// page's board drawing does (gp_look::board::SpriteLag): no browser, no
// game, no ROM.
import test from "node:test";
import assert from "node:assert/strict";
import { framesToDraw, seekDraw } from "./seek-draw.js";

// A model whose one body stands at x = 10 times its frame, and a drawer
// that draws a frame's sprites from the bodies of the frame it drew last
// when that is the frame before, and from the frame's own otherwise.
function rig() {
  const m = { at: 0, drawn: null };
  const lag = { seen: null, before: null };
  const pictures = [];
  const bodies = (f) => 10 * f;
  const draw = () => {
    if (lag.seen?.frame !== m.at) {
      lag.before = lag.seen?.frame === m.at - 1 ? lag.seen : null;
      lag.seen = { frame: m.at, x: bodies(m.at) };
    }
    pictures.push({ frame: m.at, x: (lag.before ?? lag.seen).x });
  };
  const stepTo = (f) => {
    if (f < m.at) {
      m.at = 0;
      m.drawn = null;
    }
    m.at = f;
  };
  const seek = (to) => seekDraw(m, to, { stepTo, draw });
  return { m, seek, pictures, last: () => pictures.at(-1) };
}

test("the frames a jump draws", () => {
  assert.deepEqual(framesToDraw(null, 0), [0]);
  assert.deepEqual(framesToDraw(4, 5), [5]);
  assert.deepEqual(framesToDraw(5, 5), [5]);
  assert.deepEqual(framesToDraw(null, 5), [4, 5]);
  assert.deepEqual(framesToDraw(1, 5), [4, 5]);
  assert.deepEqual(framesToDraw(9, 5), [4, 5]);
});

test("a jump draws what playing through draws", () => {
  const played = rig();
  for (let f = 0; f <= 30; f++) played.seek(f);
  const want = played.last();
  assert.deepEqual(want, { frame: 30, x: 290 });

  // From the start, forward.
  const jumped = rig();
  jumped.seek(0);
  jumped.seek(30);
  assert.deepEqual(jumped.last(), want);

  // Back, after playing on.
  for (let f = 31; f <= 40; f++) jumped.seek(f);
  jumped.seek(30);
  assert.deepEqual(jumped.last(), want);

  // With nothing drawn since the model started again.
  const fresh = rig();
  fresh.seek(30);
  assert.deepEqual(fresh.last(), want);

  // Frame by frame after the jump, as playing through.
  jumped.seek(31);
  assert.deepEqual(jumped.last(), { frame: 31, x: 300 });
});

test("a step or a frame drawn again draws once", () => {
  const r = rig();
  r.seek(0);
  r.seek(1);
  r.seek(1);
  assert.deepEqual(
    r.pictures.map((p) => p.frame),
    [0, 1, 1],
  );
});

test("a scene started on the way draws nothing more", () => {
  const m = { at: 0, drawn: null };
  const drawn = [];
  seekDraw(m, 9, {
    stepTo: (f) => (m.at = f),
    draw: () => drawn.push(m.at),
    stop: () => m.at === 8,
  });
  assert.deepEqual(drawn, []);
});
