// `?level=NAME` (level.js), checked without a browser. Run with
// `node --test scripts/web/page/level.test.mjs`.
import test from "node:test";
import assert from "node:assert/strict";
import { startPlace, withLevel } from "./level.js";

const bundle = (model) => new TextEncoder().encode(JSON.stringify({ model }));
const model = (bytes) => JSON.parse(new TextDecoder().decode(bytes)).model;

test("a level is started by one start_level line, whatever the model said", () => {
  const named = '[model]\nname = "a"\nstart_level = "main"\n';
  // The level the model starts at already: the line is not said twice
  // (GitHub issue 332: the page's new build starts at the level being played).
  assert.equal(model(withLevel(bundle(named), "main")), named);
  assert.equal(model(withLevel(bundle(named), "two")), '[model]\nname = "a"\nstart_level = "two"\n');
  assert.equal(model(withLevel(bundle('[model]\nname = "a"\n'), "two")), '[model]\nstart_level = "two"\nname = "a"\n');
  const same = bundle(named);
  assert.equal(withLevel(same, null), same);
  assert.throws(() => withLevel(bundle('name = "a"\n'), "two"));
});

test("a new build starts in the place the one before it was, or at the level", async () => {
  // A build that takes a save only of the bundle it was made on, as the
  // module does by the model's digest.
  const build = (model) => ({
    at: null,
    load(b) {
      if (b === "gone@broken") throw new Error("no level `gone`");
      this.at = b;
    },
    loadRecord(r, profile) {
      if (r.profile !== profile) return { profile: r.profile };
      return r.of === this.at ? { loaded: true } : { refused: "Can't load a save from another version" };
    },
    bundle: async (level) => `${level}@${model}`,
  });
  const record = { of: "null@same", profile: "retro" };
  // The person is in level two of a game started at its first level: the
  // place is tried on a game started there, not at level two.
  const same = build("same");
  assert.deepEqual(await startPlace(same, { start: null, record }, "two", "retro", same.bundle), { kept: true, level: null });
  // The model changed: the level, from its start.
  const other = build("other");
  assert.deepEqual(await startPlace(other, { start: null, record }, "two", "retro", other.bundle),
    { kept: false, level: "two", why: "Can't load a save from another version" });
  // Other settings, a start level that is gone, and no place at all.
  assert.equal((await startPlace(same, { start: null, record }, "two", "easy", same.bundle)).level, "two");
  const broken = build("broken");
  assert.deepEqual(await startPlace(broken, { start: "gone", record }, "two", "retro", broken.bundle),
    { kept: false, level: "two", why: "no level `gone`" });
  assert.deepEqual(await startPlace(same, null, "two", "retro", same.bundle), { kept: false, level: "two", why: null });
});
