# Changelog

Each release of gp has a section here, `## gp VERSION` (a date may follow), and its GitHub release's notes are that section. A release is refused before it is cut when its section is missing ([docs/release.md](docs/release.md)). Add the next one in a commit to main before `just release`.

## gp 0.1.40

gp makes original games with no ROM as well as ports: views with depth, a pointer and a stick, a game's own code, and a page that plays each change.

Original games. A game with no ROM is an ordinary kind of game. `gp game new NAME --empty` starts one with no games folder, and it is named by its name from any folder. It gets an original's steps and its own baselines hold it: `gp validate`, a landing's checks, `run_preview` and the runner take it like any other. `gp template check` holds it to its own built image. A remake's numbers are fitted to its earlier build with `gp game compare`, which plays two gp games on one input and says where they part.

Tuning by playing. The page builds and plays each change to a game's files, going on from the person's place when a save fits. KEEP lands the change as one commit, DROP puts the game back, and the page says what differs. A setting can have a range on the settings screen.

A game's own code. `gp game hooks` adds a hook crate, with fixed-point sines, a divide, a slide, a spring and a bounce. A game has a block of state of its own in the world, up to 256 KiB. `gp game share` builds and ships a hooked game's module. A hook starts a pose sequence by name.

Views. A view places what it draws: oblique, radial with lanes at any angle, and perspective from a camera that stands, moves or turns, with a floor, a ceiling, sky and a plane that turns. Far layers slide with the level's camera, and a theme says where a level is sky. Words are drawn in a theme's own typeface, a box of any size comes from one small picture, and an event starts bursts of particles.

Input. A game reads a pointer and an analog stick. Recorded input holds them, a search and `gp clip feasible` know them, and the page reads them the same at any size.

The two painters. The page's painter and the tools' agree on scaled, turned and leaning pictures, per-line layers, panels and far layers. `gp theme look painters THEME --game GAME` compares them on a game's own theme and holds each picture and each whole frame to 16 at most and 2 on average. It runs in the headless shell; installed Chrome's canvas is a little over on some scaled cases (issue 407).

Themes. `gp theme build --check` names a picture drawn with no transform that is not made at its box times the scale, and `--resize --write` remakes it by the nearest pixel. A data layer's pose names its picture in the model. `gp theme pose clip` makes a pose's clip from a video. The theme kit lists the poses a machine's states set, and `gp theme data` lists a data layer's names.

Sessions. gp's MCP server shows what gp can do before a session's first answer (`orient`), with the link that plays the game. `search` answers what gp can do and how. A folder's own `.mcp.json` gives any session there gp, and `gp loop health` lists each account with none. `gp_run` ends a stalled command.

The mechanic page. A session clip has a strip under its bar that shows where the game state differs from the original, with the measures and both values. A clip's review keeps no pictures and has one route; `review.json` is gone.

The loop. A row's brief is chosen by what its game has. A landing verifies the stages it changed. `gp loop clean` takes old hashed copies too. The play build uses the published gp's own pieces.

## gp 0.1.39

The public page's release check passes again, and the page shows what an install found.

The page. A game played from a ROM installs once a ROM is picked. The install's notices (a link's part left out, a theme not offered, the copy in this browser used) were never shown; the install says them as it ends. An install that fails says so. The share link and the themes left out read what any install found. A page with analytics on loads PostHog's library once the page has loaded and is idle: before a ROM is picked the page fetches 0.6 MB, under the check's 1 MB with everything counted.

The page check. Five sections still waited for an install at page open and ask for it now. The check's scratch copy of the registry has no origin, so `publish-game.sh` takes it.

Refit. A refit from the pose run a theme's source folder keeps is tested end to end on a made-up theme: it fits the pictures the home's whole run fits, byte for byte.

## gp 0.1.38

A theme's ladder keeps its history, and a refit works from a games checkout alone.

The ladder. `gp progress GAME/THEME --keep` keeps the run's counts in `THEME-src/ladder.jsonl`. Every later call says which stages changed since the kept run. A stage with more left than it had is marked `FELL`, and the command exits 1.

Refit. `gp theme refit` fitted a pose read from the pose run in a games checkout as a sheet's own drawing: wrong scale, wrong crop. The fit asked a file that only the home's run folder keeps. Every cell a refit pastes now counts as pasted, and the fit also reads the pose's own record. With no run in the home, refit reads the theme's source folder's pose run and the checkout's theme. It still needs the kit made from your ROM, and says the two commands that make it.

## gp 0.1.37

A model says an object table's rules, timers, sound requests and input filters, and the code listing counts by clip.

Object tables. An entity's bodies are taken in the order of a slot number in a word (`slot_order`). A transition takes `reach`, a touch between two entities by distances, in slot order, one a frame, and `past`, a body's x passing a bound from a table row. A transition's frames come from a byte of the body's word or of a body related by slot. A body moves by an 8.8 speed with its x a byte (`byte_move`). A step or an action makes a body in the first free numbered slot (`spawn`). A test holds when some or no body of an entity passes tests (`any`, `none`), and a counter follows the count (`count_of`). A scene run by a body's transition binds that body as `caller`. `set_where` writes to every body that passes tests, and an actor's `bind.where` takes the same tests.

Time and order. A timer list holds calls of scenes put off by a delay, counted in named states (`timer`). `frame_order` says the order of scenes and rule machines in a frame. A state mapping runs scenes once a start is loaded (`[[load]]`).

Sound. A step, an action or an event asks a sound board for a request byte. The requests wait in a queue and go to the board's latches as the next frame starts (`sound`).

Input and counters. A stick is filtered to four ways (`four_way`). Input actions come from a counter's bits while tests hold (`from_counter`). A transition is taken on the frame an input is let go (`released`). A counter carries into another at a limit (`carry`). A `set` takes its value from a table, a code byte or a param (`set_from`). A player stands in one of several rows and moves between them (`lanes`), and bobs as it walks (`run.bob`). A mapping field is found by matching a table row's columns.

Tools. `gp code listing` takes a game's name for its ROM, counts each routine by clip over the clip's own frames with `--by-clip`, lists the routine holding an address, and counts a routine entered by a jump. `gp model mechanics` takes `game` and shows the records of a game's own hook crate.

The state. The world's state gained timer lists, the sound queue and the stick's filter, so its version changed. A state saved by an older gp is refused.

## gp 0.1.36

A clip on turns swaps on the game's frame, and a theme's own lines are records.

Board sprites. A clip with `clock = "turns"` showed its next picture a frame early on a board whose sprites are a frame behind. The frame is now drawn with the count of turns as it stood with the bodies drawn.

Themes. A theme's settings say art.txt's head, its `limit` line, its scenes and the made-from facts' head as records: `[build.head]`, `[build.limit]`, `[[build.scene]]` and `[build.made]`. The plan's entries `head`, `limit` and `scenes` place them. A theme can now build with no copied line of its own. An older gp refuses a theme that has these records.

## gp 0.1.35

Scenes in a hook's turn, and arithmetic on board values.

Scenes. A hook steps a scene on `while_counters` in its own turn with `cx.step_scene(NAME)`, and the scenes system does not step it again that frame. A scene on `while_counters` with bound actors can be run at once by a `call`, a `run:` action or a hook. A scene's `enter` list says the step a start enters it at by tests on counters, and a state mapping's `[[scenes]]` entry with no `place` uses it.

