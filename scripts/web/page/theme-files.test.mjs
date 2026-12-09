// node --test scripts/web/page/theme-files.test.mjs
//
// The files of a large-art look the page reads (theme-files.js).
import assert from "node:assert/strict";
import { test } from "node:test";
import { artFiles } from "./theme-files.js";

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
