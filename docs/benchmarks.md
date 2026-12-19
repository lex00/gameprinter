# Benchmarks

`gp bench` times the whole pipeline on a baseline: recording, replay, seeks and trace reads, and how much the recording stores. Its numbers go to this run's record as metrics ([run manifests](formats/run-manifest.md)).

## gp bench

```sh
gp bench baselines/gp-testrom                          # the built-in test ROM, no ROM file needed
gp bench --rom ~/roms/nes/my-game.nes my-baselines/    # a baseline folder of your own
gp bench my-baselines/tapper                           # an arcade baseline: the romset is found in $GP_ROM_DIR
```

For each baseline, `gp bench` records the scripted run into a temporary store (never `$GP_STORE`). The recording keeps its frame trace and event stream, as `gp record` does by default. The replay that follows starts at power-on and checks every frame against the recording. Then come up to `--seeks` seeks (8 by default) to the last frame before a checkpoint, plus one to the recording's last frame: a restore and 59 frames of replay, the most a seek costs. Each one is checked against the recorded state, and the same frame is read from the trace.

| Metric | Unit | What |
|---|---|---|
| `<prefix>.record.fps` | frames/s | Recording, with trace and events |
| `<prefix>.replay.fps` | frames/s | Replaying from power-on, with every check |
| `<prefix>.seek.max_ms`, `<prefix>.seek.mean_ms` | ms | Opening the recording at a frame: restore and replay |
| `<prefix>.trace.read.max_ms` | ms | Reading one frame's state from the trace, checked against its hash |
| `<prefix>.record.bytes` | bytes | Every object of the recording |
| `<prefix>.store.bytes_per_minute` | bytes | The same per recorded minute, at 60.0988 frames a second on the NES and 30 on an arcade board |

`<prefix>` is `bench.<source>.<baseline>`, where `<source>` is the baseline's `source` and `<baseline>` its file name, as in `bench.gp-testrom.buttons.replay.fps`. It exits 1 if a replay or seek doesn't reach the recorded state, and 2 if every baseline was skipped for want of a ROM.

A baseline is the `gp baseline check` format: `source`, `sha256`, `frames` and `holds`. When its `sha256` is an arcade romset's identity (the romset given with `--rom`, or one in `$GP_ROM_DIR`), its holds name the board's buttons (`coin`, `start1`, `right`, `left`, `down`, `up`, `tap`) and it is recorded, replayed and sought on gp-arcade. Its `frame_hashes` and `lag_frames` are read but not checked here; `gp baseline check` checks them on the NES.

## From game-printer

`gp bench` came from game-printer on 2026-11-12. On `baselines/gp-testrom` and on a Donkey Kong baseline made from corpus clip `dk.walk.001` (its presses from power-on, 4,933 frames), the old binary and this one recorded the same bytes (2,280,094 and 3,037,625) and both replayed and sought cleanly. On a Tapper baseline made from `tapper.score.001` (719 frames), a debug build recorded at about 870 frames a second and replayed at about 1,200, with a slowest seek of 44 ms and 3.9 MB stored, 9.8 MB per recorded minute.

What it left behind:

- `--video` is refused: it wrote each recording as a video with `gp video`, and gameprinter's bench doesn't call `gp video` yet.
- game-printer's budgets (`budgets.toml`, held by `just check` on the test ROM and Moss Hop) and its criterion micro-benchmarks didn't come with it.

## gp bench clips, scratch and report

