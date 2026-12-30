//! A clip a move drives (`gp theme pose clip --move`; GitHub issue 379;
//! docs/moves.md, "Driving a clip"): one Runway video-to-video call that
//! sends a move's video, made small ([`crate::moves::driver`]), and the
//! character's still as its reference, and asks for the character in the
//! performer's place. Its prompt is composed from the theme's prompt
//! layers as any clip's is. What is behind the character is his flat
//! ground, which the cut keys away, or a backdrop ([`behind_of`]): words,
//! or a picture sent as the second reference. Then nothing is cut away,
//! and the clip is sized by its figure ([`super::sized`]).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use serde_json::{Value, json};

use super::{
    ClipArgs, DrivenBy, Paid, Pictured, Plan, Recipe, Remade, Send, Turns, Words, again_words,
    character_of, data_uri, figure_for, first_frame, ground_of, prompt_of, run_layers, sha_of,
    still_file, still_words,
};
use crate::moves::driver::{self, Driver, Length, Played, Ready};
use crate::moves::measure;
use crate::theme_generate::dollars;
use crate::theme_runway::VideoCall;

/// The ground of a still sent for a clip on a backdrop of its own.
const NEUTRAL: [u8; 3] = [128, 128, 128];

/// The square frames a model may make, for a move as wide as it is tall.
const SQUARE: [&str; 2] = ["940:940", "960:960"];

/// The move's video as a call sends it.
pub(super) struct Driven {
    pub ready: Ready,
    /// Holds the folder it was made ready in.
    _dir: tempfile::TempDir,
    from: Driver,
    crop: Option<[u32; 4]>,
    /// The crop and where it comes from, in the dry run's words.
    cropped: String,
    /// Where the backdrop comes from, in the dry run's words.
    behind: String,
    /// The still went on neutral grey, not the character's ground.
    neutral: bool,
    /// About how many pictures the clip is cut to, and their size on disk
    /// in bytes: an estimate, each picture taken as large as the still's
    /// file.
    pub pictures: usize,
    pub bytes: u64,
    /// How the pictures are picked, in the dry run's words.
    cut: String,
    /// For a clip that loops: from the driver's last frame back to its
    /// first, in times its usual step between frames.
    seam: Option<f64>,
    /// A marked loop, played whole turns.
    turns: Option<Turns>,
    /// Why a marked loop is not played two turns, with the seam's risk.
    one_turn: Option<String>,
    /// `--seconds`, where a loop's turns say the call's length instead.
    unused_seconds: Option<u32>,
    /// The call's whole seconds.
    seconds: u32,
    /// The seconds a model is given to settle (`--settle`).
    settle: f64,
}

/// The span of a video a clip that loops is cut to ([`loop_cut`]).
pub(super) struct Looped {
    pub cut: measure::Cut,
    /// The span, in seconds of the video.
    pub from: f64,
    pub to: f64,
    /// The time of the picture the clip starts on, when it is not the
    /// span's first: a phrase's first beat.
    pub first: Option<f64>,
    pub said: String,
}

