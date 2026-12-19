# Picture records (`gp-pose 2`, `gp-element 2`)

A picture record is what gp keeps of one picture a theme draws in a sprite's place (GitHub issue 206). A pose and an element are the same record: a pose's file is `GAME/themes/NAME-src/pose-run/poses/CELL.toml` with the format line `gp-pose 2`, an element's is `GAME/themes/NAME-src/elements/ID.toml` with `gp-element 2`. The kind's name says only where the file is. The code is `crates/gp-theme-records/src/picture.rs`.

Version 1 of each (a pose's record before, and [element records](element.md)) still reads. `gp theme migrate GAME THEME` rewrites a theme's version 1 records to version 2, with a dry run first (without `--write` it lists what it would change). A pose whose copies of one fact disagree in version 1 (its `approved_prompt` and its approved recipe's prompt, say) can't be held once: it stays version 1 and is named.

## The tables

In this order:

| Table | What it holds |
|---|---|
| `id`, `scene`, `note`, `class` | The cell or the element's name, the scene of the prompt layers, a person's words, `item` or `block` |
| `[draws]` | The sprites it stands for, by the kit's names only: `pictures` (one sprite a picture, or a few) or `parts` (`at`, `picture`, `flip`), and `sheet`, the sheet it was laid out in. The rest of the table is the cell as `gp theme sheet` laid it out (`slot`, `label`, `pose`, `size`, `frames`, `rect`, `body`, `keep` and so on) |
| `[next]` | A pose's next call: `prompt` where it is not the approved one, `model`, `refs`, `[next.recipe]`, `picked` while no approval names it, `character`, `copied_from`, `copied_sha256`, `person_sha256`, `figure_box`, `[next.layers]` |
| `[source]` | Where its pixels came from, by `kind`: `enhance` (a pose's call: `model`, `prompt`, `call`, `task`, `gp`, `made_ms`, `outline`, `figure_box`, `settings`, `paste`, each input in `[[source.references]]` by tag and sha256, `layers` by version, and `own` where the approved layers are not `[next.layers]`), or an element's `prompt`, `drawn`, `derived` and `adopted` ([element records](element.md)). None for a cell with nothing made yet |
| `[[step]]`, `[[output]]`, `[[shown_with]]`, `[fit]` | An element's steps, files, what an output is shown with and its fit rule, as in [element records](element.md) |
| `[approved]` | `at_ms`, and `picture` (a pose's approved picture by its sha256) or each `[[approved.output]]` by its sha256 |
| `[kept]`, `[[turned_down]]`, `[unapproved]` | The owner's decisions: kept as it is, rounds turned down, an approval taken off |
| `[[hand]]` | What a person did to the picture by hand after the call that made it, oldest first: `step` (`edited`, `uploaded`, `snapped` or `nudged`), `sha256` (the picture after), `from` (the picture before), `at_ms`, `by` and an optional `note`. With one, the picture is not what its source's call made. Approving an element's hand-made candidate writes it |
| `[optional]` | Fields a gp that does not know them keeps and writes back. An unknown field anywhere else is refused |

## Each fact once

The approved prompt, references and time are the source's; the picked picture is the approval's while the pose is approved; the pose's own layers are `[next]`'s unless the approved ones differ. The pose editor's code still works on a pose's view (`gp_theme_records::pose::Record`), made from the record with nothing lost and turned back into it when written.

## The sheets' cells

Once a theme's poses are picture records, each cell of the sheets is its picture's `[draws]`, and `sheets/sheets.json` keeps only the sheets (no sheet has `cells`). A cell with nothing made yet is a picture record with only its `[draws]`. Every reader takes the plan through `gp_theme_records::sheets::read`, which gives each sheet its cells from the pictures in the order of their ids; a plan that holds its cells (one written before, or with no pose run beside it) is read as it is. A writer gives the whole plan to `sheets::write_text`, which puts each cell back into its picture.

## The theme's settings

`GAME/themes/NAME-src/theme.toml`, `format = "gp-theme 1"`: `palette` (each colour `RRGGBB`) and `pixel_scale` (a picture's pixels to one of the art's pixels), and `[build]`, the order `gp theme build` puts the records' lines in and the theme's own lines ([theme-build.md](theme-build.md)). Each may be left out. Nothing snaps to them yet (GitHub issue 181).
