//! `gp move` (docs/moves.md; GitHub issue 379): a library of moves, the
//! videos of a performer that later drive a character. Each move is a
//! folder of the library, `$GP_HOME/moves/NAME/`: the video as it came
//! (`source.EXT`), its record (`move.toml`) and, for one fetched from a
//! link, yt-dlp's `info.json`. The library is never inside a git work
//! tree: nothing of it goes in a repo.
//!
//! The record keeps where the video came from, who may use it
//! ([`Rights`]), what gp measured of it ([`measure`]) and what a reviewer
//! said of it ([`Review`]). `gp move list` ranks the moves by how well
//! each would drive a character ([`score`]). A move drives a character's
//! clip through [`driver`] (`gp theme pose clip --move`). A move may keep
//! a plain render of itself, its rig ([`rig`]), which is then what is
//! measured and what drives.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::{Args, Subcommand, ValueEnum};
use gp_evidence::Paths;
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Outcome;

mod bars;
pub(crate) mod capture;
pub(crate) mod chart;
mod chart_make;
pub(crate) mod driver;
mod ends;
mod fill;
pub(crate) mod measure;
mod onsets;
pub(crate) mod phrase;
pub(crate) mod rig;
pub(crate) mod routine;
pub(crate) mod song;
#[cfg(test)]
mod tests;

use measure::Measures;

/// The record's format line.
pub const FORMAT: &str = "gp-move 1";
/// The record's file in a move's folder.
pub const RECORD: &str = "move.toml";
/// The downloader a link is fetched with.
const YT_DLP: &str = "yt-dlp";
/// The length a driver should have, in seconds.
const SHORTEST: f64 = 3.0;
const LONGEST: f64 = 30.0;
/// A median sharpness under this is soft.
const SOFT_MEDIAN: f64 = 40.0;
/// More blurred frames than this share loses points.
const SOFT_SHARE: f64 = 0.25;

#[derive(Args)]
pub struct MoveArgs {
    /// The library's folder (default: $GP_HOME/moves). Refused inside a
    /// git work tree: nothing of the library goes in a repo.
    #[arg(long, global = true)]
    pub library: Option<PathBuf>,
    #[command(subcommand)]
    pub cmd: MoveCmd,
}

/// Who may use a move.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rights {
    /// The person's own video.
    Mine,
    /// Used under a licence.
    Licensed,
    /// Its owner was asked and hasn't answered.
    Asked,
    #[default]
    Unknown,
}

impl Rights {
    fn word(self) -> &'static str {
        match self {
            Rights::Mine => "mine",
            Rights::Licensed => "licensed",
            Rights::Asked => "asked",
            Rights::Unknown => "unknown",
        }
    }
}

/// Whether a video is a dance's first, or someone's own take on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Original,
    Remake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum YesNo {
    Yes,
    No,
}

/// What a move is about, as `add` and `set` take it.
#[derive(Args, Default)]
pub struct About {
    /// The style of dance, a genre: the library is sorted by it.
    #[arg(long)]
    pub style: Option<String>,
    /// The one dance it is, when it has a name.
    #[arg(long)]
    pub dance: Option<String>,
    /// Whether it is the dance's first video or a remake.
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// Who may use it (default: unknown). A move marked unknown or asked
    /// is for trials only.
    #[arg(long, value_enum)]
    pub rights: Option<Rights>,
    /// A note, added to the record's.
    #[arg(long)]
    pub note: Vec<String>,
    /// A tag, added to the record's.
    #[arg(long)]
    pub tag: Vec<String>,
}

