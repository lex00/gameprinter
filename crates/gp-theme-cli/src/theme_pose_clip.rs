//! `gp theme pose clip`: a pose of an actor drawn as a clip, its pictures
//! taken from a video (GitHub issue 379).
//!
//! 1. The video is a file (`--video`), a folder of PNG frames
//!    (`--frames-dir`), or made: `--words` sends one Runway image-to-video
//!    call that starts from the pose's still on the character's ground with
//!    a locked camera. Its prompt is composed from the theme's prompt
//!    layers, as the character's stills are
//!    ([`gp_mcp::layers::compose_clip`]), and its ground is the one the
//!    character keeps, else the one farthest from the figure's hues
//!    ([`gp_mcp::layers::ground_fits`]). That call is paid for, so it has a
//!    dry run and takes a yes, as `gp theme pose make` does. `--task` takes
//!    up a call already paid for. The call's recipe ([`Recipe`]) is kept on
//!    its line in the run's ledger and with the clip's candidate, and
//!    `--redo` alone sends it again unchanged. `--move` makes the video
//!    another way: one Runway video-to-video call that puts the character
//!    of the still in place of the performer of a move's video
//!    ([`crate::moves::driver`]; docs/moves.md, "Driving a clip").
//! 2. Frames are picked and cut as one ([`crate::theme_clip`]): one crop
//!    box, one scale and one foot point, the still's own foot.
//! 3. The pictures go into `theme/art/clips/CLIP`, and the clip's timing on
//!    the theme's records: a version 2 actor's `[[pose.timed]]` entries, or
//!    a behaviour record for a pose sequence the game starts by name or for
//!    a board's sprite. art.txt is built from them.
//! 4. The clip, one animated picture, is a candidate of the cell
//!    `clip-CLIP` in the theme's run and proposed there, so it waits on the
//!    pending page as one thing. Nothing is approved and nothing committed.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use clap::{ArgGroup, Args};
use gp_evidence::Paths;
use gp_mcp::layers::{self, GroundFit, LayerVersion, PoseLayers};
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use gp_theme_records::actor::{self, Actor, Shown};
use gp_theme_records::behaviour::{self, Behaviour};
use gp_theme_records::build::Stream;
use gp_theme_records::shown;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_build::{self, Folders, Loaded};
use crate::theme_clip::{self as clip, Frames, Many, Placing};
use crate::theme_generate::{Entry, Ledger, Person, dollars};
use crate::theme_runway::{self as rw, Client, VideoCall};

mod beside;
mod driven;
mod in_routine;
mod joins;
pub(crate) mod lift;
pub(crate) mod set;
mod sized;
use driven::Driven;

/// How long a clip that stays on its last picture shows it: ten minutes.
const STAY: u64 = 36_000;
#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("shows").required(true).args(["pose", "play", "sprite"])))]
#[command(group(ArgGroup::new("from_what").args(["video", "frames_dir", "words", "task"])))]
pub struct ClipArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: GAME/themes/THEME and its source GAME/themes/THEME-src.
    pub theme: String,
    /// The actor the clip is of (its record in THEME-src/actors).
    #[arg(long)]
    pub actor: String,
    /// The pose the clip is shown for, of a version 2 actor: a pose its
    /// body has in the game's data layer.
    #[arg(long, value_name = "NAME")]
    pub pose: Option<String>,
    /// The pose sequence the clip is shown for, one the game's code starts
    /// by name (the model's plays), as ENTITY.NAME.
    #[arg(long, value_name = "ENTITY.NAME")]
    pub play: Option<String>,
    /// The board's sprite the clip is shown for, of a version 1 actor.
    #[arg(long, value_name = "SPRITE")]
    pub sprite: Option<String>,
    /// The clip's name (default: the actor's and what it is shown for).
    #[arg(long)]
    pub name: Option<String>,
    /// The still the clip's size and foot point come from: a pose of the
    /// actor, or a picture art.txt has a pic line for. Default: the pose or
    /// sprite itself, else the actor's first pose with a picture.
    #[arg(long, value_name = "POSE|PICTURE")]
    pub still: Option<String>,
    /// A video file. ffmpeg reads it.
    #[arg(long, value_name = "FILE")]
    pub video: Option<PathBuf>,
    /// The video's frames as PNGs in a folder, by the number in each name
    /// and then by the name (9.png is before 10.png).
    #[arg(long, value_name = "DIR")]
    pub frames_dir: Option<PathBuf>,
    /// With --frames-dir: its frames a second.
    #[arg(long, value_name = "N", default_value_t = 24.0)]
    pub fps: f64,
    /// Make the video with one paid Runway call from the still: what the
    /// actor does, in a sentence or two. gp adds the flat background, the
    /// locked camera and that the character stays as he is drawn. With
    /// --move: more words for the prompt, if any.
    #[arg(long, value_name = "TEXT")]
    pub words: Option<String>,
    /// Make the video with one paid Runway call that a move of the
    /// library drives (gp move): the character of the still does what the
    /// move's performer does, with the same timing.
    #[arg(long = "move", value_name = "NAME", conflicts_with_all = ["video", "frames_dir", "task"])]
    pub driver: Option<String>,
    /// With --move: the part of the move's video that is sent, in the
    /// video's own pixels, or `none` for the whole frame. Default: the
    /// move's performer box (gp move measure), grown to the call's shape,
    /// else the whole frame.
    #[arg(long, value_name = "X,Y,W,H|none", requires = "driver")]
    pub move_crop: Option<String>,
    /// With --move: drive from the move's own video though it has a
    /// rig, a plain render of it (gp move rig), which drives by default.
    #[arg(long, requires = "driver")]
    pub raw: bool,
    /// For a clip a move drives that loops: the seconds a video model
    /// takes to settle. A marked loop is played enough turns that a whole
    /// one lies after them, and the cut looks for the loop after them.
    #[arg(long, value_name = "SECONDS", default_value_t = crate::moves::measure::SETTLE)]
    pub settle: f64,
    /// For a clip a phrase's move drives that loops: cut it where its
    /// seam is smallest, wherever in the phrase that is, as a loop of a
    /// video's is. Default: a whole turn from the phrase's first beat.
    #[arg(long, requires = "driver")]
    pub smallest_seam: bool,
    /// With --move and --loop, for a move that is a marked loop (gp move
    /// trim --loop): how many whole turns of it the call sends. Default:
    /// two, more for a turn shorter than the call's least length or the
    /// settle time, and one when two are longer than the model's longest
    /// call. The call's seconds follow.
    #[arg(long, value_name = "N", requires = "driver")]
    pub turns: Option<u32>,
    /// With --move: what is behind the character, in words, in place of
    /// the flat ground. Nothing is then cut away from behind the figure:
    /// each picture is the box of the frame that holds him, sized by him.
    #[arg(long, value_name = "WORDS", requires = "driver")]
    pub backdrop: Option<String>,
    /// With --move: a picture of what is behind the character, in place
    /// of words. It is sent as the call's second reference, and the
    /// setting is that picture in every frame. Nothing is cut away from
    /// behind the figure.
    #[arg(
        long,
        value_name = "FILE",
        requires = "driver",
        conflicts_with = "backdrop"
    )]
    pub backdrop_picture: Option<PathBuf>,
    /// For a clip on a backdrop: keep each frame whole and draw the
    /// frame as tall as the still, whatever size the figure is in it.
    /// Default: the figure is found in the frames and drawn as tall as
    /// the still, its feet on the still's foot line, and each picture is
    /// the box of the frame that holds it through the clip.
    #[arg(long)]
    pub whole_frame: bool,
    /// Lift the figure from its ground by its shape, for a clip made on
    /// a plain studio ground that is laid over a room: `auto` (a Mac's
    /// own subject lifting), `vision` (the same), `birefnet` (BiRefNet's
    /// matting model, run by uv) or `none`. The ground goes clear, its
    /// colour is taken out of the figure's edge, and the shadow on the
    /// floor stays as its own darkening. Default: what the clip's earlier cut of this
    /// video kept, else none.
    #[arg(long, value_name = "BY", conflicts_with = "whole_frame")]
    pub lift: Option<String>,
    /// With a lift: leave the floor's shadow out of the pictures, for a
    /// game that draws its own under each character. A later cut of the
    /// same video leaves it out too.
    #[arg(long)]
    pub no_shadow: bool,
    /// With a lift: keep the fine light strands that reach past the
    /// figure's solid edge, as whiskers do. A mask keeps one in some
    /// frames and drops it in the next; this keeps each thin line that
    /// is lighter than what is on both sides of it and runs out from
    /// the figure, in every frame alike. A later cut of the same video
    /// keeps them too.
    #[arg(long)]
    pub strands: bool,
    /// Lift the figure by masks made elsewhere: one PNG for each frame
    /// of the video, in the order of their names, white the figure, as
    /// RGB or RGBA.
    #[arg(long, value_name = "DIR", conflicts_with_all = ["lift", "whole_frame"])]
    pub lift_masks: Option<PathBuf>,
    /// With --pose and --loop: take the loop the pose plays already off
    /// it, for this one. A pose plays one loop.
    #[arg(long, requires = "pose")]
    pub replace: bool,
    /// Take up a call already paid for by its task (the run's ledger has
    /// it), with no new one.
    #[arg(long, value_name = "ID")]
    pub task: Option<String>,
    /// With --words: the model. Default gen4_turbo, and with --loop
    /// kling3.0_standard, which takes the still as its last frame too.
    /// With --move: kling_4 (the default) or kling_4_flash. With --redo
    /// alone, for a clip a move drives: the kept recipe sent on this
    /// model, a draft made on kling_4_flash made final on kling_4.
    #[arg(long, value_parser = rw::VIDEO_IDS)]
    pub model: Option<String>,
    /// With --words: the video's length (default: the model's shortest).
    /// With --move: default the move's length in whole seconds, and a
    /// longer move is cut to it. A marked loop driving a clip that loops
    /// is sent in whole turns and takes its length from them (--turns).
    #[arg(long, value_name = "N")]
    pub seconds: Option<u32>,
    /// With --words: the video's size, W:H (default: a square; with
    /// --move 720:1280).
    #[arg(long, value_name = "W:H")]
    pub ratio: Option<String>,
    /// With --words: the seed, for a model that takes one (default: a new
    /// one, kept with the clip).
    #[arg(long, value_name = "N")]
    pub seed: Option<u64>,
    /// How many pictures (default: for a video a call made, 24 a second
    /// of it, and every frame of one a move drives; 12 for frames given
    /// with --frames-dir or --video).
    #[arg(long, value_name = "N", conflicts_with = "rate")]
    pub count: Option<usize>,
    /// How many pictures a second of the video, in place of --count.
    #[arg(long, value_name = "N")]
    pub rate: Option<f64>,
    /// Where in the video the clip starts, in seconds.
    #[arg(long, value_name = "SECONDS")]
    pub start: Option<f64>,
    /// Where it ends.
    #[arg(long, value_name = "SECONDS")]
    pub end: Option<f64>,
    /// With --loop: the clip's first picture is the one at this time of
    /// the video, between --start and --end, and the pictures before it
    /// follow the last. A loop is a circle: it may start anywhere in it.
    #[arg(long, value_name = "SECONDS", requires = "looped")]
    pub first: Option<f64>,
    /// The clip goes round and round: its last picture runs on into its
    /// first. With no --end it ends where the video is most like its start,
    /// and the first frame come again is left out.
    #[arg(long = "loop")]
    pub looped: bool,
    /// The clip stays on its last picture (default: the pose's own picture
    /// shows when it is over).
    #[arg(long, conflicts_with = "looped")]
    pub stay: bool,
    /// Game frames each picture is held (default: the video's own speed, at
    /// 60 game frames a second).
    #[arg(long, value_name = "N")]
    pub hold: Option<u64>,
    /// How fast the clip plays against its video: at 1.6 each picture is
    /// held 1.6 times shorter and the clip is that much shorter in game
    /// frames. The pictures are the same; where one would be held under a
    /// game frame, pictures are skipped evenly. Default: the speed the
    /// clip's earlier cut of this video kept, else 1.
    #[arg(long, value_name = "N", conflicts_with_all = ["hold", "beats"])]
    pub speed: Option<f64>,
    /// The clip's length in beats at --bpm, in place of a speed: the
    /// speed is the one that makes it that long.
    #[arg(long, value_name = "N", conflicts_with = "hold")]
    pub beats: Option<f64>,
    /// The tempo the clip plays to, in beats a minute: its length is
    /// said in beats too, and --beats is counted at it.
    #[arg(long, value_name = "N")]
    pub bpm: Option<f64>,
    /// The background's colour (RRGGBB, #RRGGBB; default: the commonest at
    /// the frame's edge, or the frames' own clear pixels).
    #[arg(long, value_name = "COLOUR")]
    pub key: Option<String>,
    /// With --words: the ground, the flat colour the video's background
    /// is: magenta, green, blue, cyan or yellow. Default: the one the
    /// character keeps, else the one the theme prefers when the figure
    /// keeps clear of its hue, else the one farthest from the figure's
    /// hues, its outline counted. A ground named here is kept for the
    /// character when the clip is made, for his later clips and stills.
    #[arg(long, value_name = "NAME")]
    pub ground: Option<String>,
    /// How near the background's colour a pixel is cleared, the distance in
    /// RGB.
    #[arg(long, value_name = "N", default_value_t = crate::theme_ops::KEY_NEAR)]
    pub near: u32,
    /// The figure's height in game pixels in the clip's first picture
    /// (default: the still's).
    #[arg(long, value_name = "N")]
    pub height: Option<f64>,
    /// Write what the dry run made to this file: the frame a paid call
    /// would start from, or the clip as an animated PNG.
    #[arg(long, value_name = "FILE")]
    pub preview: Option<PathBuf>,
    /// The owner said to make this approved clip again. With no --video,
    /// --frames-dir, --words, --move or --task: send the clip's kept
    /// recipe again unchanged, one paid call (its dry run prints the
    /// recipe).
    #[arg(long)]
    pub redo: bool,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// The service's address.
    #[arg(long, default_value = rw::API, hide = true)]
    pub api: String,
    /// With --words or --move, print the model, the length, the size, the
    /// prompt and the cost and make no call; with a video, say what would
    /// be written.
    /// Writes nothing but --preview.
    #[arg(long)]
    pub dry_run: bool,
    /// Yes to the cost.
    #[arg(long)]
    pub yes: bool,
}

