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
| `rig.mp4` | The rig, a plain render of the move, once made ("The rig") |

Beside the moves the library keeps `figure.png`, the figure every rig is rendered on, and `ledger.jsonl`, a line for each step of a rig's paid call.

Nothing of the library goes in a repo. `--library DIR` names another folder, and one inside a git work tree is refused. So is a sheet written into one.

## The commands

```sh
gp move add clip.mp4 --name spin --style footwork --rights mine
gp move add LINK --name spin-2 --style footwork --dry-run
gp move add pack.fbx --name squat --take squat_loop --rights licensed
gp move add count.toml --name count-1 --rights licensed
gp move takes pack.fbx --bpm 98 --out pack.csv
gp move tap song.m4a --out ~/tap
gp move beats song.m4a --taps ~/tap/taps.json
gp move watch count-1 count-2 squat --song song.m4a --from 40 --beats song.beats.toml --out ~/watch.mp4
gp move set spin --people 1 --whole-body yes --face yes
gp move sheet spin
gp move list --rights mine,licensed --style footwork
gp move show spin
gp move trim spin --best 6 --as spin-best
gp move trim spin --loop --as spin-loop
gp move measure spin
gp move ends --style footwork --sheet ~/ends.png
gp move trim spin --to-pose A --as spin-home
gp move figure ~/figure.png
gp move rig spin --dry-run
gp move drop spin-2 --yes
```

| Command | What it does |
|---|---|
| `gp move add LINK_OR_FILE --name NAME` | Adds a move and measures it. A file is copied in. A link (http or https) is fetched with `yt-dlp`, one video at a time: a playlist, a channel or a search is refused. The record takes the poster, the day it was posted, the platform and the title from yt-dlp's info. `--style`, `--dance`, `--kind original` or `remake`, `--rights`, `--note` and `--tag` say what it is. `--dry-run` prints what would be fetched and written and does neither. A phrase file (`.toml`) joins pieces of several takes on a beat ("A phrase of takes") |
| `gp move takes FILE --bpm N` | Scores every take of a motion-capture file as a piece of a phrase at that tempo, the most even first ("Choosing takes"). `--out FILE.csv` writes the table. Nothing is drawn or added |
| `gp move tap SONG --out DIR` | Writes `tap.html` and a copy of the song in a folder: a page that plays the song and saves the person's taps ("Against a song") |
| `gp move beats SONG` | Finds the song's beats and writes them as `SONG.beats.toml`, or `--out FILE`. `--taps FILE` anchors the grid on the person's taps, `--bpm N` says the tempo and `--late SECONDS` how late a tap is taken to be, 0.05 by default |
| `gp move bars SONG --beats SONG.beats.toml [--out FILE.toml]` | Says which beat of every four the kick falls on and the stretches of whole bars where the bass is out or thin; with `--out` writes them as a file a game keeps ("Against a song") |
| `gp move onsets SONG --beats SONG.beats.toml [--bars FILE.toml] [--out FILE.toml]` | Measures how sharply the low, the middle and the high of the song come in at each quarter of a beat, and how loud each bar is, and writes them as a file a game keeps (default `SONG.onsets.toml`; "Against a song") |
| `gp move chart SONG --beats SONG.beats.toml --level easy\|medium\|hard --out FILE.toml [--bars FILE.toml] [--onsets FILE.toml] [--routine FILE.toml] [--seed N]` | Makes a chart of taps from the song's beats and onsets by the level's rules, the same file for the same inputs, and says its taps a second over each turn ("A chart made from the song") |
| `gp move routine FILE [--out FILE.mp4] [--table FILE [--game DIR [--theme DIR] [--write]]]` | Checks a routine, which actor does which move when over a song, and says its turns; with `--out` draws it on the moves' plain figures ("A routine"); with `--table` writes it as the tables a game plays it from, with `--write` puts them in the game's authored.toml, and with `--theme` holds a theme's clips to them ("A routine in a game") |
| `gp move watch NAME... --song SONG --out FILE.mp4` | Shows the moves side by side over the song, each named and going round, with a mark on each beat. `--from` and `--seconds` say the stretch, `--beats FILE` or `--bpm N` the beats and `--lead SECONDS` how far the figures lead the song |
| `gp move measure NAME` | Measures it again and writes the record, the performer's box and the loops with it. `--min SECONDS` is the shortest loop it looks for, 1 by default. A move with a rig has its rig measured too, and says so |
| `gp move set NAME` | Sets what a reviewer sees: `--people N`, `--whole-body yes` or `no`, `--face yes` or `no`. It takes `--style`, `--dance`, `--kind`, `--rights`, `--note` and `--tag` too |
| `gp move sheet NAME` | Draws 16 frames, evenly spaced, each with its time, the performer's box and a bar and `LOOP N` for each loop it is in, as `sheet.png` in the move's folder (`--out FILE` for another place) |
| `gp move list` | One line a move, the best driver first, with why it loses points. `--rights`, `--style` and `--tag` keep only some |
| `gp move show NAME` | The whole record |
| `gp move trim NAME --from S --to S --as NEW` | Cuts the span out as a new move, encoded again with its sound. The new move keeps which move and span it came from, takes the parent's link, poster, style, dance, kind, rights and tags, and is measured afresh. `--best SECONDS` picks the span of that length with no cut, the steadiest camera and the sharpest frames, and says which it chose. `--loop [N]` cuts the Nth best loop the measure found, the best by default, and the new move keeps that it is a loop of its parent and its seam. With no loop under a seam of 1.5 it cuts nothing: "no loop found; the best seam is X". `--to-pose [GROUP]` cuts from and to the moments where the figure is in a kept group's pose ("The ends"), within `--reach SECONDS` of each end. A move with a current rig has its loops and its poses read from the rig, and its rig is cut with it at the same times, so the new move has a rig for no new call. `--fill SECONDS` slows the span to that length with the frames between made by motion ("A span slowed to a length") |
| `gp move rig NAME` | Renders the move on a plain figure over white, one paid call, and keeps the render as the move's rig ("The rig"). `--dry-run` prints the call and makes none |
| `gp move figure [FILE]` | Keeps a PNG as the library's figure. With no file it says which the library has |
| `gp move ends [NAME...]` | Compares the pose each move starts in with the pose each ends in, and says which moves can follow which ("The ends"). `--style` keeps only some, `--within N` says how alike, `--reach SECONDS` how far from an end a group's pose is looked for, and `--sheet FILE` draws the groups |
| `gp move drop NAME` | Lists the move's files. With `--yes` it removes the folder |

`--json` gives each command's answer as JSON. A link needs `yt-dlp` and every command but `set`, `list`, `show`, `figure`, `takes`, `tap` and `drop` needs `ffmpeg` and `ffprobe`. `rig` needs `curl` too.

## A move from motion capture

GitHub issue 414. A motion-capture file holds motion alone, with no person in it: an `.fbx` or `.bvh` file, as packs sold for games and free libraries give them. `gp move add FILE.fbx --name NAME --take TAKE` draws one take of it as a video and adds that as the move.

- **The figure.** Blender draws a plain jointed figure from the skeleton's joints: a trunk, limbs, a head and a mark for the face. None of the file's own mesh is drawn. It is seen straight on from where the figure faces through the take, with no perspective, on a grey ground, in a square 960 pixels a side that holds the figure through the whole take, with half his width again at his sides: a character driven by it is often wider than the figure.
- **The take.** A file of one animation uses it. A file of many lists them with their lengths, and `--take NAME` says one.
- **The rate.** The video has the file's frames a second. A file of more than 45 a second is drawn at about 30.
- **The record.** `capture` keeps the file as given, its sha256, the take, and the frames and rate drawn, so the move can be drawn again. The file itself is not copied into the library.
- **The joints.** The skeleton's bones are found by name, in the two usual sets (`Pelvis`, `L Thigh`, `L UpperArm`... and `Hips`, `LeftUpLeg`, `LeftArm`...). A skeleton with other names is refused, with the joints not found.
- **Blender.** `GP_BLENDER` names the program. Else it is `blender` on the path, else the Mac app. Without one the command says what to install.
- **Rights.** A pack's licence decides. Say `--rights licensed` for one whose licence allows the use, and read the licence for what it says of a video model's input.

The move is then a move like any other: measured, its loops found, trimmed with `gp move trim --loop`, and it drives a clip with `gp theme pose clip --move`. Code: `crates/gp-theme-cli/src/moves/capture.rs` and `capture.py` beside it.

## A span slowed to a length

GitHub issue 441. A slow move, an arm raised over several bars, is a short span of a take played many times slower. Played slower as it is, it steps. `gp move trim NAME --from A --to B --fill SECONDS --as NEW` plays the span `SECONDS / (B - A)` times slower and makes the frames between by motion, at the move's own frame rate, so it is smooth.

- **Any span.** `--fill` goes with `--from` and `--to`, `--best`, `--loop` and `--to-pose`.
- **Never faster.** A fill shorter than the span is refused.
- **The frames between** are ffmpeg's: `setpts=K*PTS,minterpolate=fps=RATE:mi_mode=mci:mc_mode=aobmc:vsbmc=1`. The span's last frame is held on so the new move is the fill's length to the frame. A span slowed many times over can smear where limbs cross: watch it.
- **No sound.** The new move has none.
- **The rig** is cut with the span and slowed the same way.
- **The record.** `from` keeps the parent, the span and `slowed`, how many times slower it plays, so the move can be made again. `gp move show` says it.

Code: `crates/gp-theme-cli/src/moves/fill.rs`.

## A phrase of takes

GitHub issue 416. A dance phrase for a game with a beat is seldom one take. `gp move add PHRASE.toml --name NAME` joins pieces of several takes on a beat, draws the whole as one plain figure and adds that as the move.

