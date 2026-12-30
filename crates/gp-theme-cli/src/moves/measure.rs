//! A move's measures (docs/moves.md, "The measures"): what ffprobe says of
//! the file, and numbers worked out from its frames and its sound with no
//! detector. The frames are read small and grey, at most [`RATE`] a
//! second, from ffmpeg's pipe; the sound as mono samples.

use std::io::Read as _;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

/// The long side of a frame as it is measured, in pixels.
pub(crate) const SIDE: u32 = 320;
/// The most frames a second that are measured.
pub(crate) const RATE: f64 = 15.0;
/// A cut: the whole frame changes by this much (grey levels, 0 to 255)
/// from one measured frame to the next, and by [`CUT_TIMES`] the usual.
pub(crate) const CUT: f64 = 30.0;
pub(crate) const CUT_TIMES: f64 = 3.0;
/// A steady camera: the frame's border changes by less than this.
pub(crate) const STEADY: f64 = 2.0;
/// A blurred frame: its sharpness is under this share of the median.
pub(crate) const SOFT: f64 = 0.5;
/// A pixel the performer passes over: its grey level ranges by this much
/// over the move, and by [`MOVES_TIMES`] the usual pixel's range.
pub(crate) const MOVES: f64 = 24.0;
pub(crate) const MOVES_TIMES: f64 = 3.0;
/// The performer's box has this share of its longer side added on every
/// side.
pub(crate) const MARGIN: f64 = 0.1;
/// A loop is at least this long unless `gp move measure --min` says, in
/// seconds, and at most [`LOOP_LONGEST`].
pub(crate) const LOOP_MIN: f64 = 1.0;
const LOOP_LONGEST: f64 = 30.0;
/// A loop's seam is under this many times the usual step between frames.
/// Over it the loop is seen to jump.
pub(crate) const SEAM: f64 = 1.5;
/// The most loops a record keeps.
const LOOPS: usize = 3;
/// How long a video model takes to settle, in seconds: a loop is cut
/// from the video after it, when the video is long enough.
pub(crate) const SETTLE: f64 = 0.75;
/// A loop cut from a video is within this share of one turn's length.
const NEAR_TURN: f64 = 0.1;
/// The long side of the small copy two frames are compared by.
const THUMB: usize = 48;
/// The small copy an end of a move is compared by, wide and high: the
/// same for every move, whatever its box.
pub(crate) const END: [usize; 2] = [32, 48];
/// The side of the small square frame a figure is placed in
/// ([`Series::figures`]).
pub(crate) const PLACED: usize = 48;
/// A pixel is of the figure when it and its neighbours are this far, in
/// grey levels, from the plain background's.
const FIGURE: u8 = 24;
/// A background is plain when this share of the frame's outer tenth is
/// under [`FIGURE`] from its usual grey, over [`PLAIN_FRAMES`] frames.
const PLAIN: f64 = 0.95;
const PLAIN_FRAMES: usize = 31;
/// The sound's samples a second, as it is read.
const PCM_RATE: u32 = 8000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Measures {
    /// Its length in seconds.
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    /// Frames a second.
    pub fps: f64,
    pub audio: bool,
    /// The times of its cuts, in seconds.
    #[serde(default)]
    pub cuts: Vec<f64>,
    pub camera: Camera,
    pub blur: Blur,
    pub motion: Motion,
    /// The performer's box, `x, y, w, h` in the video's own pixels: the
    /// largest region that moves under a steady camera, with a margin.
    /// None when the camera moves or no one region does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performer: Option<[u32; 4]>,
    /// From the sound, when there is some: an estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beats: Option<Beats>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Camera {
    /// The usual change of the frame's outer tenth between measured
    /// frames, in grey levels.
    pub border: f64,
    /// Under [`STEADY`].
    pub steady: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Blur {
    /// The median frame's sharpness: the variance of its Laplacian.
    pub median: f64,
    /// The share of frames under [`SOFT`] of that.
    pub soft_share: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Motion {
    /// The change of the frame's middle between measured frames, in grey
    /// levels: its mean, its most and when.
    pub mean: f64,
    pub peak: f64,
    pub peak_at: f64,
    /// The mean of each stretch of `step` seconds, from the start.
    pub step: f64,
    pub by_step: Vec<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Beats {
    /// Beats a minute, when the sound has a pulse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<f64>,
    /// The beats' times at that tempo, in seconds.
    #[serde(default)]
    pub beats: Vec<f64>,
    /// When a sound starts, in seconds.
    #[serde(default)]
    pub onsets: Vec<f64>,
}

/// A span that ends where it starts, so it loops: `gp move trim --loop`
/// cuts it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Loop {
    /// Its start and end, in seconds.
    pub from: f64,
    pub to: f64,
    /// From its last frame back to its first, in times the usual step
    /// between neighbouring frames: about 1 when it comes round.
    pub seam: f64,
}

/// What each measured frame gave, for picking a span (`gp move trim
/// --best`).
#[derive(Debug, Clone, Default)]
pub(crate) struct Series {
    /// Measured frames a second.
    pub rate: f64,
    /// Each frame's change from the one before: the whole frame, its
    /// border and its middle. The first frame's is 0.
    pub whole: Vec<f64>,
    pub border: Vec<f64>,
    pub middle: Vec<f64>,
    pub sharp: Vec<f64>,
    /// The measured frame's size, and each pixel's least and most grey
    /// level over the move.
    size: [usize; 2],
    least: Vec<u8>,
    most: Vec<u8>,
    /// Every measured frame, one after another.
    frames: Vec<u8>,
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn median(v: &[f64]) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return 0.0;
    }
    s.sort_by(f64::total_cmp);
    s[s.len() / 2]
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

impl Series {
    /// Takes the next frame, `w` by `h` grey bytes, with the one before.
    fn push(&mut self, f: &[u8], before: Option<&[u8]>, w: usize, h: usize) {
        if self.least.is_empty() {
            (self.size, self.least, self.most) = ([w, h], f.to_vec(), f.to_vec());
        }
        for (k, v) in f.iter().enumerate() {
            self.least[k] = self.least[k].min(*v);
            self.most[k] = self.most[k].max(*v);
        }
        self.frames.extend_from_slice(f);
        let (bx, by) = ((w / 10).max(1), (h / 10).max(1));
        let (mut whole, mut border, mut middle) = ([0u64; 2], [0u64; 2], [0u64; 2]);
        if let Some(b) = before {
            for y in 0..h {
                for x in 0..w {
                    let d = u64::from(f[y * w + x].abs_diff(b[y * w + x]));
                    whole[0] += d;
                    whole[1] += 1;
                    if x < bx || x >= w - bx || y < by || y >= h - by {
                        border[0] += d;
                        border[1] += 1;
                    } else if (w / 4..w - w / 4).contains(&x) && (h / 4..h - h / 4).contains(&y) {
                        middle[0] += d;
                        middle[1] += 1;
                    }
                }
            }
        }
        let of = |s: [u64; 2]| {
            if s[1] == 0 {
                0.0
            } else {
                s[0] as f64 / s[1] as f64
            }
        };
        self.whole.push(of(whole));
        self.border.push(of(border));
        self.middle.push(of(middle));
        // The variance of the Laplacian: high where edges are crisp.
        let (mut sum, mut sq, mut n) = (0.0, 0.0, 0.0);
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let p = |x: usize, y: usize| f64::from(f[y * w + x]);
                let l = 4.0 * p(x, y) - p(x - 1, y) - p(x + 1, y) - p(x, y - 1) - p(x, y + 1);
                sum += l;
                sq += l * l;
                n += 1.0;
            }
        }
        self.sharp.push(if n == 0.0 {
            0.0
        } else {
            sq / n - (sum / n) * (sum / n)
        });
    }

    /// The performer's box in a video `source` pixels wide and high: the
    /// pixels whose grey level ranges most over the move, the largest
    /// region of them that hangs together, and a margin round it. None
    /// when no region is clear: too little moves, or the whole frame does.
    pub fn performer(&self, source: [u32; 2]) -> Option<[u32; 4]> {
        let [w, h] = self.size;
        let range: Vec<f64> = (self.least.iter().zip(&self.most))
            .map(|(a, b)| f64::from(b - a))
            .collect();
        let over = MOVES.max(MOVES_TIMES * median(&range));
        let moves: Vec<bool> = range.iter().map(|r| *r >= over).collect();
        // Limbs that move apart from the body are joined to it.
        let reach = (w.max(h) / 80).max(1);
        let (n, b) = largest(&moves, w, h, reach)?;
        let whole = (b[2] - b[0]) * 20 >= w * 19 && (b[3] - b[1]) * 20 >= h * 19;
        if n * 200 < w * h || whole {
            return None;
        }
        let pad = (MARGIN * (b[2] - b[0]).max(b[3] - b[1]) as f64).ceil() as usize;
        let b = [
            b[0].saturating_sub(pad),
            b[1].saturating_sub(pad),
            (b[2] + pad).min(w),
            (b[3] + pad).min(h),
        ];
        let to = |v: usize, of: usize, side: u32, up: bool| {
            let x = v as f64 * f64::from(side) / of as f64;
            (if up { x.ceil() } else { x.floor() } as u32).min(side)
        };
        let (x0, y0) = (to(b[0], w, source[0], false), to(b[1], h, source[1], false));
        let (x1, y1) = (to(b[2], w, source[0], true), to(b[3], h, source[1], true));
        Some([x0, y0, x1 - x0, y1 - y0])
    }

    /// `area` (`x, y, w, h` in the video's `source` pixels) in the
    /// measured frame's pixels, as `x0, y0, x1, y1`: the whole frame with
    /// none.
    fn inside(&self, area: Option<[u32; 4]>, source: [u32; 2]) -> [usize; 4] {
        let [w, h] = self.size;
        let to = |v: u32, of: usize, side: u32| {
            (u64::from(v) * of as u64 / u64::from(side.max(1))) as usize
        };
        match area {
            Some([x, y, bw, bh]) => [
                to(x, w, source[0]).min(w.saturating_sub(1)),
                to(y, h, source[1]).min(h.saturating_sub(1)),
                to(x + bw, w, source[0]).min(w),
                to(y + bh, h, source[1]).min(h),
            ],
            None => [0, 0, w, h],
        }
    }

    /// The grey of a plain background: the usual grey of the frame's outer
    /// tenth, when nearly all of it is that grey in every frame, as
    /// behind a figure on white. None for a room, a street or a ground
    /// with a pattern.
    pub fn plain(&self) -> Option<u8> {
        let [w, h] = self.size;
        let px = (w * h).max(1);
        let (bx, by) = ((w / 10).max(1), (h / 10).max(1));
        let all: Vec<&[u8]> = self.frames.chunks_exact(px).collect();
        let n = all.len().min(PLAIN_FRAMES);
        let mut count = [0usize; 256];
        for k in 0..n {
            let f = all[k * all.len() / n];
            for y in 0..h {
                for x in 0..w {
                    if x < bx || x >= w - bx || y < by || y >= h - by {
                        count[usize::from(f[y * w + x])] += 1;
                    }
                }
            }
        }
        let total: usize = count.iter().sum();
        let mut below = 0;
        let grey = (0..256).find(|g| {
            below += count[*g];
            below * 2 >= total
        })? as u8;
        let near: usize = (0..256usize)
            .filter(|g| (*g as u8).abs_diff(grey) < FIGURE)
            .map(|g| count[g])
            .sum();
        (total > 0 && near as f64 >= PLAIN * total as f64).then_some(grey)
    }

    /// The figure of each frame, placed ([`PLACED`] square): the pixels
    /// that are not of the plain background's grey `ground`
    /// ([`Series::plain`]), the largest region of them that hangs
    /// together with the holes it closes round filled, and
    /// that region drawn by its own box, as tall as the frame, its
    /// bottom on the frame's last row and its middle column (the one
    /// half its pixels are left of) on the frame's. Where the figure
    /// stands and how far from the camera drop out; left and right stay.
    /// Each value is the share of its cell the figure covers. None for a
    /// frame with no figure. With them, the usual step between two
    /// neighbours ([`unlike`]).
    pub fn figures(&self, ground: u8) -> (Vec<Option<Vec<f32>>>, f64) {
        let [w, h] = self.size;
        let [x0, y0, x1, y1] = [0, 0, w, h];
        let reach = (w.max(h) / 80).max(1);
        let figures: Vec<Option<Vec<f32>>> = self
            .frames
            .chunks_exact((w * h).max(1))
            .map(|f| {
                // How far each pixel and its neighbours are from the
                // background, so one pixel's noise is no figure.
                let mut on = vec![false; w * h];
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (mut sum, mut n) = (0u32, 0u32);
                        for ny in y.saturating_sub(1)..(y + 2).min(h) {
                            for nx in x.saturating_sub(1)..(x + 2).min(w) {
                                sum += u32::from(f[ny * w + nx].abs_diff(ground));
                                n += 1;
                            }
                        }
                        on[y * w + x] = sum >= u32::from(FIGURE) * n;
                    }
                }
                let mut on = closed(&on, w, h, reach.div_ceil(2));
                let (n, b) = largest(&on, w, h, reach)?;
                let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
                if n * 400 < (x1 - x0) * (y1 - y0) || bh < 8 {
                    return None;
                }
                // A hole the figure closes round is the figure: a part of
                // it that is the background's grey.
                let mut out = vec![false; w * h];
                let mut todo: Vec<usize> = (b[0]..b[2])
                    .flat_map(|x| [b[1] * w + x, (b[3] - 1) * w + x])
                    .chain((b[1]..b[3]).flat_map(|y| [y * w + b[0], y * w + b[2] - 1]))
                    .filter(|k| !on[*k])
                    .collect();
                while let Some(k) = todo.pop() {
                    if std::mem::replace(&mut out[k], true) {
                        continue;
                    }
                    let (x, y) = (k % w, k / w);
                    let mut go = |there: bool, to: usize| {
                        if there && !on[to] && !out[to] {
                            todo.push(to);
                        }
                    };
                    go(x > b[0], k.wrapping_sub(1));
                    go(x + 1 < b[2], k + 1);
                    go(y > b[1], k.wrapping_sub(w));
                    go(y + 1 < b[3], k + w);
                }
                let mut n = 0;
                for y in b[1]..b[3] {
                    for x in b[0]..b[2] {
                        on[y * w + x] |= !out[y * w + x];
                        n += usize::from(on[y * w + x]);
                    }
                }
                // The column half the figure is left of.
                let mut cols = vec![0usize; bw];
                for y in b[1]..b[3] {
                    for x in b[0]..b[2] {
                        cols[x - b[0]] += usize::from(on[y * w + x]);
                    }
                }
                let (mut sum, mut mid) = (0, b[0] as f64);
                for (x, c) in cols.iter().enumerate() {
                    if (sum + c) * 2 >= n {
                        mid =
                            (b[0] + x) as f64 + (n as f64 / 2.0 - sum as f64) / (*c).max(1) as f64;
                        break;
                    }
                    sum += c;
                }
                let per = bh as f64 / PLACED as f64;
                let mut placed = vec![0f32; PLACED * PLACED];
                for ty in 0..PLACED {
                    let (sy0, sy1) = (
                        b[1] as f64 + ty as f64 * per,
                        b[1] as f64 + (ty + 1) as f64 * per,
                    );
                    for tx in 0..PLACED {
                        let left = mid + (tx as f64 - PLACED as f64 / 2.0) * per;
                        let (mut covered, mut all) = (0u32, 0u32);
                        let rows = (sy0.round() as usize)
                            ..(sy1.round() as usize).max(sy0.round() as usize + 1);
                        for y in rows {
                            let (a, z) = (left.round() as i64, (left + per).round() as i64);
                            for x in a..z.max(a + 1) {
                                all += 1;
                                let there = x >= b[0] as i64 && x < b[2] as i64 && y < b[3];
                                covered += u32::from(there && on[y * w + x as usize]);
                            }
                        }
                        placed[ty * PLACED + tx] = covered as f32 / all.max(1) as f32;
                    }
                }
                Some(placed)
            })
            .collect();
        let steps: Vec<f64> = figures
            .windows(2)
            .filter_map(|p| Some(unlike(p[0].as_ref()?, p[1].as_ref()?)))
            .collect();
        (figures, median(&steps).max(0.05))
    }

    /// Each frame's small copy, of `area` (`x, y, w, h` in the video's
    /// `source` pixels) or of the whole frame, and the usual step between
    /// two neighbours. The copy keeps the area's shape, or is `fixed`
    /// pixels wide and high.
    fn thumbs(
        &self,
        area: Option<[u32; 4]>,
        source: [u32; 2],
        fixed: Option<[usize; 2]>,
    ) -> (Vec<Vec<f32>>, f64) {
        let [w, h] = self.size;
        let [x0, y0, x1, y1] = self.inside(area, source);
        let (bw, bh) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
        let long = bw.max(bh).max(THUMB);
        let [tw, th] = fixed.unwrap_or([(bw * THUMB / long).max(1), (bh * THUMB / long).max(1)]);
        let thumbs: Vec<Vec<f32>> = self
            .frames
            .chunks_exact((w * h).max(1))
            .map(|f| {
                let mut sum = vec![[0f32; 2]; tw * th];
                for y in 0..bh.min(h - y0) {
                    for x in 0..bw.min(w - x0) {
                        let k = y * th / bh * tw + x * tw / bw;
                        sum[k][0] += f32::from(f[(y0 + y) * w + x0 + x]);
                        sum[k][1] += 1.0;
                    }
                }
                // A copy larger than the area has pixels none fell in:
                // each takes the area's pixel under it.
                (sum.iter().enumerate())
                    .map(|(k, s)| match s[1] {
                        0.0 => {
                            let (x, y) = (x0 + k % tw * bw / tw, y0 + k / tw * bh / th);
                            f32::from(f[y.min(h - 1) * w + x.min(w - 1)])
                        }
                        n => s[0] / n,
                    })
                    .collect()
            })
            .collect();
        let steps: Vec<f64> = thumbs.windows(2).map(|p| apart(&p[0], &p[1])).collect();
        (thumbs, median(&steps).max(0.01))
    }

    /// From the last frame back to the first, in times the usual step
    /// between frames, as a clip that loops the whole video shows it.
    pub fn seam(&self) -> Option<f64> {
        let (thumbs, usual) = self.thumbs(None, [1, 1], None);
        (thumbs.len() > 2).then(|| round2(apart(&thumbs[thumbs.len() - 1], &thumbs[0]) / usual))
    }

    /// Where a video that plays a move of `one` seconds comes round: of
    /// every start after `settle` seconds and every length within a
    /// tenth of one turn, the span whose last frame is nearest its
    /// first, less that frame when it is the first one again. The
    /// video's first `settle` seconds are searched too when it is too
    /// short to leave a span after them. The frames are
    /// compared over what moves in the video, the figure, or whole when
    /// no one region does. `kept` is a span an earlier cut chose, which
    /// is taken again. With `exact` every span is one turn long to the
    /// frame. None for a video shorter than a span.
    pub fn cut(&self, one: f64, settle: f64, kept: Option<[usize; 2]>, exact: bool) -> Option<Cut> {
        let size = [self.size[0] as u32, self.size[1] as u32];
        let area = self.performer(size);
        let (thumbs, usual) = self.thumbs(area, size, None);
        let n = thumbs.len();
        let turn = one * self.rate;
        let near = (turn.round() as usize).max(2);
        // `exact`: the span is one turn to the frame, for a clip that
        // keeps time with others.
        let (lo, hi) = if exact {
            (near, near)
        } else {
            (
                ((turn * (1.0 - NEAR_TURN)).ceil() as usize).clamp(2, near),
                ((turn * (1.0 + NEAR_TURN)).floor() as usize).max(near),
            )
        };
        if n < lo {
            return None;
        }
        let seam = |s: usize, l: usize| apart(&thumbs[s + l - 1], &thumbs[s]) / usual;
        let wait = (settle.max(0.0) * self.rate).ceil() as usize;
        let settled = wait > 0 && wait + lo <= n;
        let from = if settled { wait } else { 0 };
        let again = kept.filter(|[s, l]| *l >= 2 && s + l <= n);
        let [start, mut frames] = again.or_else(|| {
            (from..=n - lo)
                .flat_map(|s| (lo..=hi.min(n - s)).map(move |l| [s, l]))
                .min_by(|a, b| {
                    seam(a[0], a[1])
                        .total_cmp(&seam(b[0], b[1]))
                        // Of two as near, the one nearest a turn's
                        // length, then the later.
                        .then(a[1].abs_diff(near).cmp(&b[1].abs_diff(near)))
                        .then(b[0].cmp(&a[0]))
                })
        })?;
        // A last frame that is the first one again is left out: the
        // span is then one turn, with no frame shown twice.
        if !exact && again.is_none() && frames > 2 && seam(start, frames) * 2.0 <= 1.0 {
            frames -= 1;
        }
        Some(Cut {
            start,
            frames,
            of: n,
            rate: self.rate,
            seam: round2(seam(start, frames)),
            first: (n >= near && [start, frames] != [0, near]).then(|| round2(seam(0, near))),
            figure: area.is_some(),
            settled,
            again: again.is_some(),
        })
    }

    /// The move's two ends: its first and its last frame, each a small
    /// copy of `area` (the whole frame with none) of one fixed size
    /// ([`END`]), the usual step between two neighbours at that size,
    /// and the last frame's time in seconds.
    pub fn ends(&self, area: Option<[u32; 4]>, source: [u32; 2]) -> Option<(Ends, f64)> {
        let (mut thumbs, usual) = self.thumbs(area, source, Some(END));
        let last = thumbs.pop()?;
        let at = thumbs.len() as f64 / self.rate;
        let first = if thumbs.is_empty() {
            last.clone()
        } else {
            thumbs.swap_remove(0)
        };
        Some((Ends { first, last, usual }, at))
    }

    /// The loops of `min` seconds or more, the best first: two frames
    /// most alike in the performer's box (the whole frame with none),
    /// and the frames after them alike too, so the motion goes on the
    /// same way and does not turn back. Each is as busy as the move
    /// usually is, has no cut in it, and shares no time with a better
    /// one.
    pub fn loops(&self, m: &Measures, min: f64) -> Vec<Loop> {
        let (thumbs, usual) = self.thumbs(m.performer, [m.width, m.height], None);
        let n = thumbs.len();
        let gap = ((min * self.rate).round() as usize).max(2);
        let longest = (LOOP_LONGEST * self.rate) as usize;
        if n < gap + 2 {
            return Vec::new();
        }
        let cuts = self.cuts();
        // How far frame a is from each frame b, from `gap` on.
        let far: Vec<Vec<f64>> = (0..n)
            .map(|a| {
                (a + gap..n.min(a + longest + 1))
                    .map(|b| apart(&thumbs[a], &thumbs[b]))
                    .collect()
            })
            .collect();
        // The steps up to each frame, summed: a loop of a pause is none.
        let mut walked = vec![0.0; n];
        for i in 1..n {
            walked[i] = walked[i - 1] + apart(&thumbs[i - 1], &thumbs[i]);
        }
        // Each pair: how far apart it and the pair after it are, and its
        // seam, both in usual steps.
        let mut all: Vec<(f64, f64, usize, usize)> = Vec::new();
        for a in 0..n - 1 {
            for (k, d) in far[a].iter().enumerate() {
                let b = a + gap + k;
                let Some(after) = far[a + 1].get(k) else {
                    continue;
                };
                let busy = (walked[b] - walked[a]) / (b - a) as f64;
                if busy < usual / 2.0 || cuts.iter().any(|c| *c > a && *c <= b + 1) {
                    continue;
                }
                let seam = apart(&thumbs[b - 1], &thumbs[a]) / usual;
                all.push(((d + after) / 2.0 / usual, seam, a, b));
            }
        }
        // Those that would not be seen to jump, the most alike first.
        // With none, the least seams, so the record says how near it got.
        if all.iter().any(|x| x.1 < SEAM) {
            all.retain(|x| x.1 < SEAM);
            all.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.3 - x.2).cmp(&(y.3 - y.2))));
        } else {
            all.sort_by(|x, y| x.1.total_cmp(&y.1));
        }
        let mut out: Vec<Loop> = Vec::new();
        for (_, seam, a, b) in all {
            if out.len() == LOOPS {
                break;
            }
            let (from, to) = (round2(a as f64 / self.rate), round2(b as f64 / self.rate));
            if out.iter().all(|l| to <= l.from || from >= l.to) {
                out.push(Loop {
                    from,
                    to,
                    seam: round2(seam),
                });
            }
        }
        out
    }

    /// The frames a cut lands on: each is the first frame after it.
    pub fn cuts(&self) -> Vec<usize> {
        let moving: Vec<f64> = self.whole.iter().skip(1).copied().collect();
        let usual = median(&moving);
        let mut out: Vec<usize> = Vec::new();
        for (i, d) in self.whole.iter().enumerate() {
            if *d < CUT || *d < CUT_TIMES * usual {
                continue;
            }
            // A flash is one cut, not one a frame.
            if out
                .last()
                .is_some_and(|l| ((i - l) as f64) < 0.2 * self.rate)
            {
                continue;
            }
            out.push(i);
        }
        out
    }

    /// The span of `seconds` with no cut, the steadiest border and the
    /// sharpest frames: its start and end in seconds.
    pub fn best(&self, seconds: f64) -> Result<(f64, f64)> {
        let n = (seconds * self.rate).round() as usize;
        let len = self.whole.len();
        if n < 2 || n > len {
            bail!(
                "no span of {seconds} s: the move is {:.2} s long",
                len as f64 / self.rate
            );
        }
        let cuts = self.cuts();
        let sharp = median(&self.sharp).max(1e-9);
        let mut best: Option<(f64, usize)> = None;
        for s in 0..=len - n {
            if cuts.iter().any(|c| *c > s && *c < s + n) {
                continue;
            }
            let cost =
                mean(&self.border[s + 1..s + n]) / STEADY - mean(&self.sharp[s..s + n]) / sharp;
            if best.is_none_or(|(b, _)| cost < b) {
                best = Some((cost, s));
            }
        }
        let Some((_, s)) = best else {
            bail!(
                "no span of {seconds} s without a cut: the cuts are at {}",
                times(&cuts, self.rate)
            );
        };
        let start = round2(s as f64 / self.rate);
        Ok((start, round2(start + seconds)))
    }
}

