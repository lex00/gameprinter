# The shape of gp, as built

This page says what of GitHub issue 116's plan is built, what is frozen and what later landings will build on. The plan is thirteen landings toward one shape for gp's workflows. Its landing table lived in an issue comment and the issue's body is as of 2026-12-02, so this page is the one place that states the present.

Last verified on 2026-12-03 against main at `0ea2c214`. The published gp (`$GP_HOME/bin/gp`) was the build of that commit, and every command below was run with it. Every table and every list was read again for this: each file was opened at the line cited, each commit and date was read from `git log`, each issue's state was read with `gh issue view`, and each command's help was printed. Four commands were run on the proving theme, and all four only read: `gp progress GAME/THEME` with and without `--next`, `gp theme pose drift`, `gp theme catalogue` and `gp loop steps --json`. `gp loop health` was run too. No command that writes and no paid call was run, so what an earlier reading saw by running one is repeated here and marked "not verified". The games repo's own history was not read: git was not run in the games checkout. In "Frozen until landing 12" the line numbers, the counts, the card's states and the docs headings were checked, and the sentences that say what each gate does are as gate.md (deleted on 2026-12-17, GitHub issue 195) has them and are not verified against the code. Each table says how its rows were checked.

A game is GAME and a theme is THEME throughout. "The proving theme" is the one ROM theme the remake work of 2 and 3 December was done on.

## The shape decided

Read in issue 116's body and its four comments. The comments' dates are UTC.

