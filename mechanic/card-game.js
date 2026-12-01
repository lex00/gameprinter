// Which game a card is for, beside the game whose page shows it (row
// trouble-the-page-showed-the-person-an-error-2dcde0). gp serve's api/asks
// lists the open cards of every game on each game's page, but a card's clip
// is in its own game's corpus and its change builds on its own game's model:
// another game's page can play neither. Its LOOK AT IT looked the clip up in
// the wrong corpus ("no such corpus clip") and then failed to start the
// card's model ("this card is for GAME, not PAGE"), both shown to the person
// as errors. Such a card now names its game and opens that game's page.

/** The game card `a` is for: its `game`, else its row's (`GAME/ROW`), else null. */
export function cardGame(a) {
  if (a?.game) return String(a.game);
  const row = String(a?.row ?? "");
  const i = row.indexOf("/");
  return i > 0 ? row.slice(0, i) : null;
}

/** Whether card `a` is for page game `game`: a card naming no game, or a
 * page that doesn't know its game yet, counts as this page's. */
export function ofThisGame(a, game) {
  const g = cardGame(a);
  return !g || !game || g === game;
}

/** The page of `game`, from this page's `path` (location.pathname) with its
 * `search` kept: gp serve's /mechanic/GAME/. Null where this page isn't one
 * of gp serve's game pages (gp mechanic start serves one game at /). */
export function gamePage(game, path, search = "") {
  const m = /^(.*\/mechanic\/)[^/]+(\/|$)/.exec(String(path ?? ""));
  if (!m || !game) return null;
  return `${m[1]}${encodeURIComponent(game)}/${search ?? ""}`;
}
