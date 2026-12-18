// node --test scripts/web/page/theme-files.test.mjs
//
// The files of a large-art look the page reads (theme-files.js).
import assert from "node:assert/strict";
import { test } from "node:test";
import { PIECE_TRIES, PIECE_WAIT_MS, READS_AT_ONCE, ROOM_AGAIN_MAX_MS, ROOM_AGAIN_MS, artFiles, readArt, readPieces, roomAgainAfter } from "./theme-files.js";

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