```toml
format = "gp-phrase 1"
bpm = 96
file = "packs/hip-hop.fbx"

[[piece]]
take = "wop"
beats = 2
every = 1

[[piece]]
take = "bounce"
beats = 6
peak = "low"
```

| Key | What |
|---|---|
| `bpm` | The tempo, in beats a minute. A piece's `beats` and `every` are counted at it |
| `ease` | How long one take eases into the next, in seconds. Default 0.15 |
| `lands` | `true`: the ease ends on the next take's first beat, so the figure is in that take's own first pose on it. Default: the ease starts half a beat before that beat |
| `file` | The motion-capture file of every piece that names none, from the phrase file's folder |
| `hold`, `piece.hold` | How much a take lingers at its peaks, for the phrase or for one piece: from 0, one steady speed, to 1, where it stops at each. Under 0 it glides through them. Default 0 |
| `piece.file`, `piece.take` | The piece's file and the take of it |
| `piece.beats` | How long the piece runs |
| `piece.every` | A peak lands every this many beats. With none it is the one of a half, one, two and four nearest the take's own speed |
| `piece.peak` | What a peak is. `extend` (the default): the limbs furthest out, the hands from hanging at the side and the feet from under the hip. `low`, `high`: the body's lowest and highest point, for a bounce. `hands`: the hands highest. From the legs alone: `knees`, the knees most bent; `feet`, a foot furthest from under its hip; `step`, a foot coming down. The arms count most in `extend`, and a take's arms and legs can keep different time: timed by the feet, moves read as on the beat that did not by the arms. `auto` takes the kind of the legs whose peaks are most evenly spaced, or of every kind when none of the legs' is even |

- **One steady speed a take.** A take's peaks are found, and it plays at the speed that puts their usual spacing on `every` beats, shifted so they fall on the beats on average. Pinning each peak to a beat made the figure lurch.
- **The peak is on the beat.** The movement starts just before it. A take's speed is printed, and kept in the record: one not danced to music often reads right at 1.5 to 2.3 times its speed, and the same take at half that is a second, calmer move.
- **Too fast.** Each piece's line says its speed as times the take's own. Takes sped up by a quarter or more read as too fast when watched, and those within about an eighth did not (GitHub issue 445). At 1.25 times or more the line says so and names the next slower fit, `every` one more, with the speed it gives: "played at 1.5 times its speed, a quarter or more faster than it was performed and may read as too fast (every = 2 plays it at 0.75 times)". Nothing is refused.
- **The hold.** A take sped up to fit a beat loses as much of the moment the dancer hangs at each peak, and reads as rushed. With a `hold` it slows by that share at a peak and is as much faster between two. The peaks stay on the beats and the take's length is the same. 0.7 read better than none.
- **How even.** Each piece's line says how evenly its peaks are spaced, from 0 to 1, and the record keeps it, with how evenly its legs keep time. A piece timed by its arms whose legs score under 0.7 is said to drift: the eye follows the legs. A take under 0.7 keeps no steady time: at one speed some of its peaks fall off the beat whatever the kind, and it is better left out of a phrase or cut to its steady part.
- **The handover.** A take hands over to the next half a beat early, between two peaks, and eases into it.
- **It comes round.** The phrase's end runs on into its start, so it plays again and again. The last take eases into the first over `ease` as any take does into the next, and a phrase of one take eases into itself (GitHub issue 490): with none the figure jumped in one frame from where the take had got to into its first pose. On a take that ends far from where it starts, an `ease` of 0.5 left no step larger than the take's own.
- **The figure.** The same plain figure as one take's, at 30 frames a second. Takes of two files with different skeletons are drawn as one figure of one size.
- **The record.** `phrase` keeps the pieces, each file's sha256 and the speed each played at, so the move can be drawn again.

`--dry-run` prints the pieces and the length and draws nothing. Code: `crates/gp-theme-cli/src/moves/phrase.rs` and `phrase.py` beside it.

## A figure in a character's build

GitHub issue 428. The plain figure has a person's proportions. A character with short legs, a large head, a wide body or a tail, driven by it, leaves the video model to fit one to the other, and what the model makes up does not come round: on one character's clips the outline a round later differed from the start by 25 to 40% where the plain figure's differed by 5%, mostly in the tail, the height and the lean. So draw the figure in the character's build. A phrase file's `[build]`, or `gp move add PHRASE.toml --name NAME --build BUILD.toml` with the same keys in a file of their own:

```toml
[build]
legs = 0.45
arms = 0.8
trunk = 0.8
head = 2.1
width = 1.7
limbs = 1.5
tail = -0.45
```

| Key | What it is |
|---|---|
| `legs`, `arms`, `trunk` | How long they are, 1 a person's, from 0.2 to 4. The hips drop with shorter legs and travel as much less, so the feet still meet the floor and don't slide |
| `head` | How large the head is |
| `width` | How wide the trunk, the hips and the shoulders are |
| `limbs` | How thick the limbs are |
| `tail` | The tail's length as a share of the figure's height, 0 for none. It hangs out to the figure's left, low and a little behind, its tip turned up; under 0 it hangs to the right. Each joint follows the hips a little later than the one before, so the tail swings after them and comes round with the phrase |

The move's record keeps the build with the phrase. One phrase file drawn in two builds is two moves, each named for its character.

## Choosing takes

`gp move takes pack.fbx --bpm 98` scores every take of a file the way a phrase scores a piece, with `peak = "auto"`, and draws nothing. Score a pack before choosing from it.

Each line has the take's evenness (0 to 1), its class, its length, how many peaks it has and of which kind, how many beats lie between two and how many times its own speed it then plays at.

| Class | What it means |
|---|---|
| `even` | 0.85 or more. Played at one steady speed its peaks fall on the beats |
| `borderline` | 0.7 to 0.85, or timed by its arms (`extend`, `hands`, `high`) while its legs score under 0.7: its line says so. Watch it over the song before using it |
| `uneven` | Under 0.7. It keeps no steady time and drifts off the beat at any speed. A crowd's cheer is one, and fits only where nothing has to land |
| `few peaks` | Under three peaks: too few to say |
| `short` | Under 2 seconds: not scored |

The score says a take can keep time, not that it is a dance: a walk scores even. Watch the even takes over the song (`gp move watch`) and choose by eye.

## Against a song

A move made for a song is judged against the song's beats. Three commands keep those beats and show moves over them.

- **The beats.** `gp move beats song.m4a` finds the tempo and the beats from the sound and writes `song.beats.toml`: the tempo, each beat's time, the song's sha256 and how many taps anchored it. A game keeps the file beside its song.
- **Taps.** A grid from the sound alone is an estimate, and it can sit half a beat off for a stretch of a song whose off beats are loud. `gp move tap song.m4a --out DIR` writes a page that plays the song: the person taps the space bar on the beat for as long as they are sure, and saves `taps.json`. `gp move beats song.m4a --taps taps.json` then takes each tap as a beat. The beats among the taps are read off the line through the taps near, since a hand is some 30 ms either way. Beyond the taps the grid steps on at the tempo they kept and leans a little toward the sounds near, so it can't slip onto the off beats. Thirty seconds of taps anchor a whole song of steady tempo.
- **Late taps.** A person taps a little after the beat. `--late` is how much is taken off each tap, 0.05 seconds by default.
- **Watching.** `gp move watch NAME... --song song.m4a --beats song.beats.toml --out FILE.mp4` lays the moves in a grid, each under its name and going round, over 20 seconds of the song (`--seconds`) from `--from`, with a red mark at each beat. The sheet starts on the beat nearest `--from`. `--bpm N` marks beats at that tempo from the sheet's start when there is no beats file.
- **The bars.** A song's section changes where the bass drops out or comes back (GitHub issue 442). `gp move bars song.m4a --beats song.beats.toml` measures the sound between 40 and 150 Hz from each beat to the next. The kick is on the beat of every four that is loudest there on average, and a bar is four beats from such a beat. The usual level is the median of the beats with the kick. A beat is quiet when it is more than 8 dB under the usual. A bar's bass is out when all its beats are quiet, so the quiet beats between kicks count for nothing, and thin when only its first beat is not. The command lists each run of such bars: its first and last beats counted from 0, its start and end in seconds, its length in beats and the beat the bass comes back on. `--out FILE.toml` writes the same with every beat's level (`gp-bars 1`). Lay a routine's turns on these times.
- **The onsets.** Where a tap can go is where the sound comes in (GitHub issue 455). `gp move onsets song.m4a --beats song.beats.toml` reads the song at 16 kHz and, every 10 ms, takes the rise of each frequency's level since the last 10 ms (the log of its size over 32 ms), summed over a band and divided by the band's count: under 150 Hz, from there to 2 kHz, and over it. A beat has four slots: the beat, its half and its two quarters. A slot's strength in a band is the most of that band within 35 ms of the slot, in times the median of the slots of the eight bars round it, so 1 is the usual slot there, 3 a clear onset, and a quiet stretch is measured against itself. A bar's loudness is the mean power of its four beats, in dB under full scale; the bars start on the first beat, or with `--bars song.bars.toml` on that file's beat with the kick. The file (`gp-onsets 1`, by default `song.onsets.toml` beside the song) holds `slots = 4`, `first`, the three bands `low`, `mid` and `high` with a number for each slot (slot `4 * b + q` is quarter `q` of beat `b`), `loudness` for each bar, and the song's sha256. The command says what part of the slots are at 2 or more, by band and place in the beat.
- **In time.** A move keeps time as it goes round when it is whole beats long at the song's tempo, as a phrase's is. One take added whole is as long as it was danced and soon runs off the beat.
- **The lead.** `--lead SECONDS` starts the figures that much ahead of the song. A figure that hits its pose exactly on the beat can look a touch behind it; 0.06 was right for one song.

