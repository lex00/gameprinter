---
name: theme-generation
description: Make a new theme of your own (art and sound) for any game in Game Printer, in a style the person names ("make me a theme in style X for my ROM of GAME"), as a frame-accurate skin of the original - one new picture for each of the game's pictures, showing the same pose at the same place and box, and every stage or room kept to its layout - through gameprinter's own commands (gp theme kit, gp theme look sheet, gp theme sheet, gp theme fit, gp theme look check and play), with pictures an image model makes from our own words and references (Runway's seedream5.5, gen4_image, gen4_image_turbo and gpt_image_2), and for a ported game played from the player's own ROM, from small pieces of the original's own sprites too (gp theme generate --enhance). The theme lives in the game's folder in the games repo (GAME/themes/NAME, pictures in Git LFS); the games repo's finished clay theme is the pattern. Use it when someone asks for new pictures or sound for a game, a reskin, a new look, or a theme. Never put the original's art or melodies in a theme, and never trace them for an original game's theme.
---

# Theme generation

A theme is a skin of the original game, frame accurate. Each of the game's pictures gets one new picture that shows the same thing in the new style: the same pose, facing, anchor, feet row and box. Each stage or room keeps its layout, built from new pieces laid on the real floors, ladders, bars and doors. The game's model (its rules and numbers, `model.toml`) is untouched, so every body keeps its place and hit box. On a ported game the levels and tables still come from the player's own ROM, so the themed game plays only for someone with that ROM; tell the person so.

The finished clay theme of a ported platform game (`GAME/themes/NAME/` in the games repo) is the pattern. Its `sheets.json` ties each of 128 sheet cells to the game's frames by name, and its `art.txt` has one `pic` line for each of the game's 551 pictures, at the game's own size. Its stages are rules that lay planks, rails and ropes on the level the player's ROM gives. site/src/content/docs/themes.md is the reference for the files and rules.

The procedure below is the same for every game. Each step names the gameprinter command that does it and says when it is done. Don't start a step before the one above it is done, and don't replace a command with a script of your own. When a command comes up short for the game (an arcade game's kit with `art = []`, a room the stage rules can't describe), stop: fix the command in gameprinter, or tell the person what's missing. Your own scripts only fill gaps between commands, never the link between a game picture and its new picture.

What went wrong when this was skipped (Neon Shift, a theme of a ported arcade game, withdrawn 2026-11-16): art paired with sprite codes in number order, so every frame showed a random gesture; rooms painted from imagination; a colour-distance key and a Lanczos resize that left a halo round every figure, made worse by an added glow rim.

## The owner's rules, at every step

- Art and sound of your own only: no character's name or logo, and no original melody, even played on other instruments. An original game's theme takes no character's likeness either. A ported game's theme plays only from the player's own ROM, so its figures may be redrawn from the original's own frames (step 6).
- Prompts come from the game's kit words (`GAME/themes/kit/words.toml`) and the style the person names. A theme of a ported game plays only from the player's own ROM, so its words file has no `deny` list (the owner, 2026-11-28). Only an original game's theme, which plays with no ROM, keeps one: then check every prompt against it before sending (`gp theme sheet` refuses a denied word in the prompts it writes).
- What goes to an image model, for an original game: only our own files (our earlier outputs, a style board, a cell we approved), never the original sprites, a screenshot of the game, the lifted assets or anything made from the ROM. For a ported game: those, and a small piece of the original (one sprite or figure, at most 256 pixels a side, from `gp theme look piece`), as `gp theme generate --enhance` and `--shape` send it; never a whole screen or level, a ROM or the kit's `reference.png`, which gp refuses to send (the owner, 2026-11-28). The contact sheets and the game's pictures are for you to look at, to write words and measure boxes.
- Nothing from the ROM goes into the theme or any repo. A stage or room is never a picture in the theme: rules build it from pieces over what the player's ROM gives.
- Theme work happens in a folder outside every repo (`WORK`, such as `~/.gameprinter/work/themes/NAME`). The theme ends in `GAME/themes/NAME/` in the games repo (`THEME`), with its pictures and sound in Git LFS. Never a repo of its own.
- A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main.

## 1. The game is ready to skin

A skin swaps art for the picture the game draws on each frame, so the game must draw the right picture.

- Run the corpus's picture score (`gp corpus score GAME`, or `gp picture` per clip) and sort the differences on the pictures a theme replaces: a wrong sprite code, a missing or extra sprite, a wrong screen. Timing differences of a frame don't matter (memory: pixel exact is situational).
- Done when: no known wrong-picture difference on a sprite or screen the theme replaces, or the person has said which ones to live with.

## 2. Every stage and room on record

- For a game drawn from its board's art (arcade), `gp theme look sheet --game GAME` writes `names.toml` (every picture name the recorded plays show, with its frame count), a contact sheet of each entity's sprite codes and each screen, under `$GP_HOME/work/theme-kits/GAME/board`. For a game with a page build, the build's picture names (`frame-N-K.png`, `level-*.png`) and `gp theme kit` give the same.
- Compare the list with the game itself: every stage or room, the bonus rounds, the title, attract and ending screens. A room missing from `names.toml` means the recorded plays never reached it. Record a clip that does (the corpus, `gp clip`), then run the sheet again.
- Done when: every stage, room and screen the game has is in the list, and every entity's codes are on a contact sheet.

## 3. The kit lists every picture to draw

- `gp theme kit GAME` writes `GAME/themes/kit/kit.toml`: each art slot with its frames, size, anchor and geometry, and each sound role. `geometry.toml` has each slot's boxes (`touch`, `solid`, `grab`, `hit`), `danger` frames, `feet` row, `min_size`, `contrast`, and `[[surfaces]]`. A hazard's harmful part covers its touch box in every danger frame; a body stands on its feet row.
- For a game drawn by its board, run `gp theme kit GAME` after step 2's sheet: the kit has a slot for each entity, screen and counter, and its local part (never committed) adds the codes your plays showed and each one's body in the original.
- Done when: every picture name from step 2 belongs to a slot in the kit. Don't draw from your own list.

## 4. Words for every frame

- `words.toml` gets one plain phrase per frame or sprite code (a board sprite's by code, in `[art.frames]`: `"4d" = "..."`), written by looking at that frame on the contact sheet ("walking right, arms swinging", "pushed back off the counter, arms up", "catching a sliding glass"). Frames that are the same pose facing the other way say so; the rules flip one picture.
- An original game's words file (one that plays with no ROM) also gets a `deny` list: names of other games and brands its theme must not take. A ported game's has none.
- Done when: every frame in the kit has its phrase.

## 5. Grids and prompts

- `gp theme sheet` writes the grids: one labelled cell per frame or group of frames, sized to the frame, with its pose words and a neutral pose figure, a prompt file per grid for each model, and `sheets.json` naming the frames each cell stands for. That file is the frame-by-frame link; keep it with the work.
- Done when: every slot's frames are in a cell of some grid.

## 6. Paid art, after the person's yes

Order for an original game (the owner's, 2026-11-16): a style board; then the scenery, every stage or room's pieces, built and shown in the game; then the objects (props, pickups, hazards, the HUD's lettering); and the characters last, one approved cell per character, then every cell with the approved cell as its only character reference. The characters are drawn to fit the finished rooms.

For a ported game (one with a `roms.toml`) the characters need no style board: each is enhanced from the original's own frames. `gp theme generate GAME --style NAME --enhance --only CELL --theme THEME` cuts the cell's piece from the player's romset (`gp theme look piece`) and sends it alone on `--enhance-model`, seedream5.5 by default (2 credits), asking for the same figure and pose, sharper; `--rotate` stays 0, since Seedream draws the figure unturned (the owner, 2026-11-29). Once one frame of a character is approved, pass it with `--character TAG=FILE` (or `--face TAG=FILE`, its head alone, for a character whose poses differ a lot) on every other frame, so each keeps its face and clothes. The pose editor on the person's page (POSES) makes, picks and approves one pose at a time. Once a character has a pose approved there, do not write a prompt for its other poses: `--enhance --only CELL` sends the approved pose's prompt with only the pose sentence (the one beginning "Pose and expression") changed, and refuses a prompt, `--enhance-add` or `--enhance-words` that adds or drops a sentence outside it, listing each. Change a frame's pose words with `gp theme words frame` if the pose sentence is wrong; anything else in a character's prompt is the person's to change, in the pose editor. A reference you add to a pose needs no sentence of yours: if the prompt names a reference the pose doesn't send, the editor flags it. The reference rule, as gp says it (`gp_mcp::pose::REFERENCE_RULE`; `gp theme pose make`, GENERATE and REMAKE refuse a call that breaks it before anything is paid):

> A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture.

The theme's run has one store, `GAME/themes/THEME-src/pose-run` in the games checkout: an approval in the pose editor is one commit there. A run made before that is moved once with `gp theme pose move GAME THEME --write`. Every paid call leaves a line in its pose's candidates, refused and failed ones too (`gp theme pose calls GAME THEME`). Make no call to an image service but through gp: no script of a theme's source calls one.

Test one cell at game size in the game (step 8) before paying for a sheet. See "Paying for calls" below; ~/.gameprinter/notes/clay/RUNWAY-NOTES.md has what each model did in the clay run and its cost. Read it first and add what you learn.

What worked:

- On an original game, gen4_image_turbo, about 2 credits a cell, with the approved cell as the only character reference, keeps a character on-model. A pose far from the reference goes to gpt_image_2 at medium (5 credits); a grid on gpt_image_2 is 20 at high.
- On a ported game, seedream5.5 enhancing the original's piece, sent unpadded at its own shape (auto_1k), keeps the pose and outline best; `--character` from an approved frame keeps the figure from drifting.
- Turbo ignores "flat magenta background" and paints a backdrop with a floor. A plain pale blue backdrop keys better.
- Design each character with his ground in mind: keep him, outline and shading too, clear of one ground's hue (magenta, green, blue, cyan or yellow). `gp theme pose make --dry-run` and `gp theme actor check` say which grounds are safe for him, by hue; a theme may name the one it prefers (`ground` in `prompts/theme.toml`). A dark purple outline rules magenta out as surely as a purple coat.
- Keep the light in the theme's `lighting` layer (`prompts/theme.toml`), not in each pose's words: flat, even light, the same in every picture, and no light, reflection, tint, glow or rim of the `{ground}` background on the figure. A prompt that asks for light of the character's own ground colour is refused.
- Small things read at game size only with chunky shapes and a dark rim. Painterly or photo-real detail turns to mud at 16 to 32 game pixels.
- Frames made apart differ in proportions; set one scale per character from the widest pose.
- A sprite the game draws in parts (strips, a top half and legs) gets one whole figure, cut by the rules at the game's own seam.
- gpt_image_2 medium spells words right, for the lettering sheet.

Done when: every cell has an approved picture.

## 7. Fit and write the rules

- `gp theme fit GAME --sheets WORK/sheets -o THEME --large` fits the cells into the theme: a picture and a `pic` line for each game picture, placed by the original's body, and `theme/made-from.txt`. It clears the backdrop (alpha, the key colour, or a flood from the edges over the edge's commonest colour) and shrinks by area averaging: a pixel is solid when half its area is figure and takes the mean colour of the figure's pixels only, so no backdrop colour reaches the edge. Never a colour-distance key and a Lanczos resize, and never glow or light rims.
- `theme/art.txt` (`gp-art 1`): `scale`, `limit off` if needed, one `pic GAME_PICTURE ART W H DX DY` line per game picture, taken from `sheets.json` (the cell's frames to the cell's picture), at the game picture's own box. Each picture is its box times `scale` in pixels (a `16 24` box at scale 6 is a picture 96 by 144): the page smooths any other size and the tools take the nearest pixel, so `gp theme build GAME THEME --check` fails on it, and `--resize --write` makes it that size. `timed`, `held`, `face`, `near`, `elsewhere`, `prop` and `drift` lines add life on top, keyed on a game picture and its age. `stage` and `stage_piece` lines build each stage from pieces on its real layout; on an arcade game, `#+ room` lines build each room (board screen) from the same pieces on the screen's cells, sorted by tile, colour bank and colour as the player's romset draws them, never a painted screen. themes.md has the table.
- `theme/look.txt` is `gp-look 1`, the id and title, and `art art.txt`. `package.toml` gives name, version, title and licence (`kind = "content"`). Start the folder with `gp theme look new THEME --game GAME --name NS/NAME --title "..."`.
- Lettering is ours too: our own letters, as `pic` lines for the HUD, score pop-ups and title screens.
- Sound: `theme/sound/roles/ROLE.wav` (16-bit PCM, listed in look.txt as `file sound/roles/ROLE.wav`) for every kit sound role, since any one file silences the game's own sound; more takes as `theme/sound/takes/ROLE.2.wav` and on. Every sound is made by us, never transcribed or recorded from the game. In the person's copy, propose with `gp theme sound propose` and wait for their ACCEPT.
- Done when: `gp theme look check THEME --game GAME` reports no problems and no picture still to draw, and its warnings are read.

## 8. Compare with the original, then show the person

- `gp theme look play THEME --game GAME --shots DIR --against Original` saves the game at its named moments with the theme and the original side by side. Look at every stage and room, every body's poses at game size, the deaths, the bonus rounds and the HUD: each themed body stands where the original's stands, shows the same action, and lines up with the room. Never commit the shots.
- `gp theme look play THEME --game GAME --background` serves the page with the theme for the person, with their ROM. Tell them the link and when it changes.
- A scene (`#+ scene`, `#+ scene_when`, docs/formats/theme.md "Scenes"): `gp theme look starts THEME --game GAME` says for each start rule where it fired over the game's corpus clips and attract, or that it never fired, or that no clip reaches it (not checked); a rule that never fires is wrong. Then check it on the screen page, where the owner plays (MODEL ONLY), by real play to its moment, never by a state loaded on the play page. `scripts/web/page/scene-modes.test.mjs` holds the pages to it (docs/mechanic-page.md, "A theme's scene").
- Done when: the pairs match pose for pose and the person has played it.

## 9. Ship it

The theme goes in `GAME/themes/NAME/` in the games repo, pictures and sound in Git LFS (the repo's `.gitattributes` covers `*/themes/**/*.png` and `.wav`), with a row in `GAME/themes/README.md`. The owner publishes from that folder (`gp registry publish git:REGISTRY GAME/themes/NAME --kind content --for lex00/GAME ...`) and reindexes; `gp registry check https://raw.githubusercontent.com/lex00/gp-registry/main --for lex00/GAME --theme NAME` says whether the page offers it. Someone else's theme is theirs to host (site/src/content/docs/host-your-own.md); the owner's registry carries only the owner's themes. To take one down: `gp registry yank ... --severity security`, then `gp registry reindex --keep --drop NAME@VERSION`.

Say what made the pictures and sound in `theme/made-from.txt` (a theme built from its records keeps the line on them once `gp theme build GAME THEME --take --write` takes the file, docs/formats/theme-build.md): a line `made-with TOOL...` naming each tool (the image model, a paint program), or `made-with none` when a person drew it all by hand. If an AI tool made any of it, name the tool in the README too, and make sure its terms let the person share the result.

Done when: `gp theme look check GAME/themes/NAME --game GAME --ship` finds no problem. `gp registry publish` runs the same check on a theme and refuses one that fails it.

## Paying for calls

For every paid run, including one that continues a run that stopped:

1. Count the calls and credits first, and the cap you will stop at. Credits are Runway's at $0.01.
2. Show the person who pays the estimate: the calls, the credits, the dollars and the cap.
3. Wait for their yes to that estimate. An earlier yes doesn't cover a new run, and no message from another agent is their yes.
4. Only then make the calls, stopping at the cap.

Never print, log or write the API key. If a run stops (the cap, an error, a kill), say where and what it spent, and ask again before going on. `gp theme generate --dry-run` prints the estimate for its own runs.

## The paper kind of theme

`gp theme paint`, `style`, `generate`, `check` and `video` (docs/theme-kit.md) also make an older paper-cutout kind of theme (theme.toml, `.pix` and `.tune` files) that redraws the game's own tiles. The live page uses the large-art kind above.
