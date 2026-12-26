//! The closed operations on a picture that an element's record names as
//! its steps (docs/formats/element.md, `[[step]]`; GitHub issue 101), and
//! [`run`], which executes a record's steps.
//!
//! Each is a pure function of its pictures and arguments, so one record
//! gives the same pixels on every machine. The arithmetic is whole numbers,
//! or f64 with only `+ - * /`, `floor`, `round` and `sqrt` in a fixed
//! order, which IEEE 754 fixes to the bit; the one sine the Lanczos filter
//! needs is a polynomial here ([`sin_pi`]), not the platform's. No filter
//! claims to give another library's bytes: a picture a script scaled with
//! its own library is reproduced by running the script (a `script` step),
//! or made again with these.
//!
//! | Step | Function | What |
//! |---|---|---|
//! | `key` | [`key`] | The backdrop cleared: found as `gp theme fit` finds it (`auto`), or every pixel within `near` of a colour; `inside` also clears the backdrop the object encloses; `rim` also clears the mixed pixels at the edge ([`strip_rim`]) |
//! | `cut` | [`cut_box`], [`cut_object`] | A box, or the N-th object in reading order ([`objects`]: 8-connected parts, a part under a fiftieth of the largest dropped) |
//! | `scale` | [`scale`] | `nearest`, `box`, `bilinear`, `lanczos3` to exactly the size; `area_hard` is [`shrink`] |
//! | `flip` | [`flip`], [`flip_y`] | Mirrored |
//! | `lean` | [`lean`] | Each row moved right of the row below it |
//! | `pad` | [`pad`] | On a clear canvas at an offset |
//! | `fit_box` | [`fit_box`] | The solid pixels' box scaled into a box of a fixed size (by its height, to fit inside it, or stretched to fill it), standing on its bottom row or centred ([`fit_figure`], which `gp theme generate`'s paste of a pose's figure calls too) |
//! | `recolor` | [`recolor`] | Exact colours swapped, then a palette rule's saturation, lightness and tint |
//! | `compose` | [`compose`] | Pictures laid over one another, one optionally a hole |
//! | `tile` | [`tile`] | Laid side by side and row by row to a size |
//!
//! [`draw`] draws a `drawn` source's shapes, the picture such a record's
//! steps start from, by the same rule: whole numbers, and no anti-aliasing.
//!
//! [`cut`], [`strip_rim`], `parts`, [`flip`], [`lean`] and [`shrink`] are
//! `gp theme look cut`'s own, moved here as they were; it calls them here.

use std::collections::BTreeMap;

use gp_mcp::element::{
    Across, CUT_ONE_OF, Filter, FitBy, KEY_INSIDE, Objects, SOURCE, Shape, Stand, Step,
};
use gp_theme::color::Rgb;
use gp_theme::pix::Rgba;

use crate::theme_fit::{clear_background, drop_lone, edge_color, near_color, opaque_box};
use crate::theme_fit_large::footprint;

/// The picture's objects, each cropped to its outline, with the backdrop
/// and its rim cleared: one, or with `each` every part in reading order.
pub(crate) fn cut(img: &Rgba, key: Option<[u8; 3]>, each: bool) -> Vec<Rgba> {
    let (mut clear, bg) = match key {
        Some(k) => {
            let mut out = img.clone();
            for p in &mut out.pixels {
                if near_color(*p, k, 48) {
                    *p = [0; 4];
                } else {
                    p[3] = 255;
                }
            }
            (out, Some(k))
        }
        None => {
            let alpha = img.pixels.iter().any(|p| p[3] < 128);
            (
                clear_background(img),
                if alpha { None } else { edge_color(img) },
            )
        }
    };
    if let Some(bg) = bg {
        strip_rim(&mut clear, bg);
    }
    let kept = kept_parts(&clear);
    if kept.is_empty() {
        return Vec::new();
    }
    let groups: Vec<Vec<(u32, u32)>> = if each {
        reading_order(kept)
    } else {
        vec![kept.into_iter().flatten().collect()]
    };
    groups.iter().map(|g| crop(&clear, g)).collect()
}

/// Clears the object pixels beside the backdrop that are a mix of their
/// own neighbour's color and the backdrop's (the soft edge a model paints
/// over a flat backdrop), up to three pixels deep.
pub(crate) fn strip_rim(img: &mut Rgba, bg: [u8; 3]) {
    let solid =
        |img: &Rgba, x: i64, y: i64| x >= 0 && y >= 0 && img.get(x as u32, y as u32)[3] >= 128;
    for _ in 0..3 {
        let mut gone = Vec::new();
        for y in 0..img.height {
            for x in 0..img.width {
                let p = img.get(x, y);
                let (xi, yi) = (i64::from(x), i64::from(y));
                if p[3] < 128 {
                    continue;
                }
                let beside_clear = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(dx, dy)| !solid(img, xi + dx, yi + dy));
                if !beside_clear {
                    continue;
                }
                // The neighbour least like the backdrop: the object's own
                // color this pixel would be a mix of.
                let mut q = p;
                let mut far = dist2(p, bg);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if solid(img, xi + dx, yi + dy) {
                            let n = img.get((xi + dx) as u32, (yi + dy) as u32);
                            if dist2(n, bg) > far {
                                far = dist2(n, bg);
                                q = n;
                            }
                        }
                    }
                }
                if near_color(p, bg, 64) || mixed(p, q, bg) {
                    gone.push((x, y));
                }
            }
        }
        if gone.is_empty() {
            break;
        }
        for (x, y) in gone {
            img.set(x, y, [0; 4]);
        }
    }
}

fn dist2(p: [u8; 4], c: [u8; 3]) -> i32 {
    (0..3)
        .map(|k| (i32::from(p[k]) - i32::from(c[k])).pow(2))
        .sum()
}

/// Whether `p` lies on the way from `q` to the backdrop `bg`, a fifth of
/// the way or more.
fn mixed(p: [u8; 4], q: [u8; 4], bg: [u8; 3]) -> bool {
    let v: [f64; 3] = [0, 1, 2].map(|k| f64::from(bg[k]) - f64::from(q[k]));
    let d: [f64; 3] = [0, 1, 2].map(|k| f64::from(p[k]) - f64::from(q[k]));
    let l2: f64 = v.iter().map(|c| c * c).sum();
    if l2 < 40.0 * 40.0 {
        return false;
    }
    let t = (0..3).map(|k| v[k] * d[k]).sum::<f64>() / l2;
    let off: f64 = (0..3)
        .map(|k| (d[k] - t * v[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    (0.2..=1.1).contains(&t) && off < 24.0
}

/// The opaque pixels' 8-connected parts.
pub(crate) fn parts(img: &Rgba) -> Vec<Vec<(u32, u32)>> {
    let (w, h) = (img.width, img.height);
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            let i0 = (y0 * w + x0) as usize;
            if seen[i0] || img.get(x0, y0)[3] < 128 {
                continue;
            }
            seen[i0] = true;
            let mut part = Vec::new();
            let mut stack = vec![(x0, y0)];
            while let Some((x, y)) = stack.pop() {
                part.push((x, y));
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                        if nx < 0 || ny < 0 || nx >= i64::from(w) || ny >= i64::from(h) {
                            continue;
                        }
                        let (nx, ny) = (nx as u32, ny as u32);
                        let i = (ny * w + nx) as usize;
                        if !seen[i] && img.get(nx, ny)[3] >= 128 {
                            seen[i] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            out.push(part);
        }
    }
    out
}

/// A part's box, `[x0, y0, x1, y1)`.
fn box_of(part: &[(u32, u32)]) -> [u32; 4] {
    part.iter().fold([u32::MAX, u32::MAX, 0, 0], |b, &(x, y)| {
        [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)]
    })
}

/// An object's pixels, by place.
type Part = Vec<(u32, u32)>;

/// Parts in reading order: a row is the parts whose rows overlap the
/// first one's, top to bottom, each row left to right.
fn reading_order(parts: Vec<Part>) -> Vec<Part> {
    let mut left: Vec<([u32; 4], Part)> = parts.into_iter().map(|p| (box_of(&p), p)).collect();
    left.sort_by_key(|(b, _)| (b[1], b[0]));
    let mut out = Vec::new();
    while !left.is_empty() {
        let top = left[0].0;
        let (mut row, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|(b, _)| b[1] < top[3]);
        row.sort_by_key(|(b, _)| b[0]);
        out.extend(row.into_iter().map(|(_, p)| p));
        left = rest;
    }
    out
}

/// The pixels of a part, alone, cropped to their box.
fn crop(img: &Rgba, part: &[(u32, u32)]) -> Rgba {
    let b = box_of(part);
    let mut out = Rgba::new(b[2] - b[0], b[3] - b[1]);
    for &(x, y) in part {
        out.set(x - b[0], y - b[1], img.get(x, y));
    }
    out
}

/// Mirrored left to right.
pub(crate) fn flip(img: &Rgba) -> Rgba {
    let mut out = Rgba::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            out.set(img.width - 1 - x, y, img.get(x, y));
        }
    }
    out
}

/// Each row moved `k` pixels a row right of the row below it, the bottom
/// row kept, on a canvas wide enough for all of it.
pub(crate) fn lean(img: &Rgba, k: f64) -> Rgba {
    let h = img.height;
    if h == 0 {
        return img.clone();
    }
    let reach = k * f64::from(h - 1);
    let extra = reach.abs().ceil() as u32;
    let base = if k < 0.0 { reach.abs() } else { 0.0 };
    let mut out = Rgba::new(img.width + extra, h);
    for y in 0..h {
        let shift = (base + k * f64::from(h - 1 - y)).round() as u32;
        for x in 0..img.width {
            out.set(x + shift, y, img.get(x, y));
        }
    }
    let Some(b) = opaque_box(&out) else {
        return out;
    };
    let whole: Vec<(u32, u32)> = (b[1]..b[3])
        .flat_map(|y| (b[0]..b[2]).map(move |x| (x, y)))
        .collect();
    crop(&out, &whole)
}

/// The object shrunk at one scale both ways to fit `size`, standing on
/// the bottom, centered, by fit's area averaging; lone pixels dropped.
pub(crate) fn shrink(obj: &Rgba, size: [u32; 2]) -> Rgba {
    let [w, h] = size;
    let mut out = Rgba::new(w, h);
    if obj.width == 0 || obj.height == 0 {
        return out;
    }
    // Object pixels per output pixel.
    let f = (f64::from(obj.width) / f64::from(w)).max(f64::from(obj.height) / f64::from(h));
    let (ow, oh) = (f64::from(obj.width) / f, f64::from(obj.height) / f);
    let (ox, oy) = ((f64::from(w) - ow) / 2.0, f64::from(h) - oh);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = ((f64::from(x) - ox) * f, (f64::from(y) - oy) * f);
            if let Some(p) = footprint(obj, sx, sy, f) {
                out.set(x, y, p);
            }
        }
    }
    drop_lone(&mut out);
    out
}

/// How near a colour a `key` step clears when it names no `near`: the
/// distance `gp theme look cut --key` uses.
pub(crate) const KEY_NEAR: u32 = 48;

/// `RRGGBB` or `RRGGBBAA` as a pixel; six digits are solid.
pub(crate) fn color(s: &str) -> Result<[u8; 4], String> {
    let ok = (s.len() == 6 || s.len() == 8) && s.bytes().all(|b| b.is_ascii_hexdigit());
    if !ok {
        return Err(format!("{s:?} is not a colour (RRGGBB or RRGGBBAA)"));
    }
    let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
    Ok([b(0), b(2), b(4), if s.len() == 8 { b(6) } else { 255 }])
}

/// The picture with its backdrop cleared and every other pixel solid.
/// With no colour the backdrop is found as `gp theme fit` finds it
/// (alpha, the key colours, or a flood from the edge over the edge's
/// commonest colour); with one, every pixel within `near` of it (the
/// distance in RGB) is cleared, inside the object too, and a pixel that
/// is wholly clear already stays so. `rim` then clears
/// the object pixels beside the backdrop that are a mix of the two
/// ([`strip_rim`]). With `rim` and no colour, or the colour and `near`
/// 48, this is the first half of [`cut`].
///
/// `inside` is a distance, and None gives what this gave before it was
/// (GitHub issue 119). The flood stops at the object, so backdrop the
/// object encloses (the gaps between a wheel's spokes, a handle's loop)
/// stays solid. With a distance, after the flood and before the rim,
/// every solid pixel within it of the backdrop's colour
/// ([`backdrop_of`]) is cleared wherever it is; the rim's pass then runs
/// over the whole picture as it does without, so the mixed pixels on a
/// hole's edge go as the outer edge's do, by the same rule and as deep.
/// Without `rim` a hole's soft edge stays, as the outer one does. A
/// picture with alpha of its own has no backdrop colour and `inside`
/// clears nothing in it.
pub(crate) fn key(
    img: &Rgba,
    color: Option<[u8; 3]>,
    near: u32,
    rim: bool,
    inside: Option<u32>,
) -> Rgba {
    let (mut clear, bg) = match color {
        Some(k) => {
            let mut out = img.clone();
            let near = i32::try_from(near).unwrap_or(i32::MAX).min(442);
            for p in &mut out.pixels {
                // A pixel an earlier step cleared stays clear, so a second
                // `key` by a colour (a shadow the model drew on the
                // backdrop) takes that colour out of a keyed picture and
                // does not bring the backdrop back as solid black.
                if near_color(*p, k, near) || p[3] == 0 {
                    *p = [0; 4];
                } else {
                    p[3] = 255;
                }
            }
            (out, Some(k))
        }
        None => (clear_background(img), backdrop_of(img)),
    };
    if let (Some(within), Some(bg)) = (inside, bg) {
        let within = i32::try_from(within).unwrap_or(i32::MAX).min(442);
        for p in &mut clear.pixels {
            if p[3] >= 128 && near_color(*p, bg, within) {
                *p = [0; 4];
            }
        }
    }
    if let (true, Some(bg)) = (rim, bg) {
        strip_rim(&mut clear, bg);
    }
    clear
}

