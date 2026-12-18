//! gp's own steps for what a theme's scripts did by hand (GitHub issue
//! 178): a mask by another picture (or a hole where it draws), a
//! gradient, seeded noise and a recolour to a palette, and the pixel tests
//! of a drawing's `rounded_rect` and `arc`. Each is a pure function in
//! whole numbers, or f64 with `+ - * /` and the fixed sine of
//! [`crate::theme_ops`], so one record gives the same pixels on every
//! machine. [`crate::theme_ops::run_with`] and `draw` call them.

use gp_mcp::element::Across;
use gp_theme::pix::Rgba;

use crate::theme_ops::{color, over, sin_pi};

/// `img` kept where `by` (its top left at `at` on `img`) is solid, alpha
/// 128 or more, and cleared elsewhere; with `clear`, cleared where `by`
/// is solid and kept elsewhere.
pub(crate) fn mask(img: &Rgba, by: &Rgba, at: [i32; 2], clear: bool) -> Rgba {
    let mut out = img.clone();
    for y in 0..img.height {
        for x in 0..img.width {
            let (bx, by_) = (
                i64::from(x) - i64::from(at[0]),
                i64::from(y) - i64::from(at[1]),
            );
            let solid = bx >= 0
                && by_ >= 0
                && bx < i64::from(by.width)
                && by_ < i64::from(by.height)
                && by.get(bx as u32, by_ as u32)[3] >= 128;
            if solid == clear {
                out.set(x, y, [0; 4]);
            }
        }
    }
    out
}

/// `a + (b - a) * k / n` to the nearest whole number, halves up; `n`
/// above 0.
fn between(a: u8, b: u8, k: i64, n: i64) -> u8 {
    let (a, b) = (i64::from(a), i64::from(b));
    (a + ((b - a) * 2 * k + n).div_euclid(2 * n)) as u8
}

/// A gradient from `from` to `to` (each `RRGGBB` or `RRGGBBAA`) over the
/// box `rect` (left out: the whole picture), across `x` or `y`, laid over
/// `img` by gp's alpha rule ([`over`]). One column or row is `from`.
pub(crate) fn gradient(
    img: &Rgba,
    from: &str,
    to: &str,
    across: Across,
    rect: Option<[i32; 4]>,
) -> Result<Rgba, String> {
    let (a, b) = (color(from)?, color(to)?);
    let [bx, by, bw, bh] = rect.map(|r| r.map(i64::from)).unwrap_or([
        0,
        0,
        i64::from(img.width),
        i64::from(img.height),
    ]);
    let mut out = img.clone();
    let n = match across {
        Across::X => bw - 1,
        Across::Y => bh - 1,
    };
    for y in by.max(0)..(by + bh).min(i64::from(img.height)) {
        for x in bx.max(0)..(bx + bw).min(i64::from(img.width)) {
            let k = match across {
                Across::X => x - bx,
                Across::Y => y - by,
            };
            let c = if n <= 0 {
                a
            } else {
                std::array::from_fn(|i| between(a[i], b[i], k, n))
            };
            let (x, y) = (x as u32, y as u32);
            out.set(x, y, over(out.get(x, y), c));
        }
    }
    Ok(out)
}

/// SplitMix64's step: a well-mixed 64-bit number from any other.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The number from `-amount` to `amount` that `seed` gives pixel `(x, y)`
/// in channel `ch`: SplitMix64 of the four, folded onto the range.
pub(crate) fn grain(seed: u64, x: u32, y: u32, ch: u32, amount: u32) -> i64 {
    let z = mix(seed ^ mix((u64::from(x) << 32) | u64::from(y)) ^ mix(u64::from(ch) + 1));
    let span = 2 * u64::from(amount) + 1;
    (z % span) as i64 - i64::from(amount)
}

/// Each pixel that is not wholly clear with its red, green and blue moved
/// by [`grain`] (the red's number for all three with `mono`), each kept
/// from 0 to 255; alpha and clear pixels as they were.
pub(crate) fn noise(img: &Rgba, seed: u64, amount: u32, mono: bool) -> Rgba {
    let mut out = img.clone();
    for y in 0..img.height {
        for x in 0..img.width {
            let p = img.get(x, y);
            if p[3] == 0 {
                continue;
            }
            let mut q = p;
            for ch in 0..3u32 {
                let d = grain(seed, x, y, if mono { 0 } else { ch }, amount);
                q[ch as usize] = (i64::from(p[ch as usize]) + d).clamp(0, 255) as u8;
            }
            out.set(x, y, q);
        }
    }
    out
}

