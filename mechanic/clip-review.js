// The screen page's clip review by level (GitHub issue 199, with #156's
// ON THE MODEL strip and DIFF jumps): `?review=LEVEL` opens one page a
// level, its clips from the game's scoreboard (a line's `clip` and its
// `level`), each played side by side, the original beside the model,
// with a strip under the clip's frames, green where the two agree on
// sprites and red where they differ (the clip's sprite runs,
// api/screen/sprite-runs), and PREVIOUS DIFF and NEXT DIFF jumping
// between the runs. A session's clip has the same strip, coloured by where
// the game state agrees (the clip's review, api/clips/N.rebuild.json), and
// its line names the measures that differ at the frame shown (GitHub issue
// 396). Everything here is pure: screen.js draws it.

/** The level a screen page's address reviews (`?review=LEVEL`), or null. */
export function reviewRoute(search) {
  const v = new URLSearchParams(search).get("review");
  return v && v.trim() ? v.trim() : null;
}

/** The address of a level's review, keeping the rest of `search`. */
export function reviewAddress(search, level) {
  const q = new URLSearchParams(search);
  if (level === null || level === undefined || level === "") q.delete("review");
  else q.set("review", String(level));
  const s = q.toString();
  return s ? `?${s}` : "?";
}

/** The levels the scoreboard's lines name, in order: numbers by value,
 *  then any other name. */
export function levelsOf(lines) {
  const all = [...new Set((lines ?? []).filter((l) => l?.clip && l.level !== undefined && l.level !== null && String(l.level) !== "").map((l) => String(l.level)))];
  return all.sort((a, b) => {
    const [x, y] = [Number(a), Number(b)];
    if (Number.isFinite(x) && Number.isFinite(y)) return x - y;
    if (Number.isFinite(x)) return -1;
    if (Number.isFinite(y)) return 1;
    return a.localeCompare(b);
  });
}

/** The scoreboard's name of the level a review asks for (`?review=`), or
 *  null; levelPick says why when null. */
export function levelOf(lines, asked) {
  return levelPick(lines, asked).level;
}

/** The level a review asks for, `{level, why}`: the level of that name;
 *  for a whole number N, the level named N (`02` for 2) when the levels
 *  are named by numbers, else the Nth level in order (levelsOf: bar1,
 *  street, title). A number is never read both ways, so ?review=4 opens
 *  no other level when the levels are 1, 2, 10 and title. Out of range,
 *  a name none has, or two levels that read as the same number: `level`
 *  null and `why` says so, and nothing opens. */
export function levelPick(lines, asked) {
  if (asked === null || asked === undefined) return { level: null, why: null };
  const a = String(asked).trim();
  const levels = levelsOf(lines);
  const listed = levels.length ? `its levels are ${levels.join(", ")}` : "it has no level yet";
  if (levels.includes(a)) return { level: a, why: null };
  if (!/^[0-9]+$/.test(a)) return { level: null, why: `The scoreboard has no level named ${a}: ${listed}.` };
  const n = Number(a);
  const numbered = levels.filter((l) => /^[0-9]+$/.test(l));
  if (numbered.length) {
    const same = numbered.filter((l) => Number(l) === n);
    if (same.length === 1) return { level: same[0], why: null };
    if (same.length > 1) return { level: null, why: `Levels ${same.join(" and ")} both read as ${a}, so neither opens: ask for one by its name.` };
    return { level: null, why: `The scoreboard has no level ${a}, and its levels are named by numbers, so ${a} is read as a name, not as a place in order: ${listed}.` };
  }
  if (n >= 1 && n <= levels.length) return { level: levels[n - 1], why: null };
  return { level: null, why: levels.length
    ? `The scoreboard has no level named ${a}, and ${a} is not a number from 1 to ${levels.length}: ${listed}.`
    : `The scoreboard has no clip of any level yet, so there is no level ${a} to review.` };
}

/** A level's clips, one each, in the scoreboard's order; an own-draws
 *  line's clip is the same clip as its plain line's. */
export function clipsOfLevel(lines, level) {
  const seen = new Set();
  const out = [];
  for (const l of lines ?? []) {
    if (!l?.clip || String(l.level) !== String(level) || seen.has(l.clip)) continue;
    seen.add(l.clip);
    out.push({ clip: l.clip, name: l.name, sprites: l.sprites ?? null, background: l.background ?? null });
  }
  return out;
}

/** The strip under a clip of `frames` frames: its stretches in order, each
 *  `{from, to, differ}`, red (`differ`) on a sprite run's frames and green
 *  between. Runs past the clip's end are cut to it. */
