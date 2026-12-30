//! A move joined from pieces of several motion-capture takes, on a beat
//! (docs/moves.md, "A phrase of takes"; GitHub issue 416). A phrase file
//! lists the pieces: a take, how many beats it runs and how often its
//! peak lands. Blender plays each at one steady speed with its peaks on
//! the beats, hands one over to the next half a beat early with a short
//! ease, and draws the whole as one plain figure. That video is the
//! move's, and it comes round: its end runs on into its start.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

use super::capture::{self, SIZE};
use super::sha_of;

/// The script Blender runs.
const SCRIPT: &str = include_str!("phrase.py");
const FORMAT: &str = "gp-phrase 1";
/// Frames a second of the video drawn.
const FPS: f64 = 30.0;
/// What a piece's peak is.
const PEAKS: [&str; 8] = [
    "extend", "low", "high", "hands", "knees", "feet", "step", "auto",
];

/// A piece played this many times its take's speed or more reads as too
/// fast when watched (GitHub issue 445).
const FAST: f64 = 1.25;

/// A phrase file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Phrase {
    pub format: String,
    /// Beats a minute.
    pub bpm: f64,
    /// How long one take eases into the next, in seconds.
    #[serde(default = "ease")]
    pub ease: f64,
    /// The ease ends on the next take's first beat, so the figure is in
    /// that take's own first pose on it. With none it starts half a beat
    /// before that beat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lands: bool,
    /// How much every piece that says none lingers at its peaks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<f64>,
    /// The motion-capture file of every piece that names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The build the figure is drawn in. With none it is a person's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<Build>,
    #[serde(rename = "piece")]
    pub pieces: Vec<Piece>,
}

/// A figure's build against a person's (GitHub issue 428): a character
/// with short legs, a large head, a wide body or a tail is driven by a
/// figure of its own build, so the video model copies the figure and
/// makes up less.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Build {
    /// How long the legs, the arms and the trunk are, 1 a person's. The
    /// hips drop with shorter legs, and travel as much less.
    #[serde(default = "one")]
    pub legs: f64,
    #[serde(default = "one")]
    pub arms: f64,
    #[serde(default = "one")]
    pub trunk: f64,
    /// How large the head is.
    #[serde(default = "one")]
    pub head: f64,
    /// How wide the trunk, the hips and the shoulders are.
    #[serde(default = "one")]
    pub width: f64,
    /// How thick the limbs are.
    #[serde(default = "one")]
    pub limbs: f64,
    /// The tail's length as a share of the figure's height; 0 is none.
    /// It hangs out to the figure's left, or its right when under 0, and
    /// follows the hips a little late, so it comes round with the phrase.
    #[serde(default)]
    pub tail: f64,
}

fn one() -> f64 {
    1.0
}

impl Build {
    /// The build of a file's text, what can't be drawn refused.
    pub fn read(text: &str, at: &Path) -> Result<Self> {
        let b: Self =
            toml::from_str(text).with_context(|| format!("{} is no build", at.display()))?;
        b.checked(at)
    }

    fn checked(self, at: &Path) -> Result<Self> {
        let parts = [
            self.legs, self.arms, self.trunk, self.head, self.width, self.limbs,
        ];
        if parts.iter().any(|v| !(0.2..=4.0).contains(v)) || !(-2.0..=2.0).contains(&self.tail) {
            bail!(
                "{}: a build's legs, arms, trunk, head, width and limbs are from 0.2 to 4 and its tail from -2 to 2",
                at.display()
            );
        }
        Ok(self)
    }

    fn said(&self) -> String {
        format!(
            "  drawn in a build: legs {}, arms {}, trunk {}, head {}, width {}, limbs {}, tail {}\n",
            self.legs, self.arms, self.trunk, self.head, self.width, self.limbs, self.tail
        )
    }
}

fn ease() -> f64 {
    0.15
}

fn extend() -> String {
    PEAKS[0].to_owned()
}

/// One piece of a phrase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Piece {
    /// Its motion-capture file, from the phrase file's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub take: String,
    /// How long it runs, in beats.
    pub beats: f64,
    /// A peak of it lands every this many beats. With none it is the one
    /// of a half, one, two and four nearest the take's own speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<f64>,
    /// What its peak is: `extend`, the limbs furthest out (hands from
    /// hanging at the side, feet from under the hip); `low` and `high`,
    /// the body's lowest and highest point; `hands`, the hands highest;
    /// `knees`, the knees most bent; `feet`, a foot furthest from under
    /// its hip; `step`, a foot coming down. The arms count most in
    /// `extend`, and a take's arms and legs can keep different time.
    /// `auto` takes the kind of the legs whose peaks are most evenly
    /// spaced, or of every kind when none of the legs' is even; the
    /// record keeps the kind it took.
    #[serde(default = "extend")]
    pub peak: String,
    /// How much it lingers at its peaks, from 0 (one steady speed) to 1
    /// (it stops at each): it slows by this share at a peak and is as
    /// much faster between two, the peaks still on the beats. Under 0 it
    /// glides through them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<f64>,
    /// The file's sha256, and what Blender measured: how many seconds
    /// lie between two peaks at the take's own speed, and how many times
    /// that speed it plays at. Written to the move's record.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// How evenly its peaks are spaced: 1 when every one falls on its
    /// beat, near 0 when the take keeps no time and can't sit on a beat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub even: Option<f64>,
    /// How evenly its legs keep time, by the most even of their kinds of
    /// peak: a piece timed by its arms whose legs score low still drifts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legs: Option<f64>,
}

