// The tabs follow the open copy (issue #5, the owner's decision of how the
// three journeys share the page's four tabs). A port opens the game's page
// at /mechanic/GAME/ with CLIPS, REFINE, PLAY and THEMES as before. A copy
// with nothing to port (no original to match clip by clip) opens here, at
// /start/?copy=KIND/NAME&tab=TAB, with CLIPS and REFINE hidden:
//
// | Copy | Tabs | First tab |
// |---|---|---|
// | A theme | PLAY (the game in that look), THEMES (the theme's journey, BESIDE THE ORIGINAL among its steps) | THEMES |
// | A new game, from nothing or a template | PLAY (the game built to play), STEPS (its journey) | STEPS |
//
// The journey itself is journey.js's; this file only chooses what shows and
// draws PLAY. Nothing here publishes or deletes.

import { mountJourney, when } from "./journey.js";
import { tuneStep, playsNow, workingLines, playSrc, placeSays } from "./tune.js";

/** Each copy's tabs, in the order the bar shows them. */
export const TABS = { theme: ["play", "themes"], new: ["play", "steps"] };
/** The tab a copy opens at: CARRY ON, the first screen and the root lead there. */
export const FIRST_TAB = { theme: "themes", new: "steps" };
const ALL = ["clips", "work", "play", "themes", "steps"];

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};

/**
 * Mounts copy KIND/NAME's tabs: the bar (#tabs), its journey in #journey
 * and PLAY in #pane-play, at `tab` (else the copy's first tab). `nav` is
 * start.js's {open(key), home(), api(path, body)}. Returns a function that
 * stops it.
 */
export function mountCopy(kind, name, tab, nav) {
  const mine = TABS[kind] ?? [];
  const bar = $("tabs");
  const buttons = Object.fromEntries(ALL.map((t) => [t, $(`tab-${t}`)]));
  const stopJourney = mountJourney($("journey"), kind, name, nav);
  const play = playPane($("pane-play"), kind, name, nav);
  let at = null;
  const handlers = [];

  function show(t) {
    if (!mine.includes(t)) t = FIRST_TAB[kind];
    at = t;
    bar.hidden = false;
    for (const [k, b] of Object.entries(buttons)) {
      b.hidden = !mine.includes(k);
      b.classList.toggle("on", k === t);
      b.setAttribute("aria-pressed", String(k === t));
    }
    $("journey").hidden = t === "play";
    if (t === "play") play.start(); else play.stop();
    // Written by hand: URLSearchParams would spell the copy's / as %2F.
    history.replaceState(history.state, "", `/start/?copy=${kind}/${name}&tab=${t}`);
  }
  for (const k of mine) {
    const f = () => show(k);
    buttons[k].addEventListener("click", f);
    handlers.push([buttons[k], f]);
  }
  show(tab);
  return () => {
    stopJourney();
    play.stop();
    for (const [b, f] of handlers) b.removeEventListener("click", f);
    bar.hidden = true;
    $("pane-play").hidden = true;
    return at;
  };
}

/** PLAY for a copy: a theme's game in that look (`gp theme look play`, the
 * copy's SEE IT IN THE GAME), or a new game built to play (BUILD IT TO
 * PLAY). The game plays in a frame here; leaving PLAY stops it. */
