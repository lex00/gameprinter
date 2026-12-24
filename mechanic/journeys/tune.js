// PLAY for a new game (GitHub issue 332): what tabs.js's tunePane decides
// without the page, so it is tested without a browser (tune.test.mjs). A
// game is tuned by playing: an agent changes its files, the page builds the
// change and plays it, and nothing is committed until the person says keep.

/** A line a file of the working copy: `changed model.toml`, and under it
 * each value that moved. Exported for the tests. */
export function workingLines(files) {
  const out = [];
  for (const f of files ?? []) {
    out.push(`${f.how} ${f.file}`);
    for (const x of f.values ?? []) out.push(`  ${x.path}: ${x.was ?? "nothing"} -> ${x.is ?? "nothing"}`);
    if (f.more > 0) out.push(`  and ${f.more} more values`);
  }
  return out;
}

/** What PLAY does next for a new game, from the copy's answer and what the
 * frame plays: `build` (the files changed since the build, and no build of
 * that change was started), `ready` (a build newer than the one played),
 * else nothing. Exported for the tests.
 * @param {{changed_ms?: number, play_built_ms?: number}} files
 * @param {{state?: string, started_ms?: number}} job the build's last run
 * @param {{shown: number, tried: number}} at the build the frame plays, and
 *   the change a build was last started for */
export function tuneStep(files, job, at) {
  const changed = files?.changed_ms ?? 0;
  const built = files?.play_built_ms ?? 0;
  if (!built || job?.state === "running") return "";
  if (changed > built) {
    // One try a change: a build that failed isn't started again until the
    // files change again.
    if (at.tried >= changed || (job?.state === "failed" && (job.started_ms ?? 0) >= changed)) return "";
    return "build";
  }
  return at.shown && built > at.shown ? "ready" : "";
}

/** Whether a build that is `ready` is loaded without a press: the person
 * asked for each at once, or the game in the frame doesn't play (it never
 * started, or it stopped), so there is nothing to interrupt (GitHub issue
 * 377). Exported for the tests.
 * @param {string} step what tuneStep said
 * @param {boolean} atOnce
 * @param {{error?: string|null}|null|undefined} game the frame's `__gp` */
export function playsNow(step, atOnce, game) {
  return step === "ready" && (atOnce || !!game?.error);
}

/** The address the frame plays a build at: the build's stamp (so a new one
 * is fetched), the level being played, and the game's own look when the
 * build lists one (`themes/index.json`: the first, a new game's own).
 * `place` when the person's place in the build before is handed over with it
 * (preview.js reads it from this page, and takes it or starts the level).
 * Exported for the tests.
 * @param {string} link the build's page, with its query
 * @param {number} built when the build was made
 * @param {string|null} level
 * @param {{themes?: {id: string}[]}|null} looks
 * @param {boolean} place */
export function playSrc(link, built, level, looks, place = false) {
  const look = looks?.themes?.[0]?.id;
  return `${link}&b=${built}`
    + (level ? `&level=${encodeURIComponent(level)}` : "")
    + (typeof look === "string" && look ? `&theme=${encodeURIComponent(look)}` : "")
    + (place ? "&place=1" : "");
}

/** Where the build in the frame began, in a line, or "" when it was handed
 * no place (the first build, or a level started again on a press).
 * Exported for the tests.
 * @param {{kept?: boolean, level?: string|null, why?: string|null}|null} place
 *   the frame's own answer (preview.js `__gp.place`) */
export function placeSays(place) {
  if (place?.kept) return "It went on from where you were.";
  if (!place?.why) return "";
  const again = `It started ${place.level ? `${place.level} again` : "again"}`;
  // The game's code says what it keeps of its own isn't as it was
  // (gp_sim::save::OTHER_CODE).
  if (place.why.includes("other game code")) return `${again}: the game's code changed what it keeps, so your place doesn't fit it.`;
  return `${again}: a place is kept through a change to the game's code, pictures or sound, not one to its numbers, rules or stages.`;
}
