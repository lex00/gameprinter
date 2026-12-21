# Board art

An arcade game's model draws its stage and its bodies with its board's own pictures: the background tiles and sprites in the board's graphics chips, the screens and colours the program keeps in its tables. All of them come from the player's romset through the arcade asset map (`gp_assets::arcade`) when the game loads; the model names them by slot and holds none of them. This page is the model's side: five slot kinds, a level's `present.board` and an entity's `board_sprite`. It is written for Midway's MCR board with the 91490 CPU board and the 91464 sprite board (Tapper's), whose drawing is `gp_arcade::video`.

Code: `gp_model::model::{BoardLook, BoardSprite, BoardByte, PaletteWrite}` (parsed and checked in `gp_model::validate`), the arcade map's `mcr-screen` and `mcr-palette` formats in `gp_assets::arcade`, and the drawing in `gp_look::board`, which the screen measure (`gp-cli`'s `screen.rs`) and the mechanic page's REVIEW REBUILD use.

## Why it reads this way

The board draws a frame from three memories: video RAM (a 32 by 30 map of 16 by 16 tiles, two bytes a cell), sprite RAM (128 entries of four bytes: y, flags, picture, x) and palette RAM (64 colours of 9 bits). The model gives each of them from its own state and slots:

| Board memory | From the model |
|---|---|
| Video RAM | The level's screen (`present.board.screen`), a table of the program lifted from the romset: the stage as the model's level, not a copy of the original's RAM |
| Palette RAM | The level's colours (`present.board.palette`), a table of the program, and the bytes the program writes over it after loading it (`palette_writes`), each from a lifted table |
| Sprite RAM | One entry for each body of an entity with a `board_sprite`: its position as the entry's y and x, its picture and flags from its words or fixed numbers, at the entry its level's `present.sprite_order` gives |

The sprite's picture and flags are the bytes the board reads, not a table of frames made for the model. The game keeps each object as the four bytes the board reads (its program copies its object table into sprite RAM each frame), so a state mapping loads them into a body's word as they are, and a hook that runs the game's objects keeps them there. The copy is made as the frame starts, before the program moves its objects, so the board's picture of a frame shows the objects as they stood a frame before, while its tile layer is the frame's own (issue #42). The model's sprites are drawn the same way, a frame late: a frame's sprite RAM is made from the frame before's bodies (and which of them the game showed), the rest from the frame's own world (`gp_look::board::SpriteLag`). The lag is the game's, so the model says it: `present.board.sprites_lag` (below), 1 by default, 0 for a game that copies its objects after it moves them, whose every frame is drawn from its own bodies (`gone_next` then never hides a sprite). Only what draws frames in turn keeps the lag: the page's board drawing, the screen measure (`gp picture`, the lockstep's screen score) and `gp theme play`; a frame drawn alone, or after a jump or a loaded state, has no frame before and draws its own bodies, their `gone_next` cleared (below). A clip's start is the exception: the lockstep translates the original's frame just before the start as it translates the start's (`Screens::before_start`, asked for by the screen measure on a level with board art), so the start frame's sprites are that frame's bodies, as the original's sprite RAM holds them, and not the loaded ones a frame ahead. A clip started from the original's snapshot never plays that frame, so its start keeps a second snapshot a frame before (`STEM.before.snap` beside the start's), which is translated and loaded into the model as the start is (`lockstep::frame_before_start`, `Options::frame_before`; issue #251); a run that steps the original up to its start translates the frame before as it passes it and loads it the same way, on a copy of the model (`lockstep::loaded_frame_before`). Either way the frame before is used only in the start's scene, the same level and the same kinds of body alive: a level's first frame, where the game sets its objects up before the copy, draws its own bodies. The state and the rules don't see it. NES models choose a sprite's picture by `clips` over the model's state; an arcade model can do the same later by fixing `picture` per clip, but the board's own bytes come first.

The stage is a lifted table rather than mapped state: a mapping could read video RAM each frame, but then the picture would be the original's and not the model's, and a model played without the original (FREE PLAY, the browser) would have no stage. The screen the program copies into video RAM is in its ROM, so the lift reads it from the player's romset like any other table.

Everything is then drawn by `gp_arcade::video::draw`, the board's own drawing, with the lifted tiles and sprites: the tile layer, the sprites from the last entry down (the last on top), a sprite pixel that hides lower sprites without drawing, the colour banks and the doubling to 512 by 480 are the board's, and nothing decodes a pixel a second time.

## Slot kinds

| Kind | Arcade map format | What |
|---|---|---|
| `board-tiles` | `mcr-tiles` | The background tiles (`gfx1`), 8 by 8, drawn doubled |
| `board-sprites` | `mcr-sprites` | The sprites (`gfx2`), 32 by 32 |
| `board-screen` | `mcr-screen` | A whole screen of the tile layer: 30 rows of 32 cells from `offset` in `maincpu`, two bytes a cell, low first (tile bits 0 to 9, flip x 10, flip y 11, colour bank 12 and 13, priority 14 and 15). Lifted as `NAME.toml`, `rows = [[...], ...]` of 30 rows of 32 cell words |
| `board-palette` | `mcr-palette` | The 64 colours, two bytes each from `offset` in `maincpu`, unpacked as Tapper's loader ($600F) unpacks them into the board's 9 bits (red bits 6 to 8, blue 3 to 5, green 0 to 2). Lifted as `NAME.toml`, `colors = [...]` |
| `board-font` | `mcr-font` | Background tiles (`gfx1`) that draw text, lifted as `mcr-tiles` are, with a `charset` as an NES map's (`[[0, "0123456789"]]`) whose numbers count from the asset's `first`: the tile a character is drawn with is `first` plus its number. The letters a theme or a new game draws text with on the board. |

A `rows` slot (`byte-rows`) gives `palette_writes` their bytes. Every board kind is presentation only: the simulation never reads it.

In the arcade map, `mcr-screen` and `mcr-palette` name `region = "maincpu"` and `offset`, and no `count` or `width`: their size is the board's. `[asset.at]` gives the place in a set whose program keeps the table elsewhere, as for `byte-rows`. The public page's lift takes a set whose program differs from the map's own set only when every program table has a place for it, a table kept at the same place giving its own offset (docs/web.md, "A set's tables").

```toml
# assets/tapper.toml (the arcade map)
[[asset]]
name = "palette"
format = "mcr-palette"
region = "maincpu"
offset = 0x616D

[[asset]]
name = "screen_saloon"
format = "mcr-screen"
region = "maincpu"
offset = 0x6221

[[asset]]
name = "digits"
format = "mcr-font"
region = "gfx1"
first = 0x30
count = 10
per_row = 10
charset = [[0, "0123456789"]]
```

## A level's look

```toml
[levels.main.present.board]
palette = "board_palette"   # a board-palette slot
tiles = "board_tiles"       # a board-tiles slot, which `screen` is drawn with
screen = "screen_saloon"    # a board-screen slot: the stage

[[levels.main.present.board.palette_writes]]
at = 0x60                   # palette RAM's byte 0x60
slot = "bar_colors"         # a rows slot
row = 0
column = 0
```

| Key | Meaning |
|---|---|
| `palette` | Required: the board's 64 colours |
| `tiles` | The background tiles; required with `screen` |
| `screen` | The stage. Without it every cell is tile 0 in colour bank 0 |
| `palette_writes` | Bytes the program writes into palette RAM after loading `palette`, in order: byte `column` of row `row` (both default 0) of a `rows` slot goes to palette RAM's byte `at` (0 to 127). As the board's palette RAM does, colour `at / 2` takes the byte as its low 8 bits, and as its ninth bit 1 when `at` is odd and 0 when even |
| `sprite_order` | (`present.sprite_order`, as on the NES) each entity's entry of sprite RAM: body k of the entity takes `at + step * k`, k being its slot (or its `word` less one, or its place among its kind's bodies). Entries run 0 to 127. A body with no entry, or whose entry another body took, takes the lowest free one, under the rest |

