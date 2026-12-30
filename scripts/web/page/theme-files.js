// The files of a large-art look the page reads (preview.js), kept in here
// so it runs under Node (theme-files.test.mjs) and in the page.

// The picture files a look's rules (its art.txt) name: each word ending in
// .png, .jpg, .jpeg or .webp on a line the rules read. A line whose first
// word starts with `#` is a comment, unless that word is `#+` (the lines
// added since `gp-art 1` began, as gp_present::art reads them). Before, the
// whole text was split on blanks, and the 15 names in a ported game theme's comments
// (`# TO DRAW the screen screen_X: ... art/screen_X.png ...`) were asked
// for on every load and answered 404 (GitHub issue 236).
export function artFiles(text) {
  const named = new Set();
  for (const line of text?.split("\n") ?? []) {
    const w = line.trim().split(/\s+/);
    if (w[0].startsWith("#") && w[0] !== "#+") continue;
    for (const x of w) if (/\.(png|jpe?g|webp)$/i.test(x)) named.add(x);
  }
  return named;
}

// How many times a room's piece is asked for before the room is painted
// without it, and the wait before each try after the first.
export const PIECE_TRIES = 3;
export const PIECE_WAIT_MS = 400;

// How many of a theme's files are asked for at one time. Asked for all at
// once, a theme of some 2,100 pictures had about 100 of its requests
// refused by Chrome (net::ERR_INSUFFICIENT_RESOURCES, status 0) on each
// load, a different file each time, and one picture missing leaves the
// whole theme undrawn: the page played the game's own pictures
// (2026-12-09, a ported game's theme after its drink and hand pictures were added).
export const READS_AT_ONCE = 32;

// Each of a room's pieces `want` read with `read(i)`, a piece that fails
// asked for again up to PIECE_TRIES times, PIECE_WAIT_MS apart (`sleep`
// waits). Returns the pieces read, by number, and the numbers still
// missing with the last error of each. A tab cut off from its theme's
// pieces for a moment (gp serve staging the theme copy again, or
// restarted) painted the rooms it met then with no pieces and kept them
// so until a reload (GitHub issue 232).
export async function readPieces(want, read, sleep, tries = PIECE_TRIES, waitMs = PIECE_WAIT_MS) {
  const got = new Map();
  const missing = new Map();
  const todo = [...want];
  let next = 0;
  const one = async (i) => {
    for (let n = 0; n < tries; n++) {
      if (n > 0) await sleep(waitMs * n);
      try {
        got.set(i, await read(i));
        missing.delete(i);
        return;
      } catch (e) {
        missing.set(i, e);
      }
    }
  };
  const worker = async () => {
    while (next < todo.length) await one(todo[next++]);
  };
  await Promise.all(Array.from({ length: Math.min(READS_AT_ONCE, todo.length) }, worker));
  return { got, missing };
}

// The pictures a look's rules name (`named`, from artFiles), read with
// `read(f)` before the module says which of them it numbers. The words
// are taken from the rules without their grammar, so many of them are
// not files of the look: `pic NAME FILE` names the build's picture NAME,
// and `stage_holes -mt24.png` a part of a level's name. Read as a room's
// pieces are (readPieces) since issue 232, each of those failed three
// times and the look waited PIECE_WAIT_MS and twice that on them before
// it was drawn: every theme chosen on the public page's settings screen
// was drawn 1.2 s after the screen closed, and the release check's theme
// line, which reads the theme 1 s after, saw none change (2026-12-09).
// So a name is asked for again only where a file can come later
// (`again`: the look's files fetched from a server, which gp serve may be
// staging again) and only when it isn't one of the build's own pictures
// (`own`). Files a lift stored in the browser, an installed game's or a
// downloaded theme's are all there or never: each is asked for once.
export async function readArt(named, { again = false, own = new Set() } = {}, read, sleep) {
  const once = [];
  const files = [];
  for (const f of named) (again && !own.has(f) ? files : once).push(f);
  const [a, b] = await Promise.all([readPieces(once, read, sleep, 1), readPieces(files, read, sleep)]);
  return { got: new Map([...a.got, ...b.got]), missing: new Map([...a.missing, ...b.missing]) };
}

// How long a room painted with pieces missing is shown before it is
// painted again, the first time and at most: doubled after each paint
// that still misses one.
export const ROOM_AGAIN_MS = 2000;
export const ROOM_AGAIN_MAX_MS = 30000;

// The wait before a room painted with pieces missing for the `fails`th
// time in a row is painted again.
export function roomAgainAfter(fails) {
  return Math.min(ROOM_AGAIN_MS * 2 ** Math.max(0, fails - 1), ROOM_AGAIN_MAX_MS);
}

