// A game whose module was built by an older gp than the page (GitHub issue
// 367), told from what the module says of the presentation text, so it runs
// under Node (module-age.test.mjs) and in the page.
//
// The page writes the text (gp_present::text, `assets/present.txt`) with its
// own gp and the game's module reads it with the gp that built the module. A
// newer gp raises the number in the first line, or adds a section after the
// last. An older module refuses the first line, or the first word it can't
// place (`said` after the end, or `said` isn't a number, by which sections it
// has), in words that tell a player nothing. The text is a gp's own, so a
// word a module can't place is never a slip in it.

/** What to tell the player when a module refused the presentation text:
 * that its gp is older than the page's, when that is why, else null.
 * @param {string} said the module's refusal
 * @param {string} text the presentation text it was given
 * @returns {string|null} */
export function olderModule(said, text) {
  const reads = said.match(/^present text doesn't start with `gp-present (\d+)`/);
  const wrote = text.match(/^gp-present (\d+)\s/);
  const older = reads && wrote ? Number(reads[1]) < Number(wrote[1]) : /^present text: `.*` (after the end|isn't )/.test(said);
  return older ? `this game was made with an older gp than this page; its maker has to publish it again (${said})` : null;
}