/// The most frames a made video is looked for behind its driver, and
/// the least likeness that says it is ([`Series::trails`]).
const TRAIL: isize = 8;
const TRAIL_LIKE: f64 = 0.4;

impl Series {
    /// How many of its frames this video trails `driver`, a move of
    /// `one` seconds it was made from, played turn after turn from its
    /// first frame: the shift at which how much each frame moves is
    /// most like the driver's, read after `settle` seconds. A model
    /// follows its driver a frame or more late. None when no shift is
    /// like it, and when none is more like it than no shift.
    pub fn trails(&self, driver: &Series, one: f64, settle: f64) -> Option<isize> {
        let from = (settle * self.rate).ceil() as usize + 1;
        let turn = (one * driver.rate).round() as usize;
        if turn < 2 || driver.whole.len() < turn || self.whole.len() < from + turn.min(48) {
            return None;
        }
        // The driver's first frame follows its last: a turn is a circle.
        let moved = |t: f64| {
            let k = ((t * driver.rate).round() as isize).rem_euclid(turn as isize) as usize;
            if k == 0 {
                driver.whole[turn.min(driver.whole.len() - 1)].max(driver.whole[1])
            } else {
                driver.whole[k]
            }
        };
        let like = |shift: isize| {
            let (a, b): (Vec<f64>, Vec<f64>) = (from..self.whole.len())
                .filter_map(|k| {
                    let t = (k as isize - shift) as f64 / self.rate;
                    (t >= 0.0).then(|| (self.whole[k], moved(t)))
                })
                .unzip();
            let (ma, mb) = (mean(&a), mean(&b));
            let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
            for (x, y) in a.iter().zip(&b) {
                ab += (x - ma) * (y - mb);
                aa += (x - ma) * (x - ma);
                bb += (y - mb) * (y - mb);
            }
            if aa * bb > 0.0 {
                ab / (aa * bb).sqrt()
            } else {
                0.0
            }
        };
        let (best, r) = (-TRAIL..=TRAIL)
            .map(|s| (s, like(s)))
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        (best != 0 && best.abs() < TRAIL && r >= TRAIL_LIKE && r > like(0)).then_some(best)
    }
}

