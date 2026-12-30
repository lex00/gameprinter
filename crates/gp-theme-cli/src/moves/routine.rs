//! A routine (docs/moves.md, "A routine"; GitHub issue 440): which actor
//! does which move when, over a song. A routine file names the song and
//! its beats, the places actors stand in, each in a row, and the song's
//! turns: from a time, the move each row does. Between turns every actor
//! goes on to the next place, sliding over the turn's last beat, and
//! takes that place's move. `gp move routine FILE` checks it against the
//! library and says its turns; with `--out` it draws it over the song on
//! the moves' plain figures.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use super::{Move, ffmpeg, folder, measure, song};

const FORMAT: &str = "gp-routine 1";
/// The video's size and frames a second.
const SIZE: [usize; 2] = [1280, 720];
const FPS: f64 = 24.0;
/// A figure is read this many pixels square.
const SIDE: usize = 360;
/// How far a pixel is from the figure's ground to be the figure.
const KEY: u8 = 8;
/// Where a figure's feet are in its square, from the top.
const FOOT: f64 = 0.86;
/// How long a beat's mark shows, in seconds.
const MARK: f64 = 0.1;

/// A routine file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Routine {
    pub format: String,
    /// The song and its beats (`gp move beats`), from the file's folder.
    pub song: PathBuf,
    pub beats: PathBuf,
    /// Where the routine ends, in seconds. Default: the song's last beat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    /// The beats at a turn's end over which every actor slides to its
    /// next place. Default 1.
    #[serde(default = "one")]
    pub slide: f64,
    /// A burst of light on every actor as a turn starts: it goes to
    /// white and back in a few frames, a halo round it. With no slide
    /// it is how an actor goes from one place and move to the next.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub burst: bool,
    /// A burst's seconds: coming up before the turn's start, and going
    /// after it. Default 0.06 and 0.25.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burst_time: Option<[f64; 2]>,
    /// How many places on an actor goes between turns. Default 1; a
    /// number below 0 goes the other way, and 0 keeps every actor where
    /// it is.
    #[serde(default = "one_place")]
    pub step: i64,
    /// How far the actors lead the song, in seconds: a figure drawn on
    /// the beat is seen a little after it. Default 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lead: f64,
    /// Put before a move's name to find it in the library.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    /// How the actors come in, in the first turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<Enter>,
    /// The charts of the presses it wants (`gp-chart 1`), one for each
    /// difficulty, from the file's folder: the game plays one, by its
    /// number here from 0.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chart: Vec<PathBuf>,
    /// The places, in the order the actors go round them.
    pub place: Vec<Place>,
    pub turn: Vec<Turn>,
}

/// A burst's seconds: coming up before the bar line, and going after it.
const BURST: [f64; 2] = [0.06, 0.25];

/// How tall a plain figure stands in its video, as a part of its side,
/// in the middle of the moves: an actor's own clips are drawn against it.
const STANDS: f64 = 0.7;

fn one() -> f64 {
    1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

fn one_place() -> i64 {
    1
}

/// How the actors come in: each plays one move once before its first
/// turn's move, one actor after another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Enter {
    /// The move, by its own name in the library: no prefix is put
    /// before it. An actor yet to start holds its first frame.
    #[serde(rename = "move")]
    pub name: String,
    /// How many beats the move is played over.
    pub beats: f64,
    /// The beats from one actor's start to the next's. Default 0: all
    /// together.
    #[serde(default)]
    pub gap: f64,
    /// The places in the order their actors start, counted from 1.
    /// Default: the order of the places.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<usize>,
}

/// Where one actor stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Place {
    /// The row it is of: a turn names a move for each row.
    pub row: String,
    /// Its feet, as parts of the picture's width and height.
    pub at: [f64; 2],
    /// A figure's height there, as a part of the picture's.
    pub size: f64,
    /// Whose the place's actor is in a game (GitHub issue 464): a number
    /// an entity, as its `ext_params.cast` says. 0 with none said.
    #[serde(default, skip_serializing_if = "no_cast")]
    pub cast: i64,
}

fn no_cast(n: &i64) -> bool {
    *n == 0
}

/// A stretch of the song in which each row does one move.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Turn {
    /// Where it starts, in seconds: the beat nearest is its start.
    pub at: f64,
    /// Each row's move, by name.
    pub moves: BTreeMap<String, String>,
    /// How many times as fast the moves go round. Default 1.
    #[serde(default = "one")]
    pub speed: f64,
    /// Each move is played once over the whole turn, however long.
    #[serde(default)]
    pub once: bool,
    /// A word on the turn, shown with it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// A routine laid on its song's beats.
pub(crate) struct Laid {
    pub routine: Routine,
    pub song: PathBuf,
    beats: Vec<f64>,
    /// Each turn's first beat, by its number in `beats`, and one past
    /// the last turn's last.
    starts: Vec<usize>,
    /// Each move's video and how many beats it takes to come round.
    pub moves: BTreeMap<String, (PathBuf, f64)>,
    /// Each move's name in the library.
    names: BTreeMap<String, String>,
    pub notes: Vec<String>,
    /// Its charts, in the routine's order, each checked on the song.
    pub charts: Vec<super::chart::Chart>,
}

/// Where an actor is at a time: its feet and height as parts of the
/// picture, its move and how far round the move is, 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stands {
    pub at: [f64; 2],
    pub size: f64,
    pub name: String,
    pub round: f64,
}

impl Routine {
    pub fn read(file: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let r: Self = toml::from_str(&text)
            .with_context(|| format!("{} is no routine file", file.display()))?;
        if r.format != FORMAT {
            bail!(
                "{}: format is {:?}, not {FORMAT:?}",
                file.display(),
                r.format
            );
        }
        if r.place.is_empty() || r.turn.is_empty() {
            bail!(
                "{}: a routine has a place and a turn at least",
                file.display()
            );
        }
        for (i, t) in r.turn.iter().enumerate() {
            if let Some(p) = r.place.iter().find(|p| !t.moves.contains_key(&p.row)) {
                bail!(
                    "{}: turn {} names no move for the row {:?}",
                    file.display(),
                    i + 1,
                    p.row
                );
            }
            if t.speed <= 0.0 {
                bail!("{}: turn {}: speed is above 0", file.display(), i + 1);
            }
            if i > 0 && t.at <= r.turn[i - 1].at {
                bail!(
                    "{}: turn {} starts no later than the one before",
                    file.display(),
                    i + 1
                );
            }
        }
        if let Some(e) = &r.enter {
            let mut seen = e.order.clone();
            seen.sort_unstable();
            if e.beats <= 0.0
                || e.gap < 0.0
                || (!e.order.is_empty() && seen != (1..=r.place.len()).collect::<Vec<_>>())
            {
                bail!(
                    "{}: enter has beats above 0, a gap of 0 or more, and an order that names every place once",
                    file.display()
                );
            }
        }
        Ok(r)
    }

    /// The routine on `beats`, the song's, with each move's video and
    /// length in seconds as `found` gives them by name.
    pub fn laid(
        self,
        song: PathBuf,
        beats: Vec<f64>,
        mut found: impl FnMut(&str) -> Result<(PathBuf, f64)>,
    ) -> Result<Laid> {
        if beats.len() < 2 {
            bail!("the song has no beats to lay a routine on");
        }
        let near = |t: f64| {
            (0..beats.len())
                .min_by(|a, b| (beats[*a] - t).abs().total_cmp(&(beats[*b] - t).abs()))
                .unwrap_or(0)
        };
        let mut starts: Vec<usize> = self.turn.iter().map(|t| near(t.at)).collect();
        starts.push(self.end.map_or(beats.len() - 1, near));
        if let Some(i) = (1..starts.len()).find(|i| starts[*i] <= starts[*i - 1]) {
            bail!("turn {i} is no beat long: it starts on the beat the next thing does");
        }
        let period = (beats[beats.len() - 1] - beats[0]) / (beats.len() - 1) as f64;
        let (mut moves, mut notes) = (BTreeMap::new(), Vec::new());
        let mut names = BTreeMap::new();
        for (i, t) in self.turn.iter().enumerate() {
            let long = (starts[i + 1] - starts[i]) as f64;
            for name in t.moves.values() {
                if !moves.contains_key(name) {
                    let lib = format!("{}{name}", self.prefix);
                    let (file, seconds) = found(&lib)?;
                    names.insert(name.clone(), lib);
                    moves.insert(name.clone(), (file, (seconds / period).round().max(1.0)));
                }
                let round = moves[name].1 / t.speed;
                let over = long % round;
                if !t.once && over > 0.01 && round - over > 0.01 {
                    notes.push(format!(
                        "turn {}: {name} comes round in {round} beats and the turn is {long}: it is {over} beats into a round when the turn ends",
                        i + 1
                    ));
                }
            }
        }
        if let Some(e) = &self.enter {
            let (file, seconds) = found(&e.name)?;
            names.insert(e.name.clone(), e.name.clone());
            moves.insert(e.name.clone(), (file, (seconds / period).round().max(1.0)));
            let (long, all) = (
                (starts[1] - starts[0]) as f64,
                e.beats + e.gap * (self.place.len() - 1) as f64,
            );
            if all > long - self.slide {
                notes.push(format!(
                    "the last actor has come in {all} beats into the first turn, which is {long} beats with a slide of {}: it is still coming in as it slides on",
                    self.slide
                ));
            }
        }
        Ok(Laid {
            routine: self,
            song,
            beats,
            starts,
            moves,
            names,
            notes,
            charts: Vec::new(),
        })
    }
}