/// Where the video a move drove is cut for a clip that loops: the span
/// about one turn long whose last frame is nearest its first, after the
/// `settle` seconds a model takes to settle ([`measure::Series::cut`]).
/// One turn is the loop's for a driver that played a short loop more
/// than once, else the whole driver. `kept` is the span an earlier cut
/// of the video chose, which is cut again. None when the video is
/// shorter than a span: the whole of it is the clip.
pub(super) fn loop_cut(
    r: &Recipe,
    video: &Path,
    settle: f64,
    kept: Option<[usize; 2]>,
    driver: Option<&Path>,
) -> Result<Option<Looped>> {
    let one = r.turns.as_ref().map_or(f64::from(r.seconds), |t| t.seconds);
    let series = measure::every_frame(video)?;
    // A phrase's move starts each turn on the phrase's first beat. Its
    // clip is the turn's length to the frame, cut where the seam is
    // smallest, and starts on the beat the span holds: a loop is a
    // circle, so the seam may lie anywhere in it.
    let on_beat = r.turns.as_ref().is_some_and(|t| t.on_beat);
    let Some(c) = series.cut(one, settle, kept.filter(|_| !on_beat), on_beat) else {
        return Ok(None);
    };
    let beat = on_beat
        .then(|| measure::beat_in(one, c.rate, c.start, c.frames))
        .flatten();
    // A model follows its driver a frame or more late: the clip starts
    // that many frames after the driver's beat, so its own motion is on it.
    let late = match (beat, driver) {
        (Some(_), Some(d)) => series.trails(&measure::every_frame(d)?, one, settle),
        _ => None,
    };
    let beat = beat.map(|b| {
        c.start
            + (b as isize - c.start as isize + late.unwrap_or(0)).rem_euclid(c.frames as isize)
                as usize
    });
    let mut said = format!(
        "loop: frames {} to {} of {} ({:.2} s), seam {} times the usual step",
        c.start,
        c.start + c.frames - 1,
        c.of,
        c.frames as f64 / c.rate,
        c.seam
    );
    if c.seam >= measure::SEAM {
        said.push_str(", which will be seen to jump");
    }
    if let Some(first) = c.first {
        let _ = write!(
            said,
            "; {} was {first}",
            if r.turns.is_some() {
                "the first turn's"
            } else {
                "from the video's first frame it"
            }
        );
    }
    let _ = write!(
        said,
        ". {}, compared over {}",
        if c.again {
            "The span is the one the clip's earlier cut kept".to_owned()
        } else if let Some(b) = beat {
            format!(
                "The span is one turn of {one:.2} s to the frame, the one with the smallest seam after the {settle} s a model takes to settle; the clip starts on the phrase's first beat, frame {b}{}, and the frames before it follow the last (--smallest-seam for a span about a turn long from its own first frame)",
                late.map_or(String::new(), |n| format!(
                    ", {n} frame(s) after the driver's: the video follows its driver that late"
                ))
            )
        } else {
            format!(
                "The span with the smallest seam of those within a tenth of {one:.2} s{}",
                if c.settled {
                    format!(", the video's first {settle} s left out (--settle)")
                } else {
                    String::new()
                }
            )
        },
        if c.figure {
            "what moves in the video, the figure"
        } else {
            "the whole frame"
        }
    );
    if r.turns.is_none() {
        said.push_str(
            ". No shorter loop is looked for unless the move is a loop (gp move trim --loop)",
        );
    }
    Ok(Some(Looped {
        from: c.start as f64 / c.rate,
        to: (c.start + c.frames) as f64 / c.rate,
        first: beat.filter(|b| *b != c.start).map(|b| b as f64 / c.rate),
        cut: c,
        said,
    }))
}

/// How far into its video a clip played once starts ([`once_cut`]).
pub(super) struct Trailed {
    /// The frames the video follows its driver late: the clip's first
    /// picture is that many on.
    pub frames: usize,
    /// That frame's time in the video, in seconds.
    pub start: f64,
    /// An earlier cut of the video measured it.
    pub again: bool,
    pub said: String,
}

/// What a dry run says of a clip played once before its video is made.
pub(super) const ONCE: &str = "played once: a model's video follows its driver 2 to 4 frames late, so the cut measures how many against the driver and starts the clip that many frames on (--start SECONDS for a start of your own, 0 for the video's first frame)";

/// Where the video a move drove is cut for a clip played once: a model
/// follows its driver a frame or more late, so the clip starts that many
/// frames on and its own motion is on the driver's
/// ([`measure::Series::trails`], as [`loop_cut`] starts a loop). `driver`
/// is the driver as it was sent, else the move's video, played once from
/// its first frame. `kept` is what an earlier cut of the video measured,
/// taken again. None when the video is not seen to follow late.
pub(super) fn once_cut(
    video: &Path,
    driver: Option<&Path>,
    settle: f64,
    kept: Option<usize>,
) -> Result<Option<Trailed>> {
    let series = measure::every_frame(video)?;
    let late = match (kept, driver) {
        (Some(n), _) => Some(n),
        (None, Some(d)) => {
            let d = measure::every_frame(d)?;
            late_of(&series, &d, settle)
        }
        (None, None) => None,
    };
    // The video's last frames are left to play.
    let Some(frames) = late.filter(|n| *n > 0 && n * 2 < series.whole.len()) else {
        return Ok(None);
    };
    let start = frames as f64 / series.rate;
    Ok(Some(Trailed {
        frames,
        start,
        again: kept.is_some(),
        said: format!(
            "played once: the video follows its driver {frames} frame(s) late{}, so the clip starts {frames} frame(s) on, at {start:.3} s of the video, and its motion is on the driver's (--start SECONDS for a start of your own, 0 for the video's first frame)",
            if kept.is_some() {
                ", as the clip's earlier cut measured"
            } else {
                ""
            }
        ),
    }))
}

