# Landing a change

A change lands on `main` in `gameprinter` or `games` as a commit and a push. Nothing else stands between a change and `main`: the model gate, which tested a game's patch in a home of its own and moved the branch when it passed, was deleted on 2026-12-17 (GitHub issue 195), as the tool gate and the train had been before it (GitHub issue 202). A game's change is held after its commit by the play check, `gp clip check` (below).

Every commit passes the ROM-blocking hook (`.githooks/pre-commit`), and its subject is 72 characters or fewer (`.githooks/commit-msg`). A commit with a ROM's bytes, a game image, or anything else the hook refuses doesn't happen. Only the person edits the hook (`.githooks/`, `scripts/romguard/`).

## A commit lands it

A change to gameprinter or to a game reaches the person and `main` this way (a game's change needs no build or publish):

1. Commit it, on `main` or on a branch that is pushed to `main` when it is ready.
2. Run the tests of the code it touches, and for a page script `node --test mechanic/*.test.mjs`.
3. Publish the build: `cargo build --profile fastdev -p gp-cli`, then `gp self publish` from that build. The running `gp serve` moves to the new build by itself once no request is running.
4. Open the page and use the change before saying it is there.
5. Push. GitHub runs the full checks on the push and says green or red.

A red check is fixed by the next commit, or the commit is reverted. Git keeps every version, so a bad change costs a revert and no more.

A loop worker on a tools row commits on its own branch (`loop/STEP`) and never on `main` or a push: the commit on its branch is the landing, and the person's session merges it into `main`, publishes and pushes. The runner keeps a tools worker's tree and branch while the branch holds a commit `main` doesn't (crates/gp-cli/src/builds.rs, `unmerged_commits`). Run `just check` before a push to hold the whole check on this machine.

A loop worker on a game's row commits on its own branch of the games checkout too. When its step ends, gp serve's runner lands the branch's commits on the games checkout's branch (a fast-forward, or the commits rebased onto a tip that moved) and runs the play check from the tip it landed on (`crates/gp-cli/src/land.rs`). A row the person is still iterating on lands nothing until their LAND IT (`gp_mcp::iterating`). A card's YES that lands a patch or an import does the same: the runner makes the change in a tree of the tip, commits it and lands it, then runs the play check.

Until 2026-12-03 every change waited about twenty minutes on the tool gate before reaching `main`, and the owner waited with it; the owner had not asked for that. The tool gate stayed as an option until 2026-12-17, and the train, which stacked the loop's handed-in patches and gated them together, went with it: together they caused failures on main. The model gate went the same day, its checks moved to the play check after a commit.

## The play check

`gp clip check GAME [--since REV]` holds a game's screens after a commit (docs/loop.md, "The screen check after a commit"): the clips the change can move are measured and held to the game's scoreboard, and the game's locked looks (below) are played again. It exits 1 when a clip's screen fell, a locked look moved, or a clip couldn't be measured. It needs the person's ROM, so it runs in the games repo (`just screens`) and from gp serve's runner, never in gameprinter's `just check`. A failed check is fixed by the next commit, or the commit is reverted.

What the model gate held that the play check doesn't: a kind with no picture added to a game whose kinds all have one, the package scan of the patched tree, append-only files merged by their rows, and the scores counted per run. The scan runs in `gp package scan` and in the games repo's hook.

A game with no clips has no screens to hold, so the runner runs that game's own checks instead ([loop](loop.md), "The screen check after a commit").

### The stages a landing changed

On such a game the runner also runs `gp level verify GAME --level L` on each stage L the landed commits changed (GitHub issue 395; `crates/gp-cli/src/land_stages.rs`). A stage changed when its table in the model did (its description and how it is drawn aside), or an asset it reads did: its grid, its spawns' table, the metatiles of its grid, wherever the game keeps them (`authored.toml`, `level-data/`, `assets/`). A comment, a palette or a rule of the whole game changes none.

| `gp level verify` says | The landing's check |
|---|---|
| It could NOT be finished | Fails, and the row says which stage and how |
| It can be finished, and a rule of its level kit is broken or its layout is the original's | Passes, with those words in the note |
| NOT CHECKED (no goal, or a search that stopped at its limit) | Passes, and the note names the stage and why |
| It refuses the stage (a game with no level kit, an arcade board) | Passes, and the note names the stage and why |

Every changed stage is checked, whichever fails. A game with clips is not held to this: its screens are.

### The themes a landing changed

On such a game the runner runs `gp theme look painters themes/NAME --game GAME` on each large-art theme the landed commits changed a file of (GitHub issue 397): gp's two painters, the page's and the tools', paint frames of the game's baselines in it. A frame or a picture further apart than the game's contract allows fails the check, and the row says which, on which frame and by how much ([format v1](formats/format-v1.md#a-games-own-theme)). A theme it can't play (no browser, a file that won't read) fails nothing and is named in the note. A port's theme isn't checked here: its own checks may run the command.

## Approved looks

When the owner says yes to a look (a quest-log row's clip and frames, judged on the screens in the game's own pictures), `gp mechanic approve GAME ROW` locks it: the row's clip (a corpus clip, or clip N of a row once it is in the corpus as GAME.ROW.NNN) is played as `gp picture` plays it, and each of its frames from the row's `from` to `to` is written to the game's `approved.toml` with its pixels apart from the original on each layer (the screen measure's distances):

```toml
[[look]]
row = "get-ready-screen"
clip = "tapper.l1.001"
frames = [70, 88]
look = "game"
approved = "2026-11-20"
apart = [
  [70, 0, 0],
  [71, 12, 0],
]
```

The play check plays each locked clip again after every commit that can move a clip, and fails (`looks_moved` in its JSON) when a locked frame is further apart from the original on either layer than when approved, or isn't compared any more. Closer passes. No tolerance moves a lock; the owner's yes again (`gp mechanic approve` once more, which replaces the row's lock) does, and the file is read as the commit leaves it, so a commit that edits a lock shows it in its diff. Only the game's own look is locked yet: a theme's look is refused.

gp serve's runner locks a look as a commit of its own: it measures in a tree of the games checkout's tip, commits `approved.toml` there and lands that commit on the tip, measuring again on the new tip, up to three times, when the game changed on the tip while it measured. On 2026-11-23 a lock measured on a tip taken before a landing that moved its clip landed on top of that landing, and every later change failed on it.

## Clips go in on their own

While gp serve's runner is on and the loop isn't halted, it imports every two minutes, for each game with mechanic sessions, the clips the sessions have that the corpus hasn't: a dry `gp corpus import`, and when that would add clips, the import made in a tree of the tip, committed and landed, then the play check. A set of clips that failed isn't tried again until the sessions give another. What it did last is in `$GP_HOME/work/loop/kept/GAME.json`, and in the runner's status (`kept`).

## The tests lane

`cargo test --workspace` runs its test binaries one after another, so it takes their sum: 277 to 294 s on the owner's Mac on 2026-12-02 for 86 binaries and the doctests, four of the binaries most of it. The lane now takes about as long as its longest binary (GitHub issue 117). `scripts/check/test-binaries.py` does it, for `just test`:

1. `cargo test --workspace --no-run` builds the tests once (the step `test compile`), and its JSON names each test binary.
2. Cargo is asked what it would run (the step `test plan`): `cargo test --workspace --tests` with the script itself as the runner of every target, which runs no test and writes down each binary with the folder and the whole environment cargo started it with. A test then runs exactly as under `cargo test`: in its package's folder, with cargo's and the toolchain's variables. One test that makes a fresh home and runs cargo inside it failed without them.
3. Each binary runs as a process of its own with `--quiet`, several at once, and `cargo test --workspace --doc` as one more run, `tests/doctests`. How many at once: `$GP_TEST_JOBS`, else the machine's cores less a quarter and never under 2 (14 on 18 cores, 3 on GitHub's 4). The binaries that took longest in the last run start first.
4. Each binary's line is printed as it ends (`check-step: tests/NAME S s`, with ` (failed)` and its whole output before it when it failed), also when the lane failed or was stopped. NAME is PACKAGE for a library's unit tests and PACKAGE.TARGET otherwise (`gp-cli.gp` is gp's unit tests, `gp-cli.level_data` is `crates/gp-cli/tests/level_data.rs`). Each binary's output is kept in `target/test-runs/NAME.log`, with the last run's times in `times.tsv` beside them.
5. Every binary runs to its end whatever fails, and the lane's failure names every failed binary and the end of each one's output.

Every test runs exactly once, or the lane fails: the binaries cargo's build names as tests and the binaries cargo would run must be the same files; each is started once and must end; and each must run as many tests as its `--list` gives, with none filtered out. The doctests are checked by their run's exit alone.

GitHub runs the lane as shards, a job each (GitHub issue 122). `just check-tests I/N` (and `just test I/N`) hands the script `--shard I/N --times scripts/check/test-times.tsv`: steps 1 and 2 are the same on every shard, and of the runs (the binaries and the doctests) the shard runs part I of N and names the rest as the other shards'. The parts are cut by the script's `split`: the runs by their kept seconds, longest first and the same length by name, each to the part with the least so far. It reads the names, N and `scripts/check/test-times.tsv` and nothing of the machine (never `times.tsv`), so every shard of one commit cuts the same parts, and each prints the hash of the whole list of names, the same in every shard. Every run is in exactly one part whatever the names and the times say: a run with no kept time, or one of 0.0 s, counts as a second, and stale times only make the parts uneven. The script checks the parts it cut against the runs before it starts one, and the checks of the paragraph above are then of the shard's own runs. `repo_checks.rs`'s `the_shards_are_every_test_run_each_in_exactly_one` holds the cut to that for one to eight parts, with the kept names, with names the file lacks and with no times, in either order, by `--split N` (names on stdin, `I`, a tab and `NAME` out, no cargo). `just check` gives no shard and runs the whole lane. The shard is the recipe's argument and no variable of the shell, so one left in a shell can't make `just check` run a part.

`scripts/check/test-times.tsv` is the seconds of each run from one run of GitHub's tests (run 47037790730 on 2026-12-03: 87 runs, 1,641 s, of them `gp-cli.mcp` 329 s, `gp-cli.gp` 283 s, the doctests 261 s, `gp-cli.validate` 227 s and `gp-cli.model_static` 221 s). In three parts that is 546, 548 and 547 s (555 each as the script counts, a run of no time as a second), with the three longest in three parts. To renew it, write the `check-step: tests/NAME S s` lines of one run's tests jobs there.

`just test` runs `cargo fetch --locked` before the script, so every crate the lock names, for any platform, is in cargo's cache: the tests of `gp-kit`'s make run `cargo metadata` and `cargo vendor` with `--offline`, which read them all, and a build downloads only the crates it compiles. GitHub's tests job, with a dependency cache of its own, had no `fiat-crypto` (a crate of another platform's backend) and its tests failed on 2026-12-03. With every crate there the fetch reads no network.

Binaries whose tests share something a test can't have twice (a fixed port, a fixed path, the home) are named in `scripts/check/serial-tests.txt`, one a line with why, and never run beside each other; the others still run beside them. The list is read from the tree, since it changes only what runs at once. A name there that is no test binary fails the lane. It is empty today: the tests already ran at once inside a binary, each in a folder of its own, and twelve whole runs of the lane side by side on 2026-12-02 (eight in the fastdev profile, four in dev with the slow tests on) found no two binaries that share a port, a path or the home. Two tests did fail beside other binaries, and each was fixed where it was. One runs cargo from a fresh home and needs the toolchain's variables cargo gives a test, which is why the lane asks cargo for each binary's environment (2 above). The other, in `tests/mcp.rs`, published two copies of the dev gp, and macOS checks a new file whole the first time it runs: 8 to 11 s for a copy of the 412 MB dev gp, past the ten seconds `gp mcp` gives a new build to answer `--version` once other binaries start beside it. It now publishes hard links to the gp cargo built (under 2 s), with a copy where the folder allows no link.

## Published builds

`gp self publish` publishes the gp it runs as the build of the commit checked out at `$GP_HOME/bin/gp-<commit>` and points the link `$GP_HOME/bin/gp` at it (`just publish` builds and publishes in one). In gp's own checkout it publishes only a build cargo's list of its sources (`gp.d` beside the binary) says was built from the files as they are: a build made before one of them last changed, a build of another checkout, and a copy of a build with no list beside it are refused, since each would name an earlier build by the commit (issue 413). The link only moves forward: a build of an older commit is published but not linked. A linked commit that the branch doesn't hold (a history rebased under the link) doesn't count as newer, so the publish takes the link and says so. `gp loop health` says where the published gp stands against main's tip. A published commit main doesn't hold is a PROBLEM, unless main holds a commit with the same files (a squash of it) or another local branch holds it: a gp published from a checkout on a branch not merged yet is said to be that branch's, how far past main's fork and how far main has gone since. The eight newest builds are kept. Published builds are `fastdev`.

Publishing keeps the newest 8 builds, the linked one, the ones a game's port run is on, and any build a process on this machine is running now (`ps -axo command=`, a command line that begins with the build's path).

