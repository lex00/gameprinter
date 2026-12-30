# A game's module

A game with hooks ships one Wasm module: the interpreter, the presentation and the game's hook crate, compiled together. Games with no hooks have none and run in the page's own build.

## Building one

```sh
gp game kit -o KIT
gp game build GAME_DIR --kit KIT -o module.wasm
```

The kit holds the tool's source for those crates and the crates they need. `gp game build` copies the kit and the package into `$GP_HOME/work/module-build/NAME` and runs cargo in a sandbox: it reads that folder, the toolchain and the system's own tools, writes only that folder, and has no network. On macOS that's `sandbox-exec`, on Linux `bwrap`. With neither, it won't build.

`gp game test GAME_DIR --kit KIT` runs the hook crate's own tests the same way: the kit and the package copied into `$GP_HOME/work/module-build/NAME-test`, cargo in the sandbox, offline, with the package's `Cargo.lock` (the kit's, as `gp game build` does, when the package has none or one that doesn't fit the kit), built for this machine instead of the browser. Nothing is written in the package folder, so no `ext/Cargo.lock` or `ext/target` is left behind as a `cargo test` in `ext/` would. It exits 1 when a test fails, with cargo's last lines. The game gate runs the same thing for a patch that changes hook code. On Tapper's package (games branch tapper-2): "ext: 3 tests pass" in under 5 seconds.

