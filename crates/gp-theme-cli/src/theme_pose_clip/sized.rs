//! A clip on a backdrop of its own, sized by its figure (GitHub issue
//! 379; docs/moves.md, "The figure's size"). Its frames keep the backdrop
//! behind the figure, so nothing is keyed away, and a video model draws
//! the figure as large as it likes: a third of the frame in one take and
//! three quarters in the next. So the figure is found in the frames
//! ([`find`]), and one transform for the whole clip draws it as tall as
//! the still, its feet on the still's foot line and its middle on the
//! still's ([`Fit`]). Every picture is then the one box of the frame
//! that holds the figure through the clip.

use std::path::Path;

use gp_theme::pix::Rgba;

use super::Pictured;
use crate::moves::measure;
use crate::theme_clip::Placing;

/// How far a cell is from the backdrop picture's, on its farthest
/// channel, to be the figure's.
const DIFFERS: f32 = 32.0;
/// How far a cell's grey ranges over the clip to be one that moves, and
/// in times the usual cell's range: a move's own measure of its
/// performer (docs/moves.md, "The measures").
const MOVES: f32 = 24.0;
const MOVES_TIMES: f32 = 3.0;
/// The long side of the grid the figure is looked for on, in cells.
const GRID: u32 = 320;
/// The margin round the figure's box, in its standing height.
const MARGIN: f64 = 0.08;
/// Past this many times its size an enlarged picture is seen to be soft.
pub(super) const SOFT: f64 = 1.5;

/// The figure of a clip on a backdrop, in its frames' pixels: what one
/// transform for the whole clip is worked out from.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fit {
    /// The box that holds the figure in every frame, with a margin,
    /// `[x0, y0, x1, y1)`.
    pub crop: [u32; 4],
    /// How tall the figure stands.
    pub height: u32,
    /// The middle of the figure, across, and the row its feet stand on.
    pub foot: [f64; 2],
}

impl Fit {
    /// As a candidate's settings keep it, so the video cut again gives
    /// the same pictures.
    pub fn kept(&self) -> String {
        let [x0, y0, x1, y1] = self.crop;
        format!(
            "{},{},{},{x0},{y0},{x1},{y1}",
            self.height, self.foot[0], self.foot[1]
        )
    }

    /// [`Fit::kept`] read back.
    pub fn read(kept: &str) -> Option<Self> {
        let n: Vec<&str> = kept.split(',').collect();
        let [h, fx, fy, x0, y0, x1, y1] = n[..] else {
            return None;
        };
        let u = |s: &str| s.parse::<u32>().ok();
        Some(Self {
            crop: [u(x0)?, u(y0)?, u(x1)?, u(y1)?],
            height: u(h).filter(|h| *h > 0)?,
            foot: [fx.parse().ok()?, fy.parse().ok()?],
        })
    }
}

/// What a cut is told of a clip on a backdrop.
pub(super) struct Whole<'a> {
    /// The backdrop's picture, when one was sent, and the theme's source,
    /// where it is kept.
    pub picture: Option<&'a Pictured>,
    pub src: &'a Path,
    /// The figure an earlier cut of this video found.
    pub kept: Option<Fit>,
}

/// The figure as it was found, and how, in words.
pub(super) struct Found {
    pub fit: Option<Fit>,
    pub said: String,
}

/// The frames small: `k` pixels a cell, each cell its pixels' mean.
struct Grid {
    w: usize,
    h: usize,
    k: u32,
}

impl Grid {
    fn of(img: &Rgba) -> Self {
        let k = (img.width.max(img.height) / GRID).max(1);
        Self {
            w: img.width.div_ceil(k) as usize,
            h: img.height.div_ceil(k) as usize,
            k,
        }
    }

    fn cells(&self, img: &Rgba) -> Vec<[f32; 3]> {
        let mut sum = vec![[0u32; 4]; self.w * self.h];
        for y in 0..img.height {
            for x in 0..img.width {
                let c = img.get(x, y);
                let s = &mut sum[(y / self.k) as usize * self.w + (x / self.k) as usize];
                for e in 0..3 {
                    s[e] += u32::from(c[e]);
                }
                s[3] += 1;
            }
        }
        sum.iter()
            .map(|s| [0, 1, 2].map(|e| s[e] as f32 / s[3].max(1) as f32))
            .collect()
    }