#[derive(Subcommand)]
pub enum MoveCmd {
    /// Add a video to the library as a move and measure it. A file is
    /// copied in. A link is fetched with yt-dlp, one video at a time: a
    /// playlist, a channel or a search is refused. A motion-capture file
    /// (.fbx, .bvh) is drawn by Blender as a plain figure from its
    /// skeleton, and that video is the move's. A phrase file (.toml)
    /// joins pieces of several takes on a beat into one figure's video.
    Add {
        /// A video file, a motion-capture file (.fbx, .bvh), a phrase
        /// file (.toml), or a post's link (http or https).
        source: String,
        /// For a motion-capture file: the animation of it to draw. With
        /// none, a file of one take uses it and a file of many lists them.
        #[arg(long, value_name = "NAME")]
        take: Option<String>,
        /// The move's name: lower-case letters, digits, - and _.
        #[arg(long)]
        name: String,
        #[command(flatten)]
        about: About,
        /// For a phrase file: a build file (.toml) to draw its figure in,
        /// in place of the phrase's own: `legs`, `arms`, `trunk`, `head`,
        /// `width` and `limbs` against a person's, and `tail`, a share of
        /// the figure's height.
        #[arg(long, value_name = "FILE")]
        build: Option<PathBuf>,
        /// Print what would be fetched and written. Nothing is fetched or
        /// written.
        #[arg(long)]
        dry_run: bool,
    },
    /// Measure a move again and write its record: length, size, rate,
    /// sound, cuts, camera, blur, motion, the performer's box, beats and
    /// the loops: the spans that end in the pose they start in.
    Measure {
        name: String,
        /// The shortest loop to look for, in seconds.
        #[arg(long, default_value_t = measure::LOOP_MIN)]
        min: f64,
    },
    /// Set what a reviewer sees and gp can't measure (people, whole body,
    /// face) and what the move is about.
    Set {
        name: String,
        /// How many people are in the picture.
        #[arg(long)]
        people: Option<u32>,
        /// Whether the performer's whole body stays in the picture.
        #[arg(long, value_enum)]
        whole_body: Option<YesNo>,
        /// Whether the performer's face shows.
        #[arg(long, value_enum)]
        face: Option<YesNo>,
        #[command(flatten)]
        about: About,
    },
    /// Draw a move's contact sheet, 16 frames with their times, the
    /// performer's box and the loops each is in, for judging people,
    /// whole body and face at a glance.
    Sheet {
        name: String,
        /// The PNG to write (default: sheet.png in the move's folder),
        /// outside any git work tree.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Score every take of a motion-capture file as a piece of a phrase
    /// at a tempo: how evenly its peaks are spaced, the kind of peak
    /// that is, how often one lands and how fast the take then plays.
    /// Nothing is drawn or added.
    Takes {
        /// A motion-capture file (.fbx, .bvh).
        file: PathBuf,
        /// The tempo, in beats a minute.
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        /// A CSV file to write the table to.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Find a song's beats from its sound and write them as a file a
    /// game keeps. A file of the person's taps anchors the grid: each
    /// tap is a beat.
    Beats {
        /// The song, a sound file.
        song: PathBuf,
        /// The person's taps, as `gp move tap`'s page saves them.
        #[arg(long)]
        taps: Option<PathBuf>,
        /// The tempo, in beats a minute, in place of the one found.
        #[arg(long)]
        bpm: Option<f64>,
        /// How late a tap is taken to be, in seconds.
        #[arg(long, default_value_t = 0.05)]
        late: f64,
        /// The file to write (default: SONG.beats.toml beside the song).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// A song's bars, from its bass: which beat of every four the kick
    /// falls on, and the stretches of whole bars where the bass is out.
    Bars {
        /// The song, a sound file.
        song: PathBuf,
        /// The song's beats, a file of `gp move beats`.
        #[arg(long)]
        beats: PathBuf,
        /// A file to write the bars to, for a game to keep.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// A song's onsets by band: how sharply the low, the middle and the
    /// high of the sound come in at each quarter of a beat, and how loud
    /// each bar is, written as a file a game keeps.
    Onsets {
        /// The song, a sound file.
        song: PathBuf,
        /// The song's beats, a file of `gp move beats`.
        #[arg(long)]
        beats: PathBuf,
        /// The song's bars, a file of `gp move bars`: a bar starts on
        /// its beat with the kick. Without it, on the first beat.
        #[arg(long)]
        bars: Option<PathBuf>,
        /// The file to write (default: SONG.onsets.toml beside the song).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Make a chart of taps from a song's beats and onsets, by level:
    /// the same file for the same song, files, level and seed.
    Chart {
        /// The song, a sound file.
        song: PathBuf,
        /// The song's beats, a file of `gp move beats`.
        #[arg(long)]
        beats: PathBuf,
        /// The song's bars, a file of `gp move bars`: where a bar starts
        /// and where the bass is out, which thins the taps.
        #[arg(long)]
        bars: Option<PathBuf>,
        /// The song's onsets, a file of `gp move onsets`. Without it the
        /// song is measured as that command does.
        #[arg(long)]
        onsets: Option<PathBuf>,
        /// A routine: each of its turns starts with a tap, and the taps
        /// stop at its end.
        #[arg(long)]
        routine: Option<PathBuf>,
        /// How hard the chart is.
        #[arg(long, value_enum)]
        level: chart_make::Level,
        /// The number that settles what the rules leave open.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// The chart to write.
        #[arg(long)]
        out: PathBuf,
    },
    /// Write a page that plays a song and keeps the person's taps on its
    /// beats, with the song copied beside it.
    Tap {
        /// The song, a sound file.
        song: PathBuf,
        /// The folder to write tap.html and the song's copy in.
        #[arg(long)]
        out: PathBuf,
    },
    /// Show moves side by side over a stretch of a song, each named and
    /// going round, with a mark on each beat: a video for choosing moves
    /// by watching.
    Watch {
        /// The moves, by name.
        #[arg(required = true)]
        names: Vec<String>,
        /// The song, a sound file.
        #[arg(long)]
        song: PathBuf,
        /// Where in the song the sheet starts, in seconds.
        #[arg(long, default_value_t = 0.0)]
        from: f64,
        /// How long the sheet is, in seconds.
        #[arg(long, default_value_t = 20.0)]
        seconds: f64,
        /// The song's beats, a file of `gp move beats`.
        #[arg(long, conflicts_with = "bpm")]
        beats: Option<PathBuf>,
        /// The tempo, in beats a minute, with a beat at the sheet's start.
        #[arg(long)]
        bpm: Option<f64>,
        /// How far the figures lead the song, in seconds.
        #[arg(long, default_value_t = 0.0)]
        lead: f64,
        /// The video to write, outside any git work tree.
        #[arg(long)]
        out: PathBuf,
    },
    /// A routine: which actor does which move when, over a song. Checks
    /// the file against the library and says its turns. With --out it
    /// draws the routine over the song on the moves' plain figures. With
    /// --table it writes the routine as the tables a game plays it from,
    /// and with --theme says which of a theme's clips are as long as the
    /// moves' rounds. With --game it says what of the game's authored.toml
    /// the tables would change, and with --write changes it.
    Routine {
        /// The routine file.
        file: PathBuf,
        /// Where in the song the video starts, in seconds (default: the
        /// routine's start).
        #[arg(long, requires = "out")]
        from: Option<f64>,
        /// How long the video is, in seconds (default: to the routine's
        /// end).
        #[arg(long, requires = "out")]
        seconds: Option<f64>,
        /// The video to write, outside any git work tree.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Write the routine as the two tables a game plays it from, in
        /// whole frames and pixels, as assets for the game's
        /// authored.toml.
        #[arg(long, value_name = "FILE")]
        table: Option<PathBuf>,
        /// The game the tables are for: they are made for its picture and
        /// frame rate, its actors' entity's `plays` name the moves, and
        /// what of it they don't fit is said.
        #[arg(long, value_name = "DIR", requires = "table")]
        game: Option<PathBuf>,
        /// A theme of the game: says, for each of the actors' entities and
        /// each move, the theme's clip of it (its `#+ play` lines) and
        /// whether it is as long as the move's round.
        #[arg(long, value_name = "DIR", requires = "game")]
        theme: Option<PathBuf>,
        /// Put the tables in the game's authored.toml, in the place of its
        /// own `routine_places` and `routine_turns` or at its end. Without
        /// it the lines that would change are said and nothing of the game
        /// is written.
        #[arg(long, requires = "game")]
        write: bool,
    },
    /// List the moves, the best driver first, each with why it loses
    /// points.
    List {
        /// Only moves with one of these rights: mine,licensed.
        #[arg(long, value_enum, value_delimiter = ',')]
        rights: Vec<Rights>,
        /// Only moves of this style.
        #[arg(long)]
        style: Option<String>,
        /// Only moves with this tag.
        #[arg(long)]
        tag: Option<String>,
    },
    /// Show a move's whole record.
    Show { name: String },
    /// Cut a span of a move out as a new move, encoded again with its
    /// sound. The new move keeps which move and span it came from.
    Trim {
        name: String,
        /// The span's start, in seconds.
        #[arg(long, requires = "to", conflicts_with = "best")]
        from: Option<f64>,
        /// The span's end, in seconds.
        #[arg(long, requires = "from")]
        to: Option<f64>,
        /// Pick the span of this many seconds with no cut, the steadiest
        /// camera and the sharpest frames.
        #[arg(long)]
        best: Option<f64>,
        /// Cut the Nth best loop the measure found (default the best): a
        /// span that ends in the pose it starts in.
        #[arg(
            long = "loop",
            num_args = 0..=1,
            default_missing_value = "1",
            conflicts_with_all = ["from", "best"]
        )]
        looped: Option<usize>,
        /// Cut from the moment nearest the start to the moment nearest
        /// the end where the figure is in the pose of this group of the
        /// style's last gp move ends (default A, the largest). For a move
        /// on a plain background.
        #[arg(
            long,
            value_name = "GROUP",
            num_args = 0..=1,
            default_missing_value = "A",
            conflicts_with_all = ["from", "best", "looped"]
        )]
        to_pose: Option<String>,
        /// With --to-pose: how far from each end a moment is looked for,
        /// in seconds.
        #[arg(long, default_value_t = ends::REACH, requires = "to_pose")]
        reach: f64,
        /// Slow the span to fill this many seconds, the frames between
        /// made by motion at the move's frame rate. Its sound is dropped.
        #[arg(long, value_name = "SECONDS")]
        fill: Option<f64>,
        /// The new move's name.
        #[arg(long = "as")]
        new: String,
    },
    /// Compare the pose each move starts in and the pose it ends in
    /// across moves: the ends that are alike as groups, the moves that
    /// can follow each other, and each move's ends kept in its record.
    Ends {
        /// The moves (default: every move of the library, or of --style).
        names: Vec<String>,
        /// Only moves of this style.
        #[arg(long)]
        style: Option<String>,
        /// Two ends are alike under this many times the usual step
        /// between two frames (default: 3.5 for figures on a plain
        /// background, 3 for the small copies of the box on any other).
        #[arg(long)]
        within: Option<f64>,
        /// For an end in no group: how far from it a moment in a group's
        /// pose is looked for, in seconds.
        #[arg(long, default_value_t = ends::REACH)]
        reach: f64,
        /// A contact sheet to write, a PNG outside any git work tree: one
        /// row a group, each end's frame from its video.
        #[arg(long)]
        sheet: Option<PathBuf>,
    },
    /// Render a move on a plain figure over white, one paid call to
    /// Viggle that the move's video is sent to, and keep the render in
    /// the move's folder as its rig: what the move is then measured and
    /// driven from.
    Rig {
        name: String,
        /// The figure's picture (default: the library's own figure.png,
        /// which gp move figure keeps).
        #[arg(long, value_name = "FILE")]
        figure: Option<PathBuf>,
        /// Take up a render already paid for by its id, with no new call.
        #[arg(long, value_name = "ID")]
        render: Option<String>,
        /// Make the rig anew though the move has a current one.
        #[arg(long)]
        again: bool,
        /// Print the seconds, the credits, what is sent and the move's
        /// rights, and make no call.
        #[arg(long)]
        dry_run: bool,
        /// Yes to the cost and to sending the video.
        #[arg(long)]
        yes: bool,
    },
    /// Keep a picture as the library's figure, the plain figure every
    /// rig is rendered on. With no file, say which it has.
    Figure {
        /// A PNG of the figure.
        file: Option<PathBuf>,
    },
    /// Remove a move's folder. Without --yes it lists what it would
    /// remove and removes nothing.
    Drop {
        name: String,
        #[arg(long)]
        yes: bool,
    },
}

/// The move and span a trimmed move was cut from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Parent {
    pub name: String,
    /// The parent's video, by its sha256.
    pub sha256: String,
    pub start: f64,
    pub end: f64,
    /// The span is a loop of the parent's, with this seam.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_seam: Option<f64>,
    /// The span starts and ends in a kept group's pose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<ends::Posed>,
    /// The span plays this many times slower, the frames between made
    /// by motion (`--fill`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slowed: Option<f64>,
}

/// What a reviewer says of a move. Unset is not known.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Review {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole_body: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_visible: Option<bool>,
}

/// A move's record, `move.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Move {
    pub format: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub platform: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub poster: String,
    /// The day it was posted, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub posted: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dance: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    #[serde(default)]
    pub rights: Rights,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// The day it was added.
    pub added: String,
    /// The video's file in the move's folder, and its sha256.
    pub file: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Parent>,
    #[serde(default)]
    pub review: Review,
    pub measures: Measures,
    /// The spans that loop, the best first.
    #[serde(default, rename = "loop", skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<measure::Loop>,
    /// The groups its two ends are in, as `gp move ends` last found them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<ends::Kept>,
    /// Its rig: a plain render of it, kept in its folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig: Option<rig::Rig>,
    /// The motion-capture file and take it was drawn from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<capture::Capture>,
    /// The phrase of takes it was joined from, with what was measured of
    /// each piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phrase: Option<phrase::Phrase>,
}