impl Laid {
    /// Where the song is at `t` seconds, in beats: a whole number on a
    /// beat, and parts between two.
    fn beat(&self, t: f64) -> f64 {
        let b = &self.beats;
        let k = b.partition_point(|x| *x <= t).clamp(1, b.len() - 1);
        (k - 1) as f64 + (t - b[k - 1]) / (b[k] - b[k - 1])
    }

    /// The seconds the routine runs from and to.
    pub fn span(&self) -> [f64; 2] {
        [
            self.beats[self.starts[0]],
            self.beats[self.starts[self.starts.len() - 1]],
        ]
    }

    /// The turn at `t` seconds, counted from 0.
    pub fn turn_at(&self, t: f64) -> usize {
        let at = self.beat(t);
        (self.starts[1..self.starts.len() - 1].iter())
            .take_while(|s| **s as f64 <= at)
            .count()
    }

    /// Where the actor `who` (counted from 0, as many as the places) is
    /// at `t` seconds.
    pub fn stands(&self, who: usize, t: f64) -> Stands {
        let (r, n) = (&self.routine, self.routine.place.len() as i64);
        let (i, at) = (self.turn_at(t), self.beat(t));
        let place =
            |turn: usize| &r.place[(who as i64 + turn as i64 * r.step).rem_euclid(n) as usize];
        let (here, turn) = (place(i), &r.turn[i]);
        let (from, to) = (self.starts[i] as f64, self.starts[i + 1] as f64);
        let mut name = turn.moves[&here.row].clone();
        // Coming in: the first turn's actors start one after another,
        // each on the entering move, played once.
        let entering = r.enter.as_ref().filter(|_| i == 0).and_then(|e| {
            let at_place = (who as i64).rem_euclid(n) as usize + 1;
            let k = if e.order.is_empty() {
                at_place - 1
            } else {
                e.order.iter().position(|p| *p == at_place)?
            };
            let done = (at - from - e.gap * k as f64) / e.beats;
            (done < 1.0).then(|| (e.name.clone(), done.clamp(0.0, 0.9999)))
        });
        let round = if let Some((enter, done)) = entering {
            name = enter;
            done
        } else if turn.once {
            ((at - from) / (to - from)).clamp(0.0, 0.9999)
        } else {
            ((at - from).max(0.0) * turn.speed / self.moves[&name].1).fract()
        };
        // The slide: over the turn's last beats, eased, to the next place.
        let left = to - at;
        let s = if i + 1 < r.turn.len() && r.slide > 0.0 && left < r.slide {
            let x = (1.0 - left / r.slide).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        } else {
            0.0
        };
        let next = place(i + 1);
        let mix = |a: f64, b: f64| a + (b - a) * s;
        Stands {
            at: [mix(here.at[0], next.at[0]), mix(here.at[1], next.at[1])],
            size: mix(here.size, next.size),
            name,
            round,
        }
    }

    /// How lit the actor `who` is at `t` seconds, 0 to 1, in a routine
    /// with a burst: up to its full over the burst's first time before a
    /// turn starts, full as it starts, and gone over its second. The
    /// first turn starts with none; an actor that comes in has its own as
    /// its entering move ends and its turn's move begins, so the bursts
    /// go through the actors in the order they come in.
    pub fn lit(&self, who: usize, t: f64) -> f64 {
        let r = &self.routine;
        if !r.burst {
            return 0.0;
        }
        let [up, going] = r.burst_time.unwrap_or(BURST);
        // A burst at its full at `at` seconds.
        let about = |at: f64| {
            if t < at {
                1.0 - (at - t) / up
            } else {
                1.0 - (t - at) / going
            }
        };
        let turns = (1..r.turn.len()).map(|i| about(self.beats[self.starts[i]]));
        let n = r.place.len();
        let came = r.enter.as_ref().and_then(|e| {
            let at_place = who % n + 1;
            let k = if e.order.is_empty() {
                at_place - 1
            } else {
                e.order.iter().position(|p| *p == at_place)?
            };
            Some(about(
                self.time(self.starts[0] as f64 + e.gap * k as f64 + e.beats),
            ))
        });
        turns.chain(came).fold(0.0, f64::max).clamp(0.0, 1.0)
    }

    /// The routine's move the library's move `driver` stands for: that
    /// move, or one drawn from the same phrase in another build.
    pub fn stands_for(&self, root: &Path, driver: &str) -> Result<Option<String>> {
        if let Some((m, _)) = self.names.iter().find(|(_, lib)| *lib == driver) {
            return Ok(Some(m.clone()));
        }
        let plain = |name: &str| -> Result<Option<super::phrase::Phrase>> {
            let mut p = Move::read(&folder(root, name)?)?.phrase;
            if let Some(p) = p.as_mut() {
                p.build = None;
            }
            Ok(p)
        };
        let Some(of) = plain(driver)? else {
            return Ok(None);
        };
        for (m, lib) in &self.names {
            if plain(lib)?.as_ref() == Some(&of) {
                return Ok(Some(m.clone()));
            }
        }
        Ok(None)
    }

    /// The turns, a line each.
    pub fn said(&self) -> String {
        let mut out = String::new();
        for (i, t) in self.routine.turn.iter().enumerate() {
            let moves: Vec<String> = t.moves.iter().map(|(r, m)| format!("{r} {m}")).collect();
            out.push_str(&format!(
                "turn {:>2}  {:>7.2} s  {:>3} beats  {}{}{}{}\n",
                i + 1,
                self.beats[self.starts[i]],
                self.starts[i + 1] - self.starts[i],
                moves.join(", "),
                if t.speed == 1.0 {
                    String::new()
                } else {
                    format!(", {} times as fast", t.speed)
                },
                if t.once { ", played once" } else { "" },
                if t.name.is_empty() {
                    String::new()
                } else {
                    format!("  ({})", t.name)
                },
            ));
        }
        for n in &self.notes {
            out.push_str(&format!("note: {n}\n"));
        }
        out
    }
}

/// The home's library of moves.
pub(crate) fn library(paths: &gp_evidence::Paths) -> Result<PathBuf> {
    super::library(None, paths)
}

/// The routine of `file`, laid on its song with the library `root`'s
/// moves.
pub(crate) fn read(file: &Path, root: &Path) -> Result<Laid> {
    let r = Routine::read(file)?;
    let dir = file.parent().unwrap_or(Path::new("."));
    let beats = song::Beats::read(&dir.join(&r.beats))?.beats;
    let song = dir.join(&r.song);
    if !song.is_file() {
        bail!(
            "{}: the song {} is not there",
            file.display(),
            song.display()
        );
    }
    // Its charts: each of this song and these beats, where it says which,
    // and with no fault on them.
    let mut charts = Vec::new();
    for c in &r.chart {
        let at = dir.join(c);
        let chart = super::chart::Chart::read(&at)?;
        for (kept, of, what) in [
            (&chart.sha256, &song, "song"),
            (&chart.beats_sha256, &dir.join(&r.beats), "beats"),
        ] {
            if !kept.is_empty() && *kept != super::sha_of(of)? {
                bail!(
                    "{}: its {what} is not {}: the sha256 it keeps is another file's",
                    at.display(),
                    of.display()
                );
            }
        }
        if let Some(f) = chart.fault(beats.len()) {
            bail!("{}: {f}", at.display());
        }
        charts.push(chart);
    }
    let mut l = r.laid(song, beats, |name| {
        let d = folder(root, name)?;
        let video = d.join(Move::read(&d)?.file);
        let seconds = measure::probe(&video)?.seconds;
        Ok((video, seconds))
    })?;
    l.charts = charts;
    Ok(l)
}

