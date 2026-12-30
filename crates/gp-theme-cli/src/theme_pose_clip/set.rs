//! A character's set of moves (`gp theme actor moves`; GitHub issue 379;
//! docs/moves.md, "A character's set"): the clips a character has, each
//! driven by a move of the library, said once in the theme's source and
//! made from there.
//!
//! The set is `THEME-src/moves/ACTOR.toml` (`gp-moves 1`), a folder of its
//! own beside `actors/`: every file of `actors/` is read as an actor, and
//! an actor's record takes no table it does not know, so the set is kept
//! out of both and no reader of an actor changes.
//!
//! Each clip of the set is one `gp theme pose clip` ([`super::run_as`]),
//! with the flags the set's entry gives it: `status` works each one out as
//! its dry run does ([`super::plan`], [`super::sending`]), so its costs are
//! the dry run's, and `make` runs them in this process after one yes to
//! the lot.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::{ArgGroup, Args, Parser, Subcommand};
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme_records::actor;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ClipArgs, Plan, Recipe, folders, kept_recipe, ledger_lines, plan, run_as, sending};
use crate::Outcome;
use crate::moves::driver::{self, Driver};
use crate::theme_build::Folders;
use crate::theme_generate::{Person, dollars, spend_gate};
use crate::theme_runway::{self as rw, VideoCall};

const FORMAT: &str = "gp-moves 1";
/// The models of a set that names none.
const FINAL: &str = "kling_4";
const DRAFT: &str = "kling_4_flash";

#[derive(Subcommand)]
pub enum SetCmd {
    /// The character's clips, one line each: made, draft (made on the
    /// set's draft model), missing or stale (the move's video or the still
    /// is not the one the clip was made from), the model it was made on,
    /// its move's style and rights, and what a draft and a final of it
    /// cost, with the totals. The costs are the ones `gp theme pose clip
    /// --move --dry-run` prints. It lists the character's clips the set
    /// does not name too. No call, and nothing is written.
    Status(Of),
    /// How the character's clips join: the change of his outline from
    /// each clip's last picture to each other's first, and round to its
    /// own, in times the fastest step either takes between two of its
    /// own pictures, and which joins will be seen to jump with him
    /// standing in one place (GitHub issue 435). No call, and nothing is
    /// written.
    Joins {
        #[command(flatten)]
        of: Of,
        /// Only these clips. Default: every clip of his the theme has.
        #[arg(long, value_name = "CLIP,...", value_delimiter = ',')]
        only: Vec<String>,
        /// A join this many times the fastest step stands out.
        #[arg(long, value_name = "N", default_value_t = super::joins::OVER)]
        over: f64,
    },
    /// A video of one of his clips beside the move that drove it: the
    /// clip's pictures on the left on a flat ground, the move on the
    /// right, each picture with the move's frame the same part of the
    /// way round, round and round at the clip's rate (GitHub issue 443).
    /// The move is the one the clip's cut names, else the set's. No
    /// call, and nothing of the theme is written.
    Beside {
        #[command(flatten)]
        of: Of,
        /// The clip's name.
        #[arg(long)]
        clip: String,
        /// The video's file. Refused inside a git work tree.
        #[arg(long, value_name = "FILE.mp4")]
        out: PathBuf,
        /// How many times the clip goes round.
        #[arg(long, value_name = "N", default_value_t = super::beside::ROUNDS)]
        rounds: u32,
    },
    /// A routine with this actor as itself (`gp move routine`; GitHub
    /// issues 440 and 444): which of the routine's moves he has a clip
    /// for and which he has none for, and with --out the routine's video
    /// with his clips in his figure's place. A clip stands for a move
    /// when the move that drove it is that move, or was drawn from the
    /// same phrase in his build. No call, and nothing of the theme is
    /// written.
    Routine {
        #[command(flatten)]
        of: Of,
        /// The routine file.
        file: PathBuf,
        /// Which of the routine's actors he is, counted from 1.
        #[arg(long, value_name = "N", default_value_t = 1)]
        who: usize,
        /// His height in times the plain figure's.
        #[arg(long, value_name = "N", default_value_t = 1.0)]
        tall: f64,
        /// Where in the song the video starts, in seconds.
        #[arg(long, requires = "out")]
        from: Option<f64>,
        /// How long the video is, in seconds.
        #[arg(long, requires = "out")]
        seconds: Option<f64>,
        /// The video's file. Refused inside a git work tree.
        #[arg(long, value_name = "FILE.mp4")]
        out: Option<PathBuf>,
    },
    /// Put a clip in the set, or change the one of that name: the move
    /// that drives it and what it is shown for. It writes
    /// THEME-src/moves/ACTOR.toml and prints the move's rights.
    Add(AddArgs),
    /// Take a clip out of the set. Its pictures stay in the theme.
    Drop {
        #[command(flatten)]
        of: Of,
        /// The clip's name.
        clip: String,
    },
    /// The set's own settings, for every clip that says no other. An
    /// empty value takes one off.
    Defaults {
        #[command(flatten)]
        of: Of,
        /// The model a final is made on (default kling_4).
        #[arg(long)]
        model: Option<String>,
        /// The model a draft is made on (default kling_4_flash).
        #[arg(long)]
        draft_model: Option<String>,
        /// The videos' size, W:H (default 720:1280).
        #[arg(long, value_name = "W:H")]
        ratio: Option<String>,
        /// What is behind the character, in words, in place of his flat
        /// ground.
        #[arg(long, value_name = "WORDS")]
        backdrop: Option<String>,
        /// A picture of what is behind the character, in place of words:
        /// a file of the theme's source, by its path from there.
        #[arg(long, value_name = "PATH")]
        backdrop_picture: Option<String>,
        /// How many pictures a second of its video a clip keeps (default:
        /// every frame).
        #[arg(long, value_name = "N", conflicts_with = "count")]
        rate: Option<String>,
        /// How many pictures a clip keeps, in place of a rate.
        #[arg(long, value_name = "N")]
        count: Option<String>,
        /// How fast a clip plays against its video (default 1), for a
        /// clip that says no speed or beats of its own.
        #[arg(long, value_name = "N")]
        speed: Option<String>,
        /// The tempo the clips play to, in beats a minute: each clip's
        /// length is said in beats, and a clip's beats are counted at it.
        #[arg(long, value_name = "N")]
        bpm: Option<String>,
        /// Lift each clip's figure from its ground by its shape (gp
        /// theme pose clip --lift): auto, vision or birefnet.
        #[arg(long, value_name = "BY")]
        lift: Option<String>,
        /// The floor's shadow under each lifted figure: none leaves it
        /// out of every clip (gp theme pose clip --no-shadow), so a game
        /// draws one shadow for all its characters. Empty keeps it.
        #[arg(long, value_name = "none")]
        shadow: Option<String>,
        /// Fine light strands past each lifted figure's edge, whiskers
        /// and wisps of hair: kept keeps them in every clip (gp theme
        /// pose clip --strands). Empty leaves them as the mask has them.
        #[arg(long, value_name = "kept")]
        strands: Option<String>,
    },
    /// Cut the set's made clips again from the videos the run keeps, at
    /// the set's rate or --rate, and at each clip's speed, or --speed or
    /// --beats, which the set then keeps for them: no call, 0 credits. The theme plays each
    /// new cut at once and it waits on the pending page. An approved
    /// clip's approval stays on its earlier cut until the owner judges
    /// the new one, and status says so.
    Recut(RecutArgs),
    /// Make the set's missing and stale clips, each one paid call (gp
    /// theme pose clip --move), after one yes to the whole cost. It stops
    /// at the first that fails and says what was made and what was not; a
    /// later run goes on from there, and takes up a video already paid
    /// for. --dry-run prints each call and the total and makes none.
    Make(MakeArgs),
    /// Make every clip he lacks for a routine (gp theme actor moves
    /// routine; GitHub issue 444), one paid call each, one after
    /// another. Each move he has no clip for goes in his set as the
    /// clip ACTOR-MOVE, looping on --pose in place of the loop there,
    /// driven by the move drawn in his build: the one the library has
    /// of the same phrase, else it is drawn first, with no call.
    /// Without --yes it is a dry run: each missing clip with its
    /// seconds and cost and the whole cost, no call and nothing
    /// written. A later run goes on from where one stopped: a call
    /// already paid for is cut or taken up with no new one, and a clip
    /// already made is left.
    RoutineMake(RoutineMakeArgs),
}

/// The character whose set it is.
#[derive(Args, Clone)]
pub struct Of {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: GAME/themes/THEME and its source GAME/themes/THEME-src.
    pub theme: String,
    /// The actor whose set it is (its record in THEME-src/actors).
    #[arg(long)]
    pub actor: String,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
}

