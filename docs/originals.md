# Games made here (the originals)

Brought from game-printer's docs/originals.md with the three originals, Badge In, Signal Failure and Swing State, which live in `templates/` beside Moss Hop. Rivet Rodeo, the original derived from Donkey Kong's template, is retired and not here. The Super Mario Bros. template the originals took mechanics from (`smb1-ntsc-prg0`) isn't carried either. Its `inspired-by:` refs and `[[inspired_by]]` entries are provenance, read as data, and since 2026-11-15 they name it only as `platformer`, with neutral entity paths (`entities.player.run` for its player's run), so the tools' files name no game.

A game made here is a template written directly as a model, with no old game behind it. The recipe and some of the code call these the originals (`just originals`, `source.how = "authored"`), and this page does too; elsewhere in the docs "the original" is only the old game being ported. Each plays in the interpreter like any model; the `.nes` data image `gp template build` writes is an internal file the lift reads, and nothing plays it. Its levels and tilesets, tables and palettes are written by hand as data. Its tiles are generated stubs, and its runs are recorded on the model itself. This page covers the first three originals and the tooling they exercise: authored assets and model baselines recorded by search, reachability and composed mechanics with "inspired by" provenance, and the mechanic index that `registry_search` searches. It is the first and second bullets of Milestone 5 in [the roadmap](../ROADMAP.md). The templates are content for the tooling: they give the model and interpreter, composition and reachability, and the templates, stubs and MCP tools something new to run on that isn't Moss Hop or a commercial game.

## Start one

A game with no ROM starts from nothing with `gp game new NAME --empty` (through `gp_run`), or from a template with `template_fork`. Either way it is a folder of its own, `$GP_HOME/work/mcp/NAME` (DIR below). It needs no games checkout, clip or scoreboard.

### The steps