/// The frames `video` follows `driver` late, a driver played once: the
/// whole of it is the one turn it is measured over.
fn late_of(video: &measure::Series, driver: &measure::Series, settle: f64) -> Option<usize> {
    let one = driver.whole.len() as f64 / driver.rate;
    video
        .trails(driver, one, settle)
        .and_then(|n| usize::try_from(n).ok())
}

impl Driven {
    /// What a clip that loops says of its driver before it is paid for,
    /// a line each: a marked loop's turns and the call's length, why
    /// they are not two, `--seconds` where the turns say the length
    /// instead, and the driver's seam.
    pub fn loop_said(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(t) = &self.turns {
            let many = match t.played {
                1 => "once".to_owned(),
                n => format!("{n} times"),
            };
            let mut said = format!(
                "driver: the {:.2} s loop played {many}, {:.2} s, a call of {} s",
                t.seconds, self.ready.seconds, self.seconds
            );
            if t.played > 1 {
                let _ = write!(
                    said,
                    ", so a whole turn lies after the {} s a model takes to settle; the cut keeps the span about one turn long with the smallest seam (--turns N for more or fewer)",
                    self.settle
                );
            }
            out.push(said);
            if let Some(n) = self.unused_seconds {
                out.push(format!(
                    "--seconds {n} is not used: a loop's call is as long as its turns (--turns N for more or fewer)"
                ));
            }
        }
        out.extend(self.one_turn.iter().map(|w| format!("driver: {w}")));
        if let Some(seam) = self.seam {
            let mut said = format!("driver seam: {seam:.1} times its usual step");
            let name = &self.from.name;
            if !self.from.is_loop {
                let _ = write!(
                    said,
                    ". {name} is no marked loop, so it is sent once and the clip's seam is its own: `gp move trim {name} --loop --as NEW` first cuts one that comes round, and a marked loop is sent two turns for a clean seam"
                );
            } else if seam >= measure::SEAM {
                let _ = write!(
                    said,
                    "; `gp move trim {name} --loop` cuts one that returns to its start"
                );
            }
            out.push(said);
        }
        out
    }
}

/// The frames a second of the video these models give back.
const GIVEN_RATE: f64 = 24.0;

/// About how many pictures a video of `seconds` is cut to, and how they
/// are picked, in words.
fn pictures_of(a: &ClipArgs, s: f64) -> (usize, String) {
    match (a.count, a.rate) {
        (_, Some(r)) => ((s * r).round() as usize, format!("{r} a second (--rate)")),
        (Some(c), None) => (c, "--count".to_owned()),
        (None, None) => (
            (s * GIVEN_RATE).round() as usize,
            format!(
                "every frame of the video, {GIVEN_RATE} a second from these models (--rate N for fewer)"
            ),
        ),
    }
}

/// What is behind the character of a call a move drives, when it is not
/// his flat ground.
#[derive(Default)]
pub(super) struct Behind {
    /// The setting in words.
    pub words: Option<String>,
    /// The setting as a picture, and its file's bytes.
    pub picture: Option<(Pictured, Vec<u8>)>,
    /// Where it comes from, in the dry run's words.
    said: String,
}

/// A backdrop's picture read: `file` as a recipe names it, by its path
/// from the theme's source `src` when it is in there.
fn pictured(file: &Path, src: &Path) -> Result<(Pictured, Vec<u8>)> {
    let at = if file.is_relative() && !file.is_file() {
        src.join(file)
    } else {
        file.to_owned()
    };
    let bytes = fs::read(&at).map_err(|e| anyhow!("the backdrop picture {}: {e}", at.display()))?;
    let whole = at.canonicalize().unwrap_or(at);
    let inside = src
        .canonicalize()
        .ok()
        .and_then(|s| whole.strip_prefix(s).ok().map(Path::to_owned));
    Ok((
        Pictured {
            file: inside.unwrap_or(whole).display().to_string(),
            sha256: sha_of(&bytes),
        },
        bytes,
    ))
}