Board sprites. A byte source takes `times`, `plus`, `minus`, `and`, `or` and `xor`. `row_from` is a whole source, so a row can be a sum. A `when` byte test reads a byte of a `rows` slot. A clip with `clock = "turns"` goes on each time the body's `turn_on` byte runs out, and `turn_from` gives the count a start loads.

The state. The board's state gained the clips' turns, so its version changed. A state saved by an older gp is refused.

## gp 0.1.34

Theme format v1 holds a fit's facts and gives a room's cells a depth.

Actors. A pose holds the made-from facts a fit writes: `kept`, `not_placed` and `placed_with`. A pose's picture, fit and check take notes. `gp theme migrate` moves all of them, so no made-from or frame-check fact is left behind.

Rooms. A piece laid by cells takes `lane`, `distance`, `over_actors` and `over_unplaced`: its cells are drawn again in depth order with the bodies, which is what a version 1 `room_front` box did. A text line says a counter's tile that is no digit. A data layer's room names other screens it places whole with `placed_screens`.

## gp 0.1.33

Theme format v1 says the last lines a large theme held as text.

Actors. A pose takes `on`: the rooms it is drawn on and an x range. An actor takes `[[under]]`: a cycle drawn under its body on some rooms. A pose takes `mask`, and a mask now holds on a screen drawn by place too. `gp theme migrate` moves these lines and keeps a `-0` offset as it was read.

Rooms. A piece's `picture` and a room's `placed` write their made-from facts. The notes of a room and of a piece laid by cells are written above their lines. The stage room says the `stage` line and its stage pieces. The text room says its letters, counters and text lines as parts.

## gp 0.1.32

Theme format v1 says what a large theme's records hold.

Migrate. `gp theme migrate --data SET --write` moves an actor's lines to poses: its pictures, `with`, `also`, `timed`, `when` and `recolor` lines, its made-from facts, its frame checks and its notes. It keeps a line only when the record builds that same line and lists the rest by name. It rewrites the build plan, so the theme builds after it.

Actors. A pose names its picture record, and the build writes its made-from and frame-check facts. A pose takes `with`, `also`, `timed`, `when` and `recolor`. Every record takes a `note`. A place reads its lane from a counter or a body's field.

Rooms. A version 2 room's pieces draw the screen in place of the board's own, and the look check counts them. A piece is laid by cells with a fill or a mask, takes frames, tests on counters, drift, scroll and alternatives, and may be for some ROM sets or several screens. The view is per room: a version 1 room keeps its cut rules beside rooms in pieces.

## gp 0.1.31

Scenes and board sprites read more of the game.

Scenes. `while_counters` runs a scene while its tests on counters hold: it starts when they come to hold, keeps its place between frames and stops when one fails. A value takes `div` and `rem`, and a divisor of 0 gives 0. A hook reads where a model scene is with `cx.scene(NAME)`.

Board sprites. A value read from a body can be read from a counter (`counter`) or from the first live body of another entity (`entity`): in a `when`, a frame, `row_from`, and a sprite's picture and flags. A `when` byte test takes `clear`. A clip's `first_from` and `count_from` start and run it from a byte. An extra's picture, flags, offsets and repeat count take the same values. A board's clips, extras, pools and groups are now checked in a model with no `[present]` table too.

## gp 0.1.30

A model in parts. A game's folder holds `model.toml` and, optionally, part files `model/NAME.toml`, read as one model. `gp model fmt` keeps a model's layout: with a `model/` folder it writes each level's board to `model/board-LEVEL.toml`, the scenes to `model/scenes.toml` and the evidence to `model/evidence.toml`. `gp model split` makes the folder and `gp model join` goes back. A key given in two files is refused with both named.

## gp 0.1.29

A scene reads a `rows` slot. `table = "SLOT"` with no column is the slot's bytes in row order, and `row` or `row_from` is the byte's place among them. A place past the end reads 0.

## gp 0.1.28

Model text for what a port's hooks place, script and draw.

Scenes. A step writes a counter or one byte of a word, with `sub`, `xor`, `and` and `or`. A step is passed over by `when` and a `goto` jumps to a label. An actor is several bodies, a body made by a step, or a body the level already has. A scene with no `while` is callable: by a `call` step, a rule's `run:` action or a hook. A wait with frames and a test ends on the first.

Rules and counters. The actions `set-all:`, `copy:` and `gone-next:`, and a state's `hides_next`. A transition's `after_from` reads its frames from the ROM's code, a table or a counter. A counter's `of_state` and `time_of` follow a game machine.

A start in the middle of a scene. The state mapping's `[[scenes]]` gives the bytes of the address a wait goes on from and of the frames left. The start loads the scene's step, wait and calls.

Board pictures. A board sprite's `clips` take pictures in turn by the body's clock or its place's. An extra sprite takes `when`, `hidden_states`, `y`, `offset_facing_left`, `nudge`, `repeat`, `anchor` and a block of `present.board.entry_pools`. `present.board.groups` draws objects that are no body. `present.board.screen_by` picks the screen by a counter. A colour cycle with `when` is played, and a mapping loads its step and wait by `present.cycles[i]`.

The state. The model's state gained the scenes' calls and the board's clocks, blocks and cycle steps, so its version changed. A state saved by an older gp is refused.

The web parity check also plays a made-up model that uses the scene, rule and counter features.

## gp 0.1.27

`gp theme migrate` moves a theme's structured records to format v1.

The move. `gp theme migrate GAME THEME --data SET` takes each version 1 actor to version 2 and puts the board's names it held in its body of the game's data layer. The verdicts go to their one store in the same run. A dry run is the default.

What is left. Every block of copied lines of an actor or a room is listed as not moved, with its record and line count. Nothing of it is written.

The build. `gp theme build` gives a version 2 actor its body's names back, so the lines made from the actor's data are what they were.

Records. A picture record says a hand step after its call (`[[hand]]`: edited, uploaded, snapped or nudged), and approving an element's hand-made candidate writes it. A picture and a verdict keep fields they do not know under `optional`. A gp before 0.1.27 refuses a record that has either.

## gp 0.1.26

Both painters draw format v1: the page's and the tools'.

Depth by place. A theme with a view is drawn by the places of its actors and its rooms' pieces. An actor is in front of a piece or behind it by where each stands, so one piece hides one actor and stands behind another. Such a theme reads no cut rule (`#+ room_front`, `mask_sprite`).

A transform. A pose or a piece with a transform is drawn turned, scaled or sheared about the middle of its box. With none, a picture is drawn as before, pixel for pixel.

A per-line layer. A picture drawn line by line, each line with its own row, scale and shift, in both painters.

The build. `gp theme build` writes the view, the places, the pieces, the layers and the transforms into art.txt as `#+` lines. The build plan names the view (`view` in `[build]`). A per-line layer may name its room. An older gp passes over the new lines.

`docs/formats/format-v1.md` has the lines and what "the same" means for a per-line layer.

## gp 0.1.25

The first build of format v1: a theme's records in the game's terms, on Moss Hop, the test game. Nothing a theme draws changes yet. No painter draws by the new records until the next release.

