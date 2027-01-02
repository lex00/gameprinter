# A theme built from its records (`gp theme build`)

A theme's art.txt is built from its records, and the built file is committed, so a reviewer sees what a change of a record does (GitHub issue 208; decision 3 of issue 170). The facts that were side files beside it, `theme/made-from.txt` (where each picture came from) and `theme/frame-checks.txt` (what the fit's frame checks saw), are on the records too, and the files are gone. The code is `crates/gp-theme-records/src/build.rs` and `crates/gp-theme-cli/src/theme_build.rs`.

## Whose each line is

| Lines | Record |
|---|---|
| A figure's `#+ sprite`, `#+ sprite_anchor`, `#+ sprite_input`, `#+ sprite_depth`, `#+ sprite_frame` and `#+ sprite_slot` lines | Made from the figure on its [actor](actor.md), with the depths its behaviours add (`actor::figure_lines_with`) |
| A behaviour's `timed`, `#+ also` or `#+ play` lines | Made from the [behaviour](behaviour.md) (`behaviour::lines`), found in art.txt by their text |
| A screen's `#+ room` line and every `#+ room_*`, `stage_piece` and `#+ on` line after it; `stage` and `stage_piece` lines before any room; the letters' and digits' `pic letter-*` and `pic counter-*` lines and the `#+ text_*` and `#+ counter_*` lines | Held by a [room](room.md): the screen's, `stage`, `text` (the letters and digits) |
| A sprite's `pic`, `timed`, `also`, `#+ with`, `#+ recolor`, `#+ also`, `#+ on`, `#+ when` and `#+ mask_sprite` lines | Held by the actor that draws the sprite: by name, by the name less its bank, by the board's sprite code and bank (`1f@0`, the same picture under another entity), else by the actor whose lines draw the same sprite or picture file |
| The file's head (`gp-art 1`, `scale`, `#+ draw_scale`), the `limit` line, and each `#+ scene` with its `#+ scene_when` lines | Made from the theme's settings: `[build.head]`, `[build.limit]` and `[[build.scene]]` (below) |
| Every other line | The theme's own, in its settings' `[build]` (`THEME-src/theme.toml`): the exceptions, lines no record makes yet |
| A made-from line (`cell`, `fit`, `kept`, `placed`, `not placed`, `hand`, `picture`) | The record of the first picture it names, found as above; `sheets` and `made-with` are the theme's, made from `[build.made]` |
| A frame-checks line | The record of the picture it is about |

A note (a `#` line or a blank one) is the record's whose line comes after it; the notes at the end of a file are the last line's.

## Chunks and the order

