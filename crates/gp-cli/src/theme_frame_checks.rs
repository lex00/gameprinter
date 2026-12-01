//! The checks on each picture `gp theme fit --large` fits from a cell (an
//! enhanced frame most of all, row enhanced-frame-checks), where they were
//! judged only by eye: the outline match; key-colour pixels left; a light
//! rim (edge pixels much lighter than those just inside); colours far from
//! the character reference's (a part that changed colour, glasses added);
//! the picture shrunk to game size against the original's pens (a part
//! gone or added); and near-white backdrop left where the original is clear
//! and closed round by the figure (row frame-checks-enclosed-white-pocket).
//! Fit prints them and puts a picture that fails one on its
//! make-again list; it writes them to theme/frame-checks.txt, each with the
//! picture's hash, and `gp theme look check` reports them while the picture
//! is the one measured.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

use gp_theme::pix::Rgba;

/// The record of the checks, in a theme's theme/ folder.
pub(crate) const CHECKS_FILE: &str = "frame-checks.txt";
/// Its first line.
pub(crate) const CHECKS_FORMAT: &str = "gp-frame-checks 1";

/// A picture fitted from a cell and what it is checked against.
pub(crate) struct Frame<'a> {
    /// The picture, `size` game pixels at `scale`.
    pub img: &'a Rgba,
    pub size: [u32; 2],
    pub scale: u32,
    /// Its match with the original's outline as fitted (conform's), and
    /// the least it must have.
    pub outline: Option<(f64, f64)>,
    /// Conform drew a dark outline one picture pixel wide, so the rim is
    /// looked for just inside it.
    pub outlined: bool,
    /// The original's pens in game pixels, row by row (0 is clear).
    pub pens: Option<&'a [u8]>,
    /// The character's reference picture (an approved frame).
    pub reference: Option<&'a Rgba>,
}

/// One check a picture fails: its name and what it saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    pub check: &'static str,
    pub says: String,
}

/// A key-colour pixel: the flat magenta the cells are drawn on, or near it.
fn is_key(p: [u8; 4]) -> bool {
    p[3] >= 128 && p[0] >= 180 && p[2] >= 180 && p[1] <= 90 && p[0].abs_diff(p[2]) <= 80
}

fn luma(p: [u8; 4]) -> i32 {
    (i32::from(p[0]) * 30 + i32::from(p[1]) * 59 + i32::from(p[2]) * 11) / 100
}