`gp game build GAME_DIR --tuning` builds the module PLAY uses while a game is tuned: the same game, built in seconds after a change to its code, larger, and kept apart from the module that is scored and published ([how long a change takes](originals.md#how-long-a-change-takes)).

The package ships a `Cargo.lock` at its top, made once with `--update-lock`. A hook crate may depend only on gp-sim and gp-cycles and may have no build script, proc macro, or target-specific dependency. gp-sim gives it the maths for things that slide, curve and bounce ([maths for a game's code](game-maths.md)).

The same kit, package and lock give the same bytes on any machine. `games`' CI builds the module on this Mac and on a Linux machine and fails when the hashes differ. To get there, a small wrapper in front of rustc names each crate by its name and version and remaps build paths, because cargo otherwise mixes the host and the path into each crate's identity.

`gp package scan DIR --wasm FILE` reads every data segment and custom section of a built module, and any `.wasm` in the folder, against the package's ROMs. Thirty-two matching bytes fail it.

## In the page

A game's `play/module.wasm` is installed and checked like its other files, and `page/module-host.js` runs it in a Worker from `page/module-worker.js`. A game with hook code and no module is refused at install. The page's own `gp_web.wasm` has no game's hooks and refuses a model that names any.

The page lifts a game with its own gp, and the module reads what it wrote with the gp that built it. A module built by an older gp refuses a presentation text a newer one added to, so after a release that did, each published game with a module is published again before the page is deployed. Until it is, the game doesn't start, and the page says why: "this game was made with an older gp than this page; its maker has to publish it again", with the module's own words after it (`page/module-age.js`, GitHub issue 367).

The page's code calls the game synchronously, so it waits on a shared buffer. Shared buffers need the two `Cross-Origin` headers in `public/_headers`, and without them the loader refuses to start a module.

Limits, checked by the `module` section of `check-page.mjs` with small test modules:

| Limit | Value | What happens |
|---|---|---|
| One frame | Ten frame-times (167 ms at 60 fps) | The Worker is ended and the page says so |
| Any other call | 30 s (`gp_run_frames`, 600 s) | The same |
| Memory | The module's declared maximum, at most 256 MB | A module with no maximum, or more, is refused. One that grows to its maximum fails there |
| Imports | None | A module with any is refused |

## Frame timing

Donkey Kong's module in the page, about 600 frames of play in headless Chrome on an Apple M5 Pro:

| | Mean | Worst |
|---|---|---|
| Time in the module | 0.11 to 0.13 ms | 2.2 to 2.8 ms |
| The page's whole call | 0.13 to 0.16 ms | 2.2 to 2.8 ms |

A frame is 16.7 ms. Phones haven't been measured (P4).

## The searches

`gp interp reach`, `gp level measure` and `gp level difficulty` run a game's hooks through its module with the world held on the host: `load-state`, `step` and `canonical-state` each frame, and each spec variant loaded as edited model text. The measure's flat floor is the one spec change model text can't say, so it is `run.flat-level`, a call that puts one session's level on the flat floor after `load`. See [docs/inventory.md](inventory.md).

## A game's own block

A hook keeps its state in the model's counters, a body's four words, slot words and the tiles. For more than a few numbers (a list that grows, a physics engine's bodies, a path being followed) a world has one block of bytes, which the game's hooks read and write and gp does not read (`gp_sim::block`, GitHub issue 323):

| In `ExtCx` | What it does |
|---|---|
| `block()` | The bytes as they stand; none in a new world |
| `block_mut()` | The same bytes, to change in place |
| `resize_block(len)` | Makes the block `len` bytes, new ones 0 and the rest as they were, and gives them to change |
| `set_block(bytes)` | Puts `bytes` in place of the whole block |

Every hook of the game shares it, and gp never clears it: a new level and a life lost keep it, and a game started over has none. While a hook runs the block is the hook's, so `cx.world.block` is empty.

The block is part of the world and of its canonical state, so saves, rewinds, the searches, baselines and the state hash carry it with nothing more. A world with no block has the state and the hashes it had before there were blocks.

The hook gives the block's version, `Ext::block_version`, 1 or more, the same in every hook that has one; a hook that gives none and writes the block is stopped in words. Raise it when what the bytes mean changes. The digest that gates a save covers the model and not hook code, so a state whose block has another version is refused when it is loaded: "Can't load a save made by other game code (its block is version 1; this code's is 2)". A save made before the game had a block, or before a hook ran, has no version to refuse it by and loads with an empty one.

A block holds 256 KiB at most (`gp_sim::block::LIMIT`), room for a physics engine's world (one of 120 bodies was 195 KB, GitHub issue 334). A hook that asks for more is stopped with its name, the size it asked for and the limit, and a state with a larger one is refused. The cost of carrying it, measured on 2026-12-22 on an Apple M5 Pro in release builds, in microseconds, the median of 9 rounds, with one small level of two bodies:

| Block | A search's frame, straight on | A search's frame from a kept place | A state noted in the rewind ring | Hashing a state | Rewind the ring holds |
|---|---|---|---|---|---|
| None | 2.9 | 4.8 | 0.11 | 0.58 | 20 s |
| 1 KiB | 3.0 | 5.1 | 0.17 | 1.4 | 20 s |
| 16 KiB | 5.4 | 7.7 | 0.37 | 7.4 | 20 s |
| 64 KiB | 15 | 17 | 0.84 | 28 | 16.9 s |
| 256 KiB (the limit) | 39 | 43 | 3.2 | 109 | 4.2 s |

A search's frame is `canonical-state`, `step` and the state decoded, and from a kept place `load-state` too. The ring is timed natively; in the page it runs in the module, where writing the state out took 0.8 us with no block, 1.6 at 16 KiB, 6.9 at 64 and 28 at 256. At 64 KiB a search is five times slower and the ring's 32 MB hold 16.9 s of the 20; at 256 KiB it is nine to thirteen times slower and they hold 4.2 s. A search also keeps a state for each place it has found and not yet gone on from (`held` beside `searched` in `gp --json interp reach`): 432 of 1,307 places on the scratch game aim, 124 to 140 of 616 to 904 on the original template Badge In's three levels. By aim's share, a search that stops at its 4,000 places would hold about 1,300 states, 80 MB on the host at 64 KiB each and 330 MB at 256. Keep a block as small as the game allows.

gp shows a block it can't read by its size and a hash. The state has them as `block.bytes`, `block.hash` and `block.version`, which `gp interp run` prints and a baseline records at its last frame, so a run that differs only in the block fails with `block.hash` named. `gp clip score`, `gp interp compare` and a clip's kept review (`api/clips/N/review.json`) say them once, after the last frame, and no measure compares them: the original has no such block. The screen page shows them under a clip's bar, for the model at the frame the clip stands at, so at its last frame they are the score's.

`crates/gp-exts/scratch/trail` is a game with one: its hook keeps a list of the places the player has been and walks a shadow along it.

## When a module stops

A call that traps stops with its cause first: the deadline, else the module's panic in its own words, else the trap (a wasm `unreachable`, an out-of-bounds read), then the wasm backtrace. A panic in the module aborts, which the host sees only as an `unreachable` trap; the module's panic hook keeps the panic's words (`panicked at FILE:LINE:COL: MESSAGE`) and its export `gp_panic` hands them to the host, which asks after a trap. A module built before 2026-11-23 has no `gp_panic` and gives the trap alone. Until then the message started with the backtrace, a stripped module's unnamed functions, and the screen page, which shows a message's first 160 characters, showed nothing of the cause.

## Reading a frame's values

A lockstep (`gp clip score`, `gp corpus score`, the mechanic page's review) reads the model's mapped values and its tracked bodies on every compared frame. `gp` calls a module through one export, `gp_rt`, with an op number and bytes (`gp_runtime::wire`). Before game-printer:game 0.2.0 each mapped path was a `query` of its own: Donkey Kong's mapping is about 160 of them a frame, and the body tracker read `entities` whole, every leaf with its path as text (about 56 KB a frame on Tapper). The first `query` of a frame also built the frame's whole view, every leaf of the state as text and a TOML tree, which took about 1 ms a frame on Tapper and 0.35 ms on Donkey Kong.

`run.query-values` in `wit/game/game.wit` (op 29) takes a list of selectors and answers, for each, its values without their paths or its error, in one call. The module reads a leaf, or one field of a kind's bodies (`entities.KIND[*].x`), from the world itself, with the same code that builds the view (`gp_interp::state::Leaves`), and builds the view only for any other path. A lockstep now makes two or three of these calls a frame: the mapping's fields, the bodies' fields, and with `--values` the level.

A module answers `info` (op 2) with the runtime protocol's package and, from 0.2.0 on, `game-printer:game@0.2.0` after it. `gp` reads that when it opens a module, and with a module that names no 0.2.0, one built before, it reads each path with `query` as before, with the same results. `gp --json clip score` and `gp --json corpus score` say which in `model_reads`: `query-values`, `query` (a module built before) or `native` (no module).

The page doesn't read values this way: it plays a module through the preview's exports, so the browser players are unchanged.

## Sound requests

An arcade game's model asks its sound board for sounds as the original's main CPU does: a byte written to one of the board's latches. A hook keeps the requests it made on a frame and gives them back through `Ext::sound_requests` (each a latch, 0 to 3, and a byte). `run.set-sound-events` in `wit/game/game.wit` (op 30, game-printer:game 0.3.0) makes `step` return them as `sound-request` events with `latch` and `value`, which `gp interp compare` holds to the original's `latch-write` events (gp-arcade's `latch_events`) frame by frame. The page reads them through the preview's export `gp_sound_requests` and feeds them to `gp_arcade_play.wasm`'s sound board ([docs/web.md](web.md)). A module built before 0.3.0 refuses op 30 and has no `gp_sound_requests`: it loads and plays as before, silent.

## Sequences ahead

A page holds a theme's pictures decoded, so it cannot hold every clip of a theme of thousands of pictures (GitHub issue 448). It asks the game which pose sequences are shown soon and reads only those. `Ext::plays_ahead(spec, world, id, frames)` is what a hook says: the sequences its instance will start within `frames` frames of the world, each by its number among its entity's `plays` names. The default says none. A hook that starts sequences from a table (a routine's turns) reads the rows to come; it changes nothing, and a sequence it leaves out is only read late, on the frame that first draws it. `gp_sim::ext::hook_plays_ahead` gives each active body's sequence now, then every hook's answer, each once. The preview's export `gp_art_ahead(frames)` gives them as JSON, each as `"ENTITY NAME"`, the words of a look's `#+ play` lines ([docs/mechanic-page.md](mechanic-page.md), "A theme whose sequences' pictures"). A module built before the export says none, and the page reads a sequence when a frame first draws it. The method came with simulation API 1.6. The tests are `gp-web/tests/plays.rs` (the sequence a body plays, from the frame it starts) and `scripts/web/page/theme-files.test.mjs` (what is read apart and what is let go).

## Not done yet

- The official client's scan of a module on fetch waits for 3.3, when `gp` runs modules.
- The kit is made from a checkout. A signed kit inside each tool release is T3.
