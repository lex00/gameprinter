// node --test scripts/web/public/install.test.mjs
//
// What the page downloads (install.js, GitHub issue 188): of a game its
// play files, of a theme its text files and the pictures they name, and
// of a record kept before only what plays was downloaded, every file.
import test from "node:test";
import assert from "node:assert/strict";
import { keptFiles, namedPictures, playsFirst } from "./install.js";

const f = (path, role) => ({ path, hash: path, size: 1, ...(role ? { role } : {}) });

test("of a game only its play files come first, a role deciding where a file has one", () => {
  const game = { kind: "game", files: [f("play/bundle.json"), f("play/lift/index.json"), f("model.toml"), f("evidence/clip.toml"), f("ext/src/lib.rs"), f("extra/page.json", "play"), f("play/notes.md", "source")] };
  assert.deepEqual(game.files.filter((x) => playsFirst(game, x)).map((x) => x.path), ["play/bundle.json", "play/lift/index.json", "extra/page.json"]);
});

test("of a theme its files under theme/ come first but the pictures, which come when its texts name them", () => {
  const theme = { kind: "content", files: [f("theme/look.txt"), f("theme/art.txt"), f("theme/scenes/intro.txt"), f("theme/art/hero.png"), f("theme/art/unused.png"), f("theme/art/intro-sky.png"), f("theme/scenes/door.png"), f("preview.png"), f("README.md")] };
  assert.deepEqual(theme.files.filter((x) => playsFirst(theme, x)).map((x) => x.path), ["theme/look.txt", "theme/art.txt", "theme/scenes/intro.txt"]);
  const texts = new Map([
    ["theme/look.txt", "gp-look 1\nart = art.txt\n"],
    ["theme/art.txt", "gp-art 1\nscale 8\npic sprite-hero art/hero.png 32 32 0 0\n#+ scene intro scenes/intro.txt\n"],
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