impl Move {
    fn read(dir: &Path) -> Result<Self> {
        let f = dir.join(RECORD);
        let text = fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))?;
        toml::from_str(&text).with_context(|| format!("{} is no move's record", f.display()))
    }

    fn write(&self, dir: &Path) -> Result<()> {
        let f = dir.join(RECORD);
        fs::write(&f, toml::to_string(self)?).with_context(|| format!("writing {}", f.display()))
    }

    /// Measures its video in its folder `dir`, the loops of `min`
    /// seconds or more with it, and its rig when it has one.
    fn measured(&mut self, dir: &Path, min: f64) -> Result<()> {
        let (m, s) = measure::measure(&dir.join(&self.file))?;
        self.loops = s.loops(&m, min);
        self.measures = m;
        if let Some(r) = self.rig.as_mut().filter(|r| dir.join(&r.file).is_file()) {
            r.measured(dir, min)?;
        }
        Ok(())
    }

    /// The loops a cut is chosen from: its current rig's, else its own.
    fn loops_seen(&self, dir: &Path) -> (&[measure::Loop], bool) {
        match self.rigged(dir) {
            Some(r) => (&r.loops, true),
            None => (&self.loops, false),
        }
    }

    fn tell(&mut self, a: &About) {
        if let Some(s) = &a.style {
            self.style = s.trim().to_owned();
        }
        if let Some(d) = &a.dance {
            self.dance = d.trim().to_owned();
        }
        if a.kind.is_some() {
            self.kind = a.kind;
        }
        if let Some(r) = a.rights {
            self.rights = r;
        }
        self.notes.extend(a.note.iter().cloned());
        for t in &a.tag {
            if !self.tags.contains(t) {
                self.tags.push(t.clone());
            }
        }
    }
}

/// The library's folder: the one given, else the home's. Refused inside
/// a git work tree.
fn library(given: Option<&Path>, paths: &Paths) -> Result<PathBuf> {
    let dir = given.map_or_else(|| paths.home.join("moves"), Path::to_path_buf);
    outside_git(&dir, "the library")?;
    Ok(dir)
}

pub(crate) fn outside_git(path: &Path, what: &str) -> Result<()> {
    if let Some(repo) = gp_evidence::paths::enclosing_git_work_tree(path) {
        bail!(
            "{what} ({}) is inside the git work tree at {}: nothing of the moves library goes in a repo",
            path.display(),
            repo.display()
        );
    }
    Ok(())
}

fn named(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        bail!("{name:?} is no move's name: lower-case letters, digits, - and _, 64 at most");
    }
    Ok(())
}

/// A move's folder, which must be there.
fn folder(root: &Path, name: &str) -> Result<PathBuf> {
    named(name)?;
    let dir = root.join(name);
    if !dir.join(RECORD).is_file() {
        bail!(
            "no move {name} in {}: gp move list has the moves",
            root.display()
        );
    }
    Ok(dir)
}

/// A new move's folder, which must not be there.
fn free(root: &Path, name: &str) -> Result<PathBuf> {
    named(name)?;
    let dir = root.join(name);
    if dir.exists() {
        bail!(
            "the move {name} is there already ({}): another name, or gp move drop {name} --yes",
            dir.display()
        );
    }
    Ok(dir)
}

fn is_link(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}

/// yt-dlp's arguments for asking what a link is, with no download.
fn asks(link: &str) -> Vec<String> {
    ["--no-playlist", "--flat-playlist", "--dump-single-json"]
        .iter()
        .map(|s| (*s).to_owned())
        .chain(["--no-warnings".to_owned(), "--".to_owned(), link.to_owned()])
        .collect()
}

/// yt-dlp's arguments for fetching a link's one video into a folder,
/// with its info.
fn fetches(link: &str, into: &Path) -> Vec<String> {
    vec![
        "--no-playlist".to_owned(),
        "--write-info-json".to_owned(),
        "--no-progress".to_owned(),
        "-o".to_owned(),
        into.join("source.%(ext)s").display().to_string(),
        "--".to_owned(),
        link.to_owned(),
    ]
}

/// A link's one video fetched into `into` as `source.EXT`, with yt-dlp's
/// `info.json`: the video's file and the info.
fn fetch(program: &str, link: &str, into: &Path) -> Result<(PathBuf, serde_json::Value)> {
    let run = |args: Vec<String>| -> Result<Vec<u8>> {
        let o = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| {
                anyhow!(
                    "{program} can't be run ({e}): a link is fetched with yt-dlp. Install it (brew install yt-dlp, or pipx install yt-dlp), or download the video yourself and give its file"
                )
            })?;
        if !o.status.success() {
            bail!(
                "{program} can't fetch {link}: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        Ok(o.stdout)
    };
    let what: serde_json::Value = serde_json::from_slice(&run(asks(link))?)
        .with_context(|| format!("{program}'s answer about {link}"))?;
    if what["_type"] == "playlist" || what["entries"].is_array() {
        bail!(
            "{link} is a playlist, a channel or a search: a move is one video, fetched one at a time. Give one post's link"
        );
    }
    run(fetches(link, into))?;
    let info = into.join("source.info.json");
    let text = fs::read_to_string(&info).with_context(|| format!("reading {}", info.display()))?;
    fs::rename(&info, into.join("info.json"))?;
    let video = fs::read_dir(into)?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("source."))
        })
        .ok_or_else(|| anyhow!("{program} wrote no video for {link}"))?;
    Ok((video, serde_json::from_str(&text)?))
}

/// What the record takes from yt-dlp's info.
fn told(m: &mut Move, info: &serde_json::Value) {
    let s = |keys: &[&str]| {
        keys.iter()
            .filter_map(|k| info[*k].as_str())
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .to_owned()
    };
    m.platform = s(&["extractor_key", "extractor"]).to_lowercase();
    m.poster = s(&["uploader", "channel", "uploader_id"]);
    m.title = s(&["title"]);
    let d = s(&["upload_date"]);
    if d.len() == 8 && d.is_ascii() {
        m.posted = format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]);
    }
}

fn sha_of(file: &Path) -> Result<String> {
    let b = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    Ok(gp_theme::format::sha256_hex(&b))
}

/// A folder beside the moves that a new one is made in, then named: a
/// move is whole or not there.
fn making(root: &Path) -> Result<tempfile::TempDir> {
    fs::create_dir_all(root).with_context(|| format!("making {}", root.display()))?;
    Ok(tempfile::Builder::new()
        .prefix(".making-")
        .tempdir_in(root)?)
}

/// The move in `tmp` measured, its record written, and the folder named.
fn land(mut m: Move, tmp: tempfile::TempDir, video: &Path, dir: &Path) -> Result<Move> {
    m.format = FORMAT.to_owned();
    m.added = gp_cli_kit::dates::today();
    m.file = video
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    m.sha256 = sha_of(video)?;
    // A rig cut with the move is of the move's new video.
    if let Some(r) = &mut m.rig {
        r.source.clone_from(&m.sha256);
    }
    m.measured(tmp.path(), measure::LOOP_MIN)?;
    m.write(tmp.path())?;
    fs::rename(tmp.keep(), dir).with_context(|| format!("naming {}", dir.display()))?;
    Ok(m)
}

fn add(
    root: &Path,
    source: &str,
    name: &str,
    about: &About,
    dry: bool,
    program: &str,
) -> Result<Outcome> {
    let dir = free(root, name)?;
    let link = is_link(source);
    if !link && !Path::new(source).is_file() {
        bail!("{source} is no file here, and no http or https link");
    }
    if dry {
        let mut text = String::new();
        let mut calls = Vec::new();
        if link {
            for args in [asks(source), fetches(source, &dir)] {
                calls.push(format!("{program} {}", args.join(" ")));
            }
            text.push_str(&format!("Would fetch {source} with yt-dlp, one video:\n"));
            for c in &calls {
                text.push_str(&format!("  {c}\n"));
            }
            text.push_str(&format!(
                "Would write {}: source.EXT, info.json and {RECORD}.\n",
                dir.display()
            ));
        } else {
            text.push_str(&format!(
                "Would copy {source} to {}: source.EXT and {RECORD}.\n",
                dir.display()
            ));
        }
        text.push_str("Nothing was fetched or written.\n");
        return Ok(Outcome::ok(
            json!({ "dry_run": true, "name": name, "dir": dir, "link": link, "calls": calls }),
            text,
        ));
    }
    let tmp = making(root)?;
    let mut m = Move {
        name: name.to_owned(),
        ..Move::default()
    };
    let video = if link {
        let (video, info) = fetch(program, source, tmp.path())?;
        m.link = source.to_owned();
        told(&mut m, &info);
        video
    } else {
        let ext = Path::new(source)
            .extension()
            .map_or_else(|| "mp4".to_owned(), |e| e.to_string_lossy().to_lowercase());
        let video = tmp.path().join(format!("source.{ext}"));
        fs::copy(source, &video).with_context(|| format!("copying {source}"))?;
        video
    };
    m.tell(about);
    let m = land(m, tmp, &video, &dir)?;
    Ok(shown(&m, &dir, &format!("Added the move {name}.\n")))
}

