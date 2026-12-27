// The pose editor's references (GitHub issue 91). REFERENCES SENT listed a
// pose's references and gave no way to take one off: the face had no
// control at all, and the look only a dropdown whose "none" didn't read as
// remove. Each reference now has its own REMOVE, which sends one change to
// api/poses/CELL/refs; the server changes only the field named, so no
// control sends a value it read earlier for a field it isn't changing. A
// prompt that names a reference the call doesn't send is said before
// GENERATE (the sentence left behind when its reference was taken off).
//
// REMOVE is the one way to take a reference off (GitHub issue 115, landing
// 2): the box, the list and the thumbnail that add one say it is sent and
// take no press while it is (sentWhy). The words of a button that spends
// money are made here too (paidLabel), with the count of calls it makes.

// The pose workspace (GitHub issue 115, landing 3): its address, and the
// status the rail shows for each pose.

/** The address of the pose workspace for `theme`: the list of its poses,
 *  one pose open (`pose`), or its PROMPTS list (`prompts`). A query on the
 *  mechanic page's own address, so a reload stays where it was and the
 *  browser's back and forward go between poses. */
export function poseAddress(theme, pose = null, prompts = false, more = {}) {
  const q = new URLSearchParams({ page: "poses" });
  if (theme) q.set("look", theme);
  if (prompts) q.set("prompts", "1");
  else {
    if (pose) q.set("pose", pose);
    // A pose opened with one of its candidates selected (`pick`), and the
    // remake panel (`remake`: "new" before anything is sent, with `of`
    // the character it is for, then the remake's id).
    if (pose && more.pick) q.set("pick", more.pick);
    if (more.remake) q.set("remake", more.remake);
    if (more.remake && more.of) q.set("of", more.of);
    // An actor's poses unfolded on the rail (GitHub issue 169).
    if (more.actor) q.set("actor", more.actor);
  }
  return `?${q}`;
}

/** What an address's query asks of the pose workspace: {page (it is the
 *  workspace's), look, pose, prompts, pick, remake, of, actor}. */
export function poseRoute(search) {
  const q = new URLSearchParams(search);
  const prompts = q.get("prompts") === "1";
  const pose = prompts ? null : q.get("pose") || null;
  const remake = prompts ? null : q.get("remake") || null;
  return { page: q.get("page") === "poses", look: q.get("look") ?? "", pose, prompts, pick: pose ? q.get("pick") || null : null, remake, of: remake ? q.get("of") || null : null, actor: prompts ? null : q.get("actor") || null };
}

/** An actor's tag on its rail head, from its state as GET api/poses gives
 *  it (`actors[].state`, the ladder's: research report 115 and 116). The
 *  rail works out no state of its own. {word, tone}, the tone a tag's of
 *  ui.css; null for an actor with no state. */
export function actorTag(state) {
  const tags = { "done": ["DONE", "ok"], "waiting for picks": ["WAITING FOR PICKS", "warn"], "no look pose": ["NO LOOK POSE", ""] };
  const t = tags[state];
  return t ? { word: t[0], tone: t[1] } : null;
}

// The remake panel (GitHub issue 115, landing 5): a character's poses made
// again beside what they have, through POST api/poses/remake.

/** The word that opens the remake panel, on a character's head in the
 *  rail and in a pose's bar: the one way a pose with a picture is made
 *  again, beside what it has (GitHub issue 179). */
export const REMAKE_OPEN = "REGENERATE...";

/**
 * The poses the remake panel lists, each with its tick: `poses` are a
 * character's lines of api/poses, `from` the pose the panel was opened on
 * (null: opened on the character). A look anchor (a pose others take
 * their look from, `anchor_of`) is made again only on its own, since each
 * of those poses' next calls copies whatever it becomes: opened on the
 * character it is unticked and takes no tick; opened on the anchor itself
 * it alone is ticked and no other pose takes one. Opened on any other
 * pose, that pose alone is ticked and the rest can be.
 * Each: {cell, approved, anchor (how many follow it), ticked, off, why}.
 */
