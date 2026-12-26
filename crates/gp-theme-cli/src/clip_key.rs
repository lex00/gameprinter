//! A video frame's ground keyed out by hue, with part-clear edges (GitHub
//! issue 379).
//!
//! A model's video shows the figure on one flat colour, its ground. Clearing
//! every pixel near that colour ([`crate::theme_clip::clear`]) leaves a rim
//! of the ground on the figure, for three reasons a trial found:
//!
//! 1. the video's colour is stored at half size, so the ground's colour runs
//!    two or three pixels over the outline;
//! 2. the model paints a paler glow of the ground round the figure, which is
//!    far from the ground's colour and still the ground's hue;
//! 3. the model lights the figure with the ground: a wash inside its edge,
//!    and a cast over whole areas of it.
//!
//! [`key`] is the entry point: a frame, the ground it was asked for on (or
//! none, for the colour of the frame's edge) and [`Options`], to the frame
//! with its ground clear and the ground's colour as the frame has it
//! ([`Keyed`]). A clip's frames are each keyed, and [`figure`] gives each
//! one's box for the clip's one crop box, scale and foot point.
//!
//! What it does to a frame:
//!
//! - A pixel is ground by its hue, in the plane of the two colour
//!   differences a video stores (Cb, Cr): as far as its colour points the
//!   way the ground's does ([`HUE_IN`], [`HUE_OUT`]) and is strong that way
//!   ([`WEAK`], [`STRONG`]). A paler or darker ground is ground too; a grey
//!   and another hue are figure.
//! - A pixel further than [`REACH`] from any clear one is whole: only the
//!   edge is part clear, so a cast inside the figure makes no hole in it.
//! - The matte is pulled in by under a pixel.
//! - A part-clear pixel is the figure's colour with the ground's mixed in,
//!   and the ground's part is taken out of it.
//! - With [`Options::free_of_hue`], for a figure drawn with nothing of the
//!   ground's hue, whatever of that hue is left on any of its pixels is
//!   taken out and the pixel's brightness kept. Without it, an area of
//!   the ground's hue that the figure shuts in and that has none of the
//!   ground's own colour ([`OWN_FAR`]) is the figure's, and stays.
//! - Specks go, as [`crate::theme_ops::without_specks`] has them.
//!
//! A figure with a colour near the ground's hue (a purple outline on
//! magenta) can't be keyed clean: its colour is part clear at the edge and
//! whole inside. The ground is to be chosen far from the figure's hues.
//!
//! The ground's colour as the frame has it is
//! [`crate::theme_fit::ground_color`], the one the stills' cut uses.

use gp_theme::pix::Rgba;

/// How far a colour's hue is from the ground's, as the tangent of the angle
/// between them in the colour plane: at [`HUE_IN`] (14 degrees) and nearer
/// it is the ground's hue, at [`HUE_OUT`] (30 degrees) and further it is
/// not, and between them it is part of the way.
const HUE_IN: f32 = 0.2493;
const HUE_OUT: f32 = 0.5774;
/// How strong a colour of the ground's hue is, in parts of the ground's own
/// strength: at [`WEAK`] and under it is figure, at [`STRONG`] and over it
/// is ground.
const WEAK: f32 = 0.08;
const STRONG: f32 = 0.30;
/// A pixel is part clear only within this many pixels of a clear one (one
/// under [`CLEAR`]): the video's colour runs two or three pixels.
const REACH: u32 = 4;
const CLEAR: u8 = 32;
/// How far from the ground's colour (the distance in RGB) a colour of its
/// hue is the figure's own, for a figure that has that hue.
const OWN_FAR: i32 = 100;
/// How far past a colour's range a channel may come out of a mix.
const OVER: f32 = 8.0;
/// Under this much of a pixel being figure, its own colour can't be told
/// from the ground's mixed into it, and it is clear.
const FAINT: f32 = 0.1;

