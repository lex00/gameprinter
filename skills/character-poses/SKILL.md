---
name: character-poses
description: Make every pose of one character (an actor) of a Game Printer theme and land him in the game, over gp's MCP tools alone - actor_make (one paid call a pose, a dry run first; the look pose is made from the original's sprite and its outline and kept as the character's look, and every other pose is made from it), actor_sheet and picture_show and candidate_show (the pictures as images: originals over candidates, and each pose as the game draws it), picture_edit for one region, candidate_propose for the owner's review, candidate_review to enter their answer, and a commit. Use it when asked to "do" a character, a guest, or "the next character" of a theme whose look already exists, and when the owner asks for a character's poses to be made again. It is not for starting a theme (theme-generation).
---

# A character's poses

This skill was rewritten on 2026-12-07 from the remake of a ported game's characters, where an agent ran the recipe below on eight characters from a written brief and the owner approved them sheet by sheet, and again on 2026-12-18 so that every step is a call of gp's MCP tools (GitHub issue 182). It goes from the character's cells to a commit in the games repo. GAME, THEME and NAME below are the game, the theme and the character (the actor). The examples use a made-up game `agame`, theme `alook` and character `aguest`. [docs/theme-kit.md](../../docs/theme-kit.md), "A new character's poses" and "Approvals given in words", is the reference, and [docs/mcp.md](../../docs/mcp.md) lists the tools.

Every step is a tool call: a named tool (`actor_make`, `actor_sheet`, `picture_show`, `candidate_show`, `picture_edit`, `candidate_propose`, `candidate_review`, `picture_approve`), or `gp_run` with a command's words and its arguments as JSON. The picture tools return the pictures as images, the same ones the pose workspace's stage draws (the original, the picked candidate, and the candidate as the game draws it), so you and the owner judge the same thing. Read no PNG or JSON file of the run yourself.

## The rule

