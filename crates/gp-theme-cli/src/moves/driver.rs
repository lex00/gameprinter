//! A move as the driver of a character's clip (`gp theme pose clip
//! --move`; docs/moves.md, "Driving a clip"): the move found in the
//! library, and its video made ready to send, small.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;

use super::{Move, Rights, ffmpeg, folder, library, measure, sha_of};

/// The fewest seconds of a video a call takes to drive it.
pub(crate) const SHORTEST: u32 = 3;
/// The most frames a second a driver is sent with.
const RATE: f64 = 30.0;

/// A move of the library, as a clip is driven by it.
pub(crate) struct Driver {
    pub name: String,
    /// Its video, and the sha256 of that file as it is now.
    pub video: PathBuf,
    pub sha256: String,
    /// Its length in seconds, its size and its frames a second.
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
}

/// A driver made ready: its file, its length and its size.
pub(crate) struct Ready {
    pub file: PathBuf,
    pub seconds: f64,
    pub size: [u32; 2],
    pub bytes: u64,
}

/// The move `name` of the home's library.
pub(crate) fn find(paths: &Paths, name: &str) -> Result<Driver> {
    let dir = folder(&library(None, paths)?, name)?;
    let m = Move::read(&dir)?;
    let video = dir.join(&m.file);
    Ok(Driver {
        sha256: sha_of(&video)?,
        video,
        name: m.name,
        seconds: m.measures.seconds,
        size: [m.measures.width, m.measures.height],
        fps: m.measures.fps,
        rights: m.rights,
        style: m.style,
        performer: m.measures.performer,
        steady: m.measures.camera.steady,
    })
}

impl Driver {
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

    /// Its performer's box fitted to a call `size` pixels wide and high:
    /// grown, never squeezed, to the call's shape about its own middle,
    /// and kept inside the video. A side the video is too small for stays
    /// the video's.
    pub fn performer_for(&self, size: [u32; 2]) -> Option<[u32; 4]> {
        let [x, y, w, h] = self.performer?;
        let (fw, fh) = (f64::from(self.size[0]), f64::from(self.size[1]));
        let shape = f64::from(size[0]) / f64::from(size[1].max(1));
        let (mut bw, mut bh) = (f64::from(w), f64::from(h));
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
    /// its own pixels) when one is given, fitted whole inside `size` with
    /// black round it, its sound dropped, 30 frames a second at most, and
    /// cut to `seconds`.
    pub fn ready(
        &self,
        crop: Option<[u32; 4]>,
        size: [u32; 2],
        seconds: u32,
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
            "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"
        ));
        if self.fps > RATE {
            vf.push_str(&format!(",fps={RATE}"));
        }
        let t = seconds.to_string();
        let args: Vec<&OsStr> = [
            OsStr::new("-i"),
            self.video.as_os_str(),
            "-t".as_ref(),
            t.as_ref(),
            "-an".as_ref(),
            "-vf".as_ref(),
            vf.as_ref(),
        ]
        .into_iter()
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
