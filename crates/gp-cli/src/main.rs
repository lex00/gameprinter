//! `gp`: a thin client over the library crates. It holds only the commands
//! the new world uses so far; each is one call into a library, with no
//! engine here.

mod affected;
mod agent_bench;
mod agent_brief;
mod agent_cmd;
mod agent_integrate;
mod approved;
mod arcade_rec;
mod arcade_stage0;
mod ask_first;
mod assets;
mod assets_find;
mod assets_open;
mod assets_proposal;
mod assets_stub;
mod attest;
mod behave;
mod bench;
mod bench_clips;
mod bench_grade;
mod bench_scratch;
mod build_folders;
mod builds;
mod bundle;
mod capture;
use gp_cli_kit::chrome;
mod chunks;
mod claims;
mod cli_doc;
mod cli_host;
mod cli_reach;
mod cli_tree;
use gp_cli_kit::clip;
mod clip_check;
mod clip_play;
mod clip_presses;
mod clip_score;
mod clip_screen;
mod clip_session;
mod clipset;
mod code;
mod code_z80;
mod corpus_import;
mod corpus_reduce;
mod corpus_score;
mod corpus_w9;
mod coverage;
mod covered;
mod cycles;
mod cycles_z80;
mod dataset;
mod dataset_tables;
mod deep_thread;
mod derive;
mod diagnose;
mod docs_shell;
mod draws_find;
mod draws_find_z80;
mod element;
mod element_z80;
mod explore;
mod explore_z80;
mod farm;
mod faults;
mod feasible;
use gp_cli_kit::files;
mod findings;
mod findings_clip;
mod from_trace;
mod game;
mod game_compare;
mod game_empty;
mod game_hooks;
mod game_keep;
mod game_new;
mod game_share;
mod gaps;
mod gaps_arcade;
use gp_cli_kit::git;
mod github_checks;
mod harvest;
mod hints;
mod hook_closure;
mod host;
use gp_cli_kit::hosted;
mod in_progress;
mod index_cmd;
mod interp;
mod interp_args;
mod interp_draws;
mod journeys;
mod labels;
mod labels_propose;
#[cfg(test)]
mod ladder_reach;
mod land;
mod land_stages;
mod laya;
mod leads;
mod level_edit;
mod level_kit;
mod level_picture;
mod localize;
mod localize_z80;
mod lockstep;
mod loop_cmd;
mod loop_hook;
mod mapping_propose;
mod mcp;
#[cfg(test)]
mod mcp_keeps_up;
mod mcp_setup;
mod mechanic;
mod mechanics;
mod metrics_cmd;
mod misc_w9;
mod model;
mod model_blind;
mod model_static;
mod model_static_fit;
mod model_static_map;
mod model_static_z80;
mod model_w9;
mod module;
mod moments;
mod movie;
mod mutants;
mod new_game_name;
mod next;
mod observe;
mod open;
mod oracle;
mod oracle_board;
mod oracle_captures;
mod oracle_mame;
mod orient;
use gp_cli_kit::original;
mod package;
mod page_cmd;
mod picture;
mod pinned;
mod plan;
use gp_cli_kit::pool;
mod port_run;
mod progress;
mod progress_measure;
mod publish;
mod publish_rule;
mod query_clip;
mod ramrole_z80;
mod reach;
mod reach_window;
mod reach_window_z80;
mod recindex;
mod recordings;
mod refine;
mod registry;
mod registry_host;
mod registry_recheck;
mod registry_send;
mod registry_submit;
mod release_tree;
mod replay;
mod repo;
#[cfg(test)]
mod repo_checks;
mod rom_dataset;
mod rom_extract;
mod rom_grade;
mod romclean;
mod romdiff;
use gp_cli_kit::roms;
mod roms_cmd;
mod rule_refine;
mod run;
mod run_input;
mod runrec;
mod scenario;
mod scenario_refine;
mod scenarios_cmd;
mod scene_check;
mod scene_find;
mod scene_nes;
mod schemas;
mod scoreboard;
mod scorecard;
use gp_cli_kit::screen;
mod sealed;
mod search;
mod self_check;
mod serve;
mod served;
mod session;
mod shared_writes;
mod slots;
mod solve;
mod sound;
mod sound_ay;
mod sprites;
mod static_grade;
mod steps;
mod store;
mod sweep;
mod tape;
mod template;
mod template_build;
mod template_cites;
mod template_derive;
mod template_extract;
mod template_original;
mod testroms;
mod theme_ladder_loop;
#[cfg(test)]
mod theme_look_restage_tests;
mod theme_look_starts;
#[cfg(test)]
mod theme_pose_make_tests;
mod tool_preflight;
mod tool_release;
mod trace;
mod track;
mod translate;
mod trees;
mod trouble;
mod validate;
mod validate_fit;
mod validate_own;
mod validate_target;
mod video;
mod watch;
mod watch_serve;
mod watch_z80;
mod worker;
mod worker_runs;
mod wrong;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

pub use gp_cli_kit::Outcome;
// The theme commands, at their old paths (crates/gp-theme-cli).
use gp_theme_cli::{
    ladder, moves, theme, theme_actor, theme_apng, theme_build, theme_catalogue, theme_coverage,
    theme_element, theme_element_grow, theme_element_item, theme_element_original,
    theme_element_place, theme_fit, theme_fit_large, theme_frame_checks, theme_generate,
    theme_hint, theme_kit, theme_ladder, theme_look, theme_pending, theme_picture_hand, theme_play,
    theme_pose, theme_pose_edit, theme_pose_editor, theme_pose_make, theme_pose_sheet, theme_refit,
    theme_runway, theme_serve, theme_sheet, theme_snap, theme_template, theme_verdicts,
};
#[cfg(test)]
use gp_theme_cli::{theme_board, theme_ops, theme_pose_refs, theme_prompts};

