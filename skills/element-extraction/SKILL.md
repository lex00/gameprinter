---
name: element-extraction
description: The code-first procedure for extracting one game element (an enemy, object, projectile or mechanic) from a ROM into Game Printer's model, by walking from its assets to the code that runs it, listing the inputs that code reads, generating clips that take every branch, and letting the detectors state any gap. Use it when adding or fixing any element, when a clip differs on an element, or when a person reports something wrong about one. Don't ask a person what an element does; the code says.
---

# Element extraction, code first

Game Printer extracts a game one element at a time. An element is an entity kind (a barrel, a fire, a customer), a projectile, an object (a lift, a springboard) or a player mechanic (jump, skid). The original's code says what the element reads and does. Clips exist to check the model against that code, branch by branch. A person is asked only what a person can judge by watching.

The owner's words, 2026-10-30: "the code should have driven that clip and answered itself, and thats how it should work for any element in the game. work from code through to the asset and generate clips to validate behavior." The example was a lava ball's second leap in another game: its routine read the game's random register for each launch, and the model's leap read none. The procedure below finds that without asking.

This skill came from game-printer. The model is the game's rules and numbers as text, `model.toml`, read when the game loads and never compiled; hook code (Rust in the game's `ext/` crate) is separate, for what the text can't say. GAME below is a game's folder in the games checkout (`games/donkey-kong`, `games/tapper`), which is its template: `template.toml`, the model, hook code if any, and no ROM data. game-printer had `templates/T` there; RUN is a run's name as `gp corpus score --run` takes it. Each step names the tool that does it today, or what to do by hand until a tool exists. The goal is a deterministic `gp element` command that runs every step with no LLM ([docs/research/deterministic-inference.md](../../../docs/research/deterministic-inference.md)).

Most of the code-reading tools read the NES's 6502 code. On an arcade game (Tapper, a Z80 board) `gp element inputs`, `gp code listing`, `gp code tables`, `gp interp draws --find` and `gp model static` work from the board's Z80 code, and `gp capture dense` and `carry` and `gp mechanic leads` run on gp-arcade; `gp mechanic probe` reads RAM and the mapping, so it works on both. Where a step's tool refuses, do it by hand and note it in the dossier.

## The steps

| Step | Question | Tool today | By hand until a tool exists |
|---|---|---|---|
| 1. Element to assets | Which sprites, frames, palettes and object IDs are this element? | The asset map (`GAME/assets/*.toml`), `model.toml`'s `present.*` paths, the mapping's slot kinds, the labels file (`gp labels show GAME`) | Read the asset map's slot names |
| 2. Assets to code | Which routines spawn, move, draw and remove it? | `gp element inputs --run GAME --clip ID --measure PATH`: the routine that wrote the element's byte on the clip's first wrong frame, by the labels. `gp code listing ROM --clips ...` lists each routine a clip ran. No tool finds the routines no clip has run: the graph script ([docs/research/notes/graphs/build_graph.py](../../../docs/research/notes/graphs/build_graph.py)) needs the tables game-printer's dataset export wrote, and gp has had no such command since 2026-11-13 | For an element no clip shows yet: search the labels for its name and its object ID's dispatch entry, then make a clip that runs it (step 5) so `gp code listing` sees it |
| 3. Code to inputs | What does each routine read: which RAM bytes, the random register, the frame counter, the player's position, timers, tile data? | `gp element inputs --run GAME --clip ID [--frame F] [--measure PATH \| --byte LABEL] [--json]`: the writer slice of the original's trace, each read with its label, role and value, the branches' tests, the earlier writes in the frame and one step back across frames, and the sentence ("ROUTINE wrote ... from LABEL"). [docs/element.md](../../../docs/element.md) has the output | Only where it says it gives up: code run from RAM, an unmodelled opcode, a hardware register, or a byte that "came with the clip's start" (then check what the start carries) |
| 4. Inputs to the model | Which of those inputs does the model's rule for this element read? | `gp model check GAME`, `gp model mechanics GAME --module M`, the mapping, the facts' code citations | Compare the step 3 table with the model's components and params for the element |
| 5. Branches to clips | Which clips make each input vary and take each branch? | `gp capture dense GAME` and `gp capture carry` (starts where the element is loaded), `gp interp scenarios`, the code-steered method ([docs/research/code-steered-clips.md](../../../docs/research/code-steered-clips.md)); `gp mechanic probe` for a probe kept as a recipe with its measures, and sweeps over a value or an asset's rows ([docs/contributing-mechanics.md](../../../docs/contributing-mechanics.md), "Probe recipes"). For one branch way from a clip's start: the way as the RAM test that decides it, a `gp mechanic probe --file` sweep from the start, `--save` into a new session, `gp clip score GAME SESSION:N`, `gp corpus import GAME` then `--write`, and `gp code listing ROM --only ID --routine ADDR` to check the way ([docs/formats/clips.md](../../../docs/formats/clips.md), "A new clip that takes a branch way"). On arcade, `gp clip presses GAME ID --from-session SESSION/N` keeps a clip as presses. Don't write your own replay or search script | Pick movie frames where the element is live, and starts the carry accepts; name each clip after the routine and branch |
| 6. Clips to differences | Where do the model and the original part, and on which measure? | `gp clip score GAME ID`, `gp corpus score GAME --run RUN --only ID`, `gp agent score --run GAME --model DIR --clip ID`, `gp interp compare`, `gp interp slots` | Read the first wrong frame and the measure |
| 7. Differences to the answer | Which input or branch does the original use that the model doesn't? | `gp solve GAME --run RUN --missing` (bodies, states), the solvers, `gp interp moments` | Write the sentence: "the original's ROUTINE reads INPUT; the model's RULE reads none" |
| 8. Answer to the fix | A general mechanic option or mapping row that reads that input, with the code cited | `gp model refine` or a clip agent on the page's REFINE tab, given the step 7 sentence; `gp agent attempt` and `gp agent score` for a worktree's try | Write the fix in a worktree of the games repo, then score it with `gp model gate GAME --patch FILE --dry-run`: better on its clips, none worse. A commit there lands it (Rules) |

