# The gates

A change lands on `main` in `gameprinter` or `games` as a commit and a push. The game gate below is a tool someone may run to test a game's patch first; nothing requires it. gameprinter has no gate: the tool gate and the train were deleted on 2026-12-17 (GitHub issue 202). A gate takes a patch, tests it in a worktree in the gate's own home (`$GP_GATE_HOME`, default `~/.gameprinter/gate`), and moves the branch only when it passes.

Every commit a gate lands passed the ROM-blocking hook. A patch with a ROM's bytes, a game image, or anything else the hook refuses stops the gate with nothing landed. Only the person edits the hook (`.githooks/`, `scripts/romguard/`).

One exception: `site/` in `games`, the list of games, holds no game code, and the game gate only takes a game's folder. It lands directly, through the ROM-blocking hook.

## A commit lands it

A change to gameprinter or to a game reaches the person and `main` this way (a game's change needs no build or publish):

1. Commit it, on `main` or on a branch that is pushed to `main` when it is ready.
2. Run the tests of the code it touches, and for a page script `node --test mechanic/*.test.mjs`.
3. Publish the build: `cargo build --profile fastdev -p gp-cli`, then `gp self publish` from that build. The running `gp serve` moves to the new build by itself once no request is running.
4. Open the page and use the change before saying it is there.
5. Push. GitHub runs the full checks on the push and says green or red.

A red check is fixed by the next commit, or the commit is reverted. Git keeps every version, so a bad change costs a revert and no more.

A loop worker on a tools row commits on its own branch (`loop/STEP`) and never on `main` or a push: the commit on its branch is the landing, and the person's session merges it into `main`, publishes and pushes. The runner keeps a tools worker's tree and branch while the branch holds a commit `main` doesn't (crates/gp-cli/src/builds.rs, `unmerged_commits`). Run `just check` before a push to hold the whole check on this machine.

Until 2026-12-03 every change waited about twenty minutes on the tool gate before reaching `main`, and the owner waited with it; the owner had not asked for that. The tool gate stayed as an option until 2026-12-17, and the train, which stacked the loop's handed-in patches and gated them together, went with it: together they caused failures on main, and the gate's landings on `~/.gameprinter/work/release-main` made that checkout drift.

## The game gate: a patch to a game

Optional: a game's change is a commit pushed to `main`, by hand or through gp, and `gp loop health` names uncommitted changes in the games checkout on an OK line, never as a problem.

```text
gp model gate GAME --patch "$GP_WORKER_OUT/fix.patch" --onto main -m "GAME: ..."
```

`gp model gate` scores the game's corpus on the tip of `games`, applies the patch, builds the game's module if its hooks changed, scans the package for ROM data, checks the model, and scores the corpus again. If no clip got worse, the commit lands on the branch. A patch that removes a clip from the corpus has to name it with `--removes`, and one that changes a clip's recipe with `--replaces`, or the gate refuses it. `--dry-run` says PASS or FAIL and lands nothing. A patch made on top of cards not landed yet names them with `--after ASK` (repeated): the gate refuses it while one of them waits, holds a yes or runs, and once one was refused or failed, and gp serve's runner runs a YES to it only after they land (docs/loop.md, "A game row's worker starts from the pending patches"). A dry run with `--after` says which haven't landed and goes on, on the tip without them.

A gate run through gp_run without `--dry-run` puts a card on the person's page, and the card asks what `--see SENTENCE` says: what the person will see change in the game, in one plain sentence for someone who hasn't read the code. The card asks "Land in GAME: SENTENCE?" and says under it "YES, LAND IT puts this change in GAME once it passes the game's checks." and the files it changes (the ask's `says` is "What you will see: SENTENCE. YES, LAND IT puts ..."); the commit's message is under the card's MORE, and it is never the question. gp_run refuses a card with no `--see`, or with code in it (a clip's id, an address, a name with `_` or `::`, a file). On 2026-11-25 a card asked "Land in tapper: a clip that starts while the bartender pours puts the beer in the mug at the tap at its start?", its commit's subject, and the owner: "no fucking idea what it wants". `--clips-only` says the change shows only inside clips and a game played from power-on is as before (a clip that starts in the middle of play is set up right, say). gp serve's runner says yes to a worker's clips-only card itself, with no question to the person, once a dry run of the same patch passed with no regression let pass (its pass kept by the patch's bytes); the card shows "Not asked:" and why, and the gate that lands it checks it as any other (the owner's standing rule of 2026-11-22; serve/runner.rs `clips_only_yes`). It says yes the same way to a worker's fix card its dry run measured closer: the pass kept by the patch's bytes has the tip's score and the patch's beside it, and the patch scored at least one clip closer to the original (it scores now and couldn't before, more frames together over as many frames, or a longer stretch together), none worse or further, and held every look the owner approved, which a pass always does (gate.rs `passed_closer`). A judgment call still asks the person: a card whose `--look` is a theme's pictures, one with `--removes` or `--replaces`, and one whose dry run scored nothing closer (row runner-yes-when-closer; serve/runner.rs `closer_yes`). The gate itself reads neither.

