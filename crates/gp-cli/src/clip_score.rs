//! `gp clip log` and `gp clip score`: one corpus clip as an input log from
//! power-on, and its score on a model.
//!
//! A score runs the original and the model in lockstep from the clip's
//! start twice, straight through (free) and with resync, with the
//! original's random draws when the mapping sets `score_draws`. It prints
//! the frames together both ways, how the two games' frames pair, the
//! exact stretches with resync, the first lasting split straight through
//! and the splits by measure, and keeps the lockstep's JSON in an output
//! folder of the caller's own.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use clap::Subcommand;
use gp_evidence::{InputLog, Paths};
use gp_interp::lockstep::{Lockstep, Mode, seconds, together};
use gp_interp::mapping::Mapping;
use gp_present::raster::Frame;
use serde_json::{Value, json};

use crate::Outcome;
use crate::clipset;
use crate::hosted::Source;

/// Frames a measure must stay split for, from a frame on, for that frame to
/// be the first lasting split; one that splits closer to the clip's end
/// must stay split to the end.
pub(crate) const LASTING: usize = 30;

#[derive(Subcommand)]
pub enum ClipCmd {
    /// Write a clip's input log from power-on: for a mechanic session's
    /// clip, the stored path up to its start, then the clip's own inputs,
    /// the start checked against the state hash the clip was saved with;
    /// for a corpus clip, the presses to its start, then its own presses or
    /// presses file. Prints the file and the frame the clip starts at, the
    /// frame to give `gp interp compare --from`.
    Log {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// The clip: SESSION:N (jump:3), a clip of the game's mechanic
        /// sessions, or a clip of the game's corpus by its ID (hop.jump.018).
        clip: String,
        /// Where to write it, `-` for standard output (default: CLIP.log or
        /// SESSION-NNN.log in the output folder,
        /// $GP_HOME/work/clip-score/$GP_WORKER).
        #[arg(long)]
        out: Option<PathBuf>,
        /// The ROM, for a session clip's start check; by default the one in
        /// $GP_ROM_DIR the package names.
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Save a played clip as a corpus clip: its input from power-on split
    /// at its start into inputs/ID.start.presses and inputs/ID.presses (an
    /// arcade clip's with its set's `arcade` line), the clip added to the
    /// game's corpus plan with its recipe-set hash made again, and the
    /// files read back as the scorer reads them. With the ROM, replays the
    /// clip and prints the state hash at its start and end; a mechanic
    /// session's clip must replay to the start state it recorded
    Presses {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// The clip's ID in the corpus (rooftop.serve.001).
        id: String,
        /// A clip of the game's mechanic sessions, MECHANIC/N (serve/1).
        #[arg(long, conflicts_with_all = ["log", "start"])]
        from_session: Option<String>,
        /// An input log from power-on (an NES log or gp-arcade-input 0).
        #[arg(long, requires = "start")]
        log: Option<PathBuf>,
        /// With --log: the frame the clip starts at.
        #[arg(long)]
        start: Option<u64>,
        /// With --log: the clip's frames (default: to the log's end).
        #[arg(long)]
        frames: Option<u64>,
        /// The clip's name in the plan.
        #[arg(long)]
        name: String,
        /// Why it is kept, in game words.
        #[arg(long, default_value = "")]
        why: String,
        /// The level it is on.
        #[arg(long, default_value = "")]
        level: String,
        /// `played` (a person's) or `generated`.
        #[arg(long, default_value = "played")]
        source: String,
        /// The ROM; by default the one in $GP_ROM_DIR the package names.
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Whether a person could make a corpus clip's presses: each clip's own
    /// presses (from its start) against a human floor (a press of at least
    /// 50 ms, at least 50 ms let go between two presses of one control, at
    /// most 8 presses a second on one control; the table is in
    /// gp-cli/src/feasible.rs with its source), at the model's frame_rate.
    /// Prints each clip's shortest press, shortest gap, most presses a
    /// second and presses under the floor, its verdict (a person could, a
    /// person could not, with the first press under the floor), and how
    /// many clips of each source a person could play. Reads only: no clip
    /// is changed
    Feasible {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// Clips of the game's corpus by their IDs (default: every one).
        clips: Vec<String>,
    },
    /// Run the screen measure on a corpus clip's original against itself:
    /// the clip played live, writing a score tape, then from that tape,
    /// every frame's pictures measured with the platform's options and the
    /// sprite mask. Exits 1 unless every frame measures 0. With --mask,
    /// writes one frame's picture beside its sprite mask in red (outside
    /// any repo)
    Screen {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// A clip of the game's corpus by its ID.
        clip: String,
        /// The ROM; by default the one in $GP_ROM_DIR the package names.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Write a picture of a frame and its sprite mask here (a PNG).
        #[arg(long)]
        mask: Option<PathBuf>,
        /// With --mask: the original's frame to draw (default: the clip's
        /// frame with the most sprite pixels).
        #[arg(long, requires = "mask")]
        at: Option<u64>,
    },
    /// Measure the screens of a game's clips after a commit and hold them
    /// to the scoreboard: the picture check on each clip a change can move
    /// (with --since REV, the game's files changed from REV to the working
    /// tree; else every clip), each clip's background and sprites against
    /// its line's kept measure, what moved printed. Exits 1 when a clip's
    /// screen fell or couldn't be measured. A clip that held or rose is
    /// kept as the board's measure; one that fell isn't, unless --accept.
    /// Needs the ROM: the games repo's `just screens` runs it.
    Check {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// Only the clips the game's files changed since this revision
        /// (and the working tree's changes) can move.
        #[arg(long)]
        since: Option<String>,
        /// Only these clips of the corpus, by their IDs.
        #[arg(long, num_args = 1..)]
        clips: Vec<String>,
        /// The game's built module (default: the picture check builds it
        /// from the game's hooks).
        #[arg(long)]
        module: Option<PathBuf>,
        /// Keep every clip's measure as the board's, a fall too.
        #[arg(long)]
        accept: bool,
    },
    /// Play the original from a start by the game's own counters and write
    /// the input from power-on as a log: before each move, every sequence
    /// of moves tried a short way ahead, valued by the goal, the lives, the
    /// level, the frames survived and the score (read through the mapping);
    /// after a life lost it backs up and looks deeper. The game's own parts
    /// (the counters, the moves, the search's sizes) are GAME/player.toml.
    /// With --write ID, saved as a corpus clip as `gp clip presses` does.
    Play {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// Start where this corpus clip starts.
        #[arg(long, conflicts_with = "start")]
        from: Option<String>,
        /// Start at the end of this .presses file from power-on.
        #[arg(long)]
        start: Option<PathBuf>,
        /// Frames to play, at most.
        #[arg(long, default_value_t = 1800)]
        frames: u64,
        /// Play to a goal: a condition on the original as `gp query` reads
        /// it (`ram[0x0400] == 3`). Exits 1 when it isn't reached.
        #[arg(long)]
        until: Option<String>,
        /// The settings (default: GAME/player.toml, else the defaults).
        #[arg(long)]
        settings: Option<PathBuf>,
        /// Where to write the log (default:
        /// $GP_HOME/work/clip-play/GAME-ID.log).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Save the play as this corpus clip.
        #[arg(long)]
        write: Option<String>,
        /// With --write: the clip's name in the plan (default: its ID).
        #[arg(long, requires = "write")]
        name: Option<String>,
        /// The ROM; by default the one in $GP_ROM_DIR the package names.
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Score corpus clips on a model: each clip's lockstep from its start,
    /// straight through and with resync, both with the original's random
    /// draws when the state mapping sets `score_draws`. Prints the frames
    /// together both ways, the frame pairing, the exact stretches, the first
    /// lasting split and the splits by measure, and writes each clip's log,
    /// both lockstep JSONs and its score into OUT/CLIP/ (OUT/SESSION-NNN/
    /// for a session's clip). Refuses a sealed session.
    Score {
        /// The game's package folder (games/GAME).
        game: PathBuf,
        /// Clips: SESSION:N, SESSION for every clip of a mechanic session,
        /// or a clip of the game's corpus by its ID (hop.jump.018).
        #[arg(required_unless_present = "all")]
        clips: Vec<String>,
        /// Every clip of every mechanic session of the game, leaving out
        /// sealed sessions.
        #[arg(long, conflicts_with = "clips")]
        all: bool,
        /// The game's built module. Needed for a model with hooks.
        #[arg(long)]
        module: Option<PathBuf>,
        /// The model folder (model.toml and mapping.toml); by default the
        /// game's own.
        #[arg(long)]
        model: Option<PathBuf>,
        /// The model's lifted assets (default: $GP_HOME/work/assets/SOURCE).
        #[arg(long)]
        assets: Option<PathBuf>,
        /// The ROM; by default the one in $GP_ROM_DIR the package names.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// The output folder (default: $GP_HOME/work/clip-score/$GP_WORKER,
        /// a folder for each caller; `default` without GP_WORKER).
        #[arg(long)]
        out: Option<PathBuf>,
        /// A mapped path whose values on each frame straight through, the
        /// original's and the model's, go into the clip's `values.json`
        /// with the frame pairing. Repeatable. A path the run doesn't
        /// compare reads too: a presentation field, or a slot field of an
        /// entity (a hook's state the start carries), as
        /// `entities.timer[10].ext[0]` (the 11th timer in each game's
        /// order) or `entities.timer[*].ext[0]` (every one).
        #[arg(long = "values")]
        values: Vec<String>,
        /// Hand the model none of the original's random draws, even with
        /// the mapping's `score_draws`: its hooks draw from its own
        /// generator, as when it plays alone. The score says how many
        /// draws the original made and the first
        #[arg(long)]
        own_draws: bool,
    },
}

pub(crate) fn run(cmd: &ClipCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        ClipCmd::Log {
            game,
            clip,
            out,
            rom,
        } => log_cmd(paths, game, clip, out.as_deref(), rom.as_deref()),
        ClipCmd::Feasible { game, clips } => crate::feasible::run(game, clips),
        ClipCmd::Play {
            game,
            from,
            start,
            frames,
            until,
            settings,
            out,
            write,
            name,
            rom,
        } => crate::clip_play::run(
            paths,
            &crate::clip_play::Args {
                game,
                from: from.as_deref(),
                start: start.as_deref(),
                frames: *frames,
                until: until.as_deref(),
                settings: settings.as_deref(),
                out: out.as_deref(),
                write: write.as_deref(),
                name: name.as_deref(),
                rom: rom.as_deref(),
            },
        ),
        ClipCmd::Check {
            game,
            since,
            clips,
            module,
            accept,
        } => crate::clip_check::run(
            paths,
            game,
            since.as_deref(),
            clips,
            module.as_deref(),
            *accept,
        ),
        ClipCmd::Screen {
            game,
            clip,
            rom,
            mask,
            at,
        } => crate::clip_screen::run(
            paths,
            game,
            clip,
            rom.as_deref(),
            mask.as_deref().map(|m| (m, *at)),
        ),
        ClipCmd::Presses {
            game,
            id,
            from_session,
            log,
            start,
            frames,
            name,
            why,
            level,
            source,
            rom,
        } => {
            let from = match (from_session, log) {
                (Some(s), _) => crate::clip_presses::From::Session(s),
                (None, Some(file)) => crate::clip_presses::From::Log {
                    file,
                    start: start.unwrap_or(0),
                    frames: *frames,
                },
                (None, None) => bail!("give --from-session MECHANIC/N, or --log FILE --start N"),
            };
            crate::clip_presses::run(
                paths,
                game,
                id,
                &from,
                &crate::clip_presses::About {
                    name,
                    why,
                    level,
                    source,
                },
                rom.as_deref(),
            )
        }
        ClipCmd::Score {
            game,
            clips,
            all,
            module,
            model,
            assets,
            rom,
            out,
            values,
            own_draws,
        } => score_cmd(
            paths,
            game,
            (clips, *all),
            &Open {
                module: module.as_deref(),
                model: model.as_deref(),
                assets: assets.as_deref(),
                rom: rom.as_deref(),
            },
            out.as_deref(),
            (values, *own_draws),
        ),
    }
}

/// The caller's own output folder: `$GP_HOME/work/clip-score/$GP_WORKER`.
pub(crate) fn out_dir(paths: &Paths) -> PathBuf {
    let who = std::env::var("GP_WORKER")
        .ok()
        .map(|w| clipset::file_key(w.trim()))
        .filter(|w| !w.is_empty() && w != "." && w != "..")
        .unwrap_or_else(|| "default".into());
    paths.home.join("work").join("clip-score").join(who)
}

/// A corpus clip: a recipe of a game's corpus, named by its ID.
pub(crate) struct CorpusClip {
    set_dir: PathBuf,
    pub recipe: clipset::Recipe,
}

impl CorpusClip {
    /// A recipe of the corpus of the game at `game`.
    pub(crate) fn of(game: &Path, recipe: clipset::Recipe) -> CorpusClip {
        CorpusClip {
            set_dir: game.to_owned(),
            recipe,
        }
    }

    /// Its input from power-on and its start, as the corpus's scorer plays
    /// it: the presses to its start, then its own presses or presses file
    /// ([`clipset::recipe_log`]).
    pub(crate) fn log(&self) -> Result<(InputLog, usize)> {
        clipset::recipe_log(&self.set_dir, &self.recipe)?.with_context(|| {
            format!(
                "corpus clip {} starts from a recording or its presses file is missing",
                self.recipe.id
            )
        })
    }

    /// A short name for what the clip plays now: the BLAKE3 of its input
    /// from power-on and its start, 16 hex digits. Anything kept from a
    /// clip by its ID is kept under this too, so a clip made again under
    /// the same ID (GitHub issue 260) is never served from what its old
    /// input made.
    pub(crate) fn input_key(&self) -> Result<String> {
        let (log, start) = self.log()?;
        let mut h = blake3::Hasher::new();
        h.update(log.to_text().as_bytes());
        h.update(&(start as u64).to_le_bytes());
        Ok(h.finalize().to_hex()[..16].to_owned())
    }
}

/// The corpus clip `spec` names in the game's corpus. A sealed clip is
/// left out of the set when it is read.
pub(crate) fn corpus_clip(game: &Path, spec: &str) -> Result<CorpusClip> {
    let set = clipset::read_game(game)?;
    set.clips
        .into_iter()
        .find(|r| r.id == spec)
        .map(|recipe| CorpusClip {
            set_dir: game.to_owned(),
            recipe,
        })
        .with_context(|| format!("{} has no clip {spec}", game.display()))
}

fn log_cmd(
    paths: &Paths,
    game: &Path,
    spec: &str,
    out: Option<&Path>,
    rom: Option<&Path>,
) -> Result<Outcome> {
    let session = spec.contains(':') || corpus_clip(game, spec).is_err();
    let (log, start, name) = if let Some(c) = crate::clip_session::one(paths, game, spec, !session)?
    {
        // Checks the start against the clip's state hash.
        c.check_start(&paths.home, &rom_of(paths, game, rom)?)?;
        let (log, start) = c.log(&paths.home)?;
        (log, start, c.key())
    } else {
        let r = corpus_clip(game, spec)?;
        let (log, start) = r.log()?;
        (log, start, clipset::file_key(&r.recipe.id))
    };
    let text = log.to_text();
    let j = json!({"clip": spec, "start": start, "frames": log.frames.len()});
    if out == Some(Path::new("-")) {
        return Ok(Outcome::ok(j, text.trim_end().to_owned()));
    }
    let file = match out {
        Some(f) => f.to_owned(),
        None => out_dir(paths).join(format!("{name}.log")),
    };
    if let Some(p) = file.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(&file, &text).with_context(|| format!("writing {}", file.display()))?;
    let mut j = j;
    j["file"] = json!(file);
    Ok(Outcome::ok(
        j,
        format!(
            "wrote {}: {} frames from power-on; the clip starts at frame {start}{}",
            file.display(),
            log.frames.len(),
            if session {
                " (its start state checked)"
            } else {
                ""
            }
        ),
    ))
}

/// What every clip's score shares: the model, its mapping and the ROM.
pub(crate) struct Ctx {
    model_dir: PathBuf,
    source: Source,
    mapping: Mapping,
    rom: Vec<u8>,
    assets: Option<PathBuf>,
    /// $GP_HOME, where the start cache is (`$GP_HOME/work/snapshots`).
    home: PathBuf,
    /// Whether clips start from the start cache.
    pub starts: bool,
    /// Mapped paths whose values, the original's and the model's on each
    /// frame straight through, go into each clip's `values.json`.
    pub values: Vec<String>,
    /// The model's frame rate, in frames a second times 1000: seconds
    /// printed for a clip are the game's own.
    pub fps_milli: u64,
    /// The model draws from its own generator: the original's draws are
    /// recorded and reported but not handed over (`gp clip score
    /// --own-draws`).
    pub own_draws: bool,
}

/// What a tool was told about the model and the ROM.
pub(crate) struct Open<'a> {
    pub module: Option<&'a Path>,
    pub model: Option<&'a Path>,
    pub assets: Option<&'a Path>,
    pub rom: Option<&'a Path>,
}

impl Ctx {
    /// The ROM's bytes.
    pub(crate) fn rom(&self) -> &[u8] {
        &self.rom
    }

