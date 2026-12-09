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
