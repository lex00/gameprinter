# How far along a game is

`gp progress` says how far along printing a game is, for someone who started from a ROM and nothing else. It is a ladder of nine stages, from the ROM to the whole game played identically on the rebuilt game. Each stage has one number from 0 to 100 and a line that says when it is done. The owner asked for it on 2026-10-30, in game-printer: "think about what metrics you can use to tell someone how far along they are in this process with a rom they started from scratch". It came to gameprinter on 2026-11-13, and works on an arcade romset too.

```
gp progress --template donkey-kong --run donkey-kong [--measure --module donkey-kong.wasm] [--json]
```

| Where | What |
|---|---|
| `gp progress --template GAME [--run RUN] [--json]` | The ladder from what exists: the game's folder in the games checkout (or a folder holding model.toml), the run's model and scores, and the last measure. Reads only. A run is gp serve's: a game by its folder's name, whose model is its working copy (`$GP_HOME/work/serve/GAME/model/`) once there is one |
| `gp progress ... --measure` | Also measures the heavy stages (below) and keeps the result in `$GP_HOME/work/progress/<game>/<run>.json`. `--playthrough ID` picks the full-game recording (or a baseline file); without it, the longest store recording of the game's ROMs. `--no-clips` and `--no-whole` leave parts out and keep what the last measure had. `--module` gives the game's module, for a model with hooks. `--no-save` shows the ladder with this measure and keeps nothing, so a trial (a short `--playthrough`, say) leaves the kept measure as it was |
| `gp progress ... --write-ignore MAPPING` | Writes the last measure's RAM roles into a mapping file as its `[[ignore]]` list ([the ignore list](#the-memory-maps-ignore-list)). NES only: the roles come from a trace of the 6502 |
| `gp progress ... --propose-mapping FILE` | Writes a proposed mapping row for each game-state byte the mapping doesn't name into FILE, never the mapping: [proposing the rest of the mapping](#proposing-the-rest-of-the-mapping) |
| `gp progress --next [--template GAME] [--json]` | [What next](#what-next): where the port stands and the one next step, for the person and their agent |
| `gp progress --next --copy NAME [--json]` | The same for one of the person's [copies](#copies-and-the-other-journeys): a theme they are making or a new game, by its name, or `theme/NAME` or `new/NAME` |
| `gp progress GAME/THEME [--next] [--keep] [--json]` | [A ROM theme's ladder](#a-rom-themes-ladder): twelve stages over the theme's catalogue, each with its count and what is not done, and the first unfinished stage's next step. Reads only, and derives everything on the call |
| `gp progress GAME [--next] [--json]` | The game's ladder, or with `--next` its next step, exactly as `--template GAME` gives them. A subject takes none of the writing flags, so it is a read from an agent's shell too |

The code is `crates/gp-cli/src/progress.rs` (the ladder, from its facts alone, so the tests give it made-up inputs) and `crates/gp-cli/src/progress_measure.rs` (the measure). The start and the lockstep from it are the jumpathon's (`crates/gp-cli/src/sweep.rs`, `measure`).

## What next

`gp progress --next` answers "where are we, and what now?" for a person porting a game with their agent. The same answer is the status line under the page's header on every tab (`GET /api/next/GAME` on `gp serve`) and the MCP tool `next` ([mcp.md](mcp.md)). The owner asked for it on 2026-11-13: "i want a development loop that keeps prompting the person about what to do next, gives them clues if they seem lost, etc". The design is guided-loop.md in the owner's notes; this is its smallest first version, for porting on NES and arcade.

It reads files and records only: the game's folder, the quest log and its sessions, the gate's scores (`$GP_HOME/work/refine/GAME/status.json`) or gp serve's background scores, the last `--measure`, and a published record (`$GP_HOME/work/published/GAME.json`, with its `link`), which `gp registry reindex` writes for each game version it newly lists in a registry others read (not a scratch folder), the link being `PAGE/p?g=NAME` on the page its `--page` (or `$GP_PAGE_ADDRESS`) names ([registry-backends.md](registry-backends.md)). It runs no score, ROM or build, so it answers in well under a second and a new conversation gets the same answer. It suggests and never starts work. Without `--template` it takes the game whose page was opened last, or the only game. With no game in the games checkout it answers for the person's new game changed last, and with none of those either it reads the ROM folder and asks which file to bring over.

The answer (`version` "next 4"; 2 added `steps` and `copies`, 3 added `open`, `halted` and each step's `id`, `touches` and `commands`, 4 made a stage's `id` its rung's key):

| Field | What |
|---|---|
| `stage` | A rung of the port's road, `gp_mcp::ladders::ROAD` in `crates/gp-mcp/src/ladders.rs`, the one file that holds the order of work: `id` its key, `n` of `of` its place, and `name`. From `which_game` (several games here, none opened) and `no_rom` to `online` |
| `stands` | Where the work stands, in a sentence or two of plain words |
| `next` | The one next step: `who` (`tools`, free and unattended, which the agent starts without asking; `agent`; or `person`), `says` (to the person), `agent` (the step in one sentence to the agent), `how` (the page's button, the command, and `mcp`: the MCP call that does it, to make unchanged, `{"tool": "gp_run", "arguments": {"command", "args", "step"}}` for the first command of `how.cli` gp_run runs, or the tool `next` for `gp progress --next`; null when no command in it is one call, as `gp mechanic start`, which gp_run refuses) and `act` (what the page's button does) |
| `also` | Up to two other steps, the person's first when `next` isn't theirs |
| `open` | Every step that can run at once, `next` first: no two touch the same thing. Each step, here and in `next` and `also`, has an `id` (a hash of its command and the facts it was decided from), `touches` (`game:NAME`, `row:GAME/ROW`, `copy:JOURNEY/NAME`, `page`) and `commands` (the gp commands its `how.cli` runs). gp_run's `step` cites the id ([loop.md](loop.md)) |
| `halted` | Null while the loop runs ([loop.md](loop.md)) |
| `running` | What the background is doing and when to look again |
| `waits_for_yes` | Steps that cost money or make something public (putting the game online), which wait for the person's own yes; and a sound change or a sprite edit the agent proposes for the person's copy (`what: "sound"` or `"sprite"`), open or answered and not yet read by the agent |
| `clue` | A clue when the person seems lost, or null |
| `facts`, `text` | The counts it read, and all of it as the terminal prints it |
| `journey`, `subject` | `port`, `theme` or `new`, and the game or copy the answer is about |
| `steps` | For a copy: its six steps, each `{n, id, name, who, state}` with `state` `done`, `now` or `later`. Empty for a port, whose stages are above |
| `copies` | Every copy the person has, each `{journey, name, from, touched_ms, stage, who, says}`, newest first, so an agent arriving cold sees all of them |

A game made here, with no `roms.toml`, gets the steps of a game of your own (its journey is `new`, its stage one of that ladder's six) and none of a port's, the same ones the person's copy of it has when that copy is the same folder; `facts.no_rom` is true.

The next step is the first of these that applies: something that stops all work (the game's file isn't found, the background stopped on an error); a step waiting for a yes; pictures of a theme that wait for the owner's verdict on the pending page, one step a game and theme with the counts `gp theme pending` gives and the page's address (`screen.html?page=pending&look=THEME`; in `facts.verdicts_waiting`; a game with no theme run, or a theme with nothing waiting, gives none); a question only the person can answer (the agent's question on CLIPS, a question on REFINE); a hand-off the agent hasn't answered (the person's last turn on a row; a row changed more than five minutes after it was taken up, and gives none); free work for the tools that isn't running (triage when no row was tried, scoring, the full-run measure); the agent's work (map the player, add new clips to the game's tests, the clip that goes wrong first, why a full run parts); play only the person can give (the first NEEDS YOU row, with its request); the stage's own step.

The clues, at most one at a time, never while recording or reviewing, and each at most once in 10 minutes (the page keeps the count; after the third time on one signal the words offer another way in):

| Signal | Seen by | When |
|---|---|---|
| `idle` | The page | No button for 2 minutes on CLIPS while a row only the person can play is open |
| `drops` | The page | The same row's recording dropped or too short three times in 10 minutes |
| `hops` | The page | Four tab changes in 2 minutes with nothing done |
| `away` | The page | The agent's question waiting 5 minutes while another tab shows |
| `question` | The files | A question on REFINE open for 10 minutes while nothing else runs |
| `paused` | The page's server | The background paused (it pauses at every server start) with clips to score |
| `words` | The files | A note typed on the page that expects a download, an install, an emulator or a new ROM: the answer is what Game Printer makes |

A clip the person hands off to a row with a triage goal is played on the server against that goal once it is saved: one that misses it is marked MISSED ITS GOAL on CLIPS (the clip's `goal` and `goal_test`) and filed as trouble (GitHub issue 155). A row's question has LATER in YOUR TURN: it waits folded under LATER with ASK ME NOW, `later` being a state of the row's one ask ([mechanic-page.md](mechanic-page.md)). Not yet: times on turns and clips (an unanswered question's age), and the person's words in the conversation (the agent sees those). gp serve keeps whether its background is on in the state file's `live` (with its process), so the terminal and the agent see it too.

## Copies and the other journeys

Porting a game is one of three journeys. The other two make a copy: a theme for a game, or a new game from nothing or from a template (issue #5). The page's first screen (`/start/` on gp serve, [mechanic-page.md](mechanic-page.md#the-first-screen)) starts both and lists every copy with CARRY ON; `gp progress --next --copy NAME` and the MCP tool `next` with `copy` give the same answer as for a port, with the copy's six steps and whose turn each is. The code is `crates/gp-cli/src/journeys.rs` (the copies, the facts and the answer, from files only) and its tests in `journeys/tests.rs`.

| Copy | Where it is | Made by |
|---|---|---|
| A theme | `$GP_HOME/work/themes/NAME/`, holding `theme/look.txt` | `gp theme look new`, from the page's MAKE A THEME FOR A GAME or by the agent |
| A new game | `$GP_HOME/work/mcp/NAME/`, holding `model.toml` | `gp game new NAME --empty` or `template_fork`, from the page's MAKE A NEW GAME or by the agent |

What a journey keeps of its own is under `$GP_HOME/work/journeys/KIND/NAME/` (KIND `theme` or `new`), never in the copy: `journey.json` (where it came from, the person's style words, the steps the person marked done; `gp theme look new` writes a theme's, in a shell or for the page), `check.json` (the last `gp theme look check` of the theme), `play.json` (the theme last seen in the game), `verify.json` (the last `gp level verify` of the new game's stage), and `do-WHICH.json` (a page button's last run). The commands write their part whoever runs them, the page or the agent, so the answer is the same either way. Without `--template` or `--copy`, the copy opened last on the page answers when it was opened after the last game.

A step's id in the answer is its rung's key in `gp_mcp::ladders` (`crates/gp-mcp/src/ladders.rs`), which holds the steps' order and names. A theme's steps:

| Step | Whose turn | It is the step while | The page has |
|---|---|---|---|
| `style` Pick the game and a style | You | The theme doesn't say which game, or has no style words | The style box |
| `pictures` Make the pictures | Your agent | It has no pictures | What to say; the folder for the person's own pictures |
| `check` The look check | The tools | It changed since its last check, or the check found problems | CHECK MY THEME and the findings in words |
| `see` See it in the game | You | It passes and wasn't played since | SEE IT IN THE GAME (the game's screen on gp serve with the theme picked, for a game of the games checkout; `gp theme look play --background` for a theme of a new game or a template), PICTURES OF IT IN THE GAME (`--shots`) when the ROM is here or the game has pictures of its own |
| `change` Change pictures | You | Until the person presses READY TO SHARE | BESIDE THE ORIGINAL (`gp theme look play --shots DIR --against original`): each moment of the game's route in the theme and in the game's own pictures, side by side, stepped through with BEFORE and NEXT; and the pictures the agent proposes, on their cards |
| `share` Share it | You | Then | The share link and the publish request, shown to send by hand: nothing is published from the page |

A new game's steps:

| Step | Whose turn | It is the step while | The page has |
|---|---|---|---|
| `start` Start from nothing or a template | You | (done once the copy exists) | Nothing, the first choice (`gp game new NAME --empty`: one stage of floor, a player that walks and jumps, a goal, its own plain pictures and no sound), then each template and what a template is |
| `name` Name it | You | (done once the copy exists) | Its folder |
| `see_play` See it play | The tools | Its pictures and levels aren't there, or it was never built to play | BUILD IT TO PLAY (`build_publish`) and PLAY IT |
| `change_stage` Change a stage | You | Until the person presses DONE WITH THE STAGE | SHOW THE STAGE (`gp level render`), CHECK THE STAGE (`gp level verify`), UNDO THE LAST CHANGE (`gp level undo`) |
| `give_look` Give it a look | You | Until DONE WITH THE LOOK or SKIP | MAKE A THEME FOR IT: the theme journey on the new game |
| `share` Play and share | You | Then | PLAY IT, and MAKE A SHARE LINK (`gp game share`): the game in the person's own registry on this computer, with the themes made for it, and the link that plays it, `/share/p?g=local/NAME&look=ID`. For anyone else, `gp game share --registry --namespace --source --page` writes the person's registry and a page that reads it at its https address, which they put online ([host-your-own.md](host-your-own.md#a-game-with-its-own-pictures)) |

Not there yet, and said so on the page: CHECK THE STAGE on a stage `gp level verify` can't play to its end answers NOT CHECKED with the reason, unless one of the game's own baselines plays it to its end (docs/level-kit.md, "Editing a stage", says which kinds it plays; Moss Hop's tile stage is one).

## A ROM theme's ladder

`gp progress GAME/THEME` says how far along a theme of a ported game is, for a theme in the games checkout (`GAME/themes/THEME/theme` with its source folder `GAME/themes/THEME-src`). It is the first ladder of GitHub issue 116's shape: a stage is a question asked of what gp already keeps about the theme's pictures, and a step is derived from the answer. Nothing the ladder says is read from a store (a kept run, below, is only what it is compared with). Every call reads the theme's catalogue ([theme-kit.md](theme-kit.md#catalogue), `gp theme catalogue`) and the pose run and derives every count and the next step again, so the position can't be wrong after a hand edit, a pose approved in the editor or a restart.

```
gp progress GAME/THEME [--next] [--keep] [--json]
```

It prints each stage with its count, what it asks, its notes and what is not done (the first 5 in the text, all of them in `--json`), then the first unfinished stage and its one step: who does it (gp alone, your agent, you), the command or the place on the page, and why. `--next` prints only that step. A subject is a read: `gp progress GAME/THEME` and `gp progress GAME` write nothing, take none of `--measure`, `--write-ignore` and `--propose-mapping`, and run from an agent's own shell. `gp progress GAME` is the game's nine-stage ladder exactly as `--template GAME` prints it.

| Stage | Asks | Counts | The step when it is not done |
|---|---|---|---|
| 1. Catalogue | Does every picture art.txt draws have a class other than unknown, or a record? | Pictures. Not done: a picture with no record. An adopted picture has a record and counts | Your agent: `gp theme element new` for an element gp can run again, or `gp theme element adopt` for a picture kept as it ships |
| 2. Look | Does each character that has poses have a look anchor that is approved? | Characters, by the name the poses' records give. A character's anchors are the pose its character record names as its look and every pose its poses name as theirs; a character of one pose that names none is its own look. A pose picture that names no character is not counted, and the stage says how many. A pose with no record in the run folder read is not measured, and a note names it; when no pose art.txt draws has a record there, the stage is not measured | You: the pose editor, on the anchor (GENERATE, pick, APPROVE), or naming an anchor for a character that has none |
| 3. Characters | Is every pose's picture approved? | Pose pictures | You: the pose editor, on the first pose that is not approved |
| 4. Recipes | Is every approved pose's recipe complete? | Approved poses, one a pose however many pictures draw it. See the rule for gp's version below. A pose kept as approved by decision whose recipe lacks only unknown fields is done, counted in a note of its own. The poses are read from the pose run the theme's source keeps, which is the truth, and from the home only for a theme with none ([the theme kit](theme-kit.md#where-a-poses-record-lives)). When the source has fewer approved poses than the home, the ladder's read lines say so. | gp alone: `gp theme pose recipe-fill GAME THEME --write`. You, in the pose editor, when all that is left is a picture the run no longer has |
| 5. Items | Can every item's picture be made again from its record, or is it kept by decision? | Pictures classed item. Done: a prompt record that is approved; a record with no prompt that, run again, gives the file (drawn, derived, or a script record whose proof holds: the catalogue's `complete`); an item kept as shipped by decision. Not done: a prompt record not approved, a record that differs or was not run, an adopted picture with no decision | Your agent: `gp theme element generate`, `candidates` and `approve --write` for a prompt record that is not approved (the paid call asks for your yes); `gp theme element check --only ID --run-scripts` for one whose script was not run or whose proof is stale, which asks for your yes; `gp theme element build GAME THEME ID` for one that differs; `gp theme element new --kind prompt --like FILE` and the three above for an adopted item |
| 6. Building blocks | Does every building block's record, run again, give its file? | Pictures classed building block. Done: the catalogue's `complete` (check's `recipe`, and a script record whose proof holds), and a block kept as shipped by decision | Your agent: `gp theme element build GAME THEME ID` for one that differs; `gp theme element check --only ID --run-scripts` for one whose script was not run or whose proof is stale, which asks for your yes |
| 7. Stale | Is every picture made from what its inputs are now? | Pictures. Not done: a row with a stale reason. A picture the catalogue could not tell about counts as not stale, and the stage says how many. A pose picture kept as approved by decision is not stale by what the decision was made against, with its own count; a change after the decision makes it stale again | You: the pose editor, to make a pose again. Your agent: `gp theme element build` for an element |
| 8. Rebuilds | Can every picture be made again from what is kept? | Pictures, by the catalogue's own count, strict and with the gp-version note. A picture kept as shipped by decision counts as done, apart from those, and so does a pose picture kept as approved by decision whose recipe lacks only unknown fields. An adopted picture with no decision recorded can't be made again, and counts as not done | Your agent: list the state with `gp theme catalogue --state`, then `gp theme element new` and `build`; or `gp theme element keep GAME THEME ID --why TEXT --write` where the owner decided the picture stays as it ships, which asks for your yes |
| 9. Sound | Does every sound role have a file with a recipe? | Not measured yet: nothing records what made a theme's sound files | |
| 10. In the game | Do the theme's checks in the game all pass, on checks that were graded? | Not measured yet: the frame checks and the look check exist, and nothing says which agree with the owner's picks | |
| 11. Played | Did the owner play the theme and accept this version, with no report open? | Not measured yet: no report is kept as data and no accept names a theme version | |
| 12. Published | Does the page offer this version of the theme? | Not measured yet: this ladder does not read the game's theme index | |

A stage nothing answers says `not measured yet` with what would measure it. It has no count and no step, it is never guessed, and it is never the first unfinished stage, which is the first measured stage with something left. A ladder whose measured stages are all done says so and says it is not finished while a stage is not measured. The poses are read from the source folder's `pose-run`, the truth for approved poses and their decisions, and from the home's `work/theme-runs/GAME/THEME` only for a theme with none there, which the ladder's `read` line then says ([the theme kit](theme-kit.md#where-a-poses-record-lives)). With no run folder (neither the source folder's `pose-run` nor the home's `work/theme-runs/GAME/THEME`), Look, Actors and Recipes are not measured either. A stage that counts none of anything (no picture classed item, say) is done, with a note.

The rule for gp's version. An approved pose whose recipe has every field but gp's version, and still has every picture it names, counts as done in Recipes and as one that can be made again in Rebuilds. A candidate made before gp kept its version never recorded it and no command can fill it in, while everything the call was sent is kept. Any other unknown field blocks, and so does a picture the recipe names that the run no longer has. Both numbers are always printed: Recipes says `strict, every field known: N of M; counting the K whose only unknown field is gp's version: N+K of M`, Rebuilds says the same over the pictures, and `gp theme catalogue` prints its strict line with a second line counting them. The pose's state in the catalogue stays `incomplete`, with `lacks_only_gp` in its row.

Kept as shipped. The owner on 2026-12-02: a picture may be kept as it ships and counted, not remade. `gp theme element keep` writes that decision into an adopted picture's record ([the theme kit](theme-kit.md#elements)), and the catalogue then gives the picture the state `kept`. Such a picture is done in Catalogue, as any picture with a record is, and in Items, Building blocks and Stale, each of which says in a note how many of its pictures are kept. In Rebuilds it counts as done and is never added to the pictures that can be made again: the stage always prints both numbers, `N of M can be made again; K more are kept as shipped by decision`, with 0 when none is. An adopted picture with no decision is not done in Rebuilds, and a note says how many there are. A kept picture whose file changed since its record is `adopted, changed`: the decision was for other bytes, so it is not done in Items, Building blocks, Stale or Rebuilds until the file is put back or adopted again. The test is `theme_ladder::tests::a_picture_kept_as_shipped_is_done_in_each_stage_and_a_changed_one_is_not`.

Kept as approved. The same decision for a pose: `gp theme pose keep GAME THEME CELL... --why WORDS --write` writes into an approved pose's record that its approved picture stays, with who decided, when, why, and what it was decided against: the picked picture of the pose it takes its look from and the words of its prompt layers, by hash ([the theme kit](theme-kit.md#a-pose-kept-as-approved); GitHub issue 101). While the decision stands, the pose is done in Recipes though its recipe has fields that say unknown, with the note `N is kept as approved by decision, and counted done`; its picture is not stale in Stale by what changed before the decision, with the note `N pose picture is kept as approved by decision against what changed before it, and counted not stale`; and its picture is done in Rebuilds, with a note of the same words as Recipes' over pose pictures. It is never added to the pictures that can be made again. The decision stands only while what it names is so. A pose approved with another picture has a decision that no longer applies and is counted as a pose with none. When its look's pose picks another picture or one of its layers' words change after the decision, the pose is stale again in Stale, whose line says the decision was made against the earlier one, and not done again in Recipes and Rebuilds. A picture the recipe names that the run no longer has is not done, kept or not. From a tool the command's `--write` asks for your yes. The test is `theme_ladder::tests::a_pose_kept_as_approved_is_done_in_recipes_stale_and_rebuilds_while_its_decision_stands`.

A script record's proof. The ladder runs no script: a script runs only on your yes. A record with a script step therefore counts by the proof a run left ([element records](formats/element.md#a-script-records-proof)). When `gp theme element check --run-scripts` has run its scripts and every output equals its file, check adds a line to `elements/proved/ID.jsonl` in the theme's source folder with the sha256 of the record, each script, each input and each output. While each of those is the file's hash now, the catalogue's state for the record's pictures is `complete`, and they are done in Items or Building blocks and counted in Rebuilds among the pictures that can be made again. A changed record, script, input or output makes the proof stale: the picture is back to `recorded` (or `differs`, when its file is not the record's), the stage's line says `its proof is stale:` with what changed, and the step is the run again. Items counted only an approved prompt record or a kept picture before this, so an item made by a drawn or derived record, or by a script, was never done there; now it is done when its record gives the file. A prompt record still counts by its approval alone. The test is `theme_ladder::tests::a_script_record_counts_while_its_proof_holds_and_each_change_makes_it_stale`.

`--json` is the ladder the text is written from: `subject`, `kind` (`rom theme`), `read` (where the data was read), `first_unfinished` (a stage's key, or null), `next` and `stages`, each `{n, key, name, question, measured, not_measured, done, total, unit, finished, notes, not_done, next}`. A step is `{who, says, why, cli, page}` with `who` one of `gp`, `agent`, `person`. `--next --json` is the answer `next` gives for a port ([above](#what-next): `version`, `journey` `rom theme`, `subject`, `stage`, `stands`, `next`, `open`, `facts`), with `why` and the step's text, so the MCP tool `next` with `theme` set to `GAME/THEME` reads it the same way.

The loop sees it. `gp loop steps` lists one step for each theme of a game that has a source folder, after the games' own: the ladder's first unfinished stage, with `journey` `rom theme`, `subject` `GAME/THEME`, `touches` `theme:GAME/THEME` and the gp commands its command line names, so a gp_run write citing the step may run those ([loop.md](loop.md#gp-loop-steps)). The step's id is a hash over every stage's count, so it holds while the counts do. The runner starts no worker on it: its workers are for quest-log rows. Within one process (gp serve, which asks for its page and for its runner every few seconds) a theme's step is derived once and given again until a file or folder under `GAME/themes/THEME`, `THEME-src` or the home's run folder is written: each ask compares their names, sizes and times of writing, a step derived within 2 seconds of the newest write is derived again on the next ask, and two asks at once wait for one derivation. A file changed at the same size with its time of writing set back by hand is not seen until gp serve starts again.

A kept run. The ladder is derived on the call, and nothing in it is read from a kept run. What a kept run gives is the change: `gp progress GAME/THEME --keep` adds a line to `GAME/themes/THEME-src/ladder.jsonl` with the time and every stage's `key`, `measured`, `done` and `total` (`{"gp-ladder":1,"at_ms":…,"stages":[…]}`), unless the counts are the last kept line's. Every `gp progress GAME/THEME` (not `--next`) sets its counts against the last kept line and prints, after the ladder, each stage whose count changed with what it was and how many are left now and then. A stage fell when it has more left (total less done) than the kept run had, so new pictures that come with their records are no fall, or when the kept run measured it and this run does not. A fall is printed as `FELL`, listed in the JSON's `since.fell`, and the command exits 1. `--json` adds `since` (`at_ms`, `day`, `stages`, `fell`) when a run is kept, and `kept` (`file`, `written`) with `--keep`. `--keep` is the one write a subject makes, and gp_run decides it as a write. The file is the theme's, committed with it, so the history goes where the theme goes. The test is `theme_ladder_loop::tests::a_kept_run_is_what_the_next_is_set_against_and_a_fall_exits_1` (GitHub issue 316).

The code is `crates/gp-theme-cli/src/ladder.rs` (a stage, a step, a ladder and its text, for any subject) and `crates/gp-theme-cli/src/theme_ladder.rs` (the twelve stages), with the loop's answer and the command in gp-cli's `crates/gp-cli/src/theme_ladder_loop.rs`. Tests, on a made-up theme in a temp folder with no ROM: `theme_ladder::tests::a_theme_at_each_point_up_the_ladder_gives_its_first_unfinished_stage_count_and_step`, `a_recipe_that_lacks_only_gps_version_counts_with_a_note_and_both_numbers_are_printed`, `a_stage_with_no_data_says_not_measured_yet_and_what_would_measure_it`, `the_json_holds_everything_the_text_says`, `theme_ladder_loop::tests::the_loop_lists_a_themes_step_with_the_commands_it_allows`, `ladder::tests`, `progress::tests::a_bare_game_reads_byte_for_byte_as_template_does` and `agent_shell::tests::progress_with_a_subject_is_a_read`.

Its limits. The catalogue runs every element record's closed steps on each call, and `gp loop steps` derives every theme's ladder on each call, so a theme of hundreds of pictures costs the page's step list that time; it is not measured on a real theme (`GP_TIME_STEPS=1` prints it). A pose made again and kept as it was stays stale, since nothing records the keep. The step for an item whose record is not a prompt names `gp theme element new`, which refuses an id that has a record, and gp has no command that takes the old record away. A theme with no source folder has no step in the loop, though `gp progress GAME/THEME` still answers for it. The page draws none of this yet.

## The ladder

| Stage | The number | Done when |
|---|---|---|
| 1. Source | Of four checks: registered in the game's `roms.toml` (or built from source with a hash `template.toml` accepts), verified, the ROM found in the ROM folder by its hash, and the game's `labels.toml` | All four |
| 2. Memory map | The share of the game-state RAM bytes the game changes in a full playthrough that the state mapping names: the bytes it changes less those the mapping's ignore list leaves out. A byte the mapping names (a field, a slot table, or its `[cells]` level grid) is game state whatever the list says. A slot table's flags are counted by their `active_stride`, so the bytes between two slots' flags stay unnamed | Every game-state byte is named |
| 3. Objects | The share of the object kinds a full playthrough shows (each slot table's ID byte in a live slot) that the model has. Also: how many of those a scored clip measures | Every kind is modelled and measured in a scored clip |
| 4. Levels | The share of the game's levels (the mapping's slot levels, else the model's) the model has. The starts the rebuilt game can begin at aren't counted in gameprinter yet | Every level is in the model and every start can begin |
| 5. Mechanics | The share of the model's facts whose evidence cites the game's code. Also: the open missing-mechanic findings (unanswered questions that carry one, a part counted once) | No finding is open |
| 6. Clips | The share of the code addresses a full playthrough runs that the game's corpus clips run on the original, each from its start. Also: the mutants a kept clip catches, of those the corpus names | The clips run all of it, and every mutant is caught |
| 7. Behaviour | The share of the clips gp serve's background work has scored that are exact. Also: behaviour fidelity and frames together | Every scored clip is exact |
| 8. Picture and sound | Picture fidelity, once gp serve keeps a screen score (it doesn't yet). The picture-gap groups (`gp picture`) and sound aren't counted yet | No picture-gap group open |
| 9. Whole game | The rebuilt game started from the original's state at the playthrough's first frame in play (the start translation, carrying every loaded object), then the full playthrough's input on both in lockstep: the frames before the first frame any measure parts, as a share of the frames compared. Also: level by level, each from the original's state at that level's first frame in play to the next level's, the frames before its first part (a table, and their sum as a share); and the frames on which every measure agrees when the rebuilt game is put back after each part (resync mode) | 100%: the whole playthrough plays identically |

A stage that can't be computed from what exists says "not measured" and gives the command that measures it. Numbers are rounded down, so 100 means all of it.

"In play" means the frames the player controls: `observe.toml`'s `control` when the model has one, else the mapping's `start`, else every frame the game reads the controller. On the NES the stack page (`$0100-$01FF`) and the sprite page (`$0200-$02FF`) are left out of the RAM count. The playthrough is the longest store recording of the game's ROMs unless `--playthrough` names one.

## On an arcade romset

The original is gp-arcade's board, through the platform seam (`OriginalRuntime`), and every stage reads the game's own mapping. The RAM counted is the board's 2 KB of work RAM at `E000`, by its index from there (a mapping or label address `E123` is byte `$0123` of the count); nothing is left out of it. The code is the main Z80's instruction addresses from gp-arcade's trace (the features `gp coverage` reads, `crates/gp-cli/src/covered.rs`). The RAM roles come from the main Z80's trace and access log (`crates/gp-cli/src/ramrole_z80.rs`), classified by `gp_nes::ramrole`'s own rules: a call is a `call`, `rst` or an interrupt's handler, returned once the stack pointer is back; the controller is read by an `in` from ports 00 to 02 (the coin and start and the sticks, not the dip switches at 03 and 04); a sound write is an `out` to the sound board's latches (1C to 1F); a picture write is one to sprite, video or palette RAM (E800 on); the stack's own accesses aren't counted. `--write-ignore` writes each entry at its E000 address.

## The memory map's ignore list

Many RAM bytes the game changes hold nothing a model needs: the controller's bits, a frame counter, a value a routine works with and drops, the sound driver's state, a pointer. The mapping's `[[ignore]]` list (schema 21, docs/formats/state-mapping.md) names them, each with its role and why, and stage 2 counts the rest. The list is written by a deterministic classifier, not by hand: `--measure` traces every instruction of the playthrough on the original (`gp_nes::ramrole`), and `--write-ignore` writes what it says. This is the NES's. The rules apply in this order.

| Role | Rule |
|---|---|
| `sound` | Only the sound routines touch it; flagged for review when the game writes it and only they read it (a sound request). A sound routine writes an APU register, directly or in a call, and never a PPU register; a routine only sound routines call is one too. Calls are read from `JSR`, the interrupts, `JMP ($nnnn)` and the stack pointer, and the labels' routines name them |
| `input` | Written by a routine that reads $4016 or $4017 and writes no PPU or APU register, or its value is such a byte masked on at least 99% of the frames it is written (flagged below 100%), with the controller's bits varying |
| `counter` | At least 99% of its changes are +1 (or -1), it changes on at least half the frames it runs (a pause stops one), and it wraps at least twice |
| `scratch` | No frame reads it before writing it, or (flagged) at most 1 in 100 frames do, or what a frame reads first is always one value the frame before left. Written and never read is scratch too, flagged |
| `pointer` | Scratch that the code uses as a pointer (`($nn),Y`, `($nn,X)`, `JMP ($nnnn)`) or loads into X or Y to index with, on a quarter of its reads or more |
| `state` | The rest: live across frames |

A byte the mapping names never goes in the list. The stage also says how many bytes the list leaves out by role, how many are flagged for review, and when the last trace and the list disagree. Write the list again after the mapping or the playthrough changes.

## Proposing the rest of the mapping

Stage 2 fixes which bytes the mapping should name: the game-state bytes, those the playthrough changes in play less the ignore list's. `gp progress --template GAME --run RUN --propose-mapping FILE` proposes a mapping row for each of them the mapping doesn't name yet (issue 67, the first gap of issue 65). The bytes, how they group and what kind of number each holds are gp's, so the measure every score compares through isn't an agent's to choose. Only each row's model path is left to the agent, who names it into mapping.toml. The code is `crates/gp-cli/src/mapping_propose.rs`.

The bytes are the game-state bytes the mapping doesn't name, less those the measure's trace says aren't game state (input, counters, scratch, sound, pointers) even when the mapping has no `[[ignore]]` list yet. `--propose-all` proposes for every game-state byte, the named ones too, as against an empty mapping, and says how many of the mapping's RAM fields a proposal has the same bytes as (issue 67's second number).

It needs a measure (`--measure`), whose playthrough it plays again on the original, keeping each unnamed byte's value on every frame in play (the same window as the measure, `crate::progress_measure::histories`). `--playthrough` names another, and must for a measure taken on a baseline file. It never writes the mapping, and refuses FILE when FILE is the mapping. The rules, in this order:

| Rule | When |
|---|---|
| One number of several bytes | Each byte's next more significant one changes only on frames the byte wraps (0xFx to 0x0x or back; 0x9x to 0x0x or back for decimal digits; or from the top eighth of the values the byte holds to the bottom eighth or back, for a byte that carries before it fills, as a clock's seconds at 0x59), and it wraps at least once. Either way round in memory |
| `flag` | One byte holding 0 and one other value |
| `names` | One byte holding at most 8 values, each held 16 frames or more on average; the values are listed for the agent to name |
| `bcd` | Every value two decimal digits (both nibbles 9 or less), and at least 10 values for one byte |
| `number` | The rest, `signed` when one byte crosses zero in steps of 32 or less and never holds 0x60 to 0xA0 |

A byte that held one value over the whole playthrough (written and put back inside a frame) gets no row; the header and the command's line say how many.

Each `[[proposal]]` in FILE has its `ram` (least significant first), `kind`, `values_seen`, `changes`, the first frame in play it changed on (`first_change`), its `values` when there are 8 or fewer, the RAM `labels` labels.toml has for its bytes, and a `[proposal.field]` that is a mapping field but for its empty `path` (a `bcd` field's bytes most significant first, as the field reads them). An arcade board's addresses are written from E000. The same measure and model write the same file.

Its limits: a number whose low byte never wraps in the playthrough comes out as separate bytes; the slot tables' bytes are `gp track --propose-slots`'s and the level grid isn't proposed; a byte the title or attract frames use but play doesn't isn't seen.

## The whole game from the original's state

The rebuilt game starts from the original's state, translated at the first frame in play the playthrough reaches, as a start does (docs/interpreter.md, "Many starts"), so a value the model's power-on state holds differently from the original no longer parts on the first frame. Each level runs the same way from its own first frame in play, to the next level's start. The one pass on the original keeps a copy of it at each start, so no run replays the frames before its own. gameprinter runs them one after another; game-printer ran them side by side on the pool. Two measures of the same model give the same numbers.

The levels are the mapping's slot levels as the playthrough meets them, so a level played twice is two rows, and an area the level conditions read as another level is a row of its own.

## Donkey Kong and Tapper, 2026-11-13

Donkey Kong: Original Edition, against `dk-clear-25m-arcsprites` (the first stage cleared, 3,674 frames), with the game's module, in 4 min 38 s on a debug build (most of it the 114 corpus clips on the original). game-printer's `gp progress` on the same recording and model gives the same RAM, object kinds, code, levels, roles and whole-game numbers.

| Stage | Number | What it says |
|---|---|---|
| 2. Memory map | 28% | 116 of 411 game-state bytes are named; the trace says 241 more aren't game state |
| 3. Objects | 100% | 5 of 5 kinds the playthrough shows are modelled |
| 6. Clips | 100% | The 114 corpus clips run all 3,799 code addresses the playthrough runs, and 2,987 it doesn't |
| 9. Whole game | 38% | 1,419 of 3,671 frames play identically from the original's state at its frame 4, then they part at frame 1,423 on the third barrel's tiles and place; put back after each part, 3,618 of 3,671 agree (98%) |

Tapper (the Budweiser set), against `tapper-five-levels-arcsprites` (10,933 frames), with a module built from the games checkout, in 143 s without the clips: 11 of the 1,255 work RAM bytes the game changes in play are named (the mapping names the bartender and the score); the whole game plays identically for 866 of 10,839 frames from the original's state at its frame 95, then parts on the player's place across and height at frame 961; put back after each part, 10,758 of 10,839 frames agree (99%).

## Limits

- The RAM count is the bytes that change. A byte written with the value it had isn't seen.
- The ignore list's rules read one playthrough. A byte the playthrough never reads may be read elsewhere (it is flagged), and a short one may not wrap a counter twice.
- The frame boundary is the PPU's vblank start. A game that does its work in the NMI keeps a frame's work in one frame, except on a lag frame (the 1-in-100 slack for scratch); a game that works in its main loop across the boundary would show more live bytes.
- The NES powers on with RAM cleared (`PowerOn::default()`), as the lockstep does. A game that seeds from uninitialized RAM needs the recording's power-on fill first.
- Mapper banks aren't in the code count, nor in a routine's key: an address is the CPU's.
- `gp progress` doesn't read `gp agent bench` yet, so the effort lines game-printer printed beside the ladder aren't here.
