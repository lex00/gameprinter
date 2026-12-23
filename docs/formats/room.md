# Room records (`gp-room 1` and `gp-room 2`)

A room is the background layer a theme draws: a screen's tiles and pieces and what they do as the game plays, the stage's pieces, and the letters and digits, which are the room named `text` (GitHub issue 207; decision 15 of issue 170). Its record is `GAME/themes/NAME-src/rooms/ROOM.toml`. The code is `crates/gp-theme-records/src/room.rs`.

| Field | What it holds |
|---|---|
| `name` | Its name, the file's too: the screen's (`screen_saloon`), `stage` for the stage's pieces laid before any screen's room, or `text` |
| `[[plane]]` | Its planes, back to front: `name`, `depth` (sorted with the actors' depths; a larger one is in front) and `pieces`, the room's pieces on it by the names its lines give them. Nothing draws by them yet: the room is drawn whole as its lines say |
| `[[art]]` | Its lines of art.txt in chunks: a screen's `#+ room NAME sets=...` line and every `#+ room_*`, `stage_piece` and `#+ on` line after it, with the notes above them; the stage's `stage` and `stage_piece` lines; for `text`, the `pic letter-*` and `pic counter-*` lines and the `#+ text_*` and `#+ counter_*` lines |
| `[[made_from]]`, `[[frame_checks]]` | Its lines of the made-from and frame-check facts (a letter's `placed` line, say) |

`gp theme build` puts each chunk in its place in art.txt ([theme-build.md](theme-build.md)), and `gp theme build --take` makes the rooms from a theme's art.txt: one for each screen its `#+ room` lines open (a screen drawn for two sets of the board's tiles has both sections in one record, two chunks), `stage` and `text`.

What a room's lines say is read from them: its sets (`sets=` of its `#+ room` lines), its pictures (each picture file its tiles and pieces draw, `Room::pictures`) and its behaviours (`#+ room_react*`, `#+ room_scroll` and `#+ on` lines, `Room::behaviours`).

## Planes

A room split in planes with a depth each is how a theme can draw a figure between the bar and the back wall because the bar is a plane in front of it, not because a mask cuts it (research report 274, "Split planes with a depth per actor"). An actor's depth ([actor.md](actor.md)) and a plane's sort by the same number. The record has the place for them; the drawing by planes, with a check that the planes hide the figures the board's own order and masks hide, is a later issue's.

## Not yet

The room-piece originals are in three places: `element-originals/` and the pieces of the theme's run in the home, and the theme's `theme/pieces/`. The record names the pictures the room draws from `theme/pieces/`; the run's copies are not moved into one store yet.

## Version 2: pieces with places

A version 2 room is a list of pieces ([format-v1.md](format-v1.md); GitHub issue 296). Each `[[piece]]` has a `name`, its picture `art`, its `size` and where it is drawn (`at`), and where it stands in the game's terms: a `lane` (left out: behind every lane) and a `distance` along it. `over_actors = true` puts it in front of an actor at its very place. A piece may carry a `transform`. Under a [radial view](format-v1.md#a-radial-view) a piece on a lane may be `turned` with it, and a long one says the line it stands on (`base = [[X1, Y1], [X2, Y2]]`, `tall`).

An actor is in front of a piece or behind it by their places, so the same piece can hide one actor and stand behind another. `gp theme actor check` refuses a version 2 room that keeps an `[[art]]`, `[[made_from]]` or `[[frame_checks]]` block.

### The screen is the room's (GitHub issue 305)

A version 2 room replaces the board's screen. On a screen a placed piece names, the painter draws the pieces and nothing of the board's under them. `gp theme look check` counts the screen as drawn and says how many pieces draw it (`3 pieces drawn by place on 1 screen in place of the board's own`). The tests are `art::tests::a_screen_in_pieces_draws_nothing_of_the_board_s_under_them` and `format_v1_mosshop`.

### One room in pieces, another in lines

The view is per room. With a view, a version 1 room keeps its cut rule (`#+ room_front`) and its screens are not drawn by place. A `#+ mask_sprite` holds on every screen, a room in pieces too (GitHub issue 306). `gp theme build` names its screens on a `#+ view_cuts` line. So a theme can move to pieces one room at a time. The tests are `art::tests::a_screen_that_keeps_its_cut_rules_is_not_drawn_by_place` and `room_lines::tests::a_theme_builds_its_rooms_in_pieces_beside_a_room_in_lines`.

### Laid by cells

A piece is placed on the room at `at`, or laid by cells. A piece laid by cells names a class of the screen's cells (`cells`). It is laid over every cell of the class, so a room the board draws by tiles becomes pieces with no picture made again. It is drawn with the room, behind every lane. It takes no transform. With a `lane` its cells stand at a place too ("Standing at a place" below).

| Field | What it says |
|---|---|
| `cells` | The class of cells, by the name the data layer's room gives it |
| `lay` | `fill` (left out): repeated over the cells at its size from the screen's top left. `at`: at its size at each cell, its top left `at` game pixels from the cell's. `box`: over each group of the cells, as large as the group |
| `mask` | A fill only on the cells' pixels that pass this test of the data layer's room |
| `edge = "art"` | With a mask, the picture's own clear pixels give the edge |
| `stage_size` | Its size in the stage's pixels, when that is not `size` times the `stage` line's scale (a picture 250 by 163.5 game pixels is `stage_size = [2000, 1308]` at scale 8) |
| `sets` | The ROM sets it is laid on. Left out: every set |
| `lane`, `distance`, `over_actors` | Its cells stand at this place (GitHub issue 307). Left out: drawn with the room alone |
| `over_unplaced` | With a lane: the bodies with no place are drawn before its cells, so they hide them too |

A one-cell picture laid as a fill, or a picture laid `at` its cells, is mirrored where the board mirrors the cell's tile. A piece that should follow the board's mirror is laid by cells.

The class and the mask are the board's (tile codes and pixel tests), so they are in the game's data layer, never in the room's record. A room in the data layer may be listed once for each group of ROM sets whose screens differ in their tile codes, and each listing may name more screens:

```toml
[[room]]
name = "glade"
screen = "level-glade.png"
screens = ["level-glade2.png"]
sets = ["moss"]

[[room.cells]]
name = "ground"
tiles = ["0x01-0x03"]

[[room.cells]]
name = "edge"
banks = [1]
cols = ["0-2"]
colors = ["r>g+10"]
share = 40
not = ["ground"]

[[room.mask]]
name = "green"
colors = ["g>r+20"]
```

A class takes `tiles`, `banks`, `prios`, `cols`, `rows`, `colors`, `share` and `not`, as a `#+ room_cells` line takes them (room rules, [board-art.md](board-art.md)).

### Standing at a place

GitHub issue 307. A piece laid by cells with a `lane` is drawn with the room, as before. Its cells also stand at its place. On a screen drawn by place, the room is drawn again over its cells in depth order with the bodies that have a place. A body behind it is hidden there. A body in front of it is drawn over it. What is drawn again is the room on those cells: every piece laid there and its sliding and reacting pieces too. It is the cells, not the picture's box. To stand a whole door in front, stand the class of all the door's cells.

A piece with a lane and no `art` lays nothing. It stands its cells at its place, and needs no picture. It takes no `size`, `at`, `lay`, mask, behaviour, alternative or `picture`.

A body with no place is drawn after every placed thing. With `over_unplaced = true` it is drawn just before the piece's cells, so they hide it.

A version 1 `#+ room_front` box is a class of its cells in the data layer (`cols`, `rows`) and a piece with no `art` over it. Put the piece on the view's front lane at a distance nearer than any body. Give it `over_actors = true` and `over_unplaced = true`. It then paints as the box did ([format-v1.md](format-v1.md), "A piece laid by cells with a place").

### A behaviour

A piece laid `at` its cells may show frames of its own:

| Field | What it says |
|---|---|
| `hold` | The game frames its own picture shows, as the first step of a cycle |
| `[[piece.frame]]` | The cycle's next pictures: `name`, `art`, `hold`, and `size` when it is not the piece's |
| `[[piece.when]]` | A picture drawn instead while a test of the model's counters holds: `name`, `art`, `test = "power < 1"`. The first that holds wins |
| `drift = [VX, VY, PER]` | It moves VX, VY game pixels every PER game frames and wraps round the screen |
| `stagger`, `stagger_rows` | Each placement shows the cycle `stagger` frames on from the one before, or from the row of cells above with `stagger_rows = true` |

Any piece laid by cells may scroll: `scroll = [DX, EVERY]` slides every draw of its picture in the room DX stage pixels every EVERY game frames.

### Alternatives

A piece laid by cells may be one of several pictures, each as likely. `[[piece.alt]]` lists the others (`name`, `art`, and `size` when it is not the piece's). The room's seed picks one, the same on every screen. `pick = "KEY"` makes lists of the same count and key pick the same place in each.

### The lines it makes

The record is structured, and the painter reads the lines it has always read. `gp theme build` makes them (`crates/gp-theme-records/src/room_lines.rs`):

| Record | Lines |
|---|---|
| A placed piece | `#+ piece SCREEN ...` for each screen of its room, with `sets=A,B` last when it has sets |
| Each picture of a piece laid by cells | `stage_piece NAME ART W H`, once, unless the stage has it already |
| Each listing of the room in the data layer | `#+ room SCREEN... sets=...`, a `#+ room_cells` line for each class, then each piece's line in order |
| A fill, a mask, a box, a piece at its cells | `#+ room_fill`, `#+ room_mask CLASS NAME TESTS [edge=art]`, `#+ room_box`, `#+ room_at CLASS NAME DX DY`; alternatives as `a\|b\|c` and `pick=KEY` |
| A behaviour | `#+ room_react CLASS DX DY NAME:HOLD...`, `#+ room_react_when`, `#+ room_react_drift`, `#+ room_react_stagger N [rows]` |
| A scroll | `#+ room_scroll NAME DX EVERY` |
| A lane on a piece laid by cells | `#+ room_place CLASS LANE DISTANCE over\|under [unplaced]` after its own lines; alone for a piece with no `art` (GitHub issue 307) |
| The room's note, a piece's note | `# ` lines: the room's above its first block, a piece's above its lines in the first block that lays it |
| A piece's `picture` | `cell SHEET ID PIECES` (a pose's record) or `placed PIECES` (an element's) in made-from.txt |
| A room with `placed = true` | `placed SCREEN...` in made-from.txt for each listing in the data layer: its screens, then its `placed_screens` (GitHub issue 307), each once |
| The room `stage`: `stage`, `[[stage_piece]]` | `stage SCALE R G B R G B`, `stage_piece NAME ART W H` |
| The room `text`: `[[part]]` and its `[[part.text]]` lines | `pic letter-*`, `pic counter-*`, `#+ text_center`, `#+ text_say`, `#+ counter_off`; each `room text` entry of the plan places the next part |

The fields of the room `stage` and the room `text` are in [format-v1.md](format-v1.md) (GitHub issue 306). The tests are `room_lines::tests_306`, and `room_lines::tests_307` for a lane on a piece laid by cells, `placed_screens` and a counter's tile.

So a room in pieces paints what the same lines written by hand paint. The test is `room_lines::tests::a_room_in_pieces_paints_what_its_lines_paint`: a made-up room with every way of laying, a cycle, a test, a drift, a scroll, alternatives and a piece of one set, built over made-up cells on two groups of sets and six seeds, draw for draw against its hand-written lines.

The build names what it can't lay: fields that don't go together, a class or mask the data layer has not got, no `stage` line, a picture the stage has under another file, sets that take some of a listing's sets, and a line the painter can't read.

Not yet: a placed piece takes no behaviour and no alternatives, and is not mirrored with the board. Lay it by cells instead.
