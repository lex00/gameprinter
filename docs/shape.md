# The shape of gp, as built

This page says what of GitHub issue 116's plan is built, what is frozen and what later landings will build on. The plan is thirteen landings toward one shape for gp's workflows. Its landing table lived in an issue comment and the issue's body is as of 2026-12-02, so this page is the one place that states the present.

Last verified on 2026-12-03 against main at `d6b01982`. The published gp (`$GP_HOME/bin/gp`) was the build of that commit, and every command below was run with it. The pose batch landed later the same day (`3ee243ba`, `7dd3ae4d`), and the sentence under the first table, the faults, the issues table, the freeze and the last section were read again against `7dd3ae4d`. The other tables were not: their line numbers are those of `d6b01982`. Each table says how its rows were checked. A claim that could not be checked says "not verified".

A game is GAME and a theme is THEME throughout. "The proving theme" is the one ROM theme the remake work of 2 and 3 December was done on.

## The shape decided

| Decision | Where it was decided |
|---|---|
| Every produced thing is an asset with a recipe and checks | Issue 116, section 3.2; the owner's answer 1 in the issue's first comment (2026-12-02) |
| A version is one content of an asset, by hash. A candidate is a version nobody chose | Issue 116, section 3.2 |
| An asset is stale when the version of one of its inputs moved | Issue 116, section 3.1; its comment of 2026-12-03, point 1 |
| A ladder is a list of stages, and a stage is a question over assets | Issue 116, section 3.2; `crates/gp-cli/src/ladder.rs` lines 1 to 10; [progress.md](progress.md#a-rom-themes-ladder) |
| A step is derived from state on each call. No flow remembers its position | The owner's answer 1; `ladder.rs` lines 7 to 9 |
| Truth is files in the games repo. gp's home holds an index | The owner's answer 3 |
| The task layer is built in gp on its own SQLite, with no outside engine | The owner's answer 2; issue 116, section 3.3 |
| The asset side comes first and the task tables last | Issue 116's second comment (2026-12-02); its comment of 2026-12-03, point 9 |

One of these is decided and not yet true on main. No index and no task table exists: rusqlite is linked by `gp-metrics` alone, and no crate named `gp-store` is in `crates/`. Approved pose records are read from, and written in, the theme's source folder since `3ee243ba` (see "Landed since").

Three defaults carried from issue 89 have no answer from the owner: the tools repo as one asset, the words run, step and event, and poses before hand-ins.

## The thirteen landings

Each row was checked by running the command's help with the published gp, by reading the module named, and by `git log` on that file.

| # | Landing | State | Evidence |
|---|---|---|---|
| 1 | `gp theme catalogue` | Built | `gp theme catalogue --help` prints its usage. `crates/gp-cli/src/theme_catalogue.rs`, first commit `46601a77` |
| 2 | The ladder, `gp progress GAME/THEME` | Built, with other stages than the plan's T1 to T8 | `gp progress GAME/THEME` on the proving theme printed 12 stages, 8 done and 4 "not measured yet" (Sound, In the game, Played, Published). `crates/gp-cli/src/ladder.rs` and `theme_ladder.rs` (the stage list is at line 842), commit `1387e537`. `--next` works. `steps.rs` line 729 adds each theme's step to `gp loop steps` |
| 3 | Reports as data, `gp report` | Not started | `gp report --help`: unrecognized subcommand. No `gp-report` format word in `crates/` |
| 4 | `gp theme remake` with a remake record | Partly, under another name | The page's routes exist: `POST api/poses/remake` and `GET api/poses/remake/ID` in `crates/gp-cli/src/mechanic/server.rs` (lines 3577 to 3701, struct `Remake` at 3581), commit `6cc1f824`. `gp theme remake --help`: unrecognized subcommand. No remake record type is in `gp-mcp` |
| 5 | `gp theme check grade` and measured style checks | Not started | `gp theme check --help` has no `grade`. The ladder's stage 10 says no check is graded (`theme_ladder.rs` line 859) |
| 6 | One recipe type, `gp theme build --check` | Not started | `gp theme recipe --help` and `gp theme build --help`: unrecognized subcommand. The two types are still apart: `pose::ApprovedRecipe` (`crates/gp-mcp/src/pose.rs` line 752) and `element::Record` (`crates/gp-mcp/src/element.rs` line 36) |
| 7 | The `paint` step | Not started | `element::Step` (`element.rs` line 609) has eleven operations: key, cut, scale, flip, lean, pad, fit_box, recolor, compose, tile, script. None is paint |
| 8 | Theme look locks | Not started | `approved.rs` line 43 documents `look` as `game`, the game's own pictures. Whether another value is ever written: not verified |
| 9 | The store, crate `gp-store` | Not started | No such crate. `gp store --help` is the content-addressed evidence store, and its `reindex` reads the recordings log |
| 10 | The port's ladder on `ladder.rs` | Not started | `progress.rs` still has its nine stages (`VERSION` is `progress 2`) and `next.rs` its stages 0 to 12 (`stage_name`, line 594; `VERSION` is `next 3`). Neither uses `ladder.rs`: its only users are `theme_ladder.rs`, `steps.rs` and `progress.rs` line 1598 |
| 11 | Journeys as ladders; four flow commands removed | Not started | `gp theme --help` lists `character`, `scenery`, `steps` and `cast`. `journeys.rs` still makes the copies' steps |
| 12 | Task tables under the runner, the gates and the train | Not started | See "Frozen until landing 12" |
| 13 | `gp theme trial` and sound roles with recipes | Not started | `gp theme trial --help`: unrecognized subcommand. The ladder's stage 9 says no sound has a record (`theme_ladder.rs` line 854) |

The ladder's twelve stages are Catalogue, Look, Characters, Recipes, Items, Building blocks, Stale, Rebuilds, Sound, In the game, Played and Published. Look, Characters and Recipes also say "not measured yet" when the theme has no run folder (`theme_ladder.rs` lines 237, 323 and 385).

## Built since, outside the plan

These five were not in the landing table. Each fits the shape: a decision is a verdict kept as data, a proof is a kept check result, and a recipe's steps must run on any sample.

| What | Command | Commit | Described in |
|---|---|---|---|
| A keep decision for an adopted element, as a `[kept]` table in its record | `gp theme element keep` | `c5b8de13` | [formats/element.md](formats/element.md), "Kept as shipped" |
| A keep decision for an approved pose, with what it was decided against | `gp theme pose keep` (`--at` is another name of `--date` since `43100f53`) | `0dbc9be6` | [theme-kit.md](theme-kit.md#a-pose-kept-as-approved) |
| A script step in a record (`2ec4cd61`) and the kept proof of a run of it | `gp theme element check --run-scripts` | `909940fc` | [formats/element.md](formats/element.md#a-script-records-proof) |
| A `cut` of every object, `objects = "all"` | a field of the record's cut step | `11784806` | [formats/element.md](formats/element.md), "A `cut` of every object" |
| An item made on a model from its record and approved into the theme | `gp theme element generate`, `candidates`, `approve` | `05e44815` | [formats/element.md](formats/element.md), "Generating and approving" |

Commit `2c7da3ef` (issue 124) made the check name a record whose pose picked another picture. It is the input rule of the shape, applied to one edge.

## File formats later landings build on

"Refuses unknown fields" was read from the type's serde attributes. The dates are `git log -3 --format=%cs` on the file that defines the type. Where the type's own lines were followed with `git log -L`, that date is given too. Stability is my reading of those dates: steady means the type has not changed for a week or more, moving means it changed on 2 or 3 December, new means its file has one commit.

| Format | Defined | Documented | Refuses unknown fields | Version field | Last changes | Stability |
|---|---|---|---|---|---|---|
| Element record, `SRC/elements/ID.toml` | `crates/gp-mcp/src/element.rs:36` (`Record`) | [formats/element.md](formats/element.md) | Yes, on every table and step | None | 12-03, 12-02, 12-02 (10 commits since 12-02) | moving |
| Element proof, `SRC/elements/proved/ID.jsonl` | `crates/gp-cli/src/theme_proof.rs:49` (`Line`) | [formats/element.md](formats/element.md#a-script-records-proof) | No | Yes: each line's `format` is `gp-element-proof 1`, and a last line with another word is refused (line 155) | 12-02 | new |
| Pose record, `RUN/poses/CELL.toml` | `crates/gp-mcp/src/pose.rs:73` (`Record`) | [theme-kit.md](theme-kit.md), "An approved pose's recipe" | No on the record and its recipe. Yes on the `[kept]` decision (`Decision`, line 171) | None | 12-03, 12-02, 12-02 | moving |
| Candidates lines, `poses/CELL.candidates.jsonl` and `elements/ID.candidates.jsonl` | `pose.rs:1477` and `element.rs:1503` (both `Candidate`) | [theme-kit.md](theme-kit.md), "Pruning old candidates" and the recipe section; [formats/element.md](formats/element.md), "Candidates" | No | None. Each line has `gp`, the tool's version when the call was made | pose's type: 12-02, 12-02, 11-29. Element's file: as above | moving |
| The run's ledger, `RUN/ledger.jsonl` | `crates/gp-cli/src/theme_generate.rs:1446` (`Entry`) | [theme-kit.md](theme-kit.md), "The run folder" | No. A line that does not parse is left out with a word on stderr (line 1528) | None | file: 12-02, 12-02, 12-02. The type: 11-12 | steady |
| The catalogue's `--json` | `crates/gp-cli/src/theme_catalogue.rs:384` (`Report`) and `:250` (`Row`) | [theme-kit.md](theme-kit.md#catalogue) | No. The ladder reads a subset of it (`theme_ladder.rs:108`, `Cat`) | None | 12-03, 12-03, 12-02 (8 commits since 12-02) | moving |
| The ladder's `--json` | `crates/gp-cli/src/ladder.rs:156` (`Ladder`), `:56` (`Stage`) | [progress.md](progress.md#a-rom-themes-ladder) | No | None on the ladder. `--next --json` carries next's `version`, `next 3` | 12-02 | new |
| A card, `$GP_HOME/work/asks/ID.json` | No type. Built as JSON in `crates/gp-mcp/src/asks.rs:1072` and changed through `update` (line 135) | The table at the top of `asks.rs`; [loop.md](loop.md), "How the quest log is locked" and "The runner runs a yes" | No type, so nothing is refused | None | file: 12-03, 12-02, 12-02. The first fields: 11-25 | moving |
| The gates' `steps.jsonl` | Tool gate: `crates/gp-cli/src/tool_gate.rs:125` (`Steps`), the line at 153. Model gate: `crates/gp-cli/src/gate.rs:391` | [gate.md](gate.md), "Timed steps" and "Timings" | No type | None | files: 12-03, 12-03, 12-03. The tool gate's line: 11-13 | steady |

One of the nine has a version. A reader of any other cannot tell an old file from a new one except by a missing field.

## Frozen until landing 12

Landing 12 puts task tables (run, event, claim, ask) under these parts. Until then they change only for the fixes the freeze names.

The gate files. `gp tool gate` (`crates/gp-cli/src/tool_gate.rs`) lands a patch to gameprinter: it applies the patch in a worktree, compiles under the machine's build lock, runs `just check` and the tests as two lanes, then commits, moves the branch and publishes the build. `gp model gate` (`gate.rs`) lands a patch to a game: it scores the corpus before and after and lands when no clip got worse. `gate_hold.rs` writes who holds each lock and watches a run so that an orphaned or idle gate lets go. `gate_queue.rs` is the line in front of a lock. All of it is in [gate.md](gate.md).

The lock files. A gate home has `gate.lock` for the model gate and `tool.lock` for the tool gate, each with a holder file beside it ([gate.md](gate.md), "The locks"). `$GP_HOME/work/build.lock` lets one build compile at a time (`tool_gate.rs` line 611). A game's quest log, `queue.json`, changes only under `queue.json.lock`. A card changes under `ID.lock`, and a worker's record under `ID.json.lock` ([loop.md](loop.md), "How the quest log is locked"). Each lock is a file with a flock. The files are the source of truth for who holds what.

Cards. A card is `$GP_HOME/work/asks/ID.json`, written when `gp_run` refuses a command for want of the person's yes. The page shows it with YES and NO. Its states are open, yes, no, running and used. It keeps its own copy of its patch as `ID.patch`. The code is `crates/gp-mcp/src/asks.rs`, and the JSON has no type.

The runner. gp serve's runner (`crates/gp-cli/src/serve/runner.rs`, 9,000 lines) reads the open steps every 5 seconds and starts a worker on each open step whose `who` is the agent, up to the limit in `loop.toml`. It also runs a card's command on the person's YES. It is in [loop.md](loop.md), "The runner" and "The runner runs a yes".

The two kept-scan stores. The model gate keeps the tip's package scan in `scans/` in its home under `ScanKey` (`gate.rs` line 713), the newest 32 ([gate.md](gate.md), "The tip's scan is kept"). It keeps the hook's scan of the patched tree in `scans/folders` under `FolderKey` (`crates/gp-cli/src/package/kept.rs` line 61), the newest 16 ([gate.md](gate.md), "The patched tree is scanned once"). Each has its own key and its own file format. Issue 116's comment of 2026-12-03, point 8, says both move into landing 12's tables.

## Known faults and name clashes

Each was checked on main on 2026-12-03 unless it says otherwise.

- `gp loop steps` and the ladder give two answers for a finished theme. For the proving theme `gp progress GAME/THEME --next` said every measured stage is done, and `theme_ladder::answer` (line 935) gives no step then. `gp loop steps --json` still listed a step with `journey` `theme` for the person's copy of the same theme under `$GP_HOME/work/themes`, asking the person to say its style. That step comes from `journeys.rs`, which `steps.rs` reads after the ladders (line 735) and which knows nothing of the ladder. Landing 11 removes it. No issue is filed. Read again at `7dd3ae4d`: `gp loop steps --json` listed five open steps and none had `journey` `theme`, so the second answer was not seen that time; why was not looked into.
- `gp theme paint` paints placeholder art for a model from its roles. Landing 7's `paint` is a step of a record. The names clash.
- `gp store` is the evidence store of recordings. Landing 9's store is an index of assets, and its `gp store reindex` would clash with the `reindex` that exists.
- `gp theme character`, `scenery`, `steps` and `cast` still exist, each with a state file of its own (`RUN/characters/NAME/state.json` for the first). Landing 11 removes them.
- Eight of the nine formats above have no version field.
- Seven append sites outside theme and pose code still write a line with `writeln!`, which is not held to one write call: `author.rs:691`, `mechanic/session.rs:611`, `mechanic/demo.rs:308`, `serve/background.rs:804` and `:1301`, `serve/tell.rs:177`, `theme_serve.rs:549` (lines of `d6b01982`). The ledger's own line is one write since `8ecaa4ed`. Issue 118.
- The runner does not know a worker that cannot sign in. A worker whose Claude login had expired ended in 11 s with exit 1, was tried again, and each failure filed a row of trouble, the next one about the row before: four such rows were open on 2026-12-03. Seen in `$GP_HOME/work/loop/runs.jsonl` and the workers' logs.
- `hints.rs` still prints a port's hint under `gp progress GAME/THEME`, naming a step of 20. Landing 10 removes the hints.

Open issues, and what takes each. Where the issue names no landing, the line is my reading. Issues 126, 129 and 132 were closed on 2026-12-03 and are left out.

| Issue | What it is | Taken by |
|---|---|---|
| 123 | A remake's check passed two pictures the owner refused | Landing 5, as its first cases (issue 116's comment of 2026-12-03) |
| 125 | A row that asks with a clip and no talk turn does not show to the person | Its small part is done (`8ecaa4ed`). The rest with landing 12's asks |
| 118 | A ledger line read half written | The ledger's write is done (`8ecaa4ed`). Open for the seven other append sites; the event log of landing 12 replaces the file |
| 128 | Pictures cut from a pose are rebuilt by hand after a new approval | `gp theme element repoint` is built (`3ee243ba`). The rebuild with a yes on old against new is left to landing 4 |
| 131 | A tool landing under 90 s | No landing. Not planned |
| 133 | Script records hold no Python or library versions | Landing 6, with the one recipe type (my reading) |
| 134 | Records fitted to the shipped picture, and poses pinned with unknown recipes | Theme content in the games repo. Landing 5's graded checks would be what names such a record (my reading) |

## The freeze

Development stops before landing 4 so that the next landing starts from a state that is known. The remake work of 2 and 3 December added commands and record fields in two days. The freeze is the time to land what is in flight, close the faults that would be built on, and make this page true.

The line. The freeze ends when all ten hold:

1. The pose patches are landed; issue 129 is closed; issue 128 is closed or says what moves to landing 4.
2. The pose drift check on the proving theme reads no difference.
3. The games repo's history rewrite is done; its LFS check and GitHub check are green at the new tip.
4. `gp progress` on the proving theme reads from the source and shows every measured stage done.
5. Issue 132 is closed with its test.
6. Issue 118: the ledger's line is one write call, with a test.
7. Issue 126 is closed.
8. `gp loop health` has no problem or trouble line; issue 125's small part is done.
9. Both repos' GitHub checks are green at the tip.
10. This page exists and is true.

Allowed during the freeze: bug fixes with a test, docs, and theme content in the games repo.

Not allowed: new commands, new record fields, and changes to the gate files, the card JSON, the lock files or the runner beyond the fixes named above.

Where the line stood at the end of 2026-12-03, read with the published gp built from `7dd3ae4d`.

| Line | State | Read how |
|---|---|---|
| 1 | Holds | `3ee243ba` and `7dd3ae4d` are on main. Issue 129 is closed with its evidence, and issue 128 says what moves to landing 4 |
| 2 | Holds | `gp theme pose drift` on the proving theme exits 0 and prints "no difference" |
| 3 | Holds | No path of the 157 removed pictures is in a commit reachable from the games repo's main. `git lfs fsck` is clean. GitHub's check is green at the games repo's tip, four commits after the rewrite |
| 4 | Holds | `gp progress` on the proving theme: 12 stages, 8 done, 0 not done, 4 not measured yet, and the counts are the same with the home's run folder moved aside |
| 5 | Holds | Issue 132 is closed (`fd313017`) |
| 6 | Holds | `8ecaa4ed`, with its test |
| 7 | Holds | Issue 126 is closed (`2ca6cff3`) |
| 8 | Holds but for one row | `gp loop health` prints no PROBLEM line and one TROUBLE line of one row. That row was parked by the owner on 2026-12-01 against issue 43 and is theirs to close. Four other rows were closed with their causes: three by the workers' expired login (issue 135), which only the owner can renew, and one by a failed check that `7980e9b4` mended. Issue 125's small part is done |
| 9 | Holds | GitHub's check is green on the tools repo at `7980e9b4` and on the games repo at its tip. It failed once on the way, at `9056ccca`, where a test overflowed its stack building gp's command tree on Linux; `7980e9b4` is the fix |
| 10 | Holds as far as it was read | See the first paragraph for what was read again |

## Landed since

The pose batch landed on 2026-12-03 as `3ee243ba`, and `7dd3ae4d` changed what its drift check counts. Read on main at `7dd3ae4d` and run on the proving theme.

- Approved pose records are read from the theme's source folder in the games repo (`GAME/themes/THEME-src/pose-run`) by the ladder, the catalogue, the recipe check and the pose editor (`theme_catalogue::run_of`). The home's run folder is working space: candidates, sheets and poses not approved yet. A home with no run folder is made from the source when a pose is opened.
- `gp theme pose keep --write` and `recipe-fill --write` write the record in the source and leave a patch for a model gate. Each was run once on the proving theme and landed that way.
- `gp theme pose drift` says what differs between the two places and exits 1 when a record, a picture a record names or a whole file does. Kept pictures that no pose record names are listed apart and are no difference.
- `gp theme pose land --write` carries the ledger, the plan and the sheets file into the source, with a patch. Run once.
- `gp theme pose refs` makes a pose's original and outline from the ROM and proves each against the sha256 its record names. Neither kind is kept in the source.
- A pose is made again from a home made fresh from the source since `447c31d5`. Before it the enhance run failed there on the prompt files of the older sheet calls, which only the home that ran them holds. Shown once on the proving theme: the home's run folder moved aside, the home made from the source, one pose's original and outline made from the ROM, and one paid call with the approved picture's key and references. Still not possible in a fresh home: APPROVE, which pastes into a sheet that is not there, and `gp theme fit`. `poses/enhance.json` names the maker's folders by whole paths, so another machine's home is not covered.
- `gp theme element repoint` names, and with `--write` moves, an element record's pose input to the pose's present pick. `--write` was not run on real data: nothing there was stale.
- [theme-kit.md](theme-kit.md) has the section "Where a pose's record lives".

Not read again after the landing: the pose record's row in the formats table, whose path and dates are those of `d6b01982`.
