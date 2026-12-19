//! `gp mechanic`: one mechanic of one game, worked on by a person and their
//! agent. The person plays the game in the browser, records short clips of
//! the mechanic with a note each and hands them off; the agent reads the
//! session with `gp mechanic show`, answers with `gp mechanic say`, and asks
//! for the next clip.
//!
//! A session is a folder, `$GP_HOME/mechanics/GAME/MECHANIC/`:
//!
//! | File | What it holds |
//! |---|---|
//! | `session.toml` | The game, the mechanic, the person's words about it, and the ROM's SHA-256 |
//! | `clips/NNN.log` | A clip's own inputs (or, written the old way, its input log from power-on) |
//! | `clips/NNN.toml` | Its path and start frame, its frames, the state hash there, who made it and the note |
//! | `talk.ndjson` | The conversation, one line a turn: who, the words, the clips it hands off |
//! | `busy.json` | What the agent said it is doing, until its next turn |
//! | `watch/` | What the agent is doing, for the page's watch panel: its log, pins and problem table ([`watch`]) |
//!
//! Beside the sessions, `$GP_HOME/mechanics/GAME/queue.json` is the game's
//! quest log (seeded by `gp game new` from [`CHECKLISTS`]) and `current`
//! names the mechanic open in the page. Paths, the plays clips start from,
//! are kept once under `$GP_HOME/work/paths/` ([`paths`]).
//!
//! Clips are recipes, never pictures: anyone with the ROM plays them again.
//! `gp mechanic start` serves the page (`mechanic/` in the repo) on this
//! machine only, with the player module and the ROM ([`server`]). An arcade
//! game's logs, paths and clips are arcade input logs (`gp-arcade-input 0`,
//! the MAME oracle's spelling, read by the same `InputLog`), and their
//! starts are replayed on gp-arcade ([`paths::original_at`]).
//!
//! Ported from game-printer's mechanic.rs: the core loop, `probe`
//! ([`probe`], the game's probes.toml), the page's three tabs (the rebuild
//! reviewed beside the original and played live, [`live`]), the store of
//! sealed runs the page writes, and the decision model at the controller
//! ([`demo`]). `video`, `contacts`, `compare` and `clip-save` are
//! [`evidence`]. The corpus import is `gp corpus import`
//! (crate::corpus_import), and sealed runs are scored by `gp sealed`
//! (crate::sealed).

use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use serde::Deserialize;
use serde_json::{Value, json};

pub(crate) mod approve_card;
pub(crate) mod archive;
pub(crate) mod ask_look;
mod autoplay;
pub(crate) mod blocker;
mod demo;
pub(crate) mod detect;
pub(crate) mod elements;
mod evidence;
pub(crate) use gp_cli_kit::mechanic_http as http;
mod import;
pub(crate) mod live;
#[cfg(test)]
mod page_files;
pub(crate) mod paths;
pub(crate) mod pending;
pub(crate) mod play_report;
mod play_video;
pub(crate) mod probe;
pub(crate) mod propose;
pub(crate) mod review;
pub(crate) mod row_asks;
pub(crate) mod scores;
pub(crate) mod server;
pub(crate) mod session;
pub(crate) mod sprite_runs;
pub(crate) mod triage;
pub(crate) mod waits;
pub(crate) mod watch;
pub(crate) mod watch_page;

use crate::Outcome;
pub(crate) use session::name_ok;
#[cfg(test)]
use session::write_queue;
use session::{Session, current, queue_file, read_queue, show_text, update_queue};

