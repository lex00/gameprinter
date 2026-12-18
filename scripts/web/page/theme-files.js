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
