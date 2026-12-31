//! A video's frames made into the pictures of one clip (`gp theme pose
//! clip`; GitHub issue 379): the frames decoded, some of them picked, and
//! all of the picked cut as one.
//!
//! `gp theme look cut` crops each picture to its own outline and scales it
//! to fit, so frames cut one by one jump about. Here the clip has one
//! [`Placing`]: one crop box (the box that holds every picture's figure),
//! one scale and one foot point, worked out once and used for each picture
//! ([`draw`]).
//!
//! A video is decoded by `ffmpeg`, and its rate read by `ffprobe`, the
//! tools `docs/demo-video.md` uses. With neither, the frames are given as
//! a folder of PNGs.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};
use gp_theme::pix::Rgba;

use crate::theme_fit::drop_lone;

/// A video's frames, one PNG each, in order.
pub(crate) struct Frames {
    pub files: Vec<PathBuf>,
    /// Frames a second.
    pub fps: f64,
    /// Holds the folder a video was decoded into.
    _dir: Option<tempfile::TempDir>,
}

impl Frames {
    pub fn load(&self, i: usize) -> Result<Rgba> {
        Rgba::load(&self.files[i]).map_err(anyhow::Error::msg)
    }

    /// The PNGs of a folder by name, shown at `fps`.
    pub fn of_dir(dir: &Path, fps: f64) -> Result<Self> {
        Ok(Self {
            files: pngs(dir)?,
            fps,
            _dir: None,
        })
    }

    /// Every frame of a video, decoded by ffmpeg.
    pub fn of_video(video: &Path) -> Result<Self> {
        if !video.is_file() {
            bail!("{} is not there", video.display());
        }
        let need = |e: std::io::Error, tool: &str| {
            anyhow!(
                "{tool} can't be run ({e}): a video is read with ffmpeg and ffprobe. Install ffmpeg, or give the frames as PNGs with --frames-dir DIR --fps N"
            )
        };
        let o = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0"])
            .args(["-show_entries", "stream=avg_frame_rate"])
            .args(["-of", "csv=p=0"])
            .arg(video)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| need(e, "ffprobe"))?;
        let said = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        let fps = rate(&said).ok_or_else(|| {
            anyhow!(
                "{}: ffprobe finds no video with a frame rate in it: {said}{}",
                video.display(),
                String::from_utf8_lossy(&o.stderr).trim()
            )
        })?;
        let dir = tempfile::tempdir()?;
        let o = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(video)
            .args(["-map", "0:v:0", "-fps_mode", "passthrough"])
            // A video keeps colour at half size: it is brought to full size
            // between its pixels, not each one doubled, before the key
            // (GitHub issue 379).
            .args(["-sws_flags", "lanczos+accurate_rnd+full_chroma_int"])
            .args(["-pix_fmt", "rgb24"])
            .arg(dir.path().join("%06d.png"))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| need(e, "ffmpeg"))?;
        if !o.status.success() {
            bail!(
                "ffmpeg can't decode {}: {}",
                video.display(),
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        Ok(Self {
            files: pngs(dir.path())?,
            fps,
            _dir: Some(dir),
        })
    }
}

fn pngs(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .collect();
    // By the number in a name, then by the name: `99.png` is before
    // `100.png`, which a sort by name alone puts after `10.png`, so a clip
    // of over 99 pictures named `01.png` on was cut out of order.
    files.sort_by_cached_key(|p| {
        let name = p.file_stem().map(|s| s.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        let digits: String = name.chars().filter(char::is_ascii_digit).collect();
        (digits.parse::<u64>().unwrap_or(u64::MAX), name)
    });
    if files.is_empty() {
        bail!("{} holds no PNG", dir.display());
    }
    Ok(files)
}

/// ffprobe's `24000/1001`.
pub(crate) fn rate(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let f = a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?;
    (f.is_finite() && f > 0.0).then_some(f)
}

/// How many pictures: a count, or a rate of so many a second.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Many {
    Count(usize),
    Rate(f64),
}