#[derive(Subcommand)]
pub enum MechanicCmd {
    /// Open a mechanic's session and serve its page on 127.0.0.1: the game
    /// to play, record clips of the mechanic in and hand them to your agent.
    /// Makes the session if it is new. Runs until stopped.
    Start {
        /// The game, as its package folder in the games checkout is named.
        game: String,
        /// The mechanic, one word or a few with dashes (jump). By default the
        /// one open last, else the first quest log row not done.
        mechanic: Option<String>,
        /// What the mechanic is, in your words, for a new session.
        #[arg(long)]
        prompt: Option<String>,
        /// gp serve's port (7710; started when none answers there); with
        /// --own-server, the page's own port (0 picks a free one; 7712 by
        /// default).
        #[arg(long)]
        port: Option<u16>,
        /// Serve the page on a server of its own, as before gp serve took
        /// it in, rather than as a tab of gp serve's page.
        #[arg(long)]
        own_server: bool,
        /// The games checkout (default: $GP_GAMES_DIR, else a `games` folder
        /// at or beside the current folder or one above it)
        #[arg(long)]
        games: Option<PathBuf>,
        /// The game's built module (`gp game build`), for reviewing clips on
        /// the model (default: $GP_HOME/work/modules/GAME.wasm if it's there)
        #[arg(long)]
        module: Option<PathBuf>,
        /// The ROM set to play, for a game with several in its roms.toml:
        /// its id (such as `game-rev-b`) or a file of it. Kept for the game, as the
        /// page's set picker keeps it (default: the set chosen last, else
        /// the package's scored set).
        #[arg(long)]
        rom: Option<String>,
        /// Stay on this build. By default the server restarts into
        /// $GP_HOME/bin/gp when a new one is published (by `gp self
        /// publish`), between requests, on the same port and mechanic.
        #[arg(long)]
        no_follow: bool,
    },
    /// The watch panel on a page of its own, on 127.0.0.1: what your agent is
    /// doing (its log, pins and problem table) and a box for your notes, for
    /// work with no game to play in the mechanic page, such as a new
    /// platform's emulator. Makes the session if it is new. Needs no ROM.
    /// Runs until stopped.
    Watch {
        /// A name for the work's game (its folder's name).
        game: String,
        /// What is being worked on (emulator).
        topic: String,
        /// What the work is, in your words, for a new session.
        #[arg(long)]
        prompt: Option<String>,
        /// The editor's port (`gp serve`, started when none answers there);
        /// with --own-server, the panel's own port (0 picks a free one).
        #[arg(long)]
        port: Option<u16>,
        /// Serve the panel on a server of its own rather than in the editor.
        #[arg(long)]
        own_server: bool,
    },
    /// Say what you're doing while it's your turn ("measuring the jump"):
    /// the person's page shows it until your next turn.
    Busy {
        game: String,
        mechanic: String,
        text: String,
    },
    /// Add a line to the log the person watches beside the game: what you're
    /// doing now. The newest line is your status.
    Log {
        game: String,
        mechanic: String,
        text: String,
    },
    /// Pin a picture or a clip (png, jpg, gif, webp, mp4, webm) for the person
    /// to see beside the game: a sheet of frames, the original against the
    /// model. It's copied into the session. The newest few show; `--keep`
    /// keeps one at the top. `--drop N` takes pin N off instead.
    Pin {
        game: String,
        mechanic: String,
        /// The file to pin.
        #[arg(required_unless_present = "drop")]
        file: Option<PathBuf>,
        /// What it shows, in a line.
        #[arg(long, default_value = "")]
        title: String,
        /// Keep it at the top.
        #[arg(long)]
        keep: bool,
        /// Take pin N off the list.
        #[arg(long, conflicts_with_all = ["file", "keep"])]
        drop: Option<u64>,
    },
    /// Add a row to the problem table the person watches: where, what is
    /// wrong, the change that fixes it and its state (open, working, fixed,
    /// wontfix). With `--n`, changes the fields given of row N.
    Problem {
        game: String,
        mechanic: String,
        /// The row to change.
        #[arg(long)]
        n: Option<u64>,
        /// Where it shows ("25m, the second ladder").
        #[arg(long = "where")]
        place: Option<String>,
        /// What is wrong.
        #[arg(long)]
        what: Option<String>,
        /// The change that fixes it.
        #[arg(long)]
        fix: Option<String>,
        /// open, working, fixed or wontfix (a new row is open).
        #[arg(long)]
        state: Option<String>,
    },
    /// Add a quest-log row the loop found it needs, with no card: status
    /// next, its note "Proposed by the loop: WHAT (from FROM)". A worker
    /// that finds a problem outside its own row proposes it here, with its
    /// test (`--goal`, and the request the triage gives the person), which
    /// goes in the same call in the home's triage.toml for the game, beside
    /// its quest log (never the games checkout), so the triage tries the
    /// row first. A row the quest log has (any status) is left as it is.
    Propose {
        game: String,
        /// The new row's name: lower-case letters, digits and dashes.
        mechanic: String,
        /// What is wrong or missing, in one line.
        #[arg(long)]
        what: String,
        /// One sentence a person can read about it, with no addresses, row
        /// names or ids: the loop's page shows it on the row's card.
        #[arg(long, value_name = "SENTENCE")]
        plain: Option<String>,
        /// Where it came from: the command, clip and frame, or the step.
        #[arg(long)]
        from: String,
        /// games (the game's folder) or tools (gameprinter). Left out, it is
        /// tools when the step it is proposed in (GP_STEP) or a step --from
        /// names is a tools step, or the words name crates/; else games.
        #[arg(long, value_parser = ["games", "tools"])]
        repo: Option<String>,
        /// The row's triage test: a test on RAM that comes to hold when a
        /// clip shows it (triage.toml's goal, `lives == 2`).
        #[arg(long)]
        goal: Option<String>,
        /// Where the hard stretch begins (triage.toml's near).
        #[arg(long, requires = "goal")]
        near: Option<String>,
        /// The script's start (triage.toml's from: power-on, ID, ID@F).
        #[arg(long = "start", requires = "goal")]
        start: Option<String>,
        /// The person's request: where to play.
        #[arg(long = "where", requires = "goal")]
        place: Option<String>,
        /// The person's request: what to do.
        #[arg(long = "do", requires = "goal")]
        todo: Option<String>,
        /// The person's request: when to stop.
        #[arg(long, requires = "goal")]
        stop: Option<String>,
        /// File the new row parked: in line, not next, its note "Parked:
        /// WHY." before the proposal's words. One call, where a propose and
        /// then `gp mechanic queue --status "in line"` by hand is taken for a
        /// hand fix of the loop's work
        #[arg(long, value_name = "WHY")]
        parked: Option<String>,
        /// The new row's target, a line of the game's scoreboard.toml
        /// (`level 1 sprites at least 330 of 336`): the row closes when the
        /// scoreboard measures it there.
        #[arg(long, conflicts_with = "measure_needed")]
        target: Option<String>,
        /// What would measure the new row when no scoreboard line can: the
        /// test or command that reads done when the row is done, and not
        /// before. A new row needs this or --target: one with neither is
        /// refused, since the runner starts no worker on a row with no
        /// measure.
        #[arg(long, value_name = "WORDS")]
        measure_needed: Option<String>,
        /// The games checkout (default $GP_GAMES_DIR).
        #[arg(long)]
        games: Option<PathBuf>,
    },
    /// Lock a look the owner said yes to: the row's clip (a corpus clip, or
    /// clip N once it is in the corpus), its frames and look (the game's
    /// own) are measured on the game as it is and written to the game's
    /// approved.toml, each frame's pixels apart from the original. The
    /// play check after a commit (gp clip check) then fails a change that
    /// draws one of those frames further apart. Run it on the owner's yes
    /// only, and again to move the lock.
    Approve {
        game: String,
        /// The row whose clip the owner approved.
        mechanic: String,
        /// The game's built module. Needed for a model with hooks.
        #[arg(long)]
        module: Option<PathBuf>,
        /// The games checkout (default $GP_GAMES_DIR).
        #[arg(long)]
        games: Option<PathBuf>,
    },
    /// Wait until it is the agent's turn (the person handed off a clip or
    /// answered), then print the session as `show` does. Run it in the
    /// background after each turn you give the person. Without a mechanic,
    /// waits on the one the person has open, and also returns when they pick
    /// another from the quest log.
    Wait {
        game: String,
        mechanic: Option<String>,
    },
    /// Show what a session holds, for the agent: the mechanic and its clips
    /// with their notes, the conversation and whose turn it is.
    Show { game: String, mechanic: String },
    /// Set what the game's screen page shows (gp serve's
    /// /mechanic/GAME/screen.html: the original and the model) and print
    /// what it shows, so the person sees what you talk about. The parts
    /// left out stay as they are; with none it only reads. The same as the
    /// screen_show tool.
    Screen {
        game: String,
        /// A clip of the mechanic's session to show, stood still at --frame.
        #[arg(long)]
        clip: Option<u64>,
        /// The clip's mechanic; the one open on the game's page by default.
        #[arg(long)]
        mechanic: Option<String>,
        /// The clip's frame, from 0 at its start.
        #[arg(long)]
        frame: Option<u64>,
        /// Back to live play, which the person plays.
        #[arg(long, conflicts_with_all = ["clip", "frame"])]
        live: bool,
        /// `game` for the game's own pictures, or a theme's id.
        #[arg(long)]
        pictures: Option<String>,
        /// side, top, diff, or solo (the model alone).
        #[arg(long)]
        view: Option<String>,
        /// The model's opacity over the original in the top view, 0 to 1.
        #[arg(long)]
        opacity: Option<f64>,
    },
    /// Say something to the person in a session: an answer, what is now
    /// known, a question or the clip you want next. It shows over their game,
    /// which pauses until they answer. With `--choice` they pick one with the
    /// controller. A clip replays under the words when `--show` is given.
    Say {
        game: String,
        mechanic: String,
        text: String,
        /// A choice they can pick (2 to 4 of them).
        #[arg(long = "choice")]
        choices: Vec<String>,
        /// A clip to replay in the window while they answer.
        #[arg(long)]
        show: Option<u64>,
        /// The frame of the shown clip the words are about: the screen page
        /// opens the clip there on both screens.
        #[arg(long, requires = "show")]
        frame: Option<u64>,
        /// A clip to compare the shown one with: the page plays both from
        /// their starts, in step, as an overlay, side by side, or a diff.
        #[arg(long, requires = "show")]
        against: Option<u64>,
        /// Ask the decision model too: the shown clip is replayed and its
        /// jumps measured, and the model picks among the choices from
        /// those numbers. Its pick shows beside the choices, to confirm or
        /// dispute.
        #[arg(long, requires = "show")]
        judge: bool,
        /// Draw the measurements over the shown clip as it plays (its
        /// clips/NNN.measure.json, from `gp mechanic contacts`).
        #[arg(long, requires = "show")]
        measure: bool,
        /// The decision server for `--judge` (Laya; gp serve starts it here when none answers).
        /// Default: $GP_LAYA_URL when it is set (the address gp serve and gp_run
        /// keep Laya at), else http://127.0.0.1:7720.
        #[arg(
            long,
            env = "GP_LAYA_URL",
            hide_env_values = true,
            default_value = "http://127.0.0.1:7720"
        )]
        decide: String,
        /// The games checkout, for `--judge` (default $GP_GAMES_DIR).
        #[arg(long)]
        games: Option<PathBuf>,
        /// A fact worked out from the measurements ("71 px is 5 above the
        /// standing jump's 66"), shown to the person under the words and
        /// given to the model.
        #[arg(long = "fact")]
        facts: Vec<String>,
    },
    /// Make a clip of the mechanic with a decision model at the controller:
    /// from a clip's start in the session, every few frames the model gets
    /// the player's state and the hint and picks the buttons to hold, until
    /// the mechanic shows (for a jump, `--times` jumps up and back down) or
    /// the frames run out. The page shows it as it plays. The clip goes
    /// into the session, made by the model, with each decision's
    /// probabilities beside it. The player's place is read from the game's
    /// state mapping; on an arcade game the model picks among the board's
    /// chords and plays its frames without counting jumps.
    Demo {
        game: String,
        mechanic: String,
        /// What to show, in words the model reads.
        #[arg(long)]
        hint: String,
        /// A Jev-compatible decision server (Laya; gp serve starts it here when none answers).
        /// Default: $GP_LAYA_URL when it is set (the address gp serve and gp_run
        /// keep Laya at), else http://127.0.0.1:7720.
        #[arg(
            long,
            env = "GP_LAYA_URL",
            hide_env_values = true,
            default_value = "http://127.0.0.1:7720"
        )]
        decide: String,
        /// How many times the mechanic should show before the clip ends.
        #[arg(long, default_value_t = 2)]
        times: u32,
        /// One step of the mechanic, in order ("a short hop", "a full-height
        /// jump"): the model is told which step it is on, and each jump
        /// done moves to the next. A step that starts "walk" or "run" is
        /// done when the player moves across at that pace instead. With
        /// steps, `--times` is the count of jump steps.
        #[arg(long = "step")]
        steps: Vec<String>,
        /// The most frames the clip runs after its start.
        #[arg(long, default_value_t = 900)]
        frames: usize,
        /// Frames each decision holds its buttons for.
        #[arg(long, default_value_t = 8)]
        every: usize,
        /// The clip whose start the demo starts from (default the
        /// session's newest).
        #[arg(long)]
        from: Option<u64>,
        /// The games checkout (default $GP_GAMES_DIR).
        #[arg(long)]
        games: Option<PathBuf>,
    },
    /// An old home's mechanic work for GAME, brought into this home: its
    /// sessions (clips, conversation, watch files), the quest log, the
    /// kept scores and the sealed runs. The old name is --old-name, else
    /// the games checkout's corpus.toml `[import] prefix` (the old source id
    /// its clips were imported under), else GAME. Nothing here is overwritten: a session this
    /// home has but never used takes the old one's place; one with clips or
    /// conversation of its own is kept and listed.
    Import {
        game: String,
        /// The old home (game-printer's was ~/.game-printer).
        #[arg(long)]
        from: PathBuf,
        /// The game's name in the old home.
        #[arg(long)]
        old_name: Option<String>,
        /// The games checkout, for the corpus's import prefix (default: as
        /// `mechanic start` finds it).
        #[arg(long)]
        games: Option<PathBuf>,
        /// List what would be copied, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Run the game's probe recipes, from its package folder's probes.toml.
    /// Each starts from power-on, a stored path or a mechanic clip at a
    /// frame, plays its steps (presses, a walk to a RAM value, presses held
    /// until a RAM test holds), and takes its measures from RAM after each
    /// frame. A sweep plays one cell a value of its variable. Each measure
    /// with an expected value is checked, and a probe that names the clips it
    /// reproduces is compared with them, input for input from power-on.
    /// `--save` writes a cell with no saved clip into its session.
    /// `--import SESSION:CLIP` prints a saved clip as a probe to start from.
    Probe {
        game: String,
        /// Probes to run, by id (default: every one).
        ids: Vec<String>,
        /// A probes file instead of the package folder's probes.toml.
        #[arg(long)]
        file: Option<PathBuf>,
        /// The ROM; by default the one in $GP_ROM_DIR the game's roms.toml
        /// names.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// The games checkout (default: $GP_GAMES_DIR, else a `games` folder
        /// at or beside the current folder or one above it)
        #[arg(long)]
        games: Option<PathBuf>,
        /// Save each cell that has no clip yet into its session.
        #[arg(long)]
        save: bool,
        /// Print the clip SESSION:CLIP as a probe recipe instead.
        #[arg(long, conflicts_with_all = ["save", "ids"])]
        import: Option<String>,
    },
    /// The game's quest log, shown beside the game: each mechanic with its
    /// status (done, asking you, agent working, in line, next) and one plain
    /// line. With `--status`, adds the mechanic or changes it; without,
    /// prints the quest log. A change prints only that row, the fields it
    /// changed (with `--json`, each one's before and after) and the
    /// runner's line. A row with a target takes where the scoreboard
    /// stands on it, and keeps its typed status; the typed note is shown
    /// under it. A row done for an hour is
    /// moved to the game's archive by gp serve's runner; `--archived` lists
    /// the archive instead (with a row's name, that row; with words, the
    /// rows that hold them).
    Queue {
        game: String,
        mechanic: Option<String>,
        /// List the archive of finished rows: their notes, facts, session
        /// and landed commit, newest closed first.
        #[arg(long, conflicts_with_all = ["status", "known", "reads", "opens", "out_of_scope", "in_scope", "repo", "clip", "no_clip", "target", "no_target", "measure_needed", "waits_on", "parked", "blocker", "no_wait", "plain", "iterating", "no_iterating"])]
        archived: bool,
        #[arg(long, requires = "mechanic", value_parser = ["done", "asking you", "agent working", "in line", "next"])]
        status: Option<String>,
        /// One plain line: what is known, or what it's waiting on.
        #[arg(long, requires = "status")]
        note: Option<String>,
        /// One sentence a person can read: what the row is about or where
        /// it stands, with no addresses, row names or ids. The loop's page
        /// shows it on the row's card in place of the note (which stays in
        /// the opened card). Kept until another --plain.
        #[arg(long, value_name = "SENTENCE", requires = "mechanic")]
        plain: Option<String>,
        /// Who works the row while it is "agent working": a worker's name
        /// (default: $GP_WORKER). The page shows it on the row and keeps
        /// the rows being worked at the top. "asking you" keeps a name given
        /// here that isn't a loop worker's (a session handling the row: the
        /// person's answer then comes to it, not to a worker the runner
        /// starts). Another status clears it. A
        /// name that isn't the loop's (loop-ID) takes the row by hand: the
        /// loop starts no worker on it until another status hands it back.
        #[arg(long, requires = "status")]
        worker: Option<String>,
        /// Something measured, exact (repeat for each). Replaces the list.
        #[arg(long, requires = "mechanic")]
        known: Vec<String>,
        /// The agent's reading of a measurement, a name or a cause the
        /// tool didn't find itself: worth a check by eye.
        #[arg(long = "read", requires = "mechanic")]
        reads: Vec<String>,
        /// What isn't found yet, and why.
        #[arg(long = "open", requires = "mechanic")]
        opens: Vec<String>,
        /// Mark the row out of the corpus's scope, with why.
        #[arg(
            long,
            value_name = "WHY",
            requires = "mechanic",
            conflicts_with = "in_scope"
        )]
        out_of_scope: Option<String>,
        /// Take the out-of-scope mark off the row.
        #[arg(long, requires = "mechanic")]
        in_scope: bool,
        /// Where the row's work is: games (the game's folder, the default)
        /// or tools (gameprinter itself). The loop's runner gives the
        /// row's worker a worktree of that repo.
        #[arg(long, requires = "mechanic", value_parser = ["games", "tools"])]
        repo: Option<String>,
        /// The clip that shows what the person is to judge: N (clip N of
        /// this row), ROW/N (clip N of another row) or a corpus clip's id
        /// (rooftop.l1.001). The row and its card get a LOOK AT IT button
        /// that sets it up on the screens, the original beside the model.
        #[arg(long, requires = "mechanic", conflicts_with = "no_clip")]
        clip: Option<String>,
        /// The clip's frames in question, from the clip's start: A-B (played
        /// in a loop) or A (stood still there).
        #[arg(long, requires = "clip")]
        frames: Option<String>,
        /// The pictures to judge it in: a theme of the game (dusk), a
        /// theme's folder (rooftop/themes/dusk, ~/my-theme: gp serve's
        /// screen draws it as it is on disk, no other server), or game for
        /// the game's own.
        #[arg(long, requires = "clip")]
        look: Option<String>,
        /// Take the clip off the row.
        #[arg(long, requires = "mechanic")]
        no_clip: bool,
        /// The row's target, a measure on a line of the game's scoreboard:
        /// LINE state|background|sprites|own at least N (level 1 sprites at
        /// least 330 of 336; the demo state at least 99.5%). gp serve's
        /// scoreboard closes the row when the measure gets there, and
        /// --status done is refused before.
        #[arg(long, requires = "mechanic", conflicts_with_all = ["no_target", "measure_needed"])]
        target: Option<String>,
        /// Take the target off the row (the person's, not a worker's).
        #[arg(long, requires = "mechanic", conflicts_with = "measure_needed")]
        no_target: bool,
        /// For a row with no measure yet: what would measure it (a line
        /// the scoreboard lacks, a clip still to record).
        #[arg(long, value_name = "WORDS", requires = "mechanic")]
        measure_needed: Option<String>,
        /// Park the row on another: ROW of this game, or GAME/ROW. Given
        /// with --status "in line"; gp serve's runner moves the row to next
        /// with the landing named once that row lands a card or is done
        /// (or sets it done when its target is met). Another status ends
        /// the wait.
        #[arg(
            long,
            value_name = "ROW",
            requires = "status",
            conflicts_with = "no_wait"
        )]
        waits_on: Option<String>,
        /// Park the row on purpose, with why: given with --status "in
        /// line", its note becomes "Parked: WHY." before the note it had
        /// (or --note's). A park, with this or --waits-on, isn't a hand fix
        /// of the loop's work, and setting a parked row next isn't either:
        /// neither files a trouble row. Another status ends the park. A
        /// park names what it waits on (--blocker).
        #[arg(long, value_name = "WHY", requires = "status")]
        parked: Option<String>,
        /// What the park waits on (crate::mechanic::blocker): card (a card
        /// of the row on the person's page, refused unless it is in play),
        /// iterating (the person's LAND IT, refused unless the row is
        /// marked iterating) or later (nothing now, no one). gp serve's
        /// runner sends a row parked on the person back to next once its
        /// card or iterating mark is gone.
        #[arg(long, value_name = "KIND", requires = "parked", conflicts_with = "waits_on", value_parser = ["card", "iterating", "later"])]
        blocker: Option<String>,
        /// End the row's wait without changing its status.
        #[arg(long, requires = "mechanic")]
        no_wait: bool,
        /// Mark the row iterating, with why: the person is still trying it,
        /// and the runner lands none of its worker's commits until they
        /// press LAND IT on the row or say to land it (--no-iterating). The card's LOOKS GOOD, KEEP
        /// GOING marks it so.
        #[arg(
            long,
            value_name = "WHY",
            requires = "mechanic",
            conflicts_with = "no_iterating"
        )]
        iterating: Option<String>,
        /// A folder the iterating row's work is in (a working copy:
        /// mosshop/themes/dusk), repeat for each: commits of any row
        /// that change a file under it are held too.
        #[arg(long, value_name = "PATH", requires = "iterating")]
        iterating_on: Vec<String>,
        /// Take the iterating mark off: the person says to land it now. Not
        /// a worker's (the person's LAND IT on the row does it).
        #[arg(long, requires = "mechanic")]
        no_iterating: bool,
        /// The person's LATER on the row's question: it leaves YOUR TURN for
        /// the folded LATER list and waits there, still the row's, until
        /// they bring it back (--ask-now) or the row moves on. The row is
        /// not changed.
        #[arg(long, requires = "mechanic", conflicts_with_all = ["status", "ask_now"])]
        later: bool,
        /// Bring the row's question put off with --later back to YOUR TURN.
        #[arg(long, requires = "mechanic", conflicts_with = "status")]
        ask_now: bool,
    },
    /// A sweep of one mechanic: a grid of clips from one spot, each played
    /// on the original and on a rebuilt model in lockstep. `jump` (the
    /// jumpathon) varies the takeoff speed, how long A is held and the
    /// steering in the air, from open flat ground found blind. The grid
    /// says which cells the model gets wrong and what parts first.
    Sweep {
        /// The mechanic to sweep: jump.
        #[arg(value_parser = ["jump"])]
        kind: String,
        game: String,
        /// The model folder to score (model.toml and mapping.toml); by
        /// default the game's package folder.
        #[arg(long)]
        model: Option<PathBuf>,
        /// The ROM; by default the one in $GP_ROM_DIR the package names.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Leave out writing the cells as clips of a jumpathon session.
        #[arg(long)]
        no_clips: bool,
        /// Sweep along a path through a level instead (an input log from
        /// power-on, such as a farm clip or a blind path). Every place the
        /// player stands, a 16 px column and a height, on the path or
        /// reached by probe moves chained from places already stood on, gets
        /// a standing full jump and a hop from 0, 4, 8 and 12 px into the
        /// column and from the next column's edge, and running jumps forward
        /// and back, with the head hits, the sprites and the code each runs
        /// for the first time. Level x is the x byte and its high byte, found
        /// on the path, checked against the scroll.
        #[arg(long)]
        along: Option<PathBuf>,
        /// Instead of sweeping, fit the jump blind and write a scratch
        /// model: the player's bytes from blind discovery, jumps from the
        /// game's jumpathon clips, its farm runs and its blind paths (never a
        /// recording), a third held out. The model given (or the template) is
        /// copied to this folder with only its jump facts replaced.
        #[arg(long, conflicts_with = "along")]
        fit_blind: Option<PathBuf>,
        /// The game's built module. Needed for a model with hooks.
        #[arg(long)]
        module: Option<PathBuf>,
    },
    /// Mechanics from a long recording in the store (a TAS run): it is
    /// replayed once and every detector runs over it; each kind of event
    /// gets an example clip per level (a session `harvest-LEVEL`) and the
    /// kinds are listed as candidate mechanics, matched to queue rows.
    /// `--add` notes the matches on their rows and adds the rest as "next".
    Harvest {
        game: String,
        recording: String,
        #[arg(long, default_value_t = 25)]
        top: usize,
        #[arg(long)]
        add: bool,
    },
    /// The tools try each quest log row and each lead first, with a
    /// budget, so the queue holds only play the tools can't get: the
    /// corpus's clips, the row's scripted presses, the game's auto-player
    /// with its search (from power-on and from save points), seeded
    /// presses from the row's near point, and the demo with Laya. What a
    /// row has to show is its test in the package's triage.toml. A run
    /// that shows it is saved into the row's session as a clip made by the
    /// tools and the row is marked "made by the tools"; else "needs you",
    /// with why, and a request: a start point (a path and a frame), what
    /// to do and when to stop, which the page's PLAY FROM HERE loads.
    Triage {
        game: String,
        /// Only these rows (default every item of triage.toml).
        rows: Vec<String>,
        /// Seconds the game's auto-player may run before it counts as
        /// hung (four times this from power-on, twice from a save point);
        /// a run it cuts isn't used. No other tool stops on time.
        #[arg(long, default_value_t = 60)]
        budget: u64,
        /// Runs of seeded presses the search makes for a row (the same on
        /// every machine).
        #[arg(long, default_value_t = 300)]
        tries: usize,
        /// How many leads (gp mechanic leads) to triage too.
        #[arg(long, default_value_t = 5)]
        leads: usize,
        /// An autoplay binary to run instead of gp's own (default:
        /// $GP_AUTOPLAY, else `gp mechanic autoplay` from this gp).
        #[arg(long)]
        autoplay: Option<PathBuf>,
        /// Frames autoplay plays from power-on.
        #[arg(long, default_value_t = 12000)]
        autoplay_frames: usize,
        /// The decision server for the demo.
        /// Default: $GP_LAYA_URL when it is set (the address gp serve and gp_run
        /// keep Laya at), else http://127.0.0.1:7720.
        #[arg(
            long,
            env = "GP_LAYA_URL",
            hide_env_values = true,
            default_value = "http://127.0.0.1:7720"
        )]
        decide: String,
        /// The games checkout (default $GP_GAMES_DIR).
        #[arg(long)]
        games: Option<PathBuf>,
        /// Say what would land where, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Runs the game's own auto-player: the game whose romset `--rom ZIP`
    /// is (its identity in a game's roms.toml) names one in its folder's
    /// checks.toml `[autoplay]`, a cargo package gp builds and runs or a
    /// program, and gets the flags as given (`--rom ZIP --help` lists
    /// them). A game without one has none, and this says so. `gp mechanic
    /// triage` runs it.
    #[command(disable_help_flag = true)]
    Autoplay {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Find where the player's head hit something in a clip and what changed
    /// then, read from RAM and sprites. A rise that turns over by 3 px a frame
    /// at once, where gravity turns it 1 px at a time, is a hit. The bytes that
    /// had held still and changed at the hit, and the sprites that appeared
    /// after it, are what the hit did. Uses the ROM dataset's player bytes and
    /// names, or the game's mapping; nothing about any one game. On arcade the
    /// board's work RAM and sprite list.
    Contacts {
        game: String,
        mechanic: String,
        clip: u64,
        /// The ROM set to play, kept for the game (as `gp mechanic start
        /// --rom`).
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Make a clip's video, the evidence a finding cites: the clip's start
    /// is checked against the state hash it was saved with, its inputs from
    /// power-on are stored as a recording, and `gp video` draws its frames
    /// (checking each as it draws) into $GP_HOME/videos.
    Video {
        game: String,
        mechanic: String,
        clip: u64,
        /// The ROM set to play, kept for the game (as `gp mechanic start
        /// --rom`).
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Answer a question that the measurements settle, with no model and no
    /// judgement: the tallest jump of clip NEW against that of clip OLD,
    /// measured from RAM (on an arcade game, whose player doesn't jump, how
    /// far across each took the player). The person sees both clips
    /// together and only checks that the measured jumps are the ones in the
    /// clips.
    Compare {
        game: String,
        mechanic: String,
        new: u64,
        old: u64,
    },
    /// Save a clip in the snapshot format from an input log that runs from
    /// power-on: the frames before `--start` are stored once as a path, the
    /// state there is hashed (and checked on load), and the clip keeps only
    /// its own `--frames` frames. `--as N` writes it over clip N (to convert
    /// a clip saved the old way); else it's the session's next clip.
    ClipSave {
        game: String,
        mechanic: String,
        /// An input log from power-on.
        #[arg(long)]
        log: PathBuf,
        /// The frame the clip starts at.
        #[arg(long)]
        start: usize,
        /// The clip's length in frames; by default the rest of the log.
        #[arg(long)]
        frames: Option<usize>,
        /// A note for the clip.
        #[arg(long, default_value = "")]
        note: String,
        /// Who made it: player or agent.
        #[arg(long, default_value = "agent")]
        by: String,
        /// Write over this clip instead of adding one.
        #[arg(long = "as")]
        replace: Option<u64>,
    },
    /// New mechanics to look at: every clip of every mechanic of GAME is
    /// replayed, and the routines and RAM bytes the ROM dataset says stage
    /// 0's runs reached but no clip did are grouped by the routine (one the
    /// clips run) they branch off from. Each queue row's open items are
    /// leads too. Best first; `--add` puts the top ones in the queue.
    Leads {
        game: String,
        /// How many to print.
        #[arg(long, default_value_t = 10)]
        top: usize,
        /// Add the top leads to the queue as "next".
        #[arg(long)]
        add: bool,
    },
}

pub(crate) fn run(cmd: &MechanicCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        MechanicCmd::Start {
            game,
            mechanic,
            prompt,
            port,
            own_server: true,
            games,
            module,
            rom,
            no_follow,
        } => {
            if let Some(r) = rom {
                server::choose_rom(paths, games.as_deref(), game, r)?;
            }
            server::start(
                paths,
                &server::Start {
                    game,
                    mechanic: mechanic.as_deref(),
                    prompt: prompt.as_deref(),
                    port: port.unwrap_or(7712),
                    games: games.as_deref(),
                    module: module.as_deref(),
                    follow: !*no_follow,
                },
            )
        }
        MechanicCmd::Start {
            game,
            mechanic,
            prompt,
            port,
            games,
            rom,
            ..
        } => in_editor(
            paths,
            games.as_deref(),
            port.unwrap_or(crate::serve::DEFAULT_PORT),
            &format!("/api/mechanic/{game}/open"),
            &json!({
                "mechanic": mechanic,
                "prompt": prompt,
                "reload": match rom {
                    Some(r) => {
                        server::choose_rom(paths, games.as_deref(), game, r)?;
                        true
                    }
                    None => false,
                },
            }),
            |v| {
                let m = v["mechanic"].as_str().unwrap_or("").to_owned();
                (
                    format!("mechanic/{game}/?tab=clips"),
                    format!(
                        "{game} / {m} in gp serve's page, its CLIPS tab.\nSession: {}\n{}",
                        v["session"].as_str().unwrap_or(""),
                        server::agent_words(game, &m)
                    ),
                )
            },
        ),
        MechanicCmd::Watch {
            game,
            topic,
            prompt,
            port,
            own_server: true,
        } => watch_page::run(paths, game, topic, prompt.as_deref(), port.unwrap_or(7711)),
        MechanicCmd::Watch {
            game,
            topic,
            prompt,
            port,
            ..
        } => {
            // The session first, with the person's words when it is new;
            // gp serve's watch page opens it.
            Session::create(paths, game, topic, prompt.as_deref(), "")?;
            in_editor(
                paths,
                None,
                port.unwrap_or(crate::serve::DEFAULT_PORT),
                &format!("/watch/{game}/{topic}/api/watch"),
                &Value::Null,
                |_| {
                    (
                        format!("watch/{game}/{topic}/"),
                        format!(
                            "{game} / {topic}: your agent's log, from gp serve. The agent writes here with gp mechanic log, pin and problem {game} {topic}, and reads your notes with gp mechanic show or wait {game} {topic}."
                        ),
                    )
                },
            )
        }
        MechanicCmd::Import {
            game,
            from,
            old_name,
            games,
            dry_run,
        } => import::run(
            paths,
            &import::Import {
                game,
                from,
                old_name: old_name.as_deref(),
                games: games.as_deref(),
                dry_run: *dry_run,
            },
        ),
        MechanicCmd::Busy {
            game,
            mechanic,
            text,
        } => {
            Session::open_or_make(paths, game, mechanic)?.set_busy(text)?;
            Ok(Outcome::ok(json!({}), format!("busy: {text}")))
        }
        MechanicCmd::Log {
            game,
            mechanic,
            text,
        } => {
            let line = watch::log(&Session::open_or_make(paths, game, mechanic)?.dir, text)?;
            Ok(Outcome::ok(
                line.clone(),
                format!("{} {}", line["at"].as_str().unwrap_or(""), text.trim()),
            ))
        }
        MechanicCmd::Pin {
            game,
            mechanic,
            file,
            title,
            keep,
            drop,
        } => {
            let dir = Session::open(paths, game, mechanic)?.dir;
            if let Some(n) = drop {
                watch::unpin(&dir, *n)?;
                return Ok(Outcome::ok(
                    json!({"dropped": n}),
                    format!("pin {n} taken off"),
                ));
            }
            let Some(file) = file else {
                bail!("give a file to pin, or --drop N");
            };
            let row = watch::pin(&dir, file, title, *keep)?;
            Ok(Outcome::ok(
                row.clone(),
                format!("pin {}: {}", row["n"], row["file"].as_str().unwrap_or("")),
            ))
        }
        MechanicCmd::Problem {
            game,
            mechanic,
            n,
            place,
            what,
            fix,
            state,
        } => {
            let row = watch::problem(
                &Session::open(paths, game, mechanic)?.dir,
                &watch::Problem {
                    n: *n,
                    place: place.as_deref(),
                    what: what.as_deref(),
                    fix: fix.as_deref(),
                    state: state.as_deref(),
                },
            )?;
            Ok(Outcome::ok(
                row.clone(),
                format!(
                    "problem {} ({}): {}: {}",
                    row["n"],
                    row["state"].as_str().unwrap_or(""),
                    row["where"].as_str().unwrap_or(""),
                    row["what"].as_str().unwrap_or("")
                ),
            ))
        }
        MechanicCmd::Approve {
            game,
            mechanic,
            module,
            games,
        } => crate::approved::approve(paths, game, mechanic, games.as_deref(), module.as_deref()),
        MechanicCmd::Propose {
            game,
            mechanic,
            what,
            plain,
            from,
            repo,
            goal,
            near,
            start,
            place,
            todo,
            stop,
            parked,
            target,
            measure_needed,
            games,
        } => {
            let dir = crate::roms_cmd::games_dir(games.as_deref())
                .and_then(|g| crate::labels::game_folder(&g, game));
            let step = std::env::var(gp_mcp::steps::STEP_ENV).ok();
            let v = propose::propose(
                paths,
                dir.as_deref(),
                &propose::Proposal {
                    game,
                    row: mechanic,
                    from,
                    what,
                    repo: repo.as_deref(),
                    step: step.as_deref().filter(|s| !s.is_empty()),
                    test: goal.as_deref().map(|goal| propose::Test {
                        goal,
                        near: near.as_deref(),
                        from: start.as_deref(),
                        place: place.as_deref(),
                        todo: todo.as_deref(),
                        stop: stop.as_deref(),
                    }),
                    parked: parked.as_deref(),
                    plain: plain.as_deref(),
                    target: target.as_deref(),
                    measure_needed: measure_needed.as_deref(),
                    ..propose::Proposal::default()
                },
            )?;
            let text = propose::words(&v);
            Ok(Outcome::ok(v, text))
        }
        MechanicCmd::Probe {
            game,
            ids,
            file,
            rom,
            games,
            save,
            import,
        } => match import {
            Some(i) => {
                let (s, n) = i
                    .split_once(':')
                    .ok_or_else(|| anyhow::anyhow!("--import is SESSION:CLIP, as jump:3"))?;
                probe::import(paths, game, s, n.parse()?)
            }
            None => probe::run(
                paths,
                &probe::Args {
                    game,
                    ids,
                    file: file.as_deref(),
                    rom: rom.as_deref(),
                    games: games.as_deref(),
                    save: *save,
                },
            ),
        },
        MechanicCmd::Wait { game, mechanic } => wait(paths, game, mechanic.as_deref()),
        MechanicCmd::Screen {
            game,
            clip,
            mechanic,
            frame,
            live,
            pictures,
            view,
            opacity,
        } => {
            let a = gp_mcp::screen::ShowArgs {
                game: game.clone(),
                clip: *clip,
                mechanic: mechanic.clone(),
                frame: *frame,
                live: *live,
                pictures: pictures.clone(),
                view: view.clone(),
                opacity: *opacity,
                picture: false,
            };
            let v = gp_mcp::screen::show_at(&paths.home, &a, std::time::Duration::from_secs(4))
                .map_err(anyhow::Error::msg)?;
            let line = v["said"].as_str().unwrap_or("").to_owned();
            Ok(Outcome::ok(v, line))
        }
        MechanicCmd::Show { game, mechanic } => {
            let v = match Session::exists(paths, game, mechanic)? {
                false => match Session::row_state(paths, game, mechanic)? {
                    Some(v) => v,
                    None => Session::open(paths, game, mechanic)?.state()?,
                },
                true => Session::open(paths, game, mechanic)?.state()?,
            };
            Ok(Outcome::ok(v.clone(), show_text(&v)))
        }
        MechanicCmd::Say {
            game,
            mechanic,
            text,
            choices,
            show,
            frame,
            against,
            judge,
            measure,
            decide,
            games,
            facts,
        } => {
            if choices.len() == 1 || choices.len() > 4 {
                bail!("give 2 to 4 choices, or none");
            }
            // A quest-log row with no session yet gets one from its note,
            // as busy and log make it, so the person's words reach a
            // queued row as a turn (on 2026-11-22 say refused
            // fill-speed-when-played and the session rewrote its note with
            // queue --status next, which filed a trouble row).
            let s = Session::open_or_make(paths, game, mechanic)?;
            for c in show.iter().chain(against) {
                if !s.dir.join(format!("clips/{c:03}.toml")).is_file() {
                    bail!("no clip {c} in this session");
                }
            }
            let mut turn = json!({"by": "agent", "text": text, "choices": choices,
                "show": show, "against": against, "facts": facts});
            if *measure {
                turn["measure"] = json!(true);
            }
            if let Some(f) = frame {
                turn["frame"] = json!(f);
            }
            let mut line = String::new();
            if *judge {
                if choices.is_empty() {
                    bail!("--judge picks among choices: give them with --choice");
                }
                let clip = show.context("--judge needs --show")?;
                let j = demo::judge(
                    paths,
                    &s,
                    game,
                    games.as_deref(),
                    clip,
                    text,
                    choices,
                    facts,
                    decide,
                )?;
                line = format!(
                    " (Laya picks {}, {:.0}% sure)",
                    j["choice"].as_str().unwrap_or("?"),
                    j["confidence"].as_f64().unwrap_or(0.0) * 100.0
                );
                turn["judge"] = j;
            }
            let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
            let in_step = set(gp_mcp::steps::STEP_ENV) || set("GP_WORKER");
            let n = if say_keeps_status(paths, game, mechanic, in_step) {
                s.turn_keeping_status(turn)?
            } else {
                s.turn(turn)?
            };
            Ok(Outcome::ok(
                json!({"turn": n}),
                format!("said (turn {n}){line}"),
            ))
        }
        MechanicCmd::Demo {
            game,
            mechanic,
            hint,
            decide,
            times,
            steps,
            frames,
            every,
            from,
            games,
        } => demo::demo(
            paths,
            &demo::Demo {
                game,
                mechanic,
                hint,
                decide,
                times: *times,
                steps,
                frames: *frames,
                every: (*every).max(1),
                from: *from,
                games: games.as_deref(),
            },
        ),
        MechanicCmd::Queue {
            game,
            mechanic,
            status,
            note,
            plain,
            known,
            reads,
            opens,
            out_of_scope,
            in_scope,
            worker,
            repo,
            clip,
            frames,
            look,
            no_clip,
            target,
            no_target,
            measure_needed,
            waits_on,
            parked,
            blocker,
            no_wait,
            iterating,
            iterating_on,
            no_iterating,
            archived,
            later,
            ask_now,
        } => {
            if let (true, Some(m)) = (*later || *ask_now, mechanic.as_deref()) {
                if !name_ok(game) || !name_ok(m) {
                    bail!(
                        "a game or row name is lower-case letters, digits and dashes: {game} {m}"
                    );
                }
                let a =
                    row_asks::put_off(&paths.home, game, m, *later).map_err(anyhow::Error::msg)?;
                let text = if *later {
                    format!(
                        "{m}'s question waits under LATER: {}",
                        a["says"].as_str().unwrap_or("")
                    )
                } else {
                    format!(
                        "{m}'s question is back under YOUR TURN: {}",
                        a["says"].as_str().unwrap_or("")
                    )
                };
                return Ok(Outcome::ok(json!({"ask": a}), text));
            }
            if *archived {
                if !name_ok(game) {
                    bail!("a game name is lower-case letters, digits and dashes: {game}");
                }
                let rows = archive::find(&paths.home, game, mechanic.as_deref());
                let text = archive::words(&rows, gp_mcp::asks::now_ms());
                return Ok(Outcome::ok(json!({"archived": rows}), text));
            }
            let clip = match clip {
                Some(c) => Some(row_clip(c, frames.as_deref(), look.as_deref())?),
                None => None,
            };
            if *no_target && std::env::var("GP_STEP").is_ok_and(|s| !s.is_empty()) {
                bail!(
                    "a worker doesn't take a row's target off: the measure closes the row. If the target is wrong, set a better one (--target) and say why in --note"
                );
            }
            if *no_iterating && std::env::var("GP_STEP").is_ok_and(|s| !s.is_empty()) {
                bail!(
                    "a worker doesn't take a row's iterating mark off: the person does, with LAND IT on the row (or by saying so to their session). Park the row and say on it what is ready"
                );
            }
            let games = crate::roms_cmd::games_dir(None);
            // A row's status set from outside the loop's steps while the
            // runner goes is a hand fix: the loop files it (crate::trouble).
            // A deliberate park, and a parked row set next, aren't.
            if let (Some(m), Some(st)) = (mechanic.as_deref(), status.as_deref()) {
                let parks = st == "in line" && (parked.is_some() || waits_on.is_some());
                let rows = queue_file(paths, game)
                    .map(|f| read_queue(&f))
                    .unwrap_or_default();
                let row = rows.iter().find(|r| r["mechanic"] == json!(m));
                let unparks = st == "next" && row.is_some_and(is_parked);
                if !parks && !unparks && !row.is_some_and(|r| status_kept(r, st)) {
                    crate::trouble::status_by_hand(paths, game, m, st);
                }
            }
            queue(
                paths,
                game,
                mechanic.as_deref(),
                &RowChange {
                    status: status.as_deref(),
                    note: note.as_deref(),
                    plain: plain.as_deref(),
                    // A row asking the person keeps only a worker named here
                    // (a session handling the row), not a loop worker's own.
                    worker: if status.as_deref() == Some("asking you") {
                        worker.clone()
                    } else {
                        worker
                            .clone()
                            .or_else(|| std::env::var("GP_WORKER").ok().filter(|w| !w.is_empty()))
                    }
                    .as_deref(),
                    known,
                    reads,
                    opens,
                    out_of_scope: out_of_scope.as_deref(),
                    in_scope: *in_scope,
                    repo: repo.as_deref(),
                    clip: clip.as_ref(),
                    no_clip: *no_clip,
                    target: target.as_deref(),
                    no_target: *no_target,
                    measure_needed: measure_needed.as_deref(),
                    waits_on: waits_on.as_deref(),
                    parked: parked.as_deref(),
                    blocker: blocker.as_deref(),
                    no_wait: *no_wait,
                    iterating: iterating.as_deref(),
                    iterating_on,
                    no_iterating: *no_iterating,
                    games: games.as_deref(),
                    under_step: std::env::var("GP_STEP").is_ok_and(|s| !s.is_empty()),
                    by_worker: std::env::var("GP_WORKER").is_ok_and(|s| !s.is_empty()),
                },
            )
        }
        MechanicCmd::Sweep {
            kind: _,
            game,
            model,
            rom,
            no_clips: _,
            along: _,
            fit_blind: Some(out),
            ..
        } => crate::sweep::fit_blind(paths, game, model.as_deref(), rom.as_deref(), out),
        MechanicCmd::Sweep {
            kind: _,
            game,
            model,
            rom,
            no_clips,
            along,
            fit_blind: None,
            module,
        } => crate::sweep::jump(
            paths,
            &crate::sweep::Args {
                game,
                model: model.as_deref(),
                rom: rom.as_deref(),
                clips: !no_clips,
                along: along.as_deref(),
                module: module.as_deref(),
            },
        ),
        MechanicCmd::Harvest {
            game,
            recording,
            top,
            add,
        } => {
            let (v, text) = crate::harvest::harvest(paths, game, recording, *add, *top)?;
            Ok(Outcome::ok(v, text))
        }
        MechanicCmd::Triage {
            game,
            rows,
            budget,
            tries,
            leads,
            autoplay,
            autoplay_frames,
            decide,
            games,
            dry_run,
        } => triage::run(
            paths,
            &triage::Args {
                game,
                games: games.as_deref(),
                rows,
                budget: *budget,
                tries: *tries,
                leads: *leads,
                autoplay: autoplay.as_deref(),
                autoplay_frames: *autoplay_frames,
                decide,
                dry_run: *dry_run,
            },
        ),
        MechanicCmd::Contacts {
            game,
            mechanic,
            clip,
            rom,
        } => evidence::contacts(paths, game, mechanic, *clip, rom.as_deref()),
        MechanicCmd::Video {
            game,
            mechanic,
            clip,
            rom,
        } => evidence::clip_video(paths, game, mechanic, *clip, rom.as_deref()),
        MechanicCmd::Compare {
            game,
            mechanic,
            new,
            old,
        } => evidence::compare(paths, game, mechanic, *new, *old),
        MechanicCmd::ClipSave {
            game,
            mechanic,
            log,
            start,
            frames,
            note,
            by,
            replace,
        } => evidence::clip_save(
            paths,
            &evidence::ClipSave {
                game,
                mechanic,
                log,
                start: *start,
                frames: *frames,
                note,
                by,
                replace: *replace,
            },
        ),
        MechanicCmd::Autoplay { args } => autoplay::run(args),
        MechanicCmd::Leads { game, top, add } => {
            if !name_ok(game) {
                bail!("a game name is lower-case letters, digits and dashes: {game}");
            }
            let games = crate::roms_cmd::games_dir(None)
                .context("no games checkout found: set GP_GAMES_DIR")?;
            let game_dir = crate::labels::game_folder(&games, game)
                .with_context(|| format!("no game {game} in {}", games.display()))?;
            let rom = crate::clip_score::rom_of(paths, &game_dir, None)?;
            let (all, summary) = crate::leads::leads(&paths.home, &rom, game)?;
            let shown: Vec<Value> = all.iter().take(*top).cloned().collect();
            let mut text = format!(
                "{} clips ({} frames) ran {} of {} routines ({} of {} code bytes); stage 0's runs wrote {} RAM bytes, {} of them no clip wrote.\n",
                summary["clips"],
                summary["frames"],
                summary["routines_in_clips"],
                summary["routines"],
                summary["code_bytes_in_clips"],
                summary["code_bytes"],
                summary["ram_written_by_stage0"],
                summary["ram_no_clip_wrote"]
            );
            for (n, l) in shown.iter().enumerate() {
                let _ = writeln!(
                    text,
                    "{}. [{}] {}",
                    n + 1,
                    l["kind"].as_str().unwrap_or(""),
                    l["lead"].as_str().unwrap_or("")
                );
            }
            if *add {
                let f = paths.home.join("mechanics").join(game).join("queue.json");
                update_queue(&f, |q| {
                    let mut k = q.len();
                    for l in shown.iter().filter(|l| l["kind"] != json!("open")) {
                        k += 1;
                        let name = format!("lead-{k}");
                        if q.iter().any(|r| r["mechanic"] == json!(name)) {
                            continue;
                        }
                        q.push(json!({"mechanic": name, "status": "next", "note": l["lead"]}));
                    }
                    Ok(())
                })?;
                text.push_str("added to the queue as next\n");
            }
            Ok(Outcome::ok(
                json!({"summary": summary, "leads": shown}),
                text,
            ))
        }
    }
}

/// `gp mechanic wait`: polls the session until it is the agent's turn.
fn wait(paths: &Paths, game: &str, mechanic: Option<&str>) -> Result<Outcome> {
    let open_now = || -> Result<String> {
        match mechanic {
            Some(m) => Ok(m.to_owned()),
            None => current(paths, game),
        }
    };
    let m0 = open_now()?;
    let s = Session::open(paths, game, &m0)?;
    let from = s.turns()?.len();
    loop {
        let m = open_now()?;
        if m != m0 {
            let v = Session::open(paths, game, &m)?.state()?;
            return Ok(Outcome::ok(v.clone(), show_text(&v)));
        }
        let v = s.state()?;
        let n = v["talk"].as_array().map_or(0, Vec::len);
        if n > from && v["waiting_for"] == "agent" {
            return Ok(Outcome::ok(v.clone(), show_text(&v)));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// What `gp mechanic queue` changes on a row.
struct RowChange<'a> {
    status: Option<&'a str>,
    note: Option<&'a str>,
    /// The row's sentence for a person (`plain`), kept until replaced.
    plain: Option<&'a str>,
    worker: Option<&'a str>,
    known: &'a [String],
    reads: &'a [String],
    opens: &'a [String],
    out_of_scope: Option<&'a str>,
    in_scope: bool,
    repo: Option<&'a str>,
    /// The clip the person judges on (row_clip's object).
    clip: Option<&'a Value>,
    no_clip: bool,
    /// The row's target (crate::scoreboard::parse_target's words).
    target: Option<&'a str>,
    no_target: bool,
    /// What would measure a row with no target.
    measure_needed: Option<&'a str>,
    /// The row it is parked on (ROW or GAME/ROW; crate::mechanic::waits).
    waits_on: Option<&'a str>,
    /// Why the row is parked in line (`--parked`).
    parked: Option<&'a str>,
    /// What the park waits on (`--blocker`, crate::mechanic::blocker).
    blocker: Option<&'a str>,
    no_wait: bool,
    /// Why the row is marked iterating (`--iterating`): no worker gates it
    /// (gp_mcp::iterating).
    iterating: Option<&'a str>,
    /// The folders its work is in (`--iterating-on`).
    iterating_on: &'a [String],
    /// Take the iterating mark off (`--no-iterating`), and the row's batch
    /// (rows filed before batches were deleted).
    no_iterating: bool,
    /// The games checkout, for the game's scoreboard.
    games: Option<&'a std::path::Path>,
    /// Run as a loop step's (GP_STEP): a row goes done only once its look
    /// is locked (unlocked_look). A row asks the person only about a look
    /// with or without it (worker_ask_refused).
    under_step: bool,
    /// Set by a loop worker (GP_WORKER): its done is refused while gp
    /// serve's background keeps scores of the row's clips short of the
    /// bars (scores::short_clips).
    by_worker: bool,
}

#[cfg(test)]
impl RowChange<'static> {
    /// A change of nothing, for a test to set its fields on.
    fn blank() -> Self {
        RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: &[],
            reads: &[],
            opens: &[],
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: &[],
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        }
    }
}

/// What a park puts in front of a row's note: "Parked: WHY. ".
fn parked_words(why: &str) -> String {
    format!("Parked: {}. ", why.trim().trim_end_matches('.'))
}

/// Row `r`'s note without its park's words in front.
pub(crate) fn unparked_note(r: &Value) -> String {
    let note = r["note"].as_str().unwrap_or("");
    match r["parked"].as_str() {
        Some(w) => note
            .strip_prefix(&parked_words(w))
            .map_or(note, str::trim_start)
            .to_owned(),
        None => note.to_owned(),
    }
}

/// Parks row `r` in line on purpose, as `gp mechanic queue --status "in
/// line" --parked WHY` does: "Parked: WHY." before its note (an earlier
/// park's words taken off), `parked` and `parked_ms` set, its worker gone,
/// and what it waits on as `blocker` (crate::mechanic::blocker; None for a
/// row that waits on another, whose `waits_on` says so).
pub(crate) fn park_row(r: &mut Value, why: &str, blocker: Option<&str>) {
    let bare = unparked_note(r);
    let Some(o) = r.as_object_mut() else { return };
    let lead = parked_words(why);
    let n = if bare.is_empty() {
        lead.trim_end().to_owned()
    } else {
        format!("{lead}{bare}")
    };
    o.insert("status".into(), json!("in line"));
    o.insert("note".into(), json!(n));
    o.insert("parked".into(), json!(why.trim()));
    o.insert("parked_ms".into(), json!(gp_mcp::asks::now_ms()));
    match blocker {
        Some(b) => o.insert("blocker".into(), json!(b)),
        None => o.remove("blocker"),
    };
    o.remove("worker");
}

/// Whether row `r` is parked in line on purpose: with `--parked`, a wait
/// on another row, a note that starts "Parked:" (gp mechanic propose
/// --parked), or by the person stopping its worker.
pub(crate) fn is_parked(r: &Value) -> bool {
    r["status"] == json!("in line")
        && (r.get("parked").is_some()
            || r.get("waits_on").is_some()
            || r["note"].as_str().is_some_and(|n| n.starts_with("Parked:")))
}

/// Whether `gp mechanic queue GAME ROW --status S` leaves row `r`'s status
/// as it was (S is its status now): a note or plain words changed beside
/// the same status move nothing in the loop, so it isn't a hand fix
/// (crate::trouble::status_by_hand). On 2026-11-22 the session added the
/// owner's words to fill-speed-when-played, already next, with --status
/// next and a note, and a trouble row was filed for it.
fn status_kept(r: &Value, status: &str) -> bool {
    r["status"].as_str() == Some(status)
}

/// Whether `gp mechanic say` on row `mechanic` of `game` leaves the row's
/// status as it is: said from outside the loop's steps (`in_step` false:
/// the session, passing on the person's words) on a row next or in line,
/// the turn is a word for the row's next worker, and the row stays the
/// runner's. On 2026-11-22 the session's say on shoved-bartender-head-wraps
/// set it asking you (its note asks for a card), and setting it next again
/// by hand filed a trouble row (crate::trouble::status_by_hand).
fn say_keeps_status(paths: &Paths, game: &str, mechanic: &str, in_step: bool) -> bool {
    if in_step {
        return false;
    }
    let Ok(f) = queue_file(paths, game) else {
        return false;
    };
    read_queue(&f)
        .iter()
        .find(|r| r["mechanic"] == json!(mechanic))
        .is_some_and(|r| matches!(r["status"].as_str(), Some("next" | "in line")))
}

/// Why an agent (a loop worker or the session) may not leave row `r` asking
/// the person, or None: only a
/// look asks the owner (a clip on the row for them to watch, or a card for
/// their YES, which the page shows on its own). A question about tools,
/// routing or how to do the work is the worker's to decide (owner,
/// ask-only-about-looks). `card` is how the row's newest card stands
/// (serve::runner::card_stands), None with no card: a row with no clip asks
/// only while its card is in play, since the page shows that card with YES
/// and NO and nothing else to answer. On 2026-11-23 a worker set
/// trouble-the-page-showed-the-person-an-error-78288a asking you after its
/// fix card had landed, and YOUR TURN asked the owner "What should happen
/// with it?" (trouble-rows-dont-ask-the-person-open-questions).
pub(crate) fn worker_ask_refused(r: &Value, card: Option<&str>) -> Option<String> {
    if r["status"] != json!("asking you") || r.get("clip").is_some() {
        return None;
    }
    Some(match card {
        Some("in play") => return None,
        Some("passed") => "its card already ran on the person's YES, so there is nothing left to ask them about it: go on with the row's work (that card was one step of it), and raise the next card, or set the row done (--status done --note WHAT LANDED) when nothing is left".to_owned(),
        Some(k @ "landed") => format!(
            "its card already {k} on the person's YES, so there is nothing left to ask them: set the row done (--status done --note WHAT LANDED), or \"in line\" when its target closes it"
        ),
        Some(k) => format!(
            "its newest card is gone from the person's page ({}): there is nothing on the page for them to answer. Make the change again and raise a new card first, or set the row next with why",
            match k {
                "no" => "they said NO",
                "failed" => "it failed on their YES",
                _ => "it ran out unanswered",
            }
        ),
        None => "a worker asks the person only about a look: give the row the clip that shows it (--clip N --frames A-B --look THEME), or commit the change first and then set the row asking you. A question about the tools, the routing or how to do the work is yours: pick, say why in --note, and go on (--status next, or carry on in this step)".to_owned(),
    })
}

/// Why a worker may not set row `r` of `game` done, or None: it has a look
/// in the game's own pictures to lock, and the games checkout `games`
/// (default $GP_GAMES_DIR) has no approved.toml look of it on its main
/// (crate::approved::landed_looks, saved), so a worker's approve in its own
/// worktree doesn't count. A lock is in only once the model gate landed
/// it, and then the runner closes the row itself (settle_saved); on
/// 2026-11-22 a worker said Locked on confirm-second-bonus-round after its
/// lock's gate failed, and the session saved it by hand.
fn unlocked_look(game: &str, r: &Value, games: Option<&std::path::Path>) -> Option<String> {
    let c = &r["clip"];
    if c["look"] != json!("game") || !(c["id"].is_string() || c["n"].is_u64()) {
        return None;
    }
    let looks = crate::approved::landed_looks(games, game);
    if crate::approved::saved(game, r, &looks).is_some() {
        return None;
    }
    Some(format!(
        "its look ({}) isn't locked: approved.toml on the games checkout's main saves no look of it on this row (gp mechanic approve in a worktree lands nothing). A lock is in when its commit lands on main, and then the row closes itself; commit the lock and set the row \"in line\". A row whose look isn't to be locked takes --no-clip with the done",
        clip_words(c)
    ))
}

/// A row's clip, as the screen page reads it: `{"n": N}` (with
/// `"mechanic"` for another row's) or `{"id": CORPUS-ID}`, with `from` and
/// `to` (frames from the clip's start) and `look` (a theme, or game).
fn row_clip(clip: &str, frames: Option<&str>, look: Option<&str>) -> Result<Value> {
    let clip = clip.trim();
    let mut v = if let Ok(n) = clip.parse::<u64>() {
        json!({"n": n})
    } else if let Some((m, n)) = clip.split_once('/')
        && let Ok(n) = n.parse::<u64>()
    {
        if !name_ok(m) {
            bail!("--clip ROW/N: {m} isn't a row's name");
        }
        json!({"mechanic": m, "n": n})
    } else if !clip.is_empty() && clip.chars().all(id_char) {
        json!({"id": clip})
    } else {
        bail!("--clip is N, ROW/N or a corpus clip's id (rooftop.l1.001): {clip}");
    };
    if let Some(f) = frames {
        let num = |s: &str| s.trim().parse::<u64>().ok();
        let (a, b) = match f.split_once('-') {
            Some((a, b)) => (num(a), num(b)),
            None => (num(f), num(f)),
        };
        let (Some(a), Some(b)) = (a, b) else {
            bail!("--frames is A-B or A, frames from the clip's start: {f}");
        };
        if b < a {
            bail!("--frames {f}: the last frame is before the first");
        }
        v["from"] = json!(a);
        v["to"] = json!(b);
    }
    if let Some(l) = look.map(str::trim).filter(|l| !l.is_empty()) {
        if let Some((id, dir)) = look_folder(l) {
            v["look"] = json!(id);
            v["look_dir"] = json!(dir.display().to_string());
        } else if name_ok(l) {
            v["look"] = json!(l);
        } else {
            bail!(
                "--look is a theme's name, game, or a theme's folder (holding theme/look.txt or look.txt): {l}"
            );
        }
    }
    Ok(v)
}

/// A `--look` that is a theme's folder (its package folder holding
/// theme/look.txt, or the folder holding look.txt): the id the screen
/// offers it by, its folder's name made one (the package folder's for a
/// theme/ folder), and the folder made absolute. gp serve reads the folder
/// on each load, so LOOK AT IT shows the theme as it is on disk.
fn look_folder(l: &str) -> Option<(String, std::path::PathBuf)> {
    if l == "game" {
        return None;
    }
    let dir = std::fs::canonicalize(l).ok()?;
    crate::journeys::look_dir(&dir)?;
    let named = if dir.ends_with("theme") && dir.join(gp_present::looks::LOOK_FILE).is_file() {
        dir.parent()?
    } else {
        &dir
    };
    let mut id: String = named
        .file_name()?
        .to_string_lossy()
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9' | '_') => c,
            _ => '-',
        })
        .collect();
    id.truncate(64);
    (name_ok(&id) && id != "game").then_some((id, dir))
}