/// The frame of the first beat in a span of a video that plays a move
/// of `one` seconds turn after turn from its first frame: the first
/// turn's start at or after the span's. None when the span holds none.
pub(crate) fn beat_in(one: f64, rate: f64, start: usize, frames: usize) -> Option<usize> {
    let turn = one * rate;
    if turn < 2.0 {
        return None;
    }
    let at = (((start as f64 - 0.5) / turn).ceil().max(0.0) * turn).round() as usize;
    (at >= start && at < start + frames).then_some(at)
}

/// The span of a video a clip that loops is cut to ([`Series::cut`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cut {
    /// Its first frame, how many frames it has, and how many the video
    /// has.
    pub start: usize,
    pub frames: usize,
    pub of: usize,
    /// The video's frames a second.
    pub rate: f64,
    /// From its last frame back to its first, in times the usual step.
    pub seam: f64,
    /// The seam of one turn from the video's first frame, when the span
    /// is another.
    pub first: Option<f64>,
    /// The frames were compared over the figure's region.
    pub figure: bool,
    /// The video's first frames, where a model settles, were left out.
    pub settled: bool,
    /// The span is the one an earlier cut kept.
    pub again: bool,
}

/// A move's first and last frame, small, and its usual step between
/// two frames at that size ([`Series::ends`]).
pub(crate) struct Ends {
    pub first: Vec<f32>,
    pub last: Vec<f32>,
    pub usual: f64,
}