These grade the ROM-only tools on a game whose answer key is known. game-printer ran them on Moss Hop, its own homebrew, through its capture-run loop and against a ground truth written from Moss Hop's source. gameprinter runs them on a game package over its corpus, with the package's hand-written model and state mapping as the answer key. Each game's bench file is its own `bench.toml`, in its folder of the games checkout (the tool knows no game by name, so this repo holds none but the test game's, below; `gp bench clips GAME` reads `GAME/bench.toml`); its paths are under the games checkout (`$GP_GAMES_DIR`, else `../games` beside the repo, or `--root`). `[bench] template` is the game's folder, which the bench copies; `[bench] corpus`, when given, is a folder whose files are laid over that copy, for a template that has no corpus of its own. A copy with no package.toml (a template names its ROM in template.toml) gets one with a scored ROM entry: the ROM's hash, the manifest's source and its `[recipe] asset_map`, read from the template's own place. Each bench runs its tools in a home of its own (`$GP_HOME/work/bench/GAME`, or `--work`) with a copy of the ROM, and writes `report.json` there. `gp bench clips` copies in, too, every other set the game's package.toml names that the person's ROM folder holds, so clips on another set score there; a set the folder doesn't hold is named in a line of the report (`sets_left_out`), and its clips are left out of the bench's copy of the corpus. Only crates/gp-cli/src/bench_grade.rs reads the answer key.

`gp bench clips GAME` runs these stages:

| game-printer's stage | Here |
|---|---|
| The run: `capture start`, `grid --mode batch`, `generate --start`, `background` | `gp corpus score` on a copy of the package: every clip made again from the ROM and scored on the hand-written model |
| The code matrix: `clips matrix --labels rom`, once per seed | `gp corpus reduce` (the untaken branch ways, the clips any cover needs) and `gp capture dense --seed S` for each of the bench file's seeds |
| The grid: `capture grid --code` and `--drive N` | The dense clips of each seed |
| A wrong model | The corpus scored on the model with the bench file's `[wrong_model]` change, `--reuse` of the real score |
| Mutants: `capture prune --mutants` | `gp model mutants`' mutants, each scored on the corpus with `gp corpus score --model M --reuse --stop-at-worse` (a clip the real model played exactly stops at its first split, and the pass starts no more clips after its first worse one). At most 20 are scored, spread over the kinds and over each kind's list; the bench file's `[bench] mutants = N` sets another cap, `mutants = "all"` scores every one made, and `--mutants N` (or `--mutants all`) wins over both. Only the ones scored are made and written to the work folder's mutants.toml, and the report says how many the model has (`made`), how many were scored (`chosen`), where the cap came from and how many presentation mutants were left out (`presentation_left_out`) |

The cap is there because a model with large tables has a mutant for every number in them, each scored on the whole corpus: a 40,000-line model once made millions and wrote a mutants file of 3.4 GB. Each scored mutant takes a minute or more on a large model, so the default of 20 ends within the hour.

No mutant is made on a path gp-model's classify calls presentation: a level's `present`, an entity's `sprite` and `board_sprite`. The bench compares state and never the picture, so such a mutant can never be caught and its pass is spent for nothing. `gp model mutants` leaves them out too and says how many.

A mutant is caught when a clip scores worse on it than on the real model: exact before and not now, a higher score, fewer frames together per thousand, or a clip that can't be made. A pass stops at the first finished clip that is worse by that rule (`gp corpus score --stop-at-worse`; a clip that couldn't be scored doesn't stop it, as its second try may score it): the clips not started get a `not_scored` row, which is no clip's catch, so the caught set is the same as a whole pass's. The clips already running when the first worse one finishes run to their end. `[bench] catches = true` scores every pass whole and keeps `catches_by_clip`, which clips caught which mutants; without it that table is null. The report's `stopped_passes` counts the passes that stopped.

Every row of `gp corpus score` has `seconds`, that clip's run in this score (a clip kept from the `--reuse` file keeps the earlier row's), and the bench's report has `pass_seconds`, each mutant's pass and its clips' seconds, for telling where a pass's time goes. A record written to a template's evidence/ leaves the seconds out, so the same score writes the same record.

