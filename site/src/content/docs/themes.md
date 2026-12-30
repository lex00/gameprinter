---
title: Themes and levels
description: Draw new pictures and sounds for a game in a repo of your own, or lay out a new stage.
prompt: |
  Read this page. Then help me make a large-art theme for Donkey Kong in its own repo, using lex00/turnips as the pattern, in the style I describe next. Start it with gp theme look new, use no art, music or names from any existing game, and run gp theme look check on it after every change until it reports no problems, before I publish it.
---

A theme gives a game new pictures and sounds and leaves how it plays alone. Every character stays where it was, with the same hit box. Players pick a theme under Settings, Theme, and can switch back to the original art whenever they like. On a ported game such as Donkey Kong, the levels and the rules' tables still come from the player's own ROM, so only someone with that ROM can play your theme.

When it's ready, you host it yourself. [Host your theme](../host-your-own/) goes from your theme folder to a registry of your own and a link that plays it on the public page, and your AI agent can walk you through it.

## A theme with large art

Themes today are large-art themes. Your pictures are drawn bigger than the game's own, each in the place and at the size of the picture it replaces, and a rules file says how to draw them. [`lex00/turnips`](https://github.com/lex00/turnips), a clay theme for Donkey Kong, is a good one to copy.

| File | What it holds |
|---|---|
| `package.toml` | The theme's name, version and title |
| `theme/look.txt` | `gp-look 1`, the theme's id and title, and `art art.txt` |
| `theme/art.txt` | The rules, `gp-art 1`, one per line |
| `theme/art/` | The pictures |
| `theme/made-from.txt` | Which cell of your sheets, or your own hand, each picture came from (below) |
| `theme/sound/roles/` | A sound for each of the game's sound roles, if you give the theme sound (below) |
| `theme/sound/takes/` | More takes of a role's sound, played in turn |

The game reads the rules in Rust (`gp_present::art` in gameprinter), which is why the web page and the native player draw the same frame. The page only loads the pictures and paints what the game hands back.

### The rules

Pictures are named by the build's own file names (`frame-82-0.png`, `hud-0.png`), levels by their level picture's name (`level-main.png`), and art by its path in `theme/`. Sizes and places are in the game's pixels.