/// A move drawn from one take of a motion-capture file.
fn add_capture(
    root: &Path,
    source: &str,
    name: &str,
    about: &About,
    take: Option<&str>,
    dry: bool,
    program: &str,
) -> Result<Outcome> {
    let dir = free(root, name)?;
    let file = Path::new(source);
    if !file.is_file() {
        bail!("{source} is no file here");
    }
    let all = capture::takes(program, file)?;
    let take = capture::pick(&all, take, file)?;
    if dry {
        let text = format!(
            "Would draw the take {} of {source} ({} frames at {} a second) with {program} as a plain figure, and write {}: source.mp4 and {RECORD}.\nNothing was drawn or written.\n",
            take.name,
            take.frames,
            take.fps,
            dir.display()
        );
        return Ok(Outcome::ok(
            json!({ "dry_run": true, "name": name, "dir": dir, "take": take.name, "frames": take.frames }),
            text,
        ));
    }
    let tmp = making(root)?;
    let (video, kept) = capture::draw(program, file, take, tmp.path())?;
    let mut m = Move {
        name: name.to_owned(),
        capture: Some(kept),
        ..Move::default()
    };
    m.tell(about);
    let m = land(m, tmp, &video, &dir)?;
    Ok(shown(&m, &dir, &format!("Added the move {name}.\n")))
}

/// A move joined from a phrase file's pieces of motion-capture takes.
fn add_phrase(
    root: &Path,
    source: &str,
    name: &str,
    about: &About,
    build: Option<&Path>,
    dry: bool,
    program: &str,
) -> Result<Outcome> {
    let dir = free(root, name)?;
    let at = fs::canonicalize(source).with_context(|| format!("{source} is no file here"))?;
    let mut p = phrase::Phrase::read(&fs::read_to_string(&at)?, &at)?;
    if let Some(b) = build {
        let text =
            fs::read_to_string(b).with_context(|| format!("{} is no file here", b.display()))?;
        p.build = Some(phrase::Build::read(&text, b)?);
    }
    let (beats, seconds) = p.length();
    let what = format!(
        "{beats} beats at {} a minute, {seconds:.2} s, joined from {} pieces:\n{}",
        p.bpm,
        p.pieces.len(),
        p.said()
    );
    if dry {
        return Ok(Outcome::ok(
            json!({ "dry_run": true, "name": name, "dir": dir, "beats": beats, "seconds": seconds, "phrase": p }),
            format!(
                "Would draw {what}with {program} as a plain figure, and write {}: source.mp4 and {RECORD}.\nNothing was drawn or written.\n",
                dir.display()
            ),
        ));
    }
    let tmp = making(root)?;
    let (video, kept) = phrase::draw(program, &p, tmp.path())?;
    let mut m = Move {
        name: name.to_owned(),
        phrase: Some(kept),
        ..Move::default()
    };
    m.tell(about);
    let m = land(m, tmp, &video, &dir)?;
    Ok(shown(&m, &dir, &format!("Added the move {name}.\n")))
}

/// The library's move drawn from the same phrase as the move `of`, in
/// `build`: its name (GitHub issue 444). A move that is no phrase's is
/// drawn in no build and stands for itself. None when the library has
/// no such move yet.
pub(crate) fn drawn_in(root: &Path, of: &str, build: &phrase::Build) -> Result<Option<String>> {
    let Some(mut want) = Move::read(&folder(root, of)?)?.phrase else {
        return Ok(Some(of.to_owned()));
    };
    want.build = Some(build.clone());
    Ok((all(root)?.into_iter())
        .find(|(m, _)| m.phrase.as_ref() == Some(&want))
        .map(|(m, _)| m.name))
}

/// The build the library's move `name` was drawn in, for a phrase's
/// move drawn in one.
pub(crate) fn build_of(root: &Path, name: &str) -> Option<phrase::Build> {
    Move::read(&folder(root, name).ok()?).ok()?.phrase?.build
}

/// The phrase of the move `of` drawn again in `build`, as the new move
/// `name` with `of`'s rights and words.
pub(crate) fn draw_in(
    root: &Path,
    of: &str,
    name: &str,
    build: &phrase::Build,
    program: &str,
) -> Result<()> {
    let dir = free(root, name)?;
    let was = Move::read(&folder(root, of)?)?;
    let Some(mut p) = was.phrase else {
        bail!("the move {of} is no phrase's: only a phrase is drawn in a build");
    };
    p.build = Some(build.clone());
    let tmp = making(root)?;
    let (video, kept) = phrase::draw(program, &p, tmp.path())?;
    let m = Move {
        name: name.to_owned(),
        phrase: Some(kept),
        style: was.style,
        dance: was.dance,
        kind: was.kind,
        rights: was.rights,
        notes: was.notes,
        tags: was.tags,
        ..Move::default()
    };
    land(m, tmp, &video, &dir)?;
    Ok(())
}

/// Every take of a motion-capture file scored as a piece of a phrase.
fn takes(file: &Path, bpm: f64, out: Option<&Path>) -> Result<Outcome> {
    if !capture::is(&file.to_string_lossy()) || !file.is_file() {
        bail!(
            "{} is no motion-capture file here (.fbx, .bvh)",
            file.display()
        );
    }
    let program = capture::program();
    let all = capture::takes(&program, file)?;
    let scored = phrase::score(&program, file, &all, bpm)?;
    let mut text = format!(
        "{}: {} takes at {bpm} beats a minute, the most even first.\n",
        file.display(),
        scored.len()
    );
    let mut rows: Vec<&phrase::Scored> = scored.iter().collect();
    rows.sort_by(|a, b| b.even.unwrap_or(-1.0).total_cmp(&a.even.unwrap_or(-1.0)));
    let mut csv = String::from("take,seconds,class,even,legs,peak,peaks,every,speed\n");
    for s in &rows {
        match s.even {
            Some(e) => text.push_str(&format!(
                "  {e:.2}  {:<11} {:<40} {:>5} s, {} peaks ({}), one every {} beats at {} times its speed{}\n",
                s.class(),
                s.take,
                s.seconds,
                s.peaks,
                s.peak,
                s.every,
                s.speed,
                s.legs.filter(|_| s.drifts() && e >= 0.7).map_or(String::new(), |l| format!(
                    ", but its legs {l:.2}: they keep other time"
                ))
            )),
            None => text.push_str(&format!(
                "  -     {:<11} {:<40} {:>5} s, too short to score\n",
                s.class(), s.take, s.seconds
            )),
        }
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            s.take,
            s.seconds,
            s.class(),
            s.even.map_or(String::new(), |e| e.to_string()),
            s.legs.map_or(String::new(), |e| e.to_string()),
            s.peak,
            s.peaks,
            s.every,
            s.speed
        ));
    }
    let count = |c: &str| rows.iter().filter(|s| s.class() == c).count();
    text.push_str(&format!(
        "{} even, {} borderline, {} uneven (they keep no steady time and drift off a beat), {} of few peaks, {} short. A walk scores even and is no dance: watch a take before it is used (gp move watch).\n",
        count("even"), count("borderline"), count("uneven"), count("few peaks"), count("short")
    ));
    if let Some(out) = out {
        fs::write(out, csv).with_context(|| format!("writing {}", out.display()))?;
        text.push_str(&format!("Wrote {}.\n", out.display()));
    }
    Ok(Outcome::ok(
        json!({ "file": file, "bpm": bpm, "takes": scored }),
        text,
    ))
}

fn yes(b: Option<bool>) -> &'static str {
    match b {
        Some(true) => "yes",
        Some(false) => "no",
        None => "?",
    }
}

