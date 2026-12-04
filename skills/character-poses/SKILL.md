---
name: character-poses
description: Make every pose of one new character of a Game Printer theme from scratch, with gp theme pose make (one paid call a pose that sends the original's sprite and its outline, and for every pose after the first the first pose as the look, with words from the theme's prompt layers) and gp theme pose sheet (one picture of originals over candidates for the owner's picks). Use it when asked to "do" a character, a guest, or "the next character" of a theme whose look already exists. It is not for starting a theme (theme-generation) and not for remaking an approved pose.
---

# A character's poses from scratch

This skill was written from two real runs on 2026-12-03 of one character of seven poses. Those runs used two scripts over the pose editor's routes. `gp theme pose make` and `gp theme pose sheet` do what the scripts did. GAME, THEME and NAME below are the game, the theme and the character. The examples use a made-up game `agame`, theme `alook` and character `aguest`, with cells `Y01` to `Y07`. [docs/theme-kit.md](../../../docs/theme-kit.md), "A new character's poses", is the reference.

## The rule

- The first pose of the character sends `@orig` and `@outline`. Pick a plain one-picture pose with the clearest original.
- Every other pose sends `@orig`, `@outline` and the first pose as `@look`: `--look FIRSTCELL`. With nothing picked on the first pose, the look sent is its newest candidate, so settle the first pose before you make the rest.
- Give the character his look features with `--look-features`, a short list such as "hat, face, colours". They fill the theme's look sentence and are sent only with a look.
- One character is one colour bank. The game draws one set of sprite codes as several characters by colour bank, so look at every bank first (step 1) and pick the character's. Say it once with `--bank K` and it is kept for him: his originals, his calls and his fits are all in that bank. With no bank said, a pose of several banks is refused at make, at GENERATE and at APPROVE. A fit with no bank puts the new picture in every bank, and other things drawn with the same codes break.
- Nothing is approved by the tool. This skill ends at a sheet, and the owner picks.

The rule was proved both ways. With `@orig` alone every pose came back usable, but each in its own finish, and the poses whose original is in another palette took the wrong clothes. With the outline and the look all seven read as one character in one finish.

## What you need

- gp serve running for the home. The paid calls are made by that gp serve through the pose editor's GENERATE. With none running, `gp theme pose make` stops before it writes.
- The game's and the theme's names, and the character's cells. The run's `sheets/sheets.json` lists every cell with its `label` and `pose`, and a character's cells share the kit's name for him in `pose`. `gp theme pose show GAME THEME CELL` prints one pose.
- A person's yes for the cost. A dry run needs none. A paid run from an agent goes through gp_run, which shows the person a card with the dry run's cost.

## Steps

1. Check that the character has cells of his own. Run `gp theme pose banks GAME THEME` through gp_run: it lists the cells that would take a colour bank and the new cells each other bank would get, and writes nothing. When it has something to do, show the list to the owner and run it again with `--write` after his yes. A cell that is there keeps its name and its work, and a new cell's name says its bank ("first guest, bank 1"). A cell whose pictures are named `sprite-NAME@K` is that bank's and needs no `--bank`.

   Look at the originals before you write a word, in every colour bank: `gp theme pose sheet GAME THEME CELL... --banks -o FILE.png` through gp_run draws each cell once for each bank the board shows it in, under `BANK K`. Each bank is another character. Pick the one you were asked for and note its K. Check that every cell of the character is shown in that bank. `gp theme pose sheet GAME THEME CELL... -o FILE.png` through gp_run shows each cell's original before any call on it: a pose never made gets its original cut and kept, and the pose editor shows it too. When that fails the command says why. `gp theme look piece --game GAME sprite-NAME@0,0 -o FILE.png` cuts one sprite by hand. The sprite names are in `sheets/sheets.json`, under the cell's `pictures` or `parts`. The grid image `sheets/sheet-NN.png` is a stick figure and tells you nothing.

2. Write the character's words: what he is, his features and colours, in one or two sentences, with nothing about a pose. They go to the command as `--describe "He is ..."` and are saved as the layer `character:NAME`. A character the theme keeps already needs no `--describe`.

3. Write one pose sentence for each cell from what its original shows: `Pose and expression, as in @orig: ...`. Keep it to the pose and the face. For a pose where the game draws a thing itself (a mug in a hand), name the thing in `game_draws`, say in `extra` that the fist is closed and empty, and leave `off` out.

4. Put the first pose in one spec file and the rest in another, both JSON, and dry-run each:

   ```json
   {
     "Y02": {"pose": "Pose and expression, as in @orig: he walks in, looking ahead."},
     "Y05": {"pose": "Pose and expression, as in @orig: he lifts his arm to drink.",
             "extra": "His fist is closed and empty.", "game_draws": "mug"}
   }
   ```

   ```sh
   gp theme pose make agame alook --character aguest --describe "He is ..." --look-features "hat, face, colours" --spec first.json --dry-run
   ```

   The dry run prints each cell's references, its prompt's length against the model's limit, its credits, and the first cell's whole prompt. It writes nothing and sends nothing. Read the prompt in full: it is what the call sends. A theme with several scenes needs `--scene NAME`, or `"scene"` in a cell.

   The dry run also refuses a pose whose first picture the board shows in several colour banks when nothing says which bank is the character's, and it names the banks. Give the bank you picked in step 1 as `--bank K` on the first run; cells that say their bank themselves need none, and a `--bank` that differs from theirs is refused. The plan then says `fitted under colour bank K` on each such cell.

5. Make the first pose alone: the same command without `--dry-run`, with the spec that holds only that cell and no `--look`. Look at it beside its original and beside a finished character of the theme (step 7 builds the picture). If the words or the finish are wrong, fix `--describe` and make it again now, since every later call copies this picture's look.

6. Make the rest with the first pose as their look:

   ```sh
   gp theme pose make agame alook --character aguest --spec rest.json --look Y01
   ```

   Four are made at a time. For each cell the command prints its state, the new candidate's sha256, its round and its outline score. The whole run is refused before anything is paid when a cell is approved, is being made, names a reference it does not send, has a prompt over the limit, or would send references that are not exactly the rule's. `--look` may not name a cell of the spec.

7. Build the sheet and look at it:

   ```sh
   gp theme pose sheet agame alook Y01 Y02 Y03 Y04 Y05 Y06 Y07 -o poses.png
   ```

   Each column has the original on top, the newest candidate under it, and the candidate at the game's size under both. Check each pose against its original for the same pose and limbs, the character's colours, and nothing drawn that the game draws. `--all` gives a column for every candidate.

8. Fit each cell into the theme's working copy, so the game page shows it: `gp theme fit GAMEPATH --sheets RUN/sheets --large -o THEMECOPY --only CELL` through gp_run, with `--bank K` when the pose goes under a colour bank. Copy the command from the last lines `gp theme pose make` printed: they have the run's paths and the bank. Never drop the `--bank`. Work in the theme itself. Do not make a preview theme.

9. Carry the paid calls into the theme's source: `gp theme pose land GAME THEME --write`, then land its patch through the model gate. Candidates and unapproved records stay in gp's home. The ledger, the plan and the new layers go to the repo.

10. Show the owner the sheet. They pick in the pose editor, or tell you which. An approval fits the picture, writes the record and raises a card that lands the record in the games repo. The proving runs approved nothing.

## What went wrong in the proving runs, and what to do

- Some originals come out in other colours than the character's. Three of seven did: a blue hat where his is green. The piece shows the sprite in one palette of the game's. With the original alone the words carried the right colours for the hat, and the clothes drifted. The look picture fixed this in the second run.
- A several-part pose's original can be a strange crop. A drinking pose was, and its first call came back distorted. With the look it came back sane, and it is still the weakest. Expect to remake such a pose.
- Seven poses were fitted with no `--bank`. The board shows their sprite codes in three colour banks, so the plain fit replaced the picture in every bank and turned the code's `#+ recolor` lines into `# fit-cut` notes. A later room's barrels and tap, drawn with the same codes, came out wrong. Fitted again with the character's bank, the theme gained one `pic NAME@K` line a pose and nothing else changed. The command and APPROVE now refuse such a pose until a bank is said (GitHub issue 137).
- The seven originals of one character were three different people. gp cut each pose's original in the bank the game showed that code in most, which was not the same bank for every pose, so the words of one character fought the colours of three and 21 paid calls were not usable as a set. A pose is now cut in its character's bank. A pose that already has candidates keeps the original they were made from, and the command says so: its next call still sends the piece in the character's bank.
- Two characters drawn with the same codes need a cell each. A run's sheets made before the kit knew banks list one cell for each code, and seven poses of "one" guest were then cut in three banks. `gp theme pose banks GAME THEME` lists what it would change and, with `--write`, gives each bank its own cells (step 1). Never make a second character on the first one's cells.
- A thing the game draws inside a figure's sprite (a lever in the hand's picture) has no cell of its own. `gp theme pose part GAME THEME --sprite sprite-NAME-CODE --like CELL` says the cell it would add for the boxes the theme's cut rules hide, and with `--write` adds it. Its original is the sprite with all else cleared. APPROVE of it fits nothing into the theme: an element record takes the pick as `pose:CELL@SHA`.
- A cell made twice by mistake gets round 2 beside round 1. Nothing is lost, and it is paid twice. Keep the first pose out of the second spec.
- `gp theme pose drift` reads a difference after any paid call until step 9 is done. That is expected.

## Do not

- Do not approve, keep or prune without the owner's word.
- Do not remake an approved pose with this. The command refuses an approved cell. Use the editor's REMAKE.
- Do not start a second gp serve on the home.
- Do not write to the editor's `api/poses/characters/NAME` or `api/poses/CELL/line`. They write an older store than the prompt layers.