/// Whether a source is a phrase file, by its name.
pub(crate) fn is(source: &str) -> bool {
    Path::new(source)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

impl Phrase {
    /// The phrase of `text`, the file at `at`: each piece's file made
    /// whole from the phrase file's folder, and what can't be drawn
    /// refused.
    pub fn read(text: &str, at: &Path) -> Result<Self> {
        let mut p: Self =
            toml::from_str(text).with_context(|| format!("{} is no phrase", at.display()))?;
        if p.format != FORMAT {
            bail!("{}: format is {:?}, not {FORMAT:?}", at.display(), p.format);
        }
        if !(20.0..=400.0).contains(&p.bpm) {
            bail!("{}: bpm {} is no tempo (20 to 400)", at.display(), p.bpm);
        }
        if !(0.0..=1.0).contains(&p.ease) {
            bail!("{}: ease {} s (0 to 1)", at.display(), p.ease);
        }
        if p.pieces.is_empty() {
            bail!("{}: a phrase has a [[piece]] or more", at.display());
        }
        let dir = at.parent().unwrap_or(Path::new("."));
        for (i, q) in p.pieces.iter_mut().enumerate() {
            let n = i + 1;
            let Some(f) = q.file.as_ref().or(p.file.as_ref()) else {
                bail!(
                    "{}: piece {n} names no file, and the phrase has none",
                    at.display()
                );
            };
            let f = dir.join(f);
            if !capture::is(&f.to_string_lossy()) || !f.is_file() {
                bail!(
                    "{}: piece {n}: {} is no motion-capture file here (.fbx, .bvh)",
                    at.display(),
                    f.display()
                );
            }
            q.file = Some(f.display().to_string());
            if q.beats <= 0.0 || q.every.is_some_and(|e| e <= 0.0) {
                bail!(
                    "{}: piece {n}: beats and every are more than 0",
                    at.display()
                );
            }
            q.hold = q.hold.or(p.hold);
            if q.hold.is_some_and(|h| !(-1.0..=1.0).contains(&h)) {
                bail!("{}: piece {n}: hold is from -1 to 1", at.display());
            }
            if !PEAKS.contains(&q.peak.as_str()) {
                bail!(
                    "{}: piece {n}: peak is one of {}",
                    at.display(),
                    PEAKS.join(", ")
                );
            }
        }
        p.file = None;
        p.hold = None;
        p.build = p.build.map(|b| b.checked(at)).transpose()?;
        Ok(p)
    }

    /// Its length in beats and in seconds.
    pub fn length(&self) -> (f64, f64) {
        let beats: f64 = self.pieces.iter().map(|q| q.beats).sum();
        (beats, beats * 60.0 / self.bpm)
    }

    /// One line a piece.
    pub fn said(&self) -> String {
        self.pieces
            .iter()
            .map(|q| {
                let every = q.every.map_or("its nearest".to_owned(), |e| format!("{e}"));
                let played = q.speed.map_or(String::new(), |s| {
                    let even = q.even.map_or(String::new(), |e| {
                        format!(
                            ", its peaks {e} even{}",
                            if e < 0.7 {
                                ": it keeps no steady time, and will drift off the beat"
                            } else {
                                ""
                            }
                        )
                    });
                    let legs = match (q.even, q.legs) {
                        (Some(e), Some(l)) if e >= 0.7 && l < 0.7 && arms(&q.peak) => format!(
                            ", but its legs {l}: they keep other time, and will drift off the beat"
                        ),
                        _ => String::new(),
                    };
                    let fast = match q.every {
                        Some(e) if s >= FAST => format!(
                            ", a quarter or more faster than it was performed and may read as too fast (every = {} plays it at {:.2} times)",
                            e + 1.0,
                            s * e / (e + 1.0)
                        ),
                        _ => String::new(),
                    };
                    format!(", played at {s} times its speed{fast}{even}{legs}")
                });
                let hold = (q.hold.filter(|h| *h != 0.0))
                    .map_or(String::new(), |h| format!(", held {h} at each"));
                format!(
                    "  {} for {} beats, a peak ({}) every {every} beats{hold}{played}\n",
                    q.take, q.beats, q.peak
                )
            })
            .chain(self.build.as_ref().map(Build::said))
            .collect()
    }
}

/// The phrase drawn into `into` as `source.mp4`, and the phrase with what
/// Blender measured of each piece, for the record.
pub(crate) fn draw(program: &str, phrase: &Phrase, into: &Path) -> Result<(PathBuf, Phrase)> {
    let frames = into.join("frames");
    fs::create_dir_all(&frames)?;
    let spec = into.join("phrase.json");
    let pieces: Vec<_> = (phrase.pieces.iter())
        .map(|q| serde_json::json!({"file": q.file, "take": q.take, "beats": q.beats, "every": q.every, "peak": q.peak, "hold": q.hold}))
        .collect();
    fs::write(
        &spec,
        serde_json::json!({"bpm": phrase.bpm, "ease": phrase.ease, "lands": phrase.lands, "fps": FPS, "build": phrase.build, "pieces": pieces})
            .to_string(),
    )?;
    let size = SIZE.to_string();
    let said = capture::run(
        program,
        SCRIPT,
        &[spec.as_os_str(), frames.as_os_str(), size.as_ref()],
    )?;
    let drew = said
        .iter()
        .find(|l| l[0] == "DREW" && l.len() >= 3)
        .context("Blender drew no frame")?;
    let fps: f64 = drew[2].parse()?;
    let mut kept = phrase.clone();
    let measured = said.iter().filter(|l| l[0] == "PIECE" && l.len() >= 6);
    for (q, l) in kept.pieces.iter_mut().zip(measured) {
        q.own = l[3].parse().ok();
        q.every = l[4].parse().ok();
        q.speed = l[5].parse().ok();
        q.even = l.get(6).and_then(|e| e.parse().ok());
        q.legs = l.get(8).and_then(|e| e.parse().ok());
        if let Some(kind) = l.get(7) {
            q.peak.clone_from(kind);
        }
        q.sha256 = sha_of(Path::new(q.file.as_deref().unwrap_or_default()))?;
    }
    let video = into.join("source.mp4");
    capture::video(&frames, fps, &video)?;
    fs::remove_dir_all(&frames)?;
    fs::remove_file(&spec)?;
    Ok((video, kept))
}

/// What a take scores as a piece of a phrase.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Scored {
    pub take: String,
    pub seconds: f64,
    /// How evenly its peaks are spaced, the kind of peak that is, how
    /// many there are, how many beats lie between two and how many times
    /// its own speed it then plays at. None for a take too short to
    /// score.
    pub even: Option<f64>,
    /// How evenly its legs keep time, when Blender says.
    pub legs: Option<f64>,
    pub peak: String,
    pub peaks: u32,
    pub every: f64,
    pub speed: f64,
}