    pub(crate) fn open(paths: &Paths, game: &Path, how: &Open) -> Result<Ctx> {
        Self::open_on(paths, game, how, None)
    }

    /// [`Ctx::open`] for clips on `set` (by the package entry's id or MAME
    /// system): another of the game's sets plays its own ROM, with its
    /// assets lifted by the game's asset map into
    /// `$GP_HOME/work/assets/SOURCE@SET` unless `--assets` names them.
    pub(crate) fn open_on(
        paths: &Paths,
        game: &Path,
        how: &Open,
        set: Option<&str>,
    ) -> Result<Ctx> {
        let rom = rom_of_set(paths, game, how.rom, set)?;
        Self::open_rom(paths, game, how, set, rom)
    }

    /// [`Ctx::open_on`] with the set's ROM already read, whatever
    /// `how.rom` says: the mechanic page holds the one it plays.
    pub(crate) fn open_rom(
        paths: &Paths,
        game: &Path,
        how: &Open,
        set: Option<&str>,
        rom: Vec<u8>,
    ) -> Result<Ctx> {
        let model_dir = how.model.unwrap_or(game).to_owned();
        let sets = clipset::package_sets(game);
        let other = set.and_then(|id| {
            sets.iter()
                .find(|s| (s.id == id || s.system == id) && !s.scored)
        });
        // The lifted assets as `gp corpus score` finds them: lifted again
        // when the game's asset map changed.
        let lifted = match (other, how.assets) {
            (Some(s), None) => {
                let model = gp_model::parts::read(&model_dir).context("reading the model")?;
                let source = model
                    .model
                    .source
                    .context("the model names no source to lift another set's assets for")?;
                let out = paths
                    .home
                    .join("work")
                    .join("assets")
                    .join(format!("{source}@{}", s.id));
                crate::corpus_score::lift_into(game, &rom, &out)?;
                out
            }
            _ => crate::corpus_score::assets_of(paths, game, &model_dir, how.assets, &rom)?,
        };
        let (source, assets) = Source::open_dir(&model_dir, Some(&lifted), paths, how.module)?;
        let mfile = model_dir.join(gp_interp::mapping::MAPPING_FILE);
        let mapping = Mapping::parse(
            &fs::read_to_string(&mfile).with_context(|| format!("reading {}", mfile.display()))?,
        )
        .map_err(|e| anyhow::anyhow!("{}: {e}", mfile.display()))?;
        // A clip on another set takes its draws at that set's sites.
        let mapping = match other {
            Some(s) => mapping.for_set(&s.id),
            None => mapping,
        };
        let fps_milli = source.parse_model()?.model.frame_rate.milli();
        Ok(Ctx {
            fps_milli,
            rom,
            model_dir,
            source,
            mapping,
            assets: Some(assets),
            home: paths.home.clone(),
            starts: true,
            values: Vec::new(),
            own_draws: false,
        })
    }
}

/// The ROM a clip on `set` plays (an arcade clip's `arcade` line, by the
/// package entry's id or MAME system): that set's when it is another of the
/// game's sets, from `--rom` or found by its hash in the ROM folder; else
/// the scored ROM ([`rom_of`]).
pub(crate) fn rom_of_set(
    paths: &Paths,
    game: &Path,
    rom: Option<&Path>,
    set: Option<&str>,
) -> Result<Vec<u8>> {
    let sets = crate::clipset::package_sets(game);
    let other = set.and_then(|id| {
        sets.iter()
            .find(|s| (s.id == id || s.system == id) && !s.scored)
    });
    let Some(s) = other else {
        return rom_of(paths, game, rom);
    };
    let given: Vec<PathBuf> = rom.iter().map(|p| p.to_path_buf()).collect();
    let mut found = crate::roms::find(std::slice::from_ref(&s.sha256), &given, &paths.roms)?;
    found.remove(&s.sha256).map(|r| r.bytes).with_context(|| {
        format!(
            "no ROM of the set {} (sha256 {}) in {}: add yours with gp roms add",
            s.id,
            s.sha256,
            paths.roms.display()
        )
    })
}

/// The scored ROM: the first the game's `package.toml` names, from `--rom`
/// or found by its hash in the ROM folder.
pub(crate) fn rom_of(paths: &Paths, game: &Path, rom: Option<&Path>) -> Result<Vec<u8>> {
    let file = game.join("package.toml");
    let pkg: toml::Table = fs::read_to_string(&file)
        .with_context(|| format!("reading {}", file.display()))?
        .parse()
        .with_context(|| file.display().to_string())?;
    let entries = pkg
        .get("rom")
        .and_then(|r| r.get("entry"))
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default();
    let sha = |e: &toml::Value| {
        e.get("sha256")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned()
    };
    let scored = entries
        .iter()
        .find(|e| e.get("role").and_then(|v| v.as_str()) == Some("scored"))
        .or(entries.first())
        .with_context(|| format!("{} names no ROM", file.display()))?;
    let want = sha(scored);
    let given: Vec<PathBuf> = rom.iter().map(|p| p.to_path_buf()).collect();
    let mut found = crate::roms::find(std::slice::from_ref(&want), &given, &paths.roms)?;
    let r = found.remove(&want).with_context(|| {
        format!(
            "no ROM with hash {want} in {}; give one with --rom or set GP_ROM_DIR",
            paths.roms.display()
        )
    })?;
    // The original's runtime is picked by the package's platform; a ROM of
    // the other form is refused here, so the file's form, which the start
    // cache and the factory read again, always agrees with it.
    let platform = crate::package::Package::load(game)?.platform()?;
    if r.platform != platform {
        bail!(
            "{} says the ROM is for the {} platform, and the file found is for the {}",
            file.display(),
            platform.name(),
            r.platform.name()
        );
    }
    Ok(r.bytes)
}

/// One clip's score: its JSON and its lines.
pub(crate) struct Scored {
    pub json: Value,
    pub text: String,
}

/// `{"together": T, "frames": N}` as a percentage to a tenth.
pub(crate) fn percent(v: &Value) -> String {
    let (t, n) = (
        v["together"].as_u64().unwrap_or(0),
        v["frames"].as_u64().unwrap_or(0),
    );
    let pm = (t * 1000).checked_div(n).unwrap_or(0);
    format!("{}.{}%", pm / 10, pm % 10)
}

/// The first lasting split: the first compared frame from which some
/// measure stays past its tolerance for `hold` frames, or to the end. The
/// frame's index and the measures that last from it.
pub(crate) fn first_lasting(ls: &Lockstep, hold: usize) -> Option<(usize, Vec<usize>)> {
    let n = ls.frames.len();
    let split: Vec<Vec<bool>> = ls
        .paths
        .iter()
        .map(|p| p.distance.iter().map(|d| *d > p.tolerance).collect())
        .collect();
    // For each measure, how many frames it stays split from each frame.
    let runs: Vec<Vec<usize>> = split
        .iter()
        .map(|s| {
            let mut r = vec![0; s.len() + 1];
            for i in (0..s.len()).rev() {
                r[i] = if s[i] { r[i + 1] + 1 } else { 0 };
            }
            r
        })
        .collect();
    (0..n).find_map(|i| {
        let lasting: Vec<usize> = runs
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.get(i)
                    .is_some_and(|&k| k > 0 && (k >= hold || i + k >= n))
            })
            .map(|(p, _)| p)
            .collect();
        (!lasting.is_empty()).then_some((i, lasting))
    })
}