/// An actor's clip of a move, drawn in the figure's place.
pub(crate) struct Clip {
    /// Its pictures, in order, all of one size.
    pub pictures: Vec<PathBuf>,
    /// The feet's point in a picture and the figure's height, in the
    /// picture's pixels.
    pub foot: [f64; 2],
    pub tall: f64,
}

/// One actor shown as itself: its clips, by the routine's move.
pub(crate) struct StandIn {
    /// The actor, counted from 0.
    pub who: usize,
    /// Its height in times the plain figure's.
    pub tall: f64,
    pub clips: BTreeMap<String, Clip>,
}

/// A move's figure, cut from its plain ground, or a clip's pictures:
/// every frame, four bytes a pixel.
struct Figure {
    frames: usize,
    size: [usize; 2],
    /// The feet's point and the figure's height, in its pixels.
    foot: [f64; 2],
    tall: f64,
    px: Vec<u8>,
}

impl Figure {
    fn read(video: &Path) -> Result<Self> {
        let scale = format!("scale={SIDE}:{SIDE}");
        let args: [&OsStr; 8] = [
            "-i".as_ref(),
            video.as_os_str(),
            "-vf".as_ref(),
            scale.as_ref(),
            "-f".as_ref(),
            "rawvideo".as_ref(),
            "-pix_fmt".as_ref(),
            "rgb24".as_ref(),
        ];
        let mut all: Vec<&OsStr> = args.to_vec();
        all.push("-".as_ref());
        let raw = ffmpeg(&all, "read a move's figure")?;
        let one = SIDE * SIDE * 3;
        let frames = raw.len() / one;
        if frames == 0 {
            bail!("{} has no frames", video.display());
        }
        let mut px = vec![0u8; frames * SIDE * SIDE * 4];
        let mut seen = vec![false; SIDE * SIDE];
        let mut stack = Vec::new();
        for f in 0..frames {
            let rgb = &raw[f * one..(f + 1) * one];
            let ground = [
                rgb[(2 * SIDE + 2) * 3],
                rgb[(2 * SIDE + 2) * 3 + 1],
                rgb[(2 * SIDE + 2) * 3 + 2],
            ];
            let plain = |k: usize| (0..3).all(|c| rgb[k * 3 + c].abs_diff(ground[c]) <= KEY);
            // The ground is what is plain and reached from the frame's
            // edge: a plain patch inside the figure stays.
            seen.fill(false);
            for k in 0..SIDE {
                stack.extend([k, (SIDE - 1) * SIDE + k, k * SIDE, k * SIDE + SIDE - 1]);
            }
            while let Some(k) = stack.pop() {
                if seen[k] || !plain(k) {
                    continue;
                }
                seen[k] = true;
                let (x, y) = (k % SIDE, k / SIDE);
                if x > 0 {
                    stack.push(k - 1)
                }
                if x + 1 < SIDE {
                    stack.push(k + 1)
                }
                if y > 0 {
                    stack.push(k - SIDE)
                }
                if y + 1 < SIDE {
                    stack.push(k + SIDE)
                }
            }
            let out = &mut px[f * SIDE * SIDE * 4..(f + 1) * SIDE * SIDE * 4];
            for k in 0..SIDE * SIDE {
                out[k * 4..k * 4 + 3].copy_from_slice(&rgb[k * 3..k * 3 + 3]);
                out[k * 4 + 3] = if seen[k] { 0 } else { 255 };
            }
        }
        // How tall the figure stands: the middle of its frames' heights.
        let mut talls: Vec<f64> = (0..frames)
            .map(|f| {
                let rows = (0..SIDE).filter(|y| {
                    (0..SIDE).any(|x| px[(f * SIDE * SIDE + y * SIDE + x) * 4 + 3] > 0)
                });
                rows.count() as f64
            })
            .collect();
        talls.sort_by(f64::total_cmp);
        Ok(Self {
            frames,
            size: [SIDE, SIDE],
            foot: [SIDE as f64 / 2.0, SIDE as f64 * FOOT],
            tall: talls[frames / 2].max(1.0),
            px,
        })
    }

    /// A clip's pictures.
    fn pictures(c: &Clip) -> Result<Self> {
        let mut px = Vec::new();
        let mut size = [0usize; 2];
        for f in &c.pictures {
            let p = gp_theme::pix::Rgba::load(f).map_err(|e| anyhow!("{}: {e}", f.display()))?;
            let here = [p.width as usize, p.height as usize];
            if px.is_empty() {
                size = here;
            } else if here != size {
                bail!("{}: a clip's pictures are of one size", f.display());
            }
            for y in 0..p.height {
                for x in 0..p.width {
                    px.extend_from_slice(&p.get(x, y));
                }
            }
        }
        if c.pictures.is_empty() || size[0] < 2 || size[1] < 2 {
            bail!("a clip has pictures");
        }
        Ok(Self {
            frames: c.pictures.len(),
            size,
            foot: c.foot,
            tall: c.tall.max(1.0),
            px,
        })
    }