Actors. A version 2 actor (`gp-actor 2`) says which body of the game it is, where that body is (a lane, a distance along it, a height over it) and which picture it shows in each pose. It names no sprite of the board's. A version 1 actor reads and writes as before.

Rooms. A version 2 room (`gp-room 2`) is a list of pieces, each with a place. An actor is in front of a piece or behind it by their places, so one piece can hide one actor and stand behind another.

New records. A view (`gp-view 1`) turns a place into a place on the screen; its one kind is `flat`. A per-line layer (`gp-line-layer 1`) is a picture drawn line by line. A pose and a piece may carry a transform, the identity when left out.

The data layer. `GAME/data/SET.toml` (`gp-data 1`) holds the board's pictures of each pose of each body. A theme's build plan names the set, and `gp theme build` makes the `pic` lines from the actors and the set. The same actors build on another set with no change to their records. Moss Hop has its data layer.

Checks. `gp theme actor check` refuses a version 2 actor or room that names a sprite of the board's or keeps copied lines.

An older gp refuses a version 2 actor or room by name. `docs/formats/format-v1.md` says the rest.

## gp 0.1.24

Eight small leftovers of the work before the rebuild.

The page. A jump to a frame on an arcade board draws the frame before it first, so its sprites are the ones playing through draws. The pose workspace has SEND BACK with a box for the words, on a pose that is not approved. A row set done with `gp mechanic queue` closes its report from play at once. Browser tests now hold a report's row and link, REPORT CLOSED, WHAT IS THIS? and UNLOCK.

Verdicts. A reject through `candidate_review` writes a refuse verdict and no send-back. The pending list, the pending page and `candidate_show` say the picture was rejected. A reject needs the games checkout, where the verdict is kept.

Commands. 36 hidden commands that only a guide named are gone, and a test refuses a hidden command with no caller. The scenario ladder is called scenarios in code, the page and the docs; the refine, auto and score JSON hold the list under `scenarios`, and an older saved state is still read.

Ladders. Each ladder has a reach test: every rung is led to by `next`, a journey or a hint. Three rungs nothing led to are reached now: a new game's name, and a host's share and page steps.

Checks. A push of words alone builds no Rust and runs no Rust test on GitHub; the next full push runs the tests that read the docs. `gp loop health` says how long main's checks were red in the last week.

## gp 0.1.23

`gp bench clips` runs on Moss Hop, the test game, in about a minute and a half, so the bench needs no ported game. Moss Hop has a clip corpus of eight clips (`games/mosshop/corpus/`), and a bench file can lay a corpus over its template with `[bench] corpus`. Two faults that stopped it are fixed: the bench's copy of a template gets the `package.toml` the corpus tools read, and `gp corpus reduce` counts a model with no stage counter as one stage. A slow test runs the bench both ways and holds that the same mutants are caught with and without stopping at the first worse clip.

## gp 0.1.22

This release clears the ground before a port and its theme are rebuilt: the faults an audit found in paying, writing and publishing, the words that were no longer true, and one file for every ladder.

Paying. `gp theme picture regenerate` and `gp theme picture edit` ask before they spend, as `gp theme pose make` does, and an agent's call waits for the person's yes. Two GENERATE presses on one pose pay once. Every image call picks a seed, sends it and keeps it on the candidate and the record, and a regenerate sends it again; a call taken up from the ledger after a cut-off keeps the seed it was sent with. Every call that returns a theme picture is snapped to the theme's palette and grid with its raw output kept: an element's call, a sub-cell, a sheet, a picture and a free call. `gp theme picture snap` snaps an earlier candidate from its kept raw output with no call. A yes that gp serve ran is never run again because a publish landed while it ran.

Writing. A claim that could not be written is not reported as taken. The worktree sweep keeps a branch when git cannot answer. `gp theme migrate --write` no longer stops at version 2, and it rewrites a theme source's `enhance.json` to name the home as `$GP_HOME`. The home's shared files are written whole (a temp file, then a rename). A one-shot gp of a build older than the published one makes no new row, claim or card; gp serve, a gp mcp server and a worker are never refused. `gp theme pose keep` and the recipe fill make a commit in the games checkout and refuse a record the person has edited. A worker never commits or publishes in the release worktree. `gp clip play --write` saves no clip when its goal was not reached.

The page. The page server refuses an address that reaches outside a run's folders. A report from play opens its workspace and closes with its own row. WHAT IS THIS? is on the screen page under gp serve. The page's own server answers its asks, steps and scoreboard, and `?review=LEVEL` reads a level by its name and says so when there is none. In full screen the touch pad stays on top. A theme's files are fetched as the game draws them, and the page says which themes play offline. The pending page keeps what the owner was shown with a verdict, shows the agent's note, folds a cell's earlier rounds, shows a fit and its faults and the other colour banks beside a candidate, and holds a refit of an approved pose as a round to approve or send back.

Publishing. `gp page build` never clears its source folder, and each publish stages in a folder of its own. A reindex of a scratch registry (a plain folder) writes no published record in the home. The page check that needs no ROM runs on a page from `gp page build` too.

The agent's path. Every ladder's steps are data in one file (`gp_mcp::ladders`), and `gp progress --next`, the hints, the host steps and the page read it. The first line of `next` and the server's instructions send an ask about a picture to the pending page. Scenes are a step of the port ladder's Mechanics stage. `gp capture` reads gp serve's address from `serve.json`. Mechanic approve cards have a kind of their own and do not hold the stop hook.

Truth. The scoreboard, `next`, a worker's done and `gp loop health` read clip scores from gp serve's background store; nothing reads the old gate's `status.json`. `gp loop health` reads the release worktree and names each worker branch main lacks. Six more readers refuse a record of a newer format. The old tool gate's and train's card kinds, `RunHeld`, the lock-wait record and other code with no caller are gone. A check holds that gp's code, tests and scripts name no ported game or theme (`scripts/check/no-game-names.py`), and another that every template's model is in canonical form. The docs and the site say what the code does.

## gp 0.1.21

One fix from the page walk, so this release holds the whole of the two epics (issues 170 and 275).

The toggle on a picture gp snapped to the theme's palette and grid is a button like the page's others: SHOW RAW and SHOW SNAPPED on one line, with the snap step as its title. It was the browser's own grey button on two lines. The page check now opens a snapped candidate and presses it.

## gp 0.1.20

Two fixes found walking the pages of 0.1.19, so this release holds the whole of the two epics (issues 170 and 275) with them.

The screen page's report of what it shows is no longer refused now and then: two reports at once shared one temp file, and the second got a 400. The page check plays the touch pad on a game with its own pictures when no ROM is there, in the check that needs no ROM. The version stamp's commit after a release has a short subject, so `just release` ends by itself.

## gp 0.1.19

This release holds the two epics of the 2026-12-05 review (issues 170 and 275): how gp runs, a theme's records, the agent's path and sharing.

Running gp. A publish never goes backwards and is logged (`bin/published.jsonl`); gp serve checks a new build before it moves onto it and records where it runs (`serve.json`), so `gp_run` and the page find it. `gp loop health` names each problem: parked trouble, an old pinned build, dead worker records, the session's gp mcp, folders over 5 GB, the day's usage. The tool gate, the train and `gp model gate` are gone: a commit lands a change, and `gp clip check GAME --since REV` holds the clips it can move to the game's scoreboard and plays the locked looks again. A commit's subject is 72 characters or fewer and ends with its issue number (`.githooks/commit-msg`, `just check`). `just release` runs from any checkout. Only a paid call and a publish ask the person. The tools' own rows live in a quest log named `tools`. Two sessions that write the same row or file are told (claims and base versions).

