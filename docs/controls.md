# The controls

How a hand on a keyboard or a gamepad becomes the buttons a game frame reads. One piece of code decides it, `crates/gp-controls`, built as `gp_controls.wasm`. A page that plays a game does the one thing no module can, reading the browser's keys and gamepads, and hands the readings over through `scripts/web/page/controls.js`. The page decides nothing a hand can feel.

## Why

On 2026-11-25 the owner played Tapper 0.1.12 on the public page: "the joystick pour is really slow in the browser.... it was ok in testing locally", then "this should be handled by the game not the browser". The screen page (`mechanic/screen.js`) and the public player (`scripts/web/page/preview.js`) each had their own JavaScript for it, and they differed in 16 places. The ones a hand feels:

| What | The screen page | The public player, before |
|---|---|---|
| When the buttons are read | every change kept with its time, the gamepad polled every 4 ms, each game frame reading at its own time | once for each browser frame; game frames stepped together read the same buttons, and a press and release between two was lost |
| A lever (the second stick) | pulled on the first of its travel out, let go on the first of its way home | held 700 ms for every pull |
| The cabinet's button | any of the four face buttons | the bottom one |
| A late browser frame | catches up 4 game frames at most | 250 ms of them |
| The window loses the keyboard | every key is up | a key could stay down |

Testing on the screen page said nothing about the public page.

## What the module decides

`crates/gp-controls/src/lib.rs`, ported from the screen page's rules, which the owner tuned by hand on 2026-11-22 (`mechanic/input-timeline.js`, gone since the screen page reads its controls here too):

