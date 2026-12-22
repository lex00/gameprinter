// `?level=NAME` (level.js), checked without a browser. Run with
// `node --test scripts/web/page/level.test.mjs`.
import test from "node:test";
import assert from "node:assert/strict";
import { withLevel } from "./level.js";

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