/// The tag a lockstep's [`gp_interp::lockstep::Prefix`] is kept under
/// beside a start in the start cache: what its counts depend on besides
/// the input.
pub(crate) fn prefix_tag(mapping: &gp_interp::mapping::Mapping) -> String {
    format!(
        "lockstep prefix 1\nstart {:?}\nalign {:?}\n",
        mapping.start, mapping.align
    )
}

/// The clip's start from the start cache (`clip::cache::start_state`):
/// the original [`crate::clip::cache::START_LEAD`] frames before the
/// clip's start and where a lockstep from power-on stands there
/// ([`gp_interp::lockstep::Prefix`]), the counts kept beside the
/// snapshot under the mapping's start condition. Made on first use by
/// playing the lockstep's first frames once. `None` with the cache off,
/// or for a clip that starts too early to have one.
pub(crate) fn resume_of(
    ctx: &Ctx,
    log: &InputLog,
    inputs: &[gp_runtime::InputFrame],
    start: usize,
) -> Result<Option<(crate::clip::cache::Saved, gp_interp::lockstep::Prefix)>> {
    use crate::clip::cache;
    use gp_evidence::manifest::PowerOn;
    let k = start.saturating_sub(cache::START_LEAD);
    if !ctx.starts || !cache::starts_on() || k == 0 || k > log.frames.len() {
        return Ok(None);
    }
    let home = &ctx.home;
    let key = cache::start_key(&ctx.rom, &PowerOn::default(), &log.frames, k);
    let tag = prefix_tag(&ctx.mapping);
    let opts = gp_interp::lockstep::Options {
        mode: Mode::Free,
        from: Some(start as u64),
        ..Default::default()
    };
    let note = cache::read_note(home, &key, &tag)
        .and_then(|b| serde_json::from_slice::<gp_interp::lockstep::Prefix>(&b).ok())
        .filter(|p| p.inputs == k);
    if let Some(p) = note
        && let Some(saved) = cache::read_start(home, &key, &ctx.rom, PowerOn::default())
    {
        return Ok(Some((saved, p)));
    }
    // Made: the lockstep's first k frames from power-on, once.
    let mut original = crate::original::OriginalRuntime::of_rom(&ctx.rom)?;
    let mut interp = ctx.source.open()?;
    let spec = ctx.source.spec.clone();
    let Ok(p) = gp_interp::lockstep::prefix(
        &mut original,
        &mut interp,
        &spec,
        &ctx.mapping,
        inputs,
        &opts,
        k,
    ) else {
        return Ok(None);
    };
    let saved = cache::write_start_of(home, &key, &original)?;
    cache::write_note(home, &key, &tag, &serde_json::to_vec(&p)?);
    Ok(Some((saved, p)))
}