#[derive(Args)]
#[command(group(ArgGroup::new("shows").required(true).args(["pose", "play"])))]
pub struct AddArgs {
    #[command(flatten)]
    pub of: Of,
    /// The clip's name, its folder under theme/art/clips.
    pub clip: String,
    /// The move of the library that drives it (gp move list).
    #[arg(long = "move", value_name = "NAME")]
    pub driver: String,
    /// The pose the clip is shown for.
    #[arg(long, value_name = "NAME")]
    pub pose: Option<String>,
    /// The pose sequence the clip is shown for, one the game's code starts
    /// by name, as ENTITY.NAME.
    #[arg(long, value_name = "ENTITY.NAME")]
    pub play: Option<String>,
    /// The clip goes round and round.
    #[arg(long = "loop")]
    pub looped: bool,
    /// With --pose and --loop: it takes the pose's loop from the clip
    /// that has it (gp theme pose clip --replace).
    #[arg(long, requires = "pose")]
    pub replace: bool,
    /// Crop the move's video to its performer first, in the video's own
    /// pixels.
    #[arg(long, value_name = "X,Y,W,H", value_delimiter = ',', num_args = 4)]
    pub crop: Option<Vec<u32>>,
    /// The clip's length (default: the move's, in whole seconds).
    #[arg(long, value_name = "N")]
    pub seconds: Option<u32>,
    /// What is behind the character, in words (default: the set's, else
    /// the theme's, else his flat ground).
    #[arg(long, value_name = "WORDS")]
    pub backdrop: Option<String>,
    /// More words for the prompt.
    #[arg(long, value_name = "TEXT")]
    pub words: Option<String>,
    /// On a backdrop: keep each frame whole, in place of the box that
    /// holds the figure, sized by him.
    #[arg(long)]
    pub whole_frame: bool,
    /// The model its final is made on (default: the set's).
    #[arg(long)]
    pub model: Option<String>,
    /// How many pictures a second of its video it keeps (default: the
    /// set's, else every frame).
    #[arg(long, value_name = "N", conflicts_with = "count")]
    pub rate: Option<f64>,
    /// How many pictures it keeps, in place of a rate.
    #[arg(long, value_name = "N")]
    pub count: Option<usize>,
    /// How fast it plays against its video (default: the set's, else 1).
    #[arg(long, value_name = "N", conflicts_with = "beats")]
    pub speed: Option<f64>,
    /// Its length in beats at the set's tempo (defaults --bpm), in place
    /// of a speed: each cut takes the speed that makes it that long.
    #[arg(long, value_name = "N")]
    pub beats: Option<f64>,
    /// For a marked loop that loops: how many whole turns of it a call
    /// sends (default: two, or what the call's length asks).
    #[arg(long, value_name = "N")]
    pub turns: Option<u32>,
}

#[derive(Args)]
pub struct RecutArgs {
    #[command(flatten)]
    pub of: Of,
    /// Only these clips of the set.
    #[arg(long, value_name = "CLIP,...", value_delimiter = ',')]
    pub only: Vec<String>,
    /// Pictures a second for this run, in place of the set's and each
    /// clip's own.
    #[arg(long, value_name = "N")]
    pub rate: Option<f64>,
    /// How fast each clip cut plays against its video. The set keeps it
    /// for those clips, in place of their beats.
    #[arg(long, value_name = "N", conflicts_with = "beats")]
    pub speed: Option<f64>,
    /// Each clip cut is this many beats long at the set's tempo. The set
    /// keeps it for those clips, in place of their speed.
    #[arg(long, value_name = "N")]
    pub beats: Option<f64>,
    /// Say what would be cut and write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args)]
pub struct RoutineMakeArgs {
    #[command(flatten)]
    pub of: Of,
    /// The routine file.
    pub file: PathBuf,
    /// The pose each new clip is shown for.
    #[arg(long, value_name = "NAME")]
    pub pose: String,
    /// The build file (.toml) his moves are drawn in (gp move add
    /// --build). Default: the one build the moves that drove his clips
    /// were drawn in, else the plain figure's.
    #[arg(long, value_name = "BUILD.toml")]
    pub build: Option<PathBuf>,
    /// The model each new clip is made on (default: the set's final
    /// model).
    #[arg(long)]
    pub model: Option<String>,
    /// What is behind him in each new clip, in words (default: the
    /// set's).
    #[arg(long, value_name = "WORDS")]
    pub backdrop: Option<String>,
    /// Lift each clip's figure from its ground: auto, vision, birefnet
    /// or none. The set keeps it for all its clips (defaults --lift).
    #[arg(long, value_name = "BY")]
    pub lift: Option<String>,
    /// Leave the floor's shadow out of each lifted clip. The set keeps
    /// it for all its clips (defaults --shadow none).
    #[arg(long)]
    pub no_shadow: bool,
    /// Keep the fine light strands past each lifted figure's edge. The
    /// set keeps it for all its clips (defaults --strands kept).
    #[arg(long)]
    pub strands: bool,
    /// Stop before a call would take this run past this many credits.
    #[arg(long, value_name = "CREDITS")]
    pub budget: Option<u32>,
    /// Print each clip, its cost and the total; make none. The default
    /// without --yes.
    #[arg(long, conflicts_with = "yes")]
    pub dry_run: bool,
    /// Yes to the cost: make them.
    #[arg(long)]
    pub yes: bool,
    /// The service's address.
    #[arg(long, default_value = rw::API, hide = true)]
    pub api: String,
}

#[derive(Args)]
pub struct MakeArgs {
    #[command(flatten)]
    pub of: Of,
    /// Only these clips of the set.
    #[arg(long, value_name = "CLIP,...", value_delimiter = ',')]
    pub only: Vec<String>,
    /// Make each missing or stale clip on the set's draft model (the
    /// default).
    #[arg(long, conflicts_with = "last")]
    pub draft: bool,
    /// Make each missing or stale clip on its final model, and send each
    /// draft's kept recipe again on it (gp theme pose clip --redo --model).
    #[arg(long = "final")]
    pub last: bool,
    /// Stop before a call would take this run past this many credits.
    #[arg(long, value_name = "CREDITS")]
    pub budget: Option<u32>,
    /// Print each call, its cost and the total; make none.
    #[arg(long)]
    pub dry_run: bool,
    /// Yes to the cost.
    #[arg(long)]
    pub yes: bool,
    /// The service's address.
    #[arg(long, default_value = rw::API, hide = true)]
    pub api: String,
}

/// A character's set, as its file keeps it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Set {
    format: String,
    actor: String,
    /// The model a final is made on, for a clip that names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    draft_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ratio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<String>,
    /// A picture of what is behind the character, a file of the theme's
    /// source by its path from there. It goes before the set's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop_picture: Option<String>,
    /// How many pictures a second of its video a clip keeps, or how many
    /// pictures. With neither it keeps every frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    /// How fast a clip plays against its video, 1 with none said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    speed: Option<f64>,
    /// The tempo the clips play to, in beats a minute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bpm: Option<f64>,
    /// What each clip's figure is lifted from its ground by (`--lift`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lift: Option<String>,
    /// The floor's shadow is left out of each lifted clip
    /// (`--no-shadow`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    no_shadow: bool,
    /// Fine light strands past the figure's edge are kept in each
    /// lifted clip (`--strands`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    strands: bool,
    #[serde(default, rename = "clip", skip_serializing_if = "Vec::is_empty")]
    clips: Vec<Clip>,
}

/// One clip of a set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Clip {
    name: String,
    /// The move's name in the library.
    #[serde(rename = "move")]
    driver: String,
    /// The sha256 of the move's video the clip was last made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    play: Option<String>,
    #[serde(default, rename = "loop", skip_serializing_if = "std::ops::Not::not")]
    looped: bool,
    /// Its loop takes the pose's from the clip that has it (`--replace`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    replace: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crop: Option<[u32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    words: Option<String>,
    /// On a backdrop, each frame is kept whole (`--whole-frame`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    whole_frame: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    /// Its own speed, or its length in beats at the set's tempo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    beats: Option<f64>,
    /// How many turns of a marked loop its call sends (`--turns`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turns: Option<u32>,
}

/// A set, where it is and whose.
struct Ctx<'a> {
    of: Of,
    paths: &'a Paths,
    f: Folders,
    file: PathBuf,
    set: Set,
}

fn file_of(src: &Path, actor: &str) -> PathBuf {
    src.join("moves").join(format!("{actor}.toml"))
}

fn read(file: &Path, actor: &str) -> Result<Set> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let set: Set =
        toml::from_str(&text).with_context(|| format!("{} is no set of moves", file.display()))?;
    if set.format != FORMAT || set.actor != actor {
        bail!(
            "{} is no set of {actor}'s: its format is {:?} and its actor {:?}",
            file.display(),
            set.format,
            set.actor
        );
    }
    Ok(set)
}

impl<'a> Ctx<'a> {
    /// The set of `of`'s actor. `new` starts one where the file is not
    /// there.
    fn open(of: &Of, paths: &'a Paths, new: bool) -> Result<Self> {
        let (_, f) = folders(&of.game, &of.theme, of.games.as_deref())?;
        let file = file_of(&f.src, &of.actor);
        let set = if file.is_file() {
            read(&file, &of.actor)?
        } else if new {
            if !actor::path(&f.src, &of.actor).is_file() {
                bail!("the theme has no actor {}", of.actor);
            }
            Set {
                format: FORMAT.to_owned(),
                actor: of.actor.clone(),
                ..Set::default()
            }
        } else {
            bail!(
                "{} has no set of moves ({}): gp theme actor moves add {} {} CLIP --actor {} --move NAME --pose POSE starts one",
                of.actor,
                file.display(),
                of.game,
                of.theme,
                of.actor
            );
        };
        Ok(Self {
            of: of.clone(),
            paths,
            f,
            file,
            set,
        })
    }