/// The backdrop's colour as a `key` step with `auto` takes it for its rim
/// and its `inside`: the commonest colour of the picture's edge
/// ([`edge_color`]: each channel to 16 levels, then the middle of its
/// level, so up to 8 a channel from the colour painted). None for a
/// picture with alpha of its own, whose backdrop is its clear pixels.
pub(crate) fn backdrop_of(img: &Rgba) -> Option<[u8; 3]> {
    if img.pixels.iter().any(|p| p[3] < 128) {
        None
    } else {
        edge_color(img)
    }
}

/// How many solid pixels of a built picture are within `within` of a
/// backdrop's colour (the distance in RGB): backdrop the steps left in.
pub(crate) fn backdrop_left(built: &Rgba, bg: [u8; 3], within: u32) -> usize {
    let within = i32::try_from(within).unwrap_or(i32::MAX).min(442);
    built
        .pixels
        .iter()
        .filter(|p| p[3] >= 128 && near_color(**p, bg, within))
        .count()
}

/// The picture's objects in reading order, each cropped to its outline:
/// the solid pixels' 8-connected parts, a part under a fiftieth of the
/// largest dropped. The second half of [`cut`] with `each`.
pub(crate) fn objects(img: &Rgba) -> Vec<Rgba> {
    reading_order(kept_parts(img))
        .iter()
        .map(|g| crop(img, g))
        .collect()
}

/// The parts that count as objects: the solid pixels' 8-connected parts,
/// less each part under a fiftieth of the largest (a speck). None for a
/// picture with no solid pixel.
fn kept_parts(img: &Rgba) -> Vec<Part> {
    let parts = parts(img);
    let Some(largest) = parts.iter().map(Vec::len).max() else {
        return Vec::new();
    };
    parts
        .into_iter()
        .filter(|p| p.len() * 50 >= largest)
        .collect()
}

/// The picture with its specks clear (the parts that count as no object,
/// [`kept_parts`]) and every other pixel at its own place.
pub(crate) fn without_specks(img: &Rgba) -> Rgba {
    let mut out = Rgba::new(img.width, img.height);
    for (x, y) in kept_parts(img).into_iter().flatten() {
        out.set(x, y, img.get(x, y));
    }
    out
}

/// Every object of the picture together ([`objects`]): the picture
/// cropped to the box that holds them all, each object's pixels at their
/// own place, and every other pixel clear, the specks' too. It is what
/// [`cut`] gives without `each`, by the same lines, and what each
/// [`cut_object`] laid by [`compose`] at its box's corner less the common
/// box's gives, since no two objects share a pixel (GitHub issue 101).
pub(crate) fn cut_objects(img: &Rgba) -> Result<Rgba, String> {
    let all: Part = kept_parts(img).into_iter().flatten().collect();
    if all.is_empty() {
        return Err(
            "every object is asked for and the picture has none: it has no solid pixel".to_owned(),
        );
    }
    Ok(crop(img, &all))
}

/// The `n`-th object of the picture, from 1 ([`objects`]).
pub(crate) fn cut_object(img: &Rgba, n: u32) -> Result<Rgba, String> {
    let mut all = objects(img);
    let have = all.len();
    if n == 0 || n as usize > have {
        return Err(format!(
            "object {n} is asked for and the picture has {have}"
        ));
    }
    Ok(all.swap_remove(n as usize - 1))
}

/// The box `[x, y, w, h]` of the picture, which holds all of it.
pub(crate) fn cut_box(img: &Rgba, [x, y, w, h]: [u32; 4]) -> Result<Rgba, String> {
    let inside = w > 0
        && h > 0
        && x.checked_add(w).is_some_and(|r| r <= img.width)
        && y.checked_add(h).is_some_and(|b| b <= img.height);
    if !inside {
        return Err(format!(
            "the box {x},{y} {w}x{h} is not inside the picture, which is {}x{}",
            img.width, img.height
        ));
    }
    let mut out = Rgba::new(w, h);
    for oy in 0..h {
        for ox in 0..w {
            out.set(ox, oy, img.get(x + ox, y + oy));
        }
    }
    Ok(out)
}

/// Mirrored top to bottom.
pub(crate) fn flip_y(img: &Rgba) -> Rgba {
    let mut out = Rgba::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            out.set(x, img.height - 1 - y, img.get(x, y));
        }
    }
    out
}

/// The picture on a clear canvas of `size`, its top left at `at`; what
/// falls outside the canvas is left off.
/// A picture nudged by hand (GitHub issue 142, `element::Nudge`): its solid
/// pixels' box (alpha 128 or more) scaled by `scale` percent about the
/// box's middle with `area_scale`, then the whole moved `by` pixels, on a
/// clear canvas of the picture's own size; what goes past an edge is cut
/// off. A picture with no solid pixel is only moved.
pub fn nudge(img: &Rgba, by: [i32; 2], scale: u32) -> Rgba {
    let (w, h) = (img.width, img.height);
    let solid: Vec<(u32, u32)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| img.get(x, y)[3] >= 128)
        .collect();
    let scaled = if scale == 100 || solid.is_empty() {
        img.clone()
    } else {
        let [bx, by0, x1, y1] = box_of(&solid);
        let (bw, bh) = (x1 - bx, y1 - by0);
        let mut part = Rgba::new(bw, bh);
        for y in 0..bh {
            for x in 0..bw {
                part.set(x, y, img.get(bx + x, by0 + y));
            }
        }
        let nw = ((u64::from(bw) * u64::from(scale) + 50) / 100).max(1) as u32;
        let nh = ((u64::from(bh) * u64::from(scale) + 50) / 100).max(1) as u32;
        let big = crate::theme_fit::area_scale(&part, nw, nh);
        // The middle stays where it was, in doubled units so an odd
        // difference rounds the same way each time.
        let cx = 2 * i64::from(bx) + i64::from(bw);
        let cy = 2 * i64::from(by0) + i64::from(bh);
        let at = [
            ((cx - i64::from(nw)).div_euclid(2)) as i32,
            ((cy - i64::from(nh)).div_euclid(2)) as i32,
        ];
        pad(&big, [w, h], at)
    };
    pad(&scaled, [w, h], by)
}

pub(crate) fn pad(img: &Rgba, size: [u32; 2], at: [i32; 2]) -> Rgba {
    let mut out = Rgba::new(size[0], size[1]);
    for y in 0..img.height {
        for x in 0..img.width {
            let (ox, oy) = (
                i64::from(x) + i64::from(at[0]),
                i64::from(y) + i64::from(at[1]),
            );
            if ox >= 0 && oy >= 0 && ox < i64::from(size[0]) && oy < i64::from(size[1]) {
                out.set(ox as u32, oy as u32, img.get(x, y));
            }
        }
    }
    out
}

/// The picture's figure, its solid pixels' box (alpha 128 or more),
/// scaled for a box `bw` by `bh`. By height and by box it is one scale
/// both ways: by the box's height, whatever the width comes to, or to fit
/// inside it. By stretch it is two, the width to the box's width and the
/// height to its height, so the figure fills the box and its proportions
/// are the box's. Gives the scaled figure (by `gp theme fit`'s area
/// averaging, [`crate::theme_fit::area_scale`], whatever the form) and
/// where its top left goes from the box's: across, centred (negative
/// where the figure is wider than the box), and down, on the box's bottom
/// row or centred; a stretched figure is the box, at 0, 0. None for a
/// picture with no solid pixel.
///
/// This is how `gp theme generate` stands a pose's figure in its figure
/// box, lifted from its paste, which calls it: the same numbers in the
/// same order, so the same bytes.
pub(crate) fn fit_figure(
    img: &Rgba,
    bw: u32,
    bh: u32,
    by: FitBy,
    stand: Stand,
) -> Option<(Rgba, i64, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for yy in 0..img.height {
        for xx in 0..img.width {
            if img.get(xx, yy)[3] >= 128 {
                x0 = x0.min(xx);
                y0 = y0.min(yy);
                x1 = x1.max(xx + 1);
                y1 = y1.max(yy + 1);
            }
        }
    }
    if !(x1 > x0 && y1 > y0) {
        return None;
    }
    let fig = crate::theme_sheet::crop(img, [x0, y0, x1 - x0, y1 - y0]);
    let mut k = f64::from(bh) / f64::from(fig.height.max(1));
    if by == FitBy::Box {
        k = k.min(f64::from(bw) / f64::from(fig.width.max(1)));
    }
    let (tw, th) = if by == FitBy::Stretch {
        (bw.max(1), bh.max(1))
    } else {
        (
            ((f64::from(fig.width) * k).round() as u32).max(1),
            ((f64::from(fig.height) * k).round() as u32).max(1),
        )
    };
    let dx = (i64::from(bw) - i64::from(tw)) / 2;
    let dy = match stand {
        Stand::Bottom => bh - th.min(bh),
        Stand::Centre => (bh - th.min(bh)) / 2,
    };
    Some((crate::theme_fit::area_scale(&fig, tw, th), dx, dy))
}

/// The picture's figure in a box of `size` ([`fit_figure`]), on a clear
/// canvas of that size: each pixel solid where the scaled figure is half
/// solid or more, clear elsewhere, and what falls outside the box left
/// off. A picture with no solid pixel gives a clear canvas.
pub(crate) fn fit_box(img: &Rgba, size: [u32; 2], by: FitBy, stand: Stand) -> Rgba {
    let mut out = Rgba::new(size[0], size[1]);
    let Some((small, dx, dy)) = fit_figure(img, size[0], size[1], by, stand) else {
        return out;
    };
    for y in 0..small.height {
        for x in 0..small.width {
            let c = small.get(x, y);
            let (ox, oy) = (i64::from(x) + dx, y + dy);
            if c[3] >= 128 && ox >= 0 && ox < i64::from(size[0]) && oy < size[1] {
                out.set(ox as u32, oy, [c[0], c[1], c[2], 255]);
            }
        }
    }
    out
}

/// A canvas of one colour.
#[cfg(test)]
pub(crate) fn fill(canvas: [u32; 2], c: [u8; 4]) -> Rgba {
    let mut out = Rgba::new(canvas[0], canvas[1]);
    out.pixels.fill(c);
    out
}

/// A recolor step's arguments, read: its exact pairs, then the palette
/// rule's parts (docs/formats/theme.md, "Palette rules").
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Recolor {
    /// `(FROM, whether FROM names an alpha, TO, whether TO does)`.
    pub pairs: Vec<([u8; 4], bool, [u8; 4], bool)>,
    /// What saturation and lightness are multiplied by.
    pub saturation: Option<f64>,
    pub lightness: Option<f64>,
    /// A colour mixed in, and how far (0 to 1).
    pub tint: Option<(Rgb, f64)>,
}

impl Recolor {
    /// From the step's fields: pairs of `RRGGBB` or `RRGGBBAA`,
    /// saturation, lightness and tint_amount in thousandths, tint as
    /// `RRGGBB` or empty.
    pub(crate) fn read(
        colors: &[[String; 2]],
        saturation: Option<u32>,
        lightness: Option<u32>,
        tint: &str,
        tint_amount: Option<u32>,
    ) -> Result<Self, String> {
        let mut pairs = Vec::new();
        for [a, b] in colors {
            pairs.push((color(a)?, a.len() == 8, color(b)?, b.len() == 8));
        }
        let part = |v: Option<u32>| v.map(|v| f64::from(v) / 1000.0);
        let tint = if tint.is_empty() {
            None
        } else {
            let [r, g, b, _] = color(tint)?;
            Some((
                Rgb([r, g, b]),
                f64::from(tint_amount.unwrap_or(500)) / 1000.0,
            ))
        };
        Ok(Self {
            pairs,
            saturation: part(saturation),
            lightness: part(lightness),
            tint,
        })
    }
}

/// The picture recoloured, with the meaning a theme's palette rule gives
/// the same words: a pixel one of the pairs names takes its new colour
/// and skips the rest (a FROM of six digits matches whatever the pixel's
/// alpha, which a TO of six digits keeps); every other pixel has its
/// saturation and lightness multiplied in HSL and the tint mixed in. A
/// wholly clear pixel is left as it is.
pub(crate) fn recolor(img: &Rgba, r: &Recolor) -> Rgba {
    let mut out = img.clone();
    for p in &mut out.pixels {
        if p[3] == 0 {
            continue;
        }
        let hit = r
            .pairs
            .iter()
            .find(|(from, with_alpha, ..)| from[..3] == p[..3] && (!with_alpha || from[3] == p[3]));
        if let Some((_, _, to, sets_alpha)) = hit {
            *p = [to[0], to[1], to[2], if *sets_alpha { to[3] } else { p[3] }];
            continue;
        }
        let mut c = Rgb([p[0], p[1], p[2]]);
        if r.saturation.is_some() || r.lightness.is_some() {
            let [h, s, l] = c.hsl();
            c = Rgb::from_hsl([
                h,
                s * r.saturation.unwrap_or(1.0),
                l * r.lightness.unwrap_or(1.0),
            ]);
        }
        if let Some((t, a)) = r.tint {
            c = c.mix(t, a);
        }
        *p = [c.0[0], c.0[1], c.0[2], p[3]];
    }
    out
}

/// `a / b` to the nearest whole number, halves up; `b` above 0.
fn round_div(a: i64, b: i64) -> i64 {
    (2 * a + b).div_euclid(2 * b)
}

/// Pictures laid on a clear canvas of `size` in order, each `(picture,
/// its top left, whether it is a hole)`. A picture is drawn over what is
/// under it by its alpha, in whole numbers; a hole draws nothing and
/// clears the canvas under its solid pixels (alpha 128 or more).
pub(crate) fn compose(size: [u32; 2], layers: &[(&Rgba, [i32; 2], bool)]) -> Rgba {
    let mut out = Rgba::new(size[0], size[1]);
    for (img, at, hole) in layers {
        for y in 0..img.height {
            for x in 0..img.width {
                let (ox, oy) = (
                    i64::from(x) + i64::from(at[0]),
                    i64::from(y) + i64::from(at[1]),
                );
                if ox < 0 || oy < 0 || ox >= i64::from(size[0]) || oy >= i64::from(size[1]) {
                    continue;
                }
                let (ox, oy) = (ox as u32, oy as u32);
                let s = img.get(x, y);
                if *hole {
                    if s[3] >= 128 {
                        out.set(ox, oy, [0; 4]);
                    }
                    continue;
                }
                out.set(ox, oy, over(out.get(ox, oy), s));
            }
        }
    }
    out
}