/// How a frame is keyed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// The figure has nothing of the ground's hue, so that hue is taken out
    /// of every pixel of it, down to [`Options::own`].
    pub free_of_hue: bool,
    /// The most of the ground's hue the figure's own colours have
    /// ([`most_of_hue`] of its still). A yellow has some of green's hue and
    /// an orange some of magenta's: taking all of it out turns them toward
    /// the opposite hue, so only what is over the figure's own goes.
    pub own: u16,
}

/// The most of `ground`'s hue a figure's own colours have: what all but one
/// in a hundred of its whole pixels are at or under. 0 for a ground with no
/// hue.
pub fn most_of_hue(still: &Rgba, ground: [u8; 3]) -> u16 {
    let Some(hue) = Hue::of(ground) else { return 0 };
    let mut has: Vec<u16> = still
        .pixels
        .iter()
        .filter(|p| p[3] == 255)
        .map(|p| {
            hue.along([p[0], p[1], p[2]].map(f32::from))
                .0
                .max(0.0)
                .round() as u16
        })
        .collect();
    if has.is_empty() {
        return 0;
    }
    has.sort_unstable();
    has[(has.len() - 1) * 99 / 100]
}

/// A keyed frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyed {
    /// The frame with its ground clear, its edge part clear, and under each
    /// pixel the figure's own colour (not multiplied by its opacity).
    pub img: Rgba,
    /// The ground's colour as the frame has it.
    pub ground: [u8; 3],
}

/// A colour's place in the colour plane (Cb, Cr).
fn plane(c: [f32; 3]) -> [f32; 2] {
    [
        -0.169 * c[0] - 0.331 * c[1] + 0.5 * c[2],
        0.5 * c[0] - 0.419 * c[1] - 0.081 * c[2],
    ]
}

/// A ground's hue: the way it points in the colour plane, and how strong
/// it is.
#[derive(Debug, Clone, Copy)]
pub struct Hue {
    way: [f32; 2],
    full: f32,
}

impl Hue {
    /// None for a grey, which has no hue to key by.
    pub fn of(ground: [u8; 3]) -> Option<Self> {
        let k = plane(ground.map(f32::from));
        let full = k[0].hypot(k[1]);
        (full >= 16.0).then(|| Self {
            way: [k[0] / full, k[1] / full],
            full,
        })
    }

    /// How much of the ground's hue a colour has, and how much of another.
    fn along(&self, c: [f32; 3]) -> (f32, f32) {
        let p = plane(c);
        (
            p[0] * self.way[0] + p[1] * self.way[1],
            (p[0] * self.way[1] - p[1] * self.way[0]).abs(),
        )
    }

    /// How much a colour is the ground, 0 to 1.
    pub fn ground(&self, c: [u8; 3]) -> f32 {
        let (p, q) = self.along(c.map(f32::from));
        if p <= 0.0 {
            return 0.0;
        }
        let hue = ((HUE_OUT - q / p) / (HUE_OUT - HUE_IN)).clamp(0.0, 1.0);
        let strong = ((p / self.full - WEAK) / (STRONG - WEAK)).clamp(0.0, 1.0);
        hue * strong
    }

    /// The colour with `part` more of the ground's hue, its brightness
    /// kept.
    fn more(&self, c: [f32; 3], part: f32) -> [f32; 3] {
        let [cb, cr] = [part * self.way[0], part * self.way[1]];
        [
            c[0] + 1.402 * cr,
            c[1] - 0.344 * cb - 0.714 * cr,
            c[2] + 1.772 * cb,
        ]
    }

    /// The colour with the ground's hue taken out of it, down to `own`.
    fn without(&self, c: [f32; 3], own: f32) -> [f32; 3] {
        let (p, _) = self.along(c);
        if p > own { self.more(c, own - p) } else { c }
    }

    /// The colour with the hue opposite the ground's taken out of it.
    fn without_opposite(&self, c: [f32; 3]) -> [f32; 3] {
        let (p, _) = self.along(c);
        if p < 0.0 { self.more(c, -p) } else { c }
    }
}

