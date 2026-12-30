// node --test scripts/web/page/theme-files.test.mjs
//
// The files of a large-art look the page reads (theme-files.js).
import assert from "node:assert/strict";
import { test } from "node:test";
import { PIECE_TRIES, PIECE_WAIT_MS, READS_AT_ONCE, ROOM_AGAIN_MAX_MS, ROOM_AGAIN_MS, artFiles, clipPlan, clipWindow, clipsToDrop, packIndex, readArt, readPieces, roomAgainAfter, unpack } from "./theme-files.js";

test("the picture files are taken from rule lines only, not from comments (issue 236)", () => {
  const text = [
    "gp-art 1",
    "scale 8",
    "# TO DRAW the screen screen_a: one picture (pic screen_a art/screen_a.png 512 480 0 0)",
    "   # the fall is break-fall.png stored turned over",
    "#and -5b.png stay as the fits of W02 and W03",
    "pic sprite-tap-09 art/obj/tap-09.png 32 32 0 0",
    "#+ with bank1 pic sprite-a art/a@1.png 16 16 0 0",
    "  stage_piece bar pieces/bar.webp 64 32",
    "#+ scene credits scenes/credits.txt",
    "pic sprite-b art/b.JPG 16 16 0 0",
    "",
  ].join("\n");
  assert.deepEqual([...artFiles(text)].sort(), ["art/a@1.png", "art/b.JPG", "art/obj/tap-09.png", "pieces/bar.webp"]);
});

test("no rules, no files", () => {
  assert.equal(artFiles(null).size, 0);
  assert.equal(artFiles("").size, 0);
});

test("a room's piece that fails once is asked for again and the room is whole (issue 232)", async () => {
  const asked = new Map();
  const slept = [];
  // Piece 1 fails its first read; piece 2 every read; piece 3 reads.
  const read = async (i) => {
    asked.set(i, (asked.get(i) ?? 0) + 1);
    if (i === 2 || (i === 1 && asked.get(i) === 1)) throw new Error(`piece ${i}: 404`);
    return `img${i}`;
  };
  const sleep = async (ms) => {
    slept.push(ms);
  };
  const { got, missing } = await readPieces([1, 2, 3], read, sleep);
  assert.deepEqual([...got].sort(), [
    [1, "img1"],
    [3, "img3"],
  ]);
  assert.deepEqual([...missing.keys()], [2]);
  assert.match(missing.get(2).message, /404/);
  assert.equal(asked.get(1), 2);
  assert.equal(asked.get(2), PIECE_TRIES);
  assert.equal(asked.get(3), 1);
  // Piece 1 waited once, piece 2 before each try after its first.
  assert.deepEqual(
    slept.sort((a, b) => a - b),
    [PIECE_WAIT_MS, PIECE_WAIT_MS, 2 * PIECE_WAIT_MS],
  );
});

test("a room painted short is painted again later, and later still while it stays short", () => {
  assert.equal(roomAgainAfter(1), ROOM_AGAIN_MS);
  assert.equal(roomAgainAfter(2), 2 * ROOM_AGAIN_MS);
  assert.equal(roomAgainAfter(3), 4 * ROOM_AGAIN_MS);
  assert.equal(roomAgainAfter(40), ROOM_AGAIN_MAX_MS);
});

// A look's rules as the page check's made-up themes and a ported game's theme write
// them: each build picture (frame-0-1.png and so on) drawn as one of the
// look's files, and a room's `stage_holes` naming part of a level's name,
// so most names artFiles takes are not the look's files.
const RULES = [
  "gp-art 1",
  "scale 6",
  "pic frame-0-0.png art/frame-0-0.png 16 16 0 0",
  "pic frame-0-1.png art/frame-0-0.png 16 16 0 0",
  "also frame-1-0.png art/frame-1-0.png 16 16 0 0",
  "timed frame-2-0.png 0 9 art/frame-2-0.png 16 16 0 0",
  "stage_holes -mt24.png",
  "",
].join("\n");
const LOOK_FILES = new Set(["art/frame-0-0.png", "art/frame-1-0.png", "art/frame-2-0.png"]);
const BUILD = new Set(["frame-0-0.png", "frame-0-1.png", "frame-1-0.png", "frame-2-0.png"]);
// Reads a stored look: its files, and "not stored" for any other name;
// `flaky` fails its first read.
const reader = (flaky) => {
  const asked = new Map();
  const read = async (f) => {
    asked.set(f, (asked.get(f) ?? 0) + 1);
    if (f === flaky && asked.get(f) === 1) throw new Error(`${f}: 404 for a moment`);
    if (!LOOK_FILES.has(f)) throw new Error(`${f}: not stored`);
    return `img ${f}`;
  };
  return { asked, read };
};