/// The largest region of the pixels that are `on` in a `w` by `h`
/// frame, each reaching `reach` pixels round itself to join its
/// neighbours: how many pixels it has and their box, `x0, y0, x1, y1`.
pub(crate) fn largest(
    on: &[bool],
    w: usize,
    h: usize,
    reach: usize,
) -> Option<(usize, [usize; 4])> {
    let mut near = vec![false; w * h];
    for (k, _) in on.iter().enumerate().filter(|(_, m)| **m) {
        let (x, y) = (k % w, k / w);
        for ny in y.saturating_sub(reach)..(y + reach + 1).min(h) {
            for nx in x.saturating_sub(reach)..(x + reach + 1).min(w) {
                near[ny * w + nx] = true;
            }
        }
    }
    let mut best: Option<(usize, [usize; 4])> = None;
    let mut seen = vec![false; w * h];
    for start in 0..w * h {
        if !near[start] || seen[start] {
            continue;
        }
        let (mut n, mut b) = (0, [w, h, 0, 0]);
        let mut todo = vec![start];
        seen[start] = true;
        while let Some(k) = todo.pop() {
            let (x, y) = (k % w, k / w);
            if on[k] {
                n += 1;
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            }
            let mut go = |there: bool, to: usize| {
                if there && near[to] && !seen[to] {
                    seen[to] = true;
                    todo.push(to);
                }
            };
            go(x > 0, k.wrapping_sub(1));
            go(x + 1 < w, k + 1);
            go(y > 0, k.wrapping_sub(w));
            go(y + 1 < h, k + w);
        }
        if n > 0 && best.is_none_or(|(most, _)| n > most) {
            best = Some((n, b));
        }
    }
    best
}

