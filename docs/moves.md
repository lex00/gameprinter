# Moves

A move is a video of a performer, a dancer or anyone else, kept to drive a character later through a motion-transfer model (GitHub issue 379). `gp move` keeps the library: it adds a video, measures it, takes a reviewer's answers, and ranks the moves by how well each would drive a character. `gp theme pose clip --move NAME` drives a character's clip from a move ("Driving a clip"), and the clip's recipe keeps the move that drove it ([theme-kit.md](theme-kit.md#a-poses-clip-from-a-video)). `gp theme actor moves` keeps the moves one character does and makes his clips from them ("A character's set").

## The library

The library is `$GP_HOME/moves/`, one folder a move:

| File | What |
|---|---|
| `source.EXT` | The video as it came |
| `move.toml` | The record (`gp-move 1`) |
| `info.json` | yt-dlp's info, for a move fetched from a link |
| `sheet.png` | The contact sheet, once drawn |

Nothing of the library goes in a repo. `--library DIR` names another folder, and one inside a git work tree is refused. So is a sheet written into one.

## The commands

```sh
gp move add clip.mp4 --name spin --style footwork --rights mine
gp move add LINK --name spin-2 --style footwork --dry-run
gp move set spin --people 1 --whole-body yes --face yes
gp move sheet spin
gp move list --rights mine,licensed --style footwork
gp move show spin
gp move trim spin --best 6 --as spin-best
gp move trim spin --loop --as spin-loop
gp move measure spin
gp move ends --style footwork --sheet ~/ends.png
gp move drop spin-2 --yes
```

| Command | What it does |
|---|---|
| `gp move add LINK_OR_FILE --name NAME` | Adds a move and measures it. A file is copied in. A link (http or https) is fetched with `yt-dlp`, one video at a time: a playlist, a channel or a search is refused. The record takes the poster, the day it was posted, the platform and the title from yt-dlp's info. `--style`, `--dance`, `--kind original` or `remake`, `--rights`, `--note` and `--tag` say what it is. `--dry-run` prints what would be fetched and written and does neither |
| `gp move measure NAME` | Measures it again and writes the record, the performer's box and the loops with it. `--min SECONDS` is the shortest loop it looks for, 1 by default |
| `gp move set NAME` | Sets what a reviewer sees: `--people N`, `--whole-body yes` or `no`, `--face yes` or `no`. It takes `--style`, `--dance`, `--kind`, `--rights`, `--note` and `--tag` too |
| `gp move sheet NAME` | Draws 16 frames, evenly spaced, each with its time, the performer's box and a bar and `LOOP N` for each loop it is in, as `sheet.png` in the move's folder (`--out FILE` for another place) |
| `gp move list` | One line a move, the best driver first, with why it loses points. `--rights`, `--style` and `--tag` keep only some |
| `gp move show NAME` | The whole record |
| `gp move trim NAME --from S --to S --as NEW` | Cuts the span out as a new move, encoded again with its sound. The new move keeps which move and span it came from, takes the parent's link, poster, style, dance, kind, rights and tags, and is measured afresh. `--best SECONDS` picks the span of that length with no cut, the steadiest camera and the sharpest frames, and says which it chose. `--loop [N]` cuts the Nth best loop the measure found, the best by default, and the new move keeps that it is a loop of its parent and its seam. With no loop under a seam of 1.5 it cuts nothing: "no loop found; the best seam is X" |
| `gp move ends [NAME...]` | Compares the pose each move starts in with the pose each ends in, and says which moves can follow which ("The ends"). `--style` keeps only some, `--within N` says how alike, and `--sheet FILE` draws the groups |
| `gp move drop NAME` | Lists the move's files. With `--yes` it removes the folder |

`--json` gives each command's answer as JSON. A link needs `yt-dlp` and every command but `set`, `list`, `show` and `drop` needs `ffmpeg` and `ffprobe`.

## The ends

A move can follow another when it starts in the pose the other ends in. `gp move ends` measures that over the moves named, or the whole library, or one `--style`. It pays nothing and names nothing on a character.

