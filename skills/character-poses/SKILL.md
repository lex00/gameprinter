---
name: character-poses
description: Make every pose of one new character of a Game Printer theme from scratch and land him in the game, with gp theme pose make (one paid call a pose that sends the original's sprite and its outline and nothing else, with words from the theme's prompt layers), gp theme pose sheet (one picture of originals over candidates for the owner's picks), the owner's approval, gp theme pose land and a commit. Use it when asked to "do" a character, a guest, or "the next character" of a theme whose look already exists. It is not for starting a theme (theme-generation) and not for remaking an approved pose.
---

# A character's poses from scratch

This skill was written from real runs on 2026-12-03 and 2026-12-04, the last by an agent with nothing but this skill. It goes from the character's cells to a commit in the games repo. GAME, THEME and NAME below are the game, the theme and the character. The examples use a made-up game `agame`, theme `alook` and character `aguest`, with cells `Y01` to `Y07`. [docs/theme-kit.md](../../docs/theme-kit.md), "A new character's poses", is the reference.

## The rule

- Every pose sends `@orig` and `@outline` and nothing else. The original and its silhouette do the work, and the model does the rest.
- What keeps his poses one character is his words, `--describe`. When his poses drift apart (eyes, colours, clothes), fix the words and make the drifting poses again. Compare his features, the eyes above all, with the theme's finished characters before you write them (step 2).
- A reference picture (`--look CELL`) is only for a pose that needs one, and only when the owner asks. Never give one by default, never send one "to match the first pose", and never ask the owner whether to send one. The owner's words, 2026-12-04: "references are only when required, otherwise we let the model do the work".
- All of his poses go in one run, after the owner's yes for the cost.
- One character is one colour bank. The game draws one set of sprite codes as several characters by colour bank, and each bank is another character with a name of his own (Last Call's guests in one guest's codes: greyhat in bank 1, bluehat in bank 3, rusthat in bank 0). A character the theme already has in another bank is not this one: give this one a new name and his own `--describe`.
- Nothing is approved by the tool. The owner picks; you approve only the pictures they name, or all of them when they say so ("put them in").
- A commit lands it. No gate: never start one and never propose one.

The approved recipes of older poses (the bartender's, the cowboy's) name look pictures. That is not how poses are made now: do not argue from those records.

## What you need

- gp serve running for the home, started with `GP_GAMES_DIR` set as below (it moves itself onto each newly published gp, and its own environment goes with it). The paid calls are made by that gp serve through the pose editor's GENERATE. With none running, `gp theme pose make` stops before it writes. Never start a second one.
- The games checkout, named for every gp command: `export GP_GAMES_DIR=/path/to/games` (the folder gp serve was given as `--games`). Without it gp can't tell your ROM is the game's: `--banks` says there is no ROM, and a plain sheet draws stick figures for the originals and exits as if all were well.
- Run gp itself (`gp ...`, or `./target/fastdev/gp` in a gameprinter checkout). There is no other way in.
- The owner's yes for the cost: tell them the dry run's credits. seedream5.5 charges a credit for each reference picture on top of its 2, so a pose with @orig and @outline is 4; the dry run counts them. A dry run needs none.

Paths below: RUN is the home's run folder, `$GP_HOME/work/theme-runs/GAME/THEME` (`~/.gameprinter` when GP_HOME is unset). COPY is the page's copy of the theme, `$GP_HOME/work/themes/THEME`. SRC is the theme's source in the games repo, `GAMES/GAME/themes/THEME-src`, and THEMEDIR the theme itself, `GAMES/GAME/themes/THEME/theme`.

## Steps

1. Find his cells and his bank.

   `gp theme pose banks GAME THEME` lists the cells that would take a colour bank and the new cells each other bank would get, and writes nothing. When it has something to do, show the list to the owner and run it again with `--write` after their yes. A cell that is there keeps its name and its work.

   Every cell is in `RUN/sheets/sheets.json` with its `cell`, `label`, `pose` and its sprites, under `pictures` (one sprite) or `parts` (a pose drawn with several: a drink). A bank's cells carry it twice: their sprites are named `sprite-NAME@K`, and their `pose` reads `KIT NAME FOR THE FIGURE, bank K: what the pose is`. Find the figure you were asked for by words of that kit name ("old long-nosed man"), then keep his bank's:

   ```sh
   python3 -c "import json,sys; [print(c['cell'], c['pose'][:90], (c.get('pictures') or c.get('parts') or [])[:1]) for s in json.load(open(sys.argv[1]))['sheets'] for c in s['cells'] if sys.argv[2] in c['pose'] and ', bank '+sys.argv[3]+':' in c['pose']]" RUN/sheets/sheets.json "old long-nosed" 1
   ```

   The words after the colon may be another bank's character's, copied over. Leave sheets.json as it is: his own words go in the spec (steps 2 and 3).

   Name him by what tells him from the figure's other banks, as the theme does (Last Call names its guests by their hat: greyhat, bluehat, rusthat). A name the theme's `RUN/prompts/characters/` already has is another character's: pick another word (navyhat, scarlethat).

   Look at the originals in every bank before you write a word: `gp theme pose sheet GAME THEME CELL... --banks -o FILE.png` draws each cell once for each bank the board shows it in, under `BANK K`. A cell named `@K` is drawn in its own bank only. Pick the bank you were asked for and check that every cell of his is in it. `gp theme pose sheet GAME THEME CELL... -o FILE.png` shows each cell's original as the pose editor does. The grid image `sheets/sheet-NN.png` is a stick figure and tells you nothing; so is a sheet made without GP_GAMES_DIR.

2. Write his words: what he is, his features and colours, in one or two sentences, with nothing about a pose. Leave out anything he holds (a racket, a ball, a bat): the words go into every pose's prompt, and the model then draws the thing into his drinking and catching poses too, where the game draws the glass, whatever the cell's own words say (three sports guests of Last Call's second room, 2026-12-04). Name a held thing in the pose sentences of the cells whose original shows it. They go to the command as `--describe "He is ..."` and are saved as the layer `character:NAME`. Read the theme's layers first, in `RUN/prompts/`: `theme.toml` (the finish every pose shares), `scenes/*.toml` and `characters/*.toml` (the finished characters' words, to match their way of naming eyes, skin and clothes). `gp theme pose sheet GAME THEME --character OTHER -o FILE.png`, with no cells named, shows a finished character's poses (with cells named it shows those cells).

3. Write one pose sentence for each cell from what its original shows: `Pose and expression, as in @orig: ...`. Keep it to the pose and the face. Three things decide whether the pose comes back right (the research on GitHub issue 220):

   - Name only what is in the picture: the figure, which way it faces, where its limbs are, its face. Nothing out of frame: where it is going, who it looks at, what it reacts to. Last Call's guests walked "toward the server", the bartender, and a guest came back four times as a small figure in a room of computer servers. Say "walking, seen from the side facing right". The owner, 2026-12-06: "our sentence should not be referencing things out of frame".
   - The face words decide the face. On a 32-pixel face the model draws what the sentence says, right or wrong: a mouth the sentence called closed came back open in 2 of 24 pictures, and in 9 of 9 once the one clause said open. Agents misread these faces, mouths most. Zoom each original and say the eyes (open or shut, where the pupils look) and the mouth (open or closed, teeth, tongue) only as far as you can see them. Two things the colours tell you: a sprite with no white anywhere has no white of an eye and no tooth, and a dark patch inside the mouth's line is an open mouth.
   - Ask the owner once, before the paid run: show the sheet of originals (step 1) with your face words listed by cell, and ask whether the eyes and mouths are right. One question a character costs less than a remake. For a pose where the game draws a thing itself (a mug in a hand), name the thing in `game_draws` and say in `extra` that the fist is closed and empty. Leave `off` out everywhere: the scene's lines are what every pose of the scene sends.
   - Read the dry run's notes (step 4, under "To check against each original before paying"): it names words that point out of the picture, and says how many white patches each original has and where, or that it has no white pen, so no eye's white and no tooth. Make each sentence agree with them. Whether a mouth is open no rule reads; that is the owner's to say.

4. Put every pose of his in one spec file, JSON, and dry-run it:

   ```json
   {
     "Y02": {"pose": "Pose and expression, as in @orig: he walks in, looking ahead."},
     "Y05": {"pose": "Pose and expression, as in @orig: he lifts his arm to drink.",
             "extra": "His fist is closed and empty.", "game_draws": "mug"}
   }
   ```

   ```sh
   gp theme pose make agame alook --character aguest --describe "He is ..." --spec poses.json --bank K --scene SCENE --dry-run
   ```

   SCENE is where the game shows him: one of `RUN/prompts/scenes/*.toml`, the one the theme's finished poses of the same room name (`gp theme pose show GAME THEME CELL` of one of them prints its scene; a cell with no record yet has none to show). Scenes are kinds of view, not rooms (Last Call's are room, close-up and behind-counter): a guest at a bar is `room` in every room, so a room with no finished pose yet takes the scene of another room's guests. A theme of one scene needs no `--scene`.

   The dry run prints each cell's references, its prompt's length against the model's limit and its credits, then the first cell's whole prompt. It writes nothing and sends nothing. Read the prompt in full: it is what the call sends. Check that every cell says `sends orig, outline` and nothing more. It prints `would keep colour bank K for NAME` when it saves his bank. A `--bank` that differs from a cell's own `@K` is refused.

5. Make the poses: the same command without `--dry-run`, with `--yes`, after the owner's yes for the cost. Four are made at a time. For each cell the command prints its state, the new candidate's sha256, its round and its outline score. A cell `failed` with no reason ("the call ended and added no candidate") failed in gp serve: its reason is in gp serve's own output, the terminal or log it was started in. A failed call costs nothing (its ledger line `ended` says `"credits":0`). Run again only the cells that failed, in a spec of those cells alone with the same flags (`--character`, `--describe`, `--bank`, `--scene`): a cell that was made gets a second round if it is in the spec again. `INPUT_PREPROCESSING.SAFETY.TEXT ... did not pass moderation` fails the same words every time: say the pose in other words (Last Call's thin man: a wince and a shout passed once reworded). `no lifted files` there means gp serve can't find the games checkout: it needs `GP_GAMES_DIR` in its own environment, set when it was started. The whole run is refused before anything is paid when a cell is approved, is being made, names a reference it does not send, has a prompt over the limit, or would send references that are not exactly the rule's.

6. Build the sheet and look at it:

   ```sh
   gp theme pose sheet agame alook Y01 Y02 Y03 Y04 Y05 Y06 Y07 -o poses.png
   ```

   Each column has the original on top, the newest candidate under it, and the candidate at the game's size under both. Check each pose against its original for the same pose and limbs, his colours, his features, and nothing drawn that the game draws. `--all` gives a column for every candidate. A pose that is wrong (a blob on his face, another finish): make that cell again once, with words that name what went wrong, in a spec of that cell alone. It gets round 2 beside round 1. Show the owner both rounds (`--all`) and let them pick, unless they said to approve the newest; then approve it and name the round that was closer in your report. A round that fixes one thing and drifts in another is theirs to weigh (Last Call's dark-skinned old man: round 1's nose was pink, round 2's the right brown and a darker finish; the owner took round 2).

