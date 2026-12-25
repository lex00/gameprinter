// node --test scripts/web/page/ground.test.mjs
//
// A ground turned under a camera (GitHub issue 341), painted by the page's
// painter (art-depth.js, `slantStrips`) on the canvas of a real browser and
// held to the tools' painter's (ground.json, which
// crates/gp-look/tests/ground.rs writes and holds): at several turns, tilted,
// see-through, today's lines said as turned ones, and from a camera that
// leans (GitHub issue 326). And layers whose lines each take a row of the
// picture (`lineStrips`; GitHub issue 347). How far apart the two
// may be is each game's contract's to say, as for a turned sprite
// (painters.test.mjs; painters.json lists them). And the ground under a
// thing's foot is the spot it stands on, to a game pixel (GitHub issue 362):
// feet.json has the feet, which crates/gp-web/tests/camera.rs writes, and
// crates/gp-look/tests/ground.rs holds the tools' painter to them.
//
// Needs what painters.test.mjs needs, and is skipped without it. GP_SHOW=1
// prints what was measured.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { join } from "node:path";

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

// Runs in the page: each case painted as the page draws a theme's art, and
// compared with the tools' pixels.
function measure({ size, top, ground, picture, art, cases }) {
  const pics = art.map((bytes) => {
    const c = new OffscreenCanvas(...picture);
    c.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes), ...picture), 0, 0);
    return c;
  });
  return cases.map(({ name, scale, holes, draw, pixels, top: from = top }) => {
    const [W, H] = size.map((v) => v * scale);
    const ctx = new OffscreenCanvas(W, H).getContext("2d");
    ctx.fillStyle = `rgb(${ground.slice(0, 3)})`;
    ctx.fillRect(0, 0, W, H);
    ctx.imageSmoothingEnabled = true;
    ctx.globalAlpha = draw[7] / 255;
    window.paintPicture(ctx, pics[holes ? 1 : 0], draw, scale);
    const got = ctx.getImageData(0, 0, W, H).data;
    const m = { name, scale, leans: draw[10] !== null, painted: 0, differ: 0, most: 0, sum: 0 };
    const first = from * scale * W;
    for (let i = 0; i < W * H; i++) {
      const at = 6 * (i - first);
      const want = [0, 1, 2].map((k) => (i < first ? ground[k] : parseInt(pixels.slice(at + 2 * k, at + 2 * k + 2), 16)));
      const g = [0, 1, 2].map((k) => got[4 * i + k]);
      if ([0, 1, 2].every((k) => g[k] === ground[k] && want[k] === ground[k])) continue;
      const by = Math.max(...[0, 1, 2].map((k) => Math.abs(g[k] - want[k])));
      m.painted++;
      m.sum += by;
      if (by) m.differ++;
      m.most = Math.max(m.most, by);
    }
    return m;
  });
}

// Runs in the page: how far the ground painted under each foot is from the
// spot it stands on, in game pixels. A pixel's red and green are the point of
// the picture it shows, and `to` is the way from there to the window.
function underFeet({ size, chart, scale, feet }) {
  const pic = new ImageData(chart, chart);
  for (let i = 0; i < chart * chart; i++) pic.data.set([i % chart, Math.floor(i / chart), 0, 255], 4 * i);
  const img = new OffscreenCanvas(chart, chart);
  img.getContext("2d").putImageData(pic, 0, 0);
  const ctx = new OffscreenCanvas(...size.map((v) => v * scale)).getContext("2d", { willReadFrequently: true });
  return feet.map(({ foot, to, draw }) => {
    const at = foot.map((v) => Math.floor(v * scale));
    ctx.fillStyle = "rgb(90, 90, 90)";
    ctx.fillRect(...at, 1, 1);
    ctx.imageSmoothingEnabled = true;
    window.paintPicture(ctx, img, draw, scale);
    const [r, g, b] = ctx.getImageData(...at, 1, 1).data;
    // Blue is only what is under the ground.
    if (b) return null;
    const [x, y, z] = [0, 3, 6].map((k) => to[k] * (r + 0.5) + to[k + 1] * (g + 0.5) + to[k + 2]);
    return Math.hypot(x / z - foot[0], y / z - foot[1]);
  });
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("a turned ground is the same in both painters, to the tolerance", { skip }, async () => {
  const read = (f) => readFileSync(new URL(f, import.meta.url), "utf8");
  const kept = JSON.parse(read("./ground.json"));
  const { held } = JSON.parse(read("./painters.json"));
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let found;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${read("./art-depth.js").replace(/^export /gm, "")};window.paintPicture = paintPicture;` });
    found = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  assert.ok(held.length > 0, "no game's contract is held");
  assert.equal(found.length, 23);
  for (const m of found) {
    const mean = m.sum / m.painted;
    const at = `${m.name} at scale ${m.scale}`;
    if (process.env.GP_SHOW) console.log(`${at}: ${m.painted} painted, ${m.differ} differ, ${m.most} at most, ${mean.toFixed(2)} on average`);
    // The thirty rows under the horizon, whole; one that leans has its far
    // edge across them, and the one with keys is narrower than the window.
    if (m.leans || m.name === "a layer with keys") assert.ok(m.painted > 1000 * m.scale ** 2, `${at}: ${m.painted} pixels painted`);
    else assert.equal(m.painted, 48 * 30 * m.scale ** 2, `${at}: pixels painted`);
    for (const [game, most, average] of held) {
      assert.ok(m.most <= most, `${at}: a pixel is ${m.most} of 255 apart, more than ${most}, which ${game}'s contract allows`);
      assert.ok(mean <= average, `${at}: the pixels are ${mean.toFixed(2)} apart on average, more than ${average}, which ${game}'s contract allows`);
    }
  }
});

test("the ground under a foot is its spot, to a game pixel", { skip }, async () => {
  const read = (f) => readFileSync(new URL(f, import.meta.url), "utf8");
  const { size, chart, flight, window } = JSON.parse(read("./feet.json"));
  assert.equal(flight.length, 845);
  assert.ok(window.length > 400, `${window.length}`);
  // A line with the step down at the window's middle all through, as one that
  // doesn't know its horizon has it: what this test holds is there to be seen.
  const even = (f) => {
    const slants = f.draw[12].map(([row, x, y, dx, dy, ex, ey, off]) => {
      const mid = off ? ((128 - f.draw[1] / 16) * 65536) / off : 0;
      return [row, x, y, dx, dy, ex - mid * dx, ey - mid * dy, 0];
    });
    return { ...f, draw: [...f.draw.slice(0, 12), slants] };
  };
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${read("./art-depth.js").replace(/^export /gm, "")};window.paintPicture = paintPicture;` });
    for (const [part, feet] of Object.entries({ flight, window }))
      for (const scale of [1, 4]) {
        const found = await page.evaluate(underFeet, { size, chart, scale, feet });
        assert.ok(!found.includes(null), `${part} at scale ${scale}: no ground under a foot`);
        const most = Math.max(...found);
        const before = Math.max(...(await page.evaluate(underFeet, { size, chart, scale, feet: feet.map(even) })));
        if (process.env.GP_SHOW) console.log(`${part} at scale ${scale}: ${found.length} feet, most ${most.toFixed(2)} px, mean ${(found.reduce((a, b) => a + b) / found.length).toFixed(2)}; with one step down a line ${before.toFixed(2)}`);
        assert.ok(most <= 1, `${part} at scale ${scale}: a foot is ${most} px from its spot`);
        if (scale > 1) assert.ok(before > 1.5, `${part}: ${before}`);
      }
  } finally {
    await browser.close();
  }
});
