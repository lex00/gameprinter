// The page's address, read and written (docs/web.md, "One page, any game"):
// which game, which theme or look, and the settings a link starts with.
// Everything read from an address is untrusted: each value is checked
// against a strict shape here before any request names it, and against the
// game's own lists (the source's catalog and by-game list, the game's
// profiles.toml) by page.js once those are read. Nothing here builds HTML.
// Also the game's page facts read from its package (play/page.json, or the
// lift's files for a package from before page.json).
//
// No imports and no browser objects, so the tests run it under Node
// (share.test.mjs).

// A package name, namespace/name: lower-case letters, digits, `-` and `.`,
// each part starting with a letter or a digit (gp-package's split_name, and
// no `..`).
const NAME = /^[a-z0-9][a-z0-9.-]{0,63}\/[a-z0-9][a-z0-9.-]{0,63}$/;
const VERSION = /^\d{1,6}\.\d{1,6}\.\d{1,6}$/;
// A mode, a switch or a look's id.
const WORD = /^[A-Za-z0-9_-]{1,64}$/;
// A value of a range and its number: `lives:5`, `pull:0.25` (`set`).
const VALUE = /^([A-Za-z0-9_-]{1,64}):(-?\d{1,9}(?:\.\d{1,16})?)$/;
// The keys a link may have; any other is left out. `r` is a registry by its
// address and `rk` that registry's root key (docs/host-your-own.md).
export const LINK_KEYS = ["g", "c", "look", "mode", "on", "set", "r", "rk"];
const MAX_SWITCHES = 64;
// An ssh-ed25519 public key's base64 body: the 51 bytes of its wire form are
// always 68 characters, the first 25 of them the same for every key.
const ROOT_KEY = /^AAAAC3NzaC1lZDI1NTE5AAAAI[A-Za-z0-9+/]{43}$/;

/** A registry's address from a link's `r`: an https address with no
 * user, password, query or fragment, at most 400 characters, as its href
 * with no trailing slash; null for anything else. Only https: a page on
 * https can't read plain http anyway, and nothing on the page asks for
 * any other scheme. */
export function registryAddress(v) {
  if (typeof v !== "string" || v.length === 0 || v.length > 400) return null;
  let u;
  try {
    u = new URL(v);
  } catch {
    return null;
  }
  if (u.protocol !== "https:" || !u.hostname || u.username || u.password || u.search || u.hash || v.includes("\\")) return null;
  return u.href.replace(/\/+$/, "");
}

/** A root key from a link's `rk`: the base64 body of an ssh-ed25519
 * public key, as the `ssh-ed25519 BODY` line a source's root holds; null
 * for anything else. A `+` in the body reaches the page as a space when
 * the link didn't escape it (%2B), so a space is read as `+`. */
export function rootKey(v) {
  if (typeof v !== "string") return null;
  const body = v.replace(/ /g, "+");
  return ROOT_KEY.test(body) ? `ssh-ed25519 ${body}` : null;
}

/** The registry the page also takes themes from, besides its own source
 * (page.json's `source`), which games always come from: the link's
 * (`link.registry`, from `r` and `rk`), else the page's own second one
 * (page.json's `themes`, set when it was built), else none. One with the
 * same address as the page's own source is none: that source already
 * offers its themes. It is read with its root key when there is one (the
 * link's `rk`, or page.json's), else with none: every file is still
 * checked against its hash, and signatures only against a key the page
 * or the link holds. `byLink` says the link named it. Returns { name,
 * url, root, byLink } or null. A link's registry is read only on a page
 * built to take one (page.json's `link_registry`, `linkAllowed`); a page
 * without it plays themes only from its own registries. */
export function themesSource(own, link, built = null, linkAllowed = false) {
  const ownUrl = String(own?.url ?? "").replace(/\/+$/, "");
  const r = linkAllowed ? link?.registry : null;
  if (r) return r.url === ownUrl ? null : { name: r.url, url: r.url, root: r.root ?? null, byLink: true };
  const b = built && typeof built.url === "string" ? registryAddress(built.url) : null;
  if (!b || b === ownUrl) return null;
  return { name: typeof built.name === "string" ? built.name : b, url: b, root: typeof built.root === "string" ? built.root : null, byLink: false };
}