#[derive(Parser)]
#[command(name = "gp", version = env!("GP_VERSION_LINE"), about = "Game Printer")]
pub struct Cli {
    /// Print machine-readable JSON on stdout.
    #[arg(long, global = true)]
    json: bool,
    /// Helper threads for scoring clips (default: GP_JOBS, else every core
    /// less two, at least one).
    #[arg(long, global = true)]
    jobs: Option<usize>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Cmd {
    /// The work record of gp serve's clip agents and the driver: notes,
    /// attempts scored from a worktree, keep (game-printer's gp agent).
    Agent(agent_cmd::AgentArgs),
    /// Show resolved paths, versions and store state.
    Env,
    /// Do nothing, but record a run. Measures command startup cost.
    Noop,
    /// Input logs (docs/formats/recording.md).
    InputLog {
        #[command(subcommand)]
        cmd: misc_w9::InputLogCmd,
    },
    /// Metrics, budgets and reports (gp-metrics).
    Metrics {
        #[command(subcommand)]
        cmd: metrics_cmd::MetricsCmd,
    },
    /// Recorded runs (gp-metrics).
    Runs {
        #[command(subcommand)]
        cmd: metrics_cmd::RunsCmd,
    },
    /// What capture has found so far for each game: one row per game.
    Scorecard(scorecard::ScorecardArgs),
    /// One record of what the tools found in a game, and the check that
    /// turns a finding into evidence.
    Findings {
        #[command(subcommand)]
        cmd: findings::FindingsCmd,
    },
    /// Find play no run has made yet: branches that only went one way,
    /// what guards them, where in a level that could change, and a search
    /// sent there (docs/localize.md).
    Localize(localize::LocalizeArgs),
    /// The accuracy baseline: the standard NES test ROMs, downloaded at
    /// pinned hashes, run on gp-nes (docs/test-roms.md).
    Testroms {
        #[command(subcommand)]
        cmd: testroms::TestromsCmd,
    },
    /// Run recordings in an oracle (Mesen 2 for the NES, MAME for an arcade
    /// romset) and compare them with gp's own (docs/oracle.md).
    Oracle {
        #[command(subcommand)]
        cmd: oracle::OracleCmd,
    },
    /// How far along printing a game is: a ladder of nine stages from the
    /// ROM to the whole game played identically (docs/progress.md). With
    /// `--next`, where the port stands and the one next step, and who does
    /// it. With GAME/THEME, a ROM theme's ladder: each stage's count over
    /// the theme's catalogue, what is not done, and the first unfinished
    /// stage's next step, all derived on the call; with `--next`, only
    /// that step. Given a subject, it writes nothing, unless `--keep` is
    /// given: that keeps the theme's stage counts, and every later run
    /// says what changed since and exits 1 when a stage fell.
    Progress(progress::ProgressArgs),
    /// Lift a ROM's assets into files and pack them back.
    Assets {
        #[command(subcommand)]
        cmd: AssetsCmd,
    },
    /// A game's scoring corpus.
    Corpus {
        #[command(subcommand)]
        cmd: corpus_score::CorpusCmd,
    },
    /// Corpus clips: their input logs and their scores on a model.
    Clip {
        #[command(subcommand)]
        cmd: clip_score::ClipCmd,
    },
    /// Check a model and its fidelity contract.
    Model {
        #[command(subcommand)]
        cmd: ModelCmd,
    },
    /// Committed baselines: scripted runs of a ROM with expected results.
    Baseline {
        #[command(subcommand)]
        cmd: BaselineCmd,
    },
    /// Run a model beside the original and compare them.
    Interp {
        #[command(subcommand)]
        cmd: InterpCmd,
    },
    /// The searches and the stage measure of a level, run through the game's
    /// module.
    Level {
        #[command(subcommand)]
        cmd: search::LevelCmd,
    },
    /// Find a recording's objects from its frame trace without a hand-written
    /// mapping: sprites followed from frame to frame, the RAM bytes that hold
    /// their positions, and a proposed `[slots]` section (docs/formats/tracks.md).
    Track(track::TrackArgs),
    /// A template's level chunk catalog, listing the groups of cells its
    /// levels are built from (the format's objects and patterns mined from the
    /// decoded grids), what each does for the player and how they sit
    /// together. It is written under `$GP_HOME/work/chunks/<template>/`
    /// (docs/chunks.md).
    Chunks(chunks::ChunksArgs),
    /// Hold a model to its fidelity contract against recordings of the
    /// original (docs/validation.md): the contract's rules compiled into
    /// checks, each recording's input run on the original (read through the
    /// state mapping) and on the model, and compared. With neither
    /// `--against` nor `--store`, the check that fits the game, chosen from
    /// what its folder holds and said in words: that contract against the
    /// checkout's recordings of its original when there are some, a port's
    /// corpus score (NES or arcade), or, for a game changed on purpose or
    /// made new, its model well formed and every stage reached and
    /// finished. Exits 1 when a check fails, 2 when no recording could be
    /// run.
    Validate(validate::ValidateArgs),
    /// Report what recordings exercised, given recordings or the whole
    /// store (docs/coverage.md).
    Coverage(coverage::CoverageArgs),
    /// Find what a recording of the original shows that the model doesn't
    /// account for: unexplained changes, interactive elements and drawn
    /// box offsets. Detect and catalog only (docs/gaps.md).
    Gaps {
        #[command(subcommand)]
        cmd: gaps::GapsCmd,
    },
    /// Replay a recording with video rendering on and write it as an
    /// animated PNG with frame, input and event overlays (docs/video.md).
    /// Each frame is checked as it's drawn; exits 1 if one differs, unless
    /// another runtime made the run. An arcade recording draws the board's
    /// picture.
    Video {
        /// The recording's ID, or a unique prefix of at least 4 characters.
        id: String,
        /// The file to write, .png or .apng, outside any git work tree
        /// (default: $GP_HOME/videos/<id>.png).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Which frames: `N`, `A..B` (B excluded), `A..=B` or `A..`. Frame
        /// 0 is power-on and has no picture.
        #[arg(long, default_value = "1..")]
        frames: String,
        /// Pixels per picture pixel, both ways (default 2 on the NES, 1 on
        /// an arcade board, whose picture is 512 by 480).
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=4))]
        scale: Option<u8>,
        /// Only the picture: no band of text, markers or border.
        #[arg(long)]
        no_overlay: bool,
        /// Replace the file if it exists.
        #[arg(long)]
        force: bool,
        /// The ROM file, instead of finding it in $GP_ROM_DIR by hash.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Draw with a theme (a theme directory, docs/formats/theme.md);
        /// repeat for more, bottom first. A recording's pixels have no
        /// roles, so only `*` palette rules, screen particles and the
        /// screen overlay apply. The frames are still checked against the
        /// recording.
        #[arg(long = "theme", value_name = "DIR")]
        themes: Vec<PathBuf>,
    },
    /// Music and sound effects as model data: capture a recording's APU
    /// register log into songs, effects and instruments, check fidelity,
    /// and compare register logs (docs/sound.md).
    Sound {
        #[command(subcommand)]
        cmd: sound::SoundCmd,
    },
    /// Time the whole pipeline on baselines (docs/benchmarks.md) and keep
    /// the timings as metrics named `bench.<source>.<baseline>.*`. Works in
    /// a temporary store, never $GP_STORE. A baseline of an arcade romset
    /// is recorded and replayed on gp-arcade. Exits 1 if a replay or seek
    /// misses the expected state, 2 if every baseline was skipped. Its
    /// subcommands grade the tools on a game (docs/benchmarks.md).
    #[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
    Bench {
        #[command(subcommand)]
        cmd: Option<bench_clips::BenchCmd>,
        /// Baseline files, or folders of them.
        #[arg(required = true)]
        baselines: Vec<PathBuf>,
        /// The ROM file for every baseline, as for `gp baseline check --rom`.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// How many frames to seek to, spread over the recording; each is
        /// the last frame before a checkpoint, the most a seek costs.
        #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u32).range(1..))]
        seeks: u32,
        /// Also write each recording as a video, and time it (refused for
        /// now: gameprinter has no gp video yet).
        #[arg(long)]
        video: bool,
    },
    /// Stage 0's ROM dataset: one ROM's routines, RAM, elements, state
    /// machines, constants, mechanics and open questions as Parquet tables
    /// (docs/formats/rom-dataset.md).
    Dataset {
        #[command(subcommand)]
        cmd: dataset::DatasetCmd,
    },
    /// Sprites: capture every frame of every entity from the sprite tables
    /// and recordings (docs/capture.md).
    Sprites {
        #[command(subcommand)]
        cmd: sprites::SpritesCmd,
    },
    /// Port a game from a ROM you own (new), fetch a published game
    /// (fetch), and build, test and score a game's custom code and corpus
    /// (kit, build, test, hash, score, attest).
    Game {
        #[command(subcommand)]
        cmd: GameCmd,
    },
    /// One mechanic of a game, worked on by a person and their agent: the
    /// page to play and record clips in, and the agent's side of the talk.
    Mechanic {
        #[command(subcommand)]
        cmd: mechanic::MechanicCmd,
    },
    /// A game's labels: names for its RAM, routines and data tables
    /// (docs/formats/labels.md).
    Labels {
        #[command(subcommand)]
        cmd: labels::LabelsCmd,
    },
    /// The rule behind a mechanic, found from the clips and checked frame by
    /// frame against the original; the mechanic page shows it at /refine.
    Rule {
        #[command(subcommand)]
        cmd: rule_refine::RuleCmd,
    },
    /// Game Printer's page, at http://127.0.0.1:7710/: a game's tabs CLIPS
    /// (record clips of the original, hand them to your agent, review them
    /// on the model), REFINE (the background work scoring and refining the
    /// model), PLAY (the model) and THEMES, with your agent's log
    /// beside them. gp mechanic start and watch open it.
    Serve {
        #[command(flatten)]
        opts: serve::ServeOpts,
    },
    /// The ROMs you own, kept in $GP_ROM_DIR: add, list and clean them.
    Roms {
        #[command(subcommand)]
        cmd: roms_cmd::RomsCmd,
    },
    /// Scripted scenes: draft one from the code a clip ran
    /// (docs/scripted-scenes.md).
    Scene {
        #[command(subcommand)]
        cmd: scene_find::SceneCmd,
    },
    /// Sealed runs: held-out play scored by the coordinator alone
    /// (docs/sealed.md).
    Sealed {
        #[command(subcommand)]
        cmd: sealed::SealedCmd,
    },
    /// Themes, new pictures and sounds for a game that leave its model as it
    /// is: check a stack's readability and style, paint
    /// placeholder art, a game's theme kit, fit art to it, publish, and
    /// render a themed video (docs/theme-kit.md, docs/theme-publishing.md).
    Theme {
        #[command(subcommand)]
        cmd: theme::ThemeCmd,
    },
    /// Moves: videos of a performer that later drive a character, kept in
    /// a library in the home with what gp measured of each and who may
    /// use it (docs/moves.md).
    Move(moves::MoveArgs),
    /// Make, publish to and test registries.
    Registry {
        #[command(subcommand)]
        cmd: registry::RegistryCmd,
    },
    /// What gp can do and how to work on the game at hand, with the game
    /// played: the jobs gp does, each with its tools and commands; the way
    /// of working for this kind of game (a port, a game made here with no
    /// ROM, a remake of an earlier build), with the guide to follow and
    /// what the runner can work; the game played on a short input,
    /// with its counters and state read back; and what is known to be
    /// broken, with what to use instead. Run it first, before planning.
    ///
    /// Example: gp orient $GP_HOME/work/mcp/my_hop
    Orient(orient::OrientArgs),
    /// Whether gp has a thing and how to reach it: one query over gp's docs,
    /// guides, skills, commands, MCP tools, quest-log rows, cached GitHub
    /// issues and picture records (their prompts and verdicts). Gives each
    /// hit's record id and path, the short passage that says it, and the
    /// command or tool with when it is used. The index is derived from the
    /// files (docs/search.md): a missing or stale one is built again first.
    ///
    /// Example: gp search pose approve --kind command
    Search(index_cmd::SearchArgs),
    /// The search index: build it again from the files, or say whether it
    /// is fresh.
    Index {
        #[command(subcommand)]
        cmd: index_cmd::IndexCmd,
    },
    /// A page of your own that plays games from a registry, built from the
    /// page this gp carries with no checkout: build it, check it, upload
    /// it to your Cloudflare account (docs/host-your-own.md).
    Page {
        #[command(subcommand)]
        cmd: page_cmd::PageCmd,
    },
    /// Ask about a package folder.
    Package {
        #[command(subcommand)]
        cmd: PackageCmd,
    },
    /// Templates, game folders holding template.toml and a model and no ROM
    /// data, ready to copy: check one against a ROM, build a game made here,
    /// derive, extract, pack, check its font, served and cites.
    Template {
        #[command(subcommand)]
        cmd: TemplateCmd,
    },
    /// The loop's steps: the open steps of every game and copy, with the
    /// ids gp_run's `step` cites (docs/loop.md).
    Loop {
        #[command(subcommand)]
        cmd: loop_cmd::LoopCmd,
    },
    /// A worker's setup on a shared machine.
    Worker {
        #[command(subcommand)]
        cmd: worker::WorkerCmd,
    },
    /// Release the tool itself (the gameprinter repo) on the person's yes,
    /// and the checks before a release.
    Tool {
        #[command(subcommand)]
        cmd: ToolCmd,
    },
    /// Search for presses that run code no run has run yet, with no model
    /// (gp-explore, docs/research/rom-event-model.md). It starts at the end of
    /// each of stage 0's own starts and `--start`'s clips, aims at the routines
    /// the code map has that no start clip ran (or those named, or the targets
    /// of the places the reader stopped), ranks each candidate by the fewest
    /// calls from a routine it ran to a target, and writes what it keeps as
    /// clips from power-on. Its output depends only on the ROM, the start and
    /// the seed
    Explore(explore::ExploreArgs),
    /// Watch stage 0 on a ROM as it runs: a session whose events (the code,
    /// banks, edges and pointer values each run shows first, the places the
    /// static reader stopped that a run went past, what the reader reads
    /// after the runs, the search's progress and kept clips) are written to
    /// $GP_HOME/watch/NAME/events.ndjson as they come, for `gp watch
    /// events --follow` and `gp mechanic watch`'s page to follow
    Watch {
        #[command(subcommand)]
        cmd: watch::WatchCmd,
    },
    /// Clips the original's code chooses, written as a clip set from a
    /// game's package: dense clips found by a coverage-guided search of
    /// presses (docs/research/dense-clips.md).
    Capture {
        #[command(subcommand)]
        cmd: capture::CaptureCmd,
    },
    /// Run a ROM from power-on through an input log and store a recording
    /// (docs/recording.md).
    Record(recordings::RecordArgs),
    /// Replay a recording and check every frame against it.
    Replay(recordings::ReplayArgs),
    /// Read raw console state such as `ram[0x0770]` or `cpu.pc` at a frame of
    /// a recording. It reads the frame from the recording's trace if it has
    /// one. For `bus[...]` or a recording without a trace it restores the
    /// nearest checkpoint and replays, and exits 1 if the state it reaches
    /// isn't the one recorded.
    Query(recordings::QueryArgs),
    /// Run a recording until a condition over raw state holds, such as
    /// `ram[0x0770] == 1`, and print the frame where it does. A recording
    /// with a trace needs no replay up to its last frame. It exits 1 if the
    /// condition never holds, or if the state it stops at isn't the one
    /// recorded.
    RunUntil(recordings::RunUntilArgs),
    /// Traces of a recording: its full state at any frame, and CPU
    /// instructions over a window of frames.
    Trace {
        #[command(subcommand)]
        cmd: recordings::TraceCmd,
    },
    /// List a recording's events (interrupts, sprite 0 hits, bank switches,
    /// controller reads, register writes). Read from its event stream, or by
    /// replay when it has none.
    Events(recordings::EventsArgs),
    /// Stored recordings.
    Recordings {
        #[command(subcommand)]
        cmd: recordings::RecordingsCmd,
    },
    /// FCEUX and BizHawk movies, imported as input logs (docs/movies.md).
    Movie {
        #[command(subcommand)]
        cmd: movie::MovieCmd,
    },
    /// Read a ROM's code with what runs of it did: listings with each
    /// instruction's count and each branch's ways, and the tables a RAM
    /// byte indexes (docs/code-reading.md).
    Code {
        #[command(subcommand)]
        cmd: code::CodeCmd,
    },
    /// Run a ROM under clips and say what its code did. It lists the PRG bytes
    /// the code executed and every transfer of control by bank, with the
    /// pointer values at each `jmp (ptr)`. gp-events names these levels L0 and
    /// L1 (docs/research/rom-event-model.md). Each clip runs from power-on: its
    /// start's presses (or a recording's input) and then its own. Addresses are
    /// named as `gp model static` names them; the same ROM and clips give the
    /// same output. With --window or --diff-*, it reports by routine of the
    /// code map instead, and can compare two sides (docs/code-reading.md)
    Reach(reach::ReachArgs),
    /// Measure an original's per-frame CPU work, for a model of a random
    /// generator stepped in an idle loop (docs/cycles.md). Analysis only.
    Cycles {
        #[command(subcommand)]
        cmd: cycles::CyclesCmd,
    },
    /// Read one game element's code from the original's run: the routine
    /// that wrote a measure's byte on a clip's frame and every input it
    /// read (the element-extraction skill, steps 2 and 3).
    Element {
        #[command(subcommand)]
        cmd: element::ElementCmd,
    },
    /// The picture-gap detector: a scored run's clips played again, and the
    /// screen measure's boxes on each compared frame put down to a cause.
    Picture(picture::PictureArgs),
    /// Each non-exact clip of a scored run, its detector class and its
    /// proposals for the model's numbers. Never writes the model.
    Solve(solve::SolveArgs),
    /// A decision model plays a level, by search from savestates: it
    /// orders the moves, the emulator says which work
    /// (docs/research/laya-level-play.md).
    Farm(farm::FarmArgs),
    /// Blind mode for a top-down game (docs/research/topdown-extension.md). It
    /// plays from power-on through a class select and reads the player's bytes
    /// on both axes and the health that drains. Its search moves in eight ways,
    /// in an order a decision model gives.
    FarmTopdown(farm::topdown::TopdownArgs),
    /// The local runtime host: interpreter sessions, parallel scenario
    /// runs, background builds, playable links on localhost, and the speed
    /// targets (docs/host.md).
    Host {
        #[command(subcommand)]
        cmd: host::HostCmd,
    },
    /// Serve the agent tools over MCP on stdin and stdout, for an agent to
    /// edit a working copy of a template by model path and check it
    /// (docs/mcp.md).
    Mcp(mcp::McpArgs),
    /// The content-addressed evidence store.
    Store {
        #[command(subcommand)]
        cmd: store::StoreCmd,
    },
    /// gp about itself: its published build and its command list.
    #[command(name = "self")]
    Itself {
        #[command(subcommand)]
        cmd: publish::SelfCmd,
    },
}

