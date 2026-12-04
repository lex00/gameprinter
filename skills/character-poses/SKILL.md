---
name: character-poses
description: Make every pose of one new character of a Game Printer theme from scratch, with gp theme pose make (one paid call a pose that sends the original's sprite and its outline and nothing else, with words from the theme's prompt layers) and gp theme pose sheet (one picture of originals over candidates for the owner's picks). Use it when asked to "do" a character, a guest, or "the next character" of a theme whose look already exists. It is not for starting a theme (theme-generation) and not for remaking an approved pose.
---

# A character's poses from scratch

This skill was written from real runs on 2026-12-03 and 2026-12-04. `gp theme pose make` and `gp theme pose sheet` do the work. GAME, THEME and NAME below are the game, the theme and the character. The examples use a made-up game `agame`, theme `alook` and character `aguest`, with cells `Y01` to `Y07`. [docs/theme-kit.md](../../../docs/theme-kit.md), "A new character's poses", is the reference.

## The rule

- Every pose sends `@orig` and `@outline` and nothing else. The original and its silhouette do the work, and the model does the rest.
- What keeps his poses one character is his words, `--describe`. When his poses drift apart (eyes, colours, clothes), fix the words and make the drifting poses again. Compare his features, the eyes above all, with the theme's finished characters before you write them.
- A reference picture (`--look CELL`) is only for a pose that needs one, and only when the owner asks. Never give one by default, never send one "to match the first pose", and never ask the owner whether to send one. The owner's words, 2026-12-04: "references are only when required, otherwise we let the model do the work".
- All of his poses go in one run, after the owner's yes for the cost.
- One character is one colour bank. The game draws one set of sprite codes as several characters by colour bank, so look at every bank first (step 1) and pick the character's. Say it once with `--bank K` and it is kept for him: his originals, his calls and his fits are all in that bank. With no bank said, a pose of several banks is refused at make, at GENERATE and at APPROVE. A fit with no bank puts the new picture in every bank, and other things drawn with the same codes break.
- Nothing is approved by the tool. This skill ends at a sheet, and the owner picks.

The approved recipes of older poses (the bartender's, the cowboy's) name look pictures. That is not how poses are made now: do not argue from those records.

## What you need

- gp serve running for the home. The paid calls are made by that gp serve through the pose editor's GENERATE. With none running, `gp theme pose make` stops before it writes.
- The game's and the theme's names, and the character's cells. The run's `sheets/sheets.json` lists every cell with its `label` and `pose`, and a character's cells share the kit's name for him in `pose`. `gp theme pose show GAME THEME CELL` prints one pose.
- The owner's yes for the cost: tell them the dry run's credits. A dry run needs none.

## Steps

1. Check that the character has cells of his own. Run `gp theme pose banks GAME THEME` through gp_run: it lists the cells that would take a colour bank and the new cells each other bank would get, and writes nothing. When it has something to do, show the list to the owner and run it again with `--write` after his yes. A cell that is there keeps its name and its work, and a new cell's name says its bank ("first guest, bank 1"). A cell whose pictures are named `sprite-NAME@K` is that bank's and needs no `--bank`.

   Look at the originals before you write a word, in every colour bank: `gp theme pose sheet GAME THEME CELL... --banks -o FILE.png` through gp_run draws each cell once for each bank the board shows it in, under `BANK K`. Each bank is another character. Pick the one you were asked for and note its K. Check that every cell of the character is shown in that bank. `gp theme pose sheet GAME THEME CELL... -o FILE.png` through gp_run shows each cell's original before any call on it: a pose never made gets its original cut and kept, and the pose editor shows it too. When that fails the command says why. `gp theme look piece --game GAME sprite-NAME@0,0 -o FILE.png` cuts one sprite by hand. The sprite names are in `sheets/sheets.json`, under the cell's `pictures` or `parts`. The grid image `sheets/sheet-NN.png` is a stick figure and tells you nothing.

2. Write the character's words: what he is, his features and colours, in one or two sentences, with nothing about a pose. They go to the command as `--describe "He is ..."` and are saved as the layer `character:NAME`. A character the theme keeps already needs no `--describe`.

3. Write one pose sentence for each cell from what its original shows: `Pose and expression, as in @orig: ...`. Keep it to the pose and the face. For a pose where the game draws a thing itself (a mug in a hand), name the thing in `game_draws`, say in `extra` that the fist is closed and empty, and leave `off` out.

4. Put every pose of the character in one spec file, JSON, and dry-run it:

   ```json
   {
     "Y02": {"pose": "Pose and expression, as in @orig: he walks in, looking ahead."},
     "Y05": {"pose": "Pose and expression, as in @orig: he lifts his arm to drink.",
             "extra": "His fist is closed and empty.", "game_draws": "mug"}
   }
   ```

   ```sh
   gp theme pose make agame alook --character aguest --describe "He is ..." --spec poses.json --bank K --dry-run
   ```

   The dry run prints each cell's references, its prompt's length against the model's limit, its credits, and the first cell's whole prompt. It writes nothing and sends nothing. Read the prompt in full: it is what the call sends. Check that every cell says `sends orig, outline` and nothing more. A theme with several scenes needs `--scene NAME`, or `"scene"` in a cell.

   The dry run also refuses a pose whose first picture the board shows in several colour banks when nothing says which bank is the character's, and it names the banks. Give the bank you picked in step 1 as `--bank K`; cells that say their bank themselves need none, and a `--bank` that differs from theirs is refused. The plan then says `fitted under colour bank K` on each such cell.

5. Make the poses: the same command without `--dry-run`, after the owner's yes for the cost. Four are made at a time. For each cell the command prints its state, the new candidate's sha256, its round and its outline score. The whole run is refused before anything is paid when a cell is approved, is being made, names a reference it does not send, has a prompt over the limit, or would send references that are not exactly the rule's.

6. Build the sheet and look at it:

   ```sh
   gp theme pose sheet agame alook Y01 Y02 Y03 Y04 Y05 Y06 Y07 -o poses.png
   ```

   Each column has the original on top, the newest candidate under it, and the candidate at the game's size under both. Check each pose against its original for the same pose and limbs, the character's colours, and nothing drawn that the game draws. `--all` gives a column for every candidate.

7. Fit each cell into the theme's working copy, so the game page shows it: `gp theme fit GAMEPATH --sheets RUN/sheets --large -o THEMECOPY --only CELL` through gp_run, with `--bank K` when the pose goes under a colour bank. Copy the command from the last lines `gp theme pose make` printed: they have the run's paths and the bank. Never drop the `--bank`. Work in the theme itself. Do not make a preview theme.

8. Carry the paid calls into the theme's source: `gp theme pose land GAME THEME --write`, then apply its patch in the games checkout and commit it. Candidates and unapproved records stay in gp's home. The ledger, the plan and the new layers go to the repo.

9. Show the owner the sheet. They pick in the pose editor, or tell you which. An approval fits the picture and writes the record. When his poses read as several people, fix his words (step 2) and make those poses again; do not reach for a reference picture.

## What went wrong in the proving runs, and what to do

- Some originals came out in other colours than the character's: a blue hat where his is green. That was the colour-bank cut (below), now fixed: each pose is cut in its character's bank. Words that name his colours keep the clothes right.
- A several-part pose's original can be a strange crop. A drinking pose was, and it is the weakest. Expect to remake such a pose, with better words for it.
- Six poses of a guest were made with the first pose as `@look`, against the owner's rule, and were made again with `@orig` and `@outline` alone (2026-12-04). Every outline score rose; the drinking pose's went from 0.81 to 0.89.
- Seven poses were fitted with no `--bank`. The board shows their sprite codes in three colour banks, so the plain fit replaced the picture in every bank and turned the code's `#+ recolor` lines into `# fit-cut` notes. A later room's barrels and tap, drawn with the same codes, came out wrong. Fitted again with the character's bank, the theme gained one `pic NAME@K` line a pose and nothing else changed. The command and APPROVE now refuse such a pose until a bank is said (GitHub issue 137).
- The seven originals of one character were three different people. gp cut each pose's original in the bank the game showed that code in most, which was not the same bank for every pose, so the words of one character fought the colours of three and 21 paid calls were not usable as a set. A pose is now cut in its character's bank. A pose that already has candidates keeps the original they were made from, and the command says so: its next call still sends the piece in the character's bank.
- Two characters drawn with the same codes need a cell each. A run's sheets made before the kit knew banks list one cell for each code, and seven poses of "one" guest were then cut in three banks. `gp theme pose banks GAME THEME` lists what it would change and, with `--write`, gives each bank its own cells (step 1). Never make a second character on the first one's cells.
- A thing the game draws inside a figure's sprite (a lever in the hand's picture) has no cell of its own. `gp theme pose part GAME THEME --sprite sprite-NAME-CODE --like CELL` says the cell it would add for the boxes the theme's cut rules hide, and with `--write` adds it. Its original is the sprite with all else cleared. APPROVE of it fits nothing into the theme: an element record takes the pick as `pose:CELL@SHA`.
- A cell made twice by mistake gets round 2 beside round 1. Nothing is lost, and it is paid twice.
- `gp theme pose drift` reads a difference after any paid call until step 8 is done. That is expected.

## Do not

- Do not approve, keep or prune without the owner's word.
- Do not remake an approved pose with this. The command refuses an approved cell. Use the editor's REMAKE.
- Do not start a second gp serve on the home.
- Do not write to the editor's `api/poses/characters/NAME` or `api/poses/CELL/line`. They write an older store than the prompt layers.