// A look of thousands of pictures (GitHub issue 448). An actor that dances
// a routine has a clip for each move, some 118 pictures each, and a
// routine has up to nine actors. Read whole as the look loads, one actor's
// 23 clips at about 640 by 840 were 2,714 requests and 5.8 GB held, since
// a picture is held decoded, 4 bytes a pixel, whatever its file's size.
// So a look whose sequences' pictures (`#+ play` lines) would be more than
// CLIPS_HELD_BYTES decoded keeps them out of the first read: the page
// reads a sequence's pictures when the game says it is shown soon
// (gp_art_ahead, asked every CLIPS_ASK_EVERY frames for the next
// CLIPS_AHEAD_FRAMES) or when a frame first draws one, and lets go of the
// ones played longest ago once it holds more than that. A smaller look is
// read whole, as before.
export const CLIPS_HELD_BYTES = 256e6;
export const CLIPS_AHEAD_FRAMES = 300;
export const CLIPS_ASK_EVERY = 20;
// A sequence drawn or said to be coming within this many frames is never
// let go, whatever the page holds.
export const CLIPS_KEEP_FRAMES = 120;
// The longest a look's load waits for the sequences shown first.
export const CLIPS_FIRST_WAIT_MS = 4000;

// The sequences of a look's rules whose pictures are read apart: by
// `ENTITY NAME`, the files of its `#+ play` lines, and `bytes`, what all
// of them hold decoded (each W by H times the scale, at its `#+ made_at`
// percent). A file another line draws too, or two sequences do, is none
// of a sequence's: it is read with the look. `apart` is whether they are
// more than `budget`: when not, `clips` is empty and all is read at once.
// `packs` is the file that holds a sequence's pictures as one (`#+ pack
// ENTITY NAME FILE`), where the rules name one.
export function clipPlan(text, budget = CLIPS_HELD_BYTES) {
  let scale = 1;
  const plays = [];
  const made = [];
  const packs = new Map();
  const other = new Set();
  for (const line of text?.split("\n") ?? []) {
    const w = line.trim().split(/\s+/);
    if (w[0].startsWith("#") && w[0] !== "#+") continue;
    if (w[0] === "scale") scale = Number(w[1]) || 1;
    if (w[0] === "#+" && w[1] === "play" && w.length >= 11) {
      plays.push({ key: `${w[2]} ${w[3]}`, file: w[6], px: Number(w[7]) * Number(w[8]) });
    } else if (w[0] === "#+" && w[1] === "made_at" && w.length >= 4) {
      made.push({ part: Number(w[2]) / 100, entity: w[3], names: w.slice(4) });
    } else if (w[0] === "#+" && w[1] === "pack" && w.length === 5) {
      packs.set(`${w[2]} ${w[3]}`, w[4]);
    } else {
      for (const x of w) if (/\.(png|jpe?g|webp)$/i.test(x)) other.add(x);
    }
  }
  const of = new Map();
  for (const p of plays) of.set(p.file, of.has(p.file) && of.get(p.file) !== p.key ? null : p.key);
  const clips = new Map();
  let bytes = 0;
  const seen = new Set();
  for (const p of plays) {
    if (other.has(p.file) || of.get(p.file) === null || seen.has(p.file)) continue;
    seen.add(p.file);
    const [entity, name] = p.key.split(" ");
    const part = made.find((m) => m.entity === entity && (m.names.length === 0 || m.names.includes(name)))?.part ?? 1;
    bytes += p.px * scale * scale * part * part * 4;
    if (!clips.has(p.key)) clips.set(p.key, []);
    clips.get(p.key).push(p.file);
  }
  const apart = bytes > budget;
  return { apart, bytes, clips: apart ? clips : new Map(), packs: apart ? packs : new Map() };
}

// The pictures of a pack (`gp theme build --pack`, gp-theme-cli's
// theme_build/pack.rs), by the names art.txt has them by: `gp-pack 1` and
// a line feed; the count, 4 bytes, low byte first; for each picture its
// name's length (2 bytes), its name and its size (4 bytes); then the
// pictures' bytes in that order. Throws on bytes that are no pack.
export function unpack(bytes) {
  const head = "gp-pack 1\n";
  const text = new TextDecoder();
  if (bytes.length < head.length + 4 || text.decode(bytes.subarray(0, head.length)) !== head) throw new Error("not a pack");
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let at = head.length;
  const count = view.getUint32(at, true);
  at += 4;
  const list = [];
  for (let i = 0; i < count; i++) {
    const n = view.getUint16(at, true);
    const name = text.decode(bytes.subarray(at + 2, at + 2 + n));
    list.push([name, view.getUint32(at + 2 + n, true)]);
    at += 2 + n + 4;
  }
  const out = new Map();
  for (const [name, size] of list) {
    if (at + size > bytes.length) throw new Error("a pack cut short");
    out.set(name, bytes.subarray(at, at + size));
    at += size;
  }
  return out;
}

// The sequences to let go of, of those held (`{ bytes, used, ahead }`
// each: what it holds decoded, and the frames it was last drawn on and
// last said to be coming): the ones wanted longest ago first, until what
// is left holds `budget` or less. One wanted in the last `keep` frames
// before `now` stays, so a turn's own clips are held even when they alone
// are more than the budget.
export function clipsToDrop(held, now, budget = CLIPS_HELD_BYTES, keep = CLIPS_KEEP_FRAMES) {
  const wanted = (c) => Math.max(c.used, c.ahead);
  let total = held.reduce((n, c) => n + c.bytes, 0);
  const out = [];
  for (const c of [...held].sort((a, b) => wanted(a) - wanted(b))) {
    if (total <= budget || now - wanted(c) < keep) break;
    out.push(c);
    total -= c.bytes;
  }
  return out;
}