#[derive(Subcommand)]
enum ToolCmd {
    /// Release gp on the person's yes: run `just release LABEL` in this
    /// gameprinter checkout with GP_RELEASE_ASK naming the ask the person
    /// said yes to (docs/release.md). From an agent it waits for that yes
    /// as a card on the person's page; on their YES the loop's runner runs
    /// it. In the person's own shell it is `just release`. Example: gp tool
    /// release 0.2.0
    Release(tool_release::ToolReleaseArgs),
    /// The checks before a release of gp, which `just release` runs first
    /// (docs/release.md): the tree is committed and at main, main is
    /// origin's main, the dry run of the release's cut passes (the
    /// commit's checks on GitHub are green and the changelog has the
    /// version's section), then `just check` with the slow tests and `just
    /// check-web`. It stops at the first
    /// that fails, naming the failed step and tests, and dispatches,
    /// builds for upload and pushes nothing. A check whose program isn't
    /// on PATH is skipped with a line. Example: gp tool preflight
    /// --before-push
    Preflight(tool_preflight::ToolPreflightArgs),
}

#[derive(Subcommand)]
enum AssetsCmd {
    /// The sprite edits your agent proposed for your copies (assets_edit),
    /// and your answer to each from a terminal: list, accept, reject, undo.
    /// Your page shows each as a card with the same answers. Example: gp
    /// assets proposal list
    Proposal {
        #[command(subcommand)]
        cmd: assets_proposal::ProposalCmd,
    },
    /// Decode a ROM's assets into files: tiles as indexed PNG, palettes,
    /// metatiles, levels, tables, text and pointer tables as TOML, object
    /// lists and music as directories of TOML files, plus the asset map as
    /// assets.toml. The map is the one for the ROM's hash in $GP_ASSETS, or
    /// in the tool repo's and each game's assets/, unless one is given.
    Lift {
        /// The ROM file.
        rom: PathBuf,
        /// The directory to write, outside any git work tree (default
        /// $GP_HOME/work/assets/<source-id>). A directory that already
        /// holds a lift (an assets.toml) is refused unless `--force`, since
        /// its files may have been edited.
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// The asset map, instead of finding one by the ROM's hash.
        #[arg(long)]
        map: Option<PathBuf>,
        /// Lift into a directory that already holds a lift, replacing the
        /// files of the names it writes (nothing else in it is touched).
        #[arg(long)]
        force: bool,
    },
    /// Encode a lifted directory back into ROM bytes and compare them with
    /// a ROM: the round-trip check, which exits 1 naming each asset and
    /// offset that differs. Nothing is written.
    Pack {
        /// A directory written by gp assets lift (its assets.toml says how
        /// to pack it).
        dir: PathBuf,
        /// The ROM to compare with.
        #[arg(long, value_name = "ROM")]
        check: PathBuf,
        /// Give the bytes compared and the differences in the JSON as
        /// PREFIX.bytes_covered and PREFIX.differences.
        #[arg(long, value_name = "PREFIX")]
        metrics: Option<String>,
    },
    /// Copy a lifted directory with every presentation slot of a model
    /// replaced by a placeholder of the same shape (licensed CC0-1.0) and
    /// the slots the simulation reads unchanged, record each slot's status
    /// and provenance in slots.toml, and with `--json` print the slot
    /// catalog (docs/stubs.md has the details)
    Stub {
        /// A model directory (holding model.toml, and optionally
        /// fidelity.toml).
        model: PathBuf,
        /// A directory written by gp assets lift for the model's source.
        #[arg(long)]
        lifted: PathBuf,
        /// The directory to write, outside any git work tree.
        #[arg(short, long)]
        out: PathBuf,
        /// The license of the original assets, as an SPDX expression, for
        /// their provenance (Moss Hop's are Apache-2.0). Without it they're
        /// LicenseRef-template-source when the model directory holds an
        /// open-tier template.toml, and LicenseRef-own-copy (from the
        /// person's own copy, never shared) otherwise.
        #[arg(long, value_name = "SPDX")]
        original_license: Option<String>,
        /// Write into a directory that already holds a lift or a stub.
        #[arg(long)]
        force: bool,
    },
    /// Edit an entity's sprite set in an external pixel editor
    /// (docs/sprite-editing.md). It writes the set in the image config's
    /// layout and starts the editor if it's installed (Pixelorama first;
    /// nothing is downloaded), then brings each save back through every edit
    /// check as a proposal in the copy's history (or placed, with `--place`).
    Open(crate::assets_open::OpenArgs),
    /// Write each span's content into the ROM's asset map: its BLAKE3, its
    /// length and a fingerprint of each 16 bytes (hashes, not ROM data),
    /// after the map's last asset. `gp assets find` finds the spans in other
    /// dumps by it (docs/assets.md, "Content").
    Hash {
        /// The ROM the map describes, the person's own.
        rom: PathBuf,
        /// The asset map, instead of finding one by the ROM's hash.
        #[arg(long)]
        map: Option<PathBuf>,
        /// Also write the fingerprints of the whole PRG (`[code]`), which
        /// `gp assets find` compares a ROM's program with to pick the
        /// model. Kept when the map has them already.
        #[arg(long)]
        code: bool,
        /// Compare the map's section with the ROM's instead of writing it,
        /// and write nothing: exit 1 when it is stale.
        #[arg(long)]
        check: bool,
    },
    /// Find a game's assets in any dump of it: another header, revision,
    /// region or re-release, at any offset in any bank. Each template of
    /// the game (its `template.game`) is compared by the content its asset
    /// map holds (gp assets hash), the model is picked by the program
    /// found, and each asset is reported found unchanged (where), found
    /// with small changes (where and how much) or missing. A ROM the
    /// ROM no game's roms.toml knows gets a draft entry (docs/sources.md).
    Find {
        /// The game id (a template's `template.game`, such as mosshop),
        /// or a template's id.
        game: String,
        /// The ROM to search.
        #[arg(long)]
        rom: PathBuf,
        /// Also lift the found assets with the chosen template's map into
        /// this directory, outside any git work tree.
        #[arg(long, value_name = "DIR")]
        lift: Option<PathBuf>,
        /// Lift into a directory that already holds a lift.
        #[arg(long, requires = "lift")]
        force: bool,
    },
}

