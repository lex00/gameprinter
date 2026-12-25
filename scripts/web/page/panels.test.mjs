// node --test scripts/web/page/panels.test.mjs
//
// Panels (GitHub issue 339), painted by the page's painter (art-depth.js,
// `paintPart`) on the canvas of a real browser and held to the tools'
// painter's (panels.json, which crates/gp-look/tests/panels.rs writes and
// holds): the scratch game words' one picture at three sizes, a panel that
// repeats, near and far off under a camera, and one of each with no words at
// a place of its own (GitHub issue 362), at three scales each or more. The same
// pixels are covered. At the scale a picture is made for, a corner is the
// picture's own pixels in both, at most 1 apart where it is clear in part.
// Where it is smoothed they are held as painters.test.mjs holds a scaled
// picture: no pixel more than MOST apart, nor AVERAGE on average.
//
// Needs what painters.test.mjs needs, and is skipped without it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { join } from "node:path";

const MOST = 16;
const AVERAGE = 2;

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
async function measure({ ground, cases, pictures }) {
  const bytes = (hex) => Uint8Array.from(hex.match(/../g), (x) => parseInt(x, 16));
  const images = {};
  for (const [name, p] of Object.entries(pictures)) {
    const put = (w, h) => (images[name] = new OffscreenCanvas(w, h)).getContext("2d");
    if (p.png) {
      const img = new Image();
      img.src = `data:image/png;base64,${p.png}`;
      await img.decode();
      put(img.width, img.height).drawImage(img, 0, 0);
    } else put(...p.size).putImageData(new ImageData(new Uint8ClampedArray(bytes(p.rgba)), ...p.size), 0, 0);
  }
  return cases.map(({ name, scale, size, draws, rows }) => {
    const [W, H] = size.map((v) => v * scale);
    const ctx = new OffscreenCanvas(W, H).getContext("2d");
    ctx.fillStyle = `rgb(${ground.slice(0, 3)})`;
    ctx.fillRect(0, 0, W, H);
    for (const d of draws) window.paintPart(ctx, images[name.split("-")[0]], d, scale);
    const got = ctx.getImageData(0, 0, W, H).data;
    const want = new Uint8Array(W * H * 3);
    rows.forEach((row, y) => {
      let at = 3 * y * W;
      if (row === "=") return void want.copyWithin(at, at - 3 * W, at);
      for (const run of row.split(" ")) {
        const [hex, n] = run.split("*");
        for (let i = 0; i < Number(n ?? 1); i++, at += 3) want.set(bytes(hex), at);
      }
    });
    const m = { name, scale, painted: 0, differ: 0, most: 0, sum: 0 };
    for (let i = 0; i < W * H; i++) {
      const by = Math.max(...[0, 1, 2].map((k) => Math.abs(got[4 * i + k] - want[3 * i + k])));
      if ([0, 1, 2].some((k) => want[3 * i + k] !== ground[k])) m.painted++;
      if (by) m.differ++;
      m.sum += by;
      m.most = Math.max(m.most, by);
    }
    return m;
  });
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("a panel is the same in both painters", { skip }, async () => {
  const kept = JSON.parse(readFileSync(new URL("./panels.json", import.meta.url), "utf8"));
  for (const p of Object.values(kept.pictures)) if (p.file) p.png = readFileSync(new URL(`../../../${p.file}`, import.meta.url)).toString("base64");
  const painter = readFileSync(new URL("./art-depth.js", import.meta.url), "utf8").replace(/^export /gm, "");
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let found;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${painter};Object.assign(window, { paintPart });` });
    found = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  assert.equal(found.length, 13);
  for (const m of found) {
    const mean = m.sum / m.painted;
    if (process.env.GP_SHOW) console.log(`${m.name} at scale ${m.scale}: ${m.painted} painted, ${m.differ} differ, ${m.most} at most, ${mean.toFixed(2)} on average`);
    const at = `${m.name} at scale ${m.scale}`;
    assert.ok(m.painted > 1000, `${at}: ${m.painted} pixels painted`);
    const most = m.name.startsWith("plate") && m.scale === 4 ? 1 : MOST;
    assert.ok(mean <= AVERAGE, `${at}: the pixels are ${mean} apart on average`);
    assert.ok(m.most <= most, `${at}: a pixel is ${m.most} of 255 apart`);
  }
});