    fn write(&self) -> Result<()> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.file, toml::to_string(&self.set)?)
            .with_context(|| format!("writing {}", self.file.display()))
    }

    fn draft(&self) -> &str {
        self.set.draft_model.as_deref().unwrap_or(DRAFT)
    }

    /// The model `c`'s final is made on.
    fn last<'c>(&'c self, c: &'c Clip) -> &'c str {
        c.model
            .as_deref()
            .or(self.set.model.as_deref())
            .unwrap_or(FINAL)
    }

    /// What is behind `c` as its flag and value: the clip's own words,
    /// else the set's picture, else the set's words. None leaves it to
    /// the theme.
    fn backdrop(&self, c: &Clip) -> Option<(&'static str, String)> {
        let picture = || {
            let rel = self.set.backdrop_picture.as_ref()?;
            Some((
                "backdrop-picture",
                self.f.src.join(rel).display().to_string(),
            ))
        };
        let words = |b: &String| ("backdrop", b.clone());
        (c.backdrop.as_ref().map(words))
            .or_else(picture)
            .or_else(|| self.set.backdrop.as_ref().map(words))
    }

    /// `gp theme pose clip`'s arguments for `c`, made as `how` says.
    fn argv(&self, c: &Clip, how: &How) -> Vec<String> {
        let mut v = vec![self.of.game.clone(), self.of.theme.clone()];
        let mut flag = |k: &str, x: &str| v.extend([format!("--{k}"), x.to_owned()]);
        flag("actor", &self.of.actor);
        flag("name", &c.name);
        if let Some(p) = &c.pose {
            flag("pose", p);
        }
        if let Some(p) = &c.play {
            flag("play", p);
        }
        if let Some(g) = &self.of.games {
            flag("games", &g.display().to_string());
        }
        let redo = match how {
            How::Move { model, again } => {
                flag("move", &c.driver);
                flag("model", model);
                if let Some(x) = c.crop {
                    flag("move-crop", &x.map(|n| n.to_string()).join(","));
                }
                if let Some((k, b)) = self.backdrop(c) {
                    flag(k, &b);
                }
                if let Some(w) = &c.words {
                    flag("words", w);
                }
                if let Some(n) = c.seconds {
                    flag("seconds", &n.to_string());
                }
                if let Some(n) = c.turns {
                    flag("turns", &n.to_string());
                }
                if let Some(r) = &self.set.ratio {
                    flag("ratio", r);
                }
                *again
            }
            How::Final { model } => {
                flag("model", model);
                true
            }
            How::Video { file, again } => {
                flag("video", &file.display().to_string());
                *again
            }
            How::Task { id, again } => {
                flag("task", id);
                *again
            }
        };
        // How many pictures: the clip's own, else the set's.
        let many = |r: Option<f64>, n: Option<usize>| {
            r.map(|r| ("rate", r.to_string()))
                .or(n.map(|n| ("count", n.to_string())))
        };
        if let Some((k, n)) = many(c.rate, c.count).or(many(self.set.rate, self.set.count)) {
            v.extend([format!("--{k}"), n]);
        }
        // How fast: the clip's beats or speed, else the set's speed, else
        // the video's own. It is always said, so a cut takes no earlier
        // cut's.
        let fast = match (c.beats, c.speed.or(self.set.speed)) {
            (Some(b), _) => ("beats", b),
            (None, x) => ("speed", x.unwrap_or(1.0)),
        };
        v.extend([format!("--{}", fast.0), fast.1.to_string()]);
        if let Some(b) = self.set.bpm {
            v.extend(["--bpm".to_owned(), b.to_string()]);
        }
        if c.looped && !matches!(how, How::Final { .. }) {
            v.push("--loop".to_owned());
            if c.replace && c.pose.is_some() {
                v.push("--replace".to_owned());
            }
        }
        if c.whole_frame {
            v.push("--whole-frame".to_owned());
        } else if let Some(by) = &self.set.lift {
            v.extend(["--lift".to_owned(), by.clone()]);
            if self.set.no_shadow {
                v.push("--no-shadow".to_owned());
            }
            if self.set.strands {
                v.push("--strands".to_owned());
            }
        }
        if redo {
            v.push("--redo".to_owned());
        }
        v
    }
}

/// How a clip of the set is made. `again` is for a clip the owner has
/// approved, which is made again with `--redo`.
enum How {
    /// One paid call the move drives.
    Move { model: String, again: bool },
    /// A draft's kept recipe sent again on its final model.
    Final { model: String },
    /// A video of this clip already paid for, cut.
    Video { file: PathBuf, again: bool },
    /// A call already paid for, taken up.
    Task { id: String, again: bool },
}

/// `gp theme pose clip`'s own reading of its arguments.
#[derive(Parser)]
#[command(no_binary_name = true)]
struct Typed {
    #[command(flatten)]
    a: ClipArgs,
}

fn args(argv: &[String]) -> Result<ClipArgs> {
    Ok(Typed::try_parse_from(argv)
        .map_err(|e| anyhow!("{}", e.to_string().trim_end()))?
        .a)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Made,
    Draft,
    Missing,
    Stale,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Made => "made",
            State::Draft => "draft",
            State::Missing => "missing",
            State::Stale => "stale",
        }
    }
}

/// One call of `make`.
#[derive(Debug, Clone, Serialize)]
struct Step {
    clip: String,
    /// What it does, in words.
    what: String,
    model: String,
    credits: u32,
    /// The call's length in whole seconds, for a call not yet made.
    #[serde(skip_serializing_if = "Option::is_none")]
    seconds: Option<u32>,
    /// About how many pictures it is cut to and their bytes on disk, for
    /// a call not yet made.
    pictures: Option<usize>,
    bytes: Option<u64>,
    /// For a clip that loops: its driver's turns and seam, as its dry run
    /// says them.
    #[serde(skip_serializing_if = "Option::is_none")]
    seam: Option<String>,
    /// `gp theme pose clip`'s arguments.
    argv: Vec<String>,
}

/// A clip of the set as it stands.
#[derive(Serialize)]
struct Row {
    clip: String,
    #[serde(rename = "move")]
    driver: String,
    state: State,
    /// The model it was made on.
    model: Option<String>,
    style: String,
    rights: String,
    /// Its move is not `mine` or `licensed`.
    trial: bool,
    approved: bool,
    /// Its pictures in the theme: how many, their bytes on disk, and how
    /// many a second of the game.
    pictures: Option<usize>,
    bytes: Option<u64>,
    rate: Option<f64>,
    /// The theme plays a cut newer than the approved one, which no
    /// verdict covers yet: that cut's round.
    unjudged: Option<u32>,
    /// Why it is stale.
    why: Vec<String>,
    /// Why it can't be worked out.
    problems: Vec<String>,
    /// What `make --draft` and `make --final` would do for it.
    draft: Option<Step>,
    #[serde(rename = "final")]
    last: Option<Step>,
    /// The sha256 of the move's video now.
    #[serde(skip)]
    sha256: Option<String>,
}

/// The sha256 of the backdrop picture a call of `a` would send now.
fn picture_now(p: &Plan, a: &ClipArgs) -> Option<String> {
    let behind = super::driven::behind_of(a, p, super::run_layers(p).as_ref()).ok()?;
    Some(behind.picture?.0.sha256)
}

/// The call of this clip the ledger has paid for and no candidate was cut
/// from: its video, or its task. Only one made as it would be made now.
fn paid_for(p: &Plan, a: &ClipArgs, from: &Driver, model: &str, again: bool) -> Option<How> {
    let lines = ledger_lines(p);
    let call = format!("clip:{}", p.cell);
    let sent = lines
        .iter()
        .rev()
        .find(|e| e.event == "submitted" && e.call == call)?;
    let id = sent.task.clone()?;
    let r: Recipe = serde_json::from_value(sent.recipe.clone()?).ok()?;
    // The crop a call would send now, the move's performer box by default.
    let (w, h) = VideoCall::driven(model, a.ratio.as_deref(), None, String::new(), 0.0)
        .ok()?
        .size();
    let crop = super::driven::crop_of(a, from, [w, h]).ok()?.0;
    let same = r.model == model
        && r.driven_by
            .as_ref()
            .is_some_and(|d| d.sha256 == from.sha256)
        && p.still.is(&r.still, r.still_drawn.as_deref())
        && r.move_crop == crop
        && r.backdrop_picture.as_ref().map(|b| &b.sha256) == picture_now(p, a).as_ref();
    if !same
        || pose::candidates(&p.run, &p.cell)
            .iter()
            .any(|k| k.task == id)
    {
        return None;
    }
    let of = |event: &str| {
        lines
            .iter()
            .rev()
            .find(|e| e.event == event && e.task.as_deref() == Some(id.as_str()))
    };
    if let Some(file) = of("downloaded").and_then(|d| Some(p.run.join(d.result.as_deref()?)))
        && file.is_file()
    {
        return Some(How::Video { file, again });
    }
    of("ended")
        .is_none_or(|e| e.status.as_deref() == Some("SUCCEEDED"))
        .then_some(How::Task { id, again })
}