A theme's records. Every record says its format and version (`gp theme migrate`, `gp theme formats`). A pose, an element, an actor, a room, a behaviour, a sound and a verdict are record types of one crate, `gp-theme-records`. A pose's run lives in the theme's source folder (`gp theme pose move`), and every paid call it made is in its ledger (`gp theme pose calls`). `gp theme build` makes a theme's `art.txt` from its records and `--check` holds it to them. An actor is a record of its own with its pictures, depth and behaviours (`gp theme actor`), a sprite's part can run frames of its own (`frame every N`, `frame age`, `frame board`), and a bank sibling can be a recolour of its like. Every approval-like fact is one verdict type that holds only on the picture it names (`gp theme verdict`). `gp theme grade` checks a candidate's pixel size, added parts and palette against the approved picture. `gp theme picture regenerate` makes a picture again from its whole recipe, and `nudge`, `upload`, `edit` and `mark` change a candidate by hand with no call. After every image call gp snaps the output to the theme's palette and pixel grid and keeps the raw output. A region edit sends the pose's own references and takes a part or a colour as its region. `gp theme pose guide` makes line and part guides from a pose's original. A shipped theme with no run is adopted with `gp theme element adopt-shipped`. A `mask_sprite` line takes `edge=art`.

The page. POINT AND TELL reports what is under a box of the screen as a row with its frame. RECORD VIDEO records the screen page, and FULL SCREEN fills the window. A question to the person needs a clip or a picture, has LATER, and a handed-off clip is played against its row's goal. REVIEW LEVEL opens one page a level with each clip beside the model and its differing frames marked. The pose workspace groups poses under their actor, shows a candidate raw or snapped, and its pending page has KEEP. The public page installs a game's files only after a ROM is picked, plays on a phone with a touch pad, and sends no analytics unless its build is given a key.

The agent's path. `gp mcp setup` reads the Claude Code account and the checkout carries `.mcp.json`. The server's instructions fit 300 words and start every session the same way. MCP replies carry pictures: `picture_show`, `candidate_show`, `actor_sheet`, `actor_make`, `picture_edit`, `candidate_propose`, `candidate_review`, `scene_find`, `scene_check` and `search` are tools. `gp search` and `gp index` search the docs, commands, issues and rows. `gp --help` and CLI.md list the 146 public commands; the others still run by name, and a test fails when a public command is reached by nothing. The words lint holds the docs to gp's real commands. Stores nothing read are gone with their commands (`gp theme character`, `cast`, `scenery`, `steps`, `gp theme picture propose`, the legacy theme index with `gp theme publish`, `fetch` and `list`, `gp input-log fork`). The theme commands are a crate of their own, `gp-theme-cli`.

Porting. A model has scripted scenes (`scenes.NAME`): `gp scene find` drafts one from the code a clip ran, the scene plays in the model and on the page, and `gp scene check` holds it to a clip step by step. The saved state's version changed with it, so a baseline's digest is written again (`gp interp baselines --write`). An arcade board is a trait a second board can implement. `gp clip play` plays the original from a clip's start or a presses file by the game's own counters and can save the play as a clip, `gp capture` runs are started, watched, steered and pruned, and `gp recordings retire` sets a recording aside.

Sharing. `gp page build`, `gp page check` and `gp page deploy` make a page of your own from the page gp carries, with no checkout. A theme is shared by a link that names your registry (`r=`). `gp registry publish` reads the name and version from `package.toml`, and `gp registry send` sends a change to a published game as an issue with a patch. `gp package check-sources` names each copied fact that disagrees with its source, and `gp package scan` fails on one. `gp theme recheck` takes `--registry` and writes the by-game list.

## gp 0.1.18

gp serve no longer starts a second games runner when it can't tell whether one is running (a `pgrep` that fails is no answer, not "none running"). A cargo build lock gp looked at, and a row's talk in the quest log, are written and let go whole, so a worker's talk is never read half-written and a build folder isn't left locked by a process another one started.

## gp 0.1.17

A demo video can show a theme's scene: `node scripts/web/demo-record-scene.mjs URL SCENE THEME OUT.webm` records a scene by its name with its tune, checks the recording as a clip's is, and a cut plan places it (`[[part]] scene = "credits"` in `demo-rooms.py`, `show = "whole"` in `demo-cut.py`).

The demo recorder starts the picture and the sound together on the clip's first frame: it stands the clip at its start and waits until the page draws smoothly before it records and plays, where it used to start as the clip looped back and lose the first ~0.7 s of picture. Its check also names a picture that stands still, a sound track that starts after the picture and a file that ends early. The first pass before a recording is gone.

A board's one-frame sprite lag is a setting a game can change, `[present] board.sprites_lag` (0 or 1, default 1, so nothing changes unless a game sets it), and a run stepped from power-on hands over the frame before its start only in the start's scene, loaded as the start is.

`gp loop clean` and gp serve's hourly sweep clear the object files that later incremental builds replaced in the checkout's own target folder (they had grown to tens of GB), keeping each crate's newest set and leaving a folder a build holds.

A clip that starts before the game is in play (in the boot) no longer shows an error on the screen page: the model joins where the game is and stands still till the clip reaches it.

## gp 0.1.16

A pose's picture can be changed in one region and left as it is everywhere else. `gp theme pose edit` takes the region and words for what it should show, and can hold the change to a palette; the pending page has EDIT A REGION, where you mark the place on the picture and say what goes there. Its paid button says what it costs, as the page's other paid buttons do. `gp theme models` lists what each image model takes, and an item's dry run prices each reference its call sends.

The screen page starts the model beside a clip taken with a lead at the clip's own start, where `gp clip score` starts it, and plays the lead's frames on the original alone. It starts a board's sound where the loaded state's next send is news to it. gp serve keeps what it makes from a corpus clip under the clip's input as well as its ID, so a clip made again under the same ID is served as it now is.

Fitting a theme: a figure the recorded plays show from parts of two poses gets a cell of its own; a part held by a `#+ with` rule goes with the figure its rule names before a nearer one; a pose made only of parts other poses own is fitted as held copies; and a key step by a colour leaves clear what an earlier step cleared.

A clip's first frame on a board draws the sprites the original's board shows: the run lags from the frame before the clip's start, translated and loaded as the start is, and `gp picture` no longer counts a blank board sprite as shown. A `#+ room_mask` line can take `edge=art`, so a masked piece's edge is cut by its own picture at the art's scale rather than in steps of a game pixel. The screen page's load watchdog doesn't count time the page was busy (a large theme decoding) as the model's silence. The demo recorder writes its file with a length and says at the end whether it is whole: frames missing, a late first picture or 5 s of silence are named and it exits 1.

`gp author`, a prototype whose only mode was a dry run, is gone. The docs no longer promise commands that were never built (`gp record --model`, `gp mechanic status`, `read` and `check`, `gp package rederive`), and they say what is built: `--recording` on `gp interp translate`, `moments` and `slots`, and `assets_export` as a finished tool rather than a prototype.

