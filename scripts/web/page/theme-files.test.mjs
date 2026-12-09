// node --test scripts/web/page/theme-files.test.mjs
//
// The files of a large-art look the page reads (theme-files.js).
import assert from "node:assert/strict";
import { test } from "node:test";
import { PIECE_TRIES, PIECE_WAIT_MS, ROOM_AGAIN_MAX_MS, ROOM_AGAIN_MS, artFiles, readPieces, roomAgainAfter } from "./theme-files.js";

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
