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
export function poseAddress(theme, pose = null, prompts = false) {
  const q = new URLSearchParams({ page: "poses" });
  if (theme) q.set("look", theme);
  if (prompts) q.set("prompts", "1");
  else if (pose) q.set("pose", pose);
  return `?${q}`;
}

/** What an address's query asks of the pose workspace: {page (it is the
 *  workspace's), look, pose, prompts}. */
export function poseRoute(search) {
  const q = new URLSearchParams(search);
  const prompts = q.get("prompts") === "1";
  return { page: q.get("page") === "poses", look: q.get("look") ?? "", pose: prompts ? null : q.get("pose") || null, prompts };
}

/** The rail's filter: each choice by its key and its words. */
export const POSE_FILTERS = [["all", "ALL POSES"], ["open", "OPEN"], ["approved", "APPROVED"], ["older", "OLDER WORDS"], ["making", "MAKING"]];

/** A pose's status on the rail, from its line of api/poses (`p`) and the
 *  cells of approved poses made with older words than their layers hold
 *  (`older`): {key, word, tone}, the tone a tag's of ui.css. Being made
 *  wins, since that is what changes next. */
export function poseStatus(p, older = new Set()) {
  if (p?.making) return { key: "making", word: "MAKING", tone: "work" };
  if (p?.approved && older.has(p.cell)) return { key: "older", word: "OLDER WORDS", tone: "warn" };
  if (p?.approved) return { key: "approved", word: "APPROVED", tone: "ok" };
  return { key: "open", word: "OPEN", tone: "" };
}

/** Whether a pose of `status` shows under the rail's `filter`. A pose made
 *  with older words is approved too. */
export function inFilter(status, filter) {
  return filter === "all" || !filter || status.key === filter || (filter === "approved" && status.key === "older");
}

/** How many times larger than the game a pose `h` pixels tall is drawn in
 *  a stage `stage` pixels tall: 4, the editor's own scale, or less where 4
 *  would not fit. */
export function stageScale(h, stage) {
  return h > 0 && stage > 0 ? Math.min(4, stage / h) : 4;
}

/** Why a control that adds the reference `tag` takes no press while the
 *  reference is sent: there is one way to take it off. */
export function sentWhy(tag) {
  return `@${tag} is sent: REMOVE under its picture takes it off`;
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
