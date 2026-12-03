# The gates

Nothing lands on `main` in `gameprinter` or `games` except through a gate. A gate takes a patch, tests it in a worktree in the gate's own home (`$GP_GATE_HOME`, default `~/.gameprinter/gate`), and moves the branch only when it passes. Run the gate from your worktree and pass `--onto main`: without it the gate lands on the branch checked out where it runs, which in a worktree is your task branch. It tests the tip of that branch, not your tree, and a failed gate leaves the branch and your tree alone.

Every commit a gate lands passed the ROM-blocking hook. A patch with a ROM's bytes, a game image, or anything else the hook refuses stops the gate with nothing landed. A patch can't change the hook: the tool gate refuses a patch to `.githooks/` or `scripts/romguard/`, and only the person edits those.

One exception: `site/` in `games`, the list of games, holds no game code, and the game gate only takes a game's folder. It lands directly, through the ROM-blocking hook.

## The game gate: a patch to a game

```text
gp model gate GAME --patch "$GP_WORKER_OUT/fix.patch" --onto main -m "GAME: ..."
```

`gp model gate` scores the game's corpus on the tip of `games`, applies the patch, builds the game's module if its hooks changed, scans the package for ROM data, checks the model, and scores the corpus again. If no clip got worse, the commit lands on the branch. A patch that removes a clip from the corpus has to name it with `--removes`, and one that changes a clip's recipe with `--replaces`, or the gate refuses it. `--dry-run` says PASS or FAIL and lands nothing. A patch made on top of cards not landed yet names them with `--after ASK` (repeated): the gate refuses it while one of them waits, holds a yes or runs, and once one was refused or failed, and gp serve's runner runs a YES to it only after they land (docs/loop.md, "A game row's worker starts from the pending patches"). A dry run with `--after` says which haven't landed and goes on, on the tip without them.

A gate run through gp_run without `--dry-run` puts a card on the person's page, and the card asks what `--see SENTENCE` says: what the person will see change in the game, in one plain sentence for someone who hasn't read the code. The card asks "Land in GAME: SENTENCE?" and says under it "YES, LAND IT puts this change in GAME once it passes the game's checks." and the files it changes (the ask's `says` is "What you will see: SENTENCE. YES, LAND IT puts ..."); the commit's message is under the card's MORE, and it is never the question. gp_run refuses a card with no `--see`, or with code in it (a clip's id, an address, a name with `_` or `::`, a file). On 2026-11-25 a card asked "Land in tapper: a clip that starts while the bartender pours puts the beer in the mug at the tap at its start?", its commit's subject, and the owner: "no fucking idea what it wants". `--clips-only` says the change shows only inside clips and a game played from power-on is as before (a clip that starts in the middle of play is set up right, say). gp serve's runner says yes to a worker's clips-only card itself, with no question to the person, once a dry run of the same patch passed with no regression let pass (its pass kept by the patch's bytes); the card shows "Not asked:" and why, and the gate that lands it checks it as any other (the owner's standing rule of 2026-11-22; serve/runner.rs `clips_only_yes`). It says yes the same way to a worker's fix card its dry run measured closer: the pass kept by the patch's bytes has the tip's score and the patch's beside it, and the patch scored at least one clip closer to the original (it scores now and couldn't before, more frames together over as many frames, or a longer stretch together), none worse or further, and held every look the owner approved, which a pass always does (gate.rs `passed_closer`). A judgment call still asks the person: a card whose `--look` is a theme's pictures, one with `--removes` or `--replaces`, and one whose dry run scored nothing closer (row runner-yes-when-closer; serve/runner.rs `closer_yes`). The gate itself reads neither.

