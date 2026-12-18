//! Richer guides for a pose's call than its flat outline (GitHub issue
//! 203), computed from the original frame itself, and the part-region
//! score of a candidate.
//!
//! A silhouette says nothing about what is inside it: where an arm
//! crosses the body, where a hat ends, which part is which. At 16 to 32
//! game pixels depth and skeleton detectors don't work, but two guides
//! are free to compute from the sprite:
//!
//! - [`inner_lines`]: the figure in light grey with black lines where its
//!   colour regions meet, inside the outline and along it;
//! - [`parts`]: a mask per part, one a colour of the sprite (its darkest
//!   pen, the lines its artist drew, is no part), and [`parts_picture`],
//!   each part in a flat colour of its own on white.
//!
//! [`part_score`] scores a candidate on its parts: each part of the
//! original, scaled to the candidate, should be one colour of the
//! candidate's that is found there and not elsewhere.

use crate::grade::{Mask, solid};
use crate::pix::Rgba;

/// The grey of a guide's figure.
pub const GREY: u8 = 200;

/// The colours [`parts_picture`] gives the parts, in turn.
pub const PART_COLOURS: [[u8; 3]; 12] = [
    [230, 25, 75],
    [60, 180, 75],
    [0, 130, 200],
    [245, 130, 48],
    [145, 30, 180],
    [70, 240, 240],
    [240, 50, 230],
    [210, 245, 60],
    [128, 0, 0],
    [0, 128, 128],
    [170, 110, 40],
    [0, 0, 128],
];

/// One part of a sprite: its colour in the original and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub colour: [u8; 3],
    pub mask: Mask,
}

fn rgb(p: [u8; 4]) -> [u8; 3] {
    [p[0], p[1], p[2]]
}

fn sum(c: [u8; 3]) -> u32 {
    c.iter().map(|v| u32::from(*v)).sum()
}

/// The darkest colour of the figure when it is dark (its channels sum to
/// less than 150): the lines its artist drew.
fn pen(img: &Rgba, m: &Mask) -> Option<[u8; 3]> {
    img.pixels
        .iter()
        .enumerate()
        .filter(|(i, _)| m.on[*i])
        .map(|(_, p)| rgb(*p))
        .min_by_key(|c| sum(*c))
        .filter(|c| sum(*c) < 150)
}

/// The figure's parts: one a colour, its pen left out, largest first.
pub fn parts(img: &Rgba) -> Vec<Part> {
    let m = solid(img);
    let pen = pen(img, &m);
    let mut by: std::collections::BTreeMap<[u8; 3], Mask> = Default::default();
    for (i, p) in img.pixels.iter().enumerate() {
        let c = rgb(*p);
        if !m.on[i] || Some(c) == pen {
            continue;
        }
        by.entry(c)
            .or_insert_with(|| Mask::new(img.width, img.height))
            .on[i] = true;
    }
    let mut out: Vec<Part> = by
        .into_iter()
        .map(|(colour, mask)| Part { colour, mask })
        .collect();
    out.sort_by(|a, b| {
        b.mask
            .count()
            .cmp(&a.mask.count())
            .then(a.colour.cmp(&b.colour))
    });
    out
}

/// The figure in [`GREY`] on white, with black where two of its colours
/// meet (inside it and along its edge): the lines between its regions.
pub fn inner_lines(img: &Rgba) -> Rgba {
    let m = solid(img);
    let mut out = Rgba::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            let i = (y * img.width + x) as usize;
            if !m.on[i] {
                out.pixels[i] = [255, 255, 255, 255];
                continue;
            }
            let c = rgb(img.pixels[i]);
            let mut edge = false;
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                if nx < 0 || ny < 0 || nx >= i64::from(img.width) || ny >= i64::from(img.height) {
                    edge = true;
                    continue;
                }
                let (nx, ny) = (nx as u32, ny as u32);
                // The line is drawn on the darker side, so it is one pixel.
                if !m.get(nx, ny) {
                    edge = true;
                } else {
                    let n = rgb(img.get(nx, ny));
                    if n != c && (sum(c), c) < (sum(n), n) {
                        edge = true;
                    }
                }
            }
            out.pixels[i] = if edge {
                [0, 0, 0, 255]
            } else {
                [GREY, GREY, GREY, 255]
            };
        }
    }
    out
}

/// Each part in a flat colour of its own ([`PART_COLOURS`], in turn) on
/// white, the pen's lines in black: a map of which part is which.
pub fn parts_picture(img: &Rgba) -> Rgba {
    let m = solid(img);
    let mut out = Rgba::new(img.width, img.height);
    for (i, p) in out.pixels.iter_mut().enumerate() {
        *p = if m.on[i] {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        };
    }
    for (k, part) in parts(img).iter().enumerate() {
        let c = PART_COLOURS[k % PART_COLOURS.len()];
        for (i, on) in part.mask.on.iter().enumerate() {
            if *on {
                out.pixels[i] = [c[0], c[1], c[2], 255];
            }
        }
    }
    out
}

/// A candidate's colours taken to 3 bits a channel.
fn coarse(p: [u8; 4]) -> [u8; 3] {
    [p[0] >> 5, p[1] >> 5, p[2] >> 5]
}

