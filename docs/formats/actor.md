# Actor records (`gp-actor 1` and `gp-actor 2`)

An actor is anything a theme draws from the board's sprites and gives pictures to: a guest, the server, a mug, a tap (GitHub issue 169). Its record is `GAME/themes/NAME-src/actors/ACTOR.toml`. The code is `crates/gp-theme-records/src/actor.rs`; the commands are `gp theme actor import`, `lines` and `check` (`crates/gp-theme-cli/src/theme_actor.rs`).

| Field | What it holds |
|---|---|
| `name` | Its name, the file's too: lower-case letters, digits, `-` and `_` |
| `identity` | The prompt layers' character whose face and look stay the same in every pose. Left out for an actor with none (a mug) |
| `sprites` | The board's sprites that are it, each `NAME@BANK` by the kit's names, besides those its pictures draw (a pose's `[draws]`, an element's `pic` lines) and its figures' anchors, which are its own without being listed (`actor::resolve`). A sprite in a bank is one actor's: two actors that have the same one are a problem |
| `shares` | Sprites several actors draw (a drinking arm), each drawn by the actor whose body draws it. Each actor that draws one lists it here |
| `like` | The actor it is a recolour of: a bank sibling that differs only in colour, with no call of its own (decision 5 of issue 170) |
| `recolour` | With `like`: pairs `["#rrggbb", "#rrggbb"]`, a colour of the liked actor's pictures and its own in its place |
| `pictures` | Its picture records by id: the poses' cells, the elements |
| `depth` | One number for the actor. A figure's `depth` and a [behaviour](behaviour.md)'s (such as drinking) add to it; ties fall to the board's order |
| `[[figure]]` | A sprite of its own with nested parts: `name`, `depth`, `anchors` (the board's sprites it is drawn in place of; none for a part another figure's slot holds), `[[figure.input]]`, `[[figure.depth_on]]`, `[[figure.frame]]` (its own frames, `left` for facing left) and `[[figure.slot]]` |
| `[[art]]`, `[[made_from]]`, `[[frame_checks]]` | Its lines of art.txt no field above makes (its sprites' `pic`, `timed`, `also` and `#+` lines with their notes), and of the made-from and frame-check facts, in chunks the theme's build plan places ([theme-build.md](theme-build.md)). `gp theme actor import --write` keeps them |

art.txt's `#+ sprite` lines ([the theme format](theme.md)) are made from the actors by `gp_theme_records::actor::art_lines`: every part first, then every anchored figure, each figure's depths with its actor's added.

`gp theme actor import GAME THEME` makes the actors from a theme as it is: one for each character of its poses (the sprites its cells' `[draws]` name; a sprite two characters draw is in both one's `shares`), one for each element whose `pic` lines draw sprites no character does, and each art.txt figure on the actor that draws its anchor (a part on the one actor whose figures hold it, else on an actor of its own). Without `--write` it lists them.

`gp theme actor new GAME THEME --actor NAME --describe "WORDS"` starts a version 2 actor for a character with no original sprite, with his first still ([originals.md](../originals.md#a-new-character-from-words)).

An actor's behaviours are records of their own, `THEME-src/behaviours/NAME.toml`, each naming its actor ([behaviour.md](behaviour.md)). `gp theme actor check` holds them to their actors too.

`gp theme actor skin GAME THEME --actor ACTOR` draws a recolour: for each `pic` line of art.txt drawing a sprite of the actor it is `like`, whose name less its bank is one of its own sprites with no `pic` line of its own, it makes that picture recoloured into `theme/art/skins/ACTOR/` and the same line for its own sprite (`actor::skins`). A pixel within 96 (the sum of its channels' differences) of a pair's first colour takes the nearest pair's, each channel scaled by the second over the first, so a shaded colour keeps its steps; any other pixel stays (`actor::recolour_pixel`). The lines go on the actor's record as one chunk, written again on each run, and `gp theme build GAME THEME --write` puts them in art.txt. A sprite with its own poses keeps them: where the person refused the recolour, the actor's own pictures are drawn. No paid call; without `--write` it lists the lines.

`gp theme pose make --actor ACTOR` makes the actor's poses: its identity is the character, and a cell whose picture draws a sprite that is not the actor's is a problem, so a pose made for one actor can't land in another's bank.

## Version 2: the actor in the game's terms

A version 2 actor says what it is in the game, and names nothing of the board's ([format-v1.md](format-v1.md); GitHub issue 296).

| Field | What it holds |
|---|---|
| `body` | The game's body it is, by the name the game's data layer gives it |
| `[place]` | How its place is read: `lane` (or `across`, under a view with a camera), `distance` and `height`, each a whole number or the name of a field of the body (`x`), `faces`, which way it faces, and `turned`, under a [radial view](format-v1.md#a-radial-view): its pictures turn with its lane. Its screen place stays the body's own |
| `[[pose]]` | Its poses: `name` (the data layer's name for the pose), `art` (the theme's picture), `size`, `at` and an optional `transform` |
| `[[pose.angle]]` | Its picture from each side a camera, or a lane of a radial view, shows it from: `degrees`, `art`, `size`, `at`, `flip` ([format-v1.md](format-v1.md#a-picture-for-each-side)) |
| `[[pose]]` entries | `timed`, `also`, `with`, `when` and `recolor` lines, the facts of its picture (`picture`, `fit`, `placed`, `check`) and a `note` ([format-v1.md](format-v1.md), "What a pose says besides its picture") |
| `on`, `mask`, `mask_edge` on a pose | The rooms it is on (`#+ on ... pic`), and whether its pictures mask (`#+ mask_sprite`; GitHub issue 306) |
| `mask_note` | Words above its `#+ mask_sprite` lines |
| `[[pose.kept]]`, `[[pose.not_placed]]`, `[[pose.placed_with]]` | A fit's facts in its own words: `kept`, `not placed` and `placed ... with` lines. `picture_note`, `fit_note` and a check's `note` are words above its facts ([format-v1.md](format-v1.md), "The fit's facts in its own words"; GitHub issue 307) |
| `[[under]]` | A cycle drawn under its body: `rooms`, `at`, `[[under.frame]]` (`name`, `hold`) and a `note`. Its body names the board's `entity` in the data layer (`#+ under`; GitHub issue 306) |
| `note` | Words written as `# ` lines above its lines |

A record is written as version 2 once it holds one of these, and as version 1 until then. `gp theme actor check` refuses a version 2 actor that has `sprites`, `shares`, a figure's `anchors`, an input's `build` or `builds`, or an `[[art]]`, `[[made_from]]` or `[[frame_checks]]` block: those name the board's sprites, tiles and pixel tests, which belong in the data layer.