test("a theme whose files are stored is drawn with no wait for the names that aren't its files (2026-12-09)", async () => {
  const named = artFiles(RULES);
  assert.equal(named.size, 8);
  for (const how of [{ own: BUILD }, {}, undefined]) {
    const { asked, read } = reader();
    const slept = [];
    const { got, missing } = await readArt(named, how, read, async (ms) => slept.push(ms));
    assert.deepEqual([...got.keys()].sort(), [...LOOK_FILES].sort());
    assert.deepEqual([...missing.keys()].sort(), ["-mt24.png", ...BUILD].sort());
    assert.deepEqual(slept, [], "no wait before the look is drawn");
    for (const f of named) assert.equal(asked.get(f), 1, f);
  }
  // Timed as the page waits (setTimeout): drawn at once, not 1.2 s later.
  const { read } = reader();
  const t0 = Date.now();
  await readArt(named, { own: BUILD }, read, (ms) => new Promise((r) => setTimeout(r, ms)));
  assert.ok(Date.now() - t0 < PIECE_WAIT_MS, `read in ${Date.now() - t0} ms`);
});

test("a theme fetched from beside the page asks again for a file that fails, not for the build's pictures (issue 232)", async () => {
  const named = artFiles(RULES);
  const { asked, read } = reader("art/frame-1-0.png");
  const slept = [];
  const { got, missing } = await readArt(named, { again: true, own: BUILD }, read, async (ms) => slept.push(ms));
  assert.deepEqual([...got.keys()].sort(), [...LOOK_FILES].sort());
  assert.equal(asked.get("art/frame-1-0.png"), 2);
  for (const f of BUILD) assert.equal(asked.get(f), 1, f);
  // A word that is neither is asked for as a file of the look.
  assert.equal(asked.get("-mt24.png"), PIECE_TRIES);
  assert.deepEqual([...missing.keys()].sort(), ["-mt24.png", ...BUILD].sort());
  assert.ok(slept.length > 0);
});

test("a theme of thousands of files is asked for a few at a time, and a refused one again", async () => {
  // A browser refuses requests past what it will hold open: asked for all at
  // once, about 100 of a 2,100 picture theme's failed and the theme went undrawn.
  const want = Array.from({ length: 2100 }, (_, i) => i);
  let open = 0;
  let most = 0;
  const refused = new Set();
  const read = async (i) => {
    open++;
    most = Math.max(most, open);
    await new Promise((r) => setTimeout(r, 0));
    open--;
    if (most > READS_AT_ONCE || (i === 7 && !refused.has(i))) {
      refused.add(i);
      throw new Error("net::ERR_INSUFFICIENT_RESOURCES");
    }
    return i;
  };
  const { got, missing } = await readPieces(want, read, async () => {});
  assert.ok(most <= READS_AT_ONCE, `${most} reads open at once`);
  assert.equal(got.size, want.length);
  assert.equal(missing.size, 0);
});