Also: an `element:ID#FILE` input reads the source's unshipped copy when the theme has none; an approval of a theme staged as shipped writes the pose's record into the games checkout; a staged theme's mark keeps its folder whole; and gp serve stages a theme's page copy again when the games checkout has newer commits to the theme and the copy holds no work of its own, counting a file the checkout has since committed (such as an approval's picture) as the checkout's.

## gp 0.1.15

A theme can draw a figure as one sprite whose parts are sprites too. Five new theme lines say it: `#+ sprite`, `#+ sprite_anchor`, `#+ sprite_input`, `#+ sprite_frame` and `#+ sprite_slot`. A part can sit inside a part to any depth, turns on and off by an input, and picks its frame from a count of the board's bodies beside the figure or from one of the model's counters, so a guest's glass and the beer in it can be parts of the guest in place of a picture for each count. A page built before these lines passes over them. `gp theme look check` reads them and names one the page can't read.

The page asks for a theme's files 32 at a time. A theme of about 2,100 pictures had its requests refused by the browser when they were all started together, and with one picture missing the page played the game's own pictures.

The play page's About says which versions it plays: the game's package, each theme's, and the Game Printer build that made the page.

Also: the demo recorder's video quality can be set (`GP_MBIT`), it can record a clip's first pass and says how far the page queues its sound ahead; the demo cutter keeps each part's sound as long as its picture; and there is a sync check for a cut video and a script for a video of whole clips.

## gp 0.1.14

A model's pose can say which byte of its table's rows is the colour bank (`bank_column`). A game's model that uses it is refused by gp 0.1.13 with an unknown field, so a page or an install on 0.1.13 can't lift such a game: update to this release.

A theme can add scenes. A scene is a text file of layers and a roll of text in the theme's own letters. It plays from a line on the settings screen with the game held, or starts by itself when its `#+ scene_when` rule fires, for keyboard and gamepad play and on the screen page in MODEL ONLY. A scene's `tune LATCH=VALUE...` line plays a tune of the game on the arcade sound board for as long as the scene plays, and the game's sound goes on after it from where it was. `gp theme look starts` says whether each rule can start its scene.

A pending page lists everything of a theme that waits for the owner's verdict (`gp theme pending GAME THEME`, and PENDING on the screen page), with APPROVE and KEEP APPROVED, and the verdicts are kept. `gp theme pose approve` enters approvals given in words and `gp theme pose unapprove` takes one off.

A whole character is made in one run: `gp theme pose make --look-first CELL` makes one pose first, keeps it as the character's look and makes every other pose from it, sent as a hint sheet. A character can keep a ground of its own in magenta's place, and a pose's outline can be sent as a guide. The dry run prints notes to check against each original before paying.

The scale a theme is drawn at is a pick on the settings screen. A theme names its own scale with `#+ draw_scale N`, `gp theme refit --scale N` makes a theme again at another scale, and an approval into a theme drawn at more pixels keeps the picked picture's detail.

New theme rules: `#+ when COUNTER CMP VALUE` picks a picture by the model's counters, `#+ mask_sprite` names a board game's mask sprites, and `NAME*N+DX+DY` counts bodies at an exact offset.

`gp self publish` builds the players the page calls and `gp serve` serves them from the published build, where it used to serve whatever was last built in the checkout.

Also: the page draws a theme picked on the settings screen as soon as its pictures are read; `gp theme look check` counts pictures drawn by `with` and `recolor` lines and by every colour bank, and stands a pose on everything the theme draws for it; the paste clears a ground and a cast shadow by the ground's own colour; a fit changes only the lines of the poses it fits.

## gp 0.1.13

Approving a pose no longer throws away work. After an approval lands, `gp serve` puts the repo's theme back on the game page, and it kept only what the waiting approval cards named, so other changes in the page's copy of the theme were lost. A copy now remembers the games commit it was made from, and keeps its own changes since: files the repo didn't touch, and its own lines in art.txt and made-from.txt. A picture changed on both sides stays the repo's, and the result names it.

A pose stays its own character's. `gp theme pose make` refuses a cell that is another character's pose, and approving a candidate makes the pose the character that candidate was made as. A colour bank the game never draws a pose's figure in is refused, at make and at APPROVE (issues 144 and 145). Two fits into one theme, and two calls pasting into one sheet, now take turns, where one used to lose the other's work. `gp theme pose land` says when an approval is new to the theme's source.

The pose editor keeps a shared part left out of one pose in its place, marked LEFT OUT FOR THIS POSE, with PUT BACK and EDIT FOR ALL. An element's candidate can be nudged on the page by game pixels, and scaled. Every pose of a character sends its original and the original's outline and nothing else. gp's estimate of a seedream5.5 call counts a credit for each reference picture, as the bill does.

New theme rules: `#+ with NAME*N` holds while at least N of the figure's bodies show the picture (a drink's beer follows the bands the board draws), and `NAME*N+DX` counts bodies DX to the right.

Also: a clip that starts from the original's state draws its first frame's sprites from the original; `gp serve`'s runner runs its workers and gates on the published gp; landings merge a conflicted file whose tip already holds the change; and `gp loop health` raises fewer stale trouble rows.

## gp 0.1.12

Nothing stands between an agent and gp any more. An agent's shell runs every gp command as your own terminal does, `gp_run` runs paid calls and writes at once with no yes card, `gp self publish` is a plain write, and the release scripts refuse no one. `gp loop health` lists local changes in the games checkout on an OK line instead of as a problem, and AGENTS.md, the MCP instructions and the docs no longer put the tool gate before a commit.

The pose editor became the pose workspace, a page of its own (`?page=poses`) with a search box, a remake panel and the theme's element records beside its poses. An element (a keg, a room piece, an item) is made, checked and approved there as a pose is: `gp theme element new`, `generate`, `build`, `check`, `adopt` and `keep`, with steps for key, cut, fit_box (it can stretch), pad, flip, compose and drawn shapes. An element's `[[shown_with]]` picture previews it with another picture at its place, mirrored with `flip = true`. Approving an element copies its pictures into the theme the game page plays, so the game shows them on its next load. `gp theme pose make` makes every pose of a new character, and `gp theme pose part`, `banks`, `drift` and `keep` cover a sprite's parts, its colour banks and approved pictures kept on purpose. A theme's records in the games repo are the truth, and gp's home is the working copy.

New theme rules. `#+ room_cells` can test a cell's place with `col=LO-HI` and `row=LO-HI`, so a room drawn the same on both sides can give each side its own piece. `#+ on SCREEN... x=LO-HI` holds a picture rule only while the body is at that board x. `#+ with PICTURE...` holds a rule only while the figure shows one of those pictures, and `#+ show_through` draws a lower picture again where the board shows it through an upper one. The board lists its sprites in sprite RAM's order.

`gp theme catalogue` lists every picture a theme draws with its class, owner, source and recipe state. `gp progress GAME/THEME` prints a ROM theme's twelve-stage ladder and its next step. `gp theme look item` draws one item into every board sprite that holds it.

Also: `gp serve` starts the games repo's self-hosted runner when a games job has waited over an hour, and starts no worker while free disk is under the floor `gp loop health` holds; GitHub's check runs as sharded jobs; a run's ledger is kept in dated parts; the tests give every thread that builds gp's command tree 8 MB of stack.