7. Fit his newest candidates into COPY, so the game page shows them, with the command `gp theme pose make` printed last, every cell in one `--only` as a comma list (`gp theme fit GAMEPATH --sheets RUN/sheets --large -o COPY --only CELL,CELL,...`). It says `--bank K` when the cells don't say their bank. A cell whose sprites are named `@K` (step 1's finder prints them) fits under its own bank with no `--bank`, so a character of such cells gets a printed fit with none, and that is right: his pictures come out as `ART-bankK.png` with a `pic NAME@K` line. The warning about a fit with no bank (below) is about cells that don't name one. Work in COPY: no preview theme. Read the fit's warnings: a cell at well under its original's outline (`68% of the original's outline`) may have fitted a blank grid cell; look at its picture in COPY before you go on.

   Then `grep -n 'shares it' COPY/theme/made-from.txt`: a line `kept PICTURE (CELL's; YOURCELL shares it)` is a part his pose shares with another pose, and the game draws the other's picture for it. Another character's (a drinking arm in the scowler's orange sleeve) is for the owner to know; one of his own (two poses with one body) is how the game draws him. The `pictures to make again` list and `make-again.json` are the theme's older cells, not his: leave them.

8. Show the owner the sheet and the game page (`http://127.0.0.1:PORT/mechanic/GAME/?look=THEME`). They pick in the pose editor, or tell you which, or say to put them all in. To approve a picture they named you need its whole sha256; the make prints only its first 12 characters, and each candidate is `RUN/poses/CELL/SHA.png` (`ls -t RUN/poses/CELL/` lists the newest first; `original.png` is not one):

   ```sh
   curl -s -X POST "http://127.0.0.1:PORT/mechanic/GAME/api/poses/CELL/approve?look=THEME" -H 'content-type: application/json' -d '{"sha256":"SHA"}'
   ```

   The reply has `"approved":true`; `{"error":"CELL has no such candidate"}` means the sha256 is not whole or not that cell's. An approval fits the picked picture into COPY again and writes the record in RUN. Each approval also raises a card that runs on its own; it may fail at `ready` while your checkout has changes, and that is fine: step 9 lands it.