/** NAME or NAME@VERSION, checked, as { name, version }; null if it isn't one. */
export function packageRef(v) {
  if (typeof v !== "string" || v.length > 140) return null;
  const at = v.indexOf("@");
  const name = at < 0 ? v : v.slice(0, at);
  const version = at < 0 ? null : v.slice(at + 1);
  if (!NAME.test(name) || name.includes("..")) return null;
  if (version !== null && !VERSION.test(version)) return null;
  return { name, version };
}

/** A link's choices from `search` (location.search), each checked for its
 * shape only: { game, content, look, mode, on, set, ignored }. `set` is the
 * values asked for, [name, number] each. `ignored` names
 * the keys left out (unknown, given twice, or not of their shape), never
 * their values. */
export function readLink(search) {
  const q = new URLSearchParams(search);
  const out = { game: null, content: null, look: null, mode: null, on: null, set: null, registry: null, ignored: [] };
  let root = null;
  const seen = new Set();
  for (const key of q.keys()) {
    if (seen.has(key)) continue;
    seen.add(key);
    if (!LINK_KEYS.includes(key) || q.getAll(key).length > 1) {
      out.ignored.push(LINK_KEYS.includes(key) ? key : "an unknown key");
      continue;
    }
    const v = q.get(key);
    if (key === "g" || key === "c") {
      const ref = packageRef(v);
      if (ref) out[key === "g" ? "game" : "content"] = ref;
      else out.ignored.push(key);
    } else if (key === "look" || key === "mode") {
      if (WORD.test(v)) out[key] = v;
      else out.ignored.push(key);
    } else if (key === "on") {
      const parts = v.split(",").filter((s) => s !== "");
      if (parts.length <= MAX_SWITCHES && parts.every((s) => WORD.test(s))) out.on = [...new Set(parts)];
      else out.ignored.push(key);
    } else if (key === "set") {
      const parts = v.split(",").filter((s) => s !== "").map((s) => VALUE.exec(s));
      const names = new Set(parts.map((m) => m?.[1]));
      if (parts.length <= MAX_SWITCHES && parts.every(Boolean) && names.size === parts.length) out.set = parts.map((m) => [m[1], Number(m[2])]);
      else out.ignored.push(key);
    } else if (key === "r") {
      const url = registryAddress(v);
      if (url) out.registry = { url, root: null };
      else out.ignored.push(key);
    } else if (key === "rk") {
      root = rootKey(v);
      if (!root) out.ignored.push(key);
    }
  }
  // A root key is a registry's, so one with no registry is left out.
  if (root && out.registry) out.registry.root = root;
  else if (root) out.ignored.push("rk");
  out.ignored = [...new Set(out.ignored)];
  return out;
}

/** The modes, switches and values a profiles.toml offers: { presets,
 * switches, values }, the first two each a Set of names, the values a Map
 * of name to its range, { least, most, step, start }. `retro` is always a
 * mode and isn't listed. Reads only the table headers, the `name` lines and
 * a value's four numbers, which is all the format (docs/settings.md) puts
 * them in. A value short of a number isn't one. */
export function profileNames(text) {
  const presets = new Set();
  const switches = new Set();
  const read = [];
  let table = "";
  for (const raw of String(text ?? "").split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    let m;
    if ((m = /^\[\[\s*([A-Za-z0-9_.-]+)\s*\]\]$/.exec(line))) {
      table = m[1];
      if (table === "groups.values") read.push({});
    } else if ((m = /^\[\s*([A-Za-z0-9_.-]+)\s*\]$/.exec(line))) {
      table = m[1];
      const p = /^presets\.([A-Za-z0-9_-]+)$/.exec(table);
      if (p) presets.add(p[1]);
    } else if (table === "groups.switches" && (m = /^name\s*=\s*"([A-Za-z0-9_-]+)"/.exec(line))) switches.add(m[1]);
    else if (table === "groups.values" && (m = /^name\s*=\s*"([A-Za-z0-9_-]+)"/.exec(line))) read.at(-1).name = m[1];
    else if (table === "groups.values" && (m = /^(least|most|step|start)\s*=\s*"?(-?[0-9.]+)"?/.exec(line))) read.at(-1)[m[1]] = Number(m[2]);
  }
  const whole = read.filter((v) => v.name && [v.least, v.most, v.step, v.start].every(Number.isFinite) && v.step > 0 && v.least < v.most);
  return { presets, switches, values: new Map(whole.map(({ name, ...range }) => [name, range])) };
}