/// A letter of a corpus clip's id: rooftop.l1.001.
fn id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._-".contains(c)
}

/// A row's clip in words: "clip 1 of get-ready-screen, frames 200 to 230,
/// in dusk".
fn clip_words(cl: &Value) -> String {
    let mut s = match (cl["id"].as_str(), cl["n"].as_u64()) {
        (Some(id), _) => format!("corpus clip {id}"),
        (None, Some(n)) => match cl["mechanic"].as_str() {
            Some(m) => format!("clip {n} of {m}"),
            None => format!("clip {n}"),
        },
        _ => "a clip".to_owned(),
    };
    match (cl["from"].as_u64(), cl["to"].as_u64()) {
        (Some(a), Some(b)) if a == b => s.push_str(&format!(", frame {a}")),
        (Some(a), Some(b)) => s.push_str(&format!(", frames {a} to {b}")),
        _ => {}
    }
    if let Some(l) = cl["look"].as_str() {
        s.push_str(&format!(", in {l}"));
    }
    s
}

/// What [`ask_in_talk`] did for a row set asking.
enum Asked {
    /// Nothing to do: the row doesn't ask with a clip, or its talk has a
    /// turn already.
    No,
    /// The row has no sentence (`plain`) to ask with.
    NoWords,
    /// The sentence went in the talk as this turn.
    Turn(usize),
}