/// Plays one clip on the model straight through, as [`score_one`] does,
/// with the original's random draws, and gives `keep` each compared frame's
/// two pictures: the mechanic page's review of a clip. With `values`, the
/// lockstep keeps each frame's mapped values too, for the page's list of
/// what differs. Returns the lockstep, whose `frames` the pictures are in
/// the order of, its report, and the original's draws the model was given.
pub(crate) fn pictures(
    ctx: &Ctx,
    log: &InputLog,
    start: usize,
    keep: crate::screen::Keep,
    values: bool,
) -> Result<(Lockstep, Value, Option<gp_sim::DrawScript>)> {
    straight(ctx, log, start, Some(keep), values)
}

/// One clip's lockstep straight through, with the original's random
/// draws, as [`score_one`] plays it; `keep` takes each compared frame's
/// pictures, and with `values` the lockstep keeps each frame's mapped
/// values. Returns the lockstep, its report and the draws the model was
/// given. `gp element inputs` reads its first wrong frames and its bodies'
/// slots.
///
/// The original's side is played from the clip's score tape when there is
/// one (`gp clip score` writes it), and its draws read from beside it, so
/// only the model runs. A replay asked anything its tape doesn't hold (a
/// picture the score didn't take, a frame, a selector) is dropped and the
/// emulator plays the clip: `keep` has then had only the pictures the
/// replay gave before the miss, which are the emulator's own, and gets the
/// rest from the emulator. A tape is never written here: one with the
/// straight-through side alone would stand in for the score's.
pub(crate) fn straight(
    ctx: &Ctx,
    log: &InputLog,
    start: usize,
    keep: Option<crate::screen::Keep>,
    values: bool,
) -> Result<(Lockstep, Value, Option<gp_sim::DrawScript>)> {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    let from = start as u64;
    let inputs = crate::run::frames(log);
    let resume = resume_of(ctx, log, &inputs, start)?;
    let tape = tape_file(ctx, log, start, resume.as_ref())?;
    let draws = if ctx.mapping.score_draws {
        Some(draws_of(ctx, log, from, resume.as_ref(), tape.as_deref())?)
    } else {
        None
    };
    let replay = |o: &mut crate::tape::Original, keep: Option<crate::screen::Keep>| {
        crate::lockstep::run_resumed_on(
            o,
            &ctx.source,
            &ctx.model_dir,
            &ctx.mapping,
            &ctx.rom,
            &inputs,
            Mode::Free,
            Some(from),
            values,
            ctx.assets.as_deref(),
            draws.clone(),
            resume.as_ref().map(|(_, p)| *p),
            keep,
            &[],
        )
    };
    // The caller's `keep`, shared by the replay and the emulator, and how
    // many pictures it has had.
    let keep = keep.map(|k| Rc::new(RefCell::new(k)));
    let given = Rc::new(Cell::new(0usize));
    if let Some(file) = &tape
        && let Some(t) = crate::tape::load(file)
    {
        let mut o = crate::tape::Original::replay(t);
        let missed = o.missed_mark();
        // Pictures go on to `keep` until the replay misses: those after a
        // miss may be the tape's blanks.
        let fwd = keep.as_ref().map(|k| {
            let (k, given, missed) = (Rc::clone(k), Rc::clone(&given), Rc::clone(&missed));
            Box::new(move |pair: Option<(&Frame, &Frame)>| {
                if !missed.get() {
                    given.set(given.get() + 1);
                    (k.borrow_mut())(pair);
                }
            }) as crate::screen::Keep
        });
        let r = replay(&mut o, fwd);
        if !o.missed() {
            let (ls, report, _) = r?;
            return Ok((ls, report, draws));
        }
    }
    // The emulator from the clip's start; pictures the replay gave aren't
    // given again.
    let rest = keep.map(|k| {
        let (mut skip, given) = (given.get(), Rc::clone(&given));
        Box::new(move |pair: Option<(&Frame, &Frame)>| {
            if skip > 0 {
                skip -= 1;
            } else {
                given.set(given.get() + 1);
                (k.borrow_mut())(pair);
            }
        }) as crate::screen::Keep
    });
    let (ls, report, _) = crate::lockstep::run_resumed(
        &ctx.source,
        &ctx.model_dir,
        &ctx.mapping,
        &ctx.rom,
        &inputs,
        Mode::Free,
        Some(from),
        values,
        ctx.assets.as_deref(),
        draws.clone(),
        resume.as_ref().map(|(s, p)| (s, *p)),
        rest,
    )?;
    Ok((ls, report, draws))
}