A record holds its lines of each file in chunks, one after another: `[[art]]`, `[[made_from]]` and `[[frame_checks]]`, each with `lines`, a multi-line string. The theme's settings' `[build]` keeps the order of each file, `art_order`, `made_from_order` and `frame_checks_order`, one entry a line: `theme`, `actor NAME` or `room NAME` (the record's next chunk), or `figure NAME` and `behaviour NAME` (the lines made from it). The theme's own chunks are `[[build.art]]`, `[[build.made_from]]` and `[[build.frame_checks]]`.

A chunk a record has past its entries goes after its last one, a figure no entry names goes after the last figure, and a behaviour no entry names after the last behaviour (else the last figure), so a line added to a record lands beside its others with no edit of the order.

## The theme's own records

The theme's own lines are made from records in `[build]` (GitHub issue 309; `crates/gp-theme-records/src/theme_lines.rs`). Six entries of an order place them: `head`, `limit`, `scenes`, `emitters`, `far_layers` and `panels`. A record no entry places is named, and so is an entry with no record. Each record takes a `note`, written as note lines above its line.

| Record | Fields | Lines | Entry |
|---|---|---|---|
| `[build.head]` | `note`, `scale`, `draw_scale`, `draw_scale_note` | `gp-art 1`, the note, `scale N`, `#+ draw_scale N` | `head` in `art_order` |
| `[build.limit]` | `on`, `note` | `limit on` or `limit off` | `limit` in `art_order` |
| `[build.lit]` | `white`, `halo`, `cover` (hundredths), `note` | `#+ lit WHITE HALO COVER`, how a body in a routine's burst of light is drawn ([theme.md](theme.md)) | `limit` in `art_order`, after its line |
| `[build.stands]` | `tall`, `note` | `#+ stands TALL`, a routine's actor drawn at its place's size ([theme.md](theme.md)) | `limit` in `art_order`, after `[build.lit]`'s |
| `[[build.scene]]` | `name`, `file`, `settings`, `note`, and `[[build.scene.when]]` with `once`, `after`, `then`, `note` | `#+ scene NAME FILE settings TITLE`, then a `#+ scene_when` line for each `when` | `scenes` in `art_order` (every scene, in the records' order) |
| `[[build.emitter]]` | `name`, `color` or `art`, `size`, `count`, `life`, `speed`, `angle`, `pull`, `fade`, `seed`, `note` | `#+ emitter NAME ...`, what a burst of particles looks like ([theme.md](theme.md#bursts)). `life`, `speed` and `angle` are ranges, `[least, most]`; left out, `size` is `[1, 1]`, `angle` all round and the rest 0 | `emitters` in `art_order` |
| `[[build.far_layer]]` | `name`, `art`, `size`, `at`, `rate`, `turn`, `drift`, `repeat`, `stand` or `lane` and `distance`, `room`, `note` | `#+ far_layer SCREEN NAME ...`, a picture that slides with the level's camera at a rate of its own ([theme.md](theme.md#far-layers)), on each screen the data layer gives its `room`; left out, every screen. Left out, `at` is `[0, 0]`, `repeat` none and `stand` `"behind"`. A `lane` is one of the build's view. `turn = [HEADING, PITCH]` slides it with the heading and the pitch of a view of the kind `camera`, and only under one | `far_layers` in `art_order` |
| `[[build.sky]]` | `room`, `boxes`, `note` | `#+ sky SCREEN [X Y W H]`, where the game's own picture of a level is sky, clear for the far layers behind it ([theme.md](theme.md#far-layers)): a line for each of `boxes`, `[x, y, w, h]` in game pixels, on each screen of its `room`. Left out, `boxes` is the whole level and `room` every level | `far_layers` in `art_order`, before the layers |
| `[[build.panel]]` | `name`, `art`, `size`, `edges` (left, right, top, bottom), `fill` (`"stretch"` or `"repeat"`), `note`, `[[build.panel.on]]` with `words`, `pad`, `least`, `note`, and `[[build.panel.at]]` with `box` (left, top, width, height), `when` (`"combo >= 2"`), `note` | `#+ panel NAME ...`, a box of any size from one small picture ([theme.md](theme.md#panels)), then a `#+ panel_on` line for each `on` and a `#+ panel_at` line for each `at`. Left out, `fill` is `"stretch"` and `pad` the edges' widths | `panels` in `art_order` |
| `[[build.bar]]` | `counter`, `least`, `most`, `box` (left, top, width, height), `toward` (`"right"`, `"left"`, `"up"` or `"down"`), `full` and `empty` (each a `[[build.panel]]`'s name or a colour `"ffd23c"`), `when` (`"lives >= 1"`), `note` | `#+ bar COUNTER LEAST MOST X Y W H TOWARD FULL [EMPTY]`, a bar that fills from a counter (GitHub issue 461; [theme.md](theme.md#panels)), after the panels' lines. Left out, `empty` is not drawn | `panels` in `art_order` |
| `[build.made]` | `note`, `sheets`, `made_with` | `gp-made-from 1`, the note, `sheets PATH`, `made-with TOOL...` | `head` in `made_from_order` |

`head` in `frame_checks_order` makes `gp-frame-checks 1`. With no `[build.head]`, `head` makes the first line alone. `after` and `then` are lists of tests of the model's counters, each `{ counter = "NAME", cmp = "==", value = 0 }`.

```toml
[build]
art_order = """
head
poses hopper
limit
scenes
emitters
far_layers
panels
"""

[build.head]
scale = 8
draw_scale = 4

[build.limit]
on = false

[[build.scene]]
name = "credits"
file = "scenes/credits.txt"
settings = "Credits"

[[build.scene.when]]
after = [{ counter = "pond", cmp = "==", value = 3 }]
then = [{ counter = "pond", cmp = "==", value = 0 }]

[[build.emitter]]
name = "confetti"
color = "#ffd040"
size = [2, 2]
count = 48
life = [20, 40]
speed = [128, 768]
angle = [200, 340]
pull = 28
fade = 10
seed = 9

[[build.far_layer]]
name = "hills"
art = "art/hills.png"
size = [128, 64]
at = [0, 120]
rate = [512, 1024]
repeat = "along"

[[build.sky]]
boxes = [[0, 0, 512, 208]]

[[build.panel]]
name = "plate"
art = "art/plate.png"
size = [24, 24]
edges = [8, 8, 8, 8]

[[build.panel.on]]
words = "hud:0"
least = 80
```

`gp theme build --take` cuts lines onto chunks and knows none of these records. On a theme that has them it is refused, since its cut does not make the files again.

## The commands

`gp theme build GAME THEME` makes art.txt and look.txt (its id, the package's title, `art art.txt` and a `file` line for each sound the theme has for a role, [below](#its-sounds)) and says what would change; `--write` writes them. The art folders are not made: each file art.txt draws must be in the theme, and the build names one that is not.

`gp theme build GAME THEME --check` makes them and compares: it exits 1 when art.txt or look.txt is not what the records make (naming the first line that differs), a file art.txt draws is missing, a picture is not at its size (below), or made-from.txt or frame-checks.txt is in the theme. A theme with no build plan passes. The games repo's commit hook runs it on each theme a commit touches, as staged, with the gp the package scan uses; a gp without the command skips it and says so.

A picture art.txt draws with no transform is made at its box times the look's `scale`: a `pic` line of `12 94` in a look of scale 6 draws a picture 72 by 564 ([theme.md](theme.md#large-art-rules); GitHub issue 404). The build names each that is not, with its size and the size it is drawn at, and the check fails on it. `gp theme build GAME THEME --resize` says what it would make each, and with `--write` writes the picture again at that size by the nearest pixel, which is what the tools painted of it before; a picture whose maker can make it at the size is better made so. One file drawn in boxes of two sizes is left: it needs a picture for each.

A sequence's picture that a `#+ made_at PERCENT ENTITY [NAME...]` line of art.txt says is made smaller ([theme.md](theme.md#large-art-rules); GitHub issue 448) is held to that percent of its box times the scale, each side to the nearest pixel. `--resize --write` makes one that is larger the mean of the pixels each new pixel covers, a colour counted by its alpha, and writes it in the format it had: a PNG as a PNG, a WebP as a WebP at the theme's `picture_quality`. A lossy WebP made smaller this way is lossy twice, so make the pictures smaller before `--convert webp`.

`gp theme build GAME THEME --pack` writes each pose sequence's pictures as one file, a pack, and names it in art.txt (GitHub issue 448). A sequence is the `#+ play` lines of one `ENTITY NAME`; its pack is `art/packs/ENTITY.NAME.pack`, or the file its `#+ pack ENTITY NAME FILE` line already names. Without `--write` it lists each pack's pictures and size and the lines it would add; with it, it writes the packs and adds the lines at art.txt's end, which `--take --write` then takes onto the records. A pack is the picture files as they are, so nothing is encoded again and the pictures stay in the theme: `gp-pack 1` and a line feed, the count (4 bytes, low byte first), then for each picture its name's length (2 bytes), its name as art.txt has it and its size (4 bytes), then the pictures' bytes in that order. The page reads a sequence's pack with one request where it would ask for each picture ([the theme kit](../theme-kit.md), "A theme of thousands of pictures"). `--check` fails on a `#+ pack` line whose file is not its sequence's pictures as they are now, or whose sequence has no `#+ play` line: write the packs again after any picture changes (`--resize`, `--convert`, a clip cut again).

`gp theme build GAME THEME --take` cuts the theme's art.txt, made-from.txt and frame-checks.txt (the files, or the lines the records hold where a file is gone) onto the records, with a dry run first: without `--write` it says how many lines go in how many places, the actors that hold lines, the rooms and each exception. It is refused, writing nothing, unless the records it cut make every file again byte for byte, and when a figure's lines in art.txt are not the ones its actor makes or are not together. With `--write` it writes the theme's settings, each actor and room that changed, and takes the side files away.

A tool that writes art.txt or a side file in a theme built from its records (a fit, a cut) writes the file as before; the check then fails until `--take --write` takes the change onto the records. An approval the pose editor brings into the games repo is taken in the same commit.

## Its sounds

No record names a sound (GitHub issue 378). The build lists the files that are there: each role's `theme/sound/roles/ROLE.wav`, by name, then the further takes `theme/sound/takes/ROLE.N.wav` ([theme.md](theme.md#a-sound-roles-takes)), each on a `file` line of look.txt. Any other file under `theme/sound/` is one no page plays and is not listed. So a sound added or taken away changes look.txt at the next `--write`, and `--check` names it until then.

## The side facts

Every reader of made-from.txt and frame-checks.txt in gp reads them through `theme_build::side_text`: the file where the theme has it, else the lines its records hold, in the order the plan keeps. A copy of the theme staged on the page (`gp theme look stage`) gets the two files written from the records, so the page's tools read and write them as files, and an approval brought back from the copy is taken onto the records.

The package scan compares a record's held lines as the files' text was compared ([package-scan.md](../package-scan.md)).
