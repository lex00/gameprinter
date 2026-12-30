// Installing a game from a source, and reading what is installed.
//
// Every decision about what a source says is made by gp-registry.wasm, the
// code `gp` checks a registry with (crates/gp-web-registry). This file only
// fetches what that code asks for, and keeps what it accepts.
//
// IndexedDB: database `gp-installs`. Store `blobs` holds files by BLAKE3 hash.
// Store `games` holds a record per install under `NAME@VERSION`, the latest
// version of a name under `latest/NAME`, and the game being played under
// `current`.
//
// Only what plays is downloaded (GitHub issue 188): of a game, the files
// whose role is `play` (a manifest line's `role`, where it has one) or that
// are under `play/`; of a theme, its files under `theme/` but the pictures,
// and of those the pictures its own text files (art.txt, its scenes,
// look.txt) name. The rest of a package (its evidence, its model and
// source) is `gp game fetch`'s. A record keeps every file its manifest
// names, and in `plays` the paths downloaded; `more` gets others of it on
// demand (What is this? reads a game's model and mapping). A game's own
// themes' pictures (play/themes/THEME/..., `themePicture`) are not
// downloaded with it: the frame asks for each as it draws it (playFiles,
// lazyPlay), so a theme never shown is never fetched (GitHub issue 276).

const DB = "gp-installs";
const FETCHES_AT_ONCE = 12;

class Unreachable extends Error {}

function request(r) {
  return new Promise((ok, fail) => {
    r.onsuccess = () => ok(r.result);
    r.onerror = () => fail(r.error);
  });
}

function openDb() {
  if (typeof indexedDB === "undefined" || !indexedDB) return Promise.reject(new Error("this browser has no IndexedDB"));
  const r = indexedDB.open(DB, 1);
  r.onupgradeneeded = () => {
    r.result.createObjectStore("blobs");
    r.result.createObjectStore("games");
  };
  return request(r);
}

async function withStore(names, mode, f) {
  const db = await openDb();
  try {
    const tx = db.transaction(names, mode);
    const finished = new Promise((ok, fail) => {
      tx.oncomplete = () => ok();
      tx.onerror = tx.onabort = () => fail(tx.error ?? new Error("the browser stopped the write"));
    });
    const out = await f(tx);
    await finished;
    return out;
  } finally {
    db.close();
  }
}

const enc = new TextEncoder();
const dec = new TextDecoder();

let checker = null;
function registry() {
  checker ??= WebAssembly.instantiateStreaming(fetch(new URL("gp-registry.wasm", import.meta.url)), {}).then(({ instance }) => {
    const x = instance.exports;
    const put = (bytes) => {
      const at = x.gr_alloc(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      return at;
    };
    return {
      resolve(ask) {
        const b = enc.encode(JSON.stringify(ask));
        x.gr_resolve(put(b), b.length);
        return JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.gr_out_ptr(), x.gr_out_len())));
      },
      blobOk(hash, bytes) {
        const h = enc.encode(hash);
        return x.gr_blob_ok(put(h), h.length, put(bytes), bytes.length) === 1;
      },
    };
  });
  return checker;
}

// A key of the source: its text or bytes, null when the source doesn't hold
// it. A source that can't be reached is an Unreachable. S3 answers 403 for a
// key that isn't there, because listing is denied.
async function get(source, key, as) {
  let r;
  try {
    r = await fetch(`${source.url.replace(/\/$/, "")}/${key}`, as === "text" ? { cache: "no-store" } : {});
  } catch (err) {
    throw new Unreachable(`${source.url} can't be reached (${err.message ?? err})`);
  }
  if (r.status === 404 || r.status === 403) return null;
  if (!r.ok) throw new Unreachable(`${source.url} answered ${r.status} for ${key}`);
  return as === "text" ? r.text() : new Uint8Array(await r.arrayBuffer());
}

function nowUtc() {
  return new Date().toISOString().replace(/\.\d+Z$/, "Z");
}