/// Pixel `s` laid over pixel `d` by its alpha, in whole numbers, each
/// result rounded to the nearest with halves up: gp's one alpha rule,
/// which a `compose` step's layers and a drawing's shapes ([`draw`]) are
/// both laid by. A solid `s` is `s`, and where both are wholly clear `d`
/// is left as it is.
pub(crate) fn over(d: [u8; 4], s: [u8; 4]) -> [u8; 4] {
    let (sa, da) = (i64::from(s[3]), i64::from(d[3]));
    // The alpha over, times 255.
    let oa = sa * 255 + da * (255 - sa);
    if oa == 0 {
        return d;
    }
    let ch = |k: usize| {
        round_div(
            i64::from(s[k]) * sa * 255 + i64::from(d[k]) * da * (255 - sa),
            oa,
        ) as u8
    };
    [ch(0), ch(1), ch(2), round_div(oa, 255) as u8]
}

/// Whether the centre of pixel `(px, py)` is inside or on the ellipse
/// the box `[x, y, w, h]` holds, in whole numbers: with every length
/// doubled the centre is `(2(px - x) + 1, 2(py - y) + 1)`, the ellipse's
/// middle `(w, h)` and its half widths `w` and `h`.
pub(crate) fn in_ellipse([x, y, w, h]: [i64; 4], px: i64, py: i64) -> bool {
    if w <= 0 || h <= 0 {
        return false;
    }
    let (dx, dy) = (2 * (px - x) + 1 - w, 2 * (py - y) + 1 - h);
    dx * dx * h * h + dy * dy * w * w <= w * w * h * h
}

/// Whether pixel `(px, py)` is one a polygon fills: on one of its edges,
/// or inside by the even-odd rule. The points are pixels, so every test
/// is between pixel centres and in whole numbers. Inside is counted on
/// the pixel's row: an edge is crossed when the row is at or under its
/// upper end and above its lower one, and the pixel is inside when an odd
/// number of edges cross the row to its right.
fn in_polygon(points: &[[i64; 2]], px: i64, py: i64) -> bool {
    let mut odd = false;
    for (i, &[x0, y0]) in points.iter().enumerate() {
        let [x1, y1] = points[(i + 1) % points.len()];
        let on_line = (x1 - x0) * (py - y0) == (y1 - y0) * (px - x0);
        if on_line
            && (x0.min(x1)..=x0.max(x1)).contains(&px)
            && (y0.min(y1)..=y0.max(y1)).contains(&py)
        {
            return true;
        }
        let ([xa, ya], [xb, yb]) = if y0 < y1 {
            ([x0, y0], [x1, y1])
        } else {
            ([x1, y1], [x0, y0])
        };
        // The edge's place on this row less the pixel's, times the
        // edge's height, which is above 0.
        if ya <= py && py < yb && (xa - px) * (yb - ya) + (py - ya) * (xb - xa) > 0 {
            odd = !odd;
        }
    }
    odd
}

/// The pixels of a line from one pixel to another by Bresenham's
/// algorithm, walked from `from` and both ends given, each handed to
/// `put` as the top left of a square `width` pixels a side around it:
/// the pixel itself is `(width - 1) / 2` right of and under that corner,
/// so an even width has its odd pixel to the right and below.
fn line(from: [i64; 2], to: [i64; 2], width: i64, put: &mut dyn FnMut(i64, i64)) {
    let ([mut x, mut y], [x1, y1]) = (from, to);
    let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
    let (sx, sy) = (if x < x1 { 1 } else { -1 }, if y < y1 { 1 } else { -1 });
    let mut err = dx + dy;
    let o = (width - 1) / 2;
    loop {
        for j in 0..width {
            for i in 0..width {
                put(x - o + i, y - o + j);
            }
        }
        if x == x1 && y == y1 {
            return;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// A `drawn` source's picture: a clear canvas with the shapes drawn on it
/// in order (docs/formats/element.md, the shape table). Every test of a
/// pixel is in whole numbers and there is no anti-aliasing: a pixel is a
/// shape's or it is not, so one record gives the same bytes anywhere.
///
/// - `fill` sets every pixel of the canvas to its colour, alpha and all.
/// - Every other shape picks its pixels and lays its colour over each of
///   them once, by [`over`]: a solid colour replaces what is there, and
///   one with alpha under 255 is mixed over it. What falls outside the
///   canvas is left off.
/// - `rect` is the pixels of its box; `ellipse` the pixels of its box
///   whose centre is inside or on the ellipse the box holds
///   ([`in_ellipse`]). With an outline, the pixels that are not also in
///   the same shape of the box drawn in by the outline's width on every
///   side take the outline's colour and the rest take `color`.
/// - `line` is Bresenham's line from `from` to `to` ([`line`]), a square
///   of its width at each pixel; `point` is one pixel.
/// - `polygon` is the pixels on the closed line through its points or
///   inside it by the even-odd rule ([`in_polygon`]). With an outline,
///   Bresenham's line along each edge, of the outline's width, takes the
///   outline's colour and the other pixels take `color`.
///
/// - `rounded_rect` is the pixels of its box less its corners'
///   outside its radius, and `arc` the ring of the ellipse its box holds,
///   `width` deep, from `start` to `end` degrees clockwise from three
///   o'clock (`theme_paint`).
///
/// An error names the shape by its place: one whose numbers are wrong
/// ([`Shape::problems`]).
pub(crate) fn draw(canvas: [u32; 2], shapes: &[Shape]) -> Result<Rgba, String> {
    let mut out = Rgba::new(canvas[0], canvas[1]);
    let (w, h) = (i64::from(canvas[0]), i64::from(canvas[1]));
    let wide = |b: [i32; 4]| b.map(i64::from);
    let point = |p: [i32; 2]| p.map(i64::from);
    // A box drawn in by `n` on every side.
    let inset = |[x, y, bw, bh]: [i64; 4], n: i64| [x + n, y + n, bw - 2 * n, bh - 2 * n];
    let none = String::new();
    for (i, s) in shapes.iter().enumerate() {
        if let Some(p) = s.problems().first() {
            return Err(format!("source.draw {} ({}): {p}", i + 1, s.word()));
        }
        // Each pixel of the canvas: 0 not the shape's, 1 its colour's, 2
        // its outline's.
        let mut mask = vec![0u8; out.pixels.len()];
        let mut put = |x: i64, y: i64, v: u8| {
            if x >= 0 && y >= 0 && x < w && y < h {
                mask[(y * w + x) as usize] = v;
            }
        };
        // The pixels of a box that are on the canvas, each given to
        // `part`, which says whose it is.
        let mut boxed = |[x, y, bw, bh]: [i64; 4], part: &dyn Fn(i64, i64) -> u8| {
            for py in y.max(0)..(y + bh).min(h) {
                for px in x.max(0)..(x + bw).min(w) {
                    put(px, py, part(px, py));
                }
            }
        };
        let (c, outline) = match s {
            Shape::Fill { color: c } => {
                out.pixels.fill(color(c)?);
                continue;
            }
            Shape::Rect {
                at,
                color,
                outline,
                outline_width,
            } => {
                let b = wide(*at);
                let [ix, iy, iw, ih] = inset(b, i64::from(outline_width.unwrap_or(1)));
                let ring = !outline.is_empty();
                boxed(b, &|px, py| {
                    let inner = px >= ix && py >= iy && px < ix + iw && py < iy + ih;
                    if ring && !inner { 2 } else { 1 }
                });
                (color, outline)
            }
            Shape::Ellipse {
                at,
                color,
                outline,
                outline_width,
            } => {
                let b = wide(*at);
                let inner = inset(b, i64::from(outline_width.unwrap_or(1)));
                let ring = !outline.is_empty();
                boxed(b, &|px, py| {
                    if !in_ellipse(b, px, py) {
                        0
                    } else if ring && !in_ellipse(inner, px, py) {
                        2
                    } else {
                        1
                    }
                });
                (color, outline)
            }
            Shape::Line {
                from,
                to,
                width,
                color,
            } => {
                line(point(*from), point(*to), i64::from(*width), &mut |x, y| {
                    put(x, y, 1);
                });
                (color, &none)
            }
            Shape::Point { at, color } => {
                put(i64::from(at[0]), i64::from(at[1]), 1);
                (color, &none)
            }
            Shape::Polygon {
                points,
                color,
                outline,
                outline_width,
            } => {
                let pts: Vec<[i64; 2]> = points.iter().map(|p| point(*p)).collect();
                let low = |k: usize| pts.iter().map(|p| p[k]).min().unwrap_or(0);
                let high = |k: usize| pts.iter().map(|p| p[k]).max().unwrap_or(-1);
                let around = [low(0), low(1), high(0) - low(0) + 1, high(1) - low(1) + 1];
                boxed(around, &|px, py| u8::from(in_polygon(&pts, px, py)));
                if !outline.is_empty() {
                    let width = i64::from(outline_width.unwrap_or(1));
                    for (k, from) in pts.iter().enumerate() {
                        line(*from, pts[(k + 1) % pts.len()], width, &mut |x, y| {
                            put(x, y, 2);
                        });
                    }
                }
                (color, outline)
            }
            Shape::RoundedRect { at, radius, color } => {
                let b = wide(*at);
                let r = i64::from(*radius);
                boxed(b, &|px, py| {
                    u8::from(crate::theme_paint::in_rounded_rect(b, r, px, py))
                });
                (color, &none)
            }
            Shape::Arc {
                at,
                start,
                end,
                width,
                color,
            } => {
                let b = wide(*at);
                let (s0, s1, wd) = (i64::from(*start), i64::from(*end), i64::from(*width));
                boxed(b, &|px, py| {
                    u8::from(crate::theme_paint::on_arc(b, s0, s1, wd, px, py))
                });
                (color, &none)
            }
        };
        let fill = color(c)?;
        let ring = if outline.is_empty() {
            fill
        } else {
            color(outline)?
        };
        for (p, m) in out.pixels.iter_mut().zip(&mask) {
            match m {
                1 => *p = over(*p, fill),
                2 => *p = over(*p, ring),
                _ => {}
            }
        }
    }
    Ok(out)
}

/// The picture laid side by side and row by row from the top left to
/// fill `size`. With `mirror` every other column of copies is mirrored
/// left to right and every other row of copies top to bottom, so each
/// copy meets its neighbour on the same edge.
pub(crate) fn tile(img: &Rgba, size: [u32; 2], mirror: bool) -> Rgba {
    let mut out = Rgba::new(size[0], size[1]);
    if img.width == 0 || img.height == 0 {
        return out;
    }
    for y in 0..size[1] {
        for x in 0..size[0] {
            let (mut sx, mut sy) = (x % img.width, y % img.height);
            if mirror && (x / img.width) % 2 == 1 {
                sx = img.width - 1 - sx;
            }
            if mirror && (y / img.height) % 2 == 1 {
                sy = img.height - 1 - sy;
            }
            out.set(x, y, img.get(sx, sy));
        }
    }
    out
}

/// The sine of `x` half turns (`sin(pi x)`), by folding `x` into a
/// quarter turn and a fixed polynomial: the same bits on every machine,
/// which the platform's `sin` does not promise. Within 1e-11.
pub(crate) fn sin_pi(x: f64) -> f64 {
    // Into [-1, 1), then onto [-1/2, 1/2] by the sine's own symmetry.
    let mut r = x - 2.0 * ((x + 1.0) / 2.0).floor();
    if r > 0.5 {
        r = 1.0 - r;
    } else if r < -0.5 {
        r = -1.0 - r;
    }
    let t = std::f64::consts::PI * r;
    let t2 = t * t;
    // t - t^3/3! + t^5/5! ... to t^17, from the inside out.
    let mut s = 1.0;
    for k in [17.0, 15.0, 13.0, 11.0, 9.0, 7.0, 5.0, 3.0] {
        s = 1.0 - s * t2 / (k * (k - 1.0));
    }
    t * s
}

/// A filter's weight at `x` source pixels from an output pixel's centre,
/// and how far it reaches.
fn kernel(filter: Filter, x: f64) -> f64 {
    let x = x.abs();
    match filter {
        Filter::Bilinear if x < 1.0 => 1.0 - x,
        Filter::Lanczos3 if x == 0.0 => 1.0,
        Filter::Lanczos3 if x < 3.0 => {
            let pi = std::f64::consts::PI;
            3.0 * sin_pi(x) * sin_pi(x / 3.0) / (pi * pi * x * x)
        }
        _ => 0.0,
    }
}

/// What a weight's whole number stands for when it is not a count of
/// pixels: weights along one line add up to this.
const WEIGHT_ONE: i64 = 1 << 14;

/// One output pixel's source pixels along a line: the first, and each
/// one's weight.
type Taps = (u32, Vec<i64>);

/// The weights of each of `n_out` output pixels over `n_in` source
/// pixels along one line, and what they add up to.
///
/// `box` is exact: each source pixel weighs the length of it the output
/// pixel covers, in units of `1/n_out` of a pixel, so the weights add up
/// to `n_in`. `bilinear` and `lanczos3` sample their kernel at each source
/// pixel's centre, the kernel stretched by the scale when shrinking,
/// source pixels off the edge left out, and are rounded to whole numbers
/// that add up to [`WEIGHT_ONE`] (what rounding leaves over goes to the
/// largest).
fn taps(filter: Filter, n_in: u32, n_out: u32) -> (Vec<Taps>, i64) {
    if filter == Filter::Box {
        let (ni, no) = (i64::from(n_in), i64::from(n_out));
        let all = (0..no)
            .map(|i| {
                let (a, b) = (i * ni, (i + 1) * ni);
                let first = a / no;
                let last = (b - 1) / no;
                let w = (first..=last)
                    .map(|j| b.min((j + 1) * no) - a.max(j * no))
                    .collect();
                (first as u32, w)
            })
            .collect();
        return (all, ni);
    }
    let scale = f64::from(n_in) / f64::from(n_out);
    let stretch = scale.max(1.0);
    let reach = stretch * if filter == Filter::Lanczos3 { 3.0 } else { 1.0 };
    let all = (0..n_out)
        .map(|i| {
            let centre = (f64::from(i) + 0.5) * scale;
            let first = ((centre - reach).floor() as i64).max(0);
            let last = ((centre + reach).ceil() as i64).min(i64::from(n_in) - 1);
            let real: Vec<f64> = (first..=last)
                .map(|j| kernel(filter, (j as f64 + 0.5 - centre) / stretch))
                .collect();
            let sum: f64 = real.iter().sum();
            let mut w: Vec<i64> = real
                .iter()
                .map(|v| (v / sum * WEIGHT_ONE as f64).round() as i64)
                .collect();
            let over = WEIGHT_ONE - w.iter().sum::<i64>();
            let mut top = 0;
            for (k, v) in w.iter().enumerate() {
                if *v > w[top] {
                    top = k;
                }
            }
            w[top] += over;
            (first as u32, w)
        })
        .collect();
    (all, WEIGHT_ONE)
}

/// The picture at exactly `size`, by a named filter.
///
/// - `nearest`: the source pixel under each output pixel's centre.
/// - `box`: the mean of the source pixels each output pixel covers, by
///   the area of each it covers.
/// - `bilinear`, `lanczos3`: the kernel of that name, across then down.
/// - `area_hard`: [`shrink`], which keeps the picture's proportions.
///
/// `box`, `bilinear` and `lanczos3` weigh each pixel's colour by its
/// alpha, so a clear pixel's colour never bleeds into a solid one, and
/// work in whole numbers once the weights are made ([`taps`]). A pixel
/// whose alpha comes out 0 is wholly clear.
pub(crate) fn scale(img: &Rgba, size: [u32; 2], filter: Filter) -> Rgba {
    let [w, h] = size;
    if img.width == 0 || img.height == 0 || w == 0 || h == 0 {
        return Rgba::new(w, h);
    }
    match filter {
        Filter::AreaHard => return shrink(img, size),
        Filter::Nearest => {
            let mut out = Rgba::new(w, h);
            let at = |i: u32, n_in: u32, n_out: u32| {
                ((2 * u64::from(i) + 1) * u64::from(n_in) / (2 * u64::from(n_out))) as u32
            };
            for y in 0..h {
                for x in 0..w {
                    out.set(x, y, img.get(at(x, img.width, w), at(y, img.height, h)));
                }
            }
            return out;
        }
        Filter::Box | Filter::Bilinear | Filter::Lanczos3 => {}
    }
    let (across, one_x) = taps(filter, img.width, w);
    let (down, one_y) = taps(filter, img.height, h);
    // Across: each source row to `w` sums of colour times alpha, and of
    // alpha, times `one_x`.
    let mut rows: Vec<[i64; 4]> = vec![[0; 4]; (w * img.height) as usize];
    for y in 0..img.height {
        for (x, (first, weights)) in across.iter().enumerate() {
            let mut acc = [0i64; 4];
            for (k, wt) in weights.iter().enumerate() {
                let p = img.get(first + k as u32, y);
                let a = i64::from(p[3]);
                for c in 0..3 {
                    acc[c] += wt * i64::from(p[c]) * a;
                }
                acc[3] += wt * a;
            }
            rows[(y * w) as usize + x] = acc;
        }
    }
    let mut out = Rgba::new(w, h);
    let one = one_x * one_y;
    for (y, (first, weights)) in down.iter().enumerate() {
        for x in 0..w {
            let mut acc = [0i64; 4];
            for (k, wt) in weights.iter().enumerate() {
                let r = rows[((first + k as u32) * w + x) as usize];
                for c in 0..4 {
                    acc[c] += wt * r[c];
                }
            }
            let alpha = round_div(acc[3], one).clamp(0, 255);
            if alpha == 0 || acc[3] <= 0 {
                continue;
            }
            let ch = |c: usize| round_div(acc[c], acc[3]).clamp(0, 255) as u8;
            out.set(x, y as u32, [ch(0), ch(1), ch(2), alpha as u8]);
        }
    }
    out
}

/// How two pictures differ.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub(crate) struct Diff {
    /// The pixels that are not the same, counted over a canvas that holds
    /// both from their top left; where one picture has no pixel it counts
    /// as clear.
    pub pixels: u64,
    /// That as a share of the canvas's pixels, in hundredths of a percent
    /// rounded (so 12.34).
    pub percent: f64,
    /// The mean difference of a channel (red, green, blue, alpha; 0 to
    /// 255) over the whole canvas, in hundredths rounded.
    pub mean: f64,
}

/// How `a` and `b` differ; `pixels` 0 only for two pictures of one size
/// with every pixel the same.
pub(crate) fn diff(a: &Rgba, b: &Rgba) -> Diff {
    let (w, h) = (a.width.max(b.width), a.height.max(b.height));
    let (mut pixels, mut sum) = (0u64, 0u64);
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.get(x, y), b.get(x, y));
            let inside = |i: &Rgba| x < i.width && y < i.height;
            if p != q || inside(a) != inside(b) {
                pixels += 1;
            }
            for c in 0..4 {
                sum += u64::from(p[c].abs_diff(q[c]));
            }
        }
    }
    let total = u64::from(w) * u64::from(h);
    let hundredths = |n: u64, d: u64| {
        if d == 0 {
            0.0
        } else {
            ((n * 200 + d) / (2 * d)) as f64 / 100.0
        }
    };
    Diff {
        pixels,
        percent: hundredths(pixels * 100, total),
        mean: hundredths(sum, total * 4),
    }
}

