# Element records (`gp-element 1`)

An element is one picture of a theme that is not a pose's, or one group of pictures made together: a wall, a lamp, a row of floor tiles, a flat swatch. Its record says where its pixels came from, the steps that turn them into the theme's files, and each file's sha256, so the picture can be made again later or, where it can't, so the record says that plainly ([the theme kit](../theme-kit.md#elements), GitHub issue 101). A pose's picture has the pose's own record and recipe instead ([An approved pose's recipe](../theme-kit.md#an-approved-poses-recipe)).

The Rust types in `crates/gp-mcp/src/element.rs` are the definition. `gp theme element check`, `show`, `adopt`, `build` and `new` read and write it (`crates/gp-cli/src/theme_element.rs`). `build` and `check` run a record: its steps are functions in `crates/gp-cli/src/theme_ops.rs`, and a script step is run by `crates/gp-cli/src/theme_script.rs`, only when the command is given `--run-scripts`.

## Where it lives

| What | Where |
|---|---|
| A record | `GAME/themes/NAME-src/elements/ID.toml` in the games checkout, one file an element |
| ID | Lower-case letters, digits, `-`, `_` and `.`, starting with a letter or digit; the file's name and the record's `id` are the same |
| Pictures a record names by hash | `GAME/themes/NAME-src/elements/kept/SHA.png` (a prompt's result, a reference sent). `build` and `check` read a prompt's result there. No command writes there yet |
| A script a step runs | Under `GAME/themes/NAME-src`, in a folder of its own (`scripts/NAME.py`) |
| The files it writes | Under the theme's `theme/` folder, named as art.txt names them (`art/NAME.png`) |

## The file

The first line is `format = "gp-element 1"`. Then the record's own fields, `[source]`, each `[[step]]`, each `[[output]]` and `[approved]`, in that order. gp writes the fields of each table in the order of the tables below, so a record read and written again is the same bytes. A field the tables don't list, a missing one, a source kind or a step op that isn't in the closed sets is an error that names it, and the file is not read.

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
| `prompt` | `model`, `ratio`, `quality`, `prompt` (the composed prompt, whole), `call` (the call's key in the run's ledger), `result` (the result's sha256), `[source.own]` (the element's own layer parts by name), `[[source.layers]]` (`layer`, `sha256`: each shared layer the prompt held, by that version's hash in the layers' history), `[[source.reference]]` (`tag`, `sha256`, `from`) | A paid call to an image model. Every one of the six plain fields is written; one nothing recorded is the string `unknown`, never left out. A reference's `from` is `element:ID#FILE`, `pose:CELL@SHA`, `file:PATH` or `unknown` |
| `drawn` | `canvas = [W, H]`, `[[source.draw]]` | Drawn by gp from a closed list of shapes, in order. A flat swatch is one `fill` |
| `derived` | `[[source.input]]` (`name`, `sha256`, `from`) | Made from other pictures by the steps alone. `from` says where an input is read ("Where an input is read", below). `sha256` is the input's hash when the element was built, or `unknown`: it is what lets a check say an input changed since. A record with no input is one whose script step makes its picture from nothing |
| `adopted` | `why` (`hand`, `script` or `lost`), `made_by`, `script_sha256`, `[source.near]` | A file kept as the theme ships it. gp cannot make it again. `made_by` is a script's path in the source folder or words, and `script_sha256` that script's hash when the file is kept; gp never runs an adopted record's script (a script gp runs is a `script` step of a record that is not adopted). An adopted record has no `[[step]]` |

`gp theme element build` and `check` take a source's picture this way:

| `kind` | The picture named `source` |
|---|---|
| `prompt` | `elements/kept/RESULT.png`, whose bytes must have that sha256. No call is ever made: a result that is not kept can't be built |
| `drawn` | The canvas in the colour of its `fill`. Any other shape is refused by name: only `fill` is drawn yet |
| `derived` | Its first input; each input is also a picture by its `name` |
| `adopted` | None: the record is skipped |

#### Where an input is read

| `from` | The file |
|---|---|
| `theme:FILE` | `theme/FILE` as it is now |
| `element:ID#FILE` | `theme/FILE` as it is now: the file element ID writes. `build` with no ID builds ID first |
| `pose:CELL@SHA` | The source folder's copy of that picture of the pose: `pose-run/poses/CELL/SHA.png`, else `pose-run/kept/SHA.png`, else `elements/kept/SHA.png` |
| `file:PATH` | `PATH` in the theme's source folder |
| `picture:NAME` | A script step's input only: a picture of this record made before the step (`source`, an input, a step's `as`), given to the script as a PNG |

A shape of a `drawn` source has `shape` and its own fields. Coordinates are whole pixels, a box is `[x, y, w, h]` and a colour is `RRGGBB` or `RRGGBBAA`.

| `shape` | Fields |
|---|---|
| `fill` | `color` (the whole canvas) |
| `rect`, `ellipse` | `at`, `color` |
| `rounded_rect` | `at`, `radius`, `color` |
| `line` | `from = [x, y]`, `to = [x, y]`, `width`, `color` |
| `arc` | `at`, `start`, `end` (degrees), `width`, `color` |
| `polygon` | `points = [[x, y], ...]` (three or more), `color` |

`[source.near]` is what an import found nearest to an adopted picture: `sample` (a picture, as an input's `from` names one), `sha256`, `pixels` and `of` (how many pixels differ, of how many), and `[[source.near.step]]`, the steps found. No command writes it yet.

### `[[step]]`

A closed set, which `gp theme element build` and `check` run in order (`theme_ops::run`). `on` names the picture a step takes: `source`, an input's name, an earlier step's `as` or a script step's output. Left out, it is the step before's result (a script step's first output), the source's for the first step (a derived source's first input). `as` names its result for a later step or an output. `source` and `shipped` can't be given as names.

Each step but `script` is a pure function in gp: whole-number arithmetic, or f64 with only `+ - * /`, `floor`, `round` and `sqrt` in a fixed order, so one record gives the same pixels on every machine. No filter claims to give another library's bytes.

| `op` | Fields | Meaning |
|---|---|---|
| `key` | `color` (`auto` or `RRGGBB`), `near`, `rim` | Clear the backdrop and make every other pixel solid. `auto` finds it as `gp theme fit` does: the picture's own alpha, else the key colours, else a flood from the edge over the edge's commonest colour, so the same colour inside the object stays. A colour clears every pixel within `near` of it (the distance in RGB; left out, 48), inside the object too. `rim = true` also clears the object's pixels beside the backdrop that are a mix of the two, three pixels deep |
| `cut` | `box = [x, y, w, h]` or `object = N` | Crop to a box, which must be inside the picture, or to the N-th object in reading order, from 1. Objects are the solid pixels' 8-connected parts, a part under a fiftieth of the largest dropped; a row is the objects whose rows overlap, read left to right. One of the two |
| `scale` | `size = [W, H]`, `filter` | Resize: the filters below |
| `flip` | `across` (`x` left to right, `y` top to bottom) | Mirror |
| `lean` | `thousandths` | Each row that many thousandths of a pixel right of the row below it, the bottom row kept, on a canvas as wide as it needs; negative leans left |
| `pad` | `size = [W, H]`, `at = [x, y]` | Put the picture on a clear canvas, its top left at `at`; what falls outside is left off |
| `recolor` | `colors = [[FROM, TO], ...]`, `saturation`, `lightness`, `tint`, `tint_amount` | A theme's [palette rule](theme.md#palette-rules) on one picture, in its order. A pixel a pair names takes TO and skips the rest: FROM as `RRGGBB` matches whatever the pixel's alpha, as `RRGGBBAA` that alpha only, and TO as `RRGGBB` keeps the pixel's alpha. Every other pixel has its saturation and lightness multiplied in HSL (in thousandths: 1000 as it is, 0 to 4000) and `tint` (`RRGGBB`) mixed in `tint_amount` thousandths of the way (left out, 500). A wholly clear pixel is left. One of the fields at least |
| `compose` | `size = [W, H]`, `[[step.layer]]` (`picture`, `at = [x, y]`, `hole`) | Pictures laid on a clear canvas in order, each drawn over what is under it by its alpha; one with `hole = true` clears what is under its solid pixels (alpha 128 or more) and draws nothing. It has no `on` |
| `tile` | `size = [W, H]`, `mirror` | The picture laid side by side and row by row from the top left to a size, the last copies cut off. With `mirror = true` every other column of copies is mirrored left to right and every other row top to bottom, so each copy meets its neighbour on the same edge |
| `script` | `run`, `script_sha256`, `timeout_s`, `[step.env]`, `[[step.inputs]]`, `[[step.outputs]]` | A kept script, run by gp: "A script step", below |

A `scale` step's filters, each to exactly `size` but the last:

| `filter` | What |
|---|---|
| `nearest` | The source pixel under each output pixel's centre |
| `box` | The mean of the source pixels each output pixel covers, each by the area of it covered. Exact, in whole numbers |
| `bilinear` | The triangle kernel, across then down, stretched by the scale when shrinking |
| `lanczos3` | The Lanczos kernel of three lobes, the same way. Its sine is a polynomial in gp, not the platform's, so the weights are the same bits everywhere |
| `area_hard` | What `gp theme look cut` shrinks with: one scale both ways to fit `size`, the picture standing on the bottom and centred, so its proportions are kept. A pixel is solid when half its area is the object and takes the mean of the object's pixels only; lone pixels are dropped |

`box`, `bilinear` and `lanczos3` weigh a pixel's colour by its alpha, so a clear pixel's colour never bleeds into a solid one. The weights of `bilinear` and `lanczos3` are rounded to 14 bits, and all the sums after are whole numbers.

A `key` with `rim` and then a `cut` by `object` give what `gp theme look cut --each` cuts, and `scale` with `area_hard` its shrink: those functions are the same code (`theme_ops::cut`, `strip_rim`, `shrink`). What `gp theme look cut` does without `--each`, all the objects cropped together, is not a step yet.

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
| `check` | The record is not run. Its pictures are classed by the record's hashes (`recorded`, or `changed`), each with the words `its script was not run (--run-scripts runs it)`, and the scripts are listed under `scripts not run` by path and sha256. A script whose bytes are not its `script_sha256`, and a declared input whose bytes are not its `sha256`, are still listed under `changed since the record was built`: reading and hashing a file runs nothing |
| `build` | The record is skipped, `ID: skipped (it has a script step, and a script is run only with --run-scripts)`, with its scripts and what changed since its build under it. `--write` writes neither its pictures nor its record |

Records with closed steps alone are run either way. In `--json` both commands give `scripts_run`, and `scripts`: each script the flag would run, with `element`, `step`, `script` (its path from the source folder), `sha256` and `says`. With the flag given the list is empty.

From a tool (gp_run) or an agent's shell, a call with `--run-scripts` needs the person's yes ([mcp.md](../mcp.md), "Every command"). The card lists each script by path and sha256, taken from the same call without the flag, and the yes holds only while that list is the same: a script edited after the yes needs a new one.

### `[[output]]`

| Field | Meaning |
|---|---|
| `file` | The file, from the theme's `theme/` folder |
| `from` | The picture it is: `source`, an input's name, a step's `as`, or `shipped` for an adopted record (the file as shipped is the only pixels there are) |
| `size` | `[W, H]` |
| `sha256` | The file's hash when the record was written |
| `feeds` | The art.txt lines it feeds, each by the line's words before the file's name (`pic frame-0-0.png`, `stage_piece wall`) |

### `[approved]`

`at_ms`, and `[[approved.output]]` (`file`, `sha256`): each output's hash as approved. No command writes it yet.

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

## A prompt record

A made-up one, as the format keeps a call and its steps. No command writes one yet; `build` runs one whose result is kept.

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
| A step that takes a picture nothing makes, has no arguments it needs, or gives a name twice | `step 2 (cut): it takes one of box and object` |
| A script step with no `run` words, no output, a time limit of 0, an `env` name it can't set, an input whose name is not a plain file name or whose `from` is no known form, an output outside its working folder | `step 3 (script): "GP_ELEMENT_IN" can't be set in env: capitals, digits and _, and not gp's own GP_ELEMENT_ names` |
| An output with no source of pixels: its `from` is empty, names no input and no step's result, is `source` where the source gives no picture (a prompt whose result is unknown, a drawing with no shape, no input), or is not `shipped` in an adopted record | `output pieces/lamp.png has no source of pixels: "middle" names no input and no step's result` |
| The same output file twice in one record, or in two (`problems_across`) | `output pieces/door.png is written by two records, door and gate` |
| An adopted record with steps, or a script's hash with no script named | |
| An approval that names a file the record doesn't write | |

What only running a record finds is said by `build` and `check`: a script that is not there or fails, an input or a prompt's result that is not kept, a box outside its picture, an object the picture has not, a drawing with a shape other than `fill`.

Tests: `element::tests::a_record_of_each_source_kind_and_every_step_round_trips_byte_for_byte`, `a_file_with_an_unknown_or_missing_field_is_refused_by_name` and `problems_names_each_fault_of_a_record`; each step's pixels in `theme_ops::tests`, a script's folder, environment, failures and time limit in `theme_script::tests`, and that no process starts without the flag in `theme_element::tests::a_script_is_run_only_with_run_scripts` (its script writes a marker file outside its folder).
