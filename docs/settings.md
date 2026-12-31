# The settings screen

Every game Game Printer builds has the same settings screen, inside the game. It lists the modes and every switch and value of the game's `profiles.toml` ([the format](formats/profiles.md), [profiles](model.md#profiles)), and the game draws it itself, in the interpreter preview that the public page and the mechanic page's PLAY tab play ([the web build](web.md)). The user asked for it on 2026-11-03: "we need a settings screen that should be standardized somewhat as all our games will have them, with all the toggles. there need to be modes for the toggles, at the very least "retro" and "normal". retro is the frame accurate version. the normal version would not model any lag or the like into the game", and "the settings panel has to be in game". This page came from game-printer; the generated Bevy game, the screen's second host there, was dropped, so the web preview is the one host.

One piece of code draws it and reads its keys: `gp_present::settings` (`crates/gp-present/src/settings.rs`). gp-web's exports call it (`gp_settings_open`, `gp_settings_key`, `gp_settings_draw`, and `gp_settings_saves`, `gp_settings_shell`, `gp_settings_themes`, `gp_settings_scales`, `gp_settings_scenes` and the others in `crates/gp-web/src/abi.rs`), so the screen is the same picture, with the same keys, wherever the preview runs.

## Opening it

| Where | Keyboard | Controller |
|---|---|---|
| Any game, while playing | Esc opens and closes it. F1 does the same | The right stick's press (`RightThumb`, button 11 of the browser's standard layout) |
| The public page | The same, or the Settings button in the top bar ([the public page](web.md)), which closes the screen too when it is open | The same |
| The mechanic page | F1, or the settings button, in free play | The right stick's press in free play |

On 2026-11-03 the user wrote "F1 triggers my system F1 so the browser seems to not pick it up". On macOS F1 to F12 are brightness and media keys unless fn is held, so Esc is the main key and F1 stays as an extra. While the game plays, no NES button and no shell action is on Esc or F1, or on the right stick's press, so the same keys and button work in every game. The mechanic page had a job for Esc already and keeps it: in free play Esc goes back to HELP ([the mechanic page](mechanic-page.md)), so the page opens the screen only through F1, the right stick or its button. While the screen is open, Esc closes it and doesn't leave free play. While the screen is open the game holds: no frame runs, and on the mechanic page the original holds too.

| Key | Keyboard | Controller |
|---|---|---|
| Move | Up and Down (W, S) | D-pad up and down |
| Change the mode, or turn a switch on or off | Left and Right (A, D), or Enter, Space, X | D-pad left and right, or A |
| Step a value in a range | Left and Right (A, D), which stop at its ends, or Enter, Space, X, which goes round | D-pad left and right, or A |
| Choose a save slot, or what to do with it | Enter, Space, X | A |
| Close | Esc, F1, Backspace or Z, or Done. With a slot chosen, Esc, Backspace or Z go back to the list | The right stick's press, or B (back to the list with a slot chosen) |

A theme chosen here is the game's only once it has loaded whole: its pictures and its present text are read first, then the module takes the text, and only then are they drawn and kept for the next restart (`applyLook` in `scripts/web/page/preview.js`). Before 2026-11-04 the text was kept before the module took it, and a failed fetch could leave the game with no presentation, so it froze (the user: "Switching from Normal back to Retro and then closing Settings, the game freezes"). The public page's check (`scripts/web/public/check-page.mjs`) plays the theme and both modes in each ROM, each closed with the game stepping on. The Settings button pressed while the screen is open closes it.

## What it shows

The screen is drawn at the game's own resolution (256 by 224 on Donkey Kong), in whole pixels, in the shell's 5 by 7 font, over the game a little see-through:

| Line | What |
|---|---|
| SETTINGS | The title |
| Mode | `< retro >`, `< normal >`, another preset's name, or `< custom >` for a set no mode names |
| Theme | `< Original >` and the other looks the game found, then the themes published for the game, when there is more than one. `Original` is the ROM's own art, and is listed only where the ROM's assets were lifted. A change draws the next frame in the look chosen, pictures and sound, with no restart, since the simulation never reads it; a published theme not yet downloaded is downloaded first and every file checked |
| Under the Theme line | For a published theme: `by AUTHOR, downloaded`, or `by AUTHOR, download 2.1 MB`. The cursor passes over it |
| Scale | `< 8x >`: how many screen pixels the theme shown draws to each of the game's (GitHub issue 228). It lists the scale the theme's pictures were made at, first, and each power of two under it: 8x, 4x, 2x, 1x for a theme at `scale 8`; 2x and 1x for one at `scale 2`. Left and right step through them, round and round. It shows only for a large-art theme with more than one scale: not for the game's own pictures, not for a theme at 1x, and not while the Theme line stands at another theme than the one shown, whose scales aren't known until it is drawn (choose the theme, close, and open the screen again). A change draws the next frame at the scale chosen with no restart, the theme's pictures shrunk once with a lanczos filter ([the mechanic page](mechanic-page.md#the-scale)). Cancel puts it back |
| `[X] Sound` | For a game with sound: whether it is heard. On at first, and kept in the browser for every game (`gp-sound`). It is the page's own, so the game doesn't start again, and it is the only switch of the sound: no key turns it off |
| A scene's title | For each scene of the theme shown that its rules give a line here (`#+ scene NAME FILE settings TITLE`, [the theme format](formats/theme.md#scenes)): the title alone, such as `Credits`. Choosing it closes the screen, with the settings as they stand, and plays the scene; left and right do nothing on it. The lines go while the Theme line stands at another theme, as the Scale line does, since the scenes are those of the theme shown. Not listed in test, `run=` and control mode, where no scene plays |
| Remove it from the cache | For a downloaded theme: takes its files out of the browser's cache. It can be downloaded again |
| `[ ] Console only` | The shell's switch for no saves, loads or rewind ("Saves on the screen", below) |
| `[ ] Quick save buttons` | The shell's switch for quick save and load on a controller's bumpers |
| `[X] Keep high scores` | For a game whose model keeps counters (`kept`): the shell's switch, on at first, that keeps its high scores in the browser from one play to the next ([high scores](shell.md#high-scores)) |
| Clear high scores | Under it: deletes the high scores kept, and puts the game's back at their starts |
| `Sound offset  < 120 ms >` | For a game with sound: how long after the game plays a sound the person hears it, -50 to 400 ms ([controls](controls.md#the-sound-offset)). Left and right step it 10 ms and stop at its ends. It is the shell's, so the game doesn't start again |
| Find it by ear | Under it: the page plays a click every 600 ms, the person presses any key, or one of the game's buttons on a touch screen, on each one they hear, and after eight presses the line above stands at their median. Esc ends it with nothing changed |
| Saves | A heading, then Resume (once the autosave is kept), Slot 1 to Slot 4 and Load from a file |
| A heading for each group | The group's `title`, in the file's order. The cursor passes over it |
| `[X]` or `[ ]` and a switch's name | Each switch of the group, on or off |
| `Lives  < 3 >` | Each value of the group, under its switches, at the number it stands at ("A value in a range", below) |
| Done | "Done: restart in these settings" once the switches or values differ from the ones the game runs in |
| Cancel the changes | Once anything changed: back to the game in the settings it runs in |
| The cursor's line explained | Under the list: the mode's description, a group's or a switch's `description` from `profiles.toml` |
| The keys | At the bottom |

The list scrolls to keep the cursor in view. Turning a switch on or off, or stepping a value, makes the set custom unless it is exactly a mode's. Choosing a mode turns on exactly its switches and puts each value where the mode has it, or at its start.

## A value in a range

A value in a range is a line of the settings screen that steps one of the model's numbers between a least and a most, such as the lives a game starts with or a difficulty from 1 to 5. A game offers one with `[[groups.values]]` in its `profiles.toml`: a name, a description, the model path it sets, `least`, `most`, `step` and `start` ([the format](formats/profiles.md)); `gp model check` holds it to the model. Moss Hop's is `lives`, 1 to 9. To try a number while making a game with no line for it, change it in the model with `model_edit` and play it.

Left and right move it a step and stop at its ends. The line under the list gives its description, its range and where it starts. It is applied as a switch is: Done starts the game again from power-on with the new number, and nothing changes in a game under way. A mode may give a value a number. `retro` has every value at its start, which `gp model check` holds to the model's own number.

A number out of the range, which a link or a setting kept from before the range changed may have, is held to the nearest number the value takes. The page says so when a link asked for it. The command line refuses it (`gp interp run --profile lives=12`).

## Modes

| Mode | What it is |
|---|---|
| `retro` | The model as written, every switch off and every value at its start: frame for frame what the console does. It is always there and `profiles.toml` can't define it. Every comparison, score and refinement runs it |
| `normal` | The game with no lag and none of the console's quirks. Every game has it. It turns on every switch of the `timing` group and the game's fixes. It may turn nothing on (feature `preset.empty_normal`) when the model has nothing to turn off, as for Moss Hop, and then plays as `retro` does |
| Any other preset | Such as Moss Hop's `assist`, after `normal`, by name |

| Game | `normal` |
|---|---|
| Donkey Kong (`donkey-kong`) | 12 switches: `rng_per_frame` (timing) and the 11 engine fixes |
| Moss Hop (`mosshop`) | Empty: no quirk options and no timing switch |
| Tapper (`tapper`) | Empty |

## The timing group

The group named `timing` (title "Timing") is the standard place for a switch that turns off frame timing. Frame timing covers lag frames and slowdown, and logic frames the game skips when it is busy. It also covers anything a frame's spare time decides. `normal` turns on every switch in it.

On 2026-11-03 no model had a lag frame, slowdown or skipped logic frame to turn off, and that still holds. Every model frame runs every system in the spec's order, and a model frame is one frame on which the original reads the controller: `gp interp compare` skips the original's lag frames when it lines the two up ([frame pairing](interpreter.md#frame-pairing)), so the model never runs one. Donkey Kong's original overruns a frame on some busy ladder grabs, and the mapping reads its RAM at the next NMI (`align.read_at_nmi`) rather than the model running a late frame; [cycles](cycles.md) lists the frame-overrun switch as not started, since no frame overran in the user's play. The one timing behaviour any model has is Donkey Kong's random register, which steps once for each pass of the idle loop the frame's spare time allows (the hook `dk_idle`, `ext/src/idle.rs` in the `donkey-kong` package). Its switch `rng_per_frame` is in the timing group, and `normal` has it.

## Changing a setting

Switches and values change the model before it runs (`gp_model::profile::Profiles::apply`, called by gp-web's `profile_bundle`), never a game under way. So when the screen closes with switches or values other than the ones the game runs in, the game starts again from power-on in the new set. Closing with the same switches, or picking a mode that has the same ones (Moss Hop's empty `normal` from `retro`), keeps the game where it is and only keeps the new name. They never change mid-game. A run, a replay and a save each hold one set of switches and values, and the state hash covers it. A restart empties the rewind ring, and a save slot of another set starts the game again in that set first ("Saves on the screen", below).

## Where it is kept

The setting is kept per game, by the mode's name (`normal`) or the switches on and the values off their starts joined by `+` (`easy_stomp+lives=5`). It is never read by the simulation: it is a name the runtime applies to the model before power-on.

| Host | Where |
|---|---|
| The preview | `localStorage` keys `gp-settings:<model>` and `gp-theme:<model>`, read for keyboard play only. A `profile=` or `theme=` in the URL wins, and test, `run=` and control mode never read them. The Scale line's pick is `gp-art-scale:<model>` (the number, or empty for none: the scale the theme's rules name with `#+ draw_scale`, else the theme's own), read in every mode, and `art-scale=N` in the URL wins over it without being kept. Console only and Quick save buttons are the shell's, kept in its storage as `settings/shell.txt` ([the runtime shell](shell.md#the-shared-parts)) |
| The mechanic page | The same key, under the model's name from the build's `preview.json`. The page passes it to free play's rebuild as `profile=`. Scores always run `retro`, whatever the page plays |

## Saves

The preview's save slots hold one record, `gp_sim::save` (`crates/gp-sim/src/save.rs`). The research behind it is `$GP_HOME/work/workers/saveR/quick-save-options.md` (2026-11-04, in game-printer's home), whose first step the user approved that day.

| Field | What |
|---|---|
| `GPSV`, then version 2 (u32) | The record. Version 1 had no digest |
| The model's name | The game it is of |
| The spec digest | The build that made it: BLAKE3 of the spec in the save's profile, as the preview's `gp_spec_digest` gives it |
| The profile | The mode the game was played in, which the state leaves out |
| The canonical state | `World::canonical`, to the end of the record |

Each string is a u16 length and UTF-8, and numbers are little-endian. A theme is never in a save, so a save loads in every look.

A build loads only its own saves. The canonical state's version follows its layout, not the model, so a save from before a model change could read as a state of the new model and be wrong. The digest names the build exactly, and any other is refused with "Can't load a save from another version". A version 1 save is refused the same way. A save made with a value at another number than the game runs with is refused with "Can't load a save made at other values" (`gp_web::save_profile`), and nothing is loaded: set the value on this screen, then load it. The comparison is of the numbers in the two profiles' names, so a save in a mode that gives a value a number is another mode's save, which starts the game again in that mode, as below. The digest covers the model and not the game's own code, so a save whose block of state another version of that code wrote ([modules](modules.md#a-games-own-block)) is refused by the block's version, with "Can't load a save made by other game code" and the two versions in brackets. A save of another game gets "Can't load a save of another game", and bytes that aren't a save "Can't load this save: it is damaged". Each fits a message line on a 256-pixel screen, without the brackets.

A slot is kept in the runtime shell's storage ([the runtime shell](shell.md#storage)): IndexedDB, `<model>/saves/slot-N.gpsave` (`preview.json`'s `model`). From 2026-11-04 to 2026-11-05 it was the `localStorage` key `gp-save:<model>:slotN`, and before that the build's digest (`gp-shell:<digest>:slotN`, the state and profile as JSON), so every page update hid the slots made before it. A slot under either old key is moved into the storage on the first visit ([saves kept before the standard](shell.md#saves-kept-before-the-standard)).

The ROM player's save (`gp_play`, `crates/gp-play/src/lib.rs`) is another format with its own header, `GPPS`. It shared `GPSV` until 2026-11-04 and still reads states kept with that header.

## Saves on the screen

The user approved the save features on 2026-11-04 and 2026-11-05 ([the runtime shell](shell.md#saves-on-the-settings-screen)). The screen shows them where the host gives it its slots (`Screen::with_saves`) and the shell's settings (`Screen::with_shell`), as the web preview does.

| Line | What |
|---|---|
| `[ ] Console only` | No saves, loads or rewind, as on the console. A switch of the shell, never of the model, so it never restarts the game; kept beside the theme. While it is on the Saves line says "Off: console only is on" |
| `[ ] Quick save buttons` | On a controller, the right bumper saves and the left bumper loads, to the last slot used (slot 1 at first). Off at first, so a stray press can't replace a save |
| Resume | The autosave, written as each level starts. Listed once it is kept. It can be loaded, downloaded and deleted, not saved to |
| `Slot 2  3:41  Normal  5 min ago` | A slot: its play time (the state's frame at the game's frame rate), its mode, and how long ago it was saved (a stamp the host keeps beside it, from its clock). An empty slot says `empty`, a save of another version `another version`, one made at other values `other values` (the line under the list says which), and bytes that are no save `can't be read`. The line under the list adds its level, when the game has more than one ("Slot 2: level 2, 3:41 played, in Normal, saved 5 min ago") |
| Load from a file | A save downloaded before, picked with the browser's file chooser |

Choosing a slot shows what can be done with it, under its name. An empty slot offers only Save here and Back.

| Choice | What |
|---|---|
| Save here | Saves the game where it is into the slot ("Save here, replacing it" when the slot is kept) |
| Load | Loads the slot and goes back to the game |
| Download as a file | Hands the slot over as a file, `<game>-slotN.gpsave` |
| Delete | Deletes the slot and its stamp |
| Back | Back to the list |

The screen hands the choice to the host, which does it through its storage and says how it went under the list: "Saved to slot 2", "Slot 2 deleted", "Slot 1 downloaded as mosshop-slot1.gpsave", or the sentence a refused save gets. A load closes the screen onto the save; the switches the game runs in stay, since a restart would undo the load. A save in another mode or other switches, with the same values, starts the game again in that mode for this play first, and the mode kept stays. A mode chosen on the screen before the load is dropped; a theme chosen is drawn.

## Messages in control mode

The mechanic page runs the preview in control mode, in a hidden frame, and copies its picture, so the screen the page shows is the preview's own. It opens the screen with `{gp: "settings", key: "open", profile}` and then sends each key as `{gp: "settings", key}` (`up`, `down`, `left`, `right`, `choose`, `back`, `open`). The preview answers `{gp: "settings", open: true}`, and on closing `{gp: "settings", open: false, profile, restart, theme}`; the page keeps the setting and, when `restart` is true, starts free play again in it. The preview has already drawn the look `theme` names. `{gp: "theme", id}` picks a look without the screen, answered by `{gp: "theme", id}` with the look shown. The closing message carries `scale` too, the Scale line's pick or null with no line; the preview has already drawn it and kept it. The public page's Settings button sends `{gp: "settings", key: "open"}` the same way.

## The standard's checks

| Rule | Checked by |
|---|---|
| A game in the tool repo's `templates/` has `profiles.toml`, with a `normal` preset that turns on every switch of the `timing` group | `every_template_keeps_to_the_settings_standard` (gp-model, `Profiles::standard_problems`) |
| The file's switches and presets are sound against the model | `gp model check` ([the format's rules](formats/profiles.md#rules)) |
| Only `normal` may turn no switch on | `gp model check` |
| `gp game new` writes a `profiles.toml` with an empty `normal` and a comment saying what goes in it | `crates/gp-cli/src/game_new.rs` |

| Test | What it checks |
|---|---|
| `gp_present::settings::tests` | The Saves line, the slot chosen and what can be done with it, a load's close, and Console only (listed in [the runtime shell](shell.md#the-standards-checks)). The Theme line: listed with two looks or more, stepped, and closing with the look chosen and no restart; a published theme's author and state under it, and its removal from the cache. The Scale line: none with one scale or no scales, under the Theme line at the scale drawn, stepped round, gone while the Theme line stands at another look, closing with no restart, opening at the theme's own for a scale the list hasn't got, and put back by Cancel. The modes' order, a mode setting its switches, a toggle making a custom set, Cancel, an empty `normal`, a kept name the game lacks, the picture at 256 by 224 and every line in reach on a short screen. A value stepped between its ends, named when off its start, given a number by a mode, and restarting the game (`a_value_steps_in_its_range_and_names_its_number`). A scene's line: listed under the Scale line by its title, gone while another theme stands at the Theme line, and closing the screen with the scene named (`a_scenes_line_closes_the_screen_and_names_the_scene`) |
| gp-web `a_value_from_the_screen_is_in_force_and_its_saves_are_its_own` | Moss Hop's lives chosen on the screen are the lives of the game started again, and a save made at 5 is refused in words by a game at any other number |
| gp-web `settings_tests` | Donkey Kong's file on the preview's screen (`the_preview_screen_reads_a_templates_profiles`: the timing group first, 12 switches, retro then normal, and normal restarting; ignored unless the games checkout is beside the repo); every template's file gives retro and normal (`every_templates_screen_has_retro_and_normal`) |

Not here yet: game-printer's `headless --settings-picture FILE`, which wrote a PNG of the screen from the generated game, went with the Bevy generator.