export function stripOf(frames, runs) {
  const n = Math.max(0, Math.floor(frames));
  const out = [];
  let at = 0;
  const sorted = [...(runs ?? [])].filter((r) => Number.isFinite(r?.from)).sort((a, b) => a.from - b.from);
  for (const r of sorted) {
    const from = Math.max(at, Math.min(n, r.from));
    const to = Math.min(n - 1, Math.max(r.from, r.to ?? r.from));
    if (from > to) continue;
    if (from > at) out.push({ from: at, to: from - 1, differ: false });
    out.push({ from, to, differ: true });
    at = to + 1;
  }
  if (at < n) out.push({ from: at, to: n - 1, differ: false });
  return out;
}

/** How many of the clip's frames differ. */
export function differing(frames, runs) {
  return stripOf(frames, runs).filter((s) => s.differ).reduce((n, s) => n + s.to - s.from + 1, 0);
}

/** The first frame of the next run after frame `f` (`dir` 1), or of the
 *  run before the one `f` stands in (`dir` -1); null when there is none. */
export function jumpTo(runs, f, dir) {
  const starts = [...(runs ?? [])].map((r) => r.from).filter(Number.isFinite).sort((a, b) => a - b);
  if (dir > 0) return starts.find((s) => s > f) ?? null;
  // Back: the start of the run `f` is in counts only when `f` is past it.
  const before = starts.filter((s) => s < f);
  return before.length ? before[before.length - 1] : null;
}

/** The frame of the strip a click at `x` of a strip `width` wide is on. */
export function frameAt(x, width, frames) {
  if (frames <= 0 || width <= 0) return 0;
  return Math.max(0, Math.min(frames - 1, Math.floor((x / width) * frames)));
}

/** The line over the strip: how much of the clip differs, in words. */
export function stripWords(frames, runs) {
  if (!runs) return "Scanning the clip's sprites on the model: the strip comes when the scan ends.";
  const d = differing(frames, runs);
  if (!d) return `All ${frames} frames agree on sprites: the strip is green.`;
  return `${d} of ${frames} frames differ on sprites, in ${runs.length} run${runs.length === 1 ? "" : "s"}: red on the strip. PREVIOUS DIFF and NEXT DIFF jump between them.`;
}

/** A session clip's review (api/clips/N.rebuild.json) laid on the clip's
 *  frames: `frameOf[i]` is the original's frame at the clip's frame i, and
 *  each of the review's frames says the original's frame it compared
 *  (`f`), whether the game state agrees there (`together`) and the
 *  measures that differ (`diffs`: `[measure, original, model]`). Gives the
 *  runs of frames that differ, for the strip and the DIFF jumps, and each
 *  frame's differing measures (null on a frame that agrees or wasn't
 *  compared). */
export function stateRuns(review, frameOf) {
  const at = new Map((review?.frames ?? []).map((r) => [r.f, r]));
  const diffs = frameOf.map((f) => { const r = at.get(f); return r && r.together === false ? r.diffs ?? [] : null; });
  const runs = [];
  diffs.forEach((d, i) => {
    if (!d) return;
    const last = runs[runs.length - 1];
    if (last && last.to === i - 1) last.to = i;
    else runs.push({ from: i, to: i });
  });
  return { runs, diffs };
}

/** The line under a session clip's strip: how much of the clip differs on
 *  game state and where it first does, then what differs at frame `f`. */
export function stateWords(frames, state, f) {
  if (state?.error) return `The clip couldn't be compared on the model: ${state.error}`;
  if (!state?.runs) return "Playing the clip on the model to compare the game state: the strip comes when it ends.";
  const d = differing(frames, state.runs);
  if (!d) return `All ${frames} frames agree on game state: the strip is green.`;
  const here = state.diffs[f];
  const shown = (here ?? []).slice(0, 4).map(([m, o, mine]) => `${m} is ${o} on the original and ${mine} on the model`);
  const more = here && here.length > shown.length ? `, and ${here.length - shown.length} more` : "";
  const now = !here ? `Frame ${f} agrees.` : shown.length ? `Frame ${f}: ${shown.join("; ")}${more}.` : `Frame ${f} differs.`;
  return `${d} of ${frames} frames differ on game state, first at frame ${state.runs[0].from}. ${now}`;
}

/** A clip's button words on a level's review: its name and what the
 *  scoreboard measured of its sprites. */
export function clipWords(c, runs = null, frames = 0) {
  const s = c.sprites;
  const measured = s && Number.isFinite(s.matched) ? `${s.matched} of ${s.total} frames agree on sprites` : "not measured yet";
  const scanned = runs && frames ? `; ${differing(frames, runs)} frames differ now` : "";
  return `${c.name}: ${c.clip} (${measured}${scanned})`;
}

/** The block of state a game's own code keeps, on a clip's frame: gp can't
 *  read it, so its size and hash are shown in `line`, which is put away
 *  for a game with none. `block` is the model's (`{bytes, hash, version}`,
 *  gp_draw_state's), or null. */
export function showBlock(line, block) {
  line.hidden = !block;
  line.textContent = block
    ? `THE GAME'S OWN BLOCK ON THE MODEL: ${block.bytes} BYTES, HASH ${block.hash}, VERSION ${block.version}`
    : "";
}
