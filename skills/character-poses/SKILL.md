---
name: character-poses
description: Make every pose of one character of a Game Printer theme and land him in the game, with gp theme pose make --look-first (one paid call a pose: the first pose is made from the original's sprite and its outline, kept as the character's look, and every other pose is made from it), gp theme pose sheet (one picture of originals over candidates for the owner to look at once), the owner's approval entered with gp theme pose approve, and a commit. Use it when asked to "do" a character, a guest, or "the next character" of a theme whose look already exists, and when the owner asks for a character's poses to be made again. It is not for starting a theme (theme-generation).
---

# A character's poses

This skill was rewritten on 2026-12-07 from the remake of Last Call's characters (Tapper), where an agent ran the recipe below on eight characters from a written brief and the owner approved them sheet by sheet. It goes from the character's cells to a commit in the games repo. GAME, THEME and NAME below are the game, the theme and the character. The examples use a made-up game `agame`, theme `alook` and character `aguest`. [docs/theme-kit.md](../../docs/theme-kit.md), "A new character's poses" and "Approvals given in words", is the reference.

## The rule

The reference rule, as gp says it (`gp_mcp::pose::REFERENCE_RULE`; `gp theme pose make`, the pose editor's GENERATE and its REMAKE refuse a call that breaks it before anything is paid):

> A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture.

- One pose of the character is his look pose. It is made first, from `@orig` and `@outline` and one sentence that says what he is. Its picture is kept as his look, and every other pose sends it as `@look` (a hint sheet: his figure, large, over swatches of his colours).
- The hint carries the character. The words of the other poses say only what the hint cannot: the eyes, the mouth, the hands, what the clothes are where the model gets them wrong. They do not describe him again.
- A pose whose figure is small in a wide frame (a guest catching or sliding a glass) gets the colours-only hint and the one sentence, or the model draws him too large and cuts his head off. gp picks this itself: a cell the sheets list in two parts or more and wider than tall. The dry run prints each pose's hint form.
- A drinking pose takes its face from the guest's other small pose, not from its own sprite. Its sprite shows the head tipped back in a few pixels, and made from those the guest came out thin, with a small jaw and moustache, in every colour of one figure (the owner, 2026-12-07: "they should all use the other pose for a face hint instead of their drinking pose face"). Make the sliding pose first, then the drinking pose alone with the sliding pose's picture as its look (step 7).
- All of his poses go in one run after the owner's yes for the cost, and the owner looks once, at the whole character on the pending page.
- One character is one colour bank. The game draws one set of sprite codes as several characters by colour bank, and each bank is another character with a name of his own. Every make command carries his `--bank K`. A character the game draws in no bank (the player's figure) has no `bank` line in his file and takes no `--bank`.
- Nothing is approved by the tool or by you. The owner picks; `gp theme pose approve` enters what they said, and `gp theme pose unapprove` enters an approval they take back.
- An approved pose is made again only on the owner's word, with `--redo`.
- A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main. Never start a gate and never propose one.
- One paid command at a time on a theme's run. Two at once left an unreadable ledger line (2026-12-07). When an agent is making poses on the run, queue corrections to it.

## What you need

- gp serve running for the home, started with `GP_GAMES_DIR` set. The paid calls and the approvals go through it. With none running the commands stop before they write. Never start a second one.
- The games checkout, named for every gp command: `export GP_GAMES_DIR=/path/to/games`. Without it gp can't tell your ROM is the game's, and a sheet draws stick figures for the originals.
- The owner's yes for the cost. Tell them the dry run's credits. On seedream5.5 the first pose is 4 credits and every other pose 5, so a character of eight poses is about 40, and corrections come on top. The dry run's own total is the figure to say.

Paths below: RUN is the home's run folder, `$GP_HOME/work/theme-runs/GAME/THEME` (`~/.gameprinter` when GP_HOME is unset). SRC is the theme's source in the games repo, `GAMES/GAME/themes/THEME-src`. The run has one store: its records, candidates' lines, ledger and prompt layers are in `SRC/pose-run`, and RUN keeps only pictures and scratch. A run made before that is moved once with `gp theme pose move GAME THEME` (a dry run first, then `--write`, then a commit in the games checkout). Every paid call leaves a line in its pose's candidates, refused and failed ones too; `gp theme pose calls GAME THEME` checks it.

## Steps

1. Find his cells and his bank.

   `gp theme pose banks GAME THEME` lists the cells that would take a colour bank and the new cells each other bank would get, and writes nothing. When it has something to do, show the list to the owner and run it again with `--write` after their yes. `gp theme pose codes` does the same for pictures a later recorded play first showed (a guest turned to watch a show).

   Every cell is in `RUN/sheets/sheets.json` with its `cell`, `label`, `pose` and its sprites. A bank's cells carry it twice: their sprites are named `sprite-NAME@K`, and their `pose` reads `KIT NAME FOR THE FIGURE, bank K: what the pose is`. For a character the theme already has, `RUN/prompts/characters/NAME.toml` says his bank, and his cells are the ones whose records name him: `grep -l 'character = "NAME"' RUN/poses/*.toml`. Count them yourself; a cell whose record swaps his words for its own (a close-up of him) is still his. `gp theme pose sheet GAME THEME --character NAME -o FILE.png`, with no cells named, draws them all.

   Name a new character by what tells him from the figure's other banks, as the theme does (Last Call names its guests by their hat). A name `RUN/prompts/characters/` already has is another character's.

2. Look at every original before you write a word.

   `gp theme pose sheet GAME THEME CELL... -o before.png` draws each cell's original on top and its current picture under it. Open the picture and read each sprite closely: the eyes (open or shut, where the pupils look), the mouth (closed or open, how many teeth), the hands, the hat, which limbs show, and what colour each piece of clothing is. A sheet made without GP_GAMES_DIR shows stick figures and tells you nothing.

3. Write the one sentence and pick the look pose.

   The sentence says what he is, his colours and his main features, and nothing about a pose. It must contain the word "cartoon": without it the finish drifts to painted. Never write the word "magenta" in your own words (the theme's layers say the background; yours say "plain background"). One that worked: "It is a cartoon space alien with bright pink-red skin: a wide head that is mostly one huge mouth with thick lips, two big round white eyes on top of its head, blue overalls with one round grey badge on the chest and bare pink-red arms."

   The look pose is a close pose, not a small wide one, with a calm face and a closed mouth where he has one.

4. Write the spec, one entry a cell.

   ```json
   {
     "Y01": {"pose": "He is calm: both eyes open, the pupils looking right, his mouth closed, just like @orig."},
     "Y03": {"pose": "Both eyes are shut: each is a closed lid drawn as one dark line, with no white and no pupil, just like @orig."},
     "B01": {"pose": "He is as small as in @orig, with plain background above his head. His arm is bent with the closed fist raised in front of his face at the right, just like @orig.",
             "extra": "The hand is closed and empty: the picture has no glass, cup, mug or any other object.", "game_draws": "glass"}
   }
   ```

   The look pose's entry may be a full pose sentence. The others say corrections only, literally, and end "just like @orig". A spec entry may name its hint form (`"hint": "figure"`, `"head"` or `"colours"`) where gp's own pick is wrong. What the remakes taught, each from a picture the owner sent back:

   - Name only what is in the picture. Nothing out of frame: where he is going, who he looks at. "Walking toward the server" came back as a room of computer servers.
   - The face words decide the face. Say the eyes and the mouth as far as you can see them, and count teeth: "one single white tooth" when the sprite shows one white block. A sprite with no white has no white of an eye and no tooth. Shut eyes are "each a closed lid drawn as one dark line, with no white and no pupil".
   - Say what the clothes are, not what they lack. The model added a red collar and a second button to a ball player whose sprite has neither; "its collar and the whole front of his chest are plain dark blue cloth" fixed it. Count buttons, dots and bands.
   - Say what a hand is. "No ring" drew a ring. "The hand is closed and empty" worked.
   - Where the game draws a thing itself (a glass in a hand), name it in `game_draws` and say in `extra` that the hand is closed and empty.
   - Leave out anything he holds from the one sentence unless every pose shows it. Name a held thing in the poses whose original shows it.
   - A back pose: "He is seen from behind: the back of his head and shoulders, with no face showing, as in @orig."
   - A small wide pose starts "He is as small as in @orig, with plain background above his head."
   - The outline lines of the face matter: when something sticks out of a cheek or jaw, say the face is one smooth line from ear to chin with nothing beside it.

5. Dry-run the whole character and tell the owner the cost.

   ```sh
   gp theme pose make agame alook --character aguest --spec poses.json --describe "It is a cartoon ..." --bank K --look-first Y01 --dry-run
   ```

   Add `--scene SCENE` for a theme of several scenes (`gp theme pose show GAME THEME CELL` of a finished pose of the same room prints its scene). A character shown in two scenes takes the scene of most of his cells on the command and `"scene": "OTHER"` in the spec entries of the rest. The dry run prints each cell's references, its hint form, its prompt's length and its credits, then the first prompt whole. It writes and sends nothing. Read its notes under "To check against each original before paying": words that point out of the picture, and how many white patches each original has (for a figure in a white shirt most patches are cloth, and the note matters only for the face). The dry run plans two parts, the look pose and the rest, and its last line says which part the problems are in. A problem in the rest does not stop the look pose, but fix it before step 7. With `--json` it gives every cell's whole prompt. Look at each pose's hint form: a figure that is small in a tall frame is not picked as small, so give it `"hint": "colours"` yourself when the full-figure hint would crowd it.

6. Make the look pose, and look at it.

   The same command with `--first-only --yes` in place of `--dry-run`. It makes the look pose alone, picks its picture and keeps it as his look. Build its sheet (`gp theme pose sheet GAME THEME Y01 -o first.png`) and check it against the sprite: his colours, the finish, nothing cut off. A wrong look pose spoils every pose after it, so make it again with better words before going on. `gp theme pose hint GAME THEME CELL -o hint.png` writes the hint sheet the other poses will be sent: check that its swatches hold his main colours. A colour missing there (a red bow tie on a figure that is mostly blue and brown) reaches the colours-only poses through their words alone, so name it in those poses. Show it to the owner first when they asked to see it.

7. Make the rest.

   The same command with `--rest-only --yes`, with the drinking pose left out of the spec. Every other pose of the spec is made from the kept look, the small wide ones with the colours-only hint and the one sentence.

   Then the drinking pose, in a spec of that cell alone, with `--look SLIDING_CELL` in place of `--look-first` so the call sends the sliding pose's own picture (the dry run shows the figure sheet it sends; the run asks for `--look-features`, the things the picture carries, such as "hat, face, moustache, build, colours"). Its words say he is the same man as in @look at the same size, with the same head, cheeks, jaw and neck and the same moustache or hair, and that only the pose differs: his head tipped back a little and his fist at his mouth, as in @orig. Keep "plain background above his head" and the empty hand. What the look draws comes with it: a sideburn that touches the moustache in the sliding pose touched it in the drinking pose too, whatever the words said. For each cell the command prints its state, the candidate's sha256, its round and its outline score. An outline score under about 0.8 on a close pose means the figure does not fill the sprite's shape: look closely. A cell that failed costs nothing; run it again in a spec of the failed cells alone. `did not pass moderation` fails the same words every time: say the pose in other words.

8. Build the whole sheet and check every pose against its original.

   ```sh
   gp theme pose sheet agame alook Y01 Y02 Y03 Y04 Y05 B01 B02 -o aguest.png
   ```

   Check that he is the same character in all of them, the teeth count, the eyes, hands empty where the game draws the glass, his head not cut off, nothing added that the sprite lacks, and details kept across poses. Make a wrong pose again in a spec of that cell alone with words that name what went wrong (`--rest-only`, and `--redo` only for an approved pose). At most two correcting remakes a pose; after that, show it and say what is wrong. `--all` on the sheet gives a column for every candidate.

   A pose that is right but for one place (a hand, an eye) is not made again whole: `gp theme pose edit GAME THEME CELL --box X,Y,W,H --words "..."` changes that region alone and keeps the result as a new round (docs/theme-kit.md, "One region of a pose"). Check the region with `--preview FILE --dry-run` first, and say the words by the picture's sides, not the figure's own left and right. When the owner names a hand or a side, show them the region tinted before paying: two calls of the first trial were spent on which hand was meant.

   A pose that is right but for one place (a hand, an eye) is not made again whole: `gp theme pose edit GAME THEME CELL --box X,Y,W,H --words "..."` changes that region alone and keeps the result as a new round (docs/theme-kit.md, "One region of a pose"). Check the region with `--preview FILE --dry-run` first, and say the words by the picture's sides, not the figure's own left and right. When the owner names a hand or a side, show them the region tinted before paying: two calls of the first trial were spent on which hand was meant.

9. Show the owner the poses and say what you could not fix.

   Point them at the pending page, `screen.html?page=pending&look=THEME` under gp serve's page for the game (PENDING in its header). It shows every pose that waits with its original, each round by its label (`Y03 R2`), the approved picture beside a remake and the character's approved poses, the newest group on top, and it fills by itself, so do not open sheet files for them. `gp theme pending GAME THEME` lists the same with each candidate's sha256. In chat, list by label anything that still differs from the sprite, and say these are your words about the pictures, not theirs. They may approve on the page itself (APPROVE under a round: the picture is fitted into the theme there and then, and kept as their verdict), approve the whole character or name the labels in chat, or send corrections. Keep a verdict given in chat with `gp theme pending say GAME THEME --approved CELL=SHAPREFIX --words "THEIR WORDS"` or `--sent-back CELL "THEIR WORDS"`, so page and chat are one record. When they keep an approved pose over a round made since ("keep what is approved"), the page's KEEP APPROVED does it, or `gp theme pending say GAME THEME --keep-approved CELL --words "THEIR WORDS"` from chat; it approves nothing and turns those rounds down. A correction is a remake of the cells they named (step 8's form); its new round appears on the page by itself.

10. Read the verdicts, enter what was said in chat, land and commit.

    `gp theme pending GAME THEME --verdicts` lists what waits on you: approved on the page and not landed yet, approved in chat and not entered yet, and sent back with the owner's words and no newer round. A page approval of a linked run is a commit of the games checkout already, made by the approval itself; for a run not linked its card's patch is listed with it: in the games checkout `git apply --index` the newest patch listed (it holds the theme's earlier cards) and commit; the approve command below would leave such a pose as it is and land nothing. Enter a chat approval with the command below. Either way the commit message names whose word it was and where it was given (on the pending page, or in chat).

    ```sh
    gp theme pose approve agame alook Y01 Y02 Y03=4c1f9a2e --dry-run
    gp theme pose approve agame alook Y01 Y02 Y03=4c1f9a2e --land --commit "alook: aguest's poses Y01 to Y03, approved by the owner on DATE (Y01, Y02 on the pending page; Y03 in chat)"
    ```

    `CELL` takes its newest candidate and `CELL=SHAPREFIX` the one the prefix names. Name only cells the owner approved, with the candidate they saw: when a pose was remade after they looked, their word does not cover the new picture. Each approval pastes the picture into the theme, fits it and records the pick; `--land --commit` applies the patch that carries them in the games checkout and commits there. Nothing is pushed: run the push command it prints. For a new character, also do what SRC/README.md asks under "A new character" when it has such a section.

    When the owner takes an approval back ("put the old one back", "not that one after all"), enter it with their words:

    ```sh
    gp theme pose unapprove agame alook Y02 --why "THEIR WORDS" --dry-run
    gp theme pose unapprove agame alook Y02 --why "THEIR WORDS" --land --commit "alook: Y02's approval taken off by the owner on DATE: THEIR WORDS"
    ```

    It sets the record to not approved and keeps everything else of it (the picture, the prompt and recipe that made it, its candidates), keeps the verdict for the pending page, which shows the picture sent back with their words and no APPROVE, and with `--land --commit` commits the source's record by path. It changes no picture of the theme: read its output, which names every art.txt line that draws the pose and warns for each that still draws the picture taken off, and change those lines to what the owner chose, by hand, in a commit of its own. A pose being made now (a paid make in flight) is refused; wait for it.

11. Tell the owner it is in, the commit, what it cost, and the credits left.

## Making a character again

On the owner's word only. The same steps with `--redo` on the make commands. With it, `--look-first CELL` clears what a remake trips on: his kept look, his look features, the look other poses' own references take from CELL, and any extra reference a pose kept from older work (`@face`, `@own`, `@pose_X`). The plan says under each cell what it takes off. A pose may also keep its own wording of one of the theme's layers from old hand work; the plan names those too, and `--drop-replaced` takes them off so the theme's own words apply. Leave them where the wording is the point (a close-up that says the character in its own sentence). Without `--redo` an approved pose refuses the run. An approved pose that is made again keeps its history and the theme's picture until the owner approves another.

To change one detail on every pose (a collar, a tooth), fix the look pose first and get the owner's word on it, then make the others again from it. A remake of the look pose alone, after the others exist, is refused while they take their look from it; `--look-first CELL --first-only --redo` clears that.

Leave the same guest in his other colour banks alone unless the owner asks: Last Call plans those as recolours with no paid call (GitHub issue 169).

## For an agent given several characters

One character after another, one paid command at a time. After each character is made, his poses are on the pending page by themselves: open no sheet for the owner. Write down his cells, credits and what is still wrong, and go on to the next without waiting. Never approve, commit, fit or land. Report each cell's newest candidate sha256 and outline score, so the one who enters the approvals names the pictures the owner saw.

## What went wrong before, and what to do

- A character's poses drifted apart when each was made from words alone (2026-12-03 to 2026-12-05). The look pose and its hint ended that; do not go back to long descriptions.
- A full-figure hint on a small wide pose came back with the figure too large and the head cut. The colours-only hint with the one sentence fixed it.
- A drinking pose made with the colours-only hint, and then with the head sheet of the look, came back thin three times on one guest. The sliding pose's own picture as its look fixed it on six guests (2026-12-07).
- The look pose passes its mistakes on. A red collar on one pose's look went into seven poses and all were made again.
- The originals of one character were three different people when each was cut in the bank the game showed its code in most. A pose is cut in its character's bank: always pass `--bank`.
- A pose fitted with no bank replaced the picture in every bank (GitHub issue 137). The commands refuse such a pose until a bank is said.
- A shared part (a drinking arm another character's pose also draws) stays the other character's. Tell the owner.

## Do not

- Do not approve, keep or prune without the owner's word, and do not enter an approval for a picture they did not see.
- Do not make an approved pose again without the owner's word.
- Do not run two paid commands at once on one theme's run.
- Do not start a second gp serve on the home, and do not start a gate.
- Do not edit `RUN/prompts/characters/NAME.toml`, `RUN/poses/CELL.toml` or call the editor's routes by hand for what the commands above do.
