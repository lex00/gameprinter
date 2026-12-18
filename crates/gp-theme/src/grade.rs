//! Graded checks of a model-made candidate (GitHub issue 123): what an
//! outline's overlap hides. The owner's rule (2026-12-02): an exact recipe
//! is always accepted, a model-made picture only on graded checks, and
//! never as a look anchor. Each check is a number and a threshold, and the
//! thresholds are set from the person's verdicts ([`fit`]).
//!
//! - Pixel size ([`pixel_size`]): the candidate's block size as a share of
//!   its figure's height, against the approved picture's (and the theme's
//!   pixel, when its scale is known). A result drawn in coarser pixels
//!   than the approved one is named, where the outline rated it better.
//! - Added parts ([`added_parts`]): the candidate's solid pixels outside
//!   both the approved picture's and the original's silhouettes (each
//!   grown a little, so a line drawn a pixel wider is not one), as
//!   connected parts. A new object in a hand is a part of its own, where
//!   an overall overlap hides it.
//! - Palette ([`palette_distance`]): how far the candidate's colours are
//!   from the approved picture's, on average.
//!
//! All of it is pixels in, numbers out: no file, no call.

use crate::pix::Rgba;

/// How far a pixel's colour is from the backdrop's (the sum of the three
/// channels' differences) before it is the figure's.
pub const KEY_DISTANCE: u32 = 90;

/// A picture's solid pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub on: Vec<bool>,
}

impl Mask {
    pub fn new(width: u32, height: u32) -> Self {
        Mask {
            width,
            height,
            on: vec![false; (width * height) as usize],
        }
    }

    pub fn get(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height && self.on[(y * self.width + x) as usize]
    }

    pub fn set(&mut self, x: u32, y: u32, v: bool) {
        if x < self.width && y < self.height {
            self.on[(y * self.width + x) as usize] = v;
        }
    }

    /// How many pixels are on.
    pub fn count(&self) -> usize {
        self.on.iter().filter(|b| **b).count()
    }

    /// The box of the pixels on, `[x, y, w, h]`; None for none.
    pub fn bbox(&self) -> Option<[u32; 4]> {
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.get(x, y) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x0 != u32::MAX).then(|| [x0, y0, x1 - x0 + 1, y1 - y0 + 1])
    }

    /// The mask at another size, each pixel the nearest one's.
    pub fn scaled(&self, width: u32, height: u32) -> Mask {
        let mut out = Mask::new(width, height);
        if self.width == 0 || self.height == 0 {
            return out;
        }
        for y in 0..height {
            let sy = (u64::from(y) * u64::from(self.height) / u64::from(height.max(1))) as u32;
            for x in 0..width {
                let sx = (u64::from(x) * u64::from(self.width) / u64::from(width.max(1))) as u32;
                out.set(x, y, self.get(sx, sy));
            }
        }
        out
    }

    /// The mask grown by `r` pixels every way (a square).
    pub fn grown(&self, r: u32) -> Mask {
        if r == 0 {
            return self.clone();
        }
        let (w, h) = (self.width, self.height);
        let mut across = Mask::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (x.saturating_sub(r), (x + r).min(w.saturating_sub(1)));
                across.set(x, y, (a..=b).any(|xx| self.get(xx, y)));
            }
        }
        let mut out = Mask::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (y.saturating_sub(r), (y + r).min(h.saturating_sub(1)));
                out.set(x, y, (a..=b).any(|yy| across.get(x, yy)));
            }
        }
        out
    }
}

/// The backdrop of a picture: transparent, or the colour of its top left
/// corner when that is opaque (a model's flat key).
fn backdrop(img: &Rgba) -> Option<[u8; 3]> {
    let c = img.get(0, 0);
    (c[3] >= 128).then(|| [c[0], c[1], c[2]])
}

fn distance(a: [u8; 4], b: [u8; 3]) -> u32 {
    (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum::<u32>()
}

/// A picture's solid pixels: opaque, and [`KEY_DISTANCE`] or more from
/// its backdrop.
pub fn solid(img: &Rgba) -> Mask {
    let key = backdrop(img);
    let mut m = Mask::new(img.width, img.height);
    for (i, p) in img.pixels.iter().enumerate() {
        m.on[i] = p[3] >= 128 && key.is_none_or(|k| distance(*p, k) >= KEY_DISTANCE);
    }
    m
}

/// A picture's pixel size: the side of the blocks it is drawn in, found
/// from where its colour edges fall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelSize {
    /// The block's side in the picture's pixels: 1 for a picture with no
    /// grid.
    pub block: u32,
    /// How strongly the edges keep to that grid: the edge strength on the
    /// grid's lines over the mean (1 for none).
    pub strength: f64,
    /// The block as a share of the figure's height.
    pub share: f64,
}