/// A picture of the theme's source by its path from there, as a set or
/// the theme's prompt layers name a backdrop's.
pub(super) fn in_source(rel: &str, src: &Path) -> Result<PathBuf> {
    let p = Path::new(rel);
    let inside = p.is_relative() && !p.components().any(|c| c.as_os_str() == "..");
    if !inside || !src.join(p).is_file() {
        bail!(
            "the backdrop picture {rel} is no file of the theme's source ({}): it is kept there, so it travels with the theme",
            src.display()
        );
    }
    Ok(src.join(p))
}

/// What is behind the character: the picture `--backdrop-picture` names,
/// else the words `--backdrop` gives, else the theme's own backdrop
/// (`backdrop_picture`, else `backdrop`, in its prompt layers), else
/// nothing, and it is his flat ground.
pub(super) fn behind_of(a: &ClipArgs, p: &Plan, l: Option<&layers::Layers>) -> Result<Behind> {
    let src = &p.f.src;
    let own = |t: &str| Some(t.trim().trim_end_matches('.').to_owned()).filter(|t| !t.is_empty());
    let theme = |f: fn(&layers::Theme) -> &String| l.and_then(|l| own(f(&l.theme)));
    Ok(if let Some(f) = &a.backdrop_picture {
        Behind {
            picture: Some(pictured(f, src)?),
            said: "--backdrop-picture".to_owned(),
            ..Behind::default()
        }
    } else if let Some(b) = &a.backdrop {
        Behind {
            words: Some(
                own(b).ok_or_else(|| anyhow!("--backdrop: say what is behind the character"))?,
            ),
            said: "--backdrop".to_owned(),
            ..Behind::default()
        }
    } else if let Some(rel) = theme(|t| &t.backdrop_picture) {
        Behind {
            picture: Some(pictured(&in_source(&rel, src)?, src)?),
            said: "the theme's backdrop picture, in its prompt layers".to_owned(),
            ..Behind::default()
        }
    } else {
        Behind {
            words: theme(|t| &t.backdrop),
            said: "the theme's backdrop, in its prompt layers".to_owned(),
            ..Behind::default()
        }
    })
}

/// A picture as a data URI, by what its first bytes say it is.
fn picture_uri(file: &str, bytes: &[u8]) -> Result<String> {
    let kind = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpeg",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "webp",
        _ => bail!("the backdrop picture {file} is no PNG, JPEG or WebP"),
    };
    let uri = format!(
        "data:image/{kind};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    // What a clip's first frame is held to.
    if uri.len() > 5_000_000 {
        bail!(
            "the backdrop picture {file} is {} bytes as it is sent and a call takes 5 MB: a smaller picture",
            uri.len()
        );
    }
    Ok(uri)
}

/// The part of the move's video a call `size` pixels wide and high sends
/// (`x, y, w, h` in the video's pixels; None for the whole frame), and
/// that in words: `--move-crop`'s, else the move's performer box grown
/// to the call's shape, else the whole frame.
pub(super) fn crop_of(
    a: &ClipArgs,
    from: &Driver,
    size: [u32; 2],
) -> Result<(Option<[u32; 4]>, String)> {
    let whole = "none, the whole of the move's video";
    let said = a.move_crop.as_deref().map(str::trim);
    Ok(match (said, from.performer_for(size)) {
        (Some("none"), _) => (None, format!("{whole} (--move-crop none)")),
        (Some(c), _) => {
            let n: Vec<u32> = c.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            let Ok([x, y, w, h]) = <[u32; 4]>::try_from(n) else {
                bail!("--move-crop {c}: X,Y,W,H in the move's pixels, or none");
            };
            (
                Some([x, y, w, h]),
                format!("{x},{y},{w},{h} of the move's video (--move-crop)"),
            )
        }
        (None, Some([x, y, w, h])) => (
            Some([x, y, w, h]),
            format!(
                "the move's performer box {x},{y},{w},{h} (--move-crop to change, --move-crop none for the whole frame)"
            ),
        ),
        (None, None) => (
            None,
            format!(
                "{whole}: the move has no performer box, {} (--move-crop X,Y,W,H for its performer alone)",
                if from.steady {
                    format!("gp move measure {} looks for one", from.name)
                } else {
                    "its camera moves".to_owned()
                }
            ),
        ),
    })
}