export function remakeTicks(poses, from = null) {
  const list = poses ?? [];
  const follows = (p) => (Array.isArray(p.anchor_of) ? p.anchor_of.length : 0);
  const fromAnchor = !!from && list.some((p) => p.cell === from && follows(p) > 0);
  return list.map((p) => {
    const anchor = follows(p), mine = p.cell === from;
    const n = anchor === 1 ? "1 pose takes" : `${anchor} poses take`;
    let ticked = from ? mine : !anchor, off = false, why = "";
    if (anchor && !mine) {
      ticked = false;
      off = true;
      why = `${p.cell} is a look anchor: ${n} their look from it (${p.anchor_of.join(", ")}), so it is made again only on its own. Open ${p.cell} and press ${REMAKE_OPEN} there`;
    } else if (fromAnchor && !mine) {
      off = true;
      why = `${from} is a look anchor and is made again on its own: open this pose, or its character, to make ${p.cell} again`;
    } else if (anchor) {
      why = `${p.cell} is a look anchor: ${n} their look from it (${p.anchor_of.join(", ")}), and their next calls copy its picked picture, which a new candidate does not change until it is approved`;
    }
    return { cell: p.cell, approved: !!p.approved, anchor, ticked, off, why };
  });
}

/** The model the remake panel starts on: the one most of the ticked poses
 *  were made with (`made_with`; the first such in the list's order on a
 *  tie), else the run's own; "" when neither is a model the bar offers.
 *  For one pose it is that pose's own, as its bar ticks it. */
export function remakeModel(poses, runModel = "", models = MODELS) {
  const n = new Map();
  for (const p of poses ?? []) if (p.made_with && models.includes(p.made_with)) n.set(p.made_with, (n.get(p.made_with) ?? 0) + 1);
  let best = "";
  for (const [m, k] of n) if (k > (n.get(best) ?? 0)) best = m;
  return best || (models.includes(runModel) ? runModel : "");
}

/** The remake's paid button: what it makes and how many paid calls, one a
 *  pose and a round, in the one form paid buttons have. */
export function remakeLabel(poses, each = 1) {
  return paidLabel(`REMAKE ${poses} ${poses === 1 ? "POSE" : "POSES"}`, poses * each);
}

/** What the remake's calls cost, said beside its button: from the run's
 *  newest picture of the model (`credits`, by model), or that the run has
 *  none to tell by. */
export function remakeCost(calls, model, credits = {}) {
  const one = credits?.[model];
  if (!calls) return "tick at least one pose";
  if (!Number.isFinite(one)) return `${calls === 1 ? "1 call" : `${calls} calls`} to ${model}: the run has no picture of that model to tell the credits by`;
  return `about ${calls * one} credits: ${calls === 1 ? "1 call" : `${calls} calls`} to ${model}, whose last picture in this run cost ${one}`;
}

/** The body POST api/poses/remake takes: the poses ticked, the one model,
 *  how many rounds each, and `anchor` when the one pose is a look anchor
 *  (the route refuses an anchor with no picked picture without it). */
export function remakeBody(ticks, model, each = 1) {
  const on = (ticks ?? []).filter((t) => t.ticked && !t.off);
  return { cells: on.map((t) => t.cell), models: [model], each, ...(on.some((t) => t.anchor) ? { anchor: true } : {}) };
}

/** A remake's row for one pose, from its entry of GET api/poses/remake/ID:
 *  {word, tone, why}, the tone a tag's of ui.css. */
export function remakeState(p) {
  const words = { waiting: ["WAITING", ""], making: ["MAKING", "work"], made: ["MADE", "ok"], failed: ["FAILED", "warn"] };
  const [word, tone] = words[p?.state] ?? [String(p?.state ?? "UNKNOWN").toUpperCase(), ""];
  return { word, tone, why: p?.state === "failed" ? (p.why ?? "the route gave no reason") : (p?.note ?? "") };
}

/** A remake picture's words under it: which it is, its round and model,
 *  and its outline score, or that none was measured. */
export function remakeWords(what, pic) {
  if (!pic) return what === "THE APPROVED" ? "NOT APPROVED: an open pose" : "no new picture yet";
  const o = Number.isFinite(pic.outline) ? `outline ${Math.round(pic.outline * 100)}%` : "outline not measured";
  return `${what} · round ${pic.round} · ${pic.model} · ${o}`;
}

/** The line over a remake's rows: how far it is. */
export function remakeSays(r) {
  const ps = r?.poses ?? [], n = (s) => ps.filter((p) => p.state === s).length;
  const parts = [`${n("made")} of ${ps.length} made`];
  if (n("failed")) parts.push(`${n("failed")} failed`);
  if (n("making")) parts.push(`${n("making")} being made`);
  if (n("waiting")) parts.push(`${n("waiting")} waiting`);
  return `REMAKE ${r?.id ?? ""}: ${r?.state === "done" ? "ended" : "running"} · ${parts.join(", ")} · ${r?.calls === 1 ? "1 paid call" : `${r?.calls ?? 0} paid calls`}`;
}

