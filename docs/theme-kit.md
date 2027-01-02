<!-- Brought from game-printer's docs/theme-kit.md with the theme commands (wave 8
of the port). In gameprinter a game's folder is the games checkout's
games/GAME (game-printer's templates/GAME): read templates/GAME below as
games/GAME, templates/donkey-kong-oe as games/donkey-kong. A command
names a game by its folder or by its template id. `gp theme kit` writes
into the game's themes/kit/ unless given -o, and the THEMES tab of the
mechanic page always gives -o, so nothing is written into the games
checkout from there. The notes on Rivet Rodeo, retired and deleted on
2026-11-11, are kept as the record of how the checks came to be. -->

# The theme kit

Every template ships a theme kit and a paper theme, so anyone (or any agent) with their own copy of the game can make it an original look and sound. The user's decisions, 2026-11-03: "we need an AI theming kit for each game that comes with a paper cutout theme and skills to generate a new theme"; "if the theme kit is strong enough, any agent should be able to load up their rom for them and generate them a theme". Original assets are never distributed: a theme is original art and sound, with no character's likeness, name or logo and no original melody, even re-synthesized. The steps an agent follows are in `.claude/skills/theme-generation/SKILL.md`.

| Part | Where | What |
|---|---|---|
| The kit | `templates/GAME/themes/kit/kit.toml`, written by `gp theme kit GAME` | Each art slot's role, size, frames, timing, color limit, anchor and a plain description, and each sound role's cue, length and loop, with the model's slot fingerprint ("The slot fingerprint", below). From the model alone, with no tile numbers, layouts or pictures, and no character's name |
| The geometry | `templates/GAME/themes/kit/geometry.toml`, written once by hand, optional | Boxes and danger frames the model's hooks read from their numbers (`ext_params`), which its components don't say: a held tool's head, a touch test the model folds into another body's box. `gp theme kit` reads the numbers from the model and puts each box into kit.toml ("Gameplay geometry", below) |
| The prompt words | `templates/GAME/themes/kit/words.toml`, written once by hand | Each art slot's neutral label, a description in plain function words and a pose phrase a frame, each sound role's description, and the words no prompt may hold ("Prompt words", below). `gp theme kit` puts them into kit.toml |
| The local part | `$GP_HOME/work/theme-kits/GAME/`, written by `gp theme kit GAME --rom ROM` | `local.json`: the tiles each sprite frame is cut into, with the console colors each tile is drawn in, the words each layout's cells spell where the game's font reads them, each frame's visible body in the original (a box) and each stage's floor lines and ladders. `reference.png`: the original frames in gray, for sizes and poses. Derived from the lifted assets; it never goes in the repo. For an original game none of it goes to an image model. For a ported game (one with a `roms.toml`, played only from the player's own ROM) a small piece of the original may, one sprite or figure at most 256 pixels a side (`gp theme look piece`, sent by `gp theme generate --enhance` or `--shape`); `reference.png`, a screen and anything larger are refused ("What is sent", below) |
| The paper theme | `templates/GAME/themes/paper/`, written by `gp theme paint GAME -o DIR` | Paper cutouts in every art slot and an original tune for every sound role, all text files (`.pix`, `.tune`). Two versions of a game can share one: Donkey Kong's is in `templates/donkey-kong-oe/themes/paper/`, and Original Edition's folder holds only `same_as.toml` pointing at it ([the theme format](formats/theme.md#one-theme-for-two-templates)) |
| Style cards | `themes/styles/<name>.toml`, or `$GP_HOME/themes/styles/<name>.toml` for personal ones, written by `gp theme style new` | How a theme looks, apart from any game: the look, the cast in the maker's words, palette hints, the style board and turnarounds once made ("Style cards", below) |
| Sheets | `gp theme sheet GAME --style NAME -o DIR`, outside the repo | Starting grids for an image model, a prompt file per grid and model, the style board and turnaround prompts, and `sheets.json` ("Sheets", below) |
| Fitting | `gp theme fit GAME [--art DIR] [--sheets DIR] -o THEME` | Art made elsewhere (any size, any colors), or the filled grids, fitted to the slots: sprite frames cleared, cropped, scaled and placed by the anchor, cut into the game's tiles by tone; pictures kept whole ("Fitting", below) |

A finished theme is shared as a content package in a registry ([theme publishing](theme-publishing.md)): `gp registry publish` and `gp registry reindex` put it in the game's by-game list, so the page's settings screen offers it.

`gp template check` fails a template without `themes/kit/kit.toml`, a kit whose prompt-facing text holds a word its words file denies, or a `themes/paper/` theme that checks (a `same_as.toml` pointer there passes when its target checks and names the template's model in `for`), and `gp game new` writes both.

## Steps in order

A theme is made in steps: the kit (for a game drawn by its board, `gp theme look sheet` and then `gp theme kit`), the words, the sheets, the art (`gp theme generate`), the fit. A command refuses when the step before it has not been done, so no art is paid for from a frame with no words (GitHub issue 86, theme-steps-in-order). Each refusal says what is missing and the command that makes it, and writes nothing.

| Command | Refuses when | Says to run |
|---|---|---|
| `gp theme kit` | The game is drawn by its board and there is no names.toml. Not kit.toml either is written | `gp theme look sheet --game GAME` |
| `gp theme sheet` | There is no kit.toml, in the game's `themes/kit/` or in the THEMES tab's folder (`$GP_HOME/work/themes/GAME/kit/`, where the page's kit step writes it) | `gp theme kit GAME` |
| `gp theme sheet` | The kit is stale: no kit.toml holds the slot fingerprint the model gives now ("The slot fingerprint", below), so the model's art slots or sound roles changed after the kit was made | `gp theme kit GAME` |
| `gp theme sheet` | The game is drawn by its board and its local part's local.json is missing or doesn't read | `gp theme kit GAME`, after `gp theme look sheet` |
| `gp theme generate` | A call would draw a cell the sheets wrote with no pose words (`unworded` in sheets.json): the dry run lists each such call with its cells under its problems and exits 1, and a paid run sends nothing | The words file (`[art.frames]`, `poses`, `gp theme words frame`), then `gp theme sheet --force` |

The kit's staleness is read from the slot fingerprint because it is what a kit records of its model and it leaves every word out: a words file written after the kit, which is the next step, doesn't make the kit stale, and a slot added, removed or resized does. A sheet's own prompt holds the pose as the sheets were written, so its cell's words need the sheets written again. An `--enhance` call reads the words as they are now, so for it a cell has words when the kit has them by now, when the cell's character has its own for the frame (`[art.cast.frames]`, found by `--character`), or when the pose editor set the call's whole prompt. A call that draws no cell (the style board, a turnaround, a whole picture, `--picture`, `--pieces`) is not held to this, and the single-cell calls a run makes for refused slots leave such cells out. The tests are `theme_sheet::tests::a_sheet_without_its_kit_is_refused` (one of our own templates, copied: no kit, a kit with another fingerprint, the page's kit, the game's kit), `theme_board_kit::tests::a_board_drawn_kit_and_sheet_wait_for_the_step_before` (a made-up board model) and `theme_generate::tests::a_cell_without_words_is_refused` (made-up sheets: the sheet's call, the cell's own call, the style board alone, and a paid run that sends nothing).

## Art slots

| Kind | Id | What the theme gives |
|---|---|---|
| `sprite` | `entity.<name>` (or `entity.<role>_<n>` where the entity's name is a character's), `effect.<n>`, `screen-sprite.<screen>.<n>` | One picture a frame, the slot's size. A game drawn from tiles cuts each into its tiles, so each 8 by 8 tile keeps three tones and transparent: dark, middle and light. A tile two frames share takes the first frame's art |
| `picture` | `picture.<slot>.<entry>` | One picture of a layout entry, drawn whole in any colors (format 0.1.3's restyle `entry`): a stage, the score display's fixed part, a title screen |
| `font` | `font` | The digits 0 to 9, a glyph a frame |
| `board-sprite` | `entity.<name>` (as a sprite's) | A game drawn by its board's art (an arcade game): one picture a code its sprite entry draws, 32 by 32, drawn whole in any colors. The frames are the codes in hex (`4d`); a theme's rules draw each as `sprite-ENTITY-CODE` ("A game drawn by its board", below) |
| `board-screen` | `screen.<slot>` | A screen of the board, 512 by 480, built from the theme's pieces on the screen's own cells (`#+ room SCREEN`, its `#+ room_cells` classes and the pieces they lay), never as one picture: `gp theme sheet` makes no picture for it, `gp theme fit --large` writes no `pic` line for it (a cell or picture of one is listed as not fitted, naming `#+ room`), and `gp theme look check` refuses a screen painted whole. The kit lists its pieces in the local part, each with its words ("A room's pieces", below) |
| `board-counter` | `digits.<counter>`, `tile.<counter>`, `letters` | A counter's digits 0 to 9 (`counter-NAME-D`) or the tile it repeats (`counter-NAME`), 16 by 16 a cell; and the game's letters (`letter-FRAME`, a frame `A`, `7` or `x02e`), which draw its texts and, where a theme names no picture of a counter's own, its counters ("Letters", below) |

Descriptions come from the role's words, the entity's size and its model description with every name left out: a capitalized word that isn't a common sentence starter, a word of the model's title, and a word of an entity's name that isn't a plain word for a thing (`theme_kit::GENERIC`). Counters in a clip's condition are shown with names hidden (`x_pose`).

## A game drawn by its board

An arcade game's model draws its bodies with its board's own sprites, picked by a code the game's program writes into the sprite entry (docs/formats/board-art.md), so its kit can't list frames from clips as an NES game's does. `gp theme kit GAME` gives it a `board-sprite` slot for each entity with a `board_sprite`, a `board-screen` slot for each screen its levels' looks show, and a `board-counter` slot for each counter drawn as digits or as a tile repeated (`crates/gp-theme-cli/src/theme_board_kit.rs`). The shareable kit lists only what the model says: a sprite slot's frames are the codes the model fixes (`picture = { number = N }`), often none, since most bodies take their code from a word of their state.

Which codes a body shows is the person's romset's. `gp theme look sheet --game GAME` plays the game's recorded inputs on their romset and writes `names.toml` (each name the game showed) under `$GP_HOME/work/theme-kits/MODEL/board`. Then `gp theme kit GAME`, with the romset found in `$GP_ROM_DIR` or given with `--rom`, writes the local part, `local.json` under `$GP_HOME/work/theme-kits/GAME/`: `board_frames`, the codes each sprite slot showed, and `board_bodies`, each of those pictures' visible body in the original (`[x0, y0, x1, y1]` in its 32 by 32 picture, unflipped, as the board draws it before its flips), from the person's own lift, `board_shapes`, each of those pictures' solid pixels (32 strings of `#` and `.`, its outline, which `gp theme fit --large` measures each picture against and `--fit outline` cuts to), and `board_cycles`, the board's colour cycles its levels' looks name (`present.board.cycles`, docs/formats/board-art.md, "Colour cycles"): each list's level, where it starts in the lift, and its steps in order, each step's `frames` to wait, colour `slot` and `colour`, so a theme's flashes keep the board's time. With poses in the model (`board_sprite.poses`, docs/formats/board-art.md, "Poses"), it writes `board_poses`, each code the poses name by slot with its `pose`, the `group` of the row it was read from and the `extra` sprite that shows it, `board_unshown`, the codes they name that no recorded play showed, and `board_unnamed`, the codes shown that no pose names, and the slot's pose words for a code are its pose's name where `[art.frames]` gives none. The command's output prints each cycle's steps and each slot's count of named codes too. `gp theme look sheet` labels each cell of a body with poses with its pose and group (`-` where none names it). With figures in the model (`board_sprite.figures`, docs/formats/board-art.md, "Figures"), it writes `board_figures`: each pose of a figure the board draws as several sprites, with its size and its parts' pictures and places, and the parts of the poses drawn as it flipped, each pose the recorded plays showed as one (names.toml's `[together]`) marked `together`, then each figure they showed as one that no pose declares, marked so (docs/formats/board-art.md, "Figures"); `gp theme sheet` asks for each such pose as one cell of the whole figure (none for a pose drawn flipped, and none of its parts' codes on their own), and `gp theme fit --large` cuts each cell into its parts' pictures at their seams, a picture once. The figure keeps up to 4 game pixels drawn over the original's body, and a pixel of it in no part's box goes with the part straight above or below it, up to 4 game pixels away: that part's picture is made taller, its `pic` line `32 H 0 DY` (a round head drawn 3 pixels over a head sprite the original draws flat at its top is `32 35 0 -3`). A pixel beside every part's box is still left out. Without names.toml it refuses and writes nothing, kit.toml included, and says to run the sheet first: a kit written then lists only the codes the model fixes and looks whole to the step after it. `gp theme sheet` and `gp theme fit` read the slots with the local part's codes added, in code order, and `gp theme sheet` refuses without the local part ("Steps in order", below).

A code the recorded plays showed in more than one colour bank (two characters the game draws with the same codes in other colours) is a frame for each bank: `CODE@BANK`, BANK 0 to 3 as the board reads it from the sprite's flags (docs/formats/board-art.md, "Themes"), so the kit's frame names, `[art.frames]` keys and the local part's `board_poses`, `board_figures` and `board_shapes` say `"1e@0"` and `"1e@2"` where they said `"1e"`. A code seen in one bank keeps its plain frame. `[art.frames]` words may be given by `CODE@BANK`, and a banked frame with none takes the words given by `CODE`. `gp theme sheet`, `gp theme generate --enhance` and `gp theme look piece` give each banked frame a cell of its own, its crop of the original drawn in its own bank, and `gp theme fit --large` writes its `pic` lines under the banked name (`pic sprite-guest-1e@0 ...`), which the board draws for that code in that bank only.

A `names.toml` written before `[seen]` counted banks lists them in `[banks]` alone. The kit reads those as seen too, each with its code's frames, so it makes the same frames from either file. A name the model's pose tables give and no play showed (`bank_column`, docs/formats/board-art.md) is in `[seen]` with 0 frames and by name in `[table]`.

The kit names no entity whose name may be a character's: a slot's id is the entity's as for a sprite (`entity.<role>_<n>` where the name isn't a plain word), and its frames are codes, `base` or digits. The name a theme draws a frame by (`sprite-ENTITY-CODE`, the screen's slot, `counter-NAME-D`, `letter-FRAME`) is made from the model when it is needed (`theme_board_kit::picture`). A board sprite slot's description is its role's words alone, since a board game's model describes a body by the program's addresses and routines; the words file gives each slot its label and description. Pose words for a board sprite go by code, since no order is fixed ("Prompt words", below). The tests are `theme_board_kit::tests` (a made-up model: a body whose code a word gives, one the model fixes at 0x14d, two screens, a score and a lives tile; `the_local_part_names_each_code_by_its_pose`, a body whose poses read a made-up lift's table).

### Letters

A board game writes its words and its numbers with the same tiles, so a theme draws them with one font. The kit's `letters` slot lists the letters: A to Z and 0 to 9 from the model alone, and with the local part (`board_letters`) the letters the person's lift writes, each text's and each counter's (a frame `x02e` is a tile no letter or digit is, by its code). A counter cell the theme names no picture for (`counter-NAME-D`, `counter-NAME`) is drawn by the picture of the letter its tile is (`gp_look::board::BoardArt::counter_letters`: the score's 7 drawn with `letter-7` where its tile is the texts' 7), and `gp theme look check` counts it drawn; a `counter-NAME-D` line still draws its own, to set a counter apart. `gp theme fit --large --letters holes` clears the sheet's background inside each letter too, so an O's hole shows what is behind it as round it does; `--letters plate` fills each letter's cell behind the letter with one colour (the letter's darkest, or `plate=RRGGBB`), so a line reads over any floor. Either applies to every cell of a `board-counter` slot. The tests are `board::tests::a_themes_letters_draw_its_counters` (gp-look), `theme_look::tests::a_counter_drawn_by_the_themes_letters_is_not_missing`, `theme_board_kit::tests::the_kit_lists_the_games_letters` and `theme_fit_large::tests::a_letters_cell_is_finished_with_holes_or_a_plate`.

### A room's pieces

A board's screen is drawn from its pieces, as a body is drawn from its codes, so a theme's backgrounds and things are asked for one at a time like its characters' poses (the owner, 2026-11-29). The `board-screen` slot (512 by 480) is the room's description: what the room is, its floors and walls where the game's own are, and the theme lays its pieces with `#+ room` lines. `gp theme kit GAME --rom ROM` reads each screen's cells from the person's own lift (`BoardArt::screen_cells`) and writes `board_pieces` into the local part, by the screen's slot: every group of neighbouring cells (side by side or one above the other) whose tiles are of one family, the same colour bank and codes fewer than 16 apart (`theme_board_kit::FAMILY_SPAN`: a board keeps a thing's tiles together in its tile set), leaving out the cells whose tile draws one colour only (the room's ground). Groups with the same tiles at the same places are one piece, and so is a group that is another drawn mirrored left to right. Each piece has its number in the room (`piece`, from 1, in the order of its first place, rows top to bottom), its `size` in cells (16 by 16 pixels each) and its `places`, each its box in the screen's cells (`cells`, `[c0, r0, c1, r1]`, the right and bottom past it) and `mirrored` where the board draws it flipped. The words file gives each piece its words in the screen's `[art.pieces]` by its number ("Prompt words", below), and the command prints each screen's count of pieces and places and a warning for each piece with no words. The test is `theme_board_kit::tests::a_rooms_cells_are_grouped_into_pieces_by_tile_family` (a made-up screen of 4 by 3 cells with two tile families, a sign drawn mirrored, and a made-up lift's screen).

### A room in pieces

On format v1 a room is a list of pieces (`gp-room 2`, [formats/room.md](formats/room.md), GitHub issue 305). Its pieces draw the screen in place of the board's own, and `gp theme look check` counts them. A piece is placed at a place of the room, with a lane and a distance, or laid by cells: one picture over a class of the screen's cells, as a fill, a mask, a box or at each cell. A room the board draws by tiles is written as pieces laid by cells with no picture made again, and paints the same pixels. Such a piece may be laid on several screens and per ROM set, is mirrored where the board mirrors its cells, and may take frames on a clock, a picture while a model counter's test holds, a drift, a scroll, and alternatives picked by the room's seed. The classes of cells and the pixel tests are the board's, so they live in the game's data layer. The view is per room: a room still in lines keeps its cut rules beside a room in pieces.

## Format v1 records

A theme on format v1 says its lines as records ([formats/format-v1.md](formats/format-v1.md)). `gp theme build` writes art.txt, made-from.txt and frame-checks.txt from them (GitHub issue 305).

- A pose or piece names its picture record (`picture`). Build writes its made-from and frame-check lines, so the look check holds.
- A pose's `[[pose.with]]` draws another picture while other bodies show a pose at an offset. A blank picture draws nothing.
- A pose's `[[pose.also]]` lists pictures drawn over it. It names no sprite of the board.
- A pose's `[[pose.recolor]]` clears or recolours pens. Its `[[pose.when]]` draws another picture while a counter test holds.
- Every record takes a `note`. Build writes it as `# ` lines above what the record builds.
- A place's lane may come from a field of the body (`lane = "row"`) or a counter (`lane = { counter = "bar" }`).
- A pose's `on` limits it to some rooms and columns. A pose with `mask = true` masks, on every screen (GitHub issue 306).
- An actor's `[[under]]` draws a cycle of the stage's pictures under its body.
- A room with `placed = true` says its screens are placed whole. A piece's `picture` is its made-from fact.
- The room `stage` says its scale and backdrop in `stage`. The room `text` says its letters, digits and text rules in parts.
- A pose's `[[pose.kept]]`, `[[pose.not_placed]]` and `[[pose.placed_with]]` say a fit's facts in its own words. `picture_note`, `fit_note` and a check's `note` go above its facts (GitHub issue 307).
- A counter's tile with no digit is a text line with a `counter` and no `digit`. A data layer's room lists in `placed_screens` more pictures it places whole.
- A piece laid by cells with a `lane` stands its cells at a place. The room is drawn again over them in depth order. A piece with no `art` does only that, and says a version 1 `#+ room_front` box ([formats/format-v1.md](formats/format-v1.md), "A piece laid by cells with a place").

`gp theme migrate GAME THEME --data SET --write` moves a theme's actors and build plan to these records. It lists by name each line it could not move.

## Gameplay geometry

A theme changes how a game looks, never how it plays, but a picture can make it play unfairly: a hazard drawn smaller than the box that kills, a hero drawn a few pixels off its feet, a platform whose top edge isn't the floor. The user's aim, 2026-11-04: the kit gives designers the gameplay geometry, so themes play fairly. Each sprite slot's `geometry` in kit.toml, from the model alone (`crates/gp-theme-cli/src/theme_geometry.rs`):

| Key | What | From |
|---|---|---|
| `boxes` | Each box in the picture's pixels from its top left, `[x, y, w, h]`, with its `kind`, what it does and the frames it holds in: `touch` (meets the hero: harms it, or is taken), `solid` (stands on floors, stops at walls), `grab` (takes a ladder), `hit` (smashes what it meets) | The entity's `hitbox`, `tile_hitbox` and `climb.grab`, moved by the sprite's offset; the boxes `geometry.toml` names. A `touch` box there takes the model's place |
| `danger` | The frames that harm the hero, or for a tool the frames it smashes in, and `danger_what` | Every frame of an entity whose `contact` kills or hurts; `geometry.toml`'s `[[slot]]` |
| `feet` | The row under the feet, from the picture's top, for the hero and anything that harms on touch | The touch box's bottom |
| `min_size` | The smallest visible body: the touch box, and at least 6 pixels each way | The touch box |
| `contrast` | What it must stand apart from: the readability check's rule for its role's group (`gp_theme::readability`) | The role |

kit.toml also has `[tolerance]` (the numbers below) and a `[[surfaces]]` entry a level: where a body stands (the top edge of each ground box), the rows inside a cell a surface tile's top edge sits at (the model's `tile_surfaces`), what can be climbed and where a body falls out. The local part adds each frame's visible body in the original (`bodies`) and each stage picture's floors (each girder's pieces, `[x0, row, x1]`), the step heights between pieces and its ladders (box, the floors it joins, the top, and whether it is broken: its box stops more than 4 pixels short of the floor above). Those come from the lifted art and level, so they stay local.

Donkey Kong's `geometry.toml` gives the hammer's head boxes (raised in its first frame, swung forward in its second, from the hook's `up_*` and `front_*` numbers less where it draws the hammer, `draw_up_*` and `draw_front_*`), its danger frames while held, and the touch tests as the screen shows them: the barrels' and fires' box from the hook's `smash_*` numbers (4, 3, 9 by 10 in a 16 by 16 picture) and the hero's 6 by 6 box (5, 4), which the model folds into one column of the hero's (the note on `entities.fire`). Rivet Rodeo has the same file.

The geometry is used in three places:

| Where | How |
|---|---|
| `gp theme sheet` | Each cell gets a dashed box (`#A000A0`, cleared by fit with the ground) at the original's body in its frames, from the local kit, and the gray stand-in figure fills it. The grid's prompt says to keep the figure's whole visible body inside it and fill it, and for each harmful subject that its harmful part must be plain to see and at least `min_size`. A stage's prompt says the top edge of each platform is the floor, flat and unbroken. The dashed box is a size and a place, no shape; `keep` in sheets.json |
| `gp theme fit` | A loose picture is scaled to fill the original's body in its frame and stands on that body's bottom, centered on its middle; before, it filled the slot and stood on the slot's bottom. A sheet's cell keeps its place against the cell's box as before |
| `gp theme check` | With the lifted assets, each themed sprite frame's visible body against the original's and the slot's geometry, and each stage's floors (below) |

The check, `geometry:` in its output and `geometry` in its JSON:

| Flag | When | Tolerance |
|---|---|---|
| too big, too small | The visible body's width or height differs from the original's by more than `size` | 4 px |
| off its box | Its middle is more than `edge` from the original's | 2 px |
| stands above or below the feet | Its bottom row is more than `feet` from the original's, in a frame where the original stands on the slot's `feet` row | 1 px |
| its feet below or above the floor it stands on | A hero, foe or character placed on a stage (its spawn place and the sprite's offset): its bottom row is more than `feet` from the floor piece under its middle column, the floor nearest the original's feet from 8 rows under them to half the body's height over them. Held in the base frame always and in other frames where the original stands on that floor, so art whose original sinks into its floor too is flagged | 1 px |
| draws where the original draws nothing; draws nothing where the original draws | A frame left empty in one but not the other | |
| under the smallest body | Smaller than `min_size`, when no size flag says so already | |
| its touch or hit box is N% drawn on | In a danger frame, under `cover` of the box lies in the visible body. Refused when none of it does | 0.5 |
| a floor's top edge off the floor line | More than a tenth of a floor's columns (a column every 2 pixels, none under a ladder) have their top edge more than `floor` from the original's, where the original has one within 8 rows | 1 px |
| a step or stacked tile the hero walks through; the feet stand on air; no girder drawn under the surface | At every x of every floor piece (none under a ladder; where two pieces share a column, the higher), the drawn top of the girder against the row the feet stand on: the top of the ink that reaches the surface, followed up over gaps of up to 2 rows (at most 24), more than `floor` over it, the first ink up to 8 rows under it more than `floor` under it, or none. Neighbouring columns of one kind are one flag, with the floor, its x range, the drawn rows and the surface rows. A column the original draws the same way (at it or within `floor` columns of it) is not flagged, so a thing the original stands on the floor (the drum) is the original's | 1 px |
| a ladder drawn on under half its rows | Where the original's ladder is drawn on half or more | |
| a surface tile's top edge | With no stage picture, a tile of `tile_surfaces` whose top edge is more than `floor` from the original tile's | 1 px |

A flag the original's own art has too is not raised: the check runs each frame against itself first and drops what that finds. The floor check is the exception: it holds the drawn feet to the stage's floor, not to the original's feet. It was added on 2026-11-04, when the user saw Rivet Rodeo's rescue figure (the robot on the top girder, `entity.npc_912`) drawn 9 px through its floor: it has no touch box, so no `feet` row, and its own art sinks as far, so the check said nothing. The stage script put it at Donkey Kong's place, row 25, under a top girder 9 rows higher than Donkey Kong's; it now stands at row 16 (scripts/rivet-rodeo/stage.py, `PAULINE`), and the baselines were written again. On the three paper themes the floor check flagged that figure's base frame on Rivet Rodeo and nothing on Donkey Kong or Original Edition (their rescue figure stands over no floor piece the stage gives). The test is `theme_geometry::tests::a_figure_drawn_through_its_floor_is_flagged`. A themed picture's backdrop is its most common color and every color within 12 of it (CIE76), so paper's speckles aren't ink. Only a harmful box with nothing drawn on it is refused (exit 1); the rest are warnings. The tests are `theme_geometry::tests` (made-up 16 by 16 sprites off their box, too big, too small, below their feet and drawn in an empty frame; a flag the original shares; a made-up floor a pixel and three pixels low, and a ladder left out) and `theme_fit::tests::a_loose_picture_fills_the_originals_body`.

The paper themes, checked on 2026-11-04 (`gp theme check templates/GAME --theme templates/GAME/themes/paper`, with a fresh lift) before and after the painter's fix below:

| Game | Flags before | After | What is left |
|---|---|---|---|
| Donkey Kong | 30 | 3 | The big foe's two side poses 2.5 px off the middle (its frames share tiles, so they share one box); the fire source's unlit frame shows a 9 by 1 sliver of a tile the lit frames share |
| Original Edition | 30 | 3 | The same three |
| Rivet Rodeo | 30 | 3 | Three floors' top edges off on 9 of 89 and 8 of 71 columns: girder cells stacked over the floor (below, "Floors drawn against the surface"); 0 since |
| Moss Hop | 0 | 0 | Not repainted |
| Super Mario Bros. | 95 | 95 | Not repainted: its paper was painted before the fix |

Before, the painter drew each frame to fill its whole picture with its own pose. The user saw sprites "cut out" on the public page (2026-11-04), and the check found why: a shape ran into the picture's edge (the robot's arms, the tool swung forward, the flames of the unlit fire source), the rolling hazard stood 2 px under the original's feet, and frames that share a tile showed halves of different poses or a corner of clear (the hero's walk, the big foe). `gp theme paint` now paints, for a game drawn from tiles whose lift gives the original's bodies (`theme_paper::paint_tiles`):

| Rule | Why |
|---|---|
| Frames that share a tile, directly or through others, are one group: one pose and one box, the union of the original's bodies in the group | A shared tile shows the first frame's art, so two poses would meet at its edge as halves |
| The shape fills that box, not the picture | It keeps the original's place, size and feet and never runs into the edge |
| A frame the original leaves empty is left empty, and its tiles to the frames that draw | The unlit fire source drew flames |
| A group that shows a tile mirrored in one frame and plain in another is painted the same both ways | The flame's sway and the big foe's arms turned to clear in the mirrored frames |
| A cell drawn from the game's blank tile takes no ink; the shape gets its own edge there | A corner of the big foe was cut square |
| After all frames, each frame's ink is put into its own slot's tiles where they are clear | A tile at another place in another frame showed clear over the shape |
| The swung tool lies across its picture; the figure's arms rise to the shoulders, never over the head, and its legs stay apart | A T on its side, and arms and head run together |

It prints how many frames still show another frame's art (1 on Donkey Kong: a 5-pixel sliver in a points effect). The before and after of each sprite are in the worker's folder (`$GP_HOME/work/workers/kitG/crops/`). Tests: `theme_paper::tests::frames_that_share_a_tile_are_one_group`, `theme_geometry::tests::a_shape_cut_off_by_the_pictures_edge_is_flagged`. The check also flags a frame whose ink runs into an edge of its picture (3 or more pixels along it) that the original's body doesn't reach.

Since 2026-11-04 it also flags a part cut straight at a tile's edge: on 6 or more rows in a run (columns, for the top and bottom), the ink stops at a multiple of 8 px where the original's goes on more than `edge` further (`theme_geometry::cut_flat`, test `a_part_cut_at_a_tiles_edge_is_flagged`). A hand stopped where the frame draws the blank tile reads this way. The user saw Rivet Rodeo's big foe "sometimes half of his hands" (2026-11-04). There the cause was the hands themselves: each was an oval a tenth of its box's width across, so in the narrow poses (34 and 40 px boxes, the bundle's frame-17-0.png and frame-20-0.png) it was a 7 px sliver or a flat stub against the body, ending at x 39 to 40. A big foe's hand is now a round mitt sized by the frame's height, which a slot's frames share, so it is as big in every pose, its outer edge where the oval's was; where the frame's cells there are the blank tile, it moves, or shrinks to six tenths at least, to where it fits whole (`brute_hand`, `hand_place`; test `the_big_foes_hands_are_whole_and_one_size_in_every_box`). Until 2026-11-05 only a frame that shared no tile with another moved its hands (the next paragraph). Rivet Rodeo's paper was painted again (tiles.pix); its geometry flags are 0 before and after, and its originality is at most 0.503 on art and 0.534 on shape (the big foe 0.271 and 0.246). On the old Rivet Rodeo paper the cut check flags nothing at 6 rows; at 4 it flagged ellipse tops that happen to start at y 16, so the run is 6.

Donkey Kong's and Original Edition's paper had the fault the cut check names: their big foe's seven frames were one tile group, painted as one shape with the first frame's hands, and in clip4.0 and clip5.0 a low hand was cut at y 24, where those frames draw the blank tile (the user, on the public page in ROM mode, 2026-11-05: the big foe "has vanishing hands in some poses"). Moving the hands frame by frame removed the flags but showed 28 to 36 px of other frames' hands in 3 frames through shared tiles. Since 2026-11-05 the painter works the hands out from the slot's tile map (`group_hands`). Frames whose tiles are the same at every place are one view (frames 0 and 1). A tile two views show holds one picture, so a hand takes ink only in its view's own tiles, or in a shared tile where every view that shows it holds the same hand at the same place; a hand's reach is its disc and a pixel round it, which the paper finish changes. Each view takes its pose's hands, whole, where the fewest other views must hold them. On Donkey Kong (the same tile maps on JU and Original Edition) frames 0 and 1 own only one row of tiles on each side (y 16 to 23), too low for a whole hand of 10.9 px, so their left hand is held in common with frame 6 and their right with frame 5, at y 17, through the tiles the three show over that row; frames 3, 5 and 6 have their other hands in tiles of their own. The blank tile no longer joins frames into a group (`tile_groups`), so the two side poses (clip1.0 and clip3.0, frames 2 and 4), which share no other tile, are painted in boxes of their own and are no longer 2.5 px off. In frame 2 no right hand of full size is whole at the box's side (the cells over its low right corner are the blank tile), so it is 8.9 px across. A hand that can't be whole moves up or down with its outer edge kept, then gets smaller (to six tenths), and only then moves in: moved in, frame 2's figure drew 38 px of the original's 43. A smaller hand keeps its outer edge (before, its middle moved in by what it lost). `gp theme paint` prints each hand held in common and each smaller one. Checked on 2026-11-05 with `gp theme check --original` on JU and Original Edition: the big foe's geometry flags are 0 (4 before), the oil drum's 1 flag is as before, and the big foe's originality is 0.371 on art and 0.165 on shape (0.314 and 0.170 before). Rivet Rodeo's paper changes in its big foe's frames 0 and 1, which share every tile and had kept the ovals: they have the mitts now. Its geometry flags are 0 before and after, and its big foe's originality is 0.271 on art and 0.239 on shape (0.246 before). The test is `theme_paper::tests::a_big_foes_hands_take_only_tiles_no_other_pose_shows_otherwise`; the public page's check shoots each ROM's big foe frames in paper (`rom-TAG-paper-big-foe-frames.png`).

Since 2026-11-05 (worker pic50) a moving ladder (an `npc` whose words say ladder: Original Edition's 50m) is painted as two rails and rungs filling its box, and the belt ends that turn (an `npc` whose words say end caps, four cells far apart in one name-table body) as the same small wheel in every 8 by 8 cell, so a tile the frames show at other cells holds one picture (it showed 112 to 118 px of other frames' art when painted as a figure). A tiles slot restyled whole is now found by its slot before its asset, since Original Edition's title and 50m both draw CHR bank 1 (`title_tiles` and `tiles_50m`, one asset): by asset alone, 50m's big foe took the title's paper tiles and drew nothing. Tests: `theme_paper::tests::a_ladder_that_moves_is_two_rails_and_rungs_its_box_tall`.

### Floors drawn against the surface

The user, playing Rivet Rodeo's paper page on 2026-11-04: "there are some double floor tiles that he walks right through. they look like he would have to jump over them". The floor line check held a floor only to the original's, and only when more than a tenth of its columns missed, so it named three floors and no place. The surface check (`theme_geometry::surface_flags`, the table above) holds the drawn top at every x to the row the feet stand on. On Rivet Rodeo's paper it flagged 6 runs, each a girder drawn 7 px over the surface: floor 0 x 128 to 151 (row 208 over 215), floor 2 x 56 to 79 (152 over 159) and floor 4 x 152 to 175 (88 over 95), each split by a ladder's columns. On Donkey Kong's and Original Edition's papers it flagged floor 0 x 138 to 142 (208 over 215). Both were painted again with the fix (and the hats above): the floor flag is gone and their other 3 flags (the big foe's two side poses, the fire source's sliver) are the same as before. The rescue figure has no spawn place in Donkey Kong's model (a hook draws it), so the stand check doesn't reach it; on a frame of paper over the real 25m (`gp theme video`) its feet are on the short girder under it, where the original's are.

The cause was the painter's stage. It draws each ground box as a strip 8 rows deep from its floor line, then draws the cells the game draws that the boxes leave out by their shape, and a cell counted as the boxes' only when more than 8 of its pixels were covered. A sloped girder piece whose floor line is the last row of its cell (row 7 of 8) shows one row of girder there; with the strip's shadow that was 8 pixels, so the cell stayed, and three in a row were painted as a strip of ground at the top of the cell, 7 px over the floor. A cell any of whose pixels the boxes' girder rows reach is now the girder's (`level_picture`). Rivet Rodeo's paper, painted again, has 0 geometry flags (3 before); its stage's originality score is 0.284 (0.276 before) and readability is unchanged. The model's levels are unchanged. The test is `theme_geometry::tests::a_stacked_tile_on_a_sloped_floor_is_flagged`: a made-up sloped floor with a tile stacked over 8 columns and 4 columns left undrawn, which the floor line check passes (6 of 64 columns) and the surface check flags.

## Prompt words

An image model given the words "who throws the barrels", "oil drum" and "girder" draws the famous cast, whatever the style (the research note `asset-generation.md`, "Risks", 2026-11-03). So the words a prompt is built from don't come from the model's descriptions, which keep the game's own terms for the people working on it. They come from the game's words file, `templates/GAME/themes/kit/words.toml`, written once per game by someone who has watched the template's clips:

```toml
format = "0.1.0"
deny = ["barrel", "girder", "oil drum", "hammer"]

[[art]]
id = "entity.barrel"
label = "rolling hazard"
description = "a small round hazard the big foe sends rolling down the sloped platforms"
poses = ["rolling, seen from the side", "breaking apart: a large hollow ring"]
note = "the game's barrel"

[[sound]]
role = "walk"
description = "a soft tick on every second step"
```

| Key | Meaning |
|---|---|
| `deny` | Only for an original game, one that plays with no ROM. Words (or phrases) no prompt-facing text may hold, matched whole, without case, with an `s` or `es` plural: names of other games and brands its theme must not take. They are hidden in the kit's counter names too (`drum_flame` -> `x_flame`). A ported game's words file has none: a theme of it plays only from the player's own ROM, so it can't be passed off as the original (the owner, 2026-11-28), and `gp theme look check` asks for no list from a game with a roms.toml |
| `art.cast` | The slot's characters, when it draws several (one of a room's four guests): `[[art.cast]]` tables, each a `name`, as it starts each of its frames' phrases (`"first room's first guest, the old long-nosed man"`), and a `look`. `gp theme sheet` asks for a turnaround of each (`turn-KEY-N`, none of them all together) and gives each its own sheets, its turnaround the only character reference, so a character stays the same in every pose. A character's own `frames` table (`[art.cast.frames]`, `"4d" = "wincing"`, or `"4d@1"` for the code in colour bank 1) gives its words for a frame in place of the code's, so two characters drawn with the same codes keep their own; `gp theme generate --enhance` reads them first. For a board-drawn game, `bank` (0 to 3, the low two bits of its sprites' flags, as names.toml shows them; docs/formats/board-art.md, "Themes") says which colour bank it is drawn in; without it, the bank its frames show in most (the local part's `board_banks`). `gp theme kit` prints each character's bank, and `gp theme fit --large --character NAME` fits only that character's cells, each sprite as `sprite-ENTITY-CODE@BANK` |
| `art.label` | A short neutral name, printed on each cell of a sheet. Without one, the role's (`hero`, `foe`, `big foe`, `hazard`) |
| `art.description` | The description a prompt starts from, in plain function words: "the big foe at the top who rolls hazards down", "a fire source at the bottom", "sloped platforms" |
| `art.poses` | One plain phrase a frame, in the kit's frame order (`base`, then `clipI.J`, then the pictures the entity's machine states set, `state.NAME` and `state.NAME.clipI.J`): "walking, legs apart", "climbing, seen from behind, left hand up". `clip14.0` means nothing to an image model; these do |
| `art.frames` | One plain phrase a frame by the frame's name, a table: `"4d" = "walking left, arms swinging"`. A board sprite's poses go only this way, since its frames are the codes the person's romset shows and `poses` in order is refused for it; a code the kit doesn't list is kept for a romset that shows it, and held to `deny` all the same. Any other slot may use it too, naming only its own frames |
| `art.pieces` | For a board's screen (`screen.NAME`) only: one plain phrase a piece of its room by the piece's number in the local part's `board_pieces`, a table: `"3" = "a long wooden counter top"` ("A room's pieces", above). Held to `deny`; `gp theme kit` warns of each piece with none |
| `art.note`, `sound.note` | For people only: the game's own term. Never copied into the kit |
| `sound.description` | The sound role's description |

`gp theme words frame GAME CODE[@BANK] [--slot ID] [--character NAME] [--set WORDS | --clear]` shows one frame's words as the enhance prompt would use them and where they came from: the character's own (`[[art.cast]]` `frames`), else the code's (`[art.frames]`, unless another character's name starts them), else the kit's pose. `--set` writes them under the character with `--character`, else as the code's; `--clear` drops them, so the next in line are used. Words are kept in canonical form (one space between words, no full stop at the end), a denied word is refused, and the file is written again in canonical form, so its comments go: say what an entry is for in its `note`.

The prompt-facing text is each art slot's label, description and poses and each sound role's description. Slot ids, timing, cues and anchors are keys and rules: `gp theme sheet` never prints them on a sheet or into a prompt. Slot ids come from the model's names alone, so a words file never moves one. `gp theme kit` refuses a words file with a pose count other than the slot's frames or a denied word in the result, `gp template check` refuses such a kit, and the test `theme_words::tests::templates_kits_hold_no_denied_word` checks every template that has a words file. `gp game new` writes one with a placeholder pose a frame. Donkey Kong, Moss Hop and Super Mario Bros. have theirs (2026-11-03). The paper painter reads the model's own words, not these, so its themes don't change.

A `deny` list in the words file of a game with a roms.toml is refused (ported-words-refuse-deny): `theme_words::load` stops `gp theme kit`, `gp theme sheet` and `gp theme look` with an error naming the list until the `deny` line is taken out, where before the list was applied with no word said. An original game keeps its list. The test is `theme_words::tests::a_ported_games_deny_list_is_refused`.

## Style cards

A style card says how a theme looks, apart from any game, so one card makes a theme for Donkey Kong, Moss Hop or a new game alike (the user, 2026-11-03). `gp theme sheet GAME --style NAME` puts it into every prompt it writes: the style board's and the turnarounds' first, then each grid's, which tags the board and the turnarounds. The code is `crates/gp-theme-cli/src/theme_style.rs`.

```toml
format = "0.1.0"
name = "riso-site"
title = "Risograph site poster"
author = "Game Printer"
license = "CC0-1.0"
look = "thick ink outlines, risograph print colors, a 1950s work-site safety poster, chunky rounded proportions"
cast = "the hero is a small site worker in a hard hat; foes are clockwork machines and living tool crates"
palette = ["#1d1d3a", "#ff4f5e", "#ffd23f"]
board = "boards/riso-site.png"

[[turnaround]]
subject = "hero"
image = "boards/riso-site-hero.png"
```

| Key | Meaning |
|---|---|
| `format` | `"0.1.0"` |
| `name` | Lowercase letters, digits and `-`, starting with a letter; the file's name |
| `title`, `author`, `license` | For people; the license an SPDX expression, default `CC0-1.0` |
| `look` | The look in a few lines: lines, colors, period, proportions |
| `cast` | The cast in the maker's own words |
| `palette` | Optional palette hints, `#rrggbb` |
| `board` | Optional: the style board, once made, relative to the card's folder or absolute. With it, `gp theme sheet` asks for no new board |
| `turnaround` | Optional: a picture per subject, by the subject's label as the kit has it (`hero`, `big foe`). With one, no new turnaround of that subject is asked for |

Shareable cards are `themes/styles/<name>.toml` in the repo; they hold no game's name, so `gp theme style new` (without `--personal`) and the test `theme_style::tests::shared_cards_check_and_name_no_game` refuse a card holding a word any template's words file denies. Personal cards are `$GP_HOME/themes/styles/<name>.toml`, and a name is looked for there first. The repo ships `riso-site`; the test `theme_sheet::tests::one_card_makes_sheets_for_three_games` makes sheets from it for Donkey Kong, Moss Hop and Signal Failure (a game with no words file yet).

## Sheets

`gp theme sheet GAME --style NAME -o DIR` writes, outside the repo, what an image model needs to draw a theme. The code is `crates/gp-theme-cli/src/theme_sheet.rs`. An image model asked for "a sprite sheet" gives no steady grid, frames of differing sizes and no background to key out (`asset-generation.md`, 2(a)), so the grid is ours and the model paints inside it.

| File | Holds |
|---|---|
| `sheets.json` | The manifest (below). Paths in it are relative to DIR |
| `refs/style-board.gen4_image.txt` | The style board's prompt. Make it first |
| `refs/turn-<subject>.gen4_image.txt` | A turnaround's prompt per main subject (the hero, a bystander, a large foe or boss) |
| `sheet-NN.png` | A starting grid: 1024x1024, 1536x1024 or 1024x1536 |
| `sheet-NN.gpt_image_2.txt` | The grid's prompt for gpt_image_2: the style card, the rules, each subject's description, then a line a cell (`D07 hero: long stride, arms thrust forward`) |
| `sheet-NN.gen4_image.txt` | The same for gen4_image, within its 1000 characters (cells past the limit are "as labeled") |
| `pictures/<id>.gen4_image.txt`, `pictures/<id>.guide.png` | A whole picture's prompt (a stage, the score display, a title) and, for a stage, the geometry guide from the local kit (platforms orange, ladders blue) when it may be sent (below) |

A game drawn by its board ("A game drawn by its board", above) gets a cell for each code each sprite slot lists, the local part's codes included, with the code's pose words (`[art.frames]` in words.toml), the dashed box at the original's body from the local part's `board_bodies`, and a cell for each digit and repeated tile of its counters. Each screen is a whole picture (`pictures[]`), 512 by 480. The output says how many cells have no pose words yet (each is `unworded` in sheets.json, and `gp theme generate` makes no call that draws it), and how many don't name their game pictures.

A grid has a sheet for each main subject (split evenly when over 16 cells) and for any slot with 8 or more drawings; the other slots share props sheets of up to 16 cells. Frames whose tiles the local kit cuts the same are one drawing, one cell. The font and slots of 8 by 8 or less are listed under `code`: drawn in code, since a model's picture that small is mush. A cell is bordered in black on a magenta (`#FF00FF`) ground, with gutters of magenta between cells and a white label strip above it (the cell code, the slot's label and the pose words). Inside it are a thin box at the slot's size times the sheet's scale, the line the figure stands on, and a gray pose figure drawn from the pose words alone: a stick figure for a body (arms up, forward or down, legs together or apart, turned for a spin), a block shape for the rest (a ring, a flame, a bar, a tool, a number). With a local kit, a dashed box marks the original's body in the cell's frames and the figure fills it ("Gameplay geometry"): a size and a place, no shape. Nothing else in a grid comes from the original. Every prompt is checked against the game's denied words before anything is written. Donkey Kong gives 6 sheets of 58 cells (the hero 14 and 14, the rolling hazard 10, the big foe 6, the one to rescue 2, props 12), 4 refs and 3 pictures, with 3 slots in code.

### sheets.json

Stable as `gp-sheets 1`; a runner (the Runway one) reads it and `gp theme fit --sheets DIR` reads it back.

```json
{
  "format": "gp-sheets 1",
  "game": "donkey-kong-oe",
  "style": {"name": "riso-site", "card": "/abs/themes/styles/riso-site.toml"},
  "key": "#FF00FF",
  "refs": [
    {"id": "style-board", "kind": "style-board", "slots": [], "model": "gen4_image", "ratio": "1920:1080",
     "prompt_file": "refs/style-board.gen4_image.txt", "out": "refs/style-board.png", "refs": []},
    {"id": "turn-hero", "kind": "turnaround", "subject": "hero", "slots": ["entity.player"],
     "model": "gen4_image", "ratio": "1440:1080", "prompt_file": "refs/turn-hero.gen4_image.txt",
     "out": "refs/turn-hero.png", "refs": ["style-board"]}
  ],
  "sheets": [
    {"id": "sheet-04", "image": "sheet-04.png", "size": [1536, 1024], "scale": 14, "model": "gpt_image_2",
     "prompts": {"gen4_image": "sheet-04.gen4_image.txt", "gpt_image_2": "sheet-04.gpt_image_2.txt"},
     "out": "sheet-04.out.png", "refs": ["style-board", "turn-hero"],
     "cells": [{"cell": "D01", "slot": "entity.player", "label": "hero", "frames": [0], "frame_names": ["base"],
                "rect": [18, 50, 252, 280], "body": [32, 78, 224, 224], "size": [16, 16],
                "anchor": "top left at -5, -4 px from the body's place; drawn facing right, mirrored to face left",
                "baseline": 302, "pose": "standing, facing right, arms at its sides"}]}
  ],
  "pictures": [
    {"id": "picture-stage_screens-screen_25m", "slot": "picture.stage_screens.screen_25m", "size": [256, 240],
     "model": "gen4_image", "ratio": "1440:1080", "prompt_file": "pictures/picture-stage_screens-screen_25m.gen4_image.txt",
     "out": "pictures/picture-stage_screens-screen_25m.out.png",
     "guide": "pictures/picture-stage_screens-screen_25m.guide.png", "refs": ["style-board", "guide"]}
  ],
  "code": [{"slot": "font", "why": "8 by 8: ..."}]
}
```

| Field | Meaning |
|---|---|
| `refs[]` | Pictures to make first, in order. `image`, when present, is a picture the card already has (absolute): use it and make nothing. Else write the result to `out` |
| `refs[].id` | Named in a later job's `refs`. A prompt tags it as `@` and the id with `-` as `_` (`@style_board`, `@turn_hero`); `@grid` is the sheet's own `image`, `@guide` a picture's `guide` |
| `sheets[].model`, `prompts` | The model to call first, and a prompt file for each model |
| `sheets[].out` | Where the runner writes the filled grid. Any size: fit scales it to `size` (area averaging) before cutting cells |
| `cells[].member` | The slot's cast member the cell shows (a `[[art.cast]]` name of the words file), when the slot draws several; absent otherwise. `gp theme generate --enhance` sends that member's approved picture with the cell (below, "Approved characters") |
| `cells[].unworded` | `true` when the kit had no pose words for the cell's frame, so its `pose` is only the frame's name or code (`frame clip3.0`, `code 4d`); absent otherwise. `gp theme generate` refuses a call that would draw it ("Steps in order", above) |
| `cells[].rect` | The cell's inside, `[x, y, w, h]` in the grid: what fit cuts |
| `cells[].body`, `baseline` | The box (slot size times `scale`) and the row it stands on, in the grid |
| `cells[].frames`, `frame_names` | The kit frames the drawing is |
| `cells[].pictures` | For each of `frames`, the game's pictures it is drawn as, by the names a large-art theme's rules give them (`frame-82-0.png`, `sprite-ENTITY-CODE`, `sprite-ENTITY-CODE@BANK` for a banked frame, `counter-score-7`): the link from a cell to the game's frames that `gp theme fit --large` writes its `pic` lines from. A board's are made from the model; an NES game's come from its build when the ROM is here, else the field is left out and fit reads them from the build |
| `pictures[].pictures` | The same for a whole picture: a board's screen by its slot |
| `pictures[].out` | Where the runner writes the whole picture; fit scales it to `size` |
| `pictures[].rom_derived` | `true` when the guide is made from the person's ROM; absent otherwise |

Tags are 3 to 16 characters, Runway's limit (the coordinator, 2026-11-03, from the runner's dry run: `turn_the_one_to_rescue` was 22). A turnaround's id is a short key by its subject's role, `turn-hero` (the player), `turn-ally` (a bystander) or `turn-foe` (a large foe or boss), with `2`, `3` and on when two subjects share a role; the label stays in the prompt's words. `gp theme sheet` refuses to write a manifest with a tag outside 3 to 16, and the test `one_card_makes_sheets_for_three_games` checks it.

A stage's guide is the lifted level's platforms and ladders, so for a template that ports a commercial game it is made from the person's ROM: the original's layout. Such a guide is never sent to a service by default (the coordinator, 2026-11-03). `gp theme sheet` writes it only with `--rom-guides`, prints a warning, and marks the picture `rom_derived: true`; `gp theme generate` refuses a manifest with one unless it is given `--rom-guides` too. Without a guide, the stage's prompt describes the stage in words alone. A guide from an original template's own files (Rivet Rodeo, `how = "authored"`) is written by default and isn't marked.

To retry some cells, `gp theme sheet GAME -o DIR --retry D03,F02` writes `retry-sheet-NN.gpt_image_2.txt` for each grid holding any of them, which asks the model to paint only those cells again on the filled grid (its `out`, sent as `@grid`) and keep the rest. Write the result over the same `out` and fit again: a cell is cut by its `rect` alone, so the others stay as they were.

## Fitting

`gp theme fit GAME --sheets DIR -o THEME` reads the filled grids through `sheets.json`; `--art DIR` reads loose pictures, `ART/<slot id>/<frame name>.png` (or `<n>.png`), `ART/<slot id>.png` for a picture or a one-picture slot, `ART/font/0.png` to `9.png`, and `ART/sound/<role>.tune` (or `.wav`). Given both, a loose picture wins over a cell. Each frame goes through the steps of `asset-generation.md`, 2(e) (`crates/gp-theme-cli/src/theme_fit.rs`):

| Step | What |
|---|---|
| Background | Clear where the picture has alpha; else, when the edge is mostly key, a flood from the edges over key-like pixels (strong red and blue, little green: the magenta, the box, the line, a model's drift) and the key itself (each channel within 24 of `#FF00FF`) wherever it is, so a pink or purple inside a figure stays (before 2026-11-29 every key-like pixel went, inside the figure too); else a flood from the edges over what is within 40 (RGB distance) of the edge's most common color. A flood stops at the figure's outline: a figure color near the ground is lost only where it touches the ground, so draw figures with a dark rim. Test `theme_fit::tests::a_near_backdrop_pixel_inside_a_figure_is_kept` |
| Figure | The opaque pixels' box. One scale per slot, the largest any of its frames needs (to fit the original's body, for a loose picture), and never smaller than the grid's box, so every frame of a slot keeps one size |
| Place | By the anchor: a cell's figure keeps its place against the cell's box and line; a loose picture's fills the original's body in its frame and stands on its bottom ("Gameplay geometry"), or without the local bodies stands on the slot's bottom, centered |
| Downscale | Area averaging: a slot pixel is opaque when half its footprint is, colored by the mean of what's opaque in it (nearest before 2026-11-03) |
| Clean | Lone opaque pixels dropped |
| Tones | One lightness split for all of a slot's frames: thirds between the 2nd and 98th percentiles of the slot's lightness, so a color keeps its tone from frame to frame (each frame's own range before 2026-11-03, which made tones flicker) |

The tiles are then cut as before: three tones a tile, the tones' colors the art's mean per role, a tile two frames share taking the first frame's art. `--contact FILE` writes each slot's fitted frames at 1x and 4x, a row a slot, for a person to look at.

### A dry run

`gp theme fit ... --dry-run` (with or without `--large`; not with `--contact`) writes nothing into THEME. It runs the fit into a scratch copy of THEME, then reads off the copy what the fit would change: the pictures it adds, the ones it replaces (bytes that differ; one drawn the same counts as unchanged), the pictures a rule named before and none names after (their files stay), and, for each rule file (a `.txt` or `.toml` file: `theme/art.txt`, `theme/made-from.txt`, `theme.toml`), its lines dropped and added. A rule names a picture when one of its words, cut at spaces, quotes, `=`, `,` and brackets, is the picture's path in the rule file's folder or in THEME. The text shows 40 lines a list and `--json` all of them, under `added`, `replaced`, `unnamed`, `rules` and `unchanged`, with the fit's own output under `fit`. Run it before a fit into a theme that already has pictures, so a change that reaches every pose is seen before it is written (`crates/gp-theme-cli/src/theme_fit_dry.rs`; test `theme_fit_dry::tests::a_dry_run_fit_says_what_it_would_change_and_writes_nothing`).

### Fitting a large-art theme

`gp theme fit GAME --sheets DIR -o THEME --large` fits the filled grids into a large-art theme folder instead: the one `gp theme look new` writes (`theme/look.txt`, `theme/art.txt`), the shape Turnips has. The code is `crates/gp-theme-cli/src/theme_fit_large.rs`.

| Step | What |
|---|---|
| Which pictures | Each cell's `pictures` from sheets.json (else the board's names, else the game's build, which needs the ROM): one new picture for each game picture the cell stands for |
| Background | As above: alpha, or a flood from the edges (over key-like pixels, with the key itself cleared anywhere, or over the edge's color). No color-distance key over the whole picture |
| Place | The figure's box is moved and scaled, one scale both ways, to the height of the original's body in that frame (the local part's `board_bodies` or `bodies`): it stands on the body's bottom, centered on its middle, and keeps the width to height the model drew, wider or slimmer than the original as it was drawn. Without a body (a digit) it keeps its place against the cell's box |
| Scale | To the game picture's size times the theme's `scale` (`--scale`, else art.txt's, else 2 for a board's 512 by 480 picture and 6 otherwise): a pixel is solid when half its area is figure and takes the figure's color that covers most of it (colors in the same step of 8 on every channel counted as one, their mean), so no backdrop color reaches an edge and a picture drawn on the theme's pixel grid comes back pixel for pixel, with no blur. Lone pixels are dropped. No glow or rim is added. `gp theme generate --enhance` asks for that grid where the words file's `[enhance] template` has `{grid}`: the picture's size in the theme's pixels and how many output pixels each is, from the piece sent, the model's output size and the theme's `scale` |
| Fit | `--fit model` (the default): each picture is kept as placed, its own edge pixels and proportions, and its match with the original's outline in its frame (the local part's `board_shapes` or `shapes`) is measured only: `outline` in the JSON by picture, and one under `--outline` (default 0.8) listed to make again. The owner chose this on 2026-11-29: the outline cut below gave black edges and stretching. `--fit outline` (or `--conform`) cuts to the outline as below. Each picture's way is written in made-from.txt as `fit model NAME...` or `fit outline NAME...`, so a pose fitted again with `--only CELL --fit outline` keeps the other poses' record |
| Outline | With `--fit outline`, each sprite picture is brought to the original's outline in its frame (the local part's `board_shapes` or `shapes`, the original's solid pixels, which `gp theme kit` writes): the figure is moved and scaled about the outline's bottom middle (0.8 to 1.25 times, up to two game pixels each way) to share the most pixels with it, only its pixels inside the outline are kept, and each inside pixel it left empty takes its nearest color. A figure's parts are cut to their outlines where the figure put them, never moved. A picture whose figure as fitted shared under `--outline` (default 0.8) of the pixels in it or the outline is listed to make again (`make_again` in the JSON); one with no outline in the local kit is kept as fitted and named. An image model takes the original as guidance, never as a mask, so a figure drawn from it rarely keeps its outline on its own |
| Make again | Either way, the pictures under `--outline`, and those failing a frame check (below), are kept in the sheets folder's `make-again.json` (`gp-make-again 1`: `least` and `pictures`, each `picture`, `sheet`, `cell` and `outline`; `make_again` in the JSON names the sheet and cell too). Each fit takes off the list every picture it measured and puts back those still under, so a picture that matches once fitted again is cleared and one this fit didn't measure stays; the file goes once nothing is on it. `gp theme generate GAME --sheets DIR --enhance --again` with no `--only` makes the cells on that list again, each once, with `--budget` as ever; `--only` still wins when given, and an empty or missing list is refused |
| Character | With `--character NAME` (a `[[art.cast]]` name, the case aside), only the cells of that character are fitted: those of its slot whose pose words start with its name, as `gp theme sheet` sorts them onto its sheets. Each board sprite is written as `sprite-ENTITY-CODE@BANK` in the character's colour bank: its `bank`, else the bank its frames show in most, `--bank N` overriding both. Every other cell and whole picture is left as it was; the output says the bank and where it came from. A character with no bank said or seen is refused, naming both ways to give it |
| Frame checks | Each picture fitted from a cell, as fitted and before the theme's own cuts (`crates/gp-theme-cli/src/theme_frame_checks.rs`): its outline match under `--outline`; key-colour (magenta) pixels left, a game pixel's worth or more; a light rim (15% of the band a game pixel wide along the figure's edge, inside the dark outline `--fit outline` draws, much lighter than the band just inside it; the picture's sides, where a part meets the next, are no edge); game pixels in colours the character's reference hasn't (the `--character` picture the cell's `CELL.enhanced.json` names: a part that changed colour, glasses added); and the picture at game size against the original's pens, from the ROM (pens left clear, drawn where the original is clear, or drawn unlike the rest of their pen: a part gone or added); and a white pocket (`pocket`: opaque near-white pixels in game pixels the original leaves clear and no path of clear game pixels joins to the sprite's sides, the model's backdrop left between an arm and the body, a quarter of a game pixel's area or more, white in the figure's own colours or not). The colour and pens checks need 3 game pixels and 4% of the figure to fail. Fit prints them, puts each picture that fails one on the make-again list above with what each check saw (`why`, as `CHECK: WHAT IT SAW`; `outline` is null for a picture with no outline in the local kit), so `--again` makes its cell again, and writes `theme/frame-checks.txt` |
| Rules | A picture in `theme/art/` and a `pic NAME art/NAME.png W H 0 0` line in `theme/art.txt` for each, at the game picture's own size and place; a line for a picture drawn now is written again where its old one was (under its `#+ when` and among the lines around it), and every other line stays where it is. Only a picture no line drew before goes at the end, under the `# Fitted by` note, which is written once at most. made-from.txt is merged the same way: a line the fit writes goes where the old line of its kind that named one of its pictures was (a cell fitted before under another colour bank keeps its own line), the rest at the end, and a `placed NAME with HELD...` line keeps its held pictures. A fit that draws what the theme draws changes neither file (GitHub issue 238) |
| Record | `theme/made-from.txt` (below), and `theme/frame-checks.txt` (in a theme built from its records, on its records once `gp theme build GAME THEME --take --write` takes them, [theme-build.md](formats/theme-build.md)): `gp-frame-checks 1`, then a line a picture, `NAME CELL SHA256` and `ok` or the failed checks by ` \| `, merged over the last fit's. `gp theme look check` warns of each picture that failed one while its file has that hash, and notes one changed since |

A board's screen is its sheet picture scaled whole to 512 by 480 times the scale, with nothing cleared. An NES stage is never a picture: it is left for `stage` lines, and the output says so.

`theme/made-from.txt` says where each picture came from, so `gp theme look check` can hold each `pic` line to the game frame it stands for:

```text
gp-made-from 1
sheets $GP_HOME/work/themes/neon/sheets/sheets.json
made-with Runway gen4_image_turbo gpt_image_2
cell sheet-02 B03 sprite-cab-4d sprite-cab-4e
picture screen-stage stage
hand counter-score-0
```

| Line | Meaning |
|---|---|
| `sheets PATH` | The sheets.json the cells are in, under `$GP_HOME` written so, naming no one's folders |
| `cell SHEET CELL NAME...` | The game pictures fitted from that cell |
| `picture ID NAME...` | The game pictures fitted from a whole picture of the sheets |
| `placed NAME...` | Pictures made for those game pictures some other way than `gp theme fit` (generated and placed by a script of your own, edited in a paint program), each at its own box. `hand` is read the same. One drawn from the fit's own file for its name is the pose's once the pose is fitted with `--only` (below) |
| `fit model\|outline NAME...` | How `gp theme fit --large` fitted those pictures (`--fit`): as the model drew them, or cut to the original's outline. No source of its own |
| `kept NAME (OWNER's; CELL shares it)` | A part of CELL that another pose owns, which CELL's fit left (below). No source of its own: the owner's `cell` line is it |
| `placed NAME with PICTURE...` | A fit's copy of a part beside another figure's own picture of NAME, held by this figure's pictures (a `#+ with` line). No source of its own |
| `not placed NAME (not PICTURE's figure)` | A name a fit made no copy under. No source of its own |
| `made-with TOOL...` | Each AI tool that made any of the theme's pictures or sound, by the words its README names it with; `made-with none` when none did. A fit keeps the line. `gp theme look check --ship` and `gp registry publish` hold the theme's README.md, or its row in the game's themes/README.md, to name each (below) |

What a fit of a pose writes and what it leaves (GitHub issue 239). A pose drawn whole from parts writes each of its parts unless one of these holds, and then the theme's picture stays as it was:

- art.txt draws the part from a file of the theme's own, any file but the fit's own for that name (`art/NAME.png`, `art/NAME-bankK.png` for `NAME@K`): a picture placed by hand, or one a record builds.
- Another pose owns the part, the first of the sheets' poses whose cells show it: only that pose's fit writes it (a `kept NAME (OWNER's; CELL shares it)` line). When the pose draws the part beside parts of its own that the owner's cell doesn't list, its picture of the part is written held to those by a line of its own, `#+ with THOSE pic NAME art/NAME-with-FIRST.png`, with a `placed NAME with THOSE` line, so the game draws each pose's part beside that pose's other parts (GitHub issue 218: Last Call's alien Q03, e2@3 beside e6@3, was drawn as Q02's half of e2@3 beside its own e6@3, split down the middle). An earlier line holding NAME to those pictures alone (a fix by hand) is written again in its place. A line that holds NAME to one of them and to other pictures too (the owner's line, held to every guest's body) is not stood beside: the part stays the owner's and the fit says why, since which of two such lines the game draws is not the fit's to say (Q01's e3@3 beside the hand 24@3, held so by B01's line; that line is the theme's to change). Tests: `theme_board_kit::tests::a_part_two_poses_of_one_figure_share_is_held_to_each_poses_own_parts` and `a_shared_part_held_by_a_broader_line_stays_the_owners`.
- art.txt has no `pic` line for it, only `also` lines laid over the game's own picture.
- In a fit with no `--only`, art.txt draws the part from the fit's own file and no `cell` line names it: a recolour a script wrote under the fit's file name, or a cut written there, both `placed`. A fit with `--only CELL`, as APPROVE and `gp theme refit` run it, writes such a part from the pose's picture, gives it the pose's `cell` and `fit` lines and takes it off its `placed` line: an approval is the owner's word on the pose's pictures and wins over a recolour. Six approved poses of Last Call kept a script's recolours of their other bank because of this, and nothing said so.

A picture of a pose's cell drawn whole keeps the first and the last of these rules (GitHub issue 231): Last Call draws its tap's `sprite-tap-09` from `art/obj/tap-09.png`, which the record tap builds, and an approval of AV02 had put the fit's `pic` line in the page's copy while the landed patch kept the theme's, so the page drew the new tap standing and the old one pulled. Such a picture is always named not written, with `changes nothing the game draws there` for a file of the theme's own, and the fit's own file, when an earlier fit left it and no line draws it, is written again as a file only, as a part's is. A fit names every part it left, the cell, the picture and why: in its report (`warning: N pictures of the poses fitted now not written`) and as `not_written` in its JSON. `gp theme pose approve` prints them under the pose's line (`approved, but the fit did not write N of its pictures`), with a count at the end, and the approval stands; `gp theme refit` gives the fit's reason in its list (`stayed FILE WxH pose CELL: its pose was fitted and its fit did not write this file: WHY`) and in its output. A file the fit did write, with the bytes the theme had, is `stayed FILE WxH pose CELL: its pose was fitted and its fit wrote the same picture` (the fit's JSON lists every file it wrote as `written`). Tests: `theme_board_kit::tests::an_approved_poses_parts_are_fitted_over_a_recolour_placed_under_the_fits_file`, `theme_board_kit::tests::a_hand_placed_part_with_a_file_of_its_own_stays_and_the_fit_says_so`, `theme_refit::tests::a_recolour_under_the_fits_file_is_fitted_and_a_picture_of_the_themes_own_is_said`, `theme_refit::tests::a_whole_pictures_fit_keeps_the_themes_own_file_and_line` and `theme_pose_approve::tests::an_approval_whose_fit_left_a_picture_says_so`.

`gp theme look check` holds made-from.txt to the poses too (the rest of GitHub issue 239): when the sheets.json its `sheets` line names is in a run folder (`RUN/sheets/sheets.json`), every approved pose of that run whose pictures, a one-picture cell's or each part of a figure in its bank (`NAME@K`), no `cell` line names is a warning, with the pose, each picture and what made-from.txt says of it (`placed`, `picture ID`, or not in it), since the theme may not draw what was approved for it; `gp theme refit GAME THEME --only CELL` fits them and says why one is left. On Last Call's theme of 2026-12-08 it names 21 poses: the bonus objects A02 to A07, whose pictures are placed or not in made-from.txt, and guests' parts such as DZ02's `sprite-customer-d8@0`, placed by a recolour. Test: `theme_look::tests::each_pic_line_says_which_cell_or_placing_it_came_from`.

`gp theme look check THEME --game GAME --ship` also checks the theme is ready to publish from the games repo, the last step of the theme-generation skill: it is in `GAME/themes/NAME` of the games checkout and is not a git repository of its own (a theme is a folder of the games repo, never a repo per theme); `GAME/themes/README.md` has a table row naming its folder (`` `NAME/` ``) or its package; theme/made-from.txt has a `made-with` line and each tool it names is in the theme's README.md or that row; and every picture and sound in the folder is kept in Git LFS by the repo's `.gitattributes` (as `git check-attr filter` reads it) and is its own bytes on disk, not an LFS pointer. `gp registry publish` runs the same check on a theme folder in a game's themes/ folder and publishes nothing while it finds a problem; a theme anywhere else (someone's own, to host) isn't held to it. Tests: `theme_look::ship::tests`.

The owner's rule (2026-11-16): a theme is a frame-accurate skin of the game, made with gp's own theme commands. Each game picture gets one new picture tied to it by the sheet's record, and every stage and room of the original is kept to its layout. When a command comes up short for a game, the command is fixed in gameprinter. A script of the maker's own does not stand in for it.

`gp theme look check` refuses a theme whose `pic` lines aren't all in this record, and, where the sheets.json is on the machine, one whose cell doesn't stand for the game picture it is given (the paired-in-number-order mistake). It also refuses each sprite pose whose bottom stands off the original's by more than `[tolerance]` `feet` and `size` together (5 game pixels), and warns of one off by more than `feet` (1) or wider, taller or off its middle by more than `size` (4) or `edge` (2), since large art draws its own figure (the owner kept Turnips' figures, 2026-11-16); an original bigger than 64 game pixels on a side is a scene and isn't measured; and, for a game drawn by its board, each screen or seen name with no `pic` line (site docs, themes.md, "Check it"; tests `theme_look::tests::each_pic_line_says_which_cell_or_placing_it_came_from`, `a_pose_off_the_originals_bottom_is_refused_and_its_shape_warned`, `a_board_picture_the_game_shows_with_nothing_drawn_is_refused`). A fit again keeps the lines for game pictures it didn't draw this time. Tests: `theme_fit_large::tests` (a made-up figure filling a body at scale 2 with no key color at its edge, the half-area rule, the record's `$GP_HOME`).

### A theme at another scale

`gp theme refit GAME THEME --scale N -o FOLDER` makes a theme again at another scale into another folder, from what its run keeps (GitHub issue 228). `gp theme fit --large --scale N` fits at any scale, and it leaves every approved pose as it is, so on a theme whose poses are approved it has nothing to fit. An approval fits its pose before it marks it approved, and the refit does that fit again for each approved pose. The code is `crates/gp-theme-cli/src/theme_refit.rs`.

```sh
gp theme refit tapper last-call --scale 8 -o ~/.gameprinter/work/themes/last-call-8x --dry-run
gp theme refit tapper last-call --scale 8 -o ~/.gameprinter/work/themes/last-call-8x
```

| Step | What |
|---|---|
| Reads | The run folder (`$GP_HOME/work/theme-runs/GAME/THEME`, or `--run`), the theme's folder (the copy approvals fit into, `$GP_HOME/work/themes/THEME`, or `--theme-dir`) and the theme's source folder for its element records (`GAME/themes/THEME-src`, or `--src`). None of them is written: no pose record, sheet, picture or line of theirs changes |
| Refuses | With nothing written: FOLDER is the folder approvals write to; FOLDER is inside the run, the theme or the source folder, or holds one of them; FOLDER has files in it; a scale that is not 1 to 16 |
| Copy | The theme's folder is copied whole into FOLDER, and `theme/art.txt` gets `scale N`. The scale the page draws the theme at when none is picked stays what it was: a theme with no `#+ draw_scale` line that is made larger gets one saying the scale it had, so the larger scale is a pick on the Scale line (take the line out to draw at N with no pick); a line no larger than N stays; one larger than N goes. The rooms keep their own `stage` scale: the page draws sprites at one scale over rooms at another, since sizes and places are in sixteenths of a game pixel |
| Poses | Each approved pose's picked picture is pasted into its cell of a sheet in a temporary folder, as APPROVE pastes it into the run's, and fitted into FOLDER with `--only CELL` at the scale, which writes the pose's lines of art.txt and made-from.txt in their places ("Fitting a large-art theme", Rules), so a refit at the theme's own scale that gives the same pictures leaves both files byte for byte. The poses go in the order they were approved. A pose's colour bank is the one the theme's record (`made-from.txt`, the cell's last line) has its pictures under, so the file names and `pic` lines are the theme's; a pose the record says nothing of takes the bank APPROVE would give it |
| Detail | A sheet drawn at fewer pixels a game pixel than N is made larger by a whole number in the temporary copy (its size, its scale and its cells' places), so a picked picture larger than its cell keeps its detail. The run's sheets are not changed |
| Own files | A game picture the theme draws from a file of its own (placed by hand, or built by a record after its pose was approved) keeps that file and its line: the fit's line for it is put back as the theme's |
| Elements | A record is built again at N over the theme's scale when its source is a prompt's kept result, it has no script step, every line it feeds is a sprite's (`pic`, `also`, `timed`, `#+ with`, `#+ on`, `#+ when`), its steps are `key`, `cut`, `scale`, `fit_box`, `pad`, `flip` and `recolor` with one that sets a size, each size times N over the scale is a whole number, and the picture each sizing step takes is not smaller both ways than what it makes. Its sizes, a pad's place and a nudge grow by that ratio. No script is run and no call to a model is made |
| Stays | Every other picture is as the theme had it: a room's piece, a picture a script step makes, a picture of a pose that is not approved, a picture no line draws |
| List | `FOLDER/refit.txt` (`gp-refit 1`): a line a picture, `fitted FILE WxH`, `built FILE WxH element ID`, `stayed FILE WxH WHY`, `removed FILE WHY`, and `pose CELL not fitted: WHY` for an approved pose that gave nothing. A picture a pose's fit named and left says the fit's own reason ("Fitting a large-art theme": what a fit of a pose writes and what it leaves), and the output lists each with a warning. The command prints the counts and how many pictures stayed for each kind of reason |
| Checks | The frame checks of the fits (`theme/frame-checks.txt`) counted against the theme's, with each picture that fails now and did not; `gp theme look check` on the theme as it was and on FOLDER, with the board pictures each draws, each finding of a kind the theme does not have, and each of the theme's own kinds said with other counts or names; and the `pic` lines FOLDER has that the theme has none for, and the other way round |

`--dry-run` lists each approved pose with its picture's sha256 and its bank, the records that would be built again, and writes nothing.

`--only CELL,...` fits those approved poses alone; every other pose keeps the pictures the theme has, and the list says so for each (`its pose is approved and --only did not name it`). A name that is no approved pose of the run is refused with nothing written. With the theme's own scale the command is how poses approved before a change to the paste or the fit are brought through it again: `fitted` in the list is each picture whose bytes changed, so a refit by the build that made the theme lists none. A recolour of a pose for another bank that the theme's own script makes from the fitted picture is not one of the pose's pictures: it stays as copied, and the theme's script makes it again. Once that bank has an approved pose of its own (a cell whose pictures are `NAME@K`), the recolour is that pose's picture and the pose's fit writes it.

What it leaves for later: a picture a script step makes (the script counts in its own pixels), a room and its pieces, and a pose that is not approved. Each is in the list with its reason. A FOLDER under `$GP_HOME/work/themes/` is in the page's PICTURES picker by its folder's name on the next load, with no publish (`screen.html?pictures=NAME&view=solo`): the page finds the theme copies again on every request. A FOLDER anywhere else is staged with `gp theme look stage`, which puts it under its package's name, the theme's own, in place of the theme's copy until `--off`.

An approval made after the theme is at the new scale fits at it: APPROVE and `gp theme pose approve` run the fit with no `--scale`, and the fit reads the `scale` line of the theme it writes. Where the pose's sheet is drawn at fewer pixels a game pixel than the theme, the approval fits from a larger copy of that sheet in a temporary folder with the candidate pasted whole (`theme_refit::sheets_at_scale`), as the refit does, so the picture keeps its detail. The run's own sheet still gets the candidate at the sheet's size, the theme's record still names the run's sheets, and the run keeps the make-again list.

The tests are `theme_refit::tests`: a made-up run whose two approved poses are fitted under their banks at scale 4 with the run, the theme and its source byte for byte as they were, a pose that is not approved, each refusal, the dry run, a record's sizes, and an approval's fit of a pose from a sheet at 1 into a theme at 4.

### A picture's format

A theme's pictures are PNG, or lossy WebP with the alpha kept exactly. Sprites stay PNG. Whole-frame photos don't fit a browser as PNG: a clip of 12 pictures at 456 by 800 measured 2.9 MB as PNG and 87 KB as WebP at quality 80, so a theme of photos keeps WebP (GitHub issue 379).

| Setting in `prompts/theme.toml` | What |
|---|---|
| `picture_format` | `png` or `webp`. Where it says none: `webp` for a theme whose `picture` is `photo`, `png` for any other |
| `picture_quality` | The quality a WebP is written at, 0 to 100. Where it says none: 80 |

`gp theme pose clip` and `gp theme actor new` write the theme's format, and art.txt and the records name the file as written (`art/clips/CLIP/01.webp`). A pose made again keeps the file it has. A WebP is written by `cwebp` (libwebp's tools: `brew install webp`, `apt install webp`), so a theme that keeps WebP needs it to write a picture; reading needs nothing.

Every reader tells the two apart by the file's first bytes, not its name: `gp theme build --check` and its size rule, `gp theme look check`, the tools' painter, the page, the pending page and its clip player. Both painters decode a WebP to the same pixels (`gp_theme::pix::Rgba::from_webp` gives libwebp's own), so the two-painter tolerance holds for it as for a PNG: the kept case is 1 of 255 apart at most (`scripts/web/page/painters.test.mjs`).

`gp theme build GAME THEME --convert webp` writes the pictures art.txt draws again as WebP, and `--convert png` as PNG. Without `--write` it lists each file's size before and after and the total. `--quality N` is the quality for this run.

```sh
gp theme build rooftop chalk --convert webp
gp theme build rooftop chalk --convert webp --quality 75 --write
```

| Rule | What |
|---|---|
| Names | Each file's new name is put in art.txt and in the records of the theme's source folder that say it, so `--check` passes after |
| From a PNG only | A picture that is already a lossy WebP is never made again from itself: it would lose twice. With nothing else to convert, or to PNG, the command is refused and says so |
| Hashes | A picture whose sha256 a record keeps (an element's outputs) is left and listed: the hash is of the file as it was written. So is one whose sha256 the run's records keep (`NAME-src/pose-run`: a clip made from a still names the theme's picture of it), which for a still with no approved candidate is the only lossless copy of what a call was sent |

The code is `crates/gp-theme-cli/src/theme_build/convert.rs` and `gp_mcp::layers::Theme`; the test is `theme_build::tests::a_theme_converted_to_webp_checks_and_paints_and_is_not_converted_twice`.

### A theme of thousands of pictures

An actor that dances a routine has a clip for every move ([moves](moves.md), "A routine in a game"), and a routine has up to nine actors. A page holds a picture decoded, 4 bytes a pixel whatever its file's size, so what such a theme costs a page is memory first, then requests (GitHub issue 448). Measured on a built page in Chrome on a laptop, served from the same machine: a theme of one actor with 23 clips of 118 pictures each, 2,714 pictures of about 640 by 840 (24 a second), and the same for nine actors, 24,426 pictures. Memory is what the browser's processes hold over an empty browser.

| One actor | Requests | MB loaded | First play | Memory |
|---|---|---|---|---|
| PNG, read whole as the theme loads (before) | 2,753 | 992 | 1.8 s | 6.4 GB |
| WebP at quality 80, read whole (before) | 2,753 | 105 | 1.2 s | 5.8 GB |
| 12 pictures a second | 1,396 | 57 | 0.8 s | 3.0 GB |
| and made at half size | 1,396 | 30 | 0.6 s | 1.0 GB |
| read apart, nothing else changed | 157 to first play, 118 a turn | 12.9, then 4 a turn | 0.4 s | 1.1 GB |
| 12 a second, half size, read apart | 98 to first play, 59 a turn | 9.6, then 1 a turn | 0.4 s | 0.6 GB |

| Nine actors, WebP, a sequence held decoded | Requests | MB loaded | First play | Memory | Played |
|---|---|---|---|---|---|
| Read apart, nothing else changed (24 a second) | 2,179, then 1,062 a turn | 85, then 38 a turn | 4.4 s | 7.2 to 8.7 GB | 60 a second, one frame of 50 ms |
| 12 a second, read apart | 1,117, then 531 a turn | 47, then 19 a turn | 1.5 s | 3.6 to 4.7 GB | 60 a second |
| 12 a second, a front row of three at half size and a back row of six at a quarter, read whole | 12,268 | 130 | 3.9 s | 3.9 GB | 60 a second |
| The same, read apart | 1,116, then 531 a turn | 20, then 5 a turn | 1.3 s | 0.8 GB rising to 2.2 GB | 60 a second, no frame over 17 ms, no sequence late |
| The same, read apart from packs | 64, then 9 a turn | 14, then 5 a turn | 1.2 s | 0.8 GB rising to 2.1 GB | 60 a second, no frame over 17 ms, no sequence late |

A turn here is 4.9 s. Over a link 40 ms and 20 Mbit a second away with six connections (Chrome's throttle), the nine actors read apart picture by picture had 73 sequences come later than the frame that drew them in 45 s. Read from packs over the same link none came late.

In those rows a sequence read was held decoded, all its pictures. Half the pictures a second showed as a lower frame rate, so the clips stay at 24, and at 24 two turns held decoded were up to 976 MB. A sequence is now held as its files, and only the picture a frame draws and the eight after it are decoded ([mechanic-page.md](mechanic-page.md)). The nine actors at 24 pictures a second (24,426 pictures), the front row at half size and the back row at a quarter, read apart from packs, over the 113 s routine:

| Nine actors, 24 a second | Requests | MB loaded | First play | Pictures decoded | Browser memory (resident) | Browser memory (footprint) | Played |
|---|---|---|---|---|---|---|---|
| Sequences held decoded (before) | 52, then 9 a turn | 20, then 10 a turn | 6.9 s | up to 976 MB | 1.3 GB rising to 3.6 GB | 1.9 to 2.1 GB | 60 a second, no frame over 17 ms, none late |
| Sequences held as files (now) | 52, then 9 a turn | 20, then 10 a turn | 0.6 s | up to 80 MB, and 32 MB of files | 0.5 GB rising to 0.9 GB | 1.0 to 1.2 GB, 0.4 GB once the routine has ended | 60 a second, no frame over 17 ms, none late |
| The same game with a theme of a few pictures | 42 | 8.6 | 0.3 s | none | 0.3 GB | 0.1 GB | 60 a second |

Resident memory is what `ps` counts and macOS gives little of it back while nothing else asks for it; the footprint is what macOS counts against the browser (`footprint`). Of the 6.3 s the first play lost, 1.6 were the first sequences decoded whole, and 2.5 in the page and 2.3 in the game's module were each of 24,000 art files looked for in a list. Over the throttled link the first play is at 9.4 s (20 MB at 20 Mbit a second) and one sequence of 127 came late.

What is left is the browser's own. With no sequence read at all the page stays at 0.3 GB, and reading the packs with nothing decoded takes it to 0.8 GB resident: a pack let go is given back when the browser collects, not when the page lets go. Drawing adds 0.6 GB of footprint within ten seconds that then stays level, which is taken to be the browser's cache of pictures drawn (not looked into). One large picture a sequence, drawn by parts, would not be less: at 24 a second two turns of them are 570 MB decoded before the browser's copy for the screen.

What a theme or a game turns on:

| What | Where | What it does |
|---|---|---|
| WebP | `picture_format` ("A picture's format", above); `gp theme build GAME THEME --convert webp --write` | A tenth of the bytes here |
| Pictures no larger than they are drawn | `#+ made_at PERCENT ENTITY [NAME...]` in art.txt, then `gp theme build GAME THEME --resize --write` ([theme-build.md](formats/theme-build.md)) | A sequence a camera only ever draws at half size, made at 50, is a quarter of the pixels to decode and about half the bytes. Make them smaller before `--convert webp` |
| Sequences read when shown | Nothing to set: a look whose `#+ play` pictures would hold more than 256 MB decoded is read a sequence at a time, held as its files and decoded a few pictures ahead ([mechanic-page.md](mechanic-page.md), "A theme whose sequences' pictures"). The game's hook says what is coming (`Ext::plays_ahead`, [modules.md](modules.md), "Sequences ahead"); `gp_sim::routine::Actor` is where a routine's turns are known | The page holds the files of the turn that is on and the next, never the theme. Without the hook's word a sequence is read on the frame that first draws it, and the body shows nothing of it until it has come |
| A sequence in one file | `gp theme build GAME THEME --pack --write` ([theme-build.md](formats/theme-build.md)) | One request a sequence in place of one a picture: what a host that is not this machine needs. Write the packs last, after the pictures are as they stay. `gp theme look play`, the page a game is built and shared with and a registry carry them as any file of the theme |
| Fewer pictures a second | A clip's `rate` or `count` (`gp theme pose clip --rate 12`, a set's `rate`, `gp theme actor moves recut --rate 12`; "A pose's clip from a video") | Half the pictures is half the bytes a turn. It shows: a clip at 12 looks slower than one at 24. For a link too slow for the bytes, not for memory |

At 24 pictures a second a turn of nine actors is 10 MB in 4.9 s, 16 Mbit a second: a slower link falls behind, and then smaller pictures or fewer a second are what is left.

### An item held in a figure

A board often draws an item and the figure holding it as one sprite, and the same item in several (a mug in a hand and at a mouth, a lever in each pose of a pull). `gp theme look item THEME --game GAME --sprite NAME[:DX,DY]...` draws the theme's one approved picture of the item into each of them, where a theme would otherwise need a script of its own. The code is `crates/gp-theme-cli/src/theme_look_item.rs`.

| Step | What |
|---|---|
| Shared part | The pixels each sprite named draws with the same pen at the same place, read from your romset, with their box and pens. `NAME:DX,DY` says the sprite's cell sits DX right and DY down of the first's, for an item the board cuts at another place in another cell. It prints the part as rows of `#` and `.`, and each sprite's own pixels in its box (a hand, an outline) with their pens |
| Left out | With `--item ART` (the picture's path under `theme/`): `#+ recolor NAME box=... P=-` lines leave the item's pens out of each sprite. A pen none of the sprite's own pixels in the box use is left out over the whole box; one they use is left out in boxes along the rows that pass round them, so every pixel of the item goes and none of the sprite's own |
| Drawn | `also NAME ART W H DX DY` draws the item over the sprite at the shared part's box (`--size WxH` and `--at DX,DY` from its corner for a picture of another size). Where the sprite's own pixels lie inside the box, they stand in front: the item is drawn from a copy beside it, `STEM-NAME.png`, with a hole there |
| Written | The lines go in `theme/art.txt` under the line `# item ART (gp theme look item): ...`, in place of the lines written before for the same ART, else at the end; the rules are read back as the page reads them before anything is written. `--dry-run` says what it would write |

`gp theme fit --large --bank` then keeps, in a figure's picture, only the pixels of the pens these lines keep, as for any part the theme draws partly, and `gp theme look coverage` no longer lists the sprites as drawn in part. Tests: `theme_look_item::tests` (three made-up sprites sharing a 3 by 3 patch, one at another offset: the patch found, each sprite's lines leaving out the patch and keeping the rest, and coverage listing none; a sprite's own pixel of an item pen in the box kept, with the item's hole over it).

### Cutting a returned picture

A picture made for one game picture of a large-art theme (a model's answer to a prompt of your own, not a cell of `gp theme sheet`) is cut with `gp theme look cut IMAGE OUT.png --size WxH`, the same steps for every picture in place of a script each. The code is `crates/gp-theme-cli/src/theme_look_cut.rs`.

| Step | What |
|---|---|
| Backdrop | As fit's: alpha, a flood from the edges over the key colors (magenta) with the key itself cleared wherever it is, or a flood from the edges over the edge's most common color, so a white inside the object stays. `--key COLOR` (RRGGBB, `white`, `magenta`) clears every pixel near that color, inside the object too |
| Rim | An object pixel beside the cleared backdrop that is a mix of its neighbour's color and the backdrop's is cleared too, up to three pixels deep |
| Objects | The 8-connected parts left; a part under a fiftieth of the largest is a speck and dropped. `--each` cuts each part of a sheet as an object of its own, in reading order (rows top to bottom, each left to right), into `STEM-N.png` beside OUT, or `NAME.png` when `--for` names each |
| Mirror, lean | `--flip` mirrors left to right; `--lean K` moves each row K pixels right of the row below it (negative: left), the bottom row kept |
| Shrink | One scale both ways to fit the size, standing on the bottom, centered, by fit's area averaging: a pixel is solid when half its area is the object and takes the mean of the object's pixels only. Lone pixels are dropped |
| Record | `placed NAME...` in the theme's `theme/made-from.txt` (the nearest folder above OUT holding art.txt, or `--theme`), NAME the file's stem or `--for`'s; a name on another line is taken off it |

It writes no `pic` line: add the picture's line to `theme/art.txt` at the box it stands in. Tests: `theme_look_cut::tests` (a flat backdrop of white, magenta or a `--key` cut to its size with no rim of it, a sheet's objects in reading order and their record, flip and lean).

A background or an item of an arcade room (a counter, a door, a wall) is a stage piece, and `gp theme look cut IMAGE --piece NAME --theme DIR` cuts it as one (row cut-writes-stage-piece). The picture goes to the file the piece's `stage_piece NAME FILE W H` line names, else `theme/pieces/NAME.png` (or OUT, inside the theme), and the line is set to that file and the size: replaced where it is, else added after the last `stage_piece` line, else after the `stage` line, which it needs. The size is `--size`, else `--class SCREEN:CLASS --game GAME [--rom ROM]`'s, else the line's own `W H`. `--class` sizes the piece by the box of that class's largest group of cells on that screen (cells side by side or one above the other, as `room_box` and `room_run` take them), the theme's `#+ room` rules sorting your own lift's cells as `gp theme look cells` prints them, in stage pixels: cells times a cell's board pixels times the `stage` line's scale; the words say which group it took and the sizes of the others. Nothing goes in `made-from.txt`: the line is the piece's record. `--dry-run`, with or without `--piece`, says each file it would write, its size and the line, and writes nothing. Tests: `theme_look_cut::tests::a_class_sizes_its_piece_by_its_largest_group_box_in_stage_pixels` and `a_piece_cut_says_what_it_would_write_then_writes_the_piece_and_its_line`.

## Sound roles

A model names its game's sound requests as sound roles (core `present.sound_roles`): each a counter holding the request, a mask or a value, whether the request is held (a tune the game keeps set) or taken each frame, and whether it loops. Donkey Kong's are the driver's request bytes $FC to $FF:

| Role | Request | Kind |
|---|---|---|
| title_tune, game_start, stage_intro, clear, pause | $FD bits 7, 0, 3, 1, 6 | music |
| stage_music, hammer_music, hurry_music | $FC = $02, $40, $20, held | music, loops |
| jump_over | $FD bit 5 | sfx |
| walk, jump, smash, death | $FF bits 3, 2, 1, 0 | sfx |
| thump | $FE bit 7 | sfx |

Every role can be a `.tune`, a template's only sound format (it holds text only): Donkey Kong's paper theme has a `.tune` for all 14, which the test `theme_paper::tests::every_sound_role_is_a_tune` holds. Music is notes; a short effect can be notes or an effect by parameters in sfxr's manner (`sfx zap 0.5 wave=square freq=C6 slide=-36 decay=12`, docs/formats/theme.md, "Sound replacements"), so a jump's rising sweep or a thud's filtered noise is a line of numbers in the theme rather than a recording. Runway's sound effect model gives WAV files only, which a template can't hold and the melody check reads poorly (`asset-generation.md`, section 4).

## The paper painter

`gp theme paint` paints from the kit. For a game drawn from tiles whose levels are update strings (Donkey Kong), it draws each sprite frame by its role and description words (a figure for the hero, a brute for a large enemy, a paper roll for a small one, a flame, a drum, a mallet, a small teal robot, its arms waving in turn, for a character the hero doesn't fight), cuts it into the game's tiles, and colors each role's tones with palette rules; it draws each stage from the level's ground and ladder boxes as kraft strips and paper rungs, and the other cells the stage draws by their shape: a block two by two or more as a paper card, a row of three or more as a strip, a column of two or more as a ladder, and a lone cell (a slope's step, a ladder's end, a stray) not at all. The score display gets its words in its own font, a thin frame where the game's own marks box a number in, and nothing for a label it can't read. A box of numbers in one row gets its labels set apart, as Donkey Kong's status box sets M, BONUS and L apart: each label over its number, a line between neighbours and a frame round the box. A row is such a box when two or more of its numbers each follow a one-letter label on the same row (the label moves up; before, Rivet Rodeo's paper HUD read L2B4900N1), or when the game's own marks cover the cells over a number (a word it draws as a picture, Donkey Kong's BONUS). A letter is spelled out as its counter's name when the name starts with it, is one plain word and fits over the number (B over `bonus` reads BONUS). A title screen gets the theme's own title (`--logo`, or `--logo-file` for a name kept in one file, as Rivet Rodeo's is in scripts/rivet-rodeo/title.txt) in the theme's font at twice the menu's size, one color with a one-pixel shadow (larger, deeper-shadowed letters were hard to read, the user said of Rivet Rodeo's page on 2026-11-03), the menu (the longest run of evenly spaced lines the game's font reads), and the theme's credit line (`--credit`, default MADE WITH GAME PRINTER) in place of the game's own words (a maker's or a country's line); every line it can't read is left out. Rivet Rodeo's paper theme says RIVET RODEO (scripts/rivet-rodeo/title.txt, since 2026-11-04). Donkey Kong's and Original Edition's said RIVET RODEO, the logo they were painted with; since 2026-11-04 they say the painter's default, PAPER PLAY. The game's own name, DONKEY KONG, is refused there by the originality check's names (a theme painted with it read "DONKEY KONG" and was refused). The hero and a big foe wear a cowboy hat in every frame (`hat`: a dark crown pinched at the top, a light band and a brim with its tips turned up), drawn inside the figure's box, so the geometry is the same; the user asked for it on 2026-11-04. Rivet Rodeo's paper is painted with it, and Donkey Kong's and Original Edition's since 2026-11-04, when the coordinator made Donkey Kong's paper (drawn over the real 25m from a visitor's ROM) the main paper theme. The two were painted by the same command and were the same in the files they shared; since 2026-11-04 they are one theme, painted from Original Edition with `gp theme paint templates/donkey-kong-oe -o templates/donkey-kong-oe/themes/paper --for donkey_kong`, which writes `for = ["donkey_kong_oe", "donkey_kong"]`. Every `.pix` and `.tune` it wrote was byte for byte the files of both folders before. `--for MODEL` (repeatable) adds a model to `for` after the painted one; paint the model with the most slots, since a model passes over a restyle of a slot it lacks. Each sound role gets a tune from its kind and words, its melody from a pentatonic scale picked by a hash of the role's name. The font's letters and signs are drawn in its own font too, so text screens read in it. The font (`theme_paper::glyph`) is our own, drawn in code and CC0 like the theme: a narrow face, most glyphs 4 dots wide (M, V, W, X and Y take 5) and 7 tall, each centered in its 8 by 8 cell, set proportionally in a line (a glyph's width and a dot) and centered on the cells the game's font drew the line in. Until 2026-11-03 it was a 5 by 7 face of the common LCD kind, the same that Rivet Rodeo's own pictures draw (scripts/rivet-rodeo/art.py), so the originality check refused Rivet Rodeo's paper font at 0.967 against its own art; Donkey Kong's font was never its source (0.556 against it). The digits now score 0.383 against Donkey Kong's lifted font, 0.371 against Super Mario Bros.', 0.492 against Rivet Rodeo's and 0.488 against Moss Hop's (refused at 0.75), and every glyph reads as itself at 1x and 2x (`the_theme_font_reads_as_itself`). A game whose levels are built from objects (Super Mario Bros.' area objects) has no stage picture to paint; its level tiles are painted metatile by metatile from each metatile's item role (ground as a kraft block, a platform as a strip, a block the hero hits as a card with a mark, a pickup as a disc, a goal as a post, water as waves, scenery as a few paper specks), colored by a lightness ramp per role so every area's palette gets paper, and its entities get a sprite per role. The score display drops a word of the game's title (Super Mario Bros.' MARIO), as the kit drops names. A game it can't draw either way gets a sprite per entity role and a cell per metatile role, as Moss Hop's paper does.

Since 2026-11-05 (Donkey Kong's 75m on the public page), a character the hero doesn't fight whose description says platform is a card plank filling its box, not a robot (75m's elevator platforms), and an enemy whose description says spring is a paper coil between two plates, as tall as its box, so a pressed frame is squat. A slot whose frames are all another slot's (the same tiles at the same places) is painted once, in the slot with the most frames (`same_frames_as`): 75m's big foe shows three of 25m's big foe's poses from the same tiles, and painted again in a box of its own frames it drew over 25m's tiles in other poses. The stage picture paints a thing on its own as a gem standing on the bottom of its block: the drawn cells of one palette block (two by two cells, aligned, as the console's attributes give a palette) in a palette none of the boxes' cells use, two or more of them, with no drawn cell of that palette just outside the block. These are Donkey Kong's prizes on 50m, 75m and 100m; a ladder in such a palette runs on out of its block, and 25m's oil drum is in the ground's palette, so it stays a card. On 75m before this, the umbrella was a blank card and the purse two cells of ladder. Checked on 2026-11-05 with `gp theme check --original` on JU and Original Edition: 0 refused; the platform scores 0.416 on art and 0.619 on shape, the spring 0.286 and 0.563, the 75m stage 0.172 and 0.206. The 75m stage has 6 geometry flags: the columns' bottom ends stand up to 24 px over floor 0 under them (as the original's column ends do; a fall there is a death), and three short floors' top edges are 6 to 8 px off on 1 to 4 columns.

### Pose pins

Frames that share tiles are painted as one group, in one pose, in the box of the original's bodies in its frames, and painted the same both ways when one of its frames is mirrored. Until 2026-11-07 the pose was the group's first frame's place in the slot's frame list, so a frame the base gained (Donkey Kong: Original Edition's mirrored walk and hammer poses) moved every pose after it, and a mirrored copy of a pose changed its box and its symmetry: Rivet Rodeo's hero walked, played and jumped in other poses with nothing about him changed. Now each group's pose, box and mirroring are pinned in `poses.toml` beside the theme's theme.toml, by the tiles its first frame shows. A paint reads the pins first; a group they name keeps them, and one they don't is painted as before and pinned. Change a pose number there to repaint that group in another pose. Rivet Rodeo's pins are the numbers its paper theme had at cb650de3: the current painter, run on that commit's template, paints its sprite sheet byte for byte and wrote them.

The same day: a frame drawn only from other frames' tiles at other places (OE's hero walking off a girder's end, from tiles 2, 4, 3 and 5) joins no group and isn't painted, and neither is a frame an earlier painted slot shows (OE's 100m fires on the barrels' tiles) or, in a group painted one way, a mirrored copy of a plain frame. One HUD cell drawn by two fields (OE's `bonus` and `hud_bonus`) gets one label, the always-drawn field's. Frames that are rows of one figure (OE's thrower going up with Pauline, five bodies of six sprites) are painted whole and cut back into rows. And a character the hero doesn't fight that is a large foe's size, or such a figure as wide as one, is painted as that foe (its shape, and its colors' tones under its own role's rule): the thrower going up is the red thrower.

## Slot names

`gp theme check` refuses a restyle whose slot or entry is in no model the theme is for, and names the nearest real one, since a runtime would pass over it with no word ([the theme format](formats/theme.md#slot-names)). A theme for both Donkey Kong versions (`for = ["donkey_kong", "donkey_kong_oe"]`) may fill Original Edition's extra slots, such as `title_tiles` and `stage_screens_50m`: on JU each gets a note that JU passes over it, and the check passes. Original Edition's paper theme with `for` set to both models, checked on JU on 2026-11-04, gave 7 restyles, 0 refused and 2 notes; every template's own themes pass (`theme_slots::tests::every_templates_themes_pass`). It is now the shared paper theme, and `gp theme check` on it gives the same on each model: 7 restyles, 0 refused, 2 notes (`title_tiles` and `stage_screens_50m` only in donkey_kong_oe); readability ok on JU and warn on Original Edition, geometry 3 flags and 0 refused on each, as before (1 since 2026-11-05, the oil drum's; "Gameplay geometry", above).

## The poses a machine's states set

An entity's slot lists, after its own sprite and its clips, every picture its machine's states give it by their `set` (GitHub issue 373): `state.NAME` is the sprite the state sets and `state.NAME.clipI.J` a frame of its clips. They are the frames `gp_mcp::sprite_set::frames` lists for the sprite tools, by the same names, each picture once, so a state's picture that the entity's own sprite or an earlier state draws is not named again. A state whose `set` makes its touch harmless is not among the slot's danger frames. A state's picture that is a row of a `rows` slot or of a sprite set, and not tiles, is not listed. The frame count is in the slot fingerprint, so a kit made before this is stale for a game whose states set pictures, and its words file needs a phrase for each. The test is `theme_kit::tests::the_kit_lists_the_poses_a_machine_s_states_set`.

## The slot fingerprint

kit.toml's `slots` is the fingerprint of the model's art slots and sound roles, so a theme can record which version of a game it was checked on. It is the BLAKE3 hash of one line a slot, sorted, after a line naming the fingerprint's version (`gp-slots 1`) and a line for the screen's size:

```text
screen 256x240
art entity.barrel sprite 16x16 frames=18 colors=tile-3+clear
art picture.stage_screens.screen_25m picture 256x240 frames=1 colors=any
sound stage_music music loops=true
```

| Part | In the fingerprint |
|---|---|
| Art slot | Its id, kind, width by height, frame count and color limit (`tile-3+clear` for a game drawn from tiles, else `any`; a picture is always `any`) |
| Sound role | Its role, kind (`music` or `sfx`) and whether it loops |
| Left out | Every word: labels, descriptions, poses, frame names, timing, cues, anchors, the color limit's wording and a sound's usual length. A words file, or a gp that words the kit differently, gives the same fingerprint |

The code is `theme_kit::slot_lines` and `gp_package::slots_digest`. `gp theme kit` writes it beside `model` and prints it. Each model has its own: Donkey Kong JU's and Original Edition's differ, since Original Edition has more slots. A theme's index line records the fingerprint of each model it was checked on ([theme publishing](theme-publishing.md#the-index)).

| Test | What it checks |
|---|---|
| `theme_kit::tests::the_slot_fingerprint_is_the_same_on_every_run` | A made-up kit's lines and its fingerprint, written out in the test, so a machine that hashes it differently fails |
| `theme_kit::tests::the_slot_fingerprint_changes_with_a_shape_and_not_with_words` | A words file and reworded fields leave it as it is; a slot's size, frames, id or removal, a sound role's loop, name or removal, art not cut into tiles and another screen each give another |
| `theme_kit::tests::templates_kits_hold_their_models_fingerprint` | Every template's kit.toml holds the fingerprint its model gives now, with and without its words file; JU's and Original Edition's differ |

A template whose model changes a slot's shape fails the last test until `gp theme kit` writes its kit again.

## The originality check

`gp theme check templates/GAME --theme DIR --original [--rom ROM]` compares the theme with the player's own lift of the game and refuses one too close to the original (`crates/gp-theme-cli/src/theme_original.rs`):

| Measure | What it is | Refused at |
|---|---|---|
| Art agreement | Over the pixels opaque in either picture, the share with the same tone (dark, middle, light), the theme's tones matched to the original's in the best of the six orders, the themed picture scaled to the original's size. A sprite slot is all its frames, each put together from its tiles; a picture is the entry's tiles drawn. The best over every shift of up to 2 pixels each way, plain and mirrored (the same move for all of a slot's frames) | 0.75 or more, on a slot with 24 or more such pixels |
| Shape | The outlines (opaque pixels with a clear neighbour) of the two: the F1 of the share of each outline's pixels on the other's, the best over the same shifts and mirror. It catches a copy repainted inside. Not judged for the font and 8 by 8 slots, whose shapes their meaning sets (a 0, an arrow) | 0.85 or more |
| Logo | Art agreement and shape over the box of the title screen's cells the game's font can't read (the original's logo) | As art |
| Names | Text read from a title or score display picture: its pieces of one color, and of everything well darker or lighter than its ground, split into letters, each matched to the theme's font and the game's own letters at any size. Refused when the text holds the model's title words or a name the kit leaves out (`theme_kit::names_of`), as a word or run together. An original's (`source.how = "authored"`) own title is not a name: Rivet Rodeo's paper says RIVET RODEO, and the Donkey Kong names its derived model keeps are still refused | Any |
| Melody | The longest common run of note steps (semitones between notes in a row) of the replacement and of each tone channel of the original cue (the model's own sound, its hooks' APU writes, from the frame the role starts in the template's clips), over the longer's count, so a transposed copy scores 1 | 0.6 or more, when both have 6 or more steps |
| ROM bytes | A run of 16 or more of the ROM's bytes (not all one value) in any file of the theme | Any |

The shifts, the mirror, the shape, the logo and the names were added on 2026-11-03 from the research note `asset-generation.md` ("Risks": a copy shifted a pixel or mirrored, and a name in title art, were missed). The tests `shifted_mirrored_and_recolored_copies_are_refused` (a made-up 16 by 16 sprite shifted by up to 2, mirrored, its tones swapped, and all three at once, all refused; repainted flat inside, refused by shape; a round blob in the same box, passed) and `a_name_in_a_picture_is_read_and_refused` hold them. On 2026-11-03 Donkey Kong's paper theme scored at most 0.556 on art (the digits) and 0.520 on shape (the smashing tool) and read RIVET RODEO and its menu with no name; the same theme painted with the title DONKEY KONG was refused on the title's text; SMB's paper scored at most 0.558 and passed. The reader knows pixel fonts only: a model's painted lettering in another typeface isn't read, so a person still looks at a title.

The thresholds are first settings, tested in the module: a copy, and a copy with its tones swapped, score 1.0; a transposed melody scores 1.0; a theme whose sprite tiles are the original's own is refused on 10 of 11 slots (Donkey Kong, 2026-11-03; the eleventh draws from the background tiles, which it kept). Donkey Kong's paper theme scores at most 0.383 (the digits, in the font of 2026-11-03; 0.556 in the one before) on art and 0.125 on a judged melody. Short effects (a tick, a jump) have under 6 steps and aren't judged: a sound that short owns no melody.

## Generating with Runway

`gp theme generate GAME --style NAME` makes a theme's art with Runway's API from start to end, so an agent with a key can go from a style card to a checked theme with no person drawing. The user's request, 2026-11-03: a fully automatic option at about $3 a theme, with the coordinator asking the user before each paid run. The API's facts (models, credits, limits, terms) are in `$GP_HOME/work/workers/researchR/asset-generation.md` and the sources `crates/gp-theme-cli/src/theme_runway.rs` names. The code is `crates/gp-theme-cli/src/theme_generate.rs`.

```sh
gp theme generate GAME --style NAME --dry-run              # every call, its model and credits, the total in dollars; no call
gp theme generate GAME --style NAME                        # asks on the terminal, then runs
gp theme generate GAME --style NAME --yes --budget 300     # no question; stops before this run spends past 300 credits
gp theme generate GAME --style NAME --only turn-hero,A07   # some refs, sheets, slots or cells
```

| Step | What |
|---|---|
| Sheets | `gp theme sheet GAME --style NAME -o RUN/sheets` when RUN/sheets has no sheets.json, or the folder `--sheets` names. It reads `gp-sheets 1` only |
| Refs | The style board and each turnaround in order, on the model sheets.json names (`gen4_image`). A ref with `image` is the card's own picture: it is sent as it is and no call is made |
| Sheets | Each grid on `gpt_image_2` (quality `--quality`, default high, background opaque so the magenta stays), with the grid as `@grid` and its refs, each tagged by its id with `-` as `_` (`@style_board`, `@turn_hero`) |
| Pictures | Each picture on `gen4_image`, with `@guide` when sheets.json gives one |
| Results | Each to its entry's `out` in the sheets folder, as the runner contract says |
| Fit, check | `gp theme fit GAME --sheets DIR -o RUN/theme --contact RUN/contact.png`, then `gp theme check GAME --theme RUN/theme --original` |
| Retries | For each slot the check refuses, each of its cells on `gen4_image_turbo` (2 credits, the sheet's refs) pasted into its sheet's `out` at its `rect`, and a refused picture made again; then fit and check again, up to `--retries` rounds (default 2). What is still refused after that is for a person to pick |

A picture of the theme's own that isn't one of the kit's cells (an effect bigger than the board's sprite, or with more frames than the board has codes) is one call: `gp theme generate GAME --picture SPLASH --prompt FILE --ratio 128:32 [--model gpt_image_2] [--ref TAG=FILE]`. No style card is sent, so `--style` is not needed; without it or `--run` the run folder is `$GP_HOME/work/theme-runs/GAME/pictures`. It sends FILE's words at the model's ratio nearest `--ratio` (default 1:1) on `--model` (default `gen4_image`), with only the pictures `--ref`, `--shape`, `--character`, `--face` and `--swap` name: no style board, turnaround or sheet, and no sheets.json is read or written. The result is `RUN/free/SPLASH.png`, not fitted or checked; the theme cuts it into its pictures (`gp theme look cut --size WxH`). With `--only`, the pictures `--ref` and the others name go with the calls `--only` names, not with the style board or turnaround those pull in.

`--no-fit` stops after the downloads. `--concurrency` (default 2) is the tasks in flight at once: Runway's first tier runs 1 or 2 a model group, and more wait on its side as THROTTLED, which costs nothing.

### Pieces

A room's backgrounds and things (a painting on the wall, a lamp, a stretch of the bar) aren't cells of a sheet: each is a picture of its own, made one call at a time and taken into the theme by hand. `gp theme generate GAME --style NAME --pieces FILE` makes them from a pieces file in place of the sheets, through the same ledger, budget, retries and refusals; nothing is fitted. The code is `crates/gp-theme-cli/src/theme_pieces.rs`, and its test `theme_pieces::tests::a_piece_job_file_plans_its_calls`.

```toml
format = "gp-pieces 1"

[[piece]]
id = "paint-lake"
prompt_file = "prompts/paint-lake.txt"   # or prompt = "...", beside the pieces file
model = "gpt_image_2"                     # the default
ratio = "1920:1280"                       # or size = [W, H], else the screen box's shape, else square
quality = "medium"                        # gpt_image_2's, else --quality
refs = ["counter=refs/bar-style.png", "bar=piece:bar"]

[[piece]]
id = "bar"
prompt = "..."
screen = "screen_8021@160,110,128,36"     # the box of a board screen it stands for, in the game's pixels
approved = true                           # the person took its result
```

| What | How |
|---|---|
| A piece's call | `piece:ID`, its result `RUN/samples/ID.png` |
| `--only` | A piece's id, or `PREFIX*` (`--only 'paint-*'`: every painting) |
| `--ref TAG=piece:ID` | An approved piece's result as a style to match, in a piece's refs or with `--ref`; a piece not marked `approved`, or with no result yet, is refused. One this run makes is its call, so it is made first |
| `--shape TAG=SCREEN@X,Y,W,H` | That box of a board screen, cut from the kit's board folder (`--sheet`, else `$GP_HOME/work/theme-kits/MODEL/board`, where `gp theme look sheet` draws the screens) into `RUN/pieces`, each pixel grown to a square so its longer side is about 1024. The box is at most `SMALL_PIECE` (256) pixels a side, and only a game played from the player's own ROM sends one |
| `--enhance` | Each selected piece's own `screen` box as `@orig`, then the enhance words (`--enhance-words`, else ones that keep its layout, edges and size), then its prompt; a piece with no box is refused |

### Elements

The owner on 2026-12-02: any character or game item can be regenerated later in development, with good results. A pose's record and recipe cover the characters (below, "An approved pose's recipe"). Every other picture of a theme is an element: one picture, or one group made together, with a record in the theme's source folder, `GAME/themes/NAME-src/elements/ID.toml`, of the format `gp-element 2`, the one [picture record](formats/picture.md) a pose's is too ([element records](formats/element.md), GitHub issues 101 and 206). The code is `crates/gp-theme-records/src/element.rs` and `picture.rs` (the record), `crates/gp-theme-cli/src/theme_element.rs` (the commands), `crates/gp-theme-cli/src/theme_ops.rs` (the steps), `crates/gp-theme-cli/src/theme_script.rs` (a script step's run) and `crates/gp-theme-cli/src/theme_element_item.rs` (an item made on a model: generate, candidates, approve).

A record has a source, steps, outputs and an approval.

| Part | What it says |
|---|---|
| `[source]`, kind `prompt` | A paid call: the model, ratio, quality, the composed prompt whole, the ledger's call, the result's hash, the element's own layer parts, each shared layer's version and each reference by tag, hash and where it came from. A field nothing recorded says `unknown` |
| kind `drawn` | A canvas and shapes gp draws in order from a closed list: fill, rect, ellipse, line, polygon and point, each in whole numbers with no anti-aliasing, a colour with alpha laid over what is under it ([the shapes](formats/element.md#a-drawings-shapes)). A flat swatch is one fill. `rounded_rect` and `arc` are read and not drawn yet |
| kind `derived` | Other pictures by name, hash and origin (an element's file, a pose's picture, a theme file, a file of the source folder), which the steps turn into this one |
| kind `adopted` | A file kept as the theme ships it, which gp cannot make again: why (`hand`, `script` or `lost`), and what made it, a script by its path and hash when it is kept. gp never runs an adopted record's script |
| `[[step]]` | A closed set, run in order by `build` and `check`: `key`, `cut`, `scale`, `flip`, `lean`, `fit_box`, `pad`, `recolor`, `compose`, `tile`, each a pure function in gp that gives the same pixels on every machine, and `script`, a kept script gp runs |
| `[[output]]` | Each file under `theme/` with its size, sha256, the picture it is from and the art.txt lines it feeds |
| `[fit]` | A prompt record's own: the least share of silhouette (`min_iou`) and the most box movement (`max_box_shift`) a new candidate may have against the theme's picture before it is marked |
| `[approved]` | When, and each output's hash as approved |

`gp theme picture regenerate GAME THEME ID [--dry-run] [--yes]` makes one picture with a record again from what its record keeps, a paid call (GitHub issue 179). For an element made by a prompt it is the call `gp theme element generate` makes, on the record's model with its references and, on a model that takes one (gen4_image), its seed, its words composed from the shared layers at the versions the record names (from the layers' history when one changed since; a version no longer there stops it, named); the record's steps run on the new picture and it is kept as a candidate. Each derived record that takes from the element, and each that takes from those, is built again with the new outputs in place of the theme's, and every picture is written old beside new under `$GP_HOME/work/regenerate/GAME/THEME/ID/` (`compare/FILE`, `new/FILE`). A pose is made again through the running gp serve's pose editor on its recorded model, unlocked first when approved, with its words as its layers say them today. Before the call it says when the model's version (`model_version`) is not the record's. A drawn, derived or adopted picture is refused: `gp theme element build` makes the first two with no call. Nothing is approved and neither the record nor the theme is written; `gp theme element approve` and `gp theme element build --write` keep the result. The dry run prints the call and its credits; the Stale and Rebuilds stages of the ladder name the command for a picture made by a call. On the page, REGENERATE... in a pose's bar opens the remake panel on that pose, its approved picture beside the new one.

A script step is the owner's answer of 2026-12-02 to pictures a script made: if items are to be reproducible, gp runs the script. The step names the script (kept in the source folder, in a folder of its own), the pictures it is given and the PNGs it must write. gp runs it in a fresh folder that holds only copies of those inputs, an empty working folder and a read-only copy of the script's own folder, with PATH, HOME set to that folder, the step's own `env` and `GP_ELEMENT_IN` and `GP_ELEMENT_OUT`, no stdin and a time limit (120 s unless `timeout_s` says). That is isolation by folder and environment, not a security sandbox: the script runs as you and can reach anything you can by an absolute path, so read a script before gp runs it. gp runs one only when `check` or `build` is given `--run-scripts`: without the flag neither command starts a process, and from a tool the flag needs your yes, on a card that lists each script by path and sha256 ([mcp.md](mcp.md), "Every command"). Its pixels depend on the interpreter and libraries installed, which no record holds; `check --run-scripts` running it again is what tells you they have drifted, and a script-made picture counts as a recipe only while it still gives its pixels. [The format](formats/element.md#a-script-step) has the fields.

`gp theme element check GAME THEME [--only ID] [--strict] [--records] [--no-build] [--run-scripts]` gives every picture file art.txt draws one class. With `--records` it exits 1 when a picture has no record (class none), listing each after `refused:`, whatever else is so: every picture of a theme has a record, a pose's or an element's, and `gp theme element adopt` writes one for a picture kept as it ships (GitHub issue 178). It writes nothing to the theme, and to the source folder only a script record's proof, on a run with `--run-scripts` (below). It runs each record that is not adopted and has no script step (its source and its closed steps) and holds the result against the file; a record with a script step is run only with `--run-scripts`:

| Class | When |
|---|---|
| pose | art.txt draws it for a game picture `theme/made-from.txt` names under a `cell` line, or it is a fit's copy of a pose's part: one held to its figure (`placed NAME with`, drawn by a `#+ with` line), or a plain one under another entity's name (`placed NAME`, with NAME in the fit's own `fit` line). Its record is the pose's |
| recipe | A record names the file as an output, and its source and steps, run again now, give the file's pixels |
| differs | They give other pixels, or the file is not there: with how many pixels differ, their share, the mean difference of a channel, both sizes when they are not one, and under it each input or script of the record whose bytes changed since it was built |
| recorded | A record that is not adopted names the file and its sha256 is the file's, and the record was not run: with `--no-build`, because it has a script step and no `--run-scripts` was given (the line says `its script was not run (--run-scripts runs it)`), or because it can't be built, which is then listed with what is wrong |
| changed | Such a record names it and the file's bytes are others, or the file is not there |
| adopted | An adopted record names it and its sha256 is the file's. When the record keeps the decision that the picture stays as it ships (`[kept]`, written by `keep`, below), the line says so: `kept as shipped by decision, by WHO on DAY: WHY` |
| adopted, changed | An adopted record names it and the file's bytes are others. A `[kept]` table does not hold for it |
| none | No record names it |

A fit makes no such copy into a plain line of a name the theme also draws in a colour bank (`pic NAME@K`): the plain line is the picture of the banks with no line of their own, other figures of that code (GitHub issue 217: a how-to-play pose's fit wrote `sprite-customer-89` plain beside the guest's `sprite-customer-89@3`, which would have drawn him in banks 0 and 1 too). Test: `theme_board_kit::tests::no_copy_goes_to_a_plain_line_whose_name_has_banked_lines`.

In a theme built from its records (`gp theme build`), `gp theme look cut` leaves no `made-from.txt` behind: a cut into the picture of a version 2 actor's pose marks the pose `placed = true` in its record (unless it names a picture record already), the fact of any other picture goes onto the theme's own lines in `THEME-src/theme.toml`, and a piece's `stage_piece` line is taken onto the records too, so `gp theme build GAME THEME --check` passes after the cut. `--take` reads the lines a version 2 actor's poses make as the plan's `poses NAME` entry. Test: `theme_look_cut::tests::a_flat_backdrop_cut_comes_out_at_its_size_clear_and_rimless`.

A plain `placed NAME` line is written both by a fit, for its copy of a pose's part under another entity's name, and by `gp theme look cut`, for a picture of the theme's own. The `fit` line tells them apart: a fit names there every picture it drew, its copies too, and a cut takes the name it writes off it. Where a made-from.txt has no `fit` line for the name (a fit older than those lines), such a picture is a pose's when its file is byte for byte a pose's picture. Found on a real theme, where a fit's plain copies read as having no record.

Which pose a copy is a picture of comes from the same lines (GitHub issue 124). A name on a `fit` line that no `cell` line names is the copy of the picture on that same line with its sprite code and colour bank that a `cell` line does name, so it is that cell's (`theme_fit_large::copies_cells`): with `cell sheet-01 A01 sprite-prop-4e` and `fit model sprite-rail-4e sprite-prop-4e`, the rail's picture is pose A01's. A copy the theme then cuts for itself has other bytes than the pose's picture, and before this the catalogue said `which pose it is a picture of could not be told` for it. A copy with no such picture beside it on its `fit` line is still told by its bytes alone.

A fit makes a copy again in two ways. The local kit's frames lead it to every entity that shows the sprite code of a picture it drew. And where art.txt has a plain `pic` line for that code in the same colour bank under another entity's name, drawing the fit's own file for that name (`art/NAME.png`, `-bankK` for a bank), and made-from.txt says nothing of the name or has it on a `fit` line, the fit writes that picture again too, with a `placed` line and the name on its `fit` line. An earlier fit made such a picture from the pose, and the kit's frames of that entity no longer show the code. Before this the copy kept the picture of the fit that first made it, however often the pose was approved again, and had no record. A name made-from.txt gives to a cell, a whole picture, a hand or a cut (`placed`, on no `fit` line), a line drawing any other file, and a name another figure's cell fits all stay as they are.

A pose's parts the theme draws through another picture. A record may compose a pose's fitted parts into one picture, with art.txt hanging that picture on one part's name and drawing the other parts as nothing. No line then draws the fit's own files of the parts (`art/NAME.png`), and a record reads them as `theme:` inputs. A fit of the pose still writes each such file that is in the theme and that no line of art.txt draws, from the new pick, and changes no line of art.txt or made-from.txt for it; its report lists them (`N fitted parts the theme draws through another picture written again as a file only`). `gp theme element check` then names the composing record as changed, and building it again gives the picture the game draws. A part with no such file in the theme gets none. A fit that drew no game picture writes no `fit` line. The tests are `theme_board_kit::tests::a_copy_art_txt_draws_from_the_fits_file_is_fitted_again_without_the_kits_frames`, `theme_board_kit::tests::a_pose_drawn_through_a_composed_picture_still_has_its_fitted_parts_written` and `theme_fit_large::tests::a_fits_copy_is_the_cell_its_fit_line_names_beside_it`.

It prints the count of each class, then the files of each class but pose, then the picture files in `theme/` that art.txt draws nowhere, the records that feed a line art.txt no longer has (or write a file it no longer draws), each input or script changed since its record was built (a script that changed is listed though its picture is still a recipe), and anything wrong with a record: a file in `elements/` that can't be read as one, a fault, a record that can't be built. It exits 0. With `--strict` it exits 1 while a picture is none, differs, changed, or adopted and changed, or a record can't be read, has a fault or can't be built. `--only ID` keeps to one record's pictures and runs that record alone. `--no-build` runs no record: the classes are by hash alone (recorded and changed, never recipe or differs), which is fast. `--json` gives the same under `counts`, `pictures` (with `diff`, `sizes` and `since` for one that differs, `script_not_run` for one whose record's script was not run), `undrawn`, `stale`, `changed_since_build`, `problems`, `rebuild_checked`, `scripts_run` and `scripts`.

Without `--run-scripts` no script is run. A record with a script step is then classed by its hashes, and its scripts are listed by path and sha256; a script or a declared input whose bytes changed since the build is still named, since hashing a file runs nothing. The same theme with the plank as it was, checked without the flag:

```
recorded (the record's hash is the file's; its record was not run: it could not be built, or it has a script step, see below):
  art/stamp.png  element stamp: its script was not run (--run-scripts runs it)
scripts not run (gp theme element check --run-scripts runs them, each in a folder of its own):
  stamp: step 1 runs scripts/stamp.sh (sha256 6ab1f21b7b9278cab926f7caaeeaf156ae5a28dbb53213784176f4059ec5e1fc)
```

Such a picture passes `--strict` while its hash is the file's, as a recorded picture did before records were run.

A run with `--run-scripts` leaves a proof for the commands that run no script. For each record whose scripts it ran and whose every output equals its file, check adds a line to `elements/proved/ID.jsonl` in the source folder: the sha256 of the record's file, of each script, of each input that is a file and of each output, gp's version and when ([the format](formats/element.md#a-script-records-proof)). The run ends with:

```
proofs written (gp theme catalogue and gp progress read them, and run no script):
  stamp: its scripts gave its 1 file, and elements/proved/stamp.jsonl keeps the proof
```

While every one of those hashes is the file's now, `gp theme catalogue` gives the stamp's picture the state `complete` and `gp progress GAME/THEME` counts it, neither running anything. Check without the flag still says `recorded`, with `a run proved it equal on 2026-12-02 14:05 UTC with gp 0.1.11, and the proof holds` on the line. A record, script, input or output that changed since makes the proof stale, and the line says which: `its proof is stale: the script scripts/stamp.sh (step 1) changed since it was proved: proved 6ab1f21b7b92, now 0c4d5e6f7a8b`. The picture is then counted again only after another run with the flag, or once the file is put back. A run that gives other pixels while a proof holds adds a line that ends it. Commit the proof file with the record.

Here a plank, adopted, was edited after three records were built from it, and the check was given `--run-scripts`:

```
6 pictures art.txt draws: 1 pose; 1 recipe; 3 differs; 0 recorded; 0 changed; 0 adopted; 1 adopted, changed; 0 none
recipe (its record, run again, gives the file):
  art/swatch.png  element swatch
differs (its record, run again, gives other pixels):
  art/plank-left.png  element plank-left: 1 pixel differs (12.5%), mean 16.41 a channel
    input plank (theme:art/plank.png) changed since the build: recorded a9321d677a51, now 89da37d725da
  art/floor.png  element floor: 2 pixels differ (12.5%), mean 16.41 a channel
    input plank (theme:art/plank.png) changed since the build: recorded a9321d677a51, now 89da37d725da
  art/stamp.png  element stamp: 1 pixel differs (12.5%), mean 16.41 a channel
    step 1's input plank.png (theme:art/plank.png) changed since the build: recorded a9321d677a51, now 89da37d725da
adopted, changed (the file's bytes are not the ones adopted):
  art/plank.png  element plank: recorded a9321d677a51, the file is 89da37d725da
changed since the record was built:
  floor: input plank (theme:art/plank.png) changed since the build: recorded a9321d677a51, now 89da37d725da
  plank-left: input plank (theme:art/plank.png) changed since the build: recorded a9321d677a51, now 89da37d725da
  stamp: step 1's input plank.png (theme:art/plank.png) changed since the build: recorded a9321d677a51, now 89da37d725da
```

An input `pose:CELL@SHA` names one picture of a pose by its hash, which never changes, so its bytes read equal after the pose is approved again with another picture. The check therefore also reads the pose's record in the source folder (`pose-run/poses/CELL.toml`, which an approval's patch brings) and names the input when the pose's picked picture is another one (GitHub issue 124):

```
changed since the record was built:
  close-up: step 1's input picked.png (pose:A05@a28499eb...): pose A05 has another picked picture now: the record names a28499eb3ef7, the pose's is 99fb78e6a865. Next: gp theme element repoint with --write names pose:A05@99fb78e6... in the record, and then the record is built again
```

The line is under `changed_since_build` in the JSON, a stale reason on the record's rows in `gp theme catalogue`, and so counted in the ladder's Stale stage. Nothing is said while the pose's pick is the one named, or when the source folder has no record of the pose. `gp theme element repoint GAME THEME [ID...] --write` puts the new pick's hash in the record's text, changes no other byte, builds nothing and prints the build and check commands to run next ([the element record](formats/element.md#a-pose-approved-again); GitHub issue 128). The test is `theme_element::tests::a_pose_input_whose_pose_picked_another_picture_is_named_by_the_check`.

`gp theme element build GAME THEME [ID...] [--write] [--run-scripts]` makes elements again from their records: every record, or the ones named, an element after the elements it takes pictures from. It runs the source (a drawing of `fill`, the inputs of a derived source, a prompt's result kept in `elements/kept`; it never makes a paid call) and the steps, and says for each output whether it equals the theme's file or how it differs. An adopted record is skipped, and so is a record with a script step unless `--run-scripts` is given (`stamp: skipped (it has a script step, and a script is run only with --run-scripts)`, with its scripts by path and sha256 under it); `--write` writes nothing for a skipped record. A record that can't be built is said with why (a drawing with a shape other than `fill`, by name; a result or an input that is not kept; a script that fails, with the end of its stderr), and the command then exits 1. Without `--write` it writes nothing (here with `--run-scripts`):

```
floor: art/floor.png equal
plank: skipped (adopted: gp can't make it again)
plank-left: art/plank-left.png differs: 8 pixels differ (100%), mean 132.5 a channel; the file is not there
stamp: art/stamp.png differs: 8 pixels differ (100%), mean 132.5 a channel; the file is not there
swatch: art/swatch.png differs: 24 pixels differ (100%), mean 111.25 a channel; the file is not there; art.txt's line would be `stage_piece sw art/swatch.png 6 4`
1 output equal, 3 differ; 1 record skipped; nothing was written: give --write
```

With `--write` it writes each output that differs to the theme as a PNG, and into the record each output's sha256 and size and each input's and script's sha256 as the build read them, so nothing is stale after. An output whose pixels equal the file's is not written again, whatever encoder made the file: the record takes the file's own hash. A `stage_piece` line of art.txt that had the output's recorded size gets the new one. The equal-or-differs test is of pixels; the record's sha256 is of the file's bytes.

`gp theme element new GAME THEME ID --kind derived|drawn|script|prompt [--out FILE]... [--like FILE [--outline]] [--shown-with PICTURE@DX,DY]... [--write]` writes a record to fill in (each `--shown-with` a `[[shown_with]]` table, a picture the first output is shown with when a person judges it: [formats/element.md](formats/element.md)): one input and one step, a canvas with one fill, a script step with one output, or a prompt with the steps for an object on a flat backdrop (below), and an output for each `--out` (default `art/ID.png`) with the art.txt lines that file feeds and a sha256 of zeros until `build --write` sets it. It is refused for an id that has a record. Without `--write` it prints the record and writes nothing.

`gp theme element adopt GAME THEME FILE... [--id ID] [--why hand|script|lost] [--made-by TEXT] [--class item|block] [--note TEXT] [--all-unrecorded] [--write]` gives pictures that have no record an adopted one: each file's sha256 and size as shipped and the art.txt lines it feeds (each line that names the file, by its words before the file's name). FILE is a picture as art.txt names it, and `--all-unrecorded` takes every picture check calls none. It writes one record a file, named by the file's name (with its folder before it when that name is taken), or one record for all the files with `--id`. `--why` is `script` when `--made-by` names a file kept in the source folder, whose sha256 the record then keeps, and `lost` otherwise. `--class` and `--note` are written to each record as its `class` and its `note` ([the format](formats/element.md#the-file)); without `--class` an adopted picture is of no known class to the catalogue. It is refused for a pose's picture, a picture a record already names, a file art.txt does not draw and an id that has a record, so it never changes a record that is there. Without `--write` it writes nothing and lists the records it would write.

`gp theme element adopt GAME THEME --plan FILE [--write]` writes many adopted records in one call, for a theme that comes with hundreds of pictures and no record: one record for each family of pictures, as a research of the theme sorted them. FILE is JSON, a list of groups or an object with a `groups` list (its other keys are not read). A group is one record:

| Key | What |
|---|---|
| `id` | The record's name |
| `files` | Its pictures, as art.txt names them. A file named twice in one group counts once |
| `why` | `hand`, `script` or `lost`. A plan says it for every group: there is no default |
| `made_by` | Optional: a script's path in the source folder, whose sha256 is kept when the file is there, or words |
| `class` | Optional: `item` or `block`, the record's `class` |
| `note` | Optional: the record's `note` |

Any other key of a group is ignored, and the keys ignored are named once, in one line after the list (a research file may say more of a group than a record keeps).

```json
{
  "groups": [
    {"id": "cups", "files": ["art/cup.png"], "why": "hand", "class": "item", "note": "The cup on the shelf.", "sure": true},
    {"id": "skies", "files": ["art/sky.png", "art/hill.png"], "why": "lost"},
    {"id": "tiles", "files": ["art/brick.png", "art/tile.png"], "why": "script", "made_by": "scripts/props.py", "class": "block"}
  ]
}
```

Every group is checked before anything is written, by the refusals of the plain form (a pose's picture, a picture a record already names, a file art.txt does not draw, an id that has a record or can't name one), and also for an id or a file that an earlier group has, a `why` or a `class` that is no word of theirs, and a group with no `id`, `why` or `files`. When any group is refused nothing is written, with or without `--write`: every refusal is listed with its group's number and id, and the command exits 1. Without `--write` it lists what it would write, a line a group and then the totals, and `--json` has every record whole under `records`, with `refused`, `ignored_keys` and `written`:

```
would write cups: 1 picture, adopted (hand), class item
would write skies: 2 pictures, adopted (lost), class none
would write tiles: 2 pictures, adopted (script), class block
3 records of 5 pictures would be written; nothing was written: give --write
ignored keys of the plan's groups: sure
```

```
1 of 3 groups refused; nothing was written:
  group 2 (skies): art/hero.png is a pose's picture: its record is the pose's (gp theme pose show), and it is never adopted
```

With `--write` it writes all the records and changes no file that is there. `--plan` goes with no FILE, `--id`, `--why`, `--made-by`, `--class`, `--note` or `--all-unrecorded`: the plan says all of those.

`gp theme element keep GAME THEME ID... --why TEXT [--by WHO] [--at YYYY-MM-DD] [--write]` records the decision that adopted pictures are kept as the theme ships them and counted, not made again (the owner on 2026-12-02). It adds a `[kept]` table to each named element's adopted record, with who decided (`owner` unless `--by` says), the day (today, UTC, unless `--at` says) and why, and writes nothing else: no byte of the record before the table changes, and no picture is touched ([the format](formats/element.md#kept-as-shipped)). Without `--write` it lists what it would mark. Through gp_run, `--write` needs the person's yes, since the table says the decision is theirs ([mcp.md](mcp.md#a-themes-kept-scripts)).

`gp theme element keep GAME THEME --plan FILE [--why TEXT] [--by WHO] [--at YYYY-MM-DD] [--write]` takes the elements from a JSON file of the shape adopt's plan has: a list of groups, or an object with a `groups` list. Of each group it reads `id` and, where they are there, `why`, `by` and `at`; any other key is ignored and named once in a line after the list, so the file that adopted a theme's pictures can be given again. An argument, when given, holds for every group in place of the group's own. A group whose `why` is `hand`, `script` or `lost` is refused unless `--why` is given: those are adopt's words for what made a picture, and say nothing of why it is kept.

Every element is checked before any record is written. When one is refused nothing is written, each refusal is listed (`group N (ID): why` for a plan) and the exit is 1. Refused: an element with no record, a record whose source is not adopted (gp makes it again), one that is kept already, an id given twice, a `why` that is empty, an `at` that is no day, and a picture whose file is not the bytes its record names. That last one is adopted and changed, and a changed picture is not kept.

```
would mark cups: 1 picture kept as shipped, by owner on 2026-12-02: They read well as they are.
would mark skies: 2 pictures kept as shipped, by owner on 2026-12-02: They read well as they are.
2 records of 3 pictures would be marked kept as shipped by decision; nothing was written: give --write
ignored keys of the plan's groups: class, files, note
```

After it, `check` says the decision on the picture's line, `gp theme catalogue` gives the picture the state `kept`, and `gp progress GAME/THEME` counts it done.

`gp theme element show GAME THEME ID` prints one record and anything wrong with it.

An item is made on a model as a pose is ([the format](formats/element.md#generating-and-approving) has each text in full). The owner on 2026-12-02: scripts don't give the flexibility an AI sprite does, and are fine for specific things such as textures and building blocks. So an object is a prompt record, and its steps after the model are general ones, so that a new generation lands at the same size in the same place:

| Step | Command | What it does |
|---|---|---|
| 1 | `gp theme element new GAME THEME ID --kind prompt --like art/NAME.png --outline --write` | A record whose steps are `key` (the flat backdrop found and cleared, and by its `inside = true` the backdrop the object encloses too), `cut` (object 1), `fit_box` (the object scaled into the box) and `pad` (the box at its place on the canvas), the canvas and the box taken from the picture the theme ships. Its own words are a stub that asks for the thing on a flat pure magenta background: write what the thing is, the `scene` it belongs to, and any reference. `--outline` gives it the reference `outline` from `outline:theme:art/NAME.png`: the call sends that picture's silhouette, drawn by gp when the call is made, and the model fills it. Without `--outline` the record is as before and the item is made from words alone |
| 2 | `gp theme element generate GAME THEME ID --dry-run` | The prompt part by part, the references, the calls and their credits. No call |
| 3 | `gp theme element generate GAME THEME ID [--models M,...] [--count N]` | Paid calls through `gp theme generate`'s own path, key, cap and ledger. Each result is a candidate in `elements/ID.candidates.jsonl` with what its call sent, its picture in `elements/kept`, the outputs its steps built in `elements/built/ID/SHA`, and its fit against the theme's picture. The record and the theme are not written |
| 4 | `gp theme element candidates GAME THEME ID [--rebuild [--write]]` | Each candidate's round, model, credits, hash, whether its picture is kept, what was built and its fit, with `UNDER` on one the record's `[fit]` marks, and under one that is short of the theme's picture's object in one direction only, the `by = "stretch"` of `fit_box` that would fill the box and the ratio it would stretch by. `--rebuild` runs the record's steps as they are now on each kept picture again and lists the old fit against the new; with `--write` it replaces the built outputs beside each candidate and the fit on its line, and nothing else |
| 5 | `gp theme element approve GAME THEME ID [--candidate SHA|rN] [--write]` | The outputs into the theme, their hashes and `[approved]` into the record, and the record's source filled from the candidate. Without `--write`, a list |

The prompt is the theme's `look`, the scene's setting, the text of each reference sent and the record's own words ([Prompts in layers](#prompts-in-layers)). The fit is the built output's solid box less the theme's picture's (left, top, width, height) and the share of the two silhouettes in common. A reference that is the original game's own art is refused. Make an item with its silhouette: the owner on 2026-12-02, every picture of a theme that cannot be made again has a silhouette, and an item made from words alone lands at other proportions and needs rounds of rewording and a stretch. The silhouette is the picture's solid pixels in black on white, as a pose's `@outline` is drawn, on a canvas of the call's size; the dry run lists it with its hash and its file's and writes it to `RUN/elements/ID/outline-TAG.png` to look at. Its words are the record's own `ref.TAG`, else for an item of a scene the layers' `[refs]` text for the tag, else a sentence of gp's own ([the format](formats/element.md#an-outline-reference) has all of it). The silhouette of a file that is the original game's own art is sent, as a pose's `@outline` is, and kept in the run folder alone, never in the source folder. After an approval the record alone says which model, words, reference bytes and layer versions made the picture, and `check` classes it `recipe` while the kept result and the steps still give the file; with the kept picture gone it says `its approved candidate's picture is gone`.

All nine take `--src DIR` for the source folder, and all but show `--theme-dir DIR` for the theme's `theme/` folder, in place of the games checkout's (candidates reads the theme only with `--rebuild`). Not built yet: `import`, a page for an item's candidates, a drawing's `rounded_rect` and `arc`, and a step for what `gp theme look cut` cuts without `--each`. Tests: `theme_element::tests::check_sorts_a_themes_pictures_into_their_classes_with_the_counts`, `strict_exits_1_until_no_picture_is_none_or_changed`, `adopt_lists_without_write_and_its_record_makes_the_picture_adopted`, `all_unrecorded_adopts_the_pictures_with_no_record_and_never_a_poses`, `a_plan_of_three_groups_is_listed_then_written_as_three_records`, `a_plan_with_a_refused_group_writes_nothing_and_names_the_group_and_why`, `class_and_note_are_written_to_the_record_and_a_plan_goes_with_no_file_or_id`, `keep_lists_without_write_then_writes_the_kept_table_and_nothing_else`, `keep_by_a_plan_marks_each_groups_record_and_a_refused_group_writes_nothing`, `keep_takes_ids_or_a_plan_and_never_both`, `a_poses_pictures_are_the_cells_and_their_held_copies`, `build_lists_then_writes_the_files_and_sets_the_output_hashes`, `a_rebuild_equal_to_the_file_is_a_recipe_and_a_changed_pixel_is_counted`, `a_changed_input_and_a_changed_script_are_named_since_the_build`, `a_record_that_cant_be_built_is_named_and_fails_strict`, `a_script_is_run_only_with_run_scripts`, `an_unreadable_or_faulty_record_fails_strict`, `a_fits_plain_copy_of_a_poses_part_is_classed_pose`, `a_drawing_of_two_thin_rects_with_alpha_builds_the_bytes_of_a_literal`, `new_writes_a_record_to_fill_in_and_build_makes_it_a_recipe` and `an_input_is_read_from_where_its_from_says`; the steps' in `theme_ops::tests`, a script's run in `theme_script::tests` and an item's generate, candidates and approve in `theme_element_item::tests`.

### Catalogue

`gp theme catalogue GAME THEME [--class pose|item|block|unknown] [--state complete|incomplete|recorded|differs|adopted|kept|none] [--stale] [--group-by class|state|scene|character]` prints one row for every picture file the theme's art.txt draws, joining what gp already keeps about it, so a person, the page and a later ladder can ask questions over a theme's pictures (GitHub issue 116). It decides nothing of its own: the pictures and their element classes are the ones `gp theme element check` gives ("Elements", above), a pose's recipe is read as `gp theme pose recipe-check` reads it ("An approved pose's recipe", below), and the layers are the run's ("Prompts in layers"). It reads only. Each record's closed steps are run again as check runs them, and no script is ever run: the command has no `--run-scripts`. A record with a script step is counted by the proof a run of `gp theme element check --run-scripts` left in `elements/proved`, while that proof holds ("Elements", above).

| In a row | What it says |
|---|---|
| The file, its size and sha256 | As art.txt names it; `no picture` where the file is not there |
| Class | `pose`: a pose's picture, by check's rule. `item`: an element whose source is a prompt. `building block` (`block` in `--class` and the JSON): an element that is drawn, or derived from other pictures by steps or a script. `unknown`: an adopted picture, or one with no record. An element's record that has `class = "item"` or `class = "block"` says its class itself, whatever its source ([the format](formats/element.md#the-file)), and `class by` says which of these decided |
| Owner | The pose's cell with its character and scene, or the element's id with its scene |
| Source | `model M, prompt kept` (a pose's approved recipe, or a prompt source), `script` with its run words, `steps only` with how the picture starts and each step, `adopted` with why and what made it, or `none` |
| Recipe state | `complete`: an approved pose whose recipe has no unknown field and still has every picture it names, an element check calls recipe, or a picture of a script record whose proof holds, with when it was proved in the row's `state` line. `incomplete`: an approved pose whose recipe lacks something, with the unknown fields and each picture no longer there; a pose approved before recipes were kept is incomplete in every field. `recorded, not rebuilt`: check's recorded (a script that was not run and has no proof or a stale one, each reason said as `its proof is stale: ...`; or a record that could not be built). `differs`: check's differs, with its numbers, and check's changed. `adopted`: kept as it ships with no decision recorded, or changed since it was adopted. `kept as shipped` (`kept` in `--state` and the JSON): an adopted picture whose record keeps the decision that it stays as it ships, with who decided, when and why. `none`: no record, or a pose that is not approved |
| Stale | What changed since the picture was made. For an element: each input or script whose bytes changed since its build, in check's words; an adopted file whose bytes are no longer the ones adopted; an approved file that is no longer the approved one. For an approved pose: each shared prompt layer whose words now are not the version its recipe names (with whether the layers' history still keeps the recipe's words), a layer that is gone, the pose it was sent as `@look` having another picked picture now, and its look now being another pose. For a pose kept as approved by a decision that stands ("A pose kept as approved"), these are `decided against:` lines and no stale reason; a change after the decision is a stale reason again, and says the decision was made against the earlier one |
| Could not tell | What the catalogue could not hold a pose against, and why: a recipe whose layers or references are unknown, a record with no recipe, a run that keeps no layers, a look's pose with no picked picture, a fit's copy no cell is named for (one whose `fit` line names no picture of its sprite code beside it and whose bytes are no pose's picture), and no run folder at all |
| Made from, feeds, used by | Its inputs and references by where they are read, and the layers a pose's prompt held; the art.txt lines that name the file; the elements that take it (or its pose's picture) as an input or reference, and the poses that take a pose's picture as their look |
| Approved | When, or `no` |

Before the rows it prints the totals by class and by recipe state, over the whole theme whatever the filters, and one line `N of M pictures can be made again from what is kept`, which counts the complete ones. A second line counts with them the poses whose recipe lacks only gp's version, `N+K of M counting the K poses' pictures whose recipe lacks only gp's version, which older candidates never recorded`: such a pose stays `incomplete`, its row has the note and `lacks_only_gp` in the JSON, and the report has `remake_noted` beside `remake`. Another unknown field, or a picture the recipe names that the run no longer has, keeps a pose out of that count. A third line, `K kept as shipped by decision`, counts the adopted pictures in the state `kept` (`kept` in the JSON's report). They are in neither count above: gp cannot make them again, and someone decided they need not be. A fourth line counts the poses kept as approved by decision ("A pose kept as approved", below; GitHub issue 128): `N poses kept as approved by decision; F of those decisions no longer stand`. N is every pose of the run whose record has a `[kept]` table, whether or not art.txt draws a picture of it, and F the ones whose decision no longer counts, because the pose was approved with another picture or opened again, its look's pose picked another picture, or a layer got other words. The JSON's report has them as `pose_decisions` and `pose_decisions_fallen`. Both are 0 when no run folder was read. The rows say which poses they are: `kept_approved` on a row is a decision that stands. The test is `theme_catalogue::tests::the_head_counts_the_poses_kept_as_approved_and_the_decisions_that_fell`.

`gp progress GAME/THEME` asks its questions of these rows: a theme's ladder of twelve stages, each with its count and what is not done, and the one next step ([progress.md](progress.md#a-rom-themes-ladder)). `--stale` leaves the rows with a stale reason. `--group-by` lists the rows under each group with its count. `--json` gives the same report: every word of the text is written from it (`rows`, `by_class`, `by_state`, `remake`, `groups`, `filters`, `problems`).

Stale is not a state: a pose whose layer changed after its approval still has a complete recipe of the picture that was approved, and the row says both.

The poses are read from the pose run the theme's source folder keeps (`GAME/themes/NAME-src/pose-run`), which is the truth for approved poses and their decisions ([below](#where-a-poses-record-lives)), as recipe-check finds it. A theme with none there has landed no pose: its run folder in the home is read, the text says so under `poses read from`, and the JSON's `run_place` is `home` (`source` otherwise, `named` with `--run`). `--run DIR` names another. With no run folder the poses are rows still, classed pose, with state none and the reason under `could not tell`. `--src DIR` and `--theme-dir DIR` name the source folder and the `theme/` folder as the element commands take them.

Not held against anything: whether the theme's fitted file is still the approved candidate's picture (the fit scales and cuts it, so no hash ties them), the pose's own parts of its prompt, and a reference that is a file of the run's `refs/` folder. A row has no last frame check yet. Tests: `theme_catalogue::tests::each_picture_of_a_theme_is_a_row_with_its_class_source_state_and_stale_reason`, `a_class_written_in_a_record_overrides_the_default`, `the_filters_narrow_the_rows_and_group_by_lists_them_in_groups`, `the_json_holds_every_field_of_the_text`, `a_poses_changed_layer_and_look_are_stale_and_what_cant_be_told_is_said`, `checks_output_on_the_same_theme_is_byte_for_byte_what_it_was`, `a_pose_that_lacks_only_gps_version_is_counted_apart_with_a_note`, `a_kept_adopted_picture_has_the_state_kept_and_its_own_count_line`.

### The key

The key is read from the first of these that has one. gp never prints it: curl reads it on its standard input, never from its arguments, and every message from a call passes through a filter that replaces the key and any bearer token with `[key]`.

| Where | How to set it |
|---|---|
| `RUNWAY_API_KEY` | `export RUNWAY_API_KEY=...` in the shell that runs gp. Simplest; the variable is seen by every program the shell starts |
| The macOS keychain, service `game-printer-runway` | `security add-generic-password -s game-printer-runway -a "$USER" -w` (it asks for the key, so it isn't in the shell's history). gp reads it with `security find-generic-password -s game-printer-runway -w`. `GP_RUNWAY_KEYCHAIN=0` skips it |
| `$GP_HOME/secrets/runway` | `mkdir -p ~/.gameprinter/secrets && (umask 077 && cat > ~/.gameprinter/secrets/runway)`, paste the key, then Ctrl-D. gp refuses the file while anyone but its owner can read it (`chmod 600`) |

### Cost before money

| Rule | How |
|---|---|
| The estimate | `--dry-run` prints a line a call (model, ratio, quality, references, credits), the total in credits and dollars (a credit is $0.01), what the ledger holds already, the cap and the slots drawn in code, and writes `plan.json` and `estimate.txt` in the run folder. It needs no key and sends nothing. It also lists what the API or the rules would refuse (a ratio a model hasn't, a prompt over its limit, a tag that isn't 3 to 16 letters, digits or `_`, a file that may not be sent, a call that would draw a cell with no pose words), and exits 1 when there is any |
| Asking | A paid run without `--yes` prints the estimate and the account's balance (`GET /v1/organization`, which costs nothing) and asks for `yes` on the terminal. Run without a terminal, or by an agent (`GP_CALLER`, which gp mcp sets on every gp it runs, or `AI_AGENT` or `CLAUDECODE`, which agents' shells set, even one with a terminal), it never waits for an answer: it refuses unless `--yes` is given, saying the person paying must agree to the cost first (`theme_generate::tests::a_paid_run_never_waits_for_a_yes_an_agent_would_have_to_type`) |
| The cap | `--budget CREDITS` is the most this run may spend: the cap is what the run folder's ledger holds when the run starts plus the budget. Before each call, the credits spent or held so far plus the call's are compared with the cap, and the run stops before passing it. Without `--budget` the cap is what the ledger holds plus the estimate and a quarter more, for retries. A call the cap stopped is left unmade in the ledger (only a `stopped` line names it), so the same command run again makes it, with no `--again`: the budget counts each run's spending, not the folder's, so one run's spending never stops the next at its first call (`theme_generate::tests::a_run_stopped_by_its_budget_makes_the_rest_next_time`) |
| The balance | A run whose estimate is over the account's balance stops before the first call |

Donkey Kong with kitTK's sheets of 2026-11-03 (riso-site): 13 calls, 176 credits ($1.76): 4 refs and 3 pictures on `gen4_image` at 8, 6 sheets on `gpt_image_2` high at 20. Cap 220 with the retries' quarter.

### The run folder

`$GP_HOME/work/theme-runs/GAME/STYLE/` unless `--run DIR`:

| File | Holds |
|---|---|
| `ledger.jsonl` | A line for every step of every call: `submitting` (synced to disk before the request is sent), `submitted` (the task id), `rejected` (an HTTP refusal, which costs nothing), `ended` (the status, the credits it cost, the failure code), `downloaded` (the result's path and SHA-256), `stopped`. Each line has `spent`, the running total. A call is keyed by its id and the hash of its request (model, ratio, prompt, references). Each line goes to the file whole, with its newline, in one write on a file opened for append, so several runs in one run folder at once never write inside each other's lines (on a local file system; a network file system may not keep that). A reader leaves out a last line with no newline, the unfinished tail of a run that was killed or is writing now, and says nothing; the next line written starts on a line of its own. An earlier line that doesn't read is left out with `ledger line N unreadable, left out`: its call's step is then unknown, so a lost `submitted` line has its task made and paid again unless the result is already downloaded, and a lost `submitting`, `ended` or `rejected` line makes the total wrong until the call ends (GitHub issue 118) The ledger is kept in more than one file. `ledger.jsonl` is the one a run appends to. Before a run's first line, a `ledger.jsonl` last written in an earlier month (UTC), or one past 512 kB, is renamed to a part beside it: `ledger-YYYY-MM.jsonl`, then `ledger-YYYY-MM-b.jsonl` and on by letter for more parts in one month. A part is never written again. Every reader reads the parts in that order and `ledger.jsonl` last, as one ledger. Each line written since GitHub issue 177 also says `provider` (the service, `runway`) and `unit` (what its cost counts, `credits`); a line from before has neither and is Runway's, in credits. No file of it nears the size a games repo's commit hook refuses. |
| `plan.json`, `estimate.txt` | The last plan and estimate |
| `requests/` | The body of every request sent, with no key |
| `run.lock` | The process id of the run using the folder; a second run on it is refused while the first is alive |
| `piece-themes/PID-N/` | With `--enhance --theme`: the view of the theme holding only its cut rules that one call cuts its pieces through, a folder of that call's own, removed when its pieces are cut |
| `theme/`, `contact.png` | The fitted theme and its contact sheet |

Run the same command again to continue. A call whose result is downloaded is never made again (unless `--again`); a task that was in flight is polled, not made again; a task that succeeded and wasn't downloaded is fetched again for a fresh URL. A call that changed (a new prompt, a new reference) has a new key and is made. The one gap is a kill between the request and the line that names its task: the call is counted as held at its estimate and made again, so it may be paid twice. That window is the time of one HTTP reply.

The pose editor's GENERATE runs each pose's call in a thread of gp serve, so calls for different poses of one run go at the same time; a second GENERATE of a pose still being made is refused. Until 2026-12-02 every call built its view of the theme in the one folder `RUN/piece-theme`, removing it first. Two calls started together took turns emptying and filling it, and the one that linked a file the other had just linked failed with only "File exists (os error 17)", after which the pose made alone worked (GitHub issue 104, six poses sent at once). Each call now has a folder of its own, and a failure there names the file. A GENERATE also leaves the run's kept options (`poses/enhance.json`) as they are: it used to write its pose's options there and put the run's back when it ended, so a GENERATE of another pose started in between read one pose's options as the run's. The test is `theme_generate::tests::calls_started_together_on_one_run_each_get_their_own_view_of_the_theme`.

### Approved characters

A frame of a cast member made alone drifts into another figure, so each one is sent with a picture of that member the person picked. A run's `approved/NAME.png`, beside its sheets folder, is NAME's approved picture, sent with each of NAME's cells. No command writes one now (the command that did was deleted in issue 276; a pose's approval is the pose editor's), and the ones already there are still read.

The owner's rule for a character's words (2026-11-30): a new pose of a character that has approved poses copies their prompt nearly word for word, with the same references, and changes only the pose sentence. A reworded description moves the look even when the references are the same. Read an approved pose's saved prompt before making a new one. Nothing in gp holds this yet (GitHub issue 91).

The owner's rule for a ported game's characters (2026-11-28): each frame starts from a crop of its own original frame and is enhanced, not redrawn from nothing. Every call sends the crop with its outline and the character's approved picture, and the result must match the original's outline, since the game lays its own sprites against it.

| File, in the folder that holds the sheets folder | Holds |
|---|---|
| `approved/NAME.png` | The approved picture |
| `approved/NAME.json` | `gp-approved 1`: `name`, `file`, `sha256`, `approved` (seconds since 1970); `from`: the picture it was copied from, its `cell`, the `run` and `sheets` folders, and, from the cell's enhance record beside it, the `prompt`, the `model` and the whole record as `made`; `replaced`: the picture it replaced (its kept `file` and `sha256`) and that one's record, or null |
| `approved/replaced/NAME-SECONDS.png` | A picture an approval replaced, by the time it had been approved |

Approving the same picture again changes nothing. `gp theme generate --enhance` then sends each cell's member's approved picture with its call, tagged by the member's name (lowercase, `_` for anything else; `@character` where that isn't a tag), with the line asking for the same character with only the pose changed. A cell from sheets written before cells named their member takes the approved member whose name starts its pose words. `--character TAG=FILE` overrides it: given, only its pictures go. A pose whose whole prompt the pose editor set keeps that prompt word for word, as with `--character`; the approved picture still goes with it. When an agent runs the call (`GP_CALLER`, `AI_AGENT` or `CLAUDECODE` set) and the cell's character has a pose approved in the pose editor, the cell's prompt is that approved pose's prompt with only the pose sentence (the one beginning "Pose and expression") changed: a pose with no prompt kept gets it, with the pose sentence gp wrote for the cell, and its record (`RUN/poses/CELL.toml`) names the approved pose as `copied_from`; a kept prompt, `--enhance-words` or `--enhance-add` that adds or drops a sentence outside the pose sentence is refused with each sentence listed, in a dry run too. An approved pose's record also keeps the prompt and references of the call that made its picked picture (`approved_prompt`, `approved_refs`), so a prompt edited after approval is never taken for the picture's own. A prompt the person set in the pose editor is theirs and is sent as it is ([the pose editor](mechanic-page.md#the-pose-editor); `gp_mcp::pose::worker_prompt`). The code is `crates/gp-theme-cli/src/theme_approve.rs`; `theme_approve::tests::an_approved_character_goes_with_each_of_its_frames` checks it.

### Errors and refunds

As Runway documents them (https://docs.dev.runwayml.com/errors/errors/ and errors/task-failures/, read 2026-11-03):

| What | What gp does |
|---|---|
| HTTP 429, 502, 503, 504, or no reply | Waits with exponential backoff and up to 50% jitter, and tries again; after 8 refusals in a row the run stops, to be continued later |
| HTTP 401 | Stops: the key is wrong |
| HTTP 400, 404, 405 on a request | That call fails with the service's own reason, read from its reply (`theme_runway::refusal`: "HTTP 400: promptText: Too big: expected string to have <=4000 characters"), in the run's text and, for a pose made from the editor, in `poses/CELL.making.json`'s `why` (`theme_generate::failure`). The calls that need it are blocked. An earlier result still in the call's place is not scored again, so no outline line of an earlier candidate stands as the reason (GitHub issue 108; `a_call_the_service_rejects_fails_with_the_services_reason_and_no_outline_line`) |
| A task PENDING, THROTTLED or RUNNING | Polled from `--poll-ms` (2 s) up, half again each time, to 15 s, with jitter |
| FAILED with `INTERNAL*`, `INPUT_PREPROCESSING.INTERNAL`, `THIRD_PARTY.UNAVAILABLE` or no code | Refunded; made again up to `--retries` times |
| FAILED with `SAFETY.*` or `ASSET.INVALID` | Not made again. `SAFETY.INPUT.*` keeps its credits, as the task's `cost.credits` says |
| SUCCEEDED | The cost is the task's `cost.credits`; the output is downloaded at once, since its URL expires in 24 to 48 hours |

### What is sent

For an original game, only the sheets folder's files (grids, a stage's geometry guide, prompts), the run's own results, a style card's own pictures, the pictures named with `--ref`, `--shape`, `--face`, `--character` or `--swap`, and the cast's approved pictures (`approved/NAME.png`). gp refuses to send a file under the lifted assets (`$GP_HOME/work/assets`), the ROMs (`$GP_ROM_DIR`), a theme kit's local part (`$GP_HOME/work/theme-kits`), or one named `reference*`, and refuses `--enhance`. For a ported game (one with a `roms.toml`) a file under the lifted assets or the local part may go too when it is a small piece, a PNG at most `SMALL_PIECE` (256) pixels a side whose name doesn't start with `screen`: the piece `--enhance` cuts from the player's romset, or a `--shape` reference. A theme of a ported game can't be played or passed off without that ROM, so a crop of the original helps the model and takes nothing from anyone (the owner, 2026-11-28; `theme_generate::forbidden`). The ROMs and `reference*` are refused for every game. No prompt goes that holds a word of the words file's `deny` list: every prompt of the plan, and each cell's retry prompt, is held to it before anything is paid, as a problem of the dry run's plan and a refusal of a paid run, the same check `gp theme sheet` makes of the prompts it writes. A reference made by an earlier call is sent as a data URI of the downloaded file when it is under the API's 5 MB, else as a fresh URL of its task's output.

### A pose's figure box

A pose's original can hold more than its figure: an object the game draws itself, in a tile above or beside the figure, that the prompt tells the model to leave out. For such a pose the piece gives no hold on where the figure goes. A result of the piece's own shape is kept point for point, so the figure lands wherever the model drew it, and the fit box gp works out is the box of all the original's solid pixels, the object included. On 2026-12-02 one such pose, three tiles tall with the figure in the middle tile, came back with its figure's bottom edge between 61.8% and 67.5% of the frame over nine tries, against the original's 66.7%, and each short one showed a strip of background under it (GitHub issue 109).

A pose can say where its figure is: `figure_box = [x, y, w, h]` in its record (`RUN/poses/CELL.toml`), a box in the pixels of its original as the pose editor shows it (`RUN/poses/CELL/original.png`, 4 pixels a game pixel). The pose editor sets it with four numbers under the original. Setting it makes no call, and it is refused on an approved pose, as any change to a pose's own parts is. A record without the key behaves as before.

| With a figure box | What gp does |
|---|---|
| The paste | The result's figure (the box of its solid pixels) is fitted onto the box by the rule a padded result already follows: one scale both ways, to the box's height, standing on the box's bottom row, centred across it. This holds for a result of the piece's own shape too. The rest of the cell is cleared to the backdrop |
| APPROVE | The same, from the record as it is at that moment (`theme_generate::paste_of`): a candidate made before the box was set is placed by it with no new call. `poses/CELL/frame.json` keeps the paste without the box, so a box cleared is the old placement again |
| `@outline` | Cut from the box alone: every pixel outside it is backdrop (`theme_generate::outline_in`), so the object is not in the silhouette. The box follows the piece through `--rotate` and the padding |
| The outline score | Measured inside the box, in the piece and in the result (`figure_region`): an object the result rightly leaves out no longer counts against it |

The tests are `theme_generate::tests::a_pose_with_a_figure_box_stands_its_figure_on_the_boxs_bottom_row` (a made-up piece three tiles tall, results with the figure drawn 3% high and 3% short; without the box the paste is byte for byte the point for point one), `a_pose_with_a_figure_box_has_its_outline_cut_and_scored_inside_the_box`, `pose::tests::a_poses_figure_box_is_kept_in_its_record_and_locked_with_it` and `mechanic::server::tests::a_poses_figure_box_is_set_from_the_page_and_approve_places_by_it`. The box does not change what `gp theme fit --large` cuts from the cell, and it is not used for a part sent alone with `--part-box` or for a frame cut with `--slices`.

### What the paste clears

A pose's result comes back on a flat ground: magenta, or its character's `ground` (green, blue, cyan or yellow, for a character whose own colours are near magenta). The paste cuts that ground away before the figure goes into its cell (`theme_fit::clear_ground`, called by `theme_generate::paste` with the ground the pose was sent on; `paste_of` reads it from the character each time). GitHub issue 237 has what it was before.

| Step | What |
|---|---|
| Ground's colour | The mean of the edge pixels near the edge's commonest colour, among the edge pixels near the ground the pose was sent on when a twentieth of the edge or more is near it. A model paints the ground in a shade of its own, so the colour is read from the picture; a candidate made before its character's ground was changed is cut by the ground it has |
| Flood | From the edges, through every pixel within 40 (RGB distance) of that colour, and through a ground that shades off (a lighter corner): a pixel within 100 of it and within 12 of the ground pixel it is reached from |
| Pockets | Ground the figure shuts in (between an arm and the body, through a racket's strings), which the flood doesn't reach: a patch of 8 joined pixels or more within 56 of the ground whose middle pixel is within 50 of it, half of which are within 12 of the patch's own middle colour, and whose middle colour's strongest channel is no more than 8 under the ground's. A patch that fails one of the three stays as the figure's own |
| Shaded pockets | Ground the figure shuts in that the model lit or shaded, by the ground's hue, for a character sent on a ground his layer names (not magenta) whose own colours are all 255 or more from it by the distance `--ground` picks a ground by (the sum of the channels' differences, `gp_mcp::layers::pen_distance`; no nearer than black or white is to any ground). His colours are those of the originals of all his poses (`theme_fit::own_colours`; `paste_of` reads them each time). A patch of 8 joined pixels or more is cleared when each of its pixels is within 24 degrees of the ground's hue, has a spread (strongest channel less weakest) of at least 35 hundredths of its strongest channel, a strongest channel of 112 or more, and is nearer the ground's colour than any of his own, and no pixel of it is beside the ground the flood cleared or on the picture's edge (such a patch is the outline's rim). A figure pixel within 2 pixels of such a pocket whose ground channels lead its others by more than 12 has that lead taken off them (on green, its green brought down to the larger of its red and blue) |
| Shadow | The shadow the model casts under the figure on the ground (a prompt asking for soft shadows gets one), for the same characters as shaded pockets: a joined patch of pixels within 24 degrees of the ground's hue with a spread of at least 35 hundredths, at any brightness, each nearer the ground's colour darkened to its own brightness than any of his own colours, beside the ground the flood cleared, and thick: one of its pixels has the patch all round it 3 pixels each way. A rim of the ground's shade along the outline, three pixels wide or less, is not one |
| Rim | The soft edge between the figure and the cleared ground, by `theme_ops::strip_rim`, as before |

Only shaded pockets go by hue, and only for a figure with no colour near his ground. On 2026-12-08 the paste left 1,434 to 1,654 green pixels inside the safety pin in each of the fitted pictures of Last Call's redpin (EZ01, EZ03, EZ04, EZ05) and goldpin (EY01, EY03, EY04): the model painted the ground inside the pin 22 dimmer than the ground round him and 32 to 56 from it, so no pocket by the step before, and the theme cleared them with a script of its own (`clear_ground_left.py`, the same tests for green). Refitted with the shaded-pocket step, those pictures hold none, and of the 104 approved poses on green or cyan the others changed in at most 86 pixels each, all in a pocket or at its edge; the four on magenta tried did not change. A ground with the hue of the figure's own colours is what `--ground` is for: a character with a green of his own on green, or a light blue one on cyan, keeps every pixel, and a pocket of his stays the ground's colour.

The shadow step came on 2026-12-09. Last Call's blue round guest (EG03) was picked on green with a shadow of 3,140 pixels under his legs, from 57 to 135 bright, and the fit drew it as a green strip under him in both his pictures. A full refit of the theme's 467 approved poses with the step changed three poses' pictures and no other: EG03's two, the bank 3 crested guest's EE03 (a green strip under him, 98 and 304 pixels), and a cyan-ground punk's head (FA02, 471 pixels of cyan rim along his outline joined to a thick patch, and 381 edge pixels shaded again).

Until 2026-12-08 every pixel of strong red and blue over a weak green was cleared wherever it was, whatever the ground. That was added for magenta left in pockets (the owner, 2026-11-29), and it took the lighter skin of a pink-purple figure sent on green and the pinks of a purple hat on magenta, while the green pockets of the first stayed. The pocket's numbers were set on the 290 picked pictures of one theme: its pockets had their middle 33 to 49 from the ground round the figure, nine tenths of their pixels flat, and were at most 6 dimmer; a purple hat's rim light had its middle 46 to 55 away, and each patch of it failed on distance, evenness or brightness. On those 290 the old rule took 1,562,798 pixels by hue; the new one clears 939,352 in pockets and keeps 9,077 pixels in patches near the ground's colour, 3,573 of them one hat's rim light.

`gp theme fit --large` cuts a pasted cell from its sheet by the sheet's key itself and nothing else (`theme_fit::clear_pasted`, for a cell with an enhance record). It used the sheet fit's flood over key-like pixels, which walks from the cell's ground into a pink figure wherever its dark outline has a gap.

`gp theme pose sheet` shows a candidate whole on its ground, so it says what an approval's paste would cut: for each candidate, in its JSON, `paste` with `ground`, `figure`, `pockets`, `pocket_share` and `ground_left`, and a line for each candidate with pixels cleared inside the figure or ground-coloured pixels kept. A large count of the first on a figure with no gap in it means the figure holds the ground's colour: give the character another `ground`. A count of the second is where to look for ground showing.

Poses approved before a change to the paste are brought through it with `gp theme refit GAME THEME --scale N -o FOLDER` at the theme's own scale ("A theme at another scale"), with `--only CELL,...` for some of them. No approval is entered and no pose record changes.

The tests are `theme_fit::tests::a_made_pictures_ground_is_cleared_by_its_own_colour_and_in_its_pockets`, `a_pocket_is_flat_bright_and_near_the_ground_and_the_figures_pinks_stay`, `a_shaded_pocket_goes_by_the_grounds_hue_and_a_figures_own_green_stays`, `the_figures_shadow_on_the_ground_goes_and_the_rim_stays`, `a_characters_own_colours_are_those_of_all_his_originals`, `a_pasted_cell_loses_the_key_itself_and_no_pink_of_the_figure`, `theme_generate::tests::the_paste_clears_the_poses_own_ground_and_keeps_a_pink_figure` and `theme_pose_sheet::tests::the_sheet_says_what_the_paste_cuts_from_a_candidate`.

### Pruning old candidates

Every result a call makes for a pose is kept as a candidate, its picture in `RUN/poses/CELL/SHA.png` and a line in `RUN/poses/CELL.candidates.jsonl`. Nothing cleared them: on 2026-12-02 one run held 249 candidate pictures (345 MB) for 36 poses, 202 of them (281 MB) older than their pose's approved picture (GitHub issue 113).

`gp theme pose prune GAME THEME` lists, for each approved pose, the candidates made before its approved one, with each picture's size and the sum, and writes nothing. With `--write` it removes those pictures. A pruned candidate's line stays in the pose's candidates with `"pruned": true`, so the round, the model, the credits and the prompt every call sent are still on record; only the picture goes. `--keep N` leaves the newest N of the older candidates of each pose (0 unless given).

| Left as it is | Why |
|---|---|
| The approved candidate and every candidate made after it | The pose's picture, and what was tried since |
| The picture another pose's look resolves to now | That pose's next call sends it as `@look` |
| The picture a look was when an approved pose's picture was made with it | Its approved references name `look`. The pose's recipe names the candidate ("An approved pose's recipe"). Where a pose approved before the recipe was kept has no such record, it is the newest candidate of the look's pose made by then whose bytes the run kept as a sent reference (`RUN/kept/SHA.png`), else the newest made by then |
| A candidate a file in `RUN/refs/` is a copy of, byte for byte | A face or an extra reference taken from it |
| Every candidate of a pose that is not approved | Nothing is settled for it yet. A layer's draft is tried only on an open pose, so a try's picture is among these |
| `ledger.jsonl`, `RUN/kept/` | What was paid stays on record, and a call can still be replayed from its kept references |

The command's output says each older candidate it leaves and why. A pruned candidate can be neither picked nor approved: `pose_show` and the pose editor carry its mark, the editor draws it with no picture and no way to pick it, and `pose_approve` and APPROVE refuse it. The next round's number still follows the last line. The pictures an approval brought into the games repo (`GAME/themes/NAME-src/pose-run/kept/`) are not pruned by this command: taking files out of the repo needs a card, and that part of issue 113 is open.

The tests are `pose::tests::a_prune_takes_the_candidates_older_than_the_approved_one_unless_in_use` and `theme_pose::tests::the_command_lists_a_runs_old_candidates_and_takes_them_only_with_write`.

### An approved pose's recipe

An approved pose has to be made again later with the same result, so its record keeps all that made its picture, not only the prompt and the tags (GitHub issue 114). Before 2026-12-02 the record's `model` was only what the next call would use, the references were tags with no content (a look named a pose, and that pose's picked picture changes), the model's settings and the versions of the prompt layers were nowhere, and the ledger's line for the paid call was not tied to the pose.

Each candidate's line in `poses/CELL.candidates.jsonl` now also has, from the call that made it:

| Field | Holds |
|---|---|
| `settings` | What the model was sent besides the prompt and the references: `ratio`, `quality`, `background`, and `size`, the result's width and height |
| `references` | Each reference sent: its `tag`, the `sha256` of its bytes, and `from`, what it was: `orig` (the original's frame), `outline` (cut from it, with the `figure_box` used), `look` (pose `pose`'s candidate `candidate`), `own` (the pose's own earlier candidate, sent as `@own`), `pose` (another pose's original), `file` (a file of the run folder, `refs/NAME.png` for a face or an extra picture), `outside` (a file kept outside the run) |
| `layers` | For a pose composed from the theme's layers: each shared layer its prompt held, with the `sha256` of that version in `prompts/history.jsonl` |
| `own` | The pose's own parts then (its `[layers]` table) |
| `call`, `task` | The paid call's key in `ledger.jsonl` and the service's task |
| `figure_box`, `gp` | The pose's figure box then, and gp's version |

A line written before these fields still reads.

APPROVE copies them into the record's `[approved_recipe]` table with the candidate's sha256, its model, its prompt, its outline score, when it was made and approved, and the paste (the cell's `rect`, the box its figure was fitted to, the placement). `approved_prompt` and `approved_refs` stay as they were. A field the candidate's line does not have is the word `unknown`, never left out, and a field that had nothing to say is `none` (a pose with no figure box, a whole-prompt pose's layers):

```toml
[approved_recipe]
candidate = "5f0c...e1"
model = "seedream5.5"
prompt = "Redraw @orig in chalk. ..."
call = "enhance:R02@8d21c4a07b3e5f19"
task = "task-7"
gp = "0.1.0"
made_ms = 1796212345000
approved_ms = 1796212399000
outline = 0.93
figure_box = [0, 64, 64, 64]

[approved_recipe.settings]
ratio = "auto_1k"
size = "512x1024"

[approved_recipe.paste]
rect = [8, 8, 16, 32]
fit_to = [8, 24, 16, 16]
figure = true
placement = "height"

[[approved_recipe.references]]
tag = "orig"
sha256 = "a41b...07"
from = "orig"

[[approved_recipe.references]]
tag = "look"
sha256 = "c9d2...4e"
from = "look"
pose = "R01"
candidate = "c9d2...4e"

[[approved_recipe.layers]]
layer = "global"
sha256 = "17aa...b3"

[approved_recipe.own]
character = "baker"
pose = "Pose and expression, as in @orig: he kneads."
```

The approval's card says what its patch changes of what the game draws (GitHub issue 124). It counts the picture files of `theme/` the patch writes that art.txt draws, lists those no line draws (a pose's fitted part the theme draws through another picture), and names each element record of the theme's source folder that waits to be built again: one that takes a pose of the card by `pose:CELL@SHA` with an earlier picture, or reads a theme file the patch writes. When no picture file art.txt draws changes, the message begins `pose CELL approved in the pose editor: its record comes into themes/NAME-src/pose-run, and no picture file that art.txt draws changes`, expects the game to draw what it drew before, and never says the picture comes into the theme; the card's words for the person say the same. The reply of the approval has `drawn`, `undrawn` and `waiting`. The test is `mechanic::approve_card::tests::an_approval_that_changes_no_drawn_picture_says_so_and_names_the_records_that_wait`.

The approval's patch brings each picture the recipe names by hash that the games repo does not have yet, to `GAME/themes/NAME-src/pose-run/kept/SHA.png`: the look the picture was made with, the pose's own earlier picture, a file of `refs/` as it was when sent (from `RUN/kept/SHA.png` when the file in `refs/` has changed since). A picture of the original's own art is named by its hash only and never brought: the original's frame, its outline, another pose's original, and any file of the run outside `refs/`. It is drawn again from the player's ROM.

No picture a record of the run names as the original's own art comes in, whatever file holds its bytes: a reference tagged `orig`, and an extra picture a pose sends as `orig=NAME.png`.

### Where a pose's record lives

A theme's run has one store (GitHub issue 141). A theme keeps two folders in the games repo: `GAME/themes/NAME`, the built package, and `GAME/themes/NAME-src`, its records. The run's text lives in `NAME-src/pose-run` and nowhere else.

| Place | What it is | Who writes it |
|---|---|---|
| `GAME/themes/NAME-src/pose-run/` in the games checkout, the source | The run's text: each pose's record (`poses/CELL.toml`, with its recipe and its `[kept]` table), its candidates' lines (every candidate's, picked or not), its references (`CELL.refs.json`) and frame, the characters, the prompt layers, the ledger, the plan and the sheets' manifest. And the pictures a person ruled on, in Git LFS as `kept/SHA.png`: each picked picture, each picture of a verdict given with words, and the pictures an approved recipe names | Every command and the pose editor, through one path function (`pose::real`); a commit lands it |
| `$GP_HOME/work/theme-runs/GAME/NAME/` in the home | Pictures and scratch: the candidates' pictures no one ruled on, the originals' frames and pieces cut from your ROM, requests, locks, drafts. Its file `source-run.txt` names the source's pose run it is linked to | `gp theme generate`, the pose editor |

The whole rule:

1. A linked run reads and writes its text in the source alone. The home's run folder holds `source-run.txt`, one line naming `GAME/themes/NAME-src/pose-run`, and each reader and writer of the run's text goes through `pose::real`, which turns a path below the home's run into the source's. There is no second copy to drift from it, and nothing to carry: a commit of the games checkout lands every change.
2. An approval in the pose editor fits the picked candidate into the checkout's `GAME/themes/NAME` (a linked run fits there, whatever folders the run's kept options name), writes the picked picture to `NAME-src/pose-run/kept/SHA.png`, and commits the theme's folder and its pose run as one commit of the checkout, named for the pose and the candidate. `git log` of the theme shows each approval as one commit. When the commit fails (a hook refused it), the reply says why and the files stay in the checkout for a person to commit.
3. `gp theme pose move GAME THEME` makes a run made before linking one store. Without `--write` it lists what it would do. With it, it copies the home's text into the source (a file the source lacks; a file of lines, `.jsonl`, the longer when one is the start of the other), copies each picture a person ruled on that the source lacks to `kept/SHA.png`, and links the run. A file that differs any other way stops it, and nothing is written until a person joins the two, or `--take-newer` takes the newer of the two (the home's by when it was written, the source's by its last commit) and names each. The home's copies are left where they are, and the output lists them: nothing reads them once the run is linked. The candidates' pictures no one ruled on stay in the home.
4. A home with no run folder of a theme is made from the source and linked to it (`pose::seed_home`): `gp theme pose show`, `keep`, `recipe-fill`, `figure-box`, `prune` and `refs`, the pose editor and the pose tools of the MCP server do it at their start and say once that they did. The source's pictures are copied (none is written over), each pose's picked picture is put at `poses/CELL/SHA.png`, where the editor reads a candidate's, and no text is copied. A kept picture whose bytes are not the picture its name says (a Git LFS pointer before `git lfs pull`) is left out and named.
5. A run not linked keeps its text in the home, and a command or the page's reply that changes an approved pose's record there says so in one sentence, with `gp theme pose move GAME THEME --write`. The readers that count poses (`gp theme catalogue`, the ladder, `gp theme pose recipe-check`) read the source when the theme has one, and say in one line when the home has more approved poses than the source.
6. A picture of the original's shape is never in the source: a pose's `orig` and its `outline`. Each is made again from the player's own ROM by `gp theme pose refs --write`, which writes the home only ("The original's pictures, made again", below). The pose editor needs neither to open a pose. The source's `sheets/` holds `sheets.json` and no prompt file, grid or filled sheet of `gp theme sheet`, and a pose's call needs none of them.
7. A decision (`[kept]`) reaches the source through `gp theme pose keep --write`.

`gp theme pose keep --write` and `recipe-fill --write` write the record in the source's `pose-run/poses` in your games checkout. For a run not linked they write the same decision or recipe into the home's record of the same approved picture, so the editor shows it; a home record that is of another picture, or not approved, is left as it is and named. `recipe-fill` takes what the home's record of the same picture knows first, and writes `unknown` over no known field of either. The command then commits the records that differ from the checkout's HEAD there, by path, and pushes nothing. The JSON names the commit as `commit`, with `place` and `same_in_home`; when git refuses the commit, the records stay written and `next` holds the commit command to run once what refused it is fixed. With no games checkout found `--write` is refused, unless the theme has no pose run in its source. No picture of the original's own art is kept in the source by any of this.

`gp theme pose prune` keeps the look an approved picture was made with by the candidate its recipe names, and the earlier picture a pose was made with as `@own`. Only a recipe with no such record falls back to the guess by time described under "Pruning old candidates".

| Command | What it does |
|---|---|
| `gp theme pose show GAME THEME CELL` | Prints the pose and, for an approved one, its recipe. `--run DIR` reads a copy of the run, such as the repo's `pose-run` |
| `gp theme pose recipe-check GAME THEME` | Lists each approved pose: recipe complete, the fields that say unknown, or a picture the recipe names that the run no longer has. A pose kept as approved by decision (below) has a line saying so and counts as done when all its recipe lacks is unknown fields. Exits 1 until every pose is complete or kept so. Writes nothing. It reads the source folder's `pose-run`, and the home only for a theme with none, which its last line says. `--run DIR` as above, `--src DIR` names the source folder |
| `gp theme pose move GAME THEME [--write] [--take-newer] [--src DIR]` | Makes the run one store (rule 3 above): copies the home's text and the pictures a person ruled on into the source and links the run. Lists the home's files that become unused. Exits 1 when a file differs and nothing was written. From a tool it runs at once without `--write`, and as a write with it |
| `gp theme pose calls GAME THEME [--run DIR]` | Holds the ledger to the candidates' lines ("Every paid call leaves a line", below). Exits 1 when the count does not hold. Writes nothing |
| `gp theme pose backfill GAME THEME [--write] [--run DIR]` | Writes the candidates' lines the ledger says are owed ("Every paid call leaves a line", below). Without `--write` it lists them |
| `gp theme pose keep GAME THEME CELL... --why WORDS [--by NAME] [--date YYYY-MM-DD] [--write]` | Writes the decision that the approved pictures of the poses stay as they are ("A pose kept as approved", below). `--remove` in place of `--why` takes it back, in the home alone when the source keeps none (rule 7 above). Without `--write` it lists what it would write. It writes the source folder's record and the home's alike, and prints how the change lands ([above](#where-a-poses-record-lives)) |
| `gp theme pose unapprove GAME THEME CELL... --why WORDS [--land [--commit MESSAGE]] [--dry-run]` | Takes the approval off the poses as the owner said, keeping the rest of each record, and says which `pic` lines of the theme still draw them; with `--land` writes the same into the source's records and stages or commits them by path ("An approval taken off", below) |
| `gp theme pose recipe-fill GAME THEME [--write]` | For poses approved before the recipe was kept: fills it from the candidate's line, the ledger (the call and task of the line that downloaded the picture), the record the enhance run wrote beside the pose's last result when that is still the approved picture (ratio, quality, each reference's hash) and the layers' history (the newest version of each layer whose words the approved prompt holds). What the home's record of the same picture knows is taken first. The rest stays unknown. Without `--write` it lists what it would fill. With it, it writes the source folder's record and the home's alike, and prints how the change lands ([above](#where-a-poses-record-lives)) |
| `gp theme pose refs GAME THEME [CELL...] [--write]` | Makes each picture of the original the records name again from your ROM and compares it by sha256 ("The original's pictures, made again", below). Without `--write` it writes nothing |

The pose editor shows the recipe under an approved pose as one line, "made with MODEL, N references", which opens it as text.

### Every paid call leaves a line

Every paid call of a pose that ended, picture or none, leaves a line in its pose's candidates file, `poses/CELL.candidates.jsonl` (GitHub issue 177). A paid call is one the ledger has an `ended` line of: the service had its task, whatever it cost. A request turned away before any task (a `rejected` line, an HTTP refusal) cost nothing and leaves none. A section of a frame (`enhance:CELL#sK`) is part of its frame's candidate.

| Field | What |
|---|---|
| `call`, `attempt` | The call's key in the ledger and its attempt: one call |
| `origin` | What made it: `generate` (gp theme generate and the pose editor's GENERATE), `make` (gp theme pose make), `remake` (the editor's REMAKE), `edit` (gp theme pose edit), `clip` (gp theme pose clip), or `backfill` for a line written later from the ledger. With no call (gp theme picture; [sprite-editing.md](sprite-editing.md#a-theme-pictures-candidate-by-hand)): `nudge`, `uploaded` or `edited` |
| `from`, `step`, `file` | A hand candidate's source by its sha256 (`nudge`, `edited`), what was done to it (`[{"op": "nudge", "by": [DX, DY], "scale": N}]`), and an upload's file name or the editor an edit came back from |
| `outcome` | `made` (the line is a picture's), `refused` (the model refused it: a safety or moderation code) or `failed` (it ended with no picture otherwise). A line from before has none and is a made one |
| `code`, `reason` | A refused or failed call's code and the service's own words |

A refused or failed line has no picture and is never a candidate to pick: the pose editor, the sheets and an approval read only made lines. `gp theme pose calls GAME THEME` holds the ledger to the lines: the count of finished calls must be the count of calls a made line names plus those a refused or failed line names, and it lists each call no line names and each line of a call the ledger has not finished. `gp theme pose backfill GAME THEME --write` writes what the ledger says is owed: for each picture a `downloaded` line notes, the call, attempt, origin and outcome of its line, or a new line (marked pruned when the run no longer has the picture); for each call that ended with no picture, its refused or failed line. It changes no word of a line that is there.

### The reference rule

The one rule, `gp_mcp::pose::REFERENCE_RULE`, which `gp theme pose make`, the pose editor's GENERATE and its REMAKE check before any call is paid for, and which a refusal quotes:

> A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture.

A pose is a character's when its layers name a character (`prompts/characters/NAME.toml`), and the character's look pose is that file's `look`. A pose of no character is held to no rule. More references than the rule's are no breach of it; `gp theme pose make` sends exactly the rule's.

#### The original's pictures, made again

A pose's record names two pictures of the original by sha256: `orig`, the game's own sprite for the pose, enlarged on flat magenta, and `outline`, its silhouette. Neither is ever kept in a repo, so the copy of a run in a theme's source (`GAME/themes/NAME-src/pose-run`) has the records and not these pictures. `gp theme pose refs GAME THEME [CELL...]` makes each one again from your own ROM and proves it by hash (GitHub issue 129).

It draws the piece as `gp theme generate --enhance` drew it (`gp theme look piece` on the cell's parts from `sheets/sheets.json`, through the theme's cut rules, in the colours of the sheet folder), then takes the same steps the call took: the turn or the gray, the padding to the ratio asked of the model, the outline cut from the figure box, and the enlargement in whole pixels. Those steps are one function for both, so a change to one is a change to the other. The sha256 of the bytes made is compared with the record's.

It prints a line for each reference:

| Line | What it means |
|---|---|
| made and equal | The bytes made have the record's sha256. The line says how they were made, and whether the home's run has the picture |
| made and different | A picture was made and its sha256 is another. The line gives both hashes, the made picture's size in pixels and bytes, and the recorded one's when the home's run has it |
| cannot be made | No picture was made, with why: no romset on this machine, no `sheets/sheets.json` in the run, or a pose that is no cell of it |

Without `--write` it writes nothing. With `--write`, each equal picture missing in the home's run goes into `$GP_HOME/work/theme-runs/GAME/NAME/kept/SHA.png`. That folder is the only place written. A picture whose bytes are not the record's is refused, and so is a home run inside a repository or under a `-src` folder. The exit is 1 when a picture is different or cannot be made. A picture counts as in the home's run when the file there has the record's bytes, and a file of that name with other bytes is written again.

The proof is that the PNG's bytes are equal, and the same pixels can be written as other bytes. A newer version of the crate that writes PNGs, or of the one that packs them, can therefore turn every line to "made and different" on a gp built with it, though no step changed. The line's two sizes are then the same and the pixels are equal. The fix is to prove the records again with that gp: make the pair, compare the pixels with a picture kept under the old hash, and write the new hash into the records through an approval. Until then the test `theme_generate::tests::sent_pictures_of_a_hand_made_piece_has_these_pixels`, which hashes pixels, says whether a step changed.

The records are read from the home's run, else from `GAME/themes/NAME-src/pose-run` in the games checkout, else from `--run DIR`. `--sheet DIR`, `--rules DIR` and `--rom FILE` name the sheet folder, the theme whose cut rules are used and the romset.

What made a pair is kept beside the pose's record from now on: each call adds a line to `poses/CELL.origs.jsonl` with the pair's two hashes, the parts, the least size, the scale the piece was drawn at (`drawn`, as `gp theme look piece` said it), the piece's width over its cell's (`scale`, which the figure box is followed by, and which is the drawn scale only when no part reaches past the cell's size), the turn, the gray, the ratio, the figure box and the cut rules as lines. It holds no pixel of the original and no path, so it may go into a theme's source with the records. The line is written when the pair is made, before the call is sent. A dry run and a call that fails therefore leave a line too. It says how a pair is made and claims no call, and the same pair is written once. A record from before has no such line. For it, the few values gp has used are tried in turn (the theme the run's last call named, then the theme in the games checkout, then none; the sheet folder that call named, then the home's; each scale from 1 to 8; the ratios the pose's calls asked for) until the bytes match, and the line says "found by trying". The colours still come from the sheet folder `gp theme look sheet` writes from your ROM.

The pose editor needs none of this to open or to make a pose again: GENERATE draws the piece from your ROM each time and never reads a kept `orig`. Only `gp theme generate --enhance --replay` reads one.

#### A pose kept as approved

For some approved poses the recipe can never be completed, or the picture was made from a look or from layer words that have changed since, and a remake is no better than the picture that is there. The owner on 2026-12-02, after looking at remakes old against new: for such a pose the approved picture stays (GitHub issue 101). `gp theme pose keep` writes that decision into the pose's record, and the catalogue, the ladder and recipe-check then count the pose as done.

`gp theme pose keep GAME THEME CELL... --why WORDS [--by NAME] [--date YYYY-MM-DD] [--write]` takes one or more cells of the theme's pose run in its source folder (`GAME/themes/NAME-src/pose-run`; `--src DIR` names the source folder), or of the run in the home for a theme with no pose run there. `--why` is required, `--by` defaults to `owner` and `--date` to today, UTC. Every pose is checked before any record is written, and when one is refused nothing is written, each refusal is listed and the exit is 1. Refused: a pose the run keeps no record of, a pose that is not approved, a cell named twice, and a pose whose decision already stands. Without `--write` it lists what it would write:

```
would mark R02: its approved picture 5f0c1d2e3a4b kept as approved, by owner on 2026-12-02: The approved one reads better.
  decided against: its look, pose R01 @ c9d24e07aa10; layer global 17aab3c45d6e
1 pose's decision would be written; nothing was written: give --write
```

The record gains a `[kept]` table:

```toml
[kept]
by = "owner"
at = "2026-12-02"
why = "The approved one reads better."
picture = "5f0c...e1"
look = "R01"

[[kept.looks]]
pose = "R01"
picked = "c9d2...4e"

[[kept.layers]]
layer = "global"
sha256 = "17aa...b3"
```

| Field | Holds |
|---|---|
| `by`, `at`, `why` | Who decided, the day as `YYYY-MM-DD`, and why in words |
| `picture` | The sha256 of the approved picture the decision is about: the record's `picked` then |
| `look` | The pose it took its look from then; left out for a pose with none |
| `looks` | Each look pose then with the picture it had picked: `look`, and every pose the approved recipe names as a look the picture was sent. Left out when there is none |
| `layers` | The shared prompt layers the picture is made from, each with the sha256 of its words then (`none` for a layer the run did not hold): the layers the approved recipe names and the ones the pose composed its prompt from then. Left out when there is none |

The decision counts only while what it names is still so, and gp reads that each time, so a keep never hides a later change:

- The pose approved with another picture, or no longer approved: the decision is about a picture that is no longer the pose's. It no longer applies, the catalogue's row and recipe-check say so, and nothing is counted by it.
- A look pose it names picks another picture, the pose takes its look from another pose, or a layer it names has other words: the pose is stale again. The catalogue's stale line names the change first and says the decision was made against the earlier one, and the recipe counts as not done again.

Words put back as they were, or a look's pick put back, make the decision stand again, since it is held against hashes. A decision that no longer counts is replaced by the next `keep` of that pose, which is made against what is there then. `gp theme pose keep GAME THEME CELL... --remove [--write]` takes the table out of each record, standing or not, and changes nothing else; a pose with no decision is refused, all or nothing as above.

`gp theme pose show` prints the decision after the pose, as `kept as approved by decision, by WHO on DATE: WHY` while it stands and with why it no longer counts otherwise (`kept`, `kept_stands` and `kept_fallen` in its JSON). While it stands, the catalogue's row for the pose's picture has the line `kept as approved by decision, by WHO on DATE: WHY`. The stale reasons that were there when it was made are listed as `decided against:` lines and are not stale reasons (`kept_stale` in the JSON, with `kept_approved`, and `recipe_kept` when the decision settles the recipe). The row's recipe state stays `incomplete` with its unknown fields listed: the decision does not say the recipe is known. It settles unknown fields only. A picture the recipe names that the run no longer has still counts as not done, kept or not. Nothing changes for a pose with no decision.

From a tool, `--write` needs the person's yes, to write the decision and to take it back ([mcp.md](mcp.md)). The command makes no call and touches no picture.

The tests are `pose::tests::a_poses_kept_decision_is_written_with_what_it_was_made_against_and_stands_while_that_is_so`, `theme_pose::tests::keep_writes_a_poses_decision_all_or_nothing_and_recipe_check_says_it`, `theme_catalogue::tests::a_pose_kept_as_approved_says_so_and_a_later_change_makes_it_stale_again` and `theme_ladder::tests::a_pose_kept_as_approved_is_done_in_recipes_stale_and_rebuilds_while_its_decision_stands`.

The tests of the recipe are `pose::tests::an_approved_pose_keeps_the_whole_recipe_of_its_picture`, `pose::tests::a_recipe_is_checked_and_filled_from_what_the_run_still_records`, `pose::tests::a_prune_keeps_the_pictures_a_recipe_names`, `theme_generate::tests::a_candidate_made_by_a_run_keeps_what_its_call_sent`, `mechanic::approve_card::tests::an_approvals_patch_brings_the_pictures_its_recipe_names_and_no_original_art` and `theme_pose::tests::the_commands_show_check_and_fill_an_approved_poses_recipe`.

### A new character's poses

`gp theme pose make` makes every pose of one new character, one paid call a pose, and `gp theme pose sheet` draws the results beside the originals for the owner's picks. The repo skill `character-poses` has the steps in order.

The rule for the references:

- Every pose sends the original and its outline, `@orig` and `@outline`, and nothing else. The original and its silhouette do the work. The character's words (his layer, `--describe`) keep his poses one character: when his poses drift apart, fix the words.
- A reference picture is only for a pose that needs one, and only when the owner asks for it. Then `--look CELL` sends that pose's picture as `@look` with every pose of the spec: its picked picture, else its newest candidate. It may not be a cell of the spec, and it must have a candidate. It is never the default, and no step of the command or the skill suggests it.
- Nothing is approved by either command.

All of a character's poses go in one run. The owner said so on 2026-12-03 and again on 2026-12-04, after a look picture was sent on six poses of a guest: "references are only when required, otherwise we let the model do the work".

```sh
gp theme pose make GAME THEME --character NAME --describe "He is ..." --spec poses.json --dry-run
gp theme pose sheet GAME THEME Y01 Y02 Y03 -o poses.png
```

The spec is a JSON file, one object of cells: `{"Y01": {"pose": "Pose and expression, as in @orig: ...", "extra": "...", "game_draws": "...", "off": ["..."], "scene": "...", "hint": "..."}}`. Only `pose` is required. A field left out is empty, so the spec is the whole of the pose's own parts. `--describe` is saved as the layer `character:NAME` and `--look-features` as `character:NAME:look_features`, each only when its words are new or changed, and empty words (`""`) take a kept one off. The look features fill the theme's look sentence and are sent only with a look. A theme that keeps several scenes needs `--scene NAME` or a cell's own `scene`.

#### The whole character in one run

A theme whose `look_sheet` is on sends a hint sheet as `@look`: one finished pose of the character over swatches of his colours. For such a theme a character is made from his first pose, and `--look-first CELL` does it in one command that can be run again (GitHub issue 225):

```sh
gp theme pose make GAME THEME --character NAME --bank K --spec poses.json --describe "He is ..." --look-first X01 --redo --first-only
gp theme pose make GAME THEME --character NAME --spec poses.json --look-first X01 --rest-only
```

1. CELL is made alone, with no look. The character's kept look is taken off first. With `--redo` so are his look features (unless `--look-features` gives some) and the look that other poses' own references take from CELL. Without `--redo` a pose that names CELL as its look refuses the run, as the pose editor refuses to make a look anchor again.
2. CELL's new picture becomes its pick and the character's kept look. His hint sheet's form (`look_form`) becomes `figure` where he says none.
3. Every other pose of the spec is made with CELL as its `@look`.

`--first-only` stops after step 2, so the owner can look at the first pose before the others are paid for. `--rest-only` does step 3 alone, from the look an earlier run kept, and so does a spec without CELL. Without either flag the run does all three. If CELL's call fails, nothing else is made. A problem in the plan of the other poses stops the run before CELL is paid for.

In a `--look-first` run every pose sends the original, its outline and the look, and nothing else. What a pose kept from older work is handled in two ways:

- References of its own beyond those three (a face picture, its own picture, another pose's original, the run's pictures) refuse the run, and the refusal names `--redo`. With `--redo` the run takes them off the spec's cells itself. The plan says it under each cell, as in `--redo takes @face off its own references`, and the credits count the references that are sent.
- Its own wording of a shared part (`[layers.replace]` in `poses/CELL.toml`) is sent in the theme's place, so it stays by default and the plan names the parts under the cell, as in `keeps its own wording of scene.only in the theme's place (its record's replace): --drop-replaced takes it off`. `--drop-replaced` takes them off the run's cells, and the theme's layers then say those parts. The character part is the run's own either way: it is `--describe`'s words on the first pose and the `colours` poses and is taken off every other pose.

`--describe` is not saved as the character's description in a `--look-first` run, and the description ends empty: the hint sheet says who he is. Its words go with CELL and with each pose whose hint is `colours`, as that pose's own wording of the character part (`replace` in its record), since those calls have no figure to go by. A `--rest-only` run given no `--describe` uses the words CELL was made with.

The form of the hint sheet is decided pose by pose:

- A spec entry's `"hint"` says it: `figure`, `head` or `colours`.
- With none, a pose whose figure is small in a wide frame gets `colours`. The test is on the run's sheets: the cell is listed in two parts or more (`parts`) and its size is wider than tall. In Last Call these are the 111 guest cells of 64 by 32 and 64 by 40 (a guest beside the glass he catches, drinks or throws) and two of the player's; every close pose and every back pose is one 32 by 32 picture with no parts. Sent the whole figure, the model draws such a pose too large and cuts its head.
- Every other pose gets the character's `look_form`, else the theme's `look_sheet_form`, else `figure`.

A form a pose has for itself is kept in its own references (`"hint"` in `poses/CELL.refs.json`), so the pose editor's GENERATE sends the same sheet later, and a later run whose spec gives the pose none takes it off again. The dry run prints each pose's form, as in `sends orig, outline, look (X01's hint sheet, colours), with --describe's words`. A gp serve from before this field does not read it; the command sees that in the pose gp serve reads back and stops before paying.

The command plans in memory first. For each cell it makes the record the pose editor's own-parts route would write, the references, and the prompt composed from the layers. It refuses the whole run, before anything is written or paid, when:

- a cell is approved, is being made, or is not in the run's sheets;
- a prompt names a reference the call does not send, or is longer than the model takes;
- a cell's references would not be exactly the rule's, because its own references keep others;
- the theme keeps no such character and no `--describe` is given;
- `--look` names a cell of the spec or a pose with no candidate, or the look sentence names look features the character lacks;
- a spec says a `hint` for a pose that sends no hint sheet, or `--look-first CELL` is the look of a pose the run does not change, such as another character's;
- a pose has no colour bank to be fitted under (below).

`--dry-run` stops after the plan. It prints each cell's references, its prompt's length against the model's limit and its credits, then the first cell's whole prompt. With `--json` every cell carries its whole prompt (`cells[].prompt`), with `refs_off`, `replaced` and `replaced_off` for what the run takes off and what the pose keeps. It writes nothing and sends nothing, and it does not ask gp serve whether a pose is being made. A `--look-first` dry run plans both steps and exits 1 when either has a problem. Its last line says which: when only the other poses have problems it says the first pose can be made with `--first-only` (`first_problems` and `rest_problems` in the JSON), and a paid whole run stopped by the others' problems says the same.

Without `--dry-run` the command is paid and has the rule `gp theme generate` has: `--yes` or a person's yes at a terminal, and from an agent a card through gp_run. It needs a gp serve running for the home. The calls are made by that gp serve through the pose editor's GENERATE route, over its HTTP API, because gp serve keeps the table of the poses being made and the run folder's lock is held by process. With no gp serve the command stops before it writes. It then writes the layers, each pose's own parts and its references through the functions the editor's routes call, reads each pose back from gp serve and holds the reply against the plan, and makes the poses four at a time. For each pose it prints the state, the new candidate's sha256, its round and its outline score. A cell made again gets one more round beside the first and is paid again.

It ends with the next steps: `gp theme pose sheet` of the cells, to check each pose against its original; the owner's look at that sheet; then, for the cells the owner approved, `gp theme pose approve GAME THEME CELL... --dry-run` and the same with `--land --commit "MESSAGE"` ("Approvals given in words", and the skill's step 10). The approval fits each pose into the theme, under the colour bank the plan's line names (`fitted under colour bank K`) for a pose that goes under one whose cells don't name it.

One character is one colour bank. The game draws one set of sprite codes as several characters by colour bank, and the board's `names.toml` lists the banks it showed each code in (`[banks]`). A pose whose first picture is shown in several banks is therefore a pair, its cell and a bank, and the bank is its character's: `bank` in the character's file of the prompt layers, said with `gp theme pose make --bank K`. Every pose of one character is in that bank, from its original to its `pic` line (GitHub issue 137):

- Look first. `gp theme pose sheet GAME THEME CELL... --banks -o FILE.png` draws each cell's original once for each bank the board shows it in, under `BANK K`, with `OWN` on the pose's own bank. It needs no candidate and makes no call. The pictures are cut into `RUN/pieces/CELL.bankK.png`.
- The piece a call sends, and so the pose's original and outline, is cut in the pose's bank: each board sprite of the piece is named `sprite-NAME@K` for `gp theme look piece`, which draws it in that bank. A pose of one bank is cut as before, in the colours `names.toml` says the game showed it in most (`[most]`, else `[first]`).
- `gp theme pose make`, the pose editor's GENERATE and APPROVE refuse a pose of several banks with none said. The words list the banks and say how to name one. `gp theme generate --enhance` leaves such a cell out and says why.
- An original kept in other colours than the pose's bank is cut again when it is next asked for, but only while the pose has no candidate. Once a candidate was made from it, it stays as it is, since the candidate is compared with it: a later call sends the piece in the pose's bank, says that the kept original stays, and does not rewrite it.
- An approved pose keeps working unchanged. It needs no bank, its piece is cut as before, its kept original is never rewritten on demand, and APPROVE of it with no bank to find fits it as it was fitted.

#### A cell for each colour bank

Two or three characters drawn with the same codes need a cell each. The kit makes a frame, and so a cell, for each bank of a code ("A code the recorded plays showed in more than one colour bank", above), and it reads the banks from either form of `names.toml`: `NAME@K` counted in `[seen]`, or `[banks]` alone in a file written before `[seen]` counted them (`theme_board::read_seen`). So `gp theme sheet` gives a new run a cell for each bank with no step in between. `gp theme look sheet` need not be run again for it.

A run that has work in it is brought over by `gp theme pose banks GAME THEME`, since writing the sheets again would name the cells afresh and orphan the poses made for them. Without `--write` it lists what it would do and writes nothing. With `--write` it changes `sheets/sheets.json` in the run folder:

A sprite code a recorded play first shows after the run's sheets were written (a guest turned to watch the show) has a cell in the kit's next sheets and none in the run. `gp theme pose codes GAME THEME --from DIR --slot SLOT` adds it: DIR is a folder of fresh sheets (`gp theme sheet GAME --style NAME -o DIR`, outside any repo), and each of its cells whose pictures no cell of the run stands for is added in a new sheet after the run's own, under a new name. Every cell that is there keeps its name, its record and its pictures. Without `--write` it lists what it would add; a second run finds nothing to do.

- A cell whose first picture the board shows in several banks takes one bank. The cell keeps its name, and so its record, its candidates, its kept pictures and its place in the pose editor. Its pictures are renamed, `sprite-NAME` to `sprite-NAME@K`, in `parts`, `mirrored` and `pictures`; `frames` and `frame_names` stay. A part the board shows in another bank only keeps its plain name.
- Its bank is the one its fit or its character says (`pose_bank`, below). With neither, the poses of one name (the pose words before the first colon, which the kit gives one figure) take one bank together: the bank most of them with candidates were made in, else the bank most of them are shown in most (`[most]`), the lowest of equals.
- Each other bank gets a new cell, a copy with its pictures in that bank. The copies of one sheet's cells in one bank are a new sheet (`sheet-NN`, the next number, with the next letters for its cells: `B01` is copied as `DD01`), with the first sheet's boxes and a copy of its empty grid, so no two cells share a box of a filled sheet. A new cell's name says its bank: `first guest: waiting` is `first guest, bank 1: waiting`. The pose editor groups poses by that name, so each bank's cells are a character of their own in the rail, under OTHER SPRITES until one has a record. Words with no name take the bank in the cell's `label`.
- A pose approved and fitted with no bank is left as it is, and so is an approved pose that nothing gives a bank. The list names each.
- A cell with no candidate that is not approved has its kept original and piece dropped, so the next ask cuts them in its bank. A cell with candidates keeps its original; the list says when that original shows another bank.

The list names every cell it renames with each picture's old and new name, and every new cell with the cell it copies. A second run finds nothing to do. The sheets' format word stays `gp-sheets 1`: the file has more sheets and cells and no new field. In a linked run `sheets/sheets.json` is the source's, and a commit of the games checkout lands it. Records, candidates, kept pictures and the theme's `pic` lines are not touched.

A cell of one bank says its bank itself. `pose_bank` gives it no bank to add, so its piece is cut from its own pictures, and APPROVE and `gp theme fit --large` write its picture under `pic NAME@K` with no `--bank`. Two cells of one code in two banks are two pictures, so the rule that a shared picture is written from its first cell only does not reach them. `gp theme pose make --bank K` still keeps the bank on the character's layer, and a cell of another bank is refused with both banks named. `gp theme pose sheet --banks` shows a bank's cell in every bank of its code, with `OWN` on its own (`piece_bank` gives such a cell its own bank, approved or not; before GitHub issue 217 it gave none and no column was marked). The cell's pose words are still read from the kit as it is now: a banked picture or frame with no words of its own takes its code's, and the bank stays in the name.

Not done by this command: a new sheet copies its first sheet's prompt files, so a whole-grid call of it (`gp theme generate` with no `--enhance`) would send the first sheet's words. Poses are made one cell at a time, which does not read them.

The tests are `theme_pose_banks::tests` (a made-up run with approved poses: the dry run writes nothing, the write changes the sheets alone, a second run does nothing), `theme_board_kit::tests::two_cells_of_one_code_in_two_banks_are_each_fitted_under_its_own_name` (one whole fit, two `pic NAME@K` lines) and `theme_board::tests` for `[banks]` read as seen.

The colour bank of a pose's fit is decided by one function, `pose_bank` in `crates/gp-theme-cli/src/theme_pose_editor.rs`, for APPROVE and for the bank `gp theme pose make` plans each pose under (GitHub issue 137). It looks at the pose's first game picture:

- A picture named in one bank (`sprite-NAME@K`, a cell of one bank) is fitted as it is named, with no bank added. A character's bank that differs is refused.
- A picture the board shows in one colour bank is fitted plain, as before.
- A picture the board shows in several banks is drawn for more than this figure. Its bank is the character's own when one is kept, else the bank of the theme's `pic NAME@K` line for it, else the bank another pose of the same character is fitted under by `made-from.txt`.
- A pose `made-from.txt` says was fitted plain before stays plain.
- Any other pose is refused, with the banks the board shows and how to say one. APPROVE refuses before it pastes, so nothing changes.

`gp theme pose make --bank K` says the character's bank. It is kept as `bank` in the character's file of the prompt layers (`prompts/characters/NAME.toml`), is no part of any prompt, and is written only by a paid run, before the calls are asked for, so each call is cut in it. The dry run prints `fitted under colour bank K` for each pose and writes nothing. A character whose poses are made already can have one pose fitted by hand with `gp theme fit ... --only CELL --bank K`, and his other poses take that bank.

A fit under a bank writes `pic NAME@K` and leaves the code's own `pic` and `#+ recolor` lines as they are, since they are the other banks' use of the code. A plain fit takes the code's `#+ recolor` lines off and keeps each as a `# fit-cut` note, because the new picture already holds the cut. That is right for a picture one figure owns and wrong for a code several banks share, which is why the plain fit of such a pose is refused. `theme_fit_large::tests::a_banked_fit_cuts_no_recolor_line_of_its_code` holds both.

`gp theme pose sheet GAME THEME CELL... -o FILE.png` reads the run folder and writes the file. A pose that was never made gets its original cut and kept first (below), so the sheet shows a cell before any call on it. Each pose is a column: its original on top, its newest candidate under it, both large, and under them the candidate at the game's size, three times enlarged, all on flat magenta, or on the character's `ground` when he has one (below): a narrow pose is padded with the colour it is drawn on, so a column is one colour (GitHub issue 229). A line over the column says the cell, the round and the outline score. `--all` gives a column for every candidate. `--character NAME` with no cell takes every pose whose record names the character.

A pose's original is made when it is first asked for (GitHub issue 140). Before, only a pose's first GENERATE cut and kept it, so the pose editor showed an empty frame for every pose never made. Now `pose_original` in `crates/gp-theme-cli/src/theme_pose_editor.rs` makes it for the pose editor's `original.png`, the pose's own reply, the lists' small pictures and `gp theme pose sheet`. It runs the code a GENERATE plans its call with, under the options the run's last enhance run kept, and keeps the picture where GENERATE keeps it: `poses/CELL/original.png` and `frame.json`, the cell's piece and outline in `pieces/`, and the line of what made them in `poses/CELL.origs.jsonl`. Nothing is sent, and no record, candidate, ledger line or plan is written. None of those files is the run's text, so none goes into the source. An original that is kept is never made again. When none can be made the reply says why: no enhance run of the theme yet, no ROM, or no such cell in the sheets. The pose's reply carries the words as `original_why` and the page shows them in the original's frame. A pose that failed is tried again after 30 seconds. `gp theme pose make --dry-run` does not ask for an original and still writes nothing. The sheets are read as they are: the kit's parts are not taken again first, as a GENERATE takes them.

The tests are in `theme_pose_make::tests` and `theme_pose_sheet::tests`, the original's is `mechanic::server::tests::a_pose_never_made_answers_its_original_made_on_the_first_get`, and the bank's are `mechanic::server::tests::approve_bank_*`, `a_pose_is_cut_in_its_characters_colour_bank` and `generate_refuses_a_pose_of_several_banks_with_none_said` there, and `theme_pose_sheet::tests::the_banks_sheet_shows_a_pose_in_every_bank_the_board_draws_it_in`. No test cuts a piece from a ROM: the tests put a stand-in where `gp theme look piece` is run. The image service in them is a stand-in on this machine, and the editor is its own routes called in the test's process.

#### A cell for a part of a sprite

A game may draw two things in one sprite: a figure's arm and the lever it holds. A theme that draws the lever apart hides its boxes of the sprite with cut rules (`# fit-cut recolor NAME box=X0,Y0,X1,Y1 1=- ... 15=-`) and lays its own picture there (`also NAME FILE`). The figure's pose then has no lever, and no cell of the sheets is the lever alone.

`gp theme pose part GAME THEME --sprite sprite-NAME-CODE --like CELL [--box X0,Y0,X1,Y1]... [--label WORDS] [--pose WORDS]` gives a run that has work in it one cell for those boxes. Without `--write` it says what it would add and writes nothing. With `--write` it changes `sheets/sheets.json` in the run folder:

- The new cell is a copy of `--like`, a cell of one picture of the sprite's size, in a new sheet of its own (the next sheet number and letter no sheet or cell has). It takes that cell's slot and its box in the grid, so name a cell of the slot the part belongs to. Its `pictures` is the sprite, its `frames` is empty, and its `only` holds the boxes, each `[x0, y0, x1, y1]` with both corners inside the picture.
- The boxes are each `--box`, else the boxes of the theme's own `# fit-cut recolor` lines for the sprite. The theme read is the one the run cuts its pieces through (`theme` in `poses/enhance.json`).
- Every other cell stays as it is, with its name, its record, its candidates and its kept pictures. A second run finds the cell and changes nothing.

The cell's original is the sprite with everything outside the boxes cleared. It is cut from the game by the code that cuts any cell's original, through a view of the theme that leaves out the theme's own cut rules for that sprite and adds a `#+ recolor NAME box=... 1=- ... 15=-` line for each rectangle of the rest (`theme_generate::part_rules`, `cut_rules_for`). The line of what made the original (`poses/CELL.origs.jsonl`) keeps those rules, so `gp theme pose refs` makes it again and proves it by hash from the line alone; a theme's rules would not make it. A run that cuts its pieces through no theme has no art.txt to give the rules a format and a scale, and the cell is refused there with that sentence.

The cell opens in the pose editor and takes `gp theme pose make`. Two things differ from any other cell:

- APPROVE keeps the pick in the pose's record and fits nothing into the theme: a fit would write the part as the whole sprite's picture. The reply's `repo_card` is `{part: true, note}`, and no card is raised.
- `gp theme fit --large` leaves the cell, with a `left CELL` line in its record.

An element record takes the pick as `pose:CELL@SHA` and builds the file the theme lays over the sprite ([formats/element.md](formats/element.md)).

Tests: `theme_pose_part::tests` (the cell added and the others kept, the boxes' pixels only, the original proved by hash from its line) and `mechanic::server::tests::approve_of_a_part_of_a_picture_keeps_the_pick_and_fits_nothing`.

### A pose's clip from a video

`gp theme pose clip GAME THEME --actor A` draws one pose as a clip whose pictures are frames of a video (GitHub issue 379; `actor_make` with `clip` over MCP).

```sh
gp theme pose clip GAME THEME --actor hero --pose wave --video wave.mp4 --loop --count 12
gp theme pose clip GAME THEME --actor hero --play player.cheer --frames-dir frames --fps 24 --rate 12
gp theme pose clip GAME THEME --actor hero --pose wave --words "The hero waves one hand." --seconds 5 --dry-run
```

1. **What it is shown for.** `--pose`: a pose of a version 2 actor's body, by its name in the game's data layer. `--play ENTITY.NAME`: a pose sequence the game's code starts by name (the model's `plays`). `--sprite`: a board's sprite, for a version 1 actor. A sequence starts at its first picture. A pose's loop runs on the look's clock, so the pose may come up part of the way round. A pose plays one loop: the pictures of two would be drawn at once, each at its own length. So a clip with `--loop` on a pose where another clip's loop plays is refused, by that clip's name. `--replace` takes the other off the pose for the new one, and `--play` shows the new one for a sequence, of which an actor may have many. What plays on a pose is its `[[pose.timed]]` pictures on the actor's record.
2. **The video.** `--video FILE` is decoded with `ffmpeg` and its rate read with `ffprobe`. `--frames-dir DIR` takes PNGs by the number in each name, then by the name (`9.png` is before `10.png`; GitHub issue 480), and needs neither. `--words` makes the video with one paid call (below). `--task ID` takes up a call already paid for. `--redo` with none of the four sends the clip's kept recipe again (below).
3. **The frames.** `--count N` (default 12) or `--rate N` a second, between `--start` and `--end`. With `--loop` and no `--end` the clip ends at the frame of the video's second half most like its first. An end frame that is the first one again is left out. The command says which frames it took, and how large the step from the last back to the first is beside the usual step.
4. **The cut.** The background is cleared (`--key`, or the commonest colour at the frame's edge) with its rim, and specks go. Then every picture is cut by one crop box (the one that holds every picture's figure), one scale and one foot point. The scale makes the figure of the first picture as tall as the still (`--height` says another), and its foot stands where the still's does. For a video gp asked for, that is the video's first frame. The still is the pose's own picture, else the actor's first pose with one; `--still` names another.
   The background goes by its hue, not by how near its colour a pixel is (`clip_key`): a paler glow of it round the figure and its shadow are background too, and a grey or another hue is figure. The edge is part clear, pulled in by under a pixel, with the background's part taken out of its colour, since a video keeps colour at half size and it runs two or three pixels over the outline. For a character with nothing of the background's hue, that hue is taken out of the whole figure as well, which clears the background's light on it; otherwise an area of that hue the figure shuts in stays when it has none of the background's own colour. A figure with a colour near the background's hue (a purple outline on magenta) keeps its outline and is not cut clean: choose a background far from every colour of the figure. Measured on two 3 second loops of a made-up character, 73 frames of 960 by 960 each: the kept pixels of the background's own hue (within 14 degrees of it, three tenths as strong and more) were 14,357 in the worst frame on green and 7,072 on magenta by the cut before, and 95 and 31 by this one, none with the hue taken out; 31 to 42 ms a frame on the published build.
5. **The time.** The video's own speed at 60 game frames a second, or `--hold N` game frames a picture. A clip plays once and the pose's own picture shows after it; `--stay` keeps its last picture and `--loop` goes round.
6. **What is written.** The pictures in `theme/art/clips/CLIP/`, the timing as the pose's `[[pose.timed]]` entries on the actor's record or a behaviour record, and art.txt built from the records. The clip's folder is the command's own: made again, it replaces what it held. A theme whose art.txt is not what its records make is refused, since a build would lose the difference.
7. **The review.** The clip is one candidate of the cell `clip-CLIP` in the theme's run, an animated PNG, proposed for the owner. The pending page plays each take from its own pictures and their times, at the game's size and larger, with play and pause, a picture back and on, and the speed (1x, 0.5x, 0.25x). The ground behind it is the page's own, grey, black, white or a checker, since a cut's faults show on one and hide on another; an older take, whose pictures a newer one replaced, plays on the key colour. Beside it are the still it started from and what its recipe keeps, and under it the model's video and the driver where the run has them, which are for looking. An approval is of the whole clip, and it keeps the candidate's recipe as a still's does (`[approved_recipe]`). The recipe of a clip a move drove names the move, `driven_by` with its name and its video's sha256 ([moves.md](moves.md#driving-a-clip)). An approved clip is made again only with `--redo`.

`--dry-run` writes nothing. `--preview FILE` keeps the clip as an animated PNG, or with `--words` the frame a call would start from.

How far a character drifts from its still depends on the model. On one made-up character a model that took the still as its first frame alone changed him after that frame and then held, 93.8 to 115.0 game pixels tall, and one that took it as the last frame too stayed on it, 93.2 to 96.5. The command reports the figure's least and most height and how far its mean colour moves, and the owner judges the rest.

#### The paid call

`--words` sends one `POST /v1/image_to_video` that starts from the still on its ground, one flat colour. The still is the pose's approved candidate where the run has it, else the theme's picture. The dry run prints the model, the length, the size, the seed, the still's hash, the ground and why, the layers that went into the prompt, the cost and the prompt, reads no key and makes no call. A real call asks the person first, as every paid call does, keeps its lines in the run's ledger (`clip:CELL`) and its video in the run's `clips/`, so it can be cut again for nothing with `--video`.

The models it offers, from Runway's [pricing](https://docs.dev.runwayml.com/guides/pricing/) and [models](https://docs.dev.runwayml.com/guides/models/) guides and its [OpenAPI spec](https://docs.dev.runwayml.com/openapi.json), read 2026-12-24. A credit is $0.01.

| Model | Seconds | Sizes | Credits a second | Shortest call | Takes the last frame | Seed |
|---|---|---|---|---|---|---|
| `gen4_turbo` (default) | 2 to 10 | 960:960, 1280:720, 720:1280, 1104:832, 832:1104, 1584:672 | 5 | $0.10 | No | Yes |
| `gen4.5` | 2 to 10 | The same | 12 | $0.24 | No | Yes |
| `kling3.0_standard` (default with `--loop`) | 3 to 15 | 960:960, 1280:720, 720:1280 | 9 without sound | $0.27 | Yes | No |
| `seedance2_mini` | 4 to 15 | 640:640 and four more at 480p; 960:960 and four more at 720p | 7 at 480p, 15 at 720p, 28 at least | $0.28 | Yes | Yes |

With `--loop`, a model that takes the last frame is sent the still for it too. Sound is turned off where a model makes it.

`--move NAME` sends one `POST /v1/video_to_video` in place of it: a move of the library drives the character, on `kling_4` or `kling_4_flash`. The dry run, the yes, the ledger and the recipe are the same. [moves.md](moves.md#driving-a-clip) has its flags, its prompt, its backdrop and its cost.

**The prompt** is composed from the theme's prompt layers, as the character's stills are ("Prompts in layers"; `layers::compose_clip` calls `layers::compose`): the theme's `global`, its `lighting`, the character's description, then your words, then the clip's own sentences (the character stays as drawn, with his look features named; a locked camera; the whole figure in the frame; one flat background; for a loop, that it ends where it starts). A clip sends its first frame and no reference, so no reference's text goes, and a sentence of the shared words that names one (`@orig`, `@outline`, `@look`) is left out. A theme that keeps no `lighting` sends gp's own: flat even light, the same in every picture and frame, and no light, reflection, tint, glow or rim of the background on the figure. A theme with no prompt layers sends your words and the clip's sentences, as before. A prompt that asks for light of the ground's own colour is refused (below).

**The ground** is one of the stills' five: magenta, green, blue, cyan, yellow. The clip takes the one the character keeps (`ground` in his layer, the one `gp theme pose make --ground` keeps). For a character who keeps none it takes the one the theme prefers (`ground` in `prompts/theme.toml`) when the figure keeps clear of its hue, else the one farthest from the figure's hues, and says which and why. `--ground NAME` says another, and when the clip is made (not on a dry run) it is kept for the character, for his later clips and stills. The dry run says how each ground suits the still, and `gp theme actor check` says the same for every actor with a picture, before any video is paid for:

```
ground: green (the theme prefers magenta, which the figure's colours rule out; this one is the farthest from the figure's hues)
  magenta: 3° (#4B274B; 29882 of 122846 pixels within 45°); green: the figure's nearest hue is 79° away; blue: 12° (...); cyan: the figure's nearest hue is 70° away; yellow: 19° (...)
  green is safe: 0 of the figure's 122846 pixels are within 45° of its hue; safe: green, cyan
```

The rule is one function, `gp_mcp::layers::ground_fits`, which `gp theme pose make`'s proposal uses too. It looks at every solid pixel of the figure, outline and shading included, by hue. A ground's distance is to the nearest hue that one pixel in 200 of the figure has, so a stray pixel rules nothing out, and a near-grey pixel (its strongest channel under 24 over its weakest) has no hue. A ground is safe when that distance is 45 degrees or more; the grounds are 60 apart. When no ground is safe the check says so: change the design, or accept a harder cut. The cut takes the ground's hue out of the whole figure only for a still the check found clear of it. So design a character with the ground in mind: keep him, outline and shading too, clear of one ground's hue.

**The recipe.** A made clip keeps what made it, as an approved still does: the prompt as sent, the layers by the hash of their words, the model, the seed, the still by its sha256, the hash of the frame sent, the ground, the length, the size and the loop flag. A seed is asked for where the model takes one (a new one unless `--seed` gives it), so it is known. The recipe is on the call's `submitted` line in the run's ledger (`recipe`) and on the clip's candidate (its `prompt`, `model`, `layers`, `own`, `references` with the still, and `settings`, beside the frames, crop, scale and foot it had); an approval copies it to the record. `--task`, and `--video` of a video the ledger knows, keep the call's recipe on the new cut. `--redo` with no `--video`, `--frames-dir`, `--words` or `--task` sends the kept recipe again unchanged, one paid call that asks first, and its dry run prints it. It is refused when the still is no longer the picture the clip started from. A clip made before 2026-12-26 keeps no recipe.

Runway sells about 30 more, which the command does not offer. Credits a second, the same day:

| Model | Credits a second | Seconds |
|---|---|---|
| `veo3.1`, `veo3.1_fast` | 20 and 10 without sound, 40 and 15 with | 4, 6 or 8 |
| `kling2.5_turbo_pro`, `kling3.0_pro` | 12 | 5 or 10; 3 to 15 |
| `kling_4`, `kling_4_flash`, `kling_4_5` | 12.56 at 720p (promotion); 9.4; 6.6 at 480p | 3 to 30, 3 to 20, 3 to 45 |
| `seedance2`, `seedance2_fast`, `seedance2_5`, `seedance2_5_flash`, `seedance2_6` | From 14, 11, 20, 13 and 32, with a least cost a call | From 4 |
| `wan3`, `happywan` | From 5 | 2 to 30, 2 to 45 |
| `hailuo3`, `h3_max` | From 10, from 5 | `h3_max` 5 to 15 |
| `grok_imagine_1_5`, `grok_imagine_1_5_lite` | From 10, from 2, and 1 for the start frame | 1 to 15 |
| `pixverse_v7` | From 3.6, 11 a call at least | 3 to 60 |
| `gemini_omni_flash` | From 10 | 3 to 10 |

#### How many pictures a look can hold

A pose's clip can have more pictures than the model's clip for it ([the look format](formats/theme.md)). A look of 650 pictures in one clip, each 68 by 80 pixels of noise-like texture (6.3 MB of PNGs in all), passed `gp theme look check` in 2.7 s with a release gp on an M-series Mac (0.4 s for the same theme with one still), and `gp theme build --check` in 0.01 s. Cutting it took 5 s with a debug build. How long a browser takes to load it was not measured (2026-12-24).

### What waits for the owner

`gp theme pending GAME THEME` lists everything of a theme that waits for the owner's verdict, and the pending page shows the same list (`screen.html?page=pending&look=THEME`, docs/mechanic-page.md, "The pending page"; GitHub issue 240). Point the owner at the page in place of a sheet file: it fills by itself, the newest group on top, with one picture for each round.

```sh
gp theme pending GAME THEME
gp theme pending GAME THEME --json
```

A picture waits when it is a candidate, not pruned, of:

- a pose not approved;
- a pose a character takes his look from (`look` in his file of the prompt layers), kept and not approved;
- an approved pose, made after its approval (a candidate newer than `approved_ms`; a pose approved before that was kept has none), unless the owner turned it down keeping what is approved ("Keeping what is approved", below);
- an element whose record is a prompt's, with no `[approved]`, or made after `[approved].at_ms` and not turned down.

An element's candidate its record's steps could not build (its candidates line's `not_built`, as `gp theme element candidates` says it) is listed with `can't be built:` and the reason: it can't be approved as it is. The page says the same under its picture. A reason saved when the record's steps were others (the line's `steps_sha`, the hash `gp_mcp::element::steps_sha` of the record's steps and its outputs' files, pictures and sizes, is not the record's now; or the line has none and the record's file was written after the line was made) is the older record's (GitHub issue 244): it is listed as `said it couldn't be built when its record's steps were others (...)` with the command that builds it again, `gp theme element candidates GAME THEME ID --rebuild --write`, it is `not_built_old` in the JSON, and an approval is not refused on it: the approval builds the candidate from the steps as they are. Test: `theme_pending::tests::a_not_built_reason_from_an_older_record_is_marked_so`.

Each picture has its label, the words the owner names it by (`FL01 R2`, `credits-car R1`: a round number is one candidate of its pose or element), its full sha256, when it was made and, for a pose, its outline score, its character and his colour bank. The poses are grouped by character and the elements are a group of their own; the group whose newest picture is newest comes first. For an approved pose made again the approved round is named beside it. `--json` has the same list with the counts, and each character's approved poses by cell. The run folder is read from the home (`--run` names another) and the element records from GAME/themes/THEME-src in the games checkout (`--src`). Nothing is written.

The owner's verdicts (`RUN/verdicts.jsonl`, below) are read with it: a picture sent back is listed under its pose with `sent back` and the owner's words until a round made after the send-back waits, which then names the words it answers; a pose approved by a verdict leaves the waiting list and is listed under its group as judged, with whether the approval is entered (the record has it) and landed (the theme's source in the games checkout, `THEME-src/pose-run/poses/CELL.toml`, has it approved with the same picture), for a day after it is landed; a newer round after an approval waits again as a remake. `--verdicts` prints only what the agent acts on, and `--json` has the same under `verdicts` (`approved_not_landed`, `approved_not_entered`, `approved_landed`, `sent_back`).

```sh
gp theme pending GAME THEME --verdicts
```

It lists only what gp can tell from its records. A picture shown outside the page, a fitted picture that differs from the approved one, a refit's output and a scene trial are not on it yet; the issue lists them as later slices.

### One region of a picture

When a pose is right but for one place (a hand, an eye), change that place and leave the rest, in place of making the whole picture again:

```sh
gp theme pose edit GAME THEME CELL --box X,Y,W,H --words "What the region should show." --preview region.png --dry-run
gp theme pose edit GAME THEME CELL --box X,Y,W,H --words "What the region should show." --yes
```

`--box` is in the candidate picture's pixels and may be given more than once; `--mask FILE` gives the region as a picture of the same size instead (white may change, black stays). The pose workspace's stage sends the boxes dragged on the picture; there is no brush. A region may also be named from the original sprite (GitHub issue 180): `--part NAME` (or its number in the figure, from 1) is the box of one part of the figure, the board sprite's size at the part's place in the run's sheets, scaled to the candidate; `--colour RRGGBB[:NEAR]` is every pixel where the original (`poses/CELL/original.png`) shows that colour, a channel at most NEAR (24) from it. Boxes, parts and the mask file add up; colours cut them to what shows the colour, or are the region alone. The candidate edited is the one `--from SHAPREFIX` names, else the pose's picked picture, else its newest. The ground the game draws through (the flat backdrop, and a hole of it inside the figure where the game draws a glass or a can) is kept out of the region unless `--no-keep-ground`. The dry run prints the region's size and the credits, and `--preview` writes the picture with the region tinted, so the region can be checked before a call is paid for.

One call sends the candidate, the mask and the words to a model that draws inside a mask, and asks for `--count` results (2). The candidate goes first, and after it the pose's own references as every call of the pose sends them: the original, the outline and, for a pose that takes its look from another, that look (GitHub issue 180). None carries a tag: the API refuses a tagged reference on these models (GitHub issue 430). The reference rule is held before anything is paid: a pose of a character whose references would break it is refused, and its dry run says so. The words go with a sentence on what each reference is, and with the owner's open Request changes note for the pose, as a remake's do.

The endpoint is Runway's `POST /v1/text_to_image` with `maskUri` and `referenceImages`, the model `ideogram_4_6` (or `ideogram_4_5`). What it costs, a result: `ideogram_4_6` 6 credits at medium and 22 at high for a picture up to 2048 by 2048, 20 and 60 above; `ideogram_4_5` 8 at medium and 25 at high. `--count 2` is twice that. The dry run prints the total. That the model reads the mask as on the first reference, the source, with more references sent, has not been shown by a paid call yet: the first such call proves it, and `gp theme models` says what calls have shown. gp pastes each result back through the mask itself, so a pixel outside the region is the source's whatever the model returned, and says how many pixels it put back. Each pasted picture is a new candidate of the pose: its line names the candidate it is an edit of (`edit_of`), the mask by hash (kept as `kept/SHA.png`), the boxes and the task. It waits on the pending page as any round does, and nothing is approved. An approved pose needs `--redo`, the owner's word, and keeps its approved picture until they approve another.

Say the words about the picture, by its sides ("at the left side of the block"), not by the figure's own left and right. `--result FILE --task ID --credits N` takes in a picture a call already made, with no call.

A paid edit keeps each result as the model returned it, before the paste: a pose's as `poses/CELL/raw/SHA.png` in the home's run, an element's in its own raw folder. It prints the files (`whole` in the JSON) with the command that takes one in again. So a result the region's edge cut (a hat's brim, a thing held out past the box) is still there whole: the same command with a wider `--box` or `--mask` and `--result FILE --task ID --credits 0` pastes it through the wider region for nothing (GitHub issue 493). When something new needs room, make the region the whole part of the picture it could reach, not its outline.

An element's picture is changed the same way with `--element`, CELL being the element's record name: the source is one of its candidates (`--from`, else its newest), the region is `--box` or `--mask`, the call sends the source alone, and the pasted result is a new candidate of the element, built by its record's steps as a paid call's result is (`gp theme element candidates GAME THEME ID` lists it). The MCP tool `picture_edit` runs the command, a dry run by default with the tinted region returned as an image. An element with no candidate starts from the file the theme draws when its record has one output (GitHub issue 498): the dry run reads the file, and a paid edit first keeps it as a candidate, its model `shipped`. An adopted picture, such as a backdrop made before the theme, always starts from that file unless `--from` names a candidate: its candidates are edits of it, and the theme draws none of them until its file is changed.

No model gp calls holds a palette. `--palette` holds the changed region to one after the call: `RRGGBB` colours separated by commas, or `source` (`source:N`) for the commonest 64 (N) colours of the picture edited. Each solid pixel of the region goes to the nearest colour, and the candidate's line keeps the palette and how many pixels moved.

**Tinted glass (GitHub issue 431).** A model asked for tinted see-through glasses paints flat coloured panes with eyes drawn on them. Asked for clear glass it draws the face behind it, and the tint is then a sum gp does with no call:

```sh
gp theme pose edit GAME THEME CELL --box X,Y,W,H --words "Nearly clear lenses. Through the glass we see the face as it would look with no glasses: fur, eyelids, eyes of natural size. No reflection." --yes
gp theme pose tint GAME THEME CELL --from CLEAR --changed-from BEFORE --colour 4682C8 --strength 0.75
```

`--changed-from` names the candidate the edit started from: the region is where the two differ by more than `--near` (38) on a channel, traced as filled shapes, which is the glass the edit made see-through. `--box` narrows it, or names the region alone. Each pixel of the region is its own colour times `--colour`, by `--strength`, less at the region's edge, so what is behind the glass shows through it darkened. The result is a new candidate, kept as an edit's is: it names the candidate it is a tint of and its mask, and its words are the sum, so it can be made again. `--dry-run` says the region and the sum and writes nothing.

`gp theme models` lists the image models gp calls and what each takes: whether it changes a region by a mask, how many results one call gives, how many references and how long a prompt, its qualities, and what paid calls have shown of it. A command reads that table, so `gp theme pose edit` offers the models with a mask and refuses a `--count` above what the model gives.

### The snap after a call

No image model holds a palette or a pixel grid, so gp does it after every image call (GitHub issue 181). The theme's settings in `THEME-src/theme.toml` say what to: `palette`, a list of `RRGGBB` colours, and `pixel_scale`, how many of a picture's pixels make one pixel of the art. An actor's record may set a narrower `palette` of its own (`actors/NAME.toml`), which its pictures (its `pictures` list) are held to in place of the theme's. A theme with no palette gets no palette snap, and one with no `pixel_scale` no grid snap; with neither nothing changes.

The steps, in order (`crates/gp-theme-cli/src/theme_snap.rs`): every solid pixel that is not the ground goes to the palette's nearest colour; each `pixel_scale` square becomes one colour, the ground when half of it or more is ground, else its commonest colour; and a lone art pixel whose eight neighbours are all one other colour takes theirs. `gp theme generate` runs it on each output it keeps as a pose's candidate, after the outline score is measured on the model's own picture. `gp theme pose edit` runs it inside the region alone, after the paste and any `--palette`.

The model's own output is kept in the home's run as `poses/CELL/raw/SHA.png` and named by the candidate's `raw` setting, so an earlier candidate can be snapped again later. An edit's whole results are kept there too, each by its own sha256 ("One region of a picture"). The candidate's `snap` setting is the step that ran and how many pixels each part moved, and the approved recipe keeps it. The pose workspace's picked tile has a toggle on its caption between the snapped picture and the raw one, and the MCP tool `candidate_show` returns both. `GP_SNAP=off` turns the snap off for one call and `gp theme pose edit --no-snap` for one edit; the candidate's `snap` setting then says it was off.

### Approvals given in words

An approval is the owner's pick of one candidate of a pose. They give it in the pose editor with APPROVE, or in words to whoever showed them the poses ("X01 and B02 are good, take the second X03"). `gp theme pose approve` enters the second kind. It decides nothing and needs the owner's word for every cell it is given.

```sh
gp theme pose approve GAME THEME X01 B02 X03=4c1f9a2e --dry-run
gp theme pose approve GAME THEME X01 B02 X03=4c1f9a2e --land --commit "Last Call: the cowboy's first three poses"
```

- `CELL` is approved with its newest candidate whose picture is there. `CELL=SHAPREFIX` is approved with the one candidate whose sha256 starts so, 4 characters or more.
- Every cell is resolved before anything is approved. A cell with no candidate, a prefix that names no candidate or several, a pruned candidate and a cell named twice refuse the call.
- Each pose is then approved in the order given through the running gp serve's approve route, the one the editor's button posts to: the picture is pasted, fitted into the theme and recorded as the pick. The command needs a gp serve running for the home and stops before approving when none runs.
- A pose approved with that picture already is left as it is. The first approval that fails stops the run, and the poses after it are not reached.
- It prints each cell, its sha256 and what happened, then the patch for the games checkout. Each approval's card holds the theme's earlier cards, so the last patch carries them all. Where a card is not held by a later one, the command lists the patches in the order to apply.
- `--land` applies the patch in the games checkout with `git apply --index`, after git's own `--check`. The checkout must have nothing staged, and the call is refused before any approval when it has, naming the staged files. `--commit MESSAGE` commits there. Nothing is pushed: the push command is printed. When the commit is refused (the games repo's pre-commit, its package scan) or a second patch does not apply after a first did, what was applied is taken off again with `git apply -R --index`, so the checkout's index and files are as they were found; the output says so and names the patch, which stays where it is for a retry (GitHub issue 242). The poses stay approved in the home.
- Once `--commit` has committed, the approvals' cards with the loop, and the earlier cards they hold, are closed as landed by that commit (`cards_closed` in the JSON), so gp serve's runner doesn't run them onto a main that holds the same change (GitHub issue 235). A card the runner took already is left as it is. The runner itself closes a gate card whose change main holds already, open or a yes it has not run, as landed and doesn't run it.
- Without `--land` the games checkout is not touched and the git commands are printed.
- `--verdict CELL=SHAPREFIX`, one for each pose named, is the owner's verdict given in chat: the picture of the pose they were shown and approved. An approval whose candidate is not the picture the owner was shown is refused with nothing approved. `--shown WHERE` says where they were shown it (the pending page, a sheet's path; `chat` when not said) and `--words WORDS` gives their own words. Each approval entered then keeps its line in `RUN/verdicts.jsonl` with `shown`, the picture and where ("The verdict record", below), so the approval and the verdict are one call.
- `--dry-run` lists each pose with the candidate it would approve and writes nothing.

The tests are in `theme_pose_approve::tests`.

#### The verdict record

The owner may also approve on the pending page: APPROVE under a waiting round posts to the same approve route (docs/mechanic-page.md, "The pending page"), so the picture is pasted, fitted into the home's copy and recorded there and then. APPROVE under an element's waiting round that its record's steps built posts to the elements panel's approve route (`gp theme element approve --write`), which writes the outputs and the record into the games checkout; the agent commits them. Landing and committing stay with the agent. Each page approval, and each verdict the agent keeps from chat, is a line of `RUN/verdicts.jsonl` in the theme's run folder, only ever added to (`crate::theme_verdicts`):

```json
{"at_ms":1796760100000,"kind":"approved","cell":"FL01","pictures":[{"sha256":"<64 hex>","round":2}],"by":"page"}
{"at_ms":1796760200000,"kind":"sent_back","cell":"FL02","pictures":[{"sha256":"<64 hex>","round":1},{"sha256":"<64 hex>","round":2}],"words":"a weird target in his mouth","by":"chat"}
```

`kind` is `approved`, `sent_back`, `unapproved` ("An approval taken off", below) or `kept_approved` ("Keeping what is approved", below); `pictures` are the candidates it covers by full sha256 and round (a send-back covers every round shown); `words` are the owner's own; `by` is `page`, `editor` (the pose editor's or the elements panel's APPROVE, GitHub issue 244) or `chat`; an approval from the page also has `not_written`, what its fit left, and `patch`, its card's patch for the games repo. The pose records stay the truth of what the theme draws; the file is how it got there. It holds no picture; `patch` is a path in the home, so a copy for a repo leaves it out.

A verdict given in chat is kept with `gp theme pending say`, so chat and page are one record. It approves nothing: the approval is still entered with `gp theme pose approve`, whose `--verdict` keeps the verdict's line in the same call.

```sh
gp theme pending say GAME THEME --approved FL01=4c1f9a2e --words "FL01 R2 is good"
gp theme pending say GAME THEME --sent-back FL02 "a weird target in his mouth"
```

`--approved` takes `CELL` or `CELL=SHAPREFIX` as `gp theme pose approve` does; `--sent-back CELL WORDS` covers every round the pending list shows of the pose. Every target is checked before anything is written. Through `gp_run` it is a write; with `--keep-approved` (below) it records the owner's decision, the rule `gp theme pose keep --write` has.

#### Keeping what is approved

A pose or an element approved long ago can have a round made after the approval that nobody judged (break-burst of Last Call: R1 approved on 2026-12-03, R2 made 50 minutes later and never built). It waits on the pending list for good unless the owner answers. "Keep what is approved" is that answer: KEEP on the page (docs/mechanic-page.md, "The pending page"), or the owner's word in chat entered with

```sh
gp theme pending say GAME THEME --keep-approved break-burst --words "R1 stays"
```

`ID` is a pose's cell or an element's id; it may be given more than once. It approves nothing and changes no picture and no approval. It is refused, with nothing written, for an id that is no pose or element of the theme, one that is not approved, one with no round made since its approval waiting, and one named twice. It writes:

- a `[[turned_down]]` table at the end of the record, with `by` (owner), `given` (chat or page), `at` (the day), `at_ms`, `words`, `kept` (the sha256 of the approved picture) and `pictures` (the sha256 of each round turned down). For an element the record is its file in the games checkout (`GAME/themes/NAME-src/elements/ID.toml`, the text added at its end and no other byte changed), where the element's approval writes too. For a pose it is the home's record, and the source's copy (`NAME-src/pose-run/poses/CELL.toml`) when that is approved with the same picture; a pose the source does not have approved so is written in the home alone and goes there with `gp theme pose move`. The table is kept in the records and not only in `RUN/verdicts.jsonl`, which stays in the home, so that the decision holds on another machine once the games checkout is committed;
- a line `{"kind":"kept_approved","element":"break-burst","pictures":[{"sha256":"...","round":2}],"kept":{"sha256":"...","round":1},"by":"chat"}` in `RUN/verdicts.jsonl`.

The pending list then has none of those rounds waiting; a round made after the keep waits as before. The group's JUDGED strip says, for a day, what was kept and what was turned down, and `--verdicts` lists it under "kept approved, the rounds made since turned down" (`--json`: `verdicts.kept_approved`). What waits for the agent is a commit of the records in the games checkout. The tests are in `theme_verdicts::tests::keep_approved_turns_down_the_rounds_made_since` and `a_stale_keep_from_the_page_is_refused`, `theme_pending::tests::a_round_not_built_says_why_and_a_turned_down_round_waits_no_more`, the route's `keep_approved_turns_down_what_the_page_showed` and mechanic/pending.test.mjs.

The agent's round after the owner was on the page: `gp theme pending GAME THEME --verdicts`; land what is approved and not landed (the approve route raised its card for the games repo as the editor's APPROVE does, and the line keeps the card's `patch`; a card holds the theme's earlier cards not run yet, so `git apply --index` of the newest patch listed and a commit land them all, unless the loop's runner landed the card first; `gp theme pose approve --land` does not, since it leaves a pose approved with that picture as it is); remake what is sent back, its words put into what the model reads; and say in the commit message whose word each approval was and where it was given ("approved by the owner on the pending page"). The tests are in `theme_verdicts::tests`, `theme_pending::tests::the_list_reads_the_verdicts`, the server's `approve_from_the_pending_page_refuses_a_stale_picture_and_keeps_the_verdict` and the elements routes' test of the same name.

### An approval taken off

The owner may look at an approved pose again and choose otherwise (2026-12-08: W02 and W03 of Last Call, a head and a torso approved in the pose editor, then the earlier picture chosen over them). `gp theme pose unapprove` enters that. It decides nothing, and `--why` keeps the owner's words.

```sh
gp theme pose unapprove GAME THEME W02 W03 --why "THEIR WORDS" --dry-run
gp theme pose unapprove GAME THEME W02 W03 --why "THEIR WORDS" --land --commit "Last Call: W02 and W03's approvals taken off, the owner's word"
```

- Every cell is checked before anything is written, and one refusal refuses the call, each said with why: a cell that is not approved (one taken off already says when and why), a cell the run keeps no record of, a cell named twice, and a pose with a paid make in flight (`poses/CELL.making.json` says `making`, started under 30 minutes ago). With `--land` also: no games checkout or no pose run in the theme's source, a checkout with something staged, and a source record that is not approved with the same picture.
- The record in the home's run folder gets `approved = false`, as the pose editor's UNLOCK and `gp theme pose make --redo` leave it, and an `[unapproved]` table: `by` (owner), `given` (chat), `at` (the day), `at_ms`, `why`, `picture` (the sha256 whose approval it was) and `approved_ms` (when that approval was made). Nothing is dropped: `picked`, `approved_prompt`, `approved_refs`, `approved_recipe`, `[kept]` (which no longer stands, since the pose is not approved) and every candidate stay. The next approval of the pose clears the table.
- A line `{"kind":"unapproved","cell":"W02","pictures":[{"sha256":"...","round":15}],"words":"THEIR WORDS","by":"chat"}` goes to `RUN/verdicts.jsonl`.
- The theme's pictures are not changed. The approval fitted its picture into the page's copy of the theme (`art/NAME.png`, which `frame-checks.txt` names with the pose and the file's sha256), and its card's patch for the games repo holds the theme's earlier approvals and the pose records as well, so reversing a patch would undo more than one approval; the theme may also have been changed by hand since. So the command reads every `pic` line of the page's copy and of the games checkout's theme that names one of the pose's pictures (from the run's sheets), and says for each the file it draws: the pose's fitted picture (a warning, with the count at the end: change those lines by hand), the fit's file with bytes another fit or a script wrote, or a file of the theme's own. A fitted picture drawn by no line is said too.
- `--land` writes `approved = false` and the same table into the source's record (`GAME/themes/NAME-src/pose-run/poses/CELL.toml`), leaving the rest of it as the source has it, and stages it by path; `--commit MESSAGE` commits it by path. Nothing is pushed. A pose taken off in the home before, without `--land`, is landed alone by the same command with `--land`.
- `--dry-run` says all of that and writes nothing.

The pending list then shows the pose as `taken_off` ("ITS APPROVAL WAS TAKEN OFF" on the page): the picture that was approved, sent back with the owner's words and no APPROVE under it, beside any round made after that approval. The rounds the approval passed over do not come back. A round made later waits with an APPROVE, and the picture taken off goes, as after a send-back. The group's JUDGED strip lists the approval taken off, and whether the source in the games checkout has it taken off too; `gp theme pending --verdicts` lists it under "approval taken off, not landed yet" until it is landed.

A pose approved again after its approval was taken off, by the pose editor's APPROVE or `gp theme pose approve` with no `--verdict`, which keep no verdict line, is not waiting any more, and the strip and `--verdicts` list it as approved again, with the taking off it undid: "W02 R15 approved again, after its approval was taken off in chat 2026-12-09 01:41 UTC: "WHY" 2026-12-09 01:42 UTC, entered and landed in the games checkout" (`taken_off_before` in the JSON). Last Call's W02 and W03 on 2026-12-08 were taken off at 18:41 and approved again in the pose editor a minute later; the list showed them nowhere, so the owner's why was out of sight. It is listed until it is landed, and a day after. The tests are in `theme_pose_unapprove::tests`, `theme_pending::tests::an_approval_taken_off_is_sent_back_with_no_approve` and mechanic/pending.test.mjs.

### Graded checks of a candidate

An outline's overlap passed two remakes the owner refused (GitHub issue 123): one drawn in coarser pixels, rated better than the approved picture, and one with a large hook added in his hand. `gp_theme::grade` grades a model-made candidate on what the overlap hides:

- pixel size: the block size its colour edges keep to, as a share of the figure's height, against the approved picture's and the theme's pixel (`pixel_scale` of theme.toml);
- added parts: its solid pixels outside the approved picture's and the original's silhouettes, grown by 2% of the figure, as connected parts; the largest part's share of the figure;
- palette: how far its colours are from the approved picture's.

No command runs these grades now (issue 276). By the owner's rule, an exact recipe is always accepted, a model-made picture only on graded checks, and never as a look anchor.

### Guides richer than the outline

A silhouette says nothing about what is inside it: where an arm crosses the body, where a hat ends, which part is which (GitHub issue 203). Two guides are computed from the original frame itself (`gp_theme::guide`): `@lines`, the figure in light grey with black lines where its colour regions meet, and `@parts`, each part (a colour of the sprite; its darkest pen is no part) in a flat colour of its own on white.

`gp theme pose guide GAME THEME CELL` is a dry run: it prints the call the pose's next GENERATE would make with them (its references and its prompt with the guides' sentence) and writes the two pictures to look at (`-o DIR`, else `poses/CELL/guide-lines.png` and `guide-parts.png` in the run). With `--write` the pictures go into the run's `refs` folder, onto the pose's references as extra pictures (`lines=`, `parts=`), and the sentence onto the pose's own words, so the pose editor's GENERATE sends them. No call is made by the command. The guides are the original's art redrawn, so they stay in the home's run, never in a repo.

The reference rule is unchanged: more references than the rule's are no breach of it, and `gp theme pose make` sends no guide. If a trial shows the guides help (the outline score and the owner's verdicts with and without them, on the same poses), pose make sends them by default and the rule's one sentence says so.

### Prompts in layers

A theme's poses share most of their words: the style, the character's description, the sentence about each reference. Kept whole in every pose's record, those words drift apart one edit at a time. In layers each shared part is kept once, and a pose's prompt is composed from them when its call is made (`gp_mcp::layers`, GitHub issue 95).

The layers are files in the run folder, under `prompts/`:

| File | Holds |
|---|---|
| `prompts/theme.toml` | `global`, the words every pose sends; `lighting`, the light in words, sent right after `global` by every pose and every clip, with `{ground}` where the character's ground is named (below); `ground`, the ground the theme prefers for a character that keeps none; `game_draws`, the words about a thing in a pose that the game draws itself, with `{thing}` where the thing's name goes; `[refs]`, one text per reference by its tag (`face`, `outline`, `look`, `own`); `order`, the parts in the order they are sent, when it differs from the usual one `outline_lines = true` makes a pose's `@outline` a guide in place of the flat black shape: the figure's shape in light grey with the original's own darkest pen inside it in black, so the model sees where the eyes, mouth, fingers and limbs are and has no black shape to copy into a limb (GitHub issues 220 and 221: a raised arm came back solid black in 8 of 14 calls with the black shape and in none of 25 with the guide). The `outline` sentence of `[refs]` is the theme's own and should then say so: the grey shape is where the figure is, the black lines are the sprite's own, and its grey, black and flat look are not to be copied. `poses/CELL.origs.jsonl` keeps which was sent (`lines`), and `gp theme pose refs` makes either again. `look_sheet = true` makes a pose's `@look` a hint sheet in place of the look pose's picked picture as it is: that picture's whole figure, cut from its ground by a flood from the border, set large on the calling pose's own ground over eight swatches of its main colours (kept in `RUN/hints/`; `gp theme pose hint GAME THEME CELL -o FILE.png` writes one to look at, with nothing sent). `look_sheet_form` says what is above the swatches: `figure` (the whole figure, when it is not set), `head` (the top 45% of it, so less of its pose and expression travels; a head alone let two walking poses leave the frame) or `colours` (swatches alone, large; not tested with a paid call). Off, `@look` is the picture as before. Why (GitHub issues 220 and 222): with the sheet the model held a character's colours and shut eyes (21 of 24 against 7 of 18); a sheet on white darkened the returned ground and on the key colour did not; a head alone sent 5 of 16 pictures off the frame and the whole figure none of 18. The model copies the sheet's edge, colours, eyes and expression alike, so the pose a character's look names should be his cleanest, with a plain expression. The `refs.look` sentence stays the theme's own and should say what the sheet is (for example: `@look shows this character already finished, with his colours below him: match his colours, shading and edges, and take the pose and expression from @orig`). |
| `prompts/scenes/NAME.toml` | A scene's framing: `proportions` (which parts of the body the picture holds) and `only` (what to leave out of the picture) |
| `prompts/characters/NAME.toml` | A character's `description`, and its `look_features`, which go where the look text says `{look_features}` `look` is the pose whose picked picture every other pose of the character sends as `@look` (a hint sheet of it when the theme's `look_sheet` is on), where the pose names no look of its own; `gp theme pose hint GAME THEME CELL -o FILE.png --keep` sets it and `--drop` takes it off, with no call made. `ground` is the flat colour his poses are sent and drawn on in magenta's place: `magenta` (when it is not there), `green`, `blue`, `cyan` or `yellow`, set with `gp theme pose make --ground NAME`; for a character who keeps none, `gp theme pose make --dry-run` names the ground the theme prefers when his colours allow it, else the one farthest from the hues of his originals, and which grounds are safe for him (`proposed_ground` and `grounds` in its JSON, `gp_mcp::layers::ground_fits`; "A pose's clip from a video" has the rule). A clip of his is made on the same ground. It is for a character whose own colours are near magenta: the model returns a ground as a range of its colour, and the cut then has skin it can take for ground (GitHub issues 219, 220 and 223: 34% of a purple guest's figure was within 200 of the returned ground on magenta, 1% on green). His `@orig` goes on that ground (`pieces/CELL.ground.png`; the piece's own file stays on magenta), `poses/CELL.origs.jsonl` keeps it, and the word goes wherever shared words say `{ground}`: a theme with such a character writes `flat {ground} background` in its `global`, and `pose make` names a prompt that still says magenta as a problem. `gp theme fit` finds the ground of a picture by its flood from the edge, whatever its colour. |
| `prompts/history.jsonl` | Every save of a layer, a line each: the layer, its words, when, and who saved it (`person`, `worker`, `migration`) |
| `prompts/drafts.json` | A layer's words being tried and not saved yet |

A pose's record (`poses/CELL.toml`) names its scene and character under `[layers]` and keeps the parts that are its own: `pose` (the pose sentence), `extra` (its additions, sent last), `game_draws` (the name of the thing in it the game draws itself), `off` (shared parts it leaves out) and `replace` (shared parts it words for itself, by slot). A record with no `[layers]` keeps its whole prompt as before, and both kinds live in one run.

The parts are sent in this order, one a line, empty ones left out: `global`, `lighting`, `character`, `ref.face`, `ref.outline`, `scene.proportions`, `ref.look`, `ref.own`, `pose`, `game_draws`, `scene.only`, `extra`. A theme whose own `order` was written before `lighting`, `ref.own` and `game_draws` existed has them right after `global`, `ref.look` and `pose`. Five rules decide the text:

- A reference's part goes only when the call sends that reference, so a pose whose look was taken off sends no sentence about `@look`.
- The `game_draws` part goes only for a pose that names its thing, with the name in place of `{thing}`.
- A part in the pose's `off` is left out.
- A part in the pose's `replace` is the pose's words in place of the layer's.
- The same layers, the same record and the same references give the same text. `gp theme generate` and the pose editor both compose it with `layers::compose`, which also says which layer each part came from.

Lighting is a layer of its own (GitHub issue 379), so the light of a theme is read, changed and tested as one thing, by its stills and its clips alike. A theme whose `global` words light its poses and that keeps no `lighting` composes as it did: the part is empty and left out, and nothing moves its words. For such a theme a clip sends gp's own lighting words (`layers::LIGHTING`), and the first character made in a theme with no lighting has them saved as the theme's layer (`gp theme pose make` says so in its dry run). They ask for flat even light and for no light, reflection, tint, glow or rim of the `{ground}` background on the figure, and for no light of any colour. `gp theme prompts show` prints the layer.

A composed prompt, a still's or a clip's, that asks for light of its character's own ground is refused with the words named, as one that says magenta for a character on another ground is: such a light on the figure is cut away with the ground. The rule is exact (`layers::ground_light`): the ground's name right before a word about light (`light`, `lights`, `lighting`, `glow`, `tint`, `tinted`, `tinge`, `rim`, `reflection`, `reflections`, `backlight`, `highlight`, `highlights`, `sheen`, `shine`, `halo`, `cast`), so "green glow", "green rim light" and "green-tinted" on green, with or without a "no" before them. It does not find the colour by another name ("lime", "pink"), a light word that comes first ("lit in green", "a glow of green"), or a hue beside the ground's.

Saving a layer writes its file and a line of the history. It makes no call and writes no pose's record. Every pose that uses the layer sends the new words at its next call. An approved pose keeps its picture, and the pose editor marks it as made with older words (the layers whose words are no longer in the prompt that made the picture).

A layered pose's record still has a `prompt`, the whole prompt it sent before the layers, and nothing reads it as the pose's words. `pose_show` and the pose editor show the composed prompt, and `approved_differs` compares that with the words that made the approved picture. With no caller to say which references the next call sends (`pose_show`), an approved pose is composed with the references its approved picture was made with. Until 2026-12-02 the comparison was with the record's old `prompt`, and 23 of 24 approved layered poses of one run answered that their picture was made with other words when the composed prompt was the approved one (GitHub issue 111).

An approval in the pose editor brings the layers to the games repo with the pose's record: the approval's patch carries `prompts/theme.toml`, each scene's and character's file and `prompts/history.jsonl` as they stand at that moment, and each picture of `RUN/refs/` the pose's references file names (its face, its extra pictures), into `GAME/themes/NAME-src/pose-run/`, beside `poses/`. The drafts stay in the home. Before 2026-12-02 only the record came, naming a character and a scene whose words were in the home's run alone, so a fresh checkout could compose no prompt (GitHub issue 112). A layer saved with no approval reaches the repo with the next approval's card.

Three commands read and write them:

| Command | What it does |
|---|---|
| `gp theme prompts plan GAME THEME` | Prints how the run's whole prompts lift into layers and writes nothing |
| `gp theme prompts migrate GAME THEME` | Writes that plan. Refused when the run has layers already, unless `--replace` |
| `gp theme prompts show GAME THEME [CELL]` | Prints the layers, or one pose's composed prompt with each part under the layer it came from |

`plan` and `migrate` take the same arguments. `--character NAME=CELLS` and `--scene NAME=CELLS` (each repeated) say which poses are whose: CELLS is a comma list of cells, and `R*` is every cell that starts with R. A pose no flag names takes its character from the sheets as the pose editor groups sprites (its cast member, else the name its pose words share with another cell's, else its label, else its slot) and its label as its scene. `--global-add SENTENCE` puts a sentence last in the global words.

The plan reads each prompt sentence by sentence:

1. The sentences a pose begins with that most poses have, and that every character's poses say, are the global words.
2. A sentence that names `@face`, `@outline` or `@look` is that reference's text. The look text of the two characters with the most poses gives the shared text, with `{look_features}` where they differ.
3. Before the pose sentence, a character's own sentences are its description, and the ones two characters share are the scene's proportions.
4. After the pose sentence, what a scene's poses say first (two poses or more) is the scene's `only`, and the rest are the pose's additions.

With poses of one character only, rule 1 has nothing to tell the theme's words from that character's description, since every sentence most poses begin with is said by the one character. All of them go to the global words, the plan's report says so, and the description is moved to the character's own words by hand before a second character is added.

Where a part has several wordings, the most common becomes the layer's text. A pose with another wording keeps it as a replaced part and is listed, so the person can clean them one at a time. Nothing is unified without being said. Each layered pose must then compose to exactly the prompt it has today, runs of space counted as one. A pose that does not (its sentences are in another order, or it names a reference its call does not send) keeps its whole prompt and is listed with why. The sentence given with `--global-add` is added after that check, and the plan says so: every layered pose's next call gains it, and a pose that had it among its own additions no longer repeats it.

`migrate` writes the `prompts/` folder and, in each layered pose's record, its `[layers]` table. It leaves every record's `prompt`, picked candidate and approval as they are, and touches no picture and no candidate file. It makes no call.

A worker's call (`gp theme generate --enhance` run by an agent) for a layered pose sends the composed prompt and may change only the pose's own slots. A pose with no pose sentence yet takes the call's, and a line given with `--enhance-add` joins the pose's additions. `--enhance-words` is refused for it, since a whole prompt would replace the global, scene, character and reference words too. A change to a shared layer is the person's, made in the pose editor ([docs/mechanic-page.md](mechanic-page.md), "The pose editor"). The person's own GENERATE there is never refused: a whole prompt typed for a layered pose makes it a whole-prompt pose again.

A look anchor is a pose other poses take their look from: its character's `look` names it, or another pose's own `@look` does. It sends no `@look` itself, so only its words steer its style, and each pose that follows it sends its picked picture. `gp theme generate --enhance` makes one again only on its own. A run of more than one cell (several `--only`, a slot, a sheet, every cell, or `--again`'s list) leaves each anchor out and says why on a line of its own, in the dry run's plan too (`anchors_left_out` in plan.json). `--only CELL` on an anchor is refused with the reason unless `--anchor` is given, in a dry run as well. A worker's call on an anchor is refused with or without `--anchor`: the person makes it, in the pose editor (which asks first) or at a terminal. On 2026-12-01 a run of every pose made an anchor again with the same words and it came out in another style (GitHub issue 106).

Some poses hold a thing the game draws itself: a glass the game puts in a hand, say. The words that tell the model to leave it out were written by hand in each such pose's additions, each wording a little different (GitHub issue 110). They are now one shared layer, `game_draws` in `prompts/theme.toml`, with `{thing}` where the name goes, and a pose sends it by naming its thing (`game_draws = "glass"` under its `[layers]`). An empty name sends nothing, and a theme with no `game_draws` words behaves as before. The layer is edited, drafted, tried, restored and marked on approved poses made with older words like every other shared layer, and a pose can leave it out or word it for itself. A worker may name the thing of an open pose with `--enhance-game-draws THING`; the words stay the person's.

A look anchor could hold its style only with a picture copied by hand into `refs/` and a sentence about it in its additions. A pose can now send its own picked picture as `@own`: `"own": true` in its `poses/CELL.refs.json`, set in the pose editor, valid once the pose has a picked candidate. The picture is that candidate's, sent from `poses/CELL/SHA.png` with no copy in `refs/`. Its part of the prompt is `ref.own`, the theme's `[refs] own` text or, where the theme keeps none, gp's own: "@own is an earlier finished picture of him: match its rendering, shading and lighting exactly, and take only his look from it (his {look_features}, and the way he is drawn and lit); the pose and expression come from @orig." The rules of an anchor above are unchanged, and the recipe of a picture made this way names the candidate that `@own` was.

The tests are `layers::tests::the_words_for_what_the_game_draws_go_to_the_poses_that_name_a_thing`, `layers::tests::a_pose_that_sends_its_own_picture_says_so_in_the_themes_words_or_gps` and `mechanic::server::tests::a_pose_sends_its_own_picked_picture_as_own_and_approve_keeps_the_recipe`.

A layer's draft (`prompts/drafts.json`) changes no pose's prompt. The pose editor can try it on one pose, whose call then composes with the draft in place of the saved words, and afterwards save it for every pose, keep it for that pose alone (it becomes the pose's replaced part) or drop it.

An item, a picture that is no character's pose, composes from two layers of its own in the same `prompts/theme.toml` (`layers::compose_element`, GitHub issue 101): `look`, the words of the theme's look that hold for a thing as for a character, and `[settings]`, each scene's place by the scene's name (the layer `scene:NAME:setting`). With them go the `[refs]` text of each reference the item's call sends and the item's own words from its element record ("Elements", above). The poses' layers are not sent with an item, and no pose's prompt holds `look` or a setting, so a theme that writes them composes every pose as before. Both are saved, versioned and restored as the other layers are. The test is `layers::tests::an_element_composes_from_the_look_the_setting_and_its_own_words`.

### Tests

game-printer's `crates/gp-cli/tests/theme_generate.rs`, not carried here, ran gp against a mock of the API on 127.0.0.1: a run in order with each result downloaded, a refunded failure made again and a safety refusal not, rate limits, a run killed with a task in flight and continued with no second request, the budget's stop and its continuation, a paid run with no terminal and no `--yes`, and a wrong key that shows in no output and a right one in no file. No test calls Runway.