9. Land him in the games repo with a commit:

   - `gp theme pose land GAME THEME --write` writes a patch of the run (his approved records with their pictures as `kept/SHA.png`, the ledger, the plan, the new layers) and prints two git commands. Run them in order: `git apply --index`, then `git commit`. Or run the apply alone and commit everything at the end.
   - Bring the theme's pictures: `rsync -rc --out-format=%n COPY/theme/ THEMEDIR/` lists every file it copies. They should be his pictures, `art.txt`, `made-from.txt` and `frame-checks.txt`. A picture of another code is his too when `made-from.txt` names one of his cells beside it (a legend picture his pose's cell also fits). A picture several characters' lines draw (one `#+ with` line naming bodies of several banks) is theirs as much as his: leave it out and tell the owner. Anything else in that list is someone's unlanded work: stop and ask the owner.
   - Do what the theme's source asks of a new character: SRC/README.md, its section "A new character" when it has one (Last Call's guests need their beer made).
   - `git add` those and commit, saying who he is, his cells and bank, and the owner's words.
   - `gp theme pose land GAME THEME` then says `nothing to carry`, unless someone else is working in the same run (the owner remaking a pose in the editor): what it lists then is theirs, and their approvals land by their own cards.

10. Tell the owner it is in, what the commit is, and anything they should look at in the game (a shared part, a weak pose).