/// How large the character is, in the clip's own sentences: without
/// them a figure came back a third of the frame tall, and with them
/// about three quarters (the owner's trials of 2026-12-26).
const SIZE_WORDS: &str = "The character is exactly as tall in the frame as the performer in the video and stands in the same place: its head is where the performer's head is and its feet are where the performer's feet are, so it fills the frame from top to bottom, with a small margin above its head. It is close to the camera, not small or far away.";

/// The clip's own sentences of a call a move drives. `features` is what
/// stays of the character and `backdrop` what is behind him in words;
/// with none it is the picture sent as the second reference.
fn fixed_words(features: &str, backdrop: Option<&str>) -> String {
    let (first, setting) = match backdrop {
        Some(b) => ("", format!("Replace the setting with {b}.")),
        None => (
            "first ",
            "The setting is exactly the second reference image, unchanged, in every frame, and the character stands on its floor.".to_owned(),
        ),
    };
    format!(
        "Replace the performer in the video with the character from the {first}reference image. The character keeps its own body, proportions and {features} as in the {first}reference image: it is not a person in a costume. It performs the same movements with the same timing. {SIZE_WORDS} {setting} No text, and no other people or objects. Locked camera: no pan, zoom, shake or cut. The whole figure stays inside the frame, its feet in view on the floor."
    )
}