/** The number of a value's range nearest `n`, the lower of two as near, as
 * `Ranged::hold` in crates/gp-model/src/profile.rs has it. Every number a
 * model holds is a whole count of 1/65536ths, so these are exact. */
function hold({ least, most, step }, n) {
  const up = (Math.min(Math.max(n, least), most) - least) / step;
  return least + Math.ceil(up - 0.5) * step;
}

/** The settings a link asks for, held to the game's own names and ranges:
 * { profile, dropped, held }. `profile` is what the player takes as
 * `profile=` (a mode, or switches and values joined by `+`, such as
 * `normal+lives=5`), null for none; `dropped` names each mode, switch or
 * value the game doesn't have, which are left out; `held` says each number
 * its value doesn't take, { name, asked, least, most, used }, moved to the
 * nearest it does. `on` wins over `mode`, and `set` goes with either. */
export function linkSettings(link, names) {
  const { profile, dropped } = linkSwitches(link, names);
  const held = [];
  const at = [];
  let known = false;
  for (const [name, asked] of link.set ?? []) {
    const v = names.values.get(name);
    if (!v) {
      dropped.push(name);
      continue;
    }
    known = true;
    const used = hold(v, asked);
    if (used !== asked) held.push({ name, asked, least: v.least, most: v.most, used });
    // One at its start is said only over a mode, which may have moved it.
    if (used !== v.start || names.presets.has(profile)) at.push(`${name}=${used}`);
  }
  if (!at.length) return { profile: profile ?? (known ? "retro" : null), dropped, held };
  return { profile: [...(profile && profile !== "retro" ? [profile] : []), ...at].join("+"), dropped, held };
}

/** What `linkSettings` held, in words for the page's notice; "" for
 * nothing. */
export function heldText(held) {
  return held.map((h) => `The link asks for ${h.name.replace(/_/g, " ")} at ${h.asked}, and this game takes ${h.least} to ${h.most}: it is at ${h.used}.`).join(" ");
}

function linkSwitches(link, names) {
  const dropped = [];
  if (link.on) {
    const on = link.on.filter((s) => {
      const ok = names.switches.has(s);
      if (!ok) dropped.push(s);
      return ok;
    });
    if (link.mode) dropped.push(link.mode);
    return { profile: on.length ? on.join("+") : link.on.length ? null : "retro", dropped };
  }
  if (link.mode) {
    if (link.mode === "retro" || names.presets.has(link.mode)) return { profile: link.mode, dropped };
    dropped.push(link.mode);
  }
  return { profile: null, dropped };
}

/** A link to `base` (the page's /p) for what is playing: the game, the
 * theme package (`content`, NS/NAME) or another look's id (`look`, such as
 * `original`), the profile the player runs (a mode, or switches and
 * values joined by `+`), and the registry by address it came from (`registry`, { url,
 * root }, null for the page's own), each held to its shape and to the
 * game's names first. Nothing else goes in it: no ROM, no save, nothing of
 * the player. */
export function shareLink(base, { game, content = null, look = null, profile = null, names = null, registry = null }) {
  const g = packageRef(game);
  if (!g || g.version) throw new Error("a share link needs the game's name");
  const u = new URL(base);
  u.search = "";
  u.hash = "";
  const q = new URLSearchParams();
  q.set("g", g.name);
  const c = content ? packageRef(content) : null;
  if (c && !c.version) q.set("c", c.name);
  else if (look && WORD.test(look)) q.set("look", look);
  if (profile && names) {
    const parts = String(profile).split("+");
    if (parts.length === 1 && (parts[0] === "retro" || names.presets.has(parts[0]))) q.set("mode", parts[0]);
    else {
      const on = parts.filter((s) => WORD.test(s) && names.switches.has(s));
      const mode = parts.find((s) => names.presets.has(s));
      const at = parts.map((s) => VALUE.exec(s.replace("=", ":"))).filter((m) => m && names.values.has(m[1]));
      if (on.length) q.set("on", on.join(","));
      else if (mode) q.set("mode", mode);
      else if (!at.length) q.set("mode", "retro");
      if (at.length) q.set("set", at.map((m) => m[0]).join(","));
    }
  }
  const r = registry ? registryAddress(registry.url) : null;
  if (r) {
    q.set("r", r);
    const key = registry.root ? rootKey(String(registry.root).replace(/^ssh-ed25519 /, "")) : null;
    if (key) q.set("rk", key.slice("ssh-ed25519 ".length));
  }
  // Commas, slashes and colons are kept as they are, so a link reads
  // plainly; a key's `+` stays %2B, which a link must keep.
  u.search = q.toString().replace(/%2F/gi, "/").replace(/%2C/gi, ",").replace(/%3A/gi, ":");
  return u.href;
}