/// The frames picked of a video.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Picked {
    /// Their numbers from 0, in order.
    pub frames: Vec<usize>,
    /// How long they last at the video's own speed, in seconds.
    pub seconds: f64,
    /// What was chosen, in words.
    pub said: String,
}

/// A small copy of a frame that two frames are compared by.
const THUMB: u32 = 48;

fn thumb(img: &Rgba) -> Vec<f32> {
    let (tw, th) = (THUMB.min(img.width), THUMB.min(img.height));
    let mut sum = vec![[0f64; 4]; (tw * th) as usize];
    for y in 0..img.height {
        for x in 0..img.width {
            let k = (y * th / img.height * tw + x * tw / img.width) as usize;
            let p = img.get(x, y);
            for c in 0..3 {
                sum[k][c] += f64::from(p[c]);
            }
            sum[k][3] += 1.0;
        }
    }
    sum.iter()
        .flat_map(|s| [0, 1, 2].map(|c| (s[c] / s[3].max(1.0)) as f32))
        .collect()
}

fn apart(a: &[f32], b: &[f32]) -> f64 {
    let sum: f64 = a.iter().zip(b).map(|(x, y)| f64::from((x - y).abs())).sum();
    sum / a.len().max(1) as f64
}

/// Picks frames from `start` to `end` (seconds, default the whole video),
/// evenly spaced. For a loop the last picture runs on into the first: with
/// no `end` it ends at the frame of the span's second half most like its
/// first, and an end frame that is the first one again is left out.
pub(crate) fn pick(
    v: &Frames,
    start: Option<f64>,
    end: Option<f64>,
    many: Many,
    looped: bool,
) -> Result<Picked> {
    let n = v.files.len();
    let at = |s: f64| (s * v.fps).round().max(0.0) as usize;
    let a = start.map_or(0, at);
    let b = end.map_or(n, at).min(n);
    if a >= b {
        bail!(
            "nothing is between --start and --end: the video is {n} frames, {:.2} seconds",
            n as f64 / v.fps
        );
    }
    let mut said = String::new();
    // One past the last frame a picture may come from.
    let mut last = b;
    if looped && b - a > 2 {
        let thumbs: Vec<Vec<f32>> = (a..b)
            .map(|i| v.load(i).map(|f| thumb(&f)))
            .collect::<Result<_>>()?;
        let mut steps: Vec<f64> = thumbs.windows(2).map(|w| apart(&w[0], &w[1])).collect();
        steps.sort_by(f64::total_cmp);
        let step = steps[steps.len() / 2];
        let near = if end.is_some() {
            thumbs.len() - 1
        } else {
            let half = thumbs.len() / 2;
            (half.max(1)..thumbs.len())
                .min_by(|x, y| {
                    apart(&thumbs[*x], &thumbs[0])
                        .total_cmp(&apart(&thumbs[*y], &thumbs[0]))
                        // Of two as near, the later.
                        .then(y.cmp(x))
                })
                .unwrap_or(thumbs.len() - 1)
        };
        let gap = apart(&thumbs[near], &thumbs[0]);
        // The first frame again, not the frame before it comes round.
        let again = gap * 2.0 <= step;
        last = a + near + usize::from(!again);
        said = if again {
            format!(
                "the loop ends at frame {}, which is frame {a} again and is left out",
                a + near
            )
        } else {
            format!(
                "the loop's last frame is {}, and from it back to frame {a} is {:.1} times the usual step between frames{}",
                a + near,
                gap / step.max(0.001),
                if gap > 3.0 * step {
                    ": it will be seen to jump"
                } else {
                    ""
                }
            )
        };
    }
    let have = last - a;
    let seconds = have as f64 / v.fps;
    let want = match many {
        Many::Count(c) => c,
        Many::Rate(r) => (seconds * r).round() as usize,
    }
    .max(1);
    let count = want.min(have);
    let frames: Vec<usize> = (0..count)
        .map(|k| {
            a + if looped {
                k * have / count
            } else if count == 1 {
                0
            } else {
                // The first and the last are both shown.
                (2 * k * (have - 1) + count - 1) / (2 * (count - 1))
            }
        })
        .collect();
    let mut words = format!(
        "{count} pictures of the {have} frames from {a} to {} ({seconds:.2} s of the video's {:.2} at {:.3} a second)",
        last - 1,
        n as f64 / v.fps,
        v.fps
    );
    if count < want {
        words.push_str(&format!("; {want} were asked for"));
    }
    if !said.is_empty() {
        words.push_str("; ");
        words.push_str(&said);
    }
    Ok(Picked {
        frames,
        seconds,
        said: words,
    })
}