/// A row that `gp mechanic queue` set asking you, with a clip and no turn
/// in its talk, asks in its talk: its session is made from the row when it
/// has none and its plain sentence is the agent's turn, as `gp mechanic
/// say GAME ROW SENTENCE` writes it. The page lists a row's question from
/// its talk, and `api/screen/clips` lists no row without a session, so a
/// row queued asking with a clip and no say never showed under YOUR TURN
/// (GitHub issue 125). A row asking on its card alone is left: the page
/// shows the card.
fn ask_in_talk(paths: &Paths, game: &str, m: &str) -> Result<Asked> {
    let row = read_queue(&queue_file(paths, game)?)
        .into_iter()
        .find(|r| r["mechanic"] == json!(m));
    let Some(row) = row.filter(|r| r["status"] == json!("asking you") && r.get("clip").is_some())
    else {
        return Ok(Asked::No);
    };
    if Session::exists(paths, game, m)? && !Session::open(paths, game, m)?.turns()?.is_empty() {
        return Ok(Asked::No);
    }
    let Some(plain) = row["plain"]
        .as_str()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    else {
        return Ok(Asked::NoWords);
    };
    let none: &[String] = &[];
    let s = Session::open_or_make(paths, game, m)?;
    let n = s.turn(json!({"by": "agent", "text": plain, "choices": none,
        "show": null, "against": null, "facts": none}))?;
    Ok(Asked::Turn(n))
}