An end is a move's first or last frame: the performer's box, grey, 32 by 48 pixels whatever the box. Facing left and facing right are two poses. Two ends are as far apart as the loop finder says two frames are, in times the usual step between two frames of the two moves. Under 3 they are alike (`--within N` for another number). That is looser than a loop's seam of 1.5: a group is a pose moves come near.

Ends that are alike are one group. An end joins a group when it is alike to any one member, so a group's farthest two may be over the number: the command says how far apart each group's ends are, and says so when that is the case. The groups are named A, B, C by size. The command prints:

- each move: `starts in A, ends in B`
- each group with its ends, the least, the median and the most they are apart
- the ends in no group, each with its nearest end
- the moves that can follow: the first ends in the group the second starts in, with the seam between those two frames

`--sheet FILE` draws one row a group, each end's frame in colour from its video, so a person sees whether a group is one pose. Each move's record keeps its two groups and the moves it was compared among (`[ends]`), and `gp move show` prints them. The names mean something only among those moves.

Moves trimmed from one video are compared over one box that holds all of theirs, so the same pose is at the same place. The copy is of the box and not of the body: a performer who stands elsewhere in it reads as another pose. Between two source videos the performer, the framing and the light differ too, so a number between them is rough, and the command says how many source videos it compared.

The style is the kind of dance, a genre, and the library is sorted by it. The dance is the one named dance, when it has a name.

## The measures

gp measures a move with ffprobe, ffmpeg and arithmetic on the frames. No detector is used. The frames are read grey, 320 pixels on the long side, at most 15 a second. A change is in grey levels, 0 to 255, between one measured frame and the next.

| Measure | What it is | What it means |
|---|---|---|
| `seconds`, `width`, `height`, `fps`, `audio` | From ffprobe | A driver is 3 to 30 seconds long |
| `cuts` | The times where the whole frame changes by 30 or more and by 3 times the usual change | A cut breaks the motion. A driver has none |
| `camera.border` | The usual change of the frame's outer tenth, cuts left out | Under 2 the camera is `steady`. Over it the camera moves, or the ground does |
| `blur.median` | The median frame's sharpness: the variance of its Laplacian | Under 40 the video is soft |
| `blur.soft_share` | The share of frames under half the median | Over a quarter, many frames are blurred, mostly by fast motion |
| `motion` | The change of the frame's middle half: its mean, its most and when, and the mean of each half second | The fast passages are where it is high |
| `performer` | The box of what moves, `x, y, w, h` in the video's pixels. A pixel moves when its grey level ranges by 24 or more over the move and by 3 times the usual pixel's range. The box is round the largest region of them that hangs together, with a tenth of its longer side added on every side | A clip the move drives is cropped to it. A move whose camera moves has none, and so has one where no one region moves or the whole frame does |
| `loop` | The spans that end in the pose they start in, three at most, the best first: `from` and `to` in seconds and the `seam`. Two frames a second or more apart are compared small, over the performer's box or the whole frame with none. The seam is how far the span's last frame is from its first, in times the usual step between one frame and the next: about 1 when the move comes round. Of the spans with a seam under 1.5, the best is the one whose two ends are most alike and whose next frames are too, so the motion goes on the same way and does not turn back. No two share a time, none has a cut and none is a pause. With none under 1.5 the record keeps the least seams | A clip that loops jumps at its seam when its driver does not come round. `gp move trim NAME --loop` cuts a driver that does. A shorter loop than a call's 3 seconds is played more than once ("A short loop") |
| `beats` | From the sound: when a sound starts (`onsets`), beats a minute (`tempo`) and the beats' times | An estimate. The tempo is the one from 50 to 200 that the loudness most repeats at, those near 120 preferred, so it may be half or double the real one |

A reviewer sets what gp can't measure: `people`, `whole_body` and `face_visible`. The sheet shows them at a glance.

## The score

`gp move list` gives each move a score. It starts at 70.

| What | Points |
|---|---|
| Each cut, three at most | 15 off |
| A moving camera | 20 off |
| Soft | 10 off |
| Over a quarter of the frames blurred | 10 off |
| Under 3 seconds | 20 off |
| Over 30 seconds | 10 off |
| One person | 10 on. Any other count, 30 off |
| The whole body | 10 on. Cut off, 30 off |
| The face shows | 10 on. Hidden, 10 off |

