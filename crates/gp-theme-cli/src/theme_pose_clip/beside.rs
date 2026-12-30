//! A clip watched beside the move that drove it (GitHub issue 443).
//!
//! A clip a move drove is judged against that move. The video has the
//! clip's pictures on the left, on a flat ground, and the move on the
//! right, frame for frame over one round of the clip, round and round at
//! the clip's rate. Picture k of the clip's N goes with the move's frame
//! the same part of the way round its turn. A driver that played more
//! than one turn gives one turn.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::moves::{driver, ffmpeg, measure};

/// Each side of the video is this many pixels square.
const SIDE: usize = 480;
/// The flat ground the clip's pictures are on.
const GROUND: [u8; 3] = [74, 78, 104];
/// The rounds of a video that says none.
pub const ROUNDS: u32 = 3;

/// The move's frame that goes with picture `k` of a clip's `n`, of the
/// `m` frames one turn of the move has: the one the same part of the way
/// round.
fn pair(k: usize, n: usize, m: usize) -> usize {
    (k * m / n.max(1)).min(m.saturating_sub(1))
}

/// What the clip's newest cut keeps of how it was made.
struct Cut {
    /// The move's name, when the cut names one.
    driver: Option<String>,
    /// The move's rig drove it, not the move's video.
    rig: bool,
    /// One turn of the driver, in seconds.
    turn: Option<f64>,
    /// The turns the driver played.
    played: u32,
    /// The part of the move's video that was sent, `x, y, w, h`.
    crop: Option<[u32; 4]>,
    /// The clip's length in seconds of the game.
    seconds: Option<f64>,
}

impl Cut {
    fn of(k: &pose::Candidate) -> Self {
        let get = |key: &str| k.settings.get(key).map(String::as_str);
        // "2 of 4.933 s": the turns played and one turn's seconds.
        let turns = get("turns").and_then(|t| {
            let w: Vec<&str> = t.split(' ').collect();
            Some((
                w.first()?.parse::<u32>().ok()?,
                w.get(2)?.parse::<f64>().ok()?,
            ))
        });
        // "118 pictures, 295 game frames", 60 game frames a second.
        let frames = get("clip").and_then(|c| {
            let n: Vec<f64> = c.split(' ').filter_map(|w| w.parse().ok()).collect();
            (n.len() == 2 && n[1] > 0.0).then(|| n[1] / 60.0)
        });
        let crop = get("move_crop").and_then(|c| {
            let n: Vec<u32> = c.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            <[u32; 4]>::try_from(n).ok()
        });
        Self {
            driver: get("move").map(str::to_owned),
            rig: get("move_rig_sha256").is_some(),
            turn: (turns.map(|t| t.1))
                .or_else(|| get("seconds")?.parse().ok())
                .filter(|s| *s > 0.0),
            played: turns.map_or(1, |t| t.0),
            crop,
            seconds: frames,
        }
    }
}