async function ask(source, what) {
  const x = await registry();
  const files = {};
  for (;;) {
    const a = x.resolve({ ...what, root: source.root, now: nowUtc(), files });
    if (!a.need) return a;
    if (a.need in files) return { error: `${a.need} was asked for twice` };
    files[a.need] = await get(source, a.need, "text");
  }
}

// The record of an install: NAME@VERSION, or the latest kept of NAME.
export async function installed(name, version = null) {
  return withStore(["games"], "readonly", async (tx) => {
    const s = tx.objectStore("games");
    const v = version ?? (await request(s.get(`latest/${name}`)));
    return v ? ((await request(s.get(`${name}@${v}`))) ?? null) : null;
  });
}

// The files of a record kept in this browser: those downloaded (`plays`),
// or every file of a record kept before only what plays was downloaded.
export function keptFiles(rec) {
  if (!Array.isArray(rec.plays)) return rec.files;
  const p = new Set(rec.plays);
  return rec.files.filter((f) => p.has(f.path));
}

const PICTURE = /\.(png|jpe?g|webp|gif|avif)$/i;
// A sequence's pictures in one file (`gp theme build --pack`, GitHub issue
// 448), which the page asks for when the sequence is shown.
const PACK = /\.pack$/i;

// A picture of one of a game's own themes, under play/themes/THEME/, or a
// pack of them: got when the frame asks for it.
export function themePicture(path) {
  return /^play\/themes\/[^/]+\/./.test(path) && (PICTURE.test(path) || PACK.test(path));
}

// Whether a file of a package plays, before a theme's pictures are known:
// a game's play files but its own themes' pictures, and a theme's files
// under theme/ but its pictures. A theme's packs are never got: the
// pictures its texts name are, and they are what a pack holds.
export function playsFirst(rec, f) {
  if (rec.kind === "game" && themePicture(f.path)) return false;
  if (typeof f.role === "string") return f.role === "play";
  if (rec.kind === "game") return f.path.startsWith("play/");
  return f.path.startsWith("theme/") && !PICTURE.test(f.path) && !PACK.test(f.path);
}