impl Ctx<'_> {
    /// What `make` would do for `c`, on its final model (`last`) or the
    /// draft one, with its cost as the clip's own dry run works it out.
    fn step(&self, c: &Clip, r: &Row, last: bool) -> Result<Option<Step>> {
        let model = if last { self.last(c) } else { self.draft() }.to_owned();
        let how = match r.state {
            State::Made => return Ok(None),
            State::Draft if !last => return Ok(None),
            State::Draft => How::Final {
                model: model.clone(),
            },
            State::Missing | State::Stale => How::Move {
                model: model.clone(),
                again: r.approved,
            },
        };
        let mut argv = self.argv(c, &how);
        let a = args(&argv)?;
        let p = plan(&a, self.paths)?;
        let kept = match &how {
            How::Move { .. } => driver::find(self.paths, &c.driver, false)
                .ok()
                .and_then(|from| paid_for(&p, &a, &from, &model, r.approved)),
            _ => None,
        };
        let (mut size, mut seam, mut seconds) = ((None, None), None, None);
        let (what, credits) = match &kept {
            Some(k) => {
                argv = self.argv(c, k);
                let what = match k {
                    How::Task { id, .. } => format!("task {id} taken up, paid for already"),
                    _ => "cut from its video, paid for already".to_owned(),
                };
                (what, 0)
            }
            None => {
                let again = match how {
                    How::Final { .. } => Some(kept_recipe(&p)?),
                    _ => None,
                };
                let s = sending(&a, &p, self.paths, again.as_ref())?;
                if let Some(d) = &s.driven {
                    size = (Some(d.pictures), Some(d.bytes));
                    let said = d.loop_said();
                    seam = (!said.is_empty()).then(|| said.join("; "));
                }
                let credits = s.call.credits;
                seconds = Some(s.call.seconds);
                let what = match (&how, r.approved) {
                    (How::Final { .. }, _) => format!("its draft made final on {model}"),
                    (_, true) => format!("made again on {model} (it is approved)"),
                    _ => format!("made on {model}"),
                };
                (what, credits)
            }
        };
        Ok(Some(Step {
            clip: c.name.clone(),
            what,
            model,
            credits,
            seconds,
            pictures: size.0,
            bytes: size.1,
            seam,
            argv,
        }))
    }

    /// `c` as it stands. `costs` works out what making it costs, which
    /// reads the move's video.
    fn row(&self, c: &Clip, costs: bool) -> Row {
        let mut r = Row {
            clip: c.name.clone(),
            driver: c.driver.clone(),
            state: State::Missing,
            model: None,
            style: String::new(),
            rights: "?".to_owned(),
            trial: false,
            approved: false,
            pictures: None,
            bytes: None,
            rate: None,
            unjudged: None,
            why: Vec::new(),
            problems: Vec::new(),
            draft: None,
            last: None,
            sha256: None,
        };
        let from: Option<Driver> = match driver::find(self.paths, &c.driver, false) {
            Ok(d) => Some(d),
            Err(e) => {
                r.problems.push(format!("{e:#}"));
                None
            }
        };
        if let Some(d) = &from {
            r.style.clone_from(&d.style);
            d.rights().clone_into(&mut r.rights);
            r.trial = !d.released();
            r.sha256 = Some(d.sha256.clone());
        }
        let model = self.last(c).to_owned();
        let (p, a) = match args(&self.argv(
            c,
            &How::Move {
                model,
                again: false,
            },
        ))
        .and_then(|a| Ok((plan(&a, self.paths)?, a)))
        {
            Ok(p) => p,
            Err(e) => {
                r.problems.push(format!("{e:#}"));
                return r;
            }
        };
        // The clip as the run has it: the home's, else the source's.
        let run = [p.run.clone(), pose::source_run(&p.f.src)]
            .into_iter()
            .find(|run| !pose::candidates(run, &p.cell).is_empty());
        let made = run.as_ref().and_then(|run| {
            let all = pose::candidates(run, &p.cell);
            let picked = pose::read(run, &p.cell)
                .map(|x| x.picked)
                .unwrap_or_default();
            r.approved = pose::approved(run, &p.cell);
            all.iter()
                .rfind(|k| k.sha256 == picked)
                .or(all.last())
                .cloned()
        });
        let now = from.as_ref().map(|d| d.sha256.as_str());
        let changed = |was: &str| {
            now.filter(|n| *n != was).map(|n| {
                format!(
                    "the move {}'s video has changed ({} then, {} now)",
                    c.driver,
                    pose::sha12(was),
                    pose::sha12(n)
                )
            })
        };
        let sizes: Vec<u64> = fs::read_dir(p.f.dir.join("art/clips").join(&c.name))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some(e.metadata().ok()?.len()))
            .collect();
        if !sizes.is_empty() {
            (r.pictures, r.bytes) = (Some(sizes.len()), Some(sizes.iter().sum()));
        }
        // The cut the theme's pictures are: the newest with as many. Each
        // keeps "N pictures, T game frames".
        let cut_of = |k: &pose::Candidate| {
            let n: Vec<f64> = (k.settings.get("clip")?.split(' '))
                .filter_map(|w| w.parse().ok())
                .collect();
            (n.len() == 2 && n[1] > 0.0).then(|| (n[0] as usize, n[0] * 60.0 / n[1]))
        };
        let shown = run.as_ref().and_then(|run| {
            pose::candidates(run, &p.cell)
                .into_iter()
                .rev()
                .find(|k| cut_of(k).map(|c| c.0) == r.pictures)
        });
        if let Some(k) = &shown {
            r.rate = cut_of(k).map(|c| (c.1 * 10.0).round() / 10.0);
            let judged = made.as_ref().is_some_and(|m| m.sha256 == k.sha256);
            r.unjudged = (r.approved && !judged).then_some(k.round);
        }
        match &made {
            Some(k) => {
                r.model = Some(k.model.clone());
                r.state = if k.model == self.draft() && self.last(c) != self.draft() {
                    State::Draft
                } else {
                    State::Made
                };
                match (k.settings.get("move"), k.settings.get("move_sha256")) {
                    (Some(m), _) if *m != c.driver => {
                        r.why.push(format!("it was driven by the move {m}"));
                    }
                    (_, was) => r
                        .why
                        .extend(was.or(c.sha256.as_ref()).and_then(|w| changed(w.as_str()))),
                }
                // A clip the move's rig drove is of that rig.
                if let Some(was) = k.settings.get("move_rig_sha256")
                    && let Some(d) = &from
                    && d.rig.as_ref() != Some(was)
                {
                    r.why.push(format!(
                        "the move {}'s rig is not the one that drove it ({} then, {} now)",
                        c.driver,
                        pose::sha12(was),
                        d.rig.as_deref().map_or("none", pose::sha12)
                    ));
                }
                let drawn = k.settings.get("still_drawn").map(String::as_str);
                if let Some(s) = k.references.first()
                    && !p.still.is(s, drawn)
                {
                    r.why.push(format!(
                        "the still {} has changed ({} then, {} now)",
                        p.still.name,
                        pose::sha12(&s.sha256),
                        pose::sha12(&p.still.sent.sha256)
                    ));
                }
                if let Some(was) = k.settings.get("backdrop_picture_sha256")
                    && let Some(now) = picture_now(&p, &a).filter(|n| n != was)
                {
                    r.why.push(format!(
                        "the backdrop picture has changed ({} then, {} now)",
                        pose::sha12(was),
                        pose::sha12(&now)
                    ));
                }
            }
            // Its pictures are in the theme and this machine's run has no
            // record of how they were made.
            None if has_pictures(&p.f.dir, &c.name) => {
                r.state = State::Made;
                r.why.extend(c.sha256.as_deref().and_then(changed));
            }
            None => {}
        }
        if !r.why.is_empty() {
            r.state = State::Stale;
        }
        if costs && from.is_some() {
            for last in [false, true] {
                match self.step(c, &r, last) {
                    Ok(s) if last => r.last = s,
                    Ok(s) => r.draft = s,
                    Err(e) => r.problems.push(format!("{e:#}")),
                }
            }
            r.problems.dedup();
        }
        r
    }

    /// Every clip of his by name: the set's, and those the theme has
    /// that the set does not name.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = (self.set.clips.iter().map(|c| c.name.clone()))
            .chain(self.others())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// The runs a clip's record is looked for in: the home's, then the
    /// source's.
    fn runs(&self) -> [PathBuf; 2] {
        [
            pose::run_dir(&self.paths.home, &self.of.game, &self.of.theme),
            pose::source_run(&self.f.src),
        ]
    }

    fn rows(&self, costs: bool) -> Vec<Row> {
        self.set.clips.iter().map(|c| self.row(c, costs)).collect()
    }

    /// The character's clips the theme has and the set does not name.
    fn others(&self) -> Vec<String> {
        let (raws, _) = actor::read_all(&self.f.src);
        let who = raws
            .iter()
            .find(|a| a.name == self.of.actor)
            .and_then(|a| a.identity.clone())
            .unwrap_or_else(|| self.of.actor.clone());
        let runs = [
            pose::run_dir(&self.paths.home, &self.of.game, &self.of.theme),
            pose::source_run(&self.f.src),
        ];
        let mut out: Vec<String> = fs::read_dir(self.f.dir.join("art/clips"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| !self.set.clips.iter().any(|c| &c.name == n))
            .filter(|n| {
                let cell = format!("clip-{n}");
                match runs.iter().find_map(|run| pose::read(run, &cell)) {
                    Some(r) => r.character == who,
                    None => n.starts_with(&format!("{}-", self.of.actor)),
                }
            })
            .collect();
        out.sort();
        out
    }
}

fn has_pictures(theme: &Path, clip: &str) -> bool {
    fs::read_dir(theme.join("art/clips").join(clip)).is_ok_and(|mut d| d.next().is_some())
}