A reviewer's field not yet set shows as `?` and neither adds nor takes points.

## Rights

Each move says who may use it: `mine`, `licensed`, `asked` or `unknown`. A new move is `unknown`.

A move marked `unknown` or `asked` is for trials only. A released game's clips are driven only from moves marked `mine` or `licensed`. gp does not refuse on this: a clip driven by a move that is not `mine` or `licensed` prints a notice, in its dry run and its run, and `gp move list --rights mine,licensed` lists the moves a release may use.

## Driving a clip

`gp theme pose clip GAME THEME --actor ACTOR --pose POSE --move NAME` makes a character's clip from a move. It is one paid call to Runway, `POST /v1/video_to_video`. The call sends the move's video, the character's still as its reference, and a prompt. The character takes the performer's place and does the same movements with the same timing.

| Flag | What |
|---|---|
| `--move NAME` | The move. Not with `--video`, `--frames-dir` or `--task` |
| `--model` | `kling_4` (the default) or `kling_4_flash` |
| `--seconds N` | The clip's length. Default: the move's length in whole seconds, within the model's range. A longer move is cut to it |
| `--ratio W:H` | Default `720:1280`. Also `1280:720` and `940:940`, and on `kling_4` `1080:1920`, `1920:1080` and `1440:1440` |
| `--move-crop X,Y,W,H` | The part of the move's video that is sent, in the video's own pixels. `none` sends the whole frame. Default: the move's performer box |
| `--backdrop "WORDS"` | What is behind the character, in place of his flat ground |
| `--backdrop-picture FILE` | A picture of what is behind the character, in place of words |
| `--rate N`, `--count N` | How many pictures a second of the video the clip keeps, or how many pictures. Default: every frame |
| `--words "TEXT"` | More words for the prompt, if any |

**The driver.** ffmpeg makes the move's video ready: cropped, fitted whole inside the call's size at 720p, its sound dropped, 30 frames a second at most, cut to the seconds. Three seconds are under a megabyte. It goes in the call as a data URI, as the still does, and stays in the run's `clips/` beside the video that comes back. A move under 3 seconds is refused: trim a longer span.

**A short loop.** Most loops are under 3 seconds. A move cut with `gp move trim --loop` that is shorter than the call's least length, driving a clip that is to loop, is played whole turns until it is long enough: "driver: the 1.87 s loop played 2 times, 3.74 s". The call's seconds are the driver's rounded up, 4 here, and the cost is of that length. The cut keeps one turn of the video that comes back, the whole turn whose last frame is nearest its first, since a model settles after its first frames. It says which and each turn's seam. So the game's loop is one turn. The recipe keeps the turn's length and how many were played (`turns`), and the clip's candidate keeps the turn that was cut (`turn`): the video cut again keeps the same turn. `--start` or `--end` cuts another span.

**The seam.** A clip that is to loop (`--loop`) ends where its driver ends, so the driver decides whether the loop jumps. The dry run and the run print the driver's own seam, from its last frame back to its first: "driver seam: 4.4 times its usual step; `gp move trim NAME --loop` cuts one that returns to its start". Under 1.5 it prints the number alone. The set's `make` prints the same line for each clip that loops. Nothing is refused.

**The crop** is the move's performer box, so a performer who is small in the video fills the driver. The box is grown to the call's shape about its own middle and kept inside the video. It is never squeezed. The dry run prints the crop and where it comes from. A move with no box sends the whole frame, and the dry run says why. `gp move measure NAME` finds the box of a move added before gp looked for one.

**The prompt** is composed from the theme's prompt layers as any clip's is: the theme's `global`, its `lighting`, the character's description, your words, then the clip's own sentences. They say to replace the performer with the character from the reference image, that the character keeps its own body, proportions and look features and is not a person in a costume, the same movements and timing, the backdrop, no text and no other people or objects, a locked camera, and the whole figure in the frame with its feet on the floor.

