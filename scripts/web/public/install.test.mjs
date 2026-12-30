// node --test scripts/web/public/install.test.mjs
//
// What the page downloads (install.js, GitHub issue 188): of a game its
// play files, of a theme its text files and the pictures they name, and
// of a record kept before only what plays was downloaded, every file.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { keptFiles, lazyPlay, namedPictures, offlineWords, playsFirst, themePicture } from "./install.js";

const f = (path, role) => ({ path, hash: path, size: 1, ...(role ? { role } : {}) });

test("of a game only its play files come first, a role deciding where a file has one", () => {
  const game = { kind: "game", files: [f("play/bundle.json"), f("play/lift/index.json"), f("model.toml"), f("evidence/clip.toml"), f("ext/src/lib.rs"), f("extra/page.json", "play"), f("play/notes.md", "source")] };
  assert.deepEqual(game.files.filter((x) => playsFirst(game, x)).map((x) => x.path), ["play/bundle.json", "play/lift/index.json", "extra/page.json"]);
});

test("of a theme its files under theme/ come first but the pictures, which come when its texts name them", () => {
  const theme = { kind: "content", files: [f("theme/look.txt"), f("theme/art.txt"), f("theme/scenes/intro.txt"), f("theme/art/hero.png"), f("theme/art/unused.png"), f("theme/art/intro-sky.png"), f("theme/scenes/door.png"), f("theme/art/packs/hero.walk.pack"), f("preview.png"), f("README.md")] };
  assert.deepEqual(theme.files.filter((x) => playsFirst(theme, x)).map((x) => x.path), ["theme/look.txt", "theme/art.txt", "theme/scenes/intro.txt"]);
  const texts = new Map([
    ["theme/look.txt", "gp-look 1\nart = art.txt\n"],
    ["theme/art.txt", "gp-art 1\nscale 8\npic sprite-hero art/hero.png 32 32 0 0\n#+ scene intro scenes/intro.txt\n#+ pack hero walk art/packs/hero.walk.pack\n"],
    ["theme/scenes/intro.txt", "gp-scene 1\nlayer art/intro-sky.png\nlayer door.png\n"],
  ]);
  assert.deepEqual(namedPictures(theme, texts).map((x) => x.path), ["theme/art/hero.png", "theme/art/intro-sky.png", "theme/scenes/door.png"]);
  // A theme with no large-art rules draws its pictures by name: all of them.
  const pixel = new Map([["theme/look.txt", "gp-look 1\n"]]);
  assert.equal(namedPictures(theme, pixel).length, 4);
});

test("a record keeps every file its manifest names and in plays those downloaded; one kept before has them all", () => {
  const files = [f("play/a.json"), f("model.toml")];
  assert.deepEqual(keptFiles({ files, plays: ["play/a.json"] }).map((x) => x.path), ["play/a.json"]);
  assert.equal(keptFiles({ files }).length, 2);
});

// GitHub issue 276 (from 188): a game's own themes under play/themes/
// download as the frame draws them, not whole with the game.
test("a game's own themes' pictures aren't got with it; their texts are", () => {
  const game = { kind: "game", files: [f("play/bundle.json"), f("play/themes/index.json"), f("play/themes/dusk/look.txt"), f("play/themes/dusk/art/sky.png"), f("play/themes/paper/look.txt"), f("play/themes/paper/sprites/hero.png"), f("play/assets/hero.png"), f("play/themes/odd.png", "play")] };
  assert.deepEqual(game.files.filter((x) => playsFirst(game, x)).map((x) => x.path), ["play/bundle.json", "play/themes/index.json", "play/themes/dusk/look.txt", "play/themes/paper/look.txt", "play/assets/hero.png", "play/themes/odd.png"]);
  assert.equal(themePicture("play/themes/dusk/art/sky.png"), true);
  assert.equal(themePicture("play/assets/hero.png"), false);
  assert.equal(themePicture("play/themes/dusk/look.txt"), false);
  // A sequence's pack comes as its pictures do, when the frame asks.
  assert.equal(themePicture("play/themes/dusk/art/packs/hero.walk.pack"), true);
});

test("the frame fetches a theme's pictures as it draws them, each once, and never a theme it doesn't draw", async () => {
  // A made-up game with two made-up themes of three pictures each.
  const paths = ["play/bundle.json", "play/themes/index.json"];
  for (const t of ["dusk", "paper"]) paths.push(`play/themes/${t}/look.txt`, `play/themes/${t}/a.png`, `play/themes/${t}/b.png`, `play/themes/${t}/c.png`);
  const rec = { kind: "game", files: paths.map((p) => f(p)) };
  const kept = new Map(rec.files.filter((x) => playsFirst(rec, x)).map((x) => [x.path.slice(5), new Uint8Array([1])]));
  const fetched = [];
  const store = lazyPlay(kept, rec, async (file) => {
    fetched.push(file.path);
    return new Uint8Array([2]);
  });
  // Playing in the game's own look reads the themes' texts alone.
  for (const n of ["bundle.json", "themes/index.json", "themes/dusk/look.txt", "themes/paper/look.txt"]) assert.ok(await store.get(n), n);
  assert.equal(fetched.length, 0, "no theme picture is fetched before one is drawn");
  // Dusk drawn: its pictures, each fetched once however often it is asked for.
  const drawn = await Promise.all(["a", "b", "c", "a", "b"].map((x) => store.get(`themes/dusk/${x}.png`)));
  assert.ok(drawn.every((b) => b?.[0] === 2));
  assert.equal(await store.get("themes/dusk/a.png"), drawn[0]);
  assert.deepEqual(fetched, ["play/themes/dusk/a.png", "play/themes/dusk/b.png", "play/themes/dusk/c.png"]);
  // A name the record doesn't hold, or a file that is no theme picture, is not fetched.
  assert.equal(store.get("themes/dusk/none.png"), undefined);
  assert.equal(store.get("model.toml"), undefined);
  assert.equal(fetched.length, 3, "paper, never drawn, is never fetched");
  // A fetch that fails is tried again the next time.
  let fail = true;
  const again = lazyPlay(new Map(), rec, async () => {
    if (fail) throw new Error("away");
    return new Uint8Array([3]);
  });
  await assert.rejects(again.get("themes/paper/a.png"));
  fail = false;
  assert.equal((await again.get("themes/paper/a.png"))[0], 3);
});

test("the page says which themes play offline", () => {
  // A game of its own files: a theme plays offline once shown (lazyPlay).
  assert.match(offlineWords(true), /plays offline, in its own pictures and in each of its themes once it has been shown here\.$/);
  // A ROM game's themes come with the lift: all of them.
  assert.match(offlineWords(false), /plays offline, in every theme it has\.$/);
  // The page says it with these words, not a plain "plays offline."
  const page = readFileSync(new URL("./page.js", import.meta.url), "utf8");
  assert.ok(page.includes("x.offlineWords(KINDS[facts.rom.kind].own)"));
  assert.ok(!page.includes("so it plays offline.`"));
});