- `Layout`: which button is which. `Nes`: A on the bottom button, B on the left and the right, Select, Start, the d-pad or the left stick. `Arcade`: Select the coin, Start the start, the d-pad or the left stick, any face button or the second stick the button; a cabinet reads one pad.
- `Lanes`, for a model whose device is `lanes-4` ([Four lanes](#four-lanes)).
- A stick is a direction past half its reach (`STICK_ON`).
- `StickPull`: a lever is pulled once it has gone out the travel (6% of its reach by default) from the lowest it has been since the last pull, past a rest zone of 0.12, and let go once it has come back that far from the furthest it got. An axis never seen near the middle (a trigger a pad reports at -1) is no lever.
- `Timeline`: each change of the buttons with its time; `take(t, now)` gives the buttons the game frame at time `t` reads. It may look `lead_ms` past the frame's time (8 by default), never past now. A press that began and ended since the last frame is read once. `assist_ms` holds a press on after it is let go (0 by default). `last_press` is the newest press let go: the ms it was held and the frames that read it, for the screen page's CONTROLS' TIMING box.
- `Options::clamped`: the lead from 0 to 50 ms, the assist from 0 to 100, the lever's travel from 1 to 50%. `controls.js` reads them back as kept (`gp_controls_option`), so a page shows what the module uses.

The keys of each layout are the shell's table (`gp_present::shell::keys`, written to `shell-keys.js`), picked out in `controls.js` (`LAYOUTS`).

The module shares no memory with the page: numbers in, numbers out (`src/abi.rs`).

## Four lanes

A game with four lanes names the device `lanes-4` in its model ([the model](model.md#input)): A, B, Select and Start, and `lane1` to `lane4`, left to right.

| Lane | Key | Or | Controller | Bit, as a pad's |
|---|---|---|---|---|
| `lane1` | D | left arrow | d-pad left, or the left face button | left (6) |
| `lane2` | F | down arrow | d-pad down, or the bottom face button | down (5) |
| `lane3` | J | up arrow | d-pad up, or the top face button | up (4) |
| `lane4` | K | right arrow | d-pad right, or the right face button | right (7) |

Two fingers of each hand on the home row. On a controller a lane is a direction, under either thumb: the d-pad's, or the face button on that side of the four, so two lanes at once are one press of each thumb or two of one. A is the left shoulder button and B the right one; no stick is a lane. D, F, J and K are the game's while it plays, so F is not full screen in such a game. The lanes are four bits of the one byte a frame holds for a controller, so an input log, a frames file, a `.presses` file and the canonical state are as they were; spans name them `lane1@70-74`, and a file written from frames says `left`, `down`, `up` and `right` for lanes 1 to 4. `crates/gp-exts/scratch/words` is played with them: its note is in the next lane each crossing.

## Buttons on a touch screen

A game lays out its own buttons for a touch screen in its model (`[input.touch]`, [the model](model.md#input)): a row along the bottom edge, each button one of its actions. The player draws them (`preview.js` `touchButtons`, `preview.css` `.touch-row`), so every page that plays the game has them: the public page, whose frame is the player, and the player on its own (`play/`). They show on a screen whose first pointer is a finger, from the first touch on any other screen, and with `touch=on` in the player's address; `touch=off` keeps them away.

- Each button is at least 64 by 72 CSS pixels, 8 apart, inside the screen's safe area (`env(safe-area-inset-*)`; the player's page says `viewport-fit=cover` and takes the screen's own width), and the picture is sized to end above the row: with the row showing and no scale asked for or kept, the picture fits the screen.
- The row and its buttons have `touch-action: none`, so a finger scrolls and zooms nothing, and no long press or selection starts there.
- Each finger is a press of its own, taken on `pointerdown` and let go on `pointerup`, `pointercancel` or the capture lost. Two fingers on two buttons hold both; two on one hold it until both are off.
- A finger is on the button nearest it across the row (`nearestButton`), so there is no dead gap between two.
- The press goes to the module with the event's own time (`controls.touchDown(bit, pointerId, e.timeStamp)`, `gp_controls_touch`), where it joins what the keys and the pads hold. A game frame reads it at the frame's own time as it does a key, and a tap that came and went between two frames is read once. Nothing holds it a fixed time.

The public page's own pad and buttons under the game (docs/web.md, "Phones") stay for what the row doesn't have, Start say: the frame tells the page the buttons it draws (`{gp: "keys", touch}`), the page leaves those out, and a layout with no directions has no pad. `crates/gp-exts/scratch/words` has a row of its four lanes; the page check's `touch` section presses two of them at once.

## The device last used

The module keeps what made the newest press: the keys, a gamepad or a finger (`gp_controls::Kind`, `gp_controls_kind`: 0, 1, 2). A key newly down is the keys, a button newly down on a pad is the pad, and a finger newly on one of the page's own buttons, or on the picture of a game that reads a pointer, is touch. Letting go changes nothing, and before any press it is the keys.

The player tells the game when it changes (`gp_input_kind`), and the game names its buttons by it:

- A text of the model picks its line by it: `pick = "input.kind"` ([the model](model.md), `present.text`), the first line for the keys, the second for a gamepad, the third for a finger. `words = ["D  F  J  K", "LEFT  UP  TOP  RIGHT", ""]` is a key's name, a pad's button, and a bare button.
- A hook reads it: `cx.input_kind()` gives `gp_sim::input::Kind::Keys`, `Pad` or `Touch`.

It is for what is shown only. It is no part of a frame's input, so no input log, frames file, `.presses` file or baseline holds it; it is not in the canonical state or its hash; a save doesn't keep it. A run with no device (`gp interp`, a baseline, a page's `run=`) reads the keys. A hook that changes the game by it, a counter or a body's word, makes a game that doesn't replay: nothing checks that.

The public page's legend follows it too: the frame says `{gp: "kind", kind}`, and the rows show key caps for the keys, a controller's buttons in words for a gamepad, and neither for a finger, which presses the rows themselves. `crates/gp-exts/scratch/words` names its four lanes this way (`crates/gp-web/tests/panels.rs`).

A model's sprites and HUD pictures don't pick by it yet: a key cap or a pad glyph is words in the theme's font, not a picture.

## The sound offset

What a person hears is later than the frame that played it, by the way the sound takes out of the device: tens of ms on speakers, 100 to 300 on wireless headphones. A game that judges a press against a song to 50 ms either way can't be played through that, so the shell keeps a sound offset in ms, -50 to 400, for the device (GitHub issue 459).

| Part | What |
|---|---|
| The setting | `sound_offset = MS` in the shell's settings file (`gp_present::shell::Settings::sound_offset`, [the shell](shell.md)), which the browser's storage keeps, so it is this device's. No model, state, save or recording holds it |
| Its first value | Two seconds into the sound, with none kept: `AudioContext.outputLatency + baseLatency` in ms where the browser gives them, 0 where it gives neither. A browser can't see past its own output, so wireless headphones read low: the calibration is for them |
| The settings screen | `Sound offset  < 120 ms >` for a game with sound, stepped 10 ms, and Find it by ear under it ([the settings screen](settings.md)) |
| Finding it by ear | The page plays fourteen clicks 600 ms apart on the sound's clock, and each press of a key, of a gamepad's button or of one of the page's own buttons on a touch screen is counted against the click nearest it on the page's (`gp_controls::Calibration`). After eight the offset proposed is the median of how late they were, so one stray press doesn't move it. The clicks are the screen's own and go where the game's sound goes |
| Where it is applied | The game's sound (`gp_sound_offset`, `gp_present::sound::RolePlayer::set_lead_ms`): a sound role that follows its counter (`follows`, [moves](moves.md)) is played the offset ahead of the counter, to the sample, so the song is heard where the game is and a press made to it lands on the frame it was meant for. Below 0 the song is behind |

Nothing of the game reads the offset: no press is moved, the frames a recording holds are the frames the game read, and a replay judges as the play did whatever the offset was. Only a song that follows its counter is moved; a sound started by a cue (a hit's effect) is heard the offset late, as before. The page also queues a frame's sound a little ahead of the sound's clock, which the calibration's clicks don't pass through, so a person who finds the offset by ear and still hears the song late steps it up by hand.

`scripts/web/page/controls.test.mjs` and gp-controls' `a_calibration_proposes_the_median_of_eight_presses` hold the median and the range; gp-present's `a_sound_offset_is_stepped_and_found_by_ear` the screen's lines and `a_long_song_is_where_its_frame_counter_says` the song ahead; the page check's touch section sets an offset through the page and finds one by ear with eight taps on the scratch game routine's row.

## Sticks and triggers

A game whose code reads a stick or a trigger names it in its model (`[input.axes.NAME]`, [the model](model.md)); its hook reads it with `ExtCx::axis(NAME)`. The six are `left_x`, `left_y`, `right_x`, `right_y`, `left_trigger` and `right_trigger`, of controller 1. A stick's axis is a whole number from -127 to 127, right and down positive; a trigger's is 0 to 127; at rest each is 0.

The number is made once, in `crates/gp-controls/src/analog.rs`, and is the input from there on: the frame holds it, a recording keeps it, and a replay reads no device. The dead zone comes out there (a stick inside 0.15 of its reach, measured round, is at rest, and just past it is 1; a trigger's is 0.05), so a game takes none out itself. Each game frame reads the newest value at or before its own time, as it does its buttons. A pad unplugged is at rest.

A key held is an axis at its end, for a person with no pad: the left stick is the game's own direction keys (and the d-pad), the right stick I, J, K and L, the left trigger Q and the right trigger E. I, J, K and L are a second controller's directions, which a game that reads a right stick gives up. A stick off its rest wins over the keys. The left stick still presses the d-pad's directions past half its way, in every game.

The left trigger rewinds on the page, and a trigger the game reads is the game's: Backspace rewinds.

## The pointer

A game whose code reads a mouse or a finger says so (`[input.pointer]`), and its hook reads `ExtCx::pointer()` (its place and whether it is pressed, none when it isn't on the picture) and `ExtCx::pointer_pressed()` (true on the first frame of a press). Its place is in the game's own units, whole pixels: the level's under it (`in = "level"`, the default) or the screen's (`in = "screen"`).

The page hands gp-controls where the pointer is on the picture and the picture's size on the page, and each frame reads one spot, in 2^24ths of the picture, so the size and the scale are gone. The game's module turns the spot into the game's place on the frame it is read for, in whole numbers, in one function (`gp_web::pointer::place`). That place is what the frame holds. The spot goes through the flat view's window, wide or not.

Under a theme's view that places what it draws, oblique, radial or a camera ([format v1](formats/format-v1.md)), the spot is the place the view shows (`gp_present::art::ground`). The view gives the lane, the distance and the height under the spot, and the place rule of a body's kind says which `x` and `y` those are. The game gets the pixel of the level that the foot of a body standing there is on, as a press on that foot gives in the flat view, so its hook reads one thing in every theme. In detail:

- The spot is on the ground, or on whatever height the rule names, not on the picture drawn over it: a press on a tall body's head is the ground behind it. A rule whose height is `y` makes its lane a wall, and the spot is on that.
- A spot on a drawn body is read by that body's rule, the front one first. Elsewhere the rule with the nearest place reads it, and of two as near the one the theme gives first.
- Where no body is, a rule's height given as `field:NAME`, a body's own height, is read as 0, the ground. A lane or a distance given as another field than `x` or `y` has no value there, and that rule reads presses on its own bodies only: a theme needs one rule without such a field for a press on open ground to reach the game.
- A lane goes half way to the one beside it, and an outer lane as far on its open side. A view with one lane has no width, so all its ground is that lane's.
- Where the lane is a band of rows, the view shows the lane and not the row. The place is the band's middle. A hook that asks whether a press is on a body compares lanes, not rows.
- What no part of the rule reads, the view doesn't show, and the flat view's pixel stands for it.
- Far from a camera one row of the picture is many steps deep, and the place is as near as the row tells.
- With `in = "screen"` the pointer is where the game's own screen has that pixel of the level.

A spot with no place of the game reads as off the picture: no pointer. Those are a spot at or above a camera's horizon, one on no lane, and one outside the level. A theme's screens that keep their cut rules, and a theme that gives nothing a place, are read flat.

A recording holds the place and not the spot, so a run played in one theme plays again in any other, and with no picture, to the same states.

A press that came and went between two frames is read once, where it was. A press made while the settings screen is open, or while the game is held, is not the game's.

On a touch screen a finger on the picture is the pointer and the pad under the game stays for the keys. A finger lifted is no pointer; a mouse is one while it is over the picture. The first finger down is the pointer until it is up.

## What a recording holds

| Format | With an axis or the pointer | Buttons alone, as before |
|---|---|---|
| The runtime protocol's input frame ([runtime protocol](runtime-protocol.md)) | `axes`, `pointer`, protocol 0.5.0 | The same bytes on the wire |
| An input log | `gp-input-log 2`: ` a:52,0,0,0,0,0` and ` p:120,88!` (`!`: pressed) at a frame's end | 0 and 1 |
| A frames file (`gp_runtime::frames`; the page's `run=`, a play kept from the page) | `gp-frames 2`, the same two words | `gp-frames 1` |
| A `.presses` file | `gp-presses 1` | `gp-presses 0` |
| A clip set | 0.6.0 | 0.5.0 |
| A model baseline | 0.2.0 | 0.1.0 |
| The canonical state ([the interpreter](interpreter.md)) | The part `GPAN` at its end | No such part: the same bytes and hash |

Each is written in its older version unless a frame has an axis off its rest or a pointer, and reads both. An axis in a file of the older version is refused.

As spans (a baseline's `holds`, `gp input-log generate --hold`, a `.presses` file) an axis is `left_x=52@10-60`, or a value a stretch, `left_x=52;53*4;50@10-15` (`*4`: four frames); a pointer is `point=120,88@30-34` over a place and `press=120,88@30-34` pressed there.

A stick in a hand is never still, and that is what a clip grows by. Measured on 600 frames (ten seconds) of made-up play, 2026-12-22:

| Play | `.presses` spans | Frames file |
|---|---|---|
| Buttons alone | 173 bytes | 1,812 |
| and a stick held at one value | 190 | 10,512 |
| and both its axes off by 1 either way each frame | 4,229 | 10,696 |
| and a stick swept round | 4,132 | 11,930 |
| and two sticks, a trigger and a moving pointer | 15,098 | 19,906 |

## What the page says

`inputRows` in `controls.js` makes the key hint's words, ALL KEYS' rows and the public page's How to play lines from the model's own (`hint`, the pointer's `pad`, and `[input.hints]` for a button): "left stick or the arrows: rolls the ball", "a press on the picture: sends the ball there (with a pad: roll it with the left stick)". A pointer with no `pad` says "needs a mouse or a finger". A game that declares nothing has the hint it had.

`crates/gp-exts/scratch/aim` is a game with a stick and a pointer and no button at all, kept for the tests (`just scratch`); `scripts/web/aim.sh` builds it for the page check's section `pointer`, with a made-up theme for each kind of view and one whose ground turns.

## What a page does

```js
import { LAYOUTS, openControls } from "./controls.js";
const controls = await openControls("gp_controls.wasm", "arcade");
controls.start();                      // polls the gamepads every pollMs
addEventListener("keydown", (e) => controls.keyDown(e.code, e.timeStamp));
addEventListener("keyup", (e) => controls.keyUp(e.code, e.timeStamp));
addEventListener("blur", () => controls.clearKeys());
// for each game frame, at its own time:
const buttons = controls.take(frameTime, performance.now());
// or, for a game that reads a stick or the pointer (preview.json's `input`):
controls.declare(cfg.input);
controls.point(x, y, width, height, state, e.timeStamp);  // 0 gone, 1 over, 2 pressed
const [b, axes, spot] = controls.takeInput(frameTime, performance.now());
controls.setOptions({ leadMs: 4 });   // a person's setting; controls.opts as kept
controls.lastPress();                  // {ms, frames} of the newest press, or null
// a button the page draws on a touch screen (preview.json's `touch`):
el.addEventListener("pointerdown", (e) => controls.touchDown(bit, e.pointerId, e.timeStamp));
el.addEventListener("pointerup", (e) => controls.touchUp(e.pointerId, e.timeStamp));
```

A button drawn on a page presses the game the same way. The public page's legend rows (docs/web.md, "The page's look") send the game's frame `{gp: "press", code, down}` with a key of the layout, and the player calls `keyDown` or `keyUp` with that code, so a click is read by the same rules as the key it stands for.

A late browser frame catches up four game frames at most; the frame's own time is the present less what is still owed.

## Where it stands

The screen page (`mechanic/screen.js`) reads buttons alone: it plays the original beside the model, and no original has a stick or a pointer. Its model frame plays a frames file of either version.

The public player (`preview.js`) and the screen page (`mechanic/screen.js`, the original beside the model) both read their controls this way, since 2026-11-25. The screen page's server serves `controls.js` and `shell-keys.js` from `scripts/web/page` and `gp_controls.wasm` from beside the player (`scripts/web/build-play.sh` builds both, or `$GP_CONTROLS_WASM`). On the NES layout a gamepad on the screen page is now the shell's table, as on the public page (A the bottom button, B the left and the right); the screen page had A on the bottom and the right, B on the left and the top. The screen page's GAME SPEED stays the page's own.

`scripts/web/page/controls.test.mjs`, run by the page's release check on the module as built for the page, plays fixed cases through it: presses read at each frame's own time, a tap between two frames read once, the lead and the assist, a lever let go on the first of its way home, two NES pads as two controllers, the four lanes' keys and buttons, two fingers on a row of the page's own buttons, which of the keys, a pad and a finger pressed last, the settings kept inside their ranges and the newest press's ms and frames.

The older mechanic page read the game's buttons this way too from 2026-11-25 until it was removed on 2026-11-27; the screen page is the one page now. As there, an NES gamepad's right button is B (it was A), and on an arcade layout the right stick taps too.

A game's own filter of its stick (a cabinet's four-way stick) is the game's: the model's hooks apply it, and its profile's switch turns it off (Tapper's `any_way_stick`).