fn dist(a: [u8; 4], b: [u8; 4]) -> f64 {
    let d = |i: usize| f64::from(i32::from(a[i]) - i32::from(b[i]));
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// The least share of a picture's pixels (or game pixels) a check must see
/// before it fails, and the least count.
const SHARE: f64 = 0.04;
const LEAST: usize = 3;

/// Enough of `n` out of `of` to fail.
fn enough(n: usize, of: usize) -> bool {
    n >= LEAST && n as f64 >= SHARE * of as f64
}

/// A box of game pixels, `x0,y0-x1,y1`, for the person to look at.
fn boxed(at: &[(u32, u32)]) -> String {
    let x0 = at.iter().map(|p| p.0).min().unwrap_or(0);
    let y0 = at.iter().map(|p| p.1).min().unwrap_or(0);
    let x1 = at.iter().map(|p| p.0).max().unwrap_or(0);
    let y1 = at.iter().map(|p| p.1).max().unwrap_or(0);
    format!("{x0},{y0}-{x1},{y1}")
}

/// The picture at game size: each game pixel the mean of its solid pixels,
/// solid when half its area is.
fn shrunk(img: &Rgba, size: [u32; 2], scale: u32) -> Vec<Option<[u8; 4]>> {
    let s = scale.max(1);
    let mut out = vec![None; (size[0] * size[1]) as usize];
    for gy in 0..size[1] {
        for gx in 0..size[0] {
            let (mut n, mut sum) = (0u32, [0u32; 3]);
            for y in gy * s..(gy + 1) * s {
                for x in gx * s..(gx + 1) * s {
                    if x < img.width && y < img.height {
                        let p = img.get(x, y);
                        if p[3] >= 128 {
                            n += 1;
                            for k in 0..3 {
                                sum[k] += u32::from(p[k]);
                            }
                        }
                    }
                }
            }
            if n * 2 >= s * s {
                out[(gy * size[0] + gx) as usize] = Some([
                    (sum[0] / n) as u8,
                    (sum[1] / n) as u8,
                    (sum[2] / n) as u8,
                    255,
                ]);
            }
        }
    }
    out
}

/// Every check on one picture; empty when it passes them all.
pub(crate) fn check(f: &Frame) -> Vec<Finding> {
    let mut out = Vec::new();
    let s = f.scale.max(1);
    let img = f.img;
    // Past the picture's sides counts as the figure, as in conform: a part
    // cut from a whole figure meets the next part there, so the picture's
    // side is no edge of the figure.
    let solid = |x: i64, y: i64| {
        x < 0
            || y < 0
            || x >= i64::from(img.width)
            || y >= i64::from(img.height)
            || img.get(x as u32, y as u32)[3] >= 128
    };
    let filled = img.pixels.iter().filter(|p| p[3] >= 128).count();
    if filled == 0 {
        return vec![Finding {
            check: "empty",
            says: "nothing drawn".into(),
        }];
    }

    if let Some((share, least)) = f.outline
        && share < least
    {
        out.push(Finding {
            check: "outline",
            says: format!(
                "{:.0}% of the original's outline as fitted, under {:.0}%",
                share * 100.0,
                least * 100.0
            ),
        });
    }

    // Key colour left: pockets the keying didn't reach (under a brim, in a
    // glass).
    let key: Vec<(u32, u32)> = (0..img.height)
        .flat_map(|y| (0..img.width).map(move |x| (x, y)))
        .filter(|&(x, y)| is_key(img.get(x, y)))
        .collect();
    if key.len() as u32 >= s * s {
        let at: Vec<(u32, u32)> = key.iter().map(|(x, y)| (x / s, y / s)).collect();
        out.push(Finding {
            check: "key",
            says: format!(
                "{} key-colour pixels left, in game pixels {}",
                key.len(),
                boxed(&at)
            ),
        });
    }

    // A light rim: the band one game pixel wide along the edge (inside
    // conform's dark outline) against the band just inside it, each rim
    // pixel against the nearest pixel of that band.
    let (w, h) = (img.width as usize, img.height as usize);
    let mut depth = vec![u32::MAX; w * h];
    let mut q = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            let (xi, yi) = (x as i64, y as i64);
            if !solid(xi, yi) {
                depth[y * w + x] = 0;
            } else if [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .iter()
                .any(|(dx, dy)| !solid(xi + dx, yi + dy))
            {
                depth[y * w + x] = 1;
                q.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = q.pop_front() {
        let d = depth[y * w + x];
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w && ny < h && depth[ny * w + nx] == u32::MAX {
                depth[ny * w + nx] = d + 1;
                q.push_back((nx, ny));
            }
        }
    }
    let first = if f.outlined { 2 } else { 1 };
    let rim = first..first + s;
    let inner = first + s..first + 2 * s;
    let mut near: Vec<Option<[u8; 4]>> = vec![None; w * h];
    let mut q = VecDeque::new();
    for i in 0..w * h {
        if inner.contains(&depth[i]) {
            near[i] = Some(img.pixels[i]);
            q.push_back((i % w, i / w));
        }
    }
    while let Some((x, y)) = q.pop_front() {
        let c = near[y * w + x];
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w
                && ny < h
                && near[ny * w + nx].is_none()
                && depth[ny * w + nx] >= first
                && depth[ny * w + nx] < first + s
            {
                near[ny * w + nx] = c;
                q.push_back((nx, ny));
            }
        }
    }
    let (mut band, mut light) = (0usize, Vec::new());
    for i in 0..w * h {
        if !rim.contains(&depth[i]) {
            continue;
        }
        let Some(c) = near[i] else { continue };
        band += 1;
        let p = img.pixels[i];
        if luma(p) >= 170 && luma(p) >= luma(c) + 60 {
            light.push(((i % w) as u32 / s, (i / w) as u32 / s));
        }
    }
    if light.len() as u32 >= 2 * s * s && light.len() as f64 >= 0.15 * band as f64 {
        out.push(Finding {
            check: "rim",
            says: format!(
                "a light rim: {:.0}% of the edge much lighter than just inside it, in game pixels {}",
                100.0 * light.len() as f64 / band.max(1) as f64,
                boxed(&light)
            ),
        });
    }

    let small = shrunk(img, f.size, s);
    let at = |i: usize| ((i as u32) % f.size[0], (i as u32) / f.size[0]);
    let n_solid = small.iter().filter(|c| c.is_some()).count();

    // Colours far from the character reference's.
    if let Some(r) = f.reference {
        let r = crate::theme_fit::clear_background(r);
        let palette: BTreeSet<[u8; 4]> = r
            .pixels
            .iter()
            .filter(|p| p[3] >= 128 && !is_key(**p))
            .map(|p| [p[0] & 0xf0 | 8, p[1] & 0xf0 | 8, p[2] & 0xf0 | 8, 255])
            .collect();
        if !palette.is_empty() {
            let far: Vec<(u32, u32)> = small
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.map(|c| (i, c)))
                .filter(|(_, c)| palette.iter().all(|p| dist(*c, *p) > 72.0))
                .map(|(i, _)| at(i))
                .collect();
            if enough(far.len(), n_solid) {
                out.push(Finding {
                    check: "colour",
                    says: format!(
                        "{} game pixels in colours the character's reference hasn't (a part that changed colour, or one added), in {}",
                        far.len(),
                        boxed(&far)
                    ),
                });
            }
        }
    }

    // At game size against the original's pens: a part gone (its pens
    // left clear), one added (drawn where the original is clear), or one
    // drawn over another (game pixels of a pen unlike most of that pen's:
    // glasses on the face's skin, a hat's brim in the shirt's colour).
    if let Some(pens) = f.pens.filter(|p| p.len() == small.len()) {
        let mut by_pen: BTreeMap<u8, Vec<[u8; 4]>> = BTreeMap::new();
        for (c, &pen) in small.iter().zip(pens) {
            if let (Some(c), true) = (c, pen != 0) {
                by_pen.entry(pen).or_default().push(*c);
            }
        }
        let n_orig = pens.iter().filter(|p| **p != 0).count();
        let (mut gone, mut added, mut moved) = (Vec::new(), Vec::new(), Vec::new());
        for (i, (c, &pen)) in small.iter().zip(pens).enumerate() {
            match (c, pen) {
                (None, 0) => {}
                (Some(_), 0) => added.push(at(i)),
                (None, _) => gone.push(at(i)),
                (Some(c), pen) => {
                    let all = &by_pen[&pen];
                    let like = all.iter().filter(|o| dist(*c, **o) <= 72.0).count();
                    if all.len() >= 4 && like * 3 < all.len() {
                        moved.push(at(i));
                    }
                }
            }
        }
        let mut said = String::new();
        if enough(gone.len(), n_orig) {
            let _ = write!(
                said,
                "{} of the original's game pixels left clear (a part gone), in {}",
                gone.len(),
                boxed(&gone)
            );
        }
        if enough(moved.len(), n_orig) {
            let _ = write!(
                said,
                "{}{} drawn unlike the rest of their part of the original (a part added over it, or it gone), in {}",
                if said.is_empty() { "" } else { "; " },
                moved.len(),
                boxed(&moved)
            );
        }
        if enough(added.len(), n_orig) {
            let _ = write!(
                said,
                "{}{} drawn where the original is clear (a part added), in {}",
                if said.is_empty() { "" } else { "; " },
                added.len(),
                boxed(&added)
            );
        }
        if !said.is_empty() {
            out.push(Finding {
                check: "pens",
                says: said,
            });
        }
    }

    // The image model's white backdrop left in a pocket the figure closes
    // round (between an arm and the body): game pixels the original leaves
    // clear that no path of clear game pixels joins to the sprite's sides,
    // and near-white drawn in them. White may be one of the figure's own
    // colours (a shirt), so the colour check can't see it, and a pocket is
    // too small a share of the figure for the pens check (row
    // frame-checks-enclosed-white-pocket).
    if let Some(pens) = f.pens.filter(|p| p.len() == small.len()) {
        let pocket = enclosed_clear(pens, f.size);
        let mut white = Vec::new();
        for (i, _) in pocket.iter().enumerate().filter(|(_, e)| **e) {
            let (gx, gy) = at(i);
            for y in gy * s..(gy + 1) * s {
                for x in gx * s..(gx + 1) * s {
                    if x < img.width && y < img.height && is_backdrop_white(img.get(x, y)) {
                        white.push((gx, gy));
                    }
                }
            }
        }
        if white.len() >= LEAST.max((s * s / 4) as usize) {
            out.push(Finding {
                check: "pocket",
                says: format!(
                    "{} near-white pixels where the original is clear and closed round by the figure (the backdrop left in a pocket), in game pixels {}",
                    white.len(),
                    boxed(&white)
                ),
            });
        }
    }
    out
}