/// Pictures by name.
pub(crate) type Pictures = BTreeMap<String, Rgba>;

/// What runs a `script` step: given the step and the pictures there are,
/// the pictures it wrote by name, in its outputs' order.
pub(crate) type ScriptRunner<'a> =
    &'a mut dyn FnMut(&Step, &Pictures) -> Result<Vec<(String, Rgba)>, String>;

/// A record's steps run in order, with no script among them: see
/// [`run_with`].
pub(crate) fn run(
    steps: &[Step],
    start: Option<&Rgba>,
    inputs: &Pictures,
) -> Result<Pictures, String> {
    run_with(steps, start, inputs, &mut |_, _| {
        Err("a script step is run by gp theme element build and check".to_owned())
    })
}

/// A record's steps run in order. `start` is the source's picture (a
/// derived source's first input), named `source`; `inputs` are a derived
/// source's, by name. A step takes the picture its `on` names, or with
/// none the step before's result (`start` for the first), and its result
/// goes by its `as`. A script step is handed to `script` and its outputs
/// become pictures by their names, the first of them what the next step
/// takes. Gives every picture by name: `source`, the inputs and each
/// named result. An error names the step by its number and op.
pub(crate) fn run_with(
    steps: &[Step],
    start: Option<&Rgba>,
    inputs: &Pictures,
    script: ScriptRunner,
) -> Result<Pictures, String> {
    let mut named = inputs.clone();
    let mut current: Option<Rgba> = start.cloned();
    if let Some(s) = start {
        named.insert(SOURCE.to_owned(), s.clone());
    }
    for (i, step) in steps.iter().enumerate() {
        let here = |e: String| format!("step {} ({}): {e}", i + 1, step.op());
        let pick = |name: &str| -> Result<&Rgba, String> {
            named
                .get(name)
                .ok_or_else(|| format!("{name:?} names no picture made before it"))
        };
        let taken = || -> Result<&Rgba, String> {
            match step.on() {
                "" => current
                    .as_ref()
                    .ok_or_else(|| "it names no picture (`on`) and nothing comes before it".into()),
                on => pick(on),
            }
        };
        let made: Rgba = match step {
            Step::Key {
                color: c,
                near,
                rim,
                inside,
                inside_within,
                ..
            } => {
                let inside = inside.then(|| inside_within.unwrap_or(KEY_INSIDE));
                let k = match c.as_str() {
                    "auto" => None,
                    c => {
                        let [r, g, b, _] = color(c).map_err(here)?;
                        Some([r, g, b])
                    }
                };
                key(
                    taken().map_err(here)?,
                    k,
                    near.unwrap_or(KEY_NEAR),
                    *rim,
                    inside,
                )
            }
            Step::Cut {
                rect,
                object,
                objects,
                ..
            } => {
                let img = taken().map_err(here)?;
                match (rect, object, objects) {
                    (Some(b), None, None) => cut_box(img, *b),
                    (None, Some(n), None) => cut_object(img, *n),
                    (None, None, Some(Objects::All)) => cut_objects(img),
                    _ => Err(CUT_ONE_OF.to_owned()),
                }
                .map_err(here)?
            }
            Step::Scale { size, filter, .. } => scale(taken().map_err(here)?, *size, *filter),
            Step::Flip { across, .. } => {
                let img = taken().map_err(here)?;
                match across {
                    Across::X => flip(img),
                    Across::Y => flip_y(img),
                }
            }
            Step::Lean { thousandths, .. } => {
                lean(taken().map_err(here)?, f64::from(*thousandths) / 1000.0)
            }
            Step::Pad { size, at, .. } => pad(taken().map_err(here)?, *size, *at),
            Step::FitBox {
                size, by, stand, ..
            } => fit_box(taken().map_err(here)?, *size, *by, *stand),
            Step::Recolor {
                colors,
                saturation,
                lightness,
                tint,
                tint_amount,
                ..
            } => {
                let r = Recolor::read(colors, *saturation, *lightness, tint, *tint_amount)
                    .map_err(here)?;
                recolor(taken().map_err(here)?, &r)
            }
            Step::Compose { size, layers, .. } => {
                let mut laid = Vec::new();
                for l in layers {
                    laid.push((pick(&l.picture).map_err(here)?, l.at, l.hole));
                }
                compose(*size, &laid)
            }
            Step::Tile { size, mirror, .. } => tile(taken().map_err(here)?, *size, *mirror),
            Step::Mask { by, at, clear, .. } => {
                let img = taken().map_err(here)?;
                crate::theme_paint::mask(img, pick(by).map_err(here)?, *at, *clear)
            }
            Step::Gradient {
                from,
                to,
                across,
                rect,
                ..
            } => crate::theme_paint::gradient(taken().map_err(here)?, from, to, *across, *rect)
                .map_err(here)?,
            Step::Noise {
                seed, amount, mono, ..
            } => crate::theme_paint::noise(taken().map_err(here)?, *seed, *amount, *mono),
            Step::Palette { colors, .. } => {
                crate::theme_paint::palette(taken().map_err(here)?, colors).map_err(here)?
            }
            Step::Script { .. } => {
                let wrote = script(step, &named).map_err(here)?;
                let Some((_, first)) = wrote.first() else {
                    return Err(here("it wrote no picture".to_owned()));
                };
                current = Some(first.clone());
                named.extend(wrote);
                continue;
            }
        };
        if !step.name().is_empty() {
            named.insert(step.name().to_owned(), made.clone());
        }
        current = Some(made);
    }
    Ok(named)
}

#[cfg(test)]
mod tests {
    use gp_mcp::element::Layer;

    use super::*;

    const R: [u8; 4] = [200, 0, 0, 255];
    const G: [u8; 4] = [0, 200, 0, 255];
    const B: [u8; 4] = [0, 0, 200, 255];
    const W: [u8; 4] = [255, 255, 255, 255];
    const O: [u8; 4] = [0; 4];

    /// A picture from rows of pixels.
    fn pic(rows: &[&[[u8; 4]]]) -> Rgba {
        let mut img = Rgba::new(rows[0].len() as u32, rows.len() as u32);
        for (y, row) in rows.iter().enumerate() {
            for (x, p) in row.iter().enumerate() {
                img.set(x as u32, y as u32, *p);
            }
        }
        img
    }

    /// A picture's rows of pixels.
    fn rows(img: &Rgba) -> Vec<Vec<[u8; 4]>> {
        (0..img.height)
            .map(|y| (0..img.width).map(|x| img.get(x, y)).collect())
            .collect()
    }

    /// A white sheet 40 by 20 with a red 10 by 10 object at (4, 8), a
    /// blue 10 by 10 one at (24, 4), higher, and one black speck.
    fn sheet() -> Rgba {
        let mut img = fill([40, 20], W);
        for y in 0..10 {
            for x in 0..10 {
                img.set(4 + x, 8 + y, R);
                img.set(24 + x, 4 + y, B);
            }
        }
        img.set(38, 18, [0, 0, 0, 255]);
        img
    }

