//! A move as the driver of a character's clip (`gp theme pose clip
//! --move`; docs/moves.md, "Driving a clip"): the move found in the
//! library, and its video made ready to send, small. A move with a
//! current rig ([`super::rig`]) drives from that plain render of itself.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;

use super::rig::State;
use super::{Move, Rights, ffmpeg, folder, library, measure, sha_of};

/// The fewest seconds of a video a call takes to drive it.
pub(crate) const SHORTEST: u32 = 3;
/// The seconds a loop's turns reach past, so the call is five seconds
/// or more.
const HELD: f64 = 4.0;
/// The most frames a second a driver is sent with.
const RATE: f64 = 30.0;

/// A move of the library, as a clip is driven by it.
pub(crate) struct Driver {
    pub name: String,
    /// The video it drives with: its rig when it has a current one,
    /// else its source.
    pub video: PathBuf,
    /// The sha256 of its source video as it is now.
    pub sha256: String,
    /// The sha256 of its rig's file, when it drives from its rig.
    pub rig: Option<String>,
    /// With no rig driving: why, when the move has one or `--raw` said
    /// so.
    pub why_source: Option<String>,
    /// The driving video's length in seconds, its size and its frames a
    /// second.
    pub seconds: f64,
    pub size: [u32; 2],
    fps: f64,
    rights: Rights,
    /// Its style, as the library sorts by it; empty when none is said.
    pub style: String,
    /// Its performer's box (`x, y, w, h` in its pixels), when it has one,
    /// and whether its camera is steady.
    pub performer: Option<[u32; 4]>,
    pub steady: bool,
    /// It is a loop of its parent's (`gp move trim --loop`).
    pub is_loop: bool,
    /// It was made from a phrase: its first frame is the phrase's first
    /// beat.
    pub phrase: bool,
}

/// How much of a move a driver is made of.
#[derive(Clone, Copy)]
pub(crate) enum Length {
    /// Its first whole seconds.
    Seconds(u32),
    /// The whole of it.
    Whole,
    /// The whole of it played this many times, one turn after another.
    Turns(u32),
}

/// How a move is played as a clip's driver ([`Driver::turns`]).
#[derive(Default)]
pub(crate) struct Played {
    /// The whole turns a marked loop is played; none for a move sent
    /// once, by its seconds.
    pub turns: Option<u32>,
    /// Why a loop is not played two turns, with the seam's risk.
    pub said: Option<String>,
}

/// A driver made ready: its file, its length and its size.
pub(crate) struct Ready {
    pub file: PathBuf,
    pub seconds: f64,
    pub size: [u32; 2],
    pub bytes: u64,
}

/// The move `name` of the home's library. It drives from its rig when
/// it has a current one, unless `raw` asks for its source video.
pub(crate) fn find(paths: &Paths, name: &str, raw: bool) -> Result<Driver> {
    let dir = folder(&library(None, paths)?, name)?;
    Driver::of(Move::read(&dir)?, &dir, raw)
}

impl Driver {
    /// The move `m` of the folder `dir` as a driver ([`find`]).
    pub(super) fn of(m: Move, dir: &Path, raw: bool) -> Result<Self> {
        let source = dir.join(&m.file);
        let sha256 = sha_of(&source)?;
        let mut d = Driver {
            video: source,
            rig: None,
            why_source: None,
            seconds: m.measures.seconds,
            size: [m.measures.width, m.measures.height],
            fps: m.measures.fps,
            rights: m.rights,
            performer: m.measures.performer,
            steady: m.measures.camera.steady,
            // A phrase comes round by its making: its move is a loop of
            // its whole length (GitHub issue 429).
            is_loop: m.phrase.is_some() || m.from.as_ref().is_some_and(|p| p.loop_seam.is_some()),
            phrase: m.phrase.is_some(),
            name: m.name.clone(),
            style: m.style.clone(),
            sha256,
        };
        match m.rig_state(dir, &d.sha256) {
            State::None => {}
            State::Current(_) if raw => d.why_source = Some("--raw".to_owned()),
            State::Current(r) => {
                d.video = dir.join(&r.file);
                d.rig = Some(sha_of(&d.video)?);
                (d.seconds, d.size, d.fps) = (r.seconds, r.size, r.fps);
                (d.performer, d.steady) = (r.performer, true);
            }
            State::Stale(_, why) => {
                d.why_source = Some(format!(
                    "the move's rig is stale, {why}: gp move rig {} makes it again",
                    d.name
                ));
            }
        }
        Ok(d)
    }