/// The pixels that are `on` with the holes and gaps under `reach`
/// pixels wide filled: each reaches that far round itself, and what is
/// then within that far of a pixel no one reached is taken off again.
fn closed(on: &[bool], w: usize, h: usize, reach: usize) -> Vec<bool> {
    let spread = |from: &[bool], what: bool| {
        let mut out = vec![!what; w * h];
        for (k, _) in from.iter().enumerate().filter(|(_, v)| **v == what) {
            let (x, y) = (k % w, k / w);
            for ny in y.saturating_sub(reach)..(y + reach + 1).min(h) {
                for nx in x.saturating_sub(reach)..(x + reach + 1).min(w) {
                    out[ny * w + nx] = what;
                }
            }
        }
        out
    };
    spread(&spread(on, true), false)
}

/// How far each cell of a placed figure's frame is from the figure, in
/// cells: 0 on it. Two passes, a step along a row or a column 1 and a
/// diagonal one 1.4.
fn reach_of(placed: &[f32]) -> Vec<f32> {
    let n = PLACED;
    let mut d: Vec<f32> = (placed.iter())
        .map(|v| if *v >= 0.5 { 0.0 } else { f32::MAX })
        .collect();
    let at = |d: &[f32], x: usize, y: usize, dx: isize, dy: isize, cost: f32| {
        let (nx, ny) = (x as isize + dx, y as isize + dy);
        if nx < 0 || ny < 0 || nx >= n as isize || ny >= n as isize {
            f32::MAX
        } else {
            d[ny as usize * n + nx as usize] + cost
        }
    };
    for y in 0..n {
        for x in 0..n {
            let near = [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, 1.4), (1, -1, 1.4)];
            for (dx, dy, cost) in near {
                d[y * n + x] = d[y * n + x].min(at(&d, x, y, dx, dy, cost));
            }
        }
    }
    for y in (0..n).rev() {
        for x in (0..n).rev() {
            let near = [(1, 0, 1.0), (0, 1, 1.0), (1, 1, 1.4), (-1, 1, 1.4)];
            for (dx, dy, cost) in near {
                d[y * n + x] = d[y * n + x].min(at(&d, x, y, dx, dy, cost));
            }
        }
    }
    d
}