The headline estimates the share of the made mutants the corpus catches from the scored ones: each kind's caught share weighted by that kind's share of the made (kind k weighs made_k / made, over the kinds scored), with a 95% Wilson interval at the stratified sample's effective size, 1 / sum of w_k^2 / scored_k. With one kind, or every kind scored in proportion, that is the plain Wilson interval of caught of scored (12 of 20 gives 38.7% to 78.1%). Each kind's row has its own made count and interval. The report's `mutants.estimate` holds the share and the interval. The measures table keeps game-printer's rows. Elements found, unreachable directions told apart and inputs found need a ground truth written from the game's source, which Donkey Kong and Tapper don't have, so those rows say so.

### Moss Hop

The test game's clips bench runs in this repo, with no ported game and no ROM but the one built from source:

```sh
just mosshop
gp bench clips games/mosshop/bench.toml --root . --json
```

Its template has no corpus, so the bench file's `[bench] corpus` is `games/mosshop/corpus`: each baseline's presses (`baselines/mosshop`) as a clip from frame 8, made with `gp input-log generate --baseline` and `gp clip presses --log --start 8`. The bench file keeps the dense search small (`dense_budget = 40`, `dense_keep = 4`) and scores every mutant made (`mutants = "all"`). Moss Hop's model has no `[stages] counter`, so `gp corpus reduce` counts it as one stage. On 2026-12-18 a dev build ran it in 100 s: 71 mutants made, none left out, 52 caught, an estimated 73.2% (95% interval 61.9% to 82.1%). The same bench with `catches = true` took 92 s and caught the same 52. Its 8 clips all run at once, so a pass that stops at its first worse clip has no clips left to skip.

`crates/gp-cli/tests/bench_clips_mosshop.rs`, in `just test`'s slow lane (GP_SLOW_TESTS=1), runs it both ways with `--mutants 6` (about 35 s) and holds that it finishes, its 8 clips exact, and the caught sets the same.

`gp bench scratch GAME` starts from a model holding only its header, in a sealed folder holding the ROM, the asset map and the package's corpus (template.toml, corpus.toml, inputs/) but no model, mapping or hooks, under `sandbox-exec` on macOS:

| Stage | game-printer | Here |
|---|---|---|
| 0. Static harvest | The bench file's `static_command` | The same (Donkey Kong's and Tapper's: `gp model static {rom} --model {model}`, which writes the stage's mapping.toml too, with the addresses the harvest names); `gp model derive` and source or labels files refused |
| 1. Clip generation | The capture run and `clips matrix` (game-printer's) | `gp capture dense` on the stage's package |
| 2. Trace harvest | `gp model propose` on the run's recordings | `gp model propose` on recordings of the first `recordings` corpus clips (`gp clip log`, then `gp record`) |
| 3. Refinement | `gp solve --check` and `gp model refine --lockstep` on each baseline | Rounds of `gp solve --check` and `gp model refine --lockstep` on the corpus |

Exact play is the corpus scored on the stage's model by the grader (frames together and clips exact, through the real package so its hooks build), in place of the baselines through `gp interp compare`. The system order and tile kinds are graded by behaviour on the same scores: two models play the same when every clip's model curve is the same. `--self-test` and `--scramble` are game-printer's checks of the grader and the seal.

Each stage tool runs as a gp call in the pass's own home, which the bench marks with a `bench.home` file so the runner check lets its writes through (docs/loop.md). An agent's shell check and a loop worker's shell check (docs/mcp.md) leave those calls be too: a bench started from an agent's shell hands its variables (`CLAUDECODE`, `GP_STEP`) down to its tools, and under the bench's sandbox-exec the walk up the process table can't be counted on to find the gp that started them. A tool call that fails or is refused fails the bench: it still writes report.json, with `failed_tools` listing each call and the tool's last words, and exits 1 with those lines first. Before this, on 2026-11-28, every stage tool was refused by the runner check (exit 3) and the bench reported 0 of 6,442 facts found by tools and exited 0. An exit of 1 from `gp model refine --lockstep` is a finding, not a failure, and a tool the bench excludes is no failure either.

`gp bench report GAME` prints the last reports' tables and exits 2 when there is neither.