/// One clip played on the model straight through from its start, as
/// [`straight`] plays it (the original from the clip's tape when there is
/// one, else the emulator from the start cache; the original's random
/// draws handed over when the mapping scores with them), with no pictures
/// drawn and no sound kept: `make` gives a watcher, which the lockstep
/// tells of the model's load at the start and of each of its steps
/// ([`gp_interp::lockstep::Screens::model_changed`]), and whose `shots`
/// give nothing. A replay its tape can't answer is dropped and the
/// emulator plays the clip with a new watcher. No tape is written. Gives
/// the watcher, the lockstep, and whether the tape played the original.
/// `gp theme look starts` reads the model's counters this way.
pub(crate) fn on_model<W>(
    ctx: &Ctx,
    log: &InputLog,
    start: usize,
    make: impl Fn() -> W,
) -> Result<(W, Lockstep, bool)>
where
    W: gp_interp::lockstep::Screens<crate::tape::Original, crate::hosted::Model>,
{
    use crate::tape::Original;
    use gp_interp::lockstep::{Options, lockstep_resumed, lockstep_with};
    let from = start as u64;
    let inputs = crate::run::frames(log);
    let resume = resume_of(ctx, log, &inputs, start)?;
    let tape = tape_file(ctx, log, start, resume.as_ref())?;
    let draws = if ctx.mapping.score_draws {
        Some(draws_of(ctx, log, from, resume.as_ref(), tape.as_deref())?)
    } else {
        None
    };
    let run = |o: &mut Original| -> Result<(W, Lockstep)> {
        let mut interp = ctx.source.open()?;
        if let Some(mut d) = draws.clone() {
            d.base = from;
            interp = interp.with_draws(d)?;
        }
        let spec = ctx.source.spec.clone();
        let opts = Options {
            mode: Mode::Free,
            from: Some(from),
            ..Options::default()
        };
        let mut w = make();
        let ls = match resume.as_ref() {
            Some((_, at)) => lockstep_resumed(
                o,
                &mut interp,
                &spec,
                &ctx.mapping,
                &inputs,
                &opts,
                Some(&mut w),
                *at,
            ),
            None => lockstep_with(
                o,
                &mut interp,
                &spec,
                &ctx.mapping,
                &inputs,
                &opts,
                Some(&mut w),
            ),
        }
        .map_err(anyhow::Error::msg)?;
        Ok((w, ls))
    };
    if let Some(file) = &tape
        && let Some(t) = crate::tape::load(file)
    {
        let mut o = Original::replay(t);
        let r = run(&mut o);
        if !o.missed() {
            return r.map(|(w, ls)| (w, ls, true));
        }
    }
    let live = match &resume {
        Some((saved, _)) => crate::original::OriginalRuntime::from_saved(&ctx.rom, saved)?,
        None => crate::original::OriginalRuntime::of_rom(&ctx.rom)?,
    };
    run(&mut Original::recording(live)).map(|(w, ls)| (w, ls, false))
}

impl Ctx {
    /// The model the clips are played on.
    pub(crate) fn source(&self) -> &Source {
        &self.source
    }

    /// The state mapping the clips are played through.
    pub(crate) fn mapping(&self) -> &Mapping {
        &self.mapping
    }
}

/// A lockstep's result as [`crate::lockstep::run_resumed`] gives it.
type Ran = (Lockstep, Value, Vec<String>);

/// The clip's start from the start cache, as [`resume_of`] gives it.
type Resume = (crate::clip::cache::Saved, gp_interp::lockstep::Prefix);

/// The file of a clip's tape for its score: the original's side of its
/// two locksteps (`crate::tape`), in the machine's tape folder. Keyed by
/// the emulator ([`crate::tape::key_parts`]), the ROM, the clip's input
/// from power-on, its start, and the start cache's snapshot and prefix it
/// goes on from: everything the original's frames depend on. None without
/// a tape folder.
fn tape_file(
    ctx: &Ctx,
    log: &InputLog,
    start: usize,
    resume: Option<&Resume>,
) -> Result<Option<PathBuf>> {
    let Some(dir) = crate::tape::dir() else {
        return Ok(None);
    };
    let (snap, at) = match resume {
        Some((saved, p)) => (
            [
                saved.snap.as_slice(),
                &saved.frame.to_le_bytes(),
                &saved.held,
            ]
            .concat(),
            serde_json::to_vec(p)?,
        ),
        None => (Vec::new(), Vec::new()),
    };
    Ok(Some(dir.join(format!(
        "clip-{}.lz4",
        crate::scenario::key(&[
            b"clip score tape 1",
            &crate::tape::key_parts(),
            &crate::scenario::rom_key(&ctx.rom),
            log.to_text().as_bytes(),
            start.to_string().as_bytes(),
            &snap,
            &at,
        ])
    ))))
}

/// The original's random draws over a clip from its start (mapping
/// feature `draws.score`), kept beside the clip's tape by the mapping's
/// draw sites as well: a site added later needs a script that has it.
fn draws_of(
    ctx: &Ctx,
    log: &InputLog,
    from: u64,
    resume: Option<&Resume>,
    tape: Option<&Path>,
) -> Result<gp_sim::DrawScript> {
    let file = tape.map(|t| {
        let sites = crate::scenario::key(&[format!("{:?}", ctx.mapping.draws).as_bytes()]);
        t.with_extension(format!("{sites}.draws"))
    });
    if let Some(f) = &file
        && let Ok(t) = fs::read_to_string(f)
        && let Ok(d) = gp_sim::DrawScript::parse(&t)
    {
        crate::tape::touch(f);
        return Ok(d);
    }
    let d = match resume {
        Some((saved, p)) => crate::lockstep::record_draws_saved(
            &ctx.rom,
            saved,
            &ctx.mapping,
            &log.frames[p.inputs..],
            from,
        )?,
        None => crate::lockstep::record_draws(&ctx.rom, &ctx.mapping, &log.frames, from)?,
    };
    if let Some(f) = &file {
        // Whole or not at all: another process may read it as it lands.
        crate::tape::put(f, d.text().as_bytes());
    }
    Ok(d)
}

/// What `--own-draws` reports of the original's draws it didn't hand over:
/// how many the original made over the clip and the first (the original's
/// frame and site), or Null for a mapping that records none.
fn own_draws_of(recorded: Option<&gp_sim::DrawScript>) -> Value {
    match recorded {
        Some(d) => json!({
            "original_draws": d.draws.len(),
            "first_draw": d.draws.first().map(|f| json!({"original_frame": f.frame, "site": f.site})),
        }),
        None => json!({"original_draws": null, "first_draw": null}),
    }
}

/// The `own draws` line of a score: the straight-through frames with the
/// model on its own generator, beside the original's first draw.
fn own_draws_says(o: &Value, straight: &Value) -> String {
    let first = match &o["first_draw"] {
        Value::Null if o["original_draws"].is_null() => "the mapping records no draws".to_owned(),
        Value::Null => "the original drew nothing over the clip".to_owned(),
        f => format!(
            "the original drew {} times, the first `{}` at its frame {}",
            o["original_draws"],
            f["site"].as_str().unwrap_or(""),
            f["original_frame"]
        ),
    };
    format!(
        "the model drew from its own generator, none of the original's handed over: {}/{} frames together straight through; {first}",
        straight["together"], straight["frames"]
    )
}