    /// `key`: by colour, every pixel within `near` is cleared, inside the
    /// object too, and the rest made solid; with no colour the backdrop
    /// is flooded from the edge, so the same colour inside stays.
    #[test]
    fn key_clears_the_backdrop_by_colour_or_by_a_flood_from_the_edge() {
        let near_white = [250, 250, 250, 255];
        let img = pic(&[
            &[W, W, W, W, W],
            &[W, R, R, R, W],
            &[W, R, near_white, R, W],
            &[W, R, R, [200, 0, 0, 90], W],
            &[W, W, W, W, W],
        ]);
        let by_colour = key(&img, Some([255, 255, 255]), 48, false, None);
        assert_eq!(
            rows(&by_colour),
            [
                vec![O, O, O, O, O],
                vec![O, R, R, R, O],
                vec![O, R, O, R, O],
                vec![O, R, R, R, O],
                vec![O, O, O, O, O],
            ]
        );
        // A `near` under the pocket's distance from white leaves it.
        let tight = key(&img, Some([255, 255, 255]), 5, false, None);
        assert_eq!(tight.get(2, 2), near_white);
        assert_eq!(tight.get(0, 0), O);
        // The flood from the edge: the pocket is not reached.
        let solid = pic(&[
            &[W, W, W, W, W],
            &[W, R, R, R, W],
            &[W, R, W, R, W],
            &[W, R, R, R, W],
            &[W, W, W, W, W],
        ]);
        let auto = key(&solid, None, 48, false, None);
        assert_eq!(
            rows(&auto),
            [
                vec![O, O, O, O, O],
                vec![O, R, R, R, O],
                vec![O, R, W, R, O],
                vec![O, R, R, R, O],
                vec![O, O, O, O, O],
            ]
        );
        // `rim` takes the pixels that are a mix of the object and the
        // backdrop: a pink ring round a red square on white.
        let pink = [228, 128, 128, 255];
        let mut soft = fill([9, 9], W);
        for y in 2..7 {
            for x in 2..7 {
                soft.set(x, y, pink);
            }
        }
        for y in 3..6 {
            for x in 3..6 {
                soft.set(x, y, R);
            }
        }
        let kept = key(&soft, None, 48, false, None);
        assert_eq!(opaque_box(&kept), Some([2, 2, 7, 7]));
        let rimless = key(&soft, None, 48, true, None);
        assert_eq!(opaque_box(&rimless), Some([3, 3, 6, 6]));
        assert!(rimless.pixels.iter().all(|p| *p == O || *p == R));
    }

    /// An 11 by 11 picture of a ring on a flat backdrop: the backdrop on
    /// the outer row, a green band two wide, then inside it a row of
    /// `soft` (the hole's edge as a model paints it, half the band's
    /// colour and half the backdrop's) round 3 by 3 of the backdrop.
    /// `at` says what each place holds: 0 outside, 1 the band, 2 the soft
    /// row, 3 the hole.
    fn ring(at: impl Fn(u8) -> [u8; 4]) -> Rgba {
        let mut img = Rgba::new(11, 11);
        for y in 0..11u32 {
            for x in 0..11u32 {
                let d = x.min(y).min(10 - x).min(10 - y);
                img.set(x, y, at(d.min(4) as u8));
            }
        }
        img
    }

    const BAND: [u8; 4] = [0, 120, 0, 255];

    /// GitHub issue 119: the flood from the rim stops at the object, so
    /// the backdrop a ring encloses stays solid; with `inside` it is
    /// cleared, and `rim` then takes the hole's soft edge as it takes the
    /// outer one. On a model's magenta (off the sheet's key, so the
    /// wherever-it-is rule for the exact key does not take it) and on
    /// white, which is the plain flood. A step without the field gives
    /// the pixels it gave before, by `key` and by a record's step.
    /// A `key` by a colour after another `key`: what the first cleared
    /// stays clear, the colour named goes, and the rest is solid.
    #[test]
    fn a_second_key_by_a_colour_keeps_what_the_first_cleared() {
        let mut img = Rgba::new(3, 1);
        img.set(0, 0, [0, 0, 0, 0]);
        img.set(1, 0, [170, 12, 100, 255]);
        img.set(2, 0, [220, 140, 20, 200]);
        let out = key(&img, Some([172, 12, 100]), 64, false, None);
        assert_eq!(out.get(0, 0), [0; 4]);
        assert_eq!(out.get(1, 0), [0; 4]);
        assert_eq!(out.get(2, 0), [220, 140, 20, 255]);
    }

    #[test]
    fn key_with_inside_clears_the_backdrop_a_ring_encloses_and_without_it_is_as_it_was() {
        let magenta = [255, 30, 255, 255];
        for (ground, soft) in [(magenta, [128, 75, 128, 255]), (W, [128, 188, 128, 255])] {
            let painted = |hole: [u8; 4], edge: [u8; 4]| {
                ring(|d| match d {
                    0 => O,
                    1 | 2 => BAND,
                    3 => edge,
                    _ => hole,
                })
            };
            let img = ring(|d| match d {
                0 => ground,
                1 | 2 => BAND,
                3 => soft,
                _ => ground,
            });
            // Without the field: only what the flood reaches is clear,
            // with the rim and without, and the hole is the backdrop.
            let before = painted(ground, soft);
            for rim in [false, true] {
                assert_eq!(rows(&key(&img, None, KEY_NEAR, rim, None)), rows(&before));
            }
            assert_eq!(before.get(5, 5), ground);
            // With it and no rim the hole is clear and its soft row
            // stays; with the rim the soft row goes too and the band is
            // whole.
            let holed = key(&img, None, KEY_NEAR, false, Some(KEY_INSIDE));
            assert_eq!(rows(&holed), rows(&painted(O, soft)));
            let clean = key(&img, None, KEY_NEAR, true, Some(KEY_INSIDE));
            assert_eq!(rows(&clean), rows(&painted(O, O)));
            assert_eq!(
                clean.pixels.iter().filter(|p| **p == BAND).count(),
                9 * 9 - 5 * 5
            );
            assert!(clean.pixels.iter().all(|p| *p == O || *p == BAND));
            // What is left of the backdrop, counted as a candidate's
            // line counts it.
            let bg = backdrop_of(&img).unwrap();
            assert_eq!(backdrop_left(&before, bg, KEY_INSIDE), 9);
            assert_eq!(backdrop_left(&clean, bg, KEY_INSIDE), 0);
            // A record's step: without the field the same pixels as
            // before it was, with it the clear hole.
            let step = |inside: bool, inside_within: Option<u32>| Step::Key {
                on: String::new(),
                name: "keyed".into(),
                color: "auto".into(),
                near: None,
                rim: true,
                inside,
                inside_within,
            };
            let built = |s: Step| run(&[s], Some(&img), &Pictures::new()).unwrap()["keyed"].clone();
            assert_eq!(rows(&built(step(false, None))), rows(&before));
            assert_eq!(rows(&built(step(true, None))), rows(&clean));
            // A distance under the hole's own from the edge's colour
            // (the edge's colour is the middle of a level of 16, so the
            // painted backdrop is up to 8 a channel from it) clears none.
            assert_eq!(rows(&built(step(true, Some(4)))), rows(&before));
        }
        // A picture with alpha of its own has no backdrop colour: the
        // hole it paints solid stays.
        let cut_out = ring(|d| match d {
            0 => O,
            1 | 2 => BAND,
            _ => magenta,
        });
        assert_eq!(backdrop_of(&cut_out), None);
        assert_eq!(
            rows(&key(&cut_out, None, KEY_NEAR, true, Some(KEY_INSIDE))),
            rows(&cut_out)
        );
    }

    /// `inside` goes by its distance: a patch of the object's own colour
    /// 50 from the backdrop's, which the flood would take if it reached
    /// it, is kept at the 48 a step has when it names none, and cleared
    /// only by a step that asks for 51 or more.
    #[test]
    fn inside_leaves_the_objects_own_colour_that_is_outside_its_distance() {
        let magenta = [255, 30, 255, 255];
        let pink = [248, 74, 248, 255];
        let mut img = fill([9, 9], magenta);
        for y in 1..8 {
            for x in 1..8 {
                let patch = (3..6).contains(&x) && (3..6).contains(&y);
                img.set(x, y, if patch { pink } else { BAND });
            }
        }
        assert_eq!(backdrop_of(&img), Some([248, 24, 248]));
        assert!(!near_color(pink, [248, 24, 248], 50));
        assert!(near_color(pink, [248, 24, 248], 51));
        let plain = key(&img, None, KEY_NEAR, true, None);
        assert_eq!(opaque_box(&plain), Some([1, 1, 8, 8]));
        assert_eq!(plain.get(4, 4), pink);
        assert_eq!(plain.pixels.iter().filter(|p| **p == pink).count(), 9);
        let kept = key(&img, None, KEY_NEAR, true, Some(KEY_INSIDE));
        assert_eq!(rows(&kept), rows(&plain));
        let eaten = key(&img, None, KEY_NEAR, true, Some(51));
        assert_eq!(eaten.pixels.iter().filter(|p| **p == pink).count(), 0);
        assert_eq!(eaten.get(4, 4), O);
        assert_eq!(eaten.pixels.iter().filter(|p| **p == BAND).count(), 40);
    }

    /// The case the issue was seen on, made up: a flat pure magenta
    /// backdrop, a dark brown object 11 by 11, and inside it 7 by 7 of
    /// backdrop as a model leaves it between two dark parts: a soft row
    /// against the brown, then a row of the far end of the drift (240,
    /// 40, 220), then 3 by 3 of its middle (245, 25, 235). None of it is
    /// the sheet's exact key, so nothing clears it without `inside`. The
    /// middle is 22 from the backdrop's colour and the far end 44, so 32
    /// clears only the middle and leaves the rest to the rim's three
    /// passes, which do not reach the soft row's corners; the 48 a step
    /// has when it names none clears both and the rim then takes the
    /// whole soft row. The brown is whole either way.
    #[test]
    fn inside_at_its_own_distance_clears_a_drifted_patch_between_dark_parts() {
        let brown = [60, 35, 20, 255];
        let (mid, far, soft) = (
            [245, 25, 235, 255],
            [240, 40, 220, 255],
            [154, 22, 134, 255],
        );
        let mut img = fill([13, 13], [255, 0, 255, 255]);
        for y in 1..12u32 {
            for x in 1..12u32 {
                let d = x.min(y).min(12 - x).min(12 - y);
                img.set(
                    x,
                    y,
                    match d {
                        1 | 2 => brown,
                        3 => soft,
                        4 => far,
                        _ => mid,
                    },
                );
            }
        }
        let bg = backdrop_of(&img).unwrap();
        assert_eq!(bg, [248, 8, 248]);
        for (p, first) in [(mid, 22), (far, 44)] {
            assert!(!near_color(p, bg, first - 1), "{p:?}");
            assert!(near_color(p, bg, first), "{p:?}");
        }
        let count = |img: &Rgba, c: [u8; 4]| img.pixels.iter().filter(|p| **p == c).count();
        let other = |img: &Rgba| {
            img.pixels
                .iter()
                .filter(|p| p[3] != 0 && **p != brown)
                .count()
        };
        // Without `inside` the 49 pixels stay, with the rim too.
        let plain = key(&img, None, KEY_NEAR, true, None);
        assert_eq!((count(&plain, brown), other(&plain)), (72, 49));
        // At 32 and no rim only the middle goes.
        let tight = key(&img, None, KEY_NEAR, false, Some(32));
        assert_eq!(
            (count(&tight, mid), count(&tight, far), count(&tight, soft)),
            (0, 16, 24)
        );
        // At 32 the rim then works inward three deep and stops short.
        let tight = key(&img, None, KEY_NEAR, true, Some(32));
        assert_eq!((count(&tight, brown), other(&tight)), (72, 4));
        assert_eq!(tight.get(3, 3), soft);
        // At the step's own distance both go, and the rim takes the
        // soft row whole.
        assert_eq!(KEY_INSIDE, 48);
        let own = key(&img, None, KEY_NEAR, false, Some(KEY_INSIDE));
        assert_eq!(
            (count(&own, mid), count(&own, far), count(&own, soft)),
            (0, 0, 24)
        );
        let clean = key(&img, None, KEY_NEAR, true, Some(KEY_INSIDE));
        assert_eq!((count(&clean, brown), other(&clean)), (72, 0));
        assert_eq!(backdrop_left(&plain, bg, KEY_INSIDE), 25);
        assert_eq!(backdrop_left(&clean, bg, KEY_INSIDE), 0);
    }

    /// The moved cut is the key and the objects together: `gp theme look
    /// cut --each` gives what a `key` step with `rim` and a `cut` step by
    /// object give, with a colour and without.
    #[test]
    fn key_then_cut_by_object_is_what_look_cut_gives_for_each_object() {
        let img = sheet();
        for k in [None, Some([255, 255, 255])] {
            let whole = cut(&img, k, true);
            assert_eq!(whole.len(), 2);
            let keyed = key(&img, k, KEY_NEAR, true, None);
            assert_eq!(objects(&keyed), whole);
            for (n, want) in whole.iter().enumerate() {
                assert_eq!(&cut_object(&keyed, n as u32 + 1).unwrap(), want);
            }
        }
    }

    /// `cut`: a box by its corner and size, and the N-th object in
    /// reading order with the speck dropped; a box that leaves the
    /// picture and an object there isn't are refused.
    #[test]
    fn cut_takes_a_box_or_the_nth_object_in_reading_order() {
        let img = pic(&[&[R, G, B], &[W, O, R], &[G, B, W]]);
        assert_eq!(
            rows(&cut_box(&img, [1, 0, 2, 2]).unwrap()),
            [vec![G, B], vec![O, R]]
        );
        assert_eq!(cut_box(&img, [0, 0, 3, 3]).unwrap(), img);
        let e = cut_box(&img, [2, 2, 2, 1]).unwrap_err();
        assert_eq!(e, "the box 2,2 2x1 is not inside the picture, which is 3x3");
        assert!(cut_box(&img, [0, 0, 0, 1]).is_err());
        let keyed = key(&sheet(), None, KEY_NEAR, false, None);
        // The blue one is higher and its rows overlap the red one's, so
        // they are one row of objects, read left to right.
        let first = cut_object(&keyed, 1).unwrap();
        assert_eq!((first.width, first.height), (10, 10));
        assert!(first.pixels.iter().all(|p| *p == R));
        let second = cut_object(&keyed, 2).unwrap();
        assert!(second.pixels.iter().all(|p| *p == B));
        assert_eq!(
            cut_object(&keyed, 3).unwrap_err(),
            "object 3 is asked for and the picture has 2"
        );
        assert!(cut_object(&keyed, 0).is_err());
    }