In order, a try of a patch (or of a batch's patches, below) on the tip:

| Step | What |
|---|---|
| Patch | Applied as it is (`git apply --index`). A patch made on an older tip that no longer applies is merged onto the tip three ways (`git apply --3way`) and the merge is gated; a merge that conflicts is a FAIL naming the files. Three kinds of file have a rule for a conflict: CLI.md, which gp writes of itself, takes the tip's side and the tool gate writes it again with the merged build; an append-only file ("Append-only files" below) keeps both sides' added rows; a game's model.toml or fidelity.toml is merged through its canonical text (`gp model fmt`'s), so a patch made on a hand-laid layout lands as the facts it changes. Any other file in conflict takes the tip's side when the tip holds the patch's change to it already, every line the patch adds (as often as the patch has it) and none it takes out: the same change landed there another way, laid out otherwise, and the rest of the patch comes in. In a theme's made-from.txt a `placed NAME with FIGURE...` line counts there by its name alone: the figures a copy is held to are the fit's to write again, so a card whose fit moved those lines or changed their figures still lands when the tip has its pose lines with its own `placed` lines (row trouble-card-failed-in-the-last-hour-fail-patch-b33db4). `--no-rebase` turns the merge off: the patch must apply as it is. A patch may change only the game's folder. A picture kept in Git LFS comes as its pointer, and its picture must be in the repo's LFS store, or the patch is refused before it is applied ("A patch with pictures" below) |
| Hook | The try's patches are committed in the gate's tree with the hook skipped, then the ROM-blocking hook runs once over all of them: HEAD at the try's base and the last patch's tree staged, so it sees every patch's change (a `stack hook` step in the steps file). Only when it refuses, or when two of the patches change the same file (the later one's bytes would hide the earlier's), each patch goes through it alone, its parent as HEAD (a `patch hook` step each), and the first it refuses fails on its own and names itself; nothing is built or scored before the hook passes. Each run is a package scan of each package folder the patches change, 20 s to three minutes until 2026-12-03 and a few seconds since ([package-scan.md](package-scan.md), "Where a scan's seconds go"), and the gate ran it three times a patch (before scoring, before each commit, and inside git commit) until 2026-11-30 (row gate-runs-the-commit-hook-once-a-stack). A refused patch's commit stays in the gate's tree and never lands |
| Removed clips | A clip the patch removes from corpus.toml fails unless `--removes` names it |
| Changed clips | A clip already in corpus.toml whose recipe the patch changes (its fields but `name` and `why`, or the contents of the presses files it reads) fails unless `--replaces` names it: a clip made shorter or played another way can still score 100% while it holds less |
| Module | The game's module built for its hook code, once per hook code and kit: a patch that changes no hook file (a theme's pictures, model.toml, a clip) builds nothing, and the gate's lines say `module for hook code HASH reused`. The module is keyed by the hash of the files under the game's `ext/` and the kit's hash (`modules/KEY.wasm` in the gate's home), so no other tip's or build's module is taken for it; model.toml and themes are read when the game loads and are not in the module |
| Package scan | A needs-rewrite item the tip doesn't have is a FAIL. The scan compares every file of the game's folder, a theme's pictures too, with the ROMs, which was two to three minutes for a game with large pictures and is about 3 s for the same folder since 2026-12-03 ([package-scan.md](package-scan.md), "Where a scan's seconds go"). The patched tree is scanned in every run, once: by the hook when the patches change a file of the game's package, and then `scan patched` reads that scan and compares only the module, else by `scan patched` in full ("The patched tree is scanned once" below). The tip's (`scan tip`) is only the baseline, and it is kept from one gate to the next ("The tip's scan is kept" below) |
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
| `module patched`, `scan patched`, `scan keep`, `assets patched` | The patched game's module (reused unless its hook code changed), its package scan (`kept: true` when it is the scan the hook made of the same bytes in this run, and then the time is the hashing of the folder and the module's comparison), that scan kept under its commit, and its lifted assets |
| `model check`, `model fmt`, `loads`, `themes`, `pictures`, `hook tests` | The checks of the table above |
| `score patched`, `locked looks` | The corpus scored, the approved looks played |
| `curves commit` | The commit of curves measured again, through the hook |
| `land`, `land reused` | The landing, or a passing dry run's commit landed with no scoring |

Steps are never one inside another, so they add up.

### The patched tree is scanned once