/// The clip's two locksteps, straight through (keeping each frame's
/// values) and with resync, as `run` plays one on an original. With a
/// tape, each plays its own replay of it, on helper threads when two are
/// free, so only the model runs. Else, or when a replay is asked anything
/// its tape doesn't hold (a frame, a selector, a picture), the emulator
/// runs from the clip's start, the two one after the other on one
/// recording, which writes the tape.
fn taped(
    ctx: &Ctx,
    resume: Option<&Resume>,
    tape: Option<&Path>,
    run: impl Fn(&mut crate::tape::Original, Mode, bool) -> Result<Ran> + Sync,
) -> Result<(Ran, Ran)> {
    use crate::tape::Original;
    let modes = [(Mode::Free, true), (Mode::Resync, false)];
    if let Some(file) = tape
        && let Some(t) = crate::tape::load(file)
    {
        let mut both = crate::pool::map(
            &modes,
            || (),
            |_, _, &(mode, values)| {
                let mut o = Original::replay(t.clone());
                let r = run(&mut o, mode, values);
                (!o.missed()).then_some(r)
            },
            &mut |_| {},
        );
        if let (Some(rs), Some(free)) = (both.pop().flatten(), both.pop().flatten()) {
            return Ok((free?, rs?));
        }
    }
    let live = match resume {
        Some((saved, _)) => crate::original::OriginalRuntime::from_saved(&ctx.rom, saved)?,
        None => crate::original::OriginalRuntime::of_rom(&ctx.rom)?,
    };
    let o = Original::recording(live);
    let go = |(mode, values): (Mode, bool)| run(&mut gp_runtime::Runtime::fork(&o), mode, values);
    let both = (go(modes[0])?, go(modes[1])?);
    if let Some(file) = tape
        && !o.missed()
        && let Some(t) = o.into_tape()
    {
        crate::tape::save(file, &t);
    }
    Ok(both)
}

/// Scores one clip, given as its full log from power-on and its start,
/// and writes its files into `out`.
pub(crate) fn score_one(
    ctx: &Ctx,
    name: &str,
    log: &InputLog,
    start: usize,
    out: &Path,
) -> Result<Scored> {
    fs::create_dir_all(out).with_context(|| format!("making {}", out.display()))?;
    fs::write(out.join("full.log"), log.to_text())?;
    let from = start as u64;
    let inputs = crate::run::frames(log);
    let resume = resume_of(ctx, log, &inputs, start)?;
    let tape = tape_file(ctx, log, start, resume.as_ref())?;
    let recorded = if ctx.mapping.score_draws {
        let d = draws_of(ctx, log, from, resume.as_ref(), tape.as_deref())?;
        fs::write(out.join("draws.txt"), d.text())?;
        Some(d)
    } else {
        None
    };
    // With --own-draws the model takes none of them: its hooks draw from
    // its own generator, as it plays with no original beside it.
    let own_draws = ctx.own_draws.then(|| own_draws_of(recorded.as_ref()));
    let draws = if ctx.own_draws { None } else { recorded };
    let run = |o: &mut crate::tape::Original, mode: Mode, values: bool| {
        crate::lockstep::run_resumed_on(
            o,
            &ctx.source,
            &ctx.model_dir,
            &ctx.mapping,
            &ctx.rom,
            &inputs,
            mode,
            Some(from),
            values,
            ctx.assets.as_deref(),
            draws.clone(),
            resume.as_ref().map(|(_, p)| *p),
            None,
            &ctx.values,
        )
    };
    let ((free, free_j, _), (rs, rs_j, rs_lines)) =
        taped(ctx, resume.as_ref(), tape.as_deref(), run)?;
    let write = |f: &str, v: &Value| -> Result<()> {
        fs::write(out.join(f), serde_json::to_string(v)?)?;
        Ok(())
    };
    write("free.json", &json!({"lockstep": free_j}))?;
    if !ctx.values.is_empty() {
        let show =
            |x: Option<&gp_runtime::Value>| x.map(gp_interp::mapping::show).unwrap_or_default();
        let mut by = serde_json::Map::new();
        // Several values (`[*]`) show as one text, space-separated.
        let all = |xs: &[gp_runtime::Value]| {
            xs.iter()
                .map(gp_interp::mapping::show)
                .collect::<Vec<_>>()
                .join(" ")
        };
        for (w, want) in ctx.values.iter().enumerate() {
            let rows: Vec<Value> = match free.paths.iter().position(|x| &x.path == want) {
                Some(p) => free
                    .values
                    .iter()
                    .map(|(o, m)| json!([show(o.get(p)), show(m.get(p))]))
                    .collect(),
                // Not compared: read on both sides as the run went.
                None if free
                    .watched
                    .iter()
                    .any(|row| row.get(w).is_some_and(Option::is_some)) =>
                {
                    free.watched
                        .iter()
                        .map(|row| match row.get(w).and_then(Option::as_ref) {
                            Some((o, m)) => json!([all(o), all(m)]),
                            None => json!(["", ""]),
                        })
                        .collect()
                }
                None => bail!(
                    "--values {want}: the run compares no such path and the mapping maps no field there (a mapped field's path, or a slot field as entities.KIND[N].FIELD)"
                ),
            };
            by.insert(want.clone(), Value::Array(rows));
        }
        write("values.json", &json!({"frames": free.frames, "values": by}))?;
    }
    write("resync.json", &json!({"lockstep": rs_j}))?;
    let count = |ls: &Lockstep| {
        let t = together(ls);
        json!({"together": t.iter().filter(|x| **x).count(), "frames": t.len()})
    };
    let straight = count(&free);
    let mut resync = count(&rs);
    resync["splits"] = json!(rs.splits.len());
    let own = log.frames.len().saturating_sub(start);
    let mut lines = vec![format!(
        "{name}: {own} frames from frame {start} of its play from power-on"
    )];
    // How the two games' frames pair, and where the mapping's scope ends.
    let pair = gp_interp::lockstep::pairing(&free.frames);
    match &pair {
        Some(p) => lines.push(format!("  pairing: {}", p.says())),
        None => lines.push("  pairing: no frame compared".into()),
    }
    let pair_j = json!(pair);
    if let Some(f) = free.scope_end {
        lines.push(format!(
            "  out of scope from the original's frame {f}: the mapping's [scope] ends there, {} frames left out",
            free.out_of_scope
        ));
    }
    lines.push(format!(
        "  straight through: {}/{} frames together ({})",
        straight["together"],
        straight["frames"],
        percent(&straight)
    ));
    if let Some(o) = &own_draws {
        lines.push(format!("  own draws: {}", own_draws_says(o, &straight)));
    }
    lines.push(format!(
        "  with resync: {}/{} frames together ({}), {} splits",
        resync["together"],
        resync["frames"],
        percent(&resync),
        rs.splits.len()
    ));
    let lasting = first_lasting(&free, LASTING).map(|(i, ps)| {
        let (m, o) = free.frames[i];
        let at = |p: usize| {
            let v = free.values.get(i);
            let show = |x: Option<&gp_runtime::Value>| {
                x.map(gp_interp::mapping::show).unwrap_or_default()
            };
            json!({
                "path": free.paths[p].path,
                "original": show(v.and_then(|v| v.0.get(p))),
                "model": show(v.and_then(|v| v.1.get(p))),
            })
        };
        json!({"frame": m, "original_frame": o, "paths": ps.iter().map(|&p| at(p)).collect::<Vec<_>>()})
    });
    match &lasting {
        Some(l) => {
            let ps = l["paths"].as_array().cloned().unwrap_or_default();
            let first = &ps[0];
            lines.push(format!(
                "  first lasting split (straight through): the original's frame {} (model frame {}): {} original {}, model {}{}",
                l["original_frame"],
                l["frame"],
                first["path"].as_str().unwrap_or(""),
                first["original"].as_str().unwrap_or(""),
                first["model"].as_str().unwrap_or(""),
                if ps.len() > 1 {
                    format!(" (and {} more)", ps.len() - 1)
                } else {
                    String::new()
                }
            ));
        }
        None => lines.push("  first lasting split (straight through): none".into()),
    }
    // The resync run's stretches, splits by state and by measure, and draws.
    let keep = rs_lines
        .iter()
        .skip_while(|l| !l.starts_with("stretches ("))
        .map(|l| format!("  {}", l.trim_start()));
    lines.extend(keep);
    let st = &rs_j["stretches"];
    lines.push(format!(
        "  longest stretch with resync: {} s",
        seconds(st["longest_any"].as_u64().unwrap_or(0), ctx.fps_milli)
    ));
    // The sound straight through, when the model makes its own.
    let sound = crate::lockstep::sound_report(&free);
    if let Some((_, sl)) = &sound {
        lines.extend(sl.iter().map(|l| {
            format!(
                "  {}",
                l.trim_start()
                    .replacen("sound:", "sound (straight through):", 1)
            )
        }));
    }
    if let Some(b) = free.block_says() {
        lines.push(format!("  {b}"));
    }
    lines.push(format!("  wrote {}", out.display()));
    let j = json!({
        "clip": name,
        "start": start,
        "frames": own,
        "pairing": pair_j,
        "scope": free.scope_end.map(|f| json!({"original_frame": f, "frames": free.out_of_scope})),
        "straight": straight,
        "resync": resync,
        "stretches": st,
        "first_lasting": lasting,
        // The first split straight through, as `gp corpus score` gives it.
        "first": free.splits.first().map(|f| json!({
            "frame": f.original_frame.saturating_sub(from),
            "original_frame": f.original_frame,
            "paths": f.paths.iter().map(|p| p.path.clone()).collect::<Vec<_>>(),
        })),
        "splits_by_measure": st["splits_by_measure"],
        "draws": rs_j["draws"],
        "own_draws": own_draws,
        "block": crate::lockstep::block_json(&free),
        "sound": sound.map(|s| s.0),
        "out": out,
    });
    let text = lines.join("\n");
    write("score.json", &j)?;
    fs::write(out.join("score.txt"), format!("{text}\n"))?;
    Ok(Scored { json: j, text })
}

