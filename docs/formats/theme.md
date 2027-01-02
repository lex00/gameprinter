<!-- Brought from game-printer's docs/formats/theme.md with the theme commands (wave 8 of the
port), which read and write this format. Paths under templates/GAME are a game's
folder in the games checkout in gameprinter (games/GAME). -->

# Themes

A theme restyles a game by role without touching its model (ARCHITECTURE.md, "Themes"). This page is the theme format and the stack format, version 0.1.3, how stacks resolve, the readability check, the Style checks, and where a theme is drawn. The Rust types in `crates/gp-theme/src/format.rs` are the definition. `schema/theme.json` and `schema/theme-stack.json` are generated from them, and a test fails when either is stale.

A theme is presentation only. It lives in the `present` side of every runtime: the generator's pictures, the web preview's canvas, the Bevy build's render crate, the CPU frames of `gp theme video` and `gp video`. Nothing in the simulation reads it, so no state hash can depend on it, and floats are fine throughout.

## Run it

```sh
gp theme check templates/mosshop                       # the template's own stack: each theme, readability, Style
gp theme check templates/mosshop --theme templates/mosshop/themes/paper
gp theme video templates/mosshop --baseline baselines/mosshop/stomp-then-pit.toml --themes -o /tmp/dusk.png
gp theme paint templates/mosshop -o /tmp/paper --id paper
gp-web-prep --themes templates/mosshop LIFTED OUT BASELINE...
```

| Option | Means |
|---|---|
| `--themes` | The model's own stack: the template's `themes/stack.toml`, then the player's `$GP_HOME/themes/stacks/<model>.toml` |
| `--stack FILE` | A stack file, its baked layers from the template's `themes/` and its personal ones from `$GP_HOME/themes/` |
| `--theme DIR` | A theme directory, as a personal layer on top; repeat for more |
| `--allow-unreadable` | Go on when the readability check refuses |

| Command | Options |
|---|---|
| `gp theme check` | All four; `--themes` when given none |
| `gp theme video` | All four |
| `gp-web-prep` | `--themes`, `--stack`, `--theme` |
| `gp video` | `--theme` only |

## A theme

A theme is a directory with `theme.toml` and the files its restyles name.

```toml
format = "0.1.0"
id = "dusk"
title = "Dusk"
license = "CC0-1.0"

[[palette]]
target = "world"
hue = -20.0
lightness = 0.7
tint = "#3a2a5a"
tint_amount = 0.25

[[effect]]
kind = "gradient"
target = "sky"
colors = ["#1b1440", "#d8604a", "#f4a85a"]

[[effect]]
kind = "particles"
style = "fireflies"
color = "#ffe27a"
count = 24
```

| Key | Meaning |
|---|---|
| `format` | `"0.1.0"`. A reader takes the same major and minor version with a patch no newer than its own |
| `id` | Lowercase letters, digits, `-` and `_`, starting with a letter. A stack names the theme by it, and it's the theme's directory name |
| `title`, `description`, `author` | For people |
| `license` | The theme's own license, an SPDX expression |
| `for` | Optional: the models it was made for, by `model.name`. A stack applying it to another model is refused, and so is a look drawn for one (`gp_look::looks::offered`, the lift). `gp theme check` checks the restyles' slot names against each (below) |
| `palette` | Live effects: palette rules (below) |
| `effect` | Live effects: picture, particle and screen effects (below) |
| `restyle` | Restyled assets (below) |
| `style` | The style guide Style checks measure against (below) |
| `audio` | Restyled audio: sound bank mappings by sound role (below; since 0.1.1) |
| `sound` | Sound replacements: a file for each of the model's sound roles (below; since 0.1.3) |

Unknown keys are refused, as in the model.

### Targets

Rules and effects name a target. It's a role from the model's role table, a role group from `gp_model::validate::ROLE_GROUPS` ([the model](../model.md), "Roles"), or `*` for every pixel. A theme names no sprite, tile or slot of a particular game, except in a restyle of a slot, so a theme made for one template applies to any other with the same roles.

Every pixel the presentation draws carries a role:

| Pixel | Role |
|---|---|
| A sprite's opaque pixel | Its entity's `role`, in every frame: each state's, each animation clip frame's, and each tile of its layout (`cells`) |
| A HUD pixel: its layer and its glyphs | `hud` |
| A level cell's pixel | The metatile's `item_roles` entry; a level built from objects takes its palette's `item_roles` entry instead |
| Color 0 of a level cell (the backdrop) | `sky` |
| A recording's pixel in `gp video` | None: only `*` rules apply there |

Core 0.3.1 requires `item_roles` on every metatiles and palettes slot, so every level pixel has a role.

### Palette rules

```toml
[[palette]]
target = "enemy"
replace = [["#f83800", "#20a040"]]
ramp = ["#000000", "#5a2e6a", "#ffffff"]
hue = 30.0
saturation = 1.2
lightness = 0.9
tint = "#e04a30"
tint_amount = 0.35
```

Each field is optional and they apply in this order. `replace` swaps exact colors; a pixel it matches keeps its new color and skips the rest. `ramp` maps each pixel's CIELAB lightness onto the colors from darkest to lightest, as a gradient map (two or more colors). `hue` adds degrees, `saturation` and `lightness` multiply (0 to 4), and `tint` mixes a color in `tint_amount` of the way (0 to 1, default 0.5).

In one theme, only the most specific rule for a pixel's role applies: one naming the role, else one naming its group, else `*`. Of two rules with the same target, the later one in the file applies.

### Effects

| `kind` | Fields | Does |
|---|---|---|
| `gradient` | `target`, `colors` (two or more) | The target's pixels drawn as a vertical gradient over the picture, top to bottom (a gradient sky) |
| `glow` | `target`, `color`, `radius` (1 to 3, default 1) | An outline of `color` at alpha 160 on transparent pixels within `radius` of the target's pixels |
| `particles` | `target` (an entity role or `screen`, the default), `style` (`fireflies`, `snow`, `rain`, `sparks`), `color`, `count` (1 to 256, per body for a role), `seed` | Particles over the screen, or around each active body of the role |
| `scanlines` | `strength` (0 to 1) | Every other row darkened |
| `vignette` | `strength` (0 to 1) | The corners darkened, with a smooth falloff from half way out |
| `tint` | `color`, `amount` (0 to 1) | The whole screen mixed with `color` |
| `crt` (0.1.2) | `strength` (0 to 1), `mask` (default true) | A television's picture: a dark gap under each line, the corners darkened, and with `mask` the columns tinted red, green and blue in turn (an aperture grille) |
| `grid` (0.1.2) | `strength` (0 to 1) | A handheld's pixel grid: a dark line between pixels |

Gradients and glows are drawn into the pictures. The overlay is one picture made from tint, vignette, scanlines, `crt` and `grid`, drawn over everything. Tint is drawn first and the CRT and the grid last, with the vignette and then the scanlines between them. A CRT or a grid needs more than one overlay pixel to a game pixel, so `gp_theme::Resolved::overlay_fine` draws the overlay at three to one each way and the Bevy build draws it over the view's size; at the view's size (`overlay`, which the web preview and the CPU composer use) a CRT is its gaps on every other line and its corners, and a grid isn't drawn. Particles are a pure function of the frame number, the view and the boxes of the bodies they follow, worked out in whole numbers by `gp_present::particles`: each one's place comes from a 32-bit integer hash of `(seed, index, salt)`. They are draws of the frame's list, a box of a colour each, which the page and the tools only paint. Before GitHub issue 337 the page had the formulas in JavaScript and the tools in floats; a particle now stands where they had it, or, where its place fell on a pixel's edge, on the next pixel.

### Bursts

GitHub issue 337. An effect of the model with an `emitter` ([model](../model.md)) throws a burst of particles where its event happened. What they look like is the large-art theme's: a `[[build.emitter]]` record of the same name ([theme-build.md](theme-build.md)), which makes art.txt's `#+ emitter` line. A theme with none of the name draws no burst, and `gp theme look check` names an emitter no effect of the game starts.

| Field | Meaning |
|---|---|
| `COUNT` | Particles, 1 to 256 |
| `LIFE LIFE` | Frames each lives, the least and the most, 1 to 600. Each particle takes its own from each range, by the seed |
| `SPEED SPEED` | In 256ths of a game pixel a frame, up to 64 pixels |
| `ANGLE ANGLE` | The way it starts out, in degrees: 0 right, 90 down, 180 left, 270 up. `180 360` is the half circle over the place |
| `PULL` | What each frame adds to its speed down, in 256ths of a game pixel; below 0 it rises |
| `FADE` | The frames at the end of its life over which it fades out; 0 none |
| `SEED` | Another seed is another burst |
| `W H` | Each particle's size in game pixels, 1 to 256 |
| `color=` or `art=` | A box of a colour, or a picture of the theme's |

Each particle is worked out in whole numbers from the frame and the place of the event, the emitter and its seed (`gp_present::particles`), so a replay and both painters have the same ones on every frame, and no run's state or digest knows of them. Two events on one frame throw two different bursts. A burst waits while a state freezes the world, ends when the level changes, and is drawn over the bodies and under the HUD's sprites. As with an effect's pictures, one under way isn't in a saved state: after a load or a rewind it is gone. At most 64 bursts run and 4,096 of their particles are drawn, the newest first.

Under a view that places ([format-v1.md](format-v1.md)), a burst is drawn at the place its body had when the event fired: at its depth, in front of what stands at that very place, and moved and scaled about the body's foot as the body is. A burst whose body has no place, and one at a head's hit (`at = "hit"`), is drawn where the game has it.

A theme with no art.txt has the `particles` effect alone, and an arcade board's own picture shows no bursts.

### Far layers

GitHub issue 338. A `#+ far_layer` line is a picture whose place reads the level's camera at a rate of its own: hills that slide slower than the level, leaves that pass faster in front of it. `gp theme build` makes it from a `[[build.far_layer]]` record ([theme-build.md](theme-build.md)). It is a theme's alone: no model, state or digest knows of it.

| Field | Meaning |
|---|---|
| `W H` | Its size in game pixels |
| `X Y` | Where its top left is in the level when the window's top left is the level's |
| `ALONG ACROSS` | Its rates left to right and up and down, 0 to 4096: 1024 moves with the level, 512 half as far, 0 never |
| `none`, `along`, `across`, `both` | The ways copies of it go on, edge against edge, across the window. A side that repeats is 8 pixels or more |
| `behind` | Behind the level and every body |
| `over` | Over the level and its changed cells, behind the bodies (but those the game draws behind the level) and the HUD |
| `front` | Over the bodies, under the words and the HUD's sprites |
| `lane LANE DISTANCE` | On a lane of the theme's view, sorted with the bodies and pieces that have a place ([format-v1.md](format-v1.md)). With no view it isn't drawn, and the build refuses it |
| `drift ALONG ACROSS` | Last on the line, and left out for most: it moves by itself too, that many 1024ths of a game pixel each game frame, left to right and down, or the other way below 0 (GitHub issue 499). Clouds that pass on a level whose camera never moves. One that repeats comes round with no end |

Layers of one `STAND` are painted in the order of their lines. With a draw-only wider window the camera is the wider window's, so a layer still slides at its rate of what the level does.

Its place is a whole game pixel: at half rate it moves one pixel for each two of the level. So its copies meet on the canvas's own pixels in both painters, and neither smooths a seam. A layer that drifts is placed to a sixteenth of a game pixel, so its seam can fall inside a pixel of the canvas: its picture is clear or soft at the sides that repeat.

A layer `behind` the level is seen where the level's picture is clear. gp draws a level of metatiles with a solid sky, so the theme says where the level is sky (GitHub issue 359):

```
#+ sky level-main.png
#+ sky level-main.png 0 0 512 208
```

`#+ sky SCREEN [X Y W H]` names the level's picture (`-`: every level's) and the box that is sky, in game pixels from the level's top left; with no box it is the whole level. A cell of 16 pixels at column C and row R is the box `16C 16R 16 16`. In the box each pixel of the level's clear color is clear, so a bush or a coin in a cell of sky stays. Ground that uses the clear color too is left out by the boxes. More lines add boxes. A theme with no such line is drawn as it was. The line is for the game's own picture of a level: one the theme draws itself (`pic level-NAME.png ART W H 0 0`) has the clear pixels its file has. `gp theme look check` names a sky that makes nothing clear.