Beside each build the publish copies the page's own files from the tree it was built in: `$GP_HOME/bin/gp-<commit>.pages/` holds `mechanic/` (the game's page, the loop page, the journeys) and `editor/dist/` (the editor). A published gp serves those, and falls back to the checkout's files only when its build has none, so the person's page changes only when gp is published and gp serve moves onto the new build. A build's page files are pruned with it.

The players the page plays with (`gp_play.wasm`, `gp_arcade_play.wasm` and `gp_controls.wasm`, which `scripts/web/build-play.sh` builds into `target/play-web/`) are published beside the page in `gp-<commit>.pages/play-web/` when the tree's `target/play-web/.built-from` says they were built from the commit's own sources: git's hashes of the player crates, every crate they depend on by path, `Cargo.lock` and `build-play.sh`. A published gp serves those before the checkout's, so the page and the players it calls are the same commit's. `gp self publish` builds them first when they are missing, unmarked or marked with other sources, so a change to gp's own crates alone builds nothing, and a failed build publishes nothing. Before this, a published gp served whatever `target/play-web/` the checkout held: on 2026-12-09 that was a `gp_arcade_play.wasm` six days older than its page, and a theme's scene tune, whose page calls the board's keep and put-back exports, played silent.

The pieces a game is built to play with are published the same way, in `gp-<commit>.pages/play-build/`: `gp-web-prep`, and `web/` with `gp_web.wasm`, `gp_board.wasm`, `gp_controls.wasm` and the page's scripts, as `scripts/web/build-preview.sh` leaves them (GitHub issue 353). `gp self publish` builds them into `target/play-build/` when its `.built-from` names other sources than the commit's (`gp-web`, `gp-web-board` and `gp-controls`, every crate they depend on by path, `Cargo.lock`, `build-preview.sh` and `scripts/web/page/`): under two minutes after a change to one of those crates, nothing otherwise. It also makes the build's module kit in `$GP_HOME/work/module-kit/`, which `gp loop clean` keeps while that gp is the published one. `build_publish` builds a game with these ([build_publish](mcp.md)), so a change to a game never waits on gp's own sources.