/// What the clip is shown for.
#[derive(Debug, Clone, PartialEq)]
enum Shows {
    Pose(String),
    Play { entity: String, name: String },
    Sprite(String),
}

/// The still: its picture, where the theme draws it, and what it is.
struct Still {
    name: String,
    img: Rgba,
    /// The picture's top left from the body's, in game pixels.
    at: [i64; 2],
    /// The approved candidate it was fitted from, larger, when the run has
    /// it.
    approved: Option<PathBuf>,
    /// What a recipe says of it: its pose's cell and picked candidate when
    /// approved, else the theme's picture file, by the sha256 of its bytes.
    sent: pose::SentRef,
    /// The theme's picture of it, by the sha256 of its file: the figure as
    /// the theme draws it, the same before and after its pose is approved.
    drawn: String,
    /// That file.
    file: PathBuf,
    /// That file's size in bytes.
    bytes: u64,
    /// The theme's pictures the run's kept recipes say drew the approved
    /// candidate, each by the sha256 of its file: the same figure as the
    /// theme had it before, in another format say.
    drew: Vec<String>,
}

impl Still {
    /// Whether this is the figure a call sent as `was`, whose picture in
    /// the theme was `drawn` then. A still found as the theme's picture
    /// before its pose was approved and as the approved candidate after
    /// is one figure: the theme's picture of it tells. A recipe kept
    /// before `drawn` was has it only where the theme's picture was sent.
    ///
    /// An approved still is its approved candidate, which the run keeps
    /// as it was made, and the theme's file is only how the theme draws
    /// it: written again in another format (`gp theme build --convert`)
    /// it is another file of the same figure. So a picture of the theme
    /// that a kept recipe of the run says drew the approved candidate
    /// (`drew`) is the figure too.
    fn is(&self, was: &pose::SentRef, drawn: Option<&str>) -> bool {
        let drawn = drawn.or((was.from == "outside").then_some(was.sha256.as_str()));
        was.sha256 == self.sent.sha256
            || drawn.is_some_and(|d| d == self.drawn || self.drew.iter().any(|x| x == d))
    }

    /// Whether a kept recipe's call sent a picture of the theme that the
    /// theme no longer has, while the run has the still's approved
    /// candidate: its sha256 when so. The call is then made from the
    /// approved candidate, never from the theme's copy of it, which may
    /// be lossy.
    fn remade<'a>(&self, again: Option<&'a Recipe>) -> Option<&'a str> {
        again
            .filter(|r| r.still.from == "outside" && r.still.sha256 != self.drawn)
            .filter(|_| self.approved.is_some())
            .map(|r| r.still.sha256.as_str())
    }

    /// This still as a kept recipe names it: as it was sent then, or as
    /// it is sent now where the picture sent then is gone.
    fn as_sent(&self, again: Option<&Recipe>) -> pose::SentRef {
        match again {
            Some(r) if self.remade(again).is_none() => r.still.clone(),
            _ => self.sent.clone(),
        }
    }

    /// Refuses a kept recipe whose still is another figure now. `with` is
    /// the flag a new clip is made with.
    fn held(&self, r: &Recipe, with: &str) -> Result<()> {
        if !self.is(&r.still, r.still_drawn.as_deref()) {
            bail!(
                "the still {} is not the picture the clip was made from ({} then, {} now), so its recipe can't be sent unchanged: make a new clip with {with}",
                self.name,
                pose::sha12(&r.still.sha256),
                pose::sha12(&self.sent.sha256)
            );
        }
        Ok(())
    }
}

/// All a clip is written with, found before anything is paid or written.
struct Plan {
    f: Folders,
    loaded: Loaded,
    raw: Actor,
    shows: Shows,
    /// The clip's name, its folder under theme/art/clips.
    name: String,
    /// Its cell in the run.
    cell: String,
    run: PathBuf,
    still: Still,
    pixels: u32,
    /// What the person should know of how it will play.
    notes: Vec<String>,
}

fn sha_of(bytes: &[u8]) -> String {
    gp_theme::format::sha256_hex(bytes)
}

/// The game's folder and the theme's, of a games checkout or a copy.
fn folders(game: &str, theme: &str, games: Option<&Path>) -> Result<(PathBuf, Folders)> {
    let games = gp_cli_kit::games::games_of(games, game).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(games)
        )
    })?;
    let game_dir = games.join(game);
    let dir = game_dir.join("themes").join(theme).join("theme");
    if !dir.is_dir() {
        bail!("{} is not there", dir.display());
    }
    let f = theme_build::folders_of(&dir).ok_or_else(|| {
        anyhow!(
            "{} has no source folder {theme}-src beside it, where its actors are",
            dir.display()
        )
    })?;
    Ok((game_dir, f))
}

fn plan(a: &ClipArgs, paths: &Paths) -> Result<Plan> {
    let (game_dir, f) = folders(&a.game, &a.theme, a.games.as_deref())?;
    let loaded = theme_build::load(&f.src)?;
    let (raws, _) = actor::read_all(&f.src);
    let raw = raws
        .iter()
        .find(|x| x.name == a.actor)
        .cloned()
        .ok_or_else(|| {
            anyhow!(
                "the theme has no actor {}: {}",
                a.actor,
                raws.iter()
                    .map(|x| x.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    let mut notes = Vec::new();
    let shows = match (&a.pose, &a.play, &a.sprite) {
        (Some(p), ..) => {
            pose_there(&loaded, &raw, p, a.looped, &mut notes)?;
            Shows::Pose(p.clone())
        }
        (_, Some(p), _) => {
            let (entity, name) = p
                .split_once('.')
                .ok_or_else(|| anyhow!("--play {p}: ENTITY.NAME, as the model's plays has it"))?;
            play_there(&game_dir, entity, name)?;
            Shows::Play {
                entity: entity.to_owned(),
                name: name.to_owned(),
            }
        }
        (_, _, Some(s)) => {
            if raw.version() > 1 {
                bail!(
                    "actor {} names nothing of the board's: say its pose with --pose, or a sequence of the game's with --play",
                    raw.name
                );
            }
            if !a.looped {
                notes.push(
                    "a clip on a sprite starts over each time the body comes to show that sprite"
                        .to_owned(),
                );
            }
            Shows::Sprite(s.clone())
        }
        _ => bail!("say what the clip is shown for: --pose, --play or --sprite"),
    };
    let of = match &shows {
        Shows::Pose(p) => p.clone(),
        Shows::Play { name, .. } => name.clone(),
        Shows::Sprite(s) => s.replace('@', "-"),
    };
    let name = a
        .name
        .clone()
        .unwrap_or_else(|| format!("{}-{of}", raw.name));
    if !actor::name_ok(&name) {
        bail!("{name:?} can't name a clip: lower-case letters, digits, `-` and `_` (--name)");
    }
    let run = pose::run_dir(&paths.home, &a.game, &a.theme);
    let pixels = crate::theme_generate::theme_scale(Some(&f.root));
    let still = still_of(a, &f, &raw, &shows, &run, pixels)?;
    // A record that is there by the clip's name is a clip's, or it is left.
    if !matches!(shows, Shows::Pose(_))
        && let Some(b) = loaded.behaviours.iter().find(|b| b.name == name)
        && !b.frames.iter().all(|x| in_folder(&x.art, &name))
    {
        bail!(
            "the theme has a behaviour {name} that is no clip of this command's: give another --name"
        );
    }
    Ok(Plan {
        pixels,
        cell: format!("clip-{name}"),
        f,
        loaded,
        raw,
        shows,
        name,
        run,
        still,
        notes,
    })
}

/// Whether the picture file `art` is one of clip `name`'s.
fn in_folder(art: &str, name: &str) -> bool {
    art.strip_prefix("art/clips/")
        .and_then(|r| r.strip_prefix(name))
        .is_some_and(|r| r.starts_with('/'))
}

/// Holds a version 2 actor's pose to the game's data layer.
fn pose_there(
    l: &Loaded,
    raw: &Actor,
    p: &str,
    looped: bool,
    notes: &mut Vec<String>,
) -> Result<()> {
    let (Some(body), Some(data)) = (&raw.body, &l.data) else {
        bail!(
            "actor {} has no body in a data layer (it is a version 1 record), so it has no poses by name: use --play or --sprite",
            raw.name
        );
    };
    let poses = data
        .bodies
        .iter()
        .find(|b| &b.name == body)
        .map(|b| b.poses.as_slice())
        .unwrap_or_default();
    let Some(bp) = poses.iter().find(|x| x.name == p) else {
        bail!(
            "the body {body} has no pose {p} in the game's data layer: {}",
            poses
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    if looped {
        notes.push("a pose's loop runs on the look's clock, so the pose may come up part of the way round; a sequence the game starts by name (--play) starts at its first picture".to_owned());
    }
    if bp.builds.len() > 1 && !looped {
        notes.push(format!(
            "the game shows {p} with {} pictures of its own, and a clip that plays once starts over at each: a clip that goes round (--loop), or a sequence the game starts by name (--play), does not",
            bp.builds.len()
        ));
    }
    Ok(())
}

/// The other clips whose loops the actor's pose `name` plays: every
/// clip but `clip` with a picture there that comes round (`every`).
fn loops_on(x: &Actor, name: &str, clip: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in x
        .poses
        .iter()
        .filter(|s| s.name == name)
        .flat_map(|s| &s.timed)
    {
        let other = d
            .art
            .strip_prefix("art/clips/")
            .and_then(|r| r.split_once('/'))
            .map(|r| r.0)
            .filter(|n| d.every.is_some() && *n != clip);
        if let Some(n) = other
            && !out.iter().any(|o| o == n)
        {
            out.push(n.to_owned());
        }
    }
    out
}

/// A pose plays one loop: the pictures of two are drawn at once, each
/// at its own length. So a clip that loops on a pose with another
/// clip's loop is refused, and `--replace` takes the other off.
fn one_loop(a: &ClipArgs, p: &Plan) -> Result<()> {
    let Shows::Pose(pose) = &p.shows else {
        return Ok(());
    };
    let there = loops_on(&p.raw, pose, &p.name);
    if !a.looped || a.replace || there.is_empty() {
        return Ok(());
    }
    bail!(
        "the pose {pose} of {} plays the loop {} already, and a pose plays one loop: two are drawn at once. --replace takes {} off the pose for {}; --play ENTITY.NAME shows {} for a sequence the game starts by name, and an actor may have many of those. What plays on a pose is its `[[pose.timed]]` pictures in {}",
        p.raw.name,
        there.join(", "),
        if there.len() == 1 { "it" } else { "them" },
        p.name,
        p.name,
        p.f.src
            .join("actors")
            .join(format!("{}.toml", p.raw.name))
            .display()
    )
}

/// Holds a sequence to the game's model.
fn play_there(game_dir: &Path, entity: &str, name: &str) -> Result<()> {
    let file = gp_model::parts::main_file(game_dir);
    let text = gp_model::parts::read_text(game_dir)
        .with_context(|| format!("reading {}", file.display()))?;
    let m: toml::Value = toml::from_str(&text).with_context(|| file.display().to_string())?;
    let names: Vec<&str> = m
        .get("entities")
        .and_then(|e| e.get(entity)?.get("plays")?.get("names")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect();
    if !names.contains(&name) {
        bail!(
            "the game's {entity} starts no sequence {name}{}: entities.{entity}.plays in {} lists them",
            if names.is_empty() {
                String::new()
            } else {
                format!(" (it has {})", names.join(", "))
            },
            file.display()
        );
    }
    Ok(())
}

/// The still and where the theme draws it.
fn still_of(
    a: &ClipArgs,
    f: &Folders,
    raw: &Actor,
    shows: &Shows,
    run: &Path,
    pixels: u32,
) -> Result<Still> {
    let art = fs::read_to_string(f.dir.join("art.txt")).unwrap_or_default();
    let pic = |name: &str| -> Option<(String, [i64; 2], [i64; 2])> {
        art.lines().find_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            match w[..] {
                ["pic", n, file, w, h, dx, dy, ..] if n == name => Some((
                    file.to_owned(),
                    [w.parse().ok()?, h.parse().ok()?],
                    [dx.parse().ok()?, dy.parse().ok()?],
                )),
                _ => None,
            }
        })
    };
    let has_art = |p: &&Shown| !p.art.is_empty();
    let by_pose = |n: &str| raw.poses.iter().filter(has_art).find(|p| p.name == n);
    let first = || raw.poses.iter().find(has_art).map(|p| p.name.clone());
    let own = match shows {
        Shows::Pose(p) => by_pose(p).map(|p| p.name.clone()).or_else(first),
        Shows::Sprite(s) => Some(s.clone()),
        Shows::Play { .. } => {
            first().or_else(|| raw.sprites.iter().find(|s| pic(s).is_some()).cloned())
        }
    };
    let name = a.still.clone().or(own).ok_or_else(|| {
        anyhow!(
            "actor {} has no picture yet to take the clip's size and foot point from: name one with --still",
            raw.name
        )
    })?;
    let (file, size, at, cell) = match by_pose(&name) {
        Some(p) => (p.art.clone(), p.size, p.at, p.picture.clone()),
        None => {
            let (file, size, at) = pic(&name).ok_or_else(|| {
                anyhow!(
                    "--still {name}: no pose of {} with a picture, and art.txt has no pic line for it",
                    raw.name
                )
            })?;
            (file, size, at, None)
        }
    };
    let path = f.dir.join(&file);
    let mut img = Rgba::load(&path).map_err(|e| anyhow!("the still {name}: {e}"))?;
    // A picture may be drawn larger or smaller than the theme's pixels: it
    // is read at the size the game shows it.
    let shown = size.map(|n| (n.max(1) as u32) * pixels);
    if shown != [img.width, img.height] {
        img = crate::theme_fit::area_scale(&img, shown[0], shown[1]);
    }
    if clip::solid(&img).is_none() {
        bail!("the still {name} ({}) has no solid pixel", path.display());
    }
    let approved = cell.and_then(|c| {
        let r = pose::read(run, &c).filter(|r| r.approved && !r.picked.is_empty())?;
        let f = Some(pose::picture(run, &c, &r.picked)).filter(|p| p.is_file())?;
        Some((f, c, r.picked))
    });
    let file_bytes = fs::read(&path)?;
    let drawn = sha_of(&file_bytes);
    let sent = match &approved {
        Some((_, cell, picked)) => pose::SentRef {
            tag: "still".to_owned(),
            sha256: picked.clone(),
            from: "look".to_owned(),
            pose: cell.clone(),
            candidate: picked.clone(),
            ..pose::SentRef::default()
        },
        None => pose::SentRef {
            tag: "still".to_owned(),
            sha256: drawn.clone(),
            from: "outside".to_owned(),
            file: format!("theme/{file}"),
            ..pose::SentRef::default()
        },
    };
    Ok(Still {
        name,
        img,
        at,
        drew: match &approved {
            Some((_, _, picked)) => drew(run, picked),
            None => Vec::new(),
        },
        approved: approved.map(|a| a.0),
        sent,
        drawn,
        file: path,
        bytes: file_bytes.len() as u64,
    })
}

/// The theme's pictures that drew the approved candidate `picked`, by the
/// run's ledger: each clip made from it kept the theme's picture of it
/// beside it (`still_drawn`).
fn drew(run: &Path, picked: &str) -> Vec<String> {
    pose::ledger_text(run)
        .lines()
        .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
        .filter_map(|e| serde_json::from_value::<Recipe>(e.recipe?).ok())
        .filter(|r| r.still.from == "look" && r.still.sha256 == picked)
        .filter_map(|r| r.still_drawn)
        .collect()
}

/// All that made a clip's video, as an approved still keeps its recipe
/// (GitHub issue 379): kept on the call's `submitted` line in the run's
/// ledger and, in the candidate's own fields, with the clip. `--redo`
/// sends it again unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Recipe {
    pub model: String,
    /// The prompt as sent.
    pub prompt: String,
    /// The seed sent, on a model that takes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// The ground, by name.
    pub ground: String,
    pub seconds: u32,
    pub ratio: String,
    #[serde(default)]
    pub looped: bool,
    /// The still the video started from, by the sha256 of its picture.
    pub still: pose::SentRef,
    /// The theme's picture of that still when the call was made, by the
    /// sha256 of its file: what tells the same figure once its pose is
    /// approved ([`Still::is`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still_drawn: Option<String>,
    /// The frame sent, the still on its ground: its PNG's sha256.
    pub first_frame_sha256: String,
    /// What the character does, as `--words` said it.
    #[serde(default)]
    pub words: String,
    /// The shared layers the prompt was composed from, by version; none
    /// for a theme with no layers.
    #[serde(default)]
    pub layers: Vec<LayerVersion>,
    /// The clip's own parts of the prompt, for a theme with layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<PoseLayers>,
    /// The move that drove the clip (`gp move`), for a clip a move drives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driven_by: Option<DrivenBy>,
    /// The part of the move's video that was sent, `x, y, w, h` in its
    /// pixels (`--move-crop`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_crop: Option<[u32; 4]>,
    /// What is behind the character in place of the flat ground, in
    /// words (`--backdrop`): the clip's frames are kept whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    /// The picture of what is behind the character, sent as the second
    /// reference (`--backdrop-picture`): the clip's frames are kept whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_picture: Option<Pictured>,
    /// The call this one is a remake of on another model (`--redo --model`):
    /// the same recipe but for the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remade_from: Option<Remade>,
    /// The driver was a marked loop, played whole turns: the clip is one
    /// turn of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<Turns>,
}

/// A marked loop played whole turns as a call's driver.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Turns {
    /// One turn's length in the driver, in seconds.
    pub seconds: f64,
    /// How many turns the driver played.
    pub played: u32,
    /// The driver is a phrase's move: each turn starts on the phrase's
    /// first beat, and the clip is cut to a whole turn from one (GitHub
    /// issue 432).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_beat: bool,
}

/// The earlier call a remake's recipe came from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Remade {
    pub model: String,
    pub task: String,
}

/// A backdrop's picture, as a clip's recipe names it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pictured {
    /// Its file: by its path from the theme's source when it is in there,
    /// else whole.
    pub file: String,
    pub sha256: String,
}

/// A move of the library, as a clip's recipe names it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct DrivenBy {
    /// The move's name in the library.
    pub name: String,
    /// The sha256 of the move's video.
    pub sha256: String,
    /// The sha256 of the move's rig, a plain render of it, when that
    /// drove the clip in place of the move's video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig: Option<String>,
}