/// The shortest take that is scored, in seconds.
const SHORTEST: f64 = 2.0;

fn long(t: &capture::Take) -> bool {
    f64::from(t.frames) / t.fps.max(1.0) >= SHORTEST
}

/// Whether a kind of peak is the arms': a dip or a step is the legs' own.
fn arms(kind: &str) -> bool {
    matches!(kind, "extend" | "hands" | "high")
}

impl Scored {
    /// Timed by its arms while its legs keep no steady time: the eye
    /// follows the legs, and it drifts off the beat.
    pub fn drifts(&self) -> bool {
        arms(&self.peak) && self.legs.is_some_and(|l| l < 0.7)
    }

    /// `even`: its peaks fall on the beats at one steady speed.
    /// `borderline`. `uneven`: it keeps no steady time and drifts off the
    /// beat. `few peaks`: under three, too few to say. `short`. A take
    /// that drifts is borderline at best.
    pub fn class(&self) -> &'static str {
        match self.even {
            None => "short",
            Some(_) if self.peaks < 3 => "few peaks",
            Some(e) if e >= 0.7 && self.drifts() => "borderline",
            Some(e) if e >= 0.85 => "even",
            Some(e) if e >= 0.7 => "borderline",
            Some(_) => "uneven",
        }
    }
}

/// The lines Blender says of each piece, as scores of `takes` in order.
fn scored(takes: &[capture::Take], said: &[Vec<String>]) -> Vec<Scored> {
    let mut lines = said.iter().filter(|l| l[0] == "PIECE" && l.len() >= 8);
    takes
        .iter()
        .map(|t| {
            let seconds = (f64::from(t.frames) / t.fps.max(1.0) * 10.0).round() / 10.0;
            let l = long(t).then(|| lines.next()).flatten();
            let n = |i: usize| l.and_then(|l| l.get(i)?.parse::<f64>().ok());
            Scored {
                take: t.name.clone(),
                seconds,
                even: n(6),
                legs: n(8),
                peak: l.map_or(String::new(), |l| l[7].clone()),
                peaks: n(2).unwrap_or(0.0) as u32,
                every: n(4).unwrap_or(0.0),
                speed: n(5).unwrap_or(0.0),
            }
        })
        .collect()
}