function playPane(box, kind, name, nav) {
  if (kind === "new") return tunePane(box, name, nav);
  const base = `/api/journeys/${encodeURIComponent(kind)}/${encodeURIComponent(name)}`;
  const which = kind === "theme" ? "look-play" : "build";
  let v = null;
  let timer = null;
  let on = false;
  let drawn = "";
  let err = "";

  async function load() {
    try {
      // Through start.js's wait for a server moving onto a new gp: the
      // game stays in its frame meanwhile.
      v = await nav.api(base);
    } catch (e) {
      v = null;
      err = `This copy can't be read: ${e.message ?? e}`;
    }
    const key = JSON.stringify([v?.jobs?.[which] ?? null, v?.files?.play ?? null, v?.answer?.facts?.built_current ?? null, gameLink(), err]);
    if (key !== drawn) {
      drawn = key;
      draw();
    }
  }

  function again() {
    clearTimeout(timer);
    if (!on) return;
    const running = v?.jobs?.[which]?.state === "running";
    timer = setTimeout(async () => { if (!document.hidden) await load(); again(); }, running ? 1500 : 6000);
  }

  /** The link that plays the copy, or null while there's none. A theme's
   * game is served by a process of its own for an hour: gp serve says
   * whether its link still answers (`serving`). */
  function gameLink() {
    if (!v) return null;
    if (kind === "new") return v.files?.play ?? null;
    const j = v.jobs?.["look-play"];
    if (j?.state !== "done" || !j.serving) return null;
    return (j.json?.links ?? [])[0] ?? null;
  }

  async function press() {
    err = "";
    try { await nav.api(`${base}/do/${which}`, {}); } catch (e) { err = e.message ?? String(e); }
    drawn = "";
    await load();
    again();
  }

  function button(label, about) {
    const job = v.jobs?.[which] ?? { state: "never" };
    const wrap = el("div", "jr-act");
    wrap.dataset.act = which;
    const b = el("button", "btn primary jr-btn go", job.state === "running" ? `${label}: RUNNING` : label);
    b.type = "button";
    b.title = about;
    b.disabled = job.state === "running";
    b.addEventListener("click", () => void press());
    const said = el("span", "muted", about);
    if (job.state === "running") said.textContent = `Started ${when(job.started_ms)}. ${about}`;
    else if (job.state === "failed") { said.className = "jr-err"; said.textContent = `It didn't work, ${when(job.ended_ms)}. Your agent can look at why. The tools said: ${String(job.error ?? "no reason given").split("\n")[0]}`; }
    wrap.append(b, " ", said);
    return wrap;
  }

  /** The game in a frame, and the same in a tab of its own. `src` is the
   * frame's: a theme's game comes through gp serve (/look/), since the
   * public page's headers let only its own origin hold it in a frame. */
  function frame(src, label, own = src) {
    const f = el("iframe", "cp-game");
    f.id = "cp-game";
    f.src = src;
    f.title = label;
    f.allow = "autoplay; gamepad; fullscreen";
    const open = el("a", "btn jr-btn jr-link", "OPEN IT IN A TAB OF ITS OWN");
    open.href = own;
    open.target = "_blank";
    open.rel = "noopener";
    return [f, open];
  }

  function draw() {
    box.textContent = "";
    if (!v) {
      box.append(el("p", "jr-err", err || "Loading."));
      return;
    }
    const f = v.answer?.facts ?? {};
    const title = f.title ?? name;
    const link = gameLink();
    if (kind === "theme") {
      const game = f.from?.title ?? null;
      box.append(el("h2", "", game ? `${game} in your theme ${title}` : `Your theme ${title}`));
      if (!game) {
        box.append(el("p", "muted", "This theme doesn't say which game it is for yet. Tell your agent which game, and it plays here."));
        return;
      }
      if (link) {
        const said = link.startsWith("/mechanic/")
          ? `${game}'s screen with your theme picked: the model alone in it, played from its own start. Pick another view at its top to see it beside the original. A change to your theme shows by itself.`
          : f.from?.kind === "new" ? "Your game, drawn in your theme. It plays from its own files, on this computer only." : `Load your own copy of ${game} in it to play. It plays on this computer only, for an hour from when it was opened. Leaving PLAY stops it.`;
        box.append(el("p", "muted", said));
        // The screen is gp serve's own page: framed as it is. A game a
        // server of its own plays comes through /look/.
        if (link.startsWith("/mechanic/")) box.append(...frame(link, `${game} in your theme ${title}`));
        else {
          const u = new URL(link);
          box.append(...frame(`${base}/look${u.pathname}${u.search}`, `${game} in your theme ${title}`, link));
        }
      } else {
        const stopped = v.jobs?.["look-play"]?.state === "done";
        box.append(el("p", "", stopped
          ? `The game you opened before has stopped: it plays for an hour from when it is opened. Open it again to play ${game} in your theme.`
          : `Play ${game} drawn in your theme, on this computer only.`));
        box.append(button("SEE IT IN THE GAME", "Opens the game with your theme here, on this computer only."));
      }
    } else {
      box.append(el("h2", "", `Play ${title}`));
      if (link) {
        if (f.built_ms && f.built_current === false) {
          box.append(el("p", "jr-err", "You changed it since the last build: build it again to play the change."));
          box.append(button("BUILD IT TO PLAY", "Builds your game to play in this browser."));
        }
        box.append(el("p", "muted", "Your game, built to play in this browser from its own files. Leaving PLAY stops it."));
        box.append(...frame(link, `${title}, your new game`));
      } else {
        box.append(el("p", "", "Your game isn't built to play yet. BUILD IT TO PLAY builds it in this browser; it takes a few minutes the first time."));
        box.append(button("BUILD IT TO PLAY", "Builds your game to play in this browser. A few minutes the first time."));
      }
    }
    if (err) box.append(el("p", "jr-err", err));
  }

  return {
    start() {
      if (on) return;
      on = true;
      box.hidden = false;
      drawn = "";
      void load().then(again);
    },
    stop() {
      on = false;
      clearTimeout(timer);
      box.hidden = true;
      // The game stops: no sound from a tab that isn't showing.
      box.textContent = "";
      drawn = "";
    },
  };
}