/// Works the call out: from `--move`, or from a kept recipe (`again`),
/// which is sent as it was.
pub(super) fn sending(a: &ClipArgs, p: &Plan, paths: &Paths, again: Option<&Paid>) -> Result<Send> {
    let earlier = again;
    let again = again.map(|k| &k.recipe);
    let name = again
        .and_then(|r| r.driven_by.as_ref())
        .map(|d| d.name.as_str())
        .or(a.driver.as_deref())
        .ok_or_else(|| anyhow!("--move: name the move"))?;
    // A kept recipe drives from what its call did: the rig or the source.
    let raw = match again.and_then(|r| r.driven_by.as_ref()) {
        Some(was) => was.rig.is_none(),
        None => a.raw,
    };
    let from = driver::find(paths, name, raw)?;
    if let Some(was) = again.and_then(|r| r.driven_by.as_ref()) {
        if was.sha256 != from.sha256 {
            bail!(
                "the move {name}'s video is not the one the clip was made from ({} then, {} now), so its recipe can't be sent unchanged: make a new clip with --move",
                pose::sha12(&was.sha256),
                pose::sha12(&from.sha256)
            );
        }
        if was.rig != from.rig {
            bail!(
                "the move {name}'s rig is not the one the clip was driven from ({} then, {} now), so its recipe can't be sent unchanged: make a new clip with --move",
                was.rig.as_deref().map_or("none", pose::sha12),
                from.rig.as_deref().map_or("none", pose::sha12)
            );
        }
    }
    if again.is_none() && a.seed.is_some() {
        bail!("--seed: a call a move drives takes none");
    }
    let (model, ratio, looped) = match again {
        // A kept recipe goes to another model when one is named.
        Some(r) => (
            a.model.as_deref().unwrap_or(&r.model),
            Some(r.ratio.as_str()),
            r.looped,
        ),
        None => (
            a.model.as_deref().unwrap_or("kling_4"),
            a.ratio.as_deref(),
            a.looped,
        ),
    };
    // A move as wide as it is tall goes in a square frame where the
    // model makes one: a model draws the character at its own size, and
    // in a tall frame a reach to the side ran off its edge.
    // The move's shape is its performer's box, or a rig's whole frame.
    let shape = match (from.performer, &from.rig) {
        (Some([_, _, w, h]), _) => Some([w, h]),
        (None, Some(_)) => Some(from.size),
        (None, None) => None,
    };
    let ratio = match ratio {
        None if again.is_none() && shape.is_some_and(|[w, h]| w >= h) => SQUARE
            .into_iter()
            .find(|r| VideoCall::driven(model, Some(r), None, String::new(), 0.0).is_ok()),
        said => said,
    };
    // The model's lengths and the frame's size, whatever the prompt.
    let sized = VideoCall::driven(model, ratio, None, String::new(), 0.0)?;
    let (least, most) = sized.model.seconds;
    // A marked loop is played whole turns, two at least.
    let played = match again {
        Some(r) => Played {
            turns: r.turns.as_ref().map(|t| t.played),
            said: None,
        },
        None => from.turns(looped, a.turns, (least, most), a.settle)?,
    };
    // The driver is sent no larger than 720p, whatever the video asked for.
    let (w, h) = sized.size();
    let size = if w.min(h) > 940 {
        [w * 2 / 3, h * 2 / 3]
    } else {
        [w, h]
    };
    let (crop, cropped) = match again {
        Some(r) => (
            r.move_crop,
            match r.move_crop {
                Some(c) => format!(
                    "{} of the move's video, as the kept recipe has it",
                    c.map(|n| n.to_string()).join(",")
                ),
                None => "none, the whole of the move's video, as the kept recipe has it".to_owned(),
            },
        ),
        None => crop_of(a, &from, size)?,
    };
    let dir = tempfile::tempdir()?;
    let to = dir.path().join("driver.mp4");
    let (ready, seconds, turns) = match played.turns {
        Some(n) => {
            let ready = from.ready(crop, size, Length::Turns(n), true, &to)?;
            // The call's whole seconds hold every turn, whatever
            // --seconds says.
            let seconds = ((ready.seconds - 0.05).ceil() as u32).clamp(least, most);
            let turns = Turns {
                seconds: (ready.seconds / f64::from(n) * 1000.0).round() / 1000.0,
                played: n,
                on_beat: from.phrase && !a.smallest_seam,
            };
            (ready, seconds, Some(turns))
        }
        None => {
            let seconds = from.span(again.map(|r| r.seconds).or(a.seconds), least, most)?;
            let ready = from.ready(crop, size, Length::Seconds(seconds), true, &to)?;
            (ready, seconds, None)
        }
    };
    let seam = if looped {
        measure::seam(&ready.file)?
    } else {
        None
    };
    if let Some(r) = again {
        p.still.held(r, "--move")?;
    }
    let l = run_layers(p);
    let behind = match again {
        // The kept recipe's backdrop, its picture read again.
        Some(r) => Behind {
            words: r.backdrop.clone(),
            picture: match &r.backdrop_picture {
                Some(was) => {
                    let now = pictured(Path::new(&was.file), &p.f.src)?;
                    if now.0.sha256 != was.sha256 {
                        bail!(
                            "the backdrop picture {} is not the one the clip was made from ({} then, {} now), so its recipe can't be sent unchanged: make a new clip with --move",
                            was.file,
                            pose::sha12(&was.sha256),
                            pose::sha12(&now.0.sha256)
                        );
                    }
                    Some(now)
                }
                None => None,
            },
            said: "the kept recipe's".to_owned(),
        },
        None => behind_of(a, p, l.as_ref())?,
    };
    let backdrop = behind.words.clone();
    let picture = match &behind.picture {
        Some((f, bytes)) => Some(picture_uri(&f.file, bytes)?),
        None => None,
    };
    let whole = backdrop.is_some() || picture.is_some();
    let figure = figure_for(p, again)?;
    let ground = ground_of(
        p,
        &figure,
        l.as_ref(),
        again.map(|r| r.ground.as_str()).or(a.ground.as_deref()),
        again.is_some(),
    )?;
    // On a backdrop of its own nothing is cut away, so the still goes on
    // a neutral grey: a model painted a blue ground into the fur between
    // the legs. A recipe kept from before sends the ground it sent.
    let on = |rgb: [u8; 3]| first_frame(&figure, &sized, rgb).png();
    let grey = whole.then(|| on(NEUTRAL));
    let neutral = match (&grey, again) {
        (Some(_), None) => true,
        (Some(n), Some(r)) => sha_of(n) == r.first_frame_sha256,
        _ => false,
    };
    let png = match grey {
        Some(n) if neutral => n,
        _ => on(ground.rgb),
    };
    let words = a.words.as_deref().unwrap_or_default();
    let flat = format!(
        "one flat, even {} (#{:02X}{:02X}{:02X}) in every frame, the floor the same colour, with no shadow, gradient or light",
        ground.name, ground.rgb[0], ground.rgb[1], ground.rgb[2]
    );
    let fixed = |f: &str| match (&backdrop, &picture) {
        (_, Some(_)) => fixed_words(f, None),
        (b, None) => fixed_words(f, Some(b.as_deref().unwrap_or(&flat))),
    };
    let w = match again {
        Some(r) => Words {
            prompt: r.prompt.clone(),
            layers: r.layers.clone(),
            own: r.own.clone(),
            went: "as the kept recipe has them".to_owned(),
        },
        // On a backdrop of its own the prompt names the setting, and the
        // ground the still was made on nowhere.
        None => match (&l, whole) {
            (Some(l), true) => {
                let (c, versions, own) = layers::compose_clip_on(
                    l,
                    &character_of(p),
                    ground.name,
                    words,
                    &fixed(layers::LOOK_FEATURES),
                    true,
                );
                Words {
                    prompt: c.text,
                    layers: versions,
                    own: Some(own),
                    went: "the theme's, the lighting said of the setting, then the clip's own sentences".to_owned(),
                }
            }
            _ => prompt_of(p, l.as_ref(), words, &ground, &fixed),
        },
    };
    // A light of the ground's own colour is cut away with the ground.
    if again.is_none()
        && !whole
        && let Some(why) = layers::ground_light_problem(&w.prompt, ground.name)
    {
        bail!("{}: {why}", p.cell);
    }
    let call = VideoCall::driven(model, ratio, Some(seconds), w.prompt.clone(), ready.seconds)?;
    let recipe = Recipe {
        model: call.model.id.to_owned(),
        prompt: call.prompt.clone(),
        seed: None,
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
        driven_by: Some(DrivenBy {
            name: from.name.clone(),
            sha256: from.sha256.clone(),
            rig: from.rig.clone(),
        }),
        move_crop: crop,
        backdrop,
        backdrop_picture: behind.picture.as_ref().map(|b| b.0.clone()),
        remade_from: earlier
            .filter(|k| k.recipe.model != call.model.id)
            .map(|k| Remade {
                model: k.recipe.model.clone(),
                task: k.task.clone(),
            })
            .or_else(|| again.and_then(|r| r.remade_from.clone())),
        turns: turns.clone(),
    };
    let remade = p.still.remade(again).map(str::to_owned);
    if let Some(r) = again
        && remade.is_none()
        && r.first_frame_sha256 != recipe.first_frame_sha256
    {
        bail!(
            "the reference the call would send is not the one the clip's call sent (gp fits the still another way now), so its recipe can't be sent unchanged: make a new clip with --move"
        );
    }
    let (pictures, cut) = pictures_of(
        a,
        turns
            .as_ref()
            .map_or(f64::from(call.seconds), |t| t.seconds),
    );
    let video = format!(
        "data:video/mp4;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(fs::read(&ready.file)?)
    );
    Ok(Send {
        body: call.driven_body(
            &video,
            &[Some(data_uri(&png)), picture]
                .iter()
                .flatten()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        ),
        call,
        png,
        ground,
        recipe,
        went: w.went,
        remade,
        driven: Some(Driven {
            ready,
            _dir: dir,
            from,
            crop,
            cropped,
            behind: behind.said,
            neutral,
            pictures,
            bytes: pictures as u64 * p.still.bytes,
            cut,
            seam,
            unused_seconds: a.seconds.filter(|_| again.is_none() && turns.is_some()),
            turns,
            one_turn: played.said,
            seconds,
            settle: a.settle,
        }),
    })
}