fn queue(paths: &Paths, game: &str, mechanic: Option<&str>, c: &RowChange) -> Result<Outcome> {
    let f = queue_file(paths, game)?;
    let mut hint: Option<String> = None;
    // The row as it was before this call changed it (None: not in the log).
    let mut before: Option<Value> = None;
    let board = c
        .games
        .and_then(|g| crate::scoreboard::board(&paths.home, g, game));
    if let Some(t) = c.target {
        crate::scoreboard::check_target(board.as_ref(), game, t).map_err(anyhow::Error::msg)?;
    }
    if let Some(why) = c.parked {
        if c.status != Some("in line") {
            bail!("--parked parks the row: give it --status \"in line\"");
        }
        if why.trim().is_empty() {
            bail!("a parked row says why it waits (--parked WHY)");
        }
    }
    // A park names what it waits on, and one on the person something their
    // page shows them (no-row-parked-on-owner).
    blocker::check_given(c.parked, c.blocker, c.waits_on.is_some())?;
    if let (Some(k), Some(m)) = (c.blocker, mechanic) {
        let card = (k == "card")
            .then(|| crate::serve::runner::row_card(&paths.home, game, m, gp_mcp::asks::now_ms()))
            .flatten()
            .map(|(_, s)| s);
        let iterating = c.iterating.is_some()
            || read_queue(&f)
                .iter()
                .any(|r| r["mechanic"] == json!(m) && r.get("iterating").is_some());
        if let Some(why) = blocker::refused(k, card, iterating) {
            bail!("{m}: {why}");
        }
    }
    // A wait names a row there is, not the row itself, and parks it.
    let wait = match (c.waits_on, mechanic) {
        (Some(w), Some(m)) => {
            if c.status != Some("in line") {
                bail!("--waits-on parks the row: give it --status \"in line\"");
            }
            let (wg, wr) = waits::parse(game, w)?;
            if wg == game && wr == m {
                bail!("{m} can't wait on itself");
            }
            if !waits::exists(&paths.home, &wg, &wr) {
                bail!("--waits-on {w}: {wg} has no row {wr} in its quest log or its archive");
            }
            Some(format!("{wg}/{wr}"))
        }
        _ => None,
    };
    if let Some(m) = mechanic
        && (c.status.is_some()
            || !c.known.is_empty()
            || !c.reads.is_empty()
            || !c.opens.is_empty()
            || c.out_of_scope.is_some()
            || c.repo.is_some()
            || c.clip.is_some()
            || c.no_clip
            || c.in_scope
            || c.target.is_some()
            || c.no_target
            || c.measure_needed.is_some()
            || c.plain.is_some()
            || c.no_wait
            || c.iterating.is_some()
            || c.no_iterating)
    {
        if !name_ok(m) {
            bail!("a mechanic name is lower-case letters, digits and dashes: {m}");
        }
        let measure_required = gp_mcp::steps::settings(&paths.home).runner.measure_required;
        // A row set asking the person with a clip asks a question they can
        // read and answer by watching: none in words is refused (the page
        // would have nothing to list under YOUR TURN, GitHub issue 125), and
        // so is one about the work (GitHub issue 199).
        if c.status == Some("asking you") {
            let mut after = read_queue(&f)
                .into_iter()
                .find(|r| r["mechanic"] == json!(m))
                .unwrap_or_else(|| json!({"mechanic": m}));
            after["status"] = json!("asking you");
            if let Some(cl) = c.clip {
                after["clip"] = cl.clone();
            }
            if c.no_clip
                && let Some(o) = after.as_object_mut()
            {
                o.remove("clip");
            }
            if let Some(p) = c.plain {
                after["plain"] = json!(p);
            }
            if let Some(n) = c.note {
                after["note"] = json!(n);
            }
            if after.get("clip").is_some_and(Value::is_object) {
                match row_asks::words_of(&after) {
                    None => bail!(
                        "{m} would ask the person with a clip and no question in words, so YOUR TURN would have nothing to list: give the row its sentence with the status (--plain WORDS: what to watch for in the clip)"
                    ),
                    Some(w) => {
                        if let Some(word) = gp_mcp::asks::question::invisible(&w) {
                            bail!(
                                "{m}: its question asks about the work (\"{word}\"), which the person can't see: decide it yourself or with a check, and ask them only about what the clip shows"
                            );
                        }
                    }
                }
            }
        }
        // A row taken to work on is claimed for its worker (crate::claims,
        // GitHub issue 215), and refused while another writer holds it.
        let took = claim_row(&paths.home, game, m, c.status, c.worker)?;
        let wrote = update_queue(&f, |q| {
            before = q.iter().find(|r| r["mechanic"] == json!(m)).cloned();
            if !q.iter().any(|r| r["mechanic"] == json!(m)) {
                if c.status.is_none() {
                    bail!("{m} isn't in the quest log: give it a --status");
                }
                // An archived row taken up again comes back with its history.
                let back = archive::bring_back(&paths.home, game, |r| r["mechanic"] == json!(m))?;
                q.push(back.unwrap_or_else(|| json!({"mechanic": m})));
            }
            let r = q
                .iter_mut()
                .find(|r| r["mechanic"] == json!(m))
                .expect("just added");
            if let Some(st) = c.status {
                // A row the person wrote on the page keeps their words (asked)
                // when the agent's note takes its place, so the page can say
                // who wrote which.
                if r["by"] == json!("person")
                    && r.get("asked").is_none()
                    && let Some(o) = r.as_object_mut()
                {
                    let said = o.get("note").cloned().unwrap_or(json!(""));
                    o.insert("asked".into(), said);
                }
                r["status"] = json!(st);
                // Set in line, the row is parked from now: the person's words
                // before this don't give it a worker, words after do
                // (crate::steps::row_steps).
                if st == "in line" {
                    r["parked_ms"] = json!(gp_mcp::asks::now_ms());
                }
                // The note stays unless a new one is given: a status alone
                // doesn't wipe what the row knows.
                if let Some(n) = c.note {
                    r["note"] = json!(n);
                }
                // A deliberate park says why in front of the note, and is kept
                // as `parked` so a later park replaces its words; another status,
                // or a new note, ends it (and takes its words off a kept note).
                match c.parked.filter(|_| st == "in line") {
                    Some(why) => park_row(r, why, c.blocker),
                    None if st != "in line" || c.note.is_some() => {
                        if c.note.is_none() {
                            let bare = unparked_note(r);
                            r["note"] = json!(bare);
                        }
                        if let Some(o) = r.as_object_mut() {
                            o.remove("parked");
                            o.remove("blocker");
                        }
                    }
                    None => {}
                }
                if let Some(o) = r.as_object_mut() {
                    // A row asking the person keeps the name of a session
                    // handling it, so their answer goes to that session and
                    // not to a worker the runner starts (GitHub issue 125).
                    let kept = |w: &&str| {
                        st == "agent working" || (st == "asking you" && !w.starts_with("loop-"))
                    };
                    match c.worker.filter(kept) {
                        Some(w) => o.insert("worker".into(), json!(w)),
                        None => o.remove("worker"),
                    };
                }
            }
            for (k, v) in [("known", c.known), ("read", c.reads), ("open", c.opens)] {
                if !v.is_empty() {
                    r[k] = json!(v);
                }
            }
            if let Some(o) = r.as_object_mut() {
                match c.repo {
                    Some("tools") => {
                        o.insert("repo".into(), json!("tools"));
                    }
                    Some(_) => {
                        o.remove("repo");
                    }
                    None => {}
                }
                if let Some(why) = c.out_of_scope {
                    o.insert("scope".into(), json!("out"));
                    o.insert("scope_why".into(), json!(why));
                }
                if c.in_scope {
                    o.remove("scope");
                    o.remove("scope_why");
                }
                if let Some(cl) = c.clip {
                    o.insert("clip".into(), cl.clone());
                }
                if c.no_clip {
                    o.remove("clip");
                }
                if let Some(t) = c.target {
                    o.insert("target".into(), json!(t.trim()));
                    o.remove("measure_needed");
                }
                if c.no_target {
                    o.remove("target");
                    o.remove("awaiting_measure");
                }
                if let Some(w) = c.measure_needed {
                    o.insert("measure_needed".into(), json!(w.trim()));
                }
                match c.plain.map(str::trim) {
                    Some("") => {
                        o.remove("plain");
                    }
                    Some(p) => {
                        o.insert("plain".into(), json!(p));
                    }
                    None => {}
                }
                // Iterating: no worker gates it until the person says to
                // (gp_mcp::iterating). A status doesn't end it; --no-iterating
                // or the row's LAND IT does.
                if let Some(why) = c.iterating {
                    let why = why.trim();
                    if why.is_empty() {
                        bail!("an iterating row says why (--iterating WHY)");
                    }
                    o.insert("iterating".into(), json!(why));
                    let on: Vec<&str> = c
                        .iterating_on
                        .iter()
                        .map(|p| p.trim().trim_matches('/'))
                        .filter(|p| !p.is_empty())
                        .collect();
                    if on.is_empty() {
                        o.remove("iterating_on");
                    } else {
                        o.insert("iterating_on".into(), json!(on));
                    }
                }
                if c.no_iterating {
                    o.remove("iterating");
                    o.remove("iterating_on");
                    o.remove("batch");
                }
                // A status set without a wait ends the row's wait.
                match &wait {
                    Some(w) => {
                        if o.get("waits_on") != Some(&json!(w)) {
                            o.insert("waits_since".into(), json!(gp_mcp::asks::now_ms()));
                        }
                        o.insert("waits_on".into(), json!(w));
                    }
                    None if c.status.is_some() || c.no_wait => {
                        o.remove("waits_on");
                        o.remove("waits_since");
                    }
                    None => {}
                }
            }
            // A row with a target is done only when the measure gets there: a
            // worker's word doesn't close it.
            let r = q
                .iter()
                .find(|r| r["mechanic"] == json!(m))
                .expect("just changed");
            if c.status == Some("done")
                && let Some(t) = r["target"].as_str()
            {
                crate::scoreboard::may_close(board.as_ref(), t)
                    .map_err(|e| anyhow::anyhow!("{m}: {e}"))?;
            }
            // A worker doesn't close a row whose clips gp serve's background
            // scores short of the bars: the game isn't published until every
            // clip is exact, and a closed row is one nothing takes up again.
            // With no score kept, nothing is known and nothing is refused.
            if c.status == Some("done")
                && c.by_worker
                && let Some(g) = c.games
            {
                let short = scores::short_clips(paths, g, game, Some(m));
                if !short.is_empty() {
                    let ids: Vec<&str> = short.iter().map(|(id, _)| id.as_str()).collect();
                    bail!(
                        "{m} can't be marked done: {} of its clips don't meet the bars on gp serve's kept scores ({}), and {game} isn't published until every clip does. Leave it next with what is known, or park it in line with why",
                        ids.len(),
                        ids.join(", ")
                    );
                }
            }
            if c.under_step
                && c.status == Some("done")
                && let Some(why) = unlocked_look(game, r, c.games)
            {
                bail!("{m}: {why}");
            }
            // A row set next with no measure would sit unrun: the runner
            // starts no worker on it while measure_required is on
            // (tools-row-needs-measure). Refused, so whoever sets it gives
            // it one there and then, not by a hint they may not read.
            if r["status"] == json!("next")
                && (c.status == Some("next") || c.no_target)
                && crate::steps::no_measure(r)
                && measure_required
            {
                bail!(
                    "{m} can't be next with no measure: the runner starts no worker on a row with neither a target nor words for what would measure it. Give it a target on a line of the scoreboard (--target \"LINE sprites at least N of M\"), or say what would measure it (--measure-needed WORDS)"
                );
            }
            if r["status"] != json!("done")
                && r.get("target").is_none()
                && r.get("measure_needed").is_none()
            {
                hint = Some(format!(
                    "{m} has no target: give it one on a line of the scoreboard (--target \"LINE sprites at least N of M\"), or say what would measure it (--measure-needed WORDS)"
                ));
            }
            // A question for the person with nothing to look at is refused,
            // from a step or not (the session is an agent too:
            // worker-ask-needs-a-clip-everywhere), unless its card is on the
            // page; with a card and no clip, say how to give it one, since
            // the page sets the clip up from the row.
            let r = q
                .iter()
                .find(|r| r["mechanic"] == json!(m))
                .expect("just changed");
            let card = (r["status"] == json!("asking you") && r.get("clip").is_none())
                .then(|| {
                    crate::serve::runner::row_card(&paths.home, game, m, gp_mcp::asks::now_ms())
                })
                .flatten()
                .map(|(_, s)| s);
            if let Some(why) = worker_ask_refused(r, card) {
                bail!("{m}: {why}");
            }
            if r["status"] == json!("asking you") && r.get("clip").is_none() {
                hint = Some(format!(
                    "{m} asks the person without a clip: when they are to judge something they can see, give the row the clip that shows it (--clip N --frames A-B --look THEME), and the page sets it up on the screens"
                ));
            }
            Ok(())
        });
        if let Err(e) = wrote {
            if let Some(holder) = took {
                crate::claims::release(&paths.home, &crate::claims::row_asset(game, m), &holder);
            }
            return Err(e);
        }
        // A report from play closes with its row (play_report.rs): here at
        // once, as gp mechanic start's half-minute tick would.
        if c.status == Some("done")
            && let Some(g) = c.games
            && let Err(e) = play_report::close_with_rows(paths, game, &g.join(game))
        {
            eprintln!("gp mechanic: {m}'s report couldn't be closed: {e:#}");
        }
        // A row set asking with a clip and nothing in its talk gets its
        // sentence there as the question (GitHub issue 125).
        let asked = match c.status {
            Some("asking you") => ask_in_talk(paths, game, m)?,
            _ => Asked::No,
        };
        if let Asked::NoWords = asked {
            hint = Some(format!(
                "{m} asks the person with a clip and no question in its talk, so the page doesn't list it under YOUR TURN: give the row its sentence (--plain WORDS) with the status, or ask with gp mechanic say {game} {m} WORDS"
            ));
        }
        // The row's question is its one ask: raised while it asks, closed
        // once it doesn't (GitHub issue 210).
        let now_row = read_queue(&f)
            .into_iter()
            .find(|r| r["mechanic"] == json!(m))
            .unwrap_or(Value::Null);
        let ask = row_asks::sync_row(&paths.home, game, &now_row);
        // The person's answer sets a row with no worker named next, and the
        // loop's runner starts a worker on it: said, so a session handling
        // the row names itself (GitHub issue 125).
        let answer_goes = (c.status == Some("asking you")
            && now_row["worker"].as_str().is_none_or(|w| w.trim().is_empty())
            && gp_mcp::steps::settings(&paths.home).runner.on)
            .then(|| {
                format!(
                    "when the person answers, {m} goes to next and the loop's runner starts a worker on it; a session handling the row itself gives --worker NAME with the status, and their answer comes to it"
                )
            });
        // On filing or changing a row: whether the loop's runner takes it,
        // and if not exactly why (crate::loop_cmd::runner_takes, by the
        // runner's own notion of open and taken).
        let runner_says = crate::loop_cmd::runner_takes(paths, c.games, game, m);
        // A write replies with its own row, not the whole quest log (56 KB
        // for a game of 60 rows: queue-write-replies-with-its-row).
        let after = read_queue(&f)
            .into_iter()
            .find(|r| r["mechanic"] == json!(m))
            .unwrap_or(Value::Null);
        let changed = row_changes(before.as_ref(), &after);
        let mut row = scores::scored_queue(&paths.home, game)
            .into_iter()
            .find(|r| r["mechanic"] == json!(m))
            .unwrap_or(after);
        crate::claims::mark_rows(
            &paths.home,
            game,
            std::slice::from_mut(&mut row),
            gp_mcp::asks::now_ms(),
        );
        if c.games.is_some()
            && let Some(t) = row["target"].as_str()
        {
            row["target_says"] = json!(crate::scoreboard::target_says(board.as_ref(), t));
        }
        let mut text = row_line(&row);
        let names: Vec<&str> = changed
            .as_object()
            .map(|o| o.keys().map(String::as_str).collect())
            .unwrap_or_default();
        text.push_str(&if names.is_empty() {
            "\nchanged: nothing".to_owned()
        } else {
            format!("\nchanged: {}", names.join(", "))
        });
        text.push_str(&format!("\nrunner: {runner_says}"));
        if let Some(c) = row.get("claim").filter(|c| c.is_object()) {
            let c: Option<crate::claims::Claim> = serde_json::from_value(c.clone()).ok();
            if let Some(c) = c {
                text.push_str(&format!("\nclaim: {}", c.words()));
            }
        }
        let mut v = json!({"row": row, "changed": changed, "runner": runner_says, "hint": hint});
        if let Some(a) = &ask {
            text.push_str(&format!(
                "\nask {}: {}",
                gp_mcp::asks::short_of(a),
                a["says"].as_str().unwrap_or("")
            ));
            v["ask"] = a.clone();
        }
        if let Some(w) = &answer_goes {
            text.push_str(&format!("\nanswer: {w}"));
            v["answer_goes"] = json!(w);
        }
        if let Asked::Turn(n) = asked {
            text.push_str(&format!(
                "\nasked: the row's sentence is turn {n} of its talk, the question the page lists under YOUR TURN"
            ));
            v["asked_turn"] = json!(n);
        }
        if let Some(h) = &hint {
            text.push_str(&format!("\nhint: {h}"));
        }
        return Ok(Outcome::ok(v, text));
    }
    let mut q = scores::scored_queue(&paths.home, game);
    crate::claims::mark_rows(&paths.home, game, &mut q, gp_mcp::asks::now_ms());
    // The target as this call's games checkout measures it.
    if c.games.is_some() {
        for r in &mut q {
            if let Some(t) = r["target"].as_str() {
                r["target_says"] = json!(crate::scoreboard::target_says(board.as_ref(), t));
            }
        }
    }
    let text = q.iter().map(row_line).collect::<Vec<_>>().join("\n");
    Ok(Outcome::ok(json!({"queue": q}), text))
}

/// The claim a status write makes on row `m` of `game` (crate::claims):
/// "agent working" claims it for `worker` (or this process's `GP_WORKER`,
/// else "a session") for [`crate::claims::SESSION_FOR_MS`], and is refused
/// while another writer holds it; the holder's claim already there is
/// kept as it is (a loop worker's, which gp serve's process holds). Any
/// other status releases the row's claim when the caller holds it, or
/// when a session (not a loop worker, whose claim ends with it) does.
/// Ok with the holder whose claim this write took, None when it took none.
fn claim_row(
    home: &std::path::Path,
    game: &str,
    m: &str,
    status: Option<&str>,
    worker: Option<&str>,
) -> Result<Option<String>> {
    let Some(st) = status else {
        return Ok(None);
    };
    let now = gp_mcp::asks::now_ms();
    let asset = crate::claims::row_asset(game, m);
    let me = std::env::var("GP_WORKER")
        .ok()
        .map(|w| w.trim().to_owned())
        .filter(|w| !w.is_empty());
    let held = crate::claims::of(home, &asset, now);
    if st != "agent working" {
        if let Some(c) = held
            && (me.as_deref() == Some(c.holder.as_str()) || !c.holder.starts_with("loop-"))
        {
            crate::claims::release(home, &asset, &c.holder);
        }
        return Ok(None);
    }
    let holder = worker
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .or(me)
        .unwrap_or_else(|| "a session".to_owned());
    if let Some(c) = &held {
        if c.holder == holder {
            return Ok(None);
        }
        bail!(
            "{m} is claimed: {}. Two writers don't work one row at once; take another row, or wait until its claim ends",
            c.words()
        );
    }
    let claim =
        crate::claims::Claim::new(&asset, &holder, 0, now + crate::claims::SESSION_FOR_MS, now);
    match crate::claims::take(home, &claim) {
        Ok(()) => Ok(Some(holder)),
        Err(crate::claims::NotTaken::Held(c)) => bail!(
            "{m} is claimed: {}. Two writers don't work one row at once; take another row, or wait until its claim ends",
            c.words()
        ),
        Err(e) => bail!("{m} was not claimed: {}", e.words()),
    }
}