## gp 0.1.11

`brew install lex00/tap/gp` works again. The archives built since 2026-11-22, 0.1.10's among them, went out without `THIRD-PARTY.md`: the build's `cargo install cargo-about` built no binary (it needed `--features cli`), the build skipped the file with one line in its log, and the formula installed the file by name. The install stopped with "No such file or directory - THIRD-PARTY.md" (lex00/homebrew-tap issue 1). 0.1.11's archives hold the file. A build with no cargo-about now stops, the archive check fails an archive that lacks the file, and the tap's formula installs it only when the archive has it.

The Linux archives start on glibc 2.31, so on Ubuntu 20.04 and later. 0.1.10's needed 2.39: on Homebrew's default image the install passed and `gp` then failed with "GLIBC_2.39 not found". The release now fails a Linux `gp` that asks for a newer glibc, and it tries its formula with `brew install` and `brew test` in Homebrew's own image before the tap is updated.

A `gp` that an agent runs from its own shell is held to the rules `gp_run` applies. Reads and dry runs run as before. A write to your games, a landing, a publish, a paid call or a download is refused with exit 3 and the `gp_run` call to use, whatever flags the agent passes. Your own terminal is unchanged. `just release` and the other release steps refuse an agent's shell too, unless you answered yes to a release ask in the last 30 minutes.

`gp loop train` sets each row the moment its fate is decided and prints the decision as it comes. Stopped with Ctrl-C or `kill`, it leaves the decided rows set, no gate process running and no scratch worktree. A tip that fails the name check holds every row in line and sends none back. After each landing the hand-ins still waiting are tried on the new tip: a stale one goes back to next with the files that changed under it, and one the tip already holds is set done. `gp loop hand-out GAME ROW --replaced-by OTHER` (or `--why WHY`) takes a hand-in off the train.

Rows say what measures them and what they wait on. `gp mechanic propose` takes `--measure-needed` and `--target` and refuses a new row with neither. A park on you names its reason (`--blocker card|iterating|later`), and the runner sends the row back to next once that reason is over. A gate card names the other rows whose cards or hand-ins change the same lines. The runner answers a worker's model gate fix card itself when its dry run scored at least one clip closer to the original and none worse.

`gp loop health` raises fewer false problems. Rows that only wait for a free worker slot are one WAITING line, a failed GitHub check waits while main holds landings that aren't pushed yet, and the trees workers left are a PROBLEM only when over 50 are overdue for cleaning. It reports an open row no worker has held for over 10 minutes, and two servers on one home; `gp serve` refuses to start while another runs for the same home. The tool gate's fmt check before the lock holds only the patch's own files, so your own unformatted edits no longer fail a worker's patch, and a gate that gives up a lock names its holder.

The screen page has a pose editor for a theme's characters (POSES). It opens on the theme's sprites as pictures, a sprite opens its poses, and a pose shows its original, the prompt its next call sends, each result and the references it sends. GENERATE makes that one pose again, APPROVE fits the picked result into the theme and locks it, and UNLOCK opens it again. APPROVE takes a pose's colour bank from the board once `gp theme look sheet` has been run again, and the paste clears the model's soft rim before it shrinks a picture, which leaves far fewer light specks along a sprite's edges.

`gp theme generate --enhance` makes a character's frame for a ported game's theme from a small piece of the original's own frame, with `--silhouette`, `--face`, `--character`, `--box` and `--replay`. `gp theme generate --picture NAME --prompt FILE` makes one picture of a theme's own with no sheet. `--budget` caps what this run spends on top of what the run folder has spent, and every prompt is held to the words file's deny list before any paid call. A sprite can have a picture for one colour bank, `sprite-ENTITY-CODE@BANK`.

`gp theme fit --large` keeps the model's own edges and proportions by default (`--fit model|outline`). It takes `--bank N`, `--only CELLS` and `--dry-run`, copies a fitted picture to every entity that draws the same sprite, and warns when it scales a figure to fill the original's body box. A board screen is built from pieces and is never fitted as one picture.

`gp theme look coverage` plays corpus clips with a theme and lists each stretch where the board still draws a sprite the theme has a picture for. `--shows PICTURE` lists the frames that draw one picture and `--crop` writes its surroundings. `gp theme look cut --piece NAME` writes a stage piece and its `stage_piece` line, and `gp theme look stage` puts a theme folder on `gp serve`'s page. `gp theme look check` refuses a picture that is the game's own and warns of a room's cells no class takes. With `--ship` it adds a ready to ship group, which `gp registry publish` runs for a theme in a game's `themes/` folder.

Rooms and scenery have commands. `gp theme room draft` writes a screen's first `#+ room` block from its cells, a room can name the ROM sets it was drawn on (`sets=`), and `gp theme kit` lists each board screen's pieces. `gp theme scenery GAME THEME --style NAME` takes a theme's backgrounds and items through one flow that goes on from the first step left undone. `gp theme steps start` puts the hand steps of enhancing a sprite on your page as cards, each run on your YES.

Also: `gp game new` keeps the id `gp roms scan` gives the ROM (`--own-id` names your own); `gp model check` refuses inferred evidence above confidence 0 that names no ref; `gp element inputs` and `gp element explain` write a dossier of the element as they run, printed by `gp element dossier`; the tool's tests run with no ROM and no games checkout, whatever the shell has set; the skills' files live in `skills/` at the repo's root.

## gp 0.1.10

Checks for what had only been tested by hand after 0.1.9.

`gp loop health` reads the games repo's checks on GitHub as well as the tool's, each line saying which repo. A run that has sat queued for more than an hour is a PROBLEM that names the waiting job, and when the job waits on a self-hosted runner it says the runner is likely off and how to start it.

`gp loop train` is mended and checks more. It stacks on the tip of the branch the gate lands on: a published gp stacked on its own checkout's HEAD, so after a first failed gate every retry handed the gate an empty patch and sent every row back. A stack that changes nothing now calls no gate and keeps its rows in line, a lock keeps two trains off the same scratch tree, and the last lines say why the first gate failed. When a handed-in patch touches the page's files, the train runs `just check-web` on the stack before it lands (`--no-check-web` skips it with a line).

`gp package scan --game-roms` compares a theme's package with the ROMs of the game it is for, and says which sets it looked for. Without the flag a theme scans as before and one line says the game's ROMs were not compared. `--need-roms` fails a scan that compared with no ROM, for a machine that holds them.

`gp bench clips` ends in a set time. It scores at most 20 mutants, spread over the kinds; `--mutants N` or `[bench] mutants = N` in the game's bench file changes the cap, and the report says how many were made and how many scored. Before, a large model made millions and the run never ended. Its home also holds every ROM set the game's clips play.

On the screen page, a click on a sprite run keeps the clip at that frame until you move it; it used to play on after a few seconds.

`scripts/web/publish-game.sh` ends by naming the two checks to run next: `gp registry check` on the registry's address, and `just page-live` in the games checkout, which runs the page check on the live address.

## gp 0.1.9

The loop gates workers' patches together. A worker on a row marked for the train builds the whole of its work, tests it, and ends with `gp loop hand-in`. `gp loop train` then stacks the handed-in patches on the tip, drops one that does not apply, runs one tool gate and one model gate a game, and on a failure finds the patch at fault by halves and lands the rest. `gp loop train --dry-run` shows the order and gates nothing.

