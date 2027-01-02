# The mechanic page

`gp serve` hosts the page at `http://127.0.0.1:7710/mechanic/GAME/`, and its
root opens it (crates/gp-cli/src/serve/pages.rs mounts the page's server,
crates/gp-cli/src/mechanic/server.rs). That address opens
[the screen](#the-screen) (`mechanic/screen.html`), the one page the owner
works on, and so does `index.html` under it. The older page, with its tabs
(CLIPS, REFINE, PLAY, THEMES), was removed on 2026-11-27 (the owner,
2026-11-26: "get rid of the older one"), and with it the files only it
loaded: `mechanic/details/`, the REFINE pane's parts in `mechanic/refine/`
and the THEMES pane, `mechanic/themes/pane.js`, with the routes that served
them. `mechanic::page_files`'s test follows what the served pages load and
fails while a file under `mechanic/` is left that none of them loads.
`gp mechanic start GAME [MECHANIC]` opens the page, starting `gp serve`
when none answers; `--own-server` serves the page alone on 127.0.0.1:7712
(the first screen at `/start/` is gp serve's, so there the logo opens the
game's page). The page is `mechanic/` in this repo, plain HTML, CSS and
JavaScript. Its pages:

| Address | Files | What |
|---|---|---|
| `/mechanic/GAME/` (`screen.html`) | screen.html, screen.js, ui.css, screen.css, model-load.js, card-game.js, card-answer.js, nesplayer.js, and the shared controls.js | [The screen](#the-screen): the original beside the model; with `?page=loop`, the loop's page |
| `/start/` | start.html, ui.css, style.css, journeys/, picture-card.css, sound-card.js, sprite-card.js | [The first screen](#the-first-screen) and a copy's steps |
| `gp mechanic watch`'s page | watch.html, watch.js, ui.css, style.css | The agent's status, pins, problems, talk and log, for a person watching an agent work |
| `/refine` | refine.html, refine.js, refine.css, ui.css, style.css | The refinement view: the rule `gp rule` found and the last `gp model refine` run, for developers |

The game is the one in the address; gp serve's root opens the one opened
last, kept in `$GP_HOME/work/serve/last-game`, else the first screen,
which lists them. For a game whose roms.toml names several sets (Tapper's
tapper, rbtapper, tapperg, sutapper and tappera; Donkey Kong's OE and JU),
`gp mechanic start --rom SET|FILE` and `gp serve --rom GAME=SET|FILE`
choose the set: the screen plays it, draws the model with that set's
pictures (lifted by the same asset map into
`$GP_HOME/work/assets/SOURCE@SET`), and the choice is kept for the game
(`$GP_HOME/mechanics/GAME/rom-set`).

With no game in the games checkout, the first screen's PORT A GAME I OWN
leads into the conversation: what the person needs (their own copy of the
game, as a file), and what to say to their agent, with the next-step
loop's own sentences for stages 0 to 2 (crate::next). It looks again every
5 s and opens the game once the agent has brought one in. Page text names
what to press or what to ask the agent, never a gp command; commands are
left only in the standalone /refine page and in error texts from the
server, both for developers.

The first time a game's page is asked for, gp serve makes its server on a
thread of its own, since that can build the game's hook code (the first
time after a new gp: 36 s for Donkey Kong). Until it is ready,
`/mechanic/GAME/` answers at once with a page that says "Getting the game
ready. This takes about half a minute the first time." in the status line
and the game pane, asks `GET /api/mechanic/GAME/ready` every second and
loads the game when it is ready. Two requests start one build. If making
it fails, the page says so in plain words, with the error to give the
agent and TRY AGAIN (`?again=1`).

The agent's yes cards (the asks `gp_run` leaves when it refuses a command
for want of a yes, docs/mcp.md "Every command") are in the screen's YOUR
TURN, each with its answers (The card, below; `GET /api/asks`, `POST /api/asks/ID`). A copy's
proposals, a change to how their copy sounds and a sprite edit
(`mechanic/sound-card.js`, `sprite-card.js`, whose look is
`picture-card.css`), are cards on the copy's steps on the first screen,
each with ACCEPT and REJECT. The sound card plays the first seconds of the song
as it is and with the change (`GET /api/sounds/ID/old.wav`, `new.wav`;
the answer goes to `POST /api/sounds/ID`), and takes a sound for one role
of a large-art theme (a proposal of kind `role`, from `gp theme sound
propose DIR --role ROLE --wav FILE`, issue #30). The sprite card shows the
sprite before and after close up and in the recorded frames (`GET
/api/sprites/ID/edit.png`, `context.png`; the answer goes to `POST
/api/sprites/ID`; docs/sprite-editing.md, "On the page").

The old inspector's views (wave 8) are drawn by the editor's build, which
gp serve serves at `/index.html` (`just editor`): `?embed=game&run=GAME`
or `?embed=inspector&run=GAME` draws one view with no header, in the
page's colors (`editor/src/Embed.tsx`, `editor/src/App.tsx`), and
`/index.html` with no `?embed=` sends the visitor to the page at `/`. The
older page framed them in REFINE and its DETAILS drawer; no page frames
them now. The server still takes point and tell's request (`POST
/api/capture/GAME/input`, kind `request`, which with no capture run becomes
the person's turn in the open mechanic's talk with a `point` field), which
only REFINE sent.

## The first screen

`/start/` (and gp serve's root when no game or copy was opened yet) asks
what the person wants to do (issue #5). It is `mechanic/start.html` with
`mechanic/journeys/` (start.js, journey.js, tabs.js, journeys.css), served by
`crates/gp-cli/src/serve/journeys.rs`. The game page's GAME PRINTER logo
opens it. It says once, at the top, what the model is (the game's rules
as a plain-text file) and what a template is (a game's rules without its
pictures, that a new game is built on), then offers three choices:

- PORT A GAME I OWN: what to bring and what to say to the agent (above),
  or the games under way to carry on with.
- MAKE A THEME FOR A GAME: the game (a game here, or one of the person's
  new games), a name and the style in words; MAKE MY THEME runs
  `gp theme look new` into `$GP_HOME/work/themes/NAME/`, named
  `local/NAME` (NAME from the title: lowercase letters, digits and `-`).
- MAKE A NEW GAME: the templates (the open ones), and a name; MAKE MY GAME
  runs `template_fork` into `$GP_HOME/work/mcp/NAME/`.

Under them, CARRY ON lists every copy (a theme or a new game: its name,
the game or template it came from, when it last changed, its step and
whose turn it is) with CARRY ON, and every game being ported with a link
to its page. CARRY ON for a new game opens the page every game has
(`/mechanic/NAME/`), and STEPS beside it opens its six steps. There is no delete: a copy deleted is work lost, and the
folders stay where the tools made them.

A copy opens on the same page at `/start/?copy=KIND/NAME`, at its step:
where it stands and the one next step with whose turn it is (YOU, YOUR
AGENT, THE TOOLS), the agent's cards (YES and NO, and the pictures and
sound changes it proposes with ACCEPT and REJECT), and its six steps, the
one now open.

The tabs follow the open copy (issue #5, the owner's decision). The
header's picker names what is open, a game being ported or a copy, on the
first screen's page and on the game's page alike, and the tab bar under it
shows that one's tabs (`mechanic/journeys/tabs.js`):

| Open | Tabs | It opens at |
|---|---|---|
| A port | CLIPS, REFINE, PLAY, THEMES, on the game's page at `/mechanic/GAME/`, as before | CLIPS |
| A theme | PLAY (the game in that look, in a frame of the page: for a theme of a game in the games checkout, [the screen](#the-screen) with the theme picked and the model alone; for a theme of a new game or a template, SEE IT IN THE GAME's `gp theme look play`, passed through gp serve), THEMES (the theme's journey, BESIDE THE ORIGINAL in its step 5) | THEMES |
| A new game, from nothing or a template | Its own page at `/mechanic/NAME/`, the game alone on its screen. STEPS on the first screen opens PLAY (the game built to play, or BUILD IT TO PLAY) and STEPS (its journey) | Its own page |

CLIPS and REFINE hide for a theme and a new game: neither has an original
to match clip by clip. The tab is in the URL (`&tab=play`, `themes`,
`steps`); CARRY ON, MAKE MY THEME and gp serve's root open a theme at its
first tab. For a new game the three open its own page. Leaving PLAY stops the game in it.

The steps, what each needs and when each is the step are in
[progress.md](progress.md#copies-and-the-other-journeys); the answer is
the same one `gp progress --next --copy` and the MCP tool `next` give, so
the page and the agent agree on whose turn it is. gp serve's root opens
the copy opened last when it was opened after the last game.

Each button runs a gp command through the agent's own `gp_run` (or
`template_fork` and `build_publish`), marked as the person's, so the
policy, the agent's log and the running record are the same as for the
agent. None spends money, publishes or deletes. SEE IT IN THE GAME on a
theme of a game in the games checkout starts nothing: it answers with the
game's [screen](#the-screen) on gp serve, the theme picked and the model
alone (`/mechanic/GAME/screen.html?pictures=THEME&view=solo`), which PLAY
holds in its frame. On a theme of a new game or a template it runs
`gp theme look play --background` as before, the game opening from its own
files with no ROM; `gp theme look play` stays for the command line. The
route that passes a look-play server through (`/look/`) still answers for
those. The theme's share step
shows the share link and the words of the publish request to send by
hand. A new game's last step, Play and share, has MAKE A SHARE LINK:
`gp game share` makes the copy a package (`local/NAME`, a new version each
time), builds it with its own pictures and no ROM (build-page.sh), and
publishes it into the person's own registry on this computer
(`$GP_HOME/work/share/registry`), after `gp registry publish` has compared
it with every ROM in `$GP_ROM_DIR`; the page goes beside it
(`$GP_HOME/work/share/page`). gp serve serves the two at `/share/`, so the
step's link, `/share/p?g=local/NAME&look=ID`, plays the game with no ROM asked for.
Every theme made for the game in its look step goes in the package, offered
in Settings, and the link opens in the one changed last (`gp game share
--look` names another, or `own` for the game's own pictures); with no theme
the link has no `look`.
The step says in one sentence what it takes for other people to open it:
the page and the registry put online together, on a host that sends the
page's own headers. Nothing is sent anywhere from the page. The THEMES tab of a game stays where a ported game's themes are
fitted and reviewed.

## Layout

The screen page, from the top:

- The header: GAME PRINTER (to the first screen), the game's title,
  PICTURES (the game's own or a theme), the view (SIDE BY SIDE, ON TOP,
  DIFFERENCE, MODEL ONLY), MODEL's transparency slider while ON TOP shows,
  SETTINGS (the model's own settings screen), RECORD, STOP AND SEAL while
  recording, the row a recording goes to, and FOLLOW THE WORK.
- A line that says how to connect an agent, while none connected to gp mcp
  this week, and the follow line (FOLLOWING YOUR AGENT, YOU ARE PLAYING,
  RECORDING, SHOWING YOUR CHOICE, FOLLOW IS OFF).
- The two screens, centred: THE ORIGINAL and THE MODEL (the rebuild's
  preview runs in a frame off screen and is drawn here).
- While a clip shows, its bar: its name, PLAY, the frame slider and the
  frame, BEFORE on a gate card's look, and BACK TO PLAYING.
- The status line: what is worked on, by whom, whether the loop runs or
  waits on the person, and THE LOOP'S PAGE. Under it the keys, and
  CONTROLS' TIMING, folded ([below](#the-controls-timing)).
- YOUR TURN, then the game's scoreboard when it has one.

The loop's page (`screen.html?page=loop`) is the same file with
PROGRESS, YOUR TURN and WHAT THE AGENTS ARE DOING (the cards answered, the
quest log, the steps, the workers and the clips) in place of the
scoreboard; it shows the screens only while a clip is open on them. Both
are laid out in [the screen](#the-screen).

The pose workspace (`screen.html?page=poses&look=THEME`) is the same file
again with the pose editor alone in it, one window tall: no screens, no
YOUR TURN, no player and no polling. It is laid out in
[the pose workspace](#the-pose-workspace).

The pending page (`screen.html?page=pending&look=THEME`) is the same file
once more with one list in it: what of the theme waits for the owner's
verdict, the newest group on top. It is laid out in
[the pending page](#the-pending-page).

A click on a quest log row only opens it: its clips, notes and talk show,
and nothing goes to the agent. RECORD INTO THIS ROW on the open row makes
it the row the next recording goes to, and SEND puts the typed words in
its talk as the person's turn. The rows follow the session poll with no
click: turns, `queue.json` and the gate's `status.json`.

## The model

The rebuild played live is the interpreter preview of the game's model
(scripts/web/build-preview.sh), built on first use into
`$GP_HOME/work/mechanic-preview/GAME/` (a few minutes the first time) and
built again in the background when the model, its mapping, profiles, hooks,
module or lifted assets, or the preview's crates, change. The preview's
crates, its build script and its page scripts are the person's own
gameprinter checkout's, on its branch: the one the server's checkout is a
worktree of (`live::source`), as `gp theme look play` builds its page from
the checkout it runs in. A published gp's checkout can be a worktree on
another commit (until 2026-12-17 the tool gate's tree). On 2026-11-29 the screen page, built from
a tree without the owner's branch's board code, drew a theme's colour-bank
pictures as the originals while theme look play, built from that branch,
drew them (row screen-page-banked-pictures). The page's own files are
served from that checkout, read when each is asked for, not from the
build: those `scripts/web/page/scripts.txt` names (build-preview.sh copies
the same list into a build) and every script the checkout's preview.js
imports, directly or through another (`live::page_scripts`). On 2026-12-08
a list compiled into gp served a new theme-files.js from a build older than
the checkout's preview.js, and the page failed with "does not provide an
export named 'readPieces'". A script the checkout's preview.js imports
that neither the checkout nor the build has is named in the answer's 404
and by `gp loop health` as a PROBLEM for each game's build. A game with hooks
plays its module (`--module`, or `$GP_HOME/work/modules/GAME.wasm`). The
server's pages are cross-origin isolated, since the module runs in a Worker
with a shared buffer. The game's frame itself (the rebuild's preview, a
new game built to play, and `/share/`) goes out under the public page's
own headers, its Content-Security-Policy among them
(scripts/web/public/_headers, read by `gp_mcp::page_headers`), so a game
plays here under the same rules as on the public page.

In MODEL ONLY a new build goes on from where the person is, as PLAY for a
new game does ([tuning it by playing](originals.md#tuning-it-by-playing)):
the page hands it the game as a save (`?place=1`), and a build a save
doesn't fit (a number, a rule or a stage changed) starts at the level being
played. Beside the original it joins at the original's frame, as before.

The game's folder is a working copy, and the page says what of it isn't
kept yet (GitHub issue 352). Under the screens, while anything differs from
the game as last kept, it lists each file and, for a TOML file, each value
that moved, with KEEP and DROP: `gp game changed`, `gp game keep` and `gp
game drop` on that folder. For a game in a games checkout "last kept" is the
checkout's HEAD, KEEP commits the game's own files there and pushes nothing,
and what DROP takes away is saved as a commit of its own. The files are
whatever changed in the folder, whoever changed them, a theme being made
among them.

| Route | What |
|---|---|
| `GET api/rebuild/working` | `working` (what `gp game changed` says) and `jobs` (the last `keep` and `drop` since the server started) |
| `POST api/rebuild/working/keep`, `.../drop` | Starts one; refused while either runs |

A server that wasn't given `--module` follows the package's hook code: every half minute it builds the module again when the code changed (`Rebuild::follow`), and the preview built next and a clip scored on the model play that one (`Rebuild::module_now`). Until 2026-11-24 it kept the module of its start, so hook code landed under a running server did nothing on its page.

An arcade game's model plays the same way (issue #3), keyed as a cabinet,
its bodies drawn by tile kind or, where the model names them, with its
board's own art (docs/formats/board-art.md).

MODEL ONLY plays the model alone at its own size, from its own start, with
its own random numbers. SETTINGS (F1, or the right stick's press) opens the
model's own settings screen inside the game, in MODEL ONLY; beside the
original the model is always the model as written.

## States and keys

The keys are read by screen.js (its keydown handler); the game's own
buttons go to the shared controls ([docs/controls.md](controls.md)), keyboard
or gamepad.

| State | Keys |
|---|---|
| Live: the person plays the original, the model follows | Game buttons play. R records; R again sends the clip to the row it goes to. T pauses to point and tell. V starts and stops a video of the play ([a video of your play](#a-video-of-your-play)). F puts the screens in full screen and back. F1 opens the settings screen. The model's sound is switched on its settings screen's Sound line ([settings](settings.md)). A browser starts no sound for a controller's buttons, so one who has pressed only those is asked over the screens to click or press a key |
| Recording | Game buttons play. R stops and sends. STOP AND SEAL keeps the run sealed instead ([sealed runs](#sealed-runs)) |
| A clip on both screens | Space or Enter plays and stands still. Left and right step a frame. Esc goes back to live play |
| Following the agent's work | As a clip. R takes the screen back and records; any other game button goes back to live play |
| The settings screen open | Its keys go to it alone |
| Pointing ([point and tell](#point-and-tell)) | The game holds. A click or a drag on a screen is the box; T or Esc puts it away |
| Typing in a box | The keys are the box's; Esc leaves it |

## Sealed runs

STOP AND SEAL while recording seals the run: the page asks which part it
plays, and it goes to `$GP_HOME/sealed/GAME/sealed-run/clips/` with that
name as its note, outside every session, and no row and no agent hears of
it. Only the play up to its start goes to the shared paths. The
scoreboard's HELD OUT lines score the sealed runs (`gp sealed score`). The guard that keeps
every other tool off them, and a sealed run on the model, are `gp sealed`'s
([sealed.md](sealed.md)).

## The decision model at the controller

`gp mechanic demo GAME MECHANIC --hint TEXT` plays from a clip's start
(`--from`, by default the newest) with Laya picking the buttons every few
frames, until the mechanic shows; the page watches it as it plays.
`gp mechanic say --judge` has Laya pick among a question's choices from the
shown clip's measured jumps. Both ask Laya on 127.0.0.1:7720. One already
answering there is used as it is, whoever started it. Else the tool asks
`gp serve` (`POST /api/laya/start` at `$GP_SERVE_URL`, by default
127.0.0.1:7710) to start it: gp serve runs scripts/laya/serve.mjs on the
install already there (`$LAYA_DIR`, else `$GP_HOME/work/laya`, with the
weights cached in
`~/.cache/receptron-laya`), waits until it answers, and stops it when gp
serve stops; `GET /api/laya` says which. With no gp serve running the tool
starts Laya for itself and stops it when it ends. Nothing is installed by
either: with no install the error says to run `just laya`, which installs
@receptron/laya under `$GP_HOME/work/laya` and fetches the weights (about
1.7 GB) on first use. Both read the player's place from the game's state
mapping. On an arcade game (Tapper, whose mapping names the player) the
demo offers Laya the board's chords instead of the pad's: up, down, left,
right, tap, wait, coin and start (gp-explore's arcade palette), keeps the
clip as an arcade log, and plays its `--frames` without counting jumps,
which are a platformer's measure; `--judge`'s jump measures stay the NES's.

## The tools first: gp mechanic triage

The quest log is for play only the person can get. `gp mechanic triage
GAME` has the tools try each row first, and each lead (`gp mechanic leads`,
NES only), with a budget counted in plays and tries so every machine gets
the same result: the corpus, the steps and autoplay's logs are played to
their end, and the seeded search makes `--tries` runs (300). Only the
auto-player's program has a time limit, `--budget` seconds against a hang,
and a run it cuts isn't used. What a row has to show is a test
on RAM in the game's package folder, `triage.toml` (its format is in
`crates/gp-cli/src/mechanic/triage.rs`): it comes to hold when a clip shows
the row. The tools, in order:

| Tool | What it tries |
|---|---|
| corpus | The corpus plan's clips, each play once, the test looked for inside each clip |
| script | The row's `try` steps (probe steps) from its `from` start |
| autoplay | The game's own auto-player, `gp mechanic autoplay`, which runs the driver the game's checks.toml `[autoplay]` names in its folder (arcade; a game without one has none; `--autoplay` or $GP_AUTOPLAY name another): once from power-on, then on from the row's near point, a save point |
| search | Seeded presses from the row's near point, the generator `gp capture dense` uses |
| demo | `gp mechanic demo` with Laya (NES), when Laya answers |

A run that shows the row is cut around the frame the test holds and saved
into the row's session as a clip with `by = "tools"` and its `tool`: a path
and the presses after it, scored like any clip. The row's `triage` says
"tools", or "you" with why each tool missed and a request: the start (a
path and frame where the row's `near` test first held, in a corpus clip or
the tools' own runs), what to do and when to stop.

The quest log shows NEEDS YOU rows first with their request and PLAY FROM
HERE, which opens the row, plays the request's path to its frame unseen,
makes that the quick save (F8 goes back to it) and starts recording into
the row: the person plays only the hard stretch. Rows the tools made are
under DONE BY THE TOOLS, collapsed, with their clips. Rows not triaged show
as before.

## The screen

`/mechanic/GAME/screen.html` (mechanic/screen.html and screen.js) is one
screen for a person who talks to their agent and watches: no tabs, no
graphs. At the top, centred, THE ORIGINAL (their ROM, played by the page's
player as CLIPS plays it) and THE MODEL (the rebuild's preview in a frame
off screen, driven as CLIPS's PLAY THE MODEL drives it). The header has the
PICTURES picker (the game's own; each theme in the game's folder,
`GAME/themes/NAME` with its kit left out, published or not; each of the
person's theme copies made from the game; and each theme folder a row of
the quest log names with `--look DIR`, below), the view (SIDE BY SIDE; ON TOP, the model over the original at the
transparency the slider sets; DIFFERENCE, black where they match; MODEL
ONLY, the model alone at its own size, played live from its own start, as
`gp theme look play` played a theme) and RECORD. Right under the header,
when the game has a `scoreboard.toml`, is its scoreboard: a line for each
part of the game worked on, with its game state, background and sprites
matched and how each moved, read from gp serve's `GET
/api/scoreboard/GAME` every 20 seconds (docs/loop.md, The scoreboard).

A theme folder made elsewhere (a fitted copy, say) goes in the PICTURES
picker with `gp theme look stage DIR --game GAME`, never by copying folders
into `$GP_HOME/work/themes/` by hand: it copies the folder's `theme/` there
under its own package name's last part (or, with `--as-shipped`, under the
id and package name of the game's shipped theme it stands in for), writes
the journey that names the game, checks the copy with `gp theme look check`
before the picker changes, and prints the picker's list as it now is. A
copy of the person's at that id waits in `$GP_HOME/work/themes/.aside/ID/`
until `gp theme look stage ID --game GAME --off` takes the staged one off
and puts it back.

### Point and tell

POINT AND TELL (or T, unless the game plays on it) holds the game where it
is, live or in a clip, in any view. The person clicks a spot or drags a box
on a screen around what is wrong; a click is a box one level cell big. The
model's frame says what is under the box (preview.js's `under`): each body
there, nearest and topmost first, with its kind, its picture's file and,
in a theme with large art, the art file drawn over it. The page says it in
plain words ("You pointed at the frog (art/frog.png)"), offers the quick
choices (this is missing, wrong position, wrong look, wrong sound, should
react when I hit it) and a box for the words, and REPORT IT keeps them
(`POST api/report`, mechanic/point-tell.js, ported from the editor's
point.ts). A box on THE ORIGINAL is looked up in the model at the same
place, as the two stand at the same frame.

The report is the person's words, so it goes in the games checkout:
`GAME/themes/THEME-src/reports/NNN.toml` when the pictures shown were a
theme's there, else `GAME/reports/NNN.toml`. It names the asset under the
pointer (`asset`: its kind, picture and art file, and the actor when a file
under `THEME-src/actors/` names one of those in quotes), the frame, the
model's frame, the box in game pixels, the view, the side, the words and
the choice, and stays `state = "open"` until someone closes it. A
quest-log row in the home (status next, named `report-` and the asset)
names the same asset and the report's file, and links to the frame: live
beside the original, a clip of the play up to it (the row's `clip`, and
`frames` the last two seconds before the frame); a clip shown, that clip
(`from_clip`); in MODEL ONLY, the model's presses from its own start, kept
as `$GP_HOME/reports/GAME/ROW.frames` (`play`). Nothing is sent to an agent;
the loop takes the row.

On the quest log a report's row says REPORT OPEN, or REPORT CLOSED once the
row is done, and the report file closes with it (`state = "closed"` and
`closed_ms`, written by the page's server within half a minute:
play_report.rs `close_with_rows`). When the pictures reported were a
theme's, OPEN ITS WORKSPACE opens the theme's pose workspace with the
actor's poses unfolded when the report names one; a report on the game's
own pictures has no workspace.

Beside REPORT IT, WHAT IS THIS? asks the agent what is in the box, as the
editor's point and tell asks it: gp serve's `POST
/api/capture/GAME/input` makes it the person's turn in the open row's talk
with `point.ask` `explain` and the `gp element explain` call that answers
it (serve/edits.rs). The page on a server of its own has no such route.

### A video of your play

RECORD VIDEO (or V, unless the game plays on it) records what the person
sees and hears as they play, in any view, to a video file:
`$GP_HOME/videos/GAME/play-DATE-TIME[-THEME].webm` (`.mp4` in a browser
that records only that), on their own machine and never in a repo. The
picture is the screens as the page draws them at their own size: in MODEL
ONLY the themed model at the theme's size, its scenes included, as they
paint on the model's canvas. The sound is the model's: the page keeps one
sound context (`__gpAudio`, as the public page does) and the model's frame
plays through the way to the speakers the page offers (`__gpAudioOut`),
which the recording taps, silence first so the sound starts with the
first picture. The pieces go to the server a second at a time
(`api/video/piece`), so a long play is never held in the browser, and the
end (`api/video/done`) writes the file again with its length (ffmpeg
copies the streams; with no ffmpeg it is left as recorded). The presses go
with it: beside the original RECORD runs at the same time and its clip is
sent to the row as RECORD sends one; in MODEL ONLY the model's frames from
its start go beside the video as `NAME.frames`, which the model's page
plays again with `run=`, and `NAME.json` says what it was (the view, the
pictures, the model's frame it began at, the clip). In MODEL ONLY, RECORD
VIDEO also puts the screens in full screen, so one press plays the themed
model full screen; F or Esc leaves full screen and the video goes on. A
clip opened or the view changed ends the video and keeps it, and the
agent's asks for the screen wait for its end.

RECORD keeps the original's presses as a clip, so in MODEL ONLY, where the
original stands still, it records nothing: pressed there it says so beside
itself, in the header, and names RECORD VIDEO.

FULL SCREEN (or F) puts the screens alone in full screen, each as large as
the screen holds it with its shape kept; F or Esc brings the page back.
Point and tell works there too.

### The scale

How many screen pixels a theme draws to each of the game's is picked on
the model's own settings screen (SETTINGS in the header, Esc or F1 when
the model is played alone): its Scale line, under Theme
([settings](settings.md#what-it-shows); GitHub issue 228). The screen page's
header has no control for it. On 2026-12-07 a SCALE picker stood beside
PICTURES for a few hours; the owner: "game printer already gives a
settings screen which is where this belongs i think no in the game ui".
A theme's rules say the scale its pictures were made at (`scale 8`: a 32
by 32 sprite is a 256 by 256 picture). The line offers that one and each
power of two under it: 8x, 4x, 2x and 1x for a theme at 8, 2x and 1x for
one at 2. With no pick a theme is drawn at its own scale, as it was
before the setting, unless its rules name another: `#+ draw_scale 4` in a
theme at 8 draws it at 4, and 8x is a pick, for full screen
([the theme format](formats/theme.md)). The module gives the number with
each frame, as `draw` beside `scale`, and `resample.js`'s `defaultScale`
takes it when it is a whole number no larger than the theme's own.

Why a theme at 8 would ask for 4: on a screen of two pixels a point the
board at 4 is 2048 by 1920 pixels, which is what the page's window shows,
so a canvas at 8 was only shrunk by the browser to the same picture
(measured on 2026-12-07 on a 5120 by 2880 display, which cannot show the
3840 rows of the board at 8 at all). The owner, of the two side by side:
"to my eye they look about identical", and of 8 as the pick: "8x does
look better zoomed". For a day (2026-12-07 to 12-08) the page drew every
theme made over 4 at 4. That changed a theme made at 6 whose owner had not
asked for it ("leave turnips alone"), so the smaller scale is now the
theme's to ask for.

The model's page (`scripts/web/page/preview.js`) does the work, on the
screen page and in the public page's player alike:

- The canvas is the board's size times the scale picked. Places and sizes
  in a frame are sixteenths of a game pixel, so nothing else moves.
- A picture drawn under its own size is shrunk once, to the size of its
  box, with a lanczos filter of three lobes (`scripts/web/page/resample.js`),
  and the copy is what every later frame draws. The colours are multiplied
  by their alpha while they are filtered, so a see-through pixel's colour
  doesn't show at an edge. The owner compared lanczos, box and nearest on
  2026-12-07 and picked lanczos. The canvas is never left to smooth a
  picture 4 or 8 to 1 on every draw.
- The filter runs in a Worker (the same file opened as one), not on the
  thread that draws. When the scale changes, every sprite of the theme is
  queued, a few milliseconds' worth each 16 ms; a picture whose copy
  hasn't come yet is drawn from the whole one. A painted room is shrunk
  the same way when it is drawn under its own size.
- The pick is kept in this browser for the game, as the Theme line's is
  (`localStorage`, `gp-art-scale:GAME` beside `gp-theme:GAME`). A pick
  kept by the header's picker of 2026-12-07 is under the same key and
  still holds.
- `art-scale=N` in the address asks for a scale without keeping it:
  `screen.html?pictures=THEME&art-scale=4` on the screen page, which opens
  the model's page with it, and `index.html?theme=THEME&art-scale=4` on
  the model's page. A number that isn't whole, or is over the theme's
  own, draws what no pick draws. A pick on the Scale line wins over it until
  the page is opened again. (The model's page's `scale=` is another
  thing: the size of the window, F8.)
- The page gives the screen the theme's scales as it opens
  (`gp_settings_scales`, after `gp_settings_themes`) and reads the pick
  from the third line of what a close hands back. A game's module built
  before the export shows no Scale line.

A build of the game made before `resample.js` (the file isn't beside the
page) draws every theme at its own scale and offers no other.

### A theme's scene

A theme can add a scene, such as a credits roll
([the theme format](formats/theme.md#scenes)). The preview plays one
wherever a person plays the model: in keyboard and gamepad play (the play
page, a game's play/ folder, the public page's game frame) and on the
screen page while the person plays the model alone (MODEL ONLY, control
mode). It never plays in test mode or with `run=`, nor on the screen page
beside the original, over it, as their difference, in a clip shown (one
recorded, reviewed or a refine followed) or while recording, since a scene
would hold the model off the frames being compared. `PAGE_MODES` in
`scene-play.js` says this for each way `preview.js` runs, with why.

A scene is checked where the owner plays, on the screen page, by real
play to its moment (until 2026-12-08 the screen page gave the module no
rules, and every check of Last Call's credits ran on the play page, where
they rolled, while the owner saw none). Three tests hold it:
`scripts/web/page/scene-modes.test.mjs` (the screen page and the model's
frame run together: a rule's scene starts in MODEL ONLY and its frames
reach the screen, and no other mode starts one; every word of the address
`preview.js` reads, and every file that opens it, says whether scenes play
there), run by the Rust test
`mechanic::server::tests::every_page_a_person_plays_on_plays_a_themes_scenes`;
and `gp theme look starts THEME --game GAME`, which runs the game's model
over its corpus clips and its attract from power-on and says for each
`#+ scene_when` rule where it fired, or that it never fired, or that no
clip reaches it (not checked), with the tests of
`theme_look::starts::tests`.

- As a look is drawn (`applyLook` in `preview.js`), the page reads the
  file of each `#+ scene NAME FILE` line of the look's rules and gives its
  text to the module that holds the look's art: the game's module
  (`gp_art_scene`) or, for an arcade game, `gp_board.wasm`
  (`gp_board_scene`). The module numbers the scene's own pictures after
  the look's and hands back the whole list. The page gives the same texts
  again whenever the module loads the rules again (a restart in new
  settings, a look put back after one that failed). A scene whose file
  isn't in the look, or that the module can't read, is left out and said
  in the console; the look is drawn without it.
- A scene with `settings TITLE` has a line on the settings screen
  (`gp_settings_scenes`, given after `gp_settings_scales`). Choosing it
  closes the screen and the scene's name comes back on the fourth line of
  what the close hands over.
- A scene with a `#+ scene_when` line starts by itself. The page gives
  the look's scene lines to the game's module (`gp_scene_rules`), which
  tests the rules after each step on the model's counters
  (`gp_present::scene::Starter`), outside the simulation: it reads the
  counters and writes nothing the game reads, so the hashes are the same
  with the rules and without. After each step the page asks whether one
  fired (`gp_scene_due`), and when one did it runs no further game frame
  and plays the scene from the next frame of the browser. A rule is an
  edge from the frame before, so the frame after power-on, a reset, a
  load or a rewind fires nothing; a rule with `once` fires once for each
  time the page is opened, and the module keeps the rules and what fired
  through a restart in new settings. The page gives the rules where
  scenes start (`scenesStart`): in keyboard and gamepad play, and in
  control mode once the page around asks; elsewhere the module has none
  to test.
- On the screen page the model plays in a frame off screen whose canvas
  the page copies to the one the person sees each frame. MODEL ONLY's
  start of the model (`{gp: "frames", kept: true, scenes: true}`) asks
  for scenes (`screenScenes` in screen.js, `controlScenes` in
  `preview.js`'s control mode); any other start (a state loaded beside the
  original, a clip) takes the rules away and ends a scene playing. After
  each frame the person played the frame asks the module whether a rule
  fired; when one did it drops the rest of the frames pushed with it,
  tells the page `{gp: "scene", name}`, and the page sends no game frame
  while the scene plays but one `{gp: "scene-frame", keys, held}` for
  each frame it draws, the keys pressed since the last and the buttons
  held, so the scene's calm, its end on a key or button and its frames
  are the play page's. The frame paints the scene on its canvas and says
  `{gp: "scene", name: null, held}` at the end, `held` being the buttons
  to keep from the game until let go. A rule that fires on a replay (a
  seek, a model loaded again) starts nothing. The screen page's
  `body[data-scene]` is the scene playing.
- While a scene plays the game holds as it does under the settings
  screen: the loop steps no frame and owes no time, so the game is at the
  same frame with the same hash when the scene is over, and the game
  makes no sound. A scene with a `tune` line plays a tune of the game on
  its arcade sound board instead: the page keeps the board as the scene
  starts (`gp_sound_keep`), writes the line's bytes on its first frame,
  runs the board a frame for each frame of the scene and queues its sound
  as the game's, and as the scene ends stops what is still queued and
  puts the board back (`gp_sound_back`), so the game's sound goes on from
  where it was (`tuneStart` and `tuneStop` in `preview.js`, `sceneTune`,
  `tuneWrites` and `tunePlayer` in `scene-play.js`). A `gp_arcade_play.wasm`
  built before those exports plays the scene silent. For the checks,
  `__gp.sceneTune()` is the tune playing (board frames run, the writes),
  `__gp.lastTune` the board's and the game's hashes as the last one
  started and as it ended, and `__gp.boardSoundHash()` the board's now.
  Each frame of the browser the page asks the module for the
  scene's frame (`gp_art_scene_frame` or `gp_board_scene_frame`, in
  `gp_art_frame`'s shape) and paints it with `drawArt`, the code that
  paints a game frame of the look, at the scale the look is drawn at. A
  scene's frame lasts as long as a game frame.
- The scene's own pictures are read when it starts, with the game's
  picture held, for 2 seconds at most; after that it plays without the
  ones still missing.
- It ends when the module has no more frames (the roll's last line has
  left the top, or its `before` frames have passed with no text) or on
  any key or button. A button held as it started ends nothing until it is
  let go and pressed again. A scene its `#+ scene_when` rule started has
  a calm: while it waits for its pictures and for 2 seconds from its
  first frame painted (`SCENE_CALM_MS`) no key or button ends it, the
  keys pressed then are dropped, and a button pressed then ends nothing
  until let go and pressed again, since the player's hands are still on
  the game as it gets there (on 2026-12-08 the owner won Last Call's last
  bonus round on a gamepad and its credits were over on their first
  frames). A scene chosen on the settings screen has none. The game's
  button that ended a scene is the game's from the next frame, so a coin
  or a start pressed during credits the attract mode played counts; a
  button held since the scene started, or pressed in its calm, is kept
  from the game until let go.

`scene-play.js` holds the clock and the buttons (`startScene`,
`stepScene`), where scenes play (`PAGE_MODES`, `pageMode`, `scenesStart`)
and the two sides of the screen page's scenes (`controlScenes`,
`screenScenes`); `scene-play.test.mjs` and `scene-modes.test.mjs` run it
under Node. A build of the
game made before the file, or a module built before the exports, plays no
scene and shows no line for one. For the checks, `__gp.scene` is the name
of the scene playing and `__gp.playScene(NAME)` starts one. A demo
records a scene that way, with its tune, on the play page
(`scripts/web/demo-record-scene.mjs`, [docs/demo-video.md](demo-video.md#recording-a-themes-scene)).

For an NES game with widescreen on, a scene is drawn on the game's own
visible screen, so the canvas narrows for it and widens again after.

### Rooms painted when needed

A theme's rooms and stages are each one canvas, painted from the room's
pieces. Until 2026-12-07 the page decoded every picture of the theme and
painted every room as the theme loaded. Now (GitHub issue 228):

- A room's pieces (the files of the rules' `stage_piece` lines) are not
  read as the theme loads. A room is painted the first time a frame draws
  it: its pieces are decoded, painted into its canvas and let go again.
- The canvases of the last 3 rooms drawn are kept, and older ones too
  while all the kept canvases together are under 64 million pixels:
  every room of a theme at `stage 2` (1024 by 960 each), four at `stage
  8`. One let go is painted again if the game goes back to it.
- The room likely next is painted ahead of the change, once the room on
  screen is painted (asked for together, the room on screen came later
  for it: 0.9 s where alone it took 0.2 s on the screen page). The page keeps
  which room followed which as the game was played in this browser
  (`localStorage`, `gp-rooms:GAME`, by theme; a seek on the screen page
  teaches it nothing); until a room has been left once, the next room the
  theme lists is taken.
- A frame whose room isn't painted yet is not drawn: the picture before
  stays for up to half a second, so the bodies never show with no room
  under them. The game and its sound go on meanwhile.
- A piece no room paints (one a frame draws over the room or under a
  body) is read right after the theme loads, behind the game.
- A piece that can't be read is asked for 3 times, 0.4 and 0.8 s apart
  (`readPieces` in `scripts/web/page/theme-files.js`), and so is each
  picture read as the theme loads. A room painted with pieces still
  missing is shown, and painted again, its pieces asked for again, the
  next time a frame draws it after 2 s, then 4, 8 and up to 30 s while it
  stays short; the canvas it had stays until the new one is painted. A
  piece drawn by itself that fails is asked for again after 2 s. Before
  (GitHub issue 232), a tab cut off from its pieces for a moment (gp
  serve staging the theme's copy again after a landing, or restarted)
  painted the rooms it met then with no pieces and kept them so until a
  reload, and one picture answered 404 as the theme loaded left the
  theme undrawn. `__gp.rooms()` lists the rooms shown short (`short`),
  and its log gives each paint's `missing` count. gp serve's restage
  changes the copy in place, each file renamed over the old one (below,
  after a landing), so a tab no longer finds a file missing then.
- A theme whose sequences' pictures (`#+ play` lines) would hold more than
  256 MB decoded reads them apart, a sequence at a time (GitHub issue 448;
  `clipPlan` in `scripts/web/page/theme-files.js`): a routine's actor has
  a clip of some 118 pictures for each of 23 moves, and read whole as the
  theme loaded one actor was 2,753 requests and 5.8 GB held, since the
  page holds a picture decoded, 4 bytes a pixel. Every 20 frames the page
  asks the game's module which sequences are shown now or within 300
  frames (`gp_art_ahead`: what each body plays, and what its hook says it
  starts, `gp_sim::Ext::plays_ahead`) and reads those, one sequence after
  another, 32 pictures at a time, or the sequence's pack with one request
  where the theme names one (`#+ pack`, `gp theme build --pack`; a pack
  that can't be read is said in the console and its pictures are read
  one by one; a theme installed by itself comes without its packs, and
  nothing is said). One a frame draws before it was read is read at once,
  and the body shows nothing of it until then. The sequences on as the
  theme loads are read before it is drawn, for 4 s at most.
  A sequence read is held as its files, not decoded: a pack stays one
  blob and each picture is a part of it. Decoded are only the picture a
  frame draws and the 8 after it (`clipWindow`), each let go once it is
  behind, and none of a sequence not drawn or coming for 120 frames. A
  frame that asks for a picture not decoded yet shows the one before it,
  never nothing. Held decoded whole, two turns of nine actors at 24
  pictures a second were up to 976 MB and the browser's memory rose
  through the routine; so, under 80 MB are decoded at once. Once the
  page holds more than 32 MB of files it lets go of the sequences wanted
  longest ago, never one drawn or said to be coming in the last 120
  frames. A picture another line draws too, or two sequences share, is
  read with the theme. A smaller theme is read whole, as before.
  `__gp.clips()` says how many sequences the theme has, the ones held,
  their files' bytes (`bytes`, the most `most`), the bytes decoded now
  (`shown`, the most `mostShown`), how many were read and let go, `late`,
  how many a frame drew before they were read, and `stale`, how many
  draws showed the picture before the one asked for. The numbers are in
  docs/theme-kit.md, "A theme of thousands of pictures".

Measured on 2026-12-07 in headless Chrome on the owner's Mac, Tapper's
attract mode, one run each, the working page served by a scratch static
server that passed the game's files on from gp serve:

- Last Call as it is (`scale 2`, `stage 2`, 14 rooms, 263 pieces, most
  1024 by 960): the theme was drawn 2.5 s after the page opened where it
  took 3.5 s before, and the browser's processes held about 1.2 GB where
  they held 1.6 GB. A room of 30 pieces took 60 to 150 ms to fetch and
  decode through that server (7 to 13 ms from files on disk) and under 2
  ms to paint. No frame came later than 16.7 ms in 45 s across four room
  changes.
- A stand-in for 8x (a scratch copy of Last Call with its 545 sprite
  pictures made 4 times the size and `scale 8`, the rooms left at `stage
  2`): 60 frames a second on the 4096 by 3840 canvas, and at 4X and 2X
  about 715 shrunk copies made in the first seconds with no frame later
  than 16.7 ms in 30 s.
- The filter under Node: 9 ms for a 256 by 256 picture to 128 by 128, 24
  ms for 1024 by 960 to 512 by 480, 0.8 s for 4096 by 3840 to 2048 by
  1920.

- The real 8x theme, on 2026-12-08: Last Call at `scale 8` with its rooms
  at `stage 8` (311 MB, 89 pictures of 2000 pixels or more a side, most
  rooms' pieces 4096 by 3840), from gp serve's own page
  (`index.html?files=here&theme=last-call&art-scale=8`) in Chrome 159 on
  the owner's Mac, a window on a 2x screen, Tapper's attract mode, one
  run. The canvas was 4096 by 3840 and the theme was drawn 3.5 s after
  the page opened. Over the next 30 s: 1800 frames, 60 a second, the
  median 16.7 ms, the 99th in a hundred 18.6 ms, the longest 18.7 ms,
  none over 20 ms, across two room changes. 4 of the 14 rooms were
  painted in that time, each when the game came to it: 28 to 32 pieces
  fetched and decoded in 88 to 156 ms and painted in 2 to 5 ms. The
  page's script heap held 89 MB (the decoded pictures are not in that
  figure).

- Safari 27 on the same Mac, the same day and theme, the page opened
  through a scratch server that passed gp serve's files and headers on
  and added a script that measured: the 4096 by 3840 canvas was made and
  drawn with no error, 2.9 s after the page opened. Over 30 s Safari gave
  the page 30 frames a second (890 frames, the median 33.3 ms, the
  longest 110 ms), and gave it the same at 4X (2048 by 1920: 894 frames)
  and at 2X (1024 by 960: 891 frames). So 8x costs Safari no frames that
  2x does not, and Safari's limit on a canvas's size is not met. Safari's
  window was open and visible and did not have the keyboard, and the Mac
  was on mains power.

- Why Safari gave 30, measured the same day (one run): the 30 is
  Safari's, not the page's. Through the same kind of scratch server,
  Safari gave a blank page with nothing on it 30 frames a second too (601
  frames in 20 s, the median 33.3 ms), with the page's cross-origin
  headers and without them, before the game page and after it. On the
  game page at 8x, with every animation frame's callbacks timed, the
  page's own work took 4.7 ms a frame at the median and 8.7 ms at the
  longest, against 33.3 ms between frames: it does not fill the frame.
  In both Safari runs the Mac's display was off and its screen locked
  (`pmset -g log`: the display turned off at 14:11, and the runs were at
  14:46 and 15:10), and the page never had the keyboard. Chrome 159 in a
  window under the same conditions gave the blank page 60 frames a second
  (1200 in 20 s), and the earlier 8x run in a Chrome window above was
  also made with the display off. Low Power Mode is off (`pmset`
  powermode 2). So Safari slows its animation frames to 30 a second in
  that state and Chrome does not; which of the two (the display off, or
  the window not in front) makes it do so needs the owner at the Mac.

- All 14 rooms at 8x, on 2026-12-08, in headless Chrome 159 with a
  profile of its own, from gp serve's page in control mode
  (`index.html?control&files=here&theme=last-call&art-scale=8`), two runs
  (the figures below are the second; the first was within 8 ms of them).
  The rooms were reached as the screen page reaches a clip: power-on
  played for 40 s with no button held (the title card, the how-to-play
  screen, the attract demo in the saloon), then for each other room the
  original's state at a frame of a corpus clip, translated by
  `POST api/rebuild/start` and sent with `{gp: "load-state"}`, played on
  for 12 s with no button held (it was loaded twice, the second time with
  the room kept). Each frame the page was stepped to the game frame the
  time said, 30 a second. The clips: tapper.l1.001, tapper.bonus.002 at
  its first frame, tapper.bonus.001, tapper.l3.001, tapper.l6.002,
  tapper.l7.001 and tapper.l10.001 to tapper.l15.001, each at its middle.
  Every room was painted and drawn, and pictures of the canvas taken
  during the visit showed each one. A room is the `#+ room` screen it
  paints.

  | Room | Pieces read | Fetch and decode (ms) | Paint (ms) | When painted |
  |---|---|---|---|---|
  | title card (screen_attract_logo) | 1 | 6 | 1 | at power-on |
  | how-to-play (screen_attract_demo) | 30 | 78 | 1 | ahead, as the title showed |
  | between-rounds counter (screen_bonus) | 28 | 72 | 1 | ahead, as how-to-play showed |
  | frontier tavern (screen_saloon) | 32 | 94 | 1 | as the attract demo came to it |
  | frontier tavern, third look (screen_a5a1) | 32 | 88 | 1 | ahead, as the saloon showed |
  | GET READY card (screen_bonus_card) | 2 | 14 | 1 | at its state |
  | open-air stadium (screen_69a1) | 12 | 115 | 13 | as the second bonus round's state came to it |
  | loud club (screen_7121) | 20 | 76 | 12 | ahead, as the stadium showed |
  | loud club, second look (screen_78a1) | 20 | 65 | 14 | ahead |
  | orbital lounge, second look (screen_87a1) | 6 | 47 | 2 | ahead |
  | orbital lounge (screen_8021) | 6 | 44 | 2 | at its state |
  | orbital lounge, third look (screen_8f21) | 6 | 49 | 2 | ahead |
  | orbital lounge, fourth look (screen_96a1) | 2 | 25 | 1 | ahead |
  | frontier tavern, second look (screen_9e21) | 32 | 80 | 1 | at its state |

  "Pieces read" are the room's pieces not already held for other
  pictures (the orbital lounge's share most of theirs). In the frames
  from a second before each paint to a second after, none was longer
  than 16.7 ms. Across the whole visit, 251 s: 14685 frames, 58.5 a
  second, the median and the 99th in a hundred 16.7 ms. The 25 frames
  over 34 ms (250 to 283 ms each) were each the one right after a state
  was loaded or power-on started, and were the same length when the
  room was already painted: that is control mode starting both of its
  models again, which play never does. Apart from them the longest frame
  was 16.7 ms.

  Memory after all 14: the page's own figure
  (`performance.measureUserAgentSpecificMemory()`) was 458 MB, of which
  316 MB canvases (the game's and the 4 rooms kept, 63 MB each) and 141
  MB script. The browser's 7 processes together (`ps`, resident, which
  counts memory they share more than once) held 2.29 GB with the theme
  loaded and no room painted, 2.69 GB after the first room, and 3.36 to
  3.37 GB from the eighth room on, so letting rooms go holds it there.
  At the end 4 rooms were kept, as the 64 million pixel limit allows.

Not measured: Firefox (not installed), a phone, Safari with the display
on and its window in front, Safari's memory, 14 rooms in Safari, and the
14 rooms reached by playing (the game's own loop) where control mode
reached them here.

For a check, the model's page says what it holds: `__gp.rooms()` (the
rooms kept, those being painted, and each painting's times), `__gp.artScale`
and `__gp.shrinks`.

When a model gate card lands a change to `GAME/themes/ID/theme/` and the
picker shows ID from a copy of the game's, gp serve's runner stages the
games checkout's theme there again, as `--as-shipped` does
(crates/gp-theme-cli/src/theme_look/restage.rs), within half an hour of the
landing and once a card, while the games checkout is at main's tip. What
an approval card still waiting brings (its patch under
`$GP_HOME/work/theme-approvals/`) is carried over from the copy as it was:
its pictures whole, and the copy's `pic` lines in `art.txt` and
`made-from.txt` for each picture it changed. The copy as it was is kept in
`$GP_HOME/work/themes/.restaged/ID/`, and the card records what was done
as `copy_restaged`. The new copy, with what is carried, is made beside the
page's folders and then put in the place of the old one file by file: each
file whose bytes changed is renamed over its place, `art.txt` and
`look.txt` last, and then the files the new copy hasn't are removed, so a
tab reading the copy never finds a file missing or half written (GitHub
issue 232; `theme_look::stage::put_in_place`).

Live, the person plays the original with the keyboard or a gamepad and the
model follows on the frames the original read the pad on. RECORD (or R)
starts a recording; pressing it again sends the clip to the mechanic open
in the session and says so to the agent, as CLIPS's hand-off does (`POST
api/paths`, `api/clips`, `api/talk`). While recording, STOP AND SEAL
beside it keeps the recording as a held-out run instead: the page asks
which part it plays (level 1, say), sends only the play up to its start
to the shared paths and the run itself to `api/clips` with `sealed`, so
it is kept under `$GP_HOME/sealed/GAME/sealed-run/clips/` with that name
as its note, and no row and no agent hears of it (docs/sealed.md). The
scoreboard then scores it. A clip shows both games at a frame:
the original replayed in the player's second console to the clip's start
and stepped from there, the model started at the clip's start from the
original's state (`api/rebuild/start`) with the clip's presses, seeked to
the steps it had taken by the frame. A game whose own code keeps a block
of state (docs/modules.md) has a line under the clip's bar with the
block's size and hash on the model at that frame, since gp can't read it.
Left and right step, Space plays,
Esc goes back to live play. Either way the model starts at the frame a
lockstep from power-on would have it at, one step for each frame the
original read the pad, kept in the start cache beside the original's
snapshot: a model that counts its own frames, such as a boot that waits
so many of them, goes on with the original wherever it joins. A clip
that starts at frame 0 (a whole power-on) starts the model as it opens,
with no frame of the original before it. A clip that starts before the
game is in play (the boot, a title screen) has the model join at the
first frame after its start that the model stands for (`later`, as gp
clip score takes a clip's start), standing there till the clip reaches
it; one that never reaches play says THE GAME ISN'T IN PLAY IN THIS
CLIP, with no error. The server moves itself onto
a new build in place, and a request sent in that moment can't reach it:
while the model builds and starts, the screen page sends such a request
again every second for up to a minute, saying it waits for the server,
and asks for the build again if the server came back having lost it
(neither built nor building); it says the model couldn't start only
when the server stays away or answers with an error. The model's own
frame is loaded again too, every 2 s for up to a minute
(mechanic/model-load.js), when it loads with no preview running in it
or sends nothing for 30 s: the preview says its first word only once
every file it imports has come. While it moves, gp
serve refuses what comes in with 503, unread: a page's call gets
`{"error": "gp serve is moving onto a newly published gp; ..."}`, which
the screen page waits through as above, and the first screen's calls
(mechanic/journeys/reach.js: a copy's steps, its PLAY and its buttons)
the same way, with a line under the tabs saying it waits; a page the
browser opens (a tab, or the game in a copy's PLAY frame) gets a line in
words that opens it again by itself a second later.

On the loop's page, the quest log is grouped by state, each group a heading
in words with its count: NEEDS YOU (triage asks the person, or the row is
asking them), AGENT WORKING (marked agent working, or a live worker of the
runner's is on the row, whose status stays next while it works), UP NEXT,
IN LINE and DONE; IN LINE and DONE stay folded until their heading is
clicked. Each row is a small card: its badge, a short title (its name in
words, a trailing hash left off), the worker on it, and one line of what
for a person: the row's `plain` sentence (`gp mechanic queue --plain`,
`gp mechanic propose --plain`, kept until another `--plain`; an empty one
takes it off), else the first sentence of what the person asked or its
note with "Proposed by the loop:", "(from ...)" and the sentences for the
tools left off. LOOK AT IT and CONFIRM are on the card when it has them. A
click on the card shows the rest: its full name, scores, target, notes,
talk, RECORD INTO THIS ROW, and a box for the person's words, open, whose
SEND puts them in the row's talk as the person's turn (what is typed is
kept through the list's redraws). Each note says who wrote it:
YOU WROTE for a row the person made on the page, AGENT WROTE for the
agent's; once the agent's note replaces the person's, their words stay as
YOU ASKED (`asked` in `queue.json`, kept by `gp mechanic queue`). The
sentences of a note holding RAM tests, addresses or hashes are folded under
DETAILS, which a click on the row opens. A click on a row never moves where
the next recording goes: its RECORD INTO THIS ROW does, and the line says so.

When the game's mapping scores with the original's random draws
(`score_draws` and its `[[draws]]` sites, [draws](formats/draws.md)), the
model takes them live too, so a random draw never parts the two games.
`api/rebuild/start` gives the sites (`draw_sites`, a site a line), the
player records the draws at them as the original makes each frame
(gp-arcade's draws recorder, the one `gp clip score` records through), and
the page hands each frame's draws to the model with that frame's presses.
A recording keeps the draws it saw beside the clip (`clips/NNN.draws`,
sent with `POST api/clips`), and a clip shown gives the model its draws:
the kept ones, or recorded again from the clip's replay. The page's report
says how the model took them (`draws`: taken, of, and the first desync).
Only an arcade board's player records draws so far; on the NES the model
rolls its own.

A clip handed off to a row (`POST api/clips`) whose row has a goal in the
triage plan (`triage.toml`'s `goal`, the game's or the home's) is played
on the server once it is saved, from power-on on the set it was recorded
on, and the goal is looked for in the clip's own frames as the triage
looks for it (false at the clip's start, then true `hold` frames). The
clip keeps the outcome (`goal` `met` or `missed`, with `goal_test`); one
that misses it shows MISSED ITS GOAL on CLIPS and is filed as trouble
(crate::trouble, GitHub issue 155). A row with no goal is not checked.

The agent drives it with the MCP tool `screen_show` (`gp mechanic screen
GAME` from the command line): `clip` and `frame`, or `live`; `pictures`;
`view`; `opacity`. Each part it leaves out stays as the page has it. The
ask goes to `$GP_HOME/work/serve/GAME/screen-ask.json` with a number that
goes up; the page reads `api/screen` every second, applies a new ask, and
reports what it shows (`POST api/screen`, kept in `screen-shown.json`):
the clip and frame, the pictures, the view, the ask it applied, any reason
it couldn't, and `by: person` once the person picked something
themselves. It reports the model's own word too: the step it last said it
stands at (`model_step`), of how many it was given (`model_steps`), the
step the page asked for on a clip (`model_asked`) and what it last threw
(`model_error`); the sentence says when the model isn't following the clip
(more than 4 steps behind, or no answer) or threw. And the sound as that
browser has it (`sound`, GitHub issue 485): the sound context's state
(`context`, `none` before the first key or click), the loudest sample that
went to the speakers since the last report (`peak`, 0 to 1), whether the
settings screen's Sound line is on (`on`), the controllers connected
(`pads`) and the browser. A context that runs with a peak over 0 is
playing sound: silence then is the browser's, the tab's or the machine's. The tool waits up to 4 s
for an open page to show the ask and returns the report with a sentence. A page opened after an ask no page
showed yet, within 10 minutes, shows it.

The screen follows the agent's work. While `gp model refine --lockstep`
runs on the game, it writes what it works on to
`$GP_HOME/work/serve/GAME/screen-work.json` (`gp_mcp::screen::work`): the
corpus clip, its start and length, the original's frames of the window it
fits and its last line in words. `api/screen` gives it as `work`, live for
two minutes after the last write and not once the refine ended, and
`api/screen/work-clip?id=ID` gives the clip's play from power-on. The page
then shows that clip on both screens, the original beside the model,
looping the window's frames and moving with each new window; the status line
under YOUR TURN reads REFINING with the clip and frames. The person
comes first: a recording is never cut off; a game button (R records at
once) goes back to playing; it follows again only after 20 s with no
press; a clip the person opened stays until they go back to playing, one
stepped while following is held, and one the agent asked for with
`screen_show` holds a minute. A line over the screens says which it is
doing (FOLLOWING YOUR AGENT, YOU ARE PLAYING with the seconds left,
RECORDING, SHOWING YOUR CHOICE, FOLLOW IS OFF), and FOLLOW THE WORK in the
header turns it off and on (kept in the browser). The report says
`work_clip` and `follow`.

One level's clips side by side (GitHub issue 199): `?review=LEVEL` on the
screen page lists the scoreboard's clips of that level (each line's `clip`
and `level`), opens the first beside the model standing at its first frame,
and opens any other with a click. REVIEW LEVEL N under the scoreboard opens
each level's page (mechanic/clip-review.js).

A corpus clip on the screens (a followed refine's, a row's LOOK AT IT on a
corpus clip, or a level's review) scans its sprite runs as it opens, and a
strip under its bar is green where the original and the model agree on
sprites and red on the runs, with a mark where the clip stands. A click on
the strip stands the clip at that frame, and PREVIOUS DIFF and NEXT DIFF
jump to the run before or after. It also has SPRITE RUNS on its bar. It lists, beside the clip,
the runs of frames where the original shows a sprite the model doesn't
draw (missing) or the model draws one the original doesn't (extra), with
their frames and the codes or kinds, from the scan `gp picture --sprites`
makes. A run clicked stands both games at its first frame, and while the
clip stands in a run the missing sprites are boxed on the original's side.
It stays there until BACK TO PLAYING, a game button or another clip: the
followed refine's loop doesn't take it back, nor does the model's load
ending when the click came while the model was still loading (the clip
shows before its model is up). Stepping the clip with the arrow keys or the
scrub bar holds it the same way.
A clip with no runs says so.

A clip of the session on the screens (one clicked under CLIPS) has the same
strip by game state (GitHub issue 396): green where the mapped state of the
original and the model agree, red where it differs, with the click and
PREVIOUS DIFF and NEXT DIFF as above. The line under it says how many
frames differ and the first that does, and at the frame shown names the
measures that differ with both values (`player.x is 120 on the original
and 118 on the model`). It comes from the clip's review
(`api/clips/N.rebuild.json`): the clip played on the model straight
through as `gp clip score` plays it, kept beside the clip
(`clips/NNN.review/meta.json`) until the model, the mapping or the module
changes, and asked again each time the model loads. A gate card's change
has no strip: the review is of main's model.

`api/screen/sprite-runs?id=ID` runs the scan
off the page's thread (it plays the clip on the package's scored set and
the model as it is): it answers `scanning` until the scan ends, then the
runs. The scan's lines are kept in
`$GP_HOME/work/screen-sprites/GAME/MODEL/ID.jsonl`, by the clip and the
model's version, so opening the list twice scans once and a changed model
scans again.

The screen is the developer's loop, the working copy as it is: what the
screen draws of the theme shown changes (`api/screen` gives each theme a
stamp of its content: the names and bytes of its files, left out the ones
no screen draws, such as a run's ledger, a pose's record, a making marker,
a lock and the made-from record), and once the stamp has stayed the same
for four seconds the model's page is loaded again in it, a clip at the
frame it was on (`mechanic/theme-change.js`). It was each theme's newest
file time with a two second floor, so a theme being made, which writes
many files a minute, started the model again every few seconds for as
long as a run went on (GitHub issue 90). The model's files change (`api/rebuild/status` is stale),
and the page asks for a build by itself, keeps the old build playing with
one line saying the new one builds, and swaps the new one in at the same
place when `status.build` changes, saying so.

The screen page shows three things: the screens, YOUR TURN and one status
line, which ends with THE LOOP'S PAGE. Everything else is on the loop's
page, the same file at `screen.html?page=loop` (`&row=ROW` opens a row
there, as a click on a row's name in the status line or a card's row link
does). It leads with progress (owner, loop-page-progress-first):

- PROGRESS, a line for each line of the game's scoreboard, in its order:
  its name; its state, LOCKED with the day (an approved look over all the
  line's clip, `locked` on `GET /api/scoreboard/GAME`), READY FOR YOU
  while its confirm row (`confirm_row`) is asking the person (a click
  outlines it in YOUR TURN), else the background and the sprites as two
  bars with the frames matched of the clip's; and one sentence of what is
  being done for it now, counted from the open rows whose target names the
  line (`target_line` on a row of the quest log): fixes being worked on,
  waiting for the person's YES, landing, landed and being measured,
  waiting for an agent (a row up next), asking the person to look, or
  parked (a row in line, which counts as worked only when marked agent
  working). A bar that moved since the page was opened says by how much.
  The page asks for the scoreboard first, with the game from its address,
  before the player, the ROM and the session load; until the first answer
  PROGRESS says "Reading the game's progress." (and a part's sentence
  "Reading what is being done for it." until the quest log comes), and a
  game with no scoreboard says so in one line only once an answer came
  with no lines.
- YOUR TURN, the screen page's, under it: each card still asking, with its
  clip and its answers (The card, below), and each row's question with its clip and its
  box for words with SEND; NOTHING NEEDS YOU when there is none.
- WHAT THE AGENTS ARE DOING, one heading, folded until clicked (kept in the
  browser), with the counts on it: rows in work, rows waiting, rows done
  today (`done_ms` on the scoreboard's endpoint). Open, it holds CARDS YOU
  ANSWERED first (a yes waiting its turn, the one running, and one that
  landed, passed or failed in the last minute, each saying what it is, not
  asking), then the quest
  log with the NEW ITEM box at its top (Enter makes a new item, SEND
  comments on the open row), the steps, the workers and the runner's
  switches, and the clips, drawn as before; while the pointer is on it or
  a box in it is being typed in, it isn't drawn again or reordered, and it
  catches up once the person moves away.

The loop's page shows the screens only while a clip is open on them. Finished rows are folded under DONE with
their count. A long sentence in YOUR TURN or the status line is cut to one
plain sentence (the question it asks, else its first), with MORE for the
rest. A row's badge comes from its status: the triage's mark (NEEDS YOU,
THE TOOLS TRY) shows only on a row that isn't done or worked on.

The status line says what is being worked on (each row marked agent
working, by which worker, when it last acted and its status line, or
MARKED WORKING, NO AGENT), then the loop: THE LOOP RUNS, THE LOOP WAITS ON
YOU (with how many things are in YOUR TURN; a click goes there), THE LOOP
IS STOPPED: THE RUNNER IS OFF, THE LOOP IS HALTED, or THE LOOP HAS NOTHING
TO DO.

YOUR TURN lists only what the person can do now,
each with the button that does it: the agent's yes cards still asking (YES
and NO, with KEEP IT AND FIX THIS and NOT NEEDED ANY MORE under them; once
answered a card is under WHAT THE AGENTS ARE DOING), the
loop's steps for this game that are the person's and have a button (PLAY
FROM HERE: the row opens, its request's path plays to its frame, the model
starts there and RECORD records into the row, so the clip goes to the step's
row), and the rows' questions, each with a box for words and SEND open beside it,
the clip it is about (LOOK AT IT) and LATER. A row's question is one
record, an ask beside the yes cards (`$GP_HOME/work/asks/ID.json`, `of`
`question`: gp_mcp::asks::question; GitHub issue 210), and YOUR TURN
lists those asks (`api/asks` gives them after the cards, `kind`
`QUESTION`), not the rows' talk, status lines or notes. What sets a row
asking the person with a clip raises it: `gp mechanic queue` with the
status (its `--plain`, else its note), the agent's turn in the row's talk
(`gp mechanic say`), and, for the rows nothing else reaches (the
scoreboard's confirm rows), `api/asks` itself, which brings every game's
quest log in step before it lists them (crate::mechanic::row_asks). The
person's turn in the row's talk answers it; a row that moves on closes
it. A question asks only what the person can see (GitHub issue 199): it
names the clip (and its frames) or the picture that shows it, and one
about the work (a gate, a lock, a worktree, a patch, how a clip starts,
RAM) is refused, so it stays the agent's or a check's to decide; such a
turn in the talk doesn't set the row asking. One of these raised before
the check, and one whose row lost its clip, is closed when `api/asks`
brings the quest logs in step. LATER puts a question off: it
leaves the list for the folded LATER (N) at its foot, with ASK ME NOW to
bring it back, and stays its row's until the row moves on (`POST
api/asks/ID` with `later` or `now`; `gp mechanic queue GAME ROW --later`
or `--ask-now`). The answer goes into the row's talk, which the waiting
worker hears. With none of these it says NOTHING NEEDS YOU.

A row that says to press YES shows only beside its card: `api/asks` gives
each card its row (`row`, GAME/ROW, from its step's worker record). Once
the card is gone the row follows it (the runner's `settle_card_rows`, for
cards that ended in the last day): landed, the row is done (Landed on your
YES: what); failed, it is next with why, so the loop takes it up again;
the person's NO, or a card that ran out unanswered, sends it to next too,
with their words. KEEP IT AND FIX THIS and NOT NEEDED ANY MORE move the row
as the answer is taken, without waiting for the runner (`settle_card_now`):
the first to next with the words and `kept` naming the card, the second to
done. A card that ran on the YES without landing anything (a
paid picture, a download) was one step of the row's work: the row goes
back to next with what the run said, for its worker to go on. Only a
landing (or the row's target being met) closes a row, and a row whose
`measure_needed` is the owner's yes on a clip closes only on a card that
showed them a clip. A row an agent works on waits; a done row moves only
when its note still talks of the card; only a row's newest card moves it,
once (`row_settled` on the card).

A gate card whose change is on main already (its gate command was run by
hand, say) has nothing to land. Once a minute the runner's
`settle_cards_on_main` checks each open model gate card (and an older
tool gate card): its
patch is on main when it comes off main's tree (`git apply --reverse
--check` in an index of its own) and doesn't go on again, or, with its
patch gone, when a commit on main has its message's first line. Such a
card closes as landed (`ran.by` is `main`, `landed` the commit), leaves
the page, and its row follows it ("Its card closed with nothing to land:
its change is on main already, as COMMIT"). An answer to such a card does
the same at once, whatever the answer, and the reply's `on_main` says why;
the page says "Nothing to land". So does a card whose yes the runner ran
when the gate fails only because the patch changes nothing on the tip (its
change came onto main while the card waited, committed by hand, say): the
card closes as landed by main, not failed, and its row follows it as done
(`gp_mcp::asks::end_run`), so gp loop health names no failed card for it.

An answer the server doesn't take (it refused it, or didn't answer while
it restarted) stays written on the card in red, "Your answer didn't save:
WHY. The card is as it was.", until an answer to it saves. Before, the
words went into the card and the redraw right after wiped them.

A row asking the person about a card, with no clip, asks nothing of its
own: YOUR TURN shows its card while the card is there and never an open
question once it is gone. `gp mechanic queue` refuses such an ask unless
the row's newest card is still in play (open, holding the person's yes,
or running on it): with no card it says to raise the
card first, with a card that already landed to set the row done. Once a
minute the runner's `settle_card_asks` moves each row still asking about a
card that is gone as `settle_card_rows` would, even when the row was set
after the card ended (a card that landed while its worker still ran);
one with no card on file for ten minutes goes to next. On 2026-11-23 a
trouble row whose fix had landed asked the owner "What should happen with
it?".

A row that asks the person to judge something they can see carries the
clip that shows it: `gp mechanic queue GAME ROW --status "asking you"
--note QUESTION --clip N --frames A-B --look THEME` writes `clip` on the
row in `queue.json` (`{"n": N}`, `{"mechanic": ROW, "n": N}` for another
row's clip, or `{"id": ID}` for a corpus clip, with `from`, `to` and
`look`; `--no-clip` takes it off). A row set asking with no clip is
refused unless its newest card is in play, from a loop step or not (the
session is an agent too: worker-ask-needs-a-clip-everywhere), and one
with a card in play gets a hint to give it the clip. A row set asking with a clip and no turn in its talk gets one from the same call: its session is made from the row when it has none, and its plain sentence (`--plain`) is the question, as `gp mechanic say GAME ROW SENTENCE` writes it (the reply says `asked:` and the turn), and the row's question ask is raised (the reply's `ask` line, with its short id). A row set asking with a clip and no words for a question (no `--plain` and no note) is refused and nothing is written, so YOUR TURN always has the question to list (GitHub issue 125). The reply also says, when no worker is named on the row and the loop's runner is on, that the person's answer sets the row next and the runner starts a worker on it: a session handling the row itself gives `--worker NAME` with the status (a loop worker's own name isn't kept), and the answer then sets the row agent working for it. The row in the quest log, its item in YOUR TURN, its card and its
button in NOW then have LOOK AT IT with the clip in words, and a click on
any of them (or on the row itself) sets it up on the screens: the original
beside the model, in that theme (game for the game's own pictures), at
those frames, played in a loop (one frame: stood still there). The person
judges and answers in the same item.

`--look` also takes a theme's folder (its package folder holding
`theme/look.txt`, or the folder holding `look.txt`, such as
`tapper/themes/last-call` or `~/my-theme`): the row's clip keeps the id
the screen offers it by (the folder's name, the package folder's for a
`theme/` folder) as `look` and the folder as `look_dir`, and gp serve
offers that folder under that id for as long as the row names it, ahead of
a copy or a game's theme of the same id. A theme row then has LOOK AT IT
like a model row, with no server of its own: on 2026-11-23 a tapper theme
was shown to the owner through `gp theme look play --background` on a port
of its own ("you shouldn't need to be giving me a separate preview server
like that, the web page should handle this"). The server finds every theme
folder again on each request (`rebuild/themes/index.json` and its files,
`api/screen`'s file times), so an edit shows on the next load. Each theme
in `rebuild/themes/index.json` carries its `stamp`, a hash of what the screen draws of it,
and the page asks for the theme's files with `?v=STAMP` and the build's with
`cache: "no-store"`: a picture written again under the same name (a refit)
is a new address, never a copy the browser kept (2026-11-29: the owner's
browser kept drawing a refit's old picture while a fresh one drew the new).
The screen adds a theme the server offers since it opened to PICTURES, opening
the model's page again when one is picked that it didn't list.
A gate card's look (`rebuild-ask/ID/themes/...`) offers the same themes,
but a theme the card's patch changes comes from the card's own tree, the
game's folder with the patch applied: on 2026-12-01 the owner watched a card
that added a theme's pictures after the page's copy had been staged again
from main, and saw main's sprite in place of the card's. A card that stands
on others (`--after`) draws from its tree the themes their patches change
too, since its tree has them applied.

A model gate's card plays its own change. Its LOOK AT IT, and the LOOK AT
IT of a row that borrows the card's clip, set the clip up beside the model
as the card's patch would leave it, not main's model, so the YES or NO is
on what the yes would land. The server builds that model from the ask
(`$GP_HOME/work/asks/ID.json`, its `--patch`): it copies the game's folder,
applies the patch to the copy, builds the copy's module and lifts its
pictures, and builds the preview into
`$GP_HOME/work/mechanic-preview/GAME/asks/ID/` (crate::mechanic::ask_look).
The page loads it from `rebuild-ask/ID/` and starts it with `ask` on
`POST /api/rebuild/start`. The model's screen then says AFTER THIS CHANGE,
and the clip bar's BEFORE switches to main's model at the same clip (BEFORE
THIS CHANGE), then AFTER switches back. gp serve builds the looks of the
game's open gate cards that have a clip in the background, one at a time,
every half minute once main's preview is built, so LOOK AT IT seldom waits
for a build. A look is built once, from the patch applied to main as it was
then, and is removed when its card is no longer open. A patch that no
longer applies, or that changes files outside the game's folder, gets no
look: the model's screen says why and BEFORE still shows main's. A row's
own clip, live play, a clip the agent shows and the work followed all play
on main's model.

Every game's open cards are on each game's page (`api/asks` lists the
home's), but a card's clip is in its own game's corpus and its change
builds on its own game's model. A card for another game than the page's
says FOR GAME on its first line and has no LOOK AT IT there: in its place a
link, LOOK AT IT ON GAME'S PAGE (OPEN IT ON GAME'S PAGE for a card with no
clip), opens that game's page under gp serve, whose card sets the clip up,
and a quest-log row of the page never borrows its clip
(mechanic/card-game.js). On 2026-11-30 a model gate card for one game, on
another game's page, looked its clip up in the page's game's corpus ("no
such corpus clip"), then failed to start the card's model, and both were
shown to the owner as errors.

### The card

A card is built to the mock the owner approved on 2026-12-01 (GitHub issue
85: "it does not look intentional its like every button got bolted on").
From the top (mechanic/screen.js `drawCard`; what each control is, when a
card offers it and what it posts is mechanic/card-answer.js, tested with
node; mechanic/card-draw.test.mjs runs the drawing itself over a stand-in
for the page):

- A top line: the card's short id as a chip (K7Q2: four letters and
  digits made from the ask's id, none that reads as another, longer only
  when another card in play has the same; a click copies it), its kind
  (POSE, GAME CHANGE, TOOLS CHANGE, TRAIN, PAID PICTURES, else its command),
  a link to its row, and its age. The short id names the card everywhere a
  card's id is taken (`POST /api/asks/ID`, gp_run's `ask_id`, a gate's
  `--after`, DUPLICATE OF), in capitals or not, and is in the notes the
  runner writes on the row.
- One question in large type: a gate's "Land in GAME: what you will see?"
  from its `--see` sentence, a paid generate's first line.
- One short paragraph: what yes does, and "Nothing is paid for by
  answering." or what yes pays.
- What there is to look at: LOOK AT IT, as before.
- The two primary answers, YES worded for the kind (YES, LAND IT on a
  gate's card; YES, USE IT on a pose's) and NO.
- A quieter line: KEEP IT AND FIX THIS..., NOT NEEDED ANY MORE and MORE.

| Answer | What it sends | The card | Its row |
|---|---|---|---|
| YES | `{answer: "yes", words?}` | holds the yes, then runs (CARDS YOU ANSWERED) | follows the run: landed, done; failed, next with why |
| NO | `{answer: "no", words?}` | closed; nothing is done and the change is dropped | next, with the words for its worker to do it again |
| KEEP IT AND FIX THIS | `{answer: "fix", words}` | closed; nothing lands and the change is kept | next at once, with the words and the kept change for its next worker to start from |
| NOT NEEDED ANY MORE | `{answer: "not_needed", words?}` | closed | done at once, its note "closed from its card: not needed any more" with the words; no worker starts |
| A DUPLICATE OF... then ANSWER: NO, A DUPLICATE (under MORE) | `{answer: "no", duplicate_of: ID}` | closed | in line, waiting on the other card's row |

KEEP IT AND FIX THIS... opens a box for words under the answers. Its own
button, ANSWER: KEEP IT AND FIX THIS, stays off until something is written,
and the server refuses a `fix` with no words or for a card with no row, so
the button is on a row's cards only: "fix this" needs a this, and a worker
to take it up. YES, NO and NOT NEEDED ANY MORE take the box's words with
them too, and the line under the box says so. Enter in the box sends
nothing. NOT NEEDED ANY MORE is on every card still asking, so no card is
one the person can't close; a card with no row (one raised outside the
loop) just closes. MORE opens the detail that crowded the
card: what changes, what to expect, the checks and what was not checked
(the parts of a gate's message), another card on the same lines, the
command in full, the card's whole id and A DUPLICATE OF...; LESS closes it.
Choosing a card in that list sends nothing: ANSWER: NO, A DUPLICATE beside
it sends the NO, and is off until a card is chosen. The yes of a card that
pays for pictures is of the paid kind and says what it pays, from the
card's cost: YES, PAY ABOUT $1.20 FOR 6 PICTURES · PAID (`card-answer.js`,
`paidYes`).

What the person has open and typed on a card is kept apart from the page's
elements (which box is open, its text, which MORE is open, which answer is
on its way), and the cards are drawn again from it: a poll's redraw keeps
an open box, its words, the cursor's place and an open MORE. While an
answer is on its way every control of its card is off, through a redraw
too, and the server takes one answer a card (a second gets 409). When
`/api/asks` can't be read (gp serve moving onto a new build) the cards
last read stay up. A refused answer leaves the card, its box and its words
as they were, with why in red on the card. After an answer the page says
in a line what was done, in the answer's own words. A press with the mouse
leaves no cursor on a button, so the game's keys don't press it again;
one from the keyboard keeps it.

A card's words go only with a button, in the one request that answers the
card. To say something without answering, the person writes on the card's
row: the row's link on the card opens it in the quest log, where its
comment box is. Words on a row whose card is still in play are kept in the
row's talk and start no worker (docs/loop.md, "The runner runs a yes"). On
2026-12-01 the owner sent words from five cards' boxes with no button
pressed, "YES" and "acceptable" among them: each went to its row's talk,
the row went back to a worker, and the card stayed up with its buttons
(GitHub issue 85). A card whose yes nothing ran in the 30 minutes a yes
holds is back in YOUR TURN, headed YOUR YES WAS NOT RUN: ANSWER AGAIN, with
why under it (`came_back` on the ask), and every answer on it again.

A row asking about a look in the game's own pictures (`look` game) also
has CONFIRM: IT LOOKS RIGHT in the quest log and in YOUR TURN. Such a row
never had a card, so YOUR TURN asks in its own words: its `plain`, else
"Watch PART beside the original. If it looks right, press CONFIRM; if not,
say what is wrong.", PART the scoreboard line it came from, with LOOK AT
IT, CONFIRM and its answer box (a confirm row the scoreboard adds has that
sentence as its `plain`). CONFIRM
(`POST /api/confirm` with the row), or a plain yes typed as the answer
("yes", "looks right", "lock it"), is the owner's yes: the row goes in line
with `confirmed`, and gp serve's runner locks it with no worker, running
`gp mechanic approve` on a worktree of the games tip and landing its
approved.toml with a commit. The row is then done with the frames
it locked (`locked`). A clip not in the corpus yet waits for the clip
keeping and is tried again every two minutes; any other failure sends the
row to next with why.

However a row's look gets into approved.toml (the runner's lock, a worker's
model gate card, any landing), the runner closes the row within seconds:
an open row, not one a worker is at, whose clip and frames a look saved on
its own name holds goes done with a note `Saved as right: CLIP frames A-B
(N frames, saved DAY)` and `locked`, its clip and `confirmed` gone, so the
page offers no CONFIRM on it again (a row with a target waits in line for
its measure, as a lock's does). A yes on a look already saved locks nothing:
the row goes done saying `Already saved as right, so your yes changes
nothing`. The scoreboard asks for no new `confirm-LINE` row on a line whose
clip has a look saved over all its frames, so a confirmed row that left for
the archive doesn't come back asking, and none on a test line
(`confirm = false` in scoreboard.toml: a clip the loop made, docs/loop.md).

A card answered is smaller, under CARDS YOU ANSWERED, with its short id, kind and MORE. The yeses the runner lands in turn say which
runs now and which wait (RUNNING NOW, 1 OF 3; WAITS, 2 OF 3), and one it
finished says LANDED, DONE or FAILED with its last line, then leaves a
minute later.

### The pose workspace

The pose editor is a window of its own (GitHub issue 115, landing 3; the
owner's yes of 2026-12-02): the mechanic page at a query that names the
look and the pose.

| Address | What it shows |
|---|---|
| `?page=poses&look=THEME` | The theme's poses, by sprite, and no pose open |
| `?page=poses&look=THEME&pose=CELL` | That pose open |
| `?page=poses&look=THEME&prompts=1` | The theme's PROMPTS list |
| `?page=poses&look=THEME&actor=ACTOR` | The actor's poses unfolded on the rail (with `pose=CELL`, that pose open too) |

`pose-refs.js` writes and reads it (`poseAddress`, `poseRoute`), and
`pose-editor.js` shows what it says (`route`). A press that opens a pose
or the PROMPTS list writes the address as a new entry of the browser's
history (`visit`), so back and forward go between the poses opened and a
reload stays on the pose. An address for a pose the theme has not shows
the list and says so.

On the screen page POSES (`#poses-open`) and PROMPTS (`#prompts-open`)
are links to it, for the theme that page shows, and the editor is no
longer inside that page. In the workspace the header holds SEE IN GAME
(`#pose-see`, back to the screen page with the theme's pictures), POSES
and PROMPTS, which go between the poses and the PROMPTS list. `screen.js`
names the game there and starts nothing else, and the keys are the
page's own.

The page is exactly one window tall and never scrolls
(`body.pose-page`); three panels each scroll on their own:

- The rail (`#pose-rail`, 184px): SHOW, a filter (`#pose-filter`: ALL
  POSES, HAS A RECORD, OPEN, APPROVED, OLDER WORDS, MAKING) that changes
  only the list; one line with the counts (`#pose-says`); and the list
  (`#pose-list`), each sprite's head (`li[data-group]`) with its poses
  under it (`li[data-cell]`), each pose a small picture, its cell and a
  status tag (`pose-refs.js`, `poseStatus`). The poses with a record in
  the run (`record` on a pose's line of `GET api/poses`) come first, a
  group for each character; every other sprite stands behind one shut
  head, OTHER SPRITES · N (`#pose-other`), which a press opens and
  another shuts (`railParts`). The count line says the two apart: "26
  poses with a record, of 2 characters; 4 other poses of 1 sprite"
  (`railWords`). A pose with no record that is opened by its address
  opens that head. A pose is MAKING while this server
  makes it (`making` on its line of `GET api/poses`), OLDER WORDS when
  it is approved and a layer it uses has changed since (the PROMPTS
  list's `older`), else APPROVED or OPEN. An approved pose kept as
  approved by decision (`kept` on its line of `GET api/poses`) says KEPT
  in place of APPROVED while the decision stands, and KEEP ENDED once it
  no longer counts; the APPROVED filter shows both ([a kept pose and
  what is built from it](#a-kept-pose-and-what-is-built-from-it)). With
  a pose open the rail
  shows its sprite's poses and the other sprites' heads, and a head
  unfolds its sprite; with a filter set, or no pose open, every sprite's
  poses show. ALL SPRITES goes to the address with no pose.

  A theme with actors (GitHub issue 169, [actor records](formats/actor.md))
  has a head for each actor in place of its sprite or character: `GET
  api/poses` names each pose's `actor` (the actor whose `pictures` hold
  its cell) and lists `actors`, each with its poses and its `state` from
  the theme's ladder (`theme_ladder::actor_state`: `done`, every pose
  approved; `waiting for picks`, a pose not approved has a candidate;
  else `no look pose`). The head shows that state as its tag
  (`actorTag`); the rail works out no state of its own (research report
  115). A press on an actor's head puts `actor=ACTOR` in the address,
  and that address unfolds the actor's poses. GENERATE (`POST
  api/poses/CELL/generate`) takes the actor as `"actor"`, else the one
  whose pictures hold the cell, and refuses with no call a cell whose
  picture draws a sprite another actor has, so a pose made for one actor
  can't land in another's bank.
- The centre (`#pose-centre`): the part that scrolls (`#pose-work`) has
  the pose's name and head lines, the stage (`#pose-stage`: the original
  beside the picked candidate at the game's size and as the game draws
  it, each at most `--stage-h` tall, 256px, or 176px in a window under
  800px), the figure's box, and the candidates in one strip that scrolls
  sideways (`#pose-candidates`, 168px tall, 120px in a short window).
  Under it the bar (`#pose-bar`) stays: the models, COPY PROMPT,
  GENERATE, APPROVE, UNLOCK with why APPROVE is off, SEND BACK with the
  box for its words (`#pose-back-words`), and the status line
  (`#pose-making`), where the anchor's question also stands. SEND BACK
  posts the candidate shown and the words to the pending page's route
  (`api/pending/sent-back`): a `sent_back` line in the run's
  verdicts.jsonl, no call made. Beside the box are five reasons at one
  press (`#pose-back-reasons`: WRONG POSE, WRONG PROPORTIONS, BACKGROUND
  NOT FLAT, CUT FAULT, NOT THE SAME CHARACTER): each adds its words to
  the box, kept as plain words like any others. It is off with no words, and not shown on
  an approved pose, which UNLOCK opens (its record's `approved = false`).
- The right (`#pose-right`): the prompt (the box or the bands, each shut
  to one line, the layer editor under them) and the references.

#### A kept pose and what is built from it

Two more head lines stand under a pose's name (GitHub issue 129). Both
read only: the page has no control that writes a keep decision or builds
a record. While a pose is being made the page asks for it once a second,
and the reply then has no `built`: the read of art.txt and of every
element record is left out, and the page keeps the lines the pose's last
whole reply gave. When nothing could be read (no art.txt, no source
folder) the line is `BUILT FROM THIS POSE: NOT READ` over the server's
notes.

The keep decision (`#pose-kept`). A pose whose record has a `[kept]`
table (`gp theme pose keep`, theme-kit.md, "A pose kept as approved")
says who decided and the day, and whether the decision still counts:

```
KEPT AS APPROVED BY OWNER ON 2026-12-02: THE DECISION STANDS
KEPT AS APPROVED BY OWNER ON 2026-12-02: THE DECISION NO LONGER COUNTS
```

Opened, it shows the line `gp theme pose recipe-check` prints for the
pose, then what the decision was made against (`decided against:`, its
look's pose with the picture it had picked and each layer's words by
their hash). For a decision that no longer counts it also shows the why
and each thing that moved on a line of its own under `what moved:`. The
server decides whether it stands (`pose::standing`) and writes every
word: the reply of `GET api/poses/CELL` carries `kept` (the record's
table: `by`, `at`, `why`, `picture`, `look`, `looks`, `layers`),
`kept_stands`, `kept_fallen` (a line for each thing that moved, empty
while it stands), `kept_against` and `kept_line`. `pose-refs.js`
(`keptParts`) only lays them out, and takes a reply with no
`kept_stands` as a decision that does not stand. On the rail the pose's
tag is KEPT or KEEP ENDED (`poseStatus`, from `kept` on the list's line:
`stands` or `fallen`), and its tile's title says which (`keptTitle`).

What is built from the pose (`#pose-built`). The reply's `built` says
which of the theme's files come from this pose and which element records
take it:

```
BUILT FROM THIS POSE: 3 element records, 1 waits for a rebuild; art.txt draws 2 files for it; 1 fitted file no line draws
```

Opened, it lists the files art.txt draws for the pose's game pictures
(`art.txt draws for its game pictures:`, each file an element record
builds with `(element ID builds it)` after it), the fitted files of those pictures that no line of
art.txt draws (`fitted, and drawn by no line of art.txt:`), and each
element record with the files it builds, `up to date:` or `waits for a
rebuild:` with why. These are the approval card's `drawn`, `undrawn` and
`waiting` (`repo_card` in the reply of `POST api/poses/CELL/approve`),
said of the pose at any time, where a card says them of one landing.
`built` has:

| Field | What it is |
|---|---|
| `drawn` | The files of the theme the page shows that a `pic` line of its art.txt draws for one of the pose's game pictures (the names of its cell in the run's sheets, a colour bank's `NAME@K` with them): the pose's own fitted file, or the file the theme draws in its place, such as an element's output |
| `undrawn` | The fitted file of one of those pictures (`art/NAME.png`) that is in the theme and that no line of art.txt names |
| `records` | Each element record of the theme's source folder that names the pose (`pose:CELL@SHA`) or reads one of the files above (`theme:FILE`, `element:ID#FILE`): its `id`, the `files` it builds, `waits` and each `why` |
| `current` | The ids of the records that are up to date |
| `waiting` | The records that wait for a rebuild, each as `ID (why)`, the form a card's `waiting` has |
| `notes` | What could not be read: no art.txt of the theme, no source folder |
| `line`, `lines` | The head line and the lines under it, as the page shows them; `line` is empty when nothing is built from the pose |

A record waits when it names the pose by another picture than the pose's
record in the run picks now (`its input figure names pose R02's earlier
picture aaaaaaaaaaaa, not 5f0c1d2e3a4b`), or when a file it reads has
other bytes than the hash the record keeps for it (`its input figure
reads theme/art/part.png, which changed since the record was built:
recorded 0a1b2c3d4e5f, now 9a8b7c6d5e4f`). The source folder is
`GAME/themes/THEME-src` in the games checkout, else `THEME-src` beside
the folder of the theme the page shows. Not followed: a record built
from one of these records, a record whose input hash says `unknown`, and
the banked file of a picture that no line draws. `gp theme element
check` is still the full word on a record. The tests are
`mechanic::server::tests::a_pose_says_its_keep_decision_and_what_is_built_from_it`
and, for the page's part, `mechanic/pose-refs.test.mjs`.

Landing 4 of issue 115 (2026-12-02) changed these parts of the centre:

- The head lines. What the pose was made with (`#pose-recipe`), LOOK
  ANCHOR (`#pose-anchor`) and SHARED PICTURES (`#pose-shared-pictures`)
  are one shut line each (`details.pose-head-line`), opened by a press
  and shut by another; `pose-refs.js` gives each its line and its rest
  (`anchorParts`, `sharedPictures`). The line about the parts a pose is
  drawn from (`#pose-parts-says`) is cut to one line and a press shows it
  whole. So for a look anchor at 1280x720 the original, the picked
  picture, the strip and the bar are in the window together.
- The stage's scale. The pictures are drawn at a whole number of screen
  pixels to a game pixel, 4 or the most that lets all of them stand side
  by side in the centre and under `--stage-h` (`stageFit`); at 1 they
  wrap under each other. No picture is cut at the centre's right edge,
  and the scale is taken again when the window changes size.
- The strip. It holds the candidates that have a picture. Those whose
  picture was pruned stand behind one tile, N PRUNED
  (`#pose-pruned-open`), which opens their lines under the strip
  (`#pose-pruned`: round, model, credits, and that the words are kept).
- An approved pose's bar. UNLOCK is first; GENERATE, APPROVE, why
  APPROVE is off and SEND BACK are not shown, since none takes a press until UNLOCK;
  the models are behind MODELS: NAME (`#pose-models-fold`), which opens
  them under the row. The bar is one row at 1280 wide.
- The model ticked. When a pose opens, one model is ticked: its approved
  recipe's, else its picked candidate's, else its last candidate's, else
  the run's own (`run_model` in the reply, the run's `enhance_model`),
  else the first of the list (`defaultModel`). It is ticked once for a
  pose, so a person's ticks stay through a reread. A model over its
  prompt limit is disabled as before, and is then not ticked.

With no pose open the rail is the whole page. Every control kept its id,
its handler and its request; `mechanic/pose-refs.test.mjs` holds the ids
to the frame, and `scripts/web/check-mechanic.mjs`
(`the_pose_workspace_is_one_window_with_three_panels_that_scroll_alone`)
reads the frame in the browser at 1440x900 and 1280x720.

### The remake panel

A character's poses are made again together from the workspace (GitHub
issue 115, landing 5), through the routes of
[the run's remake](#the-runs-recipe-check-prune-and-remake). The panel
stands in place of a pose's two panels, beside the rail
(`#pose-remake`, `mechanic/pose-remake.js`; what it decides is
`pose-refs.js`'s, tested in `pose-refs.test.mjs`).

| Address | What it shows |
|---|---|
| `?page=poses&look=THEME&remake=new&of=CHARACTER` | The character's poses, ticked, before anything is sent |
| `?page=poses&look=THEME&pose=CELL&remake=new` | The same list with that pose alone ticked |
| `?page=poses&look=THEME&remake=ID` | That remake, as it runs and after |
| `?page=poses&look=THEME&pose=CELL&pick=SHA` | The pose open with that candidate selected |

REGENERATE... opens it: under a character's head in the rail
(`li.rail-remake`), and in a pose's bar (`#pose-remake-open`) for a pose
the run has a record of.

Before anything is sent the panel lists the character's poses that have
a record (`#remake-poses`), each with a tick, its picture, its status
and, for a look anchor, the tag LOOK ANCHOR (`remakeTicks`). A look
anchor is made again only on its own, since the poses that take their
look from it copy what it becomes: opened on the character it is
unticked and takes no tick; opened on the anchor itself it alone is
ticked and no other pose takes one. Opened on any other pose, that pose
alone is ticked. The bar under the list has MODEL (`#remake-model`, one
model, starting on the one most of the ticked poses were made with,
else the run's own: `remakeModel`), EACH (`#remake-each`, 1 to 4
pictures of each pose) and the paid button (`#remake-go`), which reads
"REMAKE 12 POSES · 12 CALLS · PAID" (`remakeLabel`) and follows the
ticks. Beside it stand the credits (`#remake-cost`, `remakeCost`):
"about 24 credits: 12 calls to seedream5.5, whose last picture in this
run cost 2", from `credits` of `GET api/poses`, or that the run has no
picture of that model to tell by. Nothing is sent until the button is
pressed. The press posts `{cells, models: [MODEL], each}` to
`POST api/poses/remake` (`remakeBody`; with `anchor: true` for the
anchor on its own) and the address becomes the remake's.

A remake is shown as one row for each pose (`#remake-rows`,
`li[data-cell][data-state]`): the cell with its state (WAITING, MAKING,
MADE, or FAILED with why: `remakeState`); the picture that was approved
when the remake started beside the new candidate, both 96px tall, each
with its round, its model and its outline score (`remakeWords`); and
two buttons. KEEP THE APPROVED sends nothing: the pose stays approved
on the picture it has without it, and the press only marks the row as
looked at. OPEN THIS POSE goes to the pose with the new candidate
selected, where UNLOCK and APPROVE are as ever. Nothing is approved
from the panel, and its module posts to the remake route alone. The
line over the rows says how far the remake is (`remakeSays`). The page
reads `GET api/poses/remake/ID` each second while the remake runs, so a
reload or a later visit to the address shows the same remake; one that
a restart of gp serve cut off reads as the route says, its unfinished
poses FAILED with the reason. CLOSE leaves the panel for the pose or
the list it was opened from.

### Room pieces and other pictures

A theme's pictures that are no pose's have element records
([formats/element.md](formats/element.md)): room pieces, objects,
pictures cut from others or drawn by a script. The workspace lists them
and opens one in place of a pose's two panels (GitHub issue 139;
`#pose-element`, `mechanic/pose-elements.js`, tested in
`pose-elements.test.mjs`; the routes are
`crates/gp-cli/src/mechanic/elements.rs`).

| Address | What it shows |
|---|---|
| `?page=poses&look=THEME&element=ID` | That element, in place of a pose's panels |

The rail has one more shut head under OTHER SPRITES, ROOM PIECES AND
OTHER PICTURES with its count (`#element-rail`, `li.rail-elements`). Open,
it lists one entry for each record (`li.rail-element`): the picture the
theme ships, the id and the kind (`kindTag`). The kinds are PROMPT (an
image model made it), DERIVED (gp makes it from other pictures by
steps), DRAWN (gp draws it from shapes), SCRIPT (a kept script draws it)
and ADOPTED (the theme ships it and gp cannot make it). ONLY THOSE NO
MODEL MADE leaves the last four (`li.rail-element-filter`, `inRail`). The
poses' filter and count leave these entries be. A press goes to the
element's address, so back, forward and reload work as they do for a
pose (`elementAddress`, `elementRoute`).

An element opened shows:

- its id, its kind and class, and its record's note;
- THE THEME'S PICTURE (`#element-shipped`), the output as the theme
  ships it, and OUTPUT (`#element-output`) to choose among a record's
  several files;
- THE ORIGINAL (`#element-original`, `GET api/elements/ID/original.png`)
  and ITS SILHOUETTE (`#element-outline`, `GET
  api/elements/ID/original-outline.png`): the game's own picture of the
  output and that picture's silhouette, black on white
  ([formats/element.md](formats/element.md#an-outputs-original)). For a
  room piece it is the screen's own pixels where its room rule first
  draws it, and the caption says where (`originalCaption`). Where gp
  finds none the frame says why in words (`#element-original-why`): the
  file is no room piece, no rule places it, or the game can't be lifted
  on this machine. The server reads the one the run folder keeps and
  cuts it when there is none or art.txt's room rules changed, which
  lifts the game once; one that could not be cut is tried again after
  30 seconds. The picture is served from the run folder and written
  nowhere else;
- the picture in place (`#element-place`, `GET
  api/elements/ID/in-place.png`): the theme's file with the pictures its
  record's `[[shown_with]]` tables name, and beside it the picked
  candidate with the same pictures, at the game's size and four times
  larger on a flat backdrop. The line under it says the room piece's
  `stage_piece` size, the room rules that name it and what it is shown
  with (`placeWords`). The room and the sprites of a real frame are not
  drawn;
- its candidates, oldest first (`#element-candidates`), each with its
  round, model, credits and fit (`candidateLine`). A press picks one. A
  candidate whose picture is gone or that the steps did not build takes
  no press. The one picked when the element opens is the approved one,
  else the newest (`pickDefault`);
- for a prompt record, its words in a box (`#element-prompt`), the
  model, ratio, quality and credits of its next call (`sendsWords`), the
  whole composed prompt where it differs from the words, and each
  reference with its picture (`#element-refs`);
- REFERENCES SENT (`#element-sent`, `sentLine`): each reference the
  record's next call sends by its tag, and what it is (the original,
  the original's silhouette, a silhouette of another picture, or the
  file its `from` names). With none it says the call sends the words
  alone;
- REMOVE under each reference (`.element-ref-remove`, `removeControl`),
  whatever the reference is. It posts `{"remove": TAG}` to `POST
  api/elements/ID/references`, which takes that reference out of the
  record and writes the record. The picture itself stays where it is;
- SEND THE ORIGINAL (`#element-send-orig`) and SEND ITS OUTLINE
  (`#element-send-outline`), each pressed while the record sends it
  (`sendControl`). A press posts `{"output": FILE, "orig": true}` or
  `{"output": FILE, "outline": true}` to the same route, or `false` to
  stop. On, the record gets a reference from `orig:FILE` tagged `orig`,
  or from `outline:orig:FILE` tagged `outline`. A silhouette of another
  picture under the tag `outline` gives way to the original's, and the
  reply says so; any other picture under either tag is refused with a
  line that says to REMOVE it first. Neither takes a press to turn on
  while there is no original, and the title says why;
- a flag over the references (`#element-dangling`, `wordsDangling`,
  `danglingSays`) when the words name a reference the call does not
  send, as the pose panel flags a prompt that names one: the sentence
  left behind when its reference was removed. It reads the words in the
  box as they are typed, and the server's reading of the whole composed
  prompt while the box holds the record's words. Unlike a pose's, the
  element's GENERATE is refused until the sentence is taken out or the
  reference is sent, since `gp theme element generate` refuses it.

Each of those controls is one change, written to the record with the
record's writer, and the reply is the element read again with what was
done in `references_now`. A record that gets a reference and loses it
again is the bytes it was. On an approved record `[source]` also says
what the approved picture's call sent, and a change here changes that
list; the approved candidate's line in `ID.candidates.jsonl` still has
what was sent. No control here sends anything or spends money.

A record no model made shows its picture, its kind and one line
(`#element-why`): no model made it, and it cannot be made again from
words. It has no words box, no GENERATE and no APPROVE.

GENERATE (`#element-generate`, "GENERATE · 1 CALL · PAID") posts the
words, the model chosen in MODEL (`#element-model`, starting on the
record's) and a count of 1 to `POST api/elements/ID/generate`. The
server writes the words to the record's own words (`[source.own]`,
`element`) with the record's writer when they differ, runs the dry run
of `gp theme element generate` and refuses with its problems before
anything is paid, then runs the command's paid path with `--yes` in a
thread of its own: the same estimate, checks and ledger. It is the
person's press: a POST from another origin is refused before the route
is reached, as for a pose's GENERATE. The page reads the element each
second until the call ends, and the new candidate is then the one
picked. gp serve does not move onto a newly published gp while the call
runs.

NUDGE THE PICKED ONE (`#element-nudge`, GitHub issue 142) moves the
picked candidate a game pixel LEFT, RIGHT, UP or DOWN, or scales it 2%
SMALLER or BIGGER about its middle; RESET puts it back. A game pixel is
the output's width over the width of the game's own picture of it
(`nudgeStep`): 2 pixels of the cask's 96 by 128 file, whose original is
48 by 64. Each press posts the whole nudge to `POST
api/elements/ID/nudge`, which is `gp theme element nudge --write`: the
candidate's line keeps it and its built pictures are made again, and the
picture in place, beside the shown-with pictures such as the tap, is
drawn again from the reply. No call is made. APPROVE then takes the
candidate as nudged, and the record's build makes it the same way
(docs/formats/element.md, "gp theme element nudge").

APPROVE (`#element-approve`) posts the picked candidate to
`POST api/elements/ID/approve`, which is `gp theme element approve
--candidate SHA --write`: the output and the record are written into
the games checkout, and the reply says so (`landed`). It raises no
card. A pose's approval card brings a fit of the page's copy of a theme
and the pose's run folder, and an element has neither, so the change
waits in the checkout to be committed. The button says why it cannot be
pressed (`approveWhy`).

The routes read and write the folders the `gp theme element` commands
do, `GAME/themes/THEME/theme` and `GAME/themes/THEME-src` in the games
checkout. A theme with no source folder has an empty list.

### The pending page

The pending page shows everything of a theme that waits for the owner's
verdict on one screen, so they look in one place and approve there or
answer in words (GitHub issue 240: its first slice drew the list, its
second added APPROVE). Before it, an agent built a sheet
picture for each batch and opened it in the image viewer: in one session
that came to over 150 files, several open at once for the same
character, and the owner could not tell which was newest. The page fills
by itself and has one live picture per round.

| Address | What it shows |
|---|---|
| `?page=pending&look=THEME` | What of the theme waits, the newest group first |

PENDING (`#pending-open`) in the header links to it from the screen page
and the pose workspace, for the theme the address names or, on the screen
page, the pictures shown. On the page the header holds SEE IN GAME, POSES,
PENDING and PROMPTS, and `screen.js` names the game and starts nothing
else (`body.pending-page`). The page is `mechanic/pending.js`; what it
decides is in its exported functions, tested in `pending.test.mjs`, which
`just page-tests` and a cargo test of the server run.

What waits is what `gp theme pending GAME THEME` lists
([theme-kit.md, "What waits for the owner"](theme-kit.md#what-waits-for-the-owner)):
the candidates of a pose not approved, of a character's look pose kept
and not approved, and of an approved pose made after its approval; and
the candidates of a prompt's element with no approval or made after it.
The page asks `GET api/pending?look=THEME` when it opens and every 3
seconds while it is seen, and draws the list again only when the reply
changed, so a picture a sub-agent makes appears within a few seconds and
one already shown is not loaded again.

Under one line of counts (`#pending-says`), each group is a panel
(`section.pend-group`, `data-key` `character:NAME` or `elements`): its
head says the character, his colour bank, how many poses and when the
newest picture was made. Each pose is a row, as a column of `gp theme
pose sheet` is, laid on its side:

- the cell, why it waits (NOT APPROVED, HIS LOOK POSE, NOT APPROVED, or
  MADE AGAIN SINCE ITS APPROVAL) and OPEN IN THE EDITOR, the pose in the
  pose workspace;
- the original at 4 pixels a game pixel on the key colour, labelled
  `CELL ORIGINAL`;
- each waiting round, labelled as the owner says it (`FL01 R2`) in 20px
  letters, with when it was made and its outline score, the picture
  whole on its ground, and under it the picture at the game's size three
  times enlarged, pixel for pixel (`canvas.pend-game`);
- under a round, what an approval's paste would cut, when it is large: the
  counts in words and the picture of the cut, the figure on grey with the
  pixels cleared inside it in yellow. Large is 64 pixels or more cleared
  inside the figure and kept near the ground's colour together, and a
  two-hundredth of the figure (`theme_pose_sheet::Cut::large`); a few
  pixels at an edge are the rim the fit smooths anyway. The cut's picture
  has a caption: "YELLOW: WHAT APPROVING CUTS AWAY INSIDE THE FIGURE.
  RIGHT WHEN IT IS BACKGROUND SEEN THROUGH A GAP, WRONG WHEN IT IS PART OF
  THE CHARACTER." The pose editor draws the candidate as it was made, so
  the yellow is on this page alone; the owner asked why;
- for a pose made again since its approval, the approved picture beside
  the rounds, labelled `CELL APPROVED (Rn)`, so old and new are side by
  side.

Beside a character's group stand his approved poses as the game draws
them now (`aside.pend-context`, from each pose's `thumb.png`), each a link
to it. An element's row has each waiting round, its output as the
record's steps built it, and for one approved the picture the theme
ships.

Its controls on a picture are APPROVE under each waiting round of a
pose or of an element, and SEND BACK beside it on a pose's round (below);
KEEP, below, is the other answer. A
line under the counts (`#pending-how`) says once what it does: "APPROVE
fits the picture into the theme here. Your agent lands it in the games
repo and commits."

- It posts to the route the editor's APPROVE posts to,
  `api/poses/CELL/approve`, so there is one way to approve: the picture
  is pasted, fitted into the page's copy of the theme and recorded as the
  pick, and the route raises its card for the games repo as it does for
  the editor. The body is `{"sha256", "by": "page", "seen_approved"}`,
  the last the picture the page showed approved (null for a pose never
  approved).
- The route refuses, with nothing changed, a picture that is no longer a
  candidate of the pose or was pruned, a pose approved since the page was
  drawn with another picture than `seen_approved`, and the picture already
  approved. The page shows the refusal under the pose in plain words
  (NOT APPROVED: ...) and draws the pose as it is now.
- Every verdict button is off while a press is in flight, and the list is
  not drawn again until it ends.
- After it the round shows APPROVED with the time, and under it each
  picture the fit named and left (the route's `not_written`, GitHub issue
  239) in plain words. A moment later the list is asked again: the pose
  leaves the waiting rounds, so its other rounds are no longer offered,
  and goes to the group's JUDGED strip.
- The press is kept as a verdict, a line of `RUN/verdicts.jsonl` with
  `by: "page"` (theme-kit.md, "Approvals given in words"). The pose
  editor's and the elements panel's APPROVE post `"by": "editor"` and are
  kept the same way, `by: "editor"`, with no check of what they saw
  (GitHub issue 244).
- An element's APPROVE is under each waiting round its record's steps
  built. It posts the same body to the route the elements panel's APPROVE
  posts to, `api/elements/ID/approve` (the element's `approve` in the
  list), so there is one way to approve an element too: `gp theme element
  approve --candidate SHA --write`, which builds the outputs again from the
  kept picture and writes them and the record into the games checkout. The
  route refuses, with nothing changed, a picture that is no longer a
  candidate, one its steps can't build (its `not_built`), one whose kept
  picture is gone, the picture already approved and an element approved
  since with another picture than `seen_approved`. The press is in flight,
  marked and redrawn as a pose's is; under the mark the page names each
  output kept under the theme's source and not in the theme (an output
  nothing draws or reads, GitHub issue 241). The verdict line names the
  element, and the JUDGED strip lists it with WRITTEN INTO THE GAMES REPO'S
  THEME: YOUR AGENT COMMITS IT.

The JUDGED strip (`details.pend-judged`) is folded at the foot of a group
and opens by itself after a press: each pose approved by a verdict, its
picture, label, when and where it was approved, the owner's words when
there are any, what the fit left, and LANDED IN THE GAMES REPO, NOT
LANDED YET: YOUR AGENT LANDS IT AND COMMITS, or, for an approval said in
chat and not entered, APPROVED, NOT ENTERED YET. A landed pose stays in
the strip a day. A group whose poses are all judged comes after the groups
that wait. A picture the owner sent back, here or in chat (kept by `gp theme
pending say`), is drawn dimmed with SENT BACK and their words until a
newer round is made, and that round carries MADE AGAIN AFTER YOU SENT IT
BACK and the words. The count line adds how many are sent back and how
many are approved and not landed.

A pose whose approval the owner took off (`gp theme pose unapprove`;
theme-kit.md, "An approval taken off") waits as ITS APPROVAL WAS TAKEN
OFF: the picture that was approved is drawn dimmed with APPROVAL TAKEN OFF
and the owner's why, with no APPROVE under it, beside any round made after
that approval, which has one. A round made later carries MADE AGAIN AFTER
ITS APPROVAL WAS TAKEN OFF. The JUDGED strip lists it with APPROVAL TAKEN
OFF, the time and the why, and TAKEN OFF IN THE GAMES REPO TOO or NOT
LANDED YET: YOUR AGENT LANDS IT AND COMMITS; its head counts the approvals
taken off apart (JUDGED: 3 APPROVED · 1 APPROVAL TAKEN OFF). A pose
approved again after that in the pose editor, which keeps no verdict, is
listed as APPROVED AGAIN, AFTER ITS APPROVAL WAS TAKEN OFF with when and
the why, then when it was approved again, so the why stays in view.

EDIT A REGION is under each waiting picture of a pose and under its
approved picture (`pose-region.js`; GitHub issue 265). It opens a tool
over the page: the owner drags a box over each place that is wrong (the
boxes are lettered A, B, C on the picture), says what the place should
show, and picks how many results. CHECK THE REGION AND COST posts to
`api/poses/CELL/edit` with `"dry_run": true` and shows the cost and the
picture with the region tinted, the part the game draws through left
out; no call is made. MAKE is on only after a check of that very region
and those very words: the press is the owner's yes to the cost shown,
one paid call is made, and each result waits on the page as a new round.
It is `gp theme pose edit` from the page (docs/theme-kit.md, "One region
of a picture"), so a pixel outside the region stays the picture's own.
Nothing is approved by it. For a pose that is approved the press is the
owner's word to make it again (`"redo": true`); its approved picture
stays in the theme until another is approved. A pose with nothing
waiting is opened by its label in the line under the page's head (EDIT A
REGION OF: A04, OPEN), which marks its picked picture.

A pose or an element approved, with rounds made since its approval that
wait (MADE AGAIN SINCE ITS APPROVAL), has KEEP in its head: the
owner's answer "keep what is approved" (2026-12-08, break-burst of Last
Call: R1 approved, R2 made 50 minutes later and never judged, "i cant
seem to do anything with it"). It approves nothing and changes no
picture.

- It posts to `api/pending/keep-approved` with `{"cell" or "element",
  "sha256s", "seen_approved", "by": "page"}`: every round the page shows
  under it, and the approved picture it shows.
- The route refuses, with nothing written, a press on what was approved
  since with another picture than `seen_approved` and a round shown that
  no longer waits; the page says why under it (NOTHING WAS TURNED DOWN:
  ...). A round made after the page was drawn is not turned down and
  waits.
- Otherwise it writes a `[[turned_down]]` table into the record (an
  element's in the games checkout; a pose's in the home, and in the
  source's copy when that has the same approval) and a `kept_approved`
  line in `RUN/verdicts.jsonl` (theme-kit.md, "Keeping what is
  approved").
- It is in flight and redrawn as APPROVE is. After it the item says KEPT
  ... APPROVED (Rn) with the time and TURNED DOWN with each round, and a
  moment later the list is asked again: the item leaves the waiting rounds
  and goes to the JUDGED strip as KEPT APPROVED, when, where and the words,
  TURNED DOWN R2, ..., and WRITTEN INTO THE GAMES REPO'S RECORD: YOUR AGENT
  COMMITS IT (an element, or a pose whose source has it too) or HERE
  ALONE. The strip's head counts them apart (· 1 KEPT APPROVED).

An element's round its record's steps could not build (its candidates
line's `not_built`) says so in red under its picture: CAN'T BE BUILT: the
reason. IT CAN'T BE APPROVED AS IT IS; KEEP TURNS IT DOWN, OR
YOUR AGENT FIXES THE RECORD'S STEPS OR MAKES IT AGAIN. It has no APPROVE.
A reason saved when the record had other steps (the line's `steps_sha` is
not the record's steps now, or the line has none and the record was written
after it was made: `not_built_old` in api/pending) is no present fact
(GitHub issue 244: break-burst R2 kept "object 19 is asked for and the
picture has 18" from 22 steps after the record became 3, and the page
refused its APPROVE). It says, not in red, that the steps when it was built
couldn't build it and have changed since, that APPROVE builds it from the
steps as they are, and that `gp theme element candidates GAME THEME ID
--rebuild --write` builds it again; it has APPROVE, and the route refuses
only on a reason that holds.

Times say their day when it is not today (MADE DEC 7 00:25). A group's
head gives NEWEST with the time its newest waiting picture was made, and,
when nothing of it waits, LAST VERDICT with the time of its newest
verdict, never a verdict's time as a picture's. An approval given again
after it was taken off reads APPROVED AGAIN 18:42 IN THE EDITOR · ITS
APPROVAL WAS TAKEN OFF BEFORE, 18:41 IN CHAT: "why". An element's approval
whose outputs went under the theme's source (`elements/unshipped`, GitHub
issue 241) says so in the JUDGED strip, with the files, in place of
WRITTEN INTO THE GAMES REPO'S THEME.

A pose with more than one round shows them side by side under its
pictures, the newest first and the approved one marked (api/pending's
`rounds`; GitHub issue 409). Each has its picture, its model, its cost in
credits where its candidate's line keeps one, the owner's words where it
was sent back, and the prompt as it was sent: a line the round before did
not send is marked `+`, one this round dropped `-`. COPY PROMPT copies a
round's prompt. `gp theme pending GAME THEME --prompts` prints the same.
It adds no way to approve.

SEND BACK is beside APPROVE on each waiting round of a pose, a still and
a clip alike (`.pend-back`; GitHub issue 409). It has the pose
workspace's five reasons at one press (WRONG POSE, WRONG PROPORTIONS,
BACKGROUND NOT FLAT, CUT FAULT, NOT THE SAME CHARACTER), two more on a
clip (LOOP JUMPS, WRONG SIZE), and a box for the owner's own words. A
reason adds its words to the box, once, and nothing is sent until SEND
BACK. The press posts that one round with the words to
`api/pending/sent-back`: the `sent_back` line in the run's
verdicts.jsonl that `gp theme pending say --sent-back` and the
workspace's SEND BACK write, with `by: "page"`, and no call is made. With
no words nothing is sent and the round says so. The round is then drawn
dimmed with SENT BACK and the words, with no SEND BACK of its own, and
the next dry run of `gp theme actor new` or `gp theme pose clip` for
that pose prints "last round was sent back for:" with them. A theme
whose characters were started from words has no pose workspace, so this
is where its rounds are sent back. An element's round has no SEND BACK
here.

There is no APPROVE ALL SHOWN: remakes stay in the editor (OPEN IN THE
EDITOR) or in chat. An element's APPROVE
was left off this page until an approval stopped writing outputs that
feed nothing into the theme folder (GitHub issue 241); it now keeps them
under the theme's source. The GETs read only: the route reads the run folder, the theme's
source folder and the candidates' pictures, and keeps each candidate's
cut counts in memory by its sha256 and its ground, since the page asks
every 3 seconds (`crates/gp-cli/src/mechanic/pending.rs`).

### The pose editor

For a theme whose figures are made by `gp theme generate --enhance` from
an arcade game's own frames, one pose (a cell of the theme's sheet) at a
time, opened from the rail of [the pose workspace](#the-pose-workspace):

- The original: the frame the pose stands for, cut out and drawn 4x (or as large as the stage's height takes), its
  outline, the pose played over every game frame it stands for, and the
  map of the game's sprites it covers with the theme's cut boxes (the
  glass, the tap) drawn on.
- The figure's box: under the original, four numbers (X, Y, W, H, in the
  original's own pixels, 4 a game pixel) with SET and CLEAR, for a pose
  whose original also holds something the game draws itself. SET posts
  `{"box": [x, y, w, h]}` to `POST api/poses/CELL/figure-box` and CLEAR
  posts `{"box": null}`; neither makes a call, and an approved pose
  answers 409 until it is unlocked. The pose's reply carries
  `figure_box` (null with none), and the box is drawn as a rectangle on
  the original (`#pose-figure-rect`; `mechanic/pose-refs.js`,
  `boxOnPreview`). With a box, the pose's next call and its next APPROVE
  fit the result's figure onto it, and `@outline` and the outline score
  keep to it (theme-kit.md, "A pose's figure box"; GitHub issue 109).
  There is no dragging on the picture yet: the numbers are typed.
- The prompt: the whole prompt the pose's next call sends, seeded from the
  game's shared template and editable for this pose alone, with the
  references it sends (the original's piece, its outline, the face), the
  model, the tries and the credits it would take. GENERATE runs
  `gp theme generate --enhance --only CELL` with that prompt, in the
  theme's run folder, so the call is in the same ledger. Each enhance
  call first brings the run's figure cells to the kit's figures as they
  are now (a part the kit has since learnt is drawn flipped, its keep
  box), matched by slot and parts' pictures so every cell keeps its name
  and its pose record; a changed cell's kept original and piece are cut
  again from the new parts.
- The candidates: every result with its round, model, credits and outline
  score; the person picks one. A candidate `gp theme pose prune` took
  (`"pruned": true` on its line; [docs/theme-kit.md](theme-kit.md),
  "Pruning old candidates") is listed behind the tile N PRUNED, under
  the strip, with its round and the words
  PICTURE PRUNED and no picture: it can't be picked, the server's APPROVE
  refuses it, and the newest candidate that still has a picture is the
  one drawn and approved by default (`pose-refs.js`, `withPicture`,
  `candidateWords`).
- The recipe: how the picked candidate becomes the game's picture, as
  settings gp applies the same way every time (one even scale at the
  original's height; the model's own edge unless another is chosen; the
  prop boxes and pens to cut; a prop left out of the figure). No brush and
  no hand cleanup: the point is a picture made in one go.
- The result at the game's size on the screen, played beside the original,
  with the pixels outside the original's outline and those short of it
  marked. APPROVE locks the pose and puts its picture on the page. A
  disabled APPROVE says why beside it (`#pose-approve-why`): "already
  approved: UNLOCK first", "no candidate yet", or that every candidate's
  picture was pruned; the words go when it can be pressed
  (`pose-refs.js`, `approveWhy`).
- A control that can't be used looks it: every disabled button, select
  and input of the page is dimmed (opacity 0.45) with the default cursor
  (`mechanic/ui.css`, [Shared looks](#shared-looks)), the pose editor's as
  the cards' and RECORD's while a clip is sent. On 2026-12-02 APPROVE on an approved pose
  looked like any button, did nothing when pressed and read as broken
  (GitHub issue 107). `scripts/web/check-mechanic.mjs --only poses`
  reads an approved pose's APPROVE in the browser: disabled, dimmed,
  with its reason.
- A GENERATE that failed says why under the button, from
  `poses/CELL.making.json`'s `why`: each failed call with its own
  reason, which for a call the service rejected is the service's words
  ("HTTP 400: promptText: Too big: expected string to have <=4000
  characters"). Before 2026-12-02 a rejected call ended with the outline
  score of the pose's earlier candidate (GitHub issue 108).
  Its colour bank comes from the board: `gp theme look sheet`'s
  names.toml lists in `[banks]` every bank the game showed each sprite
  in. A pose whose body is shown in one bank (one figure's code) is
  fitted plain, for every bank, and APPROVE drops the pose's `NAME@K`
  lines, files and made-from names left from an earlier banked fit; a
  body several figures share in their own banks is fitted under the
  theme's `pic NAME@K` bank. A sheet made before `[banks]` leaves the
  theme's line to decide.
  APPROVE fits into the page's copy of the theme (`$GP_HOME/work/themes/NAME`),
  which no landing reads, so when the games checkout has `GAME/themes/NAME`
  it also raises a model gate card for it (crates/gp-cli/src/mechanic/approve_card.rs):
  its patch, made on a worktree of the games tip with the approval cards
  still waiting applied first (and named as `--after`), brings each file
  the fit wrote, changed or took away under `theme/` whole, the `art.txt`
  and `made-from.txt` lines the fit changed (the repo's other lines kept,
  and its own lines whatever the fit did: a picture's `pic` lines the copy
  didn't have before the fit or that draw a picture other than the fit's
  `art/NAME.png`, placed by hand, and made-from.txt's notes and `kept`
  lines, which the fit drops; row pose-approve-reverts-landed-theme-lines),
  and the pose's record (`poses/CELL.toml`, its candidates, refs,
  frame.json and the picked picture as `kept/SHA.png`, no picture of the
  original's and none a record tags `orig`) into
  `GAME/themes/NAME-src/pose-run/`, with the record of each other pose
  approved with the same picture in both places whose record differs
  between them, less its `[kept]` table, which reaches the source only
  through `gp theme pose keep` (GitHub issue 129;
  [the theme kit](theme-kit.md#where-a-poses-record-lives)), with the
  run's ledger, plan and sheets when they differ, with the run's
  prompt layers as they stand (`prompts/theme.toml`, each scene's and
  character's file and `prompts/history.jsonl`; not the drafts) and each
  picture of the run's `refs/` the pose's references file names (its
  face, its extra pictures), so a layered pose's record composes its
  approved prompt in the repo's copy
  (`approve_card::tests::an_approvals_patch_brings_the_layers_its_prompt_composes_from`;
  GitHub issue 112). The patch is kept in
  `$GP_HOME/work/theme-approvals/GAME/NAME/`; the approve's reply names
  the card as `repo_card` (`{error}` when none could be made; `{part:
  true, note}` for a cell that is a part of its picture, which is
  approved in its record alone with nothing pasted or fitted,
  [theme-kit.md](theme-kit.md#a-cell-for-a-part-of-a-sprite)). The card
  asks the person nothing: they approved the picture in the editor and it
  changes no play, so it is raised holding the loop's own yes
  (`answered_by` the loop, `waits_for_person` false) and shows with what
  is landing, not under YOUR TURN. The runner holds it two minutes
  (`settles_ms`) before it runs it. An approval made while the theme's
  card hasn't started takes that card back (state `replaced`, with
  `replaced_by`) and holds what it held, a pose approved again keeping
  only its latest picked picture: the theme has one card waiting, with
  each pose's latest approval, and approvals made close together land in
  one gate. A card that stood on one replaced stands on the card that
  replaced it (row approval-cards-one-a-pose-on-the-loops-yes).
- The references: REFERENCES SENT lists every picture the pose's next
  call sends, by its tag (`@orig`, `@outline`, `@look`, `@face`, each
  `@pose_CELL`, the run's own pictures and the pose's extra ones), and
  each but `@orig` has its own REMOVE (`mechanic/pose-refs.js`). A REMOVE
  sends one change to `POST api/poses/CELL/refs` (`{"face": null}`,
  `{"look": null}`, `{"outline": false}`, `{"remove_pose": "R01"}`,
  `{"remove_extra": "grip"}`, `{"run_refs": false}`), and the server
  changes only the field the body names, leaving every other as kept
  (`pose_refs_change`), so a page opened before another change can't put
  back what that change took off; the page draws the pose again from the
  reply. A look taken off is kept as `false`, so a character's look
  anchor doesn't come back in its place. Two lists choose a look
  (another pose's picked result) and a face (a PNG in the run's `refs`
  folder), and `{"add_pose": "R01"}` adds one other pose's original.
  REMOVE is the one way to take a reference off: a box that adds one is
  ticked and takes no press while its reference is sent, an added pose's
  thumbnail likewise, and the two lists have no line that takes a look or
  a face off. Each list keeps what is chosen as it is chosen, which its
  blue edge and SAVES WHEN CHOSEN beside it say. The
  pose's reply lists `dangling`: each `@tag` its prompt names that the
  call doesn't send. The page says so above the references before
  GENERATE, as the prompt is typed, and stops nothing. Where the prompt
  names a reference being removed, the page asks first whether its
  sentence goes too; with `"sentence": true` the server takes each
  sentence naming it out of the pose's kept words
  (`gp_mcp::pose::without_tag`: a sentence runs from the end of the one
  before to its own full stop, `!`, `?` or line end) and the reply names
  them (`removed_sentences`, or `sentence_kept` with why not: an approved
  pose, or nothing would be left). An edit in the prompt box that hasn't
  been sent stays through these changes. The page also reads the open pose
  again when the person comes back to it (the window's focus), so a page
  left open shows what changed elsewhere. `poseReferences()` in
  `scripts/web/check-mechanic.mjs` drives all of this in a headless
  browser on a made-up run of Moss Hop, and never presses GENERATE (`just
  mechanic-page`; `--only poses` runs it alone). The owner, 2026-12-01, could not
  take `@face` or `@look` off a pose, a look cleared by hand came back
  from a page still open, and its sentence stayed in the prompt (GitHub
  issue 91).
- The approved words: an approved pose's record keeps the prompt and the
  references of the call that made its picked picture (`approved_prompt`,
  `approved_refs`, written by APPROVE from the picked candidate's line;
  UNLOCK leaves them and a later APPROVE writes them again). The pose's
  reply carries them while it is approved, with `approved_differs` (the
  two prompts compared with each run of space as one) and
  `approved_diff` (`added` and `dropped`: the sentences the record's
  prompt has and the picture's had not, and the other way round). A
  layered pose is compared by the prompt it composes now, with the
  references its next call sends, and not by the whole prompt its record
  kept from before the layers
  (`layers::tests::an_approved_layered_pose_is_compared_by_the_prompt_it_composes`;
  GitHub issue 111). For a
  pose approved before they were kept, the reply reads them from the
  picked candidate's line and writes nothing. Above the prompt box the
  page says THIS IS THE PROMPT THAT MADE THE APPROVED PICTURE, or, where
  they differ, THE APPROVED PICTURE WAS MADE WITH OTHER WORDS THAN THE
  PROMPT BELOW with each differing sentence and the whole approved prompt
  to open and copy. It refuses nothing, and the box shows the record's
  prompt as before. On 2026-12-01 fourteen approved poses of one run
  showed a prompt edited after approval (GitHub issue 95;
  `pose::tests::an_approved_pose_keeps_the_prompt_that_made_its_picture`).
- Which sentences are shared: the pose's reply carries `marks`, one for
  each sentence of its kept prompt (its record's, its character's words
  with its pose line, or its last call's), with how many of the run's
  poses that have a prompt send the same sentence (`poses` of `of`), how
  many of its character's do (`character` of `of_character`), and the
  words shown: "in all N poses", "in all of this character's (K poses)",
  "in M of N poses" or "this pose only", the first that holds. Two
  sentences are the same with each run of space as one; a character of
  one pose gets no character mark (`gp_mcp::pose::sentence_marks`). Under
  the prompt box the page lists them, closed until opened, read-only, and
  says they are of the kept prompt while the box holds words that haven't
  been sent (GitHub issue 95;
  `pose::tests::a_prompts_sentences_are_marked_by_how_many_poses_share_them`).
- The prompt box (`#pose-box`, `#pose-prompt`): a prompt is prose, so
  the box and the character's description are set in the system's
  proportional face at 16px with a line height of 1.5, at most 80
  characters wide, wrapped at words (`mechanic/screen.css`). The box is as
  tall as its text, from 6 lines to 60% of the window, where it scrolls,
  and can be dragged taller; a box the person dragged keeps their height
  until another pose opens. FULL HEIGHT (`#pose-full`) puts it over the
  pose panel's part of the window; Esc or the button brings it back, with
  the text, an unsent edit and the focus kept. Under the box a strip
  (`#pose-tags`, in the page's monospace) names each `@tag` the prompt
  names as sent or NOT SENT, and a count (`#pose-length`) gives the
  prompt's length with the limit of each ticked model ("1,518 characters ·
  gpt_image_2 takes 32,000"; seedream5.5 takes 4,000, which is what the
  service enforces: it answered a longer prompt with HTTP 400 on
  2026-12-02, when gp still said 32,000, GitHub issue 108). The limits
  are the pose's reply's `limits`,
  one for each model the editor offers, from
  `theme_runway::prompt_limit`; the page holds no number of its own. A
  model whose limit the prompt passes is unticked and disabled, with
  "over its 1,000 characters" beside it; once the prompt is short enough
  it can be ticked again, and the page doesn't tick it. All of this
  follows the words in the box as they are typed, an unsent edit too.
  Enter is a new line, and no key sends, saves or generates.
  `the_prompt_box_shows_the_whole_prompt_and_enter_sends_nothing()` in
  `scripts/web/check-mechanic.mjs` drives the box, the marks and the
  approved words in a headless browser on a made-up run and never
  presses GENERATE (GitHub issue 95;
  `server::tests::a_poses_reply_names_each_models_prompt_limit`). A model
  stays disabled for as long as the prompt is over its limit, which for
  a run whose prompts are all longer is always; the other models are
  never disabled by this.
- A look anchor: a pose that other poses take their look from (its
  character's `look`, or a pose's own `@look`) is one, and the pose's
  reply lists those poses as `anchor_of` (`gp_mcp::pose::followers`). The
  editor says so under the pose's name, with the count and the poses
  ("LOOK ANCHOR: 12 poses take their look from this"). An anchor sends
  no `@look` itself, so only its words steer its style, and each pose
  that follows it copies its next approved picture. GENERATE on an
  anchor asks first, inline, naming those poses (MAKE THE ANCHOR AGAIN
  · 1 CALL · PAID, or NO, LEAVE IT, which sends nothing); TRY ON THIS POSE and MAKE IT
  AGAIN WITH TODAY'S WORDS ask the same way. The route holds the same
  line: `POST api/poses/CELL/generate` on an anchor answers 409, keeping
  no words and making no call, unless its body has `"anchor": true`.
  UNLOCK, APPROVE and REMOVE are as for any pose, and so is every
  control of a pose no other follows. On 2026-12-01 every pose of a
  theme was made again in one run and its anchor came out in another
  style (GitHub issue 106).
- A look anchor's own picture: an anchor can't name itself as `@look`,
  so THIS POSE SENDS has a box for it, "@own (its own picked picture, to
  hold its style when it is made again)" (`#pose-own-on`,
  `pose-refs.js` `ownControl`). Ticking it sends `POST
  api/poses/CELL/refs` with `{"own": true}`, and the pose's picked
  candidate then goes with its calls as `@own`, from where the candidate
  is kept, with no copy in the run's refs folder. It is listed under
  REFERENCES SENT like any other, with its own REMOVE (`{"own":
  false}`). The route answers 409 for a pose with no picked picture, and
  the box says so in place of being ticked. The box is shown for a pose
  other poses follow and for any pose that already sends `@own`; the
  pose's reply carries `own_on` and `own_can`. A layered pose's prompt
  gains the `ref.own` part while it is sent (theme-kit.md, "Prompts in
  layers"; GitHub issue 110).
- An approved pose's recipe: under the pose's name one line, "made with
  seedream5.5, 3 references" (`#pose-recipe`, the reply's
  `approved_recipe_line`), opens all that made the approved picture as
  read-only text (`approved_recipe_text`): the model and its settings,
  each reference by content, the layers' versions, the pose's own
  parts, the figure box, the paste, the outline score, the paid call
  and gp's version. An open pose shows none, and a pose approved before
  the recipe was kept shows none until `gp theme pose recipe-fill`
  writes one (theme-kit.md, "An approved pose's recipe"; GitHub issue
  114).
- As the game draws it: beside the picked candidate at the game's size,
  the same picture cut into the figure's parts (the pose's `parts`, from
  the run's `sheets.json`; `part_size`, the board's sprite), each part
  that is another part's picture flipped drawn from that part mirrored,
  as `gp theme fit --large` cuts it (`mechanic/pose-parts.js`,
  `compose`). Under it the page says which part is which mirrored, and
  where the picture's own pixels there differ from the mirror (more than
  2% of the part), in what share: those pixels are never shown. It is
  placed as the picture beside it is (one even scale, standing on the
  bottom), which is the page's own placing and not the fit's. On
  2026-12-01 four poses approved from the whole picture had a body
  shifted at the shoulder in the game: a quarter of each mirrored part
  differed.
  A pose can also send a face: `POST api/poses/CELL/refs` with `{"face": "NAME.png"}` names a picture in the run's `refs` folder (a head cut from one of the character's approved poses), sent as `@face` with that pose's calls, for a close-up that a small whole-figure `@look` can't hold; `{"face": null}` takes it off. A pose can send other pictures of the run's own the same way, `{"extra": ["grip=hand-on-can.png"]}`: each `TAG=NAME.png` in `refs` goes with its calls as `@TAG`, for the pose's prompt to speak of (a close look at a hand on the thing it holds, which the pose's own sprites don't show).

The editor works in the run folder in the home, which is working space.
The truth for an approved pose and the decisions about it is the pose run
the theme's source keeps in the games repo,
`GAME/themes/NAME-src/pose-run/`. The catalogue, the ladder,
recipe-check and the page's own recipe check read that one
([the theme kit](theme-kit.md#where-a-poses-record-lives) has the whole
rule). A home with no run folder of the theme is made from the source
when the editor opens it, and the reply of `GET api/poses` and of
`GET api/poses/CELL` that made it has `seeded`, with what was copied. The
source keeps no picture of the original's shape, so such a home has no
`orig` and no `outline` until GENERATE draws them from your ROM or
`gp theme pose refs --write` makes them. Such a home is linked to the
source, so UNLOCK on an approved pose changes the source's record, the
one copy. For a run not linked UNLOCK changes the home's record only: the
reply has `home_only`, one sentence that names `gp theme pose move`. The page says `seeded` and UNLOCK's `home_only` in its line
of words. A prune that marks lines of candidates has `home_only` too. A
theme's name in `?look=` is checked as a game's name is before it goes
into a path.

Each pose is kept in `RUN/poses/CELL.toml` (the run folder of
`gp theme generate`, `$GP_HOME/work/theme-runs/GAME/THEME`): its prompt,
model, references, recipe, the picked candidate's sha256 and whether it is
approved (and `approved_ms`, when, with `approved_prompt` and `approved_refs`, the words and references of the call that made the picked picture). A character's words, shared by every pose of it, are its
prompt layer (`prompts/characters/NAME.toml`, "Prompts in layers" in
docs/theme-kit.md).

A new pose of a character that has an approved pose starts from that
pose's prompt (the newest approved pose among the cells of the same cast
member, pose name, or label, as the editor groups a sprite's poses), with
only the pose sentence its own: the sentence that begins "Pose and
expression", as `gp theme generate --enhance` writes it. The editor shows
that prompt for a pose with no words yet (`starts_from` in its reply). A
worker's `gp theme generate --enhance` call (an agent runs gp: `GP_CALLER`,
`AI_AGENT` or `CLAUDECODE`) sends it, and is refused, before anything is
paid and in a dry run too, when the pose's kept prompt, `--enhance-words`
or `--enhance-add` differs from the approved prompt outside the pose
sentence, each added and dropped sentence listed
(`gp_mcp::pose::worker_prompt`, `outside_slot`). The pose's record names
the approved pose it copied (`copied_from`, and `copied_sha256`, the
approved prompt's hash then; the reply's `copied_behind` says the approved
prompt has changed since). The person is never held to this: GENERATE in
the editor keeps any words, marks them theirs (`person_sha256`), and a
worker's later call sends them as they are. A pose of a kept character
record is left to that record. On 2026-12-01 workers' prompts for a
character's later poses were 0.63 to 0.71 like its approved one, dropped
the sentence that keeps the background and added lines that contradicted
each other (GitHub issue 91). A fit made
again from it gives the same picture, and an approved
pose is left out of every later round and fit. The MCP tools `pose_show`,
`pose_generate`, `pose_fit` and `pose_approve` read and write the same
record. `poseEditor()` in `scripts/web/check-mechanic.mjs` is its check,
on the arcade game the games repo's check passes, against a stand-in for
Runway's API; it prints a skip line until the panel is built (row
pose-editor).

### Prompts in layers

A theme can keep its pose prompts in layers (GitHub issue 95;
`gp_mcp::layers`): the words every pose sends (`global`), each
character's, each scene's proportions and "only" sentences, and one text
for each reference tag, with each pose keeping its own pose sentence and
additions. Such a pose's reply carries `layered`, and its prompt is
composed from those parts on every call. `mechanic/pose-layers.js` draws
all of this section; its decisions are tested by
`mechanic/pose-layers.test.mjs`. A pose without `layered` has the prompt
box described above, with nothing changed.

The composed view (`#pose-layers`, `#pose-bands`) stands in place of the
prompt box. It shows the prompt as bands in the order sent, each with its
layer at the left edge and how many poses use it: "GLOBAL · 25 poses",
"BAKER · 3 poses", "@LOOK · sent · 12 poses", "SCENE yard · only · 3
poses". THIS POSE has two boxes, the pose sentence (`#pose-own-pose`) and
its additions (`#pose-own-extra`), which grow with their text and keep
words that haven't been sent through every render and reread. The length
count, the strip of tags, the dangling flag, the models over their limit
and COPY PROMPT all read the composed text with the words typed in those
two boxes. GENERATE sends `{pose, extra, models}`. Two selects name the
pose's character and scene (`POST api/poses/CELL/own` with `{character}`
or `{scene}`).

A shared band is read-only and offers three things. EDIT FOR ALL n opens
the layer editor. CHANGE FOR THIS POSE ONLY opens a box holding the shared
words; KEEP FOR THIS POSE ONLY saves them as the pose's own
(`own` with `{replace: {SLOT: text}}`), the band then reads THIS POSE'S
OWN WORDS, and USE THE SHARED WORDS AGAIN takes them off. LEAVE OUT FOR
THIS POSE drops the part from this pose's prompt (`{off: [SLOT]}`). Under
the bands the page lists the shared parts this pose doesn't send
(`#pose-left-out`): one left out has PUT BACK, and a reference's text
whose picture isn't sent says so. An approved pose's bands, boxes and
selects are read-only.

Each band is shut to one line until someone wants to read it (issue 115,
landing 4; the owner 2026-12-02: the prompts take a lot of room and can
be collapsed until then). The line (`details.band-fold > summary`,
drawn by `fold`, its words from `bandLine`) has the band's name with its
count of poses, a mark where one applies, and the band's first words cut
with an ellipsis. The marks: OLDER WORDS on an approved pose's band whose
layer changed since, DRAFT where the layer has a kept draft, REPLACED FOR
THIS POSE where the pose has its own wording. A press on the line opens
the band as it was before, with its buttons, and another shuts it; no
request is made. THIS POSE's two boxes are open when they hold words and
shut when empty. The parts the pose doesn't send are one line too
(`#pose-left-out-fold`), with a mark for each: "@LOOK NOT SENT", "BAKER
LEFT OUT" (`leftOutLine`).

Above the bands (`#pose-bands-head`): the whole prompt's length against
the ticked model's limit (`#pose-bands-length`), SHOW WHOLE PROMPT
(`#pose-whole-open`, which shows the composed prompt read-only in
`#pose-whole`), OPEN ALL (`#pose-bands-all`) and SHUT ALL
(`#pose-bands-none`). Which bands were opened is kept for the tab's
session, for layered poses as a kind and not for each pose
(`sessionStorage`, `gp-pose-folds:layered`; `bandOpen`, `remembered`),
and nothing of it is written on the server. A pose that keeps a whole
prompt has its box behind one such line too (`#pose-box-fold`: THE WHOLE
PROMPT · N characters, and its first words; kind `whole`). With the
bands shut, REFERENCES SENT and the controls that add a reference are in
the window at 1440x900 with nothing scrolled; the references' pictures
are 96px tall for that.

What the game draws itself is one of the shared bands (GitHub issue
110). A theme that keeps words for it (`game_draws`, with `{thing}` where
a name goes) lists the part under the bands for a pose that names no
thing: "WHAT THE GAME DRAWS ITSELF: not sent, because this pose names no
such thing", with a small field for the name (`#pose-own-thing`), SET and
EDIT FOR ALL. SET posts `own` with `{game_draws: "tray"}`, and the band
then stands right after the pose sentence, labelled "WHAT THE GAME DRAWS
ITSELF · this pose's: tray · 1 pose", with the same three things as any
shared band and the field to rename the thing. An empty name takes the
band out again. In PROMPTS the layer has its row whether or not any pose
uses it yet.

The layer editor (`#layer-editor`) is the same from a band and from
PROMPTS. It holds the layer's words in a box, the poses that use the
layer as thumbnails with a count ("25 poses, 24 approved"), the words
that change against the saved text as they are typed, and what saving
does: "Saving changes the next call of 1 open pose. 24 approved poses
keep their pictures and will be marked as made with older words." SAVE
FOR ALL n posts `api/poses/prompts/save` with `{key, text}` and makes no
call. Opened from a pose it also has TRY ON THIS POSE, which keeps the
words as the layer's draft (`prompts/draft`) and makes that one pose with
them (`generate` with `try: KEY`, a paid call for each model ticked);
KEEP FOR THIS POSE ONLY, which makes the draft the pose's own words
(`CELL/keep-draft`); and DROP THE DRAFT, which drops the draft. A draft changes
no pose's composed prompt. The band of the pose it was tried on says
"DRAFT of GLOBAL, not saved: tried on this pose only" with a button that
opens it.
Closing the editor with words that aren't saved asks in the page (KEEP
EDITING, DROP MY CHANGES).

HISTORY in the editor lists the layer's versions newest first, each with
its date, who saved it and how many approved pictures it made. RESTORE on
an older one saves its words again as a new version; nothing is removed.

PROMPTS (`#prompts-open`, beside POSES; in the workspace at `&prompts=1`,
in place of the poses) lists every layer with its
used-by count and EDIT, the approved poses made with older words than the
layer now holds as thumbnails that open the pose, and the poses that keep
a whole prompt of their own. A layer's count is of the poses whose
composed prompt holds its words (`used_by`). A reference's text goes only
with its reference, so its count is of the poses that send it, and the
row adds how many more would hold the text with the reference sent
(`would_use`): "4 poses, 3 approved; 32 more poses would with the
reference sent". A band's count in the composed view is the same number.
Until 2026-12-02 a reference's text counted every pose that had not left
it out, 36 for a face text four prompts held (GitHub issue 111;
`layers::tests::a_reference_text_is_used_by_the_poses_that_send_the_reference`).
For a theme with no layers it says so and
names `gp theme prompts plan`, which reports what would lift to which
layer and writes nothing.

An approved pose keeps the prompt that made its picture. When a layer it
uses has changed since, the pose says OLDER WORDS with the layers' names
(`#pose-older`), shows on demand the sentences its picture's prompt had
and today's prompt has, and offers REGENERATE... (`#pose-older-again`),
which opens [the remake panel](#the-remake-panel) on that pose alone, as
REGENERATE... in its bar does: the new picture beside the approved one,
which stays approved until another is (GitHub issue 179). Nothing is
sent until the panel's paid button is pressed.

`posePromptLayers()` in `scripts/web/check-mechanic.mjs` drives the
bands, the layer editor, a draft, the per-pose words and left-out parts,
the older-words mark, the history and PROMPTS in a headless browser on a
made-up run. TRY ON THIS POSE is pressed once there, and a stand-in in
the check answers its request to the generate route, so nothing paid
goes out. Not driven there: REGENERATE..., KEEP FOR THIS POSE ONLY and
the question on leaving with unsaved words.

### The run's recipe check, prune and remake

Three flows of a theme's run have routes; the remake has its control in
[the remake panel](#the-remake-panel), the recipe check and the prune
none on the page so far (GitHub issue 115). All take the theme as `?look=THEME` like the
other pose routes, answer JSON, and answer 404 for a theme with no run.

`GET api/poses/recipe-check` is `gp theme pose recipe-check` for a page:
`poses`, one for each approved pose with `cell`, `state` (`complete` or
`incomplete`), `recipe` (whether its record has one), `unknown` (the
fields that say unknown) and `missing` (each picture the recipe names
that the run no longer has, in words); the counts `approved`, `complete`,
`with_unknown` and `with_missing`; `all_complete`; and `text`, the
command's own lines. It reads only.

`GET api/poses/prune?keep=N` is `gp theme pose prune` without `--write`
(`keep` 0 when left out): `goes` (each older candidate whose picture
would go, with `cell`, `sha256`, `round` and `bytes`), `bytes` (their
sum), `in_use` (each older candidate that stays, with `why`), `approved`
(how many approved poses were looked at), `written` (false), `keep` and
`text`. `POST api/poses/prune` with `{"keep": N, "expect_bytes": B}`
removes those pictures as `--write` does, and only when the list as it
stands at that moment still sums to `B`, the bytes the person was shown.
When it does not (a pose was approved, a look changed, another `keep`),
it answers 409 with the list as it is now and an `error`, and removes
nothing; without `expect_bytes` it answers 400. The list and the
removal happen under one lock of the page server, so two such POSTs
cannot take pictures between each other's list and write; a `gp theme
pose prune --write` run in a terminal at that moment is not held by it.

`POST api/poses/remake` makes poses again beside what they have, to
compare. Its body names the poses, `{"cells": ["R01", "R02"]}` or
`{"character": NAME}` (every pose whose record names that character),
and may give `"models": [...]` (the editor's models; left out, the run's
own) and `"each": N` (1 to 4 rounds, default 1). For each pose it makes
one call a model and a round with the words and references the pose
keeps now, the call GENERATE would make, and writes none of the pose's
words. An approved pose is not unlocked: its record is not written, the
new picture is one more candidate beside the approved one, and when the
pose's calls end its approved picture is pasted back into its cell of
the run's sheet, which each call's result had taken. It is paid, and it
follows GENERATE's rules: 409 with nothing started while any named pose
is being made, in the moment gp serve moves onto a new build, when the
run has no enhance options, and for a look anchor with no picked picture
unless the body has `"anchor": true` (an anchor with a picked picture
changes nothing for the poses that follow it). A pose's calls go one
after another, and at most 4 poses of a remake are being made at a time
(`REMAKE_AT_ONCE` in the page server); the rest are `waiting`, taken in
the order given. The editor's own GENERATE has no such limit. From the
remake's start to a pose's end that pose counts as being made, waiting
or not, so its own GENERATE is refused and gp serve stays on its build. It answers at once with the remake: `id`, `state` (`making`, then
`done`), `calls` (the paid calls it started) and `poses`.

`GET api/poses/remake/ID` gives the remake as it stands. Each pose has
`cell`, `state` (`waiting`, `making`, `made`, or `failed` with `why`
when any of its calls failed), `approved` (the candidate that was
approved when the remake started: `sha256`, `outline`, `round`, `model`;
null for an open pose), `new` (the newest candidate the remake added,
the same four fields) and `calls`, each with its `model`, `state`, `why`
and `new`. A page draws `api/poses/CELL/SHA.png` of `approved` beside
that of `new`. The remake is kept as `RUN/remakes/ID.json`, so it can be
read after gp serve starts again; a pose it had not finished then reads
as failed.

## Shared looks

`mechanic/ui.css` holds the looks every page builds from (GitHub issue
115, landing 1). Each page links it before its own stylesheet: the screen
page before `screen.css`, the first screen, the watch page and the
refinement view before `style.css`. The servers serve it beside those
files (`/ui.css`, gp serve's `/start/ui.css` and `/mechanic/GAME/ui.css`).
A page's own stylesheet says where things stand and how large they are;
it names no colour of its own.

The tokens, in `:root`:

- The colours by name: `--bg`, `--panel`, `--rule`, `--muted`, `--fg`,
  `--line`, `--accent`, `--gold`, `--warn`, `--rec`, `--bad`, `--ok`,
  `--pick` (what is picked) and `--key` (the ground behind a picture with
  see-through parts), and five grounds (`--ask-ground`, `--ask-ground-2`,
  `--halt-ground`, `--add-ground`, `--drop-ground`). The `--nes-NN` names
  the older rules use stand for the same colours.
- One grey scale, `--grey-0` (black) to `--grey-6` (white).
- Spaces `--s1` to `--s4` (4, 8, 12, 16px), font sizes `--f-xs` to `--f-xl`
  (11, 12, 13, 15, 22px), the faces `--mono` and `--prose`.
- The three heights of a thing to press: `--h-s` 22px, `--h-m` 28px,
  `--h-l` 44px.

The parts, each a class:

| Class | What |
|---|---|
| `.btn` | A button: white outline on black, 28px tall |
| `.btn.primary` | The next step: gold, filled |
| `.btn.paid` | It spends money: a gold outline around what it does, and PAID in a filled gold tab at its right end. A button has it exactly when its label holds PAID |
| `.btn.danger` | It stops or drops something: red |
| `.btn.quiet` | It can wait: muted |
| `.btn.link` | It goes somewhere: underlined words, no box |
| `.btn.s`, `.btn.l` | 22px, only inside a dense list or a band; 44px, a card's answers |
| `.btn[aria-pressed="true"]`, `.btn.toggle.on`, `.seg .btn.on` | A button that stays pressed, inverted; `.seg` joins a row of them |
| `.tile`, `.tile.on`, `.tile.ok`, `.tile.locked` | A picture to press with its words under it (a sprite, a pose, a candidate, a choice); the picked one; an approved one; one that takes no press (a locked pose's candidate) |
| `.card`, `.card.ask`, `.card.done`, `.card.info`, `.card.halt` | A box that asks or tells, in its tone |
| `.row` | A compact card in a list |
| `.panel`, `.panel.box`, `.panel-head`, `.panel-body` | A region of the page; with an outline; its head; its body, which scrolls on its own |
| `.band`, `.band.own`, `.band.plain` | A label at the left edge with its words beside it, under a rule; this pose's own; one with no label column |
| `.tag`, `.tag.ok`, `.tag.warn`, `.tag.ask`, `.tag.work` | One or two words in a thin outline, in a tone |
| `.field`, `.field.quiet`, `.field.prose` | Where a person types or chooses; with a muted edge; prose at 16px. A read-only one has a dashed muted edge and the default cursor |
| `select.sends` | A list that keeps or sends what is chosen as it is chosen: a blue edge, with a `.tag.work` beside it that says so (SAVES WHEN CHOSEN) |
| `.ask`, `.ask.line`, `.ask.line.strong` | A question in the page with its buttons, in the warn tone; as a line with only the left edge; bold |

Every disabled button, select and input is dimmed to opacity 0.45 with
the default cursor.

### Words and warnings

Landing 2 of issue 115 changed labels and added warnings, and moved
nothing.

A button that spends money says what it does, how many paid calls it
makes and PAID, in one form: GENERATE · 2 CALLS · PAID. The count is the
number of models ticked and follows the ticks (`pose-refs.js`,
`paidLabel`; `pose-editor.js`, `paidCounts`, over every button with
`data-paid`). GENERATE, TRY ON THIS POSE and MAKE THE ANCHOR AGAIN
count. `labelInto` writes such a label as what it
does and the tab.

One word stands for one action:

| Was | Is | Where | Why |
|---|---|---|---|
| GENERATE | GENERATE · N CALLS · PAID | the pose editor | it spends money |
| TRY ON THIS POSE (PAID) | TRY ON THIS POSE · N CALLS · PAID | the layer editor | one form for a paid label |
| MAKE THE ANCHOR AGAIN (PAID) | MAKE THE ANCHOR AGAIN · N CALLS · PAID | the anchor's ask | the same |
| MAKE IT AGAIN WITH TODAY'S WORDS, UNLOCK AND GENERATE, REMAKE... | REGENERATE... | an approved pose made with older words, and a pose's bar | one way to make a picture again, beside the old one (GitHub issue 179) |
| YES | YES, PAY COST · PAID | a paid-pictures card | the yes says what it pays |
| LAND IT | MAKE ITS CARD | a quest-log row marked iterating | it makes the card; the card's YES, LAND IT lands |
| MORE, LESS | SHOW ALL, SHOW LESS | a long sentence in a row or a turn | MORE is a card's detail only |
| LOOK AT IT: CLIP N | SHOW CLIP N | a clip a turn of the talk names | LOOK AT IT sets up a row's or a card's judged clip |
| SEND: KEEP IT AND FIX THIS | ANSWER: KEEP IT AND FIX THIS | a card's words box | SEND is words to an agent's talk, which answers no card |
| ANSWER | SEND | the box beside a row's question | the same |
| NO, A DUPLICATE OF... (sent when chosen) | A DUPLICATE OF... and ANSWER: NO, A DUPLICATE | a card's MORE | choosing no longer answers |
| CANCEL | NO, LEAVE IT | the asks before a removal, an anchor's GENERATE, an older pose's remake and a step's objection | declining an ask |
| CANCEL | DROP MY CHANGES | the box that words a part for one pose | it drops typed words, as the layer editor's does |
| DISCARD | DROP THE DRAFT | the layer editor | it drops the kept draft, which DROP MY CHANGES does not |
| KEEP THESE WORDS FOR THIS POSE ONLY | KEEP FOR THIS POSE ONLY | the same box | one label where a pose takes its own words |
| EDIT | EDIT FOR ALL N | the PROMPTS list | the band's label for the same editor |

CLOSE THE BOX keeps its label: it closes a card's words box and keeps the
words. CLOSE closes the layer editor and asks first when words are typed.

Every button has a title that says what it does and what it changes,
"No call is made" among them where that is so. A locked pose's candidates
take no click and no key (`.tile.locked`), and its read-only prompt box
has the dashed edge.

The rules a change to a page keeps:

- A button is a `.btn` of at most one kind at one of the three sizes, or
  a `.tile`. `pose-refs.js`'s `buttonClass(label, kind, size)` gives the
  classes for a button made in a script, and makes a label that holds
  PAID the paid kind whatever was asked for.
- A colour is one of the names above, never a number: `mechanic/ui.css`
  is the one file under `mechanic/` that writes a hex colour or a colour
  function. What a script draws on a canvas reads the name from the page
  (`screen.js`, `colour`).
- A script writes a style only for a size or a place it works out (a
  canvas at the pose's size, the figure box's rectangle, a box as tall as
  its text); a look is a class.

`node --test mechanic/ui.test.mjs` reads the files for the second and
third rule and for the tokens and classes; `scripts/web/check-mechanic.mjs`
(`sharedLooks`) reads the first in the browser, on the screen page with a
card, the loop's page, an open pose, the layer editor and the PROMPTS
list, with every button's title, a paid label's filled tab, every disabled button's opacity and cursor and, inside the
pose editor and PROMPTS, that no style attribute holds a colour or a
border.

Not yet on the shared parts: the first screen's step heads (a button
that folds its step) and the headings. The pose workspace's three panels
scroll on their own (`.panel-body`); the screen page's and the loop's
page's do not yet.

## Routes

| Route | What |
|---|---|
| `GET /start/`, `/start/FILE` | The first screen and its files |
| `GET /api/journeys` | The games, the templates, every copy with its step, and the copy opened last |
| `POST /api/journeys/start` | `{journey: "theme", game, game_kind?, title, style}` or `{journey: "new", template, name}`: makes the copy |
| `GET /api/journeys/KIND/NAME` | A copy's answer (steps, whose turn), its buttons' last runs and its pictures |
| `POST /api/journeys/KIND/NAME/set` | `{style}`, or `{step, done}` for a step only the person finishes |
| `GET`, `POST /api/journeys/KIND/NAME/do/WHICH` | A button's last run, or starts it: `look-check`, `look-play`, `shots`; `build`, `render`, `verify`, `undo`. `verify` (CHECK THE STAGE) runs `gp level verify` on the copy's stage, a girder or tile stage alike (Moss Hop's is one); when it refused a stage, the page says what the tools said and keeps the button, so a later gp can check it |
| `GET /api/journeys/theme/NAME/look/...` | The theme's game as SEE IT IN THE GAME serves it, passed through for PLAY's frame: the public page's headers let only its own origin hold it in a frame |
| `GET /api/journeys/KIND/NAME/file/...` | `stage.png`, `shots/...`, and `play/...` (the new game built to play) |
| `GET /api/clips/N.rebuild.json` | A session clip's review on the model, for the screen page's strip: each compared frame's original frame, whether the mapped state agrees there and the measures that differ with both values, played on the ROM set chosen on the page |
| `GET /api/rebuild/scores` | No score: gp serve's background store has the scores, and `gp progress --next` reads them |
| `GET /api/rebuild/status`, `/profiles`, `POST /build`, `/start`, `GET /rebuild/*` | The rebuild played live |
| `POST /api/clips/stage` | Whether a clip spans a stage |
| `GET /api/sealed`, `/api/sealed/ID.log` | The sealed runs, for the person alone |
| `GET /api/clips/N.measure.json` | A clip's measurements, once `gp mechanic contacts` writes them |
| `GET /api/live` | The demo as it plays |
| `GET /screen.html`, `/screen.js`, `/screen.css`, `/ui.css` | [The screen](#the-screen) and the [shared looks](#shared-looks); with `?page=loop` the loop's page, with `?page=poses&look=THEME[&pose=CELL][&prompts=1]` [the pose workspace](#the-pose-workspace), with `?page=pending&look=THEME` [the pending page](#the-pending-page) (`/pending.js`), and with `&remake=new` or `&remake=ID` [its remake panel](#the-remake-panel); `/pose-remake.js` is that panel's module. The query is the page's own: the server reads none of it |
| `GET /api/poses?look=THEME` | The theme's poses for the workspace's rail: each with its cell, slot, label, pose, sheet, `approved`, `candidates` (how many), `making` (this server is making it now), `record` (the run keeps a record of it, so the rail lists it with its character) and, for a pose whose record keeps a keep decision, `kept` (`stands` or `fallen`: [a kept pose](#a-kept-pose-and-what-is-built-from-it)); and `run_model`, the model the run's poses are made on, which a pose's own reply carries too. For [the remake panel](#the-remake-panel) each pose has `made_with` (the model of its approved recipe, else of its picked candidate, else of its last) and `anchor_of` (the poses that take their look from it), and the list has `credits`, what the run's newest picture of each model cost |
| `GET /api/screen`, `POST /api/screen` | The agent's last ask for the screen, what the page shows and each theme's stamp of what the screen draws; the page's report of what it shows |
| `GET /api/screen/clip?n=N&mechanic=M` | A clip's start and length, for the screen to play it |
| `GET /api/screen/work-clip?id=ID` | A corpus clip's play from power-on, its start and length, for the screen to follow a refine on it |
| `GET /api/screen/sprite-runs?id=ID` | A corpus clip's sprite runs (SPRITE RUNS): `scanning` while `gp picture --sprites` scans it off the page's thread, then each run's frames, sprites and missing boxes, kept by the clip and the model's version |
| `GET /api/poses/recipe-check?look=THEME` | Each approved pose's recipe: complete, its unknown fields, or the pictures the run no longer has, with counts ([above](#the-runs-recipe-check-prune-and-remake)) |
| `GET /api/poses/prune?look=THEME&keep=N`, `POST /api/poses/prune?look=THEME` | The old candidates a prune would take, and `{keep, expect_bytes}` to take them, refused with 409 when the list no longer sums to `expect_bytes` |
| `POST /api/poses/remake?look=THEME`, `GET /api/poses/remake/ID?look=THEME` | `{character}` or `{cells}`, `models`, `each`: makes each pose again beside its approved or picked picture (paid), and the remake's state for each pose |
| `GET /api/elements?look=THEME` | The theme's element records for the rail ([above](#room-pieces-and-other-pictures)): each with its `id`, `class`, `kind` (`prompt`, `derived`, `drawn`, `script`, `adopted`), `regenerable`, `outputs` (each `file`, `size`, `there` and `room_piece`), `approved`, `kept`, `candidates` (how many) and `making`; `unread` names each record that can't be read |
| `GET /api/elements/ID?look=THEME` | One element: the list's fields, `note`, `why_not` (the line for a record no model made), `steps`, `problems`, each output with `sha256`, `feeds`, `shown_with`, `missing` and `placed` (its `stage_piece` name and size and the room rules that name it), `making`, and for a prompt record `prompt` (`words` and where they are kept, `own`, `whole`, `composed`, `parts`, `model`, `ratio`, `quality`, `credits`, `plan_problems`, `references` each with `tag`, `from`, `sha256` and `there`) and `candidates` oldest first (`round`, `model`, `credits`, `sha256`, `kept`: its picture is still there, `approved`, `outputs`, `not_built`, `fit`) |
| `GET /api/elements/ID/shipped.png`, `/SHA.png`, `/built/SHA.png`, `/ref/TAG`, `/in-place.png` (`?look=THEME`) | An output as the theme ships it (`&output=FILE`, default the first); a candidate as the model made it; a candidate's output as the record's steps built it; a reference's picture; and an output in place, the theme's beside `&candidate=SHA` |
| `POST /api/elements/ID/generate?look=THEME` | `{words, models, count}`: keeps the words as the record's own and runs `gp theme element generate --yes` (paid) in the background. 404 for an unknown id; 409 for a record no model made, empty words, an element being made, or a plan with problems |
| `POST /api/elements/ID/nudge?look=THEME` | `{sha256, by: [DX, DY], scale}`: `gp theme element nudge --write`, the whole nudge kept on the candidate's line and its outputs built again; the reply is the element's. 400 with no candidate named, 409 for a scale or move out of range |
| `POST /api/elements/ID/upload?look=THEME` | `{png: BASE64, name}`: `gp theme picture upload --write`, a candidate built by the record's steps with no call; the reply is the element's |
| `POST /api/poses/CELL/nudge?look=THEME` | `{sha256, by: [DX, DY], scale}` in the candidate picture's pixels: `gp theme picture nudge --write`, a new candidate (origin `nudge`); the reply is the pose's with `hand` |
| `POST /api/poses/CELL/upload?look=THEME` | `{png: BASE64, name}`: `gp theme picture upload --write`, a new candidate (origin `uploaded`) |
| `POST /api/poses/CELL/pixel-edit?look=THEME` | `{sha256, editor}`: `gp theme picture edit --open`, the folder in `hand.dir` |
| `POST /api/poses/CELL/pixel-back?look=THEME` | `{dir}`, a folder under `$GP_HOME/work/picture-edits`: `gp theme picture edited --write`, a new candidate (origin `edited`) |
| `POST /api/poses/CELL/marks?look=THEME` | `{sha256, marks: [{at: [X, Y]} or {box: [X, Y, W, H]}, with note], words}` or `{clear: true}`: `gp theme picture mark --write`; the pose's reply has the open request as `mark_request` |
| `POST /api/elements/ID/approve?look=THEME` | `{sha256}` (default the newest built): `gp theme element approve --write`, written into the games checkout; the reply has `landed` and `card: null`. 409 with no candidate. The pending page adds `"by": "page"` and `seen_approved`: 409 with nothing changed for a picture that is no candidate, can't be built, is approved already, or an element approved meanwhile with another; a press that goes through is kept as a `RUN/verdicts.jsonl` line naming the element (`verdict` in the reply) |
| `GET /api/pending?look=THEME` | [The pending page](#the-pending-page)'s list: `gp theme pending`'s JSON (`counts`; `groups`, the newest first, each with `kind`, `name`, `bank`, `newest_ms`, `poses`, `elements` and `approved`, the character's approved cells), with each pose's `original` and `game_size`, each item's `picture` and `cut` (`figure`, `pockets`, `pocket_share`, `ground_left`, `large`, and the cut's `picture` when large), the approved picture's address, each element item's `built`, each element's `approve` route, each group's `context` (each approved pose's cell and `thumb.png`), each pose's `approve` route, each pose's `rounds` when it has more than one (the newest first, each with `picture`, `model`, `credits`, `prompt`, its `lines` marked against the round before, `approved` and `sent_back`), the owner's verdicts (an item's `sent_back` and `approved_said`, a pose's `sent_back_before`, each group's `judged` with each one's `picture`, `entered` and `landed`, the counts' `sent_back` and `approved_not_landed`, and `verdicts`, what the agent acts on). Reads only |
| `GET /api/pending/cut/CELL/SHA.png?look=THEME` | What an approval's paste would cut from a candidate: the figure on grey with the pixels cleared inside it in yellow |
| `GET /api/pending/clip/CELL/SHA?look=THEME` | A clip's candidate as the page plays it: its `pictures`, each with its address (`.../K.png`) and the game `frames` it is shown for, `clear`, `size`, the `still`, the `recipe` and the `videos` (`.../video.mp4`, `.../driver.mp4`, where the run keeps them) |
| `POST /api/pending/keep-approved?look=THEME` | KEEP: `{"cell" or "element", "sha256s", "seen_approved", "words"}`, the owner keeps what is approved and turns down those rounds made since: a `[[turned_down]]` table in the record and a `kept_approved` line of `RUN/verdicts.jsonl` with `by: "page"`; refused with nothing written when the approved picture is not `seen_approved`, a round named no longer waits, or nothing is named. Approves nothing |
| `POST /api/pending/sent-back?look=THEME` | `{"cell" or "element", "sha256s", "words"}`: a send-back of those candidates with the owner's words, a line of `RUN/verdicts.jsonl` with `by: "page"`; refused with no words or a picture that is no candidate. No call is made. SEND BACK on the pending page and in the pose workspace post to it |
| `GET /api/paths/SHA` | A stored path's log, for PLAY FROM HERE |
| `POST /api/video/piece?name=NAME&at=BYTES[&type=TYPE]`, `POST /api/video/done` | [A video of your play](#a-video-of-your-play): a piece of the recording written at `at`, the file's length so far (409 for a piece sent again or out of order, or a name used already; 400 for a name that isn't small letters, digits, `-` and `_`); and its end, `{name, type, frames, about}`, which writes the file again with its length and `NAME.frames` and `NAME.json` beside it, answering `{path, bytes, seconds}` (404 for no such recording) |
| `POST /api/report` | [Point and tell](#point-and-tell)'s REPORT IT: `{words, choice, box, under, view, side, pictures, frame, model_frame}` and the frame's way back (`path`, `start`, `inputs` as `api/clips` takes them; `clip`; or `model_frames`). Writes the report into the games checkout and files its row; answers `{report, n, row, asset, link}`. 400 with no words and no choice or no box, 404 with no games checkout |
| `POST /api/confirm` | `{mechanic}`: CONFIRM, the owner's yes to a row's look in the game's own pictures, which gp serve's runner locks |

## The controls' timing

The screen keeps every change of the keys and the gamepad with the time it happened, and each game frame reads the buttons at its own time. Before, the page read the controls once for each game frame it stepped, at whatever moment the browser ran the step. A late browser frame steps up to four game frames at once, and all four read the same buttons, so a short press counted as four frames or a release was seen four frames late. A press and release between two steps was never seen. The gamepad, which a page can only poll, was read no oftener than the screen was drawn.

Since 2026-11-25 the screen page reads them through the same code as the public page: `controls.js` on `gp_controls.wasm` ([docs/controls.md](controls.md)), which the page's server serves beside the screen (`scripts/web/build-play.sh` builds the module beside the player). The older mechanic page did too, with the settings this box keeps, until it was removed. A gamepad on the NES layout is the shell's table, as on the public page: A on the bottom button, B on the left and the right; before, the screen had A on the bottom and the right and B on the left and the top.

A game still reads its controls once a frame, as the machine did: at 30 frames a second a pull of 150 ms is 4 frames or 5 by where it starts. That is the original's own timing and stays.

CONTROLS' TIMING under the screens has these settings, kept in the browser, since controllers differ (GAME SPEED, how fast the game runs as you play it, is the screen's own; the others go to the module, which keeps each inside its range):

| Setting | What it does | Default |
|---|---|---|
| HOLD ASSIST | How long a press is held on after you let go. A pull that fell a little short of what the game asks then counts. 0 is the original's timing | 0 ms |
| READ AHEAD | How far past a game frame's own time its reading may look, never past now. More answers sooner | 8 ms |
| GAMEPAD READ EVERY | How often the gamepad is polled | 4 ms |

The box says how the last press was read: the ms it was held and the frames that read it, which the module counts (`gp_controls_last_ms`, `gp_controls_last_frames`). `?assist=`, `?lead=`, `?poll=`, `?stick=` and `?speed=` in the page's address set them for one visit. `cargo test -p gp-controls` checks the rules.

Not done yet: the editor's free play (`editor/src/FreePlay.tsx`, `Scenarios.tsx`) and the public page's player (`scripts/web/page/preview.js`) still read the controls once a step.