/** The rail's filter: each choice by its key and its words. */
export const POSE_FILTERS = [["all", "ALL POSES"], ["record", "HAS A RECORD"], ["open", "OPEN"], ["approved", "APPROVED"], ["older", "OLDER WORDS"], ["making", "MAKING"]];

/** The models GENERATE can send a pose to, in the order the bar lists
 *  them (the page server's POSE_MODELS). */
export const MODELS = ["gpt_image_2", "nano_banana_2.1", "seedream5.5", "gemini_image3.1_flash", "gen4_image", "gen4_image_turbo"];

/**
 * The model ticked for a pose when it opens (GitHub issue 115, landing 4):
 * the model of its approved recipe, else of its picked candidate, else of
 * its last candidate, else the run's own (`v.run_model`); "" when none of
 * those is a model the bar offers. Never a fixed first of the list: on a
 * theme whose every approved pose was made with one model the bar ticked
 * another.
 */
export function defaultModel(v, models = MODELS) {
  const cands = Array.isArray(v?.candidates) ? v.candidates : [];
  const tries = [
    v?.approved ? v.approved_recipe?.model : null,
    cands.find((c) => c.sha256 && c.sha256 === v?.picked)?.model,
    cands.at(-1)?.model,
    v?.run_model,
  ];
  return tries.find((m) => m && models.includes(m)) ?? "";
}

/**
 * The rail's two parts (landing 4), from the poses of api/poses, each with
 * its sprite as `group`: `characters`, the sprites that have a pose with a
 * record in the run, each [label, its poses with a record], the one most
 * worked on first; and `others`, every pose with no record, by sprite in
 * the same order. `counts` is {recorded, characters, rest, sprites}.
 */
export function railParts(poses) {
  const by = (list) => {
    const m = new Map();
    for (const p of list) { if (!m.has(p.group)) m.set(p.group, []); m.get(p.group).push(p); }
    const worked = (ps) => ps.reduce((n, p) => n + (p.candidates ?? 0), 0);
    return [...m].sort((a, b) => worked(b[1]) - worked(a[1]) || a[1].length - b[1].length);
  };
  const all = poses ?? [];
  const characters = by(all.filter((p) => p.record)), others = by(all.filter((p) => !p.record));
  const n = (groups) => groups.reduce((sum, [, ps]) => sum + ps.length, 0);
  return { characters, others, counts: { recorded: n(characters), characters: characters.length, rest: n(others), sprites: others.length } };
}

/** The rail's count line: the poses with a record and the rest, apart. */
export function railWords(theme, counts) {
  const of = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const mine = `${of(counts.recorded, "pose")} with a record, of ${of(counts.characters, "character")}`;
  return counts.rest ? `${theme}: ${mine}; ${of(counts.rest, "other pose")} of ${of(counts.sprites, "sprite")}` : `${theme}: ${mine}`;
}

/** The head of the rail's shut group of every sprite with no record. */
export function otherHead(n) {
  return `OTHER SPRITES · ${n}`;
}

/** A pose's status on the rail, from its line of api/poses (`p`) and the
 *  cells of approved poses made with older words than their layers hold
 *  (`older`): {key, word, tone}, the tone a tag's of ui.css. Being made
 *  wins, since that is what changes next. */
export function poseStatus(p, older = new Set()) {
  if (p?.making) return { key: "making", word: "MAKING", tone: "work" };
  // A pose kept as approved by decision (`kept` of its line: gp theme pose
  // keep) says so in place of APPROVED while the decision stands, and
  // KEEP ENDED once what it was decided against moved. Its key stays an
  // approved pose's, so the filter shows it with them.
  if (p?.approved && p.kept === "stands") return { key: "approved", word: "KEPT", tone: "ok" };
  if (p?.approved && p.kept === "fallen") return { key: older.has(p.cell) ? "older" : "approved", word: "KEEP ENDED", tone: "warn" };
  if (p?.approved && older.has(p.cell)) return { key: "older", word: "OLDER WORDS", tone: "warn" };
  if (p?.approved) return { key: "approved", word: "APPROVED", tone: "ok" };
  return { key: "open", word: "OPEN", tone: "" };
}