1. Make it. `--empty` writes the smallest game that builds and plays: one stage of floor, a player that walks and jumps, a goal and its own plain pictures ([a new game from nothing](mcp.md#a-new-game-from-nothing)). For a template, `registry_search` lists them and `template_fork` copies one. gp's record of the game starts there, and KEEP and DROP count from it.
2. Record a run that finishes each stage with `gp interp reach DIR --record`, unless the copy came with `baselines/`. Then `gp validate NAME` passes, and says from then on when a change moves how the game plays ([model baselines](#model-baselines)).
3. Give the person the link that plays it, `/mechanic/NAME/` on gp serve. `gp orient DIR` builds the game and gives the link when gp serve runs.
4. Change it while they play ([tuning it by playing](#tuning-it-by-playing)): `model_edit` for a number or a rule, `run_preview` to play it on scripted input, `gp level edit` for a stage, `gp game hooks` for [code of its own](#a-game-with-its-own-code), and [a theme](#its-pictures) for its look.
5. When they say keep: `gp interp baselines DIR --write` if play was meant to change, `gp validate NAME`, then `gp game keep DIR`.
6. Share it with `build_publish` and `share`, or `gp game share` ([host your own](host-your-own.md)).

`next` with `copy` set to its name says which step it is at.

## Run it

```sh
just originals         # build, check and replay all three (in just check)
```

| Command | What it does |
|---|---|
| `gp template build DIR` | Builds an original's assets from its `authored.toml`: the data image into `$GP_HOME/work/images/<id>.nes`, the lifted files and `slots.toml` into `$GP_HOME/work/assets/<id>` (or `-o`), where `gp interp` and `gp model check` look by default. Exits 1 when the committed asset map or the manifest's pins aren't what the build gives; `--write` updates them |
| `gp interp reach MODEL` | For each level (or `--level`), whether the goal can be reached by the player's own moves with the player alone (`gp_interp::reach`), and the jump's envelope. Exits 1 when a goal can't be reached |
| `gp interp reach MODEL --record` | Also searches each level with its enemies and rules for a run to the goal (`gp_interp::reach::playthrough`) and writes it as `MODEL/baselines/<level>.toml`. Exits 1 when no run is found |
| `gp interp baselines MODEL` | Replays every model baseline in `MODEL/baselines/` from its level and compares its digest and expectations. Exits 1 if any differs. `--write` rewrites the ones that differ |

| Command | JSON fields with `--json` |
|---|---|
| `template build` | `ok`, `id`, `dir`, `sha256` (the image's), `image`, `assets`, `asset_map_sha256`, `lifted_sha256`, `stale` (the pins that were out of date), `written` |
| `interp reach` | `ok`, `model`, `levels`, each with `level`, `reachable`, `stands`, `goal_path`, `moves`, `envelope` (`rise`, `airtime`, `walk_distance`, `run_distance`) and, with `--record`, `recorded` (the file, or null) |
| `interp baselines` | `ok`, `model`, `baselines`, each with `baseline`, `level`, `ok`, `problems` |

`gp template check`, `extract` and `pack` take an original as they take Moss Hop ([templates](templates.md)). `extract` and `check` build the image themselves from `authored.toml`, so neither needs a ROM folder or a `gp template build` first. `check` takes another image as `--rom`.

## The three templates

| | Badge In (`templates/badge-in`) | Swing State (`templates/swing-state`) | Signal Failure (`templates/signal-failure`) |
|---|---|---|---|
| Premise | The return-to-office mandate: badge in at the far end of each floor before the standup | A campaign: run the trail from a town hall to election night | The commute: make the train before the doors close |
| Levels | `lobby`, `open_plan`, `hot_desks` (48, 64 and 64 cells wide) | `town_hall`, `debate_stage`, `election_night` (56, 64, 72) | `platform_9`, `interchange`, `last_train` (56, 64, 72) |
| Player | Moss Hop's run and jump | Super Mario Bros.' run and jump, bands and held gravity included | Its own: acceleration, slowing, a held jump, coyote time and a jump buffer |
| Others | Middle managers (walk), a printer that jams and slides (a shell machine), reply-all chains (fly), coffee | Hecklers (hop, then `become` a walker), pundits (path with `wait_near`), attack ads (fly, aimed), pollsters (patrol from a spawn table), donations | Fare inspectors (walk, turning at ledges), pigeons (walk and hop), platform screen doors (path, a hazard), delay announcements (fly), free papers |
| Rules | Lives, a clock per floor (`clock.reached_min` costs a life), three floors to win | Approval as lives, days per stop, three stops | Patience as lives, a departure time per platform, three trains |
| Facts | 242, all stated | 331 | 259 |
| Mechanics from | Moss Hop and Super Mario Bros. | Super Mario Bros. and Moss Hop | None |

Each game lasts one to three minutes, in line with the positioning (game-printer's docs/positioning.md, not carried here). The satire is in the premise, the names and the descriptions, which are presentation: a fork can rename everything and keep the mechanics. Each template's `AGENTS.md` has its change recipes.

## Authored assets

A model fills its slots from an asset map's assets ([assets](assets.md)). A lifted game's map says where each asset is in its ROM. An original has no ROM, so its template holds the assets as data in `authored.toml`, and `gp_assets::authored` builds the image the asset map describes: the assets one after another in PRG and CHR, with the same byte formats a cartridge's assets have, behind an iNES header. The image holds data and no code, so it doesn't boot. Every tool that reads lifted assets (the interpreter, `gp model check --assets`, `gp assets stub`, `gp assets pack`, the MCP tools) then reads an original's as it reads Moss Hop's, because the lift that makes them is the same code.

```toml
format = "0.1.0"
source = "badge-in"
title = "Badge In"

[[asset]]
name = "tiles"
format = "chr-2bpp"
tiles = 256
generate = "stub"

[[asset]]
name = "metatiles"
format = "metatiles"
properties = ["solid"]
metatile = [
  { name = "air", char = ".", tiles = [0x00, 0x00, 0x00, 0x00], solid = 0 },
  { name = "carpet over concrete", char = "#", tiles = [0x01, 0x02, 0x03, 0x04], solid = 1 },
]

[[asset]]
name = "lobby"
format = "level-grid"
metatiles = "metatiles"
rows = [
  "................................................",
  # ... 15 rows, one character per 16x16 cell
]
```

| Format | Keys | Becomes |
|---|---|---|
| `chr-2bpp` | `tiles`, `tiles_per_row` (default 16), `generate = "stub"` | Stub tiles, each showing its number (docs/stubs.md), `CC0-1.0` |
| `palette` | `palettes`, lists of four NES color numbers | A palettes asset |
| `metatiles` | `properties` (names), `metatile`: each with `name`, `char` (the one character levels draw it with), `tiles` and a byte per property | A metatiles asset; the chars are the levels' legend |
| `level-grid` | `metatiles` (the asset whose chars it uses), `rows` | A level grid; every row the same width |
| `table` | `columns` (names), `rows` (one list of numbers per row, each 16 bits); `bits = 8` for bytes; `count` to pad with rows of zeros, and `set` (`[row, column, value]`) for a long table that is mostly zeros | A table, every column 16-bit, or 8-bit with `bits = 8` |
| `byte-rows` | `width`, `rows` (lists of bytes) | Rows of bytes, as a lifted game's `byte-rows` |
| `ppu-strings` | `charset` (as the map's), `string`: each a `name`, an optional `note` and `updates` of `ppu` with `tiles`, `text` or `repeat` and `tile`, and `vertical` | PPU update strings, each ended by the byte 0 |

A `chr-2bpp` asset may be drawn instead of stubbed. Its `file` names a text picture in the template directory, `tiles_per_row` tiles wide with one character a pixel (`0` to `3`, `.` for 0, `#` lines are comments). Its `charset` gives the tiles that stand for characters, as a lifted map's does. The `table` options, `byte-rows`, `ppu-strings`, `file` and `charset` came with authored format 0.1.1 (2026-11-03) (for game-printer's Rivet Rodeo, retired since), which fills the slots of a model written for a lifted game.

`source` is the template's id, which the model's slots name in `from.source`. The build refuses two assets with one name, and a char that two metatiles share or that isn't one character. It also refuses a metatile missing a property and a cell no metatile draws. Rows of different widths, a color past 0x3F and a table value past 16 bits are refused too.

The build writes the asset map to `assets/<id>.toml`, the repo's place for asset maps, and the template's manifest pins it the way Moss Hop's is pinned: `source.accepts` holds the image's headerless SHA-256, `recipe.asset_map_sha256` the map's and `recipe.lifted_sha256` the lifted files'. A change to `authored.toml` changes all three, `gp template build` reports them stale and `--write` rewrites them, as `just docs` rewrites CLI.md. `gp template check` builds the image and fails when the committed map isn't the one it builds or `accepts` doesn't hold its hash.

The build's `slots.toml` marks each slot filled from a stub `stub`, with origin `stub` and license `CC0-1.0`. Every other slot is `original`, with origin `source` and the template's own terms (`LicenseRef-template-source`). The slot catalog and `build_publish` therefore see the art as replaceable placeholders.

### The manifest

An original is an open-tier template (we own it outright) whose `source.how` is `authored`, and manifest format 0.1.1 adds `how = "authored"` and `inspired_by` to 0.1.0 manifests, so a reader of 0.1.1 reads every one of them.

```toml
[template]
format = "0.1.1"
id = "badge-in"
title = "Badge In"
tier = "open"

[source]
id = "badge-in"
platform = "nes"
how = "authored"
accepts = ["617ea299d89daa6f608fc26c263d2b71fafa2e6af19d45cd3db678e9a7d7e6e2"]

[recipe]
asset_map = "../../assets/badge-in.toml"
asset_map_sha256 = "..."
lifted_sha256 = "..."
```

`platform = "nes"` says whose formats the image uses and that the input device is the NES pad; nothing runs on a console. `gp template check` doesn't compare an original's files with its image, since the image is made from them and they would all match it; the 256-byte rule for files with no ROM to compare still applies (docs/templates.md, "The asset-free check").

## Model baselines

A ROM baseline (`baselines/<source>/`) is an input and the state hashes a console run of it gives. An original has no console run, so its baselines run on the model: `gp_interp::baseline`, one file per level in the template's `baselines/`.

```toml
format = "0.1.0"
model = "badge_in"
level = "lobby"
description = "Plays lobby from its start to its goal; found by gp interp reach --record"
recorded = "search"
frames = 445
holds = ["a@1-40", "left@1-8", "a@42-81", "b@42-81", "right@42-81"]
digest = "6a791ae1f864ab33011d009b25a20dae4b158adec2ea5ab2799b29c40357b8ef"

[[expect]]
frame = 445
path = "rules.game.state"
equals = "badged_in"
```

| Key | Meaning |
|---|---|
| `model`, `level` | The model's name and the level the run starts in: the model is run with `start_level` set to it, so every level has a baseline of its own |
| `recorded` | `search` or `hand`: how the input was made |
| `frames`, `holds` | The input, as `gp input-log generate --hold` takes it |
| `digest` | What `gp interp run` prints for that input from that level: the digest of every frame's state hash |
| `expect` | A model path's value, as `gp interp run` prints it, after `frame` frames |

### How they're recorded

`gp interp reach --record` searches for each run. From the level's power-on state it tries the same moves `reach` does (walking a step, jumps with and without running, held short or long, steered for part or all of the jump), each played as button frames in the whole world: every enemy, timer and rule runs. It goes breadth first over the places the player comes to stand, keeping the world as it is when the player stands there and the buttons that got it there, and stops at the first move that reaches the goal. A move that ends in a death, or in the game's rules freezing the world without the goal, is dropped. The run then goes on 30 frames so the level's end state is in it, and the file records its digest and, at the last frame, the level, every state machine's state, every counter and, in a game with a [block of its own](modules.md#a-games-own-block), its size, hash and version. The search is the simulation (`gp_sim::step_with_ext`), so the buttons replay to the same run in the interpreter; a test checks that on made-up levels, and `gp interp run` on the lobby's holds prints the baseline's digest.

Recording all of a template's levels, with the reachability search beside it, takes 0.4 to 3 seconds in a release build; the nine runs searched between 616 and 946 places each. They hold the jump button a lot, as the search does, so they show that each level can be finished, not how a person plays it.

A game its buttons don't move, but a stick or a pointer does ([controls](controls.md)), is searched by those (`gp_interp::roam`): each stick the model declares held eight ways, half and all the way, with and without each trigger, and a press at spots around the player, breadth first over the places it comes to. `gp interp reach` says the goal was reached by the axes and the pointer, and `--record` keeps the run. Such a baseline's format is 0.2.0, with spans as `left_x=64@10-69` and `press=300,60@120-124`.

A baseline can be written by hand too: `recorded = "hand"`, the holds, and `digest = ""`. `gp interp baselines --write` fills in the digest and the end state. The same flag records new runs' results after a change meant to change play; for a change that moves the goal or a gap, `gp interp reach --record` finds new runs.

The digest covers the canonical state, so a canonical-state version bump (core 0.4.0 took it from 4 to 5; it is 18 now) changes every baseline's digest without changing a run. A part that only some worlds have (analog input, a game's own block) is no bump: a game without it keeps its digests. Re-record with `gp interp baselines --write` for all three originals and read `git diff templates/*/baselines`: only the `digest` lines should move. That was done on 2026-10-30 for the bumps since core 0.4.0, which had never been re-recorded: frames and end states were unchanged. `just originals` stops at the first original that fails, so the other two can fail unseen.

`run_preview` and `sound_preview` play a baseline by its name: the game's own (`GAME/baselines/NAME.toml`, from the level it names), else one of its source's in the repo. `gp theme video --baseline FILE` and `gp interp run --baseline FILE` read a model baseline as they read a ROM baseline, and start in its level too. `assets_place` reads a template's model baselines when its source has no ROM baselines, so it proves the simulation unchanged on an original the way it does on Moss Hop. It runs each input from the model's start level. `gp validate` on an original holds it to its contract by them ([validation](validation.md#a-games-own-baselines)), and one that plays a stage to its end shows a stage no search can play can be finished ([level kit](level-kit.md#editing-a-stage)).

## A game with its own code

A rule the model's components can't say is the game's own code: a hook crate beside its `model.toml` ([the interpreter](interpreter.md), "Hooks in gp"), built with the interpreter into the game's module ([modules](modules.md)). The road, with no ROM anywhere:

| Step | Command | What it does |
|---|---|---|
| 1 | `gp game new NAME --empty` | The smallest game, in `$GP_HOME/work/mcp/NAME` |
| 2 | `gp game hooks DIR` | Writes `ext/Cargo.toml` and `ext/src/lib.rs` (one hook, `NAME_rule` or `--hook`, that counts frames), and the `[hooks]` of `package.toml` that names the crate and its model. It writes over nothing; on a game that has its crate it puts the crate's path to gp's crates right for this gp |
| 3 | `model_edit`, or by hand | A kind of body takes the hook: `ext = "NAME_rule"` under `[entities.KIND]`, with a `hitbox` and a `sprite` like any body, and the hook's numbers as `ext_params` |
| 4 | Write the rule in `ext/src/lib.rs` | Through `ExtCx`: the body, counters, parameters, actions, tiles, events, spawning, and a [block of the game's own state](modules.md#a-games-own-block) for what those can't hold. [Maths for a game's code](game-maths.md) has the slide, spring, bounce and sines |
| 5 | `gp model check DIR`, then `gp game build DIR` | The module, built in a sandbox from this gp's kit into `$GP_HOME/work/modules` and reused until the hook code changes. About a minute the first time |
| 6 | `gp interp baselines DIR` | Replays the game's baselines through the module. A baseline written by hand (`recorded = "hand"`, `digest = ""`) is filled in with `--write` |
| 7 | `gp game share DIR` | Builds the game for the page with its module as `play/module.wasm`, and prints the link `gp serve` plays it at |

The crate depends on `gp-sim` (and `gp-cycles`) and nothing else, has no build script, and its `gp-sim` path serves an editor only: the build gives it gp's crates from the kit. A game with no `Cargo.lock` is built with the kit's; `gp game build DIR --update-lock` writes one to commit with a game that is published.

### Tuning it by playing

A game is judged by playing it. The runner can work the rows of its quest log as it does any game's, once the game is in the games checkout: each row's change is held by the game's own checks, and what only playing can judge is left for the person ([loop](loop.md)). The rest of this section is the tuning itself. The person says what feels wrong, an agent changes the game, and the person plays again, with nothing committed, published or pushed for them to see the change.

The game's folder is the working copy. An agent changes its files freely: a number or a rule with `model_edit`, a line of `ext/src/lib.rs` by hand. The game's page (`/mechanic/NAME/`) does the rest while it is open:

| What | How |
|---|---|
| A change is built | The page asks every second and a half; when the game's files are newer than the build it plays, it builds them (`build_publish`), once a change. A game with hook code gets its module beside the build, made the quick way (`gp game build DIR --tuning`, reused until the code changes; [below](#how-long-a-change-takes)). The build is made beside the folder the page plays from and moved in whole, so a page loaded meanwhile gets the build before, and a build that fails leaves it playing. Built assets gone from `$GP_HOME/work/assets` are made again from `authored.toml` first |
| The new build is played | PLAY says "A new build is ready" with PLAY THE NEW BUILD, or loads it at once when "Play each new build at once" is ticked (kept in the browser) or the game in the frame doesn't play (it never started, or it stopped). A game being played is not touched until then |
| Where the person was | The new build goes on from the same place when the change is to the game's code, pictures or sound: the page hands it the game as a save (`?place=1`), and the build takes it by the rule every save is held to, the same model in the same settings, and the same version of what the game's code keeps of its own. After a change to a number, a rule or a stage a save doesn't fit, so it starts at the level being played (`?level=`), from its start. PLAY says which it was, and START THIS LEVEL AGAIN starts the level over. A value does not change in a game under way: a run holds one set of values ([settings](settings.md)) |
| What isn't kept | PLAY lists each file that differs from the game as it was last kept, and for a TOML file each value that moved (`entities.player.run.walk_speed: 1 -> 2`), with KEEP and DROP |

| Command | What it does |
|---|---|
| `gp game changed DIR` | What differs from the game as last kept. Commits nothing |
| `gp game keep DIR [-m WORDS]` | Everything that differs, as one commit, on the person's word. It then replays the game's baselines and names each that has to be recorded again (`gp interp baselines DIR --write`, then keep again) |
| `gp game drop DIR` | The files as they were last kept. What it takes away is first kept as a commit of its own (`refs/gp/dropped/NAME/TIME`), which it names |

"Last kept" is the HEAD of the git repo the folder is in, and keep commits the folder's own files and no others. A folder in no repo (a copy under `$GP_HOME/work/mcp`) has a repo gp keeps for it outside the folder, `$GP_HOME/work/kept/NAME.git`, made with the copy, with the folder as it then was as its first commit. Nothing is pushed anywhere.

#### How long a change takes

From the change on disk to the page's build done, on the scratch game below (GitHub issue 332, an 18-core Mac, 2026-12-22):

| Change | Time |
|---|---|
| A number or a rule of the model | About 2.5 s |
| A line of hook code | About 4 s; the limit is 10 s for its module |
| The first build after gp itself changed | About 30 s: every crate of the module is compiled again |

A line of hook code took 26 s until 2026-12-22, 24.5 of them spent optimizing the interpreter, the presentation and the hook crate as one program, which any changed line does again. PLAY's builds leave that out: `gp game build DIR --tuning` compiles each crate on its own, so a changed line compiles the hook crate and the two that name it, and links. The module is larger (8.0 MB against 6.0) and is the same game: the same code, optimization level and limits.

| | |
|---|---|
| Kept apart | It has its own cargo output (`target-tuning`) and its own name (`$GP_HOME/work/modules/KEY.tuning.wasm`). Scoring, `gp game share`, `gp game build` without the flag and every other tool take the published kind |
| Said | The build's `manifest.json` has `module`: `make` (`tuning` or `release`) and the `seconds` it took. `build_publish` refuses a module of the other kind than it asked for, and `tuning` with `share` |
| Held | `scripts/check-tuning.sh`, in `just scratch`: the baseline's digest is the same through both modules, and a changed line of hook code is built within 10 s of the build's own processor time (the clock's time failed under the check's other lanes), so a tuning build that fell back to the slow way fails |

### The scratch game

`crates/gp-exts/scratch/own_rule` is a game made by those steps, kept for the tests: one screen, a player, and a drifter that only the hook `own_rule_drift` moves. It is thrown to the right, slides to a stop, curves, bounces off a wall and counts the bounce in the counter `bounces`. gp links the same crate (`gp_exts::ENTRIES`), so one file is run both ways:

```sh
just scratch    # in just check
```

It builds the game's assets, checks its model, and replays `baselines/main.toml` twice: `gp interp baselines DIR --native` with the hooks gp links, and `gp interp baselines DIR` through the module `gp game build` makes. One digest holds both, so the module's run is the native run. `--native` works only for a model gp links hooks for, which is gp's own test models.

`crates/gp-exts/scratch/aim`, beside it, is played with a stick and a pointer and has no button: a ball that rolls as the left stick says and goes to the spot pressed. `crates/gp-exts/scratch/trail` keeps a growing list in the game's own block, the places the player has been, and walks a shadow along it; `crates/gp-web/tests/block.rs` saves, loads and rewinds it. `just scratch` holds each the same way.

`crates/gp-exts/scratch/cheer` is held for a pose sequence: the player's hook starts `cheer`, three pictures shown once, when a button is pressed, and `wave`, shown round until its button is let go. `crates/gp-web/tests/plays.rs` plays it in the page's module and natively, loads it in the middle, and draws it in two looks with lengths of their own. The same press fires `player.cheered`, whose effect names the emitter `confetti`: `crates/gp-web/tests/bursts.rs` holds the burst to the same draws in a replay, in the page's module and natively, with and without a camera, and the run to the same digest with the emitters on and off.

`crates/gp-exts/scratch/words` is held for words on the picture (`present.text`, [model](model.md)): a note crosses the stage, each time in the next of four lanes, and its hook judges that lane's button as the note passes a mark (the `lanes-4` device, [controls](controls.md#four-lanes)); on a touch screen the page draws its four buttons in a row (`[input.touch]`), and a text names the lanes' buttons for the keys, a gamepad or a finger, whichever pressed last (`pick = "input.kind"`). The score and a run of hits are texts at places of the screen. "PERFECT +300" is a text on the body `shout`, which has no picture: the hook moves it to where the note was hit and writes the points and which line shows in its words. Its theme `themes/plate` writes them in League Spartan Bold, an open font (SIL Open Font License 1.1, `fonts/OFL.txt`, from https://github.com/theleagueof/league-spartan), each on a panel as large as its words: one made-up picture of 24 by 24 game pixels, at three sizes on a frame, and two more with no words, one of them only while hits are in a row (`crates/gp-web/tests/panels.rs`; [theme](formats/theme.md#panels)).

`crates/gp-exts/scratch/glide` is held for a camera that moves and turns ([format v1](formats/format-v1.md#a-camera-that-moves-and-turns)): its hook flies the player over a field with three posts on it, and counters say how high it is and how it is turned. `crates/gp-web/tests/camera.rs` holds each post's foot to its spot of the ground on every frame of the baseline, natively and in the page's module; `scripts/web/glide.sh` makes its page.

`crates/gp-exts/scratch/station` is held for lanes at any angle ([format v1](formats/format-v1.md#a-radial-view)): its hook walks six bodies out and back on six rows, and two looks lay the rows out as six lanes at 60 degrees round a centre, one with a picture for each lane and one that turns one picture. `crates/gp-web/tests/radial.rs` holds each walker between the pieces behind it and before it on every frame of the baseline; `scripts/web/station.sh` makes its page.

`crates/gp-exts/scratch/routine` is held for a routine a game plays ([moves](moves.md#a-routine-in-a-game)): three actors of two entities come in one after another, do their places' moves for five turns of a song, slide a place on into the second and go a place on into the third in a burst of light with no slide. It has no hook code of its own: its hooks are gp's (`gp_sim::routine::Actor` and `Judge`), and the routine is three tables in its authored.toml. Its baseline `main` holds where the actors stand through the slide, and how lit each is through the burst. Its last two turns answer the player's presses in four lanes ([moves](moves.md#a-routine-that-answers-presses)): the baseline `taps` holds a tap hit on its frame setting a turn's burst off, one judged late, a held one, the meter falling with misses, the actors falling out one by one and coming back in. Its look `stage.txt` is a perspective view from in front of the stage, which draws it the way round the game has it, centred, the back row at half the front's size; `crates/gp-web/tests/camera.rs` holds that.

### Its pictures

The theme road takes a game from `--empty` with no paid call as far as a dry run goes: `gp theme kit` lists a slot for each kind of body, `gp theme look new` starts the theme with each slot to draw, `gp theme sheet` writes the grids and prompts with the calls' cost, and `gp theme look check` names what is still to draw. What the road assumes of such a game:

- Words for each pose (`themes/kit/words.toml`), which a port's are written from a contact sheet of the old game's frames. A new game has plain shapes, so the words come from the person. Without them the sheets say only the frame and `gp theme generate` makes no call.
- A style card (`--style`), which the person names.
- The kit calls a body by its role and a number (`entity.enemy_206`, "foe"), not by the name its model gives it, and describes its colours as a console's three to a tile, which a large-art theme isn't held to.
- The stage's own tiles are no slot of the kit, for this game as for Moss Hop: a theme changes them by its palette and tile rules.
- `gp theme look sheet` is for a game drawn from an arcade board's art, and says so.
- A pose can be a clip, its pictures cut as one from a video: `gp theme pose clip` ([theme-kit.md](theme-kit.md), "A pose's clip from a video"). It needs an actor record and a still of the actor, which `gp theme actor new` makes.

#### A new character from words

A character of a game made here has no original sprite, so nothing is there to enhance. `gp theme actor new GAME THEME --actor NAME --describe "WORDS"` starts him from his description, with one paid call (MCP: `actor_make` with `new`). `GAME` is a game of the games checkout or a copy by its name.

A picture made elsewhere is a round too: `--from FILE --made-by "WORDS"` takes it in place of the paid call, for nothing, and keeps what made it (the tool or model and its prompt) as the round's recipe. It is how one character is dressed for another setting by an image editor from his own approved picture. A photo theme's still says that nothing in it carries text, a logo or a brand mark, and a photograph under 256 pixels on its longer side is refused: say the box with `--size W,H`. A pose made again with `--redo --describe` keeps its box and its last round's model. The dry run of `gp theme pose clip` says the still's size and warns of a thumbnail. A clip made from words is cut at 24 pictures a second, as one a move drives is.

`--like FILE`, once or more, gives pictures of who he is made like (GitHub issue 491): they are sent with the call as references, and the prompt says what is taken from them, his face, colours and markings, and that nothing else is (not the pose, the setting, the light or the kind of picture). The dry run counts them in the call's credits and refuses more than the model takes. The pictures are kept in the home's run by their bytes (`kept/SHA.EXT`, which no commit lands) and named in the round's recipe, so `--redo` sends them again on that machine.

`--lift auto|vision|birefnet|none` lifts the still's figure from its ground by its shape, as a clip's frames are (GitHub issue 415; [moves.md](moves.md), "Lifting the figure"). The still is then made in a plain grey studio and no ground is named in its prompt: a cut by colour leaves the floor and shading a model draws on a coloured ground, and a coloured ground lights the figure. The picture is cut to the figure's own box with no shadow (a clip's frames keep theirs), and the round's recipe keeps `lift`. `--recut` cuts the pose's latest round again from the picture as the model returned it, with no call and no new round, so a still made before is lifted for nothing: `gp theme actor new GAME THEME --actor NAME --size W,H --recut --lift auto`.

1. Dry run first: `--dry-run` prints what it would make, the prompt and the cost, and writes nothing. It makes what is not there: the theme and its source folder (`THEME-src`), the game's data layer (`gp theme data`'s), the version 2 actor, the theme's prompt layers (gp's own words for `global` and `lighting` where the theme keeps none; `--global "WORDS"` says the theme's own) and his own (`--describe`, `--look-features`). `--picture photo` on a theme with no layers yet says its stills are photographs (the default is `sprite`): it is kept as `picture` in the theme's `prompts/theme.toml`, and gp's own words and the still's sentences are then a photograph's. An existing theme's setting is changed by hand in that file, with its `global` and `lighting` words.
2. The pose is the first of his body in the data layer (`--body`, `--pose`). Its box is the size of the game's own picture of that pose, or `--size W,H` in game pixels: he stands on the bottom edge of the game's picture, centred on it.
3. The prompt is composed from the layers as a clip's is: the theme's shared words, the lighting, his description, then that he stands whole in the picture on one flat ground. The ground is `--ground`, else the one he keeps, else the theme's, else magenta, and it is kept for him. No reference is sent. For a `photo` theme the sentences ask for the whole figure from the top of its head to its feet, upright and facing the camera, on a seamless studio backdrop of the ground's colour with no horizon line and no cast shadow. `--model` and `--ratio` are `gp theme generate --picture`'s. The model is `--model`, else the theme's `still_model` in `prompts/theme.toml`, else `gen4_image`; the first character's `--model` is kept as the theme's, and the dry run says where the model came from. `gp theme prompts show GAME THEME` prints both settings.
4. The call asks first, as every paid call does. The picture's ground is cut, the figure is fitted into the box times the theme's scale, and `gp theme build GAME THEME --check` passes on what it wrote. When the figure came back with colours near its ground's hue, it says so and names the grounds that are safe.
5. The picture waits on the pending page as a candidate of the cell `NAME-POSE`, with its recipe: the prompt as sent, the layers by hash, the model, the seed where the model takes one, the ratio and the ground. An approval keeps it (`[approved_recipe]`). `--redo` alone sends the kept recipe again unchanged; an approved pose is made again only with `--redo`. Run again for a character that is there, the command makes his next round: a new `--describe` or `--look-features` replaces the words the theme keeps, and either may be left out, when the kept words stand. The new picture is written into the theme at once. His clips were made from the still before it, so his set lists each as stale, and `gp theme actor moves make` makes them again (docs/moves.md, "A character's set").
6. A round the owner sent back keeps their words. The next dry run prints them under `last round was sent back for:`, for whoever writes the next words; it changes no prompt by itself. `gp theme pending GAME THEME --prompts` lists each waiting pose's rounds, the newest first, with the model, the cost, the send-back and the prompt each sent, its lines marked `+` and `-` against the round before. The pending page shows the same side by side.

Then his clips: `gp theme pose clip GAME THEME --actor NAME --pose POSE --words "..."`. The moves he does are said once in his set, and `gp theme actor moves make` makes the clips that are missing ([moves.md](moves.md#a-characters-set)).

## A remake of an earlier build

A game remade from an earlier gp build has an original to match: that build. `gp game compare A B` plays both, A the earlier build and B the remake, on the same input, with no ROM, and says for each named value the first frame they part, both values there and both at the end. The MCP tool is `game_compare`. Each game runs through its own module, built when it is missing. The pictures and stages of a game written by hand are built from its own files for the run, since two copies of one game name the same folder under `$GP_HOME/work/assets`.

```sh
gp game compare old_hop my_hop --baseline main
gp game compare old_hop my_hop --frames 900 --hold right@10-200 --map counters.lives=counters.hearts --lead-a 90 --lead-a start@30-34 --seeds 20
```

It exits 0 when nothing parts and 1 when something does. Frame 0 is where the shared input starts, and frame N is after N frames of it; `--json` also gives each game's own frame.

| What | How |
|---|---|
| Values | `level`, `rules.NAME.state` and `counters.NAME` when both games have them by the same name. What only one has is listed and fails nothing. A level or rule whose names the two games share none of is listed as not compared |
| Names that differ | `--map A_PATH=B_PATH`, repeatable, or `--map-file FILE` with a `[map]` table (`"counters.lives" = "counters.hearts"`). Any path `gp interp run` prints can be mapped, such as `entities.player[0].x`. `entities.KIND` is how many of a kind are there, for arrivals. `rules.a.states.x=rules.b.states.y` holds two states with different names to each other |
| Input | `--hold` with `--frames`, as `gp input-log generate` takes them; `--input` with an input log or a frames file; `--baseline` with a baseline of either game, by name or file, each game that has its level starting there |
| A title screen | `--lead-a` and `--lead-b`: what one game plays alone before the shared input, a number of frames and the spans held in them |
| Chance | Both games' generator is set to `--seed` (0) at power-on and again where the shared input starts. `--seeds N` plays N seeds and says for each value how many part, when, and the least, mean and most of each game's end. The output says which game drew. The same seed gives the same draws only while both draw in the same order, so compare the spreads of games whose rules draw differently. A game that keeps a generator in its own block is not reseeded |

A person's own play is a frames file. The game's screen page writes one in MODEL ONLY, beside a video (`$GP_HOME/videos/GAME/NAME.frames`, [a video of your play](mechanic-page.md#a-video-of-your-play)) and with a report (`$GP_HOME/reports/GAME/ROW.frames`), and `--input` takes it. The PLAY tab keeps no presses, so a play there can't be given yet. Give the build the person played as it was: a play begun from a save does not start at power-on.

`gp model refine` fits the remake's numbers to the earlier build:

```sh
gp model refine my_hop --against-game old_hop --baseline main --number entities.player.run.walk_speed
```

It takes the same input, map, lead and seed flags, and rewrites the remake's `model.toml`, or a copy's with `--model`. Each `--number` is tried alone: the earlier build's own value first (`--number PATH=PATH` when that model has it by another name), then a quarter, a half, twice, four times and zero, then the gaps beside the best halved. One value is kept a round, when the values compared first part later, none parts earlier on any seed and no fewer frames are together. A number whose evidence cites a line of code is not moved. `--value PATH` fits to some of the values only. It exits 0 when they no longer part.

It is not the lockstep loop ([refining from the lockstep](interpreter.md#refining-from-the-lockstep)): it plays from the start and never resyncs, tries only the numbers named, changes one at a time, and asks no question when a rule is missing.

## Reachability

`gp interp reach` puts `gp_interp::reach` (from the mechanics research (game-printer's docs/research/mechanics.md, not carried here)) behind a command. With the player alone in a level it lists the places it can stand, whether the goal is one of them and the jump's envelope:

| Template | Rise | Airtime | Carried walking, running |
|---|---|---|---|
| Badge In | 48 px | 40 frames | 40 px, 80 px |
| Swing State | 71 px | 59 frames | 88 px, 142 px |
| Signal Failure | 63 px | 53 frames | 66 px, 106 px |

Every level of the three is reachable. Writing them found one that wasn't: Badge In's ninth floor had a four-cell gap up to a desk that the player alone can't clear, while the search with enemies in the level crossed it by bouncing off a reply-all chain. The gap is now three cells. Reachability alone and a run with enemies answer different questions, and an original's check runs both.

## Composition

Badge In and Swing State take their mechanics from Moss Hop and Super Mario Bros. by the composition rules in the mechanics research (game-printer's docs/research/mechanics.md, not carried here) ("Composing games from mechanics"). The composer is a person for now: no tool rescales or checks a composition yet (open-questions row, M5).

| Rule | How it was applied |
|---|---|
| One writer | Each entity has one of `walk`, `patrol`, `fly` and `path`, as the schema already requires |
| Interfaces met | Stomps assume a falling player, which both players have. The printer's sliding shell "kills enemies it touches" in Super Mario Bros.; the model has no enemy-to-enemy contact, so here it slides through them, an assumption reported rather than patched |
| One order | Both games use the system order Moss Hop states |
| Scale | All three sources use 16-pixel tiles, so pixel speeds copy unchanged. The originals run at 60 frames a second, the NES's 60.1 rounded, a change of about 0.16% in every speed per second, below the 3% the contracts allow |
| Ratios | A speed taken from a source keeps its ratio to the source player's walking speed. The goomba walks at 0.5 against Mario's 1.5, so Badge In's middle manager walks at a third of the associate's 1, rounded to 1/65536 as `0.3333282470703125`. The shell slides at twice the walk (2), the bullet at the walk (1), and Swing State's pollster at half the candidate's 1.5, Moss Hop's slug ratio, as 3 pixels every 4 frames. Every stomp depth is at least the player's `max_fall` (4), so a stomp can't be fallen through |
| Playable | `gp interp reach` on every level, and a recorded run with the enemies in |

Each taken value's evidence says where it came from and what was converted, with a ref of the form `inspired-by:<template>` (not a file, so a packed template's check doesn't need the other template), and the manifest's `inspired_by` records the same as data:

```toml
[[inspired_by]]
template = "platformer"
took = ["entities.walker.walk", "entities.walker.fall", "entities.shell.machine", "entities.bullet.fly"]
into = ["entities.middle_manager.walk", "entities.middle_manager.fall", "entities.printer.machine", "entities.reply_all.fly"]
note = "Speeds kept at their ratio to the player's walk; the sliding shell kills instead of hurting; frames and sprites dropped"
```

game-printer's `gp template check` required one `into` for each `took`, each `into` path in this model and, when the other template was beside it in `templates/`, each `took` path in that one's model; gameprinter's `check` holds a ROM to the pins only, and doesn't read `inspired_by`. Only mechanics and their numbers are taken, as the research's clean-room table allows: no level or sprite of a commercial game is in an original, and neither is a name or text from one.

## The mechanic index

`registry_search` ([agent tools](mcp.md#registry_search)) indexes every template by the mechanics its model uses, worked out from the model each time it searches (`gp_mcp::registry::mechanics`), so the index can't go stale. A mechanic is named by its carrier's role and the component, with a suffix for the options that change how it plays:

| Kind | Names |
|---|---|
| Components | `<role>:run`, `jump`, `walk`, `fall`, `fly`, `hop`, `path`, `patrol`, `contact`, `machine`, `ext` |
| Options | `run.acceleration`, `run.deceleration`, `run.skid`, `run.run_button`, `run.air_control`; `jump.variable_height` (`gravity_held`), `jump.bands`, `jump.coyote`, `jump.buffer`, `jump.move_first`; `walk.turn_at_ledges`; `fly.aimed`; `path.wait_near`; `contact.stomp`, `contact.keep_on_stomp`, `contact.<touch>` (from the entity and its machine's states: `kick`, `collect`, `kill-player`, `hurt-player`, `nothing`); `become` |
| The game's | `game:timer` (a counter with `every`), `game:conditions` (a transition with `if`), `game:restart`, `game:level_chain`, `game:reset`, `game:exits`, `game:spawn_ahead`, `game:spawn_table`, `game:goal`, `game:pits`, `game:camera.no_scroll_back` |

A search can require mechanics (`mechanics`, as `role:mechanic` or a mechanic for any role), ask for the templates that took from one (`inspired_by`), and rank by likeness to an example (`like`, a template): each result's `similarity` is the share of mechanics the two have in common (Jaccard), and results come most alike first. Each result also lists its `mechanics`, its `inspired_by` entries and `taken_by`, which holds the templates whose provenance names it. On game-printer's six templates, `like = "badge-in"` ranked Signal Failure (0.63) and Swing State (0.62) above Moss Hop (0.37) and Super Mario Bros. (0.34), each list running from most alike to least.

## Tests

| Test | What it checks |
|---|---|
| `crates/gp-assets/src/authored.rs` | The same file builds the same image and map; the lift of the image is the authored data and packs back to it; a cell no metatile draws and a missing property are refused |
| `crates/gp-interp/src/reach.rs`, `a_playthrough_with_the_slugs_replays_to_the_goal` | A run found with Moss Hop's slugs in a made-up level replays to the goal from power-on |
| `crates/gp-interp/src/baseline.rs` | Holds from button frames round-trip through the input log; a baseline round-trips and refuses an expectation past its frames |
| `crates/gp-cli/src/template_build.rs` | The pins are rewritten in their own table only |
| `crates/gp-mcp/src/registry.rs` | The index names mechanics by role; likeness is the share in common |
| `crates/gp-cli/tests/mcp.rs`, `an_agent_finds_moss_hop_generates_art_and_checks_a_publish` | Over MCP: `inspired_by = "mosshop"` finds Badge In and Swing State, a `mechanics` filter, and `like = "mosshop"` ranks Moss Hop first with Badge In in its `taken_by` |
| `just originals` (in `just check`) | Each original builds with current pins, holds its build to its pins (`gp template check`), checks its model against its build and in canonical form, replays its baselines, and passes `gp validate` |

## Limits

- The originals are platformers, the schema's one genre. Their art is stub tiles until someone draws it, and the stub tiles fill the NES pattern table's shape (docs/stubs.md, "Limits").
- No tool composes mechanics yet: the conversions above were done by hand, and the composition check (one writer, interfaces, order, ratios) isn't built.
- The search finds a run, not a good one. It holds the jump button whenever it can, and with `PLAYTHROUGH_LIMIT` (4,000 places) it may miss a run a level does have; a level with momentum puzzles needs the reachability search's own limits lifted first (open-questions, "Does the reachability search carry momentum and see enemies?").
- A model baseline holds what the interpreter does. A built module's run is held to it for the scratch game alone (`just scratch`); the three originals have no hook code and no module.
- The contract's metric checks of borrowed mechanics against their sources' profiles aren't run on originals: `gp validate` holds a game's play exactly by its own baselines, and nothing measures a tolerance yet.
