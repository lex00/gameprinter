# Publishing themes

A theme is published as a content package in a registry ([packages](packages.md), [registry backends](registry-backends.md)), and the registry's by-game list for each game it is for names it ([registry list files](formats/registry-lists.md)). The page reads that list for a game's Theme line, installs the theme chosen, and draws it over the player's own ROM. Nothing drawn from a ROM is in the package: the page's lift draws the theme's own files over the art it reads from the player's ROM.

The by-game list is the one place a published theme is listed. The themes index gameprinter kept before it, one file a game in the games checkout copied to package mirrors, had no file in either checkout, and its code, its commands (`publish`, `fetch`, `list` under `gp theme`) and its docs were deleted (GitHub issue 165).

## Publish

```sh
gp theme look check DIR --game GAME                  # the page's answer before publishing
gp registry publish TARGET STAGE --title T --for GAME --dry-run
gp registry publish TARGET STAGE --title T --for GAME
gp registry reindex TARGET                           # the by-game lists name the new version
gp registry check TARGET --for GAME --theme NAME     # the page's answer after publishing
```

STAGE is a copy of the theme's folder without hidden files. The name and version are its package.toml's: a `--name` or `--version` that differs from it is refused, so a new version is a change to package.toml first ([one source for each copied fact](formats/sources.md)). `gp registry publish` and `gp registry reindex` are publishes: `gp_run` asks the person first, and a dry run writes nothing ([host your own](host-your-own.md) walks the whole road for a theme maker's own registry).

## The page's answer, before and after

The same answer before and after publishing, from the same code: `gp theme look check DIR --game GAME` has an "On the page (Settings, Theme)" part, which holds the package name to `choose`'s rule and reads the folder as the lift reads a finished look over the game's build (`gp_web_lift::ready_look_offer`), and warns when the game ships a theme of the same name (on the page the published one takes its place); the game's own theme, checked in the game's `themes/NAME` folder, is that theme and is not warned. For a game played from no ROM (no `roms.toml`) the ROM data part says it is not checked: there is none to hold. `gp registry publish` of content says, for each game it is for, whether the page will offer it once reindexed, by `choose` over the game's list with the new version on it. After publishing, `gp registry check REGISTRY --for GAME` reads the game's list as the page does, installs each theme offered as the page does, and names each left out with why; `--theme NAME` gives one theme's verdict (offered, or not with why: not in the catalog, published for another game, left out, the install fails, or, when the game's folder and a ROM are here, the lift leaves it out) and exits 1 when it isn't offered.

The page names every theme it leaves out. The registry's list is read by `gp_web_registry::choose`, which leaves out a version withdrawn for safety, a package whose name's last part can't name a theme (it starts with a lowercase letter and holds only lowercase letters, digits, `-` and `_`, and isn't `original`), and all but one of the packages whose names end the same (the one from the game's own namespace, else the first by title), each with a reason in words. A theme that then fails to install, or has no `theme/`, is named too, and the lift names a look it leaves out (`looks_skipped`) and one it draws with lines passed over (`looks_partial`: a picture the build hasn't got, or a restyle of a slot the model hasn't got; only on a build of the whole model, since a ROM loaded only to play lacks parts of the game). The page shows them in About from the start, and while a ROM plays in the line under the header ("Themes not offered: Eight Bit, because its name isn't one this page can list." and "Theme drawn in part: ..."), with the details in the browser's log (`gp: theme NAME not offered: ...`). A link to a theme left out says why ("zz/8bit isn't offered for this game, because its name isn't one this page can list. Playing in the game's own look.").

## Recheck

```sh
gp theme recheck GAME THEME --registry TARGET [--rom FILE] [--key FILE] [--no-push] [--dry-run]
```

A theme published by someone without every version of its game's ROM can be read again by someone who has one. `gp theme recheck` finds the version of THEME the game's list offers, fetches it by its id, reads its files as the page's lift reads them over a ROM of the game on this machine (`--rom`, or one in `$GP_ROM_DIR`), and records the date, `pass` or `fail` and why in that version's line of the game's by-game list, as `[line.recheck]` (`gp_package::registry::record_recheck`). GAME and THEME are package names (`acme/rooftop`, `friend/night`). The record is inside the file the list signature covers, so a signed registry's file is re-signed with `--key`; on a `git:` target the change is a commit. A failed recheck is recorded and exits 1; the page still offers the theme and says why. A recheck that can't run records nothing. `--dry-run` prints the change and writes nothing. The format and its readers are in [registry list files](formats/registry-lists.md#the-recheck). The code is `crates/gp-cli/src/registry_recheck.rs`.

## Tests

| Test | What it checks |
|---|---|
| `registry_recheck::tests::a_passed_recheck_shows_in_by_game` | On a throwaway local registry, a passed recheck is written into the theme version's line of the game's by-game list, and the registry check's line adds nothing for it |
| `registry_recheck::tests::a_failed_recheck_is_recorded_and_a_dry_run_writes_nothing` | On a throwaway local registry, a dry run leaves the by-game file as it was, a failed recheck lands in the version's line, and `gp registry check --for` says why |
| `registry_recheck::tests::findings_come_to_pass_fail_or_nothing` | Made-up findings of the lift: a problem fails the recheck with its words, an ok passes it, and neither records nothing |
| `gp_web_registry::tests::a_theme_left_out_of_the_list_is_named_with_why` | A made-up by-game list: a security yank, names ending `8bit`, `night.v2` and `original`, and two packages whose names end the same (the game's namespace keeps it) are left out with their reasons; the rest are offered by title |
| `gp_web_lift::tests::looks_left_out_or_drawn_in_part_are_named_with_why` | Made-up looks on Moss Hop: a finished look whose folder name can't name a theme (`8bit`) and one whose rules name a picture it doesn't hold are in `looks_skipped` with why; one naming a picture the build hasn't got beside one it has, and a theme.toml theme whose only restyle names a slot the model hasn't got, are offered and in `looks_partial` |
| `theme_look::tests::the_check_says_whether_the_page_would_offer_it` | `gp theme look check` on made-up themes: offered as the package name's last part; left out for `someone/8bit` and for rules naming a picture the theme lacks; a warning for a name the game's own theme has |
| `registry::command_tests::check_for_a_game_says_what_is_offered_and_why_not` | `gp registry check --for` on a made-up registry: offered, left out for its name and for a security yank, listed and failing to install (namespace not granted); `--theme`'s verdict for each, for one published for another game and one never published |

check-page.mjs's `registry-theme-*` sections play a registry's theme on the page: a link with `c=NS/THEME` installs the content package and the ROM's game opens and runs in it, drawn by the game's module (docs/web.md, "Checks").

## Not done yet

- The settings screen itself doesn't list a theme it can't offer: the reasons are in the page's About and header line, not on the Theme line.
- `scripts/web/public/theme-line.mjs`, the page check's rule for the theme line, takes every package of the game's list; with two whose names end the same, or one `choose` leaves out by name, it would expect a theme the page doesn't offer. No list has one today.