/** What a rail tile's title says of a pose's keep decision, from its line
 *  of api/poses; empty for a pose with none. */
export function keptTitle(p) {
  if (p?.kept === "stands") return " It is kept as approved by decision.";
  if (p?.kept === "fallen") return " A decision to keep its approved picture no longer counts: open the pose to see what moved.";
  return "";
}

/** A pose's keep decision as a head line and the rest shown when it is
 *  opened, from api/poses/CELL (`kept`, the record's table; `kept_stands`,
 *  `kept_line`, `kept_against` and `kept_fallen`, the server's words, the
 *  ones gp theme pose recipe-check prints). Null for a pose with none.
 *  Nothing is worked out here: whether it stands is the server's word. */
export function keptParts(v) {
  const d = v?.kept;
  if (!d || typeof d !== "object") return null;
  const stands = v.kept_stands === true;
  const who = `${String(d.by ?? "").toUpperCase()} ON ${d.at ?? ""}`;
  const rest = [];
  if (v.kept_line) rest.push(v.kept_line);
  if (!stands && d.why) rest.push(`why it was kept: ${d.why}`);
  if (v.kept_against) rest.push(`decided against: ${v.kept_against}`);
  if (!stands && (v.kept_fallen ?? []).length) rest.push("what moved:", ...v.kept_fallen.map((f) => `  ${f}`));
  rest.push(stands
    ? "It counts until the pose is approved with another picture, its look's pose picks another picture, or a layer its picture was made from gets other words. gp theme pose keep --remove takes it back."
    : "gp theme pose keep writes a new decision against what is there now.");
  return { stands, line: `KEPT AS APPROVED BY ${who}: THE DECISION ${stands ? "STANDS" : "NO LONGER COUNTS"}`, rest };
}

/** What is built from a pose, as api/poses/CELL says it (`built`): the
 *  server's one line and the lines under it, and how many element records
 *  wait for a rebuild. With no line and a note of what could not be read
 *  (no art.txt, no source folder), a line that says so over the server's
 *  notes, so "nothing is built" is never shown for "it was not read".
 *  Null when nothing is built from it and nothing is noted. */
export function builtParts(v) {
  const b = v?.built;
  if (!b) return null;
  if (!b.line) {
    const notes = b.notes ?? [];
    return notes.length ? { line: "BUILT FROM THIS POSE: NOT READ", rest: notes.join("\n"), waiting: 0 } : null;
  }
  return { line: b.line, rest: (b.lines ?? []).join("\n"), waiting: (b.waiting ?? []).length };
}

/** Whether a pose of `status` shows under the rail's `filter`. A pose made
 *  with older words is approved too. */
export function inFilter(status, filter) {
  if (filter === "record") return !!status.record;
  return filter === "all" || !filter || status.key === filter || (filter === "approved" && status.key === "older");
}

/**
 * The whole number of page pixels a game pixel takes in the stage, for
 * `n` pictures of a pose `w` by `h` side by side with `gap` between them
 * in a stage `wide` by `tall`: 4, the editor's scale, or the largest whole
 * step under it at which no picture passes the stage's height or its right
 * edge; never under 1 (landing 4: the third picture was cut at the
 * centre's edge).
 */
export function stageFit(w, h, n, wide, tall, gap = 12) {
  for (let k = 4; k > 1; k--) {
    const fitsTall = !(h > 0 && tall > 0) || h * k <= tall;
    const fitsWide = !(w > 0 && wide > 0) || n * w * k + (n - 1) * gap <= wide;
    if (fitsTall && fitsWide) return k;
  }
  return 1;
}

/** A pose's shared pictures in one line, and each in a line of its own
 *  for when the line is opened; null with none. */
export function sharedPictures(v) {
  const all = v?.shared_pictures ?? [];
  if (!all.length) return null;
  const lines = all.map((x) => {
    const others = x.poses.filter((c) => c !== x.owner).join(", ");
    return x.owner === v.cell
      ? `${x.picture} is this pose's (also in ${others})`
      : `${x.picture} is ${x.owner}'s (this pose's APPROVE leaves it${x.owner_approved ? "" : `; ${x.owner} isn't approved yet`})`;
  });
  const mine = all.filter((x) => x.owner === v.cell).length;
  const whose = mine === all.length ? "this pose's" : mine ? `${mine} this pose's` : "another pose's";
  return { line: `SHARED PICTURES: ${all.length}, ${whose}`, lines };
}

