// node --test scripts/web/page/painters.test.mjs
//
// The two painters held to each other on pixels (GitHub issue 321). The
// page's painter (art-depth.js) paints a made-up sprite scaled and turned
// on the canvas of a real browser, and each picture is compared with the
// tools' painter's (painters.json, which crates/gp-look/tests/painters.rs
// writes and holds). How far apart they may be is each game's contract's to
// say (`[painters]` in fidelity.toml, docs/formats/contract.md; issue 328):
// no pixel's red, green or blue more than `most` apart, nor the pixels
// either paints more than `mean` apart on average. painters.json's `held`
// lists every game of the checkout with its two numbers, and each is held. A sprite scaled about
// its foot has its foot on the same row of game pixels at every scale. Each
// case is over the ground the kept file names: the turns and the radial
// view's pieces over white, where a turned box's dark edge shows most (issue
// 405), the rest over grey. The
// last two cases are a frame of six bodies a camera's view placed (issue 311),
// and the pieces of a radial view, one of them turned, each cut between the
// bodies before and behind it (issue 342). The last set is a theme's lossy
// WebP (issue 379): the file itself, which the browser decodes here and the
// tools decoded for the kept rows.
//
// Needs scripts/web/node_modules (playwright-core) and a Chromium: the one
// GP_CHROME names, else the headless shell in $GP_HOME/work. Skipped, and
// says so, without them. GP_SHOW=1 prints what was measured.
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

// Runs in the page: each case painted on a canvas, against the kept rows.
async function measure(kept) {
  const pixels = (rows, colours) =>
    rows.flatMap((r) =>
      r.split(" ").flatMap((w) => {
        const [n, k] = w.split("*").map(Number);
        return Array(n).fill(colours[k]);
      }),
    );
  const out = [];
  for (const { scale, colours, sprite, file, cases } of kept.sets) {
    const n = 16 * scale;
    const side = kept.side * scale;
    let own;
    if (file) {
      // A theme's file, decoded as the page decodes one (preview.js, image).
      const bytes = Uint8Array.from(file.match(/../g), (h) => parseInt(h, 16));
      own = await createImageBitmap(new Blob([bytes], { type: "image/webp" }));
    } else {
      own = new OffscreenCanvas(n, n);
      own.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(pixels(sprite, colours).flat()), n, n), 0, 0);
    }
    for (const c of cases) {
      const ground = c.ground;
      const ctx = new OffscreenCanvas(side, side).getContext("2d");
      ctx.fillStyle = `rgb(${ground.slice(0, 3)})`;
      ctx.fillRect(0, 0, side, side);
      // As the page draws a theme's art (preview.js, drawArt).
      ctx.imageSmoothingEnabled = true;
      for (const [x, y, w, h, ...t] of c.draws) window.paintPicture(ctx, own, [["art", 0], x, y, w, h, false, false, 255, [], t.length > 6 ? t.slice(6) : null, t.slice(0, 6), []], scale);
      const got = ctx.getImageData(0, 0, side, side).data;
      const want = pixels(c.rows, colours);
      const m = { scale, name: c.name, painted: 0, differ: 0, most: 0, sum: 0, foot: -1 };
      want.forEach((p, i) => {
        const g = [got[4 * i], got[4 * i + 1], got[4 * i + 2]];
        const on = [0, 1, 2].some((k) => g[k] !== ground[k]);
        if (on) m.foot = Math.floor(Math.floor(i / side) / scale);
        if (!on && [0, 1, 2].every((k) => p[k] === ground[k])) return;
        const by = Math.max(...[0, 1, 2].map((k) => Math.abs(g[k] - p[k])));
        m.painted++;
        m.sum += by;
        if (by) m.differ++;
        m.most = Math.max(m.most, by);
      });
      out.push(m);
    }
  }
  return out;
}

const exe = browserPath();
const pw = playwright();
const skip = !pw ? "no playwright-core in scripts/web/node_modules (npm ci there)" : !exe ? "no Chromium: set GP_CHROME, or fetch the headless shell (scripts/inspector/fetch-browser.sh)" : false;

test("a sprite scaled and turned is the same in both painters, to the tolerance", { skip }, async () => {
  const kept = JSON.parse(readFileSync(new URL("./painters.json", import.meta.url), "utf8"));
  const painter = readFileSync(new URL("./art-depth.js", import.meta.url), "utf8").replace(/^export /gm, "");
  const browser = await pw.chromium.launch({ executablePath: exe, args: ["--no-sandbox"] });
  let found;
  try {
    const page = await browser.newPage();
    await page.addScriptTag({ content: `${painter};window.paintPicture = paintPicture;` });
    found = await page.evaluate(measure, kept);
  } finally {
    await browser.close();
  }
  assert.ok(kept.held.length > 0, "no game's contract is held");
  assert.equal(found.length, kept.sets.reduce((n, s) => n + s.cases.length, 0));
  for (const m of found) {
    const mean = m.sum / m.painted;
    const at = `${m.name} at scale ${m.scale}`;
    if (process.env.GP_SHOW) console.log(`${at}: ${m.painted} painted, ${m.differ} differ, ${m.most} at most, ${mean.toFixed(2)} on average`);
    assert.ok(m.painted > 0, `${at}: nothing painted`);
    for (const [game, most, average] of kept.held) {
      assert.ok(m.most <= most, `${at}: a pixel is ${m.most} of 255 apart, more than ${most}, which ${game}'s contract allows`);
      assert.ok(mean <= average, `${at}: the pixels are ${mean.toFixed(2)} apart on average, more than ${average}, which ${game}'s contract allows`);
    }
    if (m.name.startsWith("foot")) assert.equal(m.foot, kept.foot, `${at}: the foot moved`);
  }
});