    /// Draws the frame `round` of the way round on `to`, its feet at
    /// `at`, each of its pixels `scale` of the video's.
    /// `lit` of the way to white, and `cover` of its own cover.
    fn draw(&self, to: &mut [u8], round: f64, at: [f64; 2], scale: f64, lit: f64, cover: f64) {
        let f = ((round * self.frames as f64) as usize).min(self.frames - 1);
        let [w, h] = self.size;
        let src = &self.px[f * w * h * 4..(f + 1) * w * h * 4];
        let (x0, y0) = (at[0] - self.foot[0] * scale, at[1] - self.foot[1] * scale);
        let (x1, y1) = (x0 + w as f64 * scale, y0 + h as f64 * scale);
        let by = 1.0 / scale;
        for y in (y0.floor().max(0.0) as usize)..(y1.ceil().max(0.0) as usize).min(SIZE[1]) {
            for x in (x0.floor().max(0.0) as usize)..(x1.ceil().max(0.0) as usize).min(SIZE[0]) {
                let (sx, sy) = (
                    (x as f64 + 0.5 - x0) * by - 0.5,
                    (y as f64 + 0.5 - y0) * by - 0.5,
                );
                if sx < 0.0 || sy < 0.0 || sx > (w - 1) as f64 || sy > (h - 1) as f64 {
                    continue;
                }
                let (ix, iy) = ((sx as usize).min(w - 2), (sy as usize).min(h - 2));
                let (fx, fy) = (sx - ix as f64, sy - iy as f64);
                let mut c = [0.0f64; 4];
                for (dx, dy, part) in [
                    (0, 0, (1.0 - fx) * (1.0 - fy)),
                    (1, 0, fx * (1.0 - fy)),
                    (0, 1, (1.0 - fx) * fy),
                    (1, 1, fx * fy),
                ] {
                    let p = &src[((iy + dy) * w + ix + dx) * 4..][..4];
                    let a = f64::from(p[3]) / 255.0 * part;
                    for k in 0..3 {
                        c[k] += f64::from(p[k]) * a;
                    }
                    c[3] += a;
                }
                if c[3] <= 0.0 {
                    continue;
                }
                for k in 0..3 {
                    c[k] = (c[k] + (255.0 * c[3] - c[k]) * lit) * cover;
                }
                c[3] *= cover;
                let d = &mut to[(y * SIZE[0] + x) * 3..][..3];
                for k in 0..3 {
                    d[k] = (c[k] + f64::from(d[k]) * (1.0 - c[3]))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Capital letters and digits on a frame, each dot `by` pixels.
fn letters(to: &mut [u8], x: usize, y: usize, by: usize, text: &str, colour: [u8; 3]) {
    for (i, ch) in text.chars().enumerate() {
        for (r, bits) in gp_present::settings::glyph(ch).iter().enumerate() {
            for col in 0..5usize {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                for (dx, dy) in (0..by).flat_map(|a| (0..by).map(move |b| (a, b))) {
                    let (px, py) = (x + (i * 6 + col) * by + dx, y + r * by + dy);
                    if px < SIZE[0] && py < SIZE[1] {
                        to[(py * SIZE[0] + px) * 3..][..3].copy_from_slice(&colour);
                    }
                }
            }
        }
    }
}

/// Draws the routine over its song as a video: every actor a plain
/// figure in its place, from `from` seconds of the song for `seconds`
/// (default: the whole routine).
pub(crate) fn watch(
    l: &Laid,
    from: Option<f64>,
    seconds: Option<f64>,
    out: &Path,
    actor: Option<&StandIn>,
) -> Result<[f64; 2]> {
    let [first, last] = l.span();
    let from = from.unwrap_or(first).clamp(first, last);
    let to = seconds.map_or(last, |s| (from + s).min(last));
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args([
            "-s",
            &format!("{}x{}", SIZE[0], SIZE[1]),
            "-r",
            &format!("{FPS}"),
            "-i",
            "-",
        ])
        .args([
            "-ss",
            &format!("{from}"),
            "-t",
            &format!("{}", to - from),
            "-i",
        ])
        .arg(&l.song)
        .args([
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-c:a", "aac",
        ])
        .args(["-shortest", "-movflags", "+faststart"])
        .arg(out)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            anyhow!("ffmpeg can't be run ({e}): a routine's video needs it. Install ffmpeg")
        })?;
    let mut pipe = child.stdin.take().context("ffmpeg's input")?;
    let actors = l.routine.place.len();
    let mut figures: BTreeMap<String, Figure> = BTreeMap::new();
    let mut frame = vec![0u8; SIZE[0] * SIZE[1] * 3];
    let floor = (SIZE[1] as f64 * 0.42) as usize;
    let mut held = usize::MAX;
    for n in 0..((to - from) * FPS) as usize {
        let t = from + n as f64 / FPS;
        let i = l.turn_at(t);
        if i != held {
            // Only this turn's figures and the next's are kept.
            let wanted: Vec<&String> = (l.routine.turn[i..].iter().take(2))
                .flat_map(|t| t.moves.values())
                .chain(l.routine.enter.iter().filter(|_| i == 0).map(|e| &e.name))
                .collect();
            let own = |name: &String| format!("clip of {name}");
            figures.retain(|k, _| wanted.iter().any(|w| *w == k || own(w) == *k));
            for (name, c) in actor.iter().flat_map(|a| &a.clips) {
                if wanted.contains(&name) && !figures.contains_key(&own(name)) {
                    figures.insert(own(name), Figure::pictures(c)?);
                }
            }
            for name in wanted {
                if !figures.contains_key(name) {
                    figures.insert(name.clone(), Figure::read(&l.moves[name].0)?);
                }
            }
            held = i;
        }
        for (k, px) in frame.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *px = if k / SIZE[0] < floor {
                [58, 62, 84]
            } else {
                [74, 78, 104]
            };
        }
        // A burst of light on the bar line a turn starts on: every actor
        // goes to white and back in a few frames, a halo round it. It
        // marks the beat, and with no slide it is how an actor goes from
        // one place and move to the next.
        // The actors further up the picture first: they stand behind.
        let mut stands: Vec<(usize, Stands)> = (0..actors)
            .map(|a| (a, l.stands(a, (t + l.routine.lead).min(to))))
            .collect();
        stands.sort_by(|a, b| a.1.at[1].total_cmp(&b.1.at[1]));
        for (who, s) in &stands {
            let lit = l.lit(*who, (t + l.routine.lead).min(to));
            let plain = &figures[&s.name];
            let scale = s.size * SIZE[1] as f64 / SIDE as f64;
            // The actor's own clip of the move, one height in every move:
            // a plain figure's video is framed to its take, so its figure
            // is not one size from move to move, and the actor's is.
            let (shown, scale) = actor
                .filter(|a| a.who == *who)
                .and_then(|a| Some((a, figures.get(&format!("clip of {}", s.name))?)))
                .map_or((plain, scale), |(a, c)| {
                    (c, scale * STANDS * SIDE as f64 / c.tall * a.tall)
                });
            let at = [s.at[0] * SIZE[0] as f64, s.at[1] * SIZE[1] as f64];
            if lit > 0.0 {
                // The halo: its own shape, a little larger, about its middle.
                let wide = 1.0 + 0.14 * lit;
                let up = shown.tall * scale * (wide - 1.0) / 2.0;
                shown.draw(
                    &mut frame,
                    s.round,
                    [at[0], at[1] + up],
                    scale * wide,
                    1.0,
                    0.5 * lit,
                );
            }
            shown.draw(&mut frame, s.round, at, scale, 0.92 * lit, 1.0);
        }
        let turn = &l.routine.turn[i];
        let head = format!(
            "TURN {} OF {}  {}",
            i + 1,
            l.routine.turn.len(),
            turn.name.to_uppercase()
        );
        letters(&mut frame, 16, 14, 3, &head, [255, 208, 80]);
        let moves: Vec<String> = turn.moves.iter().map(|(r, m)| format!("{r} {m}")).collect();
        letters(
            &mut frame,
            16,
            46,
            2,
            &moves.join("   ").to_uppercase(),
            [255, 255, 255],
        );
        let clock = format!("{}:{:02}", t as usize / 60, t as usize % 60);
        letters(&mut frame, SIZE[0] - 100, 14, 3, &clock, [255, 255, 255]);
        if l.beats.iter().any(|b| (0.0..MARK).contains(&(t - b))) {
            for (y, x) in (0..28usize).flat_map(|y| (0..28usize).map(move |x| (y, x))) {
                if (y as i32 - 14).pow(2) + (x as i32 - 14).pow(2) <= 196 {
                    let k = ((SIZE[1] - 44 + y) * SIZE[0] + SIZE[0] - 44 + x) * 3;
                    frame[k..k + 3].copy_from_slice(&[255, 72, 104]);
                }
            }
        }
        pipe.write_all(&frame)
            .context("writing a frame to ffmpeg")?;
    }
    drop(pipe);
    let o = child.wait_with_output()?;
    if !o.status.success() {
        bail!(
            "ffmpeg can't make the routine's video: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok([from, to])
}

/// A routine as the two tables a game plays it from (docs/moves.md, "A
/// routine in a game"; `gp_sim::routine`): whole frames and pixels.
pub(crate) struct Table {
    /// The moves by number: the actors' entity's `plays` names.
    pub names: Vec<String>,
    /// A row a place: x, y, size, enter, enter_frames, enter_wait.
    pub places: Vec<[i64; 6]>,
    /// Each place's `cast`, whose its actor is (GitHub issue 464): the
    /// places' seventh column. Empty when no place says one.
    pub cast: Vec<i64>,
    /// A row a place of a turn, then the end's: at, slide, step, move,
    /// round, burst, burst_up.
    pub turns: Vec<[i64; 7]>,
    /// A row a tap of a chart, each chart's in time order: tap_at,
    /// tap_lane, tap_hold, tap_chart. Empty for a routine with no chart.
    pub taps: Vec<[i64; 4]>,
    /// A word for each chart, by its number: its level, or its file.
    pub charts: Vec<String>,
    /// The frames a second and the picture's pixels it was made for.
    pub fps: f64,
    pub size: [u32; 2],
    /// The routine's lead in frames: the entity's `ext_params.lead`.
    pub lead: i64,
    pub notes: Vec<String>,
    /// Each move as the table has it, once: the routine's name for it,
    /// its number and the frames of its round.
    pub uses: Vec<(String, usize, i64)>,
}

/// One move of a routine as one of a game's actors' entities shows it in
/// a theme: the report's row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Held {
    pub entity: String,
    /// The routine's move and its name in the library.
    #[serde(rename = "move")]
    pub name: String,
    pub library: String,
    /// The entity's `plays` name for it and the frames of its round.
    pub play: String,
    pub round: i64,
    /// The theme's clip of it, by its pictures' folder, and its frames.
    pub clip: Option<String>,
    pub frames: Option<u64>,
    /// What is wrong, or nothing.
    pub wrong: Option<String>,
}

/// The game a table is made for: its frames a second, its picture, the
/// entities of its actors and their `plays` names.
pub(crate) struct Stage {
    pub fps: f64,
    pub size: [u32; 2],
    pub entities: Vec<String>,
    pub names: Vec<String>,
    model: gp_model::Model,
}

/// With no game: a picture of 256 by 240 at 60 frames a second.
const PLAIN: (f64, [u32; 2]) = (60.0, [256, 240]);

impl Stage {
    /// The game in `dir`: each entity whose `ext_tables` name a routine's
    /// columns is one of its actors'.
    pub fn read(dir: &Path) -> Result<Self> {
        let file = gp_model::parts::main_file(dir);
        let model = gp_model::parts::read(dir).map_err(|e| anyhow!("{}: {e}", file.display()))?;
        let reads = |e: &gp_model::model::Entity| {
            gp_sim::routine::COLUMNS
                .iter()
                .all(|c| e.core.ext_tables.contains_key(*c))
        };
        let actors: Vec<(&String, &gp_model::model::Entity)> =
            model.entities.iter().filter(|(_, e)| reads(e)).collect();
        let Some((entity, e)) = actors.first() else {
            bail!(
                "{}: no entity reads a routine's tables: its ext_tables name {}",
                file.display(),
                gp_sim::routine::COLUMNS.join(", ")
            );
        };
        let plays = |e: &gp_model::model::Entity| {
            (e.core.plays.clone()).filter(|p| usize::from(p.word) != gp_sim::routine::SIZE)
        };
        let Some(names) = plays(e).map(|p| p.names) else {
            bail!(
                "{}: entities.{entity} has `plays`, the routine's moves by name, in a word other than {}",
                file.display(),
                gp_sim::routine::SIZE
            );
        };
        // The tables number the moves once, for every entity that reads
        // them.
        if let Some((other, _)) =
            (actors.iter()).find(|(_, e)| plays(e).map(|p| p.names).as_ref() != Some(&names))
        {
            bail!(
                "{}: entities.{other} and entities.{entity} read one routine's tables, so their `plays` have the same names in the same order, in a word other than {}",
                file.display(),
                gp_sim::routine::SIZE
            );
        }
        let entities = actors.iter().map(|(n, _)| (*n).clone()).collect();
        if !model.counters.contains_key(gp_sim::routine::SONG) {
            bail!(
                "{}: the model has no counter `{}`, the song's frame",
                file.display(),
                gp_sim::routine::SONG
            );
        }
        let rate = model.model.frame_rate;
        Ok(Self {
            fps: rate.num as f64 / rate.den.max(1) as f64,
            size: model.cameras.values().next().map_or(PLAIN.1, |c| c.size),
            entities,
            names,
            model,
        })
    }

    /// What of the game a table doesn't fit, a line each.
    fn notes(&self, t: &Table) -> Vec<String> {
        let mut out = Vec::new();
        let level = (self.model.model.start_level.as_ref())
            .and_then(|l| self.model.levels.get(l))
            .or(self.model.levels.values().next());
        let there = level.map_or(0, |l| {
            l.core
                .spawn
                .iter()
                .filter(|s| self.entities.contains(&s.entity))
                .count()
        });
        if there != t.places.len() {
            out.push(format!(
                "the routine has {} places and the game's first level {there} of {}: there are as many actors as places",
                t.places.len(),
                self.entities.join(", ")
            ));
        }
        // A burst the actors' entities don't read is not shown.
        if t.turns.iter().any(|r| r[5] > 0) {
            for entity in &self.entities {
                let tables = &self.model.entities[entity].core.ext_tables;
                if let Some(c) = (gp_sim::routine::BURST.iter()).find(|c| !tables.contains_key(**c))
                {
                    out.push(format!(
                        "the routine has a burst and entities.{entity}'s ext_tables name no `{c}`: the game shows none"
                    ));
                }
            }
        }
        // Charts no entity of the game reads are judged by nothing.
        if !t.taps.is_empty()
            && !self
                .model
                .entities
                .values()
                .any(|e| (gp_sim::routine::TAPS.iter()).all(|c| e.core.ext_tables.contains_key(*c)))
        {
            out.push(format!(
                "the routine has charts and no entity's ext_tables name {}: the game judges no press",
                gp_sim::routine::TAPS.join(", ")
            ));
        }
        // Each move's clip of the model's, held to the frames the routine
        // plays it over.
        let n = t.places.len();
        for entity in &self.entities {
            let clips = (self.model.entities[entity].core.sprite.as_ref())
                .map_or(&[][..], |s| &s.clips[..]);
            let mut seen = Vec::new();
            let rows = t.turns[..t.turns.len() - 1].iter().map(|r| (r[3], r[4]));
            let enters = (t.places.iter().filter(|p| p[3] > 0)).map(|p| (p[3] - 1, p[4]));
            for (i, (m, round)) in rows.chain(enters).enumerate() {
                if seen.contains(&(m, round)) {
                    continue;
                }
                seen.push((m, round));
                let name = &t.names[m as usize];
                let turn = if i < t.turns.len() - 1 {
                    format!("turn {}", i / n + 1)
                } else {
                    "coming in".to_owned()
                };
                match clips.iter().find(|c| c.play.as_ref() == Some(name)) {
                    None => out.push(format!(
                        "{turn}: entities.{entity} has no clip of the model's that plays {name} over {round} frames: a theme draws it, or nothing shows it"
                    )),
                    Some(c) => {
                        let long = i64::from(c.every.unwrap_or(1)) * c.frames.len() as i64;
                        if long != round {
                            out.push(format!(
                                "{turn}: {name} is played over {round} frames and entities.{entity}'s clip of it in the model is {long}"
                            ));
                        }
                    }
                }
            }
        }
        out
    }
}

impl Stage {
    /// Each move of the table `t` of the routine `l` as each of the
    /// actors' entities shows it in the theme at `theme`: its `#+ play`
    /// lines of the move's `plays` name, which a game shows over the frames
    /// of its round whatever their length (GitHub issue 466).
    /// A clip is as long as its `every`, or with none as its last line's
    /// end.
    pub fn held(&self, l: &Laid, t: &Table, theme: &Path) -> Result<Vec<Held>> {
        let file = theme.join("art.txt");
        let text =
            fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
        let rules = gp_present::art::ArtRules::read(&text)
            .map_err(|e| anyhow!("{}: {e}", file.display()))?;
        let mut out = Vec::new();
        for entity in &self.entities {
            for (name, number, round) in &t.uses {
                let play = &t.names[*number];
                // Its own lines, or those of the entity it takes them from.
                let lines: Vec<_> = rules.plays_of(entity, play).collect();
                let frames = (lines.iter().map(|p| p.every).find(|e| *e > 0))
                    .or_else(|| lines.iter().map(|p| p.to).max());
                // A clip's pictures are a folder of their own.
                let clip = lines.first().map(|p| {
                    let art = Path::new(&p.art.art);
                    let of = art.parent().filter(|d| d.file_name().is_some());
                    (of.unwrap_or(art).file_name())
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                });
                // A clip of any length is shown over the round's frames.
                let wrong = match frames {
                    None => Some(format!("the theme has no `#+ play {entity} {play}`")),
                    Some(_) => None,
                };
                out.push(Held {
                    entity: entity.clone(),
                    name: name.clone(),
                    library: l.names.get(name).unwrap_or(name).clone(),
                    play: play.clone(),
                    round: *round,
                    clip,
                    frames,
                    wrong,
                });
            }
        }
        Ok(out)
    }
}

/// A move's name as a model's `plays` names it (GitHub issue 462): the
/// library's name with `_` in the place of every character a model's name
/// can't have, so `side-step` is `side_step`. The table's numbers, its
/// notes and a theme's check all go by this.
pub(crate) fn plays_name(m: &str) -> String {
    m.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// The names of a table's assets in a game's authored.toml.
const ASSETS: [&str; 3] = ["routine_places", "routine_turns", "routine_taps"];

/// A game's authored.toml `text` with the table's two assets in the place
/// of the first of those it has by their names, or at its end: an asset is
/// its `[[asset]]` line, the comment lines right over it, and what follows
/// to the next asset's.
pub(crate) fn placed(text: &str, t: &Table) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut starts: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].trim() == "[[asset]]")
        .map(|mut i| {
            while i > 0 && lines[i - 1].starts_with('#') {
                i -= 1;
            }
            i
        })
        .collect();
    let first = starts.first().copied().unwrap_or(lines.len());
    starts.push(lines.len());
    let mut out: Vec<String> = lines[..first].iter().map(|l| (*l).to_owned()).collect();
    let mut made = false;
    let put = |out: &mut Vec<String>| {
        out.extend(t.text().lines().map(str::to_owned));
        out.push(String::new());
    };
    for w in starts.windows(2) {
        let block = &lines[w[0]..w[1]];
        let own = block.iter().any(|l| {
            (l.strip_prefix("name = "))
                .is_some_and(|n| ASSETS.contains(&n.trim().trim_matches('"')))
        });
        if !own {
            out.extend(block.iter().map(|l| (*l).to_owned()));
        } else if !std::mem::replace(&mut made, true) {
            put(&mut out);
        }
    }
    if !made {
        if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        put(&mut out);
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out.join("\n") + "\n"
}

/// The lines `new` has and `old` has not, and the other way, as a change
/// is shown: `-` before a line that goes and `+` before one that comes.
pub(crate) fn changes(old: &str, new: &str) -> String {
    let gone = old.lines().filter(|l| !new.lines().any(|n| n == *l));
    let come = new.lines().filter(|l| !old.lines().any(|o| o == *l));
    (gone.map(|l| format!("- {l}\n")))
        .chain(come.map(|l| format!("+ {l}\n")))
        .collect()
}

/// The report's rows, a line each.
pub(crate) fn held_said(rows: &[Held]) -> String {
    let mut out = String::new();
    for h in rows {
        out.push_str(&format!(
            "  {}  {} ({})  plays {} over {} frames  {}  {}\n",
            h.entity,
            h.name,
            h.library,
            h.play,
            h.round,
            match (&h.clip, h.frames) {
                (Some(c), Some(f)) => format!("clip {c}, {f} frames"),
                _ => "no clip".to_owned(),
            },
            h.wrong.as_deref().unwrap_or("ok"),
        ));
    }
    out
}

impl Laid {
    /// The seconds the song is at on beat `b`, parts of a beat too:
    /// [`Laid::beat`] the other way.
    fn time(&self, b: f64) -> f64 {
        let k = (b.max(0.0) as usize).min(self.beats.len() - 2);
        self.beats[k] + (b - k as f64) * (self.beats[k + 1] - self.beats[k])
    }

    /// The routine as a game's tables, for `stage` or with none a plain
    /// picture, its moves then numbered in their names' order. A move is
    /// the entity's `plays` name for it over its beats a round (`hop_2`),
    /// for a clip made that long, or else its own name. Every time
    /// is the nearest frame of the song from its start, and a move's round
    /// is its share of its turn's frames, so a turn starts on its beat
    /// however the song's tempo wanders within it.
    pub fn table(&self, stage: Option<&Stage>) -> Result<Table> {
        let r = &self.routine;
        let (fps, size) = stage.map_or(PLAIN, |s| (s.fps, s.size));
        let names: Vec<String> = stage.map_or_else(
            || {
                let mut all: Vec<String> = self.moves.keys().map(|m| plays_name(m)).collect();
                all.sort();
                all.dedup();
                all
            },
            |s| s.names.clone(),
        );
        // A move's number: the name for it over these beats a round
        // (`hop_2`) when the entity has one, else the move's own, each as
        // a model names it ([`plays_name`]).
        let number = |m: &str, beats: f64| -> Result<i64> {
            let m = &plays_name(m);
            let over = format!("{m}_{}", beats.round());
            (names.iter().position(|n| *n == over))
                .or_else(|| names.iter().position(|n| n == m))
                .map(|n| n as i64)
                .ok_or_else(|| {
                    anyhow!(
                        "the game's entity has no `plays` name {m} or {over} for the routine's move: it has {}",
                        names.join(", ")
                    )
                })
        };
        let frame = |b: f64| (self.time(b) * fps).round() as i64;
        let (w, h) = (f64::from(size[0]), f64::from(size[1]));
        let n = r.place.len();
        let first = self.starts[0] as f64;
        let mut places = Vec::new();
        for (p, place) in r.place.iter().enumerate() {
            let mut row = [
                (place.at[0] * w).round() as i64,
                (place.at[1] * h).round() as i64,
                (place.size * h).round() as i64,
                0,
                0,
                0,
            ];
            if let Some(e) = &r.enter {
                let k = (e.order.iter().position(|o| *o == p + 1)).unwrap_or(p) as f64;
                row[3] = number(&e.name, e.beats)? + 1;
                row[4] = (frame(first + e.gap * k + e.beats) - frame(first + e.gap * k)).max(1);
                row[5] = frame(first + e.gap * k) - frame(first);
            }
            places.push(row);
        }
        let (mut turns, mut uses) = (Vec::new(), Vec::new());
        for (i, t) in r.turn.iter().enumerate() {
            let (from, to) = (self.starts[i] as f64, self.starts[i + 1] as f64);
            let (at, end) = (frame(from), frame(to));
            let slide = if i + 1 < r.turn.len() {
                end - frame((to - r.slide.max(0.0)).max(from))
            } else {
                0
            };
            // A burst as the turn starts, its frames going and coming up
            // before it. The first turn's is each actor's own, as it has
            // come in; with no one coming in the first turn has none.
            let [up, going] = if r.burst && (i > 0 || r.enter.is_some()) {
                let [up, going] = r.burst_time.unwrap_or(BURST);
                [up, going].map(|s| ((s * fps).round() as i64).max(1))
            } else {
                [0, 0]
            };
            for place in &r.place {
                let name = &t.moves[&place.row];
                let beats = if t.once {
                    to - from
                } else {
                    self.moves[name].1 / t.speed
                };
                let round = (((end - at) as f64 * beats / (to - from)).round() as i64).max(1);
                let used = (name.clone(), number(name, beats)? as usize, round);
                if !uses.contains(&used) {
                    uses.push(used);
                }
                turns.push([
                    at,
                    slide,
                    r.step.rem_euclid(n as i64),
                    number(name, beats)?,
                    round.max(1),
                    going,
                    up,
                ]);
            }
        }
        turns.push([frame(self.starts[r.turn.len()] as f64), 0, 0, 0, 0, 0, 0]);
        // The charts' taps: a beat's frame as a turn's, a hold to the
        // frame of its end.
        let mut taps = Vec::new();
        for (n, c) in self.charts.iter().enumerate() {
            for t in c.sorted() {
                let at = frame(t.at);
                taps.push([at, t.lane as i64, frame(t.at + t.hold) - at, n as i64]);
            }
        }
        let charts = (self.charts.iter().zip(&r.chart))
            .map(|(c, file)| {
                if c.level.is_empty() {
                    file.display().to_string()
                } else {
                    c.level.clone()
                }
            })
            .collect();
        let most = (places.iter().flatten())
            .chain(turns.iter().flatten())
            .chain(taps.iter().flatten())
            .copied()
            .max();
        if most.is_some_and(|m| m > 0xFFFF) {
            bail!(
                "the routine runs past frame 65535, the most a table's number holds: at {fps} frames a second that is {:.0} seconds of the song",
                65535.0 / fps
            );
        }
        if let (Some(e), Some(row)) = (&r.enter, places.first()) {
            uses.push((e.name.clone(), row[3] as usize - 1, row[4]));
        }
        let cast: Vec<i64> = if r.place.iter().any(|p| p.cast != 0) {
            r.place.iter().map(|p| p.cast).collect()
        } else {
            Vec::new()
        };
        let mut t = Table {
            cast,
            names,
            places,
            turns,
            taps,
            charts,
            fps,
            size,
            lead: (r.lead * fps).round() as i64,
            notes: Vec::new(),
            uses,
        };
        let [
            x,
            y,
            size,
            enter,
            enter_frames,
            enter_wait,
            at,
            slide,
            step,
            mv,
            round,
            burst,
            burst_up,
        ] = t.columns();
        let chart = gp_sim::routine::Chart {
            x: &x,
            y: &y,
            size: &size,
            enter: &enter,
            enter_frames: &enter_frames,
            enter_wait: &enter_wait,
            at: &at,
            slide: &slide,
            step: &step,
            mv: &mv,
            round: &round,
            burst: &burst,
            burst_up: &burst_up,
            cast: &t.cast,
        };
        if let Some(f) = chart.fault(t.names.len()) {
            bail!("the routine makes no table a game can play: {f}");
        }
        let cols: [Vec<i64>; 4] = std::array::from_fn(|k| t.taps.iter().map(|r| r[k]).collect());
        let names = gp_sim::routine::TAPS;
        let held =
            gp_sim::routine::Taps::of(|n| &cols[names.iter().position(|x| *x == n).unwrap_or(0)]);
        if let Some(f) = held.fault() {
            bail!("the routine's charts make no table a game can play: {f}");
        }
        // A move the model names another way than the library does.
        t.notes = (self.moves.keys())
            .filter(|m| plays_name(m) != **m)
            .map(|m| {
                format!(
                    "the move {m} is `{}` among the `plays` names: a model's name has letters, digits and `_`",
                    plays_name(m)
                )
            })
            .collect();
        t.notes.extend(stage.map_or_else(Vec::new, |s| s.notes(&t)));
        Ok(t)
    }
}

impl Table {
    /// Its columns, in `gp_sim::routine::COLUMNS`' order, then its
    /// `BURST`'s.
    pub fn columns(&self) -> [Vec<i64>; 13] {
        std::array::from_fn(|c| {
            if c < 6 {
                self.places.iter().map(|r| r[c]).collect()
            } else {
                self.turns.iter().map(|r| r[c - 6]).collect()
            }
        })
    }

    /// The tables as two assets of a game's authored.toml
    /// (docs/originals.md), with what else the game's model says.
    pub fn text(&self) -> String {
        let rows = |rows: &mut dyn Iterator<Item = &[i64]>| {
            rows.map(|r| format!("  {r:?},\n")).collect::<String>()
        };
        let names: Vec<String> = self.names.iter().map(|n| format!("{n:?}")).collect();
        // A place's row, with whose its actor is where the routine says.
        let places: Vec<Vec<i64>> = (self.places.iter().enumerate())
            .map(|(p, r)| r.iter().copied().chain(self.cast.get(p).copied()).collect())
            .collect();
        format!(
            "# A routine's tables (docs/moves.md, \"A routine in a game\"), written by\n\
             # gp move routine --table for a picture of {} by {} at {} frames a second.\n\
             # The moves by number are the actors' entity's plays: names = [{}]\n\
             # The routine's lead is its ext_params: lead = {}\n\
             [[asset]]\nname = \"routine_places\"\nformat = \"table\"\n\
             columns = [\"x\", \"y\", \"size\", \"enter\", \"enter_frames\", \"enter_wait\"{}]\n\
             rows = [\n{}]\n\n\
             [[asset]]\nname = \"routine_turns\"\nformat = \"table\"\n\
             columns = [\"at\", \"slide\", \"step\", \"move\", \"round\", \"burst\", \"burst_up\"]\n\
             rows = [\n{}]\n{}",
            self.size[0],
            self.size[1],
            self.fps,
            names.join(", "),
            self.lead,
            if self.cast.is_empty() {
                ""
            } else {
                ", \"cast\""
            },
            rows(&mut places.iter().map(|r| &r[..])),
            rows(&mut self.turns.iter().map(|r| &r[..])),
            if self.charts.is_empty() {
                String::new()
            } else {
                let charts: Vec<String> = (self.charts.iter().enumerate())
                    .map(|(n, c)| format!("{n} {c}"))
                    .collect();
                format!(
                    "\n# The taps of the routine's charts (docs/moves.md, \"A chart of presses\"): the\n\
                     # song's frame, the lane, the frames held and the chart. The charts by\n\
                     # number, which the model's counter `chart` chooses: {}\n\
                     [[asset]]\nname = \"routine_taps\"\nformat = \"table\"\n\
                     columns = [\"tap_at\", \"tap_lane\", \"tap_hold\", \"tap_chart\"]\n\
                     rows = [\n{}]\n",
                    charts.join(", "),
                    rows(&mut self.taps.iter().map(|r| &r[..])),
                )
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game's authored.toml takes a routine's tables in the place of its
    /// own of their names, keeps the assets round them with their
    /// comments, takes the same again with no change, and one with none
    /// takes them at its end.
    #[test]
    fn a_table_goes_in_the_place_of_the_game_s_own() {
        let t = Table {
            names: vec!["hop".into()],
            places: vec![[1, 2, 3, 0, 0, 0]],
            cast: Vec::new(),
            turns: vec![[0, 0, 0, 0, 60, 0, 0], [120, 0, 0, 0, 0, 0, 0]],
            taps: Vec::new(),
            charts: Vec::new(),
            fps: 60.0,
            size: [256, 240],
            lead: 0,
            notes: Vec::new(),
            uses: Vec::new(),
        };
        let was = "format = \"0.1.0\"\n\n# Tiles.\n[[asset]]\nname = \"tiles\"\n\n\
            # Old places.\n[[asset]]\nname = \"routine_places\"\nrows = [[9]]\n\n\
            [[asset]]\nname = \"routine_turns\"\nrows = [[9]]\n\n\
            # The stage.\n[[asset]]\nname = \"level\"\n";
        let now = placed(was, &t);
        let want = format!(
            "format = \"0.1.0\"\n\n# Tiles.\n[[asset]]\nname = \"tiles\"\n\n{}\n\
             # The stage.\n[[asset]]\nname = \"level\"\n",
            t.text()
        );
        assert_eq!(now, want);
        assert_eq!(placed(&now, &t), now);
        assert!(changes(was, &now).contains("- rows = [[9]]\n"));
        assert_eq!(changes(&now, &now), "");
        let none = "format = \"0.1.0\"\n\n[[asset]]\nname = \"tiles\"\n";
        assert_eq!(placed(none, &t), format!("{none}\n{}", t.text()));
    }

    /// The scratch game's two entities and a theme with a clip of the
    /// right length for one move, one too short for another, and none for
    /// the third or for the other entity: a row for each says which.
    #[test]
    fn a_theme_s_clips_are_held_to_the_routine_s_rounds() {
        let text = r#"
format = "gp-routine 1"
song = "s.m4a"
beats = "s.beats.toml"
prefix = "show-"
[[place]]
row = "back"
at = [0.2, 0.4]
size = 0.2
[enter]
move = "rise"
beats = 1
[[turn]]
at = 0.0
moves = { back = "sway" }
[[turn]]
at = 4.0
moves = { back = "hop" }
"#;
        let r: Routine = toml::from_str(text).unwrap();
        let beats: Vec<f64> = (0..=16).map(|i| f64::from(i) * 0.5).collect();
        let seconds = |n: &str| match n {
            "show-sway" => 2.0,
            "show-hop" => 1.0,
            _ => 0.5,
        };
        let l = (r.laid("s.m4a".into(), beats, |n| Ok((n.into(), seconds(n))))).unwrap();
        let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/routine");
        let stage = Stage::read(&game).unwrap();
        let t = l.table(Some(&stage)).unwrap();
        let theme = tempfile::tempdir().unwrap();
        let art = "gp-art 1\n\
            #+ play actor sway 0 60 art/clips/sway-a/1.png 16 16 0 0 every=120\n\
            #+ play actor sway 60 120 art/clips/sway-a/2.png 16 16 0 0 every=120\n\
            #+ play actor hop 0 30 art/clips/hop-a/1.png 16 16 0 0\n";
        fs::write(theme.path().join("art.txt"), art).unwrap();
        let rows = stage.held(&l, &t, theme.path()).unwrap();
        let said: Vec<String> = (rows.iter())
            .map(|h| {
                format!(
                    "{} {} {} {} {:?} {}",
                    h.entity,
                    h.library,
                    h.play,
                    h.round,
                    h.clip,
                    h.wrong.as_deref().unwrap_or("ok")
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                "actor show-sway sway 120 Some(\"sway-a\") ok",
                // A clip of 30 frames is shown over the round's 60.
                "actor show-hop hop 60 Some(\"hop-a\") ok",
                "actor rise rise 30 None the theme has no `#+ play actor rise`",
                "soloist show-sway sway 120 None the theme has no `#+ play soloist sway`",
                "soloist show-hop hop 60 None the theme has no `#+ play soloist hop`",
                "soloist rise rise 30 None the theme has no `#+ play soloist rise`",
            ]
        );
    }

    /// Three places in two rows and two turns of eight beats: each actor
    /// does its place's row's move, goes round it by the beat, and over
    /// the turn's last beat slides to the next place and takes its move.
    #[test]
    fn an_actor_does_its_places_move_and_slides_on_at_the_turns_end() {
        let text = r#"
format = "gp-routine 1"
song = "s.m4a"
beats = "s.beats.toml"
[[place]]
row = "back"
at = [0.2, 0.4]
size = 0.3
[[place]]
row = "back"
at = [0.8, 0.4]
size = 0.3
[[place]]
row = "front"
at = [0.5, 0.9]
size = 0.5
cast = 1
[enter]
move = "rise"
beats = 1
gap = 0.5
order = [3, 1, 2]
[[turn]]
at = 0.0
moves = { back = "hop", front = "spin" }
[[turn]]
at = 4.0
moves = { back = "spin", front = "hop" }
speed = 2
"#;
        let r: Routine = toml::from_str(text).unwrap();
        let beats: Vec<f64> = (0..=16).map(|i| f64::from(i) * 0.5).collect();
        // hop is 4 beats round, spin 6.
        let l = r
            .laid("s.m4a".into(), beats, |n| {
                Ok((n.into(), if n == "hop" { 2.0 } else { 3.0 }))
            })
            .unwrap();
        let s = l.stands(0, 1.0);
        assert_eq!((s.name.as_str(), s.at, s.round), ("hop", [0.2, 0.4], 0.5));
        // Coming in: the third place's actor first, then the first's half
        // a beat on, which is half way through its beat a quarter second in.
        assert_eq!(l.stands(2, 0.0).name, "rise");
        let s = l.stands(0, 0.5);
        assert_eq!((s.name.as_str(), s.round), ("rise", 0.5));
        assert_eq!(l.stands(2, 0.5).name, "spin");
        assert_eq!(l.stands(2, 1.0).name, "spin");
        // Half way through the slide the actor is half way to its next place.
        let s = l.stands(1, 3.75);
        assert!(
            (s.at[0] - 0.65).abs() < 1e-9 && (s.size - 0.4).abs() < 1e-9,
            "{s:?}"
        );
        // The next turn: the front place's move, twice as fast.
        let s = l.stands(1, 5.0);
        assert_eq!((s.name.as_str(), s.at, s.round), ("hop", [0.5, 0.9], 0.0));
        assert_eq!(l.notes.len(), 2, "{:?}", l.notes);
        // The same as a game's table, at 60 frames a second in 256 by 240:
        // a chart of it stands every actor on every frame where the routine
        // does, to a pixel and a frame; so too with a turn played once.
        let mut once = l.routine.clone();
        once.turn[0].once = true;
        let beats: Vec<f64> = (0..=16).map(|i| f64::from(i) * 0.5).collect();
        let once = (once.laid("s.m4a".into(), beats, |n| {
            Ok((n.into(), if n == "hop" { 2.0 } else { 3.0 }))
        }))
        .unwrap();
        // With no slide an actor is at its place to the turn's last
        // moment, then at the next: a burst of light is all that joins them.
        let mut still = l.routine.clone();
        (still.slide, still.burst) = (0.0, true);
        let beats: Vec<f64> = (0..=16).map(|i| f64::from(i) * 0.5).collect();
        let still = (still.laid("s.m4a".into(), beats, |n| {
            Ok((n.into(), if n == "hop" { 2.0 } else { 3.0 }))
        }))
        .unwrap();
        assert_eq!(still.stands(1, 3.99).at, [0.8, 0.4]);
        assert_eq!(still.stands(1, 4.0).at, [0.5, 0.9]);
        // A chart's taps go in the table by their beats' frames, each
        // chart's in time order, a hold to the frame of its end.
        let mut charted = (l.routine.clone())
            .laid(
                "s.m4a".into(),
                (0..=16).map(|i| f64::from(i) * 0.5).collect(),
                |n| Ok((n.into(), if n == "hop" { 2.0 } else { 3.0 })),
            )
            .unwrap();
        let chart = |level: &str, taps: &[(f64, usize, f64)]| super::super::chart::Chart {
            format: "gp-chart 1".into(),
            song: "s.m4a".into(),
            sha256: String::new(),
            beats: "s.beats.toml".into(),
            beats_sha256: String::new(),
            lanes: 4,
            level: level.into(),
            seed: None,
            made_by: String::new(),
            tap: (taps.iter())
                .map(|&(at, lane, hold)| super::super::chart::Tap { at, lane, hold })
                .collect(),
        };
        charted.charts = vec![
            chart("easy", &[(8.0, 1, 0.0), (2.5, 0, 1.0)]),
            chart("hard", &[(8.0, 3, 0.0)]),
        ];
        charted.routine.chart = vec!["easy.toml".into(), "hard.toml".into()];
        let t = charted.table(None).unwrap();
        assert_eq!(t.taps, [[75, 0, 30, 0], [240, 1, 0, 0], [240, 3, 0, 1]]);
        assert!(
            t.text().contains("name = \"routine_taps\"") && t.text().contains("0 easy, 1 hard")
        );
        // A move the library names with a hyphen is the model's with `_`.
        let hyphen: Routine = toml::from_str(&text.replace("spin", "side-step")).unwrap();
        let beats: Vec<f64> = (0..=16).map(|i| f64::from(i) * 0.5).collect();
        let t = (hyphen.laid("s.m4a".into(), beats, |n| {
            Ok((n.into(), if n == "hop" { 2.0 } else { 3.0 }))
        }))
        .unwrap()
        .table(None)
        .unwrap();
        assert_eq!(t.names, ["hop", "rise", "side_step"]);
        assert!(
            t.notes[0].contains("side-step is `side_step`"),
            "{:?}",
            t.notes
        );
        for l in [&l, &once, &still] {
            let t = l.table(None).unwrap();
            assert!(t.taps.is_empty() && !t.text().contains("routine_taps"));
            // The third place's actor is another entity's (GitHub issue
            // 464): the places' rows end with whose each is.
            assert_eq!(t.cast, [0, 0, 1]);
            assert!(t.text().contains("enter_wait\", \"cast\"]") && t.text().contains(", 1],"));
            assert_eq!(t.names, ["hop", "rise", "spin"]);
            let c = t.columns();
            let names = gp_sim::routine::COLUMNS
                .iter()
                .chain(&gp_sim::routine::BURST);
            let chart = gp_sim::routine::Chart::of(|n| match names.clone().position(|x| *x == n) {
                Some(k) => &c[k],
                None => &t.cast,
            });
            assert_eq!(
                chart.actor(Some(1), 0, 0),
                Some(2),
                "the game's reading of it"
            );
            // The burst is the routine's: on the second turn's start, at
            // its full, and gone a quarter second on.
            let lit = [239, 240, 255].map(|f| chart.lit(f));
            assert_eq!(
                lit,
                if l.routine.burst {
                    [192, 255, 0]
                } else {
                    [0; 3]
                }
            );
            // An actor bursts as it has come in too, each on its own
            // frame: the third place's first, a beat in, and the first's
            // half a beat after it. The video's is the same.
            let came = [(2, 30), (0, 45), (0, 30), (2, 45)].map(|(who, f)| chart.lit_in(who, f));
            assert_eq!(
                came,
                if l.routine.burst {
                    [255, 255, 0, 0]
                } else {
                    [0; 4]
                }
            );
            for (who, f) in [(2, 30u64), (0, 45), (0, 30), (2, 37)] {
                let (a, b) = (
                    l.lit(who, f as f64 / 60.0),
                    chart.lit(f).max(chart.lit_in(who, f)),
                );
                assert!(
                    (a * 255.0 - b as f64).abs() <= 9.0,
                    "actor {who} on frame {f}: {a} {b}"
                );
            }
            for (who, f) in (0..3).flat_map(|w| (0..480u64).map(move |f| (w, f))) {
                let (a, b) = (l.stands(who, f as f64 / 60.0), chart.stands(who, f));
                let round = t.turns[f as usize / 240 * 3..][..3]
                    .iter()
                    .chain(&[[0, 0, 0, 1, 30, 0, 0]])
                    .find(|r| r[3] == b.mv as i64)
                    .unwrap()[4] as f64;
                let near = |x: f64, y: gp_sim::Fx, by: f64| (x - y.0 as f64 / 65536.0).abs() <= by;
                assert!(
                    t.names[b.mv] == a.name
                        && near(a.at[0] * 256.0, b.x, 1.0)
                        && near(a.at[1] * 240.0, b.y, 1.0)
                        && near(a.size * 240.0, b.size, 1.0)
                        && (a.round * round - b.into as f64).abs() <= 1.0,
                    "actor {who} on frame {f}: {a:?} {b:?}"
                );
            }
        }
    }
}