/// The frame with its background clear (`key`, or none for a frame with
/// clear pixels of its own) and its specks gone, every pixel at
/// its own place.
pub(crate) fn clear(img: &Rgba, key: Option<[u8; 3]>, near: u32) -> Rgba {
    crate::theme_ops::without_specks(&crate::theme_ops::key(img, key, near, true, None))
}

/// The solid pixels' box, `[x0, y0, x1, y1)`.
pub(crate) fn solid(img: &Rgba) -> Option<[u32; 4]> {
    let mut b = [u32::MAX, u32::MAX, 0, 0];
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] >= 128 {
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            }
        }
    }
    (b[2] > b[0]).then_some(b)
}

/// The middle of a box's bottom edge.
pub(crate) fn foot(b: [u32; 4]) -> [f64; 2] {
    [f64::from(b[0] + b[2]) / 2.0, f64::from(b[3])]
}

/// Where every picture of a clip is cut from its frame and drawn: the same
/// for all of them.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct Placing {
    /// The crop box in a frame's pixels, `[x0, y0, x1, y1)`: it holds the
    /// figure of every picture.
    pub crop: [u32; 4],
    /// A frame's pixels to a pixel of the theme's picture.
    pub scale: f64,
    /// The foot point in a frame's pixels.
    pub foot: [f64; 2],
    /// The same point from the body's top left, in the picture's pixels.
    pub foot_at: [f64; 2],
    /// The pictures' size and their place from the body's top left, in game
    /// pixels, as the record says them.
    pub size: [i64; 2],
    pub at: [i64; 2],
    /// The theme's pixels to a game pixel.
    pub pixels: u32,
}

/// The one placing of a clip: `boxes` are the pictures' figures in their
/// frames, `foot` and `height` the figure's in the frame that shows the
/// still, and `foot_at` and `still_height` the still's own, in the theme's
/// pixels from the body's top left.
pub(crate) fn placing(
    boxes: &[[u32; 4]],
    foot: [f64; 2],
    height: u32,
    foot_at: [f64; 2],
    still_height: f64,
    pixels: u32,
) -> Placing {
    let crop = boxes.iter().fold([u32::MAX, u32::MAX, 0, 0], |u, b| {
        [
            u[0].min(b[0]),
            u[1].min(b[1]),
            u[2].max(b[2]),
            u[3].max(b[3]),
        ]
    });
    let scale = f64::from(height) / still_height;
    let s = f64::from(pixels);
    // The crop box's edges in game pixels from the body, out to whole ones.
    let game = |v: u32, k: usize| (foot_at[k] + (f64::from(v) - foot[k]) / scale) / s;
    // A hair of a pixel is rounding, not picture.
    let low = |v: f64| (v + 1e-6).floor() as i64;
    let high = |v: f64| (v - 1e-6).ceil() as i64;
    let at = [low(game(crop[0], 0)), low(game(crop[1], 1))];
    let end = [high(game(crop[2], 0)), high(game(crop[3], 1))];
    Placing {
        crop,
        scale,
        foot,
        foot_at,
        size: [(end[0] - at[0]).max(1), (end[1] - at[1]).max(1)],
        at,
        pixels,
    }
}