    /// A made-up picture of shards on a clear ground, 60 by 40: a large
    /// red one, a blue one whose box overlaps the red one's without a
    /// shared or touching pixel, a green one apart, a half-solid one
    /// (alpha 128), and two specks under a fiftieth of the largest, one
    /// of them outside the box the objects share.
    fn shards() -> Rgba {
        let mut img = Rgba::new(60, 40);
        // Red: an L, 20 wide and 20 tall, 3 thick: 111 pixels.
        for i in 0..20 {
            for t in 0..3 {
                img.set(10 + t, 8 + i, R);
                img.set(10 + i, 25 + t, R);
            }
        }
        // Blue, inside the L's box and two pixels clear of it.
        for y in 10..22 {
            for x in 16..28 {
                img.set(x, y, B);
            }
        }
        for y in 5..9 {
            for x in 40..50 {
                img.set(x, y, G);
            }
        }
        for y in 30..34 {
            for x in 44..52 {
                img.set(x, y, [10, 20, 30, 128]);
            }
        }
        // Specks: one between the objects, one outside their box.
        img.set(35, 20, W);
        img.set(2, 38, W);
        img.set(3, 38, W);
        img
    }

    /// The cuts by number laid back by `compose`, each at its box's
    /// corner less the corner of the box that holds them all, on a canvas
    /// of that box's size: what a record did by hand before
    /// `objects = "all"`.
    fn cuts_composed(img: &Rgba) -> Rgba {
        let boxes: Vec<[u32; 4]> = reading_order(kept_parts(img))
            .iter()
            .map(|p| box_of(p))
            .collect();
        let all = boxes.iter().fold([u32::MAX, u32::MAX, 0, 0], |a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        let cuts: Vec<Rgba> = (1..=boxes.len())
            .map(|n| cut_object(img, n as u32).unwrap())
            .collect();
        let layers: Vec<(&Rgba, [i32; 2], bool)> = cuts
            .iter()
            .zip(&boxes)
            .map(|(c, b)| (c, [(b[0] - all[0]) as i32, (b[1] - all[1]) as i32], false))
            .collect();
        compose([all[2] - all[0], all[3] - all[1]], &layers)
    }

    /// GitHub issue 101. `cut` with `objects = "all"` gives the bytes of
    /// each object cut by its number and composed at its own place, on a
    /// picture whose objects' boxes overlap and on the sheet, and through
    /// the steps as a record names them.
    #[test]
    fn all_objects_cut_together_are_the_cuts_by_number_composed_at_their_places() {
        let img = shards();
        assert_eq!(objects(&img).len(), 4);
        let all = cut_objects(&img).unwrap();
        // The box of the four: 10,5 to 52,34.
        assert_eq!((all.width, all.height), (42, 29));
        assert_eq!(all, cuts_composed(&img));
        // Each object is where it was, pixel for pixel.
        for (x, y) in [(10, 8), (29, 27), (16, 10), (27, 21), (40, 5), (51, 33)] {
            assert_eq!(all.get(x - 10, y - 5), img.get(x, y), "{x},{y}");
        }
        let keyed = key(&sheet(), None, KEY_NEAR, false, None);
        let both = cut_objects(&keyed).unwrap();
        assert_eq!((both.width, both.height), (30, 14));
        assert_eq!(both, cuts_composed(&keyed));
        // As a step, after another, by the name it is given.
        let step = Step::Cut {
            on: "source".into(),
            name: "burst".into(),
            rect: None,
            object: None,
            objects: Some(Objects::All),
        };
        let out = run(std::slice::from_ref(&step), Some(&img), &Pictures::new()).unwrap();
        assert_eq!(out["burst"], all);
        // It is what `gp theme look cut` gives without --each.
        let rimmed = key(&sheet(), None, KEY_NEAR, true, None);
        assert_eq!(cut(&sheet(), None, false), [cut_objects(&rimmed).unwrap()]);
    }

    /// The specks, the parts `object = N` does not count, are cleared:
    /// the one between the objects is clear in the result, the one
    /// outside their box does not widen it, and the solid pixels are the
    /// objects' and no more.
    #[test]
    fn all_objects_cut_together_have_the_specks_cleared() {
        let img = shards();
        let all = cut_objects(&img).unwrap();
        assert_eq!(img.get(35, 20), W);
        assert_eq!(all.get(35 - 10, 20 - 5), O);
        let solid = |i: &Rgba| i.pixels.iter().filter(|p| p[3] >= 128).count();
        let counted: usize = objects(&img).iter().map(solid).sum();
        assert_eq!(counted, 111 + 144 + 40 + 32);
        assert_eq!(solid(&all), counted);
        assert_eq!(solid(&img), counted + 3);
        // A lone pixel is its picture's largest part, so it is an object.
        let mut lone = Rgba::new(9, 9);
        lone.set(4, 4, R);
        assert_eq!(rows(&cut_objects(&lone).unwrap()), [vec![R]]);
    }

    /// A picture with one object gives what `object = 1` gives, speck or
    /// none beside it.
    #[test]
    fn all_objects_of_a_picture_with_one_are_object_one() {
        let mut img = Rgba::new(40, 30);
        for y in 6..20 {
            for x in 9..(9 + (y - 5)) {
                img.set(x, y, G);
            }
        }
        assert_eq!(objects(&img).len(), 1);
        assert_eq!(cut_objects(&img).unwrap(), cut_object(&img, 1).unwrap());
        img.set(36, 2, W);
        img.set(1, 27, B);
        assert_eq!(objects(&img).len(), 1);
        let one = cut_object(&img, 1).unwrap();
        assert_eq!((one.width, one.height), (14, 14));
        assert_eq!(cut_objects(&img).unwrap(), one);
    }

    /// A picture with no solid pixel has no object, and the step says so
    /// in plain words with its number; `objects` beside `object` or
    /// `box`, and a cut with none of the three, are refused when run.
    #[test]
    fn all_objects_of_a_picture_with_none_and_objects_beside_another_field_are_refused() {
        let clear = Rgba::new(8, 6);
        let faint = fill([8, 6], [200, 0, 0, 127]);
        let words = "every object is asked for and the picture has none: it has no solid pixel";
        assert_eq!(cut_objects(&clear).unwrap_err(), words);
        assert_eq!(cut_objects(&faint).unwrap_err(), words);
        let cut = |rect, object, objects| Step::Cut {
            on: String::new(),
            name: String::new(),
            rect,
            object,
            objects,
        };
        let none = Pictures::new();
        let e = run(&[cut(None, None, Some(Objects::All))], Some(&clear), &none).unwrap_err();
        assert_eq!(e, format!("step 1 (cut): {words}"));
        let img = shards();
        let one_of = "step 1 (cut): it takes one of `box`, `object` and `objects`";
        for step in [
            cut(None, Some(1), Some(Objects::All)),
            cut(Some([0, 0, 4, 4]), None, Some(Objects::All)),
            cut(Some([0, 0, 4, 4]), Some(1), Some(Objects::All)),
            cut(Some([0, 0, 4, 4]), Some(1), None),
            cut(None, None, None),
        ] {
            let e = run(std::slice::from_ref(&step), Some(&img), &none).unwrap_err();
            assert_eq!(e, one_of, "{step:?}");
        }
    }

    /// `scale`: each filter's pixels on pictures small enough to work by
    /// hand.
    #[test]
    fn scale_gives_each_filters_pixels() {
        let img = pic(&[&[R, R, G, G], &[R, R, G, G], &[B, B, W, W], &[B, B, W, W]]);
        // Nearest and box, halved: each block is one pixel.
        for f in [Filter::Nearest, Filter::Box] {
            assert_eq!(rows(&scale(&img, [2, 2], f)), [vec![R, G], vec![B, W]]);
        }
        // Nearest, doubled: each pixel four times.
        let two = pic(&[&[R, G]]);
        assert_eq!(
            rows(&scale(&two, [4, 2], Filter::Nearest)),
            [vec![R, R, G, G], vec![R, R, G, G]]
        );
        // Box: the mean by area. Four across to one: (200+200+0+0)/4.
        let line = pic(&[&[R, R, G, G]]);
        assert_eq!(
            rows(&scale(&line, [1, 1], Filter::Box)),
            [vec![[100, 100, 0, 255]]]
        );
        // Three across to two: each output pixel covers one pixel and
        // half the middle one, so two thirds and one third.
        let three = pic(&[&[[90, 0, 0, 255], [0, 90, 0, 255], [0, 0, 90, 255]]]);
        assert_eq!(
            rows(&scale(&three, [2, 1], Filter::Box)),
            [vec![[60, 30, 0, 255], [0, 30, 60, 255]]]
        );
        // A clear pixel's colour is not mixed in, and the alpha is the
        // mean.
        let half = pic(&[&[R, [9, 9, 9, 0]]]);
        assert_eq!(
            rows(&scale(&half, [1, 1], Filter::Box)),
            [vec![[200, 0, 0, 128]]]
        );
        // Bilinear, doubled: the ends as they are, a quarter and three
        // quarters of the way between.
        let grey = pic(&[&[[0, 0, 0, 255], [200, 200, 200, 255]]]);
        assert_eq!(
            rows(&scale(&grey, [4, 1], Filter::Bilinear)),
            [vec![
                [0, 0, 0, 255],
                [50, 50, 50, 255],
                [150, 150, 150, 255],
                [200, 200, 200, 255]
            ]]
        );
        // Lanczos3: a picture at its own size is itself, a flat one stays
        // flat at any size, and an edge rings by these amounts.
        assert_eq!(scale(&img, [4, 4], Filter::Lanczos3), img);
        let flat = fill([5, 3], [37, 99, 201, 255]);
        for size in [[2, 2], [9, 7], [5, 1]] {
            let s = scale(&flat, size, Filter::Lanczos3);
            assert!(
                s.pixels.iter().all(|p| *p == [37, 99, 201, 255]),
                "{size:?}"
            );
        }
        let edge = pic(&[&[
            [0, 0, 0, 255],
            [0, 0, 0, 255],
            [0, 0, 0, 255],
            [200, 200, 200, 255],
            [200, 200, 200, 255],
            [200, 200, 200, 255],
        ]]);
        let ring: Vec<u8> = scale(&edge, [12, 1], Filter::Lanczos3)
            .pixels
            .iter()
            .map(|p| p[0])
            .collect();
        assert_eq!(ring, LANCZOS_EDGE);
        // area_hard is look cut's shrink: one scale both ways, standing
        // on the bottom, centred.
        let tall = fill([4, 8], R);
        let s = scale(&tall, [4, 4], Filter::AreaHard);
        assert_eq!(s, shrink(&tall, [4, 4]));
        assert_eq!(
            rows(&s),
            [
                vec![O, R, R, O],
                vec![O, R, R, O],
                vec![O, R, R, O],
                vec![O, R, R, O]
            ]
        );
    }

    /// What [`scale`] gives for a six pixel edge doubled with lanczos3.
    const LANCZOS_EDGE: [u8; 12] = [0, 1, 6, 0, 0, 42, 158, 221, 213, 194, 199, 200];

    /// The sine the Lanczos filter uses is the sine, to 1e-11, and exact
    /// where the filter needs it to be.
    #[test]
    fn sin_pi_is_the_sine_of_half_turns() {
        for i in -60..=60 {
            let x = f64::from(i) / 10.0;
            let want = (std::f64::consts::PI * x).sin();
            assert!((sin_pi(x) - want).abs() < 1e-11, "{x}");
        }
        assert_eq!(sin_pi(0.0), 0.0);
        assert_eq!(sin_pi(1.0), 0.0);
        assert_eq!(sin_pi(-2.0), 0.0);
        assert_eq!(sin_pi(3.0), 0.0);
    }

    /// `flip`: across x mirrors left to right, across y top to bottom.
    #[test]
    fn flip_mirrors_across_x_and_across_y() {
        let img = pic(&[&[R, G, B], &[W, O, R]]);
        assert_eq!(rows(&flip(&img)), [vec![B, G, R], vec![R, O, W]]);
        assert_eq!(rows(&flip_y(&img)), [vec![W, O, R], vec![R, G, B]]);
    }

    /// `lean`: each row moved right of the row below it, in thousandths
    /// of a pixel a row.
    #[test]
    fn lean_moves_each_row_right_of_the_row_below() {
        let img = pic(&[&[R], &[G], &[B]]);
        let out = run(
            &[Step::Lean {
                on: String::new(),
                name: "leant".into(),
                thousandths: 1000,
            }],
            Some(&img),
            &Pictures::new(),
        )
        .unwrap();
        assert_eq!(
            rows(&out["leant"]),
            [vec![O, O, R], vec![O, G, O], vec![B, O, O]]
        );
        // Half a pixel a row, to the left.
        assert_eq!(
            rows(&lean(&img, -0.5)),
            [vec![R, O], vec![O, G], vec![O, B]]
        );
    }

    /// `nudge`: a move and a scale by hand, on the picture's own canvas.
    #[test]
    fn a_nudge_moves_the_picture_and_scales_its_object_about_its_middle() {
        let img = pic(&[&[O, O, O, O], &[O, R, R, O], &[O, R, R, O], &[O, O, O, O]]);
        // Moved one left and one down: the column that goes past the edge is cut off.
        assert_eq!(
            rows(&nudge(&img, [-2, 1], 100)),
            [
                vec![O, O, O, O],
                vec![O, O, O, O],
                vec![R, O, O, O],
                vec![R, O, O, O]
            ]
        );
        // Twice the size about its middle fills the canvas; half is one pixel at its top left of the middle.
        assert_eq!(rows(&nudge(&img, [0, 0], 200)), vec![vec![R, R, R, R]; 4]);
        assert_eq!(
            rows(&nudge(&img, [0, 0], 50)),
            [
                vec![O, O, O, O],
                vec![O, R, O, O],
                vec![O, O, O, O],
                vec![O, O, O, O]
            ]
        );
        assert_eq!(nudge(&img, [0, 0], 100), img);
    }

    /// `pad`: on a clear canvas at an offset, what falls outside left
    /// off.
    #[test]
    fn pad_puts_the_picture_on_a_clear_canvas_at_its_offset() {
        let img = pic(&[&[R, G], &[B, W]]);
        assert_eq!(
            rows(&pad(&img, [4, 3], [1, 1])),
            [vec![O, O, O, O], vec![O, R, G, O], vec![O, B, W, O]]
        );
        assert_eq!(rows(&pad(&img, [2, 2], [-1, 1])), [vec![O, O], vec![G, O]]);
    }

    /// `recolor`: the exact pairs, and the palette rule's saturation,
    /// lightness and tint with the numbers a theme's palette rule gives.
    #[test]
    fn recolor_swaps_exact_colours_and_applies_the_palette_rules_parts() {
        let faint = [200, 0, 0, 100];
        let img = pic(&[&[R, G, faint, O]]);
        let swap = Recolor::read(
            &[
                ["c80000".into(), "102030".into()],
                ["00c800ff".into(), "0000ff80".into()],
            ],
            None,
            None,
            "",
            None,
        )
        .unwrap();
        // Six digits match whatever the alpha and keep it; eight match
        // the alpha too and set it. A clear pixel is left.
        assert_eq!(
            rows(&recolor(&img, &swap)),
            [vec![
                [16, 32, 48, 255],
                [0, 0, 255, 128],
                [16, 32, 48, 100],
                O
            ]]
        );
        // Saturation 0: grey at the same lightness. Lightness halved.
        let grey = Recolor::read(&[], Some(0), None, "", None).unwrap();
        assert_eq!(
            rows(&recolor(&img, &grey)),
            [vec![
                [100, 100, 100, 255],
                [100, 100, 100, 255],
                [100, 100, 100, 100],
                O
            ]]
        );
        let dark = Recolor::read(&[], None, Some(500), "", None).unwrap();
        assert_eq!(recolor(&img, &dark).get(0, 0), [100, 0, 0, 255]);
        // A tint mixed in a quarter of the way, and half with no amount.
        let tint = Recolor::read(&[], None, None, "0000c8", Some(250)).unwrap();
        assert_eq!(recolor(&img, &tint).get(0, 0), [150, 0, 50, 255]);
        let tint = Recolor::read(&[], None, None, "0000c8", None).unwrap();
        assert_eq!(recolor(&img, &tint).get(0, 0), [100, 0, 100, 255]);
        // A pair's pixel skips the rest, as a palette rule's replace does.
        let both = Recolor::read(
            &[["c80000".into(), "ffffff".into()]],
            Some(0),
            None,
            "",
            None,
        )
        .unwrap();
        assert_eq!(
            rows(&recolor(&img, &both))[0][..2],
            [W, [100, 100, 100, 255]]
        );
        // The same numbers as the theme's own palette rule gives.
        let rule = Rgb::from_hsl({
            let [h, s, l] = Rgb([30, 140, 60]).hsl();
            [h, s * 1.2, l * 0.9]
        })
        .mix(Rgb([0xe0, 0x4a, 0x30]), 0.35);
        let same = Recolor::read(&[], Some(1200), Some(900), "e04a30", Some(350)).unwrap();
        let one = pic(&[&[[30, 140, 60, 255]]]);
        assert_eq!(recolor(&one, &same).get(0, 0)[..3], rule.0[..]);
        assert!(Recolor::read(&[["red".into(), "000000".into()]], None, None, "", None).is_err());
    }

    /// `compose`: layers in order at their offsets, drawn by alpha, and a
    /// hole that clears what is under its solid pixels.
    #[test]
    fn compose_lays_pictures_in_order_and_one_as_a_hole() {
        let base = fill([4, 2], R);
        let dot = pic(&[&[G, O]]);
        let glass = pic(&[&[[0, 0, 200, 128]]]);
        let out = compose(
            [4, 3],
            &[
                (&base, [0, 0], false),
                (&dot, [1, 1], false),
                (&glass, [3, 0], false),
                (&dot, [0, 0], true),
                (&glass, [0, 2], false),
                (&dot, [3, 2], false),
                (&dot, [-1, 2], false),
            ],
        );
        assert_eq!(
            rows(&out),
            [
                // The hole at 0,0; half blue over red at 3,0.
                vec![O, R, R, [100, 0, 100, 255]],
                vec![R, G, R, R],
                // Half blue over nothing keeps its own colour and alpha;
                // a picture half off the canvas draws what is on it.
                vec![[0, 0, 200, 128], O, O, G],
            ]
        );
    }

    /// A drawing on a canvas as rows of letters: `.` clear, `F` the
    /// shape's colour (solid red), `O` its outline's (solid blue), `?`
    /// anything else.
    fn drawn(canvas: [u32; 2], shapes: &[Shape]) -> Vec<String> {
        let img = draw(canvas, shapes).unwrap();
        rows(&img)
            .iter()
            .map(|row| {
                row.iter()
                    .map(|p| match *p {
                        O => '.',
                        R => 'F',
                        B => 'O',
                        _ => '?',
                    })
                    .collect()
            })
            .collect()
    }

    const RED: &str = "c80000";
    const BLUE: &str = "0000c8";

    fn rect(at: [i32; 4], outline: Option<u32>) -> Shape {
        Shape::Rect {
            at,
            color: RED.into(),
            outline: outline.map(|_| BLUE.to_owned()).unwrap_or_default(),
            outline_width: outline.filter(|w| *w != 1),
        }
    }

    fn ellipse(at: [i32; 4], outline: Option<u32>) -> Shape {
        Shape::Ellipse {
            at,
            color: RED.into(),
            outline: outline.map(|_| BLUE.to_owned()).unwrap_or_default(),
            outline_width: outline.filter(|w| *w != 1),
        }
    }

    fn line_of(from: [i32; 2], to: [i32; 2], width: u32) -> Shape {
        Shape::Line {
            from,
            to,
            width,
            color: RED.into(),
        }
    }

    fn polygon(points: &[[i32; 2]], outline: Option<u32>) -> Shape {
        Shape::Polygon {
            points: points.to_vec(),
            color: RED.into(),
            outline: outline.map(|_| BLUE.to_owned()).unwrap_or_default(),
            outline_width: outline.filter(|w| *w != 1),
        }
    }

    /// GitHub issue 101, the drawn shapes: a `rect` is its box's pixels,
    /// with an outline its border that many pixels deep is the outline's
    /// and the rest the colour's, an outline as deep as half the box
    /// takes it all, and what is outside the canvas is left off. A
    /// `point` is one pixel, and one outside the canvas draws nothing.
    #[test]
    fn a_rect_and_a_point_draw_their_pixels() {
        assert_eq!(
            drawn([6, 4], &[rect([1, 1, 4, 2], None)]),
            ["......", ".FFFF.", ".FFFF.", "......"]
        );
        assert_eq!(
            drawn([6, 4], &[rect([0, 0, 5, 4], Some(1))]),
            ["OOOOO.", "OFFFO.", "OFFFO.", "OOOOO."]
        );
        assert_eq!(
            drawn([7, 6], &[rect([0, 0, 7, 6], Some(2))]),
            [
                "OOOOOOO", "OOOOOOO", "OOFFFOO", "OOFFFOO", "OOOOOOO", "OOOOOOO"
            ]
        );
        assert_eq!(
            drawn([5, 4], &[rect([0, 0, 5, 4], Some(2))]),
            ["OOOOO", "OOOOO", "OOOOO", "OOOOO"]
        );
        // Half off the canvas at each corner.
        assert_eq!(
            drawn([4, 3], &[rect([-2, -1, 4, 3], Some(1))]),
            ["FO..", "OO..", "...."]
        );
        assert_eq!(
            drawn([4, 3], &[rect([2, 1, 9, 9], Some(1))]),
            ["....", "..OO", "..OF"]
        );
        assert_eq!(
            drawn(
                [4, 3],
                &[rect([4, 0, 2, 2], None), rect([-9, -9, 9, 9], None)]
            ),
            ["....", "....", "...."]
        );
        let dot = |at| Shape::Point {
            at,
            color: RED.into(),
        };
        assert_eq!(
            drawn(
                [3, 2],
                &[
                    dot([2, 0]),
                    dot([0, 1]),
                    dot([3, 0]),
                    dot([-1, 1]),
                    dot([1, 2])
                ]
            ),
            ["..F", "F.."]
        );
    }

    /// A `line` is Bresenham's from `from` to `to` with both ends drawn:
    /// level, upright, at 45 degrees and shallow, the same pixels walked
    /// from either end for these; a width is a square at each pixel, an
    /// even one with its odd pixel right and below; and a line that
    /// starts and ends off the canvas draws what is on it.
    #[test]
    fn a_line_draws_bresenhams_pixels_at_its_width() {
        assert_eq!(
            drawn([6, 3], &[line_of([1, 1], [4, 1], 1)]),
            ["......", ".FFFF.", "......"]
        );
        assert_eq!(
            drawn([3, 5], &[line_of([1, 3], [1, 0], 1)]),
            [".F.", ".F.", ".F.", ".F.", "..."]
        );
        assert_eq!(
            drawn([4, 4], &[line_of([0, 0], [3, 3], 1)]),
            ["F...", ".F..", "..F.", "...F"]
        );
        assert_eq!(
            drawn([4, 4], &[line_of([0, 3], [3, 0], 1)]),
            ["...F", "..F.", ".F..", "F..."]
        );
        let shallow = ["FF....", "..FF..", "....FF"];
        assert_eq!(drawn([6, 3], &[line_of([0, 0], [5, 2], 1)]), shallow);
        assert_eq!(drawn([6, 3], &[line_of([5, 2], [0, 0], 1)]), shallow);
        // Steep: one pixel a row.
        assert_eq!(
            drawn([3, 6], &[line_of([0, 0], [2, 5], 1)]),
            ["F..", "F..", ".F.", ".F.", "..F", "..F"]
        );
        // A line of one pixel.
        assert_eq!(drawn([2, 2], &[line_of([1, 1], [1, 1], 1)]), ["..", ".F"]);
        // Widths: 3 is a pixel either side, 2 the pixel, its right and
        // the two below.
        assert_eq!(
            drawn([7, 5], &[line_of([2, 2], [4, 2], 3)]),
            [".......", ".FFFFF.", ".FFFFF.", ".FFFFF.", "......."]
        );
        assert_eq!(
            drawn([5, 4], &[line_of([1, 1], [2, 1], 2)]),
            [".....", ".FFF.", ".FFF.", "....."]
        );
        assert_eq!(
            drawn([5, 5], &[line_of([0, 0], [3, 3], 2)]),
            ["FF...", "FFF..", ".FFF.", "..FFF", "...FF"]
        );
        // Clipped at both ends, and wholly off the canvas.
        assert_eq!(
            drawn([4, 3], &[line_of([-3, 1], [9, 1], 1)]),
            ["....", "FFFF", "...."]
        );
        assert_eq!(
            drawn([3, 3], &[line_of([-2, 1], [1, -2], 1)]),
            ["...", "...", "..."]
        );
        assert_eq!(
            drawn([3, 3], &[line_of([-1, 1], [1, -1], 1)]),
            ["F..", "...", "..."]
        );
    }

    /// An `ellipse` is the pixels whose centre is inside or on the
    /// ellipse its box holds, the same for an even box and an odd one;
    /// its outline is what the same test leaves out of the box drawn in
    /// by the width; and one half off the canvas keeps its shape.
    #[test]
    fn an_ellipse_draws_the_pixels_whose_centre_is_in_it() {
        assert_eq!(
            drawn([4, 4], &[ellipse([0, 0, 4, 4], None)]),
            [".FF.", "FFFF", "FFFF", ".FF."]
        );
        assert_eq!(
            drawn([5, 5], &[ellipse([0, 0, 5, 5], None)]),
            [".FFF.", "FFFFF", "FFFFF", "FFFFF", ".FFF."]
        );
        assert_eq!(
            drawn([8, 6], &[ellipse([1, 1, 6, 4], None)]),
            [
                "........", "..FFFF..", ".FFFFFF.", ".FFFFFF.", "..FFFF..", "........"
            ]
        );
        // A box of one pixel, of one row, and of three by three.
        assert_eq!(drawn([2, 1], &[ellipse([1, 0, 1, 1], None)]), [".F"]);
        assert_eq!(drawn([5, 1], &[ellipse([0, 0, 5, 1], None)]), ["FFFFF"]);
        assert_eq!(
            drawn([3, 3], &[ellipse([0, 0, 3, 3], None)]),
            ["FFF", "FFF", "FFF"]
        );
        assert_eq!(
            drawn([6, 4], &[ellipse([0, 0, 6, 4], Some(1))]),
            [".OOOO.", "OFFFFO", "OFFFFO", ".OOOO."]
        );
        assert_eq!(
            drawn([8, 8], &[ellipse([0, 0, 8, 8], Some(2))]),
            [
                "..OOOO..", ".OOOOOO.", "OOOFFOOO", "OOFFFFOO", "OOFFFFOO", "OOOFFOOO", ".OOOOOO.",
                "..OOOO.."
            ]
        );
        // An outline as deep as half the box takes it all.
        assert_eq!(
            drawn([4, 4], &[ellipse([0, 0, 4, 4], Some(2))]),
            [".OO.", "OOOO", "OOOO", ".OO."]
        );
        // The lower right quarter of a 4 by 4 one.
        assert_eq!(
            drawn([3, 3], &[ellipse([-2, -2, 4, 4], None)]),
            ["FF.", "F..", "..."]
        );
    }

    /// A `polygon`'s points are pixels: it is the pixels on its edges
    /// and those inside by the even-odd rule, so a part its line goes
    /// round twice is left out; its outline is Bresenham's line along
    /// each edge; and one half off the canvas draws what is on it.
    #[test]
    fn a_polygon_fills_by_the_even_odd_rule_with_its_edges() {
        let triangle = [[0, 0], [4, 0], [0, 4]];
        assert_eq!(
            drawn([5, 5], &[polygon(&triangle, None)]),
            ["FFFFF", "FFFF.", "FFF..", "FF...", "F...."]
        );
        // The same pixels whichever way round and wherever it starts.
        assert_eq!(
            drawn([5, 5], &[polygon(&[[0, 4], [4, 0], [0, 0]], None)]),
            ["FFFFF", "FFFF.", "FFF..", "FF...", "F...."]
        );
        assert_eq!(
            drawn([5, 5], &[polygon(&[[1, 1], [3, 1], [3, 3], [1, 3]], None)]),
            [".....", ".FFF.", ".FFF.", ".FFF.", "....."]
        );
        // A bow: its two edges cross in the middle.
        assert_eq!(
            drawn([5, 5], &[polygon(&[[0, 0], [4, 4], [4, 0], [0, 4]], None)]),
            ["F...F", "FF.FF", "FFFFF", "FF.FF", "F...F"]
        );
        // Two squares on one line: the pixel inside both is inside
        // neither, and their edges are drawn.
        let two = [
            [0, 0],
            [4, 0],
            [4, 4],
            [0, 4],
            [0, 0],
            [2, 2],
            [6, 2],
            [6, 6],
            [2, 6],
            [2, 2],
        ];
        assert_eq!(
            drawn([7, 7], &[polygon(&two, None)]),
            [
                "FFFFF..", "FFFFF..", "FFFFFFF", "FFF.FFF", "FFFFFFF", "..FFFFF", "..FFFFF"
            ]
        );
        // A slope that is no whole number of pixels a row.
        assert_eq!(
            drawn([6, 4], &[polygon(&[[0, 0], [5, 0], [0, 3]], None)]),
            ["FFFFFF", "FFFF..", "FF....", "F....."]
        );
        assert_eq!(
            drawn([5, 5], &[polygon(&triangle, Some(1))]),
            ["OOOOO", "OFFO.", "OFO..", "OO...", "O...."]
        );
        let square = [[0, 0], [6, 0], [6, 6], [0, 6]];
        assert_eq!(
            drawn([7, 7], &[polygon(&square, Some(3))]),
            [
                "OOOOOOO", "OOOOOOO", "OOFFFOO", "OOFFFOO", "OOFFFOO", "OOOOOOO", "OOOOOOO"
            ]
        );
        // An even width has its odd pixel right and below, where this
        // square's canvas ends.
        assert_eq!(
            drawn([7, 7], &[polygon(&square, Some(2))]),
            [
                "OOOOOOO", "OOOOOOO", "OOFFFFO", "OOFFFFO", "OOFFFFO", "OOFFFFO", "OOOOOOO"
            ]
        );
        assert_eq!(
            drawn([3, 3], &[polygon(&[[-2, -2], [2, -2], [-2, 2]], None)]),
            ["F..", "...", "..."]
        );
        assert_eq!(
            drawn([3, 3], &[polygon(&[[1, 1], [5, 1], [1, 5]], None)]),
            ["...", ".FF", ".FF"]
        );
    }

    /// Shapes are drawn in order, a later one over an earlier. A solid
    /// colour replaces what is under it and one with alpha is laid over
    /// it by [`over`], the rule a `compose` step's layers are laid by,
    /// each pixel of a shape once however its parts overlap; `fill` sets
    /// the whole canvas, alpha and all. A shape gp does not draw yet and
    /// one whose numbers are wrong are named by their place.
    #[test]
    fn shapes_are_drawn_in_order_and_alpha_is_laid_over() {
        let fill_of = |c: &str| Shape::Fill { color: c.into() };
        let glass = |at| Shape::Rect {
            at,
            color: "0000c880".into(),
            outline: String::new(),
            outline_width: None,
        };
        let half = [100, 0, 100, 255];
        // The later shape is on top, whichever it is.
        let green = Shape::Point {
            at: [1, 0],
            color: "00c800".into(),
        };
        let img = draw([3, 1], &[rect([0, 0, 2, 1], None), green.clone()]).unwrap();
        assert_eq!(rows(&img), [vec![R, G, O]]);
        let img = draw([3, 1], &[green.clone(), rect([0, 0, 2, 1], None)]).unwrap();
        assert_eq!(rows(&img), [vec![R, R, O]]);
        // Half blue over red, over nothing, and over itself.
        let img = draw(
            [4, 1],
            &[
                rect([0, 0, 2, 1], None),
                glass([1, 0, 2, 1]),
                glass([3, 0, 1, 1]),
                glass([3, 0, 1, 1]),
            ],
        )
        .unwrap();
        assert_eq!(
            rows(&img),
            [vec![R, half, [0, 0, 200, 128], [0, 0, 200, 192]]]
        );
        // The same as compose's layers give.
        let red = fill([2, 1], R);
        let blue = fill([2, 1], [0, 0, 200, 128]);
        let dot = fill([1, 1], [0, 0, 200, 128]);
        let laid = compose(
            [4, 1],
            &[
                (&red, [0, 0], false),
                (&blue, [1, 0], false),
                (&dot, [3, 0], false),
                (&dot, [3, 0], false),
            ],
        );
        assert_eq!(img, laid);
        // A wide line with alpha crosses its own squares and is laid
        // once; an outline with alpha does not show the colour under it.
        let img = draw(
            [3, 3],
            &[Shape::Line {
                from: [0, 0],
                to: [2, 2],
                width: 3,
                color: "0000c880".into(),
            }],
        )
        .unwrap();
        assert!(
            img.pixels.iter().all(|p| *p == [0, 0, 200, 128]),
            "{:?}",
            rows(&img)
        );
        let img = draw(
            [3, 3],
            &[Shape::Rect {
                at: [0, 0, 3, 3],
                color: RED.into(),
                outline: "0000c880".into(),
                outline_width: None,
            }],
        )
        .unwrap();
        let ring = [0, 0, 200, 128];
        assert_eq!(
            rows(&img),
            [
                vec![ring, ring, ring],
                vec![ring, R, ring],
                vec![ring, ring, ring]
            ]
        );
        // A colour that is wholly clear draws nothing: an outline alone.
        let img = draw(
            [3, 3],
            &[
                fill_of("00c800"),
                Shape::Ellipse {
                    at: [0, 0, 3, 3],
                    color: "00000000".into(),
                    outline: BLUE.into(),
                    outline_width: None,
                },
            ],
        )
        .unwrap();
        assert_eq!(rows(&img), [vec![B, B, B], vec![B, G, B], vec![B, B, B]]);
        // fill is the whole canvas whatever was there, its alpha too.
        let img = draw([2, 1], &[rect([0, 0, 1, 1], None), fill_of("0000c880")]).unwrap();
        assert_eq!(rows(&img), [vec![[0, 0, 200, 128]; 2]]);
        let img = draw([2, 1], &[fill_of("c8000000")]).unwrap();
        assert_eq!(rows(&img), [vec![[200, 0, 0, 0]; 2]]);
        assert_eq!(fill([2, 1], [200, 0, 0, 0]), img);
        // No shape: a clear canvas.
        assert_eq!(draw([2, 1], &[]).unwrap(), Rgba::new(2, 1));
        // A rounded_rect and an arc are drawn (GitHub issue 178).
        let img = draw(
            [4, 4],
            &[Shape::RoundedRect {
                at: [0, 0, 4, 4],
                radius: 2,
                color: RED.into(),
            }],
        )
        .unwrap();
        assert_eq!(img.get(0, 0)[3], 0);
        assert_eq!(img.get(1, 0)[3], 255);
        let img = draw(
            [4, 4],
            &[Shape::Arc {
                at: [0, 0, 4, 4],
                start: 0,
                end: 360,
                width: 1,
                color: RED.into(),
            }],
        )
        .unwrap();
        assert_eq!(img.get(0, 1)[3], 255);
        assert_eq!(img.get(1, 1)[3], 0);
        // Refusals, each by the shape's place.
        for (shape, want) in [
            (
                rect([0, 0, 0, 4], None),
                "source.draw 2 (rect): its box has no width or height",
            ),
            (
                ellipse([0, 0, 4, -4], None),
                "source.draw 2 (ellipse): its box has no width or height",
            ),
            (
                line_of([0, 0], [3, 3], 9),
                "source.draw 2 (line): its width is 9, not from 1 to 8",
            ),
            (
                line_of([0, 0], [3, 3], 0),
                "source.draw 2 (line): its width is 0, not from 1 to 8",
            ),
            (
                rect([0, 0, 4, 4], Some(9)),
                "source.draw 2 (rect): its outline_width is 9, not from 1 to 8",
            ),
            (
                polygon(&[[0, 0], [3, 3]], None),
                "source.draw 2 (polygon): a polygon has three points or more",
            ),
            (
                fill_of("red"),
                "source.draw 2 (fill): \"red\" is not a colour (RRGGBB or RRGGBBAA)",
            ),
            (
                line_of([0, 0], [20000, 3], 1),
                "source.draw 2 (line): a number of its place or size is past 16384 either side of 0",
            ),
        ] {
            assert_eq!(draw([4, 4], &[fill_of("ffffff"), shape]).unwrap_err(), want);
        }
    }

    /// `tile`: side by side and row by row to the size, the last copy
    /// cut off; with `mirror` every other copy turned over.
    #[test]
    fn tile_lays_copies_to_a_size_and_mirrors_every_other_one() {
        let img = pic(&[&[R, G], &[B, W]]);
        assert_eq!(
            rows(&tile(&img, [5, 3], false)),
            [
                vec![R, G, R, G, R],
                vec![B, W, B, W, B],
                vec![R, G, R, G, R]
            ]
        );
        assert_eq!(
            rows(&tile(&img, [5, 4], true)),
            [
                vec![R, G, G, R, R],
                vec![B, W, W, B, B],
                vec![B, W, W, B, B],
                vec![R, G, G, R, R]
            ]
        );
    }

    /// `diff`: the pixels that differ, their share and the mean
    /// difference of a channel; a picture of another size differs where
    /// the other has no pixel.
    #[test]
    fn diff_counts_the_pixels_that_differ() {
        let a = pic(&[&[R, G], &[B, W]]);
        assert_eq!(
            diff(&a, &a),
            Diff {
                pixels: 0,
                percent: 0.0,
                mean: 0.0
            }
        );
        let mut b = a.clone();
        b.set(1, 0, [0, 190, 0, 255]);
        // One pixel of four, one channel of sixteen off by 10.
        assert_eq!(
            diff(&a, &b),
            Diff {
                pixels: 1,
                percent: 25.0,
                mean: 0.63
            }
        );
        // A clear row more: its two pixels differ, though clear on both.
        let taller = pad(&a, [2, 3], [0, 0]);
        assert_eq!(diff(&a, &taller).pixels, 2);
        assert_eq!(diff(&a, &taller).percent, 33.33);
        assert_eq!(diff(&a, &taller).mean, 0.0);
    }

    /// `run`: a step takes the picture its `on` names, or the step
    /// before's result, the source's for the first; its result goes by
    /// its `as`; an input is taken by its name; a fault names the step.
    #[test]
    fn run_names_each_steps_result_and_takes_pictures_by_name() {
        let source = pic(&[&[R, G]]);
        let inputs: Pictures = [("stamp".to_owned(), pic(&[&[B]]))].into_iter().collect();
        let flip_x = |on: &str, name: &str| Step::Flip {
            on: on.into(),
            name: name.into(),
            across: Across::X,
        };
        let steps = [
            // The source, with no `on`.
            flip_x("", "turned"),
            // The step before's result, with no name of its own.
            Step::Pad {
                on: String::new(),
                name: String::new(),
                size: [3, 1],
                at: [1, 0],
            },
            // That unnamed result again.
            flip_x("", "padded"),
            // An earlier result by name, though others came between.
            Step::Tile {
                on: "turned".into(),
                name: "row".into(),
                size: [4, 1],
                mirror: false,
            },
            // The source and an input by name.
            Step::Compose {
                name: "stamped".into(),
                size: [2, 1],
                layers: vec![
                    Layer {
                        picture: "source".into(),
                        at: [0, 0],
                        hole: false,
                    },
                    Layer {
                        picture: "stamp".into(),
                        at: [1, 0],
                        hole: false,
                    },
                ],
            },
        ];
        let out = run(&steps, Some(&source), &inputs).unwrap();
        assert_eq!(
            out.keys().map(String::as_str).collect::<Vec<_>>(),
            ["padded", "row", "source", "stamp", "stamped", "turned"]
        );
        assert_eq!(rows(&out["turned"]), [vec![G, R]]);
        assert_eq!(rows(&out["padded"]), [vec![R, G, O]]);
        assert_eq!(rows(&out["row"]), [vec![G, R, G, R]]);
        assert_eq!(rows(&out["stamped"]), [vec![R, B]]);
        assert_eq!(out["source"], source);
        // Faults, each with its step.
        let e = run(&[flip_x("gone", "x")], Some(&source), &inputs).unwrap_err();
        assert_eq!(e, "step 1 (flip): \"gone\" names no picture made before it");
        let e = run(&[flip_x("", "x")], None, &inputs).unwrap_err();
        assert_eq!(
            e,
            "step 1 (flip): it names no picture (`on`) and nothing comes before it"
        );
        let cut = Step::Cut {
            on: String::new(),
            name: String::new(),
            rect: Some([0, 0, 9, 9]),
            object: None,
            objects: None,
        };
        let e = run(&[flip_x("", ""), cut], Some(&source), &inputs).unwrap_err();
        assert!(
            e.starts_with("step 2 (cut): the box 0,0 9x9 is not inside"),
            "{e}"
        );
        // A script step is not run here.
        let script = Step::Script {
            run: vec!["sh".into(), "scripts/x.sh".into()],
            script_sha256: "unknown".into(),
            timeout_s: None,
            env: BTreeMap::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
        };
        let e = run(std::slice::from_ref(&script), Some(&source), &inputs).unwrap_err();
        assert!(
            e.starts_with("step 1 (script): a script step is run by"),
            "{e}"
        );
        // With a runner its outputs are pictures, and the next step
        // takes the first.
        let out = run_with(
            &[script, flip_x("", "after")],
            Some(&source),
            &inputs,
            &mut |_, named| {
                Ok(vec![
                    ("made".to_owned(), tile(&named["stamp"], [2, 1], false)),
                    ("other".to_owned(), named["source"].clone()),
                ])
            },
        )
        .unwrap();
        assert_eq!(rows(&out["made"]), [vec![B, B]]);
        assert_eq!(rows(&out["after"]), [vec![B, B]]);
        assert_eq!(out["other"], source);
    }
}