/// The strength over which a grid is one.
pub const GRID_STRENGTH: f64 = 1.6;

/// The largest block looked for.
const MAX_BLOCK: usize = 32;

/// The edge strength between neighbours along one axis, summed across the
/// other, where both pixels are solid.
fn edge_profile(img: &Rgba, m: &Mask, across: bool) -> Vec<f64> {
    let (n, k) = if across {
        (img.width, img.height)
    } else {
        (img.height, img.width)
    };
    let mut p = vec![0.0; n.saturating_sub(1) as usize];
    for (i, slot) in p.iter_mut().enumerate() {
        let i = i as u32;
        let mut s = 0u64;
        for j in 0..k {
            let (a, b) = if across {
                ((i, j), (i + 1, j))
            } else {
                ((j, i), (j, i + 1))
            };
            if m.get(a.0, a.1) && m.get(b.0, b.1) {
                let (pa, pb) = (img.get(a.0, a.1), img.get(b.0, b.1));
                s += u64::from(distance(pa, [pb[0], pb[1], pb[2]]));
            }
        }
        *slot = s as f64;
    }
    p
}

/// The block and strength of one axis's profile.
fn grid_of(p: &[f64]) -> (u32, f64) {
    let mean = p.iter().sum::<f64>() / p.len().max(1) as f64;
    if mean <= 0.0 {
        return (1, 1.0);
    }
    let score = |b: usize| -> f64 {
        (0..b)
            .map(|ph| {
                let v: Vec<f64> = p.iter().skip(ph).step_by(b).copied().collect();
                v.iter().sum::<f64>() / v.len().max(1) as f64
            })
            .fold(0.0, f64::max)
            / mean
    };
    let scores: Vec<(usize, f64)> = (2..=MAX_BLOCK.min(p.len() / 4).max(2))
        .map(|b| (b, score(b)))
        .collect();
    let best = scores.iter().map(|(_, s)| *s).fold(0.0, f64::max);
    if best < GRID_STRENGTH {
        return (1, best.max(1.0));
    }
    // A grid of side b also scores at 2b, 3b: the smallest near the best.
    scores
        .iter()
        .find(|(_, s)| *s >= best * 0.9)
        .map_or((1, 1.0), |(b, s)| (*b as u32, *s))
}

/// A picture's [`PixelSize`]: the grid its edges keep to across and down,
/// the larger of the two.
pub fn pixel_size(img: &Rgba) -> PixelSize {
    let m = solid(img);
    let (bx, sx) = grid_of(&edge_profile(img, &m, true));
    let (by, sy) = grid_of(&edge_profile(img, &m, false));
    let (block, strength) = if (bx, sx) >= (by, sy) {
        (bx, sx)
    } else {
        (by, sy)
    };
    let fig = m.bbox().map_or(img.height, |b| b[3]).max(1);
    PixelSize {
        block,
        strength,
        share: f64::from(block) / f64::from(fig),
    }
}

/// One connected part of a mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub area: usize,
    /// `[x, y, w, h]`.
    pub bbox: [u32; 4],
}

/// The 4-connected parts of a mask, largest first.
pub fn parts(m: &Mask) -> Vec<Part> {
    let mut seen = vec![false; m.on.len()];
    let mut out = Vec::new();
    for start in 0..m.on.len() {
        if !m.on[start] || seen[start] {
            continue;
        }
        let mut stack = vec![start];
        seen[start] = true;
        let (mut area, mut x0, mut y0, mut x1, mut y1) = (0, u32::MAX, u32::MAX, 0, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i as u32 % m.width, i as u32 / m.width);
            area += 1;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            let mut go = |nx: u32, ny: u32| {
                let j = (ny * m.width + nx) as usize;
                if m.on[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                go(x - 1, y);
            }
            if x + 1 < m.width {
                go(x + 1, y);
            }
            if y > 0 {
                go(x, y - 1);
            }
            if y + 1 < m.height {
                go(x, y + 1);
            }
        }
        out.push(Part {
            area,
            bbox: [x0, y0, x1 - x0 + 1, y1 - y0 + 1],
        });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.area));
    out
}

/// What the candidate has outside the approved picture and the original.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    /// The parts outside, largest first.
    pub parts: Vec<Part>,
    /// The largest part's area as a share of the candidate's figure.
    pub largest: f64,
    /// All solid pixels outside as a share of the candidate's figure.
    pub outside: f64,
}