const str = (v, max) => typeof v === "string" && v.length > 0 && v.length <= max;
// The id the lift keeps a game's files under in this browser.
const GAME_ID = /^[a-z0-9][a-z0-9_-]{0,63}$/;

/** A source list's [[source]] entries (sources/nes.toml): { id, title,
 * revision, sha256 } each, strings only. */
export function sourcesOf(text) {
  const out = [];
  let cur = null;
  for (const raw of String(text ?? "").split("\n")) {
    const line = raw.trim();
    if (line === "[[source]]") out.push((cur = {}));
    else if (/^\[/.test(line)) cur = null;
    else if (cur) {
      const m = /^(id|title|revision|sha256)\s*=\s*"([^"\\]*)"\s*$/.exec(line);
      if (m) cur[m[1]] = m[2];
    }
  }
  return out;
}

const text_ = (b) => new TextDecoder().decode(b instanceof Uint8Array ? b : new Uint8Array(b));

/** The facts of a game that plays from its own files (play/page.json's
 * rom.kind `none`: a new game, made with its own pictures): its title,
 * player and id, who made it (`made_by`) and what it is (`about`), each
 * held to its shape. Such a package holds the files the player reads
 * (bundle.json, preview.json) and no lift: it is never played from a ROM.
 * Throws an error in words for one the page can't read. */
function ownGameOf(j, files) {
  const r = j.rom ?? {};
  if (!str(j.title, 120) || !WORD.test(j.player ?? "") || !GAME_ID.test(r.game ?? "")) throw new Error("its play/page.json is missing a title, a player or the game's id");
  if ([...files.keys()].some((k) => k.startsWith("lift/"))) throw new Error("its play/page.json says it plays from its own files, but it holds a ROM's lift");
  if (!files.has("bundle.json") || !files.has("preview.json")) throw new Error("its package has no bundle.json and preview.json to play");
  const howto = Array.isArray(j.howto) ? j.howto : [];
  if (howto.length > 8 || !howto.every((h) => str(h, 400))) throw new Error("its play/page.json's howto isn't a few lines of text");
  for (const k of ["made_by", "about"]) if (j[k] !== undefined && !str(j[k], k === "about" ? 600 : 120)) throw new Error(`its play/page.json's ${k} isn't a line of text`);
  return { title: j.title, player: j.player, rom: { kind: "none", game: r.game }, howto, trademark: null, madeBy: j.made_by ?? null, about: j.about ?? null };
}

/** An arcade game's MAME sets from its play/page.json's `rom.sets` (what
 * `gp roms sets` says of each: its name, title, identity and the files its
 * zip must hold, by name, size and SHA-1), each held to its shape; null
 * when it has none. Throws an error in words for a list the page can't
 * read. */
function setsOf(v) {
  if (v === undefined) return null;
  const file = (f) => str(f?.name, 200) && Number.isInteger(f.size) && f.size > 0 && /^[0-9a-f]{40}$/.test(f.sha1 ?? "");
  const ok = (x) => WORD.test(x?.name ?? "") && str(x.title, 200) && /^[0-9a-f]{64}$/.test(x.sha256 ?? "") && Array.isArray(x.files) && x.files.length > 0 && x.files.length <= 64 && x.files.every(file);
  if (!Array.isArray(v) || v.length > 20 || !v.every(ok)) throw new Error("its play/page.json's rom.sets isn't a list of MAME sets and their files");
  return v.map((x) => ({ name: x.name, title: x.title, sha256: x.sha256, files: x.files.map((f) => ({ name: f.name, size: f.size, sha1: f.sha1 })) }));
}

/** The game's page facts from its play files (`files`, path under play/ to
 * bytes): play/page.json when the package has one, else the lift's
 * game.json and sources-nes.toml (a package from before page.json, played
 * by the NES player). `title` is the package's title from the source, the
 * fallback name. Each field is held to its shape, and `rom.game` to the
 * lift's own index.json; a game that plays from its own files (rom.kind
 * `none`) has no lift and is read by ownGameOf. Throws an error in words
 * for a package the page can't read. */