/** Whether a new build is played at once, kept in this browser. */
const AT_ONCE = "gp-play-new-builds-at-once";

/**
 * PLAY for a new game (GitHub issue 332): the game in a frame, built again
 * by itself when its files change, with the new build played on a click or
 * at once, from where the person was: the same place when the build takes
 * it, else the level being played, from its start. Beside it, what of the game isn't
 * kept yet, with KEEP (one commit) and DROP (the files put back). The
 * frame stays through every redraw: only a new build loads it again.
 */
function tunePane(box, name, nav) {
  const base = `/api/journeys/new/${encodeURIComponent(name)}`;
  let v = null;
  let timer = null;
  let on = false;
  let err = "";
  let drawn = "";
  const at = { shown: 0, tried: 0 };
  let frame = null;
  let head = null;
  let stage = null;
  let levels = null;
  let place = null;
  const atOnce = () => { try { return localStorage.getItem(AT_ONCE) === "1"; } catch { return false; } };

  async function load() {
    try {
      v = await nav.api(base);
      err = "";
    } catch (e) {
      err = `This game can't be read: ${e.message ?? e}`;
    }
    if (v) {
      const step = tuneStep(v.files, v.jobs?.build, at);
      if (step === "build") {
        at.tried = v.files.changed_ms;
        await run("build");
        return;
      }
      if (playsNow(step, atOnce(), gameNow())) swap();
      if (!frame && v.files?.play) swap();
    }
    draw();
  }

  function again() {
    clearTimeout(timer);
    if (!on) return;
    // A second and a half: a change is built within two of being made.
    timer = setTimeout(async () => { if (!document.hidden) await load(); again(); }, 1500);
  }

  async function run(which) {
    try { await nav.api(`${base}/do/${which}`, {}); } catch (e) { err = e.message ?? String(e); }
    drawn = "";
    try { v = await nav.api(base); } catch { /* the next poll says */ }
    draw();
  }

  /** The game in the frame (preview.js `__gp`), or null while it loads. */
  function gameNow() {
    try { return frame?.contentWindow?.__gp ?? null; } catch { return null; }
  }

  /** The level the frame plays, by name, or null: so a new build starts
   * where the person was. */
  function levelNow() {
    try {
      const st = frame?.contentWindow?.__gp?.state?.();
      const l = st?.level;
      if (typeof l === "string") return l || null;
      if (Number.isInteger(l) && levels) return levels[l] ?? null;
    } catch { /* a frame still loading */ }
    return null;
  }

  /** Where the game in the frame is (preview.js `placeNow`), or what was
   * last known when it can't say: a build that broke doesn't lose it. */
  function placeNow() {
    try {
      place = frame?.contentWindow?.__gp?.placeNow?.() ?? place;
    } catch { /* a frame still loading, or a game that stopped */ }
    return place;
  }

  /** What the frame says of the place it was handed. */
  function placeKept() {
    try { return placeSays(frame?.contentWindow?.__gp?.place); } catch { return ""; }
  }

  /** Loads the newest build into the frame, where the person is, or with
   * `again` at the start of the level being played. */
  function swap(again = false) {
    const link = v?.files?.play;
    if (!link) return;
    at.shown = v.files.play_built_ms ?? 0;
    const shown = at.shown;
    if (!frame) {
      frame = el("iframe", "cp-game");
      frame.id = "cp-game";
      frame.title = `${v.answer?.facts?.title ?? name}, your new game`;
      frame.allow = "autoplay; gamepad; fullscreen";
      stage.append(frame);
    }
    // The game's own look, when the build has one: asked of each build,
    // since a look is a file of the game like any other.
    const f = frame;
    fetch(link.replace(/index\.html.*$/, "themes/index.json"), { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : null))
      .catch(() => null)
      .then((looks) => {
        if (at.shown !== shown || frame !== f) return;
        // Asked now, not before the wait: the game played on meanwhile.
        const was = placeNow();
        window.__gpPlace = again ? null : was;
        // A load of the same build again has the same address but for this.
        f.src = playSrc(link, shown, was?.level || levelNow(), looks, !again && !!was?.record)
          + (again ? `&again=${Date.now()}` : "");
      });
    // The levels' names, for the next swap: the state gives a level's place.
    fetch(link.replace(/index\.html.*$/, "preview.json"), { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : null))
      .then((c) => { levels = c?.levels ?? null; })
      .catch(() => {});
    drawn = "";
  }

  function act(label, about, which, cls = "btn jr-btn") {
    const job = v.jobs?.[which] ?? { state: "never" };
    const b = el("button", cls, job.state === "running" ? `${label}: RUNNING` : label);
    b.type = "button";
    b.title = about;
    b.dataset.act = which;
    b.disabled = job.state === "running";
    b.addEventListener("click", () => void run(which));
    return b;
  }

  function draw() {
    if (!head) return;
    const f = v?.answer?.facts ?? {};
    const files = v?.files ?? {};
    const jobs = v?.jobs ?? {};
    const key = JSON.stringify([err, files.play ?? null, files.play_built_ms ?? 0, at.shown, files.working ?? null,
      ["build", "keep", "drop"].map((w) => [jobs[w]?.state, jobs[w]?.ended_ms, jobs[w]?.error]), atOnce(), placeKept()]);
    if (key === drawn) return;
    drawn = key;
    head.textContent = "";
    if (!v) {
      head.append(el("p", "jr-err", err || "Loading."));
      return;
    }
    head.append(el("h2", "", `Play ${f.title ?? name}`));
    const build = jobs.build ?? { state: "never" };
    if (!files.play) {
      head.append(el("p", "", "Your game isn't built to play yet. BUILD IT TO PLAY builds it in this browser; it takes a few minutes the first time."));
      head.append(act("BUILD IT TO PLAY", "Builds your game to play in this browser. A few minutes the first time.", "build", "btn primary jr-btn go"));
    }
    const said = el("p", "muted cp-build");
    said.id = "cp-build";
    const before = files.play ? (at.shown ? " The game here is the build before it." : "") : "";
    if (build.state === "running") said.textContent = files.play ? `Building your change, started ${when(build.started_ms)}.${before}` : `Building your game, started ${when(build.started_ms)}.`;
    else if (build.state === "failed") {
      said.className = "jr-err cp-build";
      said.textContent = `${files.play ? `The change didn't build, ${when(build.ended_ms)}, so the game here is the build before it.` : `It didn't build, ${when(build.ended_ms)}.`} The tools said: ${String(build.error ?? "no reason given").split("\n").slice(0, 3).join(" ")}`;
    } else if (files.play && (files.play_built_ms ?? 0) > at.shown && at.shown) {
      said.className = "cp-build";
      said.textContent = "A new build is ready. ";
      const b = el("button", "btn primary jr-btn go", "PLAY THE NEW BUILD");
      b.type = "button";
      b.id = "cp-swap";
      b.title = "Loads the new build here, where you are in the game.";
      b.addEventListener("click", () => { swap(); draw(); });
      said.append(b);
    } else if (files.play) said.textContent = `The game here is the newest build, made ${when(files.play_built_ms)}. A change to its files is built by itself while this tab is open.`;
    if (said.textContent) head.append(said);
    if (files.play && placeKept()) {
      const where = el("p", "muted cp-place", `${placeKept()} `);
      where.id = "cp-place";
      const b = el("button", "btn jr-btn", "START THIS LEVEL AGAIN");
      b.type = "button";
      b.id = "cp-again";
      b.title = "Starts the level you are in from its beginning, in this build.";
      b.addEventListener("click", () => { swap(true); draw(); });
      where.append(b);
      head.append(where);
    }
    if (files.play) {
      const lab = el("label", "muted cp-once");
      const box2 = el("input");
      box2.type = "checkbox";
      box2.id = "cp-at-once";
      box2.checked = atOnce();
      box2.addEventListener("change", () => {
        try { localStorage.setItem(AT_ONCE, box2.checked ? "1" : "0"); } catch { /* a browser with no storage plays on a click */ }
        drawn = "";
        void load();
      });
      lab.append(box2, " Play each new build at once, from where you are");
      head.append(lab);
    }
    // The working copy: what isn't kept yet.
    const w = files.working;
    const work = el("div", "cp-working");
    work.id = "cp-working";
    if (w?.error) work.append(el("p", "jr-err", `What differs can't be read: ${w.error}`));
    else if (w?.differs) {
      work.append(el("p", "", `This is a working copy: ${w.files.length === 1 ? "1 file differs" : `${w.files.length} files differ`} from the game as it was last kept, and nothing of ${w.files.length === 1 ? "it" : "them"} is committed.`));
      const pre = el("pre", "cp-differs", workingLines(w.files).join("\n"));
      work.append(pre);
      const row = el("div", "jr-act");
      row.append(
        act("KEEP", "Keeps every change as one commit. Nothing is pushed.", "keep", "btn primary jr-btn"), " ",
        act("DROP", "Puts the game's files back as they were last kept. What is dropped is saved as a commit of its own.", "drop"),
      );
      work.append(row);
    } else if (w) work.append(el("p", "muted", "The game is as it was last kept: nothing differs."));
    for (const which of ["keep", "drop"]) {
      const j = jobs[which];
      if (j?.state === "failed") work.append(el("p", "jr-err", `${which === "keep" ? "KEEP" : "DROP"} didn't work, ${when(j.ended_ms)}: ${String(j.error ?? "no reason given").split("\n")[0]}`));
    }
    const kept = jobs.keep;
    const dropped = jobs.drop;
    const last = (dropped?.ended_ms ?? 0) > (kept?.ended_ms ?? 0) ? "drop" : "keep";
    if (last === "drop" && dropped?.state === "done" && dropped.json?.dropped && !w?.differs) {
      work.append(el("p", "muted", `Dropped ${when(dropped.ended_ms)}: the game is back as it was last kept. What was dropped is saved as ${dropped.json.saved_as}, so your agent can have it back.`));
    } else if (kept?.state === "done" && kept.json?.kept && !w?.differs) {
      const differ = kept.json.baselines?.differ ?? [];
      work.append(el("p", "muted", `Kept ${when(kept.ended_ms)} as the commit ${kept.json.commit}. ${differ.length ? `${differ.length === 1 ? "1 baseline no longer replays and has" : `${differ.length} baselines no longer replay and have`} to be recorded again: tell your agent.` : kept.json.baselines?.error ? "Its baselines couldn't be replayed: tell your agent." : "No baseline has to be recorded again."}`));
    }
    head.append(work);
    if (err) head.append(el("p", "jr-err", err));
  }

  return {
    start() {
      if (on) return;
      on = true;
      box.hidden = false;
      box.textContent = "";
      head = el("div", "cp-tune");
      stage = el("div", "cp-stage");
      box.append(head, stage);
      frame = null;
      drawn = "";
      place = null;
      at.shown = 0;
      void load().then(again);
    },
    stop() {
      on = false;
      clearTimeout(timer);
      box.hidden = true;
      // The game stops: no sound from a tab that isn't showing.
      box.textContent = "";
      head = stage = frame = null;
      window.__gpPlace = null;
      drawn = "";
    },
  };
}