In order, a try of a patch (or of a batch's patches, below) on the tip:

| Step | What |
|---|---|
| Patch | Applied as it is (`git apply --index`). A patch made on an older tip that no longer applies is merged onto the tip three ways (`git apply --3way`) and the merge is gated; a merge that conflicts is a FAIL naming the files. Three kinds of file have a rule for a conflict: CLI.md, which gp writes of itself, takes the tip's side and the tool gate writes it again with the merged build; an append-only file ("Append-only files" below) keeps both sides' added rows; a game's model.toml or fidelity.toml is merged through its canonical text (`gp model fmt`'s), so a patch made on a hand-laid layout lands as the facts it changes. `--no-rebase` turns the merge off: the patch must apply as it is. A patch may change only the game's folder |
| Hook | The try's patches are committed in the gate's tree with the hook skipped, then the ROM-blocking hook runs once over all of them: HEAD at the try's base and the last patch's tree staged, so it sees every patch's change (a `stack hook` step in the steps file). Only when it refuses, or when two of the patches change the same file (the later one's bytes would hide the earlier's), each patch goes through it alone, its parent as HEAD (a `patch hook` step each), and the first it refuses fails on its own and names itself; nothing is built or scored before the hook passes. Each run is a package scan of every package folder, 20 s to over two minutes, and the gate ran it three times a patch (before scoring, before each commit, and inside git commit) until 2026-11-30 (row gate-runs-the-commit-hook-once-a-stack). A refused patch's commit stays in the gate's tree and never lands |
| Removed clips | A clip the patch removes from corpus.toml fails unless `--removes` names it |
| Changed clips | A clip already in corpus.toml whose recipe the patch changes (its fields but `name` and `why`, or the contents of the presses files it reads) fails unless `--replaces` names it: a clip made shorter or played another way can still score 100% while it holds less |
| Module | The game's module built for its hook code, once per hook code and kit: a patch that changes no hook file (a theme's pictures, model.toml, a clip) builds nothing, and the gate's lines say `module for hook code HASH reused`. The module is keyed by the hash of the files under the game's `ext/` and the kit's hash (`modules/KEY.wasm` in the gate's home), so no other tip's or build's module is taken for it; model.toml and themes are read when the game loads and are not in the module |
| Package scan | A needs-rewrite item the tip doesn't have is a FAIL. The scan compares every file of the game's folder, a theme's pictures too, with the ROMs, which is minutes for a game with large pictures. The patched tree's scan (`scan patched`) always runs in full. The tip's (`scan tip`) is only the baseline, and it is kept ("The tip's scan is kept" below) |
| Model | `gp model check` against the lifted assets (an arcade map's slots are held to the asset being there), and `gp model fmt --check`: model.toml and fidelity.toml stay in canonical form (the old guard.py's `models`) |
| Loads | No ROM the package loads only to play (a `[[rom.entry]]` whose role isn't `scored`, or a template.toml `[[loads]]`) is named as template.toml's `[source]` or corpus.toml's `[target]` (the old `ju_rom.py`): no tool may score or gate on one |
| Themes | Each theme's files against their pins |
| Pictures | When the patch changes model.toml, a kind it leaves with no picture that had one at the tip or wasn't there is a FAIL naming it, unless `--unseen` names it ("Pictures" below) |
| Hook tests | When the patch changes the hook crate (or the package's Cargo.lock), the crate's own tests, built from the kit in the build sandbox for this machine (`cargo test -p gp-ext-game`, about 12 s cold) |
| Corpus | Every clip scored and compared with the tip's: a clip at 100% stays there, no bar a clip met is lost, no clip that scored stops scoring. A patch to the model's `present` sections and themes alone is held to the picture too. Every clip held worse is listed, and any one fails the change unless the game's `tolerate.toml` names it ("Tolerated" below) |
| Approved | Each look the owner approved (the game's `approved.toml`) played again: no locked frame further from the original ("Approved looks" below) |
| Land | Committed in the gate's worktree and fast-forwarded onto the branch, else the branch's ref is moved if it is still at the tip scored |

### Timed steps

Every stretch of a model gate is a step in `steps.jsonl` in the gate's home: `{"at", "run" (the gate's pid), "step", "secs", "ok"}`, with numbers of its own on some. The run ends with a `gate` line whose `secs` is the batch's time, `whole` the seconds since the gate took its lock, and `untimed` those of them no step logged. `untimed` should stay within a few seconds; more means a piece of the gate has no step, and it gets one (gate.rs test `every_stretch_of_a_model_gate_is_a_timed_step`). On 2026-12-01 a theme-only landing of 441 s had about 220 s in no step, and they were taken for a build of the game's module; they were the two package scans (GitHub issue 12).

| Step | What |
|---|---|
| `lock` | The lock taken; `waited_s` is the wait for it, which is not in `whole` |
| `kit`, `stack base`, `rom`, `read patches` | Before the batch: the kit a module is built from written, a stacked dry run's base found, the ROM read, the batch's patches read |
| `ready` | The landing can happen: no git lock in the gate's tree, no checkout in the way |
| `patch applies` | A patch tried alone on the tip, one step a patch |
| `checkout tip`, `module tip`, `score tip`, `assets tip`, `scan tip` | The tip: its tree, its module, its score (`kept: true` when an earlier gate kept it, and then no `assets tip`), its package scan (`kept: true` when an earlier gate kept it; the time is then the reading of its key and file) |
| `checkout base`, `patch apply`, `patch commit`, `stack hook`, `patch hook` | A try: the tree at its base, each patch applied with its removed and changed clips looked at, each commit, the hook |
| `clip plays` | A dry run's `--clip` plays on the page |
| `module patched`, `scan patched`, `scan keep`, `assets patched` | The patched game's module (reused unless its hook code changed), its package scan, that scan kept under its commit, and its lifted assets |
| `model check`, `model fmt`, `loads`, `themes`, `pictures`, `hook tests` | The checks of the table above |
| `score patched`, `locked looks` | The corpus scored, the approved looks played |
| `curves commit` | The commit of curves measured again, through the hook |
| `land`, `land reused` | The landing, or a passing dry run's commit landed with no scoring |

Steps are never one inside another, so they add up.

### The tip's scan is kept

A package scan is decided by what it reads and nothing else, so the gate keeps the tip's baseline (the files of its needs-rewrite items by count, and the scan's exit) in `scans/` in its home, beside the kept scores, and the next gate on the same tree reads it: its lines say "the tip's scan kept from COMMIT, read with no scanning". A gate also keeps its patched tree's scan under the commit that tree is at, since once that commit lands it is the next gate's tip. A commit of curves measured again comes after the scan and is another commit, so it has no scan kept and the next gate scans. The newest 32 are kept.

A kept scan is used only under the same key (gate.rs `ScanKey`):

- the game's folder and the commit the gate's tree is at;
- each file on disk in the folder, by path and size, since a picture in Git LFS is a pointer file until LFS writes it;
- the gp that scans (its path, size and time);
- the module compared, by the hash of its hook code and kit;
- each ROM the scan compares with, by the hash its package names and the hash of its bytes.

The gate keeps and reads nothing when the folder holds a file its commit doesn't (changed, untracked or ignored, except `target` folders, which the scan skips), or when the package or the ROMs don't read. A kept file that doesn't read or isn't in the kept form is passed over, and the gate scans. To force a scan, remove `scans/` from the gate's home; there is no flag for it, as there is none for the kept score.

### Pictures

An element added to a game's model comes with its picture, read from the player's own ROM when the game plays, like the rest of its art. A kind added with no picture draws nothing of its own, and nobody notices until someone plays that part of the game. So no patch may leave a new kind without one: a patch that adds a kind with none, or takes a kind's picture away, fails at this step (phase `pictures`), before anything is scored. The failure names each kind, says what it lacks and gives the model path to set: `entities.KIND.sprite`, or `entities.KIND.board_sprite` in a game with a `board-sprites` slot.

A kind has a picture when its entity has a `sprite` or a `board_sprite`, or a state of its machine sets one. A kind with no component of an extension (nothing makes it walk, fly or touch) is never asked for one: it carries a hook, a clock or words, and has nothing to show. The model has no field that says a kind is meant to be unseen, so a body in play that should draw nothing (a box that only touches) reads as a kind missing its picture.

So the refusal is never a dead end, `--unseen KIND` (repeated for each) names a kind the patch leaves with no picture on purpose, as `--removes` names a clip taken out: the step doesn't count it, and the gate's lines say "KIND draws nothing on purpose (--unseen)". A name that is no kind without a picture as the patch leaves the model is a line saying so and fails nothing. The flag is the call's: in a batch each patch brings its own, and a try of several patches lets through every kind any of them names. A pass kept for the YES is kept by the flag too, so a dry run with `--unseen` is used only by a landing that gives the same names.

A kind already without a picture on the tip is not asked about again. The step compares the patched model's kinds with no picture with the tip's and refuses only the new ones, so every game is held, whatever its tip has, and a kind let through with `--unseen` changes nothing for later patches. A game the patch adds (no model at the tip) and a tip whose model doesn't read are not held, and a patch that changes no model.toml skips the step (gate.rs `pictures_problem`).

Two known limits. A card with `--unseen` is answered as any other: the runner's own yes doesn't treat the flag as a judgment call. A game patch handed in to the train (`gp loop hand-in`) can't name one, so such a patch goes through a card.

### Tolerated

A clip may score worse on a change only for a stated reason: a known lag, a choice the owner made. The reason lives in the game's folder, in `tolerate.toml`, one table per clip (an ID, or a pattern with `*`):

```toml
[[tolerate]]
clip = "tapper.attract.*"
why = "the board's one-frame sprite lag (issue #42)"
```

A tolerance with no `clip` or no `why` fails the gate. The file is read as the patch leaves it, so a patch that adds a tolerance shows it in its diff, and lands only with the person's yes like any patch. Each regression a tolerance lets pass is a line of the gate's (`tolerated: tapper.attract.001: was 100% ..., tolerated: the board's one-frame sprite lag`) and is in `--json` as `tolerated`, so the card says it.

### Approved looks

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

The gate plays each locked clip again on every change, whatever the patch touches, and fails it (phase `approved`) when a locked frame is further apart from the original on either layer than when approved, or isn't compared any more. Closer passes. No tolerance moves a lock; the owner's yes again (`gp mechanic approve` once more, which replaces the row's lock) does, and the file is read as the patch leaves it, so a patch that edits a lock shows it in its diff. Only the game's own look is locked yet: a theme's look is refused.

A patch of `approved.toml` alone scores nothing, but the looks it adds or changes are played on the tree it lands on, and one that tree already draws further apart fails it (phase `approved`, "a look this patch locks isn't what this tip draws"): it was measured on another build. On 2026-11-23 gp serve's runner locked a Tapper look on a worktree of the tip taken before a landing that moved its clip (games 620441d); its lock landed on top of that landing (e0d6c3b) and every later gate failed on it. The runner's lock now measures again on the new tip, up to three times, when the game changed on the tip while it measured or the gate says so, and otherwise waits and tries again two minutes later.

### Clips go in on their own

`gp model gate GAME --import` takes the clips the mechanic sessions have that the corpus hasn't into the corpus through the gate, and needs no yes from a tool (gp_run): a clip only added changes nothing already held, and the gate fails the import if any clip scores worse. With `--replaces` or `--removes` it changes clips already there and asks, as before. `--session NAME` (repeated) imports only those sessions' clips and `--says LINE` gives the corpus changelog's line, as on `gp corpus import`.

A card's YES to `gp corpus import GAME --write` (a `--replace` or `--remove` asks) runs as `gp model gate GAME --import` with the same clips (`--replaces`, `--removes`), sessions and line: the import is made on the tip in the gate's own tree and lands through the gate. Run as asked, it wrote the person's games checkout (ask 1795591778060-0d6074b2 on 2026-11-25 left 25 Tapper files changed there, outside any gate, and every landing under the game was held behind them). An import asked with `--from` or `--date` fails on its card with why: the gate reads the person's home and dates the changelog today.

While gp serve's runner is on and the loop isn't halted, it does this itself every two minutes for each game with mechanic sessions: a dry `gp corpus import`, and when that would add clips, `gp model gate GAME --import`. So every clip the person records and every clip a worker makes in a session goes into the corpus with no card. A set of clips that failed isn't tried again until the sessions give another. What it did last is in `$GP_HOME/work/loop/kept/GAME.json`, and in the runner's status (`kept`).

### A new game

A patch may add a game that isn't on the tip yet: GAME names its folder (`gp model gate my-game --patch ...` from a checkout of `games`, though the folder isn't there), and the patch creates it, with its package.toml, and changes nothing outside it. The ROM is the one the patch's package.toml names. The tip has no score for the game, so the gate holds the patch to the rest: model check valid, the package scan clean (any needs-rewrite item fails), the hook crate's tests pass, and the corpus scores, every clip making a score, whatever it is. That score is printed as the game's first baseline and kept in the gate's home (`scores/state-<commit>-<run>.json`, and `first_baseline` in `--json`); once it lands, the next gate scores the tip with the game on it and compares as usual. A patch to a game the tip doesn't have that doesn't create its package.toml fails, saying so.

### Batches

Model gates on one home run one at a time, and so do tool gates, but a model gate and a tool gate run at the same time: they land in different repos, and each kind has its own lock and queue ("The locks" below). A gate that waits leaves a ticket in its kind's queue (the home's `queue/` for model gates, `tool/queue/` for tool gates) with a copy of its patch. The gate whose turn comes takes up to seven waiting patches on the same repo, game, branch and run into its batch, in the order they asked: each patch is tried alone on the tip first (it applies; the hook waits for the try's stack, above), then the Markdown-only ones (the free lane: no score reads them, so the hook is their check) are committed, then the rest are gated together on top of them. A batch that fails is split in halves: the first half is settled, then the second on what the first left passing, and a first half that all passed means the failure is in the second, so it isn't tried whole again. A patch that fails on its own (doesn't apply, the hook refuses it alone, an unnamed removed clip) drops out without a split. What passed lands at once, and each waiting gate prints its own patch's outcome, with the batch's lines. A gate with `--dry-run` or `--no-rebase` batches with no other. A gate whose batch-taker dies before it answers gates its patch itself.

Before it takes its batch a gate waits for other gates only while one may still be taking its ticket: until no ticket it could take, nor its own, is newer than 2 s, and at the latest 8 s after its own ticket (`GP_GATE_GATHER_MS` sets that longest wait in ms, and 0 is no wait). The runner starts the gates of the cards approved together in one pass and each takes its ticket as it starts, before it waits for the lock, so 2 s after the newest ticket they are all in the queue. A gate that waited for the lock, or was 2 s on its way to its batch, waits for nothing, and neither does one whose batch is full. Until 2026-12-02 every landing waited 8 s here, and a tool gate that found its lock free waited 3 s more before that, with nothing in the queue and nothing coming (GitHub issue 117).

### Who goes first

The lock itself (a flock) goes to whichever waiting gate the system wakes, so the gates keep their own order: every landing waiting (a ticket, a patch's or a corpus import's) before any dry run, and among each kind the one that came to the lock first. A landing marks its ticket `.waits` while it waits; a dry run leaves an empty file in the queue's `dry/`, named by when it came and its pid, for as long as it waits. A gate that gets the lock while one ahead of it still waits gives it back and waits 2 s (`GP_GATE_YIELD_MS`), so the one blocked on it goes first. A landing that a batch already answered goes at once, since it only reads its outcome. A ticket whose gate isn't waiting (still checking its patch, or never coming to the lock) holds no one back, the files of a process that is gone are cleared, and one still there after 30 turns of a gate is taken for one that waits for nothing (its pid reused), so that gate goes on. The order came from 2026-11-23: two landings waited behind three fresh dry runs of 8 minutes each, and two dry runs that came at 18:20 and 18:27 still waited at 19:14 behind one that came at 18:45. The lock line of the gate's steps file says how it came to hold the lock: `waited_s`, `ahead` (how many were waiting ahead of it when it came) and `yields` (how often it gave the lock back).

A batch commits each patch in the gate's worktree before the package scan and the score, so a FAIL can leave unlanded commits there; nothing lands on the branch unless the whole state passes.

When the branch's tip moves while a gate runs, the gate runs again on the new tip, up to five times in all, merging the patches onto it as above.

Tool gates batch the same way, with each other only (their tickets' run is `tool gate`). The gate holding the lock takes up to seven waiting tool patches on the same repo and branch, after the same wait for a still queue and no other. Each is applied and committed on the tip in turn; one that doesn't apply beside the others, or that the hook refuses, is left out and gates itself after. The rest are built and checked once (`just check` and the tests) and land together, each its own commit, with one publish. A batch that fails gives every other patch back to its own gate and gates this gate's patch alone, so a bad patch costs the others one more run, never their landing.

The loop's runner starts every yes'd `model gate` and `tool gate` card at once (any other yes still runs one at a time), so cards the person said yes to together land in one gate run.

### A dry run's pass, used by the YES

A model gate `--dry-run` that passes keeps its pass in the gate's home, `passed/KEY.json`, with the tip's score and its own beside it. KEY is the BLAKE3 of the patch's bytes, its message and author, its `--removes` and `--replaces`, the game and the branch; the file names the tip, the gp the gate ran (its file, size and time), the game kit's hash and the commit the dry run made on the tip. The gate after the person's YES, when its patch has such a pass on the very same tip with the same gp and kit, and its batch is that patch alone, lands that commit with no scoring again and says so (`dry_run_reused` in its JSON, and a line naming when the dry run passed); the status file is written from the kept scores. Anything else (the tip moved, a new gp published, the kit changed, the commit gone) scores the patch again as before, with a line saying why. A pass is used once, or dropped when it can't be. A working copy with no git of its own is always scored, since its landing writes curves back to the copy.

A second `--dry-run` of a patch that has such a pass, on the same tip (a stacked dry run's base, for one with `--after`) with the same kit, takes that pass as its own verdict and scores nothing: it prints a line naming when the first passed and its commit, then `--dry-run: PASS, nothing lands`, with `dry_run_joined` in its JSON and a `joined` step in the steps file. The pass stays kept for the landing. A dry run that failed keeps nothing, so a second dry run of its patch runs whole. On 2026-11-30 two workers of one row stood in the line for `gate.lock` with the same patch file, and the second scored the same tree again (row dry-runs-dont-wait-behind-the-gate-lock).

### Time in line isn't a worker's

A gate started as a loop step (a worker's gp_run call, with `GP_STEP` set) keeps a record of its wait for its lock ("The locks" below) in `$GP_HOME/work/loop/lock-waits/` (`STEP.PID.FROM_MS.json`, closed with `to_ms` once it holds the lock or gives up; gp_mcp::lock_wait). That time isn't the worker's: the runner's clock for the step (its time limit, docs/loop.md "Its limits") and gp_run's limit for the call (`timeout_s`) leave it out, so a dry run that stands two hours in line neither runs out its worker's hour nor its call's. Two calls of one step waiting at once count once; records two days old are cleared by the next wait. On 2026-11-30 a day's 44 takings of `gate.lock` waited 729 minutes, the longest 119, and three rows' workers ran out their hour standing in that line and were started again from nothing. Dry runs still hold `gate.lock` against a landing while they run: a dry run in a scratch tree of its own, off the lock, is still to come.

### The tip's score, kept

A clip's own score is cached by the model's whole text, and a patch's score keeps the earlier rows of the clips its change can't move, so a commit that just landed had none of its clips cached: the first model gate after a landing scored every clip of the new tip again (86 tapper clips in 514.7 s on 2026-11-23), though its landing had just scored that tree. So the model gate keeps the score of each commit it lands, scores as the tip, or makes as a dry run's pass, in its home's `tips/KEY.json`, KEY the BLAKE3 of the game, the commit and the game kit's hash: the score a batch ended on, the score a YES's kept pass was made with, or, when only patches no score reads landed (a scoreboard line), the tip's own kept score. A gate that finds its tip kept reads it: its `score tip` step says `"kept": true` and scores nothing, and a line says `tip COMMIT: N clips, the score an earlier gate kept for this commit, read with no scoring`. A score with a clip that couldn't be made or scored isn't kept, nor one of curves measured again; a new kit is another key, so it scores again. The newest 32 are kept. `gp model gate --score-only` keeps the tip it scores too.

### The locks

A home has two locks. `gate.lock` is the model gate's (it works in the home's `tree/`, `kit/`, `modules/`, `scores/` and `tips/` and lands in the games checkout), and `tool.lock` is the tool gate's (it works in `tool/` and lands in gameprinter). A tool gate's publish moves `$GP_HOME/bin/gp` while a model gate may be running; the model gate finds the file of the gp it started on once, its links followed, and starts every gp of its run from that file, so it finishes on the gp it started on. A tool gate of a gp from before the two locks held `gate.lock` and worked in `tool/tree`: a tool gate that finds such a gate holding `gate.lock` (its holder file says `tool gate`) waits for it, and `gp loop clean --gate` leaves the tool gate's build folders while either runs. The build folder inside the older gp's tree, `tool/tree/target` (its scripts' page and wasm builds, 7.1 GB on 2026-11-25), no gate of this gp builds in, so `gp loop clean --gate` clears it whenever no older gp's tool gate runs, a tool gate of this gp running or not. Since the tool gate runs most of the day, it prunes those folders' cargo incremental caches itself at its start, under `tool.lock`, and those of the build folder in its own tree (`tool/tree-tool-lock/target`): each crate keeps only its newest finished session, and a crate folder no build has touched in a week goes (they had reached 45 GB, 38 GB of it incremental). So does a crate folder whose newest session is three hours older than another folder of the same crate name (a gate run builds a crate's lib, bin and tests minutes apart; the margin was a day until 2026-11-27, which kept every version gp released that day): each release stamps a new version into gp-cli's Cargo.toml, which gives gp and its test binaries new hashes, and the old versions' builds (seven of gp, 9 GB, on 2026-11-24) are never built again. Build scripts all share the name `build_script_build` and are left to the week rule. The same rule prunes each profile's `deps`, which cargo never empties: for each crate `incremental` names (the workspace's own; a crates.io dependency has none there), the files of one hash (`libgp_cli-HASH.rlib`, `gp-HASH`, a test binary) three hours older than the newest of that name go, so the old versions' gp and test binaries stop piling up (the two build folders held 15.4 GB with 17.9 GB free on 2026-11-27). Such a gate can also start after this one took `tool.lock`, since `gate.lock` is free then, so the tool gate's tree is one per lock: a gate under `tool.lock` works in `tool/tree-tool-lock` and reads a batch's patches to `tool/batch-tool-lock`, and never shares a tree with an older gp's (issue 45: an older gp's dry run held `gate.lock` and ran in `tool/tree` beside the server's landing, which failed in 0.1 s on git's `index.lock`).

The gate holding a lock writes its holder file beside it (`gate.holder.json`, `tool.holder.json`): its pid, its parent's pid, when it took the lock, what it is (`tool gate`, `tool gate dry run`, `model gate`, `model gate dry run`) and the steps file it logs to (the tool gate's `tool/steps.jsonl`; the model gate has none). While it holds the lock it watches itself. A dry run whose parent pid changed (the worker or MCP server that started it ended) stops, since no one reads its verdict; a landing run doesn't, because the runner starts landings to outlive gp serve. A gate that has logged no step for 15 minutes stops (`GP_GATE_IDLE_S` sets the limit in seconds; a normal run's longest gap is a cold build, under 10). The model gate logs its steps too, in `steps.jsonl` in the gate's home, and writes a beat as each clip is scored, so a long scoring pass keeps its lock and a hung one gives it up. Stopping ends the process groups of the lanes, of the hook and of each `git commit` (the tool gate's run the hook inside them), so the gate ends with a FAIL that says why and leaves nothing running in its tree; a patch whose hook was stopped is not counted as refused by it. A gate that hasn't ended 30 s later exits, which frees the lock. The holder file also keeps the gate's command line, and the FAIL names the holder: `model gate dry run PID gives up gate.lock: it logged no step for 15 min (pid PID, gp model gate ..., holding since TIME, its last step STEP at TIME)`, so the step it went quiet after is in the error (on 2026-11-29 four dry runs in a row gave up with no more than the pid). A gate waiting for a lock watches its holder every 30 s: a holder file whose process is gone is cleared, and a holder still running that logged no step for the idle limit, the 30 s and two minutes more (its own watch should have ended it) is killed, with a note in its steps file, so the lock is free for the waiting gate; either says on stderr which holder it was, in the same words. `gp loop health` prints who holds each lock, and says PROBLEM naming the pid when the holder logged no step for 15 minutes (a gate with no steps file, from an older gp: held over 30 minutes), or when the lock is held by a gate of an older gp that wrote no holder file.

A dry run's caller can go while the dry run still waits for the lock: gp mcp starts each command in a process group of its own, so when a worker's 60 minutes run out or the runner stops it, its dry run lived on with parent pid 1, kept its place in the line and later took the lock for a run no one read (on 2026-11-30, seven such orphans 73 to 140 minutes old stood ahead of two landings the person had said yes to). So a gate knows its caller: its parent pid and, for a loop worker's call (`GP_WORKER` `loop-ID`), the runner's record of that worker (`work/loop/workers/ID.json` in `GP_HOME`) and the worker's pid in it when the gate started. The caller is gone when the parent pid changed, when the record's state is no longer a live one (the runner ended or failed the worker, or the person stopped it), or when the record names another pid or that pid is gone (a new try of the step). A dry run waiting for its lock looks every 5 s and, once its caller is gone, leaves the line (its place in `queue/dry/` goes) and exits, saying `gate: dry run PID leaves the line for gate.lock: WHY`; a dry run holding the lock is stopped by its watch for the same reasons, its lanes and hooks ended first. A landing is never dropped this way: the runner's landings of cards outlive the server and its workers on purpose. A dry run's place in the line names its caller, since when it waits and its command, and `gp loop health` says PROBLEM for a dry run in the line whose caller is gone (its parent pid 1, for a place an older gp left empty), naming its pid.

### A yes kept

The person's yes to a gate card is used only by the patch's own failure: a check that failed, or a patch that doesn't apply. A gate that couldn't land for a cause outside the patch says so: its FAIL has `"not_the_patch": true` in `--json`, with the phase:

| Phase | What stopped it |
|---|---|
| `ready` | Before the tree is touched: git's `index.lock` is in the gate's tree (another git, or a gate of another gp, works there), or, for a run that lands, the checkout where the branch is checked out has uncommitted changes to a file the patch changes, which `git merge --ff-only` would refuse (issue 45). The model gate checks this before it lands a kept dry run's pass, so the pass is kept too and the run after the checkout is clean lands it with no scoring again. A dry run of either gate isn't stopped by that checkout, but it says so in a `note:` line naming the files, printed to stderr before any scoring and kept in its lines |
| `checkout` | The gate's tree couldn't be reset and checked out at the tip |
| `land` | The checks passed and git refused the landing |
| `tip` | The tip moved on every try |

gp serve's runner reads that and puts the yes back: the card is a yes again, with `kept` (how many times), `kept_why` and `kept_until_ms`, and the runner runs it again a minute later, up to 3 times. A fourth such failure uses the yes like any other, its last line saying it couldn't land 4 times, and the card's row goes back to next with why in its note. Both gates do this; in a batch of model gates, each patch's gate is told.

### The tool cards the person answers

While the runner lands tool cards (`land_tools`), a tool gate card's YES is the gate's own: its landing run checks the patch and lands nothing that fails. Two kinds of patch are held for the person instead, their card left open with why on it (`waits_for_person`), and the gate's dry run says so in a line, `its card waits for the person's yes, the gate does not answer it: ...` (crates/gp-cli/src/tool_guard.rs, `needs_person`):

| Held | Why |
|---|---|
| It names a test it takes out of the checks (`--removes-test`) | A test removed is named and carded, as a clip removed from a corpus is (issue 51) |
| It changes a file that steers later workers: `.claude/`, `AGENTS.md`, `CLAUDE.md`, the runner (`crates/gp-cli/src/serve/runner.rs`), the permission table (`crates/gp-mcp/src/policy.rs`), the tool gate or its guard (`tool_gate.rs`, `tool_guard.rs`) | What tells a worker what it may do, or what judges its patches, is the person's to change |

The guard holds only what loosens (issue 58, the owner's decision of 2026-11-27). A patch whose only change to a steering file is new rows of the permission table, each for a command the table doesn't have yet, is the gate's to answer: a new command's row loosens no rule that was there. The guard reads the patch's hunks of `policy.rs`: every line it changes there must be an added one, the added lines (comments aside) must be whole rows, `r("PATH", ...),` or `laya("PATH", ...),`, and no PATH may be a command the table of the gp running the guard has (main's, as it was built), nor added twice. Anything else in the table is held, with the first line or command that isn't a new row in the card's why: a row changed or removed (its rule loosened, or tightened), a second row for a command the table has, an argument added into an existing row, a new constant, or a change to `LONG` or `SELF_GUARDED`. A patch that adds new rows and also changes the runner, the gate, the guard or another steering file is held too. The rest of the patch (new code for the command, its docs, CLI.md) doesn't steer workers and doesn't hold it.

### Guards the old gate had that the game gate doesn't

The old `scripts/check/guard.py` ran these on the old one-repo gate. Each is accounted for:

| Guard | Here |
|---|---|
| fmt, clippy | The tool gate's `just check`; a game patch changes no Rust in gameprinter, and its hook crate is built and tested by the steps above |
| models | The game gate's Model step |
| pictures | The game gate's picture rule |
| loads | The game gate's Loads step |
| data | The tool gate runs every test; for a game, its hook crate's tests (Hook tests) |
| prose | The tool gate's `just check` (`just site-prose`, the site's prose lint `site/scripts/lint-prose.mjs`) |
| fonts | Not in a gate: `gp template font` is here, but no gate runs it |
| originals | The tool gate's `just check` (`just originals`: Badge In, Signal Failure, Swing State) |
| budgets | Not in a gate: gp-metrics and `gp metrics check` are here, but no gate runs them |

The check levels (`just check-change`, `just check-batch`, scripts/check/level.py) and the flaky quarantine (flaky.txt, nightly.txt) are not brought back: they chose which tests a gate try ran to save time in the old gate's batches of tool patches. The tool gate runs all of `just check` and the whole test suite for every patch it lands (alone or in its batch), and a quarantine list would let a patch skip tests, which the tool gate exists to stop.

Run it from a checkout of `games` (your worktree is fine). A patch may change only that game's folder.

### A working copy with no git

A person's own folder (from `gp game fetch`) has no git. The gate keeps a private git of it in the gate's home, with no remote and the ROM-blocking hook installed, one per folder:

```text
gp model gate path/to/my-game -m "Faster walk"
```

The first run takes the folder as it stands as the baseline commit, after the hook. Each later run gates your edits since the last landed commit and, if they pass, commits them in the private git; publishing is a separate step. Leave `--patch` out. Lifted files (`lifted/`) and `target/` aren't tracked.

## The tool gate: a patch to gameprinter

```text
cd your-gameprinter-worktree
$GP_HOME/bin/gp tool gate --patch "$GP_WORKER_OUT/fix.patch" --onto main -m "gp-nes: ..."
```

A worker started with `--rust` has its own build on `PATH` in place of the published gp, so this names the published one. `gp tool gate` puts a worktree at the branch tip, applies the patch, and in order:

0. before the tip is touched, looks for the programs `just check` runs (just, node, npm, npx, python3, git, ca65, ld65) on PATH, and after the patch is applied runs the name check first (`scripts/check/no-game-names.sh`: the tools, the justfile and `.github/workflows/` among them, name no ported game, and cite a quest-log row by its name alone), then `cargo fmt --all --check`, so a missing tool, a game's name or an unformatted patch fails in seconds (`just check` runs both again);
1. builds gp in the optimized `fastdev` profile, in the gate's own target folder, incrementally: the profile says `incremental = true`, and the gate removes a caller's `CARGO_INCREMENTAL` (and `CARGO_PROFILE_FASTDEV_INCREMENTAL`) from what it starts, so a small patch rebuilds in seconds (`GP_GATE_NO_INCREMENTAL=1` keeps the caller's setting, for a gate that hits a broken incremental cache);
2. runs two lanes at once, each in a process group of its own:
   - `just check` from the patched tree, with the gate's target folder and profile, so every step runs the patched gp. `GP_GATE_RUNS_TESTS=1` makes it leave its test run to the tests lane instead of running every test twice, and `GP_GATE_RUN` is set to the gate's process id, so that a `just check` honours `GP_GATE_RUNS_TESTS` only while the gate that set it runs;
   - the workspace's tests, run by the gate itself so a patch can't drop tests by changing the justfile: built once (`cargo test --workspace --no-run`), then each test binary cargo built run as a process of its own, several at once, with the doctests as one more run beside them ("The tests lane" below). They are built in a target folder of its own (`<gate home>/tool/target-tests`: a `--workspace` build resolves syn and a few other shared dependencies with more features than `-p gp-cli`, which in one folder made each rebuild tetanes-core, gp-nes and gp-cli for the other), with the slow tests off (`GP_SLOW_TESTS` unset), so a change lands in minutes: the lane's line says how many it leaves out (`cargo test: the N slow tests are left to gp tool preflight ...`). The slow tests (the ones that start with `skip_slow_test()`, [docs/workers.md](workers.md)) run before a push or a release, in `gp tool preflight` ([docs/release.md](release.md), "The preflight"), and on GitHub after the push, where `check.yml` sets `GP_SLOW_TESTS=1`; the owner decided on 2026-12-01 that the gate stays without them (GitHub issue 85: this paragraph said the gate ran them, and they first failed after the push). Like `just test`, the lane runs its tests with no ROM and no games checkout: `GP_GAMES_DIR` unset and `GP_ROM_DIR` an empty folder (`<gate home>/tool/no-roms`; the lane fails if something is in it), so a caller's ROMs and games never reach a test. The gp-cli tests that run gp run the one cargo builds there for them, from the same sources as the published build but with the workspace's features, not the published bytes.

   The first lane to fail stops the other (its process group gets TERM, then KILL after 3 s) and its failure is the gate's. A patch passes only when both pass, as when they ran one after the other; when two things are wrong, the FAIL names whichever failed first. Each lane's output is kept in `<gate home>/tool/logs/`, and a command of a lane that fails ends its words with a line naming its two files there ("its whole output is kept in FILE.out and FILE.err"). The tests run with `cargo test -q`, which words a failed test `PATH --- FAILED`; the FAIL line names each such test in brackets (it named none until GitHub issue 93, as the gate read only `test PATH ... FAILED`), and the train puts the names and the files in the note of a row it sends back ([docs/loop.md](loop.md));
3. commits, moves the branch and publishes the build.

The game check is Moss Hop's, inside `just check`: Moss Hop's ROM built from its source (`just mosshop`, with ca65 and ld65; its level from the authored `templates/mosshop/level-data/level.toml`, which `gp level` reads with no build, docs/level-kit.md), its assets lifted and packed, `gp baseline check` on baselines/mosshop, the model checked and in canonical form, `_interp-mosshop` (each baseline replayed in the interpreter, `gp interp compare`) and `gp template check`. All of it runs through the patched gp and needs no ROM and no games checkout. `just check` reads no ROM and no games checkout, so the gate tests the tool and never a ported game; games are tested by their own `gp model gate`. The browser checks (the editor, web parity, play-web, the mechanic page, and the deploy and vendor script tests) are `just check-web`, which the tool gate never runs. It runs in three places: on GitHub, in the check-web workflow, for a push that touches one of that workflow's paths; in the train, on a stack with a patch that changes one of the page's own files, a narrower list ([docs/loop.md](loop.md)); and in `gp tool preflight` before every release and, with `--before-push`, before a push ([docs/release.md](release.md)). Run it by hand when you change the page, the editor or the play and web crates.

The patch is applied, or merged three ways onto a newer tip, by the game gate's rules ("Patch" above). When the merge took the tip's CLI.md, the merged build writes it again before `just check`. A failing test step names the tests cargo says failed. A failed step ends the gate with its last lines and nothing landed. A fmt failure's first line names every file rustfmt would change. `--dry-run` runs the whole gate and lands and publishes nothing.

A dry run that passes keeps its pass in `<gate home>/tool/passed/TREE`, TREE the git tree of the tip with the patch applied. A gate that lands and makes that same tree within a day (the same patch on a tip that hasn't moved) builds it for publishing and lands it without running fmt, `just check` and the tests again, and says so in its lines. A tip that moved, or a batch of several patches, makes another tree, which is checked. A loop worker on a tools row builds once, runs only the tests it added or changed, and leaves the suite, `just check` and clippy to the dry run.

### Timings

Each step of a tool gate run prints `tool gate: step NAME: S s` and adds a line to `<gate home>/tool/steps.jsonl`: `{"at", "run" (the patch's hash), "step", "secs", "ok", "since_start"}`. The steps are checkout, apply, hook, fmt, build, test compile, test plan (cargo asked what it would run), one `tests/NAME` a test binary and `tests/doctests` ("The tests lane" below), `lane check` and `lane tests` (each lane's end, in seconds from the lanes' start), lanes (both), editor (the editor built for publishing, "Published builds"), commit, try, land, publish and gate (the whole run). Inside `just check`, `scripts/check/step.sh` prints `check-step: NAME S s` for each step, and the gate keeps those as `check/NAME`. GitHub runs the two lanes as two jobs, `just check-rust` and `just check-tests` ([docs/release.md](release.md)). `just check` runs fmt and Moss Hop's asset lift first, copies gp to `target/check-bin/gp` (the lanes run that copy, `GP_CHECK_BIN`, since the tests' cargo builds write another gp, its features unified otherwise, to `target/` while the other lanes run), then its steps as two lanes at once through `scripts/check/parallel.sh` (rust: the name check, clippy, the generated files, Moss Hop, the originals and the script checks; tests: `just test`, the slow tests included, unless the gate runs the tests itself; `just test` prints a `check-step: tests/NAME S s` line for each test binary as it ends, on GitHub too). The browser steps (editor, web-parity, play-web, mechanic-page, which builds its players into its own `target/play-web-mech`) are `just check-web`'s, run one after the other. Each lane's steps run in order and stop at the first failure, each lane's output is printed whole when it ends with a `check-step: lane-NAME S s` line (its log is also in `target/check-lanes/`), and the first lane to fail stops the others and is printed last. The mechanic page check's waits for a build (two minutes or more: the players, the preview, a game's module) are a Mac's; `GP_CHECK_BUILD_WAIT=N` lets them take N times as long on a slower machine, and the check workflow on GitHub sets 3 for its four-core runner. It changes how long the check waits, not what it checks. After `just check` and after the tests the gate adds a `note` line naming the files of the tree they changed (against the index, and under crates/, third_party/, .cargo/ and the Cargo files by time), since such a file makes cargo build gp again; the note refuses nothing.

### The tests lane

`cargo test --workspace` runs its test binaries one after another, so it takes their sum: 277 to 294 s on the owner's Mac on 2026-12-02 for 86 binaries and the doctests, four of the binaries most of it. The lane now takes about as long as its longest binary (GitHub issue 117). `scripts/check/test-binaries.py` does it, for `just test` and for the gate, which runs the copy built into its gp (`tool_gate.rs`, `TEST_BINARIES`) and never the tree's:

1. `cargo test --workspace --no-run` builds the tests once (the step `test compile`), and its JSON names each test binary.
2. Cargo is asked what it would run (the step `test plan`): `cargo test --workspace --tests` with the script itself as the runner of every target, which runs no test and writes down each binary with the folder and the whole environment cargo started it with. A test then runs exactly as under `cargo test`: in its package's folder, with cargo's and the toolchain's variables. One test that makes a fresh home and runs cargo inside it failed without them.
3. Each binary runs as a process of its own with `--quiet`, several at once, and `cargo test --workspace --doc` as one more run, `tests/doctests`. How many at once: `$GP_TEST_JOBS`, else the machine's cores less a quarter and never under 2 (14 on 18 cores, 3 on GitHub's 4). The binaries that took longest in the last run start first.
4. Each binary's line is printed as it ends (`check-step: tests/NAME S s`, with ` (failed)` and its whole output before it when it failed), and the gate keeps each as the step `tests/NAME`, also when the lane failed or was stopped. NAME is PACKAGE for a library's unit tests and PACKAGE.TARGET otherwise (`gp-cli.gp` is gp's unit tests, `gp-cli.level_data` is `crates/gp-cli/tests/level_data.rs`). Each binary's output is kept in `<gate home>/tool/logs/test-binaries/NAME.log` (`target/test-runs/` for `just test`), with the last run's times in `times.tsv` beside them.
5. Every binary runs to its end whatever fails, and the lane's failure names every failed binary and the end of each one's output.

Every test runs exactly once, or the lane fails: the binaries cargo's build names as tests and the binaries cargo would run must be the same files; each is started once and must end; and each must run as many tests as its `--list` gives, with none filtered out. The doctests are checked by their run's exit alone.

`just test` runs `cargo fetch --locked` before the script, so every crate the lock names, for any platform, is in cargo's cache: the tests of `gp-kit`'s make and of the model gate run `cargo metadata` and `cargo vendor` with `--offline`, which read them all, and a build downloads only the crates it compiles. GitHub's tests job, with a dependency cache of its own, had no `fiat-crypto` (a crate of another platform's backend) and those two tests failed on 2026-12-03. With every crate there the fetch reads no network. The gate's own run fetches nothing: it runs on the owner's machine, whose cache has them.

Binaries whose tests share something a test can't have twice (a fixed port, a fixed path, the home) are named in `scripts/check/serial-tests.txt`, one a line with why, and never run beside each other; the others still run beside them. The list is read from the tree, since it changes only what runs at once. A name there that is no test binary fails the lane. It is empty today: the tests already ran at once inside a binary, each in a folder of its own, and twelve whole runs of the lane side by side on 2026-12-02 (eight in the gate's profile, four in dev with the slow tests on) found no two binaries that share a port, a path or the home. Two tests did fail beside other binaries, and each was fixed where it was. One runs cargo from a fresh home and needs the toolchain's variables cargo gives a test, which is why the lane asks cargo for each binary's environment (2 above). The other, in `tests/mcp.rs`, published two copies of the dev gp, and macOS checks a new file whole the first time it runs: 8 to 11 s for a copy of the 412 MB dev gp, past the ten seconds `gp mcp` gives a new build to answer `--version` once other binaries start beside it. It now publishes hard links to the gp cargo built (under 2 s), with a copy where the folder allows no link.

## Published builds

The tool gate publishes each landing's gp at `$GP_HOME/bin/gp-<commit>` and points the link `$GP_HOME/bin/gp` at it. The link only moves forward: a build of an older commit is published but not linked. A linked commit that the branch being landed onto doesn't hold (a history rebased under the link) doesn't count as newer, so the landing takes the link and says so. `gp loop health` says where the published gp stands against main's tip. A published commit main doesn't hold is a PROBLEM, unless main holds a commit with the same files (a squash of it) or another local branch holds it: a gp published with `just publish` from a checkout on a branch not landed yet is said to be that branch's, how far past main's fork and how far main has gone since, and that the tool gate's next landing on main moves the link off it. The eight newest builds are kept. Published builds are `fastdev`: a debug gp takes the game gate about 10 minutes cold where `fastdev` takes 3.5.

Once the patch is on the branch the gate's answer is PASS, whatever the steps after it do: a failure publishing the built gp or building the page's players is a line on the PASS that names the step, the error and `just publish` to publish the build by hand (`tool_gate::after_landing`). Before, such a failure was the gate's FAIL after the landing: a train tried the landed stack again, found it empty, and held rows whose work was on main (GitHub issue 85). Publishing keeps the newest 8 builds, the linked one, the ones a game's port run is on, and any build a process on this machine is running now (`ps -axo command=`, a command line that begins with the build's path): a train keeps the gp it started on for every gate of its run, and a ninth publish during one train removed that file from under it.

Beside each build the gate copies the page's own files from the tree it built in: `$GP_HOME/bin/gp-<commit>.pages/` holds `mechanic/` (the game's page, the loop page, the journeys) and `editor/dist/` (the editor). A published gp serves those, and falls back to the checkout's files only when its build has none. The gate's tree holds each patch it tries, dry runs included, so serving from it would show the person a page that hasn't landed; with the copy, their page changes only when a landing publishes and gp serve moves onto the new build. A build's page files are pruned with it.

`just check` doesn't build the editor, so the tool gate builds it in its own tree after the checks pass (the step `editor`: `npm ci` and `npm run build` in `editor/`, as `just editor` without its tests). It keeps the build in `editor/dist`, which git ignores, with `editor/dist/.built-from` naming git's hash of `editor/` (its sources and its lock) it was built from, and builds again only when that hash changes; a tree new to the gate, such as `tool/tree-tool-lock`, builds it on its first try. A build that fails is a FAIL of phase editor. Publishing is all or nothing: a tree with `mechanic/` and the editor's sources whose `editor/dist/index.html` is missing publishes no build, no page and no link, and says which is missing. `gp self publish` (and so `just publish`, which runs `just editor` first) refuses such a tree the same way. `gp loop health` says PROBLEM when the published gp has no `mechanic/` or `editor/dist` in its `.pages` folder, or when a running gp serve found no editor to serve (its start line said the editor isn't built).