/** A look anchor's line in its two parts: the one line that says it, and
 *  the rest, shown when the line is opened. Null for a pose no other
 *  follows. */
export function anchorParts(v) {
  const words = anchorWords(v);
  if (!words) return null;
  const at = words.indexOf(". ") + 1;
  return { line: words.slice(0, at), rest: words.slice(at + 1) };
}

/** The tile that stands for a pose's pruned candidates in the strip:
 *  "2 PRUNED". */
export function prunedHead(n) {
  return `${n} PRUNED`;
}

/** Why a control that adds the reference `tag` takes no press while the
 *  reference is sent: there is one way to take it off. */
export function sentWhy(tag) {
  return `@${tag} is sent: REMOVE under its picture takes it off`;
}

/** The reasons SEND BACK offers at one press, beside the box for the
 *  person's own words (GitHub issue 409). Each is kept as plain words. */
export const BACK_REASONS = ["wrong pose", "wrong proportions", "background not flat", "cut fault", "not the same character"];

/** Two more for a clip, after those: what a still can't have wrong. */
export const CLIP_BACK_REASONS = ["loop jumps", "wrong size"];

/** The words in SEND BACK's box with `reason` added: after what is there,
 *  and once. */
export function withReason(words, reason) {
  const had = String(words ?? "").trim();
  if (had.split(/\s*[,;]\s*/).includes(reason)) return had;
  return had ? `${had}, ${reason}` : reason;
}

/** The word on the answer that declines a question the page asks before it
 *  does something (a reference's sentence, an anchor's GENERATE, making an
 *  approved pose again, halting the loop): nothing is sent and nothing
 *  changes. One word for that one thing. */
export const LEAVE = "NO, LEAVE IT";

/** The word on what drops words typed and not saved. */
export const DROP = "DROP MY CHANGES";

/**
 * The label of a button that spends money: what it does, how many paid
 * calls it makes (one for each model ticked), and PAID, in one form:
 * "GENERATE · 2 CALLS · PAID". With `calls` null it only leads to such a
 * button and makes no call itself: "MAKE IT AGAIN · PAID".
 */
export function paidLabel(what, calls = null) {
  const n = calls == null ? "" : ` · ${Number(calls) || 0} ${Number(calls) === 1 ? "CALL" : "CALLS"}`;
  return `${what}${n} · PAID`;
}

/** A paid label in its two parts, what it does and the tab's word, or null
 *  for a label that doesn't end in PAID after a dot. */
export function paidParts(label) {
  const m = /^(.*\S) · PAID$/s.exec(String(label ?? ""));
  return m ? [m[1], "PAID"] : null;
}

/** Writes `label` on the button `b`: a paid label as what it does and the
 *  filled tab (ui.css, .btn.paid), its text still the label whole; any
 *  other as its text. */
export function labelInto(b, label) {
  const parts = paidParts(label);
  if (!parts) { b.textContent = label; return b; }
  const span = (cls, text) => { const s = document.createElement("span"); s.className = cls; s.textContent = text; return s; };
  b.replaceChildren(span("what", parts[0]), span("sep", " · "), span("paid-tab", parts[1]));
  return b;
}

/**
 * How the reference `tag` of the pose `v` (api/poses/CELL's reply) is taken
 * off: the body to POST to api/poses/CELL/refs, the button's words, and
 * the tags that go with it (whose sentences the prompt may still hold).
 * Null for one that can't be (@orig, which every call sends).
 */
export function removal(tag, v) {
  if (tag === "outline") return { body: { outline: false }, label: "REMOVE", tags: ["outline"] };
  if (tag === "look") return { body: { look: null }, label: "REMOVE", tags: ["look"] };
  if (tag === "face") return { body: { face: null }, label: "REMOVE", tags: ["face"] };
  if (tag === "own") return { body: { own: false }, label: "REMOVE", tags: ["own"] };
  if (tag.startsWith("pose_") && (v.pose_refs ?? []).includes(tag.slice(5))) {
    return { body: { remove_pose: tag.slice(5) }, label: "REMOVE", tags: [tag] };
  }
  if ((v.extra ?? []).some((e) => String(e).split("=")[0] === tag)) {
    return { body: { remove_extra: tag }, label: "REMOVE", tags: [tag] };
  }
  // The run's own pictures go or stay together.
  const run = v.run_tags ?? [];
  if (v.run_refs_on && run.includes(tag)) {
    return { body: { run_refs: false }, label: run.length > 1 ? `REMOVE THE RUN'S ${run.length} PICTURES` : "REMOVE", tags: run };
  }
  return null;
}