/// What a write changed on a row: each field whose value differs, with
/// its value before and after (null where it wasn't there), by name.
fn row_changes(before: Option<&Value>, after: &Value) -> Value {
    let empty = serde_json::Map::new();
    let b = before.and_then(Value::as_object).unwrap_or(&empty);
    let a = after.as_object().unwrap_or(&empty);
    let mut keys: Vec<&String> = b.keys().chain(a.keys()).collect();
    keys.sort();
    keys.dedup();
    let mut out = serde_json::Map::new();
    for k in keys {
        let (was, is) = (b.get(k), a.get(k));
        if was != is {
            out.insert(
                k.clone(),
                json!({"before": was.cloned().unwrap_or(Value::Null), "after": is.cloned().unwrap_or(Value::Null)}),
            );
        }
    }
    Value::Object(out)
}

/// One row of the quest log in words, as `gp mechanic queue` lists it.
fn row_line(r: &Value) -> String {
    let mut l = format!(
        "{}: {}{}.",
        r["mechanic"].as_str().unwrap_or(""),
        r["status"].as_str().unwrap_or(""),
        r["worker"]
            .as_str()
            .map(|w| format!(" ({w})"))
            .unwrap_or_default()
    );
    if let Some(t) = r["note"].as_str().filter(|t| !t.is_empty()) {
        l.push(' ');
        l.push_str(t);
    }
    if r["scope"] == json!("out") {
        l.push_str(&format!(
            " (out of scope: {})",
            r["scope_why"].as_str().unwrap_or("")
        ));
    }
    if let Some(cl) = r.get("clip") {
        l.push_str(&format!("\n    to judge on: {}", clip_words(cl)));
    }
    let parked = r["status"] == json!("in line");
    if let Some(w) = r["waits_on"].as_str().filter(|_| parked) {
        let when = "the loop takes it up when that lands or is done";
        l.push_str(&format!("\n    waits on: {w} ({when})"));
    }
    if let Some(w) = r["iterating"].as_str() {
        l.push_str(&format!(
            "\n    iterating: {w} (no worker lands it until the person presses LAND IT on the row)"
        ));
    }
    if let Some(w) = blocker::words(r) {
        l.push_str(&format!("\n    {w}"));
    }
    if let Some(t) = r["target_says"].as_str() {
        l.push_str(&format!("\n    target: {t}"));
    } else if let Some(w) = r["measure_needed"].as_str() {
        l.push_str(&format!("\n    no measure yet; what would measure it: {w}"));
    }
    l
}

/// Each genre's quest log rows, in order (checklists.toml).
/// Opens a view of the editor (`gp serve` on `port`, started when none
/// answers): asks `path` (a POST with `body`, else a GET), and says the
/// view's address and `words` from the answer.
fn in_editor(
    paths: &Paths,
    games: Option<&std::path::Path>,
    port: u16,
    path: &str,
    body: &Value,
    words: impl FnOnce(&Value) -> (String, String),
) -> Result<Outcome> {
    crate::serve::ensure(paths, games, port)?;
    let (status, text) = if body.is_null() {
        crate::serve::call(port, "GET", path, "")?
    } else {
        crate::serve::call(port, "POST", path, &body.to_string())?
    };
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if status != 200 {
        anyhow::bail!(
            "the editor said {status}: {}",
            v["error"].as_str().unwrap_or(&text)
        );
    }
    let (query, said) = words(&v);
    let url = format!("http://127.0.0.1:{port}/{query}");
    Ok(Outcome::ok(
        json!({"url": url, "answer": v}),
        format!("{url}\n{said}"),
    ))
}

pub(crate) const CHECKLISTS: &str = include_str!("checklists.toml");

/// One row of a genre's checklist.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Row {
    pub row: String,
    pub what: String,
    /// What measures the row, when it isn't a scoreboard line on a corpus
    /// clip ({game} is the game's name).
    #[serde(default)]
    pub measure: Option<String>,
}

/// A genre's checklist from [`CHECKLISTS`].
pub(crate) fn checklist(genre: &str) -> Result<Vec<Row>> {
    let mut all: std::collections::BTreeMap<String, Vec<Row>> = toml::from_str(CHECKLISTS)?;
    match all.remove(genre) {
        Some(rows) => Ok(rows),
        None => bail!("no quest log checklist for the genre {genre}"),
    }
}

