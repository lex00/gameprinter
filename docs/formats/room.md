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

A version 2 room is a list of pieces ([format-v1.md](format-v1.md); GitHub issue 296). Each `[[piece]]` has a `name`, its picture `art`, its `size` and where it is drawn (`at`), and where it stands in the game's terms: a `lane` (left out: behind every lane) and a `distance` along it. `over_actors = true` puts it in front of an actor at its very place. A piece may carry a `transform`.

An actor is in front of a piece or behind it by their places, so the same piece can hide one actor and stand behind another. `gp theme actor check` refuses a version 2 room that keeps an `[[art]]`, `[[made_from]]` or `[[frame_checks]]` block.