    /// A box of cells in the frame's pixels.
    fn pixels(&self, b: [usize; 4], size: [u32; 2]) -> [u32; 4] {
        let to = |v: usize, side: u32| (v as u32 * self.k).min(side);
        [
            to(b[0], size[0]),
            to(b[1], size[1]),
            to(b[2], size[0]),
            to(b[3], size[1]),
        ]
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The figure's box in each frame: the cells that differ from the
/// backdrop picture's, the largest region of them that hangs together.
/// None for a frame where no region does or half the frame differs.
fn against(g: &Grid, frames: &[Vec<[f32; 3]>], picture: &[[f32; 3]]) -> Vec<Option<[usize; 4]>> {
    let reach = (g.w.max(g.h) / 160).max(1);
    frames
        .iter()
        .map(|f| {
            let on: Vec<bool> = (f.iter().zip(picture))
                .map(|(a, b)| (0..3).any(|e| (a[e] - b[e]).abs() >= DIFFERS))
                .collect();
            let all = on.iter().filter(|o| **o).count();
            let (n, b) = measure::largest(&on, g.w, g.h, reach)?;
            (n * 400 >= g.w * g.h && all * 2 <= g.w * g.h).then_some(b)
        })
        .collect()
}

/// The box of what moves over the clip: the cells whose grey ranges
/// most, the largest region of them that hangs together.
fn moving(g: &Grid, frames: &[Vec<[f32; 3]>]) -> Option<[usize; 4]> {
    let grey = |c: &[f32; 3]| (c[0] + c[1] + c[2]) / 3.0;
    let range: Vec<f32> = (0..g.w * g.h)
        .map(|k| {
            let v = frames.iter().map(|f| grey(&f[k]));
            v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min)
        })
        .collect();
    let usual = median(range.iter().map(|r| f64::from(*r)).collect()) as f32;
    let over = MOVES.max(MOVES_TIMES * usual);
    let on: Vec<bool> = range.iter().map(|r| *r >= over).collect();
    let (n, b) = measure::largest(&on, g.w, g.h, (g.w.max(g.h) / 80).max(1))?;
    let whole = (b[2] - b[0]) * 20 >= g.w * 19 && (b[3] - b[1]) * 20 >= g.h * 19;
    (n * 200 >= g.w * g.h && !whole).then_some(b)
}

/// The backdrop's picture at the frames' size, or why it can't be held
/// against them.
fn picture_of(p: &Pictured, src: &Path, size: [u32; 2]) -> Result<Rgba, String> {
    let file = Path::new(&p.file);
    let at = if file.is_relative() {
        src.join(file)
    } else {
        file.to_owned()
    };
    let img = Rgba::load(&at).map_err(|e| format!("it can't be read ({e})"))?;
    Ok(if [img.width, img.height] == size {
        img
    } else {
        crate::theme_fit::area_scale(&img, size[0], size[1])
    })
}

/// Finds the figure of a clip's `frames`: what differs from the backdrop
/// picture in each, else what moves over the clip. How tall it stands is
/// the median of the frames' heights and its foot line the median of
/// their lowest rows, so a jump or a raised arm changes neither; its
/// middle is the mean of theirs. With no picture to tell each frame's
/// figure by, the one box of what moves gives all three.
pub(super) fn find(frames: &[Rgba], w: &Whole) -> Found {
    let size = [frames[0].width, frames[0].height];
    if let Some(fit) = &w.kept {
        return Found {
            fit: Some(fit.clone()),
            said: format!(
                "figure: as the clip's earlier cut of this video found it, {} of the video's {} pixels tall, its feet on row {:.0}",
                fit.height, size[1], fit.foot[1]
            ),
        };
    }
    let g = Grid::of(&frames[0]);
    let cells: Vec<Vec<[f32; 3]>> = frames.iter().map(|f| g.cells(f)).collect();
    let margin = |b: [u32; 4], h: u32| {
        let m = (MARGIN * f64::from(h)).round().max(4.0) as u32;
        [
            b[0].saturating_sub(m),
            b[1].saturating_sub(m),
            (b[2] + m).min(size[0]),
            (b[3] + m).min(size[1]),
        ]
    };
    let mut why = String::new();
    if let Some(p) = w.picture {
        match picture_of(p, w.src, size) {
            Ok(img) => {
                let boxes: Vec<[u32; 4]> = against(&g, &cells, &g.cells(&img))
                    .into_iter()
                    .flatten()
                    .map(|b| g.pixels(b, size))
                    .collect();
                if boxes.len() * 2 > frames.len() {
                    let of = |f: fn(&[u32; 4]) -> f64| boxes.iter().map(f).collect::<Vec<f64>>();
                    let height = median(of(|b| f64::from(b[3] - b[1]))) as u32;
                    let mid = of(|b| f64::from(b[0] + b[2]) / 2.0);
                    let foot = [
                        mid.iter().sum::<f64>() / mid.len() as f64,
                        median(of(|b| f64::from(b[3]))),
                    ];
                    let all = boxes.iter().fold([u32::MAX, u32::MAX, 0, 0], |u, b| {
                        [
                            u[0].min(b[0]),
                            u[1].min(b[1]),
                            u[2].max(b[2]),
                            u[3].max(b[3]),
                        ]
                    });
                    return Found {
                        fit: Some(Fit {
                            crop: margin(all, height),
                            height,
                            foot,
                        }),
                        said: format!(
                            "figure: what differs from the backdrop picture {} in each frame; it stands {height} of the video's {} pixels tall, the median of {} frames, its feet on row {:.0} and its middle at column {:.0}",
                            p.file,
                            size[1],
                            boxes.len(),
                            foot[1],
                            foot[0]
                        ),
                    };
                }
                why = format!(
                    "; the video's setting is not the backdrop picture {} closely enough to tell the figure by",
                    p.file
                );
            }
            Err(e) => why = format!("; the backdrop picture {}: {e}", p.file),
        }
    }
    match moving(&g, &cells).map(|b| g.pixels(b, size)) {
        Some(b) => {
            let height = b[3] - b[1];
            let foot = [f64::from(b[0] + b[2]) / 2.0, f64::from(b[3])];
            Found {
                fit: Some(Fit {
                    crop: margin(b, height),
                    height,
                    foot,
                }),
                said: format!(
                    "figure: what moves over the clip, one box for all its frames, {height} of the video's {} pixels tall, its feet on row {:.0} and its middle at column {:.0}{why}. A part that keeps still is not in it: a backdrop picture tells the figure in each frame",
                    size[1], foot[1], foot[0]
                ),
            }
        }
        None => Found {
            fit: None,
            said: format!(
                "figure: none found, since no one region of the video moves or all of it does{why}; so each frame is kept whole and drawn as tall as the still, whatever size the figure is in it (--height N for another size)"
            ),
        },
    }
}

/// What the transform does, in words: the figure's share of the video,
/// how far its pictures are enlarged, and the box they are cut to.
pub(super) fn said(fit: &Fit, p: &Placing, video: [u32; 2], said_height: bool) -> Vec<String> {
    let share = f64::from(fit.height) / f64::from(video[1]) * 100.0;
    let times = 1.0 / p.scale;
    let [x0, y0, x1, y1] = fit.crop;
    vec![
        format!(
            "transform: one for every picture: the figure's {} pixels of the video are {:.0} of the theme's, {}; its feet stand on the still's foot line and its middle on the still's",
            fit.height,
            f64::from(fit.height) * times,
            if said_height {
                "--height"
            } else {
                "as tall as the still's figure (--height N for another size)"
            }
        ),
        format!(
            "the figure is {share:.0}% of the video's height: its pictures are {}",
            if times > SOFT {
                format!(
                    "enlarged {times:.1} times, so they are softer than the video. Over {SOFT} it shows: a take where the figure is larger, a larger --ratio or a smaller --height costs less"
                )
            } else if times > 1.0 {
                format!("enlarged {times:.1} times")
            } else {
                format!("the video's made smaller, {times:.2} times its size, and lose nothing")
            }
        ),
        format!(
            "crop: every picture is the box {x0},{y0} to {x1},{y1} of the video's {} by {}, which holds the figure in every frame and a margin, {} by {} game pixels (--whole-frame keeps each frame whole)",
            video[0], video[1], p.size[0], p.size[1]
        ),
    ]
}

/// One frame drawn by the clip's placing, the backdrop with it. A
/// picture larger than its part of the frame is drawn between the
/// frame's pixels, not each one doubled. A lifted frame's clear pixels
/// lend no colour to those beside them: each is weighted by how opaque
/// it is.
pub(super) fn draw(frame: &Rgba, p: &Placing) -> Rgba {
    if p.scale >= 1.0 {
        return crate::theme_clip::draw(frame, p);
    }
    let s = i64::from(p.pixels);
    let mut out = Rgba::new((p.size[0] * s) as u32, (p.size[1] * s) as u32);
    // The middle of a picture's pixel, in the frame's pixels.
    let from = |k: usize, v: u32| {
        p.foot[k] + ((p.at[k] * s) as f64 + f64::from(v) + 0.5 - p.foot_at[k]) * p.scale - 0.5
    };
    let (w, h) = (frame.width - 1, frame.height - 1);
    for y in 0..out.height {
        let fy = from(1, y).clamp(0.0, f64::from(h));
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        for x in 0..out.width {
            let fx = from(0, x).clamp(0.0, f64::from(w));
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            let at = |dx: u32, dy: u32| frame.get((x0 + dx).min(w), (y0 + dy).min(h));
            let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
            let near = [
                (a, (1.0 - tx) * (1.0 - ty)),
                (b, tx * (1.0 - ty)),
                (c, (1.0 - tx) * ty),
                (d, tx * ty),
            ];
            let alpha: f64 = near.iter().map(|(p, k)| f64::from(p[3]) * k).sum();
            if alpha < 0.5 {
                continue;
            }
            let mix = |e: usize| {
                let v: f64 = (near.iter())
                    .map(|(p, k)| f64::from(p[e]) * f64::from(p[3]) * k)
                    .sum();
                (v / alpha).round() as u8
            };
            out.set(x, y, [mix(0), mix(1), mix(2), alpha.round() as u8]);
        }
    }
    out
}