**The backdrop** is the character's ground, one flat colour chosen as for any clip, and the cut keys it away by its hue. With `--backdrop` it is the words given, a plain studio say, and the clip's frames are kept whole: nothing is cut away, and each frame is drawn as tall as the still unless `--height` says another size.

One backdrop serves all of a theme's clips. The theme's prompt layers keep it in `prompts/theme.toml`, beside `global` and `lighting`: `backdrop` is the words, and `backdrop_picture` is a picture, a file of the theme's source by its path from there. A clip that names no backdrop takes the theme's, the picture before the words. The dry run says which was used.

A picture holds the setting better than words do: two clips made from the same words can come back in two different rooms. `--backdrop-picture FILE` sends the picture as the call's second reference, after the still. The clip's own sentence then says the setting is exactly the second reference image, unchanged, in every frame, and that the character stands on its floor. A game gives its own background this way. The picture is a PNG, a JPEG or a WebP of 5 MB at most as it is sent.

On a backdrop of its own the lighting speaks of "the setting" where it names the ground's background, and no shared sentence names the ground the still was made on. A clip on its flat ground keeps the refusal of words that ask for light of the ground's colour.

**The pictures.** A move-driven clip keeps every frame of the whole video, 24 a second from these models, and a loop is not cut short. Its length in game frames is the video's. `--rate 12` keeps fewer. The pictures are PNGs, so their size is the clip's cost to load: the dry run prints about how many there will be and about how large, and the cut prints what they are.

**The cost.** `kling_4` at 720p is 9.4 credits for each second of the clip, and 9.4 again for each second of the longer of the clip and the driver. At 1080p it is 14.1 and 14.1. `kling_4_flash` is 6.3 and 6.3, 29 credits at least, and gp asks it for 720p alone. The sum is rounded up: 3 seconds on `kling_4` are 57 credits, $0.57. The dry run prints the model, the seconds, the size, the move, the crop, the driver's length and size, the pictures, the backdrop, the layers, the prompt and the cost, and makes no call. A real call asks first unless `--yes`, and the run's ledger keeps its lines with the service's own estimate.

**The recipe** keeps the move's name and its video's sha256 (`driven_by`), the model, the seconds, the size, the ground, the backdrop or its picture's sha256, the crop, the prompt and its layers. `--redo` alone sends it again, and refuses when the move's video, the still or the backdrop's picture has changed. A still is the same once its pose is approved: the recipe keeps the theme's picture of it (`still_drawn`), which an approval does not change. An approved still is its approved candidate, kept in the run as it was made, and the theme's file is only how the theme draws it: a picture of the theme that a kept recipe of the run says drew that candidate is the same still, though the theme's file has since been written again (in another format, say). A recipe whose call sent a picture the theme no longer has is sent again from the approved candidate, never from the theme's copy, and the dry run names the file. Neither model takes a seed, so a remake is a new take. `--redo --model MODEL` sends the same recipe on another model: a draft made on `kling_4_flash` is made final on `kling_4`, and the new recipe keeps the model and task it was remade from (`remade_from`). A flash clip's dry run says what its final costs.

The video that comes back starts where the move does, not on the still. So the figure of the clip's first picture is drawn as tall as the still, with its foot where the still's is.

`--video FILE` cuts a kept video again for nothing. The cut takes the recipe of the call that made the video, whichever clip it was made for: a clip on a backdrop stays whole with no `--backdrop` said again.

## A character's set

A character's set says once which moves he does. `gp theme actor moves` shows what is made, what is missing and what the rest costs, and makes the missing clips on one yes.

```sh
gp theme actor moves add mygame paper fox-spin --actor fox --move spin --pose spin --loop
gp theme actor moves defaults mygame paper --actor fox --backdrop "a plain grey studio"
gp theme actor moves status mygame paper --actor fox
gp theme actor moves make mygame paper --actor fox --dry-run
gp theme actor moves make mygame paper --actor fox --final
gp theme actor moves recut mygame paper --actor fox --rate 12
```