`looks` (other looks chosen by counters), `counters` and `repeats` (counters drawn as tiles) and `texts` (strings drawn as tiles) are below. The board draws a level only when it has `present.board`; a level without one is drawn as before. The board has one tile region and one sprite region, so a model names one `board-tiles` and one `board-sprites` slot.

### The sprites a frame behind

The game's own `[present]` says how the board's sprites stand to its state, for every level the board draws (feature `present.board.sprites_lag`, issue #42):

```toml
[present.board]
sprites_lag = 1   # the default: sprite RAM is copied as a frame starts, before the objects move
```

| Key | Meaning |
|---|---|
| `sprites_lag` | The frames the board's sprites are behind the state, 0 or 1. Default 1: a game whose program copies its objects into sprite RAM as a frame starts, before it moves them, so each frame's sprites are drawn from the frame before's bodies ("Why it reads this way", above). 0 for a game that copies them after it moves them: every frame is drawn from its own bodies, `gone_next` hides nothing, and the screen measure asks for no frame before a clip's start |

A model without it draws as with 1, so setting it to 1 changes nothing.

## Looks chosen by counters

A game with several stages and colour sets picks them by its own counters: Tapper's setup ($5DF6) takes its stage from the pointers at $61ED by the levels cleared (E4A8), the bonus round ($2500) loads its own, and $570C writes a bar's two colours by the bar shown (E3B8). `looks` (feature `level.board.looks`) lists the level's other looks, each with the counter tests that choose it:

```toml
[[levels.main.present.board.looks]]
when = [{ counter = "state", cmp = "==", value = 16 }]
screen = "screen_bonus"
palette = "board_palette"
palette_writes = [{ at = 0x60, slot = "bonus_colors" }, { at = 0x6D, slot = "bonus_colors", column = 5 }]

[[levels.main.present.board.looks]]
when = [{ counter = "cleared", cmp = ">=", value = 2 }, { counter = "cleared", cmp = "<=", value = 4 }]
screen = "screen_sports"
palette_writes = [{ at = 0x60, slot = "bar_colors", row = 1 }, { at = 0x6C, slot = "bar_colors", row = 1, column = 1 }]
```

| Key | Meaning |
|---|---|
| `when` | Required: the counter tests, each `{ counter, cmp, value }` as a HUD field's `when` (`cmp` one of `<`, `<=`, `==`, `!=`, `>=`, `>`). The look is chosen while every one holds |
| `screen` | A `board-screen` slot in place of the level's `screen` |
| `clear` | `true`: the tile layer cleared, tile 0 everywhere in colour bank 0, in place of any screen (feature `level.board.looks.clear`), as a program that clears video RAM for an interlude. The counters, repeats and texts still draw over it. Not with `screen` |
| `sprites_off` | `true`: no sprite drawn while the look is chosen (feature `level.board.looks.sprites_off`), as a program that blanks the screen while its objects stay in RAM. The bodies stay in play; the tile layer is drawn as the look says |
| `palette` | A `board-palette` slot loaded in place of the level's. The level's `palette_writes` aren't written over it then, only the look's own, as a program that loads its colours again |
| `palette_writes` | More bytes written into palette RAM: after the level's own writes, or with `palette` after loading it |

A look that clears the screen, for a "get ready" message drawn on an empty layer:

```toml
[[levels.main.present.board.looks]]
when = [{ counter = "interlude", cmp = "==", value = 1 }]
clear = true
```

Each frame is drawn with the first look whose tests hold, or the level's own when none does. The choice is made as the frame is drawn, from the world's counters then: a hook that sets a counter (`ExtCx::set_counter`) changes the stage and its colours on that frame, and the level, its bodies and its spawns stay as they are. A level's look is drawn with the level's `tiles`, so a look's screen needs them.

This is the arcade side of what an NES model does with a level of its own (`levels.*.present.palettes`, `present.background`) and a counter's `when` (a HUD field's `when`, `present.hidden`'s): an NES game that changes stage changes the model's level, which places the level's bodies again; an arcade board that redraws its stage under the same play keeps its level and changes its look by a counter. The counter is the model's, so in free play the look follows the game the model plays, not a reading of the original's RAM; a mapping can load the counter at a clip's start (a presentation field) until the hooks keep it.

## Counters drawn as tiles

A board game's vblank writes its score, its lives and its level number into video RAM; the model keeps counters. `counters` and `repeats` (feature `level.board.counters`) draw a counter into the tile layer over the screen's cells, each cell's two bytes from bytes lifted from the player's romset, as `palette_writes` takes its bytes: never tile codes written into the model.

```toml
# Tapper's score ($05D5): digit d's cell is ($30 + d, $30); leading zeros
# are skipped, so those cells keep the screen's tiles.
[[levels.main.present.board.counters]]
counter = "score"
at = [3, 1]
digits = 6
tile = { slot = "score_codes" }               # the code of `add a,$30` ($05F6)
high = { slot = "score_codes", column = 4 }   # the byte of `ld (hl),$30` ($05FA)
when = [{ counter = "mode", cmp = "==", value = 0 }]

# The level number ($5D8C): the levels cleared plus 1, at F6FA and before it.
[[levels.main.present.board.counters]]
counter = "cleared"
plus = 1
at = [28, 27]
digits = 2
tile = { slot = "level_codes" }
high = { slot = "level_codes", column = 4 }

# The lives ($5D45): one picture for each life besides the one in play,
# leftward from F090, at most 8.
[[levels.main.present.board.repeats]]
counter = "lives"
plus = -1
at = [8, 2]
step = [-1, 0]
most = 8
tile = { slot = "lives_codes", column = 3 }
high = { slot = "lives_codes" }
```

A cell's two bytes are video RAM's, low first: the tile code (bits 0 to 7) and the high byte (tile bits 8 and 9, flip x and y, the colour bank, the priority), as `mcr-screen` describes them. Each of `tile` and `high` is `{ slot, row, column }`, a byte of a `rows` slot (row and column default 0); for a game whose code holds the numbers as immediates, the slot is a `byte-rows` asset whose row is the instruction's bytes.

| Key | Meaning |
|---|---|
| `counter` | Required: the model's counter |
| `plus` | Added to it before it is drawn (default 0): 1 for a level number kept as the levels cleared, -1 for the lives besides the one in play. Below zero draws as zero |
| `at` | Required: `[column, row]` of the first digit's cell (`counters`) or the first picture's (`repeats`), columns 0 to 31 and rows 0 to 29 |
| `digits` | (`counters`) Required, 1 to 10: a number too long for them shows its last digits |
| `tile` | Required: the tile code. For `counters`, digit 0's: digit d's is this plus d, as code that adds the digit to a code; with `table = true`, the first of ten codes in the row, digit d's at `column + d` |
| `table` | (`counters`) `tile` is a table of the ten digits' codes |
| `high` | Required: the cells' high byte |
| `zeros` | (`counters`) Leading zeros drawn as `0`. Without it they are left out, and those cells show the screen's own; the last digit is always drawn |
| `step` | (`repeats`) `[columns, rows]` from one picture to the next, default `[1, 0]` |
| `most` | (`repeats`) Required: the most drawn; cells past the board's edge are never drawn |
| `when` | Counter tests that must all hold for it to be drawn, as a look's |

A counter drawn this way is the model's own: it shows what the model's counter holds, so a game whose hooks don't keep the score yet shows the score its clip started with. This is the arcade form of an NES model's HUD (`present.hud.field`'s `counter`, `digits` and `when`, drawn in a `font`'s characters): an MCR board has no HUD layer of its own, so the digits are cells of the one tile layer, in its codes.

## Strings drawn as tiles

A game's text routine writes a message into video RAM a byte at a time: Tapper's `$0350` writes each byte of a string as a cell's tile code, a space as tile 0, and the colour byte `E38F` holds beside it, up to a zero byte. `texts` (feature `level.board.counters`) draws such a string while counters say so:

```toml
[[levels.main.present.board.texts]]
text = { slot = "attract_text", row = 0 }
at = [6, 2]
high = { slot = "attract_text", row = 4 }
when = [{ counter = "attract_screen", cmp = "==", value = 2 }]
```

| Key | Meaning |
|---|---|
| `text` | Required: where the string starts, a `rows` slot's row read from `column` up to a zero byte or the row's end. Each byte is a cell's tile code, a space (0x20) drawn as tile 0. The bytes are the player's romset's, as every slot's are |
| `at` | Required: `[column, row]` of the first character's cell |
| `high` | Required: the cells' high byte |
| `when` | Counter tests that must all hold for it to be drawn |

A theme names a string's cells `text-SLOT`, after its slot.

## Colour cycles

A board game flashes or fades a colour by walking a list of steps in its ROM: wait so many frames, write a colour into a colour slot, go on to the next step, until a zero. `cycles` (feature `level.board.cycles`) names such lists, each where it starts in a `rows` slot:

```toml
[levels.main.present.board]
palette = "colors"
tiles = "tiles"
screen = "stage"
cycles = [{ steps = { slot = "lights", row = 0 } }, { steps = { slot = "lights", row = 1 } }]
```

| Key | Meaning |
|---|---|
| `steps` | Required: where the list starts, a `rows` slot's row read from `column` three bytes a step (the frames it waits, the colour slot it writes, the colour) up to a zero frames byte or the row's end |

| `when` | Feature `level.board.cycles.played`: counter tests. With it the cycle is played while every test holds. An empty list always plays |

A cycle without `when` is only listed: the model draws the level's colours without it. `gp theme kit GAME --rom ROM` lists each cycle's steps in the kit's local part (`board_cycles` in local.json), from the person's own lift, so a theme's flashes can keep the board's time.

A played cycle writes its colours as the program does. A step is taken when the wait of the step before falls below 0, so a step whose frames byte is N shows for N + 1 frames, and after the last step the list goes round. The colour slot is a palette RAM address, as a `palette_writes` entry's `at`. The world keeps each cycle's step and the frames it still waits, so a picture is still drawn from one frame's state, and a start in the middle loads them ([state mapping](state-mapping.md), "A colour cycle's place").

## A screen picked by a counter

A game that draws one of several screens by a number it holds (a rank, a room) keeps the screens' addresses in a table. `present.board.screen_by` (feature `present.board.screen_by`) follows it:

```toml
[present.board.screen_by]
counter = "rank"
words = { slot = "screen_ptrs" }
```

| Key | Meaning |
|---|---|
| `counter` | Required: the counter's value is the row of `words` |
| `words` | Required: a `rows` slot and a `column` (default 0). The two bytes there, low first, are a screen's address |
| `when` | Counter tests. Without them it always holds |

The screen drawn is the `board-screen` slot of the model that the lift places at that address, in place of the look's own. An address that is no such slot leaves the look's screen.

## Objects that are no body

A program that copies a row of fixed objects into sprite RAM (a room's furniture) has no body for them. `present.board.groups` (feature `present.board.groups`) draws them:

```toml
[[present.board.groups]]
entity = "decor"
count = 9
rows = "room_objects"
entry = 20
row_via = { counter = "room", words = [{ slot = "room_ptrs" }] }
while = [{ counter = "mode", cmp = "==", value = 0 }]
```

| Key | Meaning |
|---|---|
| `entity` | Required: an entity with a `board_sprite`. The objects are drawn and named as its sprites, so a theme names their pictures as that entity's |
| `count` | Required: how many objects |
| `rows` | Required: a `rows` slot. Each object is four bytes of its row from `column`: y, flags, picture and x, as a sprite entry holds them |
| `row` | The row, without `row_via`. Default 0 |
| `row_via` | The row found from a counter: the counter's value is a row of the first of `words`, the address there is a row of the next, and the last address is the row of `rows`. An address that is no row draws nothing |
| `entry` | The first sprite entry they take. Default 0 |
| `while` | Counter tests. Drawn only while every one holds |

In a picture's list each object is numbered as a body after the world's bodies.

## An entity's board sprite

```toml
[entities.mug.board_sprite]
slot = "board_sprites"             # a board-sprites slot
picture = { word = 0, byte = 1 }   # byte 1 of ext[0]: sprite RAM's picture byte
flags = { word = 0 }               # byte 0 of ext[0]: its flags byte

[entities.tip.board_sprite]
slot = "board_sprites"
picture = { number = 0x4D }        # fixed by the model
```

| Key | Meaning |
|---|---|
| `slot` | Required: a `board-sprites` slot |
| `picture` | Required: the entry's picture byte (byte 2), the sprite's number; its ninth bit is bit 3 of the flags |
| `flags` | The entry's flags byte (byte 1), as the board reads it: bit 3 the picture's ninth bit, bits 0 and 1 the colour bank inverted, bit 4 a flip left to right, bit 5 a flip top to bottom. Default 0 |
| `flip_when_facing_left` | Mirrored left to right, on top of the flags' flip, while the body faces left |

The BANK of a banked name (`sprite-ENTITY-CODE@BANK`, for two characters the game draws with the same codes in other colours; "Themes", below) is 0 to 3, the low two bits of the sprite entry's flags as the program writes them (`gp_look::board::bank_of`), the bank names.toml's `[most]` and `[first]` flags show (`[0, 19]` is bank 3); the board itself draws that bank with the bits inverted (the `flags` row above), and no theme name or command uses the inverted number (row bank-from-the-character). `gp theme kit` writes each sprite's bank in the frames it showed in most into the local part (`board_banks`), and a character of the words file's `[[art.cast]]` is drawn in its `bank`, else in the bank its frames show in most; `gp theme fit --large --character NAME` fits that character's cells under it (docs/theme-kit.md).

### More sprites for one body

A board whose program copies two sprites for one object (a customer and the mug it holds, an object's second half) gives the body's other sprites as `extra` (feature `sprite.board.extra`), each drawn while its picture isn't 0:

```toml
[[entities.customer.board_sprite.extra]]
offset = [16, 0]                     # from the body's position, in its units
picture = { word = 1, byte = 3 }     # the second sprite's picture
flags = { word = 1, byte = 2 }       # and its flags
```

| Key | Meaning |
|---|---|
| `offset` | Its x and y from the body's position, in the position's units. Default `[0, 0]`. Each may be a byte source in place of a number (feature `sprite.board.values`), read as 0 to 255 |
| `picture` | Required: its picture byte, a byte source (below). 0 draws nothing |
| `flags` | Its flags byte, a byte source. Default 0 |
| `flip_when_facing_left` | As the body's own |

Once every body has its own entry, the k-th of a body's other sprites drawn (k from 0) takes the entry k+1 after the body's own, as the program copies it there, so it stacks with its body; when that entry is taken or past 127 it takes the lowest entry still free, in the bodies' order. A sprite is drawn over the entries below its own and under those above. The screen measure puts a box over it down to its body (`gp picture`), as it does the body's own sprite. The board lists the sprites it draws (`gp picture --sprites`' model side, `gp theme look where`) in sprite RAM's order, lowest entry first, as the original's are listed, so the two lists read in the same draw order.

An extra sprite takes more keys (feature `sprite.board.extra.play`):

| Key | Meaning |
|---|---|
| `when` | Drawn only while it holds: `rules` (for each game machine named, the states it may be in), `states` (the body's own machine's), `bytes` (tests of bytes, below) and `counters` |
| `hidden_states` | States of the body's machine it isn't drawn in |
| `y` | A byte source (below). Its y is that byte as the sprite entry holds it, in place of the body's y. 0 draws nothing |
| `offset_facing_left` | The offset while the body faces left, in place of `offset`. Each a number or a byte source, as `offset` |
| `nudge` | A list of `{ states, offset }`: more offset in those states of the body's machine |
| `repeat = { count, max, step }` | Drawn `count` times (a byte source) and never more than `max`, each a `step` on from the one before |
| `anchor = { entity, index_from }` | Placed from another entity's body: the one `index_from` (a byte source) counts to among that entity's bodies in play. With no such body it isn't drawn |
| `entry = { pool }` | Drawn in a block of a pool of sprite entries |

A byte source is one of these:

| Source | The byte |
|---|---|
| `{ number = N }` | N, 0 to 255 |
| `{ word = W, byte = B }` | Byte B of the drawn body's `ext[W]` |
| `{ word = W, byte = B, entity = "NAME" }` | Byte B of `ext[W]` of the first live body of entity NAME, in body order (feature `sprite.board.from_entity`). With no such body it reads 0 |
| `{ counter = "NAME", byte = B }` | Byte B of the counter's value (feature `sprite.board.from_counter`). `byte` defaults to 0, the low byte |
| `{ slot = "ROWS", row = R, column = C }` | A byte of a `rows` slot. An optional `row_from` adds a value to the row. It is a byte source of its own, such as `{ word, byte }`, `{ word, byte, entity }` or `{ counter, byte }` |
| `{ imm = "$ADDR", code = ["SLOT"] }` | A byte of the ROM's code, as a scene's `imm` |

A source can be worked on (feature `sprite.board.arithmetic`). Each of `times`, `plus`, `minus`, `and`, `or` and `xor` is a number or another byte source. They apply in that order. Nest a source for another order. A picture, a flags byte or an offset keeps the low 8 bits of the result. A `row_from` takes the whole value, so a row can be past 255.

```toml
[entities.mole.board_sprite]
slot = "sprites"
# the table's byte with bit 0 flipped, at row 16 * ext[2] + byte 1 of ext[2]
picture = { slot = "mole_codes", row_from = { word = 2, times = 16, plus = { word = 2, byte = 1 } }, xor = 1 }
# a base picture plus 1
flags = { word = 1, plus = 1, and = 0x3f }
```

| Key | The value after it |
|---|---|
| `times` | The value times this |
| `plus` | This added |
| `minus` | This taken away |
| `and` | Only the bits set in this kept |
| `or` | The bits of this set |
| `xor` | The bits of this flipped |

A test in `bytes` reads a byte the same way: `word` and `byte` (with `entity` or not), or `counter` and `byte`. It can read a byte of a `rows` slot too (feature `sprite.board.when_slot`): `slot`, with `row`, `column` and `row_from` as a source's. Then every key given must hold: `mask` (some bit of it is set), `clear` (every bit of it is clear, feature `sprite.board.when_clear`), `at_least`, `below` and `equals`. Give one of them at least.

```toml
when = { bytes = [{ slot = "mole_flags", row_from = { counter = "round" }, column = 2, mask = 0x01 }] }
```

```toml
[[entities.cart.board_sprite.extra]]
offset = [{ word = 2 }, -4]                      # x from a byte of the body's words
picture = { slot = "cart_codes", row_from = { counter = "round" } }
flags = { counter = "round", byte = 1 }
when = { bytes = [{ word = 1, entity = "player", mask = 0x80 }, { word = 3, clear = 0x01 }] }
repeat = { count = { counter = "riders" }, max = 4, step = [8, 0] }
```

`gp model check` refuses a counter the model doesn't declare, an entity it hasn't, an `entity` without a `word`, and a source that gives two of `number`, `word`, `slot`, `imm` and `counter`. It refuses an operand that is no byte source, a `row_from` that is a plain number (that goes in `row`), and a test that gives two of `word`, `counter` and `slot`, or a `row`, `column` or `row_from` without a `slot`.

A pool (feature `present.board.entry_pools`) is blocks of sprite entries that bodies take in turn:

```toml
[present.board.entry_pools.mugs]
first = 40
size = 2
blocks = 8
```

A body with an extra sprite that shows in the pool takes the first block no body holds and keeps it while one of those sprites shows. The k-th of its sprites there takes the block's k-th entry. With no block free the sprite is placed as any extra is. The world keeps who holds each block.

### Clips

A routine that sets an object's picture from a list every few frames is a clip (feature `sprite.board.clips`). The first clip whose `when` holds draws the body's own sprite. With none the sprite is drawn from `picture` and `flags`.

```toml
[[entities.customer.board_sprite.clips]]
when = { states = ["walk"], bytes = [{ word = 3, mask = 0x01 }] }
every = 8
clock = "slot"
frames = [
  { picture = { slot = "walk_codes", column = 0, row_from = { word = 2 } } },
  { picture = { slot = "walk_codes", column = 1, row_from = { word = 2 } }, flip = true },
]
```

| Key | Meaning |
|---|---|
| `when` | As an extra sprite's. Empty: always |
| `frames` | Required: the pictures in order, going round. Each has `picture` (a byte source), and optionally `flags` (else the sprite's own) and `flip` |
| `every` or `every_from` | Required, one of them: the frames each picture lasts, a number or a byte source |
| `clock` | `body` (the default): the frames the body has been in play. `slot`: the frames any body has been in play at this body's place in the list of bodies, which outlasts the body. `turns`: the times the sprite's `turn_on` has run out (below) |
| `first_from` | A byte source: the frame the clip starts on. Default 0 (feature `sprite.board.clips.from_byte`) |
| `count_from` | A byte source: the count that picks the frame, in place of the clock (feature `sprite.board.clips.from_byte`). Give no `clock` with it |

The world keeps both clocks for every body of a model with a clip.

The frame shown is `(first + count / every)` round the frames. A game that keeps its own picture's count in a byte of the object is drawn in step with it by `count_from`. The picture then follows the byte and not the frames since the body appeared:

```toml
[[entities.lamp.board_sprite.clips]]
every = 4
first_from = { word = 2 }              # the frame the game starts it on
count_from = { word = 2, byte = 1 }    # the count the game keeps
frames = [{ picture = { number = 0x20 } }, { picture = { number = 0x21 } }]
```

A routine that counts a byte of the object down and swaps its picture each time it runs out is a clip on turns (feature `sprite.board.clips.turns`). `turn_on` on the sprite names the down-counter, a byte source. A clip with `clock = "turns"` goes by how many times it has run out. On a board whose sprites are a frame behind (`present.board.sprites_lag`), a frame is drawn with the count as it stood with the bodies drawn, so the picture swaps on the frame the game's does:

```toml
[entities.firefly.board_sprite]
slot = "sprites"
picture = { word = 1 }
turn_on = { word = 3 }                 # the countdown the model keeps
turn_from = { word = 3, byte = 1 }     # the phase a start loads

[[entities.firefly.board_sprite.clips]]
clock = "turns"
every = 1
frames = [{ picture = { number = 0x30 } }, { picture = { number = 0x31 } }]
```

| Key | Meaning |
|---|---|
| `turn_on` | A byte source: the body's down-counter. It runs out on a frame that ends with it at 0, or above where it was the frame before (it wrapped or was loaded again), and it wasn't at 0 the frame before. So a countdown counts one turn whether its 0 shows for a frame or not |
| `turn_from` | A byte source: the count of turns a body starts with. It is read when the body comes into play, and when a start loads it. Default 0 |

For each body the world keeps two numbers: its count of turns, and the byte it last saw (none before its first frame). A body out of play keeps neither. A start that loads a body reads `turn_from` and the byte before its first step, so a countdown that runs out on that step counts. Before the first frame ends the clip shows `turn_from`. The frame shown is `(first + turns / every)` round the frames, as for any clock. The saved state holds both numbers, so its version changed with them.

`gp model check` refuses `clock = "turns"` without a `turn_on`, a `turn_on` that no clip goes by, and a `turn_from` without a `turn_on`.

### A frame without the body's sprites

A program that empties its draw list for a frame copies none of an object it still places and compares: Tapper's bar setup ($4937 calls $5E99, which empties the list at $E11A and waits) leaves the bartender out of sprite RAM for a frame. `hidden` (feature `sprite.board.hidden`) says which frames, from a byte of the body's words:

```toml
[entities.player.board_sprite]
hidden = { word = 3, byte = 1, bit = 2 }   # while bit 2 of byte 1 of ext[3] is set
```

| Key | Meaning |
|---|---|
| `word` | Required: the `ext` word, 0 to 3 |
| `byte` | Which byte of it, 0 the lowest. Default 0 |
| `bit` | Which bit of the byte, 0 to 7: hidden while it is set. Without it, hidden while the byte isn't 0 |

On such a frame the board draws neither the body's own sprite nor its `extra`, and they take no entry of sprite RAM, so the frame is drawn as if the body weren't shown; the body stays where it is, in play and in the comparison. `present.hidden` hides a body by its rule state, `blink` on odd frames and a look's `sprites_off` every sprite; this one is the board's own, by the body's words.

A program that empties every object as a frame ends (Tapper's $5F31 before a bonus round or the game over) leaves them out of the next frame's picture only: that frame's own picture was copied from sprite RAM before the program emptied them. `gone_next` (feature `sprite.board.gone_next`) takes the same keys as `hidden` and is read as it is on a frame drawn from the frame before's bodies, so a hook that sets it as its step ends hides the body on the next frame. A frame drawn from its own bodies (a clip's frame 0, a loaded state, a jump) ignores it, so a hook's `loaded` can set it on a clip that starts on that last frame: the body shows on frame 0 and not on frame 1, as the original's. `hidden` on the loaded frame still hides it there. A body may have both.

```toml
[entities.customer.board_sprite]
gone_next = { word = 3, byte = 7, bit = 6 }
```

### Poses

Which code is which pose is the program's: a table of codes for each room and kind of body, a code and the one beside it shown in turn for a walk. `poses` (feature `sprite.board.poses`) names them in the model, each pose the codes a column of a `rows` table holds, so `gp theme kit GAME --rom ROM` names each code the person's plays showed by its pose (docs/theme-kit.md, "A game drawn by its board") and `gp theme look sheet` labels each cell with it. It changes nothing the board draws: `picture` still gives the code.

```toml
[entities.guest.board_sprite]
slot = "sprites"
picture = { word = 1, byte = 1 }
extra = [{ offset = [8, 0], picture = { word = 2 } }]
poses = [
  # byte 0x10 of each row of `blocks`, and the code xor 1; four rows a room
  { name = "walking", rows = "blocks", column = 0x10, toggle = 1, groups = [{ name = "room", every = 4 }, { name = "kind", of = 4 }] },
  { name = "drinking", rows = "blocks", column = 0x14, groups = [{ name = "room", every = 4 }] },
  # the mug, drawn by the body's first extra sprite: one row of `mugs`
  { name = "a full mug", rows = "mugs", column = 2, row = 0, extra = 0 },
]
```

A table whose rows each start one body in its own colours can say so: `bank_column` on a pose is the byte of each row that holds the colour bank (its low two bits, the number a sprite's flags carry). One arcade game's guests are four kinds a room, each drawn in three banks by the slot it starts in. With it `gp theme look sheet` lists every code and bank the table gives for the pose, with no frames where no recorded play showed it (`[table]` in names.toml names those), so the kit, the sheets and `gp theme pose make` have a cell and an original for a pose a play never reached (a guest turned to watch a show, seen in one bank of three). Without it the banks are those the plays showed. It changes nothing the board draws.

| Key | Meaning |
|---|---|
| `name` | Required: the pose, in words a theme maker reads |
| `rows` | Required: a slot of kind `rows` the codes are read from |
| `column` | The byte of each row that holds the code. Default 0 |
| `row` | Only this row. Without it, every row |
| `plus` | Added to the byte: 0x100 for the ninth bit, or a distance from the row's code. Default 0 |
| `toggle` | Each code xor this is the pose too (1: the code and the one beside it) |
| `groups` | How the rows group, outermost first: each `{ name, every, of }`, row r in group `(r / every) % of + 1` (`every` default 1, `of` default none), so row 6 above is `room 2, kind 3` |
| `extra` | The `extra` sprite (from 0) that shows it. Without it, the body's own |

`gp model check` holds each to a `rows` slot, an `extra` the body has, and groups of one row or more. The codes are read from the person's lift when the kit or the sheet is made, so they stay out of any repo; a `row` the table hasn't, or a `column` no row has, is refused there with the pose named.

### Figures

A body the board draws as several sprites that move together (a body with its head over it, the thing it carries beside it) is one figure to a theme maker, and a picture model drawing each sprite apart gives pieces that don't meet. `figures` (feature `sprite.board.figures`) names its poses, each the poses of its parts at their places, so `gp theme sheet` asks for each pose as one picture of the whole figure and `gp theme fit --large` cuts it at the seams into each part's picture:

```toml
[entities.porter.board_sprite]
poses = [{ name = "legs", rows = "steps", toggle = 1 }, { name = "legs back", rows = "steps", column = 2 }]
figures = [
  { name = "walking", parts = [{ pose = "legs", at = [0, 32] }, { entity = "head", pose = "head" }, { entity = "tray", pose = "tray", at = [32, 16] }] },
  # the same figure facing left, drawn with its own codes: cut from walking's picture flipped
  { name = "walking back", mirror_of = "walking", parts = [{ pose = "legs back", at = [32, 32] }, { entity = "head", pose = "head", at = [32, 0] }, { entity = "tray", pose = "tray", at = [0, 16] }] },
]
```

| Key | Meaning |
|---|---|
| `name` | Required: the figure's pose, in words a theme maker reads |
| `parts` | Required: its parts, each `{ entity, pose, at, flip }`: `pose` one of the `poses` of `entity` (default this body), `at` its picture's top left from the figure's in the board's picture's pixels (default `[0, 0]`), `flip = true` for a part the board draws flipped left to right (a symmetric face drawn as one sprite and the same sprite flipped beside it) |
| `mirror_of` | Another of this body's figures that this one is drawn as flipped left to right. It gets no cell of its own; its parts are cut from that pose's picture flipped, and they make a figure of the same size |

Row r of one part's pose goes with row r of the others' (a part whose pose has a `row` goes with every row), and the k-th code of a toggled pose with the k-th of the others, so each row and toggle is a pose of the whole figure. `gp model check` holds each part to a pose its entity has and `mirror_of` to a figure of the body that isn't drawn as another itself. `gp theme kit GAME --rom ROM` resolves them on the person's lift into the local part's `board_figures`, by the body's slot: each pose's group, the figure's size (the box of its parts' 32 by 32 pictures), its parts by picture name and place, and the parts of the poses drawn as it flipped. A pose whose parts are another's is that one. `gp theme sheet` gives each pose with a picture no pose before it draws one cell at the figure's size (its dashed box the original's bodies of its parts, at their places), none to a pose drawn as another flipped, and asks for the parts' codes in no cell of their own slots, so a code two poses share is drawn once, by the first. `gp theme fit --large` places the cell's picture by its parts' bodies, cuts it at each part's place into that part's `sprite-ENTITY-CODE` picture, and cuts the flipped poses' parts from it flipped; a picture already cut keeps the first. A part with `flip` is drawn flipped in the cell's original (`gp theme look piece` takes it as `PICTURE@X,Y,flipped`) and cut back flipped, and a picture that is both a part with `flip` and one without is cut from the one without, so a face drawn as one sprite and its mirror is one whole face to draw and one picture written. `gp theme look check` warns of a figure two of whose parts are one picture with neither flipped: the original then shows two left halves.

A board may draw a figure from parts of two poses: one body's sprite of one pose with parts of another (a bartender's torso of one pose over his walking legs as he kicks). `gp theme sheet` gave a pose a cell only when it had a picture no pose before it draws, so such a figure, declared or not, had no cell when other poses' cells draw each of its pictures, its halves were made apart and need not meet (GitHub issue 261). `gp theme look sheet` writes each figure its recorded plays showed as one into names.toml's `[together]`: for each sprite of a body that declares figures, it and each sprite touching it (within 32 board pixels across and down) of the same body or of an entity its figures take parts of, as `PICTURE@X,Y` from their box's top left (`,flipped` after a part drawn flipped), with the frames it showed in; a figure whose own sprite is drawn flipped is given unflipped, so facing either way it is one. `gp theme kit` marks `"together": true` each pose in `board_figures` with the same pictures as one of them (colour banks aside), and adds each other one whose every part is a picture of the body's figures and that no one pose has all the pictures of (nor the poses it is cut for flipped), marked so and named `seen together in the recorded plays`, after the model's poses. It says how many it marked and added, and each that gets a cell only by it. `gp theme sheet` gives a figure marked `together` a cell unless one cell before it draws all its pictures (colour banks aside), though other poses' cells draw each of them, and `gp theme pose codes` adds it to a run whose sheets were written before. A fit of its cell holds each of its parts, whose first cell is another pose's, to its other parts by `#+ with` (`theme_fit_large::held_beside`), so its pictures are drawn only in that figure. Without `[together]` (a names.toml written before it) nothing is marked and the sheets are as they were. Tests: `theme_board_kit::tests::a_figure_the_plays_show_from_two_poses_gets_a_cell_of_its_own`, `theme_sheet::tests::a_pose_the_plays_showed_whole_gets_a_cell_though_two_cells_draw_its_pictures`, `theme_pose_codes::tests::a_figure_of_two_poses_parts_is_added_though_each_picture_has_a_cell`.

Each of `picture` and `flags` is `{ word = W, byte = B }`, byte B (0 the lowest, default 0) of the body's `ext[W]` (W 0 to 3), or `{ number = N }`, N 0 to 255. A state mapping that reads two bytes into one word (`ram = [flags, picture]`) puts the first at byte 0 and the second at byte 1, so one word holds both. Each may also be any other byte source above (feature `sprite.board.values`): a row of a slot, the code, a counter or another body's word. `picture = { counter = "round" }` draws the picture the counter holds.

The body's position gives the entry's x and y. With the mapping's `board_units = true` (feature `platform.board_units`) the position is the board's own units, from the screen's top left with y down, and the board draws the 32 by 32 picture with its top left there, each unit two screen pixels: the entry holds the bytes that draw it there, `(x + 3, 241 - y)` (`gp_arcade::video::sprite_bytes`). Without it the position is the sprite RAM's own bytes, as the mapping reads them from the game's object slots (Tapper's model today), the entry holds them as they are, and the board draws the picture with its top left at `(x - 3, 241 - y)` units (`gp_arcade::video::sprite_place`). The two draw the same picture of the same frame, and a theme's picture of a sprite lands in the same place either way. An entity with a `board_sprite` is drawn only by the board; a body of an entity without one is still drawn by tile kind over the board's picture, placed the board's way.

A model that names none of this draws as before: an arcade model's bodies as boxes by tile kind, and the page's REVIEW REBUILD says so beside it.

## Themes

A large-art theme (docs/formats/theme.md, "Large-art rules") changes an arcade game's pictures with the same rules, the same reader and the same painter (`gp_present::art`) an NES game's theme is drawn with. Its rules name the board's pictures by names made from what the model already holds:

| Picture | Name | Size, in the board's picture's pixels |
|---|---|---|
| A screen | its `board-screen` slot, as the level's look or a `looks` entry names it: `screen_saloon` | 512 by 480 |
| A sprite | `sprite-ENTITY-CODE`: the entity with a `board_sprite` and the picture code its entry draws, in hex (0 to 1ff, the ninth bit from the flags): `sprite-mug-4d` | 32 by 32 |
| A sprite in one colour bank | `sprite-ENTITY-CODE@BANK`: the same picture code drawn in colour bank BANK (0 to 3, the low two bits of the entry's flags, `gp_look::board::banked_sprite_name`): `sprite-guest-1e@3`. Where the theme has one, the board draws it for that code in that bank and `sprite-ENTITY-CODE` in every other bank, so two characters the game draws with the same codes in other colours can each have their own picture | 32 by 32 |
| A counter's digit | `counter-COUNTER-D` for a `counters` entry, D from 0 to 9: `counter-score-7`. A one-digit entry whose counter holds the character code of the letter tile it draws (tapper's high score initials: 65 for A, `plus = -65`, the tiles A to J) is named by the letter, as a text's letters are: `letter-A` | 16 by 16 |
| A counter's tile | `counter-COUNTER` for a `repeats` entry: `counter-lives` | 16 by 16 |
| A screen's stage | `SLOT-N` for a screen several of a level's looks show (its colours changing a stage at a time, such as a title lit letter by letter), N its look's place among them from 1, the base look first: `screen_attract_logo-3`. A theme that draws a stage draws it on that look; any other look of the screen takes the screen's own picture | 512 by 480 |
| A text's letter | `letter-C` for a letter or digit a `texts` entry writes (the text's byte is its tile's code): `letter-A`, `letter-7`; any other tile `letter-xNNN`, its code in hex: `letter-x02e`. One picture redraws the letter in every text and every counter of letters | 16 by 16 |

A banked name (`NAME@BANK`) is a picture of its own: where a frame draws the code in that bank and the theme has a `pic` line for the banked name, the board draws that picture, else the code's own. Its `#+ recolor` lines hold where the theme names the banked picture at all; otherwise the code's own hold. A theme with no banked names draws as before. `gp theme fit --large` writes a banked frame of the kit (docs/theme-kit.md) under its banked name, and `--bank N` writes every sprite it fits under its name in bank N.

A theme centres text lines with `#+ text_center X0 X1 [Y0 Y1]` (each line within columns X0 to X1, and rows Y0 to Y1 when given, centred between the columns by its letters) and words a text its own way with `#+ text_say SLOT WORDS...` (that text's cells drawn as those words in the theme's letters; a space with no picture is drawn by neither). Each drawn cell of a text keeps its text and place (`CellDrawn::text`).

A theme leaves a counter off the screen with `#+ counter_off COUNTER [when COUNTER CMP VALUE ...]`: while every test holds (always, with none), the cells of each `counters` and `repeats` entry of the model's counter COUNTER are drawn by neither the theme nor the board, so the screen under them shows (the theme's room where it draws the screen). The tests read the model's counters as a look's `when` does, `CMP` one of `<`, `<=`, `==`, `!=`, `>=`, `>`. Tapper draws player 2's score (`score_2`) through a one-player game, a lone 0 at the top right, as the original does; a theme that would rather show it only once a second player has points says `#+ counter_off score_2 when score_2 == 0`. A digit's picture can't do this, since it is every such digit of the counter. Each counter's cell keeps its counter (`CellDrawn::counter`). A rule naming a counter the model hasn't got is passed over, as a picture's name is; a line that can't be read is skipped as any `#+` line is.

Sizes and places in the rules are the board's picture's pixels (512 by 480), and `scale N` draws the canvas N times that. A screen can also be built from the theme's pieces on its own cells, `#+ room` lines that sort the screen's cells by tile code, colour bank, priority and colours read from the lift (`BoardArt::screen_cells`), so the theme holds no picture or layout of it (docs/formats/theme.md, "Rooms"). A `pic` line draws its art at the picture's place: a sprite's at the rectangle the board draws its entry in, a counter cell's at its cell, a screen's over the whole picture. `timed`, `also`, `held`, `face`, `near`, `elsewhere`, `prop` and `drift` work as on the NES (`also BUILD ART W H DX DY` draws another picture with a body while it shows BUILD, over it), a level being a screen's slot name; `#+ hud_over` changes nothing, since the board has no HUD of its own. A sprite's name in one colour bank (`sprite-ENTITY-CODE@BANK`, BANK the low two bits of its flags) is drawn in that bank from any line that draws a picture, `pic`, `timed` and `also`, plain, in a region (`#+ in`) or on a screen (`#+ on`); one that only a `#+ recolor`, `held` or `face` line gives keeps the code's own picture (row colour-bank-hand-in-on-one-numbering).

Each frame, the page's `gp_board.wasm` lays the frame out as the board draws it (`gp_look::board::BoardArt::themed`), makes a scene of those names, runs the theme's painter over it once a game frame, and leaves out of the board's own picture what the theme draws: a sprite drawn as art loses its entry of sprite RAM, a digit drawn as art shows the screen's own cell, and a screen drawn as art leaves every pixel no sprite drew clear (a counter's cells still drawn keep their pixels of colour other than 0). The page paints the theme's draws with the board's picture among them, over the theme's screen and under its sprites. A theme that names nothing the frame shows draws the board's picture as it is, pen for pen. A rule naming a picture the board hasn't got is passed over, as on the NES, and rules that name none of the board's pictures are refused as a theme for another game.

The names hold no lifted value: an entity's name and a code (one byte, below `gp template served`'s run of 32) are in the model, and the codes each entity shows are found on the person's own machine. `gp theme look sheet --game GAME` plays the game's recorded inputs (inputs/) on the model with the person's own romset and writes, under `$GP_HOME/work/theme-kits/MODEL/board` or a folder they name outside any repo, `names.toml` (each name the game showed, with how many frames, each sprite both as `sprite-ENTITY-CODE` and in the bank it was drawn in, `sprite-ENTITY-CODE@BANK`) and a contact sheet of each entity's codes (a code seen in more than one bank once per bank, labelled `CODE@BANK`) and each screen. Those are pictures of the ROM's game and never go in a repo. `gp theme look check` reads a theme against the board's names, refuses a name the game hasn't got and warns of a sprite code the sheet never saw; `gp theme look new` lists the names to draw.

`gp theme look coverage THEME --game GAME [--clip ID ...]` says what of the board a theme leaves to the board though it means to draw it, with no person watching (row theme-coverage-over-clips). It plays each corpus clip (every `inputs/ID.presses` after its `ID.start.presses`, or the clips named) on the person's own romset, draws each of the clip's frames as the page does (`BoardArt::themed_lagged`: the sprites a frame late, the painter kept over the clip, as `Companion::themed` draws them), and reads from the frame (`Themed::kept`, `Themed::kept_cells`) which sprites, counters' digits and texts' letters the board still draws. It lists each sprite whose name the theme draws a picture by (`pic`, in its colour bank `NAME@BANK` or plain), each one of a body the theme draws another sprite of that the theme neither has a picture for nor recolours (`#+ recolor`), and each one a figure has as a part (a `#+ sprite`'s anchor, or what its `claim` or `count` input finds) that no figure took on that frame (unclaimed: a body a figure claims is the theme's); and each digit or letter whose name (`counter-NAME-D`, `counter-NAME`, `letter-C`) the theme draws a picture by, and each one of a counter or text the theme draws another cell of that it has no picture for (a digit or letter in the board's font among the theme's; a space is never listed). They come as stretches: the clip, its frames counted from the clip's first, then for a sprite its body, entity, code, colour bank and name, for a cell its column and row, its counter or text and its name (`kind` in --json says which: `sprite` or `cell`). Any stretch exits 1, so a theme change can be checked by a script and each stretch filed as the fix. THEME is a theme's folder, its theme/ folder or a name among the game's `themes/`. `--look A-B` writes those frames of each clip as the board's own picture beside the theme's frame, each sprite and cell listed boxed in red, under `$GP_HOME/work/theme-coverage/MODEL/THEME` or `--out` outside any repo. A room the theme builds (`#+ room`) is drawn there from its pieces as the page paints it (`gp_look::paint::stage`: the backdrop's gradient, then each piece's part in its box, mirrored, shaded and cut as the room's rules lay it), with its sliding and reacting pieces as that frame shows them.

To look at one picture in play, `--shows PICTURE` (repeatable) asks which frames draw it, in place of the gaps (row coverage-shows-a-picture). PICTURE is a name as `gp theme look sheet`'s names.toml has it: a sprite plain (`sprite-ENTITY-CODE`, any colour bank) or in one bank (`sprite-ENTITY-CODE@BANK`), a screen's slot or its look's own name, a counter's or a letter's cell. It lists runs of frames that draw the picture at one place: the clip, the frames counted from the clip's first, the name and its place (left, top, width and height in the board's picture's pixels; a screen is the whole picture). A name never drawn in the clips played is said, and exits 1. With `--shows`, `--look A-B` writes only the frames in A-B that draw it, the picture boxed in red, and `--crop` writes each place's surroundings (24 pixels around it, within the screen), the board's own left and the theme's right, enlarged 4 times, as `CLIP-FRAME-PICTURE-K.png`, at most 600 a run.

`gp theme look coverage THEME --game GAME --rooms [FRAME]` plays no clip: it builds each room the theme builds on the lift's set (`#+ room`, held to its `sets=`) from the screen's cells in the person's own lift, as the page does, and writes it as `room-SCREEN.png` in the same folder, the board's own screen on the left and the room on the right at the room's stage scale, with no bodies and its `#+ room_react` and `#+ room_scroll` pieces as game frame FRAME (0 when not given) shows them, a `room_react_when` test holding for no counter. For each it says how many cells its rules laid pieces on, and the lines of the rules that found no cell there (row room-preview-offline). A room's pieces are checked this way before anyone plays the game with them.

## Tapper

Tried on a copy of Tapper's package (not the games repo) on 2026-11-14, with the saloon's screen at $6221, the palette at $616D, the intro's pokes ($540A to $5414) and the bars' colours ($5751) as `palette_writes`, and board sprites for the bartender, customers, mugs, taps, the tip and the dancers. On `tapper.l1.001` every play frame's stage is the original's but for the score, the lives and the level number, which the vblank writes into video RAM and the model doesn't keep; the sprites differ where the model's state holds no picture (the bartender and the customers are fixed pictures there, since no word of theirs is free) and where it has no body (the bars' end pieces at E356 to E375).

Tried again on a copy on 2026-11-14 with `looks`, `counters`, `repeats`, a presentation group for the bars' end pieces (docs/formats/state-mapping.md) and the customers' flags and picture read through `strides`: every bar draws its own stage and colours (the stages the setup picks from $61ED by the levels cleared, the bonus round's from $2546, the bar colours from $5751 and the space bar's pokes at $573E), and the score, player 2's score, the lives and the level number are drawn as the vblank draws them ($05D5, $5D45, $5D8C). Frames with the whole background the original's went from 0 to 86 of 336 on `tapper.l1.001` and 132 of 270 on `tapper.die.001`; the rest differ where the model's counters stand still (Tapper's hooks don't keep the score, the lives or the bonus round's counter yet) and where its bodies are drawn otherwise. All 54 clips stay exact.
