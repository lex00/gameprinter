// `?level=NAME` (docs/web.md): the model started at that level, by writing
// `model.start_level` into the bundle's model text before the module reads
// it. The model's canonical text is a JSON string in the bundle, so its
// quotes and newlines are escaped here. A null level returns the bundle as it is.
export function withLevel(bytes, level) {
  if (level === null) return bytes;
  const text = new TextDecoder().decode(bytes);
  const line = `start_level = \\"${level}\\"`;
  // A model that names its start level has that line set, also when it is
  // the level asked for already (a second line would be a key said twice).
  const has = /start_level = \\"[^"\\]*\\"/;
  const out = has.test(text) ? text.replace(has, line) : text.replace("[model]\\n", `[model]\\n${line}\\n`);
  if (out === text && !text.includes(line)) throw new Error("this bundle's model has no [model] table to start a level in");
  return new TextEncoder().encode(out);
}

// Where a new build of a game starts (`?place`, GitHub issue 332): in
// `place` ({start, record}), what the build before it was playing, when this
// build's own rule for a save takes it: the same model in the same settings
// (gp_sim::save), so a change of code, picture or sound. The game must have
// been started at the same level too, which the model's digest covers, so
// the record is tried on the bundle at `place.start`. Otherwise at the level
// `wanted`, from its start. `bundleAt(level)` gives the bundle started at a
// level. Returns {kept, level}, and with nothing kept why (null when no
// place was given).
export async function startPlace(p, place, wanted, profile, bundleAt) {
  if (!place?.record) return { kept: false, level: wanted, why: null };
  try {
    p.load(await bundleAt(place.start));
    const got = p.loadRecord(place.record, profile);
    if (got.loaded) return { kept: true, level: place.start };
    return { kept: false, level: wanted, why: got.refused ?? `it was played in ${got.profile}` };
  } catch (e) {
    return { kept: false, level: wanted, why: String(e?.message ?? e) };
  }
}