## What went wrong in the runs, and what to do

- Some originals came out in other colours than the character's: a blue hat where his is green. That was the colour-bank cut, now fixed: each pose is cut in its character's bank. Words that name his colours keep the clothes right.
- A several-part pose's original can be a strange crop. A drinking pose was, and it is the weakest. Expect to remake such a pose, with better words for it.
- Six poses of a guest were made with the first pose as `@look`, against the owner's rule, and were made again with `@orig` and `@outline` alone (2026-12-04). Every outline score rose; the drinking pose's went from 0.81 to 0.89.
- Seven poses were fitted with no `--bank` while their cells named no bank. The plain fit replaced the picture in every bank, and a later room's barrels and tap, drawn with the same codes, came out wrong. The command and APPROVE now refuse such a pose until a bank is said (GitHub issue 137).
- The seven originals of one character were three different people, cut each in the bank the game showed its code in most. A pose is now cut in its character's bank, and `gp theme pose banks GAME THEME --write` gives each bank its own cells. Never make a second character on the first one's cells.
- A burp pose came back in a flatter finish with a black blob on his nose (the owner: 'a strange object sticking out of his face'). Made again with words that said his nose is skin-coloured with nothing on it, it matched the rest.
- An old man's drinking arm (customer 23 and 24) is another character's in its bank: the curly-haired woman's in bank 0, the scowler's in bank 1. The fit keeps theirs, so he drinks with their arm. Say so to the owner (step 7).
- A thing the game draws inside a figure's sprite (a lever in the hand's picture) has no cell of its own. `gp theme pose part GAME THEME --sprite sprite-NAME-CODE --like CELL` says the cell it would add, and with `--write` adds it. APPROVE of it fits nothing into the theme: an element record takes the pick as `pose:CELL@SHA`.
- `gp theme pose drift` reads a difference after any paid call until step 9 is done. That is expected.

## Do not

- Do not approve, keep or prune without the owner's word.
- Do not remake an approved pose with this. The command refuses an approved cell. Use the editor's REMAKE.
- Do not start a second gp serve on the home, and do not start a gate.
- Do not write to the editor's `api/poses/characters/NAME` or `api/poses/CELL/line`. They write an older store than the prompt layers.