/// Each pixel's least (`least`) or most of its row's `reach` pixels each
/// side and itself, then of its column's.
fn spread(a: &[u8], w: usize, h: usize, reach: usize, least: bool) -> Vec<u8> {
    let pick = |x: u8, y: u8| if least { x.min(y) } else { x.max(y) };
    let mut rows = vec![0u8; a.len()];
    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        for x in 0..w {
            let (lo, hi) = (x.saturating_sub(reach), (x + reach).min(w - 1));
            rows[y * w + x] = row[lo..=hi].iter().copied().reduce(pick).unwrap_or(0);
        }
    }
    let mut out = vec![0u8; a.len()];
    for y in 0..h {
        let (lo, hi) = (y.saturating_sub(reach), (y + reach).min(h - 1));
        for x in 0..w {
            out[y * w + x] = (lo..=hi).map(|n| rows[n * w + x]).reduce(pick).unwrap_or(0);
        }
    }
    out
}

/// For each pixel, the mean colour of the clear pixels within twice
/// [`REACH`] of it, or none where there is no clear pixel that near.
fn beside(frame: &Rgba, by_hue: &[u8], w: usize, h: usize) -> Vec<Option<[f32; 3]>> {
    // Sums over the rectangle from the corner to each pixel, a row and a
    // column of noughts before them.
    let (sw, sh) = (w + 1, h + 1);
    let mut sums = vec![[0u64; 4]; sw * sh];
    for y in 0..h {
        let mut row = [0u64; 4];
        for x in 0..w {
            let p = frame.pixels[y * w + x];
            if by_hue[y * w + x] < CLEAR && p[3] == 255 {
                for n in 0..3 {
                    row[n] += u64::from(p[n]);
                }
                row[3] += 1;
            }
            let above = sums[y * sw + x + 1];
            sums[(y + 1) * sw + x + 1] = [0, 1, 2, 3].map(|n| above[n] + row[n]);
        }
    }
    let reach = 2 * REACH as usize;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let (top, bottom) = (y.saturating_sub(reach), (y + reach + 1).min(h));
        for x in 0..w {
            let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(w));
            let at = |yy: usize, xx: usize| sums[yy * sw + xx];
            let (a, b, c, d) = (
                at(bottom, right),
                at(top, right),
                at(bottom, left),
                at(top, left),
            );
            let of = |n: usize| a[n] + d[n] - b[n] - c[n];
            let count = of(3);
            out.push((count > 0).then(|| [0, 1, 2].map(|n| of(n) as f32 / count as f32)));
        }
    }
    out
}

/// Each pixel a sixth of each neighbour and two thirds of itself, across
/// and then down; the edge's pixels stand for those past it.
fn soften(a: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mix =
        |l: u8, m: u8, r: u8| ((u32::from(l) + 4 * u32::from(m) + u32::from(r) + 3) / 6) as u8;
    let mut rows = vec![0u8; a.len()];
    for y in 0..h {
        for x in 0..w {
            let at = |n: usize| a[y * w + n];
            rows[y * w + x] = mix(at(x.saturating_sub(1)), at(x), at((x + 1).min(w - 1)));
        }
    }
    let mut out = vec![0u8; a.len()];
    for y in 0..h {
        for x in 0..w {
            let at = |n: usize| rows[n * w + x];
            out[y * w + x] = mix(at(y.saturating_sub(1)), at(y), at((y + 1).min(h - 1)));
        }
    }
    out
}