The quest log is locked. Every change to it goes through one function that holds a lock beside the file and writes through a temp file and a rename, so two writers at once lose no row, and a quest log that does not parse is reported and kept in place of being emptied. Cards and worker records are changed the same way, so a yes is claimed once.

The runner has its last limits. A step whose worker fails three tries files a trouble row and waits on it. `gp loop set --day-spend` caps a day's spending and `--max-load` holds new workers on a loaded machine; `gp loop health` says when either holds the runner. The runner stops a worker that pushes, runs a gate from its shell, cites another step or edits the games checkout. The guard on steering files no longer holds a patch that only adds a permission for a new command. `gp loop health` keeps a failed GitHub run's log and names the step and tests that failed.

The tool knows no game. The recipes that checked a ported game against its ROM, and the public page's release check and deploy, moved to the games repo. gameprinter's tests read no ROM and no games checkout, and two tests hold them to it. An arcade game's own checks are a command, `gp oracle board`, run from the game's folder. The old format names in asset maps are gone (`smb-area-objects` and the rest: use the `nes-...-v1` names), and `gp gaps` takes a game's listing from its own checks.toml (`[gaps] listing`).

`gp testroms` has a `z80` suite: ZEXDOC and ZEXALL on the arcade board's Z80, through a small CP/M harness. Both pass.

`gp picture --clip SESSION:N` scans a clip just recorded in a session. The screen page has SPRITE RUNS on a corpus clip: the frames where a character is missing or extra, each a click from its first frame, with the missing ones boxed on the original.

`gp game share` takes `--registry`, `--namespace`, `--source` and `--page`, and writes a registry and a page that play the game from an https address, so a game with its own pictures has a share link that opens on someone else's computer ([docs/host-your-own.md](docs/host-your-own.md)).

Moss Hop's level is a data file in its template, read and edited by `gp level` with no ROM and no assembler.

Theme work has more commands. `gp theme look where` lists where a clip draws each picture, `gp theme look cells` answers three questions about a room's tiles, `gp theme look cut` cuts one returned picture out of its backdrop to a picture's size, and `gp theme look play --shots` takes `--frames` and `--strip`. A board's colour cycles are in the theme kit. A game's package leaves out `themes/NAME-src`, the folder that holds how a theme was made.

Also: the older mechanic page is removed, and `gp serve` has only the screen page; a scoreboard line can be marked as a test line (`confirm = false`); a clip a probe made is imported as generated; `just check-web` checks the public page with no ROM; the build has 56 fewer crates; a design for scripted scenes is in [docs/scripted-scenes.md](docs/scripted-scenes.md), with nothing of it built yet.

Windows builds are still to come.

## gp 0.1.8

Themes can do more. A room piece can change as the game plays (`room_react`), drift or slide across the screen and come round again (`room_react_drift`, `room_scroll`), and be staggered by placement or by row. A piece can be drawn under an entity's bodies (`under`), a `pic`, `timed` or `also` line can hold on named screens only (`on SCREEN`), an `also` picture can be limited to a span of frames, and a counter can be left off the screen (`counter_off`). `room_mask` lays a piece larger than a cell, a room rule ending `pick=NAME` picks the same place across rooms, and a mirrored body's `also` picture is mirrored with it. `gp theme look take` brings pictures from a theme copy into a games checkout, and `gp serve`'s screen offers the game's own themes.

The public page is drawn as an arcade, and the docs site wears the same look. The player has a full screen mode (F, or the Full screen button), a link back to the list of games, and a What is this? button that first says what the page is. Its controls are read by one module, `gp_controls.wasm`, which the screen and mechanic pages use too, and the lever holds the button for as long as the stick is pulled. A game module that stops shows its own words for why. The rewind ring holds at most 32 MB. The page counts visits with PostHog.

`gp serve` has one page. Its root and `/mechanic/GAME/` open the screen page. The model on that page plays its sound, and the board's sound no longer buzzes. The page waits while the server moves onto a new build in place of showing an error, and it follows a game's module as its hook code changes.

Cards say less and mean what they say. A gate card says at most 150 words: what you will see change, what to expect and how many files. Its middle button reads DON'T LAND IT YET. A card's LOOK AT IT is checked before the card is shown, and plays from the games checkout's commit with local changes left out. A card whose change is on main already closes as landed. A yes on `gp corpus import --write` runs in the gate's own tree.

A loop worker runs inside a wall. Its reads are limited to a few named folders, its environment is cleared, and scripts go through `gp worker confined`, which allows writes only in the worktree and no network. A run has a turn cap and a spend cap (`gp loop set --max-turns`, `--max-spend`), and the runner stops a worker that stalls, repeats itself or keeps being refused. Each run's cost, turns and refusals are recorded, and `gp loop stats` counts what a landing cost. The runner starts no worker on a row that has neither a target nor words for what would measure it. A patch that removes a test or takes assertions out fails the tool gate unless it names the test (`--removes-test`), and a change to what steers workers waits for you. `gp loop replay` scores workers by running archived rows again ([docs/worker-evals.md](docs/worker-evals.md)).

The home's disk stays clear. `gp loop clean` and the hourly sweep remove the worktrees of workers that ended a day ago, their branches, module kits and compile cache files nothing used in a day, and a replay trial's builds. The tool gate prunes an older version's builds at its start.

`gp loop health` reads GitHub's checks of main, says when a game can't be published, names the games checkout's local changes, and counts the trees and branches workers left. `gp loop set-aside GAME` puts those local changes away on your yes.

Also: a level can drop the bodies removed during play (`drop_removed`); a corpus clip whose presses name NES buttons plays on an arcade game's page; `gp registry publish` refuses a package scored against a path outside it; scripts record and cut a demo video from the screen page ([docs/demo-video.md](docs/demo-video.md)).

Windows builds are still to come.

## gp 0.1.7

The model gate stops scoring a tree it has just scored. It keeps the score of each commit it lands, and of each dry run that passes, so the next run reads the tip's score in place of measuring every clip again. On a game with 86 clips that step took about eight and a half minutes after every landing; now it takes none. The newest 32 scores are kept.

`gp package scan` no longer reads gp's own score records as ROM data. A record holds thousands of frame counts, and ten of them in a row once matched a table by chance and refused a landing that added a clip. Numbers under any other key, and every other file, are compared as before.

Windows builds are still to come.

## gp 0.1.6

The controls feel like the cabinet's. The screen reads the controls at each game frame's own time, so a quick tap or a late release lands on the frame you made it. On an arcade layout the gamepad's right stick taps when pushed any way, read by how far it has travelled. Three timing settings sit under CONTROLS' TIMING for a controller that needs them, and play has a GAME SPEED.

The screens page opens the game's own settings screen with SETTINGS or F1, and MODEL ONLY loads the model with the settings you kept. The scoreboard's table sits below YOUR TURN, so the screens stay at the top.

High scores are kept in the browser. A game that names its high score table has it saved in the browser's local storage and loaded when the game starts, so it is still there after a refresh. A setting turns this off, and the settings screen can clear the scores. A recorded clip never loads stored scores.