/// How well a move would drive a character, and why it loses points. A
/// reviewer's field not yet set neither adds nor takes any.
pub(crate) fn score(m: &Move) -> (i32, Vec<String>) {
    let (mut score, mut loses, mut seen) = (70, Vec::new(), 0);
    let mut lose = |n: i32, why: String| {
        score -= n;
        loses.push(why);
    };
    let s = &m.measures;
    match s.cuts.len() {
        0 => {}
        1 => lose(15, "1 cut".to_owned()),
        n => lose(15 * n.min(3) as i32, format!("{n} cuts")),
    }
    if !s.camera.steady {
        lose(20, format!("camera moves ({})", s.camera.border));
    }
    if s.blur.median < SOFT_MEDIAN {
        lose(10, format!("soft ({})", s.blur.median));
    }
    if s.blur.soft_share > SOFT_SHARE {
        lose(
            10,
            format!("{:.0}% blurred frames", s.blur.soft_share * 100.0),
        );
    }
    if s.seconds < SHORTEST {
        lose(20, format!("short ({} s)", s.seconds));
    } else if s.seconds > LONGEST {
        lose(10, format!("long ({} s): trim it", s.seconds));
    }
    match m.review.people {
        Some(1) => seen += 10,
        Some(n) => lose(30, format!("{n} people")),
        None => {}
    }
    match m.review.whole_body {
        Some(true) => seen += 10,
        Some(false) => lose(30, "body cut off".to_owned()),
        None => {}
    }
    match m.review.face_visible {
        Some(true) => seen += 10,
        Some(false) => lose(10, "no face".to_owned()),
        None => {}
    }
    (score + seen, loses)
}

fn value(m: &Move, dir: &Path) -> serde_json::Value {
    let (score, loses) = score(m);
    let mut v = serde_json::to_value(m).unwrap_or_default();
    v["dir"] = json!(dir);
    v["score"] = json!(score);
    v["loses"] = json!(loses);
    v
}

/// A move's whole record, as text and JSON, after `first`.
fn shown(m: &Move, dir: &Path, first: &str) -> Outcome {
    let s = &m.measures;
    let (points, loses) = score(m);
    let mut t = String::from(first);
    let mut line = |k: &str, v: String| {
        if !v.is_empty() {
            t.push_str(&format!("  {k:<10} {v}\n"));
        }
    };
    line("move", format!("{} ({})", m.name, dir.display()));
    line("file", format!("{}, sha256 {}", m.file, m.sha256));
    if let Some(c) = &m.capture {
        line(
            "capture",
            format!(
                "the take {} of {} (sha256 {}), {} frames at {} a second, drawn as a plain figure",
                c.take, c.file, c.sha256, c.frames, c.fps
            ),
        );
    }
    if let Some(p) = &m.phrase {
        let (beats, seconds) = p.length();
        line(
            "phrase",
            format!(
                "{beats} beats at {} a minute, {seconds:.2} s, drawn as a plain figure that comes round, from:\n{}",
                p.bpm,
                p.said().trim_end()
            ),
        );
    }
    if let Some(p) = &m.from {
        line(
            "from",
            format!(
                "{} from {} s to {} s{}{}{} (sha256 {})",
                p.name,
                p.start,
                p.end,
                p.slowed.map_or(String::new(), |k| format!(
                    ", played {k} times slower with the frames between made by motion"
                )),
                p.loop_seam
                    .map_or(String::new(), |s| format!(", a loop of it, seam {s}")),
                p.pose.as_ref().map_or(String::new(), |q| format!(
                    ", cut to the pose of group {}: its start {} and its end {} times the usual step from it, each within {} s of the span asked",
                    q.group, q.start, q.end, q.reach
                )),
                p.sha256
            ),
        );
    }
    line("link", m.link.clone());
    line("platform", m.platform.clone());
    line("poster", m.poster.clone());
    line("posted", m.posted.clone());
    line("title", m.title.clone());
    line("style", m.style.clone());
    line("dance", m.dance.clone());
    line(
        "kind",
        m.kind
            .map_or(String::new(), |k| format!("{k:?}").to_lowercase()),
    );
    line("rights", m.rights.word().to_owned());
    line("tags", m.tags.join(", "));
    for n in &m.notes {
        line("note", n.clone());
    }
    line("added", m.added.clone());
    line(
        "video",
        format!(
            "{} s, {} by {}, {} frames a second, {}",
            s.seconds,
            s.width,
            s.height,
            s.fps,
            if s.audio { "with sound" } else { "no sound" }
        ),
    );
    line(
        "cuts",
        if s.cuts.is_empty() {
            "none".to_owned()
        } else {
            let at: Vec<String> = s.cuts.iter().map(|c| format!("{c} s")).collect();
            format!("{} at {}", s.cuts.len(), at.join(", "))
        },
    );
    line(
        "camera",
        format!(
            "{} (border {}, steady under {})",
            if s.camera.steady { "steady" } else { "moving" },
            s.camera.border,
            measure::STEADY
        ),
    );
    line(
        "blur",
        format!(
            "sharpness {} at the median, {:.0}% of frames under half of it",
            s.blur.median,
            s.blur.soft_share * 100.0
        ),
    );
    line(
        "motion",
        format!(
            "{} on average, most {} at {} s",
            s.motion.mean, s.motion.peak, s.motion.peak_at
        ),
    );
    line(
        "performer",
        match s.performer {
            Some([x, y, w, h]) => format!(
                "{x},{y},{w},{h}: what moves, with a margin, in the video's pixels. A clip it drives is cropped to it"
            ),
            None if !s.camera.steady => {
                "no box: the camera moves. A clip it drives takes the whole frame".to_owned()
            }
            None => format!(
                "no box: no one region moves, or it was measured before gp looked (gp move measure {}). A clip it drives takes the whole frame",
                m.name
            ),
        },
    );
    if let Some(b) = &s.beats {
        line(
            "beats",
            match b.tempo {
                Some(tempo) => format!(
                    "about {tempo} a minute, {} beats, {} onsets (an estimate)",
                    b.beats.len(),
                    b.onsets.len()
                ),
                None => format!("no pulse found, {} onsets", b.onsets.len()),
            },
        );
    }
    let state = m.rig_now(dir);
    match &state {
        rig::State::None => {}
        rig::State::Current(r) | rig::State::Stale(r, _) => line(
            "rig",
            format!(
                "{}, a plain render of it by {} on {}{}, {} by {}, {} s, figure {}: {}",
                r.file,
                r.service,
                r.made,
                match &r.cut_from {
                    Some(p) => format!(", cut from {p}'s for nothing"),
                    None => format!(", {} credits, render {}", r.credits, r.render),
                },
                r.size[0],
                r.size[1],
                r.seconds,
                gp_mcp::pose::sha12(&r.figure),
                match &state {
                    rig::State::Stale(_, why) => format!(
                        "stale, {why}. The move is measured and driven from its own video: gp move rig {} --again makes the rig anew",
                        m.name
                    ),
                    _ => "current. The loops below are measured on it, and a clip is driven from it (--raw for the move's own video)".to_owned(),
                }
            ),
        ),
    }
    let loops = match &state {
        rig::State::Current(r) => &r.loops,
        _ => &m.loops,
    };
    for (k, l) in loops.iter().enumerate() {
        line(
            "loop",
            format!(
                "{}: {} s to {} s ({:.2} s), seam {} times the usual step{}",
                k + 1,
                l.from,
                l.to,
                l.to - l.from,
                l.seam,
                if l.seam < measure::SEAM {
                    ""
                } else {
                    ": it would be seen to jump"
                }
            ),
        );
    }
    match loops.first() {
        Some(l) if l.seam < measure::SEAM => line(
            "",
            format!("gp move trim {} --loop --as NEW cuts the best", m.name),
        ),
        Some(l) => line("", format!("no loop found; the best seam is {}", l.seam)),
        None => {}
    }
    if let Some(e) = &m.ends {
        let kept = dir
            .parent()
            .map(|root| ends::Groups::file(root, &m.style))
            .filter(|f| ends::Groups::older(f, &dir.join(RECORD)));
        line(
            "ends",
            format!(
                "{}, among {} (gp move ends){}",
                e.said(),
                e.among.join(", "),
                kept.map_or(String::new(), |f| format!(
                    ". The kept groups ({}) are older than this record",
                    f.display()
                ))
            ),
        );
    }
    line(
        "review",
        format!(
            "people {}, whole body {}, face {}",
            m.review.people.map_or("?".to_owned(), |n| n.to_string()),
            yes(m.review.whole_body),
            yes(m.review.face_visible)
        ),
    );
    line(
        "score",
        if loses.is_empty() {
            points.to_string()
        } else {
            format!("{points}: {}", loses.join("; "))
        },
    );
    Outcome::ok(value(m, dir), t)
}

/// Every move of the library with its folder, by name.
fn all(root: &Path) -> Result<Vec<(Move, PathBuf)>> {
    let Ok(read) = fs::read_dir(root) else {
        return Ok(Vec::new());
    };
    let mut dirs: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(RECORD).is_file())
        .collect();
    dirs.sort();
    dirs.into_iter().map(|d| Ok((Move::read(&d)?, d))).collect()
}