/// How much the silhouettes are grown before a pixel is outside them: a
/// share of the figure's height.
pub const GROW_SHARE: f64 = 0.02;

/// The candidate's solid pixels outside the approved picture's silhouette
/// and the original's (each scaled to the candidate's size and grown by
/// [`GROW_SHARE`] of the figure's height), as parts.
pub fn added_parts(candidate: &Rgba, approved: &Rgba, original: Option<&Rgba>) -> Added {
    let c = solid(candidate);
    let (w, h) = (c.width, c.height);
    let fig = c.bbox().map_or(h, |b| b[3]);
    let r = ((f64::from(fig) * GROW_SHARE).round() as u32).max(1);
    let a = solid(approved).scaled(w, h).grown(r);
    let o = original.map(|o| solid(o).scaled(w, h).grown(r));
    let mut out = Mask::new(w, h);
    for (i, slot) in out.on.iter_mut().enumerate() {
        *slot = c.on[i] && !a.on[i] && o.as_ref().is_none_or(|o| !o.on[i]);
    }
    let total = c.count().max(1) as f64;
    let ps = parts(&out);
    Added {
        largest: ps.first().map_or(0.0, |p| p.area as f64 / total),
        outside: out.count() as f64 / total,
        parts: ps,
    }
}

/// The mean distance of the candidate's solid colours from the nearest
/// colour of the approved picture's (each picture's colours taken to 4
/// bits a channel), as a share of the largest (765).
pub fn palette_distance(candidate: &Rgba, approved: &Rgba) -> f64 {
    let colours = |img: &Rgba| -> std::collections::BTreeMap<[u8; 3], usize> {
        let m = solid(img);
        let mut out = std::collections::BTreeMap::new();
        for (i, p) in img.pixels.iter().enumerate() {
            if m.on[i] {
                *out.entry([p[0] >> 4, p[1] >> 4, p[2] >> 4]).or_insert(0) += 1;
            }
        }
        out
    };
    let (c, a) = (colours(candidate), colours(approved));
    if c.is_empty() || a.is_empty() {
        return 0.0;
    }
    let (mut sum, mut n) = (0.0, 0usize);
    for (k, count) in &c {
        let d = a
            .keys()
            .map(|q| (0..3).map(|i| u32::from(k[i].abs_diff(q[i]))).sum::<u32>())
            .min()
            .unwrap_or(0);
        sum += f64::from(d * 16) * *count as f64;
        n += count;
    }
    sum / n.max(1) as f64 / 765.0
}

/// The thresholds a candidate is refused over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    /// The candidate's block share over the approved picture's (and the
    /// theme's pixel's) by more than this: coarser.
    pub coarser: f64,
    /// The largest added part's share of the figure over this: an added
    /// object.
    pub added: f64,
    /// The palette distance over this: other colours.
    pub palette: f64,
}

impl Default for Thresholds {
    /// The thresholds before any verdict sets them (GitHub issue 123's two
    /// refused pictures are over them; [`fit`] moves them).
    fn default() -> Self {
        Thresholds {
            coarser: 2.0,
            added: 0.01,
            palette: 0.08,
        }
    }
}

/// The names of the checks, as a verdict's judge writes them
/// (`check:NAME`).
pub const CHECKS: [&str; 3] = ["pixel-size", "added-part", "palette"];