// The pictures under theme/ a theme draws: those its text files name, as a
// path from theme/ or from the text's own folder (art.txt's `pic sprite-x
// art/obj/x.png`). A theme with no large-art rules (no text starting
// `gp-art`) draws its pictures by their names alone: all of them.
// `texts` is a Map of path to text.
export function namedPictures(rec, texts) {
  const pics = rec.files.filter((f) => f.path.startsWith("theme/") && PICTURE.test(f.path) && (typeof f.role !== "string" || f.role === "play"));
  if (![...texts.values()].some((t) => t.startsWith("gp-art"))) return pics;
  const named = new Set();
  for (const [path, t] of texts) {
    const dir = path.slice(0, path.lastIndexOf("/") + 1);
    for (const w of t.split(/[\s"'=,;()[\]{}]+/)) {
      if (!PICTURE.test(w)) continue;
      named.add(`theme/${w.replace(/^\.\//, "")}`);
      named.add(`${dir}${w.replace(/^\.\//, "")}`);
    }
  }
  return pics.filter((f) => named.has(f.path));
}

async function haveAll(rec) {
  return withStore(["blobs"], "readonly", async (tx) => {
    const s = tx.objectStore("blobs");
    const keys = new Set(await request(s.getAllKeys()));
    return keptFiles(rec).every((f) => keys.has(f.hash));
  });
}

// Asks once for storage that lasts, at the first install. A request not
// granted is asked again at the first save (storage.js).
async function askToKeep() {
  const first = await withStore(["games"], "readonly", async (tx) => (await request(tx.objectStore("games").count())) === 0);
  if (first) await navigator.storage?.persist?.().catch(() => false);
}

// The files of `files` not in this browser yet, fetched from the source
// and checked against their hashes: a Map of hash to bytes. Once one file
// is refused the others stop, and none says how far the download got
// after it: a game of many files went on saying "Getting the game: 88 of
// 89 files" over the refusal (check-page, own-game-tampered-blob).
async function fetchMissing(source, files, progress, done = 0, of = null) {
  const x = await registry();
  const missing = await withStore(["blobs"], "readonly", async (tx) => {
    const s = tx.objectStore("blobs");
    const keys = new Set(await request(s.getAllKeys()));
    return [...new Map(files.filter((f) => !keys.has(f.hash)).map((f) => [f.hash, f])).values()];
  });
  const got = new Map();
  let next = 0;
  let failed = false;
  const worker = async () => {
    while (next < missing.length && !failed) {
      const f = missing[next++];
      const b = await get(source, `blobs/${f.hash}`);
      if (failed) return;
      if (b === null || b.length !== f.size || !x.blobOk(f.hash, b)) {
        failed = true;
        throw new Error(b === null ? `${f.path} isn't on the source` : `the file ${f.path} doesn't match what its maker signed`);
      }
      got.set(f.hash, b);
      progress?.(done + got.size, of ?? missing.length);
    }
  };
  await Promise.all(Array.from({ length: FETCHES_AT_ONCE }, worker));
  return got;
}

// The text of each file of `files`, from `got` or this browser's store.
async function textsOf(files, got) {
  const out = new Map();
  await withStore(["blobs"], "readonly", async (tx) => {
    const s = tx.objectStore("blobs");
    for (const f of files) {
      const b = got.get(f.hash) ?? (await request(s.get(f.hash)));
      if (b) out.set(f.path, dec.decode(b));
    }
  });
  return out;
}

// Keeps the blobs and the record, all at once: a record never names files
// that aren't kept.
async function keep(rec, got) {
  await withStore(["blobs", "games"], "readwrite", async (tx) => {
    const blobs = tx.objectStore("blobs");
    for (const [h, b] of got) blobs.put(b.buffer.slice(b.byteOffset, b.byteOffset + b.length), h);
    const games = tx.objectStore("games");
    games.put(rec, `${rec.name}@${rec.version}`);
    games.put(rec.version, `latest/${rec.name}`);
  });
}

async function download(source, r, progress) {
  await askToKeep();
  const first = r.files.filter((f) => playsFirst(r, f));
  const got = await fetchMissing(source, first, progress);
  let wanted = first;
  if (r.kind !== "game") {
    // A theme's pictures: those its text files name, fetched once they are read.
    const texts = await textsOf(
      first.filter((f) => f.path.startsWith("theme/")),
      got,
    );
    const pics = namedPictures(r, texts);
    for (const [h, b] of await fetchMissing(source, pics, progress, got.size, got.size + pics.length)) got.set(h, b);
    wanted = [...first, ...pics];
  }
  // The source by its whole address: the frame, a page in a folder of
  // its own, fetches a theme's pictures from it as it draws them.
  const from = { ...source, url: new URL(`${source.url.replace(/\/$/, "")}/`, location.href).href.replace(/\/$/, "") };
  const rec = { ...r, plays: wanted.map((f) => f.path), from, at: Date.now() };
  await keep(rec, got);
  return rec;
}

// The files of a kept record that `want(file)` picks, got from the source
// the record came from when they aren't kept yet (What is this? reads a
// game's model and mapping, which only `gp game fetch` would otherwise
// get). Resolves to the record as kept now.
export async function more(rec, want) {
  const kept = new Set(keptFiles(rec).map((f) => f.path));
  const need = rec.files.filter((f) => want(f) && !kept.has(f.path));
  if (!need.length) return rec;
  if (!rec.from) throw new Error(`${rec.name}@${rec.version} doesn't say where it came from`);
  const got = await fetchMissing(rec.from, need);
  const next = { ...rec, plays: [...kept, ...need.map((f) => f.path)] };
  await keep(next, got);
  return next;
}

// A few files of a resolved game, before it is installed: the ones `want`
// picks, from this browser's store or fetched and checked. A Map of path
// to ArrayBuffer for every file of the record under `folder/`, those not
// picked holding null, so a question of which files there are (has) is
// answered as for the whole package. The page reads a game's facts this
// way before a ROM is picked (play/page.json, the lift's index).
export async function peek(source, rec, folder, want) {
  const prefix = folder ? `${folder}/` : "";
  const under = rec.files.filter((f) => f.path.startsWith(prefix));
  const picked = under.filter((f) => want(f.path.slice(prefix.length)));
  const got = await fetchMissing(source, picked);
  if (got.size) {
    await withStore(["blobs"], "readwrite", async (tx) => {
      const blobs = tx.objectStore("blobs");
      for (const [h, b] of got) blobs.put(b.buffer.slice(b.byteOffset, b.byteOffset + b.length), h);
    });
  }
  const texts = await withStore(["blobs"], "readonly", async (tx) => {
    const s = tx.objectStore("blobs");
    const out = new Map();
    for (const f of picked) out.set(f.hash, await request(s.get(f.hash)));
    return out;
  });
  const want_ = new Set(picked.map((f) => f.path));
  return new Map(under.map((f) => [f.path.slice(prefix.length), want_.has(f.path) ? (texts.get(f.hash) ?? null) : null]));
}

// What the source has for the game or content `what` names, nothing
// downloaded: its record and a notice. Asks the source each time, so new
// versions and withdrawals are seen; a source that can't be reached or
// doesn't check out leaves what is installed, with a `notice`. `kept` is
// set when the record is the one this browser holds whole.
export async function resolve(source, what) {
  const kept = await installed(what.name, what.version ?? null);
  let a;
  try {
    a = await ask(source, what);
  } catch (err) {
    if (!(err instanceof Unreachable)) throw err;
    if (kept && (await haveAll(kept))) return { record: kept, notice: null, offline: true, kept: true };
    throw new Error(`it isn't installed in this browser and ${err.message}`);
  }
  if (a.error) {
    if (kept && (await haveAll(kept))) return { record: kept, notice: `Using the copy in this browser: ${a.error}.`, kept: true };
    throw new Error(a.error);
  }
  const r = a.ok;
  if (r.yank?.severity === "security") throw new Error(`${r.name}@${r.version} was withdrawn for safety: ${r.yank.reason}`);
  const notice = r.yank ? `${r.name}@${r.version} was withdrawn: ${r.yank.reason}.` : null;
  if (kept?.id === r.id && (await haveAll(kept))) return { record: kept, notice, kept: true };
  return { record: r, notice, kept: false };
}

// The game or content `what` names, installed: what plays of it. Resolves
// to { record, notice } (and `offline` when the source couldn't be
// reached). `resolved` is resolve's answer when it was asked already.
export async function ensure(source, what, progress, resolved = null) {
  const g = resolved ?? (await resolve(source, what));
  if (g.kept) return g.offline ? { record: g.record, notice: g.notice, offline: true } : { record: g.record, notice: g.notice };
  return { record: await download(source, g.record, progress), notice: g.notice };
}

// What the source offers for a game: [{ name, version, id, title }], the
// latest of each, from its by-game list (gp-registry.wasm's list question).
// A source that can't be reached offers nothing new: the page then plays
// with what it was linked to.
export async function offered(source, game) {
  return (await offer(source, game)).offered;
}

// What the source offers for a game, and what of its list the page leaves
// out with why (gp-registry.wasm's list question, gp_web_registry::choose):
// { offered: [{ name, version, id, title, recheck? }], leftOut: [{ name,
// version, title, reason, detail }] }, `reason` written to follow
// "because". `recheck` ({ date, result, reason }) is there only when the
// theme's last recheck failed.
export async function offer(source, game) {
  const a = await ask(source, { name: "", list: true, for_game: game });
  if (a.error) throw new Error(a.error);
  return { offered: a.ok, leftOut: a.left_out ?? [] };
}

export async function setCurrent(rec) {
  await withStore(["games"], "readwrite", async (tx) => {
    tx.objectStore("games").put(`${rec.name}@${rec.version}`, "current");
  });
}

// A record's files under `folder/` as a Map of path (the folder taken off)
// to ArrayBuffer, each checked against its hash again: those kept in this
// browser (keptFiles).
export async function filesOf(rec, folder) {
  const x = await registry();
  const prefix = folder ? `${folder}/` : "";
  const wanted = keptFiles(rec).filter((f) => f.path.startsWith(prefix));
  const out = new Map();
  await withStore(["blobs"], "readonly", async (tx) => {
    const s = tx.objectStore("blobs");
    await Promise.all(
      wanted.map(async (f) => {
        const b = await request(s.get(f.hash));
        if (!b) throw new Error(`${f.path} is missing from this browser`);
        if (!x.blobOk(f.hash, new Uint8Array(b))) throw new Error(`${f.path} changed in this browser`);
        out.set(f.path.slice(prefix.length), b);
      }),
    );
  });
  return out;
}

// The current game's play files as the frame reads them (`get(name)`, a
// name under play/), or null when nothing is installed: those kept, and
// a picture of one of its own themes fetched as the frame draws it
// (lazyPlay).
export async function playFiles() {
  const key = await withStore(["games"], "readonly", async (tx) => request(tx.objectStore("games").get("current")));
  if (!key) return null;
  const at = key.lastIndexOf("@");
  const rec = await installed(key.slice(0, at), key.slice(at + 1));
  return rec ? lazyPlay(await filesOf(rec, "play"), rec, (f) => fetchKept(rec, f)) : null;
}

// One file of a record, from this browser's store or else fetched from
// the source the record came from, checked against its hash and kept.
async function fetchKept(rec, f) {
  if (!rec.from) throw new Error(`${rec.name}@${rec.version} doesn't say where it came from`);
  const got = await fetchMissing(rec.from, [f]);
  if (got.size) {
    await withStore(["blobs"], "readwrite", async (tx) => {
      const blobs = tx.objectStore("blobs");
      for (const [h, b] of got) blobs.put(b.buffer.slice(b.byteOffset, b.byteOffset + b.length), h);
    });
  }
  const b = got.get(f.hash) ?? (await withStore(["blobs"], "readonly", async (tx) => request(tx.objectStore("blobs").get(f.hash))));
  if (!b) throw new Error(`${f.path} couldn't be got`);
  return b;
}

// What the page says stays in this browser while a game is got. A game
// that plays from its own files gets its own themes' pictures as the frame
// draws them (lazyPlay), so offline it plays in its own pictures and in
// each theme shown here before; a ROM game gets them all first (the lift
// takes them), so every theme plays offline (GitHub issue 276).
export function offlineWords(ownFiles) {
  return ownFiles
    ? "It stays in this browser so it plays offline, in its own pictures and in each of its themes once it has been shown here."
    : "It stays in this browser so it plays offline, in every theme it has.";
}

// The play files `kept` (a Map of name under play/ to bytes) as the frame
// reads them: `get(name)` gives a kept file, and a picture of one of the
// game's own themes that the record names but this browser hasn't got
// (themePicture) is fetched with `fetch(file)` the first time it is asked
// for, once however often it is asked; any other name not kept is
// undefined. A theme never drawn is never fetched.
export function lazyPlay(kept, rec, fetch) {
  const asked = new Map();
  return {
    has: (name) => kept.has(name) || rec.files.some((f) => f.path === `play/${name}`),
    get(name) {
      if (kept.has(name)) return kept.get(name);
      const path = `play/${name}`;
      if (!themePicture(path)) return undefined;
      const f = rec.files.find((x) => x.path === path);
      if (!f) return undefined;
      if (!asked.has(name)) {
        const got = Promise.resolve(fetch(f)).then((b) => {
          kept.set(name, b);
          return b;
        });
        // A fetch that fails is asked again the next time.
        got.catch(() => asked.delete(name));
        asked.set(name, got);
      }
      return asked.get(name);
    },
  };
}