/// How unlike two placed figures are: how far a point of one is from the
/// other, on average over both, in hundredths of a figure's height. 0
/// for one figure twice. A limb held out counts by how far out it is,
/// and an outline a cell off counts little.
pub(crate) fn unlike(a: &[f32], b: &[f32]) -> f64 {
    let (to_a, to_b) = (reach_of(a), reach_of(b));
    let (mut sum, mut n) = (0f64, 0f64);
    for k in 0..a.len().min(b.len()) {
        for (mine, to) in [(a[k], to_b[k]), (b[k], to_a[k])] {
            if mine >= 0.5 {
                // One with no figure is as far as the frame is wide.
                sum += f64::from(to.min(PLACED as f32));
                n += 1.0;
            }
        }
    }
    sum / n.max(1.0) * 100.0 / PLACED as f64
}

/// How far two small copies are apart: the mean change, in grey levels.
pub(crate) fn apart(a: &[f32], b: &[f32]) -> f64 {
    let sum: f32 = a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum();
    f64::from(sum) / a.len().max(1) as f64
}

/// A video's frames as they are measured.
pub(crate) fn frames(file: &Path) -> Result<Series> {
    series(file, &probe(file)?, RATE)
}

/// Every frame of a video, small and grey: what a cut is chosen from
/// frame by frame.
pub(crate) fn every_frame(file: &Path) -> Result<Series> {
    series(file, &probe(file)?, f64::INFINITY)
}