/// Every take of a file scored at a tempo, with nothing drawn.
pub(crate) fn score(
    program: &str,
    file: &Path,
    takes: &[capture::Take],
    bpm: f64,
) -> Result<Vec<Scored>> {
    let dir = tempfile::tempdir()?;
    let spec = dir.path().join("phrase.json");
    let pieces: Vec<_> = takes
        .iter()
        .filter(|t| long(t))
        .map(|t| serde_json::json!({"file": file, "take": t.name, "beats": 8, "every": null, "peak": "auto"}))
        .collect();
    fs::write(
        &spec,
        serde_json::json!({"bpm": bpm, "ease": 0.0, "fps": FPS, "measure": true, "pieces": pieces})
            .to_string(),
    )?;
    let said = capture::run(
        program,
        SCRIPT,
        &[spec.as_os_str(), dir.path().as_os_str(), "64".as_ref()],
    )?;
    Ok(scored(takes, &said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_is_read_with_its_files_whole_and_a_wrong_one_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("pack.fbx"), b"x").unwrap();
        let at = dir.path().join("count.toml");
        let text = "format = \"gp-phrase 1\"\nbpm = 96\nhold = 0.7\nfile = \"pack.fbx\"\n[[piece]]\ntake = \"wop\"\nbeats = 2\nevery = 1\n[[piece]]\ntake = \"bounce\"\nbeats = 6\npeak = \"low\"\n";
        let p = Phrase::read(text, &at).unwrap();
        assert_eq!(p.length(), (8.0, 5.0));
        assert_eq!((p.ease, p.pieces[0].peak.as_str()), (0.15, "extend"));
        assert!(Path::new(p.pieces[1].file.as_deref().unwrap()).is_absolute());
        assert!(p.said().contains(
            "bounce for 6 beats, a peak (low) every its nearest beats, held 0.7 at each"
        ));
        // A piece sped up by a quarter or more names the next slower fit.
        let mut fast = p.clone();
        (fast.pieces[0].speed, fast.pieces[1].speed) = (Some(1.5), Some(1.2));
        fast.pieces[1].every = Some(2.0);
        let said = fast.said();
        assert!(
            said.contains("played at 1.5 times its speed, a quarter or more faster than it was performed and may read as too fast (every = 2 plays it at 0.75 times)"),
            "{said}"
        );
        assert!(said.contains("played at 1.2 times its speed\n"), "{said}");
        // A file's takes scored: what Blender says of each, and its class.
        let takes: Vec<capture::Take> = [("wop", 240), ("cheer", 300), ("dip", 250), ("nod", 30)]
            .map(|(n, frames)| capture::Take {
                name: n.to_owned(),
                frames,
                fps: 30.0,
            })
            .into();
        let said: Vec<Vec<String>> = [
            "PIECE\twop\t8\t1.19\t2\t0.97\t0.99\tlow",
            "PIECE\tcheer\t25\t0.4\t1\t1.32\t0.10\tlow",
            "PIECE\tdip\t8\t1.04\t2\t0.85\t0.99\textend\t0.51",
        ]
        .iter()
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect();
        // A build: the phrase's own, and what it says.
        let built = Phrase::read(&format!("{text}[build]\nlegs = 0.5\ntail = 0.4\n"), &at).unwrap();
        assert!(built.said().contains(
            "drawn in a build: legs 0.5, arms 1, trunk 1, head 1, width 1, limbs 1, tail 0.4"
        ));
        let s = scored(&takes, &said);
        assert_eq!(
            s.iter().map(Scored::class).collect::<Vec<_>>(),
            ["even", "uneven", "borderline", "short"]
        );
        assert_eq!(
            (s[0].peak.as_str(), s[0].every, s[0].speed),
            ("low", 2.0, 0.97)
        );
        for (wrong, why) in [
            (
                text.replace("pack.fbx", "none.fbx"),
                "no motion-capture file here",
            ),
            (text.replace("\"low\"", "\"far\""), "peak is one of extend"),
            (text.replace("beats = 6", "beats = 0"), "more than 0"),
            (
                text.replace("hold = 0.7", "hold = 2"),
                "hold is from -1 to 1",
            ),
            (text.replace("gp-phrase 1", "gp-phrase 9"), "format is"),
            (format!("{text}[build]\nlegs = 9\n"), "from 0.2 to 4"),
        ] {
            let e = format!("{:#}", Phrase::read(&wrong, &at).err().unwrap());
            assert!(e.contains(why), "{e}");
        }
    }
}