```text
gp=$($GP_HOME/bin/gp self path) && "$gp" corpus score ...
```

The published gp is the gate's own build, not a second one: the step `build` runs `cargo build --profile fastdev -p gp-cli` with no features in `<gate home>/tool/target`, `just check` runs with that target folder and `GP_PROFILE=fastdev` so its `just build` finds it fresh and its lanes run a copy of it, and publishing copies that `target/fastdev/gp`. `just publish` builds it the same way (fastdev, no features). Two builds differ from it, on purpose: the tests lane's gp in `<gate home>/tool/target-tests`, built by `cargo test --workspace`, whose dev-dependencies give syn and a few others more features, so it shares no compiled crate with the published build above them (the step `test compile` is what that costs; sharing one folder made each rebuild the other's, "The tool gate" above); and a release (`just release-build`), built in the `release` profile with the `bundle` feature, which carries the page's files in the binary. No gate step builds gp a third time, so there is no build to share between the published and the gate's gp.

`gp self path` prints the file behind the link, to hold one build through a long job, and exits 1 when none is published. `just publish` publishes the build of the commit checked out here, for a first setup.

## Append-only files

Some files every lane appends to. Two patches made on one tip each add rows at the end, so the second's three-way merge conflicts there. A conflict in an append-only file is resolved by its rows (`crates/gp-cli/src/gate_append.rs`): every line the base has stays as it is, and at each place both sides added lines, both sides' lines are kept, in date order by the first cell (`| YYYY-MM-DD |`), each side's own order kept and the tip's first on a tie; a line both added is kept once. A side that changed or dropped a line the base has is still a conflict, and the patch fails naming the file. The rest of the file merges as git merges it.

| File | What appends to it |
|---|---|
| `docs/research/deterministic-inference.md` | The notes log: a dated row from each lane that finds a rule by a signal a tool could read |

A file joins the list by a row here and in `APPEND_ONLY` in gate_append.rs; a test holds the two lists together.

## Affected clips

Brought from game-printer's docs/gate.md, edited to gameprinter's layout. A score costs what a patch can move. Each clip's run records what it read (`gp_sim::reads`): the spec's kinds, levels, machines, counters and cameras note each element a clip touches (anything that sees a whole list notes all of it), and the hooks note each call by the hook's name. `gp corpus score` keeps them in the score's JSON (`reads`, by clip), next to a fingerprint of everything else the score read (`fingerprint`, crates/gp-cli/src/affected.rs):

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

## What a run scores, counted

Each model gate run says how many scoring passes it made: `counts.scores` in its JSON, and `scores` on its `gate` line in `steps.jsonl`. These are the rules, and `crates/gp-cli/tests/gate_mosshop.rs` holds them on Moss Hop:

| The patch | Scoring passes |
|---|---|
| Changes only Markdown, the game's `approved.toml` or its `scoreboard.toml` | 0 (the looks it locks are played, not scored) |
| Lands after its own dry run passed on the same tip with the same kit | 0 |
| Was made on cards not landed (`--after`), and those cards have landed since | 0 |
| Anything else | the tip's and the patch's |

A pass is kept by the kit's hash, not by the gp that ran it, so a tool landing doesn't void the passes waiting for a YES. Scoring takes half the machine's cores. A gate holding the lock waits for a still queue before it takes its batch, 8 seconds at most (`GP_GATE_GATHER_MS`, "Batches" above), so cards approved together land in one run.

## Before the lock

`gp tool gate` checks two things before it waits for its lock: that the patch applies to the branch's tip, and, when the caller's tree has changes and holds the patch (it applies there in reverse, so it was cut from that tree), that `cargo fmt --all --check` there would change none of the files the patch changes. Other files the caller's checkout has changed aren't the patch's and don't fail it, so a worker's patch run from the person's checkout isn't failed on their uncommitted edits. Either failing is a FAIL at once, with `before_the_lock` in its JSON. A detached checkout lands on `main` when no `--onto` is given.
