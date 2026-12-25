// The game as a working copy (GitHub issues 332 and 352): what of its files
// differs from the game as it was last kept, with KEEP and DROP. PLAY for a
// new game (journeys/tabs.js) and the screen page (screen.js) both show it.

const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};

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

/** What the last KEEP or DROP did, in lines: one that failed, then the
 * last one done, while nothing differs again. Exported for the tests.
 * @param {{differs?: boolean}|null} w what differs (`gp game changed`)
 * @param {Record<string, any>} jobs the two buttons' last runs
 * @param {(ms: number) => string} when
 * @returns {{text: string, bad: boolean}[]} */
export function workingSays(w, jobs, when) {
  const out = [];
  for (const which of ["keep", "drop"]) {
    const j = jobs[which];
    if (j?.state === "failed") out.push({ bad: true, text: `${which === "keep" ? "KEEP" : "DROP"} didn't work, ${when(j.ended_ms)}: ${String(j.error ?? "no reason given").split("\n")[0]}` });
  }
  const { keep: kept, drop: dropped } = jobs;
  const last = (dropped?.ended_ms ?? 0) > (kept?.ended_ms ?? 0) ? "drop" : "keep";
  if (w?.differs) return out;
  if (last === "drop" && dropped?.state === "done" && dropped.json?.dropped) {
    out.push({ bad: false, text: `Dropped ${when(dropped.ended_ms)}: the game is back as it was last kept. What was dropped is saved as ${dropped.json.saved_as}, so your agent can have it back.` });
  } else if (kept?.state === "done" && kept.json?.kept) {
    const differ = kept.json.baselines?.differ ?? [];
    out.push({ bad: false, text: `Kept ${when(kept.ended_ms)} as the commit ${kept.json.commit}. ${differ.length ? `${differ.length === 1 ? "1 baseline no longer replays and has" : `${differ.length} baselines no longer replay and have`} to be recorded again: tell your agent.` : kept.json.baselines?.error ? "Its baselines couldn't be replayed: tell your agent." : "No baseline has to be recorded again."}` });
  }
  return out;
}

/** Draws the working copy into `box`: the files that differ, KEEP and DROP
 * (`act(label, about, which, cls)` makes a button), and what the last press
 * did. */
export function drawWorking(box, w, jobs, act, when) {
  if (w?.error) box.append(el("p", "jr-err", `What differs can't be read: ${w.error}`));
  else if (w?.differs) {
    box.append(el("p", "", `This is a working copy: ${w.files.length === 1 ? "1 file differs" : `${w.files.length} files differ`} from the game as it was last kept, and nothing of ${w.files.length === 1 ? "it" : "them"} is committed.`));
    box.append(el("pre", "cp-differs", workingLines(w.files).join("\n")));
    const row = el("div", "jr-act");
    row.append(
      act("KEEP", "Keeps every change as one commit. Nothing is pushed.", "keep", "btn primary jr-btn"), " ",
      act("DROP", "Puts the game's files back as they were last kept. What is dropped is saved as a commit of its own.", "drop", "btn jr-btn"),
    );
    box.append(row);
  } else if (w) box.append(el("p", "muted", "The game is as it was last kept: nothing differs."));
  for (const s of workingSays(w, jobs, when)) box.append(el("p", s.bad ? "jr-err" : "muted", s.text));
}