A stage built from pieces has a backdrop, which covers it. `gp theme look check` names a layer that is covered on every level it is on. Where the game empties a cell (a coin taken), the layer is drawn over the cell as it was built, and the emptied cell's picture over that with its backdrop clear.

With `turn HEADING PITCH` at the end, the layer slides with a camera that turns too (`#+ view camera`, [format-v1.md](format-v1.md#a-camera-that-moves-and-turns); GitHub issue 326): hills at the horizon. The two are rates from 0 to 4096, and at 1024 it keeps to the horizon. `Y` is then its place when the camera looks level. It leans as the camera does. One that repeats goes round the camera a whole number of times in a turn, so a heading that comes round finds it where it was; one that doesn't is seen once in a turn, as a sun is. With `over` it is painted over the camera's planes, a sky of clouds and the ground, and behind every thing on them. With `behind` it is behind the planes.

### Restyled assets

```toml
[[restyle]]
target = "player"
file = "player.pix"
origin = "generated"
license = "CC0-1.0"
sha256 = "..."
generator = "gp theme paint --id paper --seed 1"
```

| Fields | Replaces |
|---|---|
| `target` alone (an entity role) | Every sprite of entities with the role, in every state and every animation frame (a sprite-set's frames too), with `file`, standing on the body's bottom edge like any sprite. A restyle by state or by frame is an open question |
| `slot` and `target` (an item role) | Every cell of that role in levels drawn from the metatiles slot `slot`, with `file`, 16 by 16 |
| `slot` alone | The slot's whole file. Only a tiles slot, with an indexed PNG of the slot's size, or (since 0.1.3) a `.pix` of three colors and transparent, whose color lines in order are the console palette's entries 1, 2 and 3 |
| `slot` and `entry` (since 0.1.3) | One entry of a layout slot (update strings: a stage's screen, the HUD's layer, a title) drawn as `file`, a picture the size of what the entry draws, in place of its tiles. Its opaque pixels keep the role the game's tiles gave them; its clear pixels are the backdrop (the HUD's are clear) |

| Field | Meaning |
|---|---|
| `file` | Relative to the theme's directory; absolute paths and `..` are refused. `.pix` (below) or `.png` (RGB or RGBA, 8 bits) |
| `origin` | `generated`, `uploaded` or `drawn` |
| `license` | An SPDX expression, as in `slots.toml` ([stubs](../stubs.md)). `LicenseRef-own-copy` is refused: a theme is shared, and art from someone's own copy of a game can't be |
| `sha256` | The file's SHA-256 in hex. A theme whose file doesn't match is refused |
| `generator`, `author`, `note` | Optional, as in `slots.toml` |

A restyle of a slot the simulation reads (`gp_interp::lifted::simulation_slots`) is refused, as `assets_place` refuses one.

### Slot names

A runtime passes over a restyle whose slot or entry its model lacks, with no word (`gp_look::present::art_themed`). That lets one theme serve two versions of a game, and it hides a typo. `gp theme check` checks each restyle that names a slot against every model in the theme's `for` list, or against the model checked when the theme has no `for` (`gp_theme::slots`, `crates/gp-theme-cli/src/theme_slots.rs`). It reads the other models from the templates beside the checked one whose `template.game` is the same (Donkey Kong JU and Original Edition are both `donkey-kong`). A model's entries of a slot are the `{ slot, entry }` pairs the model names and the entries its asset map lists for the slot's source asset.

| Case | Result |
|---|---|
| No model has the slot | Refused, naming the slot and the nearest real slot name by edit distance: ``REFUSED restyle 1 (sprite_tiles.pix): no slot `sprite_tile` in donkey_kong_oe; the nearest is `sprite_tiles` ``. Nothing is drawn |
| The slot's entries are known and no model has the entry | Refused the same way, with the nearest entry of that slot |
| Only some models have the slot or entry | A note naming which: ``note: restyle 3 (title_tiles.pix): slot `title_tiles` is only in MODEL_A; MODEL_B passes over it`` |
| A model in `for` has no template of the game beside the checked one | A note that it wasn't checked |

The check's JSON has `slots`, with an entry for each layer. The entry lists the models checked and those not found, and each finding (`restyle`, `slot`, `entry`, `refused`, `models`, `nearest`, `message`).

`.pix` is text pixel art, so a theme's small assets review and diff in git:

```text
pix 1
# a comment
size 16 16
. transparent
a #2a221c
b #5ca84e
................
....aaaaaaa.....
```

After the header and size come color lines (one character other than a space, then `transparent` or `#rrggbb`) and then `height` rows of `width` characters. `gp theme paint` writes them.

### The style guide

```toml
[style]
palette = ["#2a221c", "#5ca84e", "#9cd67e"]
max_palette_distance = 4.0
edge_density = [0.1, 0.8]
size_tolerance = 0.35
```

With a theme on, the contract's Style level measures art against the style guide of the highest layer that has one. With none, Style checks measure against the original art, as before.

### Restyled audio

Added in format 0.1.1, a remaster plays the model's notes through other instruments. Each entry names a target in the `sound` role group and a sound bank mapping file (docs/formats/sound-banks.md) in the theme's directory. The notes, and so the simulation, don't change; only the sound does.

```toml
[[audio]]
target = "music"
banks = "audio-banks.toml"
license = "CC0-1.0"
```

| Key | Meaning |
|---|---|
| `target` | `sound` or `*` (every sound slot), `music` or `sfx` (every slot of that kind of role), or a slot role (`music.level`, `sfx.game`) |
| `banks` | The mapping file, relative to the theme's directory; it must parse, and its banks are found in the theme's directory and the bank folders |
| `license` | The mapping's and its banks' license, an SPDX expression; never `LicenseRef-own-copy` |
| `note` | For people |

The highest layer with an entry that applies to a slot's role wins (`gp_theme::Resolved::audio_mapping`). The Bevy generator renders that slot's songs through the mapping (gp-sound-bank); without one they play on the APU. gp-mcp's `sound_edit` writes a theme's mapping when given `theme`, adding the entry if the theme has none (docs/sound.md).

### Sound replacements

Format `0.1.3` added a file for each sound role the model names (core feature `present.sound_roles`, `[[present.sound.roles]]`, docs/model.md), played on the role's cue in place of the model's own sound. While any layer replaces a role, the model's own sound (its bound songs, or a sound driver's APU writes) is silent, so with a file for every role a game's sound data isn't needed.

```toml
[[sound]]
role = "jump"
file = "jump.tune"
origin = "generated"
license = "CC0-1.0"
sha256 = "..."
```

| Key | Meaning |
|---|---|
| `role` | A sound role of the model |
| `file` | `.tune` (text notes, `gp_theme::tune`), `.wav` (16-bit PCM) or `.ogg` (Vorbis), relative to the theme's directory. A template's theme uses `.tune`, since a template holds only text |
| `origin`, `license`, `sha256`, `generator`, `author`, `note` | As in a restyle |

Every runtime plays them with one piece of code, `gp_present::sound::RolePlayer`: after each tick it reads each role's cue from the world (the role's counter test; a held role starts on its first frame and stops when the test fails) and acts on it from the next frame, as a game's driver takes the requests the last frame left, starts the role's samples (a music role replaces the music role playing, an effect starts again from its beginning, a looping role repeats while it plays), and gives the frame's 735 samples at 44,100 Hz, added and clipped to 16 bits. While a test of the model's `present.sound.silent_while` holds (feature `present.sound_silent_while`; Donkey Kong's attract demo, which asks for its tune with the channels off), nothing plays. The generator and `gp-web-prep` render each role's file to `assets/sound/roles/<role>.wav` (16-bit mono, 44,100 Hz); the Bevy build (its `audio` feature, on by default for `play`) and the web preview stream the player's samples as they stream a sound driver's, and while it holds any sound they work out no driver writes and play no bound song, so nothing reads the game's sound data. `gp theme video --wav FILE` plays the same player over a run and lists the frame of each cue.

A music role the model marks `follows = true` takes no cue (GitHub issue 440). On each frame its test holds, the frame of its sound that plays is its counter's value less one, 735 samples a frame, of its first take. So it is silent while the counter stands, as in a pause or a freeze, and after a state is put back or a rewind it is where the counter is: a song a routine is danced to stays with its actors. The cues text says it with a ninth word on the role's line, `follows`, which a page from before it refuses.

A `.tune` starts with `tune 1` and `step N` (frames a step lasts, at 60 a second). A tune that repeats while its role holds has `loop`. Then come the voices: `voice NAME WAVE VOLUME` (waves `square`, `pulse`, `triangle`, `soft`, `pluck`, `noise`, `thud`) and `notes` lines of `C4:2`, `-:1` (a rest) or `C4>G4:4` (a glide). It may also hold effects described by parameters, sfxr's way (Tomas Pettersson's generator, MIT, https://drpetter.se/project_sfxr.html; ours is our own code, `gp_theme::sfx`): `sfx NAME VOLUME key=value ...` with `wave` (`square`, `saw`, `sine`, `noise`), `freq` (a note or Hz), `slide` and `dslide` (semitones a second, and its change), `min` (the pitch it stops below), `attack`, `sustain` and `decay` (frames), `punch` (0 to 1), `duty` and `duty_sweep`, `vibrato` (semitones) and `vibrato_rate` (Hz), `arp` (semitones) and `arp_at` (frames), `repeat` (frames), `lowpass` (0 to 1, 1 open), `highpass` (0 to 1, 0 off) and `at` (the step it starts on). A tune holds voices, effects or both: `sfx zap 0.5 wave=square freq=C6 slide=-36 decay=12 duty=0.3`. It renders to the same samples on every machine at 22,050 Hz. The highest layer with a file for a role wins (`gp_theme::Resolved::sound_file`). How a game's kit names its roles and how the paper theme makes its tunes is in [the theme kit](../theme-kit.md).

## Themes found at run time

The settings screen ([the settings screen](../settings.md)) offers the themes a runtime finds beside it, and the one chosen is drawn from the next frame, with no restart: the simulation never reads a theme. What the runtime finds is a look, a theme already drawn for this game: a folder `themes/<id>/` with `look.txt` and the files of the build's `assets/` that the theme changes, under the same names (pictures, `present.txt`, overlays, and `sound/roles/<role>.wav`). A runtime shows a picture from the look's folder when the look holds it, else the build's own. The code is `gp_present::looks` (the manifest) and `gp_gen_bevy::looks` (drawing one).

```text
gp-look 1
id paper
title Paper
own_sound
file frame-0-0.png
file sound/roles/jump.wav
```

| Line | Means |
|---|---|
| `id`, `title` | The theme's id and title |
| `original` | The look of the lifted art and the game's own sound |
| `own_sound` | The game's own sound plays (the look replaces no sound role) |
| `file` | A file the look holds, relative to its folder; never absolute or with `..` |

#### A sound role's takes

A look gives a sound role its sound as `sound/roles/<role>.wav`, a 16-bit PCM WAV listed as a `file` line (a role is named in the model's `[[present.sound.roles]]` and the game's theme kit). Since 2026-11-14 (issue #30) a role can have more takes: `sound/takes/<role>.2.wav`, `<role>.3.wav` and on, each listed as a `file` line too. Each time the role starts the runtime plays its next take, in the order of their numbers, then the first again (`gp_present::sound::RolePlayer`, which counts the role's starts from the first frame, so a run played again from power-on plays the same takes at the same frames). `gp_present::looks::role_take` reads a file's role and take from its path.

```text
gp-look 1
id clay
title Clay
art art.txt
file sound/roles/jump.wav
file sound/takes/jump.2.wav
file sound/takes/jump.3.wav
```

The takes are in a folder of their own because of what a page from before them does: it plays every listed file under `sound/roles/` as the role of the file's name and stops loading the look's sounds at a name the game hasn't got, so `sound/roles/jump.2.wav` there would cost the roles listed after it their sound. It never reads `sound/takes/`, so it plays `sound/roles/jump.wav` every time and the rest of the look as before. A role needs its `sound/roles/` file for that reason: with only takes, a page from before plays nothing for it. No line of the manifest is new, so every reader of `look.txt` takes such a look as it is. `gp theme look check` lists each role's files and refuses the files a page can't play ("Sound" in its report).

| Runtime | Where it looks | What it writes |
|---|---|---|
| Bevy build | `assets/themes/<id>/` (the build's own), `themes/<id>/` beside the executable, and `themes/<id>/` in its data folder (docs/generator.md) | game-printer's `gen bevy` drew each theme in the template's `themes/` as a look, and `original` when the assets were lifted from a ROM (`[source] how = "rom"`) and the stack draws a theme |
| Web preview | `themes/index.json` beside its bundle, which a static host serves: `{"themes": [{"id": ..., "title": ...}]}`, then each `themes/<id>/look.txt` | `gp-web-prep` the same as the generator; the public page's in-browser lift draws the template's themes on the visitor's lifted art. A finished large-art look goes in as it is, from `themes/NAME/look.txt` or from `themes/NAME/theme/look.txt` beside its `package.toml`, as `gp theme look new` writes it (`gp_look::shown::look_dir`) |

The public page also lists the themes its registry offers for the game and installs the one chosen ([theme publishing](../theme-publishing.md)).

The build's own look is the one its stack drew (its top layer's id, or `original` with none). The settings list it first, then each look found, `original` only where the assets were lifted. Pictures are swapped by number, so a runtime refuses a look that draws other pictures than the build's (by name and number) when it is drawn. The overlay of a look isn't swapped yet; its particles are in its presentation. What a look changes is the pictures, the presentation and the sound.

### One theme for two templates

A template's `themes/<id>/` holds the theme, or only `same_as.toml`, which points at a theme folder of another template beside it:

```toml
theme = "../../../donkey-kong-oe/themes/paper"
```

The path is relative to the pointing folder and must name `TEMPLATE/themes/ID` in the same templates folder. The pointer is followed once (`gp_theme::same_as`): its target must hold `theme.toml`, and the theme's `for` must name the pointing template's model. Everything that reads a template's themes reads the target's files in the pointer's place:

| Reader | What it does with a pointer |
|---|---|
| `gp_theme::stack::load` | Loads the target; the layer's `dir` is the target, so restyle files are found there. A baked stack layer may name a pointer folder |
| `gp_look::looks::offered`, `gp-web-prep` | Offer it as a look like any theme, refused when `for` doesn't name the model. A pointer to a finished large-art look's folder offers that look as it is |
| gp-web-lift | The same, for the public page's in-browser lift. A pointer that doesn't resolve is listed in `looks_skipped` |
| `scripts/web/build-lift.sh` | Ships the pointer, naming the target by its folder in the bundle, when the target's template is in the bundle; otherwise ships the target's files in its place |
| `gp theme check` | Read the target (`--theme` may name the pointer folder) |
| `gp template check` | Accepts a `themes/paper/` that is a pointer whose target checks and whose `for` names the template's model |
| `gp package scan`, the asset-free scan | Read the target's files under the pointer's folder name, so a packed template stands alone |

A missing target is refused with the file and the reason, and so is a target that is itself a pointer (a chain or a loop). An absolute path and a path outside the templates folder are refused the same way. From 2026-11-04 to 2026-11-06 Donkey Kong's paper theme was kept once, in `templates/donkey-kong-ju/themes/paper/`, painted from Original Edition (the model with more slots) with `gp theme paint templates/donkey-kong-oe --for donkey_kong`; JU passes over the two restyles of slots it lacks. `templates/donkey-kong-oe/themes/paper/` held only `same_as.toml`. Since 2026-11-06 it is in `templates/donkey-kong-oe/themes/paper/` and for `donkey_kong_oe` alone, and the public page's lift ships a pointer to it for the Donkey Kong (JU) ROM the template loads to play (scripts/web/build-lift.sh). The tests are `gp_theme::same_as::tests` (made-up folders) and `gp_web_lift::tests::a_shared_theme_is_offered_on_both_models` (two made-up versions of Rivet Rodeo's template sharing one paper theme, each lifted, the two looks byte for byte the same).

## Large-art rules

A look's `look.txt` may name a rules file with `art FILE`: a large-art look, whose pictures are drawn bigger than the game's own (lex00/turnips is one). The rules are text, `gp-art 1` on the first line and one rule a line, read by `gp_present::art` in the game's module, so the page and any runtime built on gp_present draw the same frame; site/src/content/docs/themes.md lists every rule for theme makers, and the module's own comment holds the details. The rules a page reads changed over time in one way only: lines added since `gp-art 1` began start with `#+`.

A reader takes a line whose first word starts with `#` for a note. So a page built before a `#+` line passes over it and draws the look without it, where an unknown line of any other kind makes the page leave the whole look out ("its rules don't read"). A reader that knows `#+` lines passes over one it can't read the same way and keeps it in `ArtRules::skipped`, and `gp theme look check` names it as a problem by its line. New rules go in as `#+` lines, so a look that uses one stays offered on every page.

A picture is made at its box times the look's `scale`: `W` times `scale` pixels wide and `H` times `scale` high, for each line that draws it with no transform (`pic`, `timed`, `also`, `near`, `prop`, a `#+ in`, `on`, `with` or `when` rule, a sprite's frame, a `#+ play`, a `#+ piece` that isn't turned and a `#+ far_layer` with no `turn`). The page smooths a picture of another size into its box and the tools take its nearest pixel, so the two would show it differently (up to 205 of 255 apart, measured; GitHub issue 404). A picture made at its size is the same pixels in both. `gp theme build GAME THEME --check` names each that is not, and `--resize --write` makes it so ([theme-build.md](theme-build.md)). A sequence's picture that a `#+ made_at` line says is made smaller is held to that part of its box times the scale, and is smoothed into its box by both. A draw with a transform, a plane, a layer drawn by lines and a panel are smoothed alike by both, at any size.

A `pic` line's offset `DX DY` is not turned with a body the game draws flipped left to right: the picture is mirrored in its own box, and the box stays `DX` right of the body's top left (`gp_present::art`, `Painter::frame`). A picture as wide as its sprite draws right both ways. One wider than its sprite draws right both ways only when it reaches as far left of the sprite as right of it (`DX` of minus half of `W` less the sprite's width), so a part made wider for one side, legs of a kick reaching toward the body, is made as wide each side (GitHub issue 261). An `also` line's picture is turned with the body.

| Line | Means | Default |
|---|---|---|
| `#+ draw_scale N` | The scale the page draws the look at when no scale is picked: a whole number from 1 to 16, no larger than the look's `scale`. A look made at 8 that says `#+ draw_scale 4` is drawn at 4, and 8 is a pick on the settings screen's Scale line. Each frame the module gives the page carries it as `draw` beside `scale`, when it is smaller. One larger than `scale` counts for nothing, and `gp theme look check` says so | The look's own `scale` |
| `#+ hud_over` | The HUD's layer and the text in its background are drawn after the bodies (after their fading ghosts, before the dimmed wall, the props and the HUD's sprites), so a body standing on a HUD row doesn't cover its text | Without the line they are drawn under the bodies, as every look before it |
| `#+ hud_over ROW...` | Only those rows of the HUD, each 8 pixels from the screen's top (row 2 is y 16 to 24, as a HUD field's `at` numbers it); the layer is cut into bands of rows by clips, the text goes by its row. Several lines add up; one with no row takes the whole HUD | |
| `#+ in REGION pic BUILD ART W H DX DY` | A `pic` rule that holds only while the body is in the named region of the stage: the middle of its picture's bottom row inside the region's box, on the region's level | A body shows its other pictures |
| `#+ in REGION timed BUILD FROM TO ART W H DX DY ...` | A `timed` rule likewise, with the same options | |
| `#+ on SCREEN... pic BUILD ART W H DX DY` | A `pic` rule that holds only while the level picture is one of those screens (a board game's screen by its slot, or a board's stage of it, `SCREEN-N`); there it comes after any `in` rule that holds and before the plain `timed` and `pic` rules. `gp theme look check` refuses a screen the game hasn't got. `x=LO-HI` among the screens (a `pic` or `timed` rule only) holds it only while the body's left edge is at board x LO to HI, for a room with the same figure at both ends drawn facing each way (Tapper's loud club: the bartender drinks at kegs on the left and on the right) | The plain rules, on every other screen |
| `#+ on SCREEN... timed ...`, `#+ on SCREEN... also ...` | A `timed` or `also` rule likewise; on a screen where a picture has `on` `also` lines, they are drawn in place of its plain ones | |
| `#+ with PICTURE... pic BUILD ART W H DX DY` | A `pic` rule that holds only while the figure the body is part of shows one of those pictures: the body itself, or another sprite of the same board body (a guest's own sprite beside the hand every guest shares). A board body of one sprite whose picture a `with` rule names (a mug's half the board draws as an entity of its own beside each drinker) is part of the figure of the nearest body whose sprite touches it and shows a picture one of the part's own `with` rules names, and only where no touching body shows one, of the nearest body whose sprite touches it: a kicked mug falling past a bartender's legs nearer than his torso does not take the legs from the torso's figure while his torso still touches them (GitHub issue 262; tests `gp_look::board::tests::a_part_goes_with_the_figure_its_with_rule_names_though_another_is_nearer` and `a_part_body_beside_a_figure_takes_its_with_rule`). Such parts touching each other that one's `with` rules name the other of, where no body that is no part fits them, are one figure: a torso held to the legs of another pose and the legs to the torso, as a fit writes them for a cell whose pictures other cells own (GitHub issue 261; test `gp_look::board::tests::parts_held_to_each_other_are_one_figure`). Several `with` lines may give one name, one for each figure; `gp theme fit --large` writes them for a sprite code several figures' cells list, under whichever entity's name, and puts a figure's copy for another entity whose name another figure's cell fits beside that figure's line, never in its place. A copy an earlier fit placed under another entity's plain name (made-from.txt's `placed` line, a plain `pic` line) is made again by each later fit of that part, so fitting a pose again never leaves the original's sprite where the theme drew its own. A fit takes no plain `pic` line away for a part figures share: where it makes no copy under a name (made-from.txt's `not placed` line), a plain line the theme has for that name stays as it is with its file, whether a fit or a person wrote it and banked (`NAME@BANK`) or not; and the plain line of a name the fit writes held by `#+ with` stays beside the held line, as what draws that name where the figure isn't, with the fit's new size and offset when it names the fit's own file. A fit does not write that plain line where the theme has none. A part many figures share is drawn as one figure's picture only in that figure; a figure showing none of them draws the part by its other rules, the board's own sprite where it has none. It comes first, before the `in`, `on` and plain rules. A banked name in the list (`NAME@BANK`) matches only where the theme draws that picture by it. `gp theme look check` names a picture the game hasn't got | The part's other rules, in every other figure |
| `#+ with PICTURE... timed ...`, `#+ with PICTURE... also ...` | A `timed` or `also` rule likewise; where a figure shows one of a `with` `also` line's pictures, its `with` `also` pictures are drawn in place of the part's others | |
| `#+ with PICTURE*N... RULE` | A picture written with `*N` holds while at least N of the figure's bodies show it, and its sprite joins the figure beside it as a part does. A drink's beer is drawn from the board's bands this way, a picture for each count (`#+ with sprite-bonus_object-15*3 also ...`), so it keeps up with a guest who drinks at any pace. Written `NAME*N+DX` (or `-DX`), the bodies are counted DX right of the body the rule draws on, within 16 up or down, of any figure: a drinker's bands stand 12 right of him (`*3+12`), and on a crowded level another guest can stand nearer them. Written `NAME*N+DX+DY` (each offset with its sign), they are counted DY below that body as well, exactly: bands of one drink stand 2 apart, so `*1+0+6` on a band holds for every band but the lowest three. DX is the board's offset as it is, not turned with the body: Tapper's guest facing left has his bands 22 left of him, so that way is a line of its own (`*3-22`). Pictures joined by `&` in one word (`A*3+12&B*1+32`) hold only together, and the rule holds when any such word does: a drinker's bands counted only where his glass is on the same side, so a guest facing the other way beside him is not taken for him. A picture the build hasn't got never holds. |
| `#+ when COUNTER CMP VALUE... pic BUILD ART W H DX DY` | A `pic` rule that holds only on the frames every test holds: a counter of the game's model by its name, one of `<` `<=` `==` `!=` `>=` `>`, and a whole number, one test after another, as `room_react_when` and `counter_off` write theirs (one reader, `gp_present::art::tests_of`). A picture's `when` rules come first of all, in the order of their lines: the first whose tests hold is the body's picture, and when none holds its `with`, `in`, `on` and plain rules draw it as before. A counter the model hasn't got holds no test, and `gp theme look check` names it by its line with the counters the model has. A picture that differs by where the game is, where the screen and the sprite are the same: a counter top's mask drawn over a figure rising behind it, wood in one bar and red in the next, `pic sprite-bonus_object-4e art/mask-wood.png 32 32 0 0` with `#+ when shown == 1 pic sprite-bonus_object-4e art/mask-red.png 32 32 0 0` and `#+ when shown == 2 pic sprite-bonus_object-4e art/mask-steel.png 32 32 0 0` after it. For a sprite named in one colour bank (`NAME@BANK`), the plain line it falls back to is the one of that same name. The board gives the counters (`gp_look::board`, `Painter::frame_when`), so the page, `gp theme look coverage`, `gp theme video` and every other render draw the same; the wasm modules' exports are as they were | The picture's other rules |
| `#+ when COUNTER CMP VALUE... timed ...`, `#+ when COUNTER CMP VALUE... also ...` | A `timed` or `also` rule likewise: a `timed` one draws in its frames while the tests hold, and the next rule that holds draws outside them; on the frames a picture's `when` `also` lines hold, they are drawn in place of its other `also` pictures. A `when` line takes no `on`, `in` or `with` before its rule: those lines don't combine with each other either | |
| `also BUILD ART W H DX DY [from=A] [to=B] [every=N]`, `#+ also ...` | The `also` rule with the frames it is drawn on: only while the body has shown `BUILD` for `A` up to `B` frames, the count a `timed` rule uses (0 on the frame the body first shows the picture). With `every=N` the frame compared is the look's clock modulo `N`, as `timed`'s `every` is. Lines of one picture with ranges that follow each other are an overlay that changes while the body's own picture stays (a glass draining in a hand). `#+ on SCREEN... also` takes the same options. The plain spelling with an option is an unknown line to a page built before the options, which leaves the whole look out; `#+ also ...` is the same rule on a line such a page passes over | From 0 without `from`, without end without `to`; with none of them, every frame, as before |
| `#+ timed ...` | The `timed` rule on a line an older page passes over | |
| `transform=a,b,c,d,e,f` on `#+ timed` and `#+ also` | The picture squashed, turned or leaned: a point `(x, y)` from its foot, the middle of its bottom edge, goes to `(a x + c y + e, b x + d y + f)`, `a` to `d` in 1024ths and `e` and `f` in sixteenths of a game pixel. So `1280,0,0,768,0,0` is a squash with its foot on the ground. It is turned round with a body drawn flipped left to right, and takes the place of the picture's `#+ transform` line, which is about the middle | Drawn as it is |
| `#+ play ENTITY NAME FROM TO ART W H DX DY [over] [every=N] [transform=...]` | A picture of a pose sequence the game's own code starts by name (the model's `plays`, [the model format](../model.md)), for the frames `FROM` up to `TO` counted from the frame it started on: in the body's place, or with `over` over it, turned with it. A look with a line for a sequence draws all of it. The game's clip of it is not shown, and on frames no line covers the body shows what it would if it played nothing. With `every=N` the count goes round every `N` frames, so a sequence the game shows until it is stopped goes round at the look's own length (a gp from before the option passes over the line and draws the game's clip). So the lengths are the look's, longer or shorter than the game's, and the game's run is the same. The count is in the game's state, so a load in the middle shows the same picture. The count of a `timed` line is kept beside the game: a page opened on a save starts it over, and a rewind leaves it where it was. `gp theme look check` refuses a sequence the game hasn't got | The game's own clip |
| `#+ play_as ENTITY OTHER` | ENTITY takes OTHER's `#+ play` lines for every sequence name it has no line of its own for, so two entities with the same `plays` names show one set of clips ([moves](../moves.md#a-routine-in-a-game); GitHub issue 464). Once an entity | An entity is drawn only by its own `#+ play` lines |
| `#+ made_at PERCENT ENTITY [NAME...]` | The pictures of those sequences of `ENTITY` (its `#+ play` lines; all of them with no `NAME`) are made at `PERCENT` (1 to 100) of their box times the `scale`, for a body that is never drawn larger: an actor of a back row a camera draws at half size takes `#+ made_at 50 ...`, and its pictures are a quarter of the pixels to load and to hold (GitHub issue 448). Nothing drawn changes: a picture fills its box at any size. The first line that names a sequence holds for it. `gp theme build --check` holds the files to that size and `--resize --write` makes them so | The same picture: its box is filled either way |
| `#+ pack ENTITY NAME FILE` | `FILE` holds that sequence's pictures (its `#+ play` lines') one after another, as `gp theme build --pack` writes it ([theme-build.md](theme-build.md)): a page that reads a look's sequences apart reads the pack with one request in place of one a picture (GitHub issue 448). The pictures stay in the look and every line still names them, so nothing is drawn from a pack by name. `gp theme build --check` holds it to its pictures | The same pictures, read one by one |
| `#+ lit WHITE HALO COVER` | How a body in a routine's burst of light is drawn ([moves](../moves.md#a-routine-in-a-game); GitHub issue 447), each in hundredths: how far toward white at the burst's full, how much larger its halo is, and how much of the picture's cover the halo has. Once. `[build.lit]` makes the line ([theme-build.md](theme-build.md)) | 92, 14 and 50 |
| `#+ stands TALL` | A routine's actor is drawn at its place's size ([moves](../moves.md#a-routine-in-a-game); GitHub issue 465): each of its pictures so that TALL pixels of the picture are as tall as the place's `size`, about the middle of the picture's bottom edge. Once. `[build.stands]` makes the line | An actor is drawn at its picture's size, or by a view's depth Such actors are painted the farther first: by where each one's foot is on the screen, the lowest last. |
| `#+ emitter NAME COUNT LIFE LIFE SPEED SPEED ANGLE ANGLE PULL FADE SEED W H color=RRGGBB\|art=FILE` | What a burst of particles looks like that the model's `present.effects` starts by this name ("Bursts", below; GitHub issue 337) | No burst of that name is drawn |
| `#+ far_layer SCREEN NAME ART W H X Y ALONG ACROSS none\|along\|across\|both STAND [turn HEADING PITCH]` | A picture that slides with the level's camera at a rate of its own ([Far layers](#far-layers)); screen `-` is every screen | Not drawn |
| `#+ sky SCREEN [X Y W H]` | Where the game's own picture of a level is sky, clear for the far layers behind it ([Far layers](#far-layers)) | The level's sky solid |
| `#+ font NAME FILE`, `#+ font_licence NAME WORDS...`, `#+ type WHAT NAME SIZE RRGGBB [left\|center\|right] [own_size]`, `#+ type_edge WHAT RRGGBB WIDTH`, `#+ type_pop WHAT COUNTER` | A font file of the theme's, its licence, and what of the game's words is written in it, how large, in what colour and how lined up ([Fonts](#fonts)) | The game's words drawn in its own letters; a `present.text` not drawn |
| `#+ panel NAME ART W H LEFT RIGHT TOP BOTTOM [stretch\|repeat]`, `#+ panel_on WHAT NAME [pad=LEFT,RIGHT,TOP,BOTTOM] [least=W]`, `#+ panel_at NAME X Y W H [when COUNTER CMP VALUE...]`, `#+ bar COUNTER LEAST MOST X Y W H right\|left\|up\|down FULL [EMPTY] [when COUNTER CMP VALUE...]` | A box of any size from one small picture, its corners kept, and the words it is drawn under, as large as they need, or the place and size it has with no words ([Panels](#panels)) | The words drawn on nothing, and no panel without words |
| `#+ under ENTITY DX DY PIECE:FRAMES...` | A stage piece drawn under every body of that entity, whatever its pose: a board's body whose picture is named `sprite-ENTITY-CODE` (`gp_present::art::of_entity`). The piece's middle is `DX` screen pixels right of the middle of the body's picture box, and its top `DY` screen pixels below the box's bottom row (either may be negative); it keeps its own size (`stage_piece`'s `W H`, in stage pixels at the `stage` line's scale) and is not turned when the body is. Its picture is chosen as a `room_react`'s is: each `PIECE` in turn, held `FRAMES` game frames (1 or more), over and over, on the game's own frame number, so a clip replays the same. One draw for each body, after the room and its `room_react` pieces and before the board's picture and the bodies (`gp_present::art::Art::under_draws`); on a screen the theme leaves the board's, after the board's picture, so under the bodies the theme draws. Needs the `stage` line before it. `gp theme look check` names a piece no `stage_piece` line gives and an entity the game draws no body of | Nothing under the bodies |
| `#+ on SCREEN... under ENTITY DX DY PIECE:FRAMES...` | An `under` line that holds only on those screens; a plain `under` line holds on every screen, and each line that holds draws its piece | |
| `#+ show_through LOWER... under UPPER...` | A board game's pictures, by name (`sprite-ENTITY-CODE`, or `@BANK`): where the board draws a sprite of an `UPPER` picture in a later sprite entry than one of a `LOWER` picture (so over it), both drawn by the theme, and the upper sprite's colour number is 0 (see-through) where the lower one draws, the theme's `LOWER` picture is drawn again right after the `UPPER` one, cut to those screen pixels: what the board shows through the upper sprite, the theme shows too. A mask pixel (colour 8) of the upper sprite hides the lower one, as on the board | |
| `#+ mask_sprite PICTURE... [edge=art]` | A board game's pictures, by name (`sprite-ENTITY-CODE`, or `@BANK`), whose sprites hide what lies under them: a mask pixel (colour 8) draws nothing and keeps the sprites of earlier entries out, so the screen shows there (a door's leaf a figure walks behind). On each frame the board draws such a sprite, the theme's screen (its room, with the room's sliding and reacting pieces, or its picture of the screen) is drawn again, cut to the sprite's mask pixels, at the sprite's place in the board's order: after the theme's bodies of earlier entries and before those of later ones (`gp_look::board::BoardArt::mask_sprites`). On a frame without the sprite nothing is hidden, and a body of a later entry shows over it, as on the board. A theme whose bodies are bigger than the board's sprites is cut only where the board's mask is, so a figure standing beside the doorway shows whole where the board shows it whole. The cut is at the game's pixels, so at a large scale its edge steps a game pixel at a time. With `edge=art` on the line, the whole room is drawn again only on the mask's pixels more than a game pixel in from its edge; on every pixel within a game pixel of the edge, inside the mask or out, only the room's top piece there is drawn again (the piece of the room's last draw in that place, `gp_present::art::top_piece`), so its own clear pixels cut the figure as finely as the art is drawn. It is for a room whose top piece at the mask is clear outside its shape (a bar's end laid over the finished room); where the top draw is the backdrop or a shaded piece, the whole room is drawn there as without the word. The tests are `gp_look::board::tests::a_mask_sprite_hides_the_bodies_of_earlier_entries_behind_the_room` and `gp_present::art::tests::a_mask_sprites_edge_by_art_is_the_rooms_top_piece` | |
| `#+ room SCREEN... [sets=SET,...]` | An arcade game's screens built from the stage's pieces on their own cells (below, "Rooms"); the lines after it, up to the next `#+ room`, are those screens'. Needs the `stage` line before it. With `sets=`, only on a lift of those romsets | The board's own screen, or a `pic` line's picture of it |
| `#+ room_cells CLASS TEST...` | A class of the screen's cells: those for which every test holds | |
| `#+ room_fill CLASS PIECE` | The piece repeated over the class's cells at its own size, cut to them | |
| `#+ room_run CLASS LEFT MID RIGHT` | On each group of the class's cells, the two end pieces at its ends and the middle one repeated between, as tall as the group | |
| `#+ room_box CLASS PIECE` | The piece over each group of the class's cells. It and `room_run` are laid out by a panel's rule ([Panels](#panels)): a run is one with a left and a right edge and a middle repeated, each a piece of its own, and a box is one with no edges | |
| `#+ room_at CLASS PIECE DX DY` | The piece at its own size at each of the class's cells, moved `DX DY` screen pixels | |
| `#+ room_mask CLASS PIECE TEST... [edge=art]` | The piece on the class's cells, only on each cell's own pixels whose colour passes every test (as `room_cells` takes them); a piece larger than a cell repeats from the screen's top left as a fill's does. The cut is at the game's pixels, so at a large scale its edge steps a game pixel at a time. With `edge=art` the piece is laid on those pixels and on every pixel of the screen one game pixel round them, and its picture's own clear pixels cut it there, as finely as the art is drawn: for a picture clear outside its shape (an opaque one would cover a game pixel more than the original draws) | |
| `#+ room_react CLASS DX DY PIECE:FRAMES...` | A piece placed as `room_at` places it (mirrored with its cell), its picture chosen on each frame: each `PIECE` in turn, held `FRAMES` game frames (1 or more), over and over, on the game's own frame number, so a clip replays the same. It is not in the room's stage, which is painted once: the frame draws it after the room and before the board's picture (`gp_present::art::Art::live_draws`), and again in each `room_front` box, cut to the box. `pick=` is refused | |
| `#+ room_react_when PIECE COUNTER CMP VALUE...` | After a `room_react`, in its room: that piece in place of the cycle on the frames every test of the model's counters holds, tested as `counter_off`'s; the first such line that holds wins, and a counter the model hasn't got holds no test | The cycle |
| `#+ room_react_drift VX VY PER` | Once after a `room_react`, in its room: the piece moves `VX, VY` screen pixels (whole numbers, -64 to 64, not both 0) every `PER` game frames from where it is placed, by the game's frame number as its cycle is (at the stage's scale it moves a stage pixel at a time); once it has left the screen by one edge it comes back by the other, and it is cut to the screen. Where its cell is mirrored, `VX` goes the other way (`gp_present::art::room::Live::draw`) | It stays where it is placed |
| `#+ room_react_stagger N` | Once after a `room_react`, in its room: each placement of the piece shows the cycle `N` game frames (1 or more) further on than the placement before it, the placements counted in the order of their anchor cells, row by row and left to right in each row. With `N` no multiple of the cycle's length the placements are out of step. Only the cycle moves on: a `room_react_when` test holds for every placement alike, and a drift moves each by the game's own frame (`gp_present::art::room::Live::ahead`) | Every placement shows the same picture on the same frame |
| `#+ room_react_stagger N rows` | The same line with the word `rows` last: a placement's cycle is `N` game frames further on for each row of cells its anchor cell is below the screen's top row (row 0), whatever its place among the placements. The placements of one row of cells stay in step with each other and each row is `N` frames on from the row above it, so a long counter of many cells in a row changes as one and another row's counter at another time. Any other last word and the line can't be read | The plain line: each placement `N` frames on from the one before it |
| `#+ room_scroll PIECE DX EVERY` | In a room: every draw of that piece there (a `room_fill`'s, a `room_mask`'s, a `room_at`'s, a `room_box`'s, a `room_run`'s) slides sideways, `DX` stage pixels (right, or left when negative) every `EVERY` game frames (1 or more), on the game's own frame number, so a clip replays the same. Each draw keeps the place it was laid as its clip (a fill's rectangle of cells, a mask's run of pixels, else its own box) and the piece repeats at its own width inside it, so a second copy a width away fills the gap at the wrap. A scrolled fill's or mask's piece is laid from the screen's top left whatever its size. These draws are not in the room's stage: the frame draws them after the room and before the board's picture, with the draws of later lines that lie over them (`gp_present::art::Art::moving_draws`), and again in each `room_front` box. One piece (no `a|b` list), once for a piece in a room | |
| `#+ room_front C0 R0 C1 R1` | In a room: the room drawn again over every body, on every frame, in the cells from column C0, row R0 to column C1, row R1 (each 16 screen pixels square), with its sliding and reacting pieces cut to the box, so a wall a body walks or is thrown into hides it there. It hides every body in those whole cells, whatever the board's order; where the board hides a sprite only behind another sprite's mask pixels and only while that sprite is drawn, `#+ mask_sprite` says it as the board does | |
| `#+ room_place CLASS LANE DISTANCE over\|under [unplaced]` | In a room: the class's cells stand at a place (GitHub issue 307). On a screen drawn by place, the room is drawn again over them, cut to the cells, in depth order with the bodies that have a place: on LANE at DISTANCE, in front of a body at its very place (`over`) or behind it. With `unplaced` last, the bodies with no place are drawn just before it, so it hides them too. On a screen not drawn by place it draws nothing | |
| `#+ counter_off COUNTER [when COUNTER CMP VALUE ...]` | An arcade game's counter (the model's name) drawn by neither the theme nor the board while every test of the model's counters holds, always with none: `#+ counter_off score_2 when score_2 == 0` leaves Tapper's second score off through a one-player game (docs/formats/board-art.md, "Themes") | The board draws the counter as its model says |
| `#+ sprite NAME [depth N]` | A sprite: one thing the theme draws, made of parts that turn on and off, each of which can be a sprite with parts of its own ("Sprites", below). With `depth N` it is drawn after the bodies of lower depths in its group and before those of higher ones | Depth 0, the board's order |
| `#+ sprite_depth NAME N on IN\|IN...` | While any of those inputs is not 0, the sprite's depth is N in place of its own (the first such line that holds): `#+ sprite_depth guest 1 on drinking` brings a guest who starts to drink to the front, himself and his parts, whatever the board's order | Its own depth |
| `#+ sprite_anchor NAME BUILD...` | The game's pictures that are the sprite: a body showing one is drawn by its own rules as before and the sprite's parts with it | |
| `#+ sprite_input NAME IN pose BUILD...` | An input, 1 while the anchor shows one of those pictures | |
| `#+ sprite_input NAME IN claim BUILD at DX Y0..Y1 [left DX]` | An input, 1 while a body showing BUILD stands DX right of the anchor and Y0 to Y1 below it (the board's offset, not turned: `left DX` is the one while the anchor faces left). Every body it finds is the sprite's: neither its own rules nor the board draw it | |
| `#+ sprite_input NAME IN count BUILD at DX Y0..Y1 [left DX]` | An input, the number of heights such bodies stand at (two at one height count once), each body claimed as `claim` claims it | |
| `#+ sprite_input NAME IN counter COUNTER` | An input, the model's counter | 0 for a counter the model hasn't got |
| `#+ sprite_frame NAME K ART W H DX DY` | The sprite's own picture in frame K (1 or more), placed from its point as a `pic` line places its art | Frame 0, or one with no line: nothing of its own |
| `#+ sprite_frame NAME K left ART W H DX DY` | Frame K's picture while the anchor faces left, drawn as it is (not mirrored) where frame K mirrored would be | Frame K mirrored |
| `#+ sprite_slot PATH SLOT CHILD [under] [at DX DY] [on IN\|IN...] [frame IN\|K\|board\|every N\|age [N]]` | A slot SLOT on PATH (a sprite, or a slot of one: `guest/mug`) holding the sprite CHILD at its parent's point plus `at`, drawn while any input `on` names is not 0, in frame IN's value or K. `under`: before its parent's own picture. `frame board`: drawn as the body the first of its `on` inputs that finds bodies (`claim`, `count`) found, where the board draws that body and turned as it is, by CHILD's frame 1 placed as a `pic` line places its art, or with CHILD having no frames by the theme's own picture for that body; `at` is not used. `frame every N`: CHILD's frames 1 to its last in turn, each held N frames of the look's clock, over and over. `frame age [N]`: its frames 1 to its last in turn from the frame the anchor took its picture, each held N frames (1 without N), then the last held | Always, at the parent's point, frame 1 |
| `#+ scene NAME FILE [settings TITLE...]` | A scene the theme adds, by a name of its own (lowercase letters, digits, `-` and `_`) and its file in the theme folder ("Scenes", below). With `settings` and a title the settings screen has a row of that title that plays it | No scene |
| `#+ scene_when NAME [once] [after COUNTER CMP VALUE... then] COUNTER CMP VALUE...` | When the scene starts by itself, after its `#+ scene` line: on the frame the tests of the model's counters after `then` all hold when, the frame before, the tests after `after` all held; with no `after`, on the frame the tests come to hold. `once` is once for each time the page is opened. `#+ scene_when credits once after bonus == 1 shown == 0 then bonus == 0` starts `credits` as Tapper's bonus round ends, as Last Call does: the tests of one frame must hold together, and Tapper sets `shown` back to 0 at the round's end and `bonus` to 0 only 36 frames later (tapper.bonus.005), so `after bonus == 1 then bonus == 0 shown == 3` never fires | The scene plays only from its settings row |

A pose or a sequence can have more pictures in a look than in the game, for any lengths (GitHub issue 379). A picture shown while the body shows `BUILD` takes `timed` lines, with `every=N` for a loop on the look's clock. A sequence the game starts by name takes `#+ play` lines, with `every=N` for a loop from its start. One limit: a `timed` clip without `every` counts from when the body came to show that one `BUILD`, so on a pose the game shows with several pictures it starts over at each. `gp theme pose clip` writes the lines from a video ([the theme kit](../theme-kit.md), "A pose's clip from a video").

In a region a body's `in` rules come first, its timed ones that hold now and then its picture, before its other `timed` rules and its `pic`. A region's name is lowercase letters, digits, `-` and `_`; the regions are named in the game's level kit (docs/level-kit.md, "Regions of a stage"), never by coordinates in the theme. `gp theme look check` refuses an `in` line whose region the kit doesn't name; the build carries the kit's regions in `preview.json` and the page gives them to the module (`Art::set_regions`). Moss Hop's kit names one, `start`; Donkey Kong's and Tapper's name none yet. The art an `in` line names is numbered after every other art file, so a look without the lines numbers its files as before.

The HUD's sprites (a field drawn in a sprite palette, a HUD sprite) are drawn last in every look, over the bodies, so `#+ hud_over` changes nothing in a game whose HUD is all sprites (Moss Hop's); `gp theme look check` warns of that.

### On an arcade game

An arcade game drawn by its board's art (docs/formats/board-art.md, "Themes") takes the same rules, read and painted by the same `gp_present::art`, in the page's `gp_board.wasm` instead of the game's module. A rule names the board's pictures in place of the build's: a screen by its `board-screen` slot (`screen_saloon`), a sprite as `sprite-ENTITY-CODE` with the picture code in hex (`sprite-mug-4d`), a counter's digit as `counter-COUNTER-D` and a repeated tile as `counter-COUNTER`. Sizes and places are the board's picture's pixels (512 by 480). No rule line is new; the names are new values in the lines there were. A page built before them doesn't draw such a theme and draws nothing wrong: its arcade lift offered no finished theme, and its game's module refuses rules that name none of its pictures. A page with the board's names offers the theme in Settings, Theme and draws it.

#### Rooms

A theme never holds a picture of a room, as it never holds one of an NES stage: `#+ room` lines build a screen from the theme's pieces on the layout the player's own lift gives (`gp_present::art::room`). When the page's `gp_board.wasm` loads the rules it hands each named screen to the room as a grid of 32 by 30 cells (`BoardArt::screen_cells`), each with what the board draws there: the cell's tile code (0 to 1023), its colour bank and priority (0 to 3 each, from the screen's word), and the colours of its 64 pixels in the colours of the first look that shows the screen (the level's own, then its `looks` in order). The rules sort the cells into classes by those and lay pieces on each class. Nothing in the rules is a place on the screen, so the room has the original's layout and holds none of it.

```text
gp-art 1
scale 2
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

| Line | Means |
|---|---|
| `#+ room SCREEN... [sets=SET,...]` | The rules after it are those screens' (`board-screen` slots, as a `pic` line names a screen), up to the next `#+ room`. `sets=` names the romsets whose screens the rules were written on (anywhere on the line, names as a class's, by commas): the room is built only on a lift whose `source.toml` names one of them, and a lift that names no set takes no such room. Without it the room holds on every set. A screen two rooms name is the first's that holds on the lift's set; one no room holds keeps the board's own picture. Two sets of a game can draw the same screen with other tile codes, so a room whose classes test `tile=` is written for the sets it was tried on, and another room after it can take the other sets' codes. It needs the `stage` line before it: the room is drawn in the stage's pixels (`stage SCALE ...`, SCALE to a board pixel) over its backdrop gradient, with the pieces its `stage_piece` lines give |
| `#+ room_cells CLASS TEST...` | A class of cells (its name lowercase letters, digits, `-` and `_`, once a room). A cell is in it when every test holds. `tile=N` or `tile=LO-HI`: its tile code, decimal or `0x` hex. `bank=N`, `prio=N`: its colour bank, its priority. `col=LO-HI`, `row=LO-HI`: its place in the grid, counted from 0 at the top left (a cell of a room the board draws the same on both sides, told apart by its side). Several `tile=`, `bank=`, `prio=`, `col=` or `row=` tests hold when any one does. `!CLASS`: not in a class given before. A colour test as a stage's `floor` takes it (`A>B+K`, each side one of `r g b min max 0`) holds for the cell when at least `share=P` percent of its pixels (50 when not given) pass every colour test. A class with no test holds every cell |
| `#+ room_fill CLASS PIECE` | The piece repeated at its own size, its `stage_piece` `W H` in stage pixels, on a grid from the screen's top left, over the class's cells and cut to them: a wall, a floor, a sky. A piece one cell square (16 board pixels times the scale) goes cell by cell instead, mirrored where the board mirrors that cell's tile, so a class for each tile code and a piece for each skins a room tile for tile |
| `#+ room_run CLASS LEFT MID RIGHT` | Each group of the class's cells (cells side by side or one above the other) is a run over its box: `LEFT` at its left end and `RIGHT` at its right end, each as tall as the box and as wide as its art's shape makes it, and `MID` repeated between them the same way, cut there. `-` for none. Ends wider than the box share it. A counter, a bar, a shelf |
| `#+ room_box CLASS PIECE` | The piece stretched over each group's box: a door, a tap, a sign. A PIECE written `a|b|c` (in any room rule) is one of them, each as likely, picked by a seed the page gives each time it loads the theme (`gp_board_room_seed`), the same on every screen of the room. A rule ending `pick=NAME` (a name as a class's) picks by NAME in place of its list's text, so lists of the same length with the same NAME, in any room, pick the same place in each: `#+ room_at frame bar01|bar02 0 0 pick=painting` in the bars and `#+ room_box wall wide01|wide02 pick=painting` in the bonus room hang the same painting |
| `#+ room_at CLASS PIECE DX DY` | The piece at its own size (its `stage_piece` `W H`) at each of the class's cells, its top left `DX DY` screen pixels from the cell's, either one negative if need be. A class of the one tile each door or cask has once, its anchor, places each whole door or cask where the original draws it, even where its cells touch the next one's, which would make one group of them for `room_box`. Where the board mirrors the anchor's tile left to right, the piece and its offset are mirrored too, so a room the game draws mirrored needs no rules of its own |

`gp theme room draft DIR --game GAME --screen SCREEN` writes a room's first lines from the screen's cells on the person's own romset, so a theme starts from rules that cover every cell instead of a class written by hand for each tile. The tiles whose every cell the board draws in one colour (the commonest such colour) become `backdrop`, filled with one piece the whole screen's size. A group of touching cells the screen draws alike, tile for tile and mirrored the same, two or more times, with tiles found nowhere else on the screen, becomes an item (`item1`, ...): a class of its tiles with the backdrop under it, a class of its anchor (the first tile of the group it has once, unmirrored), and a `room_at` of one piece the group's size, offset back to the group's top left, laid last. Every other tile code gets a class of its own and a piece one cell square, which `room_fill` lays cell by cell and mirrors with the board, with a note of how many cells it has and the cell to draw it from (its first unmirrored one). The room line carries `sets=` with the lift's set, and the `stage_piece` lines name every piece under `pieces/SCREEN/` at the size it is laid; a theme with no `stage` line gets `stage 2 0 0 0 0 0 0`. The command prints the lines; with `--write` it puts them into the theme's art.txt, the pieces after its last `stage_piece` line and the room at the end, refusing a screen one of its rooms already builds on that set or a piece name it already has, and reads the result back as the page does before writing. Masks, front boxes, runs and centring are left to the theme maker (`crates/gp-theme-cli/src/theme_look/room_draft.rs`).

The pieces are drawn in the order of their lines, the last on top. A room is drawn in place of its screen as the stage over an NES level is: under every sprite, with the counters' cells the theme doesn't draw still the board's, and in place of any `pic` line for the same screen. A screen with no room keeps the board's own picture or its `pic` line. `gp_board_load_art` gives each room's draws beside the files (`"rooms": [[pic, stage], ...]`, a stage as `gp_art_stage` gives one), the page paints each into its canvas once, and the frame's `["stage", pic]` draw places it. A sprite of the board (Tapper's bar ends and taps are sprites, not cells) is themed by its `sprite-` name, not by a room.

The example was tried on Tapper's saloon from the owner's lift on 2026-11-16 (outside any repo): the doors, the four counters, the floor between them and the back wall each came out as their own class, with the floor's slanted left edge a staircase of cells. The taps on the right wall and the sign at the top draw the counters' browns, so they went to `counter` too and each got a run of its own; a theme that wants them drawn otherwise tells them apart by `tile=` from its own sheet. A cell is 16 board pixels square, so a room follows the screen's layout in steps of a cell: a slanted edge, like the floor of Tapper's saloon running back to the wall, is a staircase of cells, and a cell that is part floor and part wall goes to whichever class its `share` gives it. The tests read only what the lift holds, so a game whose screens draw two features with the same tiles and colours needs a theme that tells them apart some other way, which these lines don't have yet: a cell's neighbours, its row against another class's, or a region the game's kit names. `gp theme look check` builds every room as the page does and names, as a problem, a `room_fill`, `room_run` or `room_box` line whose class found no cell on a screen the game shows (it draws nothing there), and a piece no `stage_piece` line gives.

### Scenes

A scene is something the theme shows with the game held, as the settings screen holds it: a credits roll, a picture between two stages. It is made of the theme's own pictures only. The simulation doesn't read it and it doesn't read the simulation, so frame N of a scene is the same picture whatever the game is doing, and a clip scores the same with or without it.

The rules name it, `#+ scene NAME FILE`, and the file is text in the theme folder with `gp-scene 1` on its first line. `#` starts a note. Places and sizes are whole game pixels of the screen, from its top left, and speeds are sixteenths of a pixel for each frame, so 16 is a pixel a frame.

| Line | Meaning |
|---|---|
| `clear R G B` | The colour under every layer. Black without it |
| `before FRAMES` | The frames before the roll starts to move. A scene with no text lasts this long |
| `still X Y W H FILE` | A picture file of the theme in a box |
| `cycle X Y W H FILE:FRAMES...` | Picture files in a box, each held its `FRAMES` (1 or more), over and over: `cycle 96 120 64 64 scenes/wave-1.png:12 scenes/wave-2.png:12`. `-:FRAMES` is a step that shows nothing, here and in a `figure`, so a part can be there on some frames only: `cycle 96 120 64 64 scenes/spark.png:6 -:54` |
| `figure X Y N PICTURE:FRAMES... [flip]` | The theme's picture of a game picture, by the name its plain `pic` line has, with that line's art, size and offset, drawn `N` times that size (1 to 16) with the game picture's top left at `X Y`, cycling as `cycle` does. `flip` mirrors it where it is drawn |
| `slide X Y W H VX VY FILE [tile]` | A picture that moves `VX` across and `VY` down each frame from `X Y`, not both 0. Alone it leaves the screen by one edge and comes back by the other. With `tile` it repeats at its own size along the way it moves, with no gap: a row of hills, a sky |
| `roll LEFT RIGHT SPEED [scale=N] [small=N] [gap=G] [back=R,G,B,A] [pad=P] [hold=FRAMES]` | Once in a file. The text's lines are centred between `LEFT` and `RIGHT`, start under the screen's bottom edge once the `before` frames have passed and move up `SPEED` each frame. The letters of a `text` line are drawn `scale` times their size and those of a `small` line `small` times (1 to 16; `scale` is 1 without it, and `small` is `scale`), with `G` pixels between lines. `back` is a colour and how solid it is, each 0 to 255 (`back=0,0,0,128` is black, half see-through): a box of it is drawn behind each block of text, under the letters and over every layer, so the text reads over a picture. A block is the lines with no empty `text` line between them, and its box is as wide as its widest line and `P` pixels more on every side (4 without `pad`). With `hold` the roll stops when its last block is at the middle of the screen's height, and the scene ends `FRAMES` frames later; without it the last line rolls off the top |
| `text WORDS...` | A line of the roll, after the `roll` line. `text` alone is an empty line |
| `small WORDS...` | A line of the roll at the `small` size: a role over a name |
| `tune LATCH=VALUE...` | Once in a file. A tune of the game for the scene: bytes the scene's first frame writes to the latches (0 to 3) of the game's arcade sound board, in order, timed as the game's own requests reach the board, so the board's own sound program plays the tune from the player's own romset while the scene plays. A `VALUE` is a byte (`0` to `255`, or `0x` hex); `ROWS:N`, number N (from 0, decimal or `0x` hex) of the game's lifted `byte-rows` asset ROWS, every row's numbers in order, as a hook's `ext_rows` reads them; or `^MASK`, the byte the latch holds as the scene starts with MASK's bits turned over, for a board whose program hears a request by a bit that turns. Whether the tune loops is the board program's own doing |

The `still`, `cycle`, `figure` and `slide` lines are layers, painted in the order of their lines with the first at the back, and the roll is painted over them all. A letter of the roll is the theme's picture of the game's letter: the plain `pic` line named `letter-C` for a letter or digit `C`, or `letter-xHHH` with the character's code in hex for any other (`letter-x03a` is the colon), the names a board gives its text's letters. A space is a gap one letter wide. A theme can word a roll only with the letters it draws.

The scene ends when the last line of its roll has left the top of the screen (or its `hold` is over), or on any button; one its `#+ scene_when` rule started ends on no button in its first 2 seconds. Its frames are game frames, at the game's own rate (Tapper's 30 a second, Donkey Kong's 60).

A scene with no `tune` line is silent: the game holds, and so does its sound. With one, the page keeps the game's sound board as it is when the scene starts, every part of it (gp_arcade_play's `SoundPlayer::keep`), writes the line's bytes on the scene's first frame and runs the board a frame for each frame of the scene, its sound heard as the game's is. When the scene ends the sound still queued is stopped and the board is put back as it was kept, so the game's sound goes on from where it was, and the simulation never hears of it: the board is presentation, as the scene is. The file names where a byte is in the game, never a byte of a romset: a `ROWS:N` is read from the player's own lift where the scene plays, and a game whose sets keep the table at other places reads it from each. A game whose page plays no arcade sound board (an NES game's sound is the model's own synthesizer, which has no such line yet), a page built before the line, or a tune whose rows the lift hasn't got plays the scene silent and says why in the console.

The backing is a box behind each block, not one panel down the roll's column: on a trial over a painted room the panel dimmed a third of the picture and the figures beside the text for the whole scene, where the boxes leave the picture and the figures clear between blocks. A figure the text passes over is under the box while it passes. There are no groups of layers, no motion but a slide's straight line, and no figure at a size between whole multiples (a `cycle` takes any box).

```
gp-scene 1
clear 8 8 24
before 120
still 0 0 256 240 scenes/night.png
slide 0 176 256 64 -4 0 scenes/hills.png tile
figure 112 150 2 sprite-player-01:10 sprite-player-02:10
roll 16 240 8 scale=2 small=1 gap=4 back=0,0,0,128 pad=6 hold=180
text THANKS
text
small DRAWN BY
text A FRIEND
```

`gp theme look check` reads each scene file as the page does. It reports a file that is missing or has a line it can't read (with the line), a picture that isn't in the folder, a figure's picture with no plain `pic` line, a letter of the roll the theme has no picture of (with the line and the letter), a line of the roll wider than the roll, a `#+ scene_when` test of a counter the model hasn't got, a `tune` line on a game whose page plays no arcade sound board, a `tune` line that reads a `byte-rows` asset the game hasn't got or a number past its end (with the game's `byte-rows` assets and how many numbers each holds), a scene that no `#+ scene_when` line and no settings row starts, and a scene with no `before` and no text.

`gp theme look scene THEME NAME --game GAME` paints a scene's frames into a folder without the page: every 30th frame and the last, or `--every N`, or one with `--frame N`, at `--scale` picture pixels a game pixel, and with `--video FILE` those frames as one animated PNG. It reads the theme's files and the game's model, and no ROM. For a game no arcade board draws it needs `--size WxH`.

`gp theme look starts THEME --game GAME` says of each `#+ scene_when` rule whether it can start its scene, by playing the game's model and testing the rule on every frame with the page's own code (gp_present::scene::Starter), each rule on its own. It plays the model as written (the profile every score runs) from power-on with no input for `--frames N` frames (6000 by default: Tapper's model shows its attract logo at frame 53 and first turns back to it at frame 1,659, so that is the boot and three rounds of its attract), and each corpus clip (or each `--clip ID`) on the model from the clip's start straight through, as `gp clip score` plays it: the original from the clip's tape, or the emulator on your own ROM on this machine, translated into the model at the start, the original's random draws handed over. Only the model's frames from the clip's start on are tested, and the first frame after the start has none before it, as on the page after a load. Each rule is one of:

- fired: the run (the attract or the clip) and the model's frame it first fired on, with the frames since the run's start;
- never fired: its `after` tests held together on frames the model went on from, and its `then` tests never followed; the line counts the frames each `then` test held on among those that followed, so the test that never comes is named (`then bonus == 0 shown == 3` on Tapper: `shown == 3` held on 0 of 4,850);
- not checked: its `after` tests never held together on any frame played, so no run reached its moment and nothing is known of it: a clip that reaches it would say. A rule with no `after` is not checked when its `then` tests never held together, and never fired when they held only from a run's first frame;
- a problem: it tests a counter the model hasn't got, and isn't played.

It exits 1 on a problem or a rule that never fired, else 0. It reads the theme and the game and writes to neither. Each clip's counters on every frame are kept under `$GP_HOME/work/theme-starts`, keyed by this gp, the model and its hooks, the mapping, the ROM and the clip, not by the theme's rules: the first run plays every clip (for Tapper's 113 clips, 86 seconds on 2026-12-08 the first time, 56 once the clips' start snapshots and draws were kept, most of it the emulator, as no Tapper clip had a tape on that machine; the longest clip, 27,706 frames, is 40 of them), and a run after it with other rules reads the kept counters (about 2 seconds, most of it the attract) until the model, its mapping or gp changes.

The page plays a scene from its line on the settings screen, for keyboard and gamepad play: the game holds where it is, the scene's frames are painted in its place, and the game goes on from the same frame after (docs/mechanic-page.md, "A theme's scene"). A `#+ scene_when` line starts it by itself there too: the rule is tested after each game frame on the model's counters, outside the simulation, and never in test, `run=` or control mode. It is an edge, so the frame after power-on, a reset, a load or a rewind starts nothing, and `once` is once for each time the page is opened.

### Fonts

A theme can carry font files (TrueType or OpenType) and write the game's words in them (GitHub issue 335):

```
#+ font plate fonts/LeagueSpartan-Bold.otf
#+ font_licence plate SIL Open Font License 1.1, Copyright 2020 The League Spartan Project Authors
#+ type hud plate 8 ffffff
#+ type text:shout plate 14 ffd23c center
```

- `#+ font NAME FILE` names a file in the theme folder. `#+ font_licence NAME WORDS...` says what lets the theme carry it: the licence, whose the font is and where it is from. `gp theme look check` refuses a font with no licence line or a file that isn't a font. `gp theme look fonts THEME` lists each font with its file, size, licence, what is written in it and the keyboard's letters it lacks.
- `#+ type WHAT NAME SIZE RRGGBB [left|center|right] [own_size]` says what is written in the font. SIZE is an em in game pixels, to a sixteenth. WHAT is one of these, and the line that names the thing wins over the one for all of its kind:

| WHAT | Words | Lined up, unless the line says |
|---|---|---|
| `hud`, `hud:N` | The model's `present.hud.field`s, or the Nth from 0. Its letters in the HUD aren't drawn | In the field's own box of tiles: a counter right, other text left |
| `screen` | The `text` of the model's `present.screens`, over its place in the screen's picture, whose tiles there are filled with the screen's clear color first. A screen the theme draws itself is only written on | Left |
| `text`, `text:NAME` | The model's `present.text` ([model](../model.md)) | As the model says |

- `#+ type_edge WHAT RRGGBB WIDTH` gives words written in a font an outline (GitHub issue 487): WIDTH is how far out it reaches in game pixels, to a sixteenth and up to 4, one canvas pixel at least. Each letter is drawn again under the line in the outline's color, at every whole canvas pixel within the width of its own place, so no new picture is made and both painters draw it as they draw any letter. A width of 1 at scale 4 is 48 more draws a letter: an outline is for a few words, not a page of them.
- `#+ type_pop WHAT COUNTER` makes words written in a font larger by the model's counter COUNTER, in hundredths of their size, from 0 to 400: at 50 they are half as large again, their outline too. They stay lined up on their point, so centered words grow from their middle. The game says when: a counter set as the words appear and counted down to 0 makes them pop and settle. The look keeps nothing of its own, so a state put back shows the frame it showed.

What no line covers is drawn as in a theme with no font. A font whose file can't be read counts as not there, and the page says so in its console. A `present.text` is drawn only by a theme with a line for it: the game's own look, which has no typeface, draws none.

Words from the screen's corner are drawn over everything, the HUD's sprites too. Those in the level are drawn over the bodies and under the HUD. Under a view that places ([format v1](format-v1.md)), words on a body stand where the view puts the body's picture and are set at the size it has there. With `own_size` at the end of its `#+ type` line a text is the line's SIZE near and far, and so is the panel under it (GitHub issue 358); it still stands on the body's picture where the view's size would have it. `#+ place text:NAME LANE DISTANCE HEIGHT` gives a text a place of its own, for a body that has no picture. A place behind the camera draws no words.

The letters are drawn in Rust (`gp_present::font`, the crate fontdue), one picture for each letter at each size, made for the scale the page draws at. So a letter is put down one pixel to one, and both painters put down the same picture ([The two painters](format-v1.md#the-two-painters)). Letters are set by the font's `kern` table; pairs only a GPOS table gives aren't kerned, and there are no ligatures.

An arcade game's words are its board's cells, and its page draws none of these lines.

### Panels

GitHub issue 339. A panel is a box of any size drawn from one small picture: a speech bubble, a sign, a score plate. Its corners keep their size, and its edges and its middle are stretched or repeated between them:

```
#+ panel plate art/plate.png 24 24 8 8 8 8
#+ panel_on text plate pad=8,8,4,2
#+ panel_on hud:0 plate least=80
#+ panel_at plate 184 12 56 24
#+ panel_at plate 200 40 24 32 when combo >= 2
#+ bar score 0 400 104 16 72 6 right ffd23c 2a2440
```

- `#+ panel NAME ART W H LEFT RIGHT TOP BOTTOM [stretch|repeat]` names the picture, the size the whole of it has in game pixels, and how wide each of its edges is. A middle is left between them: 1 pixel at least each way, or 4 for one that repeats. `repeat` keeps the edges and the middle at their own size, laid again and again from the left and the top, the last cut where the far edge begins. `stretch`, when neither is said, draws each once.
- `#+ panel_on WHAT NAME` draws the panel under words written in a font of the theme's ([Fonts](#fonts)), as large as they are. WHAT names the words as a `#+ type` line does, and the line that names the thing wins over the one for all of its kind. The box is as wide as the line of words and as tall as the font says its letters may be, whatever the letters, and `pad` more on each side: its edges' widths when not said, so the words lie on its middle, and below 0 it stops short of them. `least` is the least width, for a plate that shouldn't change with its number: what is over goes where the words would grow. A panel is never smaller than its corners. Words that say nothing have none.
- `#+ panel_at NAME X Y W H` draws the panel with no words, at a place and a size of its own (GitHub issue 362): X Y is its top left from the screen's corner, -1024 to 1024, and W H its size, up to 1024 and no smaller than its corners, all in game pixels. With `when` and tests of the model's counters after it, written as a `#+ when` line writes them, it is drawn only on the frames they all hold; without, on every frame of every screen. A theme needs no font for it, and each line is a panel more.
- `#+ bar COUNTER LEAST MOST X Y W H right|left|up|down FULL [EMPTY]` draws a bar that fills from a counter of the model's (GitHub issue 461): a meter, a timer running down, a charge. X Y W H is its box as a `panel_at`'s, in game pixels from the screen's corner. The part of the box the counter has come from LEAST toward MOST is drawn with FULL, to the nearest canvas pixel: none of it at LEAST or under, all of it at MOST or over. `right` fills from the left edge on, `left` from the right, `up` from the bottom and `down` from the top. FULL and EMPTY are each a panel's name or a colour `RRGGBB`. EMPTY is drawn over the whole box, under the full part, and with none the rest is not drawn. A panel for FULL is laid over the full part only, its corners kept and squeezed while the part is smaller than they are; one for EMPTY needs a box no smaller than its corners. LEAST is under MOST, and a counter the model hasn't got leaves the bar empty. `when` is a `panel_at`'s. The bars are drawn after the panels at places of their own, in the order of their lines, so a `panel_at` is a frame round a smaller bar. The scratch game `words` (theme `plate`) has one that fills with its score.

A longer line makes the panel wider and leaves its corners and its height. It is drawn right under its words, so over what they are over. Under a view that places, it has the place and the scale of its words, its corners too: its own size under words with `own_size`.

A panel with no words stays on the screen where its line puts it, whatever the camera or the view does. It is drawn over the level, the bodies and the words in the level, and under the HUD's sprites and the words from the screen's corner. HUD text the game draws in its background is under the bodies, so under the panel too, unless `#+ hud_over` brings it over them. An arcade game's page draws these panels, and none under words, which it has none of.

`gp_present::art::panel` lays it out, and each part is a draw of the frame's list on whole canvas pixels: nine for one that stretches. `gp theme build` makes the lines from a `[[build.panel]]` record ([theme-build.md](theme-build.md)). `gp theme build` makes a bar's line from a `[[build.bar]]` record. `gp theme look check` names a panel no line draws (a bar's `FULL` or `EMPTY` draws one), words the game hasn't got or no font writes, a counter the model hasn't got (a bar's own and its tests' too), and a picture that isn't a whole number of times its `W H`.

### Sprites

A sprite is anything the theme draws as one thing: a guest, a mug, the beer in it. It has an ordered list of slots, each holding another sprite that shows nothing or one of its frames, so a guest holds a mug and the mug holds a beer, to any depth. The board still decides every place, pose and time: each frame the inputs are read from the bodies the board draws, and each part's frame comes from the inputs, never from a state of the theme's own (issue 169; the lines are read by `gp_present::art::sprite`).

```text
#+ sprite mug
#+ sprite_frame mug 1 art/drink/glass-24.png 48 32 -32 0
#+ sprite beer-rusthat
#+ sprite_frame beer-rusthat 1 art/drink/beer-rusthat-1.png 48 32 0 0
#+ sprite_frame beer-rusthat 2 art/drink/beer-rusthat-2.png 48 32 0 0
#+ sprite guest-rusthat
#+ sprite_anchor guest-rusthat sprite-customer-1f@0
#+ sprite_input guest-rusthat glass claim sprite-customer-24 at 32 0..0 left -32
#+ sprite_input guest-rusthat bands count sprite-bonus_object-15 at 12 -16..0 left -22
#+ sprite_slot guest-rusthat mug mug at 32 0 on glass
#+ sprite_slot guest-rusthat/mug beer beer-rusthat under at -32 0 frame bands
```

The guest is drawn wherever the board shows `sprite-customer-1f@0`, by that picture's `pic` and `also` lines, as any body. While the board draws his glass 32 to his right (32 to his left when he faces left), the mug is drawn in his hand, and under it the beer, in the frame the count of his drink's bands names. The glass and the bands are claimed: the board's picture leaves them out and their own `pic` lines draw nothing, so the drink is drawn once, by him.

- A slot's point is its parent's plus its `at`, and an anchored sprite's point is its anchor's picture box, so a frame's `DX DY` mean what a `pic` line's do. A part is drawn turned with its anchor, about the anchor's own picture, as an `also` picture is. Where a figure's left side isn't its right side mirrored (on Tapper the board puts a left-facing guest's bands a pixel further from him than a mirror would, and Last Call's left band is a picture of its own), a `sprite_frame NAME K left` line gives frame K's picture facing left: it takes the place the mirrored frame would, unmirrored, so it is the right frame's picture mirrored and then moved or changed where the two sides differ. A claim's offsets are the board's, which a turned guest doesn't turn, so a claim that reaches across him takes `left`.
- Inside a sprite the order is its `under` slots, then its own picture (an anchored sprite's is its body's, with the body's `also` pictures), then its other slots, each slot drawn whole with its own slots before the next. Slots never enter the paint order: a part draws with its parent, so a mug in a hand is in front of a guest standing over the glass, where the board hid the bands behind him.
- Among the bodies, a sprite takes its anchor's place in the board's order. `depth` comes before that order within a group (behind the level, the name table, the rest, in front): the key is (group, depth, the board's order), and a body that anchors no sprite has depth 0.
- A slot's `on` and `frame` read the inputs of the anchored sprite at the top, by name; a name it hasn't got is 0. A sprite anchored on nothing (the mug) draws only in a slot.
- A slot added on a path (`guest-rusthat/mug beer ...`) is that slot's alone: the shared mug holds nothing, and every guest's mug can hold its own beer. A path goes through the slots its lines add, not into the slots of the sprite a slot holds.
- Each line comes after the `#+ sprite` line of every sprite it names, and a slot after the slots its path goes through, as `#+ scene_when` comes after its scene. A line that names one not given before, an input given twice, a frame 0 or an option it can't read is passed over as any unreadable `#+` line, and `gp theme look check` names it. A sprite that holds itself, through any number of slots, draws 16 deep and no deeper.
- A name with no colour bank (`sprite-customer-24`) names the picture in every bank; `NAME@BANK` names that bank's alone. On an arcade game a banked name a sprite line gives is in the board's index of names as a `pic` line's is, so that bank of the code is drawn by its own banked lines.
- The art of the frames is numbered after every other file, so a theme without sprites numbers its files as before, and a frame with no anchor shown draws byte for byte as it did (`gp_look::board::tests::sprite_lines_that_anchor_nothing_shown_draw_the_frame_as_before`).

A page built before the lines passes over them and draws the theme without its sprites: on Tapper, each band and glass the sprite claimed is drawn by its own lines again. `gp theme look check` names, by its line, what the sprite lines read but don't hold together (`gp_present::art::sprite::problems`): a sprite with frames up to K and none for one below it, a slot showing a fixed frame its sprite has no picture for or taking its frame from an input whose sprite has no frame 1, a slot's `on` or `frame` input the anchored sprite at its top hasn't got, a sprite that holds itself through its slots, and a part no anchored sprite holds, which is never drawn. `gp theme look coverage` counts a figure's parts as the theme's: a body a sprite claims is the theme's on that frame, and where the board still draws a sprite a figure has as a part (an anchor, or what a `claim` or `count` input finds) because no figure took it there, it is listed as unclaimed.

A slot with `frame board` is a part the board places: a guest's thumbs-up hand, which the board draws as a sprite of its own beside him, is claimed by the guest's sprite and drawn as his slot, `#+ sprite_input guest thumb claim sprite-customer-22 at 32 0..0 left -32` and `#+ sprite_slot guest thumb thumb-guest on thumb frame board`, where `thumb-guest`'s frame 1 is his own hand's picture. It is drawn where the board draws the hand, turned as the board turns it, so it is where the hand's own `pic` line put it, now in the guest's order (`gp_present::art::tests::a_slot_framed_by_the_board_is_drawn_as_the_body_it_claimed`).

A part's frames can run by themselves, frames the original doesn't have (a fizz in a mug, a wave of a hand): `frame every N` on the look's clock and `frame age N` on the anchor's age, the frames its body has shown its picture. Both clocks are the one painter's (`gp_present::art::Painter`, its clock and each body's picture age, which `timed` and `every=` count too), which the page runs as wasm and every native render runs as itself, so a clip replays the same frames everywhere; the page's script only paints the draws it gets back (`gp_present::art::tests::a_parts_own_frames_run_on_the_clock_and_on_the_anchors_age`).

Not yet: skins for colour banks, and a check of a body two sprites claim on one frame; until then two sprites may both draw one claimed body. The tests are `gp_look::board::tests::a_guests_band_count_picks_the_frame_of_the_beer_in_his_mug`, `a_guest_facing_left_finds_his_drink_by_its_left_offsets_and_turns_his_parts`, `a_sprites_part_is_off_while_its_input_is` and `a_sprites_depth_orders_it_before_the_boards_order` and `a_sprites_left_frame_is_drawn_as_it_is_where_the_mirrored_frame_would_be` and `a_sprites_depth_on_an_input_brings_it_to_the_front_while_the_input_holds`, and `gp_present::art::tests::a_sprite_nests_three_deep_and_takes_its_frame_from_a_counter`.

## Stacks

```toml
format = "0.1.0"
model = "mosshop"

[[layer]]
theme = "paper"
scope = "baked"
enabled = false

[[layer]]
theme = "dusk"
scope = "baked"
```

| Key | Meaning |
|---|---|
| `format` | `"0.1.0"` |
| `model` | Optional: the model it's for |
| `layer.theme` | A theme id |
| `layer.scope` | `baked`: shipped with the template or fork as its default look, in its `themes/<id>/`. `personal`: only on this player's screen, in `$GP_HOME/themes/<id>/`, never shipped |
| `layer.enabled` | Default true |

A template's baked stack is `themes/stack.toml` and holds baked layers only. A player's stack for a model is `$GP_HOME/themes/stacks/<model>.toml` and holds personal layers only. `--themes` uses both, baked first.

### Stacking

`gp_theme::stack::resolve` applies the rules in this table.

| Rule | Detail |
|---|---|
| Order | Only enabled layers count. Baked layers come first in their order, then personal layers in theirs, so a player's themes sit on the template's look whatever the file's order |
| Where | A baked layer's theme must be in the template's `themes/` (its folder may be a `same_as.toml` pointer, above). A personal one is looked for in `$GP_HOME/themes/` first, then the template's |
| Once | A theme may appear once in a stack |
| Models | A stack naming a model, or a theme with `for`, must name the model it's applied to |
| Palette rules | Compose bottom to top: each layer's most specific rule for the pixel's role applies to the color the layers below made |
| Effects | Of the same kind and target, the highest layer's wins. Particles of different targets or styles all draw |
| Restyles | The highest layer with one for a role or slot wins, and lower layers fill what it lacks (the Minecraft resource pack rule, in [the stubs research](../research/asset-stubs.md)). A restyled pixel takes palette rules only from the layers above the one that restyled it |

The model's own art, original or stub, is the bottom of every stack.

## The readability check

`gp_theme::readability` measures the themed pictures by role, after the screen tint, and refuses or warns. Scanlines and vignettes darken foreground and background alike, so they aren't counted.

The background is every pixel with a `world` role, plus each level's backdrop color. Its dominant colors are the fewest most common ones covering 95% of it (at most 16).

| Group | Roles |
|---|---|
| player | `player` |
| enemies | `enemy`, `boss` |
| hazards | `hazard`, `projectile` |
| text | `hud`, `font`, `menu` |

| Measure | What it is |
|---|---|
| `distinct` | The share of the group's pixels at least 20 (CIE76 delta E) from every dominant background color |
| `contrast` | The WCAG 2 contrast ratio of the group's median-luminance color with the most common background color |
| Pair `delta_e` | The distance between two groups' mean colors |

| Verdict | When |
|---|---|
| refuse | A group under 25% distinct |
| warn | A group under 50% distinct; a contrast under 1.5 with under 75% distinct; two groups within delta E 10 of each other |
| ok | Otherwise |

A group the model has nothing of is listed as absent (Moss Hop has no text). `gp theme video` and `gp-web-prep` refuse a stack the check refuses, unless `--allow-unreadable`; `gp theme check` exits 1.

The thresholds are first guesses, set so Moss Hop's two themes pass and a theme that tints everything one gray is refused.

## Style checks

`gp theme check` measures each sprite the contract holds to Style against the style guide, through the `StyleMeasure` trait. `Deterministic` is the only measure now; an embedding model's distance is meant to sit beside it later, behind the same trait.

| Metric | Per | What it is | Passes when |
|---|---|---|---|
| `palette_distance` | Sprite | The mean CIE76 distance from each opaque pixel to the nearest palette color | At most `max_palette_distance` (default 12) |
| `edge_density` | Sprite | The share of opaque pixels with a 4-neighbour of another color or transparent | Within `edge_density`, when given |
| `size` | Sprite | How far the opaque pixels' box is from the entity's size, as a share of it | At most `size_tolerance` (default 0.25) |
| `size_consistency` | Role | The spread of `size` across the role's sprites | At most `size_tolerance` |

`gp theme check` exits 1 when a measure fails.

## Where themes are drawn

| Runtime | How |
|---|---|
| Generator pictures (`gp_look::present::art_themed`) | Restyles, then palette rules, gradients and glows, into each level picture, each sprite frame in each palette set and the HUD's pictures; a cycling color's tint by the `sky` role's palette rules; the overlay as `overlay.png`; the `particles` effects, each with the kinds of body it follows, in the presentation |
| Bevy build | The themed pictures; the overlay on the camera at z 50, at three overlay pixels to a game pixel with a CRT or a grid, one for each window width the widescreen option draws (`overlay.png`, `overlay-<width>.png`), and hidden while the player turns screen effects off ([the generator](../generator.md#picture-options)); particles as small sprites on the camera, made again each frame drawn. The sim crate is byte for byte the same with any theme |
| Web preview | The themed pictures; `preview.json`'s `theme` names the overlay. The module gives the particles with each frame's scene (`particles`), and `preview.js` paints them and then the overlay after the sprites |
| `gp theme video` and the editor's preview | The same pictures, composed on the CPU (`gp_theme::compose`) from the interpreter's world each frame |
| `gp video` | A recording's picture through `*` rules, screen particles and the overlay, after the frame is checked against the recording |

The proofs that a theme can't change the simulation: `gp theme video` prints the digest of the per-frame state hashes, the same with any theme. game-printer's `crates/gp-cli/tests/themes.rs`, not carried here, held it equal to `gp interp run`'s with each Moss Hop theme, and the generated sim crate byte for byte equal with and without a theme. game-printer's `just check-cycle` also ran `gen conform --themes` (the themed Bevy build against the interpreter, every frame) and `just web-mosshop themes` (both web builds with the theme, every frame's hash in the browser).

## Moss Hop's themes

| Theme | Tier | What it does |
|---|---|---|
| `templates/mosshop/themes/dusk` | Live effects only | A sunset gradient sky, cool dim ground, a brighter player with a warm glow, red-leaning enemies, fireflies, a light tint and a vignette |
| `templates/mosshop/themes/crt` | Live effects only | A television's line gaps, aperture grille and dark corners (`crt`, strength 0.7) |
| `templates/mosshop/themes/paper` | Restyled assets | Paper cutouts painted by `gp theme paint` from the model's roles: a palette change for `player` and `enemy`, a cell for `sky`, `terrain` and `goal`, as `.pix` files under CC0-1.0, with a style guide of the painter's colors |

Moss Hop's stack ships dusk on, and paper and crt off.

`gp theme paint` knows nothing about Moss Hop. It paints a sprite for each entity role the model has, at the size of the role's largest sprite, and a cell for each item role of each metatiles slot. Shapes and colors come from the role alone (a round creature for the player, a low one for enemies, spikes for hazards, a diamond for collectibles, a torn strip for terrain).

## Versions

| Version | Changes |
|---|---|
| 0.1.0 (2026-10-28) | First version |
| 0.1.1 (2026-10-29) | Added `audio`, the restyled-audio tier. A 0.1.0 theme reads as before; a theme that uses `audio` names 0.1.1 |
| 0.1.2 (2026-10-30) | Added the screen effects `crt` and `grid`. A 0.1.0 or 0.1.1 theme reads as before; a theme that uses them names 0.1.2 |
| 0.1.3 (2026-11-03) | Added `sound` (the feature: a file per sound role), a restyle's `entry` (a layout entry as a picture) and `.pix` for a tiles slot's restyle. A 0.1.0 to 0.1.2 theme reads as before; a theme that uses them names 0.1.3 |