/// The mean of a square of a frame `step` pixels wide from (x0, y0), each
/// source pixel weighted by the area of it the square covers and by how
/// opaque it is: as opaque as the square is figure, so a part-clear edge
/// stays part clear at the theme's size
/// ([`crate::theme_fit_large::footprint`] is solid or nothing).
fn soft_footprint(src: &Rgba, x0: f64, y0: f64, step: f64) -> Option<[u8; 4]> {
    let (x1, y1) = (x0 + step, y0 + step);
    if x1 <= 0.0 || y1 <= 0.0 || x0 >= f64::from(src.width) || y0 >= f64::from(src.height) {
        return None;
    }
    let (mut sum, mut cover) = ([0f64; 3], 0f64);
    let ys = y0.floor().max(0.0) as u32..(y1.ceil() as u32).min(src.height);
    for sy in ys {
        let hy = (y1.min(f64::from(sy + 1)) - y0.max(f64::from(sy))).max(0.0);
        let xs = x0.floor().max(0.0) as u32..(x1.ceil() as u32).min(src.width);
        for sx in xs {
            let wx = (x1.min(f64::from(sx + 1)) - x0.max(f64::from(sx))).max(0.0);
            let p = src.get(sx, sy);
            let a = wx * hy * f64::from(p[3]) / 255.0;
            cover += a;
            for c in 0..3 {
                sum[c] += a * f64::from(p[c]);
            }
        }
    }
    let alpha = (cover / (step * step) * 255.0).round().min(255.0) as u8;
    (alpha > 0).then(|| {
        [
            (sum[0] / cover).round() as u8,
            (sum[1] / cover).round() as u8,
            (sum[2] / cover).round() as u8,
            alpha,
        ]
    })
}

/// One cleared frame drawn by the clip's placing.
pub(crate) fn draw(frame: &Rgba, p: &Placing) -> Rgba {
    let s = i64::from(p.pixels);
    let mut out = Rgba::new((p.size[0] * s) as u32, (p.size[1] * s) as u32);
    let from = |k: usize, v: u32| {
        p.foot[k] + ((p.at[k] * s) as f64 + f64::from(v) - p.foot_at[k]) * p.scale
    };
    for y in 0..out.height {
        for x in 0..out.width {
            if let Some(c) = soft_footprint(frame, from(0, x), from(1, y), p.scale) {
                out.set(x, y, c);
            }
        }
    }
    drop_lone(&mut out);
    out
}

/// When each of `n` pictures starts and stops, in game frames, over
/// `total` of them: whole frames that add up, one at least each.
pub(crate) fn timing(n: usize, total: u64) -> Vec<(u64, u64)> {
    let n = n as u64;
    let total = total.max(n);
    (0..n)
        .map(|k| (k * total / n, (k + 1) * total / n))
        .collect()
}

/// How far the figure drifts from the clip's first picture: its least and
/// most height in game pixels, and the most its mean colour moves (the
/// distance in RGB).
pub(crate) fn drift(pictures: &[Rgba], pixels: u32) -> ([f64; 2], f64) {
    let mean = |img: &Rgba| {
        let mut s = [0f64; 4];
        for p in img.pixels.iter().filter(|p| p[3] >= 128) {
            for c in 0..3 {
                s[c] += f64::from(p[c]);
            }
            s[3] += 1.0;
        }
        [0, 1, 2].map(|c| s[c] / s[3].max(1.0))
    };
    let (mut heights, mut most) = ([f64::MAX, 0f64], 0f64);
    let first = pictures.first().map(mean).unwrap_or_default();
    for img in pictures {
        if let Some(b) = solid(img) {
            let h = f64::from(b[3] - b[1]) / f64::from(pixels);
            heights = [heights[0].min(h), heights[1].max(h)];
        }
        let m = mean(img);
        let d: f64 = (0..3).map(|c| (m[c] - first[c]).powi(2)).sum();
        most = most.max(d.sqrt());
    }
    (heights, most)
}