The gates waste less of your time. A change that passed its dry run lands before new dry runs take the gate, and among waiting runs the oldest goes first. The check of the locked looks runs its clips side by side: 16 looks went from four and a half minutes to about 20 seconds. The model gate looks at the games checkout before it starts and says first when something uncommitted is in the way. A look is locked only if the tip draws it that way, and the lock is measured again when the tip has moved.

The loop keeps its workers busy and out of each other's way. Workers start while `gp serve` waits to move onto a newer build, and they and their cards run on the newest gp. A row claims only the scoreboard line its work needs, so one row no longer holds a whole game. Rows found in one clip wait for each other, and a row can be marked as taken by hand. The scoreboard measures the parts nearest a confirm row first and the locked parts last.

The page asks you less. A row asks you about a card only while that card is on your page. The screens page starts the model on a clip that begins at power-on, and waits while `gp serve` moves onto a new build.

For porting: `gp clip feasible` says whether a person could make a clip's presses, and the scoreboard counts how many of a game's clips a person could play. `gp picture` boxes an arcade sprite where the board draws it when it wraps at the screen's edge. A hook can set up what it derives from a loaded state before the first frame is drawn, and can leave a body's sprites out of the next frame only. `gp corpus import` writes an arcade session's clips with the arcade's own button names.

Also fixed: a game's module that stops says why; `gp mechanic propose` no longer writes into the games checkout; `gp loop health` knows a published build whose files are a commit on main.

Windows builds are still to come.

## gp 0.1.5

The loop waits less. A change to gp itself lands once its gate passes, with no card to answer; cards are for a game's looks, which only you can judge. Set `land_tools = false` under `[runner]` in `loop.toml` to get the cards back.

The model gate scores only what it has to. A patch that adds a locked look or a scoreboard line scores no clip, where before it scored the whole corpus. A landing after its own dry run passed scores nothing again, and a new gp no longer throws those passes away. A dry run of a fix made on top of fixes still waiting for your YES is tested on top of them, so when they land it lands without scoring again. Cards you approve together land in one run. Each run says how many scoring passes it made.

A gate that hangs lets go. Both gates log their steps, and one that logs nothing for 15 minutes gives up its lock; before, a hung gate could hold every landing for hours. `gp loop health` says how long ago each gate's last step was. The tool gate checks that a patch applies and is formatted before it waits for the lock.

The loop makes less work for itself: no bookkeeping rows for a status you set by hand, a worker you stop stays stopped, and `gp serve` reads its workers' state every 5 seconds, not four times a second. Scoring takes half the machine's cores.

On the page, a card in YOUR TURN wraps onto a second line, where a long one used to push its buttons off the right edge.

Also fixed: the published gp could stay on an old build after a release; a worker could say a look was locked when its save had failed; `gp mechanic say` works on a row no worker has started. The release build makes the module kit with a small tool of its own, which took 9 to 12 minutes of every build job before.

Windows builds are still to come.

## gp 0.1.4

The Intel Mac archive is back. It is built on the Apple silicon runner and checked there under Rosetta, so it no longer makes the release wait on the slow Intel runner. With Homebrew, `brew install lex00/tap/gp` works on an Intel Mac again.

Each release build prints how long every step took, in its log and its summary.

The release's build job now fails when `gp self check` skips a step, where before it passed. `just release-check ARCHIVE` runs the same check of a built archive on your own machine, and `just release-plan` prints its plan on a workstation.

A worker can't mark a row whose look you confirmed as done until the look is saved, so the page no longer says "Locked" when the save failed.

Windows builds are still to come.

## gp 0.1.3

Fixed: on an installed gp with no source checkout, `gp model gate` failed before any check, because `gp game kit` looked for files on the machine that built the release (issue 46). The kit is now made from the copy gp carries. `gp self check` uses what it carries (the kit, a module build, the page's files, the templates, the page's server) where it used to only count the files, and the release's own check runs it with the source moved away.

Fixed: a gate that couldn't land for a reason outside the patch (a git lock, uncommitted edits to the same files) used up your yes (issue 45). It now checks it can land first, and keeps the yes and tries again when it can't.

The loop's page opens on progress: one block per part of the game, saying locked, ready for you, or how close it is. YOUR TURN holds only what needs you. Everything the agents are doing is folded under one heading.

You can say what you think where you're looking: every card has an answer box open on it, every row has COMMENT on its face, and your words carry the clip and frame you were watching. LOOK AT IT on a card plays the card's change, with BEFORE for the model as it is.

Faster and less repeated work: a change is checked once, not three times; workers start from a warm build and from the fixes still awaiting an answer; rows for different parts of a game run side by side; game and tools landings no longer wait on each other. `gp loop set --hold GAME` pauses a game's own rows while its tools rows go on.

Also fixed: `gp picture` could return an empty measure with no error; a reopened row kept its old target; the page could show changes that hadn't landed. A gate run that lost its caller could hang and hold the tools lock, with every other landing waiting behind it; it now fails and frees the lock. `gp self check` works on a gp built from source, and `gp self check --as-installed` checks it the way a release is checked. A module can be built from the module kit as it is.

This release has no Intel Mac build: 0.1.2 is the last one with it, and you can build gp from source there. Windows builds are still to come.

## gp 0.1.2

New: one setup for every agent. Connect yours with `gp mcp setup` (Claude Code, Codex, Cursor and others that run MCP servers), then ask it to port a ROM you own; it follows gp's steps one at a time. On Claude Code the gp plugin is a shortcut: `/plugin marketplace add lex00/gameprinter`, then `/plugin install gp@gameprinter`, then `/gp:port`. Its version is always gp's. Two people porting the same ROM get the same steps, in the same order, with the same questions.

The loop runs on its own: `gp serve` keeps the quest log, starts workers on its rows, lands their changes through the gates, and puts a card on your page when it needs your yes. When you say a look is right, it stays that way: no later change can make it look worse. Finished rows move to an archive after an hour, and `gp mechanic queue GAME --archived` lists them.

The screen page shows the original beside the model. LOOK AT IT on a card sets up its clip on both screens, rows a worker is on say AGENT WORKING, and parked rows fold away.

Made to come out the same every time:
- Workers start on the loop's own model and settings, not yours, and a port keeps the gp it started on.
- Workers end with a structured result, and a row closes on its measured target, never on how a report is worded.
- Triage counts tries instead of seconds, so a slower machine gets the same answer.
- A game's clips can be scored on scripted presses.
- Every MCP reply names the next step, and questions to you come as forms.
- `gp game new` gives a new game its scoreboard and triage plan.

Themes: a theme can restyle part of a board game's picture and keep the rest, and CLIPS plays the model beside the original in the theme you're making.

Tapper: attract mode, the demo, the GET READY screen, levels 1 to 4 and the first bonus round draw as the original does, and you've confirmed each one.

Releases now go through chant's release train, with builds for Mac (Apple silicon and Intel) and Linux (x86_64 and ARM). Windows comes in a later release; until then, build gp from source there. With Homebrew: `brew install lex00/tap/gp` (or `brew upgrade gp`).

The Mac binary is not signed with an Apple developer certificate yet. The install page says what a Mac shows and how to allow it.

## gp 0.1.1

Released by hand, before chant (tag v0.1.1).

## gp 0.1.0

Released by hand, before chant (tag v0.1.0).