// Parsed once a run, as Cmd is: refine's arguments are the large ones.
#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum ModelCmd {
    /// Check a model directory: model.toml against the schema (references,
    /// roles, events, extensions, evidence for every fact, each evidence
    /// ref's file and line, in the repo or package or in a pinned download
    /// under $GP_HOME/work, skipped with a notice when that isn't there),
    /// and fidelity.toml, if there is one, against the model. A
    /// profiles.toml beside it is checked too. Prints the facts by source.
    /// Exits 1 on any problem.
    Check {
        /// A game: its name, or a directory holding model.toml (and
        /// optionally fidelity.toml and profiles.toml)
        dir: PathBuf,
        /// A directory written by gp assets lift: also check each asset slot
        /// filled from that asset map against the asset it names.
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
        /// The directory evidence refs are relative to (default: the
        /// package folder for a game's model, else the git work tree the
        /// model is in, else the model's directory).
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
    },
    /// A model's mechanic catalog: every mechanic it uses, from the record
    /// the simulation's components and the model's hooks declare (system,
    /// parameters with types, units and ranges, reads and writes, events,
    /// assumptions, invariants, measures, the primitives it's built from,
    /// and for a hook the general mechanic it's like), the class of every
    /// model path (mechanic, parameter, content or presentation), the hooks
    /// that are still game-specific code, and the problems found by holding
    /// the model to the records (docs/mechanics.md). Exits 1 when the model
    /// and a record disagree.
    Mechanics(mechanics::MechanicsArgs),
    /// Stage 0, the static harvest, is every part of a model the ROM's code
    /// settles without running it, from the ROM and the asset map only
    /// (docs/plan-extraction-process.md). Elements from the code's dispatch and
    /// what each routine touches; constants, thresholds and periods; state
    /// machines from the bytes the code branches on and writes by constant;
    /// mapping rows; model facts, each with the instruction it comes from; and
    /// open facts with the routine and bytes that decide them. `--grade KEY`
    /// grades it against a game's answer key (games/mosshop/static-key.toml).
    /// On an arcade romset it reads the main Z80's code alone: routines and
    /// their roles, the interrupts, record tables, state machines, counters,
    /// timers, input and the random routine (docs/code-reading.md).
    Static(model_static::StaticArgs),
    /// Refine a working copy of a game's model against the original, clip
    /// by clip from its corpus, through the lockstep: the clips checked
    /// against the ROM first, numbers fitted from the original's state at
    /// each clip's start and written as facts with evidence, shape
    /// questions asked in questions.toml. Without --lockstep, the loop
    /// measures store recordings (--recording) as gp model propose does and
    /// runs gp validate between rounds: a measured fact a failing check
    /// backs is written, answered questions are written as stated facts,
    /// the rest asked.
    Refine(refine::RefineArgs),
    /// A model and a state mapping from the ROM alone, by playing it. Blind
    /// discovery finds the player and its buttons. Then runs of the game
    /// measure the player's speeds, jump and size. Facts are `observed`,
    /// each with the frames it came from (crates/gp-cli/src/model_blind.rs).
    Blind(model_blind::BlindArgs),
    /// Derive the model's hand-written facts from what their evidence
    /// cites (docs/derivation.md): the constant, immediate or data row a ref
    /// names in assembly source (evidence), the value the routine's code
    /// computes there by constant propagation (code), the table the line's
    /// label names lifted through the asset map, the asset slots against the
    /// map, and the generator scripts the evidence names rerun over the
    /// lifted assets (data, with `--assets`), and the feel parameters
    /// measured from recordings (recordings, with `--recording`). Each fact
    /// either agrees or differs, or is new or underivable (with the class
    /// that could derive it and why); a question goes into questions.toml
    /// where a derived value differs.
    Derive {
        dir: PathBuf,
        /// Which derivers: evidence, code, data, recordings or all (repeat
        /// or comma-separate).
        #[arg(long, default_value = "all")]
        from: Vec<String>,
        /// A directory gp assets lift wrote, for `--from` data.
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
        /// Recordings (IDs with frame traces) for `--from` recordings.
        #[arg(long = "recording", num_args = 1..)]
        recordings: Vec<String>,
        #[arg(long, default_value = "1..")]
        frames: String,
        /// The directory refs are relative to (default: the game's package
        /// folder when DIR is one, else the git work tree DIR is in).
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Don't write questions.toml.
        #[arg(long)]
        no_questions: bool,
        /// List every fact, not only those that differ or are new.
        #[arg(long)]
        list: bool,
    },
    /// Measure the model's feel parameters from store recordings. gp track
    /// finds the player and the enemies, and their positions and the
    /// controller give the player's movement (walk and run speed,
    /// acceleration), its jump (speed, gravity, held gravity, fall limit and
    /// rise by hold time) and the enemies' steps, periods and speeds. Each is
    /// proposed as a fact by model path, compared with the model's own, and
    /// where the measurement can't decide, a question goes into the
    /// directory's `questions.toml` (docs/mechanics.md).
    Propose {
        dir: PathBuf,
        /// Recording IDs (or unique prefixes) with frame traces.
        #[arg(long = "recording", required = true, num_args = 1..)]
        recordings: Vec<String>,
        /// Which frames: `N`, `A..B`, `A..=B` or `A..`.
        #[arg(long, default_value = "1..")]
        frames: String,
        /// Don't write questions.toml.
        #[arg(long)]
        no_questions: bool,
    },
    /// List the questions in a working copy's questions.toml, and answer
    /// them: an answer to a number's question is written into the model as
    /// a stated fact.
    Questions {
        dir: PathBuf,
        /// ID=N: choose candidate N (from 1) of question ID. Repeatable.
        #[arg(long = "answer", value_name = "ID=N")]
        answers: Vec<String>,
    },
    /// Fail if the model or contract isn't in canonical form.
    /// Rewrite model.toml and fidelity.toml in their canonical form, the
    /// one text each model has. With `--check`, write nothing and exit 1 if
    /// either isn't in it.
    Fmt {
        dir: PathBuf,
        /// Write nothing; exit 1 if either file isn't in canonical form.
        #[arg(long)]
        check: bool,
    },
    /// Make a one-file model a model in parts: model.toml and part files
    /// model/NAME.toml, by a fixed rule (docs/model.md, "A model in
    /// parts"). The board looks, the scenes and the evidence go in their
    /// own files; the rest stays in model.toml. The parsed model stays the
    /// same. `gp model join` goes back.
    Split {
        /// A game's folder holding model.toml.
        dir: PathBuf,
    },
    /// Make a model in parts one model.toml again, and take the model/
    /// folder away. The parsed model stays the same.
    Join {
        /// A game's folder holding model.toml and model/.
        dir: PathBuf,
    },
    /// List every fact that differs between two models, by model path.
    /// Exits 1 if any does.
    Diff {
        /// A model directory or model.toml file.
        a: PathBuf,
        /// A model directory or model.toml file.
        b: PathBuf,
    },
    /// Write the model's mutants (`[[mutant]]`): each number up by one (a
    /// fraction by a sixteenth) and each flag turned over (`constant`, or
    /// `period` for `period`, `every` and `after`), each transition deleted,
    /// each condition, `stops` entry and tile kind dropped (`input`), and
    /// each pair of adjacent systems swapped (`order`). Pictures and
    /// documentation are left alone.
    Mutants {
        /// A model directory or model.toml file.
        dir: PathBuf,
        /// The file to write (default: mutants.toml beside model.toml).
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Print the JSON Schema of the format WHICH names.
    /// Print the JSON Schema of the format WHICH names. `gp self schemas`
    /// writes them all to schema/ (`just docs`).
    Schema {
        #[arg(value_enum)]
        which: schemas::Which,
    },
}

