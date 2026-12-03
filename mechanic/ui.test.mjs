// node --test mechanic/ui.test.mjs
//
// The shared looks (mechanic/ui.css; docs/mechanic-page.md, "Shared
// looks"): the colours are written in ui.css alone, every page loads it
// first, it has each part the pages build from, and a button made in a
// page's file is of a kind.
import test from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { buttonClass } from "./pose-refs.js";

const here = fileURLToPath(new URL(".", import.meta.url));

/** Every file under mechanic/ with one of `ends`, but the node tests. */
function files(ends, dir = here) {
  const out = [];
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...files(ends, p));
    else if (ends.some((x) => e.name.endsWith(x)) && !e.name.endsWith(".test.mjs")) out.push(p);
  }
  return out.sort();
}
const name = (p) => p.slice(here.length);
const read = (p) => readFileSync(p, "utf8");

/** `text` with its comments blanked, line for line. */
function code(text, js) {
  const blank = (m) => m.replace(/[^\n]/g, " ");
  let t = text.replace(/\/\*[\s\S]*?\*\//g, blank).replace(/<!--[\s\S]*?-->/g, blank);
  if (js) t = t.replace(/(^|[^:"'`\\])\/\/[^\n]*/g, (m, a) => a + blank(m.slice(a.length)));
  return t;
}

/** The colours `text` writes by number: a hex colour (3, 4, 6 or 8 digits)
 *  or a colour function with a number in it. In a stylesheet a hex colour
 *  is one in a declaration's value, after its colon, so an id such as #add
 *  in a selector is none. Each as "line N: what". */
export function coloursWritten(text, js = false, css = false) {
  const found = [];
  const hex = "#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![\\w-])";
  const re = new RegExp(`${css ? "(?<=:[^;{}]*)" : ""}${hex}|\\b(?:rgba?|hsla?)\\(\\s*[\\d.]`, "g");
  code(text, js).split("\n").forEach((line, i) => {
    for (const m of line.matchAll(re)) {
      found.push(`line ${i + 1}: ${m[0].replace(/\(.*/, "(")}`);
    }
  });
  return found;
}

test("the check for a colour written by number finds one in a rule, a style write and a colour function, and none in a comment or an id", () => {
  assert.deepEqual(coloursWritten("a { color: #f80; }\n/* issue #107 */\n#add, #bad-one { border: 1px solid #1c1c1c; }", false, true), ["line 1: #f80", "line 3: #1c1c1c"]);
  assert.deepEqual(coloursWritten('x.style.cssText = "background:#f0f"; // not #abc\nconst u = "http://x/#face-1"; player.rgba(slot);', true), ["line 1: #f0f"]);
  assert.deepEqual(coloursWritten("b { background: rgba(0, 0, 0, 0.6); color: var(--gold); }"), ["line 1: rgba("]);
  assert.deepEqual(coloursWritten("c { color: #ff00ff80; outline: 1px solid #abcd; }"), ["line 1: #ff00ff80", "line 1: #abcd"]);
});

test("no stylesheet, script or page under mechanic/ but ui.css writes a colour by its number", () => {
  const all = files([".css", ".js", ".html"]);
  assert.ok(all.length > 20 && all.some((p) => name(p) === "journeys/journeys.css"), "the files of mechanic/ and its folders are read");
  const wrong = [];
  for (const p of all) {
    if (name(p) === "ui.css") continue;
    for (const f of coloursWritten(read(p), p.endsWith(".js"), p.endsWith(".css"))) wrong.push(`${name(p)} ${f}`);
  }
  assert.deepEqual(wrong, [], "a colour is one of ui.css's names (var(--gold)), never a number in a page's own file");
  assert.ok(coloursWritten(read(join(here, "ui.css")), false, true).length > 10, "ui.css is where the numbers are");
});

test("ui.css has the tokens, the button's kinds and three sizes, and each part by its class", () => {
  const css = code(read(join(here, "ui.css")), false);
  for (const [token, value] of [["--h-s", "22px"], ["--h-m", "28px"], ["--h-l", "44px"]]) {
    assert.match(css, new RegExp(`${token}:\\s*${value};`), `${token} is ${value}`);
  }
  for (const token of ["--bg", "--panel", "--fg", "--line", "--muted", "--accent", "--gold", "--warn", "--rec", "--ok", "--pick", "--key", "--rule", "--mono", "--prose", "--grey-0", "--grey-6", "--s1", "--s4", "--f-xs", "--f-xl"]) {
    assert.match(css, new RegExp(`\\s${token}:`), `the token ${token}`);
  }
  for (const sel of [".btn", ".btn.s", ".btn.l", ".btn.primary", ".btn.paid", ".btn.danger", ".btn.quiet", ".btn.link", ".tile", ".tile.on", ".card", ".card.ask", ".row", ".panel", ".panel-body", ".band", ".band.own > .label", ".tag", ".field", ".field.prose", ".ask"]) {
    assert.ok(css.split("\n").some((l) => l.split("{")[0].split(",").map((s) => s.trim()).includes(sel)), `a rule for ${sel}`);
  }
  // The three heights are the sizes' and nothing else's.
  assert.match(css, /\.btn \{[^}]*min-height: var\(--h-m\)/);
  assert.match(css, /\.btn\.s \{[^}]*min-height: var\(--h-s\)/);
  assert.match(css, /\.btn\.l \{[^}]*min-height: var\(--h-l\)/);
  // A panel's body scrolls on its own, and what can't be used is dimmed.
  assert.match(css, /\.panel-body \{[^}]*overflow-y: auto/);
  assert.match(css, /button:disabled, select:disabled, input:disabled \{ opacity: 0\.45; cursor: default !important; \}/);
});

test("each page loads ui.css before its own stylesheet", () => {
  for (const [page, own] of [["screen.html", "screen.css"], ["start.html", "style.css"], ["watch.html", "style.css"], ["refine.html", "style.css"]]) {
    const html = read(join(here, page));
    const ui = html.indexOf("ui.css"), mine = html.indexOf(own);
    assert.ok(ui > 0 && mine > ui, `${page} links ui.css and then ${own}`);
  }
});

test("a label that holds PAID gives the paid kind, and no other label does", () => {
  assert.equal(buttonClass("COPY PROMPT"), "btn");
  assert.equal(buttonClass("APPROVE", "primary"), "btn primary");
  assert.equal(buttonClass("RESTORE", "quiet", "s"), "btn quiet s");
  assert.equal(buttonClass("TRY ON THIS POSE (PAID)"), "btn paid");
  assert.equal(buttonClass("MAKE THE ANCHOR AGAIN (PAID)", "primary", "l"), "btn paid l");
  // Asked for by a caller whose label doesn't say it: plain, so the look
  // never promises a cost the words don't name.
  assert.equal(buttonClass("UNLOCK AND GENERATE", "paid"), "btn");
  assert.equal(buttonClass("UNPAID LEAVE"), "btn", "PAID as a word of its own, not a part of one");
  assert.equal(buttonClass(null, "danger"), "btn danger");
});

test("every button written in a page's html is a button or a tile of ui.css, and paid only with PAID in its label", () => {
  let n = 0;
  for (const p of files([".html"])) {
    for (const m of read(p).matchAll(/<button\b([^>]*)>([\s\S]*?)<\/button>/g)) {
      n += 1;
      const cls = (m[1].match(/class="([^"]*)"/)?.[1] ?? "").split(/\s+/);
      assert.ok(cls.includes("btn") || cls.includes("tile"), `${name(p)}: <button${m[1]}> is neither`);
      assert.equal(cls.includes("paid"), /\bPAID\b/.test(m[2]), `${name(p)}: ${m[2]} and the paid kind`);
    }
  }
  assert.ok(n > 20, `${n} buttons read`);
});

test("no script under mechanic/ makes a button with no class, or writes a colour or a border into a style", () => {
  const wrong = [];
  for (const p of files([".js"])) {
    const text = code(read(p), true);
    text.split("\n").forEach((line, i) => {
      if (/\bel\("button",\s*""/.test(line)) wrong.push(`${name(p)} line ${i + 1}: a button with no class`);
      if (/\.style\.(?:cssText|color|background\w*|border\w*|outline\w*)\b/.test(line)) wrong.push(`${name(p)} line ${i + 1}: a look written into a style`);
    });
  }
  assert.deepEqual(wrong, []);
});