/// How many of the rows are driven by a move that is not the person's to
/// release with, in a line.
fn trials(rows: &[&Row]) -> Option<String> {
    let n = rows.iter().filter(|r| r.trial).count();
    (n > 0).then(|| {
        format!(
            "{n} of {} clips are driven by a move that is not mine or licensed: for trials",
            rows.len()
        )
    })
}

/// A clip's pictures in a cell: those in the theme, else about what a
/// draft of it would be cut to.
fn pictures(r: &Row) -> String {
    let mb = |b: Option<u64>| b.map_or(String::new(), |b| format!(", {:.1} MB", b as f64 / 1e6));
    match (r.pictures, r.draft.as_ref().and_then(|d| d.pictures)) {
        (Some(n), _) => format!(
            "{n}{}{}",
            r.rate
                .map_or(String::new(), |x| format!(" at {x} a second")),
            mb(r.bytes)
        ),
        (None, Some(n)) => format!("about {n}{}", mb(r.draft.as_ref().and_then(|d| d.bytes))),
        (None, None) => "-".to_owned(),
    }
}

fn price(credits: u32) -> String {
    format!("{credits} credits ({})", dollars(credits))
}

/// Lines of cells as a table, each column as wide as its widest cell.
fn table(lines: &[Vec<String>]) -> String {
    let wide = |k: usize| {
        lines
            .iter()
            .map(|l| l[k].chars().count())
            .max()
            .unwrap_or(0)
    };
    let mut out = String::new();
    for l in lines {
        let cells: Vec<String> = l
            .iter()
            .enumerate()
            .map(|(k, c)| format!("{c:<w$}", w = wide(k)))
            .collect();
        let _ = writeln!(out, "  {}", cells.join("  ").trim_end());
    }
    out
}

fn status(of: &Of, paths: &Paths) -> Result<Outcome> {
    let x = Ctx::open(of, paths, false)?;
    let rows = x.rows(true);
    let others = x.others();
    let count = |s: State| rows.iter().filter(|r| r.state == s).count();
    let mut text = format!(
        "{}'s moves in {}/{}: {} clips, {} made, {} drafts, {} missing, {} stale\n",
        of.actor,
        of.game,
        of.theme,
        rows.len(),
        count(State::Made),
        count(State::Draft),
        count(State::Missing),
        count(State::Stale)
    );
    let cost = |s: &Option<Step>| s.as_ref().map_or("-".to_owned(), |s| price(s.credits));
    let mut lines = vec![
        [
            "clip", "state", "made on", "move", "style", "rights", "pictures", "a draft", "a final",
        ]
        .map(str::to_owned)
        .to_vec(),
    ];
    for r in &rows {
        lines.push(vec![
            r.clip.clone(),
            r.state.word().to_owned(),
            r.model.clone().unwrap_or_else(|| "-".to_owned()),
            r.driver.clone(),
            if r.style.is_empty() { "?" } else { &r.style }.to_owned(),
            r.rights.clone(),
            pictures(r),
            cost(&r.draft),
            cost(&r.last),
        ]);
    }
    // The table, with each clip's reasons under its line.
    for (l, r) in table(&lines)
        .lines()
        .zip([None].into_iter().chain(rows.iter().map(Some)))
    {
        let _ = writeln!(text, "{l}");
        for (word, said) in r.iter().flat_map(|r| {
            let why = r.why.iter().map(|w| ("stale", w));
            why.chain(r.problems.iter().map(|w| ("problem", w)))
        }) {
            let _ = writeln!(text, "      {word}: {said}");
        }
        if let Some(round) = r.and_then(|r| r.unjudged) {
            let _ = writeln!(
                text,
                "      not judged: the theme plays round {round}, a cut newer than the approved one; it waits on the pending page"
            );
        }
    }
    if !others.is_empty() {
        let _ = writeln!(text, "not in the set: {}", others.join(", "));
    }
    let sum = |f: fn(&Row) -> &Option<Step>| -> u32 {
        rows.iter()
            .filter_map(|r| f(r).as_ref())
            .map(|s| s.credits)
            .sum()
    };
    let (drafts, finals) = (sum(|r| &r.draft), sum(|r| &r.last));
    let _ = writeln!(
        text,
        "drafts of all missing and stale: {}\nfinals of all not final: {}",
        price(drafts),
        price(finals)
    );
    let notice = trials(&rows.iter().collect::<Vec<_>>());
    if let Some(n) = &notice {
        let _ = writeln!(text, "{n}");
    }
    Ok(Outcome::ok(
        json!({
            "actor": of.actor, "file": x.file, "clips": rows, "not_in_set": others,
            "draft_model": x.draft(), "drafts_credits": drafts, "drafts_cost": dollars(drafts),
            "finals_credits": finals, "finals_cost": dollars(finals), "notice": notice,
        }),
        text,
    ))
}

fn add(a: &AddArgs, paths: &Paths) -> Result<Outcome> {
    let mut x = Ctx::open(&a.of, paths, true)?;
    let from = driver::find(paths, &a.driver, false)?;
    let old = x.set.clips.iter().position(|c| c.name == a.clip);
    let trimmed = |s: &Option<String>| s.as_deref().map(str::trim).map(str::to_owned);
    let c = Clip {
        name: a.clip.clone(),
        driver: a.driver.clone(),
        // The video the clip was made from, while the move is the same.
        sha256: old
            .map(|k| &x.set.clips[k])
            .filter(|o| o.driver == a.driver)
            .and_then(|o| o.sha256.clone()),
        pose: a.pose.clone(),
        play: a.play.clone(),
        looped: a.looped,
        replace: a.replace,
        crop: a
            .crop
            .as_ref()
            .and_then(|c| <[u32; 4]>::try_from(c.as_slice()).ok()),
        seconds: a.seconds,
        backdrop: trimmed(&a.backdrop),
        words: trimmed(&a.words),
        whole_frame: a.whole_frame,
        model: a.model.clone(),
        rate: a.rate,
        count: a.count,
        speed: a.speed,
        beats: a.beats,
        turns: a.turns,
    };
    // A pose plays one loop, and a sequence the game starts by name is
    // not a pose's.
    if let Some(o) = (x.set.clips.iter()).find(|o| {
        c.looped
            && !c.replace
            && o.looped
            && o.name != c.name
            && c.pose.is_some()
            && o.pose == c.pose
    }) {
        bail!(
            "the set's clip {} loops on the pose {} already, and a pose plays one loop: two are drawn at once. Change {} with this command, take it out with drop, take the loop for this one with --replace, or show {} for a sequence the game starts by name (--play ENTITY.NAME): an actor may have many of those",
            o.name,
            c.pose.as_deref().unwrap_or_default(),
            o.name,
            c.name
        );
    }
    // Held to the theme as the clip's own command holds it: its name, its
    // pose or sequence, its model and its size.
    let model = x.last(&c).to_owned();
    VideoCall::driven(&model, x.set.ratio.as_deref(), None, String::new(), 0.0)?;
    let again = false;
    plan(&args(&x.argv(&c, &How::Move { model, again }))?, paths)?;
    match old {
        Some(k) => x.set.clips[k] = c,
        None => x.set.clips.push(c),
    }
    x.write()?;
    let mut text = format!(
        "{} {} in {}'s set ({}): the move {}, rights {}, style {}\n",
        if old.is_some() { "changed" } else { "put" },
        a.clip,
        a.of.actor,
        x.file.display(),
        from.name,
        from.rights(),
        if from.style.is_empty() {
            "?"
        } else {
            &from.style
        },
    );
    if let Some(n) = from.trial() {
        let _ = writeln!(text, "{n}");
    }
    let _ = writeln!(
        text,
        "next: gp theme actor moves status {} {} --actor {}",
        a.of.game, a.of.theme, a.of.actor
    );
    Ok(Outcome::ok(
        json!({"file": x.file, "clip": a.clip, "move": from.name, "rights": from.rights(),
            "changed": old.is_some(), "clips": x.set.clips.len()}),
        text,
    ))
}

