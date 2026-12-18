// The scene recorder's pages and its word on a recording
// (scripts/web/demo-scene.mjs; GitHub issue 256), without a browser. Run
// with `node --test scripts/web/demo-scene.test.mjs`; `cargo test` runs it too.
import test from "node:test";
import assert from "node:assert/strict";
import { END_KEY, HOST_HEADERS, hostPage, scenePages, sceneVerdict } from "./demo-scene.mjs";

test("the play page is the model's, in the theme, in keyboard play where scenes play", () => {
  const p = scenePages("http://127.0.0.1:7796/mechanic/somegame/screen.html", "a-theme");
  assert.equal(p.host, "http://127.0.0.1:7796/mechanic/somegame/demo-scene.html");
  const play = new URL(p.play);
  assert.equal(play.pathname, "/mechanic/somegame/rebuild/index.html");
  assert.equal(play.searchParams.get("theme"), "a-theme");
  assert.equal(play.searchParams.get("files"), "here");
  // No word that runs the page another way: in control, run or test mode a
  // scene isn't started by the page (scene-play.js PAGE_MODES).
  for (const k of ["control", "run", "test"]) assert.equal(play.searchParams.has(k), false, k);
  // The game's folder serves as well as its screen page.
  assert.equal(scenePages("http://h:1/mechanic/somegame/", "t").host, "http://h:1/mechanic/somegame/demo-scene.html");
});

test("an address that isn't a game's screen page, or no theme, is refused", () => {
  assert.throws(() => scenePages("http://h/elsewhere/page.html", "t"), /screen page/);
  assert.throws(() => scenePages("http://h/mechanic/somegame/screen.html", "game"), /theme/);
  assert.throws(() => scenePages("http://h/mechanic/somegame/screen.html", ""), /theme/);
});

test("the host page keeps the ROM for the model's frame and is isolated as gp serve's pages are", () => {
  const html = hostPage("http://h/mechanic/somegame/rebuild/index.html?files=here&theme=t&scale=fit");
  assert.match(html, /window\.__gpRom = /);
  assert.match(html, /fetch\("rom"\)/);
  assert.match(html, /src="http:\/\/h\/mechanic\/somegame\/rebuild\/index\.html\?files=here&amp;theme=t&amp;scale=fit"/);
  assert.equal(HOST_HEADERS["Cross-Origin-Opener-Policy"], "same-origin");
  assert.equal(HOST_HEADERS["Cross-Origin-Embedder-Policy"], "require-corp");
  // The key that ends the first pass is no key of the page's own.
  assert.equal(END_KEY, "F12");
});

const good = { name: "credits", started: true, ended: "itself", seconds: 82.3, drawn: 4940, tune: { frames: 2470 }, fps: 30 };

test("a scene recorded from its start to its end by itself, its tune a frame a frame, is whole", () => {
  const v = sceneVerdict(good);
  assert.equal(v.whole, true);
  assert.equal(v.says[0], "the scene credits from its first frame to its end by itself: 82.3 s, 4940 pictures, its tune 2470 frames of the board");
  assert.match(sceneVerdict({ ...good, tune: null }).says[0], /no tune$/);
});

test("a scene not started, cut off, never drawn or played slow is not whole", () => {
  assert.deepEqual(sceneVerdict({ name: "credits", started: false }), { whole: false, says: ["the page has no scene credits in this theme, or plays no scenes"] });
  assert.deepEqual(sceneVerdict({ ...good, ended: "time", seconds: 600 }).says, ["the scene credits hadn't ended after 600.0 s", "the scene's 2470 frames are 82.3 s of play, recorded in 600.0 s"]);
  assert.deepEqual(sceneVerdict({ ...good, drawn: 0 }).says, ["no picture of the scene credits was drawn"]);
  // A browser too slow for the theme plays the scene slower than the game.
  assert.deepEqual(sceneVerdict({ ...good, seconds: 95 }).says, ["the scene's 2470 frames are 82.3 s of play, recorded in 95.0 s"]);
  // Within a second (or a twentieth) of its frames' time is fine.
  assert.equal(sceneVerdict({ ...good, seconds: 83.0 }).whole, true);
});