| Decision | Where it was decided |
|---|---|
| Every produced thing is an asset with a recipe and checks | Issue 116, sections 3.1 and 3.2; the owner's answer 1 in the issue's first comment (the answers are of 2026-12-02) |
| A version is one content of an asset, by hash. A candidate is a version nobody chose | Issue 116, section 3.2 |
| An asset is stale when the version of one of its inputs moved | Issue 116, section 3.1; its comment of 2026-12-03 16:46, point 1 |
| A ladder is a list of stages, and a stage is a question over assets | Issue 116, section 3.2; `crates/gp-theme-cli/src/ladder.rs` lines 1 to 10; [progress.md](progress.md#a-rom-themes-ladder) |
| A step is derived from state on each call. No flow remembers its position | The owner's answer 1; `ladder.rs` lines 7 to 9 |
| Truth is files in the games repo. gp's home holds an index | The owner's answer 3 |
| The task layer is built in gp on its own SQLite, with no outside engine | The owner's answer 2; issue 116, section 3.3 |
| The asset side comes first and the task tables last | Issue 116's second comment (2026-12-03 06:41); its comment of 2026-12-03 16:46, point 9 |

One of these is decided and not yet true on main. No index and no task table exists: rusqlite is linked by `gp-metrics` alone, and no crate named `gp-store` is in `crates/`. Approved pose records are read from, and written in, the theme's source folder since `3ee243ba` (see "Landed since").

Three defaults carried from issue 89 have no answer from the owner: the tools repo as one asset, the words run, step and event, and poses before hand-ins.

## The thirteen landings

Each row was checked by running the command's help with the published gp, by reading the module at the line named, and by `git log` on the commit.

| # | Landing | State | Evidence |
|---|---|---|---|
| 1 | `gp theme catalogue` | Built | `gp theme catalogue --help` prints its usage. `crates/gp-theme-cli/src/theme_catalogue.rs`, first commit `46601a77` |
| 2 | The ladder, `gp progress GAME/THEME` | Built, with other stages than the plan's T1 to T8 | `gp progress GAME/THEME` on the proving theme printed 12 stages, 8 done, 0 not done and 4 "not measured yet" (Sound, In the game, Played, Published). `crates/gp-theme-cli/src/ladder.rs` and `theme_ladder.rs` (the stage list, `STAGES`, is at line 28 and `ladder` builds it at line 880), commit `1387e537`. `--next` works. `steps.rs` line 732 adds each theme's step to `gp loop steps` |
| 3 | Reports as data, `gp report` | Not started | `gp report --help`: unrecognized subcommand. No `gp-report` format word in `crates/` |
| 4 | `gp theme remake` with a remake record | Partly, under another name | The page's routes exist: `POST api/poses/remake` and `GET api/poses/remake/ID` in `crates/gp-cli/src/mechanic/server.rs` (struct `Remake` at line 3696, `remake_show` at 3764, `remake_start` at 3831), commit `6cc1f824`. The server keeps a remake as `RUN/remakes/ID.json`. `gp theme remake --help`: unrecognized subcommand. No remake record type is in `gp-mcp` |
| 5 | `gp theme check grade` and measured style checks | Not started | `gp theme check --help` has no `grade`. The ladder's stage 10 says nothing tells which checks agree with the owner's picks (`theme_ladder.rs` line 899) |
| 6 | One recipe type, `gp theme build --check` | Not started | `gp theme recipe --help` and `gp theme build --help`: unrecognized subcommand. The two types are still apart: `pose::ApprovedRecipe` (`crates/gp-mcp/src/pose.rs` line 752) and `element::Record` (`crates/gp-theme-records/src/element.rs`) |
| 7 | The `paint` step | Not started | `element::Step` (`element.rs` line 609) has eleven operations: key, cut, scale, flip, lean, pad, fit_box, recolor, compose, tile, script. None is paint |
| 8 | Theme look locks | Not started | `crates/gp-cli/src/approved.rs` line 43 documents `look` as `game`, the game's own pictures, and the file's reader refuses any other value (line 102) |
| 9 | The store, crate `gp-store` | Not started | No such crate. `gp store --help` is the content-addressed evidence store, and its `reindex` reads the recordings log |
| 10 | The port's ladder on `ladder.rs` | Partly | The order of work is one file, `crates/gp-mcp/src/ladders.rs` (#286): the port's road that `next` walks (P0 to P12 and `stage_name` are gone; a stage's id is its rung's key, `VERSION` is `next 4`), `progress.rs`'s nine stages, the ROM theme's twelve, the copies' steps and each command's hint. Neither port ladder builds its stages with `ladder.rs` yet. That module's types are used by `theme_ladder.rs` and its tests. `progress.rs` hands a GAME/THEME to `theme_ladder::run` |
| 11 | Journeys as ladders; four flow commands removed | Not started | `gp theme --help` lists `character`, `scenery`, `steps` and `cast`. `journeys.rs` still makes the copies' steps |
| 12 | Task tables under the runner, the gates and the train | Not started | See "Frozen until landing 12" |
| 13 | `gp theme trial` and sound roles with recipes | Not started | `gp theme trial --help`: unrecognized subcommand. The ladder's stage 9 says no sound has a record (`theme_ladder.rs` line 894) |

The ladder's twelve stages are Catalogue, Look, Characters, Recipes, Items, Building blocks, Stale, Rebuilds, Sound, In the game, Played and Published. Look, Characters and Recipes also say "not measured yet" when no run folder was read (`theme_ladder.rs` lines 240, 361 and 423).

## Built since, outside the plan

These rows were not in the landing table. Each fits the shape: a decision is a verdict kept as data, a proof is a kept check result, and a recipe's steps must run on any sample. Each commit was read with `git log`, each command was found in its group's help, and each heading was found in its page.

| What | Command | Commit | Described in |
|---|---|---|---|
| A keep decision for an adopted element, as a `[kept]` table in its record | `gp theme element keep` | `c5b8de13` | [formats/element.md](formats/element.md), "Kept as shipped" |
| A keep decision for an approved pose, with what it was decided against | `gp theme pose keep` (`--at` is another name of `--date` since `43100f53`) | `0dbc9be6` | [theme-kit.md](theme-kit.md#a-pose-kept-as-approved) |
| A script step in a record (`2ec4cd61`) and the kept proof of a run of it | `gp theme element check --run-scripts` | `909940fc` | [formats/element.md](formats/element.md#a-script-records-proof) |
| A `cut` of every object, `objects = "all"` | a field of the record's cut step | `11784806` | [formats/element.md](formats/element.md), "A `cut` of every object" |
| An item made on a model from its record and approved into the theme | `gp theme element generate`, `candidates`, `approve` | `05e44815` | [formats/element.md](formats/element.md), "Generating and approving" |
| A run's sheets get a cell for each colour bank of a figure's codes, the cells that are there keeping their names and work | `gp theme pose banks` | the commit that added this row | [theme-kit.md](theme-kit.md#a-cell-for-each-colour-bank) |
| A run's sheets get a cell for a part of a sprite the theme draws apart, its original the sprite with all else cleared and proved by hash, approved in its record alone | `gp theme pose part` | the commit that added this row | [theme-kit.md](theme-kit.md#a-cell-for-a-part-of-a-sprite) |
| A new character's poses made by one command, each call sending the original, its outline and a look, and a sheet for the owner's picks | `gp theme pose make`, `gp theme pose sheet` | the commit that added this row | [theme-kit.md](theme-kit.md#a-new-characters-poses) |
| An element output's original, the game's own picture of a room piece cut from the lift's cells and kept in the run folder alone, sent as `@orig` and `@outline` (`orig:FILE`, `outline:orig:FILE`), with a REMOVE for every reference of a record on the page | `gp theme element original`; the page's `api/elements/ID/original.png`, `original-outline.png` and `references` | the commit that added this row | [formats/element.md](formats/element.md#an-outputs-original); [mechanic-page.md](mechanic-page.md#room-pieces-and-other-pictures) |
| Element records in the pose editor's page, and a record's `[[shown_with]]` pictures for the view of an output in place (issue 139) | the page's `api/elements` routes; `gp theme element candidates --in-place`, `new --shown-with` | issue 139's commit | [mechanic-page.md](mechanic-page.md#room-pieces-and-other-pictures); [formats/element.md](formats/element.md), "`[[shown_with]]`" |

Commit `2c7da3ef` (issue 124) made the check name a record whose pose picked another picture. It is the input rule of the shape, applied to one edge.

## File formats later landings build on

"Refuses unknown fields" was read from the type's serde attributes. The dates are `git log -3 --format=%cs` on the file that defines the type, all of 2026. Where the type's own lines were followed with `git log -L`, that date is given too. Stability is my reading of those dates: steady means the type's lines have not changed for a week or more, moving means they or their file changed on 2 or 3 December, new means the type was first written on 2 December and its lines have not changed since.

| Format | Defined | Documented | Refuses unknown fields | Version field | Last changes | Stability |
|---|---|---|---|---|---|---|
| Element record, `SRC/elements/ID.toml` | `crates/gp-theme-records/src/element.rs` (`Record`), written as `picture.rs` | [formats/element.md](formats/element.md) | Yes, on the record, each of its tables and the steps (18 types carry the attribute) | The format line, `format = "gp-element 2"` (GitHub issue 205; `crates/gp-theme/src/record_format.rs`) | 12-03, 12-03, 12-02 (11 commits, all since 12-02) | moving |
| Element proof, `SRC/elements/proved/ID.jsonl` | `crates/gp-theme-cli/src/theme_proof.rs:49` (`Line`) | [formats/element.md](formats/element.md#a-script-records-proof) | No | Yes: each line's `format` is `gp-element-proof 1` (line 32), and a last line with another word is refused (line 155) | file: 12-03, 12-02. The type: 12-02 | new |
| Pose record. An approved pose's is `GAME/themes/THEME-src/pose-run/poses/CELL.toml` in the games repo, and that file is the one read. The home's `RUN/poses/CELL.toml` is the working copy | `crates/gp-mcp/src/pose.rs:73` (`Record`). The two places are `source_run` (line 1599) and `run_dir` (line 1585), and `theme_catalogue::run_of` (`theme_catalogue.rs:483`) picks the source's when it holds a record | [theme-kit.md](theme-kit.md), "An approved pose's recipe" and "Where a pose's record lives" | No on the record and its recipe (`ApprovedRecipe`, line 752). Yes on the `[kept]` decision (`Decision`, line 171) | The format line, `format = "gp-pose 2"` (issue 205) | file: 12-03, 12-03, 12-03. The type: 12-03 (`0dbc9be6`), 12-02, 12-02. Where it is read from: 12-03 (`3ee243ba`) | moving |
| Candidates lines, `poses/CELL.candidates.jsonl` and `elements/ID.candidates.jsonl` | `pose.rs:1516` and `element.rs:1503` (both `Candidate`) | [theme-kit.md](theme-kit.md), "Pruning old candidates" and the recipe section; [formats/element.md](formats/element.md), "Candidates" | No | The format line, `gp-pose-candidate 1` and `gp-element-candidate 1` (issue 205). Each line also has `gp`, the tool's version when the call was made | pose's type: 12-02, 12-02, 11-29. Element's type: 12-02 | moving |
| The run's ledger, `RUN/ledger.jsonl` with the parts turned out of it, `RUN/ledger-YYYY-MM.jsonl` (a letter after the month for a second part) | `crates/gp-theme-cli/src/theme_generate.rs:1508` (`Entry`) | [theme-kit.md](theme-kit.md), "The run folder" | No. A line that does not parse is left out with a word on stderr (line 1610) | The format line, `gp-ledger 1` (issue 205) | file: 12-03, 12-03, 12-03. The type: 11-12. Its write (`Ledger::write`, line 1654): 12-03 (`8ecaa4ed`) | steady |
| The catalogue's `--json` | `crates/gp-theme-cli/src/theme_catalogue.rs:384` (`Report`) and `:250` (`Row`) | [theme-kit.md](theme-kit.md#catalogue) | No. The ladder reads a subset of it (`theme_ladder.rs:108`, `Cat`) | None | 12-03, 12-03, 12-03 (9 commits, all since 12-02) | moving |
| The ladder's `--json` | `crates/gp-theme-cli/src/ladder.rs:156` (`Ladder`), `:56` (`Stage`) | [progress.md](progress.md#a-rom-themes-ladder) | No | None on the ladder. `--next --json` carries next's `version`, `next 3` (not verified by a run; read in `next.rs`) | 12-02 (one commit) | new |
| A card, `$GP_HOME/work/asks/ID.json` | No type. Built as JSON in `crates/gp-mcp/src/asks.rs:1072` and changed through `update` (line 135) | The table at the top of `asks.rs`; [loop.md](loop.md), "How the quest log is locked" and "The runner runs a yes" | No type, so nothing is refused | The format line, `gp-card 1` (issue 205) | file: 12-03, 12-02, 12-02. The JSON's first lines: 12-01, and first written 11-13 | moving |

Six of the eight have a version: the element proof its own `format`, and the records of GitHub issue 205 the format line every record gp reads and writes carries (`format = "KIND N"`, or a JSON record's first field), read by one helper that refuses a kind or version it does not know (`crates/gp-theme/src/record_format.rs`). A record with no line reads as version 1. The catalogue's and the ladder's `--json` have none. The gates' `steps.jsonl`, a ninth row here before, went with the gates (GitHub issues 195 and 202).

## Frozen until landing 12

Landing 12 puts task tables (run, event, claim, ask) under these parts. Until then they change only for the fixes the freeze names. Since `d6b01982` two commits touched them, both fixes the freeze names: `fd313017` in the gate's kept scans and `2ca6cff3` in the tool gate's tests, both since deleted with the gates.

The gate files are gone. The tool gate, which landed patches to gameprinter, was deleted on 2026-12-17 (GitHub issue 202): a change to gp lands as a commit. The model gate, its lock holder and its queue were deleted the same day (GitHub issue 195): a game's change lands as a commit, and `gp clip check GAME --since REV` plays the clips it can move and the game's locked looks after it ([landing.md](landing.md)).

The lock files. `$GP_HOME/work/build.lock` lets one build compile at a time (the locked cargo, `scripts/cargo/locked.py`). A game's quest log, `queue.json`, changes only under `queue.json.lock`. A card changes under `ID.lock`, and a worker's record under `ID.json.lock` ([loop.md](loop.md), "How the quest log is locked"). Each lock is a file with a flock. The files are the source of truth for who holds what.

Cards. A card is `$GP_HOME/work/asks/ID.json`, written when `gp_run` refuses a command for want of the person's yes. The page shows it with YES and NO. Its states are open, yes, no, running and used. It keeps its own copy of its patch as `ID.patch`. The code is `crates/gp-mcp/src/asks.rs`. The JSON has no type, and its first field is the format line, `gp-card 1`.

The runner. gp serve's runner (`crates/gp-cli/src/serve/runner.rs`, 9,000 lines) reads the open steps every 5 seconds and starts a worker on each open step whose `who` is the agent, up to the limit in `loop.toml`. It also runs a card's command on the person's YES. It is in [loop.md](loop.md), "The runner" and "The runner runs a yes".

The kept scans. None is kept: the model gate's two stores of package scans went with it (GitHub issue 195), and a scan reads the files as they are ([package-scan.md](package-scan.md)).

## Known faults and name clashes

Each was checked on main at `0ea2c214` on 2026-12-03 unless it says otherwise.

- `gp loop steps` and the ladder give two answers for a finished theme. For the proving theme `gp progress GAME/THEME --next` said every measured stage is done, and `theme_ladder::answer` (line 995) gives no step then. `gp loop steps --json` listed five open steps, and one of them has `journey` `theme` and the proving theme as its subject: it asks the person to say the theme's style. That step comes from `journeys.rs`, which `steps.rs` reads after the ladders (line 737) and which knows nothing of the ladder. Landing 11 removes it. No issue is filed. A reading at `7dd3ae4d` did not see the step, and why was not looked into.
- `gp theme paint` paints placeholder art for a model from its roles. Landing 7's `paint` is a step of a record. The names clash.
- `gp store` is the evidence store of recordings. Landing 9's store is an index of assets, and its `gp store reindex` would clash with the `reindex` that exists.
- `gp theme character`, `scenery`, `steps` and `cast` are gone with their state files (GitHub issue 213).
- Two of the eight formats above, the catalogue's and the ladder's `--json`, have no version field.
- Six append sites outside theme and pose code still write a line with `writeln!`, which is not held to one write call (a seventh was in the author code, since deleted): `mechanic/session.rs:611`, `mechanic/demo.rs:308`, `serve/background.rs:804` and `:1301`, `serve/tell.rs:177`, `theme_serve.rs:549` (lines of `0ea2c214`, the same as before). The ledger's own line is one write since `8ecaa4ed`. Issue 118.
- The runner does not know a worker that cannot sign in. A worker whose Claude login had expired ended in 11 s with exit 1, was tried again, and each failure filed a row of trouble, the next one about the row before. This is issue 135, open, and its text is where the 11 s and the log's words were read. The rows it filed are closed: `gp loop health` says no row of the loop's own trouble is open. The workers' login must still be renewed by the owner, and the fault returns when it next expires.
- `hints.rs` still prints a port's hint under `gp progress GAME/THEME`, naming any step of the port's road. The hints' rows are in `ladders.rs` since #286.

Open issues, and what takes each. Each state was read with `gh issue view` on 2026-12-03, and all eight are open. Where the issue names no landing, the line is my reading. Issues 126, 129 and 132 were closed on 2026-12-03 and are left out. Issue 43 is open too and is named in the freeze table.

| Issue | What it is | Taken by |
|---|---|---|
| 123 | A remake's check passed two pictures the owner refused | Landing 5, as its first cases (issue 116's comment of 2026-12-03 16:46) |
| 125 | A row that asks with a clip and no talk turn does not show to the person | Its small part is done (`8ecaa4ed`, with a test). The rest with landing 12's asks |
| 118 | A ledger line read half written | The ledger's write is done (`8ecaa4ed`). Open for the seven other append sites; the event log of landing 12 replaces the file |
| 128 | Pictures cut from a pose are rebuilt by hand after a new approval | `gp theme element repoint` is built (`3ee243ba`). The rebuild with a yes on old against new is left to landing 4, as the issue's comment says |
| 131 | A tool landing under 90 s | No landing. Not planned |
| 133 | Script records hold no Python or library versions | Landing 6, with the one recipe type (my reading) |
| 134 | Records fitted to the shipped picture, and poses pinned with unknown recipes | Theme content in the games repo. Landing 5's graded checks would be what names such a record (my reading) |
| 135 | A worker that cannot sign in is retried as a failed step | No landing. A fix with a test, which the freeze allows; landing 12's run table would hold why a run ended (my reading) |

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

Where the line stood at the end of 2026-12-03, read with the published gp built from `0ea2c214`.

| Line | State | Read how |
|---|---|---|
| 1 | Holds | `3ee243ba` and `7dd3ae4d` are on main. Issue 129 is closed, and issue 128's comment says what moves to landing 4 |
| 2 | Holds | `gp theme pose drift` on the proving theme exits 0 and prints "no difference": 36 pose records, 102 kept pictures and the whole files are the same |
| 3 | Holds | GitHub's check is green at the games repo's tip, `2e42bfe`. In the games checkout at that tip, `git log origin/main -- PATH` finds no commit for any of the 157 removed pictures' paths, and `git lfs fsck` says OK |
| 4 | Holds | `gp progress` on the proving theme: 12 stages, 8 done, 0 not done, 4 not measured yet, and it prints that it read the poses of the source's `pose-run`. With the home's run folder moved aside, `gp progress`, the recipe check, the catalogue and the element check printed the same lines as before; that was compared once, with the gp built from `58ee8d0e`, and not again at this tip |
| 5 | Holds | Issue 132 is closed (`fd313017`) |
| 6 | Holds | `8ecaa4ed`, with its test, `lines_appended_from_many_threads_at_once_are_each_whole` |
| 7 | Holds | Issue 126 is closed (`2ca6cff3`) |
| 8 | Holds | `gp loop health` prints no PROBLEM line and no TROUBLE line. Five rows of trouble were closed with their causes. One of them is a row whose work stays open as an item of issue 43. The workers' expired login, which filed some of the rows, is issue 135, and only the owner can renew it. Issue 125's small part is done. Each row was closed with `gp mechanic queue GAME ROW --status done` and a note that gives its cause |
| 9 | Holds | GitHub's check is green on the tools repo at `0ea2c214` and on the games repo at `2e42bfe`. It failed on the tools repo at `9056ccca` and at `40425685`, by tests that overflowed their stack on Linux. `7980e9b4` and `0ea2c214` are the fixes. The runs' results were read with `gh run list`; the cause is from the two fixes' messages |
| 10 | Holds as far as it was read | See the first paragraph for what was read and what is marked "not verified" |

## Landed since

The pose batch landed on 2026-12-03 as `3ee243ba`, and `7dd3ae4d` changed what its drift check counts. Read on main at `0ea2c214`, from each command's help, from `pose.rs` and `theme_catalogue.rs`, and from the read-only runs on the proving theme. What a line says was run once was run by the lead that day through `gp_run` and landed through the model gate; the games repo's commits of 2026-12-03 are the record.

- Approved pose records are read from the theme's source folder in the games repo (`GAME/themes/THEME-src/pose-run`) by the ladder, the catalogue, the recipe check and the pose editor (`theme_catalogue::run_of`). The home's run folder is working space: candidates, sheets and poses not approved yet. A home with no run folder is made from the source when a pose is opened (`pose::seed_home`).
- `gp theme pose keep --write` and `recipe-fill --write` write the record in the source and leave a patch for a model gate. Each was run once on the proving theme and landed that way.
- `gp theme pose drift` says what differs between the two places and exits 1 when a record, a picture a record names or a whole file does. Kept pictures that no pose record names are listed apart and are no difference.
- `gp theme pose land --write` carries the ledger, the plan, the sheets file and the prompt layers into the source, with a patch. Run once.
- `gp theme pose refs` makes a pose's original and outline from the ROM and proves each against the sha256 its record names. Neither kind is kept in the source.
- A pose is made again from a home made fresh from the source since `447c31d5`. Before it the enhance run failed there on the prompt files of the older sheet calls, which only the home that ran them holds. Shown once on the proving theme: the home's run folder moved aside, the home made from the source, one pose's original and outline made from the ROM, and one paid call with the approved picture's key and references. Still not possible in a fresh home: APPROVE, which pastes into a sheet that is not there, and `gp theme fit`. `poses/enhance.json` named the maker's folders by whole paths, so another machine's home was not covered; gp writes a source's paths from the source since #276, a path in the home as `$GP_HOME/REST`, and `gp theme migrate GAME THEME --write` rewrites a file written before in that form. All of this item is from the commit and the day's work, not verified here.
- `gp theme element repoint` names, and with `--write` moves, an element record's pose input to the pose's present pick. `--write` was not run on real data: nothing there was stale.
- [theme-kit.md](theme-kit.md) has the section "Where a pose's record lives".
- Each fact copied into more than one file has one source, named in [formats/sources.md](formats/sources.md) (GitHub issue 212). `gp package check-sources` names a copy that disagrees with its source and rewrites it with `--write`; `gp package scan`, which the games repo's commit hook runs, fails on one; and `gp registry publish` takes a package's name and version from package.toml alone.