/** What the reference `tag` is, in a few words, for its caption. */
export function what(tag, v) {
  if (tag === "orig") return "the original frame, always sent";
  if (tag === "outline") return "its silhouette";
  if (tag === "look") return `${v.look ?? "another pose"}'s picked result`;
  if (tag === "face") return `${v.face ?? "a face"}, from the run's refs`;
  if (tag === "own") return "this pose's own picked picture";
  if (tag.startsWith("pose_")) return `${tag.slice(5)}'s original`;
  const extra = (v.extra ?? []).find((e) => String(e).split("=")[0] === tag);
  if (extra) return `${String(extra).split("=")[1]}, from the run's refs`;
  return "one of the run's own pictures";
}

/** The pose's references, each with what it is and how it is taken off. */
export function references(v) {
  return (v.refs ?? []).map((tag) => ({ tag, what: what(tag, v), remove: removal(tag, v) }));
}

/** The poses that take their look from the pose `v` (its reply's
 *  `anchor_of`): with any, it is a look anchor (GitHub issue 106). */
export function followers(v) {
  return (v?.anchor_of ?? []).map(String);
}

/** The line a look anchor shows, or "" for a pose no other follows. */
export function anchorWords(v) {
  const f = followers(v);
  if (!f.length) return "";
  const style = v.own_on
    ? "It sends no @look itself: its own picked picture goes as @own and holds its style."
    : "It sends no @look itself, so only its words steer its style.";
  return `LOOK ANCHOR: ${f.length} ${f.length === 1 ? "pose takes its" : "poses take their"} look from this (${f.join(", ")}). ${style} It is made again only here, on its own, and never in a run of several poses.`;
}

/**
 * The control that sends a pose's own picked picture as @own (GitHub issue
 * 110): shown for a look anchor, which can't name itself as @look, and for
 * any pose that already sends it. `body` is what a change of it POSTs to
 * api/poses/CELL/refs; `why` says why it can't be turned on. Null for a
 * pose that has no use for it.
 */
export function ownControl(v) {
  if (!v?.own_on && !followers(v).length) return null;
  const why = v.approved ? "UNLOCK the pose to change its references"
    : v.own_on ? sentWhy("own")
    : !v.own_can ? "no approved or picked picture of its own yet: approve one first" : "";
  return {
    on: !!v.own_on,
    disabled: !!why,
    why,
    label: "@own (its own picked picture, to hold its style when it is made again)",
    body: (on) => ({ own: !!on }),
    tags: ["own"],
  };
}

/** The line under an approved pose that opens its recipe (GitHub issue
 *  114): "made with MODEL, N references", and the recipe's text. Null for
 *  an open pose and for one approved before the recipe was kept. */
export function recipeOf(v) {
  if (!v?.approved || !v.approved_recipe_line) return null;
  return { line: v.approved_recipe_line, text: String(v.approved_recipe_text ?? "") };
}

/**
 * What the person is asked before a GENERATE of a look anchor is sent: the
 * question, naming the poses that follow it, and the two answers. Null for
 * a pose no other follows, whose GENERATE is sent as ever. A yes sends the
 * call with `anchor: true`, which the server asks for. `calls` is how many
 * paid calls the yes makes (the models ticked), said on its label.
 */
export function anchorAsk(v, calls = 1) {
  const f = followers(v);
  if (!f.length) return null;
  return {
    question: `${v.cell} is the look anchor of ${f.length} ${f.length === 1 ? "pose" : "poses"}: ${f.join(", ")}. A new picture here can come out in another style, and once approved ${f.length === 1 ? "that pose's" : "each of those poses'"} next call copies it as @look. `,
    yes: paidLabel("MAKE THE ANCHOR AGAIN", calls),
    no: LEAVE,
    body: { anchor: true },
  };
}

/** Why APPROVE can't be pressed, said beside it; "" when it can. */
export function approveWhy(v, picked = null) {
  if (v?.approved) return "already approved: UNLOCK first";
  const all = v?.candidates ?? [];
  if (!all.length) return "no candidate yet";
  if (!withPicture(v).length) return "every candidate's picture was pruned: GENERATE a new one";
  if (picked && all.find((c) => c.sha256 === picked)?.pruned) return "that candidate's picture was pruned: pick another";
  return "";
}

