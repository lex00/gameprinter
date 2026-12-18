// The parts of the scene recorder (scripts/web/demo-record-scene.mjs) that
// need no browser: the pages it opens, and what it says of a recording.
// GitHub issue 256: a theme's scene (a credits roll a `#+ scene_when` rule
// starts) plays only where a person plays the model, never in a clip shown
// or while recording, so a demo made from clips couldn't show it. Checked by
// scripts/web/demo-scene.test.mjs.

/** The key that ends the scene's first, unrecorded pass: no game's button
 * and no key of the page's shell (preview.js), and any key ends a scene
 * that wasn't started by its rule. */
export const END_KEY = "F12";

/** The pages the recorder opens, from the screen page's address
 * (`http://HOST/mechanic/GAME/screen.html`, or the game's folder):
 * `host`, a page of the game's folder the recorder serves itself, which
 * keeps the person's ROM for the model's frame (as the screen page does,
 * `__gpRom`, so the game's sound board plays the scene's tune); and
 * `play`, the model's play page in the theme, keyboard play, where a
 * theme's scenes play (scene-play.js PAGE_MODES), the build beside it. */
export function scenePages(screenUrl, theme) {
  const u = new URL(screenUrl);
  if (!/\/mechanic\/[^/]+\/(screen\.html)?$/.test(u.pathname)) throw new Error(`${screenUrl} is not a game's screen page (http://HOST/mechanic/GAME/screen.html)`);
  if (!theme || theme === "game") throw new Error("a scene is a theme's: name the theme");
  const dir = new URL(u.pathname.replace(/screen\.html$/, ""), u.origin);
  const play = new URL("rebuild/index.html", dir);
  play.search = new URLSearchParams({ files: "here", theme, scale: "fit" }).toString();
  return { host: new URL("demo-scene.html", dir).href, play: play.href };
}

/** The host page's headers: the model's module runs with its limits only
 * in a page isolated from other sites, as gp serve serves its pages. */
export const HOST_HEADERS = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" };

/** The host page: the ROM the server holds for the person (the game
 * folder's `rom`, which the screen page reads too), given to the model's
 * frame as `__gpRom`, and that frame at the page's full size. */
export function hostPage(play) {
  return `<!doctype html><meta charset=utf-8><title>scene</title>
<style>html,body{margin:0;height:100%;background:#000;overflow:hidden}iframe{border:0;width:100%;height:100%;display:block}</style>
<script>
const rom = fetch("rom").then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error("the ROM: " + r.status)))).then((b) => new Uint8Array(b));
window.__gpRom = () => rom;
</script>
<iframe id="model" src="${play.replace(/&/g, "&amp;").replace(/"/g, "&quot;")}" allow="autoplay"></iframe>`;
}

/** What a scene's recording is, from what the page did: `{ whole, says }`
 * as demo-check's verdict. `r`: `name`, `started` (the page started the
 * scene), `ended` ("itself" when the scene ran out of frames, "time" when
 * the recorder gave up waiting), `seconds` (recorded), `drawn` (pictures
 * of the scene copied into the recording), `tune` (`{frames}` of the
 * board's tune as the scene ended, the scene's frames since it plays one a
 * frame; null when it played none) and `fps` (the game's frames a second). */
export function sceneVerdict(r) {
  if (!r.started) return { whole: false, says: [`the page has no scene ${r.name} in this theme, or plays no scenes`] };
  const says = [];
  if (r.ended !== "itself") says.push(`the scene ${r.name} hadn't ended after ${r.seconds.toFixed(1)} s`);
  if (!r.drawn) says.push(`no picture of the scene ${r.name} was drawn`);
  if (r.tune && r.fps > 0) {
    // The scene's frames played against the time it took: a browser too
    // slow for the theme plays a scene slower (at most four frames a
    // browser frame, scene-play.js stepScene), and its tune with it.
    const want = r.tune.frames / r.fps;
    if (Math.abs(r.seconds - want) > Math.max(1, want * 0.05)) says.push(`the scene's ${r.tune.frames} frames are ${want.toFixed(1)} s of play, recorded in ${r.seconds.toFixed(1)} s`);
  }
  if (says.length) return { whole: false, says };
  const tune = r.tune ? `, its tune ${r.tune.frames} frames of the board` : ", no tune";
  return { whole: true, says: [`the scene ${r.name} from its first frame to its end by itself: ${r.seconds.toFixed(1)} s, ${r.drawn} pictures${tune}`] };
}
