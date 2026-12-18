# Capture: clips the code chooses

Capturing a game's presentation (`gp sprites capture`, `gp sound capture`) is [capture-presentation.md](capture-presentation.md).

`gp capture dense` and `gp capture carry` came from game-printer's capture runs (`gp serve`'s capture loop). gameprinter has no capture runs until wave 7 of the port brings them back, so for now each reads a game's package folder: its scored ROM (found in `$GP_ROM_DIR` by hash, or `--rom`), `mapping.toml`, and the starts of its clips (its corpus plan, else `clips.toml`), each run on the original once. `crates/gp-cli/src/capture/mod.rs` (`Inputs`) is the one place a capture run will plug in.

## Dense clips

```sh
gp capture dense games/donkey-kong --budget 4000 --seed 1 --into /tmp/dk-dense
```

A few short clips that each run much more of the original's code (docs/research/dense-clips.md). From each start, a coverage-guided search mutates press sequences on gp-explore's loop and keeps one when it reaches a feature no kept one has: a CPU address run, a branch way, a mapped measure's value bucket, an enemy slot's kind and state. Greedy set cover, a clip's price its frames, picks `--keep`, and the first `--write` of its order are written into `--into` (default `$GP_HOME/work/dense/GAME-dense-SEED`) as a clip set: `clips.toml` with `dense` recipes (their presses, start and coverage hash) beside the start presses files, and `dense.json`, the report (what the game's own clips cover, what the search's first 1, 3, 5 ... clips cover). The game read from is unchanged. The same seed, ROM and game give the same clips for any `--jobs`.

`--no-search` leaves out the search. The recording windows (`tas`) read a capture run's recordings, which a game's package doesn't hold, so they are left out.

`--pick FILE` picks from a prune instead of searching (`gp capture prune`'s `prune-SET.json`, below): the fewest of its clips, at most `--keep`, that catch every mutant some clip catches, a clip's price its frames. With `--write-set DIR` the picked clips are added to the corpus plan in DIR: their start and presses files copied into its `inputs/` as `ID.start.presses` and `ID.presses`, their `[[clip]]` appended and the recipe-set hash made again; a clip DIR has already is refused and nothing is written. `gp capture dense GAME --repick` picks again over every prune the run GAME keeps, each clip as SET/ID, into `$GP_HOME/work/capture/GAME/picked.json`.

## Carry

```sh
gp capture carry games/donkey-kong [--every 60]
```

What the game's clip starts can't carry into the rebuilt game (`gp_interp::carry`): every loaded object a start can't carry and why, grouped by cause, with the starts each gap alone holds back. `--every N` also samples, through each start's presses from power-on, every Nth polled frame in play with the player on the ground. It needs the model's lifted assets (`--assets`, default `$GP_HOME/work/assets/<model.source>`). `--write` (into a capture run's `starts.json`) waits for wave 7.

## The run commands

game-printer's capture loop kept a run per model (`$GP_HOME/capture/RUN`: a copy of the model, its stages' outputs, an event log, a background queue). In gameprinter a run is a game of the games checkout, and `gp serve` keeps its background work, the agents' record and the working copy in `$GP_HOME/work/serve/GAME/` (docs/mechanic-page.md). These commands work on that, on NES and arcade games alike (crates/gp-cli/src/capture/run.rs):

| Command | What |
|---|---|
| `gp capture list` | Every run, with the background work's round and state, as game-printer's printed them |
| `gp capture background RUN` | The queue's state; `--steps N` scores the next N active clips not scored on the model as it stands here in the foreground and keeps each in the run's state; `--workers`, `--agents` and `--rescore-all` change what the run keeps; `--start` and `--stop` ask the running `gp serve` (`--server`, default `$GP_SERVE_URL` or http://127.0.0.1:7710), which starts every queue paused; `--history` prints the refine rounds |
| `gp capture events RUN [--after N]` | The run's events from the running `gp serve`, one JSON object a line |
| `gp capture schema` | The event format's JSON Schema, as game-printer's |

Four were folded into the command that already does their job, with that command's output:

| Old command | Is now |
|---|---|
| `gp capture fidelity RUN` | `gp corpus score games/RUN --run RUN`: every clip made again from the ROM and played through the model, with the fidelity line and record |
| `gp capture regenerate --template DIR --run RUN` | `gp corpus score DIR --run RUN` |
| `gp capture impact RUN --reuse FILE` | `gp corpus score games/RUN --run RUN --reuse FILE --impact`: what changed since that score and the clips it would score again ([landing.md](landing.md), "Affected clips"), scoring none. game-printer's took two git revisions of gp's own code; a score's fingerprint now says what changed |
| `gp capture verify RUN` | `gp corpus verify games/RUN --run RUN` |

## Capture runs

A run is a game of the games checkout (above). Its stage loop is `gp serve`'s background work on it, and its clip makers write clip sets the run keeps in `$GP_HOME/work/capture/RUN/` (crates/gp-cli/src/capture/runs.rs). Each set is a folder a corpus tool reads as the game: the game's model, mapping and hooks copied in, a corpus plan of the set's clips with the game's target, and each distinct start in `inputs/start-K.presses`. So `gp corpus score $GP_HOME/work/capture/RUN/SET --run R` scores a set on the game's model as it scores the game's own corpus. The game's own folder is never written.

| Command | What |
|---|---|
| `gp capture start RUN` | Turns the run's background queue on in the running `gp serve` (`gp capture background RUN --start`) |
| `gp capture watch RUN [--after N] [--seconds S]` | The run's events as they come from `gp serve`, one JSON object a line, asked every two seconds; then the run's sets and prunes |
| `gp capture grid RUN [--hold 30] [--frames 120]` | From each of the game's clip starts, a clip with nothing pressed and one with each play button alone held for `--hold` frames: set `grid` |
| `gp capture generate RUN [--seed 1] [--count 20]` | Seeded presses from the game's clip starts, play buttons and none held 4 to 30 frames at a time: set `generate-SEED`. The same seed gives the same clips |
| `gp capture steer RUN --rom ROM [--target T]` | Code-steered clips (docs/research/code-steered-clips.md): `gp explore`'s search toward the targets, by default the routines no start ran, its kept clips as set `steer-SEED` |
| `gp capture prune RUN --mutants FILE [--set SET]` | Each mutant of FILE (`gp model mutants`) scored on the set (default the game's own corpus) with `gp corpus score --model M --reuse REAL`: which clips catch which mutants, by kind, the uncaught ones, and the fewest clips that catch every mutant some clip catches, kept as `prune-SET.json` |

game-printer's `resume`, `input` and `stages` (lift, record, track, derive run as rounds on a copy of the model, answered through inputs) and `corpus` aren't brought over: `gp serve`'s background work and `gp corpus` do the scoring and refining.

`gp capture steer`'s press search is gp-explore's `drive` with a `Toward`-like plan, the one `gp explore --target` runs.