/// How well a candidate's parts land in the original's: each part of the
/// original scaled to the candidate's size takes the colour most of the
/// candidate's solid pixels there have; parts that take the same colour
/// are one region; for each, the share of that colour's pixels in the
/// candidate's figure that are inside its region. The mean over the
/// regions by area, from 0 to 1. None when either has no figure.
pub fn part_score(candidate: &Rgba, original: &Rgba) -> Option<f64> {
    let c = solid(candidate);
    if c.count() == 0 {
        return None;
    }
    let ps = parts(original);
    if ps.is_empty() {
        return None;
    }
    let (w, h) = (candidate.width, candidate.height);
    let mut regions: std::collections::BTreeMap<[u8; 3], Mask> = Default::default();
    for p in &ps {
        let r = p.mask.scaled(w, h);
        let mut count: std::collections::BTreeMap<[u8; 3], usize> = Default::default();
        for (i, on) in r.on.iter().enumerate() {
            if *on && c.on[i] {
                *count.entry(coarse(candidate.pixels[i])).or_insert(0) += 1;
            }
        }
        let Some((&d, _)) = count
            .iter()
            .max_by_key(|(k, n)| (**n, std::cmp::Reverse(**k)))
        else {
            continue;
        };
        let into = regions.entry(d).or_insert_with(|| Mask::new(w, h));
        for (i, on) in r.on.iter().enumerate() {
            if *on {
                into.on[i] = true;
            }
        }
    }
    let (mut total, mut weighted) = (0usize, 0.0);
    for (colour, region) in &regions {
        let (mut inside, mut all) = (0usize, 0usize);
        for (i, on) in c.on.iter().enumerate() {
            if *on && coarse(candidate.pixels[i]) == *colour {
                all += 1;
                if region.on[i] {
                    inside += 1;
                }
            }
        }
        let area = region.count();
        total += area;
        weighted += area as f64 * inside as f64 / all.max(1) as f64;
    }
    (total > 0).then(|| weighted / total as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 4] = [255, 0, 255, 255];
    const PEN: [u8; 4] = [10, 10, 10, 255];
    const SHIRT: [u8; 4] = [200, 30, 30, 255];
    const TROUSERS: [u8; 4] = [30, 30, 200, 255];

    /// A made-up sprite: a shirt over trousers, outlined in a dark pen.
    fn sprite(w: u32, h: u32) -> Rgba {
        let mut img = Rgba::new(w, h);
        for p in &mut img.pixels {
            *p = KEY;
        }
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                let edge = y == 2 || y == h - 3 || x == 2 || x == w - 3;
                img.set(
                    x,
                    y,
                    if edge {
                        PEN
                    } else if y < h / 2 {
                        SHIRT
                    } else {
                        TROUSERS
                    },
                );
            }
        }
        img
    }

    #[test]
    fn a_sprite_has_a_part_a_colour_and_its_pen_is_none() {
        let s = sprite(12, 20);
        let ps = parts(&s);
        let colours: Vec<_> = ps.iter().map(|p| p.colour).collect();
        assert_eq!(colours.len(), 2, "{colours:?}");
        assert!(colours.contains(&rgb(SHIRT)) && colours.contains(&rgb(TROUSERS)));
        let pic = parts_picture(&s);
        assert_eq!(pic.get(0, 0), [255, 255, 255, 255]);
        assert_eq!(pic.get(2, 2), [0, 0, 0, 255], "the pen is black");
        assert_ne!(pic.get(5, 5), pic.get(5, 15), "two parts, two colours");
    }

    #[test]
    fn the_inner_lines_are_where_two_colours_meet() {
        let s = sprite(12, 20);
        let l = inner_lines(&s);
        assert_eq!(l.get(0, 0), [255, 255, 255, 255]);
        assert_eq!(l.get(5, 5), [GREY, GREY, GREY, 255], "inside a part");
        // The shirt meets the trousers at row 10: one line, on one side.
        let line: Vec<bool> = (8..12).map(|y| l.get(5, y) == [0, 0, 0, 255]).collect();
        assert_eq!(line.iter().filter(|b| **b).count(), 1, "{line:?}");
    }

    #[test]
    fn a_candidate_whose_parts_land_in_their_regions_scores_higher() {
        let orig = sprite(12, 20);
        // The same figure four times larger: every part in place.
        let mut good = Rgba::new(48, 80);
        for y in 0..80 {
            for x in 0..48 {
                good.set(x, y, orig.get(x / 4, y / 4));
            }
        }
        // Shirt and trousers swapped: each colour lands in the other's region.
        let mut swapped = good.clone();
        for p in &mut swapped.pixels {
            if *p == SHIRT {
                *p = TROUSERS;
            } else if *p == TROUSERS {
                *p = SHIRT;
            }
        }
        // The trousers' colour spills up into the lower shirt.
        let mut spilled = good.clone();
        for y in 28..40 {
            for x in 12..36 {
                spilled.set(x, y, TROUSERS);
            }
        }
        let g = part_score(&good, &orig).unwrap();
        let s = part_score(&spilled, &orig).unwrap();
        assert!(g > 0.99, "{g}");
        assert!(s < g, "{s} {g}");
        // A swap keeps each colour in one region: the score is of regions
        // holding one colour each, so it stays whole.
        assert!(part_score(&swapped, &orig).unwrap() > 0.99);
        assert!(part_score(&Rgba::new(4, 4), &orig).is_none());
    }
}