/// The call's plan in words and as JSON: what the dry run prints and the
/// person says yes to, the whole recipe.
pub(super) fn call_words(p: &Plan, s: &Send, d: &Driven, again: bool) -> (String, Value) {
    let (c, r) = (&s.call, &s.recipe);
    let (w, h) = c.size();
    let still = still_words(p, s);
    let crop = &d.cropped;
    let whole = "nothing is cut away from behind the figure, and the cut sizes each picture by the figure it finds (--whole-frame keeps each frame whole)";
    let behind = match (&r.backdrop_picture, &r.backdrop) {
        (Some(b), _) => format!(
            "the picture {}, sha256 {} ({}), sent as the second reference; {whole}",
            b.file,
            pose::sha12(&b.sha256),
            d.behind
        ),
        (None, Some(b)) => format!("{b} ({}); {whole}", d.behind),
        (None, None) => format!(
            "flat {}, cut away by its hue (--backdrop or --backdrop-picture for a setting, or the theme's backdrop in its prompt layers)",
            s.ground.name
        ),
    };
    let mb = d.ready.bytes as f64 / 1e6;
    let mut text = format!(
        "{}: a video of {}, one Runway video-to-video call a move drives{}\n  model: {}\n  length: {} seconds\n  size: {w} by {h}\n  seed: none ({} takes none, so a remake is a new take)\n  move: {}, sha256 {}, {} by {}, {} s\n  crop: {crop}\n  driver: {}{:.1} s, {} by {}, {mb:.1} MB, no sound\n  reference: {still}, sha256 {}), on {}\n  ground: {}\n",
        p.cell,
        p.raw.name,
        match (&r.remade_from, again) {
            (Some(m), true) if m.model != c.model.id => format!(
                ", the clip's kept recipe sent again on {} in place of {}, unchanged but for the model",
                c.model.id, m.model
            ),
            (_, true) => again_words(s).to_owned(),
            _ => String::new(),
        },
        c.model.id,
        c.seconds,
        c.model.id,
        d.from.name,
        pose::sha12(&d.from.sha256),
        d.from.size[0],
        d.from.size[1],
        d.from.seconds,
        d.from.driving(),
        d.ready.seconds,
        d.ready.size[0],
        d.ready.size[1],
        pose::sha12(&r.still.sha256),
        if d.neutral {
            "neutral grey, since nothing is cut away".to_owned()
        } else {
            format!("flat {}", s.ground.name)
        },
        s.ground.said[0],
    );
    for l in &s.ground.said[1..] {
        let _ = writeln!(text, "    {l}");
    }
    for l in d.loop_said() {
        let _ = writeln!(text, "  {l}");
    }
    let each = c
        .model
        .ratios
        .iter()
        .find(|(x, _)| *x == c.ratio)
        .map_or(0.0, |(_, t)| f64::from(*t) / 10.0);
    let _ = writeln!(
        text,
        "  cut: about {} pictures, {}; about {:.1} MB of pictures, each taken as large as the still's file ({} KB)",
        d.pictures,
        d.cut,
        d.bytes as f64 / 1e6,
        p.still.bytes / 1000
    );
    let _ = write!(
        text,
        "  backdrop: {behind}\n  layers: {}\n  cost: {} credits ({}): {each} a second of the video, and again of the longer of it and the driver\n  prompt: {}\n",
        s.went,
        c.credits,
        dollars(c.credits),
        c.prompt,
    );
    // A draft's final: the same recipe on the dearer model.
    let last = (c.model.id == "kling_4_flash")
        .then(|| {
            VideoCall::driven(
                "kling_4",
                Some(c.ratio),
                Some(c.seconds),
                String::new(),
                d.ready.seconds,
            )
            .ok()
        })
        .flatten()
        .map(|k| k.credits);
    if let Some(n) = last {
        let _ = writeln!(
            text,
            "  final: once this draft is made, --redo --model kling_4 sends the same recipe on kling_4 for {n} credits ({})",
            dollars(n)
        );
    }
    let notice = d.from.trial();
    if let Some(n) = &notice {
        let _ = writeln!(text, "{n}");
    }
    let v = json!({
        "cell": p.cell, "clip": p.name, "model": c.model.id, "seconds": c.seconds,
        "size": [w, h], "ratio": c.ratio, "credits": c.credits, "cost": dollars(c.credits),
        "prompt": c.prompt, "still": p.still.name, "still_approved": p.still.approved.is_some(),
        "still_file": still_file(p, r),
        "seed": c.seed, "loop": r.looped, "ground": s.ground.name,
        "ground_free": s.ground.free, "grounds": s.ground.fits, "ground_said": s.ground.said,
        "layers": s.went, "again": again, "recipe": r,
        "move": {"name": d.from.name, "sha256": d.from.sha256, "seconds": d.from.seconds,
            "size": d.from.size, "crop": d.crop, "crop_said": d.cropped, "rig": d.from.rig,
            "driver": if d.from.rig.is_some() { "rig" } else { "source" }},
        "driver": {"seconds": d.ready.seconds, "size": d.ready.size, "bytes": d.ready.bytes,
            "seam": d.seam, "turns": d.turns, "one_turn": d.one_turn},
        "backdrop": r.backdrop, "backdrop_picture": r.backdrop_picture,
        "backdrop_from": r.whole().then_some(&d.behind), "whole": r.whole(), "notice": notice,
        "final_credits": last, "pictures_est": d.pictures, "bytes_est": d.bytes,
    });
    (text, v)
}