| Line | What it does |
|---|---|
| `scale 6` | Canvas pixels to a game pixel, so the art keeps its detail |
| `#+ draw_scale 4` | The scale the page draws the theme at when no scale is picked, no larger than its `scale`: a theme made at 8 that is drawn at 4, with 8 as a pick on the settings screen. Without the line a theme is drawn at its own scale |
| `#+ font plate fonts/plate.otf` | A font file in the theme folder, by a name of your own. It needs a line `#+ font_licence plate` with its licence, whose it is and where it is from: carry only a font whose licence lets you pass it on |
| `#+ type hud plate 8 ffffff` | The game's words written in that font: `hud` (the HUD's fields), `hud:0` (one of them), `screen` (a title screen's text), `text` or `text:NAME` (words the game puts on the picture), then the font, its size in game pixels, its colour, and if you like `left`, `center` or `right`. `gp theme look fonts THEME` lists a theme's fonts |
| `#+ panel sign art/sign.png 24 24 8 8 8 8` | A box of any size from one small picture: its size in game pixels, then how wide its left, right, top and bottom edges are. The corners keep their size and the rest is stretched between them, or repeated with `repeat` at the end |
| `#+ panel_on text sign` | That box drawn under the words, as large as they are: a speech bubble, a score plate. The words are named as in a `#+ type` line, which they need too. `pad=8,8,4,2` says how far the box goes past them, and `least=80` how wide it is at least |
| `#+ panel_at sign 184 12 56 24` | That box with no words, at a place on the screen: its left and top, then its width and height, in game pixels. `when score >= 100` at the end draws it only while that holds |
| `#+ bar power 0 100 8 8 64 6 right ffd23c 202030` | A bar that fills from a counter of the game's: the counter, the numbers at which it is empty and full, its left and top, its width and height in game pixels, and the way it fills (`right`, `left`, `up` or `down`). Then what the full part is drawn with and, if you like, the empty part: each a colour or a `#+ panel`'s name. `when lives >= 1` at the end draws it only while that holds |
| `limit off` | Draws without the console's sprite limit |
| `pic BUILD ART W H DX DY` | Draws `ART` in place of the build's picture, `W` by `H`, moved by `DX`, `DY` |
| `timed BUILD FROM TO ART W H DX DY` | Another picture while a body has shown `BUILD` for `FROM` to `TO` frames. Add `every=N` for a repeat, `after=PIC`, `wait=N` or `hide` |
| `also BUILD ART W H DX DY` | Another picture drawn with a body while it shows `BUILD`, over it and placed as a `pic` line places its art: a lever drawn into a character's pose, replaced before the character is. Add `from=A` and `to=B` to draw it only while the body has shown `BUILD` for `A` up to `B` frames (the frames `timed` counts; from 0 without `from`, without end without `to`), and `every=N` for a repeat as `timed` has it. Several lines for one `BUILD` whose ranges follow each other make an overlay that changes while the body's own picture stays: a glass draining in a hand is `also BUILD full.png 8 8 20 4 to=20`, `also BUILD half.png 8 8 20 4 from=20 to=40` and `also BUILD dry.png 8 8 20 4 from=40`. A line with options written `#+ also ...` is passed over by a page built before them, where the plain spelling makes that page leave the whole look out |
| `held BUILD...` | Not drawn while a `hide` pose holds it, such as a ball in a hand |
| `face BUILD...` | Turned the way the body really moves, after `face_turn N` pixels (6 by default) |
| `near ART W H DX DY`, `near_when`, `near_other` | A pose shown while another body stands level with this one |
| `elsewhere LEVEL DX DY BUILD...` | Moves those pictures on every level but one |
| `prop LEVEL ART X Y W H`, `prop_over`, `prop_burst` | A picture in front of the bodies that pass behind it, with a burst where one lands |
| `drift LEVEL Y RISE EVERY`, `drift_art`, `drift_at` | Pictures that rise and fade, like smoke |
| `stage SCALE R G B R G B` | Stages built from pieces over a gradient backdrop |
| `#+ hud_over` | The HUD's text is drawn over the bodies, so a body standing on a HUD row doesn't cover it. Without the line it is drawn under them, as before |
| `#+ hud_over ROW...` | The same for those rows of the HUD only, 8 pixels each from the screen's top (row 2 is y 16 to 24) |
| `#+ under ENTITY DX DY PIECE:FRAMES...`, `#+ on SCREEN... under ...` | An arcade game's piece drawn under every body of one entity, on a cycle of its own (below, "An arcade game") |
| `#+ room SCREEN...`, `#+ room_cells`, `#+ room_fill`, `#+ room_run`, `#+ room_box`, `#+ room_at`, `#+ room_react`, `#+ room_scroll`, `#+ room_front` | An arcade game's rooms built from your pieces on the screen your romset gives (below, "An arcade game") |
| `#+ in REGION pic ...`, `#+ in REGION timed ...` | A `pic` or `timed` line that holds only while the body stands in a region of the stage the game's level kit names, such as a shorter picture on a low ledge. Moss Hop's kit names one, `start`, where the hero starts; Donkey Kong's and Tapper's name none yet |
| `#+ on SCREEN... pic ...`, `#+ on SCREEN... timed ...`, `#+ on SCREEN... also ...` | A `pic`, `timed` or `also` line that holds only on those screens of the game, the plain line holding on the rest: a drink drawn the other way round in a room where the bartender stands at the bars' other end. `gp theme look check` names a screen the game hasn't got |
| `#+ with PICTURE... pic ...`, `#+ with PICTURE... timed ...`, `#+ with PICTURE... also ...` | A `pic`, `timed` or `also` line that holds only while the same character also shows one of those pictures: a hand every guest shares drawn as your new hand only on the guest you drew it for, the others keeping the game's own. `gp theme fit --large` writes them for a part several characters share, so two characters drinking from the same mug sprite each keep their own half of it. `gp theme look check` names a picture the game hasn't got |
| `#+ when COUNTER CMP VALUE... pic ...`, `#+ when COUNTER CMP VALUE... timed ...`, `#+ when COUNTER CMP VALUE... also ...` | A `pic`, `timed` or `also` line that holds only while the game's counters pass every test (a counter's name from the game's model, one of `<` `<=` `==` `!=` `>=` `>`, a whole number), the plain line holding the rest of the time: `#+ when shown == 2 pic sprite-bonus_object-4e art/mask-steel.png 32 32 0 0` draws a counter top's mask in steel in the third bar only. The first `when` line that holds wins, in the order you wrote them. `gp theme look check` names a counter the game hasn't got |
| `#+ scene NAME FILE [settings TITLE...]`, `#+ scene_when NAME [once] [after COUNTER CMP VALUE... then] COUNTER CMP VALUE...` | A scene your theme adds, such as a credits roll: a text file in your theme folder that lists pictures in layers, figures that cycle their frames, layers that slide and a roll of text in your theme's own letters. `settings TITLE` gives it a row on the settings screen, and a `scene_when` line starts it by itself when the game's counters change as the line says. `gp theme look scene` paints its frames for you to look at, and `gp theme look starts` plays the game's model through its attract and its clips and says whether each `scene_when` line fires. The lines of the file are in [the theme format](https://github.com/lex00/gameprinter/blob/main/docs/formats/theme.md), "Scenes" |
| `#+ show_through LOWER... under UPPER...` | An arcade game's sprites: where the game draws an `UPPER` picture over a `LOWER` one and lets it show through a see-through part of its own sprite (a can's top between a man's hands), your `LOWER` picture is drawn again over your `UPPER` one in just those pixels, so your new man doesn't hide what the game shows through him |
| `#+ mask_sprite PICTURE... [edge=art]` | An arcade game's sprites that hide what is under them (an invisible sprite at a doorway that a figure walks behind): on the frames the game draws one, your room is drawn again over your figures that the game draws before it, in just its hiding pixels, so a figure goes behind your door where the game's does and shows whole when the game shows it whole. The cut follows the game's own pixels, so at a large scale the edge shows steps; with `edge=art`, near the edge only your room's top piece there is drawn again and its own clear pixels draw the edge, as finely as the art. Use it where that piece is clear outside its shape |
| `#+ sprite NAME [depth N]`, `#+ sprite_anchor`, `#+ sprite_input`, `#+ sprite_frame`, `#+ sprite_slot` | A figure drawn as one thing with parts that turn on and off, each part a sprite that can hold parts of its own: a guest holding a mug that holds his beer. The game's own pictures say which pose it shows (`sprite_anchor`), which parts are on and which frame each shows (`sprite_input`: a pose, a sprite found beside it, a count of sprites found, a counter), and the sprites it finds are drawn by it alone. Its parts draw with it, in the order of their lines, and `depth` puts it before or after the others. The lines and an example are in the repo's docs/formats/theme.md, "Sprites" |

A theme never holds a picture of a stage. The `stage`, `stage_piece` and `level` lines describe how to build each stage from pieces (a plank, a ladder rail, a rope, a wheel) on top of the level picture from the player's own ROM, finding floors, ladders and ropes by colour. That way a theme carries no layout from the original.

The `#+` lines are newer than the rest. A page built before them reads them as notes and still offers your theme, just drawn without them: the HUD's text goes under the bodies, and each body shows its full picture everywhere. Any other line a page doesn't know makes it drop the whole theme, so stick to the lines on this page. In a game whose HUD is drawn as sprites (Moss Hop's), the text is over the bodies already, and `gp theme look check` tells you so.

Lettering belongs to the theme too. Draw your own letters and use `pic` lines for the HUD, the score pop-ups and the title screens.

### Fit it from the sheets

`gp theme sheet GAME -o WORK/sheets` writes the grids an image model fills: one labelled cell for each of the game's frames (each sprite code, on an arcade game), with the pose words from the kit's `words.toml`, and `sheets.json`, which names the game's pictures each cell stands for. Once the grids are filled,

```sh
gp theme fit my-game --sheets WORK/sheets -o my-theme --large
```

writes a picture and a `pic` line for each of the game's pictures a cell stands for. Each picture is the cell's figure with its backdrop cleared, standing where the original's body stands in that frame, at the theme's `scale`. It also writes `theme/made-from.txt`, which says which cell each picture came from (or `hand NAME` for one you drew yourself), and which the check reads. Keep the work folder, sheets.json with it, outside the repo.

### Sound

A game names its sounds by role: Donkey Kong has `jump`, `walk`, `smash`, `stage_music` and ten more, each with a line in its theme kit (`themes/kit/kit.toml`) saying when it plays. Give a role a sound of your own as `theme/sound/roles/ROLE.wav`, a 16-bit PCM WAV, and list it in `theme/look.txt`:

```text
gp-look 1
id my-theme
title My Theme
art art.txt
file sound/roles/jump.wav
file sound/takes/jump.2.wav
file sound/takes/jump.3.wav
```

As soon as your theme gives any role a sound, the game's own sound goes silent, so give every role one. A sound that plays a lot, like a jump or a step, gets tiring when it never changes. Give it more takes in `theme/sound/takes/` (`jump.2.wav`, `jump.3.wav` and on), each listed in `look.txt`. Every time the role plays, the game moves to the next take, and wraps round to the first after the last. The count starts at the beginning of the game, so a recording sounds the same when you play it back.

A page built before 2026-11-14 doesn't know about takes. It plays your theme with `jump.wav` every time and never reads `theme/sound/takes/`. That's why takes have a folder of their own, and why every role needs its file in `theme/sound/roles/` even when it has takes. Don't put a take in `sound/roles/` as `jump.2.wav`: an older page reads that as a role called `jump.2` and stops loading your sounds there.

Make every sound yourself, or with a tool whose terms let you share what it makes. Nothing may be recorded or copied from the game.

### An arcade game

An arcade game such as Tapper is drawn by its board, and its theme uses the same lines with the board's names in place of the build's file names:

| Picture | Name | Size |
|---|---|---|
| A screen | its slot in the game's model, such as `screen_saloon` | 512 by 480 |
| A sprite | `sprite-ENTITY-CODE`, the entity and the picture code it shows in hex, such as `sprite-mug-4d` | 32 by 32 |
| A counter's digit | `counter-NAME-D`, such as `counter-score-7` | 16 by 16 |
| A repeated counter tile | `counter-NAME`, such as `counter-lives` | 16 by 16 |
| One stage of a screen shown by several looks | `SLOT-N`, such as `screen_attract_logo-3`: the screen as its Nth look shows it (a title lit letter by letter); a look you draw no stage for takes the screen's picture | 512 by 480 |
| A letter of the game's texts | `letter-A` to `letter-Z`, `letter-0` to `letter-9`, any other `letter-xNNN` by its tile code (`letter-x02e`): one picture redraws it in every text, a font | 16 by 16 |

Two rules change how a board game's texts are drawn in your letters: `#+ text_center X0 X1 [Y0 Y1]` centres each text line that lies within columns X0 to X1 (cells of 16 pixels) between them, its spaces at either end left out, so lines the game padded unevenly sit in the middle (with Y0 Y1, only the lines in those rows, so a panel's lines move and another screen's lines in the same columns stay where the game put them); `#+ text_say SLOT WORDS...` draws the text with that slot in your letters as those words instead, in its own cells, for a line you word your own way (a space your letters lack is drawn by neither, so the room shows).

`#+ counter_off COUNTER [when COUNTER CMP VALUE ...]` leaves one of the game's counters off the screen while the game's own counters say so, `CMP` one of `<`, `<=`, `==`, `!=`, `>=`, `>`: in Tapper, `#+ counter_off score_2 when score_2 == 0` hides the second player's score until it has points, where a picture for its 0 would also blank the 0s of a real score. With no `when` the counter is never drawn.

Sizes and places are the board's picture's pixels, 512 by 480; `scale 2` draws the art at twice that. Which codes each entity shows comes from your own romset, never from the theme or the game's package:

```sh
gp theme look sheet --game tapper
```

plays the game's recorded inputs on your romset. Under `$GP_HOME/work/theme-kits/tapper/board` it writes `names.toml`, with each name the game showed, and a contact sheet of the codes and screens it saw. `--out DIR` picks another folder, but never one inside a repo. These are pictures of your ROM's game, so keep them to yourself. `gp theme look new` then lists those codes in `art.txt`, and `gp theme look check` refuses a name the game doesn't have and warns about a code it never showed.

Then

```sh
gp theme kit tapper
```

gives the game's kit a slot for each entity the board draws, each screen and each counter, and from `names.toml` and your romset writes the kit's local part: the codes each entity showed, and the box each one's picture fills in the original. Your theme's pictures are fitted to those boxes. The kit in the game's folder lists only what the model says; the codes and boxes stay on your machine. The words a prompt uses for each code go in the kit's `words.toml` by code (`"4d" = "walking left"`).

A room (one of the board's screens) is built from your pieces, never painted whole. The board's screen is a grid of 32 by 30 cells, and the `#+ room` lines sort those cells into classes by what your romset draws in each (its tile number, its colour bank, its colours), then lay your pieces on each class. The layout comes from your romset when the game loads, so the theme holds none of it:

```text
stage 2 40 30 60 20 16 30
stage_piece plank pieces/plank.png 64 32
stage_piece cap pieces/cap.png 24 32
stage_piece boards pieces/boards.png 64 64
stage_piece paper pieces/paper.png 128 128
stage_piece door pieces/door.png 40 64
#+ room screen_saloon
#+ room_cells door r>g+60 g>b+40 max>0+200 share=25
#+ room_cells counter r>b+40 r>g+20 share=40 !door
#+ room_cells floor min>max-12 max>0+60 !counter !door
#+ room_cells wall !counter !door !floor
#+ room_fill wall paper
#+ room_fill floor boards
#+ room_box door door
#+ room_run counter cap plank cap
```

| Line | What it does |
|---|---|
| `#+ room SCREEN...` | The lines after it build those screens. It comes after the `stage` line, whose scale and backdrop it uses, and its pieces are `stage_piece` lines. Add `sets=NAME,...` when its `tile=` tests were written for some romsets only: on any other set the room isn't built and the game's own screen shows, and a room after it can be written for those sets' tiles |
| `#+ room_cells CLASS TEST...` | A class of cells. `tile=N` or `tile=LO-HI` (decimal or `0x` hex), `bank=N` and `prio=N` test the cell's tile, colour bank and priority. A colour test like a stage's `floor` (`r>g+40`) holds when at least `share=P` percent of the cell's pixels pass (half when not given). `!CLASS` leaves out a class given before |
| `#+ room_fill CLASS PIECE` | The piece repeated over the class's cells at its own size: a wall, a floor. A piece one cell square goes cell by cell, mirrored where the game mirrors the cell, so a piece for each tile code skins the room tile for tile |
| `#+ room_run CLASS LEFT MID RIGHT` | Each group of the class's cells gets the end pieces at its ends and the middle one repeated between, as tall as the group: a counter, a shelf. `-` for none |
| `#+ room_box CLASS PIECE` | The piece stretched over each group: a door, a sign. A PIECE written `a|b|c` (in any room rule) is one of them, each as likely, picked again each time the page loads the theme and the same on every screen of the room: a painting that changes from game to game |
| `#+ room_at CLASS PIECE DX DY` | The piece at its own size at each of the class's cells, moved `DX DY` screen pixels. Give it a class of one tile each door or cask has once, and each one is placed whole where the original draws it, mirrored where the game mirrors it |
| `#+ room_mask CLASS PIECE TEST... [edge=art]` | The piece on the class's cells, only on the pixels whose colour passes every test: a floor's edge through a cell it shares with a wall. The cut follows the game's own pixels, so at a large scale the edge shows steps; with `edge=art` the piece reaches a game pixel further and its picture's own clear pixels draw the edge instead, as finely as the art. Use it for a picture that is clear outside its shape |
| `#+ room_react CLASS DX DY PIECE:FRAMES...` | A piece placed as `room_at` places it whose picture changes as the game plays: each `PIECE` in turn, held `FRAMES` game frames, over and over (a trophy's eyes looking left, ahead, right). It counts the game's own frames, so a clip shows the same picture each time it plays. Drawn over the room, under the bodies |
| `#+ room_react_when PIECE COUNTER CMP VALUE...` | After a `room_react`: that piece in place of the cycle on the frames every test of the game's counters holds, the first such line that holds winning. A trophy's "oh no" face while a life is lost, a grin while a level's end plays |
| `#+ room_react_drift VX VY PER` | After a `room_react`: the piece moves `VX VY` screen pixels every `PER` game frames, and once it has gone off one edge of the screen it comes back in by the other: a cloud over a ballpark, a blimp. Where the game mirrors its cell it goes the other way. It counts the game's own frames, so a clip shows it in the same place each time |
| `#+ room_react_stagger N` | Once after a `room_react`: each placement of the piece shows the cycle `N` game frames further on than the placement before it, counted in the order of their anchor cells, row by row and left to right. Four tunnels whose lamps blink on a cycle of 12 frames blink out of step with `#+ room_react_stagger 5`. Without the line every placement shows the same picture on the same frame |
| `#+ room_react_stagger N rows` | The same line with the word `rows` last: a placement's cycle is `N` game frames further on for each row of cells it is down the screen from the top row, so the placements of one row stay in step and each row is out of step with the others. A long counter of many cells in a row changes colour as one, and the counter on another row at another time |
| `#+ under ENTITY DX DY PIECE:FRAMES...` | A piece (a `stage_piece`) drawn under every body of that entity, whatever pose it shows: `ENTITY` is the middle of its pictures' names, `player` for `sprite-player-41`. A disc a character hovers on that pulses while they stand or run, a shadow. The piece's middle is `DX` screen pixels right of the middle of the body's picture box and its top `DY` screen pixels below the box's bottom (either may be negative); it keeps its own size and is not turned when the body is. Its picture changes as a `room_react`'s does, each `PIECE` held `FRAMES` game frames, over and over, on the game's own frames. Drawn over the room, under the bodies. `#+ on SCREEN... under ...` holds only on those screens. It needs the `stage` line before it, and `gp theme look check` names a piece or an entity the game hasn't got |
| `#+ room_scroll PIECE DX EVERY` | Every draw of that piece in the room slides sideways as the game plays: `DX` stage pixels to the right (to the left when negative) every `EVERY` game frames. The piece shows only where its line laid it (a `room_fill`'s cells, a `room_mask`'s pixels, a `room_at` piece's own box) and comes round again at its own width, so clouds laid on a sky's cells, and on the sky's pixels in the cells it shares, drift behind a roof's edge. A piece wider than the screen with one airship painted on it lets the airship leave the screen wholly before it comes back. It counts the game's own frames, so a clip shows the same each time it plays |
| `#+ room_front C0 R0 C1 R1` | The room drawn again over the bodies in the cells from column C0, row R0 to column C1, row R1, so a wall a body walks or is thrown into hides it there, where the original's own colours would show through |

Cells are 16 board pixels square, so a slanted edge becomes a staircase of cells. A page built before these lines draws the board's own screen there. `gp theme look check` builds every room from your romset as the page does. A room line whose class finds no cell on a screen the game shows is a problem: change the class's tests until it finds the cells you mean. A screen with cells none of its room's classes takes gets a warning, with how many and the first tiles and places: the page lays nothing on them, so the stage's flat backdrop shows there. A `pic` or `timed` line that draws a screen as one picture is a problem too. So is a picture that is the game's own: the check holds each picture up to your romset's picture it stands for and refuses one whose pixels are the original's.

To start a room without writing every class by hand, draft it from the screen:

```sh
gp theme room draft . --game rooftop --screen screen_roof
```

It prints a room for that screen that covers every cell: the tiles drawn in one plain colour become a `backdrop` with one painting of the whole screen, a group of tiles the screen draws the same way two or more times (a door, a cask) becomes an item placed whole on a tile of its own, and every other tile gets a class and a piece one cell square, with the cell to draw it from. The `stage_piece` lines name the pictures still to draw, at their sizes, under `pieces/SCREEN/`. Add `--write` to put the lines into your art.txt; it won't write a room for a screen one of yours already builds. Masks, front boxes and runs are still yours to add.

To see what your tests match, print a screen's cells:

```sh
gp theme look cells . --game tapper --screen screen_saloon
```

It prints the screen's 32 by 30 cells from your romset. Each cell reads `TILE.BANK` (the tile code in hex and the colour bank) and then the first letter of the class your rules put it in, or `.` for none. Each class's count follows the grid. Tile codes are the surest test: a counter top uses a few tiles of its own, and so does a door or a sign. Like the sheet, it comes from your ROM's game: keep it off any repo.

Three questions it answers after the grid, each for one screen:

```sh
gp theme look cells . --game tapper --screen screen_saloon --beside bar
gp theme look cells . --game tapper --screen screen_saloon --only-in 0,4,8,12
gp theme look cells . --game tapper --screen screen_saloon --not void bar keg
```

`--beside CLASS` lists every tile directly left or right of the class's cells in the same row, each with the side the class is on in the tile's own picture as the board draws it unmirrored: a bar's end cap mirrored on the screen's left end has the bar on its own left, as the right end's cap does. A cell the board mirrors is marked `<` in the places (`r4c10<`, row 4, column 10). `--only-in C0,R0,C1,R1` takes a box of cells, its top left cell's column and row and then its bottom right one's, as `#+ room_front` does, and lists the tiles that stand in it and nowhere else on the screen, with their places from the box's top left cell: the tiles a class needs to take one of four like tunnels and not the other three. `--not CLASS...` lists the tiles of the cells none of those classes takes, the most often first, with where they stand: what is left to rule.

To find the frames a clip draws a sprite on and where it is drawn, ask the clip:

```sh
gp theme look where --game tapper --clip tapper.l1.001 4d --near 48
```

It plays the corpus clip and prints each code's stretches of frames, with its x and y on the first frame of each. With `--near N` it also gives every code drawn within N pixels of it, with the offsets it is most often drawn at. Three hex digits (`04d`) name that code alone; two (`4d`) name every code with that low byte, as a theme's names write it (`sprite-mug-4d`). Name no code and it lists every code the clip draws with a count of the times it shows. Each line also gives the code's sizes and the rows it is drawn on. `--frames A-B` keeps to those frames, and `--each` with `--frames A-B/STEP` prints every STEP-th frame's codes and places. `--moving` gives the stretches where the codes keep moving across a row (all the codes named taken as one picture). `--count CODE` counts that code beside each one on every frame. The clip's sprite list is kept under `$GP_HOME/work/theme-where`; `--sprites FILE` reads one again without playing.

### Start it

```sh
gp theme look new my-theme --game donkey-kong --name YOUR-NAME/my-theme --title "My Theme"
```

writes an empty theme laid out like Turnips: `package.toml`, `theme/look.txt`, a README, and a `theme/art.txt` with a line for each picture the game's theme kit lists, marked TO DRAW with its size, its boxes and its feet row. Nothing in it comes from a ROM.

The name has to be one a registry will take: lowercase, with `-` between words. The part after the slash starts with a letter and becomes the look's id (`my-theme`). Any other name is refused, and gp suggests the nearest one that works.

### Check it

```sh
gp theme look check my-theme --game donkey-kong
```

reads the theme with the page's own rules reader and lists each problem by file and line. It looks at:

- Files: `package.toml` (name, version, `kind = "content"`, title, licence), `look.txt` and `art.txt` as the page reads them, every picture a rule names there and loadable, pictures no rule uses.
- The `#+` lines: one the page can't read (it passes over it), a region the game's level kit doesn't name, and `hud_over` in a game with no HUD text under its bodies.
- What the game needs drawn: each pose of each slot in the game's theme kit that has no picture yet, by its label and pose words, with the game's own picture name to put in its `pic` line. A rule that names a picture the game hasn't got is a problem, since the page passes over it.
- Fit: each pose against its body's touch box and feet row, beside the game's own picture, in game pixels. It is a first pass from the files alone; play it and look.
- The original's body: the picture a `pic` line draws for a body's frame (a frame of a body the kit lists, or an arcade game's sprite code), against the original's body in that frame, in game pixels. Its bottom more than the kit's `[tolerance]` `feet` and `size` together (5) off is a problem, since the game stands the body on the original's floor; more than `feet` (1), a warning. A picture wider or taller by more than `size` (4), or its middle more than `edge` (2) off, is a warning: your figure needn't keep the original's outline, so look that it still reads as the body the game moves. A picture whose original is bigger than 64 game pixels on a side is a scene, not a body, and isn't measured.
- Where each picture came from: every `pic` line's game picture must be in `theme/made-from.txt`, as fitted from a cell of your sheets (`gp theme fit --large` writes those lines) or as `placed NAME`, a picture made for that game picture some other way, such as generated and placed by a script of your own. Without the file, or with a `pic` line it leaves out, the check refuses the theme. When the sheets.json its `sheets` line names is on this machine, each cell is held to the game pictures sheets.json says it stands for, so a picture paired with another frame's cell is refused too.
- An arcade game: each screen the game shows (as `names.toml` lists, else every screen its looks name) with no `pic` line, and each picture your recorded plays showed with no `pic` line, is a problem: the board's own picture would show there.
- Names: the original's names (the kit's `deny` list) in the package and the look, where players see them.
- Sound: each role's files, in the order the game plays them. A problem: a file that isn't a 16-bit PCM WAV, is missing, or names a role the game hasn't got, a take put in `sound/roles/`, or a role with takes and no `sound/roles/` file. A warning: an effect with only one file. A note: a sound file in the folder that `look.txt` doesn't list.
- ROM data: the same check as `gp template served`: no file may hold bytes from the ROM.
- Ready to ship, with `--ship`: the theme is in its game's folder of the games repo (`GAME/themes/NAME`); `GAME/themes/README.md` has a row for it; `theme/made-from.txt` has a line `made-with TOOL...` naming each AI tool that made any of it (or `made-with none`), and the theme's README or its row names each; and every picture and sound is in Git LFS, with the file itself on disk where an LFS pointer would otherwise be. `gp registry publish` runs this check on a theme in a game's themes/ folder and publishes nothing while it finds a problem.

- On the page: whether the page would offer the theme under Settings, Theme, read by the page's own code. The page names a theme by the part of its package name after the namespace (`turnips` for `lex00/turnips`), which must start with a lowercase letter and hold only lowercase letters, digits, `-` and `_`, and can't be `original`. Its folder is read as the page's ROM reader reads it, over the game's pictures, and a theme the page would leave out is named with why.

It needs your ROM on this machine (in `$GP_ROM_DIR`, or `--rom FILE`) to name the game's pictures and compare your files with the ROM, and tells you when it can't find one. It exits 0 when there are no problems, though the warnings are worth reading. The last line tells you what to do next.

No picture may be traced from the original's art, and the work has to be your own. If an AI tool made any of it, name the tool in your README and check that its terms let you share what it made.

### See it in the game

```sh
gp theme look play my-theme --game donkey-kong --open
```

runs the check first, then serves the game on this machine with your theme picked. A problem stops it unless you pass `--anyway`; warnings are printed and it carries on. `--game` can be any game you can play here. That means a ported game such as Donkey Kong or one you started with `gp game new`, and also Moss Hop and the repo's other templates, along with your own copies of them (folders under `$GP_HOME/work/mcp/`). Nothing is published.

A ported game, one played from a ROM, opens in the page that plays any game by name. That page installs the game and its published themes from a registry it makes in a temp folder, and adds your folder as one more theme that only this page sees. A game the registry doesn't have (one you started with `gp game new`) is built here and put in that registry by itself. Load your own ROM in the page and play every stage to see each pose at game size, deaths and the score line included. A game with pictures of its own (one of the repo's templates, or your copy of one) needs no ROM. It's built for the browser the way `build_publish` builds it, with your theme added, and opens already playing.

`--port` picks the port (any free one by default). Ctrl-C stops it, or `--minutes 30` stops it after half an hour. An agent adds `--background`, which serves from its own process for `--minutes` (60 by default) and prints the link and its PID. An arcade game plays the same way from your romset zip, with your theme drawn over the board's pictures.

```sh
gp theme look play my-theme --game donkey-kong --shots ~/theme-shots
```

plays the game's route in a headless browser instead, on each ROM of the game in `$GP_ROM_DIR` (or the one `--rom` names; a game with pictures of its own needs none), and saves the game at named moments. The moments come from the game's `theme-shots.toml` when it has one (Donkey Kong's names walking, climbing, the hammer and the rest), else from the page check's route where it has one for the game's ROM (each stage at its start with the score line, in play and won, and the ending), else the title screen and the first stage 4 and 9 seconds after Start (on an arcade game, a coin and the start, then the attract mode and the first level 8 and 18 seconds in), and the output says which. `--against friend/night@0.9.2` (a published version, or another folder) takes the same pictures of a second theme and writes each pair side by side, yours on the left; a game with pictures of its own takes only a folder there. `--against original` sets the game in its own pictures beside yours, as the theme's step 5 on the page does (BESIDE THE ORIGINAL); the smaller picture of a pair is made a whole number of times bigger, so a large-art look and the game's own pictures show at about the same size. Pictures of a ROM's game show your theme over it: keep them to yourself and never commit them (the folder gets a `.gitignore` that keeps git out).

```sh
gp theme look play my-theme --game rooftop --shots ~/theme-shots --frames 1200-1500/30 --run level1 \
  --strip ~/strip.png --box 0,96,256,160 --find hero
```

looks at one spot over a stretch of frames. `--frames` takes a shot at each frame it lists of one run of the moments (`--run` names it, if the moments have more than one) in place of their own shots: a comma list of `N`, `A-B` (every frame) and `A-B/STEP` (one shot every STEP frames), up to 600. `--strip FILE` writes all the shots side by side in frame order in one picture, a row for each theme pictured (yours on top, `--against`'s below), each cropped to `--box X0,Y0,X1,Y1`, given in your theme's shot pixels with the right and bottom edges left out. With several ROMs each gets `FILE-ROM.png`. `--find PICTURE` (a file of your look, with or without `.png`, or just its file name; repeat it for up to 8) says for each shot whether that picture is drawn and where, as a box and a pixel count. To find it, gp pictures a scratch copy of your theme with each named picture painted a loud colour of its own beside your theme, and looks for that colour where your own shot has another. `--find` works on a game played from a ROM.

For a game played from a ROM it plays the page `--page DIR` names; else, in the gameprinter checkout, one it builds from the code and the game as they are now (`scripts/web/build-page.sh` takes a few minutes, and the build is served again until either changes); else the page that passed the release check in `$GP_HOME/work/page-release`. Building a game the registry hasn't got, or a game with pictures of its own, needs the checkout. `--shots` needs no checkout and no Node: gp drives Chrome Headless Shell itself, and the first time it downloads the pinned build into `$GP_HOME/work/chrome-headless-shell` (about 100 MB, on a Mac with Apple silicon or Linux on x86-64; elsewhere give one with `--browser`).

### Changes your agent proposes

Ask your agent for a different picture or a new sound in your theme, or a different sound in a game you made, and it won't change anything straight away. It proposes the change, and your page (`gp serve`) shows it as a card at the top of every tab. A picture shows beside the one you have; a sound gets two buttons, one for what you have and one for the new one. A new take of a role shows no current sound, because the role keeps playing its other takes until you accept it. Press ACCEPT to take it, or REJECT to keep what you have and write in the box what you'd like instead. Your agent reads what you wrote. After ACCEPT, PUT THE OLD ONE BACK undoes it. From a terminal, the same proposals are `gp theme picture` and `gp theme sound` (`list`, `accept`, `reject`, `undo`).

## Get it in the game

A theme is shared from a registry of your own: the public page plays it from a link that names your registry (r=), and installs the game from its own registry as always. Keep your theme in a repo of your own, with its pictures in Git LFS, and publish it to that registry. A registry here is a public GitHub repo of static files that `gp registry` writes. The project's registry, [`lex00/gp-registry`](https://github.com/lex00/gp-registry), holds the project's own games and themes and doesn't take other people's themes. [Host your theme](../host-your-own/) covers every step up to the link you share. Or ask your AI agent to help you host your theme yourself: it walks you through it over `gp mcp` and asks before each step that writes to GitHub.

Your link names your registry with `r=`. The page at [gameprinter.intentius.workers.dev](https://gameprinter.intentius.workers.dev) then lists your theme in its Theme settings next to Original (the ROM's own art) and Turnips. The game itself still comes from the project's registry, so yours only needs your theme:

    https://gameprinter.intentius.workers.dev/p?g=lex00/donkey-kong&c=YOUR-NAME/my-theme&r=https://raw.githubusercontent.com/YOUR-NAME/YOUR-REGISTRY/main

To ask whether the page offers it, and if not why:

```sh
gp registry check https://raw.githubusercontent.com/YOUR-NAME/YOUR-REGISTRY/main --for lex00/donkey-kong --theme YOUR-NAME/my-theme
```

It reads the game's theme list the way the page does and prints `OFFERED`, or `NOT OFFERED` with the reason. The reasons it can give are: not published, published for another game, withdrawn, a name the page can't list or that another theme there already uses, an install that fails, and (with your ROM and the game's folder here) files the page's ROM reader leaves out. Without `--theme` it lists every theme the page offers for the game and every one it leaves out. Players see the same reasons on the page, in About, and in the line under the header while a ROM plays.

The page opens in its own theme, Turnips. A link with `&c=YOUR/THEME` opens it in yours instead.

Themes that ship in a game's folder of the games repo (`GAME/themes/NAME`) land as a commit like any change to the game. `gp theme look take` brings the pictures you name from your copy into that folder:

```sh
gp theme look take ~/.gameprinter/work/themes/my-theme/repo --into GAME/themes/my-theme --only pieces/punk
```

Every file under those paths goes to the same place in the target's `theme/` folder. It is also put in the repo's Git LFS store and marked to add, so `git diff` shows it as its LFS pointer and the commit carries the picture.

## A theme from the game's theme kit

The older way to make a theme comes from game-printer, the tool before this one. A theme folder (`theme.toml`, with pictures as `.pix` files and tunes as `.tune` files) is fitted to the game's own sprite slots, at the game's own size. Every game has a theme kit in `themes/kit/` in its folder, which describes each art slot (its role, size and frames) and the cue for each sound role. The kit holds no names or pictures from the original. These commands work with it:

| Command | What it does |
|---|---|
| `gp theme kit GAME --rom ROM -o DIR` | Writes the kit, and from your ROM its local part (the tiles each frame is cut into) under `~/.gameprinter/work/theme-kits/` |
| `gp theme sheet GAME --style CARD -o DIR` | Starting grids and prompts for an image model |
| `gp theme generate GAME --style CARD --dry-run` | The image model calls a theme would take and their cost. A real run pays Runway, so it needs `--yes` and your own key |
| `gp theme fit GAME --sheets DIR -o THEME` | Fits filled grids (or `--art DIR`) to the game's slots |
| `gp theme fit GAME --sheets DIR -o THEME --large` | Fits filled grids into a large-art theme folder: a picture for each of the game's pictures, placed where the original's body stands in that frame, its `pic` line, and `theme/made-from.txt` |
| `gp theme paint GAME -o THEME` | A paper theme, painted in code |
| `gp theme check GAME --theme THEME --original` | The readability check, the style and geometry checks, and the originality check against your own ROM |
| `gp theme video GAME --input LOG --theme THEME -o FILE.png` | The model played on an input, drawn with the theme |
| `gp registry publish TARGET STAGE --title T --for GAME --dry-run` | What the theme's package would hold and where it would go, named and versioned by its package.toml. Without `--dry-run` it is a publish |

`GAME` is the game's folder (`~/games/donkey-kong`) or its name in your games checkout. The page's THEMES tab does all of this for the game it's on. It shows the kit and the checks, lists the game's themes and any folder you link, and runs the commands in the background. It never makes a paid call: generate is a dry run there. The clip review is on the game's screen page: SEE IT IN THE GAME opens it with your theme picked under PICTURES, and a clip there plays the original beside the model in your theme, frame for frame. A large-art theme is reviewed the same way, its pictures fitted to the screen. POINT AND TELL (T) holds the game and takes a click or a box on the model's side with your words, kept as a report your agent reads. The repo's docs on this are `docs/theme-kit.md` and `docs/theme-publishing.md`.

## Make a level

A game's level kit says what a stage is made of and which limits it has to keep. Donkey Kong's is `donkey-kong/level-kit/level-kit.md` in `lex00/games`. Stages live in the game's model.

Once you have a copy of the game's folder (see [Improve a game](../improve/)), `gp level measure` reports a stage's girders, ladders and routes on the model:

```sh
gp level measure --template ~/my-donkey-kong --level main \
  --module ~/my-donkey-kong/play/module.wasm \
  --assets ~/my-donkey-kong/lifted/donkey-kong-oe
```

Lay out a stage of your own rather than copying the original's. The `module.wasm` of Donkey Kong 1.0.5 (its custom code, compiled) can only measure the sloped stage, `main`. The flat stages need a module built with a newer `gp`.