/// The clip's pictures, in the order of their numbers.
fn pictures(dir: &Path, name: &str) -> Result<Vec<PathBuf>> {
    let folder = dir.join("art/clips").join(name);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .with_context(|| format!("the clip {name} has no pictures ({})", folder.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    // By their number: 100 comes after 99, not after 10.
    files.sort_by_key(|f| {
        let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        (stem.parse::<u32>().unwrap_or(u32::MAX), stem.to_owned())
    });
    if files.is_empty() {
        bail!("the clip {name} has no pictures ({})", folder.display());
    }
    Ok(files)
}

/// One turn of the move's video, each frame [`SIDE`] square, three bytes
/// a pixel: the part `crop` names, fitted whole.
fn turn(video: &Path, crop: Option<[u32; 4]>, seconds: f64) -> Result<Vec<u8>> {
    let mut filter =
        format!("scale={SIDE}:{SIDE}:force_original_aspect_ratio=decrease,pad={SIDE}:{SIDE}:-1:-1");
    if let Some([x, y, w, h]) = crop {
        filter = format!("crop={w}:{h}:{x}:{y},{filter}");
    }
    let seconds = format!("{seconds}");
    let args: [&OsStr; 11] = [
        "-i".as_ref(),
        video.as_os_str(),
        "-t".as_ref(),
        seconds.as_ref(),
        "-vf".as_ref(),
        filter.as_ref(),
        "-f".as_ref(),
        "rawvideo".as_ref(),
        "-pix_fmt".as_ref(),
        "rgb24".as_ref(),
        "-".as_ref(),
    ];
    ffmpeg(&args, "read the move's frames")
}

/// A picture of the clip on the flat ground, fitted whole in a side.
fn side(p: &Rgba) -> Vec<u8> {
    let mut out: Vec<u8> = GROUND.repeat(SIDE * SIDE);
    let (w, h) = (f64::from(p.width), f64::from(p.height));
    let by = (w / SIDE as f64).max(h / SIDE as f64);
    if by <= 0.0 {
        return out;
    }
    let (x0, y0) = ((SIDE as f64 - w / by) / 2.0, (SIDE as f64 - h / by) / 2.0);
    // Each pixel is the mean of the picture's pixels under it.
    let n = (by.ceil() as u32).clamp(1, 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut c = [0.0f64; 4];
            for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
                let sx = (x as f64 + (f64::from(i) + 0.5) / f64::from(n) - x0) * by;
                let sy = (y as f64 + (f64::from(j) + 0.5) / f64::from(n) - y0) * by;
                if sx < 0.0 || sy < 0.0 || sx >= w || sy >= h {
                    continue;
                }
                let px = p.get(sx as u32, sy as u32);
                let a = f64::from(px[3]) / 255.0;
                for k in 0..3 {
                    c[k] += f64::from(px[k]) * a;
                }
                c[3] += a;
            }
            let of = f64::from(n * n);
            let d = &mut out[(y * SIDE + x) * 3..][..3];
            for k in 0..3 {
                d[k] = (c[k] / of + f64::from(d[k]) * (1.0 - c[3] / of))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Capital letters and digits on a frame two sides wide, each dot two
/// pixels.
fn letters(to: &mut [u8], x: usize, y: usize, text: &str) {
    for (i, ch) in text.chars().enumerate() {
        for (r, bits) in gp_present::settings::glyph(ch).iter().enumerate() {
            for col in (0..5usize).filter(|col| bits & (0x10 >> col) != 0) {
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (px, py) = (x + (i * 6 + col) * 2 + dx, y + r * 2 + dy);
                    if px < SIDE * 2 && py < SIDE {
                        to[(py * SIDE * 2 + px) * 3..][..3].copy_from_slice(&[255, 255, 255]);
                    }
                }
            }
        }
    }
}

/// Writes the video `out` of the clip `name` of the theme at `dir`
/// beside the move that drove it, `rounds` times round. The move is the
/// one the clip's newest cut in `runs` names, else `set_move`, the one
/// the actor's set names for it.
pub(crate) fn watch(
    paths: &Paths,
    dir: &Path,
    runs: &[PathBuf],
    name: &str,
    set_move: Option<&str>,
    out: &Path,
    rounds: u32,
) -> Result<(serde_json::Value, String)> {
    if let Some(repo) = gp_evidence::paths::enclosing_git_work_tree(out) {
        bail!(
            "the video ({}) is inside the git work tree at {}: nothing made from a move goes in a repo",
            out.display(),
            repo.display()
        );
    }
    if rounds == 0 {
        bail!("--rounds is 1 or more");
    }
    let cell = format!("clip-{name}");
    let cut = (runs.iter())
        .find_map(|r| pose::candidates(r, &cell).into_iter().next_back())
        .map(|k| Cut::of(&k));
    let Some(driver) = (cut.as_ref().and_then(|c| c.driver.as_deref())).or(set_move) else {
        bail!(
            "{name}: no cut of it names the move that drove it, and the actor's set does not have it"
        );
    };
    let from = driver::find(paths, driver, !cut.as_ref().is_some_and(|c| c.rig))?;
    let probe = measure::probe(&from.video)?;
    // One turn: the cut's, else the whole move.
    let one = (cut.as_ref().and_then(|c| c.turn))
        .unwrap_or(probe.seconds)
        .min(probe.seconds);
    let crop = cut
        .as_ref()
        .and_then(|c| c.crop)
        .filter(|[x, y, w, h]| *w > 0 && *h > 0 && x + w <= probe.width && y + h <= probe.height);
    let raw = turn(&from.video, crop, one)?;
    let m = raw.len() / (SIDE * SIDE * 3);
    if m == 0 {
        bail!("{} has no frames", from.video.display());
    }
    let files = pictures(dir, name)?;
    let n = files.len();
    // The clip's rate: its pictures over its length in the game, else
    // over the turn's.
    let rate = n as f64 / (cut.as_ref().and_then(|c| c.seconds)).unwrap_or(one);

    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args(["-s", &format!("{}x{SIDE}", SIDE * 2)])
        .args(["-r", &format!("{rate}"), "-i", "-"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"])
        .args(["-movflags", "+faststart"])
        .arg(out)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("ffmpeg can't be run ({e}): the video needs it. Install ffmpeg"))?;
    let mut pipe = child.stdin.take().context("ffmpeg's input")?;
    let mut round = Vec::with_capacity(n);
    let mut paired = BTreeSet::new();
    for (k, f) in files.iter().enumerate() {
        let p = Rgba::load(f).map_err(|x| anyhow!("{}: {x}", f.display()))?;
        let (left, at) = (side(&p), pair(k, n, m));
        paired.insert(at);
        let right = &raw[at * SIDE * SIDE * 3..][..SIDE * SIDE * 3];
        let mut frame = Vec::with_capacity(SIDE * SIDE * 6);
        for y in 0..SIDE {
            frame.extend_from_slice(&left[y * SIDE * 3..][..SIDE * 3]);
            frame.extend_from_slice(&right[y * SIDE * 3..][..SIDE * 3]);
        }
        letters(&mut frame, 12, 10, &format!("CLIP {} OF {n}", k + 1));
        letters(
            &mut frame,
            SIDE + 12,
            10,
            &format!("MOVE {} OF {m}", at + 1),
        );
        pipe.write_all(&frame)
            .context("writing a frame to ffmpeg")?;
        round.push(frame);
    }
    for frame in (1..rounds).flat_map(|_| round.iter()) {
        pipe.write_all(frame).context("writing a frame to ffmpeg")?;
    }
    drop(pipe);
    let o = child.wait_with_output()?;
    if !o.status.success() {
        bail!(
            "ffmpeg can't make the video: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    let played = cut.as_ref().map_or(1, |c| c.played);
    let text = format!(
        "{name}: driven by the move {driver}{}. {n} pictures beside {} of the {m} frames of one turn of it ({one:.2} s{}), each picture with the frame the same part of the way round, {rounds} times round at {rate:.1} pictures a second\nwrote {}\n",
        if from.rig.is_some() { " (its rig)" } else { "" },
        paired.len(),
        if played > 1 {
            format!(", of the {played} the driver played")
        } else {
            String::new()
        },
        out.display()
    );
    Ok((
        json!({"clip": name, "move": driver, "pictures": n, "driver_frames": m,
            "paired": paired.len(), "turn_seconds": one, "turns_played": played,
            "rate": rate, "rounds": rounds, "out": out}),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each picture goes with the move's frame the same part of the way
    /// round: one for one when they are as many, every other frame of a
    /// move with twice as many, and a frame held where it has fewer.
    #[test]
    fn a_picture_goes_with_the_moves_frame_the_same_part_of_the_way_round() {
        let all = |n: usize, m: usize| -> Vec<usize> { (0..n).map(|k| pair(k, n, m)).collect() };
        assert_eq!(all(4, 4), [0, 1, 2, 3]);
        assert_eq!(all(4, 8), [0, 2, 4, 6]);
        assert_eq!(all(6, 3), [0, 0, 1, 1, 2, 2]);
        assert_eq!(all(4, 5), [0, 1, 2, 3]);
        assert_eq!(pair(117, 118, 148), 146);
    }
}