/// A video's seam as a loop of the whole of it ([`Series::seam`]).
pub(crate) fn seam(file: &Path) -> Result<Option<f64>> {
    Ok(frames(file)?.seam())
}

fn times(frames: &[usize], rate: f64) -> String {
    frames
        .iter()
        .map(|c| format!("{:.2} s", *c as f64 / rate))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What ffprobe says of a video.
pub(crate) struct Probe {
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub audio: bool,
}

fn need(e: &std::io::Error, tool: &str) -> anyhow::Error {
    anyhow!("{tool} can't be run ({e}): a move is measured with ffmpeg and ffprobe. Install ffmpeg")
}

pub(crate) fn probe(file: &Path) -> Result<Probe> {
    let o = Command::new("ffprobe")
        .args(["-v", "error", "-of", "json", "-show_entries"])
        .arg("format=duration:stream=codec_type,width,height,avg_frame_rate:stream_side_data=rotation")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| need(&e, "ffprobe"))?;
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_default();
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let kind = |k: &str| streams.iter().find(|s| s["codec_type"] == k);
    let video = kind("video").ok_or_else(|| {
        anyhow!(
            "{}: ffprobe finds no video in it. {}",
            file.display(),
            String::from_utf8_lossy(&o.stderr).trim()
        )
    })?;
    let fps = video["avg_frame_rate"]
        .as_str()
        .and_then(crate::theme_clip::rate)
        .ok_or_else(|| anyhow!("{}: its video has no frame rate", file.display()))?;
    let side = |k: &str| video[k].as_u64().unwrap_or(0) as u32;
    // A phone's upright video is stored on its side with a turn.
    let turned = video["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["rotation"].as_i64())
        .any(|r| r.rem_euclid(180) == 90);
    let (width, height) = if turned {
        (side("height"), side("width"))
    } else {
        (side("width"), side("height"))
    };
    if width == 0 || height == 0 {
        bail!("{}: its video has no size", file.display());
    }
    Ok(Probe {
        seconds: v["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0),
        width,
        height,
        fps,
        audio: kind("audio").is_some(),
    })
}

/// The video's frames, small and grey, each measured as it comes, `most`
/// a second at most.
fn series(file: &Path, p: &Probe, most: f64) -> Result<Series> {
    let long = f64::from(p.width.max(p.height));
    let even = |s: u32| ((f64::from(s) * f64::from(SIDE) / long / 2.0).round() as usize * 2).max(2);
    let (w, h) = (even(p.width), even(p.height));
    let rate = p.fps.min(most);
    let mut filter = format!("scale={w}:{h}:flags=area,format=gray");
    if p.fps > most {
        filter = format!("fps={most},{filter}");
    }
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-map", "0:v:0", "-vf", &filter])
        .args(["-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| need(&e, "ffmpeg"))?;
    let mut err = child.stderr.take().context("ffmpeg's errors")?;
    let said = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let mut out = child.stdout.take().context("ffmpeg's frames")?;
    let mut s = Series {
        rate,
        ..Series::default()
    };
    let (mut frame, mut before) = (vec![0u8; w * h], Vec::new());
    while out.read_exact(&mut frame).is_ok() {
        s.push(&frame, (!before.is_empty()).then_some(&before[..]), w, h);
        std::mem::swap(&mut frame, &mut before);
        frame.resize(w * h, 0);
    }
    let status = child.wait()?;
    let said = said.join().unwrap_or_default();
    if !status.success() || s.whole.is_empty() {
        bail!("ffmpeg can't decode {}: {}", file.display(), said.trim());
    }
    Ok(s)
}

/// A song's onsets, tempo and beats, and its length in seconds.
pub(crate) fn song(file: &Path) -> Result<(Beats, f64)> {
    let pcm = pcm(file)?;
    let length = pcm.len() as f64 / f64::from(PCM_RATE);
    Ok((beats(&pcm, PCM_RATE), length))
}

/// The sound as mono samples, [`PCM_RATE`] a second.
fn pcm(file: &Path) -> Result<Vec<i16>> {
    let o = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-vn", "-map", "0:a:0", "-ac", "1"])
        .args(["-ar", &PCM_RATE.to_string(), "-f", "s16le", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| need(&e, "ffmpeg"))?;
    if !o.status.success() {
        bail!(
            "ffmpeg can't decode the sound of {}: {}",
            file.display(),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(o.stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect())
}

/// Onsets, a tempo and its beats from mono samples: how much louder each
/// 10 ms is than the one before, its peaks, the lag at which that curve
/// most repeats (50 to 200 beats a minute, those near 120 preferred), and
/// the grid at that tempo that lands on the most of it. An estimate.
pub(crate) fn beats(pcm: &[i16], rate: u32) -> Beats {
    let hop = (rate / 100).max(1) as usize;
    let at = |i: usize| i as f64 * hop as f64 / f64::from(rate);
    let loud: Vec<f64> = pcm
        .chunks(hop)
        .map(|c| {
            let e: f64 = c.iter().map(|s| (f64::from(*s) / 32768.0).powi(2)).sum();
            (e / c.len() as f64 + 1e-6).ln()
        })
        .collect();
    let mut rise = vec![0.0; loud.len()];
    for i in 1..loud.len() {
        rise[i] = (loud[i] - loud[i - 1]).max(0.0);
    }
    let m = mean(&rise);
    let sd = mean(&rise.iter().map(|r| (r - m).powi(2)).collect::<Vec<_>>()).sqrt();
    if sd < 1e-6 {
        return Beats::default();
    }
    // A peak well over the usual rise, the larger of two within 80 ms.
    let mut onsets: Vec<usize> = Vec::new();
    for i in 1..rise.len().saturating_sub(1) {
        if rise[i] < m + sd || rise[i] <= rise[i - 1] || rise[i] < rise[i + 1] {
            continue;
        }
        match onsets.last().copied() {
            Some(l) if at(i) - at(l) < 0.08 => {
                if rise[i] > rise[l] {
                    *onsets.last_mut().expect("one") = i;
                }
            }
            _ => onsets.push(i),
        }
    }
    let lag_of = |bpm: f64| 60.0 / bpm * f64::from(rate) / hop as f64;
    let (lo, hi) = (lag_of(200.0).floor() as usize, lag_of(50.0).ceil() as usize);
    let again = |lag: usize| {
        let n = rise.len() - lag;
        (0..n).map(|i| rise[i] * rise[i + lag]).sum::<f64>() / n as f64
    };
    let mut out = Beats {
        tempo: None,
        beats: Vec::new(),
        onsets: onsets.iter().map(|i| round2(at(*i))).collect(),
    };
    // Under two of the slowest beats there is no pulse to find.
    if rise.len() < 2 * hi + 2 || onsets.len() < 3 {
        return out;
    }
    let near = |lag: f64| {
        let octaves = (60.0 / (lag * hop as f64 / f64::from(rate)) / 120.0).log2();
        (-0.5 * octaves * octaves).exp()
    };
    let Some(lag) = (lo.max(1)..=hi)
        .max_by(|a, b| (again(*a) * near(*a as f64)).total_cmp(&(again(*b) * near(*b as f64))))
    else {
        return out;
    };
    // The peak between the steps, by the curve through its neighbours.
    let (a, b, c) = (again(lag - 1), again(lag), again(lag + 1));
    let bend = a - 2.0 * b + c;
    let lag = lag as f64
        + if bend < 0.0 {
            (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
        } else {
            0.0
        };
    out.tempo = Some(round2(60.0 / (lag * hop as f64 / f64::from(rate))));
    let hit = |i: f64| {
        let i = i.round() as usize;
        (i.saturating_sub(1)..=i + 1)
            .filter_map(|k| rise.get(k))
            .fold(0.0, |m: f64, r| m.max(*r))
    };
    let on = |phase: usize| {
        let mut t = phase as f64;
        let mut sum = 0.0;
        while t < rise.len() as f64 {
            sum += hit(t);
            t += lag;
        }
        sum
    };
    let phase = (0..lag.ceil() as usize)
        .max_by(|a, b| on(*a).total_cmp(&on(*b)))
        .unwrap_or(0);
    let mut t = phase as f64;
    while t < rise.len() as f64 {
        out.beats.push(round2(t * hop as f64 / f64::from(rate)));
        t += lag;
    }
    out
}

/// A video's measures, and what each measured frame gave.
pub(crate) fn measure(file: &Path) -> Result<(Measures, Series)> {
    if !file.is_file() {
        bail!("{} is not there", file.display());
    }
    let p = probe(file)?;
    let s = series(file, &p, RATE)?;
    let cuts = s.cuts();
    let calm: Vec<f64> = (1..s.border.len())
        .filter(|i| !cuts.contains(i))
        .map(|i| s.border[i])
        .collect();
    let border = median(&calm);
    let sharp = median(&s.sharp);
    let soft = s.sharp.iter().filter(|x| **x < SOFT * sharp).count();
    let step = 0.5;
    let per = ((step * s.rate).round() as usize).max(1);
    let moving = &s.middle[1.min(s.middle.len())..];
    let peak = (1..s.middle.len())
        .max_by(|a, b| s.middle[*a].total_cmp(&s.middle[*b]))
        .unwrap_or(0);
    let seconds = if p.seconds > 0.0 {
        p.seconds
    } else {
        s.whole.len() as f64 / s.rate
    };
    let m = Measures {
        seconds: round2(seconds),
        width: p.width,
        height: p.height,
        fps: round2(p.fps),
        audio: p.audio,
        cuts: cuts.iter().map(|c| round2(*c as f64 / s.rate)).collect(),
        camera: Camera {
            border: round2(border),
            steady: border < STEADY,
        },
        blur: Blur {
            median: round2(sharp),
            soft_share: round2(soft as f64 / s.sharp.len() as f64),
        },
        motion: Motion {
            mean: round2(mean(moving)),
            peak: round2(s.middle.get(peak).copied().unwrap_or(0.0)),
            peak_at: round2(peak as f64 / s.rate),
            step,
            by_step: s.middle.chunks(per).map(|c| round2(mean(c))).collect(),
        },
        // A camera that moves makes the whole frame move.
        performer: (border < STEADY)
            .then(|| s.performer([p.width, p.height]))
            .flatten(),
        beats: if p.audio {
            Some(beats(&pcm(file)?, PCM_RATE))
        } else {
            None
        },
    };
    Ok((m, s))
}

#[cfg(test)]
mod trails {
    use super::Series;

    #[test]
    fn a_video_two_frames_behind_its_driver_is_said_to_trail_it_by_two() {
        // A two second move at 24 a second that moves in bursts, and a
        // video of two turns of it, two frames late.
        let burst = |k: usize| {
            if k % 12 < 3 {
                5.0
            } else {
                0.5 + (k % 7) as f64 * 0.1
            }
        };
        let driver = Series {
            rate: 24.0,
            whole: (0..=48).map(burst).collect(),
            ..Series::default()
        };
        let made = |late: usize| Series {
            rate: 24.0,
            whole: (0..96).map(|k| burst((k + 48 - late) % 48)).collect(),
            ..Series::default()
        };
        assert_eq!(made(2).trails(&driver, 2.0, 0.75), Some(2));
        assert_eq!(made(0).trails(&driver, 2.0, 0.75), None);
        // Played once (GitHub issue 451): the driver is as long as the
        // video, the whole of it one turn, and the video three frames late.
        let once = Series {
            rate: 24.0,
            whole: (0..96).map(burst).collect(),
            ..Series::default()
        };
        let made = Series {
            rate: 24.0,
            whole: (0..96)
                .map(|k| if k < 3 { 0.0 } else { burst(k - 3) })
                .collect(),
            ..Series::default()
        };
        assert_eq!(made.trails(&once, 4.0, 0.75), Some(3));
    }
}