/// Each pixel that is not wholly clear in the nearest of `colors` (each
/// `RRGGBB`) by the squared distance in RGB, the first of two as near,
/// its alpha kept.
pub(crate) fn palette(img: &Rgba, colors: &[String]) -> Result<Rgba, String> {
    let pal: Vec<[u8; 4]> = colors.iter().map(|c| color(c)).collect::<Result<_, _>>()?;
    if pal.is_empty() {
        return Err("it names no colour".to_owned());
    }
    let mut out = img.clone();
    for p in &mut out.pixels {
        if p[3] == 0 {
            continue;
        }
        let d = |c: &[u8; 4]| {
            (0..3)
                .map(|i| {
                    let v = i64::from(p[i]) - i64::from(c[i]);
                    v * v
                })
                .sum::<i64>()
        };
        let mut best = pal[0];
        for c in &pal[1..] {
            if d(c) < d(&best) {
                best = *c;
            }
        }
        *p = [best[0], best[1], best[2], p[3]];
    }
    Ok(out)
}

/// Whether pixel `(px, py)` is in the box `[x, y, w, h]` with its corners
/// rounded by `radius` (at most half the box's smaller side): in the box,
/// and in a corner's square only where the pixel's centre is inside or on
/// the circle of that radius about the square's inner corner. Whole
/// numbers, every length doubled.
pub(crate) fn in_rounded_rect([x, y, w, h]: [i64; 4], radius: i64, px: i64, py: i64) -> bool {
    if px < x || py < y || px >= x + w || py >= y + h {
        return false;
    }
    let r = radius.min(w / 2).min(h / 2).max(0);
    let (cx, cy) = (2 * px + 1, 2 * py + 1);
    let near = |inner: i64, c: i64, low: bool| {
        if low && c < 2 * inner {
            2 * inner - c
        } else if !low && c > 2 * inner {
            c - 2 * inner
        } else {
            0
        }
    };
    let dx = near(x + r, cx, true).max(near(x + w - r, cx, false));
    let dy = near(y + r, cy, true).max(near(y + h - r, cy, false));
    if dx == 0 || dy == 0 {
        return true;
    }
    dx * dx + dy * dy <= 4 * r * r
}

/// The direction of `deg` degrees, clockwise from three o'clock on a
/// picture whose rows go down: `(cos, sin)` by the fixed sine.
fn dir(deg: i64) -> [f64; 2] {
    let t = deg as f64 / 180.0;
    [sin_pi(t + 0.5), sin_pi(t)]
}

/// Whether the direction `v` (from the ellipse's middle, rows down) is in
/// the sweep from `start` clockwise to `end`, in degrees: all of it from a
/// sweep of a whole turn or more.
fn in_sweep(start: i64, end: i64, v: [f64; 2]) -> bool {
    let sweep = end - start;
    if sweep >= 360 {
        return true;
    }
    let sweep = sweep.rem_euclid(360);
    let (a, b) = (dir(start), dir(start + sweep));
    let cross = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
    if sweep <= 180 {
        cross(a, v) >= 0.0 && cross(v, b) >= 0.0
    } else {
        !(cross(b, v) > 0.0 && cross(v, a) > 0.0)
    }
}