/// Seeds a game's quest log from its genre's checklist: each row it lacks
/// is added as "next" with its line and what would measure it (a line of
/// the game's scoreboard, once a clip shows it), and each row gets a session if it has
/// none. Rows already there are left as they are. Returns the quest log's
/// folder, the rows and how many were new.
pub(crate) fn seed_quest_log(
    paths: &Paths,
    game: &str,
    genre: &str,
    rom_sha: &str,
) -> Result<(PathBuf, Vec<Row>, usize)> {
    let rows = checklist(genre)?;
    let f = queue_file(paths, game)?;
    let added = update_queue(&f, |q| {
        let mut added = 0;
        for r in &rows {
            if !q.iter().any(|x| x["mechanic"] == json!(r.row)) {
                // No line can measure it before the first clip: the row says
                // what would, so it isn't closed on a worker's word alone.
                let measure = match &r.measure {
                    Some(m) => m.replace("{game}", game),
                    None => format!(
                        "a line of {game}/{} on the first corpus clip that shows {}",
                        crate::scoreboard::FILE,
                        r.row
                    ),
                };
                q.push(json!({
                    "mechanic": r.row, "status": "next", "note": r.what,
                    "measure_needed": measure,
                }));
                added += 1;
            }
        }
        Ok(added)
    })?;
    for r in &rows {
        Session::create(paths, game, &r.row, Some(&r.what), rom_sha)?;
    }
    let dir = f.parent().map(PathBuf::from).unwrap_or_default();
    Ok((dir, rows, added))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_paths as paths;

    /// A session taking a row a loop worker claims is refused, naming the
    /// worker; the worker's own write keeps its claim; another status from
    /// the session leaves the worker's claim, and a session's claim is
    /// released by the next status.
    #[test]
    fn a_row_another_writer_claims_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let now = gp_mcp::asks::now_ms();
        let asset = crate::claims::row_asset("test-hop", "hop");
        let worker =
            crate::claims::Claim::new(&asset, "loop-s1", u64::from(std::process::id()), 0, now);
        crate::claims::take(home, &worker).unwrap();
        let e = claim_row(
            home,
            "test-hop",
            "hop",
            Some("agent working"),
            Some("a-session"),
        )
        .unwrap_err()
        .to_string();
        assert!(
            e.contains("hop is claimed: loop-s1 holds row:test-hop/hop"),
            "{e}"
        );
        assert_eq!(
            claim_row(
                home,
                "test-hop",
                "hop",
                Some("agent working"),
                Some("loop-s1")
            )
            .unwrap(),
            None
        );
        claim_row(home, "test-hop", "hop", Some("next"), Some("a-session")).unwrap();
        assert_eq!(crate::claims::of(home, &asset, now).unwrap(), worker);
        // A session's own row.
        assert_eq!(
            claim_row(
                home,
                "test-hop",
                "run",
                Some("agent working"),
                Some("a-session")
            )
            .unwrap(),
            Some("a-session".to_owned())
        );
        let run = crate::claims::row_asset("test-hop", "run");
        assert_eq!(
            crate::claims::of(home, &run, now).unwrap().holder,
            "a-session"
        );
        claim_row(home, "test-hop", "run", Some("done"), None).unwrap();
        assert!(crate::claims::of(home, &run, now).is_none());
    }

    /// Every genre `gp game new` takes has a checklist of plain rows.
    #[test]
    fn every_genre_has_a_checklist() {
        let all: std::collections::BTreeMap<String, Vec<Row>> = toml::from_str(CHECKLISTS).unwrap();
        assert_eq!(
            all.keys().map(String::as_str).collect::<Vec<_>>(),
            {
                let mut g = crate::game_new::GENRES.to_vec();
                g.sort_unstable();
                g
            },
            "checklists.toml's genres are gp game new's"
        );
        for (g, rows) in &all {
            assert!(rows.len() >= 5, "{g}: {rows:?}");
            assert_eq!(rows[0].row, "title", "{g}");
            assert_eq!(
                rows.last().map(|r| r.row.as_str()),
                Some("sealed-run"),
                "{g}"
            );
            let mut seen = std::collections::BTreeSet::new();
            for r in rows {
                assert!(name_ok(&r.row), "{g}: {}", r.row);
                assert!(!r.what.is_empty(), "{g}: {}", r.row);
                assert!(seen.insert(&r.row), "{g}: {} twice", r.row);
            }
        }
        assert!(checklist("racing").is_err());
    }

    /// Seeding writes each row as next with a session, and seeding again
    /// adds nothing and keeps what changed.
    #[test]
    fn the_quest_log_is_seeded_once() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (dir, rows, added) = seed_quest_log(&p, "test-hop", "platformer", "ab").unwrap();
        assert_eq!(added, rows.len());
        let q = read_queue(&dir.join("queue.json"));
        assert_eq!(q.len(), rows.len());
        assert_eq!(q[2]["mechanic"], "jump");
        assert_eq!(q[2]["status"], "next");
        assert!(
            q.iter()
                .filter(|r| r["mechanic"] != "sealed-run")
                .all(|r| r["measure_needed"]
                    .as_str()
                    .is_some_and(|w| w.contains("test-hop/scoreboard.toml"))),
            "every seeded row says what would measure it: {q:?}"
        );
        // The last row is the sealed run, measured by gp sealed score.
        let last = q.last().unwrap();
        assert_eq!(last["mechanic"], "sealed-run");
        assert!(
            last["measure_needed"]
                .as_str()
                .is_some_and(|w| w.contains("gp sealed score") && w.contains("sealed/test-hop/")),
            "{last}"
        );
        let s = Session::open(&p, "test-hop", "jump").unwrap();
        let v = s.state().unwrap();
        assert_eq!(v["prompt"], rows[2].what);
        assert_eq!(v["rom"], "ab");
        let mut q = q;
        q[2]["status"] = json!("done");
        write_queue(&dir.join("queue.json"), &q).unwrap();
        let (_, _, added) = seed_quest_log(&p, "test-hop", "platformer", "ab").unwrap();
        assert_eq!(added, 0);
        assert_eq!(read_queue(&dir.join("queue.json"))[2]["status"], "done");
    }

    /// The session's say on a row next or in line is a word for its next
    /// worker and leaves the row as it is, even when its note asks for a
    /// card; on a row agent working, or from a step, it asks as before.
    #[test]
    fn a_say_from_the_session_leaves_a_next_row_next() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let note = "Bring a card with LOOK AT IT on those frames.";
        let s = Session::create(&p, "test-hop", "head", None, "ab").unwrap();
        let f = queue_file(&p, "test-hop").unwrap();
        write_queue(
            &f,
            &[
                json!({"mechanic": "head", "status": "next", "note": note}),
                json!({"mechanic": "park", "status": "in line", "note": note}),
                json!({"mechanic": "busy", "status": "agent working", "note": note}),
            ],
        )
        .unwrap();
        assert!(say_keeps_status(&p, "test-hop", "head", false));
        assert!(say_keeps_status(&p, "test-hop", "park", false));
        assert!(!say_keeps_status(&p, "test-hop", "busy", false));
        assert!(!say_keeps_status(&p, "test-hop", "head", true));
        assert!(!say_keeps_status(&p, "test-hop", "none", false));
        s.turn_keeping_status(
            json!({"by": "agent", "text": "The owner: check earlier levels too"}),
        )
        .unwrap();
        assert_eq!(read_queue(&f)[0]["status"], "next");
        // The plain turn, a step's, asks only with the row's card on the
        // page: its note naming a card isn't enough.
        s.turn(json!({"by": "agent", "text": "the card is up"}))
            .unwrap();
        assert_eq!(read_queue(&f)[0]["status"], "next");
        let now = gp_mcp::asks::now_ms();
        crate::serve::runner::test_card(
            &p.home,
            1,
            now,
            "test-hop",
            "head",
            json!({"state": "open"}),
        );
        s.turn(json!({"by": "agent", "text": "the card is up"}))
            .unwrap();
        assert_eq!(read_queue(&f)[0]["status"], "asking you");
    }

    /// The session's say on a queued row with no session yet makes the
    /// session from the row's note and adds the words as a turn, where it
    /// refused before; and setting a row to the status it already has (a
    /// note added with --status next on a next row) is no status set by
    /// hand, so no trouble row is filed for it.
    #[test]
    fn a_say_on_a_row_with_no_session_makes_it() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(p.home.join("mechanics").join("test-hop")).unwrap();
        let f = queue_file(&p, "test-hop").unwrap();
        let row =
            json!({"mechanic": "fill", "status": "next", "note": "Proposed by the loop: fill"});
        write_queue(&f, std::slice::from_ref(&row)).unwrap();
        assert!(!Session::exists(&p, "test-hop", "fill").unwrap());
        let say = |m: &str| MechanicCmd::Say {
            game: "test-hop".into(),
            mechanic: m.into(),
            text: "The owner: research write-ups too".into(),
            choices: vec![],
            show: None,
            frame: None,
            against: None,
            judge: false,
            measure: false,
            decide: String::new(),
            games: None,
            facts: vec![],
        };
        run(&say("fill"), &p).unwrap();
        let v = Session::open(&p, "test-hop", "fill")
            .unwrap()
            .state()
            .unwrap();
        assert_eq!(v["prompt"], "Proposed by the loop: fill");
        assert_eq!(v["talk"][0]["text"], "The owner: research write-ups too");
        // A name that is neither a row nor a session is still refused.
        assert!(run(&say("nothing"), &p).is_err());
        assert!(status_kept(&row, "next"));
        assert!(!status_kept(&row, "in line"));
    }

    /// A quest-log row with no session shows its note and writes nothing;
    /// a name that is neither a row nor a session is still refused.
    #[test]
    fn a_row_with_no_session_shows_its_note() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let dir = p.home.join("mechanics").join("test-hop");
        std::fs::create_dir_all(&dir).unwrap();
        write_queue(
            &dir.join("queue.json"),
            &[json!({"mechanic": "trouble-x", "status": "next", "note": "Proposed by the loop: x"})],
        )
        .unwrap();
        // An archived row shows its note too.
        write_queue(
            &dir.join("archive.json"),
            &[json!({"mechanic": "old-row", "status": "done", "note": "Landed: y"})],
        )
        .unwrap();
        let v = Session::row_state(&p, "test-hop", "old-row")
            .unwrap()
            .unwrap();
        assert_eq!(v["prompt"], "Landed: y");
        let v = Session::row_state(&p, "test-hop", "trouble-x")
            .unwrap()
            .unwrap();
        assert_eq!(v["prompt"], "Proposed by the loop: x");
        assert_eq!(v["waiting_for"], "agent");
        assert!(show_text(&v).contains("test-hop / trouble-x: Proposed by the loop: x"));
        assert!(!Session::exists(&p, "test-hop", "trouble-x").unwrap());
        assert!(
            Session::row_state(&p, "test-hop", "nothing")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn the_queue_command_adds_and_changes_rows() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        assert!(
            queue(&p, "test-hop", Some("hop"), &plain)
                .unwrap()
                .text
                .is_empty()
        );
        let known = vec!["66 px high".to_owned()];
        let o = queue(
            &p,
            "test-hop",
            Some("hop"),
            &RowChange {
                status: Some("agent working"),
                note: Some("the hop's height"),
                known: &known,
                ..plain
            },
        )
        .unwrap();
        assert_eq!(o.json["row"]["known"][0], "66 px high");
        assert!(o.text.contains("hop: agent working."), "{}", o.text);
        assert!(
            queue(
                &p,
                "test-hop",
                Some("other"),
                &RowChange {
                    known: &known,
                    ..plain
                }
            )
            .is_err()
        );
        // A row the person wrote keeps their words once the agent's note
        // replaces them, and keeps the first words on later notes.
        let f = queue_file(&p, "test-hop").unwrap();
        let mut q = read_queue(&f);
        q.push(json!({"mechanic": "mine", "status": "next", "note": "the duck is slow", "by": "person"}));
        write_queue(&f, &q).unwrap();
        for note in ["measured the duck", "the duck is 2 frames late"] {
            let change = RowChange {
                status: Some("agent working"),
                note: Some(note),
                ..plain
            };
            queue(&p, "test-hop", Some("mine"), &change).unwrap();
        }
        let r = read_queue(&f)
            .into_iter()
            .find(|r| r["mechanic"] == "mine")
            .unwrap();
        assert_eq!(r["asked"], "the duck is slow");
        assert_eq!(r["note"], "the duck is 2 frames late");
        assert!(read_queue(&f)[0].get("asked").is_none());
        // A row's plain sentence stays through a new note, until another
        // --plain (an empty one takes it off).
        let said = RowChange {
            plain: Some(" The duck comes up two frames late. "),
            ..plain
        };
        queue(&p, "test-hop", Some("mine"), &said).unwrap();
        let later = RowChange {
            status: Some("next"),
            note: Some("measured again at $00A3"),
            measure_needed: Some("the duck's frame on its clip"),
            ..plain
        };
        queue(&p, "test-hop", Some("mine"), &later).unwrap();
        let mine = || {
            read_queue(&f)
                .into_iter()
                .find(|r| r["mechanic"] == "mine")
                .unwrap()
        };
        assert_eq!(mine()["plain"], "The duck comes up two frames late.");
        let off = RowChange {
            plain: Some(""),
            ..plain
        };
        queue(&p, "test-hop", Some("mine"), &off).unwrap();
        assert!(mine().get("plain").is_none());
    }

    /// --iterating marks a row the person is still trying, with the folders
    /// its work is in; a status leaves the mark, --no-iterating takes it off
    /// (gp_mcp::iterating refuses its gates while it is on).
    #[test]
    fn a_row_is_marked_iterating_until_the_person_says_to_gate() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        let on = vec!["test-hop/themes/night/".to_owned()];
        let mark = RowChange {
            status: Some("in line"),
            iterating: Some("the owner tries it by hand"),
            iterating_on: &on,
            ..plain
        };
        let o = queue(&p, "test-hop", Some("theme"), &mark).unwrap();
        assert!(
            o.text.contains("iterating: the owner tries it by hand"),
            "{}",
            o.text
        );
        let f = queue_file(&p, "test-hop").unwrap();
        let row = || {
            read_queue(&f)
                .into_iter()
                .find(|r| r["mechanic"] == "theme")
                .unwrap()
        };
        assert_eq!(row()["iterating_on"], json!(["test-hop/themes/night"]));
        let next = RowChange {
            status: Some("next"),
            measure_needed: Some("the theme's look locked"),
            ..plain
        };
        queue(&p, "test-hop", Some("theme"), &next).unwrap();
        assert_eq!(row()["iterating"], "the owner tries it by hand");
        let blank = RowChange {
            iterating: Some(" "),
            ..plain
        };
        assert!(queue(&p, "test-hop", Some("theme"), &blank).is_err());
        let off = RowChange {
            no_iterating: true,
            ..plain
        };
        queue(&p, "test-hop", Some("theme"), &off).unwrap();
        assert!(row().get("iterating").is_none());
        assert!(row().get("iterating_on").is_none());
    }

    /// --waits-on parks a row in line on a row there is, as a field the
    /// runner wakes it by; another status, or --no-wait, ends the wait.
    #[test]
    fn a_row_waits_on_another_by_its_name() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        let fix = RowChange {
            status: Some("next"),
            measure_needed: Some("a test of the fix"),
            ..plain
        };
        let set = |m: &str, c: &RowChange| queue(&p, "test-hop", Some(m), c);
        set("fix", &fix).unwrap();
        let park = |on: &'static str| RowChange {
            status: Some("in line"),
            note: Some("the fix first"),
            waits_on: Some(on),
            ..plain
        };
        // A row there isn't, the row itself, and a wait that doesn't park.
        assert!(set("pic", &park("nothing")).is_err());
        assert!(set("fix", &park("fix")).is_err());
        let not_parked = RowChange {
            status: Some("next"),
            waits_on: Some("fix"),
            ..plain
        };
        assert!(set("pic", &not_parked).is_err());
        let o = set("pic", &park("fix")).unwrap();
        assert!(o.text.contains("waits on: test-hop/fix"), "{}", o.text);
        let f = queue_file(&p, "test-hop").unwrap();
        let pic = || {
            read_queue(&f)
                .into_iter()
                .find(|r| r["mechanic"] == "pic")
                .unwrap()
        };
        assert_eq!(pic()["waits_on"], "test-hop/fix");
        assert!(pic()["waits_since"].is_u64());
        let no_wait = RowChange {
            no_wait: true,
            ..plain
        };
        set("pic", &no_wait).unwrap();
        assert!(pic().get("waits_on").is_none());
        assert!(pic().get("waits_since").is_none());
        assert_eq!(pic()["status"], "in line");
        set("pic", &park("fix")).unwrap();
        set("pic", &fix).unwrap();
        assert!(pic().get("waits_on").is_none());
    }

    /// A status with no --note keeps the row's note (this row lost its own
    /// that way); --parked puts why in front of it, a park again replaces
    /// the why, and another status ends the park and takes the why off.
    /// A park is a park, not a hand fix ([`is_parked`]).
    #[test]
    fn a_status_keeps_the_note_and_a_park_says_why() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        let set = |c: &RowChange| queue(&p, "test-hop", Some("pic"), c);
        let f = queue_file(&p, "test-hop").unwrap();
        let pic = || {
            read_queue(&f)
                .into_iter()
                .find(|r| r["mechanic"] == "pic")
                .unwrap()
        };
        set(&RowChange {
            status: Some("next"),
            note: Some("the duck is 2 frames late"),
            measure_needed: Some("the duck's frame on its clip"),
            ..plain
        })
        .unwrap();
        set(&RowChange {
            status: Some("agent working"),
            ..plain
        })
        .unwrap();
        assert_eq!(pic()["note"], "the duck is 2 frames late");
        assert!(!is_parked(&pic()));
        // --parked needs in line and words.
        for (st, why) in [("next", "a duplicate"), ("in line", "  ")] {
            let c = RowChange {
                status: Some(st),
                parked: Some(why),
                ..plain
            };
            assert!(set(&c).is_err(), "{st} {why:?}");
        }
        // A park names what it waits on, and one on the person needs what
        // their page shows them: the row has no card, and isn't iterating
        // (no-row-parked-on-owner).
        for b in [None, Some("card"), Some("iterating")] {
            let c = RowChange {
                status: Some("in line"),
                parked: Some("waits for the owner to look"),
                blocker: b,
                ..plain
            };
            assert!(set(&c).is_err(), "{b:?}");
            assert!(!is_parked(&pic()), "{b:?}");
        }
        let park = |why: &'static str| RowChange {
            status: Some("in line"),
            parked: Some(why),
            blocker: Some("later"),
            ..plain
        };
        set(&park("a duplicate of the card for fix.")).unwrap();
        let r = pic();
        assert_eq!(
            r["note"],
            "Parked: a duplicate of the card for fix. the duck is 2 frames late"
        );
        assert_eq!(r["parked"], "a duplicate of the card for fix.");
        assert_eq!(r["blocker"], "later");
        assert!(is_parked(&r));
        set(&park("game work stops")).unwrap();
        assert_eq!(
            pic()["note"],
            "Parked: game work stops. the duck is 2 frames late"
        );
        // In line again with no words keeps the park.
        set(&RowChange {
            status: Some("in line"),
            ..plain
        })
        .unwrap();
        assert!(is_parked(&pic()));
        set(&RowChange {
            status: Some("next"),
            ..plain
        })
        .unwrap();
        let r = pic();
        assert_eq!(r["note"], "the duck is 2 frames late");
        assert!(r.get("parked").is_none());
        assert!(r.get("blocker").is_none());
        assert!(!is_parked(&r));
        // A row proposed parked, or waiting on a row, is parked too.
        let proposed = json!({"status": "in line", "note": "Parked: later. x"});
        assert!(is_parked(&proposed));
        let waiting = json!({"status": "in line", "waits_on": "g/fix"});
        assert!(is_parked(&waiting));
        let next = json!({"status": "next", "parked": "x"});
        assert!(!is_parked(&next));
    }

    /// A row's target is a measure on a scoreboard line: a target the
    /// board can't measure is refused, done is refused while the measure
    /// is short, and the board's measure closes the row once it gets there;
    /// a landing waits in line and goes back to next if the measure after
    /// it falls short.
    /// #276: a worker's done is refused while gp serve's background keeps
    /// scores of the row's clips short of the bars; with none kept, or the
    /// row's all exact, it goes through. Another's done isn't checked.
    #[test]
    fn a_worker_s_done_is_refused_while_kept_scores_are_short() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let games = tempfile::tempdir().unwrap();
        let g = games.path().join("hop");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("package.toml"), "").unwrap();
        std::fs::write(g.join("model.toml"), "# a model\n").unwrap();
        let open = RowChange {
            status: Some("next"),
            measure_needed: Some("its clips exact"),
            games: Some(games.path()),
            ..RowChange::blank()
        };
        let done = RowChange {
            status: Some("done"),
            note: Some("fixed"),
            by_worker: true,
            ..open
        };
        // None kept: nothing is known, the done goes through.
        queue(&p, "hop", Some("jump"), &open).unwrap();
        queue(&p, "hop", Some("jump"), &done).unwrap();
        // Kept and short: refused, naming the clip.
        crate::serve::background::keep_for_test(
            &p.home,
            games.path(),
            "hop",
            &[("hop.jump.001", 900), ("hop.walk.001", 500)],
        );
        queue(&p, "hop", Some("jump"), &open).unwrap();
        let Err(e) = queue(&p, "hop", Some("jump"), &done) else {
            panic!("a worker's done with its clips short");
        };
        let e = e.to_string();
        assert!(e.contains("jump can't be marked done"), "{e}");
        assert!(e.contains("(hop.jump.001)"), "{e}");
        assert!(!e.contains("hop.walk.001"), "{e}");
        // Not a worker's: not checked.
        let by_hand = RowChange {
            by_worker: false,
            ..done
        };
        queue(&p, "hop", Some("jump"), &by_hand).unwrap();
        // The row's clips exact: a worker's done goes through.
        crate::serve::background::keep_for_test(
            &p.home,
            games.path(),
            "hop",
            &[("hop.jump.001", 1000), ("hop.walk.001", 500)],
        );
        queue(&p, "hop", Some("jump"), &open).unwrap();
        queue(&p, "hop", Some("jump"), &done).unwrap();
    }

    /// #276: a report from play closes as its row is set done, with no
    /// wait for gp mechanic start's tick; another row's done leaves it open.
    #[test]
    fn a_report_closes_when_its_row_is_set_done() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let games = tempfile::tempdir().unwrap();
        let reports = games.path().join("hop/reports");
        std::fs::create_dir_all(&reports).unwrap();
        let file = reports.join("001.toml");
        std::fs::write(&file, "row = \"report-frog\"\nstate = \"open\"\nwords = \"cut off\"\n").unwrap();
        let state = || {
            let t = std::fs::read_to_string(&file).unwrap();
            toml::from_str::<toml::Value>(&t).unwrap()["state"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let set = |row: &str, status: &'static str| {
            let c = RowChange {
                status: Some(status),
                measure_needed: Some("the person's look"),
                games: Some(games.path()),
                ..RowChange::blank()
            };
            queue(&p, "hop", Some(row), &c).unwrap();
        };
        set("report-frog", "next");
        set("report-fly", "next");
        set("report-fly", "done");
        assert_eq!(state(), "open");
        set("report-frog", "done");
        assert_eq!(state(), "closed");
    }

    #[test]
    fn a_row_with_a_target_closes_on_its_measure() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let games = tempfile::tempdir().unwrap();
        let put = |f: &std::path::Path, s: &str| {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let g = games.path().join("test-hop");
        put(&g.join("model.toml"), "# a model\n");
        put(
            &g.join("corpus.toml"),
            "[corpus]\nformat = \"1.0.0\"\n\n[[clip]]\nid = \"hop.l1.001\"\nframes = 336\nlevel = \"field\"\n",
        );
        put(
            &g.join("scoreboard.toml"),
            "[[line]]\nname = \"Level 1\"\nclip = \"hop.l1.001\"\n",
        );
        // The gp that measures, as the board keys its lines.
        put(&p.home.join("bin/gp"), "a gp");
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: Some(games.path()),
            under_step: false,
            by_worker: false,
        };
        // A line the board lacks, and words that aren't a measure.
        for t in ["level 9 sprites at least 1", "make the mugs nicer"] {
            let c = RowChange {
                status: Some("next"),
                target: Some(t),
                ..plain
            };
            assert!(queue(&p, "test-hop", Some("mugs"), &c).is_err(), "{t}");
        }
        // No measure yet: done is refused, and the row says so.
        let target = "level 1 sprites at least 330 of 336";
        let set = RowChange {
            status: Some("agent working"),
            note: Some("the mugs' frames"),
            target: Some(target),
            ..plain
        };
        let o = queue(&p, "test-hop", Some("mugs"), &set).unwrap();
        assert!(
            o.text
                .contains(&format!("target: {target}: not measured yet")),
            "{}",
            o.text
        );
        let done = RowChange {
            status: Some("done"),
            note: Some("I fixed it"),
            ..plain
        };
        let Err(e) = queue(&p, "test-hop", Some("mugs"), &done) else {
            panic!("done before the target was met");
        };
        let e = e.to_string();
        assert!(e.contains("closes itself"), "{e}");
        // Measured short: still refused, and close_rows leaves it.
        let key = |home: &std::path::Path| {
            crate::scoreboard::key_of(&g, "hop.l1.001", &home.join("bin/gp"))
        };
        let measured = |n: u64| crate::scoreboard::Numbers {
            background: [336, 336],
            sprites: [n, 336],
            own: None,
        };
        crate::scoreboard::record(
            &p.home,
            "test-hop",
            "hop.l1.001",
            &key(&p.home),
            Ok(measured(322)),
        )
        .unwrap();
        assert!(queue(&p, "test-hop", Some("mugs"), &done).is_err());
        assert!(crate::scoreboard::close_rows(&p.home, games.path(), "test-hop").is_empty());
        // A landing waits in line; the measure after it falls short: next.
        let f = queue_file(&p, "test-hop").unwrap();
        let mut q = read_queue(&f);
        q[0]["status"] = json!("in line");
        q[0]["awaiting_measure"] = json!(1);
        write_queue(&f, &q).unwrap();
        crate::scoreboard::record(
            &p.home,
            "test-hop",
            "hop.l1.001",
            &key(&p.home),
            Ok(measured(325)),
        )
        .unwrap();
        assert_eq!(
            crate::scoreboard::close_rows(&p.home, games.path(), "test-hop"),
            vec!["mugs".to_owned()]
        );
        let r = &read_queue(&f)[0];
        assert_eq!(r["status"], "next");
        assert!(r.get("awaiting_measure").is_none());
        assert!(
            r["note"]
                .as_str()
                .unwrap()
                .contains("now sprites 325 of 336"),
            "{r}"
        );
        // Measured at the target: the board closes it.
        crate::scoreboard::record(
            &p.home,
            "test-hop",
            "hop.l1.001",
            &key(&p.home),
            Ok(measured(331)),
        )
        .unwrap();
        assert_eq!(
            crate::scoreboard::close_rows(&p.home, games.path(), "test-hop"),
            vec!["mugs".to_owned()]
        );
        let r = &read_queue(&f)[0];
        assert_eq!(r["status"], "done");
        assert!(
            r["note"].as_str().unwrap().starts_with("Met its target"),
            "{r}"
        );
        // A row with no target says what would measure it.
        let o = queue(
            &p,
            "test-hop",
            Some("feel"),
            &RowChange {
                status: Some("next"),
                measure_needed: Some("a scoreboard line for the jump"),
                ..plain
            },
        )
        .unwrap();
        assert!(
            o.text
                .contains("what would measure it: a scoreboard line for the jump"),
            "{}",
            o.text
        );
    }

    /// tools-row-needs-measure: a row set next with neither a target nor
    /// words for what would measure it is refused and writes nothing, since
    /// the runner starts no worker on it; taking a next row's target off
    /// is refused the same way. A row with words, a row for the train, a
    /// row parked in line (which keeps the hint), and a home whose runner
    /// starts every row (measure_required off) are let through.
    #[test]
    fn a_row_set_next_with_no_measure_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        let next = RowChange {
            status: Some("next"),
            note: Some("the climb feels slow"),
            ..plain
        };
        let f = queue_file(&p, "rooftop").unwrap();
        let Err(e) = queue(&p, "rooftop", Some("climb"), &next) else {
            panic!("a row set next with no measure was taken");
        };
        let e = e.to_string();
        assert!(e.contains("--measure-needed"), "{e}");
        assert!(e.contains("--target"), "{e}");
        assert!(read_queue(&f).is_empty(), "nothing is written");
        // In line, the row is no worker's yet: it keeps the hint.
        let parked = RowChange {
            status: Some("in line"),
            ..next
        };
        let o = queue(&p, "rooftop", Some("climb"), &parked).unwrap();
        assert!(
            o.json["hint"]
                .as_str()
                .unwrap()
                .contains("--measure-needed")
        );
        // With words for what would measure it, next is taken.
        let words = RowChange {
            measure_needed: Some("a scoreboard line for the climb"),
            ..next
        };
        queue(&p, "rooftop", Some("climb"), &words).unwrap();
        assert_eq!(read_queue(&f)[0]["status"], "next");
        // A next row whose only measure goes is refused.
        let mut q = read_queue(&f);
        q[0]["target"] = json!("level 1 sprites at least 1 of 2");
        q[0].as_object_mut().unwrap().remove("measure_needed");
        write_queue(&f, &q).unwrap();
        let untarget = RowChange {
            no_target: true,
            ..plain
        };
        assert!(queue(&p, "rooftop", Some("climb"), &untarget).is_err());
        assert!(read_queue(&f)[0]["target"].is_string());
        // A home whose runner starts every row lets it through.
        std::fs::create_dir_all(&p.home).unwrap();
        std::fs::write(
            p.home.join("loop.toml"),
            "[runner]\nmeasure_required = false\n",
        )
        .unwrap();
        queue(&p, "rooftop", Some("roof"), &next).unwrap();
    }

    /// `--look DIR` names a theme's folder: the row's clip keeps the id
    /// gp serve's screen offers it by and the folder, which the screen
    /// reads as it is; a folder with no look is refused.
    #[test]
    fn a_rows_look_can_be_a_theme_folder() {
        let d = tempfile::tempdir().unwrap();
        let pkg = d.path().join("Moss Dusk");
        std::fs::create_dir_all(pkg.join("theme")).unwrap();
        std::fs::write(pkg.join("theme/look.txt"), "gp-look 1\nid moss-dusk\n").unwrap();
        let abs = std::fs::canonicalize(&pkg).unwrap();
        for given in [pkg.clone(), pkg.join("theme")] {
            let v = row_clip("3", Some("0-10"), Some(given.to_str().unwrap())).unwrap();
            assert_eq!(v["look"], json!("moss-dusk"), "{}", given.display());
            let kept = std::path::PathBuf::from(v["look_dir"].as_str().unwrap());
            assert_eq!(crate::journeys::look_dir(&kept), Some(abs.join("theme")));
        }
        assert_eq!(
            clip_words(&row_clip("3", None, Some(pkg.to_str().unwrap())).unwrap()),
            "clip 3, in moss-dusk"
        );
        let bare = d.path().join("no-look");
        std::fs::create_dir_all(&bare).unwrap();
        assert!(row_clip("3", None, Some(bare.to_str().unwrap())).is_err());
        assert_eq!(
            row_clip("3", None, Some("game")).unwrap()["look"],
            json!("game")
        );
    }

    /// A row asking the person carries the clip they judge on, which the
    /// page sets up; one without a clip gets a hint, and --no-clip takes it
    /// off.
    #[test]
    fn a_row_carries_the_clip_to_judge_on() {
        assert_eq!(
            row_clip("3", Some("200-230"), Some("moss-dusk")).unwrap(),
            json!({"n": 3, "from": 200, "to": 230, "look": "moss-dusk"})
        );
        assert_eq!(
            row_clip("get-ready-screen/1", Some("40"), None).unwrap(),
            json!({"mechanic": "get-ready-screen", "n": 1, "from": 40, "to": 40})
        );
        let id = row_clip("rooftop.l1.001", None, None).unwrap();
        assert_eq!(id, json!({"id": "rooftop.l1.001"}));
        assert!(row_clip("", None, None).is_err());
        assert!(row_clip("a b", None, None).is_err());
        assert!(row_clip("2", Some("9-3"), None).is_err());
        assert!(row_clip("2", Some("x"), None).is_err());
        let other = row_clip("get-ready-screen/1", Some("200-230"), Some("moss-dusk")).unwrap();
        let words = "clip 1 of get-ready-screen, frames 200 to 230, in moss-dusk";
        assert_eq!(clip_words(&other), words);
        assert_eq!(clip_words(&id), "corpus clip rooftop.l1.001");
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let plain = RowChange {
            status: None,
            note: None,
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        let asking = RowChange {
            status: Some("asking you"),
            note: Some("does the mug look right?"),
            ..plain
        };
        // Off a step too (the session), an ask with no clip and no card is
        // refused and writes nothing (worker-ask-needs-a-clip-everywhere).
        let Err(e) = queue(&p, "test-hop", Some("mug"), &asking) else {
            panic!("an ask off a step with no clip and no card was taken");
        };
        assert!(format!("{e}").contains("--clip N"), "{e}");
        assert!(read_queue(&queue_file(&p, "test-hop").unwrap()).is_empty());
        // Only a look asks the person: a clip or a card.
        let tools_q = json!({"status": "asking you", "note": "Should this row move to the tool's quest log?"});
        assert!(worker_ask_refused(&tools_q, None).is_some());
        for ok in [
            json!({"status": "asking you", "note": "Does the mug look right?", "clip": {"n": 1}}),
            json!({"status": "next", "note": "Picked the tool's log?"}),
        ] {
            assert_eq!(worker_ask_refused(&ok, None), None, "{ok}");
        }
        let card_q = json!({"status": "asking you", "note": "Its card is on your page: press YES"});
        assert_eq!(worker_ask_refused(&card_q, Some("in play")), None);
        let by_worker = RowChange {
            note: Some("Should this row move to the tool's quest log?"),
            under_step: true,
            by_worker: false,
            ..asking
        };
        assert!(queue(&p, "test-hop", Some("tool-q"), &by_worker).is_err());
        // A worker's ask about a card holds only while the row's card is
        // on the page (trouble-rows-dont-ask-the-person-open-questions):
        // with no card, or one that already landed, it is refused.
        let of_card = RowChange {
            note: Some("A card to land the fix is on your page: press YES."),
            under_step: true,
            by_worker: false,
            ..asking
        };
        let refused = |c: &RowChange| match queue(&p, "test-hop", Some("fix"), c) {
            Ok(_) => panic!("an ask with no card in play is refused"),
            Err(e) => format!("{e}"),
        };
        let e = refused(&of_card);
        assert!(e.contains("commit the change first"), "{e}");
        let now = gp_mcp::asks::now_ms();
        crate::serve::runner::test_card(
            &p.home,
            1,
            now - 1000,
            "test-hop",
            "fix",
            json!({"state": "used", "ran": {"state": "landed", "done_ms": now - 500}}),
        );
        let e = refused(&of_card);
        assert!(e.contains("already landed"), "{e}");
        assert!(e.contains("--status done"), "{e}");
        crate::serve::runner::test_card(
            &p.home,
            2,
            now,
            "test-hop",
            "fix",
            json!({"state": "open"}),
        );
        let o = queue(&p, "test-hop", Some("fix"), &of_card).unwrap();
        assert!(
            o.json["hint"].as_str().unwrap().contains("--clip"),
            "{}",
            o.json
        );
        // Off a step the same ask holds while its card is in play.
        let off_step = RowChange {
            under_step: false,
            by_worker: false,
            ..of_card
        };
        queue(&p, "test-hop", Some("fix"), &off_step).unwrap();
        let fix = &o.json["row"];
        assert_eq!(fix["mechanic"], "fix");
        assert_eq!(fix["status"], "asking you");
        let cl = row_clip("1", Some("10-20"), Some("game")).unwrap();
        let with_clip = RowChange {
            clip: Some(&cl),
            ..asking
        };
        let o = queue(&p, "test-hop", Some("mug"), &with_clip).unwrap();
        assert!(
            !o.json["hint"].as_str().unwrap_or("").contains("--clip"),
            "{}",
            o.json
        );
        let mug = |j: &Value| {
            assert_eq!(j["row"]["mechanic"], "mug");
            j["row"].clone()
        };
        assert_eq!(mug(&o.json)["clip"], cl);
        let words = "to judge on: clip 1, frames 10 to 20, in game";
        assert!(o.text.contains(words), "{}", o.text);
        // A later note keeps the clip; --no-clip takes it off, though not
        // from a row left asking the person (nothing to look at then).
        let again = RowChange {
            note: Some("again?"),
            ..asking
        };
        let o = queue(&p, "test-hop", Some("mug"), &again).unwrap();
        assert_eq!(mug(&o.json)["clip"], cl);
        let off = RowChange {
            no_clip: true,
            ..plain
        };
        assert!(queue(&p, "test-hop", Some("mug"), &off).is_err());
        let off = RowChange {
            status: Some("next"),
            measure_needed: Some("the mug's frames on its clip"),
            ..off
        };
        let o = queue(&p, "test-hop", Some("mug"), &off).unwrap();
        assert!(mug(&o.json).get("clip").is_none());
    }

    /// Under a step, a row with a look to lock goes done only once
    /// approved.toml in the games checkout saves it: a worker's "Locked"
    /// after a lock whose gate failed is refused, and writes nothing.
    #[test]
    fn a_worker_closes_a_confirm_row_only_once_its_look_is_saved() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let games = d.path().join("games");
        let hop = games.join("test-hop");
        std::fs::create_dir_all(&hop).unwrap();
        std::fs::write(hop.join("roms.toml"), "").unwrap();
        let none: &[String] = &[];
        let cl = row_clip("test-hop.bonus.002", Some("0-1131"), Some("game")).unwrap();
        let base = RowChange {
            status: Some("asking you"),
            note: Some("Does the bonus round look right?"),
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: Some(&cl),
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: Some(&games),
            under_step: true,
            by_worker: false,
        };
        let row = "confirm-second-bonus-round";
        queue(&p, "test-hop", Some(row), &base).unwrap();
        let locked = RowChange {
            status: Some("done"),
            note: Some("Locked."),
            clip: None,
            ..base
        };
        let Err(e) = queue(&p, "test-hop", Some(row), &locked) else {
            panic!("a worker's done on an unsaved look was taken");
        };
        assert!(format!("{e}").contains("isn't locked"), "{e}");
        let q = read_queue(&queue_file(&p, "test-hop").unwrap());
        assert_eq!(q[0]["status"], "asking you");
        // Off a step (the session, the runner's settle) it isn't checked.
        let by_hand = RowChange {
            under_step: false,
            by_worker: false,
            ..locked
        };
        queue(&p, "test-hop", Some(row), &by_hand).unwrap();
        queue(&p, "test-hop", Some(row), &base).unwrap();
        // A look that isn't to be locked goes done with --no-clip.
        let unlocked = RowChange {
            no_clip: true,
            ..locked
        };
        queue(&p, "test-hop", Some(row), &unlocked).unwrap();
        queue(&p, "test-hop", Some(row), &base).unwrap();
        // Saved on the games checkout, the worker's done is taken.
        std::fs::write(
            hop.join("approved.toml"),
            format!("[[look]]\nrow = \"{row}\"\nclip = \"test-hop.bonus.002\"\nframes = [0, 1131]\nlook = \"game\"\napproved = \"2026-11-22\"\napart = [[0, 0, 0]]\n"),
        )
        .unwrap();
        let o = queue(&p, "test-hop", Some(row), &locked).unwrap();
        assert_eq!(o.json["row"]["status"], "done");
    }

    /// A worker's `gp mechanic approve` writes approved.toml in its own games
    /// worktree; its done is refused until that look is on the games main,
    /// where only the model gate puts it (step sec22de82d20b, 2026-11-22).
    #[test]
    fn a_worker_approve_in_its_worktree_doesnt_close_the_row() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let main = d.path().join("games");
        let wt = d.path().join("wt");
        std::fs::create_dir_all(main.join("test-hop")).unwrap();
        std::fs::write(main.join("test-hop/roms.toml"), "").unwrap();
        let git = |dir: &std::path::Path, args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        };
        git(&main, &["init", "-q", "-b", "main"]);
        git(&main, &["add", "."]);
        git(&main, &["commit", "-q", "-m", "games"]);
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "loop/w",
                wt.to_str().unwrap(),
            ],
        );
        let row = "confirm-second-bonus-round";
        let look = format!(
            "[[look]]\nrow = \"{row}\"\nclip = \"test-hop.bonus.002\"\nframes = [0, 1131]\nlook = \"game\"\napproved = \"2026-11-22\"\napart = [[0, 0, 0]]\n"
        );
        std::fs::write(wt.join("test-hop/approved.toml"), &look).unwrap();
        git(&wt, &["add", "."]);
        git(&wt, &["commit", "-q", "-m", "approve"]);
        let none: &[String] = &[];
        let cl = row_clip("test-hop.bonus.002", Some("0-1131"), Some("game")).unwrap();
        let ask = RowChange {
            status: Some("asking you"),
            note: Some("Does the bonus round look right?"),
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: Some(&cl),
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: None,
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: Some(&wt),
            under_step: true,
            by_worker: false,
        };
        queue(&p, "test-hop", Some(row), &ask).unwrap();
        let locked = RowChange {
            status: Some("done"),
            note: Some("Locked."),
            clip: None,
            ..ask
        };
        let Err(e) = queue(&p, "test-hop", Some(row), &locked) else {
            panic!("a done on a look approved only in the worktree was taken");
        };
        assert!(format!("{e}").contains("main"), "{e}");
        let q = read_queue(&queue_file(&p, "test-hop").unwrap());
        assert_eq!(q[0]["status"], "asking you");
        // Landed on main (as the gate does), the worker's done is taken.
        git(&main, &["merge", "-q", "loop/w"]);
        let o = queue(&p, "test-hop", Some(row), &locked).unwrap();
        assert_eq!(o.json["row"]["status"], "done");
    }

    /// A write to one row replies with that row as it now is, what changed
    /// (before and after) and the runner's line, not the whole quest log;
    /// the call with no row still lists every row
    /// (queue-write-replies-with-its-row).
    #[test]
    fn a_write_replies_with_its_row_not_the_whole_log() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let none: &[String] = &[];
        let base = RowChange {
            status: Some("in line"),
            note: Some("first"),
            plain: None,
            worker: None,
            known: none,
            reads: none,
            opens: none,
            out_of_scope: None,
            in_scope: false,
            repo: None,
            clip: None,
            no_clip: false,
            target: None,
            no_target: false,
            measure_needed: Some("a clip of the roof"),
            waits_on: None,
            parked: None,
            blocker: None,
            no_wait: false,
            iterating: None,
            iterating_on: none,
            no_iterating: false,
            games: None,
            under_step: false,
            by_worker: false,
        };
        for m in ["ledge", "chimney", "gutter"] {
            queue(&p, "rooftop", Some(m), &base).unwrap();
        }
        let o = queue(
            &p,
            "rooftop",
            Some("chimney"),
            &RowChange {
                note: Some("second"),
                ..base
            },
        )
        .unwrap();
        assert!(o.json.get("queue").is_none(), "{}", o.json);
        assert_eq!(o.json["row"]["mechanic"], "chimney");
        assert_eq!(o.json["row"]["note"], "second");
        assert_eq!(
            o.json["changed"]["note"],
            json!({"before": "first", "after": "second"})
        );
        assert!(o.json["changed"].get("status").is_none(), "{}", o.json);
        assert!(o.json["runner"].is_string(), "{}", o.json);
        assert!(o.text.starts_with("chimney: in line."), "{}", o.text);
        assert!(o.text.contains("\nchanged: "), "{}", o.text);
        assert!(o.text.contains("\nrunner: "), "{}", o.text);
        assert!(
            !o.text.contains("ledge") && !o.text.contains("gutter"),
            "{}",
            o.text
        );
        // A new row's fields all show as changed from nothing.
        let o = queue(&p, "rooftop", Some("eaves"), &base).unwrap();
        assert_eq!(o.json["changed"]["status"]["before"], Value::Null);
        assert_eq!(o.json["changed"]["status"]["after"], "in line");
        // The call with no row lists the whole log.
        let all = RowChange {
            status: None,
            note: None,
            measure_needed: None,
            ..base
        };
        let o = queue(&p, "rooftop", None, &all).unwrap();
        assert_eq!(o.json["queue"].as_array().unwrap().len(), 4);
        for m in ["ledge", "chimney", "gutter", "eaves"] {
            assert!(o.text.contains(&format!("{m}: in line.")), "{}", o.text);
        }
    }

    /// GitHub issues 210 and 125: a row set asking you with a clip has its
    /// question as one ask, raised by the same write; one with no words
    /// for it is refused and writes nothing, so a row asking with a clip
    /// and nothing for YOUR TURN to list can't be made; a question about
    /// the work is refused; and the row set next closes its question.
    #[test]
    fn a_row_asking_with_a_clip_has_its_one_ask() {
        use gp_mcp::asks::question;
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let clip = json!({"n": 1, "from": 10, "to": 40, "look": "game"});
        // A clip in a theme's look: no confirm row, whose question words
        // come from its line (row_asks::words_of), so it has none.
        let in_theme = json!({"n": 1, "from": 10, "to": 40, "look": "night"});
        let bare = RowChange {
            status: Some("asking you"),
            clip: Some(&in_theme),
            measure_needed: Some("the person's yes on the look"),
            ..RowChange::blank()
        };
        let Err(e) = queue(&p, "test-hop", Some("hop"), &bare) else {
            panic!("a row asking with a clip and no words was taken");
        };
        assert!(format!("{e}").contains("--plain"), "{e}");
        assert!(read_queue(&queue_file(&p, "test-hop").unwrap()).is_empty());
        let bare = RowChange {
            clip: Some(&clip),
            ..bare
        };
        let work = RowChange {
            plain: Some("Should the clip start at frame 40?"),
            ..bare
        };
        assert!(queue(&p, "test-hop", Some("hop"), &work).is_err());
        let asking = RowChange {
            plain: Some("Does the hop land on the ledge?"),
            ..bare
        };
        let o = queue(&p, "test-hop", Some("hop"), &asking).unwrap();
        assert_eq!(o.json["ask"]["says"], "Does the hop land on the ledge?");
        assert_eq!(o.json["ask"]["look"]["clip"], clip);
        let a = question::of_row(&p.home, "test-hop", "hop").expect("its question");
        assert_eq!(a["id"], o.json["ask"]["id"]);
        // Asked again in the same words: the same ask, still one.
        queue(&p, "test-hop", Some("hop"), &asking).unwrap();
        assert_eq!(question::all(&p.home).len(), 1);
        // LATER and back, through the command the page's buttons call.
        assert_eq!(
            row_asks::put_off(&p.home, "test-hop", "hop", true).unwrap()["state"],
            "later"
        );
        let next = RowChange {
            status: Some("next"),
            ..RowChange::blank()
        };
        queue(&p, "test-hop", Some("hop"), &next).unwrap();
        assert!(question::of_row(&p.home, "test-hop", "hop").is_none());
        assert_eq!(question::all(&p.home)[0]["state"], "closed");
    }

    /// GitHub issue 125: a session handling a row it sets asking you names
    /// itself with --worker, and the row keeps it, so the person's answer
    /// sets the row agent working for that session and not next for a
    /// worker the runner would start; a loop worker's own name isn't kept.
    #[test]
    fn a_row_asking_you_keeps_the_session_handling_it() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let clip = json!({"n": 1, "from": 10, "to": 40, "look": "game"});
        let asking = |w: &'static str| RowChange {
            status: Some("asking you"),
            plain: Some("Does the hop land on the ledge?"),
            clip: Some(&clip),
            worker: Some(w),
            measure_needed: Some("the person's yes on the look"),
            ..RowChange::blank()
        };
        let row = |m: &str| {
            read_queue(&queue_file(&p, "test-hop").unwrap())
                .into_iter()
                .find(|r| r["mechanic"] == json!(m))
                .unwrap()
        };
        queue(&p, "test-hop", Some("hop"), &asking("a-session")).unwrap();
        assert_eq!(row("hop")["worker"], "a-session");
        queue(&p, "test-hop", Some("ledge"), &asking("loop-7")).unwrap();
        assert!(row("ledge").get("worker").is_none());
        let s = Session::open(&p, "test-hop", "hop").unwrap();
        let none: &[u64] = &[];
        s.turn(json!({"by": "player", "text": "it lands short", "clips": none}))
            .unwrap();
        assert_eq!(row("hop")["status"], "agent working");
    }
}