// Each argument is one input the caller already holds; the command's own
// plumbing, with no group of them that belongs together.
#[allow(clippy::too_many_arguments)]
fn score_cmd(
    paths: &Paths,
    game: &Path,
    (specs, all): (&[String], bool),
    how: &Open,
    out: Option<&Path>,
    (values, own_draws): (&[String], bool),
) -> Result<Outcome> {
    // Session clips, each refused if it is sealed; with --all, sealed
    // sessions are left out instead. Corpus clips by ID.
    let mut sessions: Vec<crate::clip_session::SessionClip> = Vec::new();
    let mut corpus: Vec<CorpusClip> = Vec::new();
    let (mut sealed_sessions, mut left_out) = (0usize, 0usize);
    if all {
        let name = crate::clip_session::game_name(game)?;
        (sessions, sealed_sessions, left_out) = crate::clip_session::all(paths, &name)?;
    } else {
        for spec in specs {
            match corpus_clip(game, spec) {
                Ok(c) if !spec.contains(':') => corpus.push(c),
                Err(e) if !crate::clip_session::is_session_spec(spec) => return Err(e),
                _ => {
                    let name = crate::clip_session::game_name(game)?;
                    sessions.extend(crate::clip_session::clips(paths, &name, spec)?);
                }
            }
        }
    }
    if sessions.is_empty() && corpus.is_empty() {
        bail!("no clips to score");
    }
    let mut ctx = Ctx::open(paths, game, how)?;
    ctx.values = values.to_vec();
    ctx.own_draws = own_draws;
    // Corpus clips on another of the game's sets score on that set.
    let sets = clipset::package_sets(game);
    let mut on_set: std::collections::BTreeMap<String, Ctx> = std::collections::BTreeMap::new();
    for c in &corpus {
        if let Some(s) = clipset::other_set(&sets, &c.recipe)?
            && !on_set.contains_key(&s.id)
        {
            let mut x = Ctx::open_on(paths, game, how, Some(&s.id))?;
            x.values = values.to_vec();
            x.own_draws = own_draws;
            on_set.insert(s.id.clone(), x);
        }
    }
    let out = out.map_or_else(|| out_dir(paths), Path::to_owned);
    // Each clip's name, its output folder, and where its full log comes from.
    enum From<'a> {
        Session(&'a crate::clip_session::SessionClip),
        Corpus(&'a CorpusClip),
    }
    let items: Vec<(String, String, From)> = sessions
        .iter()
        .map(|c| (c.name(), c.key(), From::Session(c)))
        .chain(corpus.iter().map(|c| {
            (
                c.recipe.id.clone(),
                clipset::file_key(&c.recipe.id),
                From::Corpus(c),
            )
        }))
        .collect();
    let results = crate::pool::map(
        &items,
        || (),
        |_, _, (name, folder, from)| -> Result<Scored, String> {
            let (log, start) = match from {
                From::Session(c) => c.log(&paths.home),
                From::Corpus(c) => c.log(),
            }
            .map_err(|e| format!("{e:#}"))?;
            let here = match from {
                From::Corpus(c) => clipset::other_set(&sets, &c.recipe)
                    .ok()
                    .flatten()
                    .and_then(|s| on_set.get(&s.id)),
                From::Session(_) => None,
            };
            score_one(here.unwrap_or(&ctx), name, &log, start, &out.join(folder))
                .map_err(|e| format!("{e:#}"))
        },
        &mut |_| {},
    );
    let mut text = Vec::new();
    let mut rows = Vec::new();
    let mut failed = 0;
    for ((name, _, _), r) in items.iter().zip(results) {
        match r {
            Ok(sc) => {
                text.push(sc.text);
                rows.push(sc.json);
            }
            Err(e) => {
                failed += 1;
                text.push(format!("{name}: couldn't be scored: {e}"));
                rows.push(json!({"clip": name, "error": e}));
            }
        }
    }
    // How the model's values were read: `query-values` in one call a
    // frame, `query` one call a path (a module built before it), or `native`.
    let mut j = json!({"clips": rows, "out": out, "model_reads": ctx.source.model_reads()});
    if all {
        if left_out + sealed_sessions > 0 {
            text.push(format!(
                "left out {sealed_sessions} sealed sessions and {left_out} clips that are sealed runs"
            ));
        }
        j["left_out"] = json!({"sealed_sessions": sealed_sessions, "clips": left_out});
    }
    let mut o = Outcome::ok(j, text.join("\n"));
    if failed > 0 {
        o.exit = 1;
    }
    Ok(o)
}

/// A game to score whose hook keeps a block of state: the scratch game
/// trail (its hooks linked, no module), beside an original made up here, a
/// few instructions put in trail's own data image that walk a byte right
/// while the pad's right is held. No ROM.
#[cfg(test)]
pub(crate) mod block_game {
    use std::path::{Path, PathBuf};

    /// The original's program, at $E000: x starts at 24 in $10, and the NMI
    /// handler at $E011 reads the pad and adds 1 to it while right is held.
    #[rustfmt::skip]
    const CODE: &[u8] = &[
        0x78, 0xD8,                   // E000 SEI, CLD
        0xA2, 0xFF, 0x9A,             // E002 LDX #$FF, TXS
        0xEA, 0xEA,                   // E005 NOP, NOP
        0xA9, 0x18, 0x85, 0x10,       // E007 LDA #24, STA $10
        0xA9, 0x80, 0x8D, 0x00, 0x20, // E00B LDA #$80, STA $2000
        0x4C, 0x10, 0xE0,             // E010 JMP $E010
        0xA9, 0x01, 0x8D, 0x16, 0x40, // E013 LDA #1, STA $4016: the NMI
        0xA9, 0x00, 0x8D, 0x16, 0x40, // E018 LDA #0, STA $4016
        0xA2, 0x08,                   // E01D LDX #8
        0xAD, 0x16, 0x40,             // E01F LDA $4016
        0x4A, 0x26, 0x11,             // E022 LSR, ROL $11
        0xCA, 0xD0, 0xF7,             // E025 DEX, BNE $E01F
        0xA5, 0x11, 0x29, 0x01,       // E028 LDA $11, AND #1
        0xF0, 0x02, 0xE6, 0x10,       // E02C BEQ $E030, INC $10
        0x40,                         // E030 RTI
    ];

    /// The game's package folder made in `dir`, and the original.
    pub(crate) fn make(dir: &Path) -> (PathBuf, Vec<u8>) {
        // Opening a model asks the CLI for its module, as main sets it up.
        crate::cli_host::install();
        let trail = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/trail");
        let built = gp_assets::authored::Authored::load(&trail)
            .unwrap()
            .build()
            .unwrap();
        let mut rom = built.image;
        let prg = &mut rom[16..16 + 0x4000];
        prg[0x2000..0x2000 + CODE.len()].copy_from_slice(CODE);
        prg[0x3FFA..].copy_from_slice(&[0x13, 0xE0, 0x00, 0xE0, 0x30, 0xE0]);
        let sha = crate::roms::sha256_of(&rom).unwrap();
        let game = dir.join("trail");
        std::fs::create_dir_all(&game).unwrap();
        let put = |name: &str, text: &str| std::fs::write(game.join(name), text).unwrap();
        for f in ["model.toml", "fidelity.toml"] {
            put(f, &std::fs::read_to_string(trail.join(f)).unwrap());
        }
        put(
            "asset-map.toml",
            &built.map_text.replace(&built.sha256, &sha),
        );
        put(
            "package.toml",
            &format!(
                "[package]\nname = \"local/trail\"\nversion = \"0.1.0\"\nkind = \"game\"\n\n\
                 [[rom.entry]]\nid = \"trail\"\nrole = \"scored\"\nplatform = \"nes\"\n\
                 sha256 = \"{sha}\"\nasset_map = \"asset-map.toml\"\n"
            ),
        );
        put(
            "mapping.toml",
            "schema = 22\nmodel = \"trail\"\nsource = \"trail\"\nalign = \"polled\"\n\n\
             [[field]]\npath = \"entities.player[0].x\"\nram = [0x10]\n",
        );
        (game, rom)
    }

    /// 70 frames of input from power-on, as `gp-input-log` writes them:
    /// right held for `right` frames from frame 15, nothing before or after.
    pub(crate) fn frames(right: usize) -> Vec<&'static str> {
        (0..70)
            .map(|k| {
                if (15..15 + right).contains(&k) {
                    "P R......."
                } else {
                    "P ........"
                }
            })
            .collect()
    }

    pub(crate) fn log(frames: &[&str]) -> String {
        format!("gp-input-log 0\ncontrollers 1\n{}\n", frames.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_interp::lockstep::PathSeries;
    use gp_sim::Fx;

    fn ls(frames: Vec<(u64, u64)>, dist: &[&[i64]]) -> Lockstep {
        Lockstep {
            mode: Mode::Free,
            original_frames: 0,
            model_frames: 0,
            before_start: 0,
            lag_frames: 0,
            start: None,
            frames,
            paths: dist
                .iter()
                .enumerate()
                .map(|(i, d)| PathSeries {
                    path: format!("p{i}"),
                    tolerance: Fx::ZERO,
                    distance: d.iter().map(|x| Fx::from_int(*x)).collect(),
                    within: 0,
                    max: Fx::ZERO,
                    first_split: None,
                })
                .collect(),
            splits: Vec::new(),
            resync_notes: Vec::new(),
            hashes: Vec::new(),
            values: Vec::new(),
            unmeasured: Vec::new(),
            levels: Vec::new(),
            events: Vec::new(),
            screen: None,
            bodies: Vec::new(),
            scene: Vec::new(),
            scope_end: None,
            out_of_scope: 0,
            sound: Vec::new(),
            requests: Vec::new(),
            watched: Vec::new(),
            block: Vec::new(),
        }
    }

    #[test]
    fn the_first_lasting_split_skips_short_ones() {
        let frames: Vec<(u64, u64)> = (0..8).map(|i| (i, i + 3)).collect();
        // p0 splits for one frame at 1; p1 from 4 to the end.
        let l = ls(
            frames.clone(),
            &[&[0, 1, 0, 0, 0, 0, 0, 0], &[0, 0, 0, 0, 1, 1, 1, 1]],
        );
        assert_eq!(first_lasting(&l, 3), Some((4, vec![1])));
        // Held to 5 frames, p1's four to the end still last.
        assert_eq!(first_lasting(&l, 5), Some((4, vec![1])));
        // A split of 3 frames that heals before the end lasts at 3, not 4.
        let l = ls(frames, &[&[0, 1, 1, 1, 0, 0, 0, 0]]);
        assert_eq!(first_lasting(&l, 3), Some((1, vec![0])));
        assert_eq!(first_lasting(&l, 4), None);
    }

    #[test]
    fn the_output_folder_is_the_callers() {
        let d = tempfile::tempdir().unwrap();
        let p = Paths {
            home: d.path().to_path_buf(),
            store: d.path().join("store"),
            roms: d.path().join("roms"),
        };
        let o = out_dir(&p);
        assert!(o.starts_with(d.path().join("work/clip-score")));
    }
    /// A clip's score on a game whose hook keeps a block says the block's
    /// size and hash, in its lines and its JSON, live and from the clip's
    /// tape; another play's hash is another. The size and hash are those
    /// of the bytes the hook wrote, worked out here: a place of two
    /// 4-byte numbers for the start and for each step to the right.
    #[test]
    fn a_clips_score_says_the_size_and_hash_of_the_games_own_block() {
        let d = tempfile::tempdir().unwrap();
        let (game, rom) = block_game::make(d.path());
        let p = Paths {
            home: d.path().join("home"),
            store: d.path().join("store"),
            roms: d.path().join("roms"),
        };
        let file = d.path().join("made-up.nes");
        fs::write(&file, rom).unwrap();
        let how = Open {
            module: None,
            model: None,
            assets: None,
            rom: Some(&file),
        };
        let ctx = Ctx::open(&p, &game, &how).unwrap();
        let score = |right: usize, name: &str| {
            let log = InputLog::parse(&block_game::log(&block_game::frames(right))).unwrap();
            let out = d.path().join("out").join(name);
            let s = score_one(&ctx, name, &log, 10, &out).unwrap();
            assert_eq!(
                fs::read_to_string(out.join("score.txt")).unwrap(),
                s.text + "\n"
            );
            let kept: Value =
                serde_json::from_str(&fs::read_to_string(out.join("score.json")).unwrap()).unwrap();
            assert_eq!(kept["block"], s.json["block"]);
            assert_eq!(kept["straight"]["together"], kept["straight"]["frames"]);
            (fs::read_to_string(out.join("score.txt")).unwrap(), s.json)
        };
        for (right, name) in [(40, "live"), (40, "taped"), (30, "shorter")] {
            let bytes: Vec<u8> = (0..=right as i32)
                .flat_map(|k| [(24 + k).to_le_bytes(), 176i32.to_le_bytes()].concat())
                .collect();
            let hash = blake3::hash(&bytes).to_hex()[..16].to_owned();
            let (text, j) = score(right, name);
            let said: Vec<&str> = text.lines().filter(|l| l.contains("own block")).collect();
            assert_eq!(said.len(), 1, "{text}");
            let want = format!("{} bytes, hash {hash}, version 1", bytes.len());
            assert!(said[0].contains(&want), "{want}: {text}");
            assert_eq!(
                j["block"],
                json!({"bytes": bytes.len().to_string(), "hash": hash, "version": "1"})
            );
        }
    }
}