/// The clip as one animated PNG on the key colour the pending page shows
/// pictures on: each picture for its game frames, over and over.
pub(crate) fn film(pictures: &[Rgba], times: &[(u64, u64)], ground: [u8; 3]) -> Result<Vec<u8>> {
    let first = pictures.first().ok_or_else(|| anyhow!("no picture"))?;
    let (w, h) = (first.width, first.height);
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    if pictures.len() > 1 {
        enc.set_animated(pictures.len() as u32, 0)?;
        enc.set_blend_op(png::BlendOp::Source)?;
        enc.set_dispose_op(png::DisposeOp::None)?;
    }
    let mut wr = enc.write_header()?;
    for (img, (from, to)) in pictures.iter().zip(times) {
        if pictures.len() > 1 {
            wr.set_frame_delay((to - from) as u16, 60)?;
        }
        let rgb: Vec<u8> = img
            .pixels
            .iter()
            .flat_map(|p| {
                // A part-clear pixel over the ground, as a page shows it.
                let a = u32::from(p[3]);
                [0, 1, 2]
                    .map(|k| ((u32::from(p[k]) * a + u32::from(ground[k]) * (255 - a)) / 255) as u8)
            })
            .collect();
        wr.write_image_data(&rgb)?;
    }
    wr.finish()?;
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const KEY: [u8; 3] = [255, 0, 255];

    /// A frame of a made-up clip: a blob `w` by `h` with a dark top, its
    /// foot at `x`, `y`, on the key colour.
    pub(crate) fn blob(x: u32, y: u32, w: u32, h: u32) -> Rgba {
        let mut img = Rgba::new(160, 120);
        img.pixels.fill([KEY[0], KEY[1], KEY[2], 255]);
        for py in y - h..y {
            for px in x - w / 2..x - w / 2 + w {
                let c = if py < y - h / 2 { 40 } else { 200 };
                img.set(px, py, [c, 180, 60, 255]);
            }
        }
        img
    }

    /// A loop of 24 frames and its first again: it steps right and back,
    /// hops, and grows taller.
    pub(crate) fn hop() -> Vec<Rgba> {
        (0..=24u32)
            .map(|k| {
                let t = if k <= 12 { k } else { 24 - k };
                // Never the same going back: the hop is in the first half.
                let up = if k <= 12 { t.min(12 - t) } else { 0 };
                blob(60 + 3 * t, 100 - 2 * up, 20, 40 + t)
            })
            .collect()
    }

    fn frames(all: &[Rgba]) -> (tempfile::TempDir, Frames) {
        let d = tempfile::tempdir().unwrap();
        for (k, f) in all.iter().enumerate() {
            std::fs::write(d.path().join(format!("{k:03}.png")), f.png()).unwrap();
        }
        let v = Frames::of_dir(d.path(), 24.0).unwrap();
        (d, v)
    }

    #[test]
    fn frames_are_picked_by_count_rate_and_span() {
        // A folder's frames go by the number in their names (GitHub issue
        // 480): 99 is before 100, and 11 is not after 109.
        let d = tempfile::tempdir().unwrap();
        for n in ["01", "10", "100", "109", "11", "99"] {
            std::fs::write(d.path().join(format!("{n}.png")), hop()[0].png()).unwrap();
        }
        let names: Vec<String> = (pngs(d.path()).unwrap().iter())
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["01", "10", "11", "99", "100", "109"]);
        let (_d, v) = frames(&hop());
        let p = pick(&v, None, None, Many::Count(5), false).unwrap();
        assert_eq!(p.frames, [0, 6, 12, 18, 24]);
        let p = pick(&v, Some(0.25), Some(0.75), Many::Rate(12.0), false).unwrap();
        assert_eq!((p.frames.len(), p.frames[0], p.frames[5]), (6, 6, 17));
        assert!((p.seconds - 0.5).abs() < 1e-9);
        // More than there are is all there are, and it says so.
        let p = pick(&v, None, Some(0.125), Many::Count(9), false).unwrap();
        assert_eq!(p.frames, [0, 1, 2]);
        assert!(p.said.contains("9 were asked for"), "{}", p.said);
        assert!(pick(&v, Some(3.0), None, Many::Count(2), false).is_err());
    }

    #[test]
    fn a_loop_leaves_out_its_first_frame_come_again() {
        let all = hop();
        let (_d, v) = frames(&all);
        let p = pick(&v, None, None, Many::Count(8), true).unwrap();
        assert_eq!(p.frames, [0, 3, 6, 9, 12, 15, 18, 21]);
        assert!(
            p.said.contains("frame 24, which is frame 0 again"),
            "{}",
            p.said
        );
        // A video cut one frame before it comes round keeps its last.
        let (_d, v) = frames(&all[..24]);
        let p = pick(&v, None, None, Many::Count(24), true).unwrap();
        assert_eq!(p.frames.len(), 24, "{}", p.said);
        // Frames that go on past the loop are not in it.
        let mut long = all.clone();
        long.extend(all[1..6].iter().cloned());
        let (_d, v) = frames(&long);
        let p = pick(&v, None, None, Many::Count(24), true).unwrap();
        assert_eq!(p.frames, (0..24).collect::<Vec<_>>(), "{}", p.said);
    }

    /// The figure moves, hops and grows; the crop box, the scale and the
    /// foot point do not.
    #[test]
    fn every_picture_is_cut_by_the_same_box_scale_and_foot() {
        let all = hop();
        let cleared: Vec<Rgba> = all.iter().map(|f| clear(f, Some(KEY), 48)).collect();
        let boxes: Vec<[u32; 4]> = cleared.iter().map(|c| solid(c).unwrap()).collect();
        // A still 20 theme pixels tall, its foot at 16, 32: 2 to 1.
        let p = placing(&boxes, foot(boxes[0]), 40, [16.0, 32.0], 20.0, 2);
        assert_eq!(
            (p.crop, p.scale, p.foot),
            ([50, 42, 106, 100], 2.0, [60.0, 100.0])
        );
        for (f, b) in cleared.iter().zip(&boxes) {
            let out = draw(f, &p);
            assert_eq!(
                [out.width, out.height],
                [2 * p.size[0] as u32, 2 * p.size[1] as u32]
            );
            // Each edge of the figure is where the one placing puts it.
            let got = solid(&out).unwrap();
            for k in 0..4 {
                let want = p.foot_at[k % 2] - (p.at[k % 2] * 2) as f64
                    + (f64::from(b[k]) - p.foot[k % 2]) / p.scale;
                assert!(
                    (f64::from(got[k]) - want).abs() <= 0.5,
                    "{got:?} {b:?} {want}"
                );
            }
        }
        // The first picture stands where the still stood.
        let b = solid(&draw(&cleared[0], &p)).unwrap();
        let f = foot(b);
        assert_eq!(
            [f[0] + (p.at[0] * 2) as f64, f[1] + (p.at[1] * 2) as f64],
            [16.0, 32.0]
        );
        let (h, colour) = drift(&cleared, 1);
        assert_eq!(h, [40.0, 52.0]);
        assert!(colour < 2.0, "{colour}");
    }

    #[test]
    fn the_times_are_whole_frames_that_add_up() {
        assert_eq!(timing(4, 10), [(0, 2), (2, 5), (5, 7), (7, 10)]);
        assert_eq!(timing(3, 1), [(0, 1), (1, 2), (2, 3)]);
    }

    #[test]
    fn the_film_holds_every_picture_for_its_frames() {
        let all: Vec<Rgba> = hop()[..3].iter().map(|f| clear(f, Some(KEY), 48)).collect();
        let bytes = film(&all, &timing(3, 10), KEY).unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let a = *r.info().animation_control().unwrap();
        assert_eq!((a.num_frames, a.num_plays), (3, 0));
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let mut held = Vec::new();
        for _ in 0..3 {
            r.next_frame(&mut buf).unwrap();
            let f = r.info().frame_control().unwrap();
            held.push((f.delay_num, f.delay_den));
        }
        assert_eq!(held, [(3, 60), (3, 60), (4, 60)]);
        // Read as a still it is the first picture.
        assert_eq!(
            Rgba::from_png(&bytes).unwrap().get(60, 80),
            [200, 180, 60, 255]
        );
    }
}