export function gamePageOf(files, title) {
  const own = files.get("page.json");
  let j = null;
  if (own) {
    try {
      j = JSON.parse(text_(own));
    } catch {
      throw new Error("its play/page.json isn't JSON");
    }
    if (j?.format !== 1) throw new Error("its play/page.json isn't format 1");
    if (j.rom?.kind === "none") return ownGameOf(j, files);
  }
  const lift = files.get("lift/index.json");
  if (!lift) throw new Error("its package has no lift/index.json");
  const liftGame = JSON.parse(text_(lift)).game;
  let facts;
  if (own) {
    const r = j.rom ?? {};
    const known = Array.isArray(r.known) ? r.known : [];
    const sha = r.known_sha256 && typeof r.known_sha256 === "object" ? r.known_sha256 : {};
    if (!str(j.title, 120) || !WORD.test(j.player ?? "") || !WORD.test(r.kind ?? "") || !GAME_ID.test(r.game ?? "") || !str(r.name, 200) || !str(r.file, 600))
      throw new Error("its play/page.json is missing a title, a player or the ROM's kind, game, name or file");
    if (known.length > 50 || !known.every((k) => str(k, 200))) throw new Error("its play/page.json's rom.known isn't a list of names");
    if (Object.keys(sha).length > 50 || !Object.entries(sha).every(([k, v]) => str(k, 200) && /^[0-9a-f]{64}$/.test(v))) throw new Error("its play/page.json's rom.known_sha256 isn't names and hashes");
    const howto = Array.isArray(j.howto) ? j.howto : [];
    if (howto.length > 8 || !howto.every((h) => str(h, 400))) throw new Error("its play/page.json's howto isn't a few lines of text");
    if (j.trademark !== undefined && !str(j.trademark, 600)) throw new Error("its play/page.json's trademark isn't a line of text");
    const sets = setsOf(r.sets);
    facts = {
      title: j.title,
      player: j.player,
      rom: { kind: r.kind, game: r.game, title: r.name, name: r.name, known: known, file: r.file, known_sha256: sha, ...(sets ? { sets } : {}) },
      howto,
      trademark: j.trademark ?? null,
    };
  } else {
    const g = files.get("lift/game.json");
    const s = files.get("lift/sources-nes.toml");
    if (!g || !s) throw new Error("its package has no play/page.json, and no lift/game.json and sources-nes.toml to read in its place");
    const game = JSON.parse(text_(g));
    const sources = sourcesOf(text_(s));
    const names = [];
    const known = {};
    for (const tid of Array.isArray(game.templates) ? game.templates : []) {
      const src = sources.find((x) => x.id === tid);
      if (!src || !src.title) continue;
      const n = src.revision ? `${src.title} (${src.revision})` : src.title;
      names.push(n);
      if (/^[0-9a-f]{64}$/.test(src.sha256 ?? "")) known[n] = src.sha256;
    }
    const name = str(game.title, 200) ? game.title : title;
    facts = {
      title: str(title, 120) ? title : name,
      player: "nes",
      rom: {
        kind: "nes",
        game: game.game,
        title: name,
        name,
        known: names,
        file: `an .nes file of any dump: ${names.join(", ")}, or another revision`,
        known_sha256: known,
      },
      howto: [],
      trademark: null,
    };
  }
  if (!GAME_ID.test(facts.rom.game ?? "")) throw new Error("its ROM's game id isn't a plain name");
  if (facts.rom.game !== liftGame) throw new Error(`its page facts are for ${facts.rom.game}, but its lift is for ${liftGame}`);
  return facts;
}

// About's "Versions" line: the game's package and each theme's as the page
// installed them, and the Game Printer build that made the page
// (page.json's `made_with`). Each part is said only when known; "" when
// nothing is.
export function versionsText(game, themes = [], made = null) {
  const one = (r) => (r?.version ? `${r.title || r.name} ${r.version}${r.title && r.title !== r.name ? ` (${r.name})` : ""}` : null);
  const parts = [];
  const g = one(game);
  if (g) parts.push(`the game is ${g}`);
  const t = themes.map(one).filter(Boolean);
  if (t.length) parts.push(`${t.length === 1 ? "its theme is" : "its themes are"} ${t.join(", ")}`);
  if (typeof made?.version === "string" && made.version) {
    parts.push(`the page was made with Game Printer ${made.version}${typeof made.commit === "string" && made.commit ? ` (${made.commit})` : ""}`);
  }
  if (!parts.length) return "";
  const text = parts.join("; ");
  return `Versions: ${text}.`;
}