impl Recipe {
    /// Whether the clip's frames are kept whole: it has a backdrop of its
    /// own, in words or as a picture, and no ground to cut away.
    fn whole(&self) -> bool {
        self.backdrop.is_some() || self.backdrop_picture.is_some()
    }

    /// What a candidate's settings keep of it, beside the cut's.
    fn settings(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![
            ("ground", self.ground.clone()),
            ("seconds", self.seconds.to_string()),
            ("ratio", self.ratio.clone()),
            ("loop", self.looped.to_string()),
            ("first_frame", self.first_frame_sha256.clone()),
            ("words", self.words.clone()),
        ];
        if let Some(s) = self.seed {
            out.push(("seed", s.to_string()));
        }
        if let Some(d) = &self.still_drawn {
            out.push(("still_drawn", d.clone()));
        }
        if let Some(d) = &self.driven_by {
            out.push(("move", d.name.clone()));
            out.push(("move_sha256", d.sha256.clone()));
            if let Some(r) = &d.rig {
                out.push(("move_rig_sha256", r.clone()));
            }
        }
        if let Some(c) = self.move_crop {
            out.push(("move_crop", c.map(|n| n.to_string()).join(",")));
        }
        if let Some(b) = &self.backdrop {
            out.push(("backdrop", b.clone()));
        }
        if let Some(b) = &self.backdrop_picture {
            out.push(("backdrop_picture", b.file.clone()));
            out.push(("backdrop_picture_sha256", b.sha256.clone()));
        }
        if let Some(m) = &self.remade_from {
            out.push(("remade_from", format!("{} (task {})", m.model, m.task)));
        }
        if let Some(t) = &self.turns {
            out.push(("turns", format!("{} of {} s", t.played, t.seconds)));
        }
        out
    }
}

/// A paid call's recipe with its task: what the clip's candidate keeps.
struct Paid {
    recipe: Recipe,
    task: String,
    credits: u32,
    /// The span a clip that loops was cut to, its first frame and how
    /// many: kept with the candidate, so the video cut again gives the
    /// same pictures.
    loop_cut: Option<[usize; 2]>,
    /// The frames a clip played once starts into its video, the frames
    /// the video follows its driver late: kept with the candidate too.
    trails: Option<usize>,
    /// The figure a clip on a backdrop was sized by: kept with the
    /// candidate too.
    fit: Option<sized::Fit>,
}