/** The pose's candidates that still have a picture. One `gp theme pose
 *  prune` took keeps its line (its round, its words) and has none, so it
 *  is neither drawn, picked nor approved. */
export function withPicture(v) {
  return (v?.candidates ?? []).filter((c) => !c.pruned);
}

/** The line under a candidate: its model, round, credits and outline
 *  score, and for a pruned one that its picture is gone. */
export function candidateWords(c) {
  // A candidate made by hand, with no call (GitHub issue 142).
  const hand = { nudge: "NUDGED", uploaded: "UPLOADED", edited: "EDITED" }[c.origin];
  if (hand) return `${hand}${c.file ? ` (${c.file})` : ""} · round ${c.round} · no call${c.from ? ` · from ${c.from.slice(0, 8)}` : ""}`;
  const made = `${c.model} · round ${c.round} · ${c.credits} cr · outline ${c.outline == null ? "-" : `${Math.round(c.outline * 100)}%`}`;
  return c.pruned ? `${made} · PICTURE PRUNED: its words are kept` : made;
}

/** A pose's figure box ([x, y, w, h] in its original's own pixels) as the
 *  original's preview draws it: the box in the preview's pixels, for a
 *  picture `natural` pixels wide shown `shown` pixels wide at `at` in its
 *  frame. null with no box or no picture yet. */
export function boxOnPreview(box, natural, shown, at = [0, 0]) {
  if (!Array.isArray(box) || box.length !== 4 || !(natural > 0) || !(shown > 0)) return null;
  const k = shown / natural;
  return { left: at[0] + box[0] * k, top: at[1] + box[1] * k, width: box[2] * k, height: box[3] * k };
}

/** The four numbers typed for a figure box, as the box to send; null when
 *  one is missing, not a whole number, or the box has no width or height. */
export function typedBox(values) {
  const n = values.map((t) => (/^\d+$/.test(String(t).trim()) ? Number(t) : NaN));
  if (n.length !== 4 || n.some(Number.isNaN) || n[2] < 1 || n[3] < 1) return null;
  return n;
}

/** The references a prompt names, each @tag once, in order. */
export function tagsNamed(prompt) {
  const out = [];
  for (const m of String(prompt ?? "").matchAll(/(^|[^A-Za-z0-9_])@([A-Za-z][A-Za-z0-9_]*)/g)) {
    if (!out.includes(m[2])) out.push(m[2]);
  }
  return out;
}

/** The references `prompt` names that aren't among those sent (`refs`). */
export function dangling(prompt, refs) {
  return tagsNamed(prompt).filter((t) => !(refs ?? []).includes(t));
}

/** The words that say so, or "" when every reference named is sent. */
export function danglingWords(prompt, refs) {
  const d = dangling(prompt, refs);
  if (!d.length) return "";
  const names = d.map((t) => `@${t}`).join(", ");
  return `THE PROMPT NAMES ${names}, WHICH ${d.length === 1 ? "IS" : "ARE"} NOT SENT: take ${d.length === 1 ? "its sentence" : "their sentences"} out of the prompt, or send ${d.length === 1 ? "it" : "them"}. GENERATE still works.`;
}

/**
 * `text` without each of `sentences` (the server's removed_sentences), for
 * a prompt box the person has edited since it was loaded: their edit stays
 * and only those sentences go.
 */
export function cutSentences(text, sentences) {
  let out = String(text ?? "");
  for (const s of sentences ?? []) {
    const i = out.indexOf(s);
    if (i < 0) continue;
    let end = i + s.length;
    while (out[end] === " " || out[end] === "\t") end++;
    if ((i === 0 || out[i - 1] === "\n") && out[end] === "\n") end++;
    out = out.slice(0, i) + out.slice(end);
  }
  return out.trim();
}

/**
 * The classes of a button of the pose editor (ui.css): `btn`, its kind and
 * its size. A label that holds PAID is of the paid kind whatever was asked
 * for, and no other label is, so what spends money looks it and nothing
 * else does (its label is written with labelInto, which gives it the tab). `kind` is "", primary, danger, quiet or link; `size` is "", s
 * or l.
 */
export function buttonClass(label, kind = "", size = "") {
  const paid = /\bPAID\b/.test(String(label ?? ""));
  return ["btn", paid ? "paid" : kind === "paid" ? "" : kind, size].filter(Boolean).join(" ");
}
