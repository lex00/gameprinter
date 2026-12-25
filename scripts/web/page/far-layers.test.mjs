// node --test scripts/web/page/far-layers.test.mjs
//
// A far layer (GitHub issue 338), painted by the page's painter
// (art-depth.js) on the canvas of a real browser and held to the tools'
// painter's (far-layers.json, which crates/gp-look/tests/far_layers.rs writes
// and holds): its copies edge against edge at three places of the camera, and
// a changed cell it shows in; and a level whose sky the page has made clear
// for it (`clearSky`; GitHub issue 359). A half-clear pixel may be MOST apart, rounded
// to 8 bits.
//
// Needs what painters.test.mjs needs, and is skipped without it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { join } from "node:path";

const MOST = 1;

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

// Runs in the page: each case painted, against the kept rows.
function measure({ size, side, ground, sets }) {
  const bytes = (rows) => Uint8ClampedArray.from(rows.join("").match(/../g), (v) => parseInt(v, 16));
  return sets.flatMap(({ scale, picture, cases, sky }) => {
    const [w, h] = side.map((v) => v * scale);
    const own = new OffscreenCanvas(w, h);
    own.getContext("2d").putImageData(new ImageData(bytes(picture), w, h), 0, 0);
    // The level's own picture, its sky cleared as preview.js clears it.
    const px = new ImageData(bytes(sky.level), ...sky.side);
    for (const [, color, boxes] of sky.skies) window.clearSky(px, color, boxes);
    const level = new OffscreenCanvas(...sky.side);
    level.getContext("2d").putImageData(px, 0, 0);
    return [...cases, { camera: "a sky", ...sky }].map(({ camera, draws, rows }) => {
      const [W, H] = size.map((v) => v * scale);
      const ctx = new OffscreenCanvas(W, H).getContext("2d");
      ctx.fillStyle = `rgb(${ground.slice(0, 3)})`;
      ctx.fillRect(0, 0, W, H);
      // As the page draws a frame's list (preview.js, drawArt).
      for (const d of draws) {
        // The game's own pictures are not smoothed (preview.js, drawArt).
        ctx.imageSmoothingEnabled = d[0][0] !== "own";
        ctx.globalAlpha = d[7] / 255;
        if (d[0][0] === "fill") window.paintFill(ctx, d, scale);
        else window.paintPicture(ctx, d[0][0] === "own" ? level : own, d, scale);
      }
      const got = ctx.getImageData(0, 0, W, H).data;
      const want = bytes(rows);
      const m = { camera, scale, painted: 0, differ: 0, most: 0 };
      for (let i = 0; i < W * H; i++) {
        const by = Math.max(...[0, 1, 2].map((k) => Math.abs(got[4 * i + k] - want[3 * i + k])));
        if ([0, 1, 2].some((k) => want[3 * i + k] !== ground[k])) m.painted++;
        if (by) m.differ++;
        m.most = Math.max(m.most, by);
      }
      return m;
    });
  });
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("a far layer is the same pixels in both painters", { skip }, async () => {
  const kept = JSON.parse(readFileSync(new URL("./far-layers.json", import.meta.url), "utf8"));
  const painter = readFileSync(new URL("./art-depth.js", import.meta.url), "utf8").replace(/^export /gm, "");
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let found;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${painter};Object.assign(window, { clearSky, paintFill, paintPicture });` });
    found = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  assert.equal(found.length, 6);
  for (const m of found) {
    if (process.env.GP_SHOW) console.log(JSON.stringify(m));
    const at = `the camera at ${m.camera}, scale ${m.scale}`;
    assert.ok(m.painted >= 600, `${at}: ${m.painted} pixels painted`);
    assert.ok(m.most <= MOST, `${at}: a pixel is ${m.most} of 255 apart`);
  }
});