/// The lines of the run's ledger.
fn ledger_lines(p: &Plan) -> Vec<Entry> {
    // Every part of it: a call paid before the ledger was split by
    // month is taken up with its recipe too (GitHub issue 437).
    pose::ledger_text(&p.run)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// The recipe the ledger keeps of a call: `task`'s, whichever clip of
/// the run it was made for, or with none the last one sent for this
/// clip. None for a call made before a clip kept its recipe.
fn ledger_recipe(p: &Plan, task: Option<&str>) -> Option<Paid> {
    let call = format!("clip:{}", p.cell);
    let mut sent: Vec<Entry> = ledger_lines(p)
        .into_iter()
        .rev()
        .filter(|e| e.event == "submitted")
        .filter(|e| match task {
            Some(t) => e.task.as_deref() == Some(t),
            None => e.call == call,
        })
        .collect();
    // This clip's own call first.
    sent.sort_by_key(|e| e.call != call);
    sent.into_iter().find_map(|e| {
        Some(Paid {
            recipe: serde_json::from_value(e.recipe?).ok()?,
            task: e.task?,
            credits: e.credits_est,
            loop_cut: None,
            trails: None,
            fit: None,
        })
    })
}

/// What a cut says of a clip played once whose video is not seen to
/// follow its driver late.
const NOT_LATE: &str = "played once: the video is not seen to follow its driver late, so the clip starts on its first frame (--start SECONDS for another)";

/// A file the run keeps of `task`'s call, whichever clip it was made
/// for: its video (`.mp4`) or the driver as it was sent (`.driver.mp4`).
fn task_file(p: &Plan, task: &str, end: &str) -> Option<PathBuf> {
    let end = format!("-{}{end}", pose::safe(task));
    let mut found: Vec<PathBuf> = fs::read_dir(p.run.join("clips"))
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|f| {
            f.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(&end))
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Where the video of `k`'s call is cut for a clip played once
/// ([`driven::once_cut`]): against the driver as it was sent, else the
/// move's video, and as an earlier cut of the video for this clip
/// measured it.
fn once_cut(
    p: &Plan,
    paths: &Paths,
    k: &Paid,
    video: &Path,
    settle: f64,
) -> Result<Option<driven::Trailed>> {
    let before = pose::candidates(&p.run, &p.cell)
        .iter()
        .rev()
        .filter(|c| c.task == k.task)
        .find_map(|c| c.settings.get("trails")?.parse().ok());
    let driver = task_file(p, &k.task, ".driver.mp4").or_else(|| {
        (k.recipe.driven_by.as_ref())
            .and_then(|d| crate::moves::driver::find(paths, &d.name, false).ok())
            .map(|d| d.video)
    });
    driven::once_cut(video, driver.as_deref(), settle, before)
}

/// The task whose video `file` is, by the ledger's `downloaded` lines.
fn task_of_video(p: &Plan, file: &Path) -> Option<String> {
    let name = format!("clips/{}", file.file_name()?.to_str()?);
    ledger_lines(p)
        .into_iter()
        .rev()
        .find(|e| e.event == "downloaded" && e.result.as_deref() == Some(name.as_str()))
        .and_then(|e| e.task)
}

/// The recipe `--redo` sends again: the one of the clip's picked
/// candidate, else of its newest, else the last the ledger has.
fn kept_recipe(p: &Plan) -> Result<Paid> {
    let cands = pose::candidates(&p.run, &p.cell);
    let picked = pose::read(&p.run, &p.cell)
        .map(|r| r.picked)
        .unwrap_or_default();
    let task = cands
        .iter()
        .find(|c| c.sha256 == picked)
        .or(cands.last())
        .map(|c| c.task.clone())
        .filter(|t| !t.is_empty());
    ledger_recipe(p, task.as_deref())
        .or_else(|| ledger_recipe(p, None))
        .ok_or_else(|| {
            anyhow!(
                "the clip {} keeps no recipe of a paid call (it was cut from a video of your own, or made before a clip kept one): make it with --words or --move",
                p.name
            )
        })
}

/// The character the actor is in the theme's prompt layers.
fn character_of(p: &Plan) -> String {
    p.raw.identity.clone().unwrap_or_else(|| p.raw.name.clone())
}

/// The theme's prompt layers, as the stills find them: the run's, else
/// the ones its source keeps.
fn run_layers(p: &Plan) -> Option<layers::Layers> {
    layers::read(&p.run).or_else(|| layers::read(&pose::source_run(&p.f.src)))
}

/// The figure a call starts from: the approved picture with its ground
/// cleared, else the theme's picture.
fn figure_of(p: &Plan) -> Result<Rgba> {
    figure_for(p, None)
}

/// [`figure_of`], or for a kept recipe (`again`) the figure as its call
/// found it: the theme's picture where that was sent, though the pose is
/// approved since, while the theme still has that picture
/// ([`Still::remade`]).
fn figure_for(p: &Plan, again: Option<&Recipe>) -> Result<Rgba> {
    let approved = match again {
        Some(r) if r.still.from == "outside" && p.still.remade(again).is_none() => None,
        _ => p.still.approved.as_ref(),
    };
    Ok(match approved {
        Some(f) => {
            let img = Rgba::load(f).map_err(anyhow::Error::msg)?;
            crate::theme_ops::key(&img, None, crate::theme_ops::KEY_NEAR, true, None)
        }
        None => p.still.img.clone(),
    })
}

/// Whether `figure` keeps clear of the hue of `key`, a video's
/// background: of the ground whose hue it is, by the check a ground is
/// chosen by ([`layers::ground_fits`]). Not for a background that is no
/// ground's hue.
fn free_of(figure: &Rgba, key: [u8; 3]) -> bool {
    let Some(h) = layers::hue_of(key) else {
        return false;
    };
    let apart = |g: [u8; 3]| {
        let d = layers::hue_of(g).unwrap_or(0).abs_diff(h);
        d.min(360 - d)
    };
    layers::ground_fits_of(&figure.pixels)
        .iter()
        .find(|f| apart(f.rgb) <= 30)
        .is_some_and(|f| f.safe)
}

/// The ground a call's video is on, and why.
struct OnGround {
    name: &'static str,
    rgb: [u8; 3],
    /// How each ground suits the figure, by hue.
    fits: Vec<GroundFit>,
    /// Why this one, how the others suit, and the check of the still.
    said: Vec<String>,
    /// The character it is kept for once the clip is made: `--ground`
    /// named one he does not keep.
    keep: Option<String>,
    /// Whether the figure keeps clear of the ground's hue.
    free: bool,
}

/// Chooses the ground: `said` (`--ground`, or a kept recipe's), else the
/// character's kept one, else gp's proposal by the figure's hues
/// ([`layers::proposed_ground`]), the theme's preferred one first.
fn ground_of(
    p: &Plan,
    figure: &Rgba,
    l: Option<&layers::Layers>,
    said: Option<&str>,
    again: bool,
) -> Result<OnGround> {
    let fits = layers::ground_fits_of(&figure.pixels);
    let who = character_of(p);
    let kept = l
        .and_then(|l| l.characters.get(&who))
        .map(|c| c.ground.trim().to_owned())
        .filter(|g| !g.is_empty());
    let prefer = l
        .map(|l| l.theme.ground.trim().to_owned())
        .filter(|g| !g.is_empty());
    let (name, why) = match (said, &kept) {
        (Some(g), _) if again => (g.to_owned(), "the kept recipe's".to_owned()),
        (Some(g), _) => (g.to_owned(), "said with --ground".to_owned()),
        (None, Some(k)) => (k.clone(), format!("kept for {who}")),
        (None, None) => {
            let g = layers::proposed_ground(&fits, prefer.as_deref());
            let why = match &prefer {
                Some(t) if t == g.name => {
                    "the theme prefers it and the figure keeps clear of its hue".to_owned()
                }
                Some(t) => format!(
                    "the theme prefers {t}, which the figure's colours rule out; this one is the farthest from the figure's hues"
                ),
                None => {
                    format!("{who} keeps none; this one is the farthest from the figure's hues")
                }
            };
            (g.name.to_owned(), why)
        }
    };
    let Some(fit) = fits.iter().find(|f| f.name == name) else {
        bail!(
            "{name} is no ground: one is {}",
            layers::GROUNDS.map(|g| g.0).join(", ")
        );
    };
    let mut lines = vec![
        format!("{name} ({why})"),
        fits.iter()
            .map(GroundFit::words)
            .collect::<Vec<_>>()
            .join("; "),
        layers::ground_check(&fits, &name),
    ];
    let mut keep = None;
    if said.is_some() && !again && kept.as_deref() != Some(name.as_str()) {
        match l.map(|l| l.characters.contains_key(&who)) {
            Some(true) => {
                lines.push(format!(
                    "{name} is kept for {who} when the clip is made, for his later clips and stills"
                ));
                keep = Some(who);
            }
            Some(false) => lines.push(format!(
                "{name} is not kept: the theme's prompt layers keep no character {who} (gp theme pose make --describe makes one)"
            )),
            None => lines.push(format!(
                "{name} is not kept: the theme has no prompt layers to keep a character's ground in"
            )),
        }
    } else if said.is_none() && kept.is_none() && l.is_some_and(|l| l.characters.contains_key(&who))
    {
        lines.push(format!("--ground {name} keeps it for {who}"));
    }
    Ok(OnGround {
        name: fit.name,
        rgb: fit.rgb,
        free: fit.safe,
        said: lines,
        keep,
        fits,
    })
}

/// The frame a call starts from: the figure on its flat ground, with room
/// round it to move in.
fn first_frame(figure: &Rgba, c: &VideoCall, key: [u8; 3]) -> Rgba {
    let (w, h) = c.size();
    // Six tenths of the frame, its foot an eighth from the bottom.
    let (bw, bh) = (w * 3 / 5, h * 3 / 5);
    let fig = crate::theme_ops::fit_box(
        figure,
        [bw, bh],
        gp_mcp::element::FitBy::Box,
        gp_mcp::element::Stand::Bottom,
    );
    let mut out = Rgba::new(w, h);
    out.pixels.fill([key[0], key[1], key[2], 255]);
    let (x0, y0) = ((w - bw) / 2, h - h / 8 - bh);
    for y in 0..bh {
        for x in 0..bw {
            let c = fig.get(x, y);
            if c[3] >= 128 {
                out.set(x0 + x, y0 + y, c);
            }
        }
    }
    out
}

/// What a clip needs of any video, after the words of the move: the
/// clip's own sentences. `features` is what stays of the character.
fn fixed_words(features: &str, key: [u8; 3], word: &str, looped: bool) -> String {
    let mut p = format!(
        "The character stays exactly as drawn in the first frame: the same {features}, outline and size. Locked camera: no pan, zoom, shake or cut. The whole figure stays inside the frame. The background is one flat, even {word} (#{:02X}{:02X}{:02X}) in every frame, with no floor, shadow, gradient, light or other object.",
        key[0], key[1], key[2]
    );
    if looped {
        p.push_str(" The movement ends in the pose it starts in, so it repeats without a jump.");
    }
    p
}

/// A call's prompt and what it was put together from.
struct Words {
    prompt: String,
    layers: Vec<LayerVersion>,
    own: Option<PoseLayers>,
    /// The layers that went in, in a line's words.
    went: String,
}

/// The prompt. With prompt layers it is composed from them as the
/// character's stills are ([`layers::compose_clip`]): the theme's shared
/// words and lighting, the character's, the words said, then the clip's
/// own sentences (`fixed`, given what stays of the character). A theme
/// with none sends the words and the clip's sentences.
fn prompt_of(
    p: &Plan,
    l: Option<&layers::Layers>,
    words: &str,
    g: &OnGround,
    fixed: &dyn Fn(&str) -> String,
) -> Words {
    let Some(l) = l else {
        let said = Some(words.trim().trim_end_matches('.')).filter(|w| !w.is_empty());
        return Words {
            prompt: said
                .map(|w| format!("{w}. "))
                .into_iter()
                .chain([fixed("face, clothes, colours")])
                .collect(),
            layers: Vec::new(),
            own: None,
            went:
                "none (the theme has no prompt layers): your words, then the clip's own sentences"
                    .to_owned(),
        };
    };
    let (c, versions, own) = layers::compose_clip(
        l,
        &character_of(p),
        g.name,
        words,
        &fixed(layers::LOOK_FEATURES),
    );
    let went = c
        .parts
        .iter()
        .map(|x| match x.slot.as_str() {
            "pose" => "your words".to_owned(),
            "extra" => "the clip's own sentences".to_owned(),
            "lighting" if l.theme.lighting.trim().is_empty() => {
                "lighting (gp's own words: the theme keeps none)".to_owned()
            }
            _ => x.layer.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    Words {
        prompt: c.text,
        layers: versions,
        own: Some(own),
        went,
    }
}

/// A call worked out and not sent: its request, the frame it starts
/// from, its ground and its recipe.
struct Send {
    call: VideoCall,
    body: Value,
    png: Vec<u8>,
    ground: OnGround,
    recipe: Recipe,
    went: String,
    /// The theme's picture a kept recipe's call sent and the theme no
    /// longer has, by its sha256 ([`Still::remade`]).
    remade: Option<String>,
    /// The move's video as it is sent, for a call a move drives.
    driven: Option<Driven>,
}

/// Works the call out: from `--words` or `--move`, or from a kept recipe
/// (`again`), which is sent as it was.
fn sending(a: &ClipArgs, p: &Plan, paths: &Paths, again: Option<&Paid>) -> Result<Send> {
    if a.driver.is_some() || again.is_some_and(|k| k.recipe.driven_by.is_some()) {
        return driven::sending(a, p, paths, again);
    }
    let again = again.map(|k| &k.recipe);
    let words = a.words.as_deref().unwrap_or_default();
    if again.is_none() && words.trim().is_empty() {
        bail!("--words: say what the actor does");
    }
    if let Some(r) = again {
        p.still.held(r, "--words")?;
    }
    let l = run_layers(p);
    let figure = figure_for(p, again)?;
    let (model, ratio, seconds, looped) = match again {
        Some(r) => (
            r.model.as_str(),
            Some(r.ratio.as_str()),
            Some(r.seconds),
            r.looped,
        ),
        None => (
            a.model.as_deref().unwrap_or(if a.looped {
                "kling3.0_standard"
            } else {
                "gen4_turbo"
            }),
            a.ratio.as_deref(),
            a.seconds,
            a.looped,
        ),
    };
    let ground = ground_of(
        p,
        &figure,
        l.as_ref(),
        again.map(|r| r.ground.as_str()).or(a.ground.as_deref()),
        again.is_some(),
    )?;
    // The frame's size is the model's, whatever the prompt.
    let sized = VideoCall::new(model, ratio, seconds, String::new(), None)?;
    let png = first_frame(&figure, &sized, ground.rgb).png();
    let w = match again {
        Some(r) => Words {
            prompt: r.prompt.clone(),
            layers: r.layers.clone(),
            own: r.own.clone(),
            went: "as the kept recipe has them".to_owned(),
        },
        None => prompt_of(p, l.as_ref(), words, &ground, &|f| {
            fixed_words(f, ground.rgb, ground.name, looped)
        }),
    };
    // A light of the ground's own colour is cut away with the ground.
    if again.is_none()
        && let Some(why) = layers::ground_light_problem(&w.prompt, ground.name)
    {
        bail!("{}: {why}", p.cell);
    }
    // A seed is asked for where the model takes one, so it is known.
    let seed = match again {
        Some(r) => r.seed,
        None => a
            .seed
            .or_else(|| (sized.model.seed && !a.dry_run).then(crate::theme_generate::pick_seed)),
    };
    let call = VideoCall::new(model, ratio, seconds, w.prompt.clone(), seed)?;
    let uri = data_uri(&png);
    if uri.len() > 5_000_000 {
        bail!(
            "the first frame is {} bytes and a call takes 5 MB: a smaller --ratio",
            uri.len()
        );
    }
    let recipe = Recipe {
        model: call.model.id.to_owned(),
        prompt: call.prompt.clone(),
        seed,
        ground: ground.name.to_owned(),
        seconds: call.seconds,
        ratio: call.ratio.to_owned(),
        looped,
        still: p.still.as_sent(again),
        still_drawn: Some(p.still.drawn.clone()),
        first_frame_sha256: sha_of(&png),
        words: again.map_or_else(|| words.trim().to_owned(), |r| r.words.clone()),
        layers: w.layers,
        own: w.own,
        driven_by: None,
        turns: None,
        move_crop: None,
        backdrop: None,
        backdrop_picture: None,
        remade_from: None,
    };
    let remade = p.still.remade(again).map(str::to_owned);
    if let Some(r) = again
        && remade.is_none()
        && r.first_frame_sha256 != recipe.first_frame_sha256
    {
        bail!(
            "the frame the call would start from is not the one the clip's call sent (gp fits the still another way now), so its recipe can't be sent unchanged: make a new clip with --words"
        );
    }
    Ok(Send {
        remade,
        body: call.body(&uri, looped),
        call,
        png,
        ground,
        recipe,
        went: w.went,
        driven: None,
    })
}

fn data_uri(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

/// The still a call sends, in the dry run's words, up to its sha256:
/// which picture it is, and its file.
fn still_words(p: &Plan, s: &Send) -> String {
    let name = &p.still.name;
    // Its size, and a warning for one a video would only copy small.
    let size = match Rgba::size_of(Path::new(&still_file(p, &s.recipe))) {
        Ok((w, h)) if i64::from(w.max(h)) < crate::theme_actor_new::THUMBNAIL => format!(
            ", {w} by {h} pixels. WARNING: that is a thumbnail and the video copies it, so make the still larger before paying for a clip"
        ),
        Ok((w, h)) => format!(", {w} by {h} pixels"),
        Err(_) => String::new(),
    };
    let said = match (&p.still.approved, s.recipe.still.from.as_str()) {
        (Some(_), "look") => format!(
            "{name} ({}its approved picture {}",
            match &s.remade {
                Some(was) => format!(
                    "the clip's call sent the theme's picture of it, sha256 {}, which the theme no longer has: now ",
                    pose::sha12(was)
                ),
                None => String::new(),
            },
            still_file(p, &s.recipe)
        ),
        (_, "look") => format!("{name} (its approved picture"),
        _ => format!(
            "{name} (the theme's picture of it {}",
            p.still.file.display()
        ),
    };
    said + &size
}

/// The file of the still a call sends: the run's approved candidate, else
/// the theme's picture.
fn still_file(p: &Plan, r: &Recipe) -> String {
    match (&p.still.approved, r.still.from.as_str()) {
        (Some(f), "look") => f.display().to_string(),
        _ => p.still.file.display().to_string(),
    }
}

/// How a dry run says a kept recipe is sent again.
fn again_words(s: &Send) -> &'static str {
    match s.remade {
        Some(_) => {
            ", the clip's kept recipe sent again, unchanged but for its still, made again from the approved picture"
        }
        None => ", the clip's kept recipe sent again unchanged",
    }
}

/// The call's plan in words and as JSON: what the dry run prints and the
/// person says yes to, the whole recipe.
fn call_words(p: &Plan, s: &Send, again: bool) -> (String, Value) {
    if let Some(d) = &s.driven {
        return driven::call_words(p, s, d, again);
    }
    let (c, r) = (&s.call, &s.recipe);
    let (w, h) = c.size();
    let still = still_words(p, s);
    let ends = r.looped && c.model.last;
    let seed = match c.seed {
        Some(n) => n.to_string(),
        None if c.model.seed => "a new one when the call is made, kept with the clip".to_owned(),
        None => format!("none ({} takes none)", c.model.id),
    };
    let mut text = format!(
        "{}: a video of {}, one Runway image-to-video call{}\n  model: {}\n  length: {} seconds\n  size: {w} by {h}\n  loop: {}\n  seed: {seed}\n  starts from: {still}, sha256 {}), on flat {}{}\n  ground: {}\n",
        p.cell,
        p.raw.name,
        if again { again_words(s) } else { "" },
        c.model.id,
        c.seconds,
        if r.looped { "yes" } else { "no" },
        pose::sha12(&r.still.sha256),
        s.ground.name,
        if ends { "; ends on it too" } else { "" },
        s.ground.said[0],
    );
    for l in &s.ground.said[1..] {
        let _ = writeln!(text, "    {l}");
    }
    let _ = write!(
        text,
        "  layers: {}\n  cost: {} credits ({})\n  prompt: {}\n",
        s.went,
        c.credits,
        dollars(c.credits),
        c.prompt,
    );
    let v = json!({
        "cell": p.cell, "clip": p.name, "model": c.model.id, "seconds": c.seconds,
        "size": [w, h], "ratio": c.ratio, "credits": c.credits, "cost": dollars(c.credits),
        "prompt": c.prompt, "still": p.still.name, "still_approved": p.still.approved.is_some(),
        "still_file": still_file(p, r),
        "last_frame": ends, "seed": c.seed, "loop": r.looped, "ground": s.ground.name,
        "ground_free": s.ground.free, "grounds": s.ground.fits, "ground_said": s.ground.said,
        "layers": s.went, "again": again, "recipe": r,
    });
    (text, v)
}

/// The paid call: submitted, polled to its end and its video kept in the
/// run, with a line in the run's ledger for each step. With `task` a call
/// already submitted is taken up, and nothing is sent.
fn make_video(
    client: &Client,
    p: &Plan,
    send: Option<&Send>,
    task: Option<&str>,
) -> Result<(String, PathBuf)> {
    let recipe = send.map(|s| &s.recipe);
    let driven = send.and_then(|s| s.driven.as_ref());
    let still = send.map(|s| &s.png);
    let send = send.map(|s| (&s.call, &s.body));
    let mut ledger = Ledger::open(&pose::ledger_file(&p.run))?;
    // gp's own estimate, then the service's where its answer gives one.
    let est = std::cell::Cell::new(send.map_or(0, |(c, _)| c.credits));
    let entry = |event: &str| Entry {
        event: event.into(),
        call: format!("clip:{}", p.cell),
        key: send.map_or_else(String::new, |(_, b)| {
            format!(
                "clip:{}@{}",
                p.cell,
                &sha_of(b.to_string().as_bytes())[..16]
            )
        }),
        model: send.map_or_else(String::new, |(c, _)| c.model.id.to_owned()),
        prompt_sha256: send.map_or_else(String::new, |(c, _)| sha_of(c.prompt.as_bytes())),
        credits_est: est.get(),
        ..Default::default()
    };
    let task = match (task, send) {
        (Some(t), _) => t.to_owned(),
        (None, Some((call, body))) => {
            let file = p
                .run
                .join(format!(".clip-body-{}.json", std::process::id()));
            fs::write(&file, body.to_string())?;
            ledger.record(entry("submitting"))?;
            let r = client.request("POST", call.path(), Some(&file));
            let _ = fs::remove_file(&file);
            let r = r?;
            if r.status != 200 {
                let why = rw::refusal(r.status, &r.body);
                let mut x = entry("rejected");
                x.note = Some(why.clone());
                ledger.record(x)?;
                bail!("the call was refused: {why}");
            }
            let t = r.json()["id"]
                .as_str()
                .ok_or_else(|| anyhow!("the service gave no task: {}", r.body))?
                .to_owned();
            if let Some(c) = r.json()["estimatedCost"]["credits"].as_f64() {
                est.set(c.ceil() as u32);
            }
            // The driver and the still as they were sent stay beside the
            // video.
            if let Some(d) = driven {
                let to = driver_file(p, &t);
                fs::create_dir_all(p.run.join("clips"))?;
                fs::copy(&d.ready.file, &to).with_context(|| to.display().to_string())?;
                if let Some(png) = still {
                    let to = to.with_extension("").with_extension("still.png");
                    fs::write(&to, png).with_context(|| to.display().to_string())?;
                }
            }
            // The submitted line keeps the whole recipe, so a later run
            // that takes the task up, or cuts its video again, has it.
            let mut x = entry("submitted");
            x.task = Some(t.clone());
            x.seed = recipe.and_then(|r| r.seed);
            x.recipe = recipe.and_then(|r| serde_json::to_value(r).ok());
            ledger.record(x)?;
            t
        }
        (None, None) => bail!("no call to make and no task to take up"),
    };
    let end = Instant::now() + Duration::from_secs(1200);
    let v = loop {
        let v = client
            .request("GET", &format!("/v1/tasks/{task}"), None)?
            .json();
        match v["status"].as_str() {
            Some("SUCCEEDED" | "FAILED" | "CANCELLED") => break v,
            _ if Instant::now() > end => {
                bail!(
                    "task {task} had not ended after 20 minutes: take it up later with --task {task}"
                )
            }
            _ => std::thread::sleep(Duration::from_secs(5)),
        }
    };
    let status = v["status"].as_str().unwrap_or("").to_owned();
    let code = v["failureCode"].as_str().map(str::to_owned);
    if send.is_some() {
        let mut x = entry("ended");
        x.task = Some(task.clone());
        x.credits = Some(match v["cost"]["credits"].as_u64() {
            Some(c) => c as u32,
            None if status == "SUCCEEDED" || rw::failure_charged(code.as_deref()) => est.get(),
            None => 0,
        });
        x.status = Some(status.clone());
        x.failure_code.clone_from(&code);
        ledger.record(x)?;
    }
    if status != "SUCCEEDED" {
        bail!(
            "task {task} {}: {}",
            status.to_lowercase(),
            v["failure"]
                .as_str()
                .or(code.as_deref())
                .unwrap_or("no reason given")
        );
    }
    let url = v["output"][0]
        .as_str()
        .ok_or_else(|| anyhow!("task {task} succeeded with no output"))?;
    let dir = p.run.join("clips");
    fs::create_dir_all(&dir)?;
    let to = dir.join(format!("{}-{}.mp4", p.cell, pose::safe(&task)));
    rw::download(url, &to)
        .with_context(|| format!("take the video up again with --task {task}"))?;
    let mut x = entry("downloaded");
    x.task = Some(task.clone());
    x.result = Some(format!(
        "clips/{}",
        to.file_name().unwrap_or_default().display()
    ));
    ledger.record(x)?;
    Ok((task, to))
}

/// Where the driver a call sent is kept: beside the call's video.
fn driver_file(p: &Plan, task: &str) -> PathBuf {
    p.run
        .join("clips")
        .join(format!("{}-{}.driver.mp4", p.cell, pose::safe(task)))
}

/// The clip, cut and timed.
struct Made {
    pictures: Vec<Rgba>,
    times: Vec<(u64, u64)>,
    placing: Placing,
    frames: Vec<usize>,
    said: Vec<String>,
    /// The figure a clip on a backdrop was sized by.
    fit: Option<sized::Fit>,
    /// The video's size.
    video: [u32; 2],
    /// How fast it plays against its video, and how long the pictures
    /// last there, in seconds.
    speed: f64,
    own_seconds: f64,
    /// How many pictures the speed left out.
    skipped: usize,
    /// What the figure was lifted from its ground by, as the candidate
    /// keeps it.
    lift: Option<String>,
    /// Whether the lift left the floor's shadow out.
    no_shadow: bool,
    /// Whether the lift kept fine light strands past the mask's edge.
    strands: bool,
}

impl Made {
    /// The clip's length in seconds of the game, at 60 game frames a
    /// second.
    fn seconds(&self) -> f64 {
        self.times.last().map_or(0.0, |t| t.1 as f64 / 60.0)
    }

    /// Its length in words: the seconds, the speed, and the beats at
    /// `bpm` beats a minute when a tempo is given.
    fn length_said(&self, bpm: Option<f64>) -> String {
        let mut said = format!("{:.2} s", self.seconds());
        if let Some(b) = bpm {
            let _ = write!(
                said,
                ", {:.1} beats at {b} a minute",
                self.seconds() * b / 60.0
            );
        }
        if (self.speed - 1.0).abs() > 1e-9 {
            let _ = write!(
                said,
                ", at speed {} ({:.2} s at the video's own)",
                (self.speed * 1000.0).round() / 1000.0,
                self.own_seconds
            );
        }
        said
    }
}

/// Picks and cuts the clip. `made` is a video whose first frame is the
/// still, and its key colour. `on` is a clip on a backdrop of its own:
/// nothing is cleared, and the clip is sized by its figure
/// ([`sized::find`]) unless `--whole-frame` keeps each frame as it is.
/// `driven` is a video a move drove: every frame of it is a picture
/// unless `--rate` or `--count` says fewer, and a loop is the whole of
/// it, not cut short where it is most like its start. `lift` lifts the
/// figure from its ground by its shape ([`lift`]): nothing is keyed, and
/// the clip is sized by the figure the masks show.
fn cut(
    a: &ClipArgs,
    p: &Plan,
    v: &Frames,
    made: bool,
    on: Option<&sized::Whole>,
    driven: bool,
    lift: Option<&lift::Ask>,
) -> Result<Made> {
    let whole = on.is_some() || lift.is_some();
    let many = match (a.count, a.rate) {
        (_, Some(r)) if r > 0.0 => Many::Rate(r),
        (_, Some(r)) => bail!("--rate {r}: above 0"),
        (Some(0), _) => bail!("--count 0: one picture at least"),
        (Some(c), None) => Many::Count(c),
        (None, None) if driven => Many::Rate(v.fps),
        // A video a call made is as smooth: 24 a second where it has them.
        (None, None) if made => Many::Rate(v.fps.min(24.0)),
        (None, None) => Many::Count(12),
    };
    let end = (a.end).or(driven.then(|| v.files.len() as f64 / v.fps));
    let mut picked = clip::pick(v, a.start, end, many, a.looped)?;
    let mut said = vec![picked.said.clone()];
    if let Some(t) = a.first.filter(|_| a.looped) {
        let at = (t * v.fps).round() as usize;
        let k = (0..picked.frames.len())
            .min_by_key(|k| picked.frames[*k].abs_diff(at))
            .unwrap_or(0);
        picked.frames.rotate_left(k);
        if k > 0 {
            said.push(format!(
                "starts on frame {}, {t:.2} s: the {k} picture(s) before it follow the last",
                picked.frames[0]
            ));
        }
    }
    let first = v.load(if made { 0 } else { picked.frames[0] })?;
    let key = match &a.key {
        _ if whole => None,
        Some(k) => {
            let c = crate::theme_ops::color(k.trim_start_matches('#')).map_err(|e| anyhow!(e))?;
            Some([c[0], c[1], c[2]])
        }
        None => crate::theme_ops::backdrop_of(&first),
    };
    // A background with a hue is keyed by it, its edge part clear
    // ([`crate::clip_key`]); a grey one, and a frame's own clear pixels,
    // are cleared as before. The background's hue is taken out of the
    // whole figure only when the still has nothing near it: the check a
    // ground is chosen by.
    let hued = key.filter(|k| layers::hue_of(*k).is_some());
    let (free, own) = match hued {
        Some(k) => {
            let figure = figure_of(p)?;
            (
                free_of(&figure, k),
                crate::clip_key::most_of_hue(&figure, k),
            )
        }
        None => (false, 0),
    };
    let clear = |img: &Rgba| -> Result<Rgba> {
        match hued {
            Some(k) => crate::clip_key::key(
                img,
                Some(k),
                crate::clip_key::Options {
                    free_of_hue: free,
                    own,
                },
            )
            .map(|k| k.img)
            .map_err(anyhow::Error::msg),
            None if whole => Ok(img.clone()),
            None => Ok(clip::clear(img, key, a.near)),
        }
    };
    said.push(match (hued, key) {
        _ if lift.is_some() => format!(
            "background: the figure is lifted from it by its shape, by {}",
            lift.map(|l| l.by.said()).unwrap_or_default()
        ),
        _ if whole && a.whole_frame => "background: the clip's own backdrop, so each frame is kept whole and drawn as tall as the still (--whole-frame; --height N for another size)".to_owned(),
        _ if whole => "background: the clip's own backdrop, kept behind the figure with nothing cut away".to_owned(),
        (Some(k), _) => format!(
            "background #{:02X}{:02X}{:02X}, keyed by its hue with a part-clear edge{}",
            k[0],
            k[1],
            k[2],
            if free {
                "; the still has nothing near that hue, so it is taken out of the whole figure"
            } else {
                "; the still has colours near that hue, so the figure's own are left"
            }
        ),
        (None, Some(k)) => format!(
            "background #{:02X}{:02X}{:02X}, cleared within {}",
            k[0], k[1], k[2], a.near
        ),
        (None, None) => "background: the frames' own clear pixels".to_owned(),
    });
    let mut cleared = Vec::new();
    let mut boxes = Vec::new();
    let mut touches = Vec::new();
    let mut lifted = None;
    if let Some(ask) = lift {
        let masks = lift::masks(ask, &v.files, &picked.frames, v.files.len())?;
        // The camera is locked, so the ground is one through the clip: a
        // frame where the figure or its shadow hides the ground's ends
        // takes the ground of the nearest frame that shows them.
        let frames: Vec<Rgba> = (picked.frames.iter())
            .map(|i| v.load(*i))
            .collect::<Result<_>>()?;
        let own: Vec<Option<lift::Ground>> = (frames.iter().zip(&masks))
            .map(|(f, m)| lift::ground(f, m))
            .collect();
        let plain = own.iter().flatten().count();
        let ground = |k: usize| {
            (0..own.len())
                .filter(|j| own[*j].is_some())
                .min_by_key(|j| j.abs_diff(k))
                .and_then(|j| own[j].as_ref())
        };
        let mut figures = Vec::new();
        for (k, ((i, m), f)) in picked.frames.iter().zip(&masks).zip(&frames).enumerate() {
            let l = lift::apply(f, m, ground(k), ask.shadow, ask.strands)
                .with_context(|| format!("frame {i}"))?;
            figures.push(
                l.figure
                    .ok_or_else(|| anyhow!("frame {i}: no subject was found in it"))?,
            );
            boxes.push(crate::clip_key::figure(&l.img, 1).unwrap_or(figures[k]));
            cleared.push(l.img);
        }
        said.push(match ground(0) {
            Some(g) => {
                let (w, h) = (frames[0].width, frames[0].height);
                let [top, low] =
                    [g.at(w / 2, 0), g.at(w / 2, h - 1)].map(|c| c.map(|v| v.round() as u8));
                format!(
                    "ground: plain, #{:02X}{:02X}{:02X} at the top and #{:02X}{:02X}{:02X} at the foot, measured in {plain} of the {} frames and taken from the nearest of them in the others; its colour is taken out of the figure's edge and the shadow on it is {}",
                    top[0], top[1], top[2], low[0], low[1], low[2],
                    frames.len(),
                    if ask.shadow { "kept as a darkening" } else { "left out" }
                )
            }
            None => "ground: not plain in any frame, so the mask alone cuts: no shadow is kept and the edge keeps the setting's colour".to_owned(),
        });
        lifted = Some(lift::fit(&figures, &boxes));
    }
    for i in picked.frames.iter().filter(|_| lift.is_none()) {
        let c = clear(&v.load(*i)?)?;
        // The crop box holds the part-clear edge too.
        let b = crate::clip_key::figure(&c, 1)
            .filter(|_| clip::solid(&c).is_some())
            .ok_or_else(|| anyhow!("frame {i} holds nothing once its background is clear"))?;
        if b[0] == 0 || b[1] == 0 || b[2] == c.width || b[3] == c.height {
            touches.push(i.to_string());
        }
        cleared.push(c);
        boxes.push(b);
    }
    if !touches.is_empty() && !whole {
        said.push(format!(
            "the figure touches the video's edge, so it may be cut off or the background is not clear: frame {}",
            touches.join(", ")
        ));
    }
    // The figure that is the still: the video's first frame when gp asked
    // for it to start there, else the clip's first picture.
    // A keyed frame's edge is pulled in and part clear: its figure's box
    // is of every pixel that is more than a trace.
    let of = match hued {
        Some(_) => crate::clip_key::figure(&clear(&first)?, 32),
        None => clip::solid(&clear(&first)?),
    }
    .unwrap_or(boxes[0]);
    let s = f64::from(p.pixels);
    let sb = clip::solid(&p.still.img).ok_or_else(|| anyhow!("the still has no solid pixel"))?;
    let sf = clip::foot(sb);
    let foot_at = [
        p.still.at[0] as f64 * s + sf[0],
        p.still.at[1] as f64 * s + sf[1],
    ];
    let height = match a.height {
        Some(h) if h > 0.0 => h * s,
        Some(h) => bail!("--height {h}: above 0"),
        None => f64::from(sb[3] - sb[1]),
    };
    // A clip on a backdrop is sized by its figure, found in its frames.
    let fit = match (lifted, on) {
        (Some(f), _) => {
            said.push(format!(
                "figure: what the masks show; it stands {} of the video's {} pixels tall, the median of {} frames, its feet on row {:.0} and its middle at column {:.0}",
                f.height,
                cleared[0].height,
                cleared.len(),
                f.foot[1],
                f.foot[0]
            ));
            Some(f)
        }
        (None, Some(w)) if !a.whole_frame => {
            let found = sized::find(&cleared, w);
            said.push(found.said);
            found.fit
        }
        _ => None,
    };
    let placing = match &fit {
        Some(f) => clip::placing(&[f.crop], f.foot, f.height, foot_at, height, p.pixels),
        None => clip::placing(
            &boxes,
            clip::foot(of),
            of[3] - of[1],
            foot_at,
            height,
            p.pixels,
        ),
    };
    let video = [cleared[0].width, cleared[0].height];
    if let Some(f) = &fit {
        said.extend(sized::said(f, &placing, video, a.height.is_some()));
    }
    let draw = |c: &Rgba| match fit {
        Some(_) => sized::draw(c, &placing),
        None => clip::draw(c, &placing),
    };
    let pictures: Vec<Rgba> = cleared.iter().map(draw).collect();
    for (img, i) in pictures.iter().zip(&picked.frames) {
        if clip::solid(img).is_none() {
            bail!("frame {i} is too small to draw at the still's size");
        }
    }
    // The clip's speed is a setting of the cut: the same pictures, held
    // shorter or longer, and the whole that much shorter or longer in
    // game frames.
    let n = pictures.len() as u64;
    let own = (picked.seconds * 60.0).round().max(1.0);
    for (flag, v) in [("speed", a.speed), ("beats", a.beats), ("bpm", a.bpm)] {
        if v.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
            bail!("--{flag}: a number above 0");
        }
    }
    let total = match (a.hold, a.beats, a.speed) {
        (Some(0), ..) => bail!("--hold 0: one game frame at least"),
        (Some(h), ..) => (h * n).max(n),
        (None, Some(b), _) => {
            let Some(bpm) = a.bpm else {
                bail!(
                    "--beats {b}: at what tempo? --bpm N, or the set's (gp theme actor moves defaults --bpm N)"
                );
            };
            ((b * 3600.0 / bpm).round() as u64).max(1)
        }
        (None, None, Some(x)) => ((own / x).round() as u64).max(1),
        (None, None, None) => (own as u64).max(n),
    };
    let speed = match (a.hold, a.beats.or(a.speed)) {
        (None, Some(_)) => own / total as f64,
        _ => 1.0,
    };
    // Under one game frame a picture, pictures are left out evenly.
    let keep: Vec<usize> = (0..total.min(n))
        .map(|k| (k * n / total.min(n)) as usize)
        .collect();
    let skipped = pictures.len() - keep.len();
    let (pictures, frames): (Vec<Rgba>, Vec<usize>) = if skipped == 0 {
        (pictures, picked.frames)
    } else {
        said.push(format!(
            "{skipped} of {n} pictures are skipped, evenly: at this speed each would be held under one game frame"
        ));
        (
            keep.iter().map(|k| pictures[*k].clone()).collect(),
            keep.iter().map(|k| picked.frames[*k]).collect(),
        )
    };
    let times = clip::timing(pictures.len(), total);
    said.push(format!(
        "every picture: crop box {},{} to {},{} of the video, {:.3} of its pixels to one of the theme's, foot at {:.1},{:.1}",
        placing.crop[0], placing.crop[1], placing.crop[2], placing.crop[3],
        placing.scale, placing.foot[0], placing.foot[1]
    ));
    said.push(format!(
        "{} by {} game pixels at {},{} from the body, {total} game frames in all{}",
        placing.size[0],
        placing.size[1],
        placing.at[0],
        placing.at[1],
        if a.looped {
            ", round and round"
        } else if a.stay {
            ", then its last picture stays"
        } else {
            ", once"
        }
    ));
    // A picture with its backdrop is solid all over: it has no figure's
    // box to measure.
    if fit.is_none() {
        let (h, colour) = clip::drift(&pictures, p.pixels);
        said.push(format!(
            "drift: the figure is {:.1} to {:.1} game pixels tall, and its mean colour moves {colour:.1} of 441 at most",
            h[0], h[1]
        ));
    }
    let made = Made {
        pictures,
        times,
        placing,
        frames,
        said: Vec::new(),
        fit,
        video,
        speed,
        own_seconds: picked.seconds,
        skipped,
        lift: lift.map(|l| l.by.kept()),
        no_shadow: lift.is_some_and(|l| !l.shadow),
        strands: lift.is_some_and(|l| l.strands),
    };
    said.push(format!(
        "length: {}{}",
        made.length_said(a.bpm),
        if a.hold.is_none() && a.beats.or(a.speed).is_none() {
            " (--speed N plays it faster or slower)"
        } else {
            ""
        }
    ));
    Ok(Made { said, ..made })
}

/// The clip's picture files, as art.txt names them.
fn files(p: &Plan, n: usize) -> Vec<String> {
    let theme = theme_of(p);
    let ext = theme.picture_format();
    (1..=n)
        .map(|k| format!("art/clips/{}/{k:02}.{ext}", p.name))
        .collect()
}

/// The theme's settings: the format and quality its pictures are written
/// in among them (`picture_format`, `picture_quality`).
fn theme_of(p: &Plan) -> layers::Theme {
    run_layers(p).map(|l| l.theme).unwrap_or_default()
}

/// Puts the clip on a version 2 actor's pose, in place of the one it had
/// from this command. `replace` takes the other clips' loops off the
/// pose first ([`one_loop`]).
fn put_pose(x: &mut Actor, name: &str, p: &Plan, m: &Made, on: (Option<u64>, bool, bool)) {
    let (every, stay, replace) = on;
    let gone = if replace {
        loops_on(x, name, &p.name)
    } else {
        Vec::new()
    };
    let files = files(p, m.pictures.len());
    if !x.poses.iter().any(|s| s.name == name) {
        x.poses.push(Shown {
            name: name.to_owned(),
            art: files[0].clone(),
            size: m.placing.size,
            at: m.placing.at,
            placed: true,
            ..Shown::default()
        });
    }
    let Some(s) = x.poses.iter_mut().find(|s| s.name == name) else {
        return;
    };
    // A pose that is its clip's first picture takes the new one's.
    let of_gone = |art: &str| gone.iter().any(|g| in_folder(art, g));
    if s.art.is_empty() || in_folder(&s.art, &p.name) || of_gone(&s.art) {
        s.art.clone_from(&files[0]);
        (s.size, s.at) = (m.placing.size, m.placing.at);
    }
    s.timed
        .retain(|d| !in_folder(&d.art, &p.name) && !of_gone(&d.art));
    let last = files.len() - 1;
    for (k, (art, (from, to))) in files.into_iter().zip(&m.times).enumerate() {
        s.timed.push(shown::Draw {
            art,
            size: m.placing.size,
            at: m.placing.at,
            from: Some(*from),
            to: Some(if stay && k == last { to + STAY } else { *to }),
            every,
            ..shown::Draw::default()
        });
    }
}

/// The clip as a behaviour of its actor.
fn as_behaviour(p: &Plan, m: &Made, every: u64, stay: bool) -> Behaviour {
    let (sprite, entity, play) = match &p.shows {
        Shows::Play { entity, name } => (String::new(), entity.clone(), name.clone()),
        Shows::Sprite(s) => (s.clone(), String::new(), String::new()),
        Shows::Pose(_) => Default::default(),
    };
    let last = m.pictures.len() - 1;
    Behaviour {
        name: p.name.clone(),
        actor: p.raw.name.clone(),
        what: format!("a clip of {} pictures from a video", m.pictures.len()),
        sprite,
        entity,
        play,
        every,
        frames: files(p, m.pictures.len())
            .into_iter()
            .zip(&m.times)
            .enumerate()
            .map(|(k, (art, (from, to)))| behaviour::Frame {
                art,
                size: m.placing.size,
                at: m.placing.at,
                from: Some(*from),
                to: Some(if stay && k == last { to + STAY } else { *to }),
                transform: None,
            })
            .collect(),
        ..Behaviour::default()
    }
}

/// The theme's art.txt with the clip on its records, and the record to
/// write.
enum Record {
    Actor(Box<Actor>),
    Behaviour(Box<Behaviour>),
}

/// The record the clip goes on and art.txt built with it. A theme with no
/// build plan has the lines of the clip put in place in its art.txt.
fn records(a: &ClipArgs, p: &mut Plan, m: &Made) -> Result<(Record, String)> {
    let every = a.looped.then(|| m.times.last().map_or(0, |t| t.1));
    let have = fs::read_to_string(p.f.dir.join("art.txt")).unwrap_or_default();
    let before = p.loaded.built(Stream::Art)?;
    if before.as_ref().is_some_and(|b| *b != have) {
        bail!(
            "{} is not what the theme's records make, and building it would lose what differs: gp theme build {} {} --check says what",
            p.f.dir.join("art.txt").display(),
            a.game,
            a.theme
        );
    }
    let record = match p.shows.clone() {
        Shows::Pose(name) => {
            let mut raw = p.raw.clone();
            let on = (every, a.stay, a.replace && a.looped);
            put_pose(&mut raw, &name, p, m, on);
            let mut actors = std::mem::take(&mut p.loaded.actors);
            if let Some(x) = actors.iter_mut().find(|x| x.name == raw.name) {
                put_pose(x, &name, p, m, on);
            }
            p.loaded.actors = actors;
            Record::Actor(Box::new(raw))
        }
        _ => {
            let b = as_behaviour(p, m, every.unwrap_or(0), a.stay);
            p.loaded.behaviours.retain(|x| x.name != b.name);
            p.loaded.behaviours.push(b.clone());
            p.loaded.behaviours.sort_by(|x, y| x.name.cmp(&y.name));
            let bad = behaviour::problems(std::slice::from_ref(&b), &p.loaded.resolved);
            if !bad.is_empty() {
                bail!("{}", bad.join("; "));
            }
            Record::Behaviour(Box::new(b))
        }
    };
    let art = match (p.loaded.built(Stream::Art)?, &record) {
        (Some(art), _) => art,
        (None, Record::Behaviour(b)) => {
            let mut lines: Vec<String> = have
                .lines()
                .filter(|l| !l.split_whitespace().any(|w| in_folder(w, &p.name)))
                .map(str::to_owned)
                .collect();
            lines.extend(behaviour::lines(b));
            lines.join("\n") + "\n"
        }
        (None, Record::Actor(_)) => bail!(
            "the theme has no build plan, so its actors' poses make no lines (gp theme build {} {} --take)",
            a.game,
            a.theme
        ),
    };
    let rules = gp_present::art::ArtRules::read(&art).map_err(|e| anyhow!("art.txt: {e}"))?;
    if let Some(l) = rules.skipped.first() {
        p.notes
            .push(format!("art.txt has a line gp passes over: {l:?}"));
    }
    Ok((record, art))
}

/// Writes the pictures, the record and art.txt. Gives the files written.
fn write(p: &Plan, m: &Made, record: &Record, art: &str) -> Result<Vec<PathBuf>> {
    let dir = p.f.dir.join("art/clips").join(&p.name);
    // The clip's folder is the command's own: an older clip's go.
    if dir.is_dir() {
        fs::remove_dir_all(&dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    fs::create_dir_all(&dir)?;
    let mut out = Vec::new();
    let theme = theme_of(p);
    for (img, file) in m.pictures.iter().zip(files(p, m.pictures.len())) {
        let to = p.f.dir.join(file);
        let bytes = theme.encoded(img).map_err(anyhow::Error::msg)?;
        fs::write(&to, bytes).with_context(|| format!("writing {}", to.display()))?;
        out.push(to);
    }
    out.push(
        match record {
            Record::Actor(a) => actor::write(&p.f.src, a),
            Record::Behaviour(b) => behaviour::write(&p.f.src, b),
        }
        .map_err(anyhow::Error::msg)?,
    );
    let to = p.f.dir.join("art.txt");
    fs::write(&to, art).with_context(|| format!("writing {}", to.display()))?;
    out.push(to);
    Ok(out)
}

/// The still at 4 pixels a game pixel, on the clip's own canvas where the
/// game draws it: what the pending page shows beside the clip.
fn beside(p: &Plan, m: &Made) -> Rgba {
    let (w, h) = (m.placing.size[0] as u32 * 4, m.placing.size[1] as u32 * 4);
    let mut out = Rgba::new(w, h);
    let s = i64::from(p.pixels);
    for y in 0..h {
        for x in 0..w {
            let to = |v: u32, k: usize| {
                (i64::from(v) * s + s / 2).div_euclid(4) + (m.placing.at[k] - p.still.at[k]) * s
            };
            let (sx, sy) = (to(x, 0), to(y, 1));
            let inside = sx >= 0
                && sy >= 0
                && sx < i64::from(p.still.img.width)
                && sy < i64::from(p.still.img.height);
            let c = if inside {
                p.still.img.get(sx as u32, sy as u32)
            } else {
                [0; 4]
            };
            out.set(x, y, if c[3] >= 128 { c } else { [255, 0, 255, 255] });
        }
    }
    out
}

/// Keeps the clip as a candidate of its cell and proposes it, so the
/// pending page shows it as one thing.
fn review(
    p: &Plan,
    m: &Made,
    film: &[u8],
    source: &str,
    paid: Option<&Paid>,
) -> Result<pose::Candidate> {
    let dir = p.run.join("poses").join(&p.cell);
    fs::create_dir_all(&dir)?;
    if pose::read(&p.run, &p.cell).is_none() {
        pose::write(
            &p.run,
            &pose::Record {
                cell: p.cell.clone(),
                character: p.raw.identity.clone().unwrap_or_else(|| p.raw.name.clone()),
                ..pose::Record::default()
            },
        )
        .map_err(anyhow::Error::msg)?;
    }
    let frame = pose::frame_path(&p.run, &p.cell);
    for at in [pose::original_path(&p.run, &p.cell), frame.clone()] {
        if let Some(dir) = at.parent() {
            fs::create_dir_all(dir)?;
        }
    }
    fs::write(pose::original_path(&p.run, &p.cell), beside(p, m).png())?;
    fs::write(frame, json!({"size": m.placing.size}).to_string())?;
    let mut tmp = tempfile::NamedTempFile::new()?;
    std::io::Write::write_all(&mut tmp, film)?;
    let total = m.times.last().map_or(0, |t| t.1);
    let list = |n: &[usize]| {
        n.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut settings: BTreeMap<String, String> = [
        (
            "clip",
            format!("{} pictures, {total} game frames", m.pictures.len()),
        ),
        ("source", source.to_owned()),
        ("frames", list(&m.frames)),
        ("crop", m.placing.crop.map(|n| n.to_string()).join(",")),
        ("scale", format!("{:.4}", m.placing.scale)),
        (
            "foot",
            format!("{:.1},{:.1}", m.placing.foot[0], m.placing.foot[1]),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    if let Some([start, frames]) = paid.and_then(|k| k.loop_cut) {
        settings.insert("loop_cut".to_owned(), format!("{start},{frames}"));
    }
    if let Some(n) = paid.and_then(|k| k.trails) {
        settings.insert("trails".to_owned(), n.to_string());
    }
    if let Some(f) = &m.fit {
        settings.insert("figure_fit".to_owned(), f.kept());
    }
    if let Some(l) = &m.lift {
        settings.insert("lift".to_owned(), l.clone());
    }
    if m.no_shadow {
        settings.insert("shadow".to_owned(), "none".to_owned());
    }
    if m.strands {
        settings.insert("strands".to_owned(), "kept".to_owned());
    }
    if (m.speed - 1.0).abs() > 1e-9 {
        settings.insert("speed".to_owned(), m.speed.to_string());
    }
    // The call's recipe, where the clip's video is a paid call's.
    let recipe = paid.map(|k| &k.recipe);
    settings.extend(
        recipe
            .into_iter()
            .flat_map(Recipe::settings)
            .map(|(k, v)| (k.to_owned(), v)),
    );
    let made = pose::Made {
        model: recipe.map_or("video", |r| r.model.as_str()),
        credits: paid.map_or(0, |k| k.credits),
        outline: None,
        prompt: recipe.map_or("", |r| r.prompt.as_str()),
        refs: Vec::new(),
    };
    let c = pose::add_candidate_sent(
        &p.run,
        &p.cell,
        tmp.path(),
        &made,
        Some(&pose::Sent {
            settings,
            references: recipe.map(|r| vec![r.still.clone()]).unwrap_or_default(),
            layers: recipe.map(|r| r.layers.clone()).unwrap_or_default(),
            own: recipe.and_then(|r| r.own.clone()),
            call: format!("clip:{}", p.cell),
            task: paid.map(|k| k.task.clone()).unwrap_or_default(),
            origin: "clip".to_owned(),
            ..pose::Sent::default()
        }),
    )
    .map_err(anyhow::Error::msg)?;
    gp_mcp::picture_tools::propose_in(
        &p.run,
        &p.cell,
        &c.sha256,
        &format!(
            "The clip of {} for {}: {} pictures over {total} game frames, at the game's speed. Judge the whole clip.",
            p.raw.name,
            p.name,
            m.pictures.len()
        ),
    )
    .map_err(anyhow::Error::msg)?;
    Ok(c)
}

pub fn run(a: &ClipArgs, paths: &Paths) -> Result<Outcome> {
    run_as(a, paths, Person::here())
}

/// [`run`], asking `person` for the yes to a paid call without `--yes`.
pub(crate) fn run_as(a: &ClipArgs, paths: &Paths, person: Person) -> Result<Outcome> {
    let mut p = plan(a, paths)?;
    let mut text = String::new();
    let mut out = json!({"clip": p.name, "cell": p.cell, "actor": p.raw.name});
    let given = a.video.is_some() || a.frames_dir.is_some() || a.task.is_some();
    let asked = a.words.is_some() || a.driver.is_some();
    // --redo alone: the clip's kept recipe, sent again as it was.
    let again = match (asked, given, a.redo) {
        (false, false, true) => Some(kept_recipe(&p)?),
        (false, false, false) => bail!(
            "say where the video comes from: --video, --frames-dir, --words, --move or --task, or --redo alone to send the clip's kept recipe again"
        ),
        _ => None,
    };
    let mut a = a.clone();
    if let Some(r) = again.as_ref().map(|k| &k.recipe) {
        (a.looped, a.stay) = (r.looped, a.stay && !r.looped);
    }
    let a = &a;
    one_loop(a, &p)?;
    let call = if !given && (asked || again.is_some()) {
        let s = sending(a, &p, paths, again.as_ref())?;
        let (t, v) = call_words(&p, &s, again.is_some());
        text.push_str(&t);
        out["call"] = v;
        // What the owner said of the round this one answers.
        let back = crate::theme_verdicts::last_sent_back(&p.run, Some(&p.f.src), &p.cell);
        if !back.is_empty() {
            let _ = writeln!(text, "  last round was sent back for: {}", back.join("; "));
            out["sent_back_for"] = json!(back);
        }
        // What the person's card says it costs (gp_mcp::asks::cost_of).
        out["dollars"] = json!(f64::from(s.call.credits) * rw::DOLLARS_PER_CREDIT);
        Some(s)
    } else {
        None
    };
    if a.dry_run && (call.is_some() || a.task.is_some()) {
        if let (Some(f), Some(s)) = (&a.preview, &call) {
            fs::write(f, &s.png).with_context(|| format!("writing {}", f.display()))?;
            let what = match s.driven {
                Some(_) => "the reference it sends",
                None => "the frame it starts from",
            };
            let _ = writeln!(text, "  {what}: {}", f.display());
        }
        // A clip played once is cut the frames its video follows its
        // driver late: how many, where the video is made already.
        if !a.looped && a.start.is_none() {
            let said = match (&call, &a.task) {
                (Some(s), _) => s.driven.is_some().then(|| driven::ONCE.to_owned()),
                (None, Some(t)) => ledger_recipe(&p, Some(t))
                    .filter(|k| k.recipe.driven_by.is_some())
                    .map(|k| -> Result<String> {
                        let Some(f) = task_file(&p, t, ".mp4") else {
                            return Ok(driven::ONCE.to_owned());
                        };
                        let cut = once_cut(&p, paths, &k, &f, a.settle)?;
                        out["trails"] = json!(cut.as_ref().map(|c| c.frames).unwrap_or(0));
                        Ok(cut.map_or_else(|| NOT_LATE.to_owned(), |c| c.said))
                    })
                    .transpose()?,
                (None, None) => None,
            };
            if let Some(said) = said {
                let _ = writeln!(text, "  {said}");
            }
        }
        for n in &p.notes {
            let _ = writeln!(text, "  note: {n}");
        }
        text.push_str("dry run: no call was made and nothing was written\n");
        out["dry_run"] = json!(true);
        return Ok(Outcome::ok(out, text));
    }
    if !a.dry_run {
        // The home's run is the theme's: made from its source's when the
        // home has none.
        crate::theme_pose::seeded(paths, &a.game, &a.theme, Some(&p.f.src));
        if pose::approved(&p.run, &p.cell) && !a.redo {
            bail!(
                "the clip {} is approved: it is made again only on the owner's word, with --redo",
                p.name
            );
        }
    }
    let mut paid = None;
    let video = match (&a.video, &a.frames_dir) {
        (Some(v), _) => Some(v.clone()),
        (_, Some(_)) => None,
        _ => {
            if let Some(c) = call.as_ref().map(|s| &s.call) {
                crate::theme_generate::spend_gate(a.yes, person)?.confirm(
                    &text,
                    &format!(
                        "Spend about {} credits ({})?",
                        c.credits,
                        dollars(c.credits)
                    ),
                )?;
            }
            let client = Client::new(&a.api, rw::load_key(&paths.home)?);
            fs::create_dir_all(&p.run)?;
            crate::theme_generate::lock(&p.run)?;
            let made = make_video(&client, &p, call.as_ref(), a.task.as_deref());
            crate::theme_generate::unlock(&p.run);
            let (task, file) = made.map_err(|x| anyhow!("{}", client.redact(&format!("{x:#}"))))?;
            let _ = writeln!(
                text,
                "task {task}: its video is {} (cut it again for nothing with --video)",
                file.display()
            );
            out["task"] = json!(task);
            if call.as_ref().is_some_and(|s| s.driven.is_some()) {
                let kept = driver_file(&p, &task);
                let _ = writeln!(text, "the driver as it was sent: {}", kept.display());
                out["driver"] = json!(kept);
            }
            paid = match &call {
                Some(s) => {
                    // The ground the person named is the character's now.
                    if let Some(who) = &s.ground.keep {
                        match layers::set_ground(&p.run, who, s.ground.name) {
                            Ok(()) => {
                                let _ =
                                    writeln!(text, "kept the ground {} for {who}", s.ground.name);
                            }
                            Err(e) => p.notes.push(format!("the ground was not kept: {e}")),
                        }
                    }
                    Some(Paid {
                        recipe: s.recipe.clone(),
                        task,
                        credits: s.call.credits,
                        loop_cut: None,
                        trails: None,
                        fit: None,
                    })
                }
                // A call taken up: its recipe is the ledger's.
                None => ledger_recipe(&p, Some(&task)),
            };
            Some(file)
        }
    };
    let (v, source) = match (&video, &a.frames_dir) {
        (Some(f), _) => (Frames::of_video(f)?, sha_of(&fs::read(f)?)),
        (None, Some(d)) => {
            if !(a.fps.is_finite() && a.fps > 0.0) {
                bail!("--fps {}: above 0", a.fps);
            }
            let v = Frames::of_dir(d, a.fps)?;
            let source = format!("{} PNGs", v.files.len());
            (v, source)
        }
        (None, None) => bail!("no video"),
    };
    // A video of the run's cut again: the recipe of the call that made
    // it, kept with this cut too, and nothing paid.
    if paid.is_none()
        && let Some(f) = &a.video
        && let Some(t) = task_of_video(&p, f)
    {
        paid = ledger_recipe(&p, Some(&t)).map(|k| Paid { credits: 0, ..k });
    }
    let fresh = call.is_some();
    let after = |e: anyhow::Error| match &video {
        Some(f) if fresh => e.context(format!(
            "the video is made and kept: cut it again for nothing with --video {}",
            f.display()
        )),
        _ => e,
    };
    // A clip that loops is cut where the video comes round, about one
    // turn long: the span a cut of this call's video kept before, else
    // the one whose last frame is nearest its first.
    let mut turned = a.clone();
    if let Some(k) = paid.as_mut()
        && k.recipe.driven_by.is_some()
        && a.looped
        && let Some(f) = &video
        && a.start.is_none()
        && a.end.is_none()
    {
        let before = pose::candidates(&p.run, &p.cell)
            .iter()
            .rev()
            .filter(|c| c.task == k.task)
            .find_map(|c| {
                let (s, n) = c.settings.get("loop_cut")?.split_once(',')?;
                Some([s.parse().ok()?, n.parse().ok()?])
            });
        // A call paid before a phrase's clip was cut on its beat kept
        // no word of it: the library says whether its move is a phrase's.
        if let (Some(t), Some(d)) = (k.recipe.turns.as_mut(), k.recipe.driven_by.as_ref())
            && t.played > 1
        {
            t.on_beat = !a.smallest_seam
                && (t.on_beat
                    || crate::moves::driver::find(paths, &d.name, false).is_ok_and(|m| m.phrase));
        }
        let driver = (k.recipe.driven_by.as_ref())
            .and_then(|d| crate::moves::driver::find(paths, &d.name, false).ok())
            .map(|d| d.video);
        if let Some(l) =
            driven::loop_cut(&k.recipe, f, a.settle, before, driver.as_deref()).map_err(after)?
        {
            (turned.start, turned.end) = (Some(l.from), Some(l.to));
            turned.first = l.first;
            k.loop_cut = Some([l.cut.start, l.cut.frames]);
            out["loop"] = json!({"start": l.cut.start, "frames": l.cut.frames, "of": l.cut.of,
                "seam": l.cut.seam, "first": l.cut.first, "again": l.cut.again,
                "from": l.from, "to": l.to});
            p.notes.push(l.said);
        }
    }
    // A clip played once starts the frames its video follows its driver
    // late: what a cut of this call's video measured before, else what
    // this one measures. --start says another.
    if let Some(k) = paid.as_mut()
        && k.recipe.driven_by.is_some()
        && !a.looped
        && let Some(f) = &video
        && a.start.is_none()
    {
        match once_cut(&p, paths, k, f, a.settle).map_err(after)? {
            Some(c) => {
                turned.start = Some(c.start);
                k.trails = Some(c.frames);
                out["trails"] = json!({"frames": c.frames, "start": c.start, "again": c.again});
                p.notes.push(c.said);
            }
            None => p.notes.push(NOT_LATE.to_owned()),
        }
    }
    // The speed an earlier cut of this call's video kept is taken again,
    // unless this cut says its own.
    if let Some(k) = &paid
        && a.speed.is_none()
        && a.beats.is_none()
        && a.hold.is_none()
        && let Some(x) = pose::candidates(&p.run, &p.cell)
            .iter()
            .rev()
            .find(|c| c.task == k.task)
            .and_then(|c| c.settings.get("speed")?.parse::<f64>().ok())
    {
        turned.speed = Some(x);
        p.notes.push(format!(
            "speed: the clip's earlier cut kept it, {} (--speed 1 for the video's own)",
            (x * 1000.0).round() / 1000.0
        ));
    }
    let a = &turned;
    if let Some(k) = paid.as_mut().filter(|k| k.recipe.whole()) {
        k.fit = pose::candidates(&p.run, &p.cell)
            .iter()
            .rev()
            .filter(|c| c.task == k.task)
            .find_map(|c| sized::Fit::read(c.settings.get("figure_fit")?));
    }
    // A move's video starts where the move does, not on the still, and a
    // clip on a backdrop of its own has no ground to cut away.
    let recipe = paid.as_ref().map(|k| &k.recipe);
    let driven = recipe.is_some_and(|r| r.driven_by.is_some());
    // A clip on a backdrop: the figure an earlier cut of this call's
    // video was sized by is taken again.
    let on = paid
        .as_ref()
        .filter(|k| k.recipe.whole())
        .map(|k| sized::Whole {
            picture: k.recipe.backdrop_picture.as_ref(),
            src: &p.f.src,
            kept: k.fit.clone(),
        });
    // The figure is lifted as this cut says, else as the clip's earlier
    // cut of this call's video kept.
    let by = match (&a.lift, &a.lift_masks, &paid) {
        (None, None, Some(k)) => pose::candidates(&p.run, &p.cell)
            .iter()
            .rev()
            .find(|c| c.task == k.task)
            .and_then(|c| lift::By::of_kept(c.settings.get("lift")?))
            .inspect(|by| {
                p.notes.push(format!(
                    "lift: the clip's earlier cut kept it, by {} (--lift none to leave the ground in)",
                    by.said()
                ));
            }),
        _ => lift::By::read(a.lift.as_deref(), a.lift_masks.as_deref())?,
    };
    // The shadow is left out when this cut says so, or the clip's earlier
    // cut of this call's video left it out.
    let bare = a.no_shadow
        || paid.as_ref().is_some_and(|k| {
            (pose::candidates(&p.run, &p.cell).iter().rev())
                .find(|c| c.task == k.task)
                .is_some_and(|c| c.settings.get("shadow").is_some_and(|s| s == "none"))
        });
    let strands = a.strands
        || paid.as_ref().is_some_and(|k| {
            (pose::candidates(&p.run, &p.cell).iter().rev())
                .find(|c| c.task == k.task)
                .is_some_and(|c| c.settings.contains_key("strands"))
        });
    let ask = by.map(|by| lift::Ask {
        by,
        home: paths.home.clone(),
        shadow: !bare,
        strands,
    });
    let m = cut(
        a,
        &p,
        &v,
        (fresh || a.task.is_some()) && !driven,
        on.as_ref(),
        driven,
        ask.as_ref(),
    )
    .map_err(after)?;
    out["lift"] = json!(m.lift);
    out["figure"] = json!(m.fit.as_ref().map(|f| json!({
        "crop": f.crop, "height": f.height, "foot": f.foot,
        "share": f64::from(f.height) / f64::from(m.video[1]),
        "enlarged": 1.0 / m.placing.scale,
    })));
    let (record, art) = records(a, &mut p, &m).map_err(after)?;
    let film = clip::film(&m.pictures, &m.times, [255, 0, 255])?;
    let _ = writeln!(text, "{}:", p.name);
    for s in m.said.iter().chain(p.notes.iter().map(|n| n as _)) {
        let _ = writeln!(text, "  {s}");
    }
    // What the clip costs to load: its pictures as the PNGs they are kept as.
    let bytes: usize = m.pictures.iter().map(|i| i.png().len()).sum();
    let seconds = m.seconds();
    let _ = writeln!(
        text,
        "  {} pictures, {:.1} a second, {:.1} MB as PNG",
        m.pictures.len(),
        m.pictures.len() as f64 / seconds.max(1.0 / 60.0),
        bytes as f64 / 1e6
    );
    out["bytes"] = json!(bytes);
    out["seconds"] = json!(m.seconds());
    out["speed"] = json!(m.speed);
    out["length"] = json!(m.length_said(a.bpm));
    out["bpm"] = json!(a.bpm);
    out["beats"] = json!(a.bpm.map(|b| m.seconds() * b / 60.0));
    out["skipped"] = json!(m.skipped);
    out["pictures"] = json!(m.pictures.len());
    out["frames"] = json!(m.frames);
    out["placing"] = json!(m.placing);
    out["times"] = json!(m.times);
    out["files"] = json!(files(&p, m.pictures.len()));
    out["notes"] = json!(p.notes);
    out["dry_run"] = json!(a.dry_run);
    if let Some(f) = &a.preview {
        fs::write(f, &film).with_context(|| format!("writing {}", f.display()))?;
        let _ = writeln!(text, "  the clip as it plays: {}", f.display());
    }
    if a.dry_run {
        text.push_str("dry run: nothing was written\n");
        return Ok(Outcome::ok(out, text));
    }
    let wrote = write(&p, &m, &record, &art)?;
    let c = review(&p, &m, &film, &source, paid.as_ref())?;
    let _ = writeln!(
        text,
        "wrote {} pictures to {}, {} and art.txt; nothing is committed\n{} round {} ({}) waits on the pending page as one clip (gp theme pending {} {}). Nothing is approved: the owner says.\nnext: gp theme actor check {} {} and gp theme look check",
        m.pictures.len(),
        p.f.dir.join("art/clips").join(&p.name).display(),
        wrote[m.pictures.len()].display(),
        p.cell,
        c.round,
        pose::sha12(&c.sha256),
        a.game,
        a.theme,
        a.game,
        a.theme,
    );
    out["wrote"] = json!(wrote);
    out["round"] = json!(c.round);
    out["sha256"] = json!(c.sha256);
    Ok(Outcome::ok(out, text))
}