test("a look whose sequences' pictures are more than the page holds reads them apart, a sequence at a time (issue 448)", () => {
  const text = [
    "gp-art 1",
    "scale 4",
    "pic frame-0 art/rest.png 16 16 0 0",
    "#+ play fox hop 0 4 art/hop/1.png 10 20 0 0 every=8",
    "#+ play fox hop 4 8 art/hop/2.png 10 20 0 0 every=8",
    "#+ play fox bow 0 4 art/bow/1.png 10 20 0 0",
    // A picture another line draws, and one two sequences share, are read with the look.
    "#+ play fox bow 4 8 art/rest.png 16 16 0 0",
    "#+ play fox hop 8 9 art/both.png 10 20 0 0",
    "#+ play fox bow 8 9 art/both.png 10 20 0 0",
    "#+ play owl hop 0 4 art/owl/1.png 10 20 0 0",
    "#+ made_at 50 owl",
    "#+ pack fox hop art/packs/fox.hop.pack",
    "# #+ play fox nod 0 4 art/nod/1.png 10 20 0 0",
  ].join("\n");
  // Three whole pictures of 40 by 80, and one made at half: 4 bytes a pixel.
  const bytes = 3 * 40 * 80 * 4 + 20 * 40 * 4;
  const whole = clipPlan(text, bytes);
  assert.deepEqual([whole.apart, whole.bytes, whole.clips.size], [false, bytes, 0]);
  const apart = clipPlan(text, bytes - 1);
  assert.equal(apart.apart, true);
  assert.deepEqual([...apart.clips], [["fox hop", ["art/hop/1.png", "art/hop/2.png"]], ["fox bow", ["art/bow/1.png"]], ["owl hop", ["art/owl/1.png"]]]);
  assert.deepEqual([[...whole.packs], [...apart.packs]], [[], [["fox hop", "art/packs/fox.hop.pack"]]]);
  assert.equal(clipPlan(null).apart, false);
});

test("a pack gives a sequence's pictures by name, as gp theme build --pack writes it (issue 448)", () => {
  // The bytes theme_build's test holds a pack of two files to.
  const bytes = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0));
  const pack = bytes("gp-pack 1\n\x02\0\0\0\x0b\0art/far.png\x04\0\0\0\x09\0art/a.png\x03\0\0\0farspng");
  const got = unpack(pack);
  const said = (b) => String.fromCharCode(...b);
  assert.deepEqual([...got].map(([n, b]) => [n, said(b)]), [["art/far.png", "fars"], ["art/a.png", "png"]]);
  assert.throws(() => unpack(pack.subarray(0, pack.length - 1)), /cut short/);
  assert.throws(() => unpack(bytes("PNG and so on, no pack")), /not a pack/);
  // Its list alone says where each picture is; a start that stops inside
  // the list asks for more.
  assert.deepEqual([...packIndex(pack.subarray(0, 46)).places], [["art/far.png", [46, 50]], ["art/a.png", [50, 53]]]);
  assert.equal(packIndex(pack.subarray(0, 45)), null);
});

test("the sequences played longest ago are let go, never one drawn or coming now (issue 448)", () => {
  const held = [
    { key: "old", bytes: 40, used: 100, ahead: 0 },
    { key: "older", bytes: 40, used: 10, ahead: 50 },
    { key: "now", bytes: 80, used: 990, ahead: 400 },
    { key: "coming", bytes: 80, used: -1e9, ahead: 980 },
  ];
  const drop = (budget) => clipsToDrop(held, 1000, budget, 120).map((c) => c.key);
  assert.deepEqual(drop(240), []);
  assert.deepEqual(drop(200), ["older"]);
  // The turn's own and the next one's stay, though they alone are over.
  assert.deepEqual(drop(100), ["older", "old"]);
});

test("of a held sequence only the picture drawn, the few after it and the one shown last are decoded (issue 448)", () => {
  // The one asked for first, then those after it; a sequence goes round.
  assert.deepEqual(clipWindow(118, 10, 9, 3), [10, 11, 12, 13, 9]);
  assert.deepEqual(clipWindow(118, 116, 115, 3), [116, 117, 0, 1, 115]);
  // The one shown last is kept however far behind: a frame shows it again
  // where the one it asks for is not decoded yet.
  assert.deepEqual(clipWindow(118, 40, 2, 2), [40, 41, 42, 2]);
  // A short sequence is held whole, each picture once; none shown yet.
  assert.deepEqual(clipWindow(3, 2, -1, 8), [2, 0, 1]);
});