fn drop(of: &Of, clip: &str, paths: &Paths) -> Result<Outcome> {
    let mut x = Ctx::open(of, paths, false)?;
    let Some(k) = x.set.clips.iter().position(|c| c.name == clip) else {
        bail!(
            "{}'s set has no clip {clip}: {}",
            of.actor,
            x.set
                .clips
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    x.set.clips.remove(k);
    x.write()?;
    Ok(Outcome::ok(
        json!({"file": x.file, "dropped": clip, "clips": x.set.clips.len()}),
        format!(
            "took {clip} out of {}'s set ({}); its pictures stay in the theme\n",
            of.actor,
            x.file.display()
        ),
    ))
}

fn joins(of: &Of, only: &[String], over: f64, paths: &Paths) -> Result<Outcome> {
    let x = Ctx::open(of, paths, true)?;
    let mut names: Vec<String> = match only {
        [] => (x.set.clips.iter().map(|c| c.name.clone()))
            .chain(x.others())
            .collect(),
        said => said.to_vec(),
    };
    names.sort();
    names.dedup();
    let runs = [
        pose::run_dir(&paths.home, &of.game, &of.theme),
        pose::source_run(&x.f.src),
    ];
    let clips: Vec<super::joins::Ends> = (names.iter())
        .map(|n| super::joins::ends(&x.f.dir, &runs, n))
        .collect::<Result<_>>()?;
    if clips.len() < 2 {
        bail!("{} has {} clip(s): a join takes two", of.actor, clips.len());
    }
    let all = super::joins::joins(&clips);
    let (json, text) = super::joins::said(&of.actor, &clips, &all, over);
    Ok(Outcome::ok(json, text))
}

fn beside(of: &Of, clip: &str, out: &Path, rounds: u32, paths: &Paths) -> Result<Outcome> {
    let x = Ctx::open(of, paths, true)?;
    let runs = [
        pose::run_dir(&paths.home, &of.game, &of.theme),
        pose::source_run(&x.f.src),
    ];
    let named = x.set.clips.iter().find(|c| c.name == clip);
    let (json, text) = super::beside::watch(
        paths,
        &x.f.dir,
        &runs,
        clip,
        named.map(|c| c.driver.as_str()),
        out,
        rounds,
    )?;
    Ok(Outcome::ok(json, text))
}

fn defaults(of: &Of, said: [(&str, &Option<String>); 12], paths: &Paths) -> Result<Outcome> {
    let mut x = Ctx::open(of, paths, true)?;
    for (k, v) in said {
        let Some(v) = v.as_deref().map(str::trim) else {
            continue;
        };
        let v = Some(v.to_owned()).filter(|v| !v.is_empty());
        match k {
            "model" => x.set.model = v,
            "draft_model" => x.set.draft_model = v,
            "ratio" => x.set.ratio = v,
            "backdrop_picture" => x.set.backdrop_picture = v,
            "lift" => {
                super::lift::By::read(v.as_deref(), None)?;
                x.set.lift = v.filter(|v| v != "none");
            }
            "shadow" => {
                x.set.no_shadow = match v.as_deref() {
                    None => false,
                    Some("none") => true,
                    Some(o) => bail!("--shadow {o}: none, or empty to keep it"),
                }
            }
            "strands" => {
                x.set.strands = match v.as_deref() {
                    None => false,
                    Some("kept") => true,
                    Some(o) => {
                        bail!("--strands {o}: kept, or empty to leave them as the mask has them")
                    }
                }
            }
            // A rate takes the count's place, and a count the rate's.
            "rate" => {
                let n = v.map(|v| v.parse::<f64>().ok().filter(|r| *r > 0.0));
                (x.set.rate, x.set.count) = match n {
                    Some(None) => bail!("--rate: a number above 0, or empty to take it off"),
                    Some(r) => (r, None),
                    None => (None, x.set.count),
                };
            }
            "count" => {
                let n = v.map(|v| v.parse::<usize>().ok().filter(|n| *n > 0));
                (x.set.count, x.set.rate) = match n {
                    Some(None) => bail!("--count: a whole number above 0, or empty to take it off"),
                    Some(n) => (n, None),
                    None => (None, x.set.rate),
                };
            }
            "speed" | "bpm" => {
                let n = match v.map(|v| v.parse::<f64>().ok().filter(|n| *n > 0.0)) {
                    Some(None) => bail!("--{k}: a number above 0, or empty to take it off"),
                    Some(n) => n,
                    None => None,
                };
                if k == "speed" {
                    x.set.speed = n;
                } else {
                    x.set.bpm = n;
                }
            }
            _ => x.set.backdrop = v,
        }
    }
    if let Some(rel) = &x.set.backdrop_picture {
        super::driven::in_source(rel, &x.f.src)?;
    }
    // Both models take the size, as a clip's own call is held to it.
    for m in [x.set.model.as_deref().unwrap_or(FINAL), x.draft()] {
        VideoCall::driven(m, x.set.ratio.as_deref(), None, String::new(), 0.0)?;
    }
    x.write()?;
    let s = &x.set;
    let or = |v: &Option<String>, d: &str| v.clone().unwrap_or_else(|| d.to_owned());
    Ok(Outcome::ok(
        json!({"file": x.file, "model": s.model, "draft_model": s.draft_model,
            "ratio": s.ratio, "backdrop": s.backdrop, "backdrop_picture": s.backdrop_picture,
            "rate": s.rate, "count": s.count, "speed": s.speed, "bpm": s.bpm, "lift": s.lift, "no_shadow": s.no_shadow, "strands": s.strands}),
        format!(
            "{}'s set ({}): final on {}, drafts on {}, size {}, backdrop {}, {}, speed {}, {}, {}\n",
            of.actor,
            x.file.display(),
            or(&s.model, FINAL),
            or(&s.draft_model, DRAFT),
            or(&s.ratio, "the model's own"),
            match &s.backdrop_picture {
                Some(f) => format!("the picture {f}"),
                None => or(&s.backdrop, "the theme's, else his flat ground"),
            },
            match (s.rate, s.count) {
                (Some(r), _) => format!("{r} pictures a second"),
                (_, Some(n)) => format!("{n} pictures a clip"),
                _ => "every frame of a clip's video a picture".to_owned(),
            },
            s.speed.unwrap_or(1.0),
            match s.bpm {
                Some(b) => format!("{b} beats a minute"),
                None => "no tempo".to_owned(),
            },
            match &s.lift {
                Some(by) if s.no_shadow =>
                    format!("the figure lifted from its ground ({by}), the floor's shadow left out"),
                Some(by) => format!("the figure lifted from its ground ({by})"),
                None => "no lift".to_owned(),
            },
        ),
    ))
}

fn make(a: &MakeArgs, paths: &Paths, person: Person) -> Result<Outcome> {
    let mut x = Ctx::open(&a.of, paths, false)?;
    if let Some(n) = a
        .only
        .iter()
        .find(|n| !x.set.clips.iter().any(|c| &c.name == *n))
    {
        bail!("{}'s set has no clip {n} (--only)", a.of.actor);
    }
    let rows = x.rows(true);
    let rows: Vec<&Row> = rows
        .iter()
        .filter(|r| a.only.is_empty() || a.only.contains(&r.clip))
        .collect();
    let step = |r: &Row| if a.last { &r.last } else { &r.draft }.clone();
    // A clip that can't be worked out is not left for the middle of a run.
    if let Some(r) = rows
        .iter()
        .find(|r| !r.problems.is_empty() && step(r).is_none() && r.state != State::Made)
    {
        bail!(
            "{} can't be made: {}\nfix it, or leave it out with --only",
            r.clip,
            r.problems.join("; ")
        );
    }
    let steps: Vec<(Step, Option<String>)> = rows
        .iter()
        .filter_map(|r| Some((step(r)?, r.sha256.clone())))
        .collect();
    let total: u32 = steps.iter().map(|(s, _)| s.credits).sum();
    let on = if a.last { "final" } else { "draft" };
    let mut text = format!(
        "{}'s moves in {}/{}: {} of {} clips to make, as a {on}\n",
        a.of.actor,
        a.of.game,
        a.of.theme,
        steps.len(),
        rows.len()
    );
    let lines: Vec<Vec<String>> = steps
        .iter()
        .map(|(s, _)| vec![s.clip.clone(), s.what.clone(), price(s.credits)])
        .collect();
    text.push_str(&table(&lines));
    for (s, _) in &steps {
        if let Some(seam) = &s.seam {
            let _ = writeln!(text, "{}: {seam}", s.clip);
        }
    }
    let _ = writeln!(text, "total: {}", price(total));
    let notice = trials(&rows);
    if let Some(n) = &notice {
        let _ = writeln!(text, "{n}");
    }
    let mut out = json!({
        "actor": a.of.actor, "steps": steps.iter().map(|s| &s.0).collect::<Vec<_>>(),
        "credits": total, "cost": dollars(total), "notice": notice, "dry_run": a.dry_run,
        // What the person's card says it costs (gp_mcp::asks::cost_of).
        "dollars": f64::from(total) * rw::DOLLARS_PER_CREDIT,
    });
    if a.dry_run || steps.is_empty() {
        text.push_str(if a.dry_run {
            "dry run: no call was made and nothing was written\n"
        } else {
            "nothing to make\n"
        });
        return Ok(Outcome::ok(out, text));
    }
    if total > 0 {
        spend_gate(a.yes, person)?.confirm(&text, &format!("Spend about {}?", price(total)))?;
    }
    let failed = run_steps(
        &mut x, &steps, a.budget, &a.api, paths, person, &mut text, &mut out,
    )?;
    Ok(Outcome {
        json: out,
        text,
        exit: u8::from(failed),
    })
}

/// The calls of `steps` made one after another, each written to the
/// set as it is made, with what was made and what was not said in
/// `text` and `out`. Whether a call failed.
#[allow(clippy::too_many_arguments)]
fn run_steps(
    x: &mut Ctx,
    steps: &[(Step, Option<String>)],
    budget: Option<u32>,
    api: &str,
    paths: &Paths,
    person: Person,
    text: &mut String,
    out: &mut Value,
) -> Result<bool> {
    let (mut made, mut spent, mut stopped) = (Vec::new(), 0, None);
    for (s, sha) in steps {
        if budget.is_some_and(|b| spent + s.credits > b) {
            stopped = Some(format!(
                "budget: {} would take the run to {} credits, past the cap of {}",
                s.clip,
                spent + s.credits,
                budget.unwrap_or_default()
            ));
            break;
        }
        let mut c = args(&s.argv)?;
        (c.yes, c.api) = (true, api.to_owned());
        if let Err(e) = run_as(&c, paths, person) {
            stopped = Some(format!("{}: {e:#}", s.clip));
            break;
        }
        spent += s.credits;
        made.push(s.clip.clone());
        // The set keeps the video each clip was made from.
        if let Some(k) = x.set.clips.iter_mut().find(|k| k.name == s.clip) {
            k.sha256.clone_from(sha);
        }
        x.write()?;
    }
    let left: Vec<&str> = steps[made.len()..]
        .iter()
        .map(|(s, _)| s.clip.as_str())
        .collect();
    let _ = writeln!(
        text,
        "made {} of {}, about {}: {}",
        made.len(),
        steps.len(),
        price(spent),
        if made.is_empty() {
            "none".to_owned()
        } else {
            made.join(", ")
        }
    );
    if let Some(why) = &stopped {
        let _ = writeln!(
            text,
            "stopped: {why}\nnot made: {}\nthe same command goes on from here",
            left.join(", ")
        );
    } else {
        let _ = writeln!(
            text,
            "each waits on the pending page as one clip (gp theme pending {} {}). Nothing is approved: the owner says.",
            x.of.game, x.of.theme
        );
    }
    out["made"] = json!(made);
    out["not_made"] = json!(left);
    out["stopped"] = json!(stopped);
    out["spent_credits"] = json!(spent);
    // Only a call that failed is an error: a budget stops a run as asked.
    let failed = stopped.as_ref().is_some_and(|w| !w.starts_with("budget:"));
    Ok(failed)
}

/// One clip `routine-make` makes.
struct Want {
    /// The routine's move it stands for.
    stands: String,
    clip: Clip,
    /// The library's move its driver is drawn from first, in his build.
    draw: Option<String>,
    /// It is not in the set yet.
    new: bool,
}

/// The lines of a routine's missing clips, a table with its heads, and
/// their whole cost in credits.
fn lacking(rows: &[(&Want, &Row)]) -> (String, u32) {
    let mut lines = vec![
        ["move", "clip", "driven by", "seconds", "what", "cost"]
            .map(str::to_owned)
            .to_vec(),
    ];
    let mut total = 0;
    for (w, r) in rows {
        let (seconds, what, cost) = match &r.last {
            Some(s) => {
                total += s.credits;
                let n = s.seconds.map_or("-".to_owned(), |n| format!("{n} s"));
                (n, s.what.clone(), price(s.credits))
            }
            None if r.state == State::Made => (
                "-".to_owned(),
                "made already, in a cut that keeps no crop, foot and figure for a routine to place it by".to_owned(),
                "-".to_owned(),
            ),
            None => (
                "-".to_owned(),
                format!("can't be made: {}", r.problems.join("; ")),
                "-".to_owned(),
            ),
        };
        lines.push(vec![
            w.stands.clone(),
            w.clip.name.clone(),
            w.clip.driver.clone(),
            seconds,
            what,
            cost,
        ]);
    }
    (table(&lines), total)
}

fn routine_make(a: &RoutineMakeArgs, paths: &Paths, person: Person) -> Result<Outcome> {
    let dry = a.dry_run || !a.yes;
    let mut x = Ctx::open(&a.of, paths, true)?;
    if let Some(by) = &a.lift {
        super::lift::By::read(Some(by), None)?;
        x.set.lift = Some(by.clone()).filter(|v| v != "none");
    }
    x.set.no_shadow |= a.no_shadow;
    x.set.strands |= a.strands;
    let l = super::in_routine::lacks(paths, &x.f.dir, &x.runs(), &x.names(), &a.file)?;
    // His build: the one said, else the one his clips' moves are drawn in.
    let build = match &a.build {
        Some(f) => {
            let text = fs::read_to_string(f)
                .with_context(|| format!("{} is no file here", f.display()))?;
            Some(crate::moves::phrase::Build::read(&text, f)?)
        }
        None => {
            let mut all = Vec::new();
            for d in (x.set.clips.iter().map(|c| &c.driver)).chain(&l.drivers) {
                if let Some(b) = crate::moves::build_of(&l.root, d)
                    && !all.contains(&b)
                {
                    all.push(b);
                }
            }
            if all.len() > 1 {
                bail!(
                    "the moves that drove {}'s clips are drawn in {} builds: --build BUILD.toml says which",
                    a.of.actor,
                    all.len()
                );
            }
            all.pop()
        }
    };
    let mut wants = Vec::new();
    for (m, lib) in &l.moves {
        // A clip the set names for the move already, made or not.
        let named = (x.set.clips.iter()).find(|c| {
            (l.laid.stands_for(&l.root, &c.driver).ok().flatten()).as_deref() == Some(m.as_str())
        });
        if let Some(c) = named {
            wants.push(Want {
                stands: m.clone(),
                clip: c.clone(),
                draw: None,
                new: false,
            });
            continue;
        }
        let name = format!("{}-{m}", a.of.actor);
        if let Some(o) = x.set.clips.iter().find(|c| c.name == name) {
            bail!(
                "{}'s set has a clip {name} that the move {} drives, not the routine's {m}: gp theme actor moves drop takes it out",
                a.of.actor,
                o.driver
            );
        }
        let (driver, draw) = match &build {
            None => (lib.clone(), None),
            Some(b) => match crate::moves::drawn_in(&l.root, lib, b)? {
                Some(d) => (d, None),
                None => (format!("{lib}-{}", a.of.actor), Some(lib.clone())),
            },
        };
        if draw.is_some() && l.root.join(&driver).exists() {
            bail!(
                "the library's move {driver} is not {lib}'s phrase drawn in his build: gp move drop {driver} --yes takes it out, and this command draws it again"
            );
        }
        wants.push(Want {
            stands: m.clone(),
            clip: Clip {
                name,
                driver,
                pose: Some(a.pose.clone()),
                looped: true,
                replace: true,
                model: a.model.clone(),
                backdrop: a.backdrop.as_deref().map(|b| b.trim().to_owned()),
                ..Clip::default()
            },
            draw,
            new: true,
        });
    }
    let mut drawn = Vec::new();
    if !dry {
        // Each move drawn in his build, with no call, and the set written:
        // a later run finds both.
        for w in &mut wants {
            if let (Some(of), Some(b)) = (w.draw.take(), &build) {
                let program = crate::moves::capture::program();
                crate::moves::draw_in(&l.root, &of, &w.clip.driver, b, &program)
                    .with_context(|| format!("drawing {of} in his build as {}", w.clip.driver))?;
                drawn.push(w.clip.driver.clone());
            }
            if w.new {
                x.set.clips.push(w.clip.clone());
            }
        }
        x.write()?;
    }
    // A move yet to be drawn is costed as the plain move it is drawn
    // from: the same phrase, as long.
    let rows: Vec<Row> = (wants.iter())
        .map(|w| {
            let c = match &w.draw {
                Some(of) => Clip {
                    driver: of.clone(),
                    ..w.clip.clone()
                },
                None => w.clip.clone(),
            };
            let mut r = x.row(&c, false);
            if r.problems.is_empty() {
                match x.step(&c, &r, true) {
                    Ok(s) => r.last = s,
                    Err(e) => r.problems.push(format!("{e:#}")),
                }
            }
            r
        })
        .collect();
    let both: Vec<(&Want, &Row)> = wants.iter().zip(&rows).collect();
    let (lines, total) = lacking(&both);
    let mut text = format!(
        "{} lacks a clip for {} of the routine's {} moves ({})\n{lines}",
        a.of.actor,
        wants.len(),
        l.laid.moves.len(),
        a.file.display()
    );
    for w in wants.iter().filter(|w| w.draw.is_some()) {
        let _ = writeln!(
            text,
            "{}: its move {} is drawn first, {} in his build, with no call; its cost is the plain move's",
            w.clip.name,
            w.clip.driver,
            w.draw.as_deref().unwrap_or_default()
        );
    }
    if !drawn.is_empty() {
        let _ = writeln!(
            text,
            "drawn in his build, with no call: {}",
            drawn.join(", ")
        );
    }
    if build.is_none() && wants.iter().any(|w| w.new) {
        let _ = writeln!(
            text,
            "no build is said and his clips' moves are drawn in none: each new clip is driven by the plain figure (--build BUILD.toml draws it in his)"
        );
    }
    let stuck = (rows.iter())
        .filter(|r| r.last.is_none() && r.state != State::Made)
        .count();
    if stuck > 0 {
        let _ = writeln!(
            text,
            "{stuck} can't be made as they stand, and the total leaves them out"
        );
    }
    let _ = writeln!(text, "total: {}", price(total));
    let notice = trials(&rows.iter().collect::<Vec<_>>());
    if let Some(n) = &notice {
        let _ = writeln!(text, "{n}");
    }
    let steps: Vec<(Step, Option<String>)> = rows
        .iter()
        .filter_map(|r| Some((r.last.clone()?, r.sha256.clone())))
        .collect();
    let mut out = json!({
        "actor": a.of.actor, "routine": a.file, "lacks": wants.len(),
        "clips": both.iter().map(|(w, r)| json!({
            "move": w.stands, "clip": w.clip.name, "driven_by": w.clip.driver,
            "drawn_first_from": w.draw, "state": r.state, "problems": r.problems,
            "step": r.last,
        })).collect::<Vec<_>>(),
        "drawn": drawn, "credits": total, "cost": dollars(total), "notice": notice,
        "dry_run": dry,
        // What the person's card says it costs (gp_mcp::asks::cost_of).
        "dollars": f64::from(total) * rw::DOLLARS_PER_CREDIT,
    });
    if dry || steps.is_empty() {
        text.push_str(if dry {
            "dry run: no call was made and nothing was written; --yes makes them\n"
        } else {
            "nothing to make\n"
        });
        return Ok(Outcome::ok(out, text));
    }
    // A clip that can't be worked out is not left for the middle of a run.
    if let Some((w, r)) = both
        .iter()
        .find(|(_, r)| r.last.is_none() && r.state != State::Made)
    {
        bail!("{} can't be made: {}", w.clip.name, r.problems.join("; "));
    }
    if total > 0 {
        spend_gate(a.yes, person)?.confirm(&text, &format!("Spend about {}?", price(total)))?;
    }
    let failed = run_steps(
        &mut x, &steps, a.budget, &a.api, paths, person, &mut text, &mut out,
    )?;
    Ok(Outcome {
        json: out,
        text,
        exit: u8::from(failed),
    })
}

/// The video the run keeps of the call `task`, by the ledger's
/// `downloaded` line.
fn video_of(p: &Plan, task: &str) -> Option<PathBuf> {
    let line = ledger_lines(p)
        .into_iter()
        .rev()
        .find(|e| e.event == "downloaded" && e.task.as_deref() == Some(task))?;
    Some(p.run.join(line.result?)).filter(|f| f.is_file())
}

fn recut(a: &RecutArgs, paths: &Paths) -> Result<Outcome> {
    let mut x = Ctx::open(&a.of, paths, false)?;
    if let Some(n) = a
        .only
        .iter()
        .find(|n| !x.set.clips.iter().any(|c| &c.name == *n))
    {
        bail!("{}'s set has no clip {n} (--only)", a.of.actor);
    }
    // --rate is this run's, for every clip: the set's file is left.
    if a.rate.is_some() {
        (x.set.rate, x.set.count) = (a.rate, None);
        for c in &mut x.set.clips {
            (c.rate, c.count) = (None, None);
        }
    }
    // --speed or --beats is the clips' own from here on: the set keeps
    // it for each clip cut.
    if a.beats.is_some() && x.set.bpm.is_none() {
        bail!(
            "--beats: the set has no tempo: gp theme actor moves defaults {} {} --actor {} --bpm N",
            a.of.game,
            a.of.theme,
            a.of.actor
        );
    }
    if a.speed.is_some() || a.beats.is_some() {
        for c in &mut x.set.clips {
            if a.only.is_empty() || a.only.contains(&c.name) {
                (c.speed, c.beats) = (a.speed, a.beats);
            }
        }
    }
    let mut text = format!(
        "{}'s moves in {}/{} cut again from their videos: no call, 0 credits\n",
        a.of.actor, a.of.game, a.of.theme
    );
    let (mut lines, mut cut, mut left) = (Vec::new(), Vec::new(), Vec::new());
    for c in &x.set.clips {
        if !a.only.is_empty() && !a.only.contains(&c.name) {
            continue;
        }
        let r = x.row(c, false);
        // The video of the clip as it stands: its picked candidate's.
        let found = args(&x.argv(
            c,
            &How::Move {
                model: x.last(c).to_owned(),
                again: false,
            },
        ))
        .and_then(|a| plan(&a, paths))
        .ok()
        .and_then(|p| {
            let all = pose::candidates(&p.run, &p.cell);
            let picked = pose::read(&p.run, &p.cell)
                .map(|x| x.picked)
                .unwrap_or_default();
            let k = all.iter().rfind(|k| k.sha256 == picked).or(all.last())?;
            video_of(&p, &k.task)
        });
        let Some(file) = found else {
            lines.push(vec![
                c.name.clone(),
                "not cut: the run keeps no video of it".to_owned(),
            ]);
            left.push(c.name.clone());
            continue;
        };
        let mut k = args(&x.argv(
            c,
            &How::Video {
                file,
                again: r.approved,
            },
        ))?;
        k.dry_run = a.dry_run;
        let v = run_as(&k, paths, Person::here())
            .with_context(|| format!("cutting {} again", c.name))?
            .json;
        lines.push(vec![
            c.name.clone(),
            format!(
                "{} pictures, {:.1} MB as PNG, {}{}",
                v["pictures"],
                v["bytes"].as_f64().unwrap_or(0.0) / 1e6,
                v["length"].as_str().unwrap_or_default(),
                if r.approved {
                    "; the approval is of its earlier cut, and this one is not judged"
                } else {
                    ""
                }
            ),
        ]);
        cut.push(
            json!({"clip": c.name, "pictures": v["pictures"], "bytes": v["bytes"],
            "seconds": v["seconds"], "speed": v["speed"], "beats": v["beats"],
            "skipped": v["skipped"], "approved": r.approved}),
        );
    }
    let kept = (a.speed.is_some() || a.beats.is_some()) && !a.dry_run && !cut.is_empty();
    if kept {
        // Only the clips that were cut keep it.
        let was = read(&x.file, &a.of.actor)?;
        for (c, old) in x.set.clips.iter_mut().zip(&was.clips) {
            if left.contains(&c.name) {
                (c.speed, c.beats) = (old.speed, old.beats);
            }
        }
        if a.rate.is_some() {
            // --rate is this run's alone.
            (x.set.rate, x.set.count) = (was.rate, was.count);
            for (c, old) in x.set.clips.iter_mut().zip(&was.clips) {
                (c.rate, c.count) = (old.rate, old.count);
            }
        }
        x.write()?;
    }
    text.push_str(&table(&lines));
    if kept {
        let _ = writeln!(
            text,
            "the set keeps {} for each clip cut ({})",
            match (a.beats, a.speed) {
                (Some(b), _) => format!("{b} beats"),
                (None, x) => format!("speed {}", x.unwrap_or(1.0)),
            },
            x.file.display()
        );
    }
    text.push_str(if a.dry_run {
        "dry run: nothing was written\n"
    } else {
        "the theme plays each new cut now, and each waits on the pending page as one clip. An approved clip's approval stays on its earlier cut until the owner judges the new one.\n"
    });
    Ok(Outcome::ok(
        json!({"actor": a.of.actor, "cut": cut, "not_cut": left, "credits": 0,
            "dry_run": a.dry_run}),
        text,
    ))
}

/// `gp theme actor check`'s line for each character of the theme with a
/// set: how many of its clips are made and how many stale.
pub(crate) fn summaries(
    paths: &Paths,
    game: &str,
    theme: &str,
    games: Option<&Path>,
) -> Vec<Value> {
    let Ok((_, f)) = folders(game, theme, games) else {
        return Vec::new();
    };
    let mut names: Vec<String> = fs::read_dir(f.src.join("moves"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".toml")?.to_owned()))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|actor| {
            let of = Of {
                game: game.to_owned(),
                theme: theme.to_owned(),
                actor: actor.clone(),
                games: games.map(Path::to_path_buf),
            };
            match Ctx::open(&of, paths, false) {
                Ok(x) => {
                    let rows = x.rows(false);
                    let count = |s: &[State]| rows.iter().filter(|r| s.contains(&r.state)).count();
                    let (made, stale) =
                        (count(&[State::Made, State::Draft]), count(&[State::Stale]));
                    json!({"actor": actor, "clips": rows.len(), "made": made, "stale": stale,
                        "said": format!("{actor}: {made} of {} made, {stale} stale", rows.len())})
                }
                Err(e) => json!({"actor": actor, "said": format!("{actor}: {e:#}")}),
            }
        })
        .collect()
}