fn list(root: &Path, rights: &[Rights], style: Option<&str>, tag: Option<&str>) -> Result<Outcome> {
    let mut rows: Vec<(i32, Vec<String>, Move, PathBuf)> = all(root)?
        .into_iter()
        .filter(|(m, _)| rights.is_empty() || rights.contains(&m.rights))
        .filter(|(m, _)| style.is_none_or(|s| m.style.eq_ignore_ascii_case(s.trim())))
        .filter(|(m, _)| tag.is_none_or(|t| m.tags.iter().any(|x| x == t)))
        .map(|(m, d)| {
            let (s, l) = score(&m);
            (s, l, m, d)
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.name.cmp(&b.2.name)));
    let mut text = String::new();
    for (points, loses, m, d) in &rows {
        let s = &m.measures;
        text.push_str(&format!(
            "{points:>3}  {}  {} s, {} cut(s), camera {}, people {}, whole body {}, face {}, rights {}, style {}{}{}\n",
            m.name,
            s.seconds,
            s.cuts.len(),
            if s.camera.steady { "steady" } else { "moving" },
            m.review.people.map_or("?".to_owned(), |n| n.to_string()),
            yes(m.review.whole_body),
            yes(m.review.face_visible),
            m.rights.word(),
            if m.style.is_empty() { "?" } else { &m.style },
            match m.rig_now(d) {
                rig::State::None => "",
                rig::State::Current(_) => ", rig",
                rig::State::Stale(..) => ", rig stale",
            },
            if loses.is_empty() {
                String::new()
            } else {
                format!(": {}", loses.join("; "))
            }
        ));
    }
    if rows.is_empty() {
        text = format!("No move in {}.\n", root.display());
    }
    let moves: Vec<serde_json::Value> = rows.iter().map(|(_, _, m, d)| value(m, d)).collect();
    Ok(Outcome::ok(
        json!({ "library": root, "moves": moves }),
        text,
    ))
}

