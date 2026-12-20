# Format v1: actors in the game's terms

Format v1 is how a theme says what it draws without naming anything of the board's (GitHub issue 296; decided on issue 278). An actor says which body of the game it is, where that body is on a lane, and which picture it shows in each pose. A view turns a place on a lane into a place on the screen. A game's data layer, one file beside its model, says which of the board's pictures each pose is.

So a theme's actors stay the same when the board changes. They also stay the same when the view changes, which is what lets a game be drawn from another angle later.

The code is in `crates/gp-theme-records/src`: `place.rs`, `data.rs`, `line_layer.rs`, and the version 2 fields of `actor.rs` and `room.rs`.

## The records

| Record | File | What it holds |
|---|---|---|
| `gp-actor 2` | `THEME-src/actors/NAME.toml` | The body it is, its place and its poses ([actor.md](actor.md)) |
| `gp-room 2` | `THEME-src/rooms/NAME.toml` | Its pieces, each with a place ([room.md](room.md)) |
| `gp-view 1` | `THEME-src/views/NAME.toml` | How a place becomes a place on the screen |
| `gp-line-layer 1` | `THEME-src/line-layers/NAME.toml` | A picture drawn line by line |
| `gp-data 1` | `GAME/data/SET.toml` | The board's pictures of each pose of each body, for one set of the game's ROMs |

## A place

A place is a lane, a distance along it and a height over it. An actor's `[place]` says where each number comes from: a whole number, or the name of a field of its body in the game's model.

```toml
[place]
lane = 0
distance = "x"
height = "y"
```

The body's screen place stays its own, as the game gives it, so a clip still checks it.

## A view

A view has a kind. The one kind is `flat`: each lane is a line on the screen.

```toml
format = "gp-view 1"
name = "flat"
kind = "flat"

[[lane]]
lane = 0
origin = [0, 0]
along = [1, 0]
up = [0, 1]
```

A place is at `origin + distance * along + height * up`, in game pixels. `up` is one pixel up when left out. `nearer = "less"` says the smaller distance is in front; left out, the larger one is. The lanes are listed back to front. On Moss Hop this view gives each body's place of today on every frame (`reach::tests::the_flat_view_gives_moss_hop_s_screen_places_frame_for_frame`).

A second kind of view (a turn for each lane, a scale by distance) is one more kind here and no change to an actor.

## Depth

No depth is typed on a version 2 actor. Things are drawn back to front by their places (`place::order`):

1. A piece with no lane is behind everything.
2. Lanes are drawn in the view's order.
3. On one lane, the nearer distance is in front.
4. At one place, a piece is behind an actor unless it says `over_actors = true`.
5. Two actors at one place keep the order of their records.

So one piece can hide an actor before it and stand behind an actor past it.

## A transform

A pose and a piece may carry `transform = [a, b, c, d, e, f]`, a 2x3 matrix about the middle of the draw's box. The first four numbers are in 1024ths and the last two in sixteenths of a game pixel. Left out, it is the identity, `[1024, 0, 0, 1024, 0, 0]`, and a record with none reads as it did.

## A per-line layer

A per-line layer is one picture drawn line by line: each screen line takes its own row of the picture, at its own scale and shift. A floor in perspective is one.

```toml
format = "gp-line-layer 1"
name = "floor"
art = "pieces/floor.png"
lane = 0

[[key]]
row = 120
src = 0
scale = 256

[[key]]
row = 200
src = 1024
scale = 1024
```

`row` is the screen line, `src` the picture's row in sixteenths of a pixel, `scale` the width of a picture pixel in 1024ths of a game pixel, and `shift` the picture's middle from the screen's in sixteenths of a game pixel. The lines between two keys take their numbers in proportion. It stands on a lane like a piece. `room` names the room it is in; left out, it is in every room.

## The data layer

`GAME/data/SET.toml` is the one place a port's theme work names the board. A theme never reads it by itself: the theme's build plan names the set (`data = "SET"` in `[build]` of `theme.toml`), and `gp theme build` makes art.txt's `pic` lines from the actors' poses and the set's pictures. The plan's entry `poses ACTOR` places an actor's lines; with no entry they come last.

```toml
format = "gp-data 1"
set = "mosshop"

[[body]]
name = "player"

[[body.pose]]
name = "stand"
builds = ["frame-1-0.png"]

[[room]]
name = "start"
screen = "main"
```

