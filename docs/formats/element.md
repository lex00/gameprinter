# Element records (`gp-element 1`)

Version 2 of an element's record is the one [picture record](picture.md) (GitHub issue 206): the same tables as below, with the format line `gp-element 2`. A version 1 record still reads, and `gp theme migrate` rewrites it.

An element is one picture of a theme that is not a pose's, or one group of pictures made together: a wall, a lamp, a row of floor tiles, a flat swatch. Its record says where its pixels came from, the steps that turn them into the theme's files, and each file's sha256, so the picture can be made again later or, where it can't, so the record says that plainly ([the theme kit](../theme-kit.md#elements), GitHub issue 101). A pose's picture has the pose's own record and recipe instead ([An approved pose's recipe](../theme-kit.md#an-approved-poses-recipe)).

The Rust types in `crates/gp-theme-records/src/element.rs` are the definition (version 2 is written as `crates/gp-theme-records/src/picture.rs`). `gp theme element check`, `show`, `adopt`, `keep`, `build` and `new` read and write it (`crates/gp-theme-cli/src/theme_element.rs`), and `generate`, `candidates` and `approve` make a prompt record's picture on a model and take it into the theme (`crates/gp-theme-cli/src/theme_element_item.rs`), and `original` cuts the game's own picture of an output (`crates/gp-theme-cli/src/theme_element_original.rs`; "An output's original", below). `build` and `check` run a record: its steps are functions in `crates/gp-theme-cli/src/theme_ops.rs`, and a script step is run by `crates/gp-theme-cli/src/theme_script.rs`, only when the command is given `--run-scripts`.

## Where it lives

| What | Where |
|---|---|
| A record | `GAME/themes/NAME-src/elements/ID.toml` in the games checkout, one file an element |
| ID | Lower-case letters, digits, `-`, `_` and `.`, starting with a letter or digit; the file's name and the record's `id` are the same |
| Pictures a record names by hash | `GAME/themes/NAME-src/elements/kept/SHA.png`: each result `gp theme element generate` got, by its bytes' sha256. `build` and `check` read a prompt's result there |
| A prompt record's candidates | `GAME/themes/NAME-src/elements/ID.candidates.jsonl`, a line a result ("Candidates", below) |
| A candidate's built outputs | `GAME/themes/NAME-src/elements/built/ID/SHA/FILE`: the record's steps run on result SHA, each output under the name the theme has for it. They are for looking at; `approve` builds again from the kept result, and `candidates --rebuild --write` puts what the steps give now in their place |
| A script a step runs | Under `GAME/themes/NAME-src`, in a folder of its own (`scripts/NAME.py`) |
| A script record's proof | `GAME/themes/NAME-src/elements/proved/ID.jsonl`, a line for each run of its scripts that changed what is proved ("A script record's proof", below) |
| The files it writes | Under the theme's `theme/` folder, named as art.txt names them (`art/NAME.png`) |
| An output nothing draws or reads | `GAME/themes/NAME-src/elements/unshipped/FILE`: an output whose `feeds` is empty and whose file no line of art.txt, no scene file and no record's input (`theme:FILE`, `element:ID#FILE`) names, such as a large picture a script cuts other pictures from. `approve` and `build` write it there and not into the theme folder, which a package ships whole (GitHub issue 241). A command that reads an output reads the theme's file when there is one, else this one. Once art.txt draws it, `build --write` writes it into the theme |

## The file

The first line is `format = "gp-element 1"`. Then the record's own fields, `[source]`, each `[[step]]`, each `[[output]]`, each `[[shown_with]]`, `[fit]`, `[approved]`, `[kept]` and each `[[turned_down]]`, in that order. gp writes the fields of each table in the order of the tables below, so a record read and written again is the same bytes. A field the tables don't list, a missing one, a source kind or a step op that isn't in the closed sets is an error that names it, and the file is not read.

| Field | Meaning |
|---|---|
| `id` | The element's name |
| `scene` | The scene of the theme's prompt layers it belongs to. Left out when empty |
| `note` | A person's words about it. Left out when empty |
| `class` | `item` or `block`: what the picture is to the theme, where the source does not say or says otherwise. `gp theme catalogue` reads it ([the theme kit](../theme-kit.md#catalogue)); no other command does. Left out, a prompt's picture is an item, a drawn or derived one a building block, and an adopted one of no known class. Any other word is an error that names it. The format is still `gp-element 1`: a record without the field reads and writes as before, and a gp from before the field refuses a record that has it, by the field's name |

### `[source]`

`kind` is one of four.

| `kind` | Fields | Meaning |
|---|---|---|
| `prompt` | `model`, `model_version` (the service, its API version and the model, `runway 2024-11-06 seedream5.5`; left out on a record from before gp kept it), `seed` (the seed the call sent, on a model that takes one; left out when none was sent), `ratio`, `quality`, `prompt` (the composed prompt, whole), `call` (the call's key in the run's ledger), `result` (the result's sha256), `[source.own]` (the element's own layer parts by name), `[[source.layers]]` (`layer`, `sha256`: each shared layer the prompt held, by that version's hash in the layers' history), `[[source.reference]]` (`tag`, `sha256`, `from`, and for an outline reference `source_sha256`) | A paid call to an image model. Every one of the six plain fields is written; one nothing recorded is the string `unknown`, never left out. A reference's `from` is `theme:FILE`, `element:ID#FILE`, `pose:CELL@SHA`, `file:PATH`, `orig:FILE` or `unknown`, or `outline:` before one of the first five: the picture sent is then the silhouette gp draws of that file ("An outline reference", below), `sha256` is that silhouette's, and `source_sha256` the file's. `orig:FILE` is the game's own picture of the theme's file FILE ("An output's original", below). A reference that is no outline has no `source_sha256`, and its record is the bytes it was before the field. Before an approval the record says what to ask for (`model`, `ratio`, `[source.own]`, the references by tag and `from`) and `prompt`, `call` and `result` are `unknown`; `gp theme element approve` fills every field from the candidate it takes ("Generating and approving", below) |
| `drawn` | `canvas = [W, H]`, `[[source.draw]]` | Drawn by gp from a closed list of shapes, in order. A flat swatch is one `fill` |
| `derived` | `[[source.input]]` (`name`, `sha256`, `from`) | Made from other pictures by the steps alone. `from` says where an input is read ("Where an input is read", below). `sha256` is the input's hash when the element was built, or `unknown`: it is what lets a check say an input changed since. A record with no input is one whose script step makes its picture from nothing |
| `adopted` | `why` (`hand`, `script` or `lost`), `made_by`, `script_sha256`, `[source.near]` | A file kept as the theme ships it. gp cannot make it again. `made_by` is a script's path in the source folder or words, and `script_sha256` that script's hash when the file is kept; gp never runs an adopted record's script (a script gp runs is a `script` step of a record that is not adopted). An adopted record has no `[[step]]` |

`gp theme element build` and `check` take a source's picture this way:

| `kind` | The picture named `source` |
|---|---|
| `prompt` | `elements/kept/RESULT.png`, whose bytes must have that sha256. No call is ever made: a result that is not kept can't be built (`its approved candidate's picture is gone` for an approved record), nor can a record no candidate was approved for yet |
| `drawn` | A clear canvas with its shapes drawn on it in order ("A drawing's shapes", below) |
| `derived` | Its first input; each input is also a picture by its `name` |
| `adopted` | None: the record is skipped |

#### Where an input is read

| `from` | The file |
|---|---|
| `theme:FILE` | `theme/FILE` as it is now |
| `element:ID#FILE` | `theme/FILE` as it is now: the file element ID writes. When the theme has no such file and the output is kept unshipped, `elements/unshipped/FILE` in the source folder ("Where it lives", above; GitHub issue 263, test `theme_element::tests::an_element_input_kept_unshipped_is_read_from_the_source`). `build` with no ID builds ID first |
| `pose:CELL@SHA` | The source folder's copy of that picture of the pose: `pose-run/poses/CELL/SHA.png`, else `pose-run/kept/SHA.png`, else `elements/kept/SHA.png`. The hash pins one picture: when the pose's record there (`pose-run/poses/CELL.toml`) has another picked picture, `gp theme element check` names the input as changed, and `gp theme element repoint` puts the new hash in the record ("A pose approved again", below) |
| `file:PATH` | `PATH` in the theme's source folder |
| `picture:NAME` | A script step's input only: a picture of this record made before the step (`source`, an input, a step's `as`), given to the script as a PNG |

#### A pose approved again

An input `pose:CELL@SHA` pins one picture. When the owner approves another picture for the pose, the record still names the earlier one, whose kept file reads as it did, so the record builds what it built. `gp theme element check` names it (`pose CELL has another picked picture now`), and the approval's card lists the records that wait. Until GitHub issue 128 a person then edited the hash in each record by hand. `gp theme element repoint` does that edit:

```
gp theme element repoint GAME THEME [ID...] [--write]
```

For each record named, or every record when none is, it reads each input that is a `pose:CELL@SHA`, a derived source's and a script step's, and the pose's record in the source folder (`pose-run/poses/CELL.toml`). An input whose hash is the pose's `picked` is counted and left. One that names another hash is listed with both:

```
close-up: step 1's input picked.png names an earlier picture of pose A05
    the record names  a28499eb...
    the pose's pick is 99fb78e6...
1 input of 1 record name an earlier pick; 4 at their pose's pick; nothing was written: give --write
```

(The hashes are printed whole.) Without `--write` it writes nothing. With it, it puts the pick's hash in place of the old one in that input's `from` in `elements/ID.toml` and changes no other byte of the file: comments, the order of the fields and the spacing stay as they were. The input's own `sha256` stays too. It is the hash of the bytes the record was last built from, and `build --write` sets it. The same words elsewhere in the file are left: a comment, the `note`, and a prompt source's `[[source.reference]]`, which says what a call sent.

It builds no picture and runs no script. After a write it prints the two commands to run next, with `--run-scripts` when one of the records has a script step, and with `--src` and `--theme-dir` when it was given them:

```
close-up: record written, .../elements/close-up.toml
1 input of 1 record name an earlier pick; 4 at their pose's pick; written
No picture was built: the theme's files and the records' other hashes are as they were. Next:
  gp theme element build GAME THEME --run-scripts --write close-up poster
  gp theme element check GAME THEME --run-scripts
The build names poster too: it takes a picture from a record changed here.
```

The build names the records changed and every record that takes a picture from one of them by `element:ID#FILE`, through however many records. A record that reads a changed record's file as `theme:FILE` is not followed; the check names it when its input's bytes change. Between the write and the build the check says of a changed record that its input changed since the build (`recorded` the old hash, `now` the new), and a script record's proof is stale because the record's file changed.

Refused, each named on a line that starts `refused:`, with exit 1 and nothing written for any record, with or without `--write`:

| What | The words |
|---|---|
| The source folder has no record of the pose | `pose CELL has no record in .../pose-run/poses, so it has no approved pick` |
| The pose's record has no picked picture | `pose CELL has no approved pick: it has picked no picture` |
| The pose is not approved now (it was opened again) | `pose CELL has no approved pick: it is not approved now, and its last pick was SHA` |
| The source folder keeps no file of the pick, so a build could not read it | `pose CELL's pick is not a picture a build can read: ...` |
| A record's file can't be read, when no ID is given | `can't be read: ...` |
| The input's words are not in the file as plain text (written with an escape) | `its text does not name every such input as plain words that can be changed in place: edit the record by hand` |

The first three hold for an input at whatever hash, so a record of a pose that is open again is refused until the pose is approved. Name the other records by ID to change them meanwhile. An ID with no record is an error, as it is for `build`.

From a tool (gp_run) or an agent's shell the call without `--write` is a read and runs at once. With `--write` it needs the person's yes, since it changes a line of a file that is in the games checkout ([mcp.md](../mcp.md), "Every command"). The card shows the call's plan: the JSON's `replaces`, one entry for each input with the record's file and, in `says`, the old hash and the new. The list is empty when something is refused, since nothing would be written. The JSON also has `records` (each with its `inputs`: `input`, `cell`, `names`, `pick`), `at_pick`, `refused`, `written`, and after a write `build` (the ids the build command names) and `next` (the two commands).

How the text is changed (`theme_element_repoint::repoint_text`): each place in the file that has the words `pose:CELL@OLD`, not followed by a letter or digit, is tried with the new hash, and the change is kept only when the file then reads as the same record but for one such input's `from`. At the end the file must read as the record with every such input changed, or the record is refused.

There is no `from` that follows a pose's pick without a hash. `pose:CELL` alone is refused as before.

Tests, in `theme_element_repoint::tests`: `a_record_at_an_earlier_pick_is_listed_and_nothing_is_written_without_write`, `write_changes_only_the_hash_and_prints_the_commands_to_run_next`, `two_inputs_of_one_record_are_both_changed_and_the_build_names_its_takers`, `a_pose_with_no_approved_pick_is_refused_and_nothing_is_written` and `the_text_changes_only_where_an_input_names_the_picture`.

#### A drawing's shapes

A shape of a `drawn` source has `shape` and its own fields. Coordinates are whole pixels with `[0, 0]` the canvas's top left pixel, a box is `[x, y, w, h]` and a colour is `RRGGBB` or `RRGGBBAA`. The canvas starts clear and the shapes are drawn in order, a later one over an earlier (`theme_ops::draw`). This is what a theme's simple building blocks are drawn with: a swatch, a stripe, a frame, a dot.

| `shape` | Fields | The pixels it draws |
|---|---|---|
| `fill` | `color` | Every pixel of the canvas, set to the colour with its alpha: it replaces what is there. A flat swatch is one `fill` |
| `rect` | `at`, `color`, `outline`, `outline_width` | The pixels of the box |
| `ellipse` | `at`, `color`, `outline`, `outline_width` | The pixels of the box whose centre is inside or on the ellipse the box holds, tested at each pixel's midpoint in whole numbers: for the pixel `i` across and `j` down in a box `w` by `h`, `(2i + 1 - w)^2 h^2 + (2j + 1 - h)^2 w^2 <= w^2 h^2`. A box of an even size and of an odd one are both exact |
| `line` | `from = [x, y]`, `to = [x, y]`, `width`, `color` | Bresenham's line algorithm from `from` to `to`, both ends drawn: level, upright or sloped, one pixel a column on a shallow line and one a row on a steep one. `width` is 1 to 8: a square that many pixels a side at each pixel of the line, the pixel in its middle, and for an even width with its odd pixel to the right and below |
| `polygon` | `points = [[x, y], ...]` (three or more), `color`, `outline`, `outline_width` | The points are pixels, joined in order and the last to the first. A pixel is drawn when its centre is on one of those edges, or inside them by the even-odd scanline rule: on the pixel's row, an odd number of edges cross to its right, an edge counted on the rows from its upper end to the row above its lower one. So a part the edges go round twice is not drawn. A square of points `[0, 0]`, `[4, 0]`, `[4, 4]`, `[0, 4]` is five pixels a side |
| `point` | `at = [x, y]`, `color` | One pixel |
| `rounded_rect` | `at`, `radius`, `color` | The pixels of the box but those of a corner outside its radius: in a corner's square of `radius` pixels a side, a pixel is drawn when its centre is inside or on the circle of that radius about the square's inner corner, in whole numbers with every length doubled. A radius over half the box's smaller side is taken as that half (`theme_paint::in_rounded_rect`) |
| `arc` | `at`, `start`, `end` (degrees), `width`, `color` | The ring of the ellipse the box holds, `width` pixels deep (a pixel whose centre is in that ellipse and not in the one of the box drawn in by the width on every side), where the direction from the middle is in the sweep from `start` clockwise to `end`, 0 being three o'clock and 90 six o'clock; a sweep of 360 or more is the whole ring. The sweep is tested by cross products with gp's own sine, so the pixels are the same on every machine (`theme_paint::on_arc`) |

Every test of a pixel is in whole numbers, and there is no anti-aliasing: a pixel is the shape's or it is not. So one record gives the same bytes on every machine.

`outline` is a colour and `outline_width` its depth in pixels, 1 to 8 (left out, 1); both are left out for a shape with no outline. For a `rect` and an `ellipse` the outline is inside the box: the pixels of the shape that are not in the same shape of the box drawn in by the width on every side take the outline's colour, and the rest take `color`. For a `polygon` it is Bresenham's line along each edge at that width, as a `line` draws it, and the shape's other pixels take `color`. Each pixel takes one of the two colours, never one over the other.

A shape's colour is laid over what is under it, each of the shape's pixels once however its parts overlap, by the alpha rule a `compose` step's layers are laid by (`theme_ops::over`): with alpha 255 it replaces the pixel, with less the two are mixed by their alphas in whole numbers, each channel rounded to the nearest with halves up, and with alpha 0 nothing is drawn, so a `color` of `00000000` with an outline is the outline alone. `fill` is the one shape that does not lay over: it sets the canvas.

What of a shape falls outside the canvas is left off, and a shape wholly outside draws nothing. A box with no width or height, a `width` or an `outline_width` outside 1 to 8, an `outline_width` with no `outline`, a polygon of under three points, a colour that is none and a number past 16384 either side of 0 are problems `gp theme element check` names by the shape's place (`source.draw 2: its box has no width or height`), and such a record is not built. A field a shape does not have, and a shape that is no word of the table, are refused when the file is read, by name.

Two bars one pixel wide, each half clear, one across the other on a canvas of 4 by 3:

```toml
[source]
kind = "drawn"
canvas = [4, 3]

[[source.draw]]
shape = "rect"
at = [1, 0, 1, 3]
color = "ff000080"

[[source.draw]]
shape = "rect"
at = [0, 1, 4, 1]
color = "0000ff80"
```

The pixel where they cross is `(85, 0, 170, 192)`: half blue over half red.

`gp theme element new --kind drawn` writes a canvas with one `fill`.

`[source.near]` is what an import found nearest to an adopted picture: `sample` (a picture, as an input's `from` names one), `sha256`, `pixels` and `of` (how many pixels differ, of how many), and `[[source.near.step]]`, the steps found. No command writes it yet.

### `[[step]]`

A closed set, which `gp theme element build` and `check` run in order (`theme_ops::run`). `on` names the picture a step takes: `source`, an input's name, an earlier step's `as` or a script step's output. Left out, it is the step before's result (a script step's first output), the source's for the first step (a derived source's first input). `as` names its result for a later step or an output. `source` and `shipped` can't be given as names.

Each step but `script` is a pure function in gp: whole-number arithmetic, or f64 with only `+ - * /`, `floor`, `round` and `sqrt` in a fixed order, so one record gives the same pixels on every machine. No filter claims to give another library's bytes.

| `op` | Fields | Meaning |
|---|---|---|
| `key` | `color` (`auto` or `RRGGBB`), `near`, `rim`, `inside`, `inside_within` | Clear the backdrop and make every other pixel solid. `auto` finds it as `gp theme fit` does: the picture's own alpha, else the key colours, else a flood from the edge over the edge's commonest colour, so the same colour inside the object stays. A colour clears every pixel within `near` of it (the distance in RGB; left out, 48), inside the object too, and leaves clear a pixel an earlier step cleared, so a second `key` by a colour takes one more colour out (a shadow a model drew on the backdrop). `rim = true` also clears the object's pixels beside the backdrop that are a mix of the two, three pixels deep. `inside = true`, with `auto`, also clears the backdrop the object encloses: see below |
| `cut` | `box = [x, y, w, h]`, `object = N` or `objects = "all"` | Crop to a box, which must be inside the picture, to the N-th object in reading order, from 1, or to every object together: "A `cut` of every object", below. Objects are the solid pixels' 8-connected parts, a part under a fiftieth of the largest dropped; a row is the objects whose rows overlap, read left to right. One of the three |
| `scale` | `size = [W, H]`, `filter` | Resize: the filters below |
| `flip` | `across` (`x` left to right, `y` top to bottom) | Mirror |
| `lean` | `thousandths` | Each row that many thousandths of a pixel right of the row below it, the bottom row kept, on a canvas as wide as it needs; negative leans left |
| `fit_box` | `size = [W, H]`, `by` (`height`, `box` or `stretch`), `stand` (`bottom` or `centre`) | The picture's solid pixels (alpha 128 or more), cropped to their box, scaled and put on a clear canvas of `size`, centred left to right: "A `fit_box` step's `by`", below. `stand = "bottom"` puts it on the bottom row, `centre` half way. This is the fit `gp theme generate` pastes a figure into its pose's box with, the same code (`theme_ops::fit_figure`), by height and standing on the bottom there. It takes no number from the picture it is given, so results of any size with the object anywhere come out in one box |
| `pad` | `size = [W, H]`, `at = [x, y]` | Put the picture on a clear canvas, its top left at `at`; what falls outside is left off |
| `recolor` | `colors = [[FROM, TO], ...]`, `saturation`, `lightness`, `tint`, `tint_amount` | A theme's [palette rule](theme.md#palette-rules) on one picture, in its order. A pixel a pair names takes TO and skips the rest: FROM as `RRGGBB` matches whatever the pixel's alpha, as `RRGGBBAA` that alpha only, and TO as `RRGGBB` keeps the pixel's alpha. Every other pixel has its saturation and lightness multiplied in HSL (in thousandths: 1000 as it is, 0 to 4000) and `tint` (`RRGGBB`) mixed in `tint_amount` thousandths of the way (left out, 500). A wholly clear pixel is left. One of the fields at least |
| `compose` | `size = [W, H]`, `[[step.layer]]` (`picture`, `at = [x, y]`, `hole`) | Pictures laid on a clear canvas in order, each drawn over what is under it by its alpha; one with `hole = true` clears what is under its solid pixels (alpha 128 or more) and draws nothing. It has no `on` |
| `tile` | `size = [W, H]`, `mirror` | The picture laid side by side and row by row from the top left to a size, the last copies cut off. With `mirror = true` every other column of copies is mirrored left to right and every other row top to bottom, so each copy meets its neighbour on the same edge |
| `mask` | `by` (a picture by name), `at = [x, y]` (left out, `[0, 0]`), `clear` | The picture kept where `by`, its top left at `at` on the picture, is solid (alpha 128 or more), and cleared elsewhere. With `clear = true` it is cleared there and kept elsewhere: a hole where another picture draws, a pose's figure say. What a theme's scripts did with a mask picture (GitHub issue 178) |
| `gradient` | `from`, `to` (`RRGGBB` or `RRGGBBAA`), `across` (`x` or `y`), `box = [x, y, w, h]` (left out, the whole picture) | A colour that runs from `from` to `to` across the box, left to right or top to bottom, laid over the picture by the alpha rule of `compose`. The k-th of n columns or rows takes `from + (to - from) * k / (n - 1)` in each channel, rounded with halves up |
| `noise` | `seed`, `amount` (1 to 255), `mono` | Each pixel that is not wholly clear has its red, green and blue moved by a number from `-amount` to `amount`, kept from 0 to 255. The number is SplitMix64 of the seed, the pixel's place and the channel (the red's for all three with `mono = true`), folded onto the range: the same grain for the same seed on every machine. It is not Python's `random`, and gives none of its numbers |
| `palette` | `colors = [RRGGBB, ...]` | Each pixel that is not wholly clear in the nearest of the colours by the squared distance in RGB, the first of two as near, its alpha kept |
| `script` | `run`, `script_sha256`, `timeout_s`, `[step.env]`, `[[step.inputs]]`, `[[step.outputs]]` | A kept script, run by gp: "A script step", below |

A `fit_box` step's `by`, for an object W by H in a box `size = [BW, BH]`:

| `by` | The object's new size | Its proportions | The box |
|---|---|---|---|
| `height` | W x BH/H by BH, each rounded: one number both ways, the box's height over the object's | Kept | As tall as the box. A narrower object leaves the sides clear; a wider one is trimmed evenly at the sides |
| `box` | W x k by H x k, each rounded, k the smaller of BH/H and BW/W: one number both ways | Kept | Inside it both ways and touching it one way. An object of other proportions than the box's leaves it clear above (standing on the bottom) or at the sides |
| `stretch` | BW by BH: the width by BW/W and the height by BH/H, each its own number | The box's, not the object's | Filled exactly, whatever `stand` says |

There is no form by width alone. All three scale with one filter, `gp theme fit`'s area averaging (`theme_fit::area_scale`): each new pixel is the mean of the source pixels it covers, colour weighted by alpha, in whole numbers, and where the object grows each new pixel covers one source pixel and is that pixel. A new pixel is then solid where that mean's alpha is 128 or more and clear elsewhere. It is not one of the `scale` step's filters below. A record that says `height` or `box` gives the bytes it gave before `stretch` was a word, and a gp from before it refuses a record that says `stretch`, naming the word. `stretch` is for a picture whose object was once scaled to its box's width and height apart, so that a model's result, drawn in the model's own proportions, lands short by box: `gp theme element candidates` says when and by how much ("Candidates", below).

A `scale` step's filters, each to exactly `size` but the last:

| `filter` | What |
|---|---|
| `nearest` | The source pixel under each output pixel's centre |
| `box` | The mean of the source pixels each output pixel covers, each by the area of it covered. Exact, in whole numbers |
| `bilinear` | The triangle kernel, across then down, stretched by the scale when shrinking |
| `lanczos3` | The Lanczos kernel of three lobes, the same way. Its sine is a polynomial in gp, not the platform's, so the weights are the same bits everywhere |
| `area_hard` | What `gp theme look cut` shrinks with: one scale both ways to fit `size`, the picture standing on the bottom and centred, so its proportions are kept. A pixel is solid when half its area is the object and takes the mean of the object's pixels only; lone pixels are dropped |

`box`, `bilinear` and `lanczos3` weigh a pixel's colour by its alpha, so a clear pixel's colour never bleeds into a solid one. The weights of `bilinear` and `lanczos3` are rounded to 14 bits, and all the sums after are whole numbers.

A `key` step's flood from the edge stops at the object, so backdrop the object encloses (the gaps between a wheel's spokes, a handle's loop) is not reached and stays solid, in the backdrop's colour. `inside = true` clears it (GitHub issue 119). The order is: the flood; then every solid pixel within `inside_within` of the backdrop's colour is cleared wherever it is; then, with `rim`, the rim's pass over the whole picture as before, so the mixed pixels on a hole's edge go by the rule the outer edge's go by and as deep. Without `rim` a hole's soft edge stays, as the outer one does.

| Field | Meaning |
|---|---|
| `inside` | `true` or left out. Left out, the step gives the pixels it gave before the field was. Only with `color = "auto"`: a colour clears inside the object already, by `near`, and a record that has both is a problem `check` names |
| `inside_within` | The distance in RGB, from 1 to 64; left out, 48, the number `near` has when left out. Only with `inside = true` |

The backdrop's colour is the commonest colour of the picture's edge, each channel taken to 16 levels and then to the middle of its level (`theme_ops::backdrop_of`), so it is up to 8 a channel from the colour painted: for a pure magenta backdrop it is `f808f8`. A model's backdrop drifts inside a hole. A patch of (245, 25, 235) is 22 from that colour and one of (240, 40, 220) is 44, so 48 clears both; a distance of 32 clears the first only and leaves the second to the rim's three passes. A smaller `inside_within` keeps more of an object whose own colour is near the backdrop's: a pink 50 from it is kept at 48. A picture with alpha of its own has no backdrop colour, and `inside` clears nothing in it. On a backdrop that is the sheet's own key, each channel within 24 of `ff00ff`, `auto` cleared such holes before this field, by its rule for the key itself wherever it is.

A gp from before `inside` refuses a record that has it, naming the field (`unknown field`), since a step's table takes no field it does not know. The format is still `gp-element 1`.

A `key` with `rim` and then a `cut` by `object` give what `gp theme look cut --each` cuts, and `scale` with `area_hard` its shrink: those functions are the same code (`theme_ops::cut`, `strip_rim`, `shrink`). What `gp theme look cut` does without `--each`, all the objects cropped together, is a `cut` with `objects = "all"`, by the same lines of that code.

### A `cut` of every object

`objects = "all"` gives the picture cropped to the box that holds all its objects, each object's pixels at their own place and every other pixel clear (GitHub issue 101). The specks, the parts `object = N` does not count, are cleared, and one outside the objects' box does not widen it. `"all"` is the only word; another is refused by name, as is `objects` beside `box` or `object`. A picture with no solid pixel fails the step: `step 2 (cut): every object is asked for and the picture has none: it has no solid pixel`.

It is for a picture of many things that ship as one: a burst of shards, a spray of drops. Such a record could before only cut each object by its number and lay the cuts back with a `compose`, each at its box's corner less the corner of the box that holds them all, on a canvas of that box's size. Those numbers and places are read from one picture, so the next result of the same prompt, with another count of objects, failed at the first number it lacks (`step 20 (cut): object 19 is asked for and the picture has 18`). The one step gives the bytes those steps gave, since no two objects share a pixel and a cut's clear pixels change nothing under them, and it takes no number from the picture:

```toml
[[step]]
op = "key"
as = "keyed"
color = "ff00ff"
rim = true

[[step]]
op = "cut"
on = "keyed"
as = "burst"
objects = "all"

[[step]]
op = "scale"
on = "burst"
size = [152, 152]
filter = "area_hard"
```

A picture with one object gives what `object = 1` gives. Tests: `theme_ops::tests::all_objects_cut_together_are_the_cuts_by_number_composed_at_their_places`, `all_objects_cut_together_have_the_specks_cleared`, `all_objects_of_a_picture_with_one_are_object_one`, `all_objects_of_a_picture_with_none_and_objects_beside_another_field_are_refused`, and the record's words in `element::tests::a_cut_step_of_all_objects_round_trips_and_is_refused_beside_object_or_box`.

### A script step

The owner on 2026-12-02: if items are to be reproducible, gp runs the script that made them. A record's step may be a script kept in the theme's source folder. gp runs it only when `gp theme element check` or `build` is given `--run-scripts` ("When a script runs", below).

| Field | Meaning |
|---|---|
| `run` | The words that start it, such as `["python3", "scripts/tap.py"]`. The first word is looked up on PATH. The script is the first word that is a file under the source folder, by its path from there, with no `..`; it is kept in a folder of its own, not in the source folder itself |
| `script_sha256` | The script's hash when the element was built, or `unknown`. `build --write` sets it |
| `timeout_s` | The seconds it may run. Left out, 120 |
| `[step.env]` | Names and values added to its environment: capitals, digits and `_`, and not `GP_ELEMENT_` names |
| `[[step.inputs]]` | `name`, `from`, `sha256`: a picture it is given as the file `name` (a plain file name) in its input folder. `from` is any form of "Where an input is read". `sha256` is the file's hash at the build, or `unknown` |
| `[[step.outputs]]` | `name`, `file`: a PNG it must write, `file` from its working folder, which becomes the picture `name` for later steps and outputs. One at least |

gp runs it in a fresh folder that holds three things and nothing else:

| Folder | What |
|---|---|
| `in/` | A copy of each declared input. `GP_ELEMENT_IN` names it |
| `out/` | Empty: the script's working folder, where it writes its outputs. `GP_ELEMENT_OUT` names it |
| `script/` | A copy of the folder the script is kept in, read-only (at most 2000 files and 64 MB; links are left out). The script runs from this copy |

Its environment is PATH as gp has it, HOME set to that folder, the step's `env`, and the two names above. It has no stdin. It fails, with the last lines of its stderr, when it exits with a code, runs past its time limit (it is stopped) or leaves a declared output unwritten or not a PNG. Its outputs are read as pixels: what gp writes to the theme is its own PNG of them.

This is isolation by folder and environment, so a script can't read by accident what its record does not declare. It is not a security sandbox: the script runs as you, can read and write anything you can by an absolute path, and can use the network. Read a script before you give `--run-scripts`, as you would before running it yourself.

A script's pixels depend on the interpreter and the libraries installed, which no record holds. A script-made picture is a recipe only while the script still gives its pixels: `gp theme element check --run-scripts` runs it again and says `differs` when it does not, so that check is what tells you they have drifted. A picture made by the closed steps has no such dependence, and moving a script's work to them is the way to be free of it. A process a script starts and leaves running is not stopped with it at the time limit.

#### When a script runs

Only with `--run-scripts`, on `gp theme element check` and on `gp theme element build`. Without the flag neither command starts any process, whatever a record says:

| Command | Without `--run-scripts`, for a record that has a script step |
|---|---|
| `check` | The record is not run. Its pictures are classed by the record's hashes (`recorded`, or `changed`), each with the words `its script was not run (--run-scripts runs it)`, and the scripts are listed under `scripts not run` by path and sha256. A script whose bytes are not its `script_sha256`, and a declared input whose bytes are not its `sha256`, are still listed under `changed since the record was built`: reading and hashing a file runs nothing. A record with a proof has it said on its picture's line, as holding or as stale with why ("A script record's proof", below) |
| `build` | The record is skipped, `ID: skipped (it has a script step, and a script is run only with --run-scripts)`, with its scripts and what changed since its build under it. `--write` writes neither its pictures nor its record |

Records with closed steps alone are run either way. In `--json` both commands give `scripts_run`, and `scripts`: each script the flag would run, with `element`, `step`, `script` (its path from the source folder), `sha256` and `says`. With the flag given the list is empty.

From a tool (gp_run) or an agent's shell, a call with `--run-scripts` needs the person's yes ([mcp.md](../mcp.md), "Every command"). The card lists each script by path and sha256, taken from the same call without the flag, and the yes holds only while that list is the same: a script edited after the yes needs a new one.

#### A script record's proof

`gp theme catalogue` and `gp progress GAME/THEME` run no script, so on their own they could never say that a script record still makes its pictures. A run of `gp theme element check --run-scripts` leaves them the proof. For each record whose scripts it ran and whose every output equals its file, pixel for pixel and at the same size, check adds one line to `elements/proved/ID.jsonl` in the theme's source folder. It is the one thing check writes, and only with the flag.

| Field | What |
|---|---|
| `format` | `gp-element-proof 1` |
| `element` | The record's id |
| `equal` | Whether every output the run made is its file |
| `record_sha256` | The sha256 of `elements/ID.toml` at the run |
| `scripts` | Each script step's file, as `what` (`the script PATH (step N)`) and `sha256` |
| `inputs` | Each input that is a file, a derived source's and each script step's, as `what` (`input NAME (FROM)`, `step N's input NAME (FROM)`) and `sha256`. A `picture:` input is the record's own and has no file |
| `outputs` | Each output's file in the theme, as `what` (the file as art.txt names it) and `sha256` |
| `gp` | gp's version at the run |
| `at_ms` | When, in ms since the epoch |

The file's last line is the proof. It holds while `equal` is true and every hash in it is that file's hash now. While it holds, the catalogue gives the record's pictures the state `complete` and the ladder counts them in Items, Building blocks and Rebuilds, with no script run. `gp theme element check` without the flag still classes them `recorded`, since it ran nothing, and says `a run proved it equal on DATE with gp VERSION, and the proof holds`.

A proof that does not hold is stale, and each reason is named: `the record elements/ID.toml changed since it was proved: proved SHA, now SHA`, and the same for a script, an input and `the output FILE`; a file the record names now and the proof does not, or the other way round. The picture then stays `recorded` (or `changed`, when its file is no longer the record's), with `its proof is stale: ...` in check's line and the catalogue's row, and the ladder's step is `gp theme element check GAME THEME --only ID --run-scripts`. Put the file back and the proof holds again; nothing has to be run.

Lines are only added. An equal run adds one unless the proof there already holds, so checking twice writes once. A run that gives other pixels, or whose script fails, while a proof holds adds a line with `equal` false, which ends that proof (`the last run of its scripts, on DATE with gp VERSION, gave other pixels than its files`); when no proof holds it writes nothing. A changed gp version alone does not make a proof stale: the version is there to be read.

`gp theme element build --run-scripts` writes no proof. A record with no script step has none and needs none: every reader runs it.

### `[[output]]`

| Field | Meaning |
|---|---|
| `file` | The file, from the theme's `theme/` folder |
| `from` | The picture it is: `source`, an input's name, a step's `as`, or `shipped` for an adopted record (the file as shipped is the only pixels there are) |
| `size` | `[W, H]` |
| `sha256` | The file's hash when the record was written |
| `feeds` | The art.txt lines it feeds, each by the line's words before the file's name (`pic frame-0-0.png`, `stage_piece wall`) |

### `[[shown_with]]`

Optional and repeatable: a picture an output is shown with when a person judges it (GitHub issue 139). A barrel is judged with its handle on it, and a room piece with the sprite that sits on it. The table changes nothing a build or an approval writes.

| Field | Meaning |
|---|---|
| `output` | The output it is shown with, by its `file`. Left out, the record's first output |
| `picture` | A PNG of the theme's `theme/` folder (`pieces/room/handle.png`). Another element's output is such a file |
| `at` | `[DX, DY]`: the picture's top left against the output's top left, in the theme's pixels. Either may be negative |
| `over` | Left out, the picture is drawn over the output. `over = false` draws it under |
| `flip` | `flip = true` draws the picture mirrored left to right, as the board draws a sprite on a mirrored wall (a tap at a bar's left end). Left out, it is drawn as it is |

```toml
[[shown_with]]
picture = "pieces/room/handle.png"
at = [-42, 15]

[[shown_with]]
picture = "pieces/room/plate.png"
at = [4, 0]
over = false
```

The offsets are the record's own, so a person can correct them: they are measured from a frame of the game, and no rule of art.txt is read for them. `gp theme element new --shown-with PICTURE@DX,DY` writes one table for the first output, and the rest is written by hand. The format is still `gp-element 1`: a record without the table reads and writes as before, byte for byte, and a gp from before the table refuses a record that has one, by the table's name.

`gp theme element candidates GAME THEME ID --in-place FILE [--candidate SHA] [--output FILE]` draws the view and writes it to FILE (`crates/gp-theme-cli/src/theme_element_place.rs`, `in_place`). On a flat grey backdrop it draws the theme's file with its pictures, and beside it the candidate, built by the record's steps as they are, with the same pictures. Both are drawn once at the game's size and once four times larger. A room piece is drawn at the size its `stage_piece` line gives. A picture that is not in the theme is named and the rest is drawn. The pose editor's page shows the same picture ([the mechanic page](../mechanic-page.md#room-pieces-and-other-pictures)). No script is run, and neither the room nor a frame of the game is drawn.

### `[fit]`

A prompt record only, and both fields optional: how near a new result's built output must be to the picture the theme has before a candidate is marked.

| Field | Meaning |
|---|---|
| `min_iou` | In thousandths, 0 to 1000: the least share the two silhouettes may have in common |
| `max_box_shift` | In pixels: the most the solid pixels' box may move or change, taking the largest of its left edge, top edge, width and height |

A candidate under them is marked and kept, never dropped: the mark is for the person who picks.

### `[approved]`

`at_ms`, `gp` (gp's version that wrote the approval; left out of one written before it was kept, GitHub issue 178) and `[[approved.output]]` (`file`, `sha256`): each output's hash as approved. `gp theme element approve --write` writes it.

### `[[turned_down]]`

The owner's answer "keep what is approved" on an approved prompt record with candidates made after its approval that nobody judged: `by` (owner), `given` (`chat` or `page`), `at` (`YYYY-MM-DD`), `at_ms`, `words` (left out when empty), `kept` (the sha256 of the approved result) and `pictures` (the sha256 of each candidate turned down). `gp theme pending say --keep-approved ID` and the pending page's KEEP add one at the end of the file, no other byte changed; one is added for each such answer. It approves nothing: the pending list no longer shows those candidates as waiting, and a candidate made after it waits as before ([the theme kit](../theme-kit.md#keeping-what-is-approved)).

## A record with closed steps

A row of floor from one plank: tiled, a darker copy of it below, both laid on one canvas.

```toml
format = "gp-element 1"
id = "floor"

[source]
kind = "derived"

[[source.input]]
name = "plank"
sha256 = "a9321d677a5188632eecda91d78a763b1c9f0c35441ba7e2c468a759a727f893"
from = "element:plank#art/plank.png"

[[step]]
op = "tile"
on = "plank"
as = "run"
size = [8, 2]
mirror = true

[[step]]
op = "recolor"
as = "dusk"
lightness = 700
tint = "3a2a5a"
tint_amount = 250

[[step]]
op = "compose"
as = "floor"
size = [8, 4]

[[step.layer]]
picture = "run"
at = [0, 0]

[[step.layer]]
picture = "dusk"
at = [0, 2]

[[output]]
file = "art/floor.png"
from = "floor"
size = [8, 4]
sha256 = "5e1e77ddfa03c48c5e793612feac0bbc9430588aa54a7cd3de6d1b29b3e4b757"
feeds = ["pic frame-3-0.png"]
```

## A record with a script step

The script is given the plank, writes `made.png`, and a closed step mirrors what it wrote. `gp theme element build --write` set the three hashes.

```toml
format = "gp-element 1"
id = "stamp"

[source]
kind = "derived"

[[step]]
op = "script"
run = ["python3", "scripts/stamp.py"]
script_sha256 = "6ab1f21b7b9278cab926f7caaeeaf156ae5a28dbb53213784176f4059ec5e1fc"
timeout_s = 30

[step.env]
SHINE = "2"

[[step.inputs]]
name = "plank.png"
from = "theme:art/plank.png"
sha256 = "a9321d677a5188632eecda91d78a763b1c9f0c35441ba7e2c468a759a727f893"

[[step.outputs]]
name = "copied"
file = "made.png"

[[step]]
op = "flip"
as = "stamped"
across = "x"

[[output]]
file = "art/stamp.png"
from = "stamped"
size = [4, 2]
sha256 = "10752b1492c543dad95bc7222c29b97152b9c3e001934f4875537ae8bfadd2d3"
feeds = ["pic frame-4-0.png"]
```

A gp from before the script step refuses this file by the op's name, as it does any op outside its set; the format is still `gp-element 1`.

## An adopted record

What `gp theme element adopt GAME THEME art/cup.png --write` writes:

```toml
format = "gp-element 1"
id = "cup"

[source]
kind = "adopted"
why = "lost"

[[output]]
file = "art/cup.png"
from = "shipped"
size = [8, 9]
sha256 = "588aa54a7cd3de6d1b29b3e4b757d1e8711c3cef79b2693146a10b9921370c85"
feeds = ["pic frame-5-0.png"]
```

With `--class item` or `--class block` and `--note TEXT` the record has `class` and `note` after its `id`. `gp theme element adopt GAME THEME --plan FILE` writes one such record for each group of a JSON file, every group checked before any record is written ([the theme kit](../theme-kit.md#elements) has the file's shape).

### Kept as shipped

The owner on 2026-12-02: a picture may be kept as it ships and counted, not remade. An adopted record says gp cannot make its picture again. A `[kept]` table, the last in the file, says someone decided it stays so:

```toml
[kept]
by = "owner"
at = "2026-12-02"
why = "The cup reads well at this size."
```

| Field | Meaning |
|---|---|
| `by` | Who decided, a word |
| `at` | The day of the decision, `YYYY-MM-DD` |
| `why` | Why, in words |

All three are written; a file with one missing, or with another key in the table, is refused when it is read. The table is for an adopted record alone: on a prompt, drawn or derived record it is a problem, since gp makes those again. `gp theme element keep GAME THEME ID... --why TEXT --write` adds the table to records that are there and changes no other byte of them ([the theme kit](../theme-kit.md#elements)).

The decision is for the files as the record's hashes name them. `gp theme element check` calls such a picture `adopted` and its line says the decision; `gp theme catalogue` gives it the state `kept`, and `gp progress GAME/THEME` counts it done ([progress.md](../progress.md#a-rom-themes-ladder)). A file whose bytes changed since is `adopted, changed` whatever the table says: it is not kept, and it is done nowhere until the file is put back or adopted again.

## Generating and approving

An item, a picture that is no pose's, is made on an image model from a prompt record the way a pose is from its own: candidates first, and one of them approved. The owner on 2026-12-02: scripts don't give the flexibility an AI sprite does, and are fine for textures and building blocks. So an object's record is a prompt and steps that hold for any result.

`gp theme element new GAME THEME ID --kind prompt [--like FILE [--outline]] [--write]` writes the record to start from. With `--like art/barrel.png`, a picture the theme ships, the canvas is that picture's size and the box its solid pixels' box, and the output is that file:

```toml
format = "gp-element 1"
id = "barrel"
scene = "yard"
class = "item"

[source]
kind = "prompt"
model = "seedream5.5"
ratio = "832:1248"
quality = "unknown"
prompt = "unknown"
call = "unknown"
result = "unknown"

[source.own]
element = "A water barrel, whole and alone, on a flat pure magenta background."

[[source.reference]]
tag = "style"
sha256 = "unknown"
from = "theme:art/wall.png"

[[step]]
op = "key"
as = "keyed"
color = "auto"
rim = true
inside = true

[[step]]
op = "cut"
as = "object"
object = 1

[[step]]
op = "fit_box"
as = "boxed"
size = [16, 24]
by = "box"
stand = "bottom"

[[step]]
op = "pad"
as = "placed"
size = [32, 32]
at = [8, 8]

[[output]]
file = "art/barrel.png"
from = "placed"
size = [32, 32]
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
feeds = ["pic frame-0-0.png"]

[fit]
min_iou = 800
max_box_shift = 2
```

(`class = "item"` is the skeleton's own, which `gp theme catalogue` reads; `scene`, the words under `[source.own]`, the reference and `[fit]` here were written by hand after; the skeleton's own words are a stub that asks for the thing alone on a flat pure magenta background, which is what `key` clears.) The skeleton's `key` step has `inside = true`, which a step does not have unless it is written: a record from before the field builds the bytes it built. The four steps take no number from a sample: the backdrop is found and cleared, with what of it the object encloses, the first object cut, scaled into the box and put at the box's place on the canvas. Two results of 200 by 200 and 300 by 260 pixels, the object at other places in each, give the same 32 by 32 picture with the object in the same 16 by 24 box.

With `--like` the command says the box it took, after the record:

```
art/barrel.png's solid box is 16x24 at 8,8 of its 32x32 canvas, and the fit_box step lands the object in it with `by = "box"`, which keeps the object's proportions: an object of other proportions is short of the box one way, and `gp theme element candidates` then says what `by = "stretch"` would stretch it by to fill the box
```

It writes `by = "box"` whatever the picture: the proportions a model will draw are not known when the record is written, so a stretch is a person's edit of the record once a candidate shows how large it would be.

With `--like FILE --outline` the skeleton has one reference more, and is otherwise the same record:

```toml
[[source.reference]]
tag = "outline"
sha256 = "unknown"
from = "outline:theme:art/barrel.png"
```

`--outline` with no `--like` is refused.

### An outline reference

The owner on 2026-12-02: every picture of a theme that cannot be made again has a silhouette, which can be used to make it an AI sprite. An item asked for in words alone comes back in the model's own proportions, and landing it takes rounds of rewording and a stretch. A pose is made with its silhouette sent as `@outline`, so the model fills that shape. An item does the same from the theme's own picture with a reference whose `from` begins `outline:`.

| `from` | The silhouette is of |
|---|---|
| `outline:theme:FILE` | `theme/FILE` as it is when the call is made |
| `outline:element:ID#FILE`, `outline:pose:CELL@SHA`, `outline:file:PATH` | The file that form names ("Where an input is read", above), as it is then |

gp draws the picture sent (`theme_element_item::item_outline`): the file's solid pixels (alpha 128 or more, whatever their colour) in flat black on white, the form a pose's `@outline` has and the same code (`theme_generate::outline_of`, and `enlarge` for the size). The object's box is cut out, made larger by a whole number with each pixel a block of whole pixels and no smoothing, and centred on a white canvas of the call's own size, the ratio's pixels (832 by 1248 for `832:1248`). The number is the largest at which the object stays inside the middle three quarters of the canvas each way, so an eighth of the canvas at least is clear on every side: a 16 by 24 object on 832 by 1248 is drawn 39 times as large, 624 by 936 at 104,156. An object too large for that margin goes at its own size, and one larger than the canvas is a problem the dry run names. The canvas is the ratio the first model of the call is asked for, which is the record's when that model has it; a ratio that is not `W:H` is a problem too.

The silhouette is drawn again at each `generate`, dry or paid, and written to the run folder as `RUN/elements/ID/outline-TAG.png`, where a person can look at it. A paid run that makes a candidate also keeps it as `elements/kept/SHA.png`, beside the results, so the recipe names bytes that are there. `build` and `check` do not read it.

The item's own output is often the file the silhouette is drawn from. An approval then writes that file, so a later `generate` draws the silhouette of the approved picture, and the dry run says the file changed. To hold a shape through approvals, keep a copy of the picture in the source folder and name it with `outline:file:PATH`.

### An output's original

A pose is made from its original, the game's own frame, sent as `@orig` with its silhouette as `@outline`. An element's output had neither: its references were files of the theme or its source folder, and its outline could only be drawn from one of those. The owner opened a room piece's record on 2026-12-03 and said it has no original art nor silhouette. An output now has an original where gp can find one, and a record can send it.

gp finds the original of a room piece, a file a `stage_piece NAME FILE W H` line of art.txt names (`theme_element_original::cut`). It reads art.txt's rules as the page does, takes the room rules that name the piece in art.txt's order, and for each screen of their `#+ room` line reads the screen's cells from your own lift of the game (`BoardArt::screen_cells`, the cells the page sorts into `#+ room_cells` classes). It builds the room of that one rule over those cells with the code the page builds it with (`gp_present::art::room::build`) and takes the rule's first draw of the piece that shows whole, else its first. The original is that draw's box in the screen's pixels, painted from the cells' own colours, each cell mirrored as the board mirrors its tile. Where the board draws the piece mirrored, the picture is turned back. A piece placed several times gives its first place. A name with alternatives (`a|b`) counts for each of them.

The pixels come from the lift's cells and not from the kit's picture of the screen (`board/SCREEN.png`). The cells are what the rules are read against, so the box and the pixels come from one reading; the kit's picture is one frame of a recorded play, with the counters of that moment on it, and is only there once `gp theme look sheet` has run.

When gp finds no original it says why:

| Why | The words begin |
|---|---|
| The file is no room piece | `FILE is no room piece`, then that no `stage_piece` line of art.txt names it and that gp finds the original of a room piece alone |
| No room rule names the piece | `no room rule of art.txt places the piece NAME, so gp does not know which of the game's cells it covers`, with each line of art.txt that names it and is not read |
| The rules draw it on no screen | `the room rules that name the piece NAME draw it on no screen of the game:` and for each rule why (its class holds no cell there, the game shows no such screen, the room is for other romsets) |
| The game can't be lifted | `the game's screens can't be read from a lift of GAME:` and the lift's own words (no romset the game accepts, a game with no rooms) |
| The theme has no art.txt, or it does not read | `the theme has no art.txt`, `art.txt can't be read:` |

The original is the original game's art, so it goes by the rule a pose's original goes by (`gp_mcp::pose::SentRef::of_the_original`): it is kept in the theme's run folder alone and named in a record by its hash. It is never written to the theme, its source folder or a repository, and a run folder inside a repository keeps none.

| What | Where |
|---|---|
| The original, at the screen's own size | `RUN/element-originals/DIR/orig-NAME.png` for the theme's file `DIR/NAME.png` |
| What cut it (`gp-element-original 2`) | `orig-NAME.json` beside it: `file`, `sha256`, `size`, `screen`, `box` (`[x, y, w, h]` in the screen's pixels), `mirrored`, `rule`, `places`, `says`, `ground` and `rules_sha256` |

`rules_sha256` is the hash of art.txt's `scale`, `stage...` and `#+ room...` lines. The kept original is read while those lines are the same, with no lift. When they change it is cut again. When it then can't be cut (no romset on the machine), the kept one is given with a line that says so.

`gp theme element original GAME THEME ID [--output FILE] [-o FILE [--outline]] [--rom ROM] [--run DIR]` cuts and keeps it and prints where it was cut:

```
barrel: the original of pieces/barrel.png, 32 by 16, sha256 0f3a9c1d22b7
  32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel
  kept at RUN/element-originals/pieces/orig-barrel.png (the game's own art: in the run folder alone, never in the theme, its source folder or a repository)
```

With `-o FILE` it also writes the picture to FILE, or with `--outline` its silhouette, and refuses a FILE inside a repository. With no original it prints why and exits 1. `--json` has `original`, `sha256`, `size`, `screen`, `box`, `mirrored`, `rule`, `places`, `says`, `ground`, `stale`, `no_silhouette` and `wrote`, or `original: null` and `why`.

#### Sending it

Two forms of `from` send it:

| `from` | The picture sent |
|---|---|
| `orig:FILE` | The original of the theme's file FILE, each pixel a block of whole pixels, by the largest whole number that keeps it within 256 pixels a side (`theme_generate::SMALL_PIECE`, the size of a pose's piece). An original larger than that a side is refused: a piece of the game that goes to a model is never a screen |
| `outline:orig:FILE` | The silhouette of that original, drawn as every outline reference's is ("An outline reference", below) |

```toml
[[source.reference]]
tag = "orig"
sha256 = "unknown"
from = "orig:pieces/barrel.png"

[[source.reference]]
tag = "outline"
sha256 = "unknown"
from = "outline:orig:pieces/barrel.png"
```

The original has the room's ground round it, so its silhouette leaves the ground out (`theme_element_original::keyed`). The ground is the commonest colour of the screen's cells whose tile draws one colour only, which is how the kit tells a room's ground from its pieces. The pixels of exactly that colour that a flood from the picture's edge reaches are left out; ground the object encloses stays. On a screen with no cell of one colour gp knows no ground: the silhouette is the whole box and the dry run says so. A box that holds ground alone has no silhouette and is refused.

`generate`, dry or paid, writes the picture sent to `RUN/elements/ID/orig-TAG.png` and the silhouette to `RUN/elements/ID/outline-TAG.png`. Neither is copied to `elements/kept`. The candidate and the approved record name the picture sent by `sha256`, and for the outline the original by `source_sha256`. The dry run lists them:

```
  @orig  orig:pieces/barrel.png  sha256 7c1e55aa90d3  the game's own picture of pieces/barrel.png (sha256 0f3a9c1d22b7), 8 times its 32x16: RUN/elements/barrel/orig-orig.png
    32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel: it is sent as a pose's @orig is, and is kept in the run folder alone, named by its hash and never written to elements/kept or the theme
  @outline  outline:orig:pieces/barrel.png  sha256 5d0c7a1be2f4  the silhouette gp drew of orig:pieces/barrel.png (sha256 0f3a9c1d22b7), 832x1248: RUN/elements/barrel/outline-outline.png
    orig:pieces/barrel.png is the original game's own art (gp cut it from the game: ...): its silhouette is sent, as a pose's @outline is, and is kept in the run folder alone, named by its hash and never written to elements/kept
```

`--json` has each original sent under `originals`: `tag`, `from`, `of`, `source_sha256`, `sha256`, `size`, `scale`, `picture`, `cut` and `kept_in`. `generate` reads the kept original, and cuts it from the romset in `$GP_ROM_DIR` when the run folder keeps none; with neither it names the reference with why and sends nothing.

The words for the two tags are the words a pose's get, where the theme keeps them: with a scene, the layers' `[refs]` text for `orig` and for `outline` ("The prompt", below). The record's own `ref.orig` and `ref.outline` take their place. With neither, `@outline` has gp's sentence and `@orig` is sent with no words about it, which the dry run says.

The format is still `gp-element 1`. `from` was always a string, so a record without these forms reads and writes back byte for byte, and a gp from before them refuses a call for a record that has one, naming the `from`.

Tests: `theme_element_original::tests` (`a_room_pieces_original_is_the_screens_pixels_where_its_rule_first_draws_it`, `a_picture_with_no_original_says_why`, `an_original_is_kept_in_the_run_folder_and_cut_again_when_the_rules_change`, `an_originals_silhouette_leaves_out_the_rooms_ground_round_it`), on a made-up screen of 4 by 3 cells, and `theme_element_item::tests::an_orig_reference_sends_the_games_own_picture_and_its_silhouette_from_the_run_folder_alone`.

### The prompt

A record with words under `[source.own]` as `element` composes its prompt from parts, in this order, each a line:

| Part | From |
|---|---|
| `look` | The theme's prompt layers, `look` in `prompts/theme.toml`: the words of the theme's look that hold for a thing as for a character. Only for a record that names a `scene` |
| `scene:NAME:setting` | The layers' `[settings]` table, by the record's scene: the place itself, its light and materials |
| `ref:TAG` | For each reference the call sends, the layers' `[refs]` text for its tag, or the record's own `ref.TAG` under `[source.own]` in its place. An outline reference with neither has gp's own sentence, below |
| `element` | The record's own words: what the thing is, and the flat backdrop |
| `extra` | The record's own, when it has some |

The layers are read from the theme's run folder (`RUN/prompts`), else from the source folder's copy (`NAME-src/pose-run/prompts`). The poses' layers (`global`, a scene's `proportions` and `only`, a character's) are not sent: they speak of a character and its frame. A record with no scene sends its own words alone, and one with no `element` words sends its `prompt` whole, which is how an approved record made elsewhere is sent again. `look` and `[settings]` are kept and versioned as every layer is (`prompts/history.jsonl`), so a candidate names each by its version's hash.

An outline reference's words come from the first of three places that has some (`layers::compose_element_outlined`):

| From | When |
|---|---|
| The record's own `ref.TAG` under `[source.own]` | Always, when written. Empty words send none |
| The layers' `[refs]` text for the tag | For a record that names a `scene`, when the theme keeps a text for that tag. Its part is `ref:TAG`, with its version's hash on the candidate |
| gp's own sentence (`layers::item_outline_text`) | Otherwise, with a scene or without. Its part is `gp:outline`, which is no layer: the candidate has it in its `prompt` and names no version |

gp's sentence, for the tag `outline`:

```
@outline is the exact silhouette of the object, in black on white. Draw the object to fill that shape exactly: the same outline, the same proportions and the same place in the picture, on a flat pure magenta background.
```

A theme whose poses send `@outline` keeps a `[refs]` text for that tag written for a pose, and an item of a scene with the tag `outline` takes it. Where such a text names a picture the item's call does not send (`@orig`), the dry run says so under the part and names `ref.TAG` as the place for the item's own words. A pose's prompt is composed by `layers::compose` and never holds gp's sentence.

### `gp theme element generate`

`gp theme element generate GAME THEME ID [--models M,...] [--count N] [--dry-run]` sends the prompt with the record's references, each read from where its `from` says, `--count` times on each model (the record's own unless `--models`), through `gp theme generate`'s paid path: the same key, the same refusals, the run's lock, cap (`--budget`) and ledger (`RUN/ledger.jsonl`, the call `element:ID#rN`), and the same yes before money. `--dry-run` prints the prompt part by part, the references and the calls with their credits, and makes no call:

```
barrel: a prompt record, scene yard
prompt (4 parts, 136 characters):
  [look] Chalk on slate, flat colours.
  [scene:yard:setting] A yard at noon.
  [ref:style] Match @style's planks.
  [element] A water barrel, whole and alone, on a flat pure magenta background.
references:
  @style  theme:art/wall.png  sha256 43397d0f490e
steps: key, cut, fit_box, pad -> art/barrel.png

call                         model                  ratio      quality references               credits
element:barrel#r1            seedream5.5            832:1248   -       style                          2

1 call to make, 2 credits ($0.02). In this run's ledger already: 0 credits ($0.00).
Cap: 3 credits ($0.03) with what the ledger holds.

dry run: no call made
```

An outline reference is listed with the silhouette's hash, the file it was drawn from and that file's hash, the silhouette's size and where it was written, and its words are a part of the prompt:

```
  [gp:outline] @outline is the exact silhouette of the object, in black on white. Draw the object to fill that shape exactly: the same outline, the same proportions and the same place in the picture, on a flat pure magenta background.
...
references:
  @style  theme:art/wall.png  sha256 43397d0f490e
  @outline  outline:theme:art/barrel.png  sha256 5d0c7a1be2f4  the silhouette gp drew of theme:art/barrel.png (sha256 9b1e63f0a7c2), 832x1248: RUN/elements/barrel/outline-outline.png
```

The dry run writes that picture to the run folder, nothing to the source folder or the theme, and makes no call. `--json` has each under `outlines`: `tag`, `from`, `of`, `source_sha256`, `sha256`, `size`, `picture`, `of_the_original` and `kept_in`.

A reference the record has hashes for, an approved record's, is held against the file as it is now, and this line is what names a changed one. No other command reads a reference's file: `check` and `build` run the steps on the kept result.

| The line ends | When |
|---|---|
| `(the record has HASH: the file changed since)` | A plain reference whose file is other bytes than the record's `sha256` |
| `(the record has the silhouette HASH of the file HASH: the file changed since, and its silhouette with it)` | An outline reference whose file and silhouette are both other bytes |
| `(the record has the file HASH: the file changed since, and its silhouette is the same)` | The file is other bytes of the same shape, as after an approval that wrote it |
| `(the record has the silhouette HASH of the same file: the picture's size or gp's drawing changed since)` | The same file gives another silhouette: another ratio, or a gp that draws it otherwise |

A prompt that names a reference the call does not send is refused: `its prompt names @style and the call does not send it: take its sentence out of the record's words, or send it`. It is the sentence left behind when its reference was taken off, which asks the model for a picture it never gets, and `gp theme pose make` refuses a pose's the same way. The names are read from the whole composed prompt (`gp_mcp::pose::dangling`), a shared layer's words among them, and `--json` has them under `dangling`. The test is `theme_element_item::tests::a_prompt_that_names_a_reference_the_call_does_not_send_is_refused`.

A reference that is the original game's own art is refused, by the rule that keeps such a picture out of every repo and names it by hash only: a file whose bytes a pose's call sent as its original's frame, the outline cut from it or another pose's original (read from the candidates and approved recipes of the theme's pose run and of the source folder's copy), or a pose's `original.png`. The dry run names it and exits 1, and a paid run sends nothing. `gp theme generate`'s own checks of a reference's path hold too.

The silhouette of such a file goes by the rule a pose's `@outline` goes by. A pose's outline is cut from the original's frame, sent, named in the pose's recipe by its hash and never brought into a repo (`gp_mcp::pose::SentRef::of_the_original`; [An approved pose's recipe](../theme-kit.md#an-approved-poses-recipe)). So `outline:` of a file a pose's run marks as the original's own art is sent, and its silhouette is kept in the run folder alone: the candidate and the approved record name it by `sha256` and its file by `source_sha256`, and no copy is written to `elements/kept`. The dry run says so under the reference, and a paid run under its candidates:

```
  @outline  outline:theme:art/barrel.png  sha256 5d0c7a1be2f4  the silhouette gp drew of theme:art/barrel.png (sha256 9b1e63f0a7c2), 832x1248: RUN/elements/barrel/outline-outline.png
    theme:art/barrel.png is the original game's own art (pose R01 sent these bytes as @orig (the original's frame)): its silhouette is sent, as a pose's @outline is, and is kept in the run folder alone, named by its hash and never written to elements/kept
```

The same file as a plain `theme:` reference is refused as before. The way to send the game's own picture of an output is `orig:FILE` ("An output's original", above), which gp cuts itself and keeps in the run folder.

Each result is kept as a candidate, built by the record's steps and measured. Neither the record nor the theme is written, so an approved record is as it was after any number of new candidates. A record with a script step keeps its candidates unbuilt: generate runs no script.

### Candidates

A line of `elements/ID.candidates.jsonl` (`gp_mcp::element::Candidate`), oldest first:

| Field | Meaning |
|---|---|
| `sha256` | The result's bytes, kept at `elements/kept/SHA.png` |
| `round` | 1 for the first, counted up |
| `model`, `credits`, `made_ms`, `gp` | The model, what the call cost, when, and gp's version |
| `prompt` | The prompt as sent |
| `settings` | `ratio`, `quality` and `background` as sent, and the result's `size` |
| `references` | Each reference sent: `tag`, the `sha256` of its bytes then, `from`. For an outline reference `sha256` is of the silhouette as sent, `from` is as the record writes it, and `source_sha256` is of the file it was drawn from then; the silhouette is at `elements/kept/SHA.png` unless that file is the original game's own art |
| `layers` | Each shared layer the prompt held, by that version's hash |
| `own` | The record's own parts then |
| `call`, `task` | The call's key in the run's ledger, and the service's task |
| `outputs` | Each output the steps built: `file`, `size`, `sha256` (the PNG under `elements/built/ID/SHA`) |
| `not_built` | Why the steps could not build it, when they could not |
| `steps_sha` | The hash of the record's steps and its outputs' files, pictures and sizes it was built with (`gp_mcp::element::steps_sha`), so a `not_built` from steps since changed is told from one that holds (GitHub issue 244); none on a line written before |
| `fit` | The built output against the theme's picture, when the theme has one: `file`, `box_dx`, `box_dy`, `box_dw`, `box_dh` (the solid pixels' box of the built picture less the theme's: left edge, top edge, width, height), `iou` (the share the two silhouettes have in common, to four places) and `under` (each way it is under the record's `[fit]`, and a size that is not the theme's picture's). Of several outputs, the one with the least in common |

`gp theme element candidates GAME THEME ID` lists them:

```
barrel: 3 candidates
  r1  seedream5.5  2 credits  e6946cb3c67a  picture kept  built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000
  r2  seedream5.5  2 credits  0c1d5a2b7e44  picture kept  built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000
  r3  seedream5.5  2 credits  9a7f3e10b6c2  picture kept  built art/barrel.png 32x32  fit art/barrel.png: box +0,+16 size +0,-16, iou 0.333  UNDER: iou 0.333 is under min_iou 0.800; its box moved or changed by 16 pixels, over max_box_shift 2
      its object is 16x8 and the theme's picture's is 16x24: `by = "stretch"` in the record's fit_box step (it has `by = "box"`, which keeps the object's proportions) fills the box by stretching the object 24/8 = 3.00 times in height
approved: none
```

The line under r3 is there for a candidate that is under the record's `[fit]` with its object exactly as wide as the theme's picture's and shorter, or exactly as tall and narrower, when the record's last `fit_box` step is by `box` or `height` (`theme_element_item::stretch_hint`). It names `by = "stretch"` and the ratio the stretch would be, the theme's picture's object over the built one in that direction, so a person can judge whether a stretch that large is wanted. `generate` prints it under such a candidate too, and the JSON has it as the candidate's `hint`. A candidate off in both directions, larger in one, or not under the `[fit]` has no such line, and a record with no `[fit]` marks nothing.

A built candidate that still holds backdrop has a line under it too, whatever its fit (`theme_element_item::backdrop_left`):

```
      64 backdrop pixels left inside the object: the key step's inside = true clears them
```

The count is of the solid pixels of the candidate's built outputs within the key step's distance (`inside_within`, or 48) of the backdrop's colour, which is read from the kept picture as the record's first `key` step with `auto` reads it. `generate` prints the line as well, a rebuild prints it for what the steps give now, and the JSON of each has it as the candidate's `backdrop_left`: `pixels`, `within`, `color` and `says`, or null. Where the record's step has `inside = true` already the line says so in other words and names `--rebuild`, since the built picture may be from before the step was changed. An object whose own colour is that near the backdrop's is counted too. A result with alpha of its own, and a record with no `key` step by `auto`, have no such line.

`gp theme element candidates GAME THEME ID --rebuild [--write]` runs the record's steps as they are now on each candidate's kept picture again and measures the fit again, against the theme's picture as it is now, so a changed step is judged on results already paid for. No call is made and no script run. Without `--write` it lists what each line says against what the steps give now and writes nothing. Here the record's `fit_box` step was changed to `by = "stretch"`:

```
barrel: 3 candidates built again from the kept picture by the record's steps as they are now (key, cut, fit_box, pad)
  r1  e6946cb3c67a  unchanged: built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000
  r2  0c1d5a2b7e44  unchanged: built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000
  r3  9a7f3e10b6c2  was built art/barrel.png 32x32  fit art/barrel.png: box +0,+16 size +0,-16, iou 0.333  UNDER: iou 0.333 is under min_iou 0.800; its box moved or changed by 16 pixels, over max_box_shift 2
      now built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000
1 changed, 2 unchanged, 0 left
nothing was written: give --write
```

With `--write` each changed candidate's built outputs under `elements/built/ID/SHA` are replaced (one the steps no longer write is removed) and the `outputs`, `not_built`, `steps_sha` and `fit` of its line set (`gp_mcp::element::set_built`); a line whose build is unchanged but that says it can't be built gets the stamp of the steps now. Nothing else is written: no other field of the line (its picture's hash, model, prompt, settings, references, call), no other line, no kept picture, and neither the record nor the theme. A candidate whose kept picture is gone, or is not the bytes its name says, is `left as it is` with the reason, and counted as left. `--theme-dir DIR` names the theme's folder for a rebuild. `approve` already builds one candidate from its kept picture by the steps as they are and prints its fit, so a single candidate can be judged that way too; `--rebuild` does it for all of them and keeps the result on their lines, which the list and a later approval's `marked under` line read.

### `gp theme element approve`

`gp theme element approve GAME THEME ID [--candidate SHA|rN] [--write]` takes one candidate, the newest that was built unless one is named by the start of its sha256 or its round. It runs the record's steps as they are on the kept picture and lists each output against the theme's file. Without `--write` it writes nothing:

```
barrel: candidate r1 e6946cb3c67a (seedream5.5, 2 credits)
  art/barrel.png: 32x32 5b8f95f6f1f4, the theme's file differs: 384 pixels differ (37.5%), mean 10.31 a channel; fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000
  record: [approved], 1 output's sha256, source's prompt, call, result from the candidate
nothing was written: give --write
```

With `--write` each output that differs is written to the theme as a PNG (one whose pixels equal the file's is left, as `build` leaves it; one that nothing draws or reads is written under the source's `elements/unshipped/` instead and its line says so, "Where it lives" above), each output takes its file's sha256 and size, `[approved]` is written, and `[source]` is filled from the candidate: the model, ratio and quality sent (`none` for a quality the call had not), the prompt as sent, the call, the result, each reference with its hash (an outline reference with its silhouette's and its file's, `source_sha256` after `from`) and each layer's version. After it the record alone is the recipe, and `gp theme element check` classes the picture `recipe`:

```toml
[source]
kind = "prompt"
model = "seedream5.5"
ratio = "832:1248"
quality = "none"
prompt = """
Chalk on slate, flat colours.
A yard at noon.
Match @style's planks.
A water barrel, whole and alone, on a flat pure magenta background."""
call = "element:barrel#r1@157d3dad703684a9"
result = "e6946cb3c67a422f48b056df85cd09b2c26a8e36e2631ce2166948ee3fe0e695"

[source.own]
element = "A water barrel, whole and alone, on a flat pure magenta background."

[[source.layers]]
layer = "look"
sha256 = "7b65ccb5aa4be5f5dcf6e1f6cd4bbd86d3c31ed6d03eea9cda023574e0ef0ba3"

[[source.layers]]
layer = "scene:yard:setting"
sha256 = "d9f2d74f2a1143ceff6d685c2df79cbfa331365fb93b6b4f243cafeff96614ea"

[[source.layers]]
layer = "ref:style"
sha256 = "a09f6a2329d45b27ad0d6e5fd504d96bb56ebaec8c940c422406fc238eb2f650"

[[source.reference]]
tag = "style"
sha256 = "43397d0f490e2660914e40ea4cd37dd12af93c2157620c117019013d24965620"
from = "theme:art/wall.png"
```

The steps and `[fit]` are as they were. The output has the written file's hash, and the record ends with the approval:

```toml
[[output]]
file = "art/barrel.png"
from = "placed"
size = [32, 32]
sha256 = "5b8f95f6f1f42b84e9a620d77c2674e2e7cf4286d1dbb5f25cbf31921988af2c"
feeds = ["pic frame-0-0.png"]

[fit]
min_iou = 800
max_box_shift = 2

[approved]
at_ms = 1796261302867

[[approved.output]]
file = "art/barrel.png"
sha256 = "5b8f95f6f1f42b84e9a620d77c2674e2e7cf4286d1dbb5f25cbf31921988af2c"
```

A candidate whose kept picture is gone can't be approved. When the approved one's picture is deleted later, `check` says so and the picture is classed by its hash: `barrel: can't be built: its approved candidate's picture is gone: .../elements/kept/SHA.png is not there, and gp makes no call to get it again`.

### `gp theme element nudge`

`gp theme element nudge GAME THEME ID --candidate SHA|rN [--by DX,DY] [--scale PERCENT] [--write]` moves and scales one candidate by hand, with no call (GitHub issue 142). The candidate is built again from its kept picture by the record's steps, and then each output is nudged on its own canvas: its solid pixels' box (alpha 128 or more) is scaled `--scale` percent about the box's middle by `gp theme fit`'s area averaging, and the whole picture is moved `--by` pixels of the output, x right and y down. What goes past an edge is cut off. The nudge given is the whole of it, not a step from the one the candidate has, and `--by 0,0 --scale 100` takes it away. The scale is from 25% to 400%, and a move at most 4096 pixels either way.

Without `--write` it lists the outputs it would build. With it the nudge is kept on the candidate's line in `ID.candidates.jsonl`:

```json
{"sha256":"e6946cb3...","round":24,"model":"seedream5.5",...,"nudge":{"by":[-4,0],"scale":100}}
```

and its built pictures in `elements/built/ID/SHA/` are written again. The record and the theme are not changed. `approve` builds the candidate with its nudge and writes it to the record's source:

```toml
[source.nudge]
by = [-4, 0]
scale = 100
```

and the record's `build` applies it to each output after the steps, so the approved file is built again from the record alone. A candidate nudged after it was approved is no longer the approved one: `approve` takes it again. The page's NUDGE buttons (docs/mechanic-page.md) post one press at a time to `POST api/elements/ID/nudge`, which runs this with `--write`.

Tests: `theme_ops::tests::a_nudge_moves_the_picture_and_scales_its_object_about_its_middle`, and `mechanic::elements::tests::a_nudged_candidate_is_built_moved_and_approved_with_its_nudge` (nudged, drawn in place, approved, built again by the record, nudged again and reset, with no call).

## A prompt record

A made-up one with two outputs, as the format keeps a call and its steps.

```toml
format = "gp-element 1"
id = "lamp"
scene = "shop"

[source]
kind = "prompt"
model = "seedream5.5"
ratio = "1:1"
quality = "unknown"
prompt = """
A brass lamp on a flat magenta backdrop.
No text."""
call = "element:lamp@aa11"
result = "1111111111111111111111111111111111111111111111111111111111111111"

[source.own]
element = "A brass lamp."

[[source.layers]]
layer = "look"
sha256 = "2222222222222222222222222222222222222222222222222222222222222222"

[[source.reference]]
tag = "style"
sha256 = "3333333333333333333333333333333333333333333333333333333333333333"
from = "element:wall#pieces/wall.png"

[[step]]
op = "key"
as = "keyed"
color = "auto"
rim = true

[[step]]
op = "cut"
on = "keyed"
object = 2

[[step]]
op = "scale"
size = [48, 24]
filter = "lanczos3"

[[step]]
op = "pad"
as = "right"
size = [64, 32]
at = [8, 8]

[[step]]
op = "flip"
on = "right"
as = "left"
across = "x"

[[output]]
file = "pieces/lamp.png"
from = "right"
size = [64, 32]
sha256 = "4444444444444444444444444444444444444444444444444444444444444444"
feeds = ["stage_piece lamp"]

[[output]]
file = "pieces/lamp-left.png"
from = "left"
size = [64, 32]
sha256 = "5555555555555555555555555555555555555555555555555555555555555555"
feeds = ["stage_piece lamp-left"]
```

## What is wrong with a record

`gp_mcp::element::problems` names each fault of a record that reads, and `gp theme element check` and `show` print them:

| Fault | Example |
|---|---|
| A field empty where the format wants a value or `unknown` | `source.model is empty: a field nothing recorded says "unknown"` |
| A hash or colour that isn't one | `source.reference 1's sha256 is not a sha256 (64 hex digits) or "unknown"` |
| A step that takes a picture nothing makes, has no arguments it needs, or gives a name twice | `step 2 (cut): it takes one of box, object and objects` |
| A script step with no `run` words, no output, a time limit of 0, an `env` name it can't set, an input whose name is not a plain file name or whose `from` is no known form, an output outside its working folder | `step 3 (script): "GP_ELEMENT_IN" can't be set in env: capitals, digits and _, and not gp's own GP_ELEMENT_ names` |
| An output with no source of pixels: its `from` is empty, names no input and no step's result, is `source` where the source gives no picture (a drawing with no shape, no input), or is not `shipped` in an adopted record. A prompt record whose result is unknown is not a fault: it is one no candidate was approved for yet | `output pieces/lamp.png has no source of pixels: "middle" names no input and no step's result` |
| The same output file twice in one record, or in two (`problems_across`) | `output pieces/door.png is written by two records, door and gate` |
| An adopted record with steps, or a script's hash with no script named | |
| An approval that names a file the record doesn't write | |
| A `[fit]` in a record that is not a prompt's, or a `min_iou` over 1000 | |
| A `[[shown_with]]` whose `picture` is no PNG inside the theme's folder, whose `output` the record does not write, or whose place is past 16384 pixels | `shown_with 2 names the output pieces/none.png, which is no output of this record` |
| A `[kept]` table in a record that is not adopted, or one whose `by` or `why` is empty or whose `at` is no day ("Kept as shipped") | `[kept] is for an adopted record, a picture kept as it ships by decision: this record's source is drawn, which gp makes again` |
| A drawing's shape with a box of no size, a width out of its range, an outline's width with no outline, under three points, or a number too large ("A drawing's shapes") | `source.draw 2: its width is 9, not from 1 to 8` |

What only running a record finds is said by `build` and `check`: a script that is not there or fails, an input or a prompt's result that is not kept, a box outside its picture, an object the picture has not.

Tests: `element::tests::a_record_of_each_source_kind_and_every_step_round_trips_byte_for_byte`, `a_file_with_an_unknown_or_missing_field_is_refused_by_name`, `problems_names_each_fault_of_a_record`, `a_drawings_shapes_round_trip_and_each_bad_one_is_named` and `a_kept_table_round_trips_on_an_adopted_record_and_is_a_problem_on_another_kind`; each step's pixels in `theme_ops::tests`, and each shape's there too (`a_rect_and_a_point_draw_their_pixels`, `a_line_draws_bresenhams_pixels_at_its_width`, `an_ellipse_draws_the_pixels_whose_centre_is_in_it`, `a_polygon_fills_by_the_even_odd_rule_with_its_edges`, `shapes_are_drawn_in_order_and_alpha_is_laid_over`), with a drawn record built to a file in `theme_element::tests::a_drawing_of_two_thin_rects_with_alpha_builds_the_bytes_of_a_literal`; a script's folder, environment, failures and time limit in `theme_script::tests`, and that no process starts without the flag in `theme_element::tests::a_script_is_run_only_with_run_scripts` (its script writes a marker file outside its folder). An item's generate, candidates and approve, against a stand-in service on this machine, in `theme_element_item::tests`: `a_new_prompt_record_has_the_steps_for_an_object_and_the_box_of_the_picture_it_is_like`, `a_dry_run_prints_the_prompt_and_the_references_and_makes_no_call`, `generate_keeps_a_candidate_with_what_its_call_sent_and_builds_it_beside`, `results_of_other_sizes_and_places_land_in_one_box_and_one_under_min_iou_is_marked`, `approve_writes_the_theme_and_the_recipe_and_check_names_a_kept_picture_gone`, `a_reference_that_is_the_originals_own_art_is_refused`, `the_lifted_fit_box_gives_pastes_bytes`, `measure_gives_the_boxs_offset_and_the_silhouettes_share`, `fit_box_by_stretch_fills_the_box_exactly_and_the_other_forms_are_as_they_were`, `a_candidate_short_one_way_is_told_the_stretch_that_would_fill_the_box`, `a_rebuild_changes_the_built_outputs_and_the_fit_only_and_only_with_write`, `an_items_outline_is_its_solid_pixels_in_black_on_white_enlarged_and_centred`, `new_with_outline_writes_the_reference_and_needs_like`, `an_outline_reference_sends_the_files_silhouette_and_the_recipe_names_both_hashes` and `the_silhouette_of_the_originals_own_art_is_sent_and_never_kept_in_the_source_folder`, with `element::tests::a_fit_box_step_by_stretch_round_trips_and_another_word_is_refused_by_name`; the prompt's parts in `layers::tests::an_element_composes_from_the_look_the_setting_and_its_own_words` and `an_items_outline_reference_takes_the_records_words_the_themes_or_gps_own`. The proof of a script record: `theme_ladder::tests::a_script_record_counts_while_its_proof_holds_and_each_change_makes_it_stale`, on a made-up theme with a stand-in script that copies a declared input.