Until 2026-12-03 a landing that changed a file of the game's package scanned the game's folder twice on the same files: the games repo's hook ran `gp package scan` on a copy of what the patches stage (inside `stack hook`), and the gate scanned the folder in its tree (`scan patched`), 110 to 140 s each for a game with large theme pictures (GitHub issue 103). Now the hook's scan is the one scan. The gate gives the hook three variables, `GP_SCAN_KEEP` (the folder `scans/folders` in its home), `GP_SCAN_KEEP_FOR` (a word of this run) and `GP_SCAN_KEEP_REL` (the game's folder in the repo), and a `gp package scan` of that folder that is given all three, no ROM file and no module writes there what it found: its exit and the count of its needs-rewrite items. `scan patched` then takes that scan as the folder's, with its lines saying "the patched tree's scan is the hook's, of the same files; only the module is compared again", and compares only the module with the ROMs, which the hook's scan doesn't have.

It is taken only under the same key (package/kept.rs `FolderKey`), which the gate makes again from its own tree:

- every file git's index holds for the folder, by its path and its blob id (`git ls-files -s`). The hook's scan runs in the repo on a copy of the index's files, and before it keeps anything it proves the copy against the index: a file for each entry and no other, each the entry's blob byte for byte. A file git keeps in Git LFS (the paths the repo's index holds with the attribute `filter=lfs`) is proved the other way: the index's blob is its pointer, so the copy's file has to be the picture the pointer names, by its SHA-256 and its size, and the pointer itself is not that. A copy that holds a pointer at such a path was made where LFS's filter did not run, and its scan would read three lines of text and pass whatever the picture holds. That scan fails before it starts, names the files and says to commit where Git LFS works (`git lfs install`, `git lfs pull`), and nothing is kept (GitHub issue 132). A text file outside LFS that holds a pointer's lines is its blob like any other. The key's first line names this form of the proof (`folder scan 2`), so a pass kept under the first form is under no key of now. The gate reads the same index only after `git status` says the folder in its tree is the index's files and nothing more: none changed, staged apart from the commit, untracked or ignored, but for `target` folders, which the scan skips. A folder with a link in the index has no key;
- the rules of the gp that scanned (`package::scan::rules_mark`);
- each ROM the scan compares with, by the hash its package names and the hash of its bytes;
- the word of the gate's run, so a scan is read only by the run that asked for it, minutes after it was made by the gp that gates.

And only when the kept scan passed: exit 0 and no needs-rewrite item. A scan that failed is kept as failed and never read, and the hook has refused its patch before the gate gets there. The gate scans in full, as before, when the hook scanned no such folder (a patch that changes only a theme's own package: the hook scans the theme, and the game's folder is the gate's to scan), when the index holds a link for the folder, when the hook's copy is not the index's files, when the folder in the tree holds a file the index doesn't or one changed, and when the package is content with no ROM of its own. The hook is not changed and no check is taken out of it: it scans what it scanned and refuses what it refused. The theme's own scan in the hook is still made. The newest 16 are kept, and removing `scans/folders` loses nothing.

The hook's own scans were what was left of a theme-only landing after this: 135 to 180 s a landing, a scan of the game's folder and, when the theme's own package changed, of the theme's. They were one core comparing every picture with every ROM, and are about 3 s for the game's folder now (GitHub issue 103, its point 3; [package-scan.md](package-scan.md), "Where a scan's seconds go"). The kept scan above still saves the gate its second reading of the folder, which is now seconds and not minutes.

The key was the hash of the bytes on disk at first, and the first landing with it (run 79681 on 2026-12-03, `scan patched` 145.1 s after a `stack hook` of 139.6 s) took nothing. The hook's copy is made by `git checkout-index`, which writes a picture in Git LFS as the picture. The gate's tree held six pictures as their pointers, 130 bytes of text each, left by a three-way merge ("A patch with pictures" below). Git calls such a tree clean, and both are the same files of the same commit, so the key is now what git calls them. The hook's scan is of the pictures, which is what lands. The gate's tree no longer keeps a pointer, and a scan refuses a folder that holds one.

### A patch with pictures

The games repo keeps a theme's pictures and sound in Git LFS: the commit holds a pointer for each, three lines of text that name the picture's SHA-256 and size, and the picture is in the repo's LFS store (`lfs/objects` in its git folder, shared by every worktree). A patch made by `git diff --binary` or `git format-patch` in a checkout with LFS carries each picture as the diff of its pointer and never the picture.

How to make one the gate can take:

- Make it in a worktree of the checkout the gate lands on (`git worktree add`, which is where gp serve's workers are). `git add` there puts each picture in the store, and `git diff --cached --binary BASE` then names pictures the gate can read. `git add` has to run: a patch from `git diff` of files never added names pictures no store has.
- Pictures made in another clone or outside a repo come into the checkout first with `gp theme look take`, which writes each one into the store too. Then make the patch in that checkout.
- Git LFS has to be set up for the checkout (`git lfs install`). Without it `git add` commits the picture's own bytes, and the hook refuses them as a binary file.

What the gate does (gate_lfs.rs, GitHub issue 127):

- Before it applies a patch it reads the pointers the patch brings, for files `.gitattributes` keeps in LFS. One whose picture is not in the store fails the patch (phase `patch`) with the file, the picture's hash and the steps above. Nothing is applied, and nothing is fetched.
- After a patch is on its tree, and after every checkout and clean of the tree, each file git keeps in LFS that is a pointer on disk is written as its picture from the store, checked against the hash the pointer names, and the index is told its new size. A pointer that can't be written (the store lacks the picture) fails the checkout with words that say to run `git lfs pull` in the checkout the gate lands on.
- `gp package scan` refuses a folder in which git keeps a file in LFS and the file on disk is its pointer ([package-scan.md](package-scan.md)), so no scan passes on pointer text.

Why the tree needed it: `git apply --index` writes the picture, since it runs the pointer through LFS's filter. `git apply --3way` does not when it merges a file both sides bring: it writes the merged blob, the pointer, and records that file's size and time in the index. Git then calls the tree clean, so `git reset --hard` and later checkouts leave the pointer where it is. On 2026-12-03 at 06:18 UTC a dry run (run 13682) whose patch was already on the tip, committed outside the gate a few minutes before, was merged three ways and refused for a conflict; six pictures of that patch stayed in the gate's tree as pointers, with all six pictures in the store by 06:03. Every full scan of that tree after it (`scan tip`, `scan patched`) compared 130 bytes of pointer text for each of them, until this was found from the kept scan's key.

### The tip's scan is kept

A package scan is decided by what it reads and nothing else, so the gate keeps the tip's baseline (the files of its needs-rewrite items by count, and the scan's exit) in `scans/` in its home, beside the kept scores, and the next gate on the same tree reads it: its lines say "the tip's scan kept from COMMIT, read with no scanning". A gate also keeps its patched tree's scan under the commit that tree is at, since once that commit lands it is the next gate's tip. A commit of curves measured again comes after the scan and is another commit, so it has no scan kept and the next gate scans. The newest 32 are kept.

A kept scan is used only under the same key (gate.rs `ScanKey`):

- the game's folder and the commit the gate's tree is at;
- each file on disk in the folder, by path and size;
- the rules the gp that scans goes by: the number of the scan's rules and the hash of the scan's own code, the files `package.rs`, `package/scan.rs` and `package/scan/` in gp-cli (`package::scan::rules_mark`), as that gp was built from them. A tool landing that leaves those files alone leaves the kept scans; a change in another file that changes what a scan finds raises the number (`package::scan::RULES`) by hand;
- the module compared, by the hash of its hook code and kit;
- each ROM the scan compares with, by the hash its package names and the hash of its bytes.

The gate keeps and reads nothing when the folder holds a file its commit doesn't (changed, untracked or ignored, except `target` folders, which the scan skips), or when the package or the ROMs don't read. A kept file that doesn't read or isn't in the kept form is passed over, and the gate scans. To force a scan, remove `scans/` from the gate's home; there is no flag for it, as there is none for the kept score.

### Pictures

An element added to a game's model comes with its picture, read from the player's own ROM when the game plays, like the rest of its art. A kind added with no picture draws nothing of its own, and nobody notices until someone plays that part of the game. So no patch may leave a new kind without one: a patch that adds a kind with none, or takes a kind's picture away, fails at this step (phase `pictures`), before anything is scored. The failure names each kind, says what it lacks and gives the model path to set: `entities.KIND.sprite`, or `entities.KIND.board_sprite` in a game with a `board-sprites` slot.

A kind has a picture when its entity has a `sprite` or a `board_sprite`, or a state of its machine sets one. A kind with no component of an extension (nothing makes it walk, fly or touch) is never asked for one: it carries a hook, a clock or words, and has nothing to show. The model has no field that says a kind is meant to be unseen, so a body in play that should draw nothing (a box that only touches) reads as a kind missing its picture.

So the refusal is never a dead end, `--unseen KIND` (repeated for each) names a kind the patch leaves with no picture on purpose, as `--removes` names a clip taken out: the step doesn't count it, and the gate's lines say "KIND draws nothing on purpose (--unseen)". A name that is no kind without a picture as the patch leaves the model is a line saying so and fails nothing. The flag is the call's: in a batch each patch brings its own, and a try of several patches lets through every kind any of them names. A pass kept for the YES is kept by the flag too, so a dry run with `--unseen` is used only by a landing that gives the same names.

A kind already without a picture on the tip is not asked about again. The step compares the patched model's kinds with no picture with the tip's and refuses only the new ones, so every game is held, whatever its tip has, and a kind let through with `--unseen` changes nothing for later patches. A game the patch adds (no model at the tip) and a tip whose model doesn't read are not held, and a patch that changes no model.toml skips the step (gate.rs `pictures_problem`).

One known limit: a card with `--unseen` is answered as any other, and the runner's own yes doesn't treat the flag as a judgment call.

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

Model gates on one home run one at a time ("The locks" below). A gate that waits leaves a ticket in the home's `queue/` with a copy of its patch. The gate whose turn comes takes up to seven waiting patches on the same repo, game, branch and run into its batch, in the order they asked: each patch is tried alone on the tip first (it applies; the hook waits for the try's stack, above), then the Markdown-only ones (the free lane: no score reads them, so the hook is their check) are committed, then the rest are gated together on top of them. A batch that fails is split in halves: the first half is settled, then the second on what the first left passing, and a first half that all passed means the failure is in the second, so it isn't tried whole again. A patch that fails on its own (doesn't apply, the hook refuses it alone, an unnamed removed clip) drops out without a split. What passed lands at once, and each waiting gate prints its own patch's outcome, with the batch's lines. A gate with `--dry-run` or `--no-rebase` batches with no other. A gate whose batch-taker dies before it answers gates its patch itself.

Before it takes its batch a gate waits for other gates only while one may still be taking its ticket: until no ticket it could take, nor its own, is newer than 2 s, and at the latest 8 s after its own ticket (`GP_GATE_GATHER_MS` sets that longest wait in ms, and 0 is no wait). The runner starts the gates of the cards approved together in one pass and each takes its ticket as it starts, before it waits for the lock, so 2 s after the newest ticket they are all in the queue. A gate that waited for the lock, or was 2 s on its way to its batch, waits for nothing, and neither does one whose batch is full. Until 2026-12-02 every landing waited 8 s here, with nothing in the queue and nothing coming (GitHub issue 117).

### Who goes first

The lock itself (a flock) goes to whichever waiting gate the system wakes, so the gates keep their own order: every landing waiting (a ticket, a patch's or a corpus import's) before any dry run, and among each kind the one that came to the lock first. A landing marks its ticket `.waits` while it waits; a dry run leaves an empty file in the queue's `dry/`, named by when it came and its pid, for as long as it waits. A gate that gets the lock while one ahead of it still waits gives it back and waits 2 s (`GP_GATE_YIELD_MS`), so the one blocked on it goes first. A landing that a batch already answered goes at once, since it only reads its outcome. A ticket whose gate isn't waiting (still checking its patch, or never coming to the lock) holds no one back, the files of a process that is gone are cleared, and one still there after 30 turns of a gate is taken for one that waits for nothing (its pid reused), so that gate goes on. The order came from 2026-11-23: two landings waited behind three fresh dry runs of 8 minutes each, and two dry runs that came at 18:20 and 18:27 still waited at 19:14 behind one that came at 18:45. The lock line of the gate's steps file says how it came to hold the lock: `waited_s`, `ahead` (how many were waiting ahead of it when it came) and `yields` (how often it gave the lock back).

A batch commits each patch in the gate's worktree before the package scan and the score, so a FAIL can leave unlanded commits there; nothing lands on the branch unless the whole state passes.

When the branch's tip moves while a gate runs, the gate runs again on the new tip, up to five times in all, merging the patches onto it as above.

The loop's runner starts every yes'd `model gate` card at once (any other yes still runs one at a time), so cards the person said yes to together land in one gate run.

### A dry run's pass, used by the YES

A model gate `--dry-run` that passes keeps its pass in the gate's home, `passed/KEY.json`, with the tip's score and its own beside it. KEY is the BLAKE3 of the patch's bytes, its message and author, its `--removes` and `--replaces`, the game and the branch; the file names the tip, the gp the gate ran (its file, size and time), the game kit's hash and the commit the dry run made on the tip. The gate after the person's YES, when its patch has such a pass on the very same tip with the same gp and kit, and its batch is that patch alone, lands that commit with no scoring again and says so (`dry_run_reused` in its JSON, and a line naming when the dry run passed); the status file is written from the kept scores. Anything else (the tip moved, a new gp published, the kit changed, the commit gone) scores the patch again as before, with a line saying why. A pass is used once, or dropped when it can't be. A working copy with no git of its own is always scored, since its landing writes curves back to the copy.

A second `--dry-run` of a patch that has such a pass, on the same tip (a stacked dry run's base, for one with `--after`) with the same kit, takes that pass as its own verdict and scores nothing: it prints a line naming when the first passed and its commit, then `--dry-run: PASS, nothing lands`, with `dry_run_joined` in its JSON and a `joined` step in the steps file. The pass stays kept for the landing. A dry run that failed keeps nothing, so a second dry run of its patch runs whole. On 2026-11-30 two workers of one row stood in the line for `gate.lock` with the same patch file, and the second scored the same tree again (row dry-runs-dont-wait-behind-the-gate-lock).

### Time in line isn't a worker's

A gate started as a loop step (a worker's gp_run call, with `GP_STEP` set) keeps a record of its wait for its lock ("The locks" below) in `$GP_HOME/work/loop/lock-waits/` (`STEP.PID.FROM_MS.json`, closed with `to_ms` once it holds the lock or gives up; gp_mcp::lock_wait). That time isn't the worker's: the runner's clock for the step (its time limit, docs/loop.md "Its limits") and gp_run's limit for the call (`timeout_s`) leave it out, so a dry run that stands two hours in line neither runs out its worker's hour nor its call's. Two calls of one step waiting at once count once; records two days old are cleared by the next wait. On 2026-11-30 a day's 44 takings of `gate.lock` waited 729 minutes, the longest 119, and three rows' workers ran out their hour standing in that line and were started again from nothing. Dry runs still hold `gate.lock` against a landing while they run: a dry run in a scratch tree of its own, off the lock, is still to come.

### The tip's score, kept

A clip's own score is cached by the model's whole text, and a patch's score keeps the earlier rows of the clips its change can't move, so a commit that just landed had none of its clips cached: the first model gate after a landing scored every clip of the new tip again (86 tapper clips in 514.7 s on 2026-11-23), though its landing had just scored that tree. So the model gate keeps the score of each commit it lands, scores as the tip, or makes as a dry run's pass, in its home's `tips/KEY.json`, KEY the BLAKE3 of the game, the commit and the game kit's hash: the score a batch ended on, the score a YES's kept pass was made with, or, when only patches no score reads landed (a scoreboard line), the tip's own kept score. A gate that finds its tip kept reads it: its `score tip` step says `"kept": true` and scores nothing, and a line says `tip COMMIT: N clips, the score an earlier gate kept for this commit, read with no scoring`. A score with a clip that couldn't be made or scored isn't kept, nor one of curves measured again; a new kit is another key, so it scores again. The newest 32 are kept. `gp model gate --score-only` keeps the tip it scores too.

### The locks

`gate.lock` is the model gate's lock: it works in the home's `tree/`, `kit/`, `modules/`, `scores/` and `tips/` and lands in the games checkout. A publish of gp moves `$GP_HOME/bin/gp` while a model gate may be running; the model gate finds the file of the gp it started on once, its links followed, and starts every gp of its run from that file, so it finishes on the gp it started on. The tool gate's `tool.lock` and its folders under `tool/` went with the tool gate (GitHub issue 202); nothing builds there now, and `gp loop clean --gate` clears the build folders it left.

The gate holding the lock writes its holder file beside it (`gate.holder.json`): its pid, its parent's pid, when it took the lock, what it is (`model gate`, `model gate dry run`) and its command line. While it holds the lock it watches itself. A dry run whose parent pid changed (the worker or MCP server that started it ended) stops, since no one reads its verdict; a landing run doesn't, because the runner starts landings to outlive gp serve. A gate that has logged no step for 15 minutes stops (`GP_GATE_IDLE_S` sets the limit in seconds; a normal run's longest gap is a cold build, under 10). The model gate logs its steps too, in `steps.jsonl` in the gate's home, and writes a beat as each clip is scored, so a long scoring pass keeps its lock and a hung one gives it up. Stopping ends the process groups of the hook and of each `git commit`, so the gate ends with a FAIL that says why and leaves nothing running in its tree; a patch whose hook was stopped is not counted as refused by it. A gate that hasn't ended 30 s later exits, which frees the lock. The holder file also keeps the gate's command line, and the FAIL names the holder: `model gate dry run PID gives up gate.lock: it logged no step for 15 min (pid PID, gp model gate ..., holding since TIME, its last step STEP at TIME)`, so the step it went quiet after is in the error (on 2026-11-29 four dry runs in a row gave up with no more than the pid). A gate waiting for a lock watches its holder every 30 s: a holder file whose process is gone is cleared, and a holder still running that logged no step for the idle limit, the 30 s and two minutes more (its own watch should have ended it) is killed, with a note in its steps file, so the lock is free for the waiting gate; either says on stderr which holder it was, in the same words. `gp loop health` prints who holds the lock, and says PROBLEM naming the pid when the holder logged no step for 15 minutes (a gate with no steps file, from an older gp: held over 30 minutes), or when the lock is held by a gate of an older gp that wrote no holder file.

A dry run's caller can go while the dry run still waits for the lock: gp mcp starts each command in a process group of its own, so when a worker's 60 minutes run out or the runner stops it, its dry run lived on with parent pid 1, kept its place in the line and later took the lock for a run no one read (on 2026-11-30, seven such orphans 73 to 140 minutes old stood ahead of two landings the person had said yes to). So a gate knows its caller: its parent pid and, for a loop worker's call (`GP_WORKER` `loop-ID`), the runner's record of that worker (`work/loop/workers/ID.json` in `GP_HOME`) and the worker's pid in it when the gate started. The caller is gone when the parent pid changed, when the record's state is no longer a live one (the runner ended or failed the worker, or the person stopped it), or when the record names another pid or that pid is gone (a new try of the step). A dry run waiting for its lock looks every 5 s and, once its caller is gone, leaves the line (its place in `queue/dry/` goes) and exits, saying `gate: dry run PID leaves the line for gate.lock: WHY`; a dry run holding the lock is stopped by its watch for the same reasons, its lanes and hooks ended first. A landing is never dropped this way: the runner's landings of cards outlive the server and its workers on purpose. A dry run's place in the line names its caller, since when it waits and its command, and `gp loop health` says PROBLEM for a dry run in the line whose caller is gone (its parent pid 1, for a place an older gp left empty), naming its pid.

### A yes kept

The person's yes to a gate card is used only by the patch's own failure: a check that failed, or a patch that doesn't apply. A gate that couldn't land for a cause outside the patch says so: its FAIL has `"not_the_patch": true` in `--json`, with the phase:

| Phase | What stopped it |
|---|---|
| `ready` | Before the tree is touched: git's `index.lock` is in the gate's tree (another git, or a gate of another gp, works there), or, for a run that lands, the checkout where the branch is checked out has uncommitted changes to a file the patch changes, which `git merge --ff-only` would refuse (issue 45). An uncommitted copy that is already what the patch writes (the same blob, through the repo's filters, so a Git LFS picture by its pointer) is not in the way: the landing takes it out of that checkout just before the fast-forward, which writes the same bytes back, and puts it back if the fast-forward fails. The model gate checks this before it lands a kept dry run's pass, so the pass is kept too and the run after the checkout is clean lands it with no scoring again. A dry run isn't stopped by that checkout, but it says so in a `note:` line naming the files, printed to stderr before any scoring and kept in its lines |
| `checkout` | The gate's tree couldn't be reset and checked out at the tip |
| `land` | The checks passed and git refused the landing |
| `tip` | The tip moved on every try |

gp serve's runner reads that and puts the yes back: the card is a yes again, with `kept` (how many times), `kept_why` and `kept_until_ms`, and the runner runs it again a minute later, up to 3 times. A fourth such failure uses the yes like any other, its last line saying it couldn't land 4 times, and the card's row goes back to next with why in its note. A yes stopped at `ready` by the checkout's uncommitted changes to the patch's files waits longer, a minute at a time for up to a day: those changes are someone's work in progress, which they commit or set aside (`gp loop set-aside`) when they are done, and gp loop health names them meanwhile. In a batch of model gates, each patch's gate is told.

### Guards the old gate had that the game gate doesn't

The old `scripts/check/guard.py` ran these on the old one-repo gate. Each is accounted for:

| Guard | Here |
|---|---|
| fmt, clippy | `just check` before a commit and GitHub's check after a push; a game patch changes no Rust in gameprinter, and its hook crate is built and tested by the steps above |
| models | The game gate's Model step |
| pictures | The game gate's picture rule |
| loads | The game gate's Loads step |
| data | `just check` runs every test; for a game, its hook crate's tests (Hook tests) |
| prose | `just check` (`just site-prose`, the site's prose lint `site/scripts/lint-prose.mjs`) |
| fonts | Not in a gate: `gp template font` is here, but no gate runs it |
| originals | `just check` (`just originals`: Badge In, Signal Failure, Swing State) |
| budgets | Not in a gate: gp-metrics and `gp metrics check` are here, but no gate runs them |

The check levels (`just check-change`, `just check-batch`, scripts/check/level.py) and the flaky quarantine (flaky.txt, nightly.txt) are not brought back: they chose which tests a gate try ran to save time in the old gate's batches of tool patches. `just check` and GitHub's check run the whole test suite, and a quarantine list would let a change skip tests.

Run it from a checkout of `games` (your worktree is fine). A patch may change only that game's folder.

### A working copy with no git

A person's own folder (from `gp game fetch`) has no git. The gate keeps a private git of it in the gate's home, with no remote and the ROM-blocking hook installed, one per folder:

```text
gp model gate path/to/my-game -m "Faster walk"
```

The first run takes the folder as it stands as the baseline commit, after the hook. Each later run gates your edits since the last landed commit and, if they pass, commits them in the private git; publishing is a separate step. Leave `--patch` out. Lifted files (`lifted/`) and `target/` aren't tracked.

## The tests lane

`cargo test --workspace` runs its test binaries one after another, so it takes their sum: 277 to 294 s on the owner's Mac on 2026-12-02 for 86 binaries and the doctests, four of the binaries most of it. The lane now takes about as long as its longest binary (GitHub issue 117). `scripts/check/test-binaries.py` does it, for `just test`:

1. `cargo test --workspace --no-run` builds the tests once (the step `test compile`), and its JSON names each test binary.
2. Cargo is asked what it would run (the step `test plan`): `cargo test --workspace --tests` with the script itself as the runner of every target, which runs no test and writes down each binary with the folder and the whole environment cargo started it with. A test then runs exactly as under `cargo test`: in its package's folder, with cargo's and the toolchain's variables. One test that makes a fresh home and runs cargo inside it failed without them.
3. Each binary runs as a process of its own with `--quiet`, several at once, and `cargo test --workspace --doc` as one more run, `tests/doctests`. How many at once: `$GP_TEST_JOBS`, else the machine's cores less a quarter and never under 2 (14 on 18 cores, 3 on GitHub's 4). The binaries that took longest in the last run start first.
4. Each binary's line is printed as it ends (`check-step: tests/NAME S s`, with ` (failed)` and its whole output before it when it failed), also when the lane failed or was stopped. NAME is PACKAGE for a library's unit tests and PACKAGE.TARGET otherwise (`gp-cli.gp` is gp's unit tests, `gp-cli.level_data` is `crates/gp-cli/tests/level_data.rs`). Each binary's output is kept in `target/test-runs/NAME.log`, with the last run's times in `times.tsv` beside them.
5. Every binary runs to its end whatever fails, and the lane's failure names every failed binary and the end of each one's output.

Every test runs exactly once, or the lane fails: the binaries cargo's build names as tests and the binaries cargo would run must be the same files; each is started once and must end; and each must run as many tests as its `--list` gives, with none filtered out. The doctests are checked by their run's exit alone.

GitHub runs the lane as shards, a job each (GitHub issue 122). `just check-tests I/N` (and `just test I/N`) hands the script `--shard I/N --times scripts/check/test-times.tsv`: steps 1 and 2 are the same on every shard, and of the runs (the binaries and the doctests) the shard runs part I of N and names the rest as the other shards'. The parts are cut by the script's `split`: the runs by their kept seconds, longest first and the same length by name, each to the part with the least so far. It reads the names, N and `scripts/check/test-times.tsv` and nothing of the machine (never `times.tsv`), so every shard of one commit cuts the same parts, and each prints the hash of the whole list of names, the same in every shard. Every run is in exactly one part whatever the names and the times say: a run with no kept time, or one of 0.0 s, counts as a second, and stale times only make the parts uneven. The script checks the parts it cut against the runs before it starts one, and the checks of the paragraph above are then of the shard's own runs. `tool_gate::tests::the_shards_are_every_test_run_each_in_exactly_one` holds the cut to that for one to eight parts, with the kept names, with names the file lacks and with no times, in either order, by `--split N` (names on stdin, `I`, a tab and `NAME` out, no cargo); `the_shards_together_run_every_test_binary_once` runs three shards on a stand-in cargo and counts each run once. The gate and `just check` give no shard and run the whole lane. The shard is the recipe's argument and no variable of the shell, so one left in a shell can't make `just check` run a part.

`scripts/check/test-times.tsv` is the seconds of each run from one run of GitHub's tests (run 47037790730 on 2026-12-03: 87 runs, 1,641 s, of them `gp-cli.mcp` 329 s, `gp-cli.gp` 283 s, the doctests 261 s, `gp-cli.validate` 227 s and `gp-cli.model_static` 221 s). In three parts that is 546, 548 and 547 s (555 each as the script counts, a run of no time as a second), with the three longest in three parts. To renew it, write the `check-step: tests/NAME S s` lines of one run's tests jobs there.

`just test` runs `cargo fetch --locked` before the script, so every crate the lock names, for any platform, is in cargo's cache: the tests of `gp-kit`'s make and of the model gate run `cargo metadata` and `cargo vendor` with `--offline`, which read them all, and a build downloads only the crates it compiles. GitHub's tests job, with a dependency cache of its own, had no `fiat-crypto` (a crate of another platform's backend) and those two tests failed on 2026-12-03. With every crate there the fetch reads no network. The gate's own run fetches nothing: it runs on the owner's machine, whose cache has them.

Binaries whose tests share something a test can't have twice (a fixed port, a fixed path, the home) are named in `scripts/check/serial-tests.txt`, one a line with why, and never run beside each other; the others still run beside them. The list is read from the tree, since it changes only what runs at once. A name there that is no test binary fails the lane. It is empty today: the tests already ran at once inside a binary, each in a folder of its own, and twelve whole runs of the lane side by side on 2026-12-02 (eight in the gate's profile, four in dev with the slow tests on) found no two binaries that share a port, a path or the home. Two tests did fail beside other binaries, and each was fixed where it was. One runs cargo from a fresh home and needs the toolchain's variables cargo gives a test, which is why the lane asks cargo for each binary's environment (2 above). The other, in `tests/mcp.rs`, published two copies of the dev gp, and macOS checks a new file whole the first time it runs: 8 to 11 s for a copy of the 412 MB dev gp, past the ten seconds `gp mcp` gives a new build to answer `--version` once other binaries start beside it. It now publishes hard links to the gp cargo built (under 2 s), with a copy where the folder allows no link.

Tests that time a deadline or wait on another process are named in `scripts/check/timing-tests.txt`, a line a test (its binary and its name), and run in the timing lane (GitHub issue 193): skipped in their binary's run, which must filter out exactly them, and run after every other run, one at a time with nothing beside them, with one retry. A test that passes on its retry says so (`passed on its retry`). Of 14 failures of main's check read in December 2026, four were such tests failing on a busy runner with nothing wrong.

## Published builds

`gp self publish` publishes the gp it runs as the build of the commit checked out at `$GP_HOME/bin/gp-<commit>` and points the link `$GP_HOME/bin/gp` at it (`just publish` builds and publishes in one). The link only moves forward: a build of an older commit is published but not linked. A linked commit that the branch doesn't hold (a history rebased under the link) doesn't count as newer, so the publish takes the link and says so. `gp loop health` says where the published gp stands against main's tip. A published commit main doesn't hold is a PROBLEM, unless main holds a commit with the same files (a squash of it) or another local branch holds it: a gp published from a checkout on a branch not merged yet is said to be that branch's, how far past main's fork and how far main has gone since. The eight newest builds are kept. Published builds are `fastdev`: a debug gp takes the game gate about 10 minutes cold where `fastdev` takes 3.5.

Publishing keeps the newest 8 builds, the linked one, the ones a game's port run is on, and any build a process on this machine is running now (`ps -axo command=`, a command line that begins with the build's path).

Beside each build the publish copies the page's own files from the tree it was built in: `$GP_HOME/bin/gp-<commit>.pages/` holds `mechanic/` (the game's page, the loop page, the journeys) and `editor/dist/` (the editor). A published gp serves those, and falls back to the checkout's files only when its build has none, so the person's page changes only when gp is published and gp serve moves onto the new build. A build's page files are pruned with it.

The players the page plays with (`gp_play.wasm`, `gp_arcade_play.wasm` and `gp_controls.wasm`, which `scripts/web/build-play.sh` builds into `target/play-web/`) are published beside the page in `gp-<commit>.pages/play-web/` when the tree's `target/play-web/.built-from` says they were built from the commit's own sources: git's hashes of the player crates, every crate they depend on by path, `Cargo.lock` and `build-play.sh`. A published gp serves those before the checkout's, so the page and the players it calls are the same commit's. `gp self publish` builds them first when they are missing, unmarked or marked with other sources, so a change to gp's own crates alone builds nothing, and a failed build publishes nothing. Before this, a published gp served whatever `target/play-web/` the checkout held: on 2026-12-09 that was a `gp_arcade_play.wasm` six days older than its page, and a theme's scene tune, whose page calls the board's keep and put-back exports, played silent.

`just check` doesn't build the editor; `just publish` runs `just editor` first. Publishing is all or nothing: a tree with `mechanic/` and the editor's sources whose `editor/dist/index.html` is missing publishes no build, no page and no link, and says which is missing. `gp loop health` says PROBLEM when the published gp has no `mechanic/` or `editor/dist` in its `.pages` folder, or when a running gp serve found no editor to serve (its start line said the editor isn't built).

```text
gp=$($GP_HOME/bin/gp self path) && "$gp" corpus score ...
```

The published gp is a `fastdev` build with no features (`cargo build --profile fastdev -p gp-cli`, as `just publish` does). One build differs from it, on purpose: a release (`just release-build`), built in the `release` profile with the `bundle` feature, which carries the page's files in the binary.

`gp self path` prints the file behind the link, to hold one build through a long job, and exits 1 when none is published. `just publish` publishes the build of the commit checked out here.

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

A pass is kept by the kit's hash, not by the gp that ran it, so a publish of gp doesn't void the passes waiting for a YES. Scoring takes half the machine's cores. A gate holding the lock waits for a still queue before it takes its batch, 8 seconds at most (`GP_GATE_GATHER_MS`, "Batches" above), so cards approved together land in one run.