    /// Which video drives, in the dry run's words; nothing for a move
    /// with no rig.
    pub fn driving(&self) -> String {
        match (&self.rig, &self.why_source) {
            (Some(_), _) => {
                "the move's rig (a plain render of it), --raw for the source video; ".to_owned()
            }
            (None, Some(why)) => format!("the move's source video ({why}); "),
            (None, None) => String::new(),
        }
    }

    /// The whole seconds of it a call of `least` to `most` seconds takes:
    /// `asked`, else its length rounded down.
    pub fn span(&self, asked: Option<u32>, least: u32, most: u32) -> Result<u32> {
        // A hair under a whole second is the container's rounding.
        let whole = (self.seconds + 0.05).floor() as u32;
        if whole < least.max(SHORTEST) {
            bail!(
                "the move {} is {} s long and a driver is {} s at least: pick a longer span (gp move trim)",
                self.name,
                self.seconds,
                least.max(SHORTEST)
            );
        }
        Ok(asked.unwrap_or(whole.min(most)))
    }

    /// How many times it is played as the driver of a clip: a marked
    /// loop, for a clip that is to loop (`looped`), is played two turns at
    /// least, since a model settles in the first and the cut is taken
    /// from a later one. More when a turn is shorter: enough to reach a
    /// call's `least` seconds, and enough that one whole turn lies after
    /// the `settle` seconds a model takes to settle. `asked` is
    /// `--turns`, which is taken as said or refused. The turns are no
    /// more than a call of `most` seconds holds: with room for one alone
    /// it is one, and `said` gives the seam's risk. No turns for any
    /// other move.
    pub fn turns(
        &self,
        looped: bool,
        asked: Option<u32>,
        (least, most): (u32, u32),
        settle: f64,
    ) -> Result<Played> {
        let (name, s) = (&self.name, self.seconds);
        if !(looped && self.is_loop && s > 0.0) {
            if asked.is_some() {
                bail!(
                    "--turns: a marked loop is played in turns, for a clip that loops (--loop). {}",
                    if self.is_loop {
                        format!("The clip of {name} is not to loop")
                    } else {
                        format!(
                            "{name} is no marked loop: gp move trim {name} --loop --as NEW cuts one"
                        )
                    }
                );
            }
            return Ok(Played::default());
        }
        let least = f64::from(least.max(SHORTEST));
        let long = ((least - 0.05) / s).ceil() as u32;
        let settled = (settle.max(0.0) / s).ceil() as u32 + 1;
        let fits = ((f64::from(most) + 0.05) / s).floor() as u32;
        if fits == 0 {
            return Ok(Played {
                turns: None,
                said: Some(format!(
                    "the {s:.2} s loop is longer than the model's longest call, {most} s: its first seconds are sent once, so the clip does not come round and its seam will be seen to jump. A shorter loop fits (gp move trim)"
                )),
            });
        }
        if let Some(n) = asked {
            if n < long.max(1) || n > fits {
                bail!(
                    "--turns {n}: {n} turns of the {s:.2} s loop are {:.2} s, and a call on this model is {least} to {most} s: {}",
                    f64::from(n) * s,
                    if long.max(1) == fits {
                        format!("--turns {fits}")
                    } else {
                        format!("--turns {} to {fits}", long.max(1))
                    }
                );
            }
            return Ok(Played {
                turns: Some(n),
                said: None,
            });
        }
        // A call of four seconds or fewer came back twice with its
        // backdrop picture darkened, and none longer did: the turns
        // reach past four seconds.
        let held = (HELD / s).floor() as u32 + 1;
        let n = long.max(settled).max(held).max(2).min(fits);
        Ok(Played {
            turns: Some(n),
            said: (n < 2).then(|| {
                format!(
                    "two turns of the {s:.2} s loop are {:.2} s and the model's longest call is {most} s, so one turn is sent. A model settles in its first turn, so the seam may be seen to jump",
                    2.0 * s
                )
            }),
        })
    }