pub fn run(cmd: &SetCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        SetCmd::Status(of) => status(of, paths),
        SetCmd::Joins { of, only, over } => joins(of, only, *over, paths),
        SetCmd::Beside {
            of,
            clip,
            out,
            rounds,
        } => beside(of, clip, out, *rounds, paths),
        SetCmd::Routine {
            of,
            file,
            who,
            tall,
            from,
            seconds,
            out,
        } => {
            if let Some(o) = out {
                crate::moves::outside_git(o, "a routine's video")?;
            }
            let x = Ctx::open(of, paths, true)?;
            let (names, runs) = (x.names(), x.runs());
            let (json, text) = super::in_routine::watch(
                paths,
                &x.f.dir,
                &runs,
                &of.actor,
                &names,
                &super::in_routine::Watch {
                    file,
                    out: out.as_deref(),
                    who: who.saturating_sub(1),
                    tall: *tall,
                    from: *from,
                    seconds: *seconds,
                },
            )?;
            Ok(Outcome::ok(json, text))
        }
        SetCmd::Add(a) => add(a, paths),
        SetCmd::Drop { of, clip } => drop(of, clip, paths),
        SetCmd::Defaults {
            of,
            model,
            draft_model,
            ratio,
            backdrop,
            backdrop_picture,
            rate,
            count,
            speed,
            bpm,
            lift,
            shadow,
            strands,
        } => defaults(
            of,
            [
                ("model", model),
                ("draft_model", draft_model),
                ("ratio", ratio),
                ("backdrop", backdrop),
                ("backdrop_picture", backdrop_picture),
                ("rate", rate),
                ("count", count),
                ("speed", speed),
                ("bpm", bpm),
                ("lift", lift),
                ("shadow", shadow),
                ("strands", strands),
            ],
            paths,
        ),
        SetCmd::Recut(a) => recut(a, paths),
        SetCmd::Make(a) => make(a, paths, Person::here()),
        SetCmd::RoutineMake(a) => routine_make(a, paths, Person::here()),
    }
}
