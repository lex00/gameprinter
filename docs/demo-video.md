# A demo video of a theme

A short video of a game in a theme, with its sound, made by a script from the clips the game's corpus already holds: nobody plays it live. The owner asked for it on 2026-11-25: "i need the ability to record a demo video with sound", about 20 seconds of play on each stage set and one special scene, with a few seconds of the original beside the theme and a fade from the one to the other.

The video shows the person's ROM's pictures and plays its sound. It is theirs to publish or not, and it is never committed.

## Recording a clip

```
node scripts/web/demo-record.mjs http://127.0.0.1:7796/mechanic/GAME/screen.html CLIP FROM TO PICTURES OUT.webm
```

`CLIP` is a corpus clip's id, `FROM` and `TO` its frames (0 at its start), `PICTURES` a theme's id or `game`. `gp serve` must be running, with the person's ROM chosen on its page.

The script opens the screen page with `?work=CLIP&from=FROM&to=TO&pictures=PICTURES&view=side`. That link option sets the corpus clip up on the screens, its frames played in a loop, as a gate card's LOOK AT IT does, and sets `document.body.dataset.work` to the clip's id once it is up. The script then draws the original's screen and the model's into one canvas, the original on the left, stands the clip at FROM (its frame bar moved there), waits until the page has drawn for a second with no frame more than 150 ms after the one before, and then starts `MediaRecorder` and lets the clip go in the same moment, the sound tapped where the page sends it to the speakers: the file's first picture and its first sound are FROM's, and it lasts TO minus FROM frames, with no pass played before it. (Until 2026-12-17 it recorded from the moment the loop came round to its first frame, which is when the page starts the model again and boots its board's sound: the page stood still for half a second or more while the sound went on, so the picture started late or held the clip's last frame, and about 14 to 21 of the clip's first frames were missing. GitHub issue 255.)

At the end the file is written again with its length (its pieces are written as they come, so it had none: `ffprobe` said N/A), and checked (`scripts/web/demo-check.mjs`): the frames in it against the frames asked, its length against the time asked, the first picture's time against the first sound's, any stretch of 0.25 s or more with no new picture, and the sound, which may be silent (under -60 dB, or no sound at all yet) for no 5 s stretch. A fault is printed as `NOT WHOLE: ...` and the script exits 1; a good recording prints `whole: ...`.

Both screens are in each picture of the one file, so they can't drift apart. Everything a demo shows of a clip is cut from it:

| Shot | From the file |
|---|---|
| The theme alone | its right half (`crop=iw/2:ih:iw/2:0`) |
| The original beside the theme | the whole picture |
| A fade from the one to the other and back | the halves blended, the share a function of time (`blend=all_expr='A*(0.5+0.5*sin(PI*T/2))+B*(0.5-0.5*sin(PI*T/2))'`) |
| A wipe | `blend=all_expr='if(lt(X,W*(0.5+0.4*sin(PI*T/2))),A,B)'` |

A recording made in a browser has uneven time stamps: bring each to a steady rate first (`-vf fps=30,settb=AVTB -af aresample=async=1`).

`GP_LEAD=N` before the command takes the clip from N frames before its start, as far back as its play reaches, and FROM and TO then count from there; the link option is `&lead=N`. The lead plays on the original alone: the model stands at the clip's own start until the lead reaches it (GitHub issue 260), so a lead shows the original's frames before the clip with no sound (the sound is the model's, and its track has nothing until the model plays), and the check says the sound starts late. A level's tune at a clip's first frame needs no lead: the tune missing there (GitHub issue 255, item 2) was the board's turn bit, set right since issue 258. A TO past the clip's end stops at its last frame.

The lead must land on the start of an earlier clip of the same play. The model is started from the original's state at the first frame taken, and it keeps step from a corpus clip's start; started in the middle of a level, or in the moment between two, it drifts or stands still (measured 2026-11-25: leads of 150 and 400 frames before a round's clip left the model on the level before it). `api/screen/work-clip?id=CLIP` gives each clip's `start` and `frames`: clips whose start plus frames is the next one's start are one play, and the lead is the difference of the two starts. Record from a later FROM to skip most of the earlier clip.

## Recording a run

```
node scripts/web/demo-record-run.mjs PAGE_URL MOMENTS.toml RUN FROM TO THEME OUT.webm
```

For a whole play from power-on, or for a game whose clips the screen page can't show in a theme. `PAGE_URL` is the link `gp theme look play THEME_DIR --game GAME --background` prints, on a computer that has the game's ROM. `MOMENTS.toml` is a file of `[[run]]` tables (the game's `theme-shots.toml`), `RUN` the name of one, `FROM` and `TO` the run's frames to record (0 at power-on), `THEME` the theme's id.

The script opens the page and puts two of its game frames side by side in control mode, the one in the game's own look and the other in the theme. Both get the run's presses and are stepped to the same frame on each tick of the game's clock (`GP_FPS`, 60 a second), and each picture of the file is drawn once both are there, so the halves can't drift. The frames before `FROM` are stepped at once and not heard. The sound is the themed frame's. The file has the same shape as a clip's recording, the original's look on the left, and is cut the same way.

A run's stages are best recorded one file each, `FROM` a few frames before the stage is set up: a contact sheet of a first recording of the whole run (`ffmpeg -i RUN.webm -vf fps=1,scale=480:-1,tile=8x8 -frames:v 1 SHEET.png`) shows where each begins.

## Recording a theme's scene

```
node scripts/web/demo-record-scene.mjs http://127.0.0.1:7796/mechanic/GAME/screen.html SCENE THEME OUT.webm
```

A theme's scene, such as its ending credits (`#+ scene NAME FILE`, started by a `#+ scene_when` rule or from the settings screen), plays only where a person plays the model, never in a clip shown or while the screen page records ([A theme's scene](mechanic-page.md#a-themes-scene)), so a recording of clips can't show it (issue 256). This script records one by its name, with its tune, from its first frame to its end. `SCENE` is the name its `#+ scene` line gives, `THEME` the theme's id. `gp serve` must be running, with the person's ROM chosen on its page and the model built (the screen page builds it as it opens).

The script serves itself a page of the game's folder (`demo-scene.html`) that holds the person's ROM for the model's frame, as the screen page does, so the game's sound board plays the scene's `tune` line, and puts the model's play page in the theme in it (`rebuild/index.html?files=here&theme=THEME`, keyboard play, where scenes play). Once the game is up it starts the scene by its name (`__gp.playScene`, as the settings screen's line does), lets its pictures be read and ends it with a key, then starts it again and records it until it ends by itself. Each picture the scene paints is copied to the recording's canvas, so neither the game's picture before it nor after it is in the file; the sound is the model's frame's.

The file is one screen, the theme's, at the theme's size (Last Call's credits: 2048 by 1920). It is written again with its length and checked as a clip's is, and the scene's run is checked too: started, ended by itself (not after `GP_SCENE_MAX_S`, 600), some pictures drawn, and its tune's frames (one a frame of the scene) the length of the recording, within a second or a twentieth: a browser too slow for the theme plays a scene slower. A good one prints `the scene NAME from its first frame to its end by itself: ...` and `whole: ...`; a fault is `NOT WHOLE: ...` and exit 1. `GP_LEADS`, `GP_MBIT`, `GP_BROWSER` and `GP_SETTLE_MS` are as for a clip.

Last Call's credits (2026-12-17): 82.3 s, 2470 frames, the tune 2470 frames of the board, sound from the first frame to the last, its first and last pictures the scene's.

## Cutting the video

```
python3 -I scripts/web/demo-cut.py PLAN.toml OUT.mp4
```

The plan lists the video's parts in order, and the script makes each with ffmpeg and joins them (1920 by 1080, 30 frames a second, unless the plan's `size` and `fps` say otherwise). It needs Pillow.

```toml
letters = "GAME/themes/NAME/theme/art/font"   # letter-A.png, letter-0.png, letter-x021.png
title_height = 96
letter_height = 32

[[part]]
kind = "card"
length = 7
lines = ["A TITLE", "A LINE UNDER IT.", { plain = "example.org/address" }]

[[part]]
kind = "shot"
file = "saloon.webm"     # a recording, beside the plan
show = "theme"           # theme, original, both, fade, wipe or whole
start = 0
length = 8
```

`show = "whole"` is for a recording of one screen, a theme's scene: the whole picture, not its right half.

A card's first line is large and the rest small, in the theme's own letters. A line written `{ plain = "..." }` is drawn as typed in a font file (`plain_font`, Menlo unless the plan names one): an address needs its small letters and its slash, which a theme's lettering may not have. With no `ground` in the plan, the frame takes the colour of the letters' own tile.

A recording's one screen larger than the video's frame (a theme drawn at six times a 256 by 224 game is 1344 high) is brought down to fit it.

A shot's `speed` (1 unless given, from 0.5 to 8) plays that many times as much of the recording in the shot's `length`, the sound faster with it at the same pitch: `speed = 3` with `length = 5` shows 15 seconds of the recording in 5. A shot's `swing` is the seconds a fade or a wipe takes to go from the theme to the original and back. A shot can also carry `[[part.bubble]]` tables (`at`, `for`, `x`, `y`, `text`, `tail`): a few words that pop up over the picture with a blip. `x` and `y` are where the tail points, as fractions of the game's picture; `tail` is `down-left` (the default), `down-right`, `up-left` or `up-right`. A shot's bubbles are drawn into one stream of whole-frame pictures and laid over the video once, since ffmpeg fails when two pictures are laid over a recording one after the other.

## A video of whole clips

```
python3 scripts/web/demo-rooms.py PLAN.toml record
python3 scripts/web/demo-rooms.py PLAN.toml sound
python3 scripts/web/demo-rooms.py PLAN.toml cut
python3 scripts/web/demo-sync-check.py OUT.mp4 WORK/plan.txt
```

For a video of long clips played whole, a room or a level each, where the cutter above makes short shots with words. Each clip part shows the theme's picture with a strip of the original game over it, a quarter of the picture wide and full height, that glides from one side to the other and back every `strip_period` seconds for the whole video, so the viewer sees the old art under the new everywhere in turn. Over the clip frames a part lists as `thin` (a bonus round, whose picture is one wide bar) the strip is half as wide. The owner asked for it on 2026-12-11 in place of the fade to the original: "an overlay strip that reveals the older game spanning 1/4 of the width of the screen and the full height", "maybe a thinner strip on bonus levels".

```toml
url = "http://127.0.0.1:7796/mechanic/GAME/screen.html"
theme = "NAME"
out = "video.mp4"          # paths are beside the plan unless they start at / or ~
work = "work"              # recordings, parts and the sync test's plan
size = [3840, 2160]        # as here unless given
strip_period = 48

[[part]]
card = "opening.png"       # a still picture
seconds = 7

[[part]]
clip = "GAME.CLIP.001"     # a corpus clip, recorded whole on its first pass
frames = 2284              # the clip's frames
thin = [[1674]]            # clip frames the strip is thin over: [from] to the end, or [from, to]
board = "work/board.wav"   # optional: the game's own sound over the clip's frames

[[part]]
scene = "credits"          # a scene of the theme by its name, recorded with its tune, shown whole
end = 80                   # optional: start and end, seconds of its recording

[[part]]
recording = "other.webm"   # a span of any other recording, shown whole, with no strip
end = 82.2
```

`record` records each clip part and each scene part that has no recording in `work` yet (a scene's is `work/scene-NAME.webm`, by `demo-record-scene.mjs`, again up to three times until it says it is whole), two at a time (more at once has given empty recordings). A clip made again under the id it had is served as it was (issue 260): give it a new id. `browser` names the Chrome to record with (`GP_BROWSER`), and `mbit` the recording's megabits a second (80).

`sound` is for a clip part with a `board` file. The page has played some levels without their tune or with a wrong one (issue 258), and nobody watching the picture can tell. The stage compares the recording's sound with the board's in 3 second windows and names the clips that match under 0.75 as a whole, or have 6 seconds with no match at all; `cut` takes those clips' sound from the board's file, at the recording's loudness and at the place the recording's own sound has. How the board's sound is made is the game's own affair: Tapper's auto-player writes it (`AUTOPLAY_AUDIO=FILE` with `--trace LOG FROM TO`, tapper/autoplay in the games repo).

`cut` starts each clip a fifth of a second after its room is first drawn, takes its sound the recorder's logged lead plus 0.04 s later, and writes the video and `WORK/plan.txt`. A scene part starts at its recording's first picture (or its `start`) and its sound is moved by its own logged lead the same way. Run the sync test on that plan before showing the video.

The Last Call video of 2026-12-11 is made this way: four clips, each a room's last level and its bonus round, then the credits (recorded by hand then; a `scene` part since issue 256). Its plan is not in a repo: the video shows the person's ROM's pictures.

## Text

A title card, a banner under a stage's name, a line about the original: each is a picture (a PNG drawn with a bitmap font, no smoothing) laid over the video with ffmpeg's `overlay` for a span of time. An ffmpeg built without freetype has no `drawtext`, and pictures keep the letters' edges hard either way.
