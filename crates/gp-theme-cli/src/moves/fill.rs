//! A span slowed to fill a length, with the frames between made by
//! motion (docs/moves.md, "A span slowed to a length"; GitHub issue 441).
//! A slow move is a short span played many times slower. Played slower as
//! it is, it steps: ffmpeg makes the frames between from the motion of
//! the two beside them, at the video's own frame rate.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use anyhow::{Result, bail};

use super::ffmpeg;

/// The frame rate when a video's own is not known.
const RATE: f64 = 30.0;
/// How many frames the last frame is held on for.
const HELD: u32 = 3;

/// How many times slower a span of `span` seconds plays to fill `fill`
/// seconds. A fill shorter than the span is refused.
pub(super) fn factor(span: f64, fill: f64) -> Result<f64> {
    if !(span > 0.0 && fill.is_finite() && fill >= span) {
        bail!(
            "--fill {fill} s is shorter than the span, {span} s: a fill slows a span and never speeds it up"
        );
    }
    Ok(fill / span)
}

/// ffmpeg's filter: `times` slower, the frames between made by motion at
/// `rate` frames a second. The last frame is held on, since the frames
/// after the last two can't be made and the video would end early.
pub(super) fn filter(times: f64, rate: f64) -> String {
    format!(
        "tpad=stop_mode=clone:stop={HELD},setpts={times}*PTS,minterpolate=fps={rate}:mi_mode=mci:mc_mode=aobmc:vsbmc=1"
    )
}

/// The video at `file` made `times` slower in place, `seconds` long to
/// the frame. Its sound is dropped: slowed as much, it is no sound of
/// the move.
pub(super) fn slow(file: &Path, times: f64, seconds: f64, rate: f64) -> Result<()> {
    let rate = if rate > 0.0 { rate } else { RATE };
    let to = file.with_extension("filled.mp4");
    let vf = filter(times, rate);
    let frames = ((seconds * rate).round().max(1.0) as u64).to_string();
    let args: Vec<&OsStr> = [OsStr::new("-i"), file.as_os_str()]
        .into_iter()
        .chain(
            ["-map", "0:v:0", "-an", "-vf", &vf, "-c:v", "libx264"]
                .into_iter()
                .chain(["-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p"])
                .chain(["-frames:v", &frames, "-movflags", "+faststart"])
                .map(OsStr::new),
        )
        .chain([to.as_os_str()])
        .collect();
    ffmpeg(&args, "make the frames between")?;
    fs::rename(&to, file)?;
    Ok(())
}
