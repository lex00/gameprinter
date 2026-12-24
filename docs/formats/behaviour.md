# Behaviour records (`gp-behaviour 1`)

A behaviour is what an actor shows when something happens in the game that the original doesn't show the same way: a glass that drains in a hand, a fountain that rises and falls, a guest who comes to the front while he drinks (GitHub issue 169; decisions 6 and 7 of issue 170). It is presentation only: the game's rules, timing and hit boxes stay the original's. Its record is `GAME/themes/NAME-src/behaviours/BEHAVIOUR.toml`. The code is `crates/gp-theme-records/src/behaviour.rs`; `gp theme actor check` holds them to their actors.

| Field | What it holds |
|---|---|
| `name` | Its name, the file's too: lower-case letters, digits, `-` and `_` |
| `actor` | The [actor](actor.md) it is of |
| `what` | What it shows, in plain words |
| `sprite` | The trigger: the board's sprite (`NAME` or `NAME@BANK`) whose body shows it. Its actor draws it |
| `entity`, `play` | The trigger in place of `sprite`: a pose sequence the game's own code starts by name on a body of `entity` (the model's `plays`, [the model format](../model.md)). Its frames count from the start, each needs a `to`, and it takes no `after`, `wait` or `hide`. With `every` the frames repeat from the start, for a sequence the game shows until it is stopped (GitHub issue 379). How long the sequence is, is the theme's to say |
| `[[frame]]` | Its pictures in order: `art`, `size`, `at` (placed as a `pic` line places its art), and `from` and `to`, the frames of the body showing `sprite` it shows for (or of a repeat of `every` frames on the look's clock). Optional `transform = [a, b, c, d, e, f]`: a squash or a lean about the picture's foot, as `transform=` in [theme.md](theme.md) |
| `over` | Drawn over the body (a `#+ also` line), not in its place (a `timed` line) |
| `every` | A repeat of this many frames on the look's clock, or with `play` counted from the sequence's start |
| `after`, `wait`, `hide` | As a `timed` line has them ([theme.md](theme.md)): only after that picture, only once shown that long, the pose holds something |
| `figure`, `on`, `depth` | While one of the actor's figure's inputs `on` holds, the figure draws at its actor's depth plus `depth`: a `#+ sprite_depth` line in the figure's block |
| `verdict` | The person's approval after its clip: a verdict's id (the verdict type, GitHub issue 209) |

## Its lines

`gp theme build` makes a behaviour's lines (`behaviour::lines`): one `timed` line a frame, or with `over` one `#+ also` line a frame. With `play` it is one `#+ play` line a frame. The build plan places them with an entry `behaviour NAME` ([theme-build.md](theme-build.md)); one no entry names goes after the last behaviour, else after the last figure. A note above them is its actor's, as a figure's is. Its depth is a `#+ sprite_depth` line made with the figure's own, after them (`actor::figure_lines_with`). `gp theme build --take` finds a behaviour's lines in art.txt by their text and refuses a cut where they are apart or not the ones it makes.

## Its approval

A behaviour is approved by the person after its clip, as a verdict naming the clip, its frames and the record's hash (`behaviour::hash`: the sha256 of the record's text with no verdict, so approving it changes no hash). The record keeps only the verdict's id, in `verdict`. A change to the record makes a new hash, so a verdict whose hash is not the record's no longer holds: the behaviour is "changed since approved" and its clip waits for the person again (`behaviour::approval`). Until gp reads the verdict record (issue 209), a verdict named holds as given; `behaviour::hash` gives each record's hash for the verdict to name.
