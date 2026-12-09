// The files of a large-art look the page reads (preview.js), kept in here
// so it runs under Node (theme-files.test.mjs) and in the page.

// The picture files a look's rules (its art.txt) name: each word ending in
// .png, .jpg, .jpeg or .webp on a line the rules read. A line whose first
// word starts with `#` is a comment, unless that word is `#+` (the lines
// added since `gp-art 1` began, as gp_present::art reads them). Before, the
// whole text was split on blanks, and the 15 names in Last Call's comments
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
  await Promise.all(
    [...want].map(async (i) => {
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
    }),
  );
  return { got, missing };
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