/// A candidate's grade: each check's number and what it refuses.
#[derive(Debug, Clone, PartialEq)]
pub struct Grade {
    pub candidate: PixelSize,
    pub approved: PixelSize,
    /// The theme's pixel as a share of the figure, when its scale is known.
    pub theme_share: Option<f64>,
    /// The candidate's block share over the larger of the approved
    /// picture's and the theme's pixel's.
    pub coarser: f64,
    pub added: Added,
    pub palette: f64,
    /// Each check that refuses it, with why.
    pub refused: Vec<(&'static str, String)>,
}

/// The numbers each check refuses on, for a threshold: pixel size's
/// [`Grade::coarser`] (0 when the candidate has no grid), the largest
/// added part's share, the palette distance.
pub fn numbers(g: &Grade) -> [f64; 3] {
    [
        if g.candidate.strength >= GRID_STRENGTH {
            g.coarser
        } else {
            0.0
        },
        g.added.largest,
        g.palette,
    ]
}

/// Grades `candidate` against the approved picture and the original
/// frame. `theme_share` is the theme's pixel as a share of the figure's
/// height, when its pixel scale is known.
pub fn grade(
    candidate: &Rgba,
    approved: &Rgba,
    original: Option<&Rgba>,
    theme_share: Option<f64>,
    t: &Thresholds,
) -> Grade {
    let cs = pixel_size(candidate);
    let aps = pixel_size(approved);
    let base = aps.share.max(theme_share.unwrap_or(0.0)).max(1e-9);
    let coarser = cs.share / base;
    let added = added_parts(candidate, approved, original);
    let palette = palette_distance(candidate, approved);
    let g = Grade {
        candidate: cs,
        approved: aps,
        theme_share,
        coarser,
        added,
        palette,
        refused: Vec::new(),
    };
    held_to(g, t)
}

/// The grade held to other thresholds: its numbers as they are, its
/// refusals those `t` makes.
pub fn held_to(mut g: Grade, t: &Thresholds) -> Grade {
    g.refused.clear();
    let (cs, coarser, theme_share) = (g.candidate, g.coarser, g.theme_share);
    let [p, a, c] = numbers(&g);
    if p > t.coarser {
        g.refused.push((
            "pixel-size",
            format!(
                "drawn in blocks of {} pixels ({:.4} of the figure), {:.1} times the approved picture's{}",
                cs.block,
                cs.share,
                coarser,
                if theme_share.is_some() {
                    " and the theme's pixel"
                } else {
                    ""
                }
            ),
        ));
    }
    if a > t.added {
        let b = g.added.parts[0].bbox;
        g.refused.push((
            "added-part",
            format!(
                "a part of {:.1}% of the figure outside the approved picture and the original, at {},{} {} by {}",
                a * 100.0,
                b[0],
                b[1],
                b[2],
                b[3]
            ),
        ));
    }
    if c > t.palette {
        g.refused.push((
            "palette",
            format!("its colours are {c:.3} from the approved picture's"),
        ));
    }
    g
}

/// One graded candidate the person judged: its numbers and whether they
/// refused it.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    pub numbers: [f64; 3],
    pub refused: bool,
}

/// A check's threshold set from the verdicts, and how often it agrees
/// with the person.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fitted {
    pub threshold: f64,
    /// Candidates it agrees on (refuses what was refused, passes what was
    /// accepted), of all judged.
    pub agree: usize,
    pub of: usize,
}

/// Each check's threshold from the judged candidates: of the values seen
/// (and the default), the one the check agrees with the person most on,
/// the default where it ties. A check refuses over its threshold.
pub fn fit(judged: &[Judged], default: &Thresholds) -> [Fitted; 3] {
    let defaults = [default.coarser, default.added, default.palette];
    std::array::from_fn(|k| {
        let agree_at = |t: f64| {
            judged
                .iter()
                .filter(|j| (j.numbers[k] > t) == j.refused)
                .count()
        };
        let mut best = Fitted {
            threshold: defaults[k],
            agree: agree_at(defaults[k]),
            of: judged.len(),
        };
        for j in judged {
            let t = j.numbers[k];
            let a = agree_at(t);
            if a > best.agree {
                best = Fitted {
                    threshold: t,
                    agree: a,
                    of: judged.len(),
                };
            }
        }
        best
    })
}