The same actors build on another set with no change to their records (`crates/gp-cli/tests/format_v1_mosshop.rs`). Moss Hop's own data layer is `templates/mosshop/data/mosshop.toml`.

A body may also hold the board's names a version 1 actor held: `sprites`, `shares`, and for each of the actor's figures (`[[body.figure]]`, by the figure's name) its `anchors` and the sprites each input looks for (`[[body.figure.input]]` with `build` or `builds`). `gp theme build` gives a version 2 actor its body's names back before it makes the actor's lines, so they are the lines it made at version 1.

## Moving a theme

`gp theme migrate GAME THEME --data SET` moves what is structured to format v1. Without `--write` it lists and writes nothing.

- Pictures and recipes: each pose's and element's record is the one picture record (the command's first step, as before).
- Verdicts: the stores from before the verdict type go to `THEME-src/verdicts.jsonl` (`gp theme verdict migrate`).
- Actors: each version 1 actor becomes a version 2 actor. Its body is its own name. The board's names it held go to that body in `GAME/data/SET.toml`. Its identity, pictures, depth, figures, frames and slots stay on it.
- Not moved: every block of copied lines (`[[art]]`, `[[made_from]]`, `[[frame_checks]]`) of an actor or a room. Each is listed with its record and its line count. Nothing of it is written: the moved actor has none, and a room's record is left as it is. The rooms and the actors' pictures are written anew as pieces and poses.

With `--write` a moved actor's file no longer has its blocks. They stay in git's history only.

## What an older gp does

A gp from before format v1 reads `gp-actor 1` and `gp-room 1` only. It refuses a version 2 actor or room by name ("a version this gp does not read ... a newer gp wrote it") and never reads it as something else. It does not know the kinds `gp-view`, `gp-line-layer` and `gp-data`, and reads none of their files. It refuses a `theme.toml` whose `[build]` has `data`, since it knows no such field.

This gp reads both versions. A version 1 record stays version 1 when it is written again, until it holds a version 2 field.

## How it is drawn

`gp theme build` writes the records into art.txt as lines both painters read: the page's and the tools'. The build plan names the view (`view = "NAME"` in `[build]`, the file `views/NAME.toml`). A theme with pieces or per-line layers and no view is refused.

| Line | Says |
|---|---|
| `#+ view flat` | The theme is drawn by place |
| `#+ lane N OX OY AX AY UX UY more\|less` | Lane N: its origin on the screen, a step along it, a step up, and which end is nearer |
| `#+ place PICTURE LANE DISTANCE HEIGHT` | Where the body showing this picture of the game's is. Each is a number, or `x` or `y`: the body's own place |
| `#+ piece SCREEN NAME ART W H X Y LANE DISTANCE over\|under [a b c d e f] [sets=A,B]` | A room's piece on each screen the data layer gives its room. Lane `-` is behind every lane. With `sets=`, on those ROM sets only |
| `#+ view_cuts SCREEN...` | The screens of version 1 rooms: they keep their cut rules and are not drawn by place |
| `#+ line_layer SCREEN NAME ART LANE DISTANCE` | A per-line layer; screen `-` is every screen |
| `#+ line_key NAME ROW SRC SCALE SHIFT` | One key of it |
| `#+ transform PICTURE a b c d e f` | The transform of the pose showing this picture |

A place reads the body's `x` and `y` today. A place that reads another field is refused by name.

Depth. The frame holds the placed bodies, the pieces and the layers in paint order, farthest first. An actor is on its side of each piece by their places, whichever the game lists first. A body with no place is drawn after, as before.

The cut rules. A theme with a view reads no `#+ room_front` and no `mask_sprite` or `mask_edge`: the lines are read and not used. Depth is by place alone. A screen `#+ view_cuts` names is the exception: it keeps its cut rules and is drawn as a theme with no view (GitHub issue 305).

A screen of pieces. On a screen a placed piece names, the board's screen is not drawn under the pieces.

A piece laid by cells makes today's `#+ room` lines, so it is drawn as those lines always were ([room.md](room.md), "Laid by cells").

A transform. A draw with one is turned about the middle of its box. With the identity, or none, a draw is painted by the same steps as before, so its pixels are the same.

A per-line layer. "The same" in the two painters means this: each line draws the same row of the picture over the same rows and columns of the screen, to within one image pixel. The page smooths a strip as it smooths every picture. The tools' painter takes the nearest pixel. Their pixels inside a strip are not held equal.

An older gp passes over each of these lines and draws the theme's `pic` lines in the game's order.
