// node --test scripts/web/page/stages.test.mjs
//
// A room built from pieces in several shades (GitHub issue 346), painted by
// the page's painter (art-depth.js, `paintStage`) on the canvas of a real
// browser and held to the tools' painter's (stages.json, which
// crates/gp-look/tests/stages.rs writes and holds). Each piece is drawn at
// its own size, so nothing is smoothed. The canvas's `filter` is taken away
// first, as Safari has it: a shade must not need it. A solid pixel is the same.
// One clear in part may be MOST apart: the canvas keeps its colour multiplied
// by its alpha in 8 bits, once for the piece and once for its shade, and the
// tools' painter rounds down.
//
// Needs what painters.test.mjs needs, and is skipped without it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { join } from "node:path";

const MOST = 2;

function browserPath() {
  if (process.env.GP_CHROME) return process.env.GP_CHROME;
  const base = join(process.env.GP_HOME ?? join(homedir(), ".gameprinter"), "work/chrome-headless-shell");
  if (!existsSync(base)) return null;
  for (const v of readdirSync(base).sort().reverse())
    for (const d of readdirSync(join(base, v))) {
      const exe = join(base, v, d, "chrome-headless-shell");
      if (existsSync(exe)) return exe;
    }
  return null;
}

function playwright() {
  try {
    return createRequire(new URL("../package.json", import.meta.url))("playwright-core");
  } catch {
    return null;
  }
}

// Runs in the page: the room painted, against the kept pixels.
function measure({ stage, piece, pixels }) {
  delete OffscreenCanvasRenderingContext2D.prototype.filter;
  const bytes = (hex) => Uint8ClampedArray.from(hex.match(/../g), (v) => parseInt(v, 16));
  const own = new OffscreenCanvas(...piece.size);
  own.getContext("2d").putImageData(new ImageData(bytes(piece.rgba), ...piece.size), 0, 0);
  const c = window.paintStage(stage, [own]);
  const got = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
  const want = bytes(pixels);
  const m = { filter: "filter" in c.getContext("2d"), size: [c.width, c.height], solid: 0, clear: 0, painted: 0 };
  for (let i = 0; i < c.width * c.height; i++) {
    const by = Math.max(...[0, 1, 2].map((k) => Math.abs(got[4 * i + k] - want[3 * i + k])));
    // The piece's one row clear in part is its sixth, each piece 12 rows on.
    const y = Math.floor(i / c.width);
    const kind = (y - 2) % 12 === 5 ? "clear" : "solid";
    m[kind] = Math.max(m[kind], by);
    if ([0, 1, 2].some((k) => want[3 * i + k] !== 90)) m.painted++;
  }
  return m;
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("a shaded room piece is the same in both painters with no canvas filter", { skip }, async () => {
  const kept = JSON.parse(readFileSync(new URL("./stages.json", import.meta.url), "utf8"));
  const painter = readFileSync(new URL("./art-depth.js", import.meta.url), "utf8").replace(/^export /gm, "");
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let m;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${painter};Object.assign(window, { paintStage });` });
    m = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  if (process.env.GP_SHOW) console.log(JSON.stringify(m));
  assert.equal(m.filter, false);
  assert.deepEqual(m.size, [64, 40]);
  assert.ok(m.painted > 1000, `${m.painted} pixels painted`);
  assert.equal(m.solid, 0, `a solid pixel is ${m.solid} of 255 apart`);
  assert.ok(m.clear <= MOST, `a pixel clear in part is ${m.clear} of 255 apart`);
});