    /// Its performer's box fitted to a call `size` pixels wide and high:
    /// half as wide again, then grown, never squeezed, to the call's
    /// shape about its own middle, and kept inside the video. A side the
    /// video is too small for stays the video's. The room at its sides is
    /// for a character wider than the performer (a bigger head, hands or
    /// clothes): drawn to fill a box that holds the performer alone, an
    /// arm flung out leaves the frame (GitHub issue 419).
    pub fn performer_for(&self, size: [u32; 2]) -> Option<[u32; 4]> {
        let [x, y, w, h] = self.performer?;
        let (fw, fh) = (f64::from(self.size[0]), f64::from(self.size[1]));
        let shape = f64::from(size[0]) / f64::from(size[1].max(1));
        let (mut bw, mut bh) = ((f64::from(w) * 1.5).min(fw), f64::from(h));
        if bw < bh * shape {
            bw = (bh * shape).min(fw);
        } else {
            bh = (bw / shape).min(fh);
        }
        let (bw, bh) = (bw.round() as u32, bh.round() as u32);
        let place = |at: u32, was: u32, now: u32, most: u32| {
            let to = f64::from(at) + (f64::from(was) - f64::from(now)) / 2.0;
            (to.max(0.0).round() as u32).min(most - now)
        };
        Some([
            place(x, w, bw, self.size[0]),
            place(y, h, bh, self.size[1]),
            bw,
            bh,
        ])
    }

    /// Who may use it, in the library's word.
    pub fn rights(&self) -> &'static str {
        self.rights.word()
    }

    /// Whether a released game's clip may be driven by it.
    pub fn released(&self) -> bool {
        matches!(self.rights, Rights::Mine | Rights::Licensed)
    }

    /// The notice of a move that is not the person's to release with.
    pub fn trial(&self) -> Option<String> {
        (!self.released()).then(|| {
            format!(
                "this move's rights are {}: a clip driven by it is for trials",
                self.rights.word()
            )
        })
    }

    /// Its video made ready as `to`: cropped to `crop` (`x, y, w, h` in
    /// its own pixels) when one is given, fitted whole inside `size`, with
    /// black round it when `pad` says so, its sound dropped, 30 frames a
    /// second at most, and as long as `length` says.
    pub fn ready(
        &self,
        crop: Option<[u32; 4]>,
        size: [u32; 2],
        length: Length,
        pad: bool,
        to: &Path,
    ) -> Result<Ready> {
        let mut vf = String::new();
        if let Some([x, y, w, h]) = crop {
            if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
                bail!(
                    "--move-crop {x},{y},{w},{h} is not inside the move's {} by {} pixels",
                    self.size[0],
                    self.size[1]
                );
            }
            vf.push_str(&format!("crop={w}:{h}:{x}:{y},"));
        }
        let [w, h] = size;
        vf.push_str(&format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,{}setsar=1",
            if pad {
                format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,")
            } else {
                String::new()
            }
        ));
        if self.fps > RATE {
            vf.push_str(&format!(",fps={RATE}"));
        }
        // A turn follows a turn frame for frame: the video is read once
        // for each and the readings joined.
        let (times, t, graph) = match length {
            Length::Seconds(s) => (1, s.to_string(), String::new()),
            Length::Whole => (1, String::new(), String::new()),
            Length::Turns(n) => {
                let ins: String = (0..n).map(|k| format!("[{k}:v:0]")).collect();
                (n, String::new(), format!("{ins}concat=n={n}:v=1:a=0,{vf}"))
            }
        };
        let cut: Vec<&OsStr> = match length {
            Length::Seconds(_) => vec!["-t".as_ref(), t.as_ref(), "-vf".as_ref(), vf.as_ref()],
            Length::Whole => vec!["-vf".as_ref(), vf.as_ref()],
            Length::Turns(_) => vec!["-filter_complex".as_ref(), graph.as_ref()],
        };
        let args: Vec<&OsStr> = (0..times)
            .flat_map(|_| [OsStr::new("-i"), self.video.as_os_str()])
            .chain(cut)
            .chain([OsStr::new("-an")])
            .chain(
                ["-c:v", "libx264", "-crf", "23", "-pix_fmt", "yuv420p"]
                    .into_iter()
                    .chain(["-movflags", "+faststart"])
                    .map(OsStr::new),
            )
            .chain([to.as_os_str()])
            .collect();
        ffmpeg(&args, "make the move's video ready to send")?;
        let p = measure::probe(to)?;
        Ok(Ready {
            file: to.to_owned(),
            seconds: p.seconds,
            size: [p.width, p.height],
            bytes: fs::metadata(to)
                .with_context(|| to.display().to_string())?
                .len(),
        })
    }
}