/// The frame with its ground keyed out. `ground` is the colour the figure
/// was asked for on, and the frame's own shade of it is found at its edge;
/// with none, the ground is the commonest colour of the edge. A frame's
/// own clear pixels stay clear.
///
/// An error for a frame with no edge and for a grey ground.
pub fn key(frame: &Rgba, ground: Option<[u8; 3]>, o: Options) -> Result<Keyed, String> {
    let ground = crate::theme_fit::ground_color(frame, ground)
        .or(ground)
        .ok_or("the frame has no edge to find its ground at")?;
    let hue = Hue::of(ground).ok_or_else(|| {
        format!(
            "the ground #{:02X}{:02X}{:02X} is a grey: a figure is keyed off a colour",
            ground[0], ground[1], ground[2]
        )
    })?;
    let (w, h) = (frame.width as usize, frame.height as usize);
    let by_hue: Vec<u8> = frame
        .pixels
        .iter()
        .map(|p| {
            let figure = 1.0 - hue.ground([p[0], p[1], p[2]]);
            (figure * f32::from(p[3])).round() as u8
        })
        .collect();
    let mut by_hue = by_hue;
    if !o.free_of_hue {
        keep_own(frame, ground, &mut by_hue);
    }
    // Part clear at the edge only.
    let clear: Vec<u8> = by_hue.iter().map(|a| u8::from(*a < CLEAR)).collect();
    let edge = spread(&clear, w, h, REACH as usize, false);
    let matte: Vec<u8> = by_hue
        .iter()
        .zip(&edge)
        .zip(&frame.pixels)
        .map(|((a, e), p)| if *e == 0 { p[3] } else { *a })
        .collect();
    // Pulled in by under a pixel.
    let pulled = soften(&spread(&matte, w, h, 1, true), w, h);
    let k = ground.map(f32::from);
    // The ground as it is beside each pixel: the mean of the clear pixels
    // within reach. A model draws a paler glow of the ground round a
    // figure, and an edge pixel is a mix with that glow, not with the flat
    // colour: taking the flat colour out of it leaves the opposite hue.
    let beside = beside(frame, &by_hue, w, h);
    // The most of the hue opposite the ground's that the whole pixels near
    // each pixel have, as a byte (128 is none, less is more of it; 255
    // where no whole pixel is near).
    let whole: Vec<u8> = frame
        .pixels
        .iter()
        .zip(&matte)
        .map(|(p, m)| {
            if *m < 255 || p[3] < 255 {
                return 255;
            }
            let (along, _) = hue.along([p[0], p[1], p[2]].map(f32::from));
            (128.0 + along.min(0.0) / 2.0).round().clamp(0.0, 254.0) as u8
        })
        .collect();
    let near_whole = spread(&whole, w, h, REACH as usize, true);
    let mut img = Rgba::new(frame.width, frame.height);
    for (i, to) in img.pixels.iter_mut().enumerate() {
        let alpha = matte[i].min(pulled[i]);
        if alpha == 0 {
            continue;
        }
        let p = frame.pixels[i];
        let mut c = [p[0], p[1], p[2]].map(f32::from);
        // What the hue says is figure, of the frame's own opacity: the rest
        // of the pixel's colour is the ground's.
        let own = f32::from(matte[i]) / f32::from(p[3]);
        if own < FAINT {
            continue;
        }
        if own < 1.0 {
            let k = beside[i].unwrap_or(k);
            let mixed = [0, 1, 2].map(|n| (c[n] - (1.0 - own) * k[n]) / own);
            // A colour no picture has was no such mix: more of the ground
            // was taken out than was in it, which leaves the opposite hue.
            let out = mixed.iter().any(|v| !(-OVER..=255.0 + OVER).contains(v));
            c = mixed.map(|v| v.clamp(0.0, 255.0));
            if out {
                c = hue.without_opposite(c);
            }
            // The ground round a figure is often a paler glow of itself,
            // so the mix takes out more of the ground than was there and
            // leaves a speck of the opposite hue. An edge pixel has no
            // more of that hue than the whole pixels beside it.
            let floor = match near_whole[i] {
                255 => 0.0,
                b => (f32::from(b) - 128.0) * 2.0,
            };
            let (along, _) = hue.along(c);
            if along < floor {
                c = hue.more(c, floor - along);
            }
        }
        if o.free_of_hue {
            c = hue.without(c.map(|v| v.clamp(0.0, 255.0)), f32::from(o.own));
        }
        let c = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
        *to = [c[0], c[1], c[2], alpha];
    }
    // Specks go, with the part-clear pixels round them.
    let parts = crate::theme_ops::without_specks(&img);
    let solid: Vec<u8> = parts.pixels.iter().map(|p| u8::from(p[3] >= 128)).collect();
    for (to, near) in img.pixels.iter_mut().zip(spread(&solid, w, h, 2, false)) {
        if near == 0 {
            *to = [0; 4];
        }
    }
    Ok(Keyed { img, ground })
}