`gp agent brief --run GAME --clip ID` carries step 3's table into an agent's brief: what the original's code read to write the first wrong measure.

When a person points at something on the page and asks what it is, or reports something wrong about a spot, start with `gp element explain --run GAME --clip ID --frame F --at X,Y` (the turn names the exact call): it gives steps 1 to 3 for that spot at once, the sprite or tile drawn there, the mapping's object, the routine that drew it and the one that moves it with every input it read, and whether the model agrees on that frame ([docs/element.md](../../../docs/element.md), "What is at a spot").
Where it says "Not determined", that is the step to do by hand or the tool to fix; don't fill the gap with a guess.

## Rules

- Code before clips. Start from steps 1 to 4. A clip that wasn't chosen to vary an input or take a branch is a sample, not a check.
- Every number cites the code, by routine name and label. Never copy code text or ROM bytes into a repo.
- The answer is a sentence about inputs or branches, not "tune the number". If no input or branch differs, look at timing (which frame the routine runs on, every N frames, before or after the move) and start state (what the start carries).
- Fixes are general. An input the original reads becomes a mechanic option or mapping row any game can use.
- A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main.
- Don't ask a person what an element does. Ask only what a person judges by watching ([docs/agents.md](../../../docs/agents.md) and [docs/mechanic-page.md](../../../docs/mechanic-page.md) describe the questions a person answers by watching, on the page's CLIPS tab). If you are about to ask, a step above is missing; note which one.
- Log the result in the notes log: `gp element inputs` and `gp element explain` append one dated row to `$GP_HOME/work/elements/notes-log.md` for each routine, input or gap a run finds that the dossier hadn't got, with the steps and command that found it. Add a row by hand only for what no tool found (the steps' "by hand" column). The log in [docs/research/deterministic-inference.md](../../../docs/research/deterministic-inference.md) is a snapshot from game-printer.

## Done

An element, or a level made of elements, is done when every row here holds. The coordinator added the picture row on 2026-11-05, after 75m and 50m both shipped bodies drawn as boxes.

| Check | How |
|---|---|
| Its clips score | Each clip that takes one of its branches is at 100% together, or its gap is a step 7 sentence in the dossier. The quest log shows the scores per row (`gp mechanic queue GAME`) |
| No body drawn as a box | `gp picture GAME --run RUN` (or `--clip ID` for each of the level's clips) reports no `fallback box (no sprite)` group: every kind it adds has a sprite, in the entity or in each state's `set`. The gate refuses a patch that adds a kind with no picture to a game whose kinds all have one ([docs/gate.md](../../../docs/gate.md), the pictures rule); a kind that is never seen is a carrier, `no_slot` and 1 by 1 |
| The model is canonical | `gp model fmt --check GAME` passes. The canonical form drops comments, so notes go in a `description` or an evidence `note` ([docs/model.md](../../../docs/model.md), "Canonical form") |
| The notes log has its row | As "Rules" says; `gp element dossier` lists the routines with no check yet (code before clips) |

## Output: the element dossier

Each element has one dossier in the work folder, not a repo, and you don't write it: `gp element inputs` and `gp element explain` write it as they run. Under `$GP_HOME/work/elements/` (`$GP_HOME` is `~/.gameprinter` by default): `GAME/ELEMENT.json` is the record, every run's assets, routines, inputs, clips and gaps merged; `GAME/ELEMENT.md` is the six tables below, rewritten from the record on each run, then the checks; `notes-log.md` is the notes log for every game, one dated row for each routine, input or gap a run found that the dossier hadn't got. The element is `--element`, else `--entity`, else the measure's kind, else explain's object; with none of those nothing is written and the output's last line says so, so pass `--element` then. `--no-dossier` writes nothing. Each clip's run is marked a check (every routine it asked about was in the dossier before, so code came first) or a sample, and the routines no check has run are listed. `gp element dossier --run GAME --element ELEMENT` prints it with those checks ([docs/element.md](../../../docs/element.md), "The element dossier"). The Model section's inputs per component and the Clips' scores are still by hand.

| Section | Content |
|---|---|
| Assets | Slot names, object IDs, frame names |
| Routines | Name, role (spawn, move, draw, remove), called from |
| Inputs | Per routine: each label read, its role (random, timer, player, tile, own state): `gp element inputs --json`'s `bytes` |
| Model | The components and params that implement it, and which inputs they read |
| Clips | Each clip id, the routine and branch it takes, its score |
| Gaps | The step 7 sentences, open or fixed |

The dossier's tables are the shape of the future `gp element` output and of the graph's element view. Keep them in this form.

## Becoming deterministic

Each step's "by hand" column is a gap to close with a tool, in order: step 4 (model inputs from the spec), step 5 (clips per branch), step 7 (the input-difference detector). Step 3 has its tool: `gp element inputs`. When a step gets a tool, update its row here and remove its by-hand column entry.