Code: `crates/gp-theme-cli/src/moves/song.rs` and `tap.html` beside it, and `bars.rs` for the bars and `onsets.rs` for the onsets.

## A routine

A routine says which actor does which move when, over a song (GitHub issue 440). `gp move routine FILE` checks the file against the library and says its turns. With `--out FILE.mp4` it draws the routine over the song, every actor a plain figure in its place; `--from` and `--seconds` say a stretch.

```toml
format = "gp-routine 1"
song = "song.m4a"
beats = "song.beats.toml"
prefix = "show-"
step = 1
slide = 1.0

[[place]]
row = "back"
at = [0.2, 0.45]
size = 0.35

[[place]]
row = "front"
at = [0.5, 0.9]
size = 0.5

[[turn]]
at = 0.0
name = "intro"
moves = { back = "hop", front = "spin" }

[[turn]]
at = 9.8
moves = { back = "spin", front = "hop" }
speed = 2
```

| Key | What |
|---|---|
| `song`, `beats` | The song and its beats (`gp move beats`), from the file's folder |
| `prefix` | Put before a move's name to find it in the library |
| `lead` | How far the actors lead the song, in seconds, as `gp move watch --lead`. Default 0 |
| `step` | How many places on an actor goes between turns. Default 1. Below 0 goes the other way, and 0 keeps every actor where it is |
| `slide` | The beats at a turn's end over which every actor slides to its next place. Default 1 |
| `burst` | `true`: a burst of light on every actor as a turn starts. It goes to white and back in a few frames, a halo of its own shape round it. With `slide = 0` it is how an actor goes from one place and move to the next. An actor that comes in (`[enter]`) has a burst of its own as its entering move ends and its turn's move begins, so the bursts go through the actors in the order they come in; the first turn's start has none |
| `burst_time` | A burst's seconds, `[up, going]`: how long it comes up before the turn's start and how long it takes to go after it. Default `[0.06, 0.25]` |
| `end` | Where the routine ends, in seconds. Default: the song's last beat |
| `chart` | The charts of the presses it wants, a list of files from the file's folder, one for each difficulty ("A chart of presses"). The game plays one, by its number in the list from 0 |
| `[enter]` | How the actors come in, in the first turn: each plays `move` once over `beats` before its turn's move, `gap` beats after the actor before it, in the places' order or `order` (the places' numbers from 1). The move is named as the library has it, with no prefix. An actor yet to start holds the move's first frame |
| `[[place]]` | Where one actor stands, in the order the actors go round: its `row`, its feet (`at`, parts of the picture's width and height) and a figure's height there (`size`, a part of the picture's). `cast` (a number, optional) says whose the place's actor is in a game, which the video does not use |
| `[[turn]]` | A stretch of the song: `at` in seconds (the nearest beat is its start), the move of each row (`moves`), a `name` shown with it, `speed` (how many times as fast the moves go round) and `once = true` (each move played once over the whole turn) |

A row is the group of places that share a move, wherever they stand: it is only the name a turn's `moves` gives a move to, and nothing about a place's position reads it. Two rows may be two lines on the floor, as above, or alternate along one line, so that neighbours do different moves.

There are as many actors as places. An actor does the move of the row its place is in, from the move's start at the turn's start, and takes its next place's move as it slides there. A note names each move that is part of the way round when its turn ends: the turn is not a whole number of the move's rounds long.

## A routine in a game

A game plays a routine from two tables and gp's own hook (`gp_sim::routine`; GitHub issue 440). Each body of an entity that names the hook is one actor, in body order: its number among its entity's bodies, counted from the entity's `ext_params.first` (optional), so actors with pictures of their own are entities of their own that read the same tables, each with the number of its first actor and the same `plays` names. An entity whose actors are not next to each other says which are its own another way (GitHub issue 464): a place of the routine file has a `cast`, a number (0 with none said), the places' table carries it as its last column `cast` when any place says one, and an entity with `ext_tables.cast = "routine_places.cast"` and `ext_params.cast = N` has the actors whose place says N, in their order, in the place of `first`. So with places cast 0, 1, 1, 0, 1, 1 one entity of two bodies is actors 0 and 3 and another of four the rest. An entity with more bodies than its number has actors stops the game with the entity's name. Two such entities need not each have clips: a look's `#+ play_as ENTITY OTHER` gives an entity another's `#+ play` lines for every name it has none of its own for ([theme](formats/theme.md)), and `gp move routine --theme` counts those as the entity's. Every frame the hook reads the song's frame from the model's counter `song`, adds the entity's `ext_params.lead` (frames, optional), and stands the body where the chart says: its feet at the middle of the bottom of its box, a figure's height there in its word 0, and its place's move started as far back as the move is into its round, with the round's frames, doubled, in its word 2. The moves are the entity's `plays` names, so a clip with `play` or a theme's `#+ play` draws each. A game's hook crate gives the hook its name:

```rust
out.insert("routine_actor".into(), Box::new(gp_sim::routine::Actor) as Box<dyn Ext>);
```

The tables are two `table` assets, each column an entry of the entity's `ext_tables` under the column's name.

| Table | A row | Columns |
|---|---|---|
| The places | A place, in the order the actors go round | `x`, `y` (the feet, in the level's pixels), `size` (a figure's height there, in pixels), `enter` (the move its actor plays once first, its number among the `plays` names and one; 0 for none), `enter_frames` (how long that takes), `enter_wait` (the frames before it starts, the move's first picture held) |
| The turns | A place of a turn, the first turn's rows first, then one last row | `at` (the song's frame the turn starts on), `slide` (the frames at its end over which every actor goes to its next place), `step` (how many places on that is), `move` (what an actor in the row's place does, a number among the `plays` names), `round` (the frames the move takes to come round in this turn), and a burst's two, which a game may leave out: `burst` (the frames from the turn's start over which a burst of light goes; 0 for a turn that starts with none) and `burst_up` (the frames before the turn's start over which it comes up). The last row's `at` is the routine's end and the rest of it 0 |

Everything is in whole frames and pixels. A move played once over a turn has the turn's length as its `round`, a move played twice as fast half its `round`, and a step back is the places less it. Before the first turn an actor holds the turn's first frame, and from the end its last.

`gp move routine FILE --table OUT` writes a routine file as these two tables, as `[[asset]]`s for the game's authored.toml. A turn starts on the frame nearest its beat, counted from the song's start; a move's `round` is its share of its turn's frames, so the routine is on the beat at every turn's start however the song's tempo wanders within one. The file's `lead` is said in frames, for the entity's `ext_params.lead`. A routine past frame 65535 is refused, the most a table's number holds: 18 minutes at 60 frames a second.

With `--game DIR` the tables are made for that game: its camera's size is the picture and its frame rate the frames a second, where with none they are 256 by 240 at 60, and the moves are numbered as its actors' entities' `plays` name them, where with none they are numbered in their names' order. The actors' entities are those whose `ext_tables` name the columns; their `plays` have the same names in the same order. A move is looked for by the name a model can give it (GitHub issue 462): a model's name has letters, digits and `_`, so the library's `side-step` is `side_step` among the `plays` names, and `side_step_4` at four beats a round. The table's numbers, its notes and `--theme`'s check all go by that name, and a note says each move it changed. A move of the routine the entity has no name for is refused, as are a model with no counter `song` and `plays` kept in word 0. A note says each move the model has no clip for, each whose clip is another length than the frames the routine plays it over, and a count of actors in the first level other than the places'.

A move may have a `plays` name for each length it is played at: `hop_2` is hop coming round in two beats, and a turn that plays hop so takes that name when the entity has it, else `hop`. A theme's clip of a move is shown over the frames of the move's round where it is played, whatever the clip's own length (GitHub issue 466): the hook keeps the round's frames in the body's word 2, and the look shows the part of the clip that the move is through its round (its length is its `every`, or with none its last line's end), as the routine's video does. So a round ends on its beat however the song's tempo wanders, with one clip for every turn: an 8-beat move whose rounds run 291 to 297 frames over a song plays a clip of 295 over each. A move played at two speeds can still be two names and two clips, where one clip stretched would look wrong. A clip of the model's own (`sprite.clips` with `play`) is not stretched: it plays at its own rate, and `--game`'s notes hold each to its frames. A theme's own pictures of a move are its `#+ play` lines ([theme format](formats/theme.md)), which `--theme` reads.

With `--game`, the command also says which lines of the game's authored.toml the tables would change, and `--write` changes them: the two assets go in the place of the game's own `routine_places` and `routine_turns`, each with the comment lines right over it, or at the file's end when it has none. Nothing else of the game is written; its pins are stale after, and `gp template build DIR --write` makes them current.

With `--theme DIR` too, a theme of the game is held to the table: for each of the actors' entities and each move, a row says the move, its name in the library, its `plays` name, the frames of its round, the theme's clip of it and that clip's frames, then `ok` or what is wrong. The clip is the theme's `#+ play ENTITY NAME` lines in its art.txt, named by its pictures' folder, and it is as long as its `every`, or with none as its last line's end. It is wrong when the theme has no such line; a clip of another length than the round is shown over the round. `gp theme pose clip --play ENTITY.NAME` writes such a clip, and `gp theme actor moves routine` makes the clips an actor lacks, by the library's names.

A burst of light in a game (GitHub issue 447) is the turns' columns `burst` and `burst_up`: a routine with `burst = true` has its `burst_time` there in frames on every turn but the first, 4 and 15 at 60 frames a second. In a routine whose actors come in, the first turn's rows have them too, and they are each actor's own burst on the frame it has come in (its place's `enter_wait` and `enter_frames` from the turn's start; `Chart::lit_in`), which no press sets off or holds back; with no one coming in the first turn has none. An entity whose `ext_tables` name both shows it; one that names neither plays the routine with none, and `--game` notes a routine's burst the game's entities don't read. On each frame the hook keeps how lit its actor is in the body's word 1, 0 to 255 (`gp_sim::routine::Chart::lit`): it rises over the `burst_up` frames before the turn's start, is 255 on the frame the turn starts and is back to 0 `burst` frames later. The entity's `plays` word is neither 0 nor 1. A look reads that as the body's field `lit` and draws each of the body's pictures toward white by it, and before them the same pictures all white, a little larger about their middles: the halo. How far is the look's to say, `#+ lit WHITE HALO COVER` in hundredths ([theme format](formats/theme.md)): with no such line 92 to white at the burst's full, a halo 14 larger at half the picture's cover, which is what the routine's video draws. The page and the tools' painter draw the same from the same list of draws (`gp_present::art::lit`, `ArtDraw::white`; `whitened` in `scripts/web/page/art-depth.js` and in `gp_look::paint`). A game with no look, drawn in its own pictures by the page's scene, shows no burst.

The song is a music sound role that follows the counter `song` (`follows = true`), which counts the frames the game has played (`time_of` a game machine). A theme's sound for the role is played a frame of the song to a frame of the game, 735 samples each, and the frame that sounds is the counter's value less one, so the two can't drift apart and a song of three minutes is held whole. The hook reads the counter a frame before the sound does: a `lead` of -1 puts the actors on the sound, and a number above that leads it. While the counter stands, in a pause or a freeze, the song is silent, and after a state is put back or a rewind the song is where the counter is, as the actors are (`gp_present::sound::RolePlayer`). A role without `follows` starts at its first sample a frame after its cue and plays on whatever the counter does.

A theme draws the stage with a perspective view of [format v1](formats/format-v1.md#a-perspective-view): the game's left is the picture's left, the centre place is in the middle, and each actor is as large as its place is near. Each actor is placed by its own `x` and `y`:

```
#+ view perspective 128 16 96 192 288 more 120
#+ place frame-0-0.png across:x y 0
```

The vanishing point is at 128 across, the picture's middle. The last number is the view's centre: the `x` a body has when its feet are at the stage's middle (120 for a body 16 wide whose feet are at 128), so that body is drawn under the vanishing point and the others as far left and right of it as they stand. The camera is at 288 along, below the picture, looking toward the smaller `y` (`more`), 192 high, and draws a thing 96 steps off at its picture's own size. The scratch game's front place has its body's `y` at 192 and its back places at 96: 96 and 192 steps off, so the front is drawn at its own size and the back at half, which is what the places' `size` of 96 and 48 say, and an actor sliding between rows grows or shrinks on the way. A routine's places fit one such camera when each `size` is in proportion to one over its distance; `eye`, `focal` and `height` are worked out from two rows. `crates/gp-exts/scratch/routine/stage.txt` is that look, and `crates/gp-web/tests/camera.rs` holds where its draws are and their scales.

A look may draw the actors as the routine file has them instead, with no camera (GitHub issue 465): `#+ stands TALL`. The hook keeps a figure's height at the actor's place in the body's word 0, the place's `size` in pixels and part of the way to the next's during a slide, and a look reads it as the body's field `tall`. With the line, each of the body's pictures is drawn so that TALL pixels of it are as tall as that, about the middle of the picture's bottom edge. With a body's picture standing on its feet, an actor is then where the file's `at` says and as large as its `size` says, as `gp move routine --out` draws it: a leader's place half as large again than its row's is drawn so, and the places of a row stand where the file has them. A place's `size` is the height of a move's whole picture, as the video draws a plain figure's (the figure stands about 0.7 of it), so TALL is the height of the look's pictures of the moves. A perspective view is not needed for it and still sizes by depth when a look has one; with both, both apply. `crates/gp-exts/scratch/routine/flat.txt` is such a look, and `crates/gp-web/tests/camera.rs` holds each actor's foot and height by it.

What a game can't do yet:

- Hear the song go on through a pause: a song that follows its counter is silent while the counter stands, and one that does not goes its own way.

`crates/gp-exts/scratch/routine` is the game gp's tests hold this to: three plain actors of two entities, the tables in its authored.toml and its song a sound role. The actors slide into the second turn; the third has no slide before it and starts with a burst, which its baseline holds frame by frame and `crates/gp-web/tests/camera.rs` holds as draws, the page's the same. Its last two turns answer presses ("A routine that answers presses").

## A chart of presses

A chart is the presses a routine wants of the player over its song (GitHub issue 453): a file beside the routine, one for each difficulty. A press is a tap: a lane, a time in beats and, for one that is held, how long.

```toml
format = "gp-chart 1"
song = "song.m4a"
sha256 = "..."
beats = "song.beats.toml"
beats_sha256 = "..."
lanes = 4
level = "medium"

[[tap]]
at = 16.0
lane = 1

[[tap]]
at = 17.5
lane = 2
hold = 1.0
```

| Key | What |
|---|---|
| `song`, `sha256` | The song's file and its sha256, as the beats file keeps them. With no `sha256` the chart was written by hand and is held to no file |
| `beats`, `beats_sha256` | The beats file (`gp move beats`) the taps' times count, and its sha256, optional likewise |
| `lanes` | How many lanes there are, one a button: 4 for four buttons |
| `level` | A word for how hard it is, for a person and a game's menu. Optional |
| `seed`, `made_by` | For a chart a command made: its seed and what made it. Optional |
| `[[tap]]` | One press: `lane` (0 up to `lanes`), `at` (beats from the song's first beat, parts of a beat as decimals: 17.5 is half way from beat 17 to beat 18) and `hold` (beats it is held; default 0, a tap) |

A routine names its charts (`chart = ["song.easy.chart.toml", "song.hard.chart.toml"]`), and `gp move routine` reads each with it. A chart whose `sha256` or `beats_sha256` is another file's than the routine's song or beats is refused.

The times are beats, so beats tapped again move a chart with them. A chart is refused when a tap's lane is `lanes` or more, when a tap or the end of its hold is off the song (before its first beat or past its last), and when a lane has two taps at once, a held tap counting to its end.

`gp move routine FILE --table OUT` writes the charts as a third table, the asset `routine_taps`, after the places and the turns, and `--game DIR --write` puts it in the game's authored.toml with them. A row is a tap, each chart's in time order:

| Column | What |
|---|---|
| `tap_at` | The song's frame the tap is wanted on: its beat's, as a turn's start is its beat's |
| `tap_lane` | Its lane, from 0 |
| `tap_hold` | The frames it is held, to the frame of its end; 0 for a tap |
| `tap_chart` | Which chart it is of: its number in the routine's `chart` list. The comment over the asset says each number's `level` |

A routine with no chart writes no such table. `gp move routine` says each chart with its taps, and its `--json` has them as `charts` (`chart`, `level`, `lanes`, `taps`, `held`) and the table's count as `table.taps`. A game's judge has four lanes at most (`gp_sim::routine::LANES`), so a table with a lane past 3 is refused, and `--game` notes charts that no entity of the game reads. What a game does with the table is "A routine that answers presses", below.

Code: `crates/gp-theme-cli/src/moves/chart.rs`, and `Laid::table` in `routine.rs` beside it.

## A chart made from the song

`gp move chart song.m4a --beats song.beats.toml --level medium --seed 7 --out song.medium.chart.toml` makes a chart (GitHub issue 454). It reads the song's onsets from `--onsets song.onsets.toml`, or measures them itself as `gp move onsets` does; `--bars song.bars.toml` says where a bar starts and where the bass is out; `--routine routine.toml` gives the turns. The same song, files, level and seed make the same file on every machine: no clock is read, and past the onsets file the arithmetic is sums, products and comparisons. Pass `--onsets` to hold a chart to one measuring of the song. The file says what made it (`made_by = "gp move chart 1"`, a number that goes up when the same inputs would make another chart), its level and its seed. It is a plain chart: a person changes it after, and making it again writes over the changes.

A slot is a quarter of a beat, and its strength is the strongest of its three bands. A bar's first beat always has a tap. The rest by level:

| Level | Slots kept | Lanes | Cap |
|---|---|---|---|
| `easy` | A bar's third beat at strength 1 or more | The two inner lanes, one for a whole bar | 1.5 a second |
| `medium` | Every beat at 1 or more, a half beat at 2.5 or more | All four; a step of one lane at most between taps under a beat apart | 3 a second |
| `hard` | Every beat at 1 or more, a half beat at 1.5 or more, a quarter at 2 or more | All four; a step of two at most; a tap is held and a first beat pressed on two lanes, as below | 6 a second |

- **Thin bars.** A bar whose bass is out or thin (`--bars`), or that is 6 dB or more under the usual bar's loudness, is made one level down: a hard chart's as medium, a medium's as easy, an easy's with its first beat alone. A bar 30 dB under has no tap.
- **Bars again.** A bar keeps no more slots than the cap allows were it played twice over: its weakest go. From medium up a bar's slots and lanes are used again for the next bar, or the next three, as its numbers choose, while the bars are as full and no turn starts. A lane the rules below refuse there is chosen afresh.
- **The cap.** No two seconds hold more taps than twice the cap. Where they would, the weakest tap goes, a bar's first beat last and a turn's never.
- **Turns.** With `--routine` the beat each turn starts on has a tap, the taps start with the first turn and stop at the routine's end, and an easy chart has no tap in the two beats before a turn.
- **Lanes.** A tap whose strongest band is the low one goes to an outer lane, the middle one to an inner lane, the high one to the other hand than the tap before. A lane used half as much again as the least used, and four taps more, is passed over, so the outer lanes get their share. Of the lanes left, the hand with fewer taps so far gets it, and the bar's numbers choose between equals. No lane is used twice a quarter of a beat apart, and taps under a beat apart change lane where they can.
- **Held and doubled, on hard.** A tap whose strongest band is the middle or the high one, with a beat and a half or more to the next tap, is held until half a beat before it, four beats at most. A bar's first beat whose low band is at 3 or more is pressed on its lane and the lane across from it, where the cap has room; never three lanes.
- **The numbers.** Each bar has its own, from the seed and the bar's count, so another seed makes another chart and a change to one bar's rule leaves the other bars' choices as they were.

The command says the chart's taps a second, whole and over each turn of the routine, with the most taps in any two seconds. With no routine it counts over each stretch between the places the bass goes out or comes back.

Code: `crates/gp-theme-cli/src/moves/chart_make.rs`.

## A routine that answers presses

A game plays a routine by itself, whatever the player does. With a chart it answers the player's presses, and nothing fails (GitHub issues 450 and 460): a press is judged against the tap it belongs to, a tap on a turn's start sets that turn's burst off, and the actors fall out of the routine while taps are missed and come back in when they are hit again. It is two hooks of gp's and the model's counters; a game's hook crate names them and writes no rule:

```rust
out.insert("routine_actor".into(), Box::new(gp_sim::routine::Actor) as Box<dyn Ext>);
out.insert("routine_judge".into(), Box::new(gp_sim::routine::Judge::default()) as Box<dyn Ext>);
```

**The judge** (`gp_sim::routine::Judge`) is the hook of one body, the player's or any other. Its entity's `ext_tables` name the four columns of `routine_taps`, and the turns' `at` so it knows which taps sit on a turn's start. Its lanes are input actions of the model, a lane each in order: `Judge::default()` reads `lane_0` to `lane_3`, and `Judge::new(&["left", "down", "up", "right"])` reads the ones it is given, four at most. Every frame it reads the song's frame as an actor does (the counter `song` and its `ext_params.lead`) and judges each lane:

- A press, on the frame the game reads it, belongs to its lane's next tap not yet judged. Within `perfect` frames of the tap's frame, early or late, it is perfect; within `good`, good; further off it is no tap's and counts for nothing.
- A tap `good` frames gone with no press is a miss.
- A held tap is judged at both ends: its press as a tap's, and its end as perfect when the button is still down on its last frame, good or perfect by how early it was let go within `good` frames of that, and a miss when let go sooner.

| `ext_params` | What | With none |
|---|---|---|
| `perfect`, `good` | The windows, in frames either side of a tap's. A model's counters `tap_perfect` and `tap_good` are the windows instead while they are over 0, so a game that sets them as a level is picked asks a closer press of a harder one (GitHub issue 488) | 3 and 6: 50 and 100 ms at 60 frames a second |
| `rise`, `fall` | What the meter rises by on a perfect (half of it on a good) and falls by on a miss | 10 and 20 |
| `lead` | Frames added to the song's frame, as an actor's | 0 |

What it keeps is the model's counters, each only if the model has it, so the game's rules, HUD and words read them:

| Counter | What |
|---|---|
| `chart` | Which chart is played, its number in the table. The game's to set, before the song starts; with none it is chart 0 |
| `tap_hits`, `tap_misses` | The taps hit, perfect or good, and missed. A held tap counts at each end |
| `tap_run` | The hits in a row |
| `tap_meter` | The meter, 0 to 100. Give it `start = 100` for actors that begin in the routine |
| `tap_lane`, `tap_off` | The last judgement's lane, and how many frames late it was: below 0 for early |
| `tap_burst` | The song's frame, and one, of the last hit of a tap that sits on a turn's start: 0 for none yet |

For each judgement it fires the model's event of the grade for its own body, when `model.events` names it: `tap.perfect`, `tap.good` or `tap.miss`. An effect, a sound cue or a counter's `change` on those needs no code. The lane and how late are the counters `tap_lane` and `tap_off` as the event fires.

**The actors** read what the judge keeps, by two things their entity may say:

- An entity whose `ext_tables` name the taps' columns starts a turn with a burst by itself only where the chart played has no tap on the turn's start. Where it has one, the burst goes from the frame that tap was hit (`tap_burst`), a few frames early or late as the press was, over the turn's `burst` frames; missed, the turn starts with none. The actors change place and move on the song's frame either way.
- An entity with `ext_params.falls` has its actors out of the routine while `tap_meter` is under it, and back in once the meter is `ext_params.back` or more (`falls` again with none said), so an actor does not flicker at one number. `ext_params.each` is added to both for each actor before this one in the routine, so the actors go one by one. An actor that is out keeps its place and plays `ext_params.calm` (a move's number among the `plays` names, and one) coming round in `ext_params.calm_round` frames; with no `calm` it stands, held at its move's first picture. The body's word 2 is odd while it is out (the round's frames doubled, and one). An actor's `plays` word is none of 0, 1 and 2: it is 3.

The scratch game `crates/gp-exts/scratch/routine` shows each. Its fourth and fifth turns start on taps of chart 0, its player's body is the judge with the lanes `lane_0` to `lane_3` on the four lane buttons of the `lanes-4` device ([controls](controls.md#four-lanes): D F J K, a pad's two buttons a thumb, and a row of four on a touch screen from `[input.touch]`), a text names them for the device that pressed last (`pick = "input.kind"`), the two plain actors fall out under 30 and 50 and stand, and the third under 20 and sways until the meter is 60. `baselines/taps.toml` presses the first tap on its frame (the burst goes off), the next five frames late (good), holds the held one to its end, misses three (the fifth turn starts with no burst and the actors fall out one by one) and hits two (they come back).

What it can't do yet:

- Judge a press nearer than a frame: a hook reads a button as down or newly down on a frame, not the time within it.
- Have more than four lanes: the judge keeps a lane in each of its body's four words.
- Change the chart part of the way through a song: a lane counts the taps it has judged from the chart's first.

Code: `crates/gp-sim/src/routine/judge.rs`, and `Actor` in `crates/gp-sim/src/routine.rs`.

## The rig

Found footage has a busy background, a small performer and clothes. Measured, it gives a rough box and rough loops. Sent as a driver, it gives a small character. A rig is the same move done by a plain figure over white: one neutral render a move, which serves every character.

`gp move rig NAME` makes it. It is one paid call to Viggle, a motion-transfer service: `POST /v1/renders` with the figure's picture, the move's video and a solid background. The video is the move's own, cropped to its performer box as a clip's driver is, with no sound. It is sent to that service, and the dry run says so with the move's rights. The cost is 1 Viggle credit a second of the video, rounded up. The dry run prints the seconds, the credits, the crop and the figure, and makes no call. A real call asks first unless `--yes`. gp waits for the render and fetches it at once, since the service deletes a result after 24 hours. `--render ID` takes up a render already paid for.

The key is read from the first of `VIGGLE_API_KEY`, the keychain item `game-printer-viggle`, `$GP_HOME/secrets/viggle` with mode 600, and `~/.viggle`. gp never prints it: curl reads it on its standard input.

The render is `rig.mp4` in the move's folder, and the record keeps a `[rig]` table: the service, the render's id, the day, the credits, the figure's sha256, the sha256 of the move's video it was made from, and the rig's own measure, its figure's box and its loops.

**The figure.** gp ships no picture of one. `gp move figure FILE` keeps a PNG as the library's, `figure.png`, and `--figure FILE` names another for one rig. With neither, `gp move rig` refuses and says how to make one. These words made a good one, on a flat ground: "A plain matte light-grey human mannequin with no face, no hair and no clothes: a smooth egg-shaped head, simple jointed limbs, mitten hands and plain feet. Adult human proportions, standing upright facing the camera, feet slightly apart, arms hanging relaxed at its sides."

**Current or stale.** A rig is current while the move's video and the library's figure are the ones it was made from. Otherwise it is stale: `gp move show` says why and `gp move list` marks it. A move with a current rig is not rendered twice unless `--again` says so.

**What a current rig changes.** `gp move measure`, `gp move ends`, `gp move trim --loop` and `--to-pose` read the rig, and say so. Its background is plain, so the ends are compared as figures. A clip is driven from the rig ("Driving a clip"). A stale rig changes nothing: the move's own video is measured and drives.

## The ends

A move can follow another when it starts in the pose the other ends in. `gp move ends` measures that over the moves named, or the whole library, or one `--style`. It pays nothing and names nothing on a character.

An end is a move's first or last frame. How it is compared depends on what is behind the performer, and the command says which it did.

**On a plain background**, as in a render of the move on white, the end is the figure itself. A background is plain when nearly all of the frame's outer tenth is one grey in every frame. The figure is what is not that grey: the largest region that hangs together, with the holes it closes round filled. It is placed by its own box in a frame 48 by 48: as tall as the frame, its bottom on the last row, and the column half of it is left of in the middle. So where the performer stands in the picture and how far from the camera drop out. Facing left and facing right are two poses. Two figures are as far apart as a point of one is from the other, on average over both, in hundredths of a figure's height: a limb held out counts by how far out it is. The grey inside the figure is not compared: on one performer's moves it was as far between two ends of one standing pose as between a standing end and one cut mid-step. The number printed is in times the usual step between two frames' figures, the median of the compared moves' own. Under 3.5 two ends are alike.

**On any other background** every move is compared as a small grey copy of the performer's box, 32 by 48 pixels, in times the usual step between two frames of the two moves, and under 3 two ends are alike. These groups are rough, and the command says so: the copy is of the box and not of the body, so a performer who stands elsewhere in it reads as another pose, and what is behind is compared too. Moves trimmed from one video are compared over one box that holds all of theirs. One move that is not on a plain background makes the whole comparison this one, and the command names the moves that are plain: `gp move ends` with those alone compares their figures.

`--within N` is another number for either. Both are looser than a loop's seam of 1.5: a group is a pose moves come near.

Ends that are alike are one group. An end joins a group when it is alike to any one member, so a group's farthest two may be over the number: the command says how far apart each group's ends are, and says so when that is the case. The groups are named A, B, C by size. The command prints:

- each move: `starts in A, ends in B`
- each group with its ends, the least, the median and the most they are apart
- the ends in no group, each with its nearest end
- for figures, each end in no group with the moment nearest it in the same move where the figure is in a group's pose, within `--reach` seconds (1 by default): `spin end: 0.42 s earlier it is in A (1.3)`
- the moves that can follow: the first ends in the group the second starts in, with the seam between those two frames

`--sheet FILE` draws one row a group, each end's frame in colour from its video and under it the figure as it was placed and compared, so a person sees whether a group is one pose. Each move's record keeps its two groups and the moves it was compared among (`[ends]`), and `gp move show` prints them. The names mean something only among those moves.

**The kept groups.** A comparison of figures keeps its groups beside the moves, in `ends-STYLE.toml` for moves of one style and `ends.toml` otherwise (`gp-ends 1`): each group's ends, the end nearest all its others and that end's figure, with the number that was alike and the usual step. So `A` means what the sheet showed until `gp move ends` is run again. `gp move show` and the cut below say when the file is older than a move's record.

**A cut to a pose.** `gp move trim NAME --to-pose [GROUP] --as NEW` cuts a move on a plain background so that it starts and ends in a kept group's pose, A with none named. From each end it walks in, `--reach` seconds at most, to the first frame whose figure is alike to the group's and on while the figure comes nearer still. It says the two moments and how far each is from the pose, and the new move's record keeps the group, the two numbers and the reach (`[from.pose]`). With no such moment near one end it cuts nothing and says how near the move came and when.

Between two source videos the performer, the framing and the light differ, so a number between them is rough, and the command says how many source videos it compared.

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
| `loop` | The spans that end in the pose they start in, three at most, the best first: `from` and `to` in seconds and the `seam`. Two frames a second or more apart are compared small, over the performer's box or the whole frame with none. The seam is how far the span's last frame is from its first, in times the usual step between one frame and the next: about 1 when the move comes round. Of the spans with a seam under 1.5, the best is the one whose two ends are most alike and whose next frames are too, so the motion goes on the same way and does not turn back. No two share a time, none has a cut and none is a pause. With none under 1.5 the record keeps the least seams | A clip that loops jumps at its seam when its driver does not come round. `gp move trim NAME --loop` cuts a driver that does. A loop drives a clip that loops in two turns or more ("A loop's turns") |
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
| `--seconds N` | The clip's length. Default: the move's length in whole seconds, within the model's range. A longer move is cut to it. A marked loop that drives a clip that loops takes its length from its turns, and `--seconds` is not used |
| `--turns N` | For a marked loop that drives a clip that loops: how many whole turns the call sends ("A loop's turns") |
| `--ratio W:H` | Default `720:1280`. Also `1280:720` and `940:940`, and on `kling_4` `1080:1920`, `1920:1080` and `1440:1440` |
| `--move-crop X,Y,W,H` | The part of the move's video that is sent, in the video's own pixels. `none` sends the whole frame. Default: the move's performer box, half as wide again so a character wider than the performer keeps its arms in the frame |
| `--raw` | Drive from the move's own video though it has a rig |
| `--smallest-seam` | For a clip a phrase's move drives that loops: cut it about a turn long from its own first frame, as a video's loop is. Default: one turn to the frame, cut where its seam is smallest, and started on the phrase's first beat: the pictures before the beat follow the last, since a loop is a circle (GitHub issue 432). A model follows its driver a frame or more late: the cut measures how many frames the video trails its driver and starts the clip that many after the driver's beat, so the character's own motion is on it (GitHub issue 439) |
| `--start SECONDS` | Where in the video the clip starts. Default for a clip played once: the frames its video follows its driver late, 2 to 4 most often. A model follows its driver that late, so the cut measures how many against the driver as it was sent and starts the clip that many frames on: its motion is on the driver's, and on any loop's it plays beside (GitHub issue 451). The dry run says that it will, and with `--task` of a video already made how many ("played once: the video follows its driver 2 frame(s) late"); the cut's report says it too. The candidate keeps the number (`trails`), so the video cut again starts on the same frame. `--start` says another start, `--start 0` the video's first frame |
| `--first SECONDS` | With `--loop`: the clip's first picture is the one at this time of the video, and the pictures before it follow the last |
| `--settle SECONDS` | How long a video model takes to settle, for a clip that loops. Default 0.75 |
| `--backdrop "WORDS"` | What is behind the character, in place of his flat ground |
| `--backdrop-picture FILE` | A picture of what is behind the character, in place of words |
| `--whole-frame` | On a backdrop: keep each frame whole, in place of the box that holds the figure ("The figure's size") |
| `--lift BY` | Lift the figure from its ground by its shape, for a clip made on a plain studio that is laid over a room: `auto`, `vision`, `birefnet` or `none` ("Lifting the figure") |
| `--strands` | With a lift: keep the fine light strands that reach past the figure's solid edge, as whiskers do. A mask keeps one in some frames and drops it in the next. A strand is told by its shape: a line a few pixels wide, lighter than what is on both sides of it, that runs out from the figure, as far as 9% of the figure's height. A soft light round the figure is wide, and is not kept. A later cut of the same video keeps them too |
| `--no-shadow` | With a lift: leave the floor's shadow out of the pictures, for a game that draws its own under each character |
| `--lift-masks DIR` | Lift it by masks made elsewhere: one PNG a frame of the video |
| `--rate N`, `--count N` | How many pictures a second of the video the clip keeps, or how many pictures. Default: every frame |
| `--speed N` | How fast the clip plays against its video ("The speed"). Default 1 |
| `--beats N`, `--bpm N` | The clip's length in beats at a tempo, in place of a speed |
| `--words "TEXT"` | More words for the prompt, if any |

**The driver.** A move with a current rig drives from it, and the dry run says "driver: the move's rig (a plain render of it), --raw for the source video". The crop is then the rig's own figure box. On a backdrop of its own nothing is cut away, so the still is sent on neutral grey and not on the character's ground: a model painted a blue ground into the fur between the legs. A move as wide as it is tall, by its performer's box or its rig's frame, goes in the model's square frame unless `--ratio` says another: a model draws the character at its own size, and in a tall frame a reach to the side ran off the edge. ffmpeg makes the driving video ready: cropped, fitted whole inside the call's size at 720p, its sound dropped, 30 frames a second at most, cut to the seconds. Three seconds are under a megabyte. It goes in the call as a data URI, as the still does, and stays in the run's `clips/` beside the video that comes back. A move under 3 seconds is refused: trim a longer span.

**A loop's turns.** A move cut with `gp move trim --loop` is a marked loop. Driving a clip that is to loop, it is always sent two whole turns or more, one after another. A model settles in the first turn, and the cut takes the clip from a later one: three loops sent twice came back with seams of 0.4 to 0.7, against 2.0 to 3.8 sent once. A turn shorter than the call's least length, or than the settle time, is sent more times, and enough that the call is five seconds or longer: two calls of four seconds came back with their backdrop picture darkened, and the same loop sent a third time kept it. A 4.96 s loop is played 2 times, a 1.84 s loop 3 and a 0.9 s loop 5. The call's seconds are the driver's rounded up, 10 for the first, and the cost is of that length. The dry run says so: "driver: the 4.96 s loop played 2 times, 9.92 s, a call of 10 s", with the cost on its own line. `--turns N` sends another number, refused when the turns are shorter than the model's least call or longer than its longest. `--seconds` does not choose the turns and does not cut a loop short: the dry run says it is not used. When two turns are longer than the model's longest call one is sent, and the dry run says that the seam may jump. A loop longer than that call is sent by its seconds, once, and the dry run says it does not come round. The recipe keeps the turn's length and how many were played (`turns`).

A move made from a phrase comes round by its making, so it drives as a marked loop of its whole length (GitHub issue 429). Any other move that is not a marked loop is sent once, whatever the clip. Asked to loop, its dry run prints its seam and that `gp move trim NAME --loop --as NEW` first cuts one that comes round.

**The loop cut.** A clip that is to loop is cut where the video that comes back repeats itself, not at a turn's own times. A model takes about a second to settle, so the first turn comes round worst. The cut tries every start after the settle time, the first 0.75 s when the video is long enough to leave a span after it, and every length within a tenth of one turn. It takes the span whose last frame is nearest its first, and leaves that frame out when it is the first one again. The frames are compared over what moves in the video, the figure, or whole when no one region does. It says what it chose: "loop: frames 37 to 81 of 97 (1.88 s), seam 0.55 times the usual step; the first turn's was 3.2". Nothing is blended. The clip's candidate keeps the span's start and length (`loop_cut`), so the video cut again, by `--video` or the set's `recut`, gives the same pictures. For a move that is no loop one turn is the whole driver: the cut then only trims a video longer than it, and no shorter loop is looked for. `--start` or `--end` cuts another span.

**The seam.** The dry run and the run print the driver's own seam for a clip that is to loop (`--loop`), from its last frame back to its first: "driver seam: 4.4 times its usual step". A move that is no marked loop is sent once, so its seam is the clip's, and the line says how to cut one that comes round. The set's `make` prints the turns and the seam for each clip that loops, and its cost is of the call's seconds. Nothing is refused.

**The crop** is the move's performer box, so a performer who is small in the video fills the driver. The box is grown to the call's shape about its own middle and kept inside the video. It is never squeezed. The dry run prints the crop and where it comes from. A move with no box sends the whole frame, and the dry run says why. `gp move measure NAME` finds the box of a move added before gp looked for one.

**The prompt** is composed from the theme's prompt layers as any clip's is: the theme's `global`, its `lighting`, the character's description, your words, then the clip's own sentences. They say to replace the performer with the character from the reference image, that the character keeps its own body, proportions and look features and is not a person in a costume, the same movements and timing, how large it is, the backdrop, no text and no other people or objects, a locked camera, and the whole figure in the frame with its feet on the floor.

Not tried: with a clean still on grey and no colour named anywhere in the prompt, a model still shaded white fur in shadow a cool blue-grey. Saying warm, neutral shadows in the theme's `lighting` might help. No paid call has tested it and gp's own lighting words do not say it: an approved character keeps its whole recipe, so the words wait for a new theme.

**The size** is said in those sentences, since a model left to itself draws the character small. The character is exactly as tall in the frame as the performer in the video and stands in the same place, its head where the performer's head is and its feet where the performer's feet are. So it fills the frame from top to bottom with a small margin above its head, close to the camera. With the same driver, still and backdrop a figure came back a third of the frame tall without these words and about three quarters with them. They are part of the recipe, as the other sentences are. A clip no move drives does not have them.

**The backdrop** is the character's ground, one flat colour chosen as for any clip, and the cut keys it away by its hue. With `--backdrop` it is the words given, a plain studio say, and nothing is cut away from behind the figure. The clip is then sized by its figure ("The figure's size").

One backdrop serves all of a theme's clips. The theme's prompt layers keep it in `prompts/theme.toml`, beside `global` and `lighting`: `backdrop` is the words, and `backdrop_picture` is a picture, a file of the theme's source by its path from there. A clip that names no backdrop takes the theme's, the picture before the words. The dry run says which was used.

A picture holds the setting better than words do: two clips made from the same words can come back in two different rooms. `--backdrop-picture FILE` sends the picture as the call's second reference, after the still. The clip's own sentence then says the setting is exactly the second reference image, unchanged, in every frame, and that the character stands on its floor. A game gives its own background this way. The picture is a PNG, a JPEG or a WebP of 5 MB at most as it is sent.

A model can give the picture back paler or darker: one came back darkened in two calls of four seconds and paler once in a call of six, so the call's length is not the whole cause, and what is has not been found. Nothing measures it. A figure lifted from a plain studio keeps no setting to drift ("Lifting the figure"), and `--redo` sends a recipe again for a new take.

On a backdrop of its own the lighting speaks of "the setting" where it names the ground's background, and no shared sentence names the ground the still was made on. A clip on its flat ground keeps the refusal of words that ask for light of the ground's colour.

**The figure's size.** On a backdrop a model draws the figure as large as it likes, whatever the prompt says: one character came back a third, six tenths and three quarters of the frame tall from one take to the next. So the cut finds the figure and sizes the clip by it. With a backdrop picture the figure is what differs from that picture in each frame, the largest region that hangs together. How tall it stands is the median of the frames' heights and its foot line the median of their lowest rows, so a jump or a raised arm changes neither. Its middle is the mean of theirs. With a backdrop of words, or a video whose setting is not the picture closely enough, the figure is the one box of what moves over the clip, as the loop cut finds it. A part that keeps still is not in that box, and the cut says so.

One transform serves every picture of the clip. The figure stands as tall as the still's figure, or `--height N` game pixels, its feet on the still's foot line and its middle on the still's. Every picture is one box of the frame: the one that holds the figure in every frame, with a margin of 8% of its height, not the whole stage. The cut says all of it: "the figure is 33% of the video's height: its pictures are enlarged 1.9 times". Over 1.5 times it says the pictures are softer than the video. An enlarged picture is drawn between the video's pixels. With no figure found each frame is kept whole, and the cut says that.

The clip's candidate keeps the figure's height, foot and box (`figure_fit`), so the video cut again, by `--video` or the set's `recut`, gives the same pictures. `--whole-frame` is the other way: each frame whole, drawn as tall as the still, whatever size the figure is in it. The prompt is the same either way.

**Lifting the figure.** A clip that is laid over a room of the game needs its figure with nothing behind it. A flat ground of a strong hue is keyed, and leaves that hue in fur and hair. A grey ground can't be keyed at all: fur in shade is the ground's grey and goes clear with it. So make the clip on a plain studio, `--backdrop "A seamless photo studio: one plain, even, mid-grey backdrop and floor with no horizon line, no wall, no objects. The character casts one soft shadow on the floor."`, and cut it with `--lift auto`. The figure is then told by its shape:

1. A mask of each frame says what is subject. `auto` and `vision` are a Mac's own subject lifting, with nothing to download: gp builds a small helper with `swiftc` the first time. `birefnet` is BiRefNet's matting model (MIT), run by `uv` in a Python of its own; its first run downloads PyTorch and the model, about 3 GB. `--lift-masks DIR` takes masks from anywhere else, one PNG for each frame of the video, white the figure. A matte video that a service returns beside its clip is such masks once ffmpeg has written its frames: `ffmpeg -i matte.mp4 DIR/%05d.png`. No model gp calls returns one. On one cat the Mac's mask and BiRefNet's were all but the same.
2. The mask is pulled in a little, and the ground's colour is taken out of the edge's pixels, so no rim of the studio's grey shows against a bright room.
3. The shadow the model drew on the floor is kept as its own darkening: black, as opaque as the frame is darker than the ground there. It then darkens whatever floor is under it. A shadow on the wall behind the figure, such as a raised arm's, is not kept.

The ground is measured in each frame and at each place in it, from the ends of every row, never taken as known. The same words gave a flat mid grey on `kling_4_flash`, and on `kling_4` a darker wall over a lighter floor with dark corners. A frame where the figure hides the ground's ends takes the nearest frame's. On a setting that is not plain the mask alone cuts, and the cut says so.

The clip is sized by the figure the masks show, as on a backdrop: as tall as the still's figure, its feet on the still's foot line, whatever size the model drew it. The candidate keeps what it was lifted by (`lift`), and the video cut again lifts it the same way; `--lift none` leaves the ground in. `--no-shadow` leaves the floor's shadow out, and the candidate keeps that too (`shadow = none`): a shadow painted into each picture differs from one character to the next and jumps where one clip joins another, so a game with several characters draws its own. A mask is found by shape, so the frame's contrast, colour and size change nothing in it.

**The pictures.** A move-driven clip keeps every frame of the whole video, 24 a second from these models, and a loop is not cut short. Its length in game frames is the video's at speed 1. `--rate 12` keeps fewer. The pictures are PNGs, so their size is the clip's cost to load: the dry run prints about how many there will be and about how large, and the cut prints what they are.

**The speed.** How fast a clip plays is a setting of its cut, not of its video. The cut writes when each picture shows, in game frames at 60 a second, and `--speed N` divides the clip's length by N: the same pictures, each held 1/N as long, and a loop that many times shorter. 1 is the video's own speed, and about 1.6 looked right for one slow move. Where a picture would be held under one game frame, pictures are skipped evenly and the cut says how many. The cut prints the length: "length: 3.10 s, 4.0 beats at 77 a minute, at speed 1.6 (4.96 s at the video's own)". The beats are said when a tempo is given, `--bpm N` or the set's `bpm`. `--beats N` takes the speed that makes the clip N beats long at that tempo, to the nearest game frame. The clip's candidate keeps a speed other than 1 (`speed`), and the same video cut again with `--video` takes it unless the cut says another. `--hold N` is the other way to time a clip, game frames a picture, and goes with neither.

The speed changes no video and costs nothing: the set's `recut --speed N` or `--beats N` cuts a made clip again at another. The right speed depends on the music the game plays, so it is set for each clip. A game that changes its tempo while it plays is not covered yet: a clip has one speed, fixed when it is cut.

**The cost.** `kling_4` at 720p is 9.4 credits for each second of the clip, and 9.4 again for each second of the longer of the clip and the driver. At 1080p it is 14.1 and 14.1. `kling_4_flash` is 6.3 and 6.3, 29 credits at least, and gp asks it for 720p alone. The sum is rounded up: 3 seconds on `kling_4` are 57 credits, $0.57. The dry run prints the model, the seconds, the size, the move, the crop, the driver's length and size, the pictures, the backdrop, the layers, the prompt and the cost, and makes no call. A real call asks first unless `--yes`, and the run's ledger keeps its lines with the service's own estimate.

**The recipe** keeps the move's name and its video's sha256 (`driven_by`), with its rig's sha256 when the rig drove, the model, the seconds, the size, the ground, the backdrop or its picture's sha256, the crop, the prompt and its layers. `--redo` alone sends it again, and refuses when the move's video, its rig, the still or the backdrop's picture has changed. A still is the same once its pose is approved: the recipe keeps the theme's picture of it (`still_drawn`), which an approval does not change. An approved still is its approved candidate, kept in the run as it was made, and the theme's file is only how the theme draws it: a picture of the theme that a kept recipe of the run says drew that candidate is the same still, though the theme's file has since been written again (in another format, say). A recipe whose call sent a picture the theme no longer has is sent again from the approved candidate, never from the theme's copy, and the dry run names the file. Neither model takes a seed, so a remake is a new take. `--redo --model MODEL` sends the same recipe on another model: a draft made on `kling_4_flash` is made final on `kling_4`, and the new recipe keeps the model and task it was remade from (`remade_from`). A flash clip's dry run says what its final costs.

The video that comes back starts where the move does, not on the still. So the figure of the clip's first picture is drawn as tall as the still, with its foot where the still's is.

`--video FILE` cuts a kept video again for nothing. The cut takes the recipe of the call that made the video, whichever clip it was made for: a clip on a backdrop keeps what is behind its figure with no `--backdrop` said again.

## A character's set

A character's set says once which moves he does. `gp theme actor moves` shows what is made, what is missing and what the rest costs, and makes the missing clips on one yes.

```sh
gp theme actor moves add mygame paper fox-spin --actor fox --move spin --pose spin --loop
gp theme actor moves defaults mygame paper --actor fox --backdrop "a plain grey studio"
gp theme actor moves status mygame paper --actor fox
gp theme actor moves make mygame paper --actor fox --dry-run
gp theme actor moves make mygame paper --actor fox --final
gp theme actor moves recut mygame paper --actor fox --rate 12
gp theme actor moves defaults mygame paper --actor fox --bpm 77
gp theme actor moves recut mygame paper --actor fox --only fox-spin --beats 4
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
| `speed` | How fast a clip plays against its video, for a clip that says none. Default 1 |
| `lift` | What each clip's figure is lifted from its ground by: `auto`, `vision` or `birefnet` ("Lifting the figure"). A clip with `whole_frame` is not lifted |
| `no_shadow` | The floor's shadow is left out of each lifted clip (`--no-shadow`): `defaults --shadow none` |
| `strands` | Fine light strands past the figure's edge are kept in each lifted clip (`--strands`): `defaults --strands kept` |
| `bpm` | The tempo the clips play to, in beats a minute. Each cut says its length in beats, and a clip's `beats` are counted at it |
| `clip.name` | The clip's name, its folder under `theme/art/clips` |
| `clip.move` | The move's name in the library |
| `clip.sha256` | The move's video the clip was last made from. `make` writes it |
| `clip.pose`, `clip.play` | What the clip is shown for: a pose, or a sequence the game starts by name (`ENTITY.NAME`). A pose plays one loop, so one clip with `loop` names a pose. Any number name a sequence each |
| `clip.replace` | `gp theme pose clip`'s `--replace`: its loop takes the pose's from the clip that has it |
| `clip.loop`, `clip.crop`, `clip.seconds`, `clip.turns`, `clip.words`, `clip.whole_frame` | `gp theme pose clip`'s `--loop`, `--move-crop`, `--seconds`, `--turns`, `--words` and `--whole-frame` |
| `clip.speed`, `clip.beats` | The clip's own speed, or its length in beats at the set's `bpm`. With beats, each cut takes the speed that makes it that long |
| `clip.backdrop`, `clip.model`, `clip.rate`, `clip.count` | The clip's own, in place of the set's |

| Command | What it does |
|---|---|
| `add CLIP --move NAME --pose POSE` | Puts a clip in the set, or changes the one of that name. `--play ENTITY.NAME` in place of `--pose`. `--replace` with `--pose` and `--loop` takes the pose's loop from the clip that has it. `--rate` or `--count` says how many pictures it keeps, `--speed` or `--beats` how fast it plays and `--turns` how many turns of a loop are sent. It refuses a move the library has not got, a pose the game has not got and a second clip that loops on one pose, and prints the move's rights |
| `drop CLIP` | Takes a clip out of the set. Its pictures stay in the theme |
| `defaults` | Sets `--model`, `--draft-model`, `--ratio`, `--backdrop`, `--backdrop-picture`, `--rate`, `--count`, `--speed` and `--bpm`, and how every clip's figure is lifted from its ground: `--lift` (auto, vision or birefnet), `--shadow none` (the floor's shadow left out, so a game draws one shadow for all its characters) and `--strands kept` (whiskers and wisps of hair past the figure's edge kept). An empty value takes one off |
| `status` | One line a clip: its state, the model it was made on, its move's style and rights, its pictures with how many a second and their size on disk, and what a draft and a final of it cost. A clip not yet made shows about how many pictures it would have. Then the clips of his the set does not name, and the totals. `--json` gives the same |
| `joins` | How his clips join, with no call: the change of his outline from each clip's last picture to each other's first, and round to its own, each picture laid with its foot on one point. It is said in times the fastest step either clip takes between two of its own pictures (the step 19 in 20 are under), and a join of `--over` (2) times or more will be seen to jump with him standing in one place. `--only CLIP,...` names the clips; the default is every clip of his the theme has |
| `beside --clip CLIP --out FILE.mp4` | A video of one clip beside the move that drove it, with no call: the clip's pictures on the left on a flat ground, the move on the right, round and round at the clip's rate. Picture k of the clip's N goes with the move's frame the same part of the way round its turn, and each side shows its number, so a clip that trails its move is seen and counted. The move is the one the clip's cut names, else the set's, cut to the part that was sent. A driver that played more than one turn gives one turn. `--rounds N` (3) says how many times it goes round. It prints the move and how many pictures and frames were paired. The file is refused inside a git work tree |
| `routine FILE [--out FILE.mp4]` | A routine (`gp move routine`) with this actor as itself, with no call: which of the routine's moves he has a clip for and which he has none for, and with `--out` the routine's video with his clips in his figure's place. `--who N` says which of the routine's actors he is and `--tall N` his height in times the plain figure's. A clip stands for a move when the move that drove it is that move, or was drawn from the same phrase in his build |
| `routine-make FILE --pose POSE` | Makes every clip he lacks for a routine, one paid call each, one after another. Without `--yes` it is a dry run: each missing clip with its move, its seconds and its cost, then the whole cost as one total, with no call and nothing written. Each move he has no clip for goes in his set as the clip `ACTOR-MOVE`, looping on `--pose` with `replace`, so it takes the pose's loop from the clip before it. It is driven by the move drawn from the same phrase in his build: `--build BUILD.toml` says the build, else it is the one build the moves that drove his clips were drawn in, else the plain figure. A move the library has not got in his build is drawn first as `MOVE-ACTOR`, with no call, and the dry run says which; its cost there is the plain move's. `--model` and `--backdrop` are the new clips' own, `--lift BY`, `--no-shadow` and `--strands` are kept in the set for all its clips, and `--budget CREDITS` stops before a call would pass it. The same command goes on from where a run stopped, as `make` does: a call the ledger has paid for is cut or taken up with no new one, and a clip already made is left |
| `make` | Makes each missing and stale clip. `--draft` (the default) makes them on the draft model. `--final` makes them on the final model and sends each draft's recipe again on it (`--redo --model`). `--only CLIP,...` names the clips, `--budget CREDITS` stops before a call would pass it, and `--dry-run` prints each call and the total |
| `recut` | Cuts each made clip again from the video the run keeps, at the set's rate or `--rate N`: no call and no credits. `--speed N` or `--beats N` cuts them at another speed, and the set keeps it for each clip cut. Each line says the clip's length in seconds, and in beats when the set has a `bpm`. `--only CLIP,...` names the clips and `--dry-run` writes nothing. The theme plays each new cut at once, and it waits on the pending page. An approved clip's approval stays on its earlier cut until the owner judges the new one, and `status` says `not judged` under it |

`gp theme actor copy FROM_GAME FROM_THEME ACTOR TO_GAME TO_THEME [--as NAME] --dry-run [--replace]` (or `--write` to do it) brings a character made and judged in one theme into another, of the same game or another, with no call. What comes: his record, the pictures it draws (his still among them), his set, every clip of his with its pictures, and each picture's record in the run with its candidates, their recipes and pictures, its approval and the verdicts given on it. Every picture is fitted as a cut fits a clip, by one foot and one height: those of the still the actor of that name has in the new theme, else his own from the body's top left (`--height N` says another, in game pixels), drawn at the new theme's pixels to a game pixel. He is drawn for the body the actor of that name there has, else his own body's name or his name where the new game has it; `--body` says another. `--as NAME` names him, and his clips `ACTOR-...` take the new name. `--dry-run` says what it would write. An actor, set or clip of that name there is left unless `--replace` is given; a behaviour of the new theme that plays a clip of that name then keeps its length and plays the pictures that come. The videos the clips were cut from and the run's ledger stay with the first theme, and a behaviour of the first game's stays there too: its pictures come, and `gp theme pose clip --play` puts them on a sequence of the new game's.

A clip is `made`, a `draft` (made on the draft model), `missing` or `stale`. It is stale when the move's video, the rig that drove it, the still or the backdrop's picture is not the one it was made from, or when another move drove it. Approving the still does not make its clips stale.

Each clip is one `gp theme pose clip --move` with the entry's flags, run in the same process. So a cost in `status` is the cost that clip's own dry run prints. `make` asks once for the whole cost, or takes `--yes`. It stops at the first clip that fails and says what was made and what was not. A clip that loops on a pose where another clip's loop plays fails so ([theme-kit.md](theme-kit.md#a-poses-clip-from-a-video)), and a clip shown for a sequence never does. The same command goes on from there: a video the ledger has paid for is cut, or its task taken up, with no new call. An approved clip that is stale is made again with `--redo`, and its line says so.

`status` and `make` print how many clips are driven by a move that is not `mine` or `licensed`. Those are for trials. Neither refuses.

`gp theme actor check` has a line for each character with a set: how many of its clips are made and how many are stale. It is no problem of the theme's.

Over MCP, `actor_make` with `moves` runs `make`, a dry run unless `dry_run` is false. `status` runs through `gp_run`.