/// An opaque near-white pixel: the light backdrop an image model draws on.
fn is_backdrop_white(p: [u8; 4]) -> bool {
    let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
    p[3] >= 128 && lo >= 215 && hi - lo <= 40
}

/// The game pixels the original leaves clear (pen 0) that no path of clear
/// game pixels, side by side, joins to the sprite's sides.
fn enclosed_clear(pens: &[u8], size: [u32; 2]) -> Vec<bool> {
    let (w, h) = (size[0] as usize, size[1] as usize);
    let mut outside = vec![false; w * h];
    let mut q = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && pens[y * w + x] == 0 {
                outside[y * w + x] = true;
                q.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = q.pop_front() {
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w && ny < h && !outside[ny * w + nx] && pens[ny * w + nx] == 0 {
                outside[ny * w + nx] = true;
                q.push_back((nx, ny));
            }
        }
    }
    pens.iter()
        .zip(&outside)
        .map(|(p, o)| *p == 0 && !o)
        .collect()
}

/// A picture's file hash, as the record keeps it.
pub(crate) fn hash(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(bytes))
}

/// One picture's line in the record: its name, cell, hash and findings
/// (`ok` when none), the findings by `|`.
pub(crate) fn line(name: &str, cell: &str, sha: &str, found: &[Finding]) -> String {
    let says = if found.is_empty() {
        "ok".to_owned()
    } else {
        found
            .iter()
            .map(|f| format!("{}: {}", f.check, f.says.replace('|', "/")))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    format!("{name} {cell} {sha} {says}")
}

/// A record line read back: name, cell, hash and findings (`check: says`).
pub(crate) fn read_line(l: &str) -> Option<(String, String, String, Vec<String>)> {
    let mut w = l.splitn(4, ' ');
    let (name, cell, sha, rest) = (w.next()?, w.next()?, w.next()?, w.next()?);
    let found = if rest == "ok" {
        Vec::new()
    } else {
        rest.split(" | ").map(str::to_owned).collect()
    };
    Some((name.to_owned(), cell.to_owned(), sha.to_owned(), found))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up 8 by 8 figure at scale 4: a 6 by 6 block, a dark 'hat'
    /// (pen 1) over the top two rows, a skin 'face' (pen 2) below.
    fn hilltop() -> (Rgba, Vec<u8>) {
        let mut img = Rgba::new(32, 32);
        let mut pens = vec![0u8; 64];
        for gy in 1..7u32 {
            for gx in 1..7u32 {
                let (pen, c) = if gy < 3 {
                    (1, [40, 30, 20, 255])
                } else {
                    (2, [200, 150, 120, 255])
                };
                pens[(gy * 8 + gx) as usize] = pen;
                for y in gy * 4..gy * 4 + 4 {
                    for x in gx * 4..gx * 4 + 4 {
                        img.set(x, y, c);
                    }
                }
            }
        }
        (img, pens)
    }

    fn frame<'a>(img: &'a Rgba, pens: Option<&'a [u8]>, reference: Option<&'a Rgba>) -> Frame<'a> {
        Frame {
            img,
            size: [8, 8],
            scale: 4,
            outline: Some((0.9, 0.85)),
            outlined: false,
            pens,
            reference,
        }
    }

    fn checks(f: &Frame) -> Vec<&'static str> {
        check(f).into_iter().map(|x| x.check).collect()
    }

    #[test]
    fn an_enhanced_frame_is_checked_for_what_was_judged_by_eye() {
        let (img, pens) = hilltop();
        // The original's own colours as the reference: it passes them all.
        let good = frame(&img, Some(&pens), Some(&img));
        assert!(check(&good).is_empty(), "{:?}", check(&good));

        // Under the least outline match.
        let mut low = frame(&img, Some(&pens), Some(&img));
        low.outline = Some((0.7, 0.85));
        assert_eq!(checks(&low), ["outline"]);

        // Magenta left in a pocket of the face.
        let mut pocket = img.clone();
        for y in 16..20 {
            for x in 12..16 {
                pocket.set(x, y, [255, 0, 255, 255]);
            }
        }
        let f = frame(&pocket, None, None);
        let found = check(&f);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].check, "key");
        assert!(found[0].says.contains("game pixels 3,4-3,4"), "{found:?}");

        // A white rim round the whole figure, a picture pixel inside the
        // dark outline conform draws: found; without the white, not.
        let mut rim = img.clone();
        for y in 4..28u32 {
            for x in 4..28u32 {
                let d = (x - 4).min(27 - x).min(y - 4).min(27 - y);
                if d == 0 {
                    rim.set(x, y, [10, 10, 10, 255]);
                } else if d <= 2 {
                    rim.set(x, y, [250, 250, 250, 255]);
                }
            }
        }
        let mut f = frame(&rim, None, None);
        f.outlined = true;
        assert_eq!(checks(&f), ["rim"]);
        let mut outlined = img.clone();
        for y in 4..28u32 {
            for x in 4..28u32 {
                if (x - 4).min(27 - x).min(y - 4).min(27 - y) == 0 {
                    outlined.set(x, y, [10, 10, 10, 255]);
                }
            }
        }
        let mut f = frame(&outlined, None, None);
        f.outlined = true;
        assert!(check(&f).is_empty(), "{:?}", check(&f));

        // A part cut from a whole figure, solid to the picture's sides, a
        // light band along its right side where it meets the next part:
        // the side is no edge of the figure, so no rim.
        let mut part = Rgba::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let c = if x >= 28 {
                    [250, 250, 250, 255]
                } else {
                    [200, 150, 120, 255]
                };
                part.set(x, y, c);
            }
        }
        let f = frame(&part, None, None);
        assert!(check(&f).is_empty(), "{:?}", check(&f));

        // Glasses added across the face in a blue the reference hasn't:
        // far from its colours, and drawn unlike the face's pen.
        let mut glasses = img.clone();
        for y in 12..16 {
            for x in 4..28 {
                glasses.set(x, y, [20, 60, 230, 255]);
            }
        }
        let f = frame(&glasses, Some(&pens), Some(&img));
        let found = check(&f);
        assert_eq!(checks(&f), ["colour", "pens"], "{found:?}");
        assert!(
            found[0].says.contains("6 game pixels") && found[0].says.contains("1,3-6,3"),
            "{found:?}"
        );

        // The hat gone: its pens left clear.
        let mut bare = img.clone();
        for y in 4..12 {
            for x in 4..28 {
                bare.set(x, y, [0; 4]);
            }
        }
        let f = frame(&bare, Some(&pens), None);
        let found = check(&f);
        assert_eq!(checks(&f), ["pens"]);
        assert!(
            found[0]
                .says
                .contains("12 of the original's game pixels left clear"),
            "{found:?}"
        );

        // A part added where the original is clear.
        let mut more = img.clone();
        for y in 28..32 {
            for x in 4..28 {
                more.set(x, y, [200, 150, 120, 255]);
            }
        }
        let f = frame(&more, Some(&pens), None);
        assert!(
            check(&f)[0]
                .says
                .contains("6 drawn where the original is clear"),
            "{:?}",
            check(&f)
        );
    }

    #[test]
    fn a_white_pocket_where_the_original_is_clear_and_enclosed_fails() {
        // The original leaves game pixel 3,4 clear, inside the face: the
        // figure closes round it.
        let (img, mut pens) = hilltop();
        pens[4 * 8 + 3] = 0;
        let paint = |c: [u8; 4], gx: u32, gy: u32| {
            let mut p = img.clone();
            for y in gy * 4..gy * 4 + 4 {
                for x in gx * 4..gx * 4 + 4 {
                    p.set(x, y, c);
                }
            }
            p
        };

        // The fitted picture has the model's white backdrop there.
        let white = paint([248, 246, 250, 255], 3, 4);
        let f = frame(&white, Some(&pens), None);
        let found = check(&f);
        assert_eq!(checks(&f), ["pocket"], "{found:?}");
        assert!(
            found[0].says.contains("16 near-white pixels") && found[0].says.contains("3,4-3,4"),
            "{found:?}"
        );

        // The same picture with the pocket clear passes.
        let clear = paint([0; 4], 3, 4);
        let f = frame(&clear, Some(&pens), None);
        assert!(check(&f).is_empty(), "{:?}", check(&f));

        // White in a notch the original leaves open to the outside is no
        // pocket.
        let (_, mut open) = hilltop();
        open[4 * 8 + 1] = 0;
        let notch = paint([248, 246, 250, 255], 1, 4);
        let f = frame(&notch, Some(&open), None);
        assert!(!checks(&f).contains(&"pocket"), "{:?}", check(&f));
    }

    #[test]
    fn a_frames_checks_are_kept_and_read_back() {
        let found = vec![
            Finding {
                check: "key",
                says: "4 key-colour pixels left".into(),
            },
            Finding {
                check: "rim",
                says: "a | b".into(),
            },
        ];
        let l = line("sprite-rooftop-1a", "A", "abc", &found);
        let (n, c, s, f) = read_line(&l).unwrap();
        assert_eq!(
            (n.as_str(), c.as_str(), s.as_str()),
            ("sprite-rooftop-1a", "A", "abc")
        );
        assert_eq!(f, ["key: 4 key-colour pixels left", "rim: a / b"]);
        let (_, _, _, ok) = read_line(&line("x", "B", "d", &[])).unwrap();
        assert!(ok.is_empty());
    }
}