The reference rule, as gp says it (`gp_mcp::pose::REFERENCE_RULE`; `actor_make`, `picture_edit`, the pose editor's GENERATE and its REMAKE refuse a call that breaks it before anything is paid):

> A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture.

- One pose of the character is his look pose. It is made first, from `@orig` and `@outline` and one sentence that says what he is. Its picture is kept as his look, and every other pose sends it as `@look` (a hint sheet: his figure, large, over swatches of his colours).
- The hint carries the character. The words of the other poses say only what the hint cannot: the eyes, the mouth, the hands, what the clothes are where the model gets them wrong. They do not describe him again.
- A pose whose figure is small in a wide frame (a guest catching or sliding a glass) gets the colours-only hint and the one sentence, or the model draws him too large and cuts his head off. gp picks this itself: a cell the sheets list in two parts or more and wider than tall. The dry run gives each pose's hint form.
- A drinking pose takes its face from the guest's other small pose, not from its own sprite. Its sprite shows the head tipped back in a few pixels, and made from those the guest came out thin, with a small jaw and moustache, in every colour of one figure (the owner, 2026-12-07: "they should all use the other pose for a face hint instead of their drinking pose face"). Make the sliding pose first, then the drinking pose alone with the sliding pose's picture as its look (step 7).
- All of his poses go in one run after the owner's yes for the cost, and the owner looks once, at the whole character on the pending page.
- One character is one colour bank. The game draws one set of sprite codes as several characters by colour bank, and each bank is another character with a name of his own. Every `actor_make` call carries his `bank`. A character the game draws in no bank (the player's figure) has no bank and takes none.
- Nothing is approved by the tool or by you. You propose (`candidate_propose`); the owner answers Approve, Request changes with a note, or Reject; `candidate_review` enters what they said in chat.
- An approved pose is made again only on the owner's word, with `redo`.
- gp snaps every new candidate to the theme's palette and pixel grid when the theme sets them (`palette`, `pixel_scale` in THEME-src/theme.toml; an actor may set a narrower `palette`), and keeps the model's raw output; `candidate_show` gives both.
- A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main.
- One paid call at a time on a theme's run. Two at once left an unreadable ledger line (2026-12-07). When an agent is making poses on the run, queue corrections to it.

## What you need

- gp serve running for the home, started with `GP_GAMES_DIR` set. The paid calls and the approvals go through it. With none running the calls stop before they write. Never start a second one.
- The games checkout, which gp serve and the MCP server find (`GP_GAMES_DIR`). Without it gp can't tell your ROM is the game's, and a sheet draws stick figures for the originals.
- The owner's yes for the cost. `actor_make` with `dry_run` false asks it on their page as a card with the cost; tell them the dry run's credits too. On seedream5.5 the first pose is 4 credits and every other pose 5, so a character of eight poses is about 40, and corrections come on top. The dry run's own total is the figure to say.

The run has one store: its records, candidates' lines, ledger and prompt layers are in the theme's source (GAMES/GAME/themes/THEME-src/pose-run), and the home keeps only pictures and scratch. A run made before that is moved once with `gp_run` `theme pose move` (`{"game", "theme"}`, then with `"write": true`, then a commit in the games checkout). Every paid call leaves a line in its pose's candidates, refused and failed ones too; `gp_run` `theme pose calls` checks it.

## Steps

1. Find his cells and his bank.

   `gp_run` `theme pose banks` with `{"game": "agame", "theme": "alook"}` lists the cells that would take a colour bank and the new cells each other bank would get, and writes nothing. When it has something to do, show the list to the owner and run it again with `"write": true` after their yes. `theme pose codes` does the same for pictures a later recorded play first showed (a guest turned to watch a show).

   `actor_sheet` with `{"game", "theme", "actor": "aguest"}` draws every pose whose record names him, and `"banks": true` draws each original in every colour bank the board shows it in. A cell whose record swaps his words for its own (a close-up of him) is still his. `picture_show` of one cell gives its record, with its label and pose words.

   Name a new character by what tells him from the figure's other banks, as the theme does (a theme may name its guests by their hat). A name the theme's characters already have is another character's.

2. Look at every original before you write a word.

   `actor_sheet` with the cells gives each cell's original on top and its current picture under it, as one image. Read each sprite closely: the eyes (open or shut, where the pupils look), the mouth (closed or open, how many teeth), the hands, the hat, which limbs show, and what colour each piece of clothing is. A sheet made without the games checkout shows stick figures and tells you nothing.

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

   ```json
   actor_make {"game": "agame", "theme": "alook", "character": "aguest", "spec": {...}, "describe": "It is a cartoon ...", "bank": 2, "look_first": "Y01"}
   ```

   `actor_make` is a dry run unless `dry_run` is false. Add `"scene"` for a theme of several scenes (`picture_show` of a finished pose of the same room gives its scene). A character shown in two scenes takes the scene of most of his cells and `"scene": "OTHER"` in the spec entries of the rest. The dry run gives each cell's references, its hint form, its prompt's length and its credits, then the first prompt whole. It writes and sends nothing. Read its notes under "To check against each original before paying": words that point out of the picture, and how many white patches each original has (for a figure in a white shirt most patches are cloth, and the note matters only for the face). The dry run plans two parts, the look pose and the rest, and its last line says which part the problems are in. A problem in the rest does not stop the look pose, but fix it before step 7. Look at each pose's hint form: a figure that is small in a tall frame is not picked as small, so give it `"hint": "colours"` yourself when the full-figure hint would crowd it.

6. Make the look pose, and look at it.

   The same call with `"first_only": true` and `"dry_run": false`. It asks the owner first with the cost; wait with `next` and call again with the `ask_id` once they said yes. It makes the look pose alone, picks its picture and keeps it as his look. `picture_show` of the look pose gives its original, its picture and the picture as the game draws it: check his colours, the finish, nothing cut off. A wrong look pose spoils every pose after it, so make it again with better words before going on. `gp_run` `theme pose hint` with `{"game", "theme", "cell", "out"}` writes the hint sheet the other poses will be sent, and `candidate_show` of the look pose shows what was made: check that the hint's swatches hold his main colours. A colour missing there (a red bow tie on a figure that is mostly blue and brown) reaches the colours-only poses through their words alone, so name it in those poses. Show it to the owner first when they asked to see it.

7. Make the rest.

   The same call with `"rest_only": true`, with the drinking pose left out of the spec. Every other pose of the spec is made from the kept look, the small wide ones with the colours-only hint and the one sentence.

   Then the drinking pose, in a spec of that cell alone, with `"look": "SLIDING_CELL"` in place of `look_first` so the call sends the sliding pose's own picture. Its words say he is the same man as in @look at the same size, with the same head, cheeks, jaw and neck and the same moustache or hair, and that only the pose differs: his head tipped back a little and his fist at his mouth, as in @orig. Keep "plain background above his head" and the empty hand. What the look draws comes with it: a sideburn that touches the moustache in the sliding pose touched it in the drinking pose too, whatever the words said. For each cell the reply gives its state, the candidate's sha256, its round and its outline score. An outline score under about 0.8 on a close pose means the figure does not fill the sprite's shape: look closely. A cell that failed costs nothing; run it again in a spec of the failed cells alone. `did not pass moderation` fails the same words every time: say the pose in other words.

8. Check every pose against its original.

   `actor_sheet` with `{"actor": "aguest"}` (or the cells, and `"all": true` for a column for every candidate), and `picture_show` of each pose for its three pictures. Check that he is the same character in all of them, the teeth count, the eyes, hands empty where the game draws the glass, his head not cut off, nothing added that the sprite lacks, and details kept across poses. `candidate_show` gives a candidate's raw output beside the snapped one when gp snapped it. Make a wrong pose again in a spec of that cell alone with words that name what went wrong (`rest_only`, and `redo` only for an approved pose). At most two correcting remakes a pose; after that, show it and say what is wrong.

   A pose that is right but for one place (a hand, an eye) is not made again whole: `picture_edit` changes that region alone and keeps the result as a new round (docs/theme-kit.md, "One region of a picture"). Name the region by `boxes` (`[x, y, w, h]` in the candidate's pixels, as the pose workspace's dragged boxes give them), by `parts` of the figure, or by `colours` of the original, and say in `words` what it should show, by the picture's sides, not the figure's own left and right. Its dry run returns the region tinted on the picture: when the owner names a hand or a side, show them that image before paying. Two calls of the first trial were spent on which hand was meant. When the change needs room (a hat's brim, a thing held out), make the region everything it could reach: a result the region's edge cut is pasted back cut. The command keeps each result whole as the model returned it and prints the files, so a cut one is taken in again for nothing: `gp_run` `theme pose edit` with a wider `--box` or `--mask` and `--result FILE --task ID --credits 0`.

9. Propose the poses and say what you could not fix.

   `candidate_propose` each pose's candidate you stand behind, with why in a sentence. It approves nothing: the owner answers on the pending page, `screen.html?page=pending&look=THEME` under gp serve's page for the game (PENDING in its header), with APPROVE, or SEND BACK with their words; it shows every pose that waits with its original, each round by its label (`Y03 R2`), the approved picture beside a remake and the character's approved poses, and it fills by itself, so send them no picture files. In chat, list by label anything that still differs from the sprite, and say these are your words about the pictures, not theirs.

   When they answer in chat, enter it with `candidate_review`: `"answer": "approve"` (kept as their verdict, then approved with `theme pose approve`, which fits it into the theme; from a shell both are one call, `gp theme pose approve CELL=SHA --verdict CELL=SHA --shown WHERE --words "THEIR WORDS"`), `"request_changes"` with their note, or `"reject"`. A Request changes note, from chat or from SEND BACK on the page, goes into the next paid call's words for that pose, so a remake of the cells they named carries it; `picture_show` gives it as `review_note` until a call takes it. When they keep an approved pose over a round made since ("keep what is approved"), the page's KEEP does it, or `gp_run` `theme pending say` with `{"keep-approved": [CELL], "words": "THEIR WORDS"}` from chat.

10. Land and commit.

    `gp_run` `theme pending` with `{"game", "theme", "verdicts": true}` lists what waits on you: approved on the page and not landed yet, approved in chat and not entered yet, and sent back with the owner's words and no newer round. A page approval of a linked run is a commit of the games checkout already, made by the approval itself. To land approvals given in chat in one commit, `gp_run` `theme pose approve` with `{"game", "theme", "cells": ["Y01", "Y02", "Y03=4c1f9a2e"], "dry-run": true}`, then with `"land": true, "commit": "alook: aguest's poses Y01 to Y03, approved by the owner on DATE (in chat)"`. Name only cells the owner approved, with the candidate they saw: when a pose was remade after they looked, their word does not cover the new picture. Nothing is pushed: push what it prints. For a new character, also do what SRC/README.md asks under "A new character" when it has such a section.

    When the owner takes an approval back ("put the old one back", "not that one after all"), enter it with their words: `gp_run` `theme pose unapprove` with `{"game", "theme", "cells": ["Y02"], "why": "THEIR WORDS", "dry-run": true}`, then with `"land": true, "commit": "alook: Y02's approval taken off by the owner on DATE: THEIR WORDS"`. It sets the record to not approved and keeps everything else of it, keeps the verdict for the pending page, and changes no picture of the theme: read its output, which names every art.txt line that draws the pose and warns for each that still draws the picture taken off, and change those lines to what the owner chose, in a commit of its own. A pose being made now (a paid call in flight) is refused; wait for it.

11. Tell the owner it is in, the commit, what it cost, and the credits left.

## A pose that moves

A character of a game made here has no original to make a pose from. Start him from words (`gp theme actor new`; docs/originals.md, "A new character from words"): `actor_make {"game": "agame", "theme": "alook", "actor": "afox", "describe": "He is ...", "new": {}}`. The dry run says what it makes, the prompt and the cost; `dry_run` false asks the owner and puts his first still on the pending page.

A pose can be a clip, its pictures cut as one from a video (`gp theme pose clip`; docs/theme-kit.md, "A pose's clip from a video"). Do it after the pose's still is approved: the clip takes its size and its foot from the still, and a paid video starts from it.

1. From a video or a folder of PNG frames that is here, nothing is paid. Dry run first (the default):

   ```
   actor_make {"game": "agame", "theme": "alook", "actor": "acook", "clip": {"pose": "wave", "video": "/path/wave.mp4", "loop": true, "count": 12}}
   ```

   `play` (`ENTITY.NAME`) in place of `pose` is for a sequence the game's code starts by name.
2. To have the video made, give `words` in place of `video`: one or two sentences of what the character does, and nothing of the style, the light, the background or the camera. gp composes the prompt from the theme's prompt layers as it does for his stills (the shared words, the lighting, his description), then your words, then the clip's own sentences. The dry run gives the model, the length, the size, the seed, the ground and why, the layers that went in, the prompt and the credits. Words that ask for light of the ground's own colour ("a green glow" on green) are refused.
   The ground is the one the character keeps, else the one farthest from the hues of his still, outline and shading counted. Read the ground lines: when his ground clashes, or no ground is safe, say so to the owner before any call. `"ground": "green"` in `clip` says another and keeps it for him. `gp theme actor check` says the same for every actor. Tell the owner the credits. `dry_run` false asks them, as a pose's call does.
3. Read what it says: the frames it took, whether the loop will be seen to jump, whether the figure touches the video's edge, and how far its height and colour drift. Pick again with `start`, `end` and `count` from the same video for nothing. A paid video is kept, and the reply names its file.
4. With `dry_run` false it writes the clip into the theme and proposes it. It waits on the pending page as one moving picture. Run `gp theme actor check` and `gp theme look check`, and commit on the owner's yes.

A made clip keeps its recipe (prompt, layers, model, seed, still, ground, length, size, loop). To make it again unchanged, call `actor_make` with `redo` and a `clip` that names only what it is shown for: it is one paid call and asks first.

Design a character with his ground in mind: keep him, outline and shading too, clear of one ground's hue, so the cut can take that hue out of the whole figure. Three paid calls have been made, on one made-up character. A model that takes the still as its last frame too held him far better. Make one short clip and show it before you plan more.

## Making a character again

On the owner's word only. The same steps with `"redo": true` on `actor_make`. With it, `look_first` clears what a remake trips on: his kept look, his look features, the look other poses' own references take from CELL, and any extra reference a pose kept from older work (`@face`, `@own`, `@pose_X`). The plan says under each cell what it takes off. Without `redo` an approved pose refuses the run. An approved pose that is made again keeps its history and the theme's picture until the owner approves another.

To change one detail on every pose (a collar, a tooth), fix the look pose first and get the owner's word on it, then make the others again from it. A remake of the look pose alone, after the others exist, is refused while they take their look from it; `look_first` with `first_only` and `redo` clears that.

Leave the same guest in his other colour banks alone unless the owner asks: a theme may plan those as recolours with no paid call (GitHub issue 169).

## For an agent given several characters

One character after another, one paid call at a time. After each character is made, propose his poses; they are on the pending page by themselves. Write down his cells, credits and what is still wrong, and go on to the next without waiting. Never approve, commit, fit or land. Report each cell's newest candidate sha256 and outline score, so the one who enters the approvals names the pictures the owner saw.

## What went wrong before, and what to do

- A character's poses drifted apart when each was made from words alone (2026-12-03 to 2026-12-05). The look pose and its hint ended that; do not go back to long descriptions.
- A full-figure hint on a small wide pose came back with the figure too large and the head cut. The colours-only hint with the one sentence fixed it.
- A drinking pose made with the colours-only hint, and then with the head sheet of the look, came back thin three times on one guest. The sliding pose's own picture as its look fixed it on six guests (2026-12-07).
- The look pose passes its mistakes on. A red collar on one pose's look went into seven poses and all were made again.
- The originals of one character were three different people when each was cut in the bank the game showed its code in most. A pose is cut in its character's bank: always give `bank`.
- A pose fitted with no bank replaced the picture in every bank (GitHub issue 137). The commands refuse such a pose until a bank is said.
- A shared part (a drinking arm another character's pose also draws) stays the other character's. Tell the owner.

## Do not

- Do not approve, keep or prune without the owner's word, and do not enter an approval for a picture they did not see.
- Do not make an approved pose again without the owner's word.
- Do not run two paid calls at once on one theme's run.
- Do not start a second gp serve on the home.
- Do not write the run's records, the characters' words or the editor's routes by hand: the tools above do it.