`just check` doesn't build the editor; `just publish` runs `just editor` first. Publishing is all or nothing: a tree with `mechanic/` and the editor's sources whose `editor/dist/index.html` is missing publishes no build, no page and no link, and says which is missing. `gp loop health` says PROBLEM when the published gp has no `mechanic/` or `editor/dist` in its `.pages` folder, or when a running gp serve found no editor to serve (its start line said the editor isn't built).

The published gp is a `fastdev` build with no features (`cargo build --profile fastdev -p gp-cli`, as `just publish` does). One build differs from it, on purpose: a release (`just release-build`), built in the `release` profile with the `bundle` feature, which carries the page's files in the binary.

`just publish` publishes the build of the commit checked out here.

## Affected clips

A score costs what a change can move. Each clip's run records what it read (`gp_sim::reads`): the spec's kinds, levels, machines, counters and cameras note each element a clip touches (anything that sees a whole list notes all of it), and the hooks note each call by the hook's name. `gp corpus score` keeps them in the score's JSON (`reads`, by clip), next to a fingerprint of everything else the score read (`fingerprint`, crates/gp-cli/src/affected.rs):

| Part of the fingerprint | What it covers | Changed: |
|---|---|---|
| `gp` | This gp build | every clip |
| `mapping`, `contract`, `rom`, `input` | The state mapping, fidelity.toml, the ROM and the run's input | every clip |
| `tolerances`, `catalog`, `pictures` | The tolerances, the mechanic catalog and the model's decoded pictures | every clip |
| `spec` | The spec but its lists' elements | every clip |
| `lists` | Each kind, level, machine, counter and camera, by name, as a hash of the compiled element | the clips that read it |
| `hooks` | Each hook, as a hash of the code it can reach in the game's `ext/` crate (below) | the clips that called it |

`gp corpus score GAME --run R --reuse EARLIER.json` compares the fingerprint with an earlier score's. When a part every clip reads changed, every clip is scored. Otherwise only a clip whose earlier reads meet an element or hook whose hash changed, a new clip, one whose recipe changed, one that couldn't be scored or was stopped, and one with no reads recorded. Every other clip keeps its earlier row. The output's `affected` says what changed and how many clips were scored and kept.

A hook's hash covers the code it can reach (crates/gp-cli/src/hook_closure.rs). In game-printer build.rs hashed every template's hook crate into the binary; a game's hook crate is now its package's `ext/`, outside gp's build, so gp reads it when it scores. The crate is read with syn: each fn, const, static, type, struct, enum and trait is a unit, and each item of an `impl` belongs to the type it is for. A unit reaches the units its names resolve to, by module as Rust resolves them, and every method of a type it names. A hook is the type `exts()` registers under its name. Doc comments, comments and test modules change nothing. The crate's other files and its Cargo.toml are in every hook's hash, and a crate that can't be read so (an `exts()` of another shape, a `#[path]`, a file that doesn't parse) makes every hook the hash of the whole `ext/` tree, which is what every hook was before 2026-11-12. Matching is by name, so a hook reaches more than it calls, never less: in a game whose `ext/` registers 17 hooks, a change to one type's `step` moves only the hooks that name that type, where it moved all 17 before.

A clip exact in the earlier score stops at its first wrong frame while the mapping is the earlier score's: a split decides it is worse, so the rest of its run isn't needed.