/// Makes whole in `by_hue` each area of the ground's hue that is the
/// figure's own: one the ground round the figure does not reach, with
/// under an eighth of its pixels within [`OWN_FAR`] of the ground's
/// colour. A gap the figure shuts in has the ground's colour and goes.
fn keep_own(frame: &Rgba, ground: [u8; 3], by_hue: &mut [u8]) {
    let w = frame.width;
    let mut mask = Rgba::new(frame.width, frame.height);
    for ((to, a), p) in mask.pixels.iter_mut().zip(by_hue.iter()).zip(&frame.pixels) {
        if *a < 128 && p[3] >= 128 {
            to[3] = 255;
        }
    }
    for part in crate::theme_ops::parts(&mask) {
        let at_edge = part
            .iter()
            .any(|&(x, y)| x == 0 || y == 0 || x + 1 == frame.width || y + 1 == frame.height);
        let grounds = part
            .iter()
            .filter(|&&(x, y)| crate::theme_fit::near_color(frame.get(x, y), ground, OWN_FAR))
            .count();
        if !at_edge && grounds * 8 < part.len() {
            for (x, y) in part {
                by_hue[(y * w + x) as usize] = frame.get(x, y)[3];
            }
        }
    }
}

/// The box of the pixels `least` opaque and more, `[x0, y0, x1, y1)`: a
/// keyed frame's figure, for a clip's one crop box.
/// [`crate::theme_clip::solid`] is this at 128.
pub fn figure(img: &Rgba, least: u8) -> Option<[u32; 4]> {
    let mut b = [u32::MAX, u32::MAX, 0, 0];
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] >= least {
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            }
        }
    }
    (b[2] > b[0]).then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u32 = 96;
    /// The made-up figure's box and how wide its outline is.
    const BOX: [u32; 4] = [24, 16, 72, 80];
    const LINE: u32 = 6;
    const DARK: [u8; 3] = [40, 40, 48];
    const PALE: [u8; 3] = [214, 208, 190];

    fn mix(a: [u8; 3], b: [u8; 3], of_b: f32) -> [u8; 3] {
        [0, 1, 2].map(|n| (f32::from(a[n]) * (1.0 - of_b) + f32::from(b[n]) * of_b).round() as u8)
    }

    /// How deep in the figure's box a pixel is: 0 on its edge, None
    /// outside it.
    fn depth(x: u32, y: u32) -> Option<u32> {
        (x >= BOX[0] && y >= BOX[1] && x < BOX[2] && y < BOX[3]).then(|| {
            (x - BOX[0])
                .min(y - BOX[1])
                .min(BOX[2] - 1 - x)
                .min(BOX[3] - 1 - y)
        })
    }

    /// A box with an outline, filled by `fill` (None: a gap the ground
    /// shows through).
    fn figure_of(
        line: [u8; 3],
        fill: impl Fn(u32, u32) -> Option<[u8; 3]>,
    ) -> impl Fn(u32, u32) -> Option<[u8; 3]> {
        move |x, y| match depth(x, y)? {
            d if d < LINE => Some(line),
            _ => fill(x, y),
        }
    }

    /// A frame as a video has it: `paint` on `ground`, a paler glow of the
    /// ground 4 pixels round the figure, and the colour (not the
    /// brightness) run 2 pixels each way.
    fn filmed(ground: [u8; 3], paint: impl Fn(u32, u32) -> Option<[u8; 3]>) -> Rgba {
        let n = SIZE as i64;
        let at = |x: i64, y: i64| paint(x.clamp(0, n - 1) as u32, y.clamp(0, n - 1) as u32);
        let around = |x: i64, y: i64, r: i64| {
            (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (x + dx, y + dy)))
        };
        let drawn = |x: i64, y: i64| {
            let c = at(x, y).unwrap_or_else(|| {
                if around(x, y, 4).any(|(i, j)| at(i, j).is_some()) {
                    mix(ground, [255; 3], 0.5)
                } else {
                    ground
                }
            });
            c.map(f32::from)
        };
        let mut img = Rgba::new(SIZE, SIZE);
        for y in 0..n {
            for x in 0..n {
                let c = drawn(x, y);
                let light = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                let [mut cb, mut cr] = [0f32; 2];
                for (i, j) in around(x, y, 2) {
                    let p = plane(drawn(i, j));
                    cb += p[0] / 25.0;
                    cr += p[1] / 25.0;
                }
                let c = [
                    light + 1.402 * cr,
                    light - 0.344 * cb - 0.714 * cr,
                    light + 1.772 * cb,
                ]
                .map(|v| v.round().clamp(0.0, 255.0) as u8);
                img.set(x as u32, y as u32, [c[0], c[1], c[2], 255]);
            }
        }
        img
    }

    /// The kept pixels with a tenth of the ground's strength of its hue.
    fn of_ground(img: &Rgba, ground: [u8; 3]) -> usize {
        let hue = Hue::of(ground).unwrap();
        img.pixels
            .iter()
            .filter(|p| {
                let (a, b) = hue.along([p[0], p[1], p[2]].map(f32::from));
                p[3] > 40 && a >= 0.1 * hue.full && b <= a * HUE_OUT
            })
            .count()
    }

    /// The share of the outline's opacity that is left, and the least of
    /// its inner half's.
    fn outline(img: &Rgba) -> (f64, u8) {
        let (mut sum, mut n, mut inner) = (0u32, 0u32, 255u8);
        for y in 0..SIZE {
            for x in 0..SIZE {
                if let Some(d) = depth(x, y).filter(|d| *d < LINE) {
                    let a = img.get(x, y)[3];
                    sum += u32::from(a);
                    n += 1;
                    if d >= LINE / 2 {
                        inner = inner.min(a);
                    }
                }
            }
        }
        (f64::from(sum) / f64::from(n * 255), inner)
    }

    #[test]
    fn each_ground_goes_with_its_glow_and_its_run_and_the_outline_stays() {
        for name in ["magenta", "green", "blue", "cyan", "yellow"] {
            let ground = gp_mcp::layers::ground_rgb(name).unwrap();
            let frame = filmed(ground, figure_of(DARK, |_, _| Some(PALE)));
            assert!(
                of_ground(&frame, ground) > 4000,
                "{name}: the frame is on it"
            );
            // The ground is found at the frame's edge.
            let k = key(&frame, None, Options::default()).unwrap();
            assert!(crate::theme_fit::near_color(
                [ground[0], ground[1], ground[2], 255],
                k.ground,
                12
            ));
            assert_eq!(of_ground(&k.img, ground), 0, "{name}");
            let (left, inner) = outline(&k.img);
            assert!(left > 0.6 && inner >= 230, "{name}: {left} {inner}");
            // Nothing a pixel past the figure's box, and its edge is part
            // clear.
            let all = figure(&k.img, 1).unwrap();
            assert!(
                (0..4).all(|n| all[n].abs_diff(BOX[n]) <= 1),
                "{name}: {all:?}"
            );
            let rim = k.img.get(BOX[0], 48)[3];
            assert!(rim > 0 && rim < 128, "{name}: {rim}");
            let solid = figure(&k.img, 128).unwrap();
            assert!((1..=2).contains(&(solid[0] - BOX[0])), "{name}: {solid:?}");
        }
    }

    #[test]
    fn an_outline_forty_degrees_from_the_ground_stays_its_own_colour() {
        // Magenta is at 300 degrees; this purple is at 260.
        let (ground, purple) = ([255, 0, 255], [48, 31, 102]);
        let frame = filmed(ground, figure_of(purple, |_, _| Some(PALE)));
        let k = key(&frame, Some(ground), Options::default()).unwrap();
        let (left, inner) = outline(&k.img);
        assert!(left > 0.6 && inner >= 230, "{left} {inner}");
        let mid = k.img.get(BOX[0] + LINE / 2, 48);
        assert!(crate::theme_fit::near_color(mid, purple, 8), "{mid:?}");
    }

    /// A yellow has some of green's hue: with it named as the figure's own
    /// it stays, and without it turns toward pink.
    #[test]
    fn the_figures_own_share_of_the_grounds_hue_stays() {
        let hue = Hue::of([0, 255, 0]).unwrap();
        let yellow = [220.0, 180.0, 90.0];
        let (own, _) = hue.along(yellow);
        assert!(own > 5.0, "{own}");
        assert_eq!(hue.without(yellow, own), yellow);
        let all_out = hue.without(yellow, 0.0);
        assert!(
            all_out[0] > yellow[0] && all_out[1] < yellow[1],
            "{all_out:?}"
        );
        let mut still = Rgba::new(4, 4);
        still.pixels.fill([220, 180, 90, 255]);
        assert_eq!(f32::from(most_of_hue(&still, [0, 255, 0])), own.round());
    }

    #[test]
    fn free_of_hue_takes_a_cast_out_and_leaves_a_grey_and_a_far_hue() {
        let ground = [0, 255, 0];
        let (grey, red) = ([150, 150, 150], [200, 60, 50]);
        let cast = mix(grey, ground, 0.2);
        let frame = filmed(
            ground,
            figure_of(DARK, |_, y| {
                Some([grey, red, cast][((y - 22) / 18).min(2) as usize])
            }),
        );
        let hue = Hue::of(ground).unwrap();
        let k = key(
            &frame,
            Some(ground),
            Options {
                free_of_hue: true,
                own: 0,
            },
        )
        .unwrap();
        // The cast is whole, no hole in the figure, and a grey as bright.
        let c = k.img.get(48, 66);
        assert_eq!(c[3], 255);
        let had = hue.along(cast.map(f32::from)).0;
        let has = hue.along([c[0], c[1], c[2]].map(f32::from)).0;
        assert!(had > 0.15 * hue.full && has.abs() < 2.0, "{had} {has}");
        let light = |c: [u8; 3]| {
            0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])
        };
        assert!(
            (light(cast) - light([c[0], c[1], c[2]])).abs() < 2.0,
            "{c:?}"
        );
        assert_eq!(k.img.get(48, 31), [grey[0], grey[1], grey[2], 255]);
        assert_eq!(k.img.get(48, 49), [red[0], red[1], red[2], 255]);
    }

    #[test]
    fn a_figure_with_the_grounds_hue_keeps_it_and_a_gap_it_shuts_in_goes() {
        let ground = [0, 255, 0];
        let leaf = [30, 140, 50];
        // A leaf-green band over a gap the ground shows through.
        let frame = filmed(
            ground,
            figure_of(DARK, |x, y| match y {
                24..44 => Some(leaf),
                52..72 if (38..58).contains(&x) => None,
                _ => Some(PALE),
            }),
        );
        let k = key(&frame, Some(ground), Options::default()).unwrap();
        assert_eq!(k.img.get(48, 34), [leaf[0], leaf[1], leaf[2], 255]);
        assert_eq!(k.img.get(48, 62)[3], 0);
        // Said to have none of that hue, the band is ground.
        let k = key(
            &frame,
            Some(ground),
            Options {
                free_of_hue: true,
                own: 0,
            },
        )
        .unwrap();
        assert_eq!(k.img.get(48, 34)[3], 0);
    }
}