The set is `THEME-src/moves/ACTOR.toml`, in a folder of its own beside `actors/`. Every file of `actors/` is read as an actor, and an actor's record takes no table it does not know. So the set stays out of both, and nothing that reads an actor changed.

```toml
format = "gp-moves 1"
actor = "fox"
model = "kling_4"
draft_model = "kling_4_flash"
ratio = "720:1280"
backdrop = "a plain grey studio"

[[clip]]
name = "fox-spin"
move = "spin"
sha256 = "5f2c..."
pose = "spin"
loop = true
crop = [40, 0, 240, 240]
seconds = 4
```

| Key | What |
|---|---|
| `model`, `draft_model` | The models a final and a draft are made on. Default `kling_4` and `kling_4_flash` |
| `ratio`, `backdrop` | The videos' size and what is behind the character, for every clip |
| `backdrop_picture` | A picture of what is behind the character, a file of the theme's source by its path from there. It goes before the set's words. With neither, a clip takes the theme's backdrop |
| `rate`, `count` | How many pictures a second a clip keeps, or how many pictures. With neither it keeps every frame |
| `clip.name` | The clip's name, its folder under `theme/art/clips` |
| `clip.move` | The move's name in the library |
| `clip.sha256` | The move's video the clip was last made from. `make` writes it |
| `clip.pose`, `clip.play` | What the clip is shown for: a pose, or a sequence the game starts by name (`ENTITY.NAME`) |
| `clip.loop`, `clip.crop`, `clip.seconds`, `clip.words` | `gp theme pose clip`'s `--loop`, `--move-crop`, `--seconds` and `--words` |
| `clip.backdrop`, `clip.model`, `clip.rate`, `clip.count` | The clip's own, in place of the set's |

| Command | What it does |
|---|---|
| `add CLIP --move NAME --pose POSE` | Puts a clip in the set, or changes the one of that name. `--play ENTITY.NAME` in place of `--pose`. `--rate` or `--count` says how many pictures it keeps. It refuses a move the library has not got and a pose the game has not got, and prints the move's rights |
| `drop CLIP` | Takes a clip out of the set. Its pictures stay in the theme |
| `defaults` | Sets `--model`, `--draft-model`, `--ratio`, `--backdrop`, `--backdrop-picture`, `--rate` and `--count`. An empty value takes one off |
| `status` | One line a clip: its state, the model it was made on, its move's style and rights, its pictures with how many a second and their size on disk, and what a draft and a final of it cost. A clip not yet made shows about how many pictures it would have. Then the clips of his the set does not name, and the totals. `--json` gives the same |
| `make` | Makes each missing and stale clip. `--draft` (the default) makes them on the draft model. `--final` makes them on the final model and sends each draft's recipe again on it (`--redo --model`). `--only CLIP,...` names the clips, `--budget CREDITS` stops before a call would pass it, and `--dry-run` prints each call and the total |
| `recut` | Cuts each made clip again from the video the run keeps, at the set's rate or `--rate N`: no call and no credits. `--only CLIP,...` names the clips and `--dry-run` writes nothing. The theme plays each new cut at once, and it waits on the pending page. An approved clip's approval stays on its earlier cut until the owner judges the new one, and `status` says `not judged` under it |

A clip is `made`, a `draft` (made on the draft model), `missing` or `stale`. It is stale when the move's video, the still or the backdrop's picture is not the one it was made from, or when another move drove it. Approving the still does not make its clips stale.

Each clip is one `gp theme pose clip --move` with the entry's flags, run in the same process. So a cost in `status` is the cost that clip's own dry run prints. `make` asks once for the whole cost, or takes `--yes`. It stops at the first clip that fails and says what was made and what was not. The same command goes on from there: a video the ledger has paid for is cut, or its task taken up, with no new call. An approved clip that is stale is made again with `--redo`, and its line says so.

`status` and `make` print how many clips are driven by a move that is not `mine` or `licensed`. Those are for trials. Neither refuses.

`gp theme actor check` has a line for each character with a set: how many of its clips are made and how many are stale. It is no problem of the theme's.

Over MCP, `actor_make` with `moves` runs `make`, a dry run unless `dry_run` is false. `status` runs through `gp_run`.