/// Whether pixel `(px, py)` is on the arc of the ellipse the box holds
/// from `start` to `end` degrees, `width` pixels deep: its centre is in
/// the ellipse ([`crate::theme_ops`]'s test) and not in the one of the box
/// drawn in by the width on every side, and its direction from the
/// middle is in the sweep, clockwise from three o'clock.
pub(crate) fn on_arc(b: [i64; 4], start: i64, end: i64, width: i64, px: i64, py: i64) -> bool {
    let [x, y, w, h] = b;
    let inner = [x + width, y + width, w - 2 * width, h - 2 * width];
    if !crate::theme_ops::in_ellipse(b, px, py) || crate::theme_ops::in_ellipse(inner, px, py) {
        return false;
    }
    // From the middle, every length doubled.
    let v = [(2 * (px - x) + 1 - w) as f64, (2 * (py - y) + 1 - h) as f64];
    in_sweep(start, end, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(w: u32, h: u32, c: [u8; 4]) -> Rgba {
        let mut p = Rgba::new(w, h);
        p.pixels.fill(c);
        p
    }

    /// Rows as `#` for a pixel the test takes and `.` for one it does not.
    fn rows(w: i64, h: i64, t: impl Fn(i64, i64) -> bool) -> Vec<String> {
        (0..h)
            .map(|y| (0..w).map(|x| if t(x, y) { '#' } else { '.' }).collect())
            .collect()
    }

    #[test]
    fn a_mask_keeps_where_the_other_picture_is_solid_and_a_hole_clears_there() {
        let img = pic(4, 2, [10, 20, 30, 255]);
        let mut by = Rgba::new(2, 2);
        by.set(0, 0, [0, 0, 0, 255]);
        by.set(1, 1, [0, 0, 0, 127]);
        let kept = mask(&img, &by, [1, 0], false);
        let solid: Vec<bool> = kept.pixels.iter().map(|p| p[3] > 0).collect();
        assert_eq!(
            solid,
            [false, true, false, false, false, false, false, false]
        );
        let holed = mask(&img, &by, [1, 0], true);
        let solid: Vec<bool> = holed.pixels.iter().map(|p| p[3] > 0).collect();
        assert_eq!(solid, [true, false, true, true, true, true, true, true]);
    }

    #[test]
    fn a_gradient_runs_from_one_colour_to_the_other_halves_up() {
        let img = Rgba::new(5, 1);
        let g = gradient(&img, "000000", "0a0000", Across::X, None).unwrap();
        let reds: Vec<u8> = g.pixels.iter().map(|p| p[0]).collect();
        assert_eq!(reds, [0, 3, 5, 8, 10]);
        // Down, in a box, over what is there.
        let img = pic(2, 3, [255, 255, 255, 255]);
        let g = gradient(&img, "00000000", "000000ff", Across::Y, Some([0, 1, 2, 2])).unwrap();
        assert_eq!(g.get(0, 0), [255, 255, 255, 255]);
        assert_eq!(g.get(0, 1), [255, 255, 255, 255]);
        assert_eq!(g.get(1, 2), [0, 0, 0, 255]);
        assert!(gradient(&img, "red", "000000", Across::X, None).is_err());
    }

    #[test]
    fn noise_is_the_same_for_a_seed_and_within_its_amount() {
        let img = pic(8, 8, [128, 128, 128, 255]);
        let a = noise(&img, 7, 5, false);
        assert_eq!(a, noise(&img, 7, 5, false));
        assert_ne!(a, noise(&img, 8, 5, false));
        assert!(
            a.pixels
                .iter()
                .all(|p| p.iter().take(3).all(|c| (123..=133).contains(c)) && p[3] == 255)
        );
        let m = noise(&img, 7, 5, true);
        assert!(m.pixels.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
        // A clear pixel stays clear.
        let clear = Rgba::new(2, 2);
        assert_eq!(noise(&clear, 7, 5, false), clear);
        // The numbers do not change with the platform: one pinned.
        assert_eq!(grain(41, 3, 4, 0, 6), grain(41, 3, 4, 0, 6));
        assert!((-6..=6).contains(&grain(41, 3, 4, 0, 6)));
    }

    #[test]
    fn a_palette_takes_the_nearest_colour_and_keeps_alpha() {
        let mut img = Rgba::new(3, 1);
        img.set(0, 0, [250, 10, 10, 200]);
        img.set(1, 0, [10, 10, 240, 255]);
        let p = palette(&img, &["ff0000".into(), "0000ff".into()]).unwrap();
        assert_eq!(p.get(0, 0), [255, 0, 0, 200]);
        assert_eq!(p.get(1, 0), [0, 0, 255, 255]);
        assert_eq!(p.get(2, 0), [0, 0, 0, 0]);
        assert!(palette(&img, &[]).is_err());
    }

    #[test]
    fn a_rounded_rect_leaves_its_corners_off() {
        let r = rows(6, 6, |x, y| in_rounded_rect([0, 0, 6, 6], 2, x, y));
        assert_eq!(
            r,
            [".####.", "######", "######", "######", "######", ".####."]
        );
        // Radius 0 is the box.
        let r = rows(3, 2, |x, y| in_rounded_rect([0, 0, 3, 2], 0, x, y));
        assert_eq!(r, ["###", "###"]);
    }

    #[test]
    fn an_arc_is_the_ring_in_its_sweep_clockwise_from_three_oclock() {
        // The lower half of a ring, 1 deep.
        let r = rows(8, 8, |x, y| on_arc([0, 0, 8, 8], 0, 180, 1, x, y));
        assert!(r[..4].iter().all(|row| row == "........"), "{r:?}");
        assert_eq!(r[4], "#......#");
        assert!(r[7].contains('#'));
        // A whole turn is the ring.
        let all = rows(8, 8, |x, y| on_arc([0, 0, 8, 8], 0, 360, 1, x, y));
        assert!(all[0].contains('#') && all[7].contains('#'));
        // The upper half, by negative degrees.
        let up = rows(8, 8, |x, y| on_arc([0, 0, 8, 8], -180, 0, 1, x, y));
        assert!(up[0].contains('#') && !up[7].contains('#'));
    }
}
