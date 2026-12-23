// node --test scripts/web/page/particles.test.mjs
//
// Particles (GitHub issue 337), painted by the page's painter (art-depth.js,
// `paintFill`) on the canvas of a real browser and held to the tools'
// painter's (particles.json, which crates/gp-look/tests/particles.rs writes
// and holds): the four styles of a theme's `particles` effect, a burst, and
// the same burst far off under a camera. They cover the same pixels; one
// covered by several may be MOST apart, each rounded to 8 bits in turn.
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
  return cases.map(({ name, scale, draws, rows }) => {
    const [W, H] = size.map((v) => v * scale);
    const ctx = new OffscreenCanvas(W, H).getContext("2d");
    ctx.fillStyle = `rgb(${ground.slice(0, 3)})`;
    ctx.fillRect(0, 0, W, H);
    for (const d of draws) window.paintFill(ctx, d, scale);
    const got = ctx.getImageData(0, 0, W, H).data;
    const want = new Uint8Array(W * H * 3).map((_, i) => ground[i % 3]);
    rows.forEach((row, y) => {
      for (const run of row.split(" ").filter(Boolean)) {
        const [x, hex] = run.split(":");
        want.set(Uint8Array.from(hex.match(/../g), (v) => parseInt(v, 16)), 3 * (y * W + Number(x)));
      }
    });
    const m = { name, scale, painted: 0, differ: 0, most: 0 };
    for (let i = 0; i < W * H; i++) {
      const by = Math.max(...[0, 1, 2].map((k) => Math.abs(got[4 * i + k] - want[3 * i + k])));
      if ([0, 1, 2].some((k) => want[3 * i + k] !== ground[k])) m.painted++;
      if (by) m.differ++;
      m.most = Math.max(m.most, by);
    }
    return m;
  });
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("particles are the same boxes in both painters", { skip }, async () => {
  const kept = JSON.parse(readFileSync(new URL("./particles.json", import.meta.url), "utf8"));
  const painter = readFileSync(new URL("./art-depth.js", import.meta.url), "utf8").replace(/^export /gm, "");
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let found;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${painter};Object.assign(window, { paintFill });` });
    found = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  assert.equal(found.length, 6);
  for (const m of found) {
    if (process.env.GP_SHOW) console.log(JSON.stringify(m));
    const at = `${m.name} at scale ${m.scale}`;
    assert.ok(m.painted >= 20, `${at}: ${m.painted} pixels painted`);
    assert.ok(m.most <= MOST, `${at}: a pixel is ${m.most} of 255 apart`);
  }
});