pub(crate) fn ffmpeg(args: &[&std::ffi::OsStr], what: &str) -> Result<Vec<u8>> {
    let o = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| anyhow!("ffmpeg can't be run ({e}): {what} needs it. Install ffmpeg"))?;
    if !o.status.success() {
        bail!(
            "ffmpeg can't {what}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(o.stdout)
}

#[allow(clippy::too_many_arguments)]
fn trim(
    root: &Path,
    name: &str,
    span: Option<(f64, f64)>,
    best: Option<f64>,
    looped: Option<usize>,
    pose: Option<(&str, f64)>,
    fill: Option<f64>,
    new: &str,
) -> Result<Outcome> {
    let dir = folder(root, name)?;
    let to = free(root, new)?;
    let parent = Move::read(&dir)?;
    let source = dir.join(&parent.file);
    let mut loop_seam = None;
    let mut posed = None;
    let (start, end, chose) = match (span, best) {
        (Some((a, b)), _) => (a, b, String::new()),
        (None, None) if pose.is_some() => {
            let (group, reach) = pose.unwrap_or_default();
            let (a, b, said, p) = ends::to_pose(root, &parent, &dir, group, reach)?;
            posed = Some(p);
            (a, b, said)
        }
        (None, None) if looped.is_some() => {
            let nth = looped.unwrap_or(1);
            // A record from before gp looked for loops has none.
            let (seen, rigged) = parent.loops_seen(&dir);
            let loops = if seen.is_empty() && !rigged {
                let (m, s) = measure::measure(&source)?;
                s.loops(&m, measure::LOOP_MIN)
            } else {
                seen.to_vec()
            };
            let Some(best) = loops.first() else {
                bail!(
                    "no loop found: {name} is too short for one of {} s",
                    measure::LOOP_MIN
                );
            };
            if best.seam >= measure::SEAM {
                bail!("no loop found; the best seam is {}", best.seam);
            }
            let Some(l) = nth.checked_sub(1).and_then(|k| loops.get(k)) else {
                bail!("{name} has {} loops: no loop {nth}", loops.len());
            };
            if l.seam >= measure::SEAM {
                bail!(
                    "loop {nth} of {name} is no loop: its seam is {}. The best seam is {}",
                    l.seam,
                    best.seam
                );
            }
            loop_seam = Some(l.seam);
            (
                l.from,
                l.to,
                format!(
                    "Chose loop {nth}, {} s to {} s{}: its last frame is {} times the usual step from its first.\n{}",
                    l.from,
                    l.to,
                    if rigged {
                        ", measured on the move's rig"
                    } else {
                        ""
                    },
                    l.seam,
                    if l.to - l.from < f64::from(driver::SHORTEST) {
                        format!(
                            "It is under the {} s a driver is at least: a clip that loops plays it more than once and keeps one turn.\n",
                            driver::SHORTEST
                        )
                    } else {
                        String::new()
                    }
                ),
            )
        }
        (None, Some(seconds)) => {
            let (a, b) = measure::measure(&source)?.1.best(seconds)?;
            let b = b.min(parent.measures.seconds.max(a));
            (
                a,
                b,
                format!(
                    "Chose {a} s to {b} s: no cut, the steadiest camera and the sharpest frames.\n"
                ),
            )
        }
        (None, None) => {
            bail!("give the span: --from S --to S, --best SECONDS, --loop or --to-pose")
        }
    };
    if !(start >= 0.0 && end > start) {
        bail!("no span from {start} s to {end} s");
    }
    if start >= parent.measures.seconds {
        bail!(
            "{name} is {} s long: no span from {start} s",
            parent.measures.seconds
        );
    }
    // The span that is there: a move ends where its video does.
    let span = end.min(parent.measures.seconds) - start;
    let slowed = fill.map(|s| fill::factor(span, s)).transpose()?;
    let tmp = making(root)?;
    let video = tmp.path().join("source.mp4");
    // Encoded again, so the span starts on a frame of its own.
    let (ss, t) = (start.to_string(), (end - start).to_string());
    let args: Vec<&std::ffi::OsStr> = [
        "-ss".as_ref(),
        ss.as_ref(),
        "-i".as_ref(),
        source.as_os_str(),
        "-t".as_ref(),
        t.as_ref(),
    ]
    .into_iter()
    .chain(
        [
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ]
        .iter()
        .map(|s| s.as_ref()),
    )
    .chain([video.as_os_str()])
    .collect();
    ffmpeg(&args, "cut the span")?;
    if let Some(k) = slowed {
        fill::slow(&video, k, span * k, parent.measures.fps)?;
    }
    // A rigged move's rig is cut with it, at the same times, and slowed
    // as it is.
    let rigged = match parent.rigged(&dir) {
        Some(r) => {
            let mut r = rig::cut(&parent, r, &dir, tmp.path(), start, end - start)?;
            if let Some(k) = slowed {
                let file = tmp.path().join(rig::FILE);
                fill::slow(&file, k, span * k, r.fps)?;
                r.sha256 = sha_of(&file)?;
            }
            Some(r)
        }
        None => None,
    };
    let filled = slowed.map_or(String::new(), |k| {
        format!(
            "Played {k:.3} times slower to fill {:.2} s, the frames between made by motion. Its sound is dropped.\n",
            span * k
        )
    });
    let with_rig = if rigged.is_some() {
        format!(
            "Its rig is cut with it, at the same times, for no new call: {}.\n",
            to.join(rig::FILE).display()
        )
    } else if parent.rig.is_some() {
        format!("{name}'s rig is stale and was not cut with it: gp move rig {new} makes one.\n")
    } else {
        String::new()
    };
    let m = Move {
        name: new.to_owned(),
        link: parent.link.clone(),
        platform: parent.platform.clone(),
        poster: parent.poster.clone(),
        posted: parent.posted.clone(),
        title: parent.title.clone(),
        style: parent.style.clone(),
        dance: parent.dance.clone(),
        kind: parent.kind,
        rights: parent.rights,
        tags: parent.tags.clone(),
        from: Some(Parent {
            name: parent.name.clone(),
            sha256: parent.sha256.clone(),
            start,
            end,
            loop_seam,
            pose: posed,
            slowed,
        }),
        rig: rigged,
        ..Move::default()
    };
    let m = land(m, tmp, &video, &to)?;
    Ok(shown(
        &m,
        &to,
        &format!(
            "{chose}Cut {start} s to {end} s of {name} as the move {new}.\n{filled}{with_rig}"
        ),
    ))
}

/// The contact sheet: 16 frames, evenly spaced, each with its time.
fn sheet(m: &Move, dir: &Path, out: &Path) -> Result<()> {
    const COLS: u32 = 4;
    const ROWS: u32 = 4;
    const WIDE: u32 = 240;
    const PAD: u32 = 4;
    const LABEL: u32 = 11;
    let source = dir.join(&m.file);
    let n = COLS * ROWS;
    let mut tiles = Vec::new();
    for k in 0..n {
        let at = (f64::from(k) + 0.5) / f64::from(n) * m.measures.seconds;
        let ss = format!("{at:.3}");
        let scale = format!("scale={WIDE}:-2");
        let png = ffmpeg(
            &[
                "-ss".as_ref(),
                ss.as_ref(),
                "-i".as_ref(),
                source.as_os_str(),
                "-frames:v".as_ref(),
                "1".as_ref(),
                "-vf".as_ref(),
                scale.as_ref(),
                "-c:v".as_ref(),
                "png".as_ref(),
                "-f".as_ref(),
                "image2pipe".as_ref(),
                "-".as_ref(),
            ],
            "read a frame",
        )?;
        // A time past the last frame gives none.
        if let Ok(img) = Rgba::from_png(&png) {
            tiles.push((at, img));
        }
    }
    let Some(high) = tiles.iter().map(|(_, t)| t.height).max() else {
        bail!("{} gave no frame", source.display());
    };
    let mut img = Rgba::new(PAD + COLS * (WIDE + PAD), PAD + ROWS * (high + LABEL + PAD));
    img.pixels.fill([24, 24, 28, 255]);
    for (k, (at, tile)) in tiles.iter().enumerate() {
        let x0 = PAD + (k as u32 % COLS) * (WIDE + PAD);
        let y0 = PAD + (k as u32 / COLS) * (high + LABEL + PAD);
        for y in 0..tile.height {
            for x in 0..tile.width.min(WIDE) {
                img.set(x0 + x, y0 + y, tile.get(x, y));
            }
        }
        // The performer's box, at the tile's size.
        if let Some(b) = m.measures.performer {
            let to = |v: u32, side: u32, of: u32| {
                (u64::from(v) * u64::from(side) / u64::from(of.max(1))) as u32
            };
            let (wide, high) = (tile.width.min(WIDE), tile.height);
            let (bx0, bx1) = (
                to(b[0], wide, m.measures.width),
                to(b[0] + b[2], wide, m.measures.width).clamp(1, wide) - 1,
            );
            let (by0, by1) = (
                to(b[1], high, m.measures.height),
                to(b[1] + b[3], high, m.measures.height).clamp(1, high) - 1,
            );
            for y in by0..=by1 {
                for x in bx0..=bx1 {
                    if x == bx0 || x == bx1 || y == by0 || y == by1 {
                        img.set(x0 + x, y0 + y, [255, 220, 0, 255]);
                    }
                }
            }
        }
        // The loops this frame is in: a bar over it, and its number.
        const MARKS: [[u8; 4]; 3] = [[0, 230, 90, 255], [0, 200, 255, 255], [255, 90, 220, 255]];
        let mut label = format!("{at:.2} S");
        for (l, lp) in m.loops.iter().enumerate() {
            if *at < lp.from || *at >= lp.to {
                continue;
            }
            let _ = write!(label, " LOOP {}", l + 1);
            for y in 0..3 {
                for x in 0..tile.width.min(WIDE) {
                    img.set(x0 + x, y0 + 3 * l as u32 + y, MARKS[l % MARKS.len()]);
                }
            }
        }
        letters(&mut img, x0, y0 + high + 2, &label);
    }
    fs::write(out, img.png()).with_context(|| format!("writing {}", out.display()))
}

/// Capital letters and digits in white, from `x`, `y`: a sheet's labels.
pub(crate) fn letters(img: &mut Rgba, x: u32, y: u32, text: &str) {
    for (i, ch) in text.chars().enumerate() {
        for (r, bits) in gp_present::settings::glyph(ch).iter().enumerate() {
            for col in 0..5u32 {
                if bits & (0x10 >> col) != 0 {
                    img.set(x + i as u32 * 6 + col, y + r as u32, [255, 255, 255, 255]);
                }
            }
        }
    }
}

fn drop(root: &Path, name: &str, yes: bool) -> Result<Outcome> {
    let dir = folder(root, name)?;
    let mut files: Vec<String> = fs::read_dir(&dir)?
        .flatten()
        .map(|e| {
            format!(
                "{} ({} bytes)",
                e.file_name().to_string_lossy(),
                e.metadata().map_or(0, |m| m.len())
            )
        })
        .collect();
    files.sort();
    let mut text = format!("{}:\n", dir.display());
    for f in &files {
        text.push_str(&format!("  {f}\n"));
    }
    if yes {
        fs::remove_dir_all(&dir).with_context(|| format!("removing {}", dir.display()))?;
        text.push_str(&format!("Removed the move {name}.\n"));
    } else {
        text.push_str("Nothing was removed: give --yes to remove it.\n");
    }
    Ok(Outcome {
        json: json!({ "name": name, "dir": dir, "files": files, "removed": yes }),
        text,
        exit: u8::from(!yes),
    })
}

pub fn run(a: &MoveArgs, paths: &Paths) -> Result<Outcome> {
    let root = library(a.library.as_deref(), paths)?;
    match &a.cmd {
        MoveCmd::Add {
            source,
            name,
            about,
            dry_run,
            take,
            ..
        } if capture::is(source) => add_capture(
            &root,
            source,
            name,
            about,
            take.as_deref(),
            *dry_run,
            &capture::program(),
        ),
        MoveCmd::Add {
            source,
            name,
            about,
            dry_run,
            build,
            ..
        } if phrase::is(source) => add_phrase(
            &root,
            source,
            name,
            about,
            build.as_deref(),
            *dry_run,
            &capture::program(),
        ),
        MoveCmd::Add {
            source,
            name,
            about,
            dry_run,
            ..
        } => add(&root, source, name, about, *dry_run, YT_DLP),
        MoveCmd::Measure { name, min } => {
            let dir = folder(&root, name)?;
            let mut m = Move::read(&dir)?;
            m.sha256 = sha_of(&dir.join(&m.file))?;
            m.measured(&dir, *min)?;
            m.write(&dir)?;
            let first = match m.rigged(&dir) {
                Some(_) => format!(
                    "Measured the move {name} and its rig: the loops are the rig's, a plain render of it.\n"
                ),
                None => format!("Measured the move {name}.\n"),
            };
            Ok(shown(&m, &dir, &first))
        }
        MoveCmd::Set {
            name,
            people,
            whole_body,
            face,
            about,
        } => {
            let dir = folder(&root, name)?;
            let mut m = Move::read(&dir)?;
            if people.is_some() {
                m.review.people = *people;
            }
            if let Some(b) = whole_body {
                m.review.whole_body = Some(*b == YesNo::Yes);
            }
            if let Some(b) = face {
                m.review.face_visible = Some(*b == YesNo::Yes);
            }
            m.tell(about);
            m.write(&dir)?;
            Ok(shown(&m, &dir, ""))
        }
        MoveCmd::Sheet { name, out } => {
            let dir = folder(&root, name)?;
            let out = out.clone().unwrap_or_else(|| dir.join("sheet.png"));
            outside_git(&out, "a move's sheet")?;
            sheet(&Move::read(&dir)?, &dir, &out)?;
            Ok(Outcome::ok(
                json!({ "name": name, "sheet": out }),
                format!("Wrote {}.\n", out.display()),
            ))
        }
        MoveCmd::Takes { file, bpm, out } => takes(file, *bpm, out.as_deref()),
        MoveCmd::Beats {
            song,
            taps,
            bpm,
            late,
            out,
        } => {
            let b = song::beats(song, taps.as_deref(), *bpm, *late)?;
            let out = out
                .clone()
                .unwrap_or_else(|| song.with_extension("beats.toml"));
            fs::write(&out, toml::to_string(&b)?)
                .with_context(|| format!("writing {}", out.display()))?;
            let text = format!(
                "Wrote {}: {} beats at {} a minute, {}.\n",
                out.display(),
                b.beats.len(),
                b.bpm,
                if b.taps > 0 {
                    format!("anchored by {} taps, each taken {} s late", b.taps, b.late)
                } else {
                    "from the sound alone: an estimate, and it can sit half a beat off for a stretch. gp move tap makes a page to tap it on".to_owned()
                }
            );
            Ok(Outcome::ok(
                json!({ "beats": out, "bpm": b.bpm, "count": b.beats.len(), "taps": b.taps }),
                text,
            ))
        }
        MoveCmd::Bars { song, beats, out } => {
            let b = bars::bars(song, beats)?;
            let mut said = b.said();
            if let Some(o) = out {
                b.write(o)?;
                said.push_str(&format!("Wrote {}.\n", o.display()));
            }
            Ok(Outcome::ok(json!({ "bars": b, "file": out }), said))
        }
        MoveCmd::Onsets {
            song,
            beats,
            bars,
            out,
        } => {
            let first = match bars {
                Some(f) => bars::Bars::read(f)?.first,
                None => 0,
            };
            let o = onsets::onsets(song, beats, first)?;
            let out = out
                .clone()
                .unwrap_or_else(|| song.with_extension("onsets.toml"));
            o.write(&out)?;
            Ok(Outcome::ok(
                json!({ "onsets": out, "slots": o.low.len(), "bars": o.loudness.len() }),
                format!("{}Wrote {}.\n", o.said(), out.display()),
            ))
        }
        MoveCmd::Chart {
            song,
            beats,
            bars,
            onsets,
            routine,
            level,
            seed,
            out,
        } => {
            let from = chart_make::From {
                song,
                beats,
                bars: bars.as_deref(),
                onsets: onsets.as_deref(),
                routine: routine.as_deref(),
            };
            let (c, said) = chart_make::chart(&from, *level, *seed)?;
            fs::write(out, c.text()?).with_context(|| format!("writing {}", out.display()))?;
            Ok(Outcome::ok(
                json!({ "chart": out, "taps": c.tap.len(), "level": c.level, "seed": seed, "made_by": c.made_by }),
                format!("{said}Wrote {}.\n", out.display()),
            ))
        }
        MoveCmd::Tap { song, out } => {
            let page = song::tap_page(song, out)?;
            Ok(Outcome::ok(
                json!({ "page": page }),
                format!(
                    "Wrote {}. Open it, tap the song's beats and save taps.json; then gp move beats {} --taps taps.json.\n",
                    page.display(),
                    song.display()
                ),
            ))
        }
        MoveCmd::Routine {
            file,
            from,
            seconds,
            out,
            table,
            game,
            theme,
            write,
        } => {
            if let Some(o) = out {
                outside_git(o, "a routine's video")?;
            }
            let l = routine::read(file, &root)?;
            let mut said = l.said();
            let mut data = json!({ "turns": l.routine.turn.len(), "places": l.routine.place.len(),
                "span": l.span(), "notes": l.notes, "charts": charts });
            if let Some(to) = table {
                let stage = game.as_deref().map(routine::Stage::read).transpose()?;
                let t = l.table(stage.as_ref())?;
                fs::write(to, t.text()).with_context(|| format!("writing {}", to.display()))?;
                data["table"] = json!({ "file": to, "frames": t.turns[t.turns.len() - 1][0],
                    "fps": t.fps, "size": t.size, "moves": t.names, "lead": t.lead,
                    "taps": t.taps.len(), "notes": t.notes });
                said.push_str(&format!(
                    "Wrote {}: {} places and {} turns to frame {}, for {} by {} at {} frames a second{}.\n",
                    to.display(),
                    t.places.len(),
                    l.routine.turn.len(),
                    t.turns[t.turns.len() - 1][0],
                    t.size[0],
                    t.size[1],
                    t.fps,
                    stage.as_ref().map_or(String::new(), |s| format!(", the moves the plays of {}", s.entities.join(", "))),
                ));
                for n in &t.notes {
                    said.push_str(&format!("note: {n}\n"));
                }
                if let Some(dir) = game {
                    let file = dir.join("authored.toml");
                    let was = fs::read_to_string(&file)
                        .with_context(|| format!("reading {}", file.display()))?;
                    let now = routine::placed(&was, &t);
                    let changes = routine::changes(&was, &now);
                    data["authored"] = json!({ "file": file, "changed": now != was,
                        "written": *write && now != was, "changes": changes });
                    if now == was {
                        said.push_str(&format!("{} has these tables already.\n", file.display()));
                    } else if *write {
                        fs::write(&file, &now)
                            .with_context(|| format!("writing {}", file.display()))?;
                        said.push_str(&format!(
                            "Wrote the tables into {}:\n{changes}Its pins are stale now: gp template build {} --write.\n",
                            file.display(),
                            dir.display()
                        ));
                    } else {
                        said.push_str(&format!(
                            "--write would put the tables into {}:\n{changes}",
                            file.display()
                        ));
                    }
                }
                if let (Some(stage), Some(theme)) = (&stage, theme) {
                    let rows = stage.held(&l, &t, theme)?;
                    let wrong = rows.iter().filter(|h| h.wrong.is_some()).count();
                    said.push_str(&format!(
                        "{}'s clips of the routine's moves: {} of {} as long as their rounds.\n{}",
                        theme.display(),
                        rows.len() - wrong,
            // Its charts, each with its taps and how many of them are held.
            let charts: Vec<serde_json::Value> = (l.charts.iter().zip(&l.routine.chart))
                .map(|(c, f)| {
                    let held = c.tap.iter().filter(|t| t.hold > 0.0).count();
                    json!({ "chart": f, "level": c.level, "lanes": c.lanes,
                        "taps": c.tap.len(), "held": held })
                })
                .collect();
            for (n, c) in charts.iter().enumerate() {
                said.push_str(&format!(
                    "chart {n} {} {}: {} taps in {} lanes, {} of them held\n",
                    c["chart"].as_str().unwrap_or_default(),
                    c["level"].as_str().unwrap_or_default(),
                    c["taps"],
                    c["lanes"],
                    c["held"]
                ));
            }
                        rows.len(),
                        routine::held_said(&rows)
                    ));
                    data["held"] = json!(rows);
                }
            }
            if let Some(o) = out {
                let [a, b] = routine::watch(&l, *from, *seconds, o, None)?;
                data["video"] = json!(o);
                said.push_str(&format!(
                    "Wrote {}: {a:.2} s to {b:.2} s of the song.\n",
                    o.display()
                ));
            }
            Ok(Outcome::ok(data, said))
        }
        MoveCmd::Watch {
            names,
            song,
            from,
            seconds,
            beats,
            bpm,
            lead,
            out,
        } => {
            outside_git(out, "a watch sheet")?;
            let moves = names
                .iter()
                .map(|n| {
                    let dir = folder(&root, n)?;
                    Ok((n.clone(), dir.join(Move::read(&dir)?.file)))
                })
                .collect::<Result<Vec<_>>>()?;
            // A sheet starts on a beat, so a move made at the song's
            // tempo keeps time as it goes round.
            let mut from = *from;
            let marks: Vec<f64> = match (beats, bpm) {
                (Some(f), _) => {
                    let b = song::Beats::read(f)?.beats;
                    if let Some(n) =
                        (b.iter()).min_by(|x, y| (*x - from).abs().total_cmp(&(*y - from).abs()))
                    {
                        from = *n;
                    }
                    b
                }
                (None, Some(b)) if *b > 0.0 => (0..)
                    .map(|i| from + f64::from(i) * 60.0 / b)
                    .take_while(|t| *t < from + seconds)
                    .collect(),
                _ => Vec::new(),
            };
            song::watch(&moves, song, from, *seconds, &marks, *lead, out)?;
            Ok(Outcome::ok(
                json!({ "sheet": out, "moves": names }),
                format!(
                    "Wrote {}: {} moves over {} s of the song from {} s{}. A move keeps time as it goes round when it is whole beats long at the song's tempo, as a phrase's is.\n",
                    out.display(),
                    names.len(),
                    seconds,
                    from,
                    if marks.is_empty() {
                        ", with no beat marked (--beats or --bpm)"
                    } else {
                        ""
                    }
                ),
            ))
        }
        MoveCmd::List { rights, style, tag } => {
            list(&root, rights, style.as_deref(), tag.as_deref())
        }
        MoveCmd::Show { name } => {
            let dir = folder(&root, name)?;
            Ok(shown(&Move::read(&dir)?, &dir, ""))
        }
        MoveCmd::Trim {
            name,
            from,
            to,
            best,
            looped,
            to_pose,
            reach,
            fill,
            new,
        } => trim(
            &root,
            name,
            (*from).zip(*to),
            *best,
            *looped,
            to_pose.as_deref().map(|g| (g, *reach)),
            *fill,
            new,
        ),
        MoveCmd::Ends {
            names,
            style,
            within,
            reach,
            sheet,
        } => ends::ends(
            &root,
            names,
            style.as_deref(),
            *within,
            *reach,
            sheet.as_deref(),
        ),
        MoveCmd::Rig {
            name,
            figure,
            render,
            again,
            dry_run,
            yes,
        } => rig::rig(
            &root,
            paths,
            &rig::Asked {
                name,
                figure: figure.as_deref(),
                render: render.as_deref(),
                again: *again,
                dry_run: *dry_run,
                yes: *yes,
            },
        ),
        MoveCmd::Figure { file } => rig::figure(&root, file.as_deref()),
        MoveCmd::Drop { name, yes } => drop(&root, name, *yes),
    }
}
