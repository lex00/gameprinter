// node --test scripts/web/page/letters.test.mjs
//
// Words in a theme's font (GitHub issue 335), painted by the page's painter
// (art-depth.js) on the canvas of a real browser and held to the tools'
// painter's (letters.json, which crates/gp-look/tests/letters.rs writes and
// holds): the same letters' pictures, put down one pixel to one, at two of the
// scales a page may draw the look at. A pixel a letter covers whole or not
// at all is the same in both; one it covers partly may be MOST apart, for
// the browser keeps a picture's colours multiplied by its alpha in 8 bits.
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
function measure({ size, ground, cases }) {
  const bytes = (hex) => Uint8Array.from(hex.match(/../g), (x) => parseInt(x, 16));
  return cases.map(({ scale, draws, letters, rows }) => {
    const [W, H] = size.map((v) => v * scale);
    const ctx = new OffscreenCanvas(W, H).getContext("2d");
    ctx.fillStyle = `rgb(${ground.slice(0, 3)})`;
    ctx.fillRect(0, 0, W, H);
    for (const d of draws) {
      const [, , ch, em, color] = d[0];
      const { w, h, rgba } = window.letterPixels(bytes(letters[`${ch}:${em}`]), color);
      const img = new OffscreenCanvas(w, h);
      img.getContext("2d").putImageData(new ImageData(rgba, w, h), 0, 0);
      window.paintLetter(ctx, img, d, scale);
    }
    const got = ctx.getImageData(0, 0, W, H).data;
    const want = new Uint8Array(W * H * 3).map((_, i) => ground[i % 3]);
    rows.forEach((row, y) => {
      for (const run of row.split(" ").filter(Boolean)) {
        const [x, hex] = run.split(":");
        want.set(bytes(hex), 3 * (y * W + Number(x)));
      }
    });
    const m = { scale, painted: 0, differ: 0, most: 0, whole: 0 };
    const colors = new Set(draws.map((d) => String(d[0][4])));
    for (let i = 0; i < W * H; i++) {
      const [a, b] = [0, 1, 2].map((k) => [got[4 * i + k], want[3 * i + k]]).reduce(([p, q], [x, y]) => [[...p, x], [...q, y]], [[], []]);
      const by = Math.max(...a.map((v, k) => Math.abs(v - b[k])));
      if (a.some((v, k) => v !== ground[k]) || b.some((v, k) => v !== ground[k])) m.painted++;
      if (by) m.differ++;
      if (by && colors.has(String(b))) m.whole++;
      m.most = Math.max(m.most, by);
    }
    return m;
  });
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("words in a theme's font are the same letters' pictures in both painters", { skip }, async () => {
  const kept = JSON.parse(readFileSync(new URL("./letters.json", import.meta.url), "utf8"));
  const painter = readFileSync(new URL("./art-depth.js", import.meta.url), "utf8").replace(/^export /gm, "");
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let found;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${painter};Object.assign(window, { letterPixels, paintLetter });` });
    found = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  assert.equal(found.length, 2);
  for (const m of found) {
    if (process.env.GP_SHOW) console.log(JSON.stringify(m));
    const at = `at scale ${m.scale}`;
    assert.ok(m.painted > 100, `${at}: ${m.painted} pixels painted`);
    assert.equal(m.whole, 0, `${at}: a pixel a letter covers whole differs`);
    assert.ok(m.most <= MOST, `${at}: a pixel is ${m.most} of 255 apart`);
  }
});