#[derive(Subcommand)]
enum BaselineCmd {
    /// Record each baseline into a temporary store and check its frame
    /// hashes, lag frames and RAM assertions. A baseline whose ROM isn't in
    /// $GP_ROM_DIR is skipped; our own test ROM is built in, so its
    /// baselines always run. Exits 1 if any check fails.
    Check {
        /// Baseline files, or directories of them. By default, every .toml
        /// under the nearest baselines/ directory.
        files: Vec<PathBuf>,
        /// Also run each baseline with video rendering on, and fail if its
        /// frame hashes change.
        #[arg(long)]
        video: bool,
        /// The ROM file for every baseline checked, instead of finding each
        /// in $GP_ROM_DIR by hash; for a game built from source, such as the
        /// reference game (`just mosshop`). A baseline that expects another
        /// SHA-256 can't be checked.
        #[arg(long)]
        rom: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum InterpCmd {
    /// Run a model through an input log, through its game's module or the
    /// built-in interpreter, and print its frame count, the digest of its
    /// per-frame state hashes, and its state at the last frame by model path.
    Run(interp::RunArgs),
    /// Check that each level's goal can be reached by the player's own
    /// moves (gp_interp::reach, the player alone) and measure the jump's
    /// envelope, through the game's module. With `--record`, also search each
    /// level with its enemies and rules for a run to the goal and write it as
    /// a model baseline, `MODEL/baselines/<level>.toml`. Exits 1 when a goal
    /// can't be reached or no run is found.
    Reach {
        /// A model directory (holding model.toml), a model.toml file or a
        /// game's name.
        model: PathBuf,
        /// The game's built module. Needed for a model with hooks.
        #[arg(long)]
        module: Option<PathBuf>,
        /// The model's lifted assets (default:
        /// $GP_HOME/work/assets/<model.source>).
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
        /// Only this level (repeat for more; default: every level).
        #[arg(long)]
        level: Vec<String>,
        /// Record a run through each level as a model baseline.
        #[arg(long)]
        record: bool,
    },
    /// Replay every model baseline in MODEL/baselines/ in the interpreter,
    /// each from its level, and compare its digest and expectations.
    /// Exits 1 if any differs.
    Baselines {
        /// A model directory holding model.toml and baselines/.
        model: PathBuf,
        /// The game's built module (default, for a game with hook code:
        /// the one built from this gp's kit, as gp game build gives it).
        #[arg(long)]
        module: Option<PathBuf>,
        /// Run no module: the built-in interpreter with the hooks gp
        /// itself links for the model, which only gp's own test models
        /// have. With the default run it holds a module to the native run
        /// of the same code.
        #[arg(long, conflicts_with = "module")]
        native: bool,
        /// The model's lifted assets (default:
        /// $GP_HOME/work/assets/<model.source>).
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
        /// Rewrite each baseline that differs with what its input gives
        /// now: its digest and its expectations at the last frame. For a
        /// baseline written by hand, and after a change meant to change
        /// play; read the diff before committing it.
        #[arg(long)]
        write: bool,
    },
    /// Run the original and the model on the same input, and compare them
    /// frame by frame through the model's state mapping. Each mapped model
    /// path gets a line with its agreement and its first difference, and
    /// the lockstep's report follows. Exits 1 if any path disagrees.
    Compare(interp::CompareArgs),
    /// The original's state as a model state, through the state mapping
    /// read in reverse: at a frame of an input, or in a snapshot file of
    /// the original. Prints a note for every part (loaded, approximated or
    /// missing when the mapping doesn't hold it). With `--out` it writes the
    /// canonical model state, which any runtime of the model loads with the
    /// runtime protocol's load-state.
    Translate(translate::TranslateArgs),
    /// The game's own moments in a run of the original (jumps, landings,
    /// deaths, lives lost, counter changes, level changes), read from the
    /// state mapping's measures, and what the model does at each on the same
    /// presses from the original's state half a second before it. An
    /// example line reads "jump 1 at frames 218-250 (3.6 s) rises 66 px; the
    /// model too, on the same frame, 52 px".
    Moments(moments::MomentsArgs),
    /// Measure the model's enemies (their components and `ext` hooks)
    /// against the original's enemy slots, slot life by slot life.
    Slots(slots::SlotsArgs),
    /// Run the scenarios: short generated presses, on the original
    /// and on the model from the original's state, measured apart.
    Scenarios(scenarios_cmd::ScenariosArgs),
    /// Record the original's random draws on an input, at the draw sites the
    /// state mapping's `[[draws]]` names: each read of a site's random byte by
    /// its instruction, with the frame, in order. The script lets the
    /// lockstep make the rebuild choose as the original did
    /// (docs/formats/draws.md). With `--find ROM` and no model, find the game's
    /// random register and its draw sites from the run instead and propose
    /// `[[draws]]` entries for review, as that page's section "Finding draw
    /// sites" says; a model or `--mapping` given too scores them against its
    /// hand-written sites.
    Draws(interp_draws::DrawsArgs),
}

#[derive(Subcommand)]
enum GameCmd {
    /// Port a game from a ROM you own that no game names yet: its folder (a
    /// template) in the games checkout, with a model skeleton for the
    /// genre, the ROM's hashes in roms.toml, pins that hold, and no clips.
    /// With --empty, a new game from nothing instead: the smallest game
    /// that builds, validates and plays on the page (one stage of floor, a
    /// player that walks and jumps, its own pictures as plain shapes, no
    /// sound), as a copy in $GP_HOME/work/mcp/GAME. Writes over nothing
    New {
        /// The game's id: lower-case letters, digits and dashes (rooftop-usa).
        /// With --empty, the new game's name: letters, digits and _ (my_hop)
        game: String,
        /// The ROM, already in $GP_ROM_DIR (`gp roms add` puts it there): a
        /// path to it, or its path in $GP_ROM_DIR as `gp roms scan` prints
        /// it (nes/rooftop.nes)
        #[arg(long, required_unless_present = "empty")]
        rom: Option<PathBuf>,
        /// The genre: platformer, topdown, gridhop, events or other
        #[arg(long, required_unless_present = "empty")]
        genre: Option<String>,
        /// Start from nothing: no ROM and no template. Example: gp game new
        /// my_game --empty
        #[arg(long, conflicts_with_all = ["rom", "genre", "namespace", "games", "no_draws", "source", "own_id"])]
        empty: bool,
        /// Name the game GAME yourself. Without it GAME must be the id `gp
        /// roms scan` gives the ROM (from the games checkout's known list,
        /// the arcade set, or the file's name), so everyone porting one ROM
        /// gets one folder
        #[arg(long)]
        own_id: bool,
        /// The game's title (default: the ROM's name in the games checkout's
        /// known list or its arcade set's, else GAME)
        #[arg(long)]
        title: Option<String>,
        /// The package's namespace, NS in NS/GAME (default: the one the other
        /// games in the checkout share, or local for the checkout's first game)
        #[arg(long)]
        namespace: Option<String>,
        /// The games checkout (default: $GP_GAMES_DIR, else a `games` folder
        /// at or beside the current folder or one above it, else gp's own,
        /// $GP_HOME/games, made if it isn't there)
        #[arg(long)]
        games: Option<PathBuf>,
        /// Leave out the search for draw sites on an idle run
        #[arg(long)]
        no_draws: bool,
        /// The source ID to register the ROM under in roms.toml (default:
        /// GAME)
        #[arg(long)]
        source: Option<String>,
    },
    /// Fetch NAME@VERSION by id into a folder, checking every signature (with --root) and
    /// hash, and lift every ROM entry it finds in the ROM folder.
    ///
    /// Without --id, the id is the one the registry's index lists for that version, and
    /// the output says so. Without @VERSION too, the version is the newest one the index
    /// lists that isn't yanked (over s3:// or https, the catalog's latest). A version
    /// yanked for security is fetched only with --id, and so is any version of a
    /// registry with no yank list (yanks.toml, which gp registry reindex writes).
    Fetch {
        /// NAME@VERSION, or NAME alone with no --id. Example: acme/rooftop@1.0.9
        name: String,
        /// The package's exact id. Without it, the id comes from the registry's index.
        #[arg(long)]
        id: Option<String>,
        /// The registry: a folder, s3://BUCKET or an https address.
        #[arg(long)]
        from: String,
        /// A file holding the registry's root public key, to check signatures.
        #[arg(long)]
        root: Option<PathBuf>,
        /// The working copy to write, outside any git work tree.
        #[arg(long)]
        into: PathBuf,
        #[arg(long)]
        rom_dir: PathBuf,
    },
    /// Write the module kit: the tool's sources for a game module and the
    /// crates they need, ready for a build with no network. Made from the
    /// checkout gp was built from (or GP_TOOL_SRC); a released gp away from
    /// its source writes the kit it carries.
    Kit {
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Score a game from its package and the ROM alone, in this $GP_HOME:
    /// every clip and curve derived from the corpus plan and the ROM, played
    /// through the module, and the score record written to FILE. Exits 1
    /// when the corpus has problems.
    Score {
        dir: PathBuf,
        /// The game's built module (default: the package's play/module.wasm).
        #[arg(long)]
        module: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Attest a published version of a game: derivation, module build and
    /// score, as signed statements under attest/<id>/ in the registry. Takes
    /// a clean `gp game score` output of the package.
    Attest {
        /// The package's folder (a working copy of the published version).
        dir: PathBuf,
        /// The `gp game score` output.
        #[arg(long)]
        score: PathBuf,
        /// The module kit the module was built from (`gp game kit -o DIR`).
        #[arg(long)]
        kit: PathBuf,
        /// The module (default: the package's play/module.wasm).
        #[arg(long)]
        module: Option<PathBuf>,
        /// The published package's id.
        #[arg(long)]
        id: String,
        /// The registry: a folder, git:PATH or s3://BUCKET.
        #[arg(long)]
        to: String,
        /// The namespace's signing key file.
        #[arg(long)]
        key: Option<PathBuf>,
    },
    /// Share a game with its own pictures (a new game, made from a template
    /// such as Moss Hop, whose template says how = "build" or "authored"):
    /// built for the page and published into your own registry on this
    /// computer ($GP_HOME/work/share/registry, namespace local), with the
    /// page beside it. gp registry publish compares it with every ROM in
    /// $GP_ROM_DIR first and refuses it if it holds anything of one. Each
    /// share is a new version. It prints the link gp serve plays it at
    /// (/share/p?g=local/NAME) and what it takes for other people to open
    /// it. Every theme made for the game ($GP_HOME/work/themes/, the new-game
    /// journey's "Give it a look") goes in the package, offered in Settings,
    /// and the link opens in one of them. With --source, the https address
    /// your registry will be read at (--registry its folder, --namespace
    /// yours), the page reads the game from there, so the registry and the
    /// page put online on two hosts play the link for anyone
    /// (docs/host-your-own.md). Nothing is sent anywhere
    Share {
        /// The game's folder (a copy template_fork made). Example:
        /// $GP_HOME/work/mcp/my_hop
        dir: PathBuf,
        /// Its title on the page (default: the folder's name in words).
        /// Example: --title "My Hop"
        #[arg(long)]
        title: Option<String>,
        /// The look the link opens in: a theme made for the game, by its
        /// name or its look's id, or `own` for the game's own pictures
        /// (default: the theme of it changed last, else its own pictures).
        /// Example: --look hop-night
        #[arg(long)]
        look: Option<String>,
        /// Your registry's folder, such as a clone of your public GitHub
        /// repo (default: $GP_HOME/work/share/registry). It is written as a
        /// folder: nothing is committed or pushed. Example: --registry
        /// ~/harbor-registry
        #[arg(long)]
        registry: Option<PathBuf>,
        /// The folder the page is written to (default:
        /// $GP_HOME/work/share/page). Example: --page ~/harbor-page
        #[arg(long)]
        page: Option<PathBuf>,
        /// The https address the page reads your registry at once it is
        /// online (default: `.`, the registry beside the page). Example:
        /// --source https://raw.githubusercontent.com/acme/harbor-registry/main
        #[arg(long)]
        source: Option<String>,
        /// The namespace the game is published under (default: local), one
        /// your registry grants. Example: --namespace acme
        #[arg(long)]
        namespace: Option<String>,
    },
    /// Build a game's module from its package folder and the kit, in a
    /// sandbox that reads nothing else and has no network. Exits 1 when the
    /// hook crate breaks the rules, 2 when the build fails. With no
    /// `--kit` and no `-o`, the module is built from this gp's own kit into
    /// $GP_HOME/work/modules (or reused from there), as every tool that
    /// opens the model does, and its path printed. A package with no
    /// Cargo.lock is built with the kit's; `--update-lock` writes the
    /// package's from it, to commit. With `--kit` or `--update-lock` and no
    /// `-o`, the module is written to $GP_HOME/work/modules/NAME.wasm.
    /// Example: gp game build $GP_HOME/work/mcp/my_hop
    Build {
        dir: PathBuf,
        /// The module kit (default: this gp's, made once with gp game kit).
        #[arg(long)]
        kit: Option<PathBuf>,
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Write the package's Cargo.lock from the kit's, first.
        #[arg(long)]
        update_lock: bool,
        /// The module PLAY uses while a game is tuned: the same game,
        /// compiled in about a second after a change to its code instead
        /// of about 25, into a larger file kept apart. Nothing scores or
        /// publishes it.
        #[arg(long, conflicts_with_all = ["kit", "out", "update_lock"])]
        tuning: bool,
    },
    /// Give a game its own code: a hook crate in DIR/ext (one hook that
    /// counts frames, to write the game's rule in), and the [hooks] of
    /// DIR/package.toml that names it, so `gp game build` and `gp game
    /// share` build its module. The crate depends on gp-sim alone, by a
    /// path to this gp's source. Writes over nothing: on a game that has
    /// its crate it only puts that path right and adds a missing [hooks].
    /// Then give a kind of body the hook in model.toml (`ext = "HOOK"`).
    /// Example: gp game hooks $GP_HOME/work/mcp/my_hop
    Hooks {
        /// The game's folder, holding model.toml. Example:
        /// $GP_HOME/work/mcp/my_hop
        dir: PathBuf,
        /// The first hook's name: letters, digits and _ (default: the
        /// model's name and _rule). Example: --hook my_hop_drift
        #[arg(long)]
        hook: Option<String>,
    },
    /// What of a game's folder differs from the game as it was last kept:
    /// each file added, changed or removed, and for a TOML file each value
    /// that moved, by its path. A game is tuned by changing its files and
    /// playing them on the page, with nothing committed; this says what is
    /// not kept yet. For a folder in a git repo "last kept" is the repo's
    /// HEAD; for one in none (a copy under $GP_HOME/work/mcp) gp keeps a
    /// repo of its own for it in $GP_HOME/work/kept, made with the copy.
    /// Example: gp game changed $GP_HOME/work/mcp/my_hop
    Changed {
        /// The game: its folder, holding model.toml, or its name
        dir: PathBuf,
        /// The game was made just now: it is kept as it is first
        /// (template_fork)
        #[arg(long, hide = true)]
        made: bool,
    },
    /// Compare a remade game with its earlier build, no ROM involved: A (the
    /// original to match) and B played on the same input through their
    /// modules, built when missing, and for each named value the first
    /// frame the two part, both values there and both at the end. The
    /// values are the level, each rule's state and each counter both have
    /// by one name, and the pairs --map names; what only one has is
    /// listed. Exits 0 when nothing parts, 1 when something does. Example:
    /// gp game compare old_hop my_hop --frames 600 --hold right@10-200
    Compare(game_compare::CompareArgs),
    /// Keep a game's changes: everything in its folder that differs from
    /// the game as last kept, as one commit (of the folder's own files and
    /// no others, in its git repo, or in the repo gp keeps for a copy).
    /// Run it on the person's word, when they have played the change and
    /// said keep. It then replays the game's baselines and names each that
    /// has to be recorded again. Nothing is pushed. Example: gp game keep
    /// $GP_HOME/work/mcp/my_hop -m "A faster walk"
    Keep {
        /// The game: its folder, holding model.toml, or its name
        dir: PathBuf,
        /// The commit's subject (default: the game's name and how many
        /// files changed). Example: -m "A faster walk"
        #[arg(short, long)]
        message: Option<String>,
    },
    /// Drop a game's changes: its folder's files put back as they were
    /// last kept, and files it didn't have then removed. What is taken
    /// away is first kept as a commit of its own (refs/gp/dropped/...),
    /// which the output names, so a drop made by mistake can be had back.
    /// Run it on the person's word. Example: gp game drop
    /// $GP_HOME/work/mcp/my_hop
    Drop {
        /// The game: its folder, holding model.toml, or its name
        dir: PathBuf,
    },
    /// Run a game's hook crate tests as `gp game build` builds it: in a
    /// copy of the kit's tree under $GP_HOME/work/module-build, in the
    /// sandbox, offline, with the package's lock (the kit's when it has
    /// none, or one that doesn't fit), for this machine. Nothing is written
    /// in the package folder (no ext/Cargo.lock, no target).
    /// Exits 1 when a test fails, with cargo's last lines.
    Test {
        dir: PathBuf,
        /// The module kit (default: this gp's, made once with gp game kit).
        #[arg(long)]
        kit: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum PackageCmd {
    /// Print the changed package folders of the checkout, one a line
    /// (docs/packages.md, "Which packages changed"). A file is the nearest
    /// package folder's above it, so a theme's file is the theme's; a
    /// game's roms.toml or package.toml takes the packages inside it with
    /// it; a file outside every package is sorted by the checkout's
    /// changed.toml (`every`: a change to every package; `none`: to none;
    /// in neither: every package, said on stderr). A deleted package is
    /// printed with a line saying it is gone. Give one of --staged,
    /// --since or --since-pass.
    #[command(group(clap::ArgGroup::new("since_what").required(true).args(["staged", "since", "since_pass"])))]
    Changed {
        /// Any folder in the checkout (default: this one).
        #[arg(long)]
        root: Option<PathBuf>,
        /// The packages with staged changes. Example: --staged
        #[arg(long)]
        staged: bool,
        /// The packages that differ between REV and HEAD. A REV that is no
        /// commit here, or all zeros (a first push's), is every package,
        /// said on stderr. Example: --since origin/main
        #[arg(long, value_name = "REV")]
        since: Option<String>,
        /// The packages changed since their last pass under NAME (`gp
        /// package passed NAME DIR...`), or never passed. A pass recorded
        /// by another gp version counts as a change. Example: --since-pass
        /// check-all
        #[arg(long, value_name = "NAME")]
        since_pass: Option<String>,
        /// With --since-pass: a pass by another gp version still counts.
        #[arg(long, requires = "since_pass")]
        same_gp_ok: bool,
        /// Only the packages whose hook code changed (a file under their
        /// ext/); with every package
        /// changed, every package with hook code. Gone ones aren't printed.
        #[arg(long)]
        module: bool,
    },
    /// Record that package folders passed a check under NAME, as they are
    /// now (their files, their games' ROM entries, the checked files
    /// outside them and this gp's version), for `gp package changed
    /// --since-pass NAME`. Kept in
    /// $GP_HOME/work/package-passes/REPO/NAME.json.
    Passed {
        /// The check's name. Example: check-all
        name: String,
        /// The package folders that passed.
        #[arg(required = true)]
        dirs: Vec<PathBuf>,
    },
    /// Sort every file and every field of a package folder into four
    /// buckets: ours, reference, from the ROM and needs rewrite. Compares
    /// with each ROM of its `[[rom.entry]]` found by hash in $GP_ROM_DIR
    /// and prints no ROM byte. With no ROM it says that nothing was
    /// compared. A theme's package, naming no ROM of its own, is compared
    /// with the ROM sets of the game it is for only with --game-roms
    /// (or --need-roms), and says so when it isn't. Exits 1 on any
    /// needs-rewrite item or a failed rebuild, or with --baseline only on
    /// a needs-rewrite item the baseline doesn't list.
    Scan {
        /// The game: its folder or its name
        dir: PathBuf,
        /// A ROM file to compare with, instead of finding it by hash.
        #[arg(long)]
        rom: Vec<PathBuf>,
        /// A built module to check too: each data segment and custom
        /// section against the ROMs. Any .wasm in the folder is always read.
        #[arg(long)]
        wasm: Vec<PathBuf>,
        /// An earlier scan's --json output: its needs-rewrite items are
        /// listed as known, and only new ones fail.
        #[arg(long)]
        baseline: Option<PathBuf>,
        /// Fail (exit 1) when no ROM was compared, for a machine that holds
        /// the ROMs. Without it a scan with no ROM here passes and says so.
        /// It implies --game-roms.
        /// Example: --need-roms
        #[arg(long)]
        need_roms: bool,
        /// Compare a theme's package (content naming no ROM of its own)
        /// with the ROM sets of the game it is for: the game's package
        /// above it, or the one its for_games names. Without it such a
        /// package names no ROM, and the report says the game's ROMs were
        /// not compared.
        /// Example: --game-roms
        #[arg(long)]
        game_roms: bool,
    },
    /// Name every copied fact of a package folder that disagrees with its
    /// source (docs/formats/sources.md): the file, the key, both values
    /// and which one is the source. A ROM set's hash comes from roms.toml,
    /// an asset map's hash from the map itself, the corpus's version from
    /// corpus.toml, and a package's name and title from package.toml. gp
    /// package scan fails on them too. Exits 1 when one disagrees. Without
    /// --write it writes nothing and says what it would rewrite.
    /// Example: gp package check-sources rooftop --write
    CheckSources {
        dir: PathBuf,
        /// Rewrite each copy from its source, its value on its own line
        /// and nothing else of the file. Example: --write
        #[arg(long)]
        write: bool,
    },
}

#[derive(Subcommand)]
enum TemplateCmd {
    /// Turn a template into a copy filled from your own ROM: check
    /// the ROM's hash against the template's source declaration, lift its
    /// assets with the template's asset map, check the lifted files against
    /// the ROM byte for byte and against the pinned digest, copy the
    /// model, and check its slots against the lifted assets. Every hash
    /// goes in extract.toml beside the copy. Exits 1 when a check fails
    /// and 2 when no accepted ROM is found.
    Extract {
        /// The template to extract, a directory with template.toml.
        dir: PathBuf,
        /// The ROM (default: the first file in $GP_ROM_DIR whose hash the
        /// template accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// The directory to write, outside any git work tree (default
        /// $GP_HOME/work/templates/<id>).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// The directory the model's evidence refs are relative to
        /// (default: the package folder, or the git work tree the template
        /// is in, or else the template directory).
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
    },
    /// Build the assets of a game made here (source.how = "authored") from
    /// its authored.toml: a data image that nothing plays (to
    /// $GP_HOME/work/images/), its asset map, and the lifted directory. Exits 1 when the asset map or
    /// template.toml's pins are stale, unless --write updates them.
    Build {
        /// An original template directory.
        dir: PathBuf,
        /// The lifted directory to write, outside any git work tree
        /// (default $GP_HOME/work/assets/<source>).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Rewrite the asset map and template.toml's pins when they're stale.
        #[arg(long)]
        write: bool,
    },
    /// Check a game's image against its template: accepted hash, map pin,
    /// lift pin. The image is the one the game's own files build
    /// (authored.toml), or a ROM.
    Check {
        /// The game: its folder or its name
        dir: PathBuf,
        /// The ROM to check (default: the image built from the game's
        /// authored.toml when it has one, else the first file in
        /// $GP_ROM_DIR whose hash the template accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// For a derived template with authored stages: the layout check.
        /// Each level's cells, ladders and things against the base's, lifted
        /// in memory from your ROM of the base, and refused when too close;
        /// and any data line of the template's built files that the base's
        /// lifted files hold.
        #[arg(long)]
        original: bool,
    },
    /// Check that a game's folder, as it would be published, holds none of
    /// the original game's data: no line of 24 characters or more of its built files may be held
    /// by the original's lifted files, and none of its bytes or lifted files
    /// may be the ROM's. With --folder, the same for every file of a folder
    /// to be served. Exits 1 on any find, and 2 when a ROM isn't found.
    Served {
        /// The package folder (games/mosshop).
        dir: PathBuf,
        /// A folder to be served; repeat for more.
        #[arg(long)]
        folder: Vec<PathBuf>,
        /// A ROM file to compare with, instead of finding it by hash.
        #[arg(long)]
        rom: Vec<PathBuf>,
    },
    /// Make a derived template's files (template.toml's [derive]). They are
    /// the base template's per-game files (model, contract, state mapping
    /// and the rest), with its source renamed to this template's and the
    /// delta merged over them (docs/templates.md, "Derived templates").
    /// Exits 1 when a file is stale; `--write` rewrites them.
    Derive {
        /// A template directory whose template.toml has [derive].
        dir: PathBuf,
        /// Write the stale files.
        #[arg(long)]
        write: bool,
    },
}

fn dispatch(cmd: &Cmd) -> Result<Outcome> {
    match cmd {
        Cmd::Agent(a) => agent_cmd::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Assets { cmd } => match cmd {
            AssetsCmd::Lift {
                rom,
                out,
                map,
                force,
            } => assets::lift(
                rom,
                out.as_deref(),
                map.as_deref(),
                *force,
                &gp_evidence::Paths::from_env()?.home,
            ),
            AssetsCmd::Pack {
                dir,
                check,
                metrics,
            } => assets::check_dir(dir, check, metrics.as_deref()),
            AssetsCmd::Stub {
                model,
                lifted,
                out,
                original_license,
                force,
            } => assets_stub::stub(model, lifted, out, original_license.as_deref(), *force),
            AssetsCmd::Open(a) => assets_open::open(a, &gp_evidence::Paths::from_env()?),
            AssetsCmd::Proposal { cmd } => {
                assets_proposal::run(cmd, &gp_evidence::Paths::from_env()?)
            }
            AssetsCmd::Hash {
                rom,
                map,
                code,
                check,
            } => assets_find::hash(rom, map.as_deref(), *code, *check),
            AssetsCmd::Find {
                game,
                rom,
                lift,
                force,
            } => assets_find::find_cmd(
                game,
                rom,
                lift.as_deref(),
                *force,
                &gp_evidence::Paths::from_env()?.home,
            ),
        },
        Cmd::Worker { cmd } => worker::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Loop { cmd } => loop_cmd::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Tool {
            cmd: ToolCmd::Release(a),
        } => tool_release::run(a),
        Cmd::Tool {
            cmd: ToolCmd::Preflight(a),
        } => tool_preflight::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Itself { cmd } => publish::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Clip { cmd } => clip_score::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Rule { cmd } => rule_refine::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Corpus { cmd } => corpus_score::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Model { cmd } => match cmd {
            ModelCmd::Check { dir, assets, root } => model::check_in(
                &game_dir(dir)?,
                assets.as_deref(),
                root.as_deref(),
                &gp_evidence::Paths::from_env()?.home,
            ),
            ModelCmd::Fmt { dir, check } => model::fmt(dir, *check),
            ModelCmd::Split { dir } => model::split(dir),
            ModelCmd::Join { dir } => model::join(dir),
            ModelCmd::Diff { a, b } => model_w9::diff(a, b),
            ModelCmd::Mutants { dir, out } => mutants::cli(dir, out.as_deref()),
            ModelCmd::Schema { which } => schemas::print(*which),
            ModelCmd::Mechanics(a) => mechanics::run(a, &gp_evidence::Paths::from_env()?),
            ModelCmd::Static(a) => model_static::run(a, &gp_evidence::Paths::from_env()?),
            ModelCmd::Refine(a) => refine::run(a, &gp_evidence::Paths::from_env()?),
            ModelCmd::Blind(a) => model_blind::run(a, &gp_evidence::Paths::from_env()?),
            ModelCmd::Derive {
                dir,
                from,
                assets,
                recordings,
                frames,
                root,
                no_questions,
                list,
            } => derive::run(
                &derive::DeriveArgs {
                    dir,
                    from,
                    assets: assets.as_deref(),
                    recordings,
                    frames,
                    root: root.as_deref(),
                    questions: !no_questions,
                    list: *list,
                },
                &gp_evidence::Paths::from_env()?,
            ),
            ModelCmd::Propose {
                dir,
                recordings,
                frames,
                no_questions,
            } => refine::recording::propose(
                dir,
                recordings,
                frames,
                !no_questions,
                &gp_evidence::Paths::from_env()?,
            ),
            ModelCmd::Questions { dir, answers } => refine::questions(dir, answers),
        },
        Cmd::Baseline {
            cmd: BaselineCmd::Check { files, video, rom },
        } => run::baseline_check(
            files,
            *video,
            rom.as_deref(),
            &gp_evidence::Paths::from_env()?.roms,
        ),
        Cmd::Interp {
            cmd: InterpCmd::Run(a),
        } => interp::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Interp {
            cmd: InterpCmd::Compare(a),
        } => interp::compare(a, &gp_evidence::Paths::from_env()?),
        Cmd::Interp {
            cmd:
                InterpCmd::Reach {
                    model,
                    module,
                    assets,
                    level,
                    record,
                },
        } => search::reach_cmd(
            model,
            assets.as_deref(),
            level,
            *record,
            module.as_deref(),
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Interp {
            cmd:
                InterpCmd::Baselines {
                    model,
                    module,
                    native,
                    assets,
                    write,
                },
        } => search::baselines_cmd(
            model,
            assets.as_deref(),
            *write,
            module.as_deref(),
            *native,
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Interp {
            cmd: InterpCmd::Translate(a),
        } => translate::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Interp {
            cmd: InterpCmd::Moments(a),
        } => moments::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Interp {
            cmd: InterpCmd::Slots(a),
        } => slots::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Interp {
            cmd: InterpCmd::Scenarios(a),
        } => scenarios_cmd::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Picture(a) => picture::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Solve(a) => solve::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Level { cmd } => search::level_run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Track(a) => track::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Chunks(a) => chunks::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Env => misc_w9::env(&gp_evidence::Paths::from_env()?),
        Cmd::Noop => Ok(misc_w9::noop()),
        Cmd::InputLog { cmd } => misc_w9::input_log(cmd),
        Cmd::Metrics { cmd } => metrics_cmd::metrics(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Runs { cmd } => metrics_cmd::runs(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Scorecard(a) => scorecard::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Findings { cmd } => findings::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Localize(a) => localize::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Testroms { cmd } => testroms::command(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Oracle { cmd } => oracle::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Progress(a) => progress::run(a, &gp_evidence::Paths::from_env()?),
        // Nothing named to validate against: the check that fits the game.
        Cmd::Validate(a) if a.against.is_empty() && !a.store => {
            validate_fit::run(a, &gp_evidence::Paths::from_env()?, a.which)
        }
        Cmd::Validate(a) => validate::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Coverage(a) => coverage::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Gaps { cmd } => gaps::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Sound { cmd } => sound::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Video {
            id,
            out,
            frames,
            scale,
            no_overlay,
            force,
            rom,
            themes,
        } => video::run(
            &video::Request {
                id,
                out: out.as_deref(),
                frames,
                scale: *scale,
                overlay: !no_overlay,
                force: *force,
                rom: rom.as_deref(),
                themes,
            },
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Sprites { cmd } => sprites::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Dataset { cmd } => dataset::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Bench { cmd: Some(cmd), .. } => {
            bench_clips::run(cmd, &gp_evidence::Paths::from_env()?)
        }
        Cmd::Bench {
            cmd: None,
            baselines,
            rom,
            seeks,
            video,
        } => bench::run(
            &bench::Request {
                baselines,
                rom: rom.as_deref(),
                seeks: *seeks,
                video: *video,
            },
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Game {
            cmd:
                GameCmd::Share {
                    dir,
                    title,
                    look,
                    registry,
                    page,
                    source,
                    namespace,
                },
        } => game_share::run(
            &game_dir(dir)?,
            title.as_deref(),
            look.as_deref(),
            &game_share::RoadArgs {
                registry: registry.clone(),
                page: page.clone(),
                source: source.clone(),
                namespace: namespace.clone(),
            },
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Game {
            cmd:
                GameCmd::Fetch {
                    name,
                    id,
                    from,
                    root,
                    into,
                    rom_dir,
                },
        } => game::fetch(name, id.as_deref(), from, root.as_deref(), into, rom_dir),
        Cmd::Game {
            cmd:
                GameCmd::New {
                    game,
                    empty: true,
                    title,
                    ..
                },
        } => game_empty::run(
            &game_empty::Empty {
                name: game,
                title: title.as_deref(),
            },
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Game {
            cmd:
                GameCmd::New {
                    game,
                    rom: Some(rom),
                    genre: Some(genre),
                    title,
                    namespace,
                    games,
                    no_draws,
                    source,
                    own_id,
                    ..
                },
        } => game_new::run(
            &game_new::New {
                game,
                rom,
                genre,
                title: title.as_deref(),
                namespace: namespace.as_deref(),
                games: games.as_deref(),
                source: source.as_deref(),
                date: &game_new::today(),
                draws: !no_draws,
                own_id: *own_id,
            },
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Game {
            cmd: GameCmd::New { .. },
        } => anyhow::bail!("gp game new takes --rom and --genre, or --empty"),
        Cmd::Game {
            cmd: GameCmd::Kit { out },
        } => module::kit(out),
        Cmd::Game {
            cmd: GameCmd::Score { dir, module, out },
        } => corpus_score::game_score(
            &gp_evidence::Paths::from_env()?,
            dir,
            module.as_deref(),
            out,
        ),
        Cmd::Game {
            cmd:
                GameCmd::Attest {
                    dir,
                    score,
                    kit,
                    module,
                    id,
                    to,
                    key,
                },
        } => attest::run(
            &gp_evidence::Paths::from_env()?,
            &attest::Given {
                dir,
                score,
                kit,
                module: module.as_deref(),
                id,
                to,
                key: key.as_deref(),
            },
        ),
        Cmd::Game {
            cmd:
                GameCmd::Build {
                    dir,
                    kit,
                    out,
                    update_lock,
                    tuning,
                },
        } => {
            let home = gp_evidence::Paths::from_env()?.home;
            let make = if *tuning {
                module::Make::Tuning
            } else {
                module::Make::Release
            };
            match (kit, out) {
                (None, None) if !*update_lock => match module::made_for(&home, dir, make)? {
                    Some((m, said)) => Ok(Outcome::ok(
                        serde_json::json!({ "module": m, "said": said, "make": make.word() }),
                        format!("{}: {said}", m.display()),
                    )),
                    None => anyhow::bail!("{}", module::why_no_module(dir)),
                },
                (kit, out) => {
                    let kit = match kit {
                        Some(k) => k.clone(),
                        None => module::own_kit(&home)?,
                    };
                    // With no -o, a build that names its kit or writes the
                    // lock leaves its module beside the others gp builds.
                    let out = match out {
                        Some(o) => o.clone(),
                        None => module::named_out(&home, dir),
                    };
                    module::build(dir, &kit, &out, *update_lock)
                }
            }
        }
        Cmd::Game {
            cmd: GameCmd::Hooks { dir, hook },
        } => game_hooks::run(
            &game_hooks::Given {
                dir,
                hook: hook.as_deref(),
            },
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Game {
            cmd: GameCmd::Changed { dir, made },
        } => game_keep::changed(&game_dir(dir)?, *made, &gp_evidence::Paths::from_env()?),
        Cmd::Game {
            cmd: GameCmd::Compare(a),
        } => game_compare::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Game {
            cmd: GameCmd::Keep { dir, message },
        } => game_keep::keep(
            &game_dir(dir)?,
            message.as_deref(),
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Game {
            cmd: GameCmd::Drop { dir },
        } => game_keep::drop(&game_dir(dir)?, &gp_evidence::Paths::from_env()?),
        Cmd::Game {
            cmd: GameCmd::Test { dir, kit },
        } => {
            let kit = match kit {
                Some(k) => k.clone(),
                None => module::own_kit(&gp_evidence::Paths::from_env()?.home)?,
            };
            module::test_hooks(dir, &kit)
        }
        Cmd::Roms { cmd } => roms_cmd::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Labels { cmd } => labels::run(cmd),
        Cmd::Scene { cmd } => scene_find::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Sealed { cmd } => sealed::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Theme { cmd } => {
            let paths = gp_evidence::Paths::from_env()?;
            let o = theme::run(cmd, &paths, &mut theme::RunRecorder)?;
            if let theme::ThemeCmd::Look {
                cmd:
                    theme_look::LookCmd::New {
                        dir, game, title, ..
                    },
            } = cmd
            {
                let games = roms_cmd::games_dir(None);
                // A copy named by its name is its folder, as the command
                // took it (gp_theme_cli::theme_kit::template_dir).
                let copy = (!game.exists())
                    .then(|| gp_cli_kit::games::copy_named(&paths.home, game))
                    .flatten();
                let game = copy.as_deref().unwrap_or(game);
                journeys::theme_made(&paths.home, games.as_deref(), dir, game, title)?;
            }
            Ok(o)
        }
        Cmd::Move(a) => moves::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Mechanic { cmd } => mechanic::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Serve { opts } => serve::run(opts, &gp_evidence::Paths::from_env()?),
        Cmd::Package { cmd } => match cmd {
            PackageCmd::Changed {
                root,
                staged,
                since,
                since_pass,
                same_gp_ok,
                module,
            } => {
                let paths = gp_evidence::Paths::from_env()?;
                let how = match (since, since_pass) {
                    (Some(rev), _) => package::changed::Since::Rev(rev),
                    (None, Some(name)) => package::changed::Since::Pass {
                        name,
                        same_gp_ok: *same_gp_ok,
                    },
                    (None, None) => {
                        debug_assert!(*staged);
                        package::changed::Since::Staged
                    }
                };
                package::changed::changed_cmd(root.as_deref(), &how, *module, &paths.home)
            }
            PackageCmd::Passed { name, dirs } => {
                let paths = gp_evidence::Paths::from_env()?;
                package::changed::passed_cmd(name, dirs, &paths.home)
            }
            PackageCmd::Scan {
                dir,
                rom,
                wasm,
                baseline,
                need_roms,
                game_roms,
            } => {
                let paths = gp_evidence::Paths::from_env()?;
                let game_roms = *game_roms || *need_roms;
                let dir = &game_dir(dir)?;
                let mut o = match baseline {
                    None => package::scan::run_with(dir, rom, wasm, &paths, game_roms)?,
                    Some(b) => package::scan::run_against(dir, rom, wasm, b, &paths, game_roms)?,
                };
                if *need_roms {
                    package::scan::need_roms(&mut o);
                }
                package::sources::add_to_scan(dir, &mut o)?;
                Ok(o)
            }
            PackageCmd::CheckSources { dir, write } => package::sources::check_cmd(dir, *write),
        },
        Cmd::Registry { cmd } => registry::run(cmd),
        Cmd::Orient(a) => orient::orient_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::Search(a) => index_cmd::search_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::Index { cmd } => index_cmd::index_cmd(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Page { cmd } => page_cmd::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Explore(a) => explore::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Watch { cmd } => watch::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Capture { cmd } => capture::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Record(a) => recordings::record_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::Replay(a) => recordings::replay_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::Query(a) => recordings::query_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::RunUntil(a) => recordings::run_until_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::Trace { cmd } => recordings::trace_cmd(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Events(a) => recordings::events_cmd(a, &gp_evidence::Paths::from_env()?),
        Cmd::Recordings { cmd } => {
            recordings::recordings_cmd(cmd, &gp_evidence::Paths::from_env()?)
        }
        Cmd::Movie { cmd } => recordings::movie_cmd(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Code { cmd } => code::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Reach(a) => reach::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Cycles { cmd } => cycles::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Element { cmd } => element::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Interp {
            cmd: InterpCmd::Draws(a),
        } => interp_draws::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Farm(a) => farm::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::FarmTopdown(a) => farm::topdown::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Host { cmd } => host::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Mcp(a) => mcp::run(a, &gp_evidence::Paths::from_env()?),
        Cmd::Store { cmd } => store::run(cmd, &gp_evidence::Paths::from_env()?),
        Cmd::Template {
            cmd: TemplateCmd::Build { dir, out, write },
        } => template_build::build_cmd(
            &game_dir(dir)?,
            out.as_deref(),
            *write,
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Template {
            cmd: TemplateCmd::Check { dir, rom, original },
        } => template_original::check_cmd(
            &game_dir(dir)?,
            rom.as_deref(),
            *original,
            &gp_evidence::Paths::from_env()?,
        ),
        Cmd::Template {
            cmd: TemplateCmd::Served { dir, folder, rom },
        } => served::served(dir, folder, rom, &gp_evidence::Paths::from_env()?),
        Cmd::Template {
            cmd: TemplateCmd::Derive { dir, write },
        } => template_derive::derive_cmd(&level_kit::template_dir(dir)?, *write),
        Cmd::Template {
            cmd:
                TemplateCmd::Extract {
                    dir,
                    rom,
                    out,
                    root,
                },
        } => {
            let paths = gp_evidence::Paths::from_env()?;
            template_extract::extract(
                &level_kit::template_dir(dir)?,
                rom.as_deref(),
                out.as_deref(),
                root.as_deref(),
                &paths,
            )
        }
    }
}

/// The innermost subcommand's `--games DIR`, when it takes one.
fn games_flag(m: &clap::ArgMatches) -> Option<std::path::PathBuf> {
    let mut m = m;
    let mut found = None;
    loop {
        if let Ok(Some(p)) = m.try_get_one::<std::path::PathBuf>("games") {
            found = Some(p.clone());
        }
        match m.subcommand() {
            Some((_, sub)) => m = sub,
            None => return found,
        }
    }
}

/// Whether command `name` prints the no-agent line now: a person's
/// command in a terminal (not gp mcp, a loop worker, a gp a gp started, or
/// a test's home), no agent connected this week, none printed today.
fn nudged(name: &str) -> bool {
    use std::io::IsTerminal as _;
    if matches!(first_word(name), "" | "mcp" | "worker" | "help" | "self")
        || !std::io::stderr().is_terminal()
        || std::env::var("GP_NO_HINTS").is_ok_and(|v| !v.is_empty() && v != "0")
        || std::env::var_os(gp_mcp::steps::STEP_ENV).is_some_and(|v| !v.is_empty())
        || gp_mcp::steps::test_home()
        || gp_mcp::steps::inside()
    {
        return false;
    }
    gp_evidence::Paths::from_env()
        .is_ok_and(|p| gp_mcp::clients::nudge_due(&p.home, gp_mcp::asks::now_ms()))
}

fn first_word(name: &str) -> &str {
    name.split(' ').next().unwrap_or("")
}

/// A game named on the command line, by its folder or its name
/// (crate::level_edit::resolve).
fn game_dir(game: &std::path::Path) -> anyhow::Result<PathBuf> {
    Ok(level_edit::resolve(game, &gp_evidence::Paths::from_env()?))
}

fn main() -> ExitCode {
    // The build this process runs, before bin/gp can move: an older one
    // than the published writes no shared file (gp_mcp::build_guard).
    gp_mcp::build_guard::pin();
    // What the crates under gp-cli call of it (crate::cli_host).
    cli_host::install();
    // The commands no one but gp, the repo or the tests runs are hidden
    // from --help (crate::cli_reach, issue 204); each still runs.
    let matches = cli_reach::hide(<Cli as clap::CommandFactory>::command()).get_matches();
    let cli = match <Cli as clap::FromArgMatches>::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(e) => e.exit(),
    };
    // Every run is recorded (gp-metrics), as game-printer did.
    let name = runrec::command_name(&matches);
    runrec::start(&name);
    // Which workflow and step the command is, on stderr (GP_NO_HINTS=1 hides it).
    hints::print(&name);
    // What gp can do, ahead of the first command an agent's session runs
    // from a shell (GitHub issue 381).
    orient::first_use(&name);
    // No guard stands between an agent's shell and gp: every command runs
    // as it would for the person (the owner, 2026-12-03, "rip it all out").
    // A person running gp by hand while no agent connected this week is
    // told how to connect one, once a day at most (gp_mcp::clients).
    if !cli.json && nudged(&name) {
        eprintln!("gp: {}", gp_mcp::clients::LINE);
    }
    // Every reader of a recording or an input log asks the sealed-run guard.
    if let Ok(p) = gp_evidence::Paths::from_env() {
        sealed::install(&p.home);
    }
    if let Some(n) = cli.jobs {
        pool::set_jobs(n);
    }
    host::JSON_OUT.store(cli.json, std::sync::atomic::Ordering::Relaxed);
    // The arcade sets the board knows come from the games' roms.toml files
    // ([[source.chip]] rows): the command's own --games when it takes one,
    // else the games checkout found as `gp roms scan` finds it. A bad
    // roms.toml is said once here; a command that needs a set says so too.
    if let Err(e) = roms_cmd::know_sets(games_flag(&matches).as_deref()) {
        eprintln!("gp: {e:#}");
    }
    if cli.json && matches!(&cli.cmd, Cmd::Mcp(a) if a.cmd.is_none()) {
        // gp prints its JSON on stdout when a command ends, which for `gp
        // mcp` is the MCP channel.
        eprintln!("gp: gp mcp speaks JSON-RPC on stdout, so it takes no --json");
        return ExitCode::from(2);
    }
    let result = {
        let _span = tracing::info_span!("command", name = name.as_str()).entered();
        dispatch(&cli.cmd)
    };
    let recorded = match &result {
        Ok(o) => runrec::finish(&name, o.exit, None),
        Err(e) => runrec::finish(&name, 2, Some(format!("{e:#}"))),
    };
    match result {
        Ok(o) => {
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&o.json).unwrap_or_default()
                );
            } else if !o.text.is_empty() {
                // A command that printed its own output (gp input-log
                // generate) returns no text, as in game-printer.
                println!("{}", o.text);
                if let (Cmd::Noop, Some(path)) = (&cli.cmd, &recorded) {
                    println!("run recorded: {}", path.display());
                }
            }
            ExitCode::from(o.exit)
        }
        Err(e) => {
            eprintln!("gp: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// A home's paths for tests: its store and ROMs inside it
/// (gp_cli_kit::test_paths).
#[cfg(test)]
pub(crate) fn test_paths(home: &std::path::Path) -> gp_evidence::Paths {
    // A test that makes a home may reach what the crates under gp-cli
    // call of it.
    cli_host::install();
    gp_cli_kit::test_paths(home)
}