/// The thresholds the person's verdicts set ([`fit`] from the defaults),
/// or None when they judged nothing: then the defaults stand.
pub fn fitted(judged: &[Judged]) -> Option<Thresholds> {
    if judged.is_empty() {
        return None;
    }
    let [p, a, c] = fit(judged, &Thresholds::default());
    Some(Thresholds {
        coarser: p.threshold,
        added: a.threshold,
        palette: c.threshold,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 4] = [255, 0, 255, 255];

    /// A made-up figure on a magenta key: a body (a filled box), with its
    /// colours in smooth steps (no grid), and optionally a stick held out.
    fn figure(w: u32, h: u32, stick: bool, block: u32) -> Rgba {
        let mut img = Rgba::new(w, h);
        img.pixels.fill(KEY);
        let (x0, x1, y0, y1) = (w / 3, 2 * w / 3, h / 6, 5 * h / 6);
        for y in y0..y1 {
            for x in x0..x1 {
                // Smooth, or flat in blocks of `block`.
                let (bx, by) = if block > 1 {
                    (x / block * block, y / block * block)
                } else {
                    (x, y)
                };
                // Each channel a smooth ramp: no edge stronger than another.
                let (r, g) = ((bx.max(x0) - x0) * 2, by.max(y0) - y0);
                img.set(x, y, [r as u8, g as u8, 120, 255]);
            }
        }
        if stick {
            for y in y0 - h / 8..y0 {
                for x in x1..x1 + w / 6 {
                    img.set(x, y, [150, 90, 20, 255]);
                }
            }
        }
        img
    }

    #[test]
    fn a_picture_drawn_in_coarse_blocks_is_named_coarser_than_the_approved_one() {
        let approved = figure(240, 360, false, 1);
        let coarse = figure(240, 360, false, 12);
        let p = pixel_size(&coarse);
        assert_eq!(p.block, 12, "{p:?}");
        assert!(p.strength >= GRID_STRENGTH, "{p:?}");
        assert_eq!(pixel_size(&approved).block, 1);
        let g = grade(&coarse, &approved, None, None, &Thresholds::default());
        assert!(g.refused.iter().any(|(c, _)| *c == "pixel-size"), "{g:?}");
        // The same picture against itself passes.
        let g = grade(&approved, &approved, None, None, &Thresholds::default());
        assert!(g.refused.is_empty(), "{g:?}");
    }

    #[test]
    fn an_object_added_beside_the_figure_is_a_part_of_its_own() {
        let approved = figure(240, 360, false, 1);
        let hook = figure(240, 360, true, 1);
        let a = added_parts(&hook, &approved, None);
        assert_eq!(a.parts.len(), 1, "{a:?}");
        assert!(a.largest > 0.05, "{a:?}");
        let g = grade(&hook, &approved, None, None, &Thresholds::default());
        assert_eq!(g.refused.len(), 1, "{g:?}");
        assert_eq!(g.refused[0].0, "added-part");
        // Held in the original too, it is not added.
        let a = added_parts(&hook, &approved, Some(&hook));
        assert!(a.parts.is_empty(), "{a:?}");
    }

    #[test]
    fn a_line_a_pixel_wider_is_not_an_added_part() {
        let approved = figure(240, 360, false, 1);
        let mut wider = approved.clone();
        // One column more on the right of the body.
        for y in 60..300 {
            wider.set(160, y, [40, 60, 120, 255]);
        }
        assert!(added_parts(&wider, &approved, None).parts.is_empty());
    }

    #[test]
    fn thresholds_are_set_from_the_verdicts_and_report_agreement() {
        let j = |n: [f64; 3], refused| Judged {
            numbers: n,
            refused,
        };
        let judged = [
            j([1.0, 0.0, 0.01], false),
            j([1.2, 0.002, 0.02], false),
            j([12.0, 0.0, 0.01], true),
            j([1.0, 0.04, 0.02], true),
        ];
        let f = fit(&judged, &Thresholds::default());
        // Each check is held to the person on its own: it agrees on a
        // refused candidate only by refusing it. The defaults agree on
        // three of four for pixel size and for the added part, each
        // passing the one refused for the other check's reason, and no
        // value seen does better, so each keeps its default.
        assert_eq!((f[0].agree, f[0].of), (3, 4));
        assert_eq!(f[0].threshold, Thresholds::default().coarser);
        assert_eq!((f[1].agree, f[1].of), (3, 4));
        assert_eq!(f[1].threshold, Thresholds::default().added);
        // Palette tells none of them apart: at best it passes the two
        // accepted ones, and it keeps its default.
        assert_eq!(f[2].agree, 2);
        assert_eq!(f[2].threshold, Thresholds::default().palette);
    }

    /// GitHub issue 289: a picture the person accepted though it is
    /// coarser than the default allows moves the threshold, and the same
    /// picture then passes; with nothing judged the defaults stand.
    #[test]
    fn thresholds_the_verdicts_set_change_a_grade_and_none_leave_the_defaults() {
        assert_eq!(fitted(&[]), None);
        let approved = figure(240, 360, false, 1);
        let coarse = figure(240, 360, false, 12);
        let g = grade(&coarse, &approved, None, None, &Thresholds::default());
        assert_eq!(g.refused[0].0, "pixel-size", "{g:?}");
        let n = numbers(&g);
        let t = fitted(&[Judged {
            numbers: n,
            refused: false,
        }])
        .unwrap();
        assert!(t.coarser >= n[0] && t != Thresholds::default(), "{t:?}");
        assert!(held_to(g.clone(), &t).refused.is_empty());
        let g2 = grade(&coarse, &approved, None, None, &t);
        assert!(g2.refused.is_empty(), "{g2:?}");
        // Held to the defaults again, it is refused as before.
        assert_eq!(held_to(g2, &Thresholds::default()).refused, g.refused);
    }

    #[test]
    fn masks_scale_grow_and_split_into_parts() {
        let mut m = Mask::new(4, 4);
        m.set(0, 0, true);
        m.set(3, 3, true);
        assert_eq!(parts(&m).len(), 2);
        assert_eq!(m.grown(1).count(), 8);
        let big = m.scaled(8, 8);
        assert_eq!(big.count(), 8);
        assert_eq!(big.bbox(), Some([0, 0, 8, 8]));
    }
}
