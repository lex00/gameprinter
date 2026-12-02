# Element records (`gp-element 1`)

An element is one picture of a theme that is not a pose's, or one group of pictures made together: a wall, a lamp, a row of floor tiles, a flat swatch. Its record says where its pixels came from, the steps that turn them into the theme's files, and each file's sha256, so the picture can be made again later or, where it can't, so the record says that plainly ([the theme kit](../theme-kit.md#elements), GitHub issue 101). A pose's picture has the pose's own record and recipe instead ([An approved pose's recipe](../theme-kit.md#an-approved-poses-recipe)).

The Rust types in `crates/gp-mcp/src/element.rs` are the definition. `gp theme element check`, `show` and `adopt` read and write it (`crates/gp-cli/src/theme_element.rs`).

## Where it lives

| What | Where |
|---|---|
| A record | `GAME/themes/NAME-src/elements/ID.toml` in the games checkout, one file an element |
| ID | Lower-case letters, digits, `-`, `_` and `.`, starting with a letter or digit; the file's name and the record's `id` are the same |
| Pictures a record names by hash | `GAME/themes/NAME-src/elements/kept/SHA.png` (a prompt's result, a reference sent). No command writes there yet |
| The files it writes | Under the theme's `theme/` folder, named as art.txt names them (`art/NAME.png`) |

## The file

The first line is `format = "gp-element 1"`. Then the record's own fields, `[source]`, each `[[step]]`, each `[[output]]` and `[approved]`, in that order. gp writes the fields of each table in the order of the tables below, so a record read and written again is the same bytes. A field the tables don't list, a missing one, a source kind or a step op that isn't in the closed sets is an error that names it, and the file is not read.

| Field | Meaning |
|---|---|
| `id` | The element's name |
| `scene` | The scene of the theme's prompt layers it belongs to. Left out when empty |
| `note` | A person's words about it. Left out when empty |

### `[source]`

`kind` is one of four.

| `kind` | Fields | Meaning |
|---|---|---|
| `prompt` | `model`, `ratio`, `quality`, `prompt` (the composed prompt, whole), `call` (the call's key in the run's ledger), `result` (the result's sha256), `[source.own]` (the element's own layer parts by name), `[[source.layers]]` (`layer`, `sha256`: each shared layer the prompt held, by that version's hash in the layers' history), `[[source.reference]]` (`tag`, `sha256`, `from`) | A paid call to an image model. Every one of the six plain fields is written; one nothing recorded is the string `unknown`, never left out. A reference's `from` is `element:ID#FILE`, `pose:CELL@SHA`, `file:PATH` or `unknown` |
| `drawn` | `canvas = [W, H]`, `[[source.draw]]` | Drawn by gp from a closed list of shapes, in order. A flat swatch is one `fill` |
| `derived` | `[[source.input]]` (`name`, `sha256`, `from`) | Made from other pictures by the steps alone. `from` is `element:ID#FILE`, `pose:CELL@SHA` or `theme:FILE`. The hash is what will let a check say an input changed since the element was built |
| `adopted` | `why` (`hand`, `script` or `lost`), `made_by`, `script_sha256`, `[source.near]` | A file kept as the theme ships it. gp cannot make it again. `made_by` is a script's path in the source folder or words, and `script_sha256` that script's hash when the file is kept; gp never runs it. An adopted record has no `[[step]]` |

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

A closed set, not run yet: this version of gp reads, writes and checks the steps and runs none. `on` names the picture a step takes: `source`, an input's name or an earlier step's `as`. Left out, it is the step before's result, the source's for the first step (a derived source's first input). `as` names its result for a later step or an output. `source` and `shipped` can't be given as names.

| `op` | Fields | Meaning |
|---|---|---|
| `key` | `color` (`auto` or `RRGGBB`), `rim` | Clear the backdrop: found by a flood from the rim, or every pixel near the colour. `rim = true` also takes the mixed pixels at the edge |
| `cut` | `box = [x, y, w, h]` or `object = N` | Crop to a box, or to the N-th object in reading order, from 1. One of the two |
| `scale` | `size = [W, H]`, `filter` (`nearest`, `box`, `bilinear`, `lanczos3`) | Resize |
| `flip` | `across` (`x` left to right, `y` top to bottom) | Mirror |
| `lean` | `thousandths` | Each row that many thousandths of a pixel right of the row below it, the bottom row kept; negative leans left |
| `pad` | `size = [W, H]`, `at = [x, y]` | Put the picture on a clear canvas, its top left at `at` |
| `recolor` | `colors = [[FROM, TO], ...]` | Each pixel of a colour drawn in another |
| `compose` | `size = [W, H]`, `[[step.layer]]` (`picture`, `at = [x, y]`, `hole`) | Pictures laid on a clear canvas in order; one with `hole = true` clears what is under its solid pixels and draws nothing. It has no `on` |
| `tile` | `size = [W, H]`, `mirror` | The picture laid side by side and row by row to a size, every other copy turned over with `mirror = true` |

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

A made-up one, as the format keeps a call and its steps. Nothing writes one yet.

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
| An output with no source of pixels: its `from` is empty, names no input and no step's result, is `source` where the source gives no picture (a prompt whose result is unknown, a drawing with no shape, no input), or is not `shipped` in an adopted record | `output pieces/lamp.png has no source of pixels: "middle" names no input and no step's result` |
| The same output file twice in one record, or in two (`problems_across`) | `output pieces/door.png is written by two records, door and gate` |
| An adopted record with steps, or a script's hash with no script named | |
| An approval that names a file the record doesn't write | |

Tests: `element::tests::a_record_of_each_source_kind_and_every_step_round_trips_byte_for_byte`, `a_file_with_an_unknown_or_missing_field_is_refused_by_name` and `problems_names_each_fault_of_a_record`.
