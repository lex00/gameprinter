//! A large-art look's built stage painted offline, as the page paints it
//! (scripts/web/page/art-depth.js, `paintStage`): the backdrop's gradient from
//! top to bottom, then each draw in order, the last on top: a piece's part
//! scaled into its box, mirrored where it is flipped, its brightness by its
//! shade, cut to its clip; the backdrop again over a backdrop draw's box. An
//! arcade game's room (`#+ room`) is such a stage, so a tool that draws a
//! theme's frame without the page (`gp theme look coverage --look`) draws
//! the room as the person sees it, where it drew a flat colour.
//!
//! A frame's draws over a stage are painted here too ([`draws`]), and a
//! room the theme builds beside the board's own screen with no game played
//! ([`room`], for `gp theme look coverage --rooms`), so a theme's rooms are
//! seen before anyone plays them (row room-preview-offline). A frame's
//! pictures are sampled to the nearest pixel, where the page smooths them,
//! and a draw's `cut` (the console's sprite limit) is left out of the game's
//! own pictures alone ([`Pictures::with_own`]). A
//! draw with a transform is sampled as the page's canvas samples it
//! ([`Turned`]), so the two are held together there (GitHub issue 321;
//! docs/formats/format-v1.md, "The two painters"), and so is a layer that
//! is turned ([`slant`]; GitHub issue 341), whole when it leans too
//! ([`level_sheet`]), and a per-line layer ([`line_span`]; GitHub issue 347). A letter of a theme's
//! font is put down one pixel to one, as the page puts it (GitHub issue
//! 335); [`Art::canvas`] is the scale painted at when it isn't the look's.
//! A panel's part is smoothed as the page smooths it (GitHub issue 339).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gp_present::art::room::Cells;
use gp_present::art::stage::{Stage, StageSrc};
use gp_present::art::{ART_SUB, Art, ArtDraw, Of, Src};
use gp_present::font::Letter;
use gp_theme::pix::Rgba;

use crate::board::{BoardArt, BoardTheme, BuiltRoom};

/// A theme's pictures as its draws name them, each read from the theme's
/// folder once (`files`, by [`Art::files`] number; None for one that
/// won't read), and each stage or room it built painted once (`stages`,
/// by its picture's number).
pub struct Pictures {
    dir: PathBuf,
    files: BTreeMap<u32, Option<Rgba>>,
    stages: BTreeMap<u32, Option<Rgba>>,
    /// Each letter drawn, by its font, itself and its size.
    letters: BTreeMap<(u32, char, u32), Letter>,
    /// The game's own pictures, by the presentation's numbers, and each
    /// filled with a color it was drawn in.
    own: Vec<Option<Rgba>>,
    tints: BTreeMap<(u32, [u8; 3]), Option<Rgba>>,
    /// The smaller copies made of a file for a turned ground, by its number.
    copies: BTreeMap<u32, Copies>,
}

impl Pictures {
    /// The pictures of the theme whose `art.txt` is in `dir` (its files
    /// are named from there).
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Pictures {
            dir: dir.to_owned(),
            files: BTreeMap::new(),
            stages: BTreeMap::new(),
            letters: BTreeMap::new(),
            own: Vec::new(),
            tints: BTreeMap::new(),
            copies: BTreeMap::new(),
        }
    }

    /// With the game's own pictures, by the presentation's numbers, so
    /// [`draws`] paints what the look leaves to the game too.
    #[must_use]
    pub fn with_own(mut self, own: Vec<Option<Rgba>>) -> Self {
        self.own = own;
        self
    }

    /// The game's own picture `n`.
    fn own(&self, n: u32) -> Option<&Rgba> {
        self.own.get(n as usize).and_then(Option::as_ref)
    }

    /// The game's own picture `n` as a mask filled with `c`.
    fn tint(&mut self, n: u32, c: [u8; 3]) -> Option<&Rgba> {
        let own = &self.own;
        self.tints
            .entry((n, c))
            .or_insert_with(|| {
                let mut p = own.get(n as usize)?.clone()?;
                for px in &mut p.pixels {
                    *px = [c[0], c[1], c[2], px[3]];
                }
                Some(p)
            })
            .as_ref()
    }

    /// The look's files asked for that couldn't be read.
    #[must_use]
    pub fn missing(&self, art: &Art) -> Vec<String> {
        self.files
            .iter()
            .filter(|(_, p)| p.is_none())
            .filter_map(|(n, _)| art.files.get(*n as usize).cloned())
            .collect()
    }

    /// File `n` of the look, read the first time it is asked for.
    fn file(&mut self, art: &Art, n: u32) -> Option<&Rgba> {
        let dir = &self.dir;
        self.files
            .entry(n)
            .or_insert_with(|| {
                art.files
                    .get(n as usize)
                    .and_then(|f| Rgba::load(&dir.join(f)).ok())
            })
            .as_ref()
    }

    /// The stage or room built over picture `pic`, painted ([`stage`]), if
    /// the look built one.
    fn stage(&mut self, art: &Art, pic: u32) -> Option<&Rgba> {
        if !self.stages.contains_key(&pic) {
            let painted = art.stage(pic).map(|st| {
                let pieces: BTreeMap<u32, Rgba> = stage_pieces(st)
                    .into_iter()
                    .filter_map(|p| Some((p, self.file(art, p)?.clone())))
                    .collect();
                stage(st, &pieces)
            });
            self.stages.insert(pic, painted);
        }
        self.stages.get(&pic).and_then(Option::as_ref)
    }
}

/// `c` over the pixel at (x, y), `alpha` (0 to 255) of it.
fn blend(img: &mut Rgba, x: i64, y: i64, c: [u8; 3], alpha: u32) {
    if x < 0 || y < 0 || alpha == 0 {
        return;
    }
    let (x, y) = (x as u32, y as u32);
    if x >= img.width || y >= img.height {
        return;
    }
    let under = img.get(x, y);
    let mix = |n: u8, o: u8| ((u32::from(n) * alpha + u32::from(o) * (255 - alpha)) / 255) as u8;
    img.set(
        x,
        y,
        [
            mix(c[0], under[0]),
            mix(c[1], under[1]),
            mix(c[2], under[2]),
            255,
        ],
    );
}

/// How a point one way across a picture (in its pixels) lies between the
/// middles of two of them: the first one's number, and how much of the next
/// one there is, in 256ths, to the nearest.
///
/// That is how a browser's canvas weighs them when the page asks it to
/// (`exact` in art-depth.js): one painted by the graphics card always, and one
/// painted by the processor at the quality the page sets. Left to itself the
/// second weighs in sixteenths, rounded down, and until GitHub issue 407 this
/// was three eighths of the way from that to the point. The two canvases were
/// then up to 26 of 255 apart on a picture's sharpest pixels, and no one rule
/// here was within the tolerance of both.
fn between_pixels(v: f64) -> (i64, u32) {
    let n = ((v - 0.5) * 256.0).round() as i64;
    (n >> 8, (n & 255) as u32)
}

/// The picture's colour at a point of it (in its pixels), its four nearest
/// pixels weighed as the page's canvas weighs them ([`between_pixels`]), each
/// by its opacity, the picture's edge held past it. The colour comes
/// multiplied by its opacity.
fn smooth(p: &Rgba, at: [f64; 2]) -> [f64; 4] {
    let [(x, fx), (y, fy)] = at.map(|v| {
        let (low, part) = between_pixels(v);
        (low, f64::from(part) / 256.0)
    });
    let get = |i: i64, j: i64| {
        let c = p.get(
            i.clamp(0, i64::from(p.width) - 1) as u32,
            j.clamp(0, i64::from(p.height) - 1) as u32,
        );
        let a = f64::from(c[3]);
        [0, 1, 2, 3].map(|k| {
            if k == 3 {
                a
            } else {
                f64::from(c[k]) * a / 255.0
            }
        })
    };
    let four = [get(x, y), get(x + 1, y), get(x, y + 1), get(x + 1, y + 1)];
    [0, 1, 2, 3].map(|k| {
        (four[0][k] * (1.0 - fx) + four[1][k] * fx) * (1.0 - fy)
            + (four[2][k] * (1.0 - fx) + four[3][k] * fx) * fy
    })
}

/// The most of a picture's pixels one of the image's goes over before a copy
/// half the size is sampled. The page's painter has the same (`STEP`), and
/// says why it is under the square root of 2.
const STEP: f64 = 1.4;

/// How many times a picture `size` pixels one way is halved that way, so that
/// one of the image's pixels, which goes over `step` of the picture's, goes
/// over [`STEP`] of the copy's at most.
fn halvings(mut step: f64, size: u32) -> u32 {
    let mut n = 0;
    while step > STEP && size >> n > 1 {
        step /= 2.0;
        n += 1;
    }
    n
}

/// Smaller copies of one picture, each made the first time it is sampled, by
/// how many times it is halved across and down: far off, one of the image's
/// pixels goes over many of a ground's, and the four nearest alone flicker as
/// the camera moves (GitHub issue 360).
#[derive(Default)]
struct Copies(BTreeMap<[u32; 2], Rgba>);

impl Copies {
    /// The copy `n` of `p`: halved across first, then down, each from the one
    /// before it. Halved no times it is `p`.
    fn of<'a>(&'a mut self, p: &'a Rgba, n: [u32; 2]) -> &'a Rgba {
        if n == [0, 0] {
            return p;
        }
        for k in 1..=n[0] {
            self.make(p, [k, 0], [k - 1, 0], [true, false]);
        }
        for k in 1..=n[1] {
            self.make(p, [n[0], k], [n[0], k - 1], [false, true]);
        }
        &self.0[&n]
    }

    fn make(&mut self, p: &Rgba, n: [u32; 2], from: [u32; 2], way: [bool; 2]) {
        if !self.0.contains_key(&n) {
            let made = halved(self.0.get(&from).unwrap_or(p), way);
            self.0.insert(n, made);
        }
    }
}

/// `p` at half its size, rounded down, across or down: each pixel the average
/// of the part of `p` it stands on, weighed by opacity. Whole numbers, and the
/// page's `halved` has the same.
fn halved(p: &Rgba, [across, down]: [bool; 2]) -> Rgba {
    let half = |v: u32, on: bool| if on { (v / 2).max(1) } else { v };
    let mut out = Rgba::new(half(p.width, across), half(p.height, down));
    let (own, to) = if across {
        (p.width, out.width)
    } else {
        (p.height, out.height)
    };
    for y in 0..out.height {
        for x in 0..out.width {
            let at = if across { x } else { y };
            // In parts of a pixel of `p`, `to` to one.
            let [lo, hi] = [at * own, (at + 1) * own];
            let mut sum = [0u64; 4];
            for n in lo / to..hi.div_ceil(to) {
                let part = u64::from(hi.min((n + 1) * to) - lo.max(n * to));
                let c = if across { p.get(n, y) } else { p.get(x, n) };
                let a = u64::from(c[3]) * part;
                for k in 0..3 {
                    sum[k] += u64::from(c[k]) * a;
                }
                sum[3] += a;
            }
            let a = sum[3].max(1);
            let c = [0, 1, 2].map(|k| ((sum[k] + a / 2) / a) as u8);
            let own = u64::from(own);
            out.set(x, y, [c[0], c[1], c[2], ((sum[3] + own / 2) / own) as u8]);
        }
    }
    out
}

/// Four pixels of a picture and how much of each there is, 65536 in all: of
/// two columns and two rows, `part` of the second of each in 256ths.
fn four(p: &Rgba, xs: [i64; 2], ys: [i64; 2], [fx, fy]: [u32; 2]) -> [([u8; 4], u32); 4] {
    let get = |x: i64, y: i64| p.pixels[(y * i64::from(p.width) + x) as usize];
    [
        (get(xs[0], ys[0]), (256 - fx) * (256 - fy)),
        (get(xs[1], ys[0]), fx * (256 - fy)),
        (get(xs[0], ys[1]), (256 - fx) * fy),
        (get(xs[1], ys[1]), fx * fy),
    ]
}

/// [`four`] pixels weighed together over the image's pixel `under`, `over`
/// strong; with none, put on a clear sheet as they are. The weights are 65536
/// in all, and a colour is weighed by its opacity: 65536 * 255 * 255 is within
/// a u32.
fn lay_four(under: &mut [u8; 4], four: [([u8; 4], u32); 4], over: Option<u32>) {
    const ALL: u32 = 1 << 16;
    let whole = 255.0 * 255.0 * f64::from(ALL);
    let alpha = over.unwrap_or(255);
    let a: u32 = four.iter().map(|(c, w)| u32::from(c[3]) * w).sum();
    let strong = |n: usize| -> u32 {
        four.iter()
            .map(|(c, w)| u32::from(c[n]) * u32::from(c[3]) * w)
            .sum()
    };
    if a == 255 * ALL && alpha == 255 {
        for (n, to) in under.iter_mut().enumerate().take(3) {
            let c: u32 = four.iter().map(|(c, w)| u32::from(c[n]) * w).sum();
            *to = ((c + ALL / 2) / ALL) as u8;
        }
    } else if over.is_none() {
        for (n, to) in under.iter_mut().enumerate().take(3) {
            *to = ((strong(n) + a / 2) / a.max(1)) as u8;
        }
        under[3] = ((a + ALL / 2) / ALL) as u8;
        return;
    } else if a > 0 {
        let left = 1.0 - f64::from(a * alpha) / whole;
        for (n, to) in under.iter_mut().enumerate().take(3) {
            let c = f64::from(strong(n)) * f64::from(alpha) / whole;
            *to = (c + f64::from(*to) * left).round() as u8;
        }
    }
    under[3] = 255;
}

/// The picture's pixel at a point of it, as [`smooth`] gives a colour.
fn nearest(p: &Rgba, at: [f64; 2]) -> [f64; 4] {
    let c = p.get(
        (at[0].floor() as i64).clamp(0, i64::from(p.width) - 1) as u32,
        (at[1].floor() as i64).clamp(0, i64::from(p.height) - 1) as u32,
    );
    let a = f64::from(c[3]);
    [
        f64::from(c[0]) * a / 255.0,
        f64::from(c[1]) * a / 255.0,
        f64::from(c[2]) * a / 255.0,
        a,
    ]
}

/// `part` (0 to 1) of a colour [`smooth`] gives over the pixel at (x, y).
fn lay(img: &mut Rgba, x: i64, y: i64, c: [f64; 4], part: f64) {
    let (x, y) = (x as u32, y as u32);
    let under = img.get(x, y);
    let left = 1.0 - c[3] / 255.0 * part;
    let mix = |k: usize| (c[k] * part + f64::from(under[k]) * left).round() as u8;
    img.set(x, y, [mix(0), mix(1), mix(2), 255]);
}

/// Where a part of a picture is taken from one way, in the picture's own
/// pixels: `at` and `len` of its `own`, drawn `to` pixels long. One drawn
/// larger than it is starts and ends at the middle of its edge pixels where
/// the picture goes on past them, so nothing beside it is smoothed into it.
fn taken([at, len]: [f64; 2], own: f64, to: f64) -> [f64; 2] {
    if to <= len {
        return [at, len];
    }
    let a = if at > 0.0 { 0.5 } else { 0.0 };
    let b = if at + len < own { 0.5 } else { 0.0 };
    [at + a, (len - a - b).max(1.0 / 1024.0)]
}

/// A part of a picture (`Src::Part`, a panel's) painted on the whole pixels
/// of its box, smoothed as the page's `paintPart` smooths it. `part` is the
/// draw's part and `whole` the picture's size, in one unit.
fn part(
    img: &mut Rgba,
    origin: [i64; 2],
    scale: i64,
    d: &ArtDraw,
    p: &Rgba,
    (part, whole): ([i64; 4], [i64; 2]),
) {
    let px = |v: i64| (v * scale).div_euclid(ART_SUB);
    let (at, size) = ([px(d.x), px(d.y)], [px(d.w), px(d.h)]);
    let [across, down] = [0, 1].map(|k| {
        let own = f64::from([p.width, p.height][k]);
        let from = [part[k], part[k + 2]].map(|v| v as f64 * own / whole[k] as f64);
        taken(from, own, size[k] as f64)
    });
    let (iw, ih) = (i64::from(img.width), i64::from(img.height));
    let [x0, y0] = [0, 1].map(|k| origin[k] + at[k]);
    for y in y0.max(0)..(y0 + size[1]).min(ih) {
        for x in x0.max(0)..(x0 + size[0]).min(iw) {
            let from = |v: i64, start: i64, [s, len]: [f64; 2], n: i64| {
                s + ((v - start) as f64 + 0.5) * len / n as f64
            };
            let at = [from(x, x0, across, size[0]), from(y, y0, down, size[1])];
            lay(img, x, y, smooth(p, at), f64::from(d.alpha) / 255.0);
        }
    }
}

/// The colour `at` of `n` steps from `top` to `bottom`.
fn between(top: [u8; 3], bottom: [u8; 3], at: i64, n: i64) -> [u8; 3] {
    let n = n.max(1);
    let at = at.clamp(0, n);
    let mix = |a: u8, b: u8| (i64::from(a) + (i64::from(b) - i64::from(a)) * at / n) as u8;
    [
        mix(top[0], bottom[0]),
        mix(top[1], bottom[1]),
        mix(top[2], bottom[2]),
    ]
}

/// A frame's draws painted onto `img`, `scale` of its pixels to a game
/// pixel and the window's top left at `origin` (its pixels): each of the
/// look's pictures (`Src::Art`) and each stage or room it built
/// (`Src::Stage`, painted once) over its box, mirrored as the draw has it
/// and cut to its `clip`, `alpha` of it over what is under it; a fill's
/// colour; the backdrop's gradient (`backdrop`, the frame's). The game's
/// own pictures (`Src::Own`, `Src::Tint`) are painted when `pics` was given
/// them ([`Pictures::with_own`]); else they are the caller's, who paints the
/// board's picture where it falls among them.
pub fn draws(
    img: &mut Rgba,
    origin: [i64; 2],
    scale: i64,
    list: &[ArtDraw],
    art: &Art,
    backdrop: Option<([u8; 3], [u8; 3], i64, i64)>,
    pics: &mut Pictures,
) {
    let px = |v: i64| v * scale / ART_SUB;
    let (iw, ih) = (i64::from(img.width), i64::from(img.height));
    for d in list {
        if let Src::Letter {
            font,
            ch,
            size,
            color,
        } = d.src
        {
            let Some(f) = art.font(font) else {
                continue;
            };
            let l = pics
                .letters
                .entry((font, ch, size))
                .or_insert_with(|| f.letter(ch, size));
            // Rounded down left of the window's edge too.
            let at = [d.x, d.y].map(|v| (v * scale).div_euclid(ART_SUB));
            for (i, &c) in l.cover.iter().enumerate() {
                let (x, y) = (i as i64 % i64::from(l.w), i as i64 / i64::from(l.w));
                let alpha = u32::from(c) * u32::from(d.alpha) / 255;
                blend(
                    img,
                    origin[0] + at[0] + x,
                    origin[1] + at[1] + y,
                    color,
                    alpha,
                );
            }
            continue;
        }
        if let Src::Part {
            art: file,
            part: from,
            whole,
        } = d.src
        {
            let mut copies = pics.copies.remove(&file).unwrap_or_default();
            if let Some(p) = pics.file(art, file) {
                // Drawn small, a smaller copy of the picture is sampled, as
                // the page has it (`paintPart`).
                let by = [0, 1].map(|k| {
                    let own = [p.width, p.height][k];
                    let len = from[k + 2] as f64 * f64::from(own) / whole[k] as f64;
                    halvings(len / px([d.w, d.h][k]).max(1) as f64, own)
                });
                part(img, origin, scale, d, copies.of(p, by), (from, whole));
            }
            pics.copies.insert(file, copies);
            continue;
        }
        let mut b = [origin[0] + px(d.x), origin[1] + px(d.y), px(d.w), px(d.h)];
        // A box of a colour covers one of the image's pixels at least: a far
        // particle is a speck, not gone. The page's `paintFill` draws the
        // same boxes.
        if matches!(d.src, Src::Fill(_)) && d.w > 0 && d.h > 0 {
            b[2] = b[2].max(1);
            b[3] = b[3].max(1);
        }
        if b[2] <= 0 || b[3] <= 0 {
            continue;
        }
        // The box cut to the clip and the picture.
        let [mut x0, mut y0, mut x1, mut y1] = [b[0], b[1], b[0] + b[2], b[1] + b[3]];
        if let Some([cx, cy, cw, ch]) = d.clip {
            let [cx, cy] = [origin[0] + px(cx), origin[1] + px(cy)];
            x0 = x0.max(cx);
            y0 = y0.max(cy);
            x1 = x1.min(cx + px(cw));
            y1 = y1.min(cy + px(ch));
        }
        let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(iw), y1.min(ih));
        let alpha = u32::from(d.alpha);
        match d.src {
            Src::Fill(c) => {
                for y in y0..y1 {
                    for x in x0..x1 {
                        blend(img, x, y, c, alpha);
                    }
                }
                continue;
            }
            Src::Backdrop => {
                if let Some((top, bottom, t0, t1)) = backdrop {
                    let (t0, t1) = (origin[1] + px(t0), origin[1] + px(t1));
                    for y in y0..y1 {
                        let c = between(top, bottom, y - t0, t1 - t0);
                        for x in x0..x1 {
                            blend(img, x, y, c, alpha);
                        }
                    }
                }
                continue;
            }
            _ => {}
        }
        // The file whose smaller copies are kept: none for a picture drawn
        // toward white, whose copies are its own.
        let kept = match d.src {
            Src::Art(n) if d.white == 0 => Some(n),
            _ => None,
        };
        let mut copies = match kept {
            Some(n) if !d.slants.is_empty() || !d.lines.is_empty() || d.transform.is_some() => {
                pics.copies.remove(&n).unwrap_or_default()
            }
            _ => Copies::default(),
        };
        let pic = match d.src {
            Src::Art(n) => pics.file(art, n),
            Src::Stage(l) => pics.stage(art, l),
            Src::Own(n) => pics.own(n),
            Src::Tint(n, c) => pics.tint(n, c),
            _ => None,
        };
        // The game's own pictures stay sharp, and lose what the console's
        // sprite limit drops, as on the page.
        let game = matches!(d.src, Src::Own(_) | Src::Tint(..));
        let Some(p) = pic else {
            continue;
        };
        // A body in a burst of light (GitHub issue 447): its picture toward
        // white, its shape as it is, as the page has it (`whitened`).
        let lit;
        let p = if d.white > 0 {
            lit = whitened(p, d.white);
            &lit
        } else {
            p
        };
        // A ground seen by a camera that leans (GitHub issue 326) is painted
        // level on a sheet of its own, and the sheet is turned as a picture
        // is.
        let sheet;
        let (p, slants) = if d.transform.is_some() && !d.slants.is_empty() {
            sheet = level_sheet(p, d, scale, &mut copies);
            // The picture's copies are kept, and the sheet has its own.
            if let Some(n) = kept {
                pics.copies.insert(n, std::mem::take(&mut copies));
            }
            (&sheet, &[][..])
        } else {
            (p, &d.slants[..])
        };
        let (pw, ph) = (i64::from(p.width), i64::from(p.height));
        // A per-line layer: each screen line takes its own row of the
        // picture at its own width and shift ([`line_span`]).
        if !d.lines.is_empty() {
            for l in &d.lines {
                let span = line_span(
                    *l,
                    [origin[0] + px(d.x), origin[1]],
                    px(d.w),
                    scale,
                    [pw, ph],
                );
                // A line drawn narrow samples a copy halved across, as the
                // page has it (`paintStrip`).
                let sized = copies.of(p, [halvings(1.0 / span.wide.abs(), p.width), 0]);
                let sw = i64::from(sized.width);
                let by = sw as f64 / pw as f64;
                let cols = span.x0.max(x0)..span.x1.min(x1);
                for y in span.y0.max(y0)..span.y1.min(y1) {
                    let (v, fy) = between_pixels(span.down(y));
                    let ys = [v, v + 1].map(|v| v.clamp(0, ph - 1));
                    for x in cols.clone() {
                        let (u, fx) = between_pixels(span.across(x) * by);
                        let xs = [u, u + 1].map(|u| u.clamp(0, sw - 1));
                        let at = (y * iw + x) as usize;
                        lay_four(
                            &mut img.pixels[at],
                            four(sized, xs, ys, [fx, fy]),
                            Some(alpha),
                        );
                    }
                }
            }
            if let Some(n) = kept {
                pics.copies.insert(n, copies);
            }
            continue;
        }
        // A turned layer: each screen line samples the picture along its
        // own line, pixel by pixel.
        if !slants.is_empty() {
            let left = origin[0] as f64 + d.x as f64 * scale as f64 / ART_SUB as f64;
            for l in slants {
                let top = origin[1] + l[0] * scale;
                let rows = [top.max(y0), (top + scale).min(y1)];
                slant(
                    img,
                    p,
                    l,
                    scale,
                    [left, top as f64],
                    [x0, x1],
                    rows,
                    Some(alpha),
                    d.w,
                    &mut copies,
                );
            }
            if let Some(n) = kept {
                pics.copies.insert(n, copies);
            }
            continue;
        }
        // A transform: every pixel of the turned box's bounds is taken
        // back through the matrix to the picture ([`Turned`]).
        // The identity is no transform: painted as a draw with none, but in
        // a box that starts between two of the image's pixels.
        let whole = |v: i64| v * scale % ART_SUB == 0;
        let still = |t: &[i64; 6]| {
            *t == gp_present::place::IDENTITY
                && whole(d.x)
                && whole(d.y)
                && whole(d.w)
                && whole(d.h)
        };
        if let Some(t) = d.transform.filter(|t| !still(t)) {
            let Some(t) = Turned::new(t, d, origin, scale) else {
                continue;
            };
            let [bx0, by0, bx1, by1] = t.bounds();
            // Drawn small, a smaller copy of the picture is sampled, as the
            // page has it (`paintUpright`, `paintPicture`).
            let sized = if game {
                p
            } else {
                copies.of(
                    p,
                    [0, 1].map(|k| {
                        let size = [p.width, p.height][k];
                        halvings(t.step[k] * f64::from(size) / (2.0 * t.half[k]), size)
                    }),
                )
            };
            let (pw, ph) = (sized.width, sized.height);
            // Its clip is on the window, as the page has it, and its own box
            // is where it was before the turn: no bound on it.
            let (cx0, cy0, cx1, cy1) = match d.clip {
                Some([x, y, w, h]) => {
                    let [x, y] = [origin[0] + px(x), origin[1] + px(y)];
                    (x.max(0), y.max(0), (x + px(w)).min(iw), (y + px(h)).min(ih))
                }
                None => (0, 0, iw, ih),
            };
            for y in by0.max(cy0)..by1.min(cy1) {
                for x in bx0.max(cx0)..bx1.min(cx1) {
                    let ([u, v], part) = t.back(x, y);
                    if part > 0.0 {
                        let at = [
                            if d.flip_x { 1.0 - u } else { u } * f64::from(pw),
                            if d.flip_y { 1.0 - v } else { v } * f64::from(ph),
                        ];
                        let c = if game {
                            nearest(sized, at)
                        } else {
                            smooth(sized, at)
                        };
                        lay(img, x, y, c, part * f64::from(alpha) / 255.0);
                    }
                }
            }
            if let (Some(n), true) = (kept, d.slants.is_empty()) {
                pics.copies.insert(n, copies);
            }
            continue;
        }
        for y in y0..y1 {
            let mut sy = (y - b[1]) * ph / b[3];
            if d.flip_y {
                sy = ph - 1 - sy;
            }
            for x in x0..x1 {
                // The cuts are in game pixels, before any flip.
                let (gx, gy) = ((x - b[0]) / scale, (y - b[1]) / scale);
                if game
                    && d.cut.iter().any(|c| {
                        (c[0]..c[0] + c[2]).contains(&gx) && (c[1]..c[1] + c[3]).contains(&gy)
                    })
                {
                    continue;
                }
                let mut sx = (x - b[0]) * pw / b[2];
                if d.flip_x {
                    sx = pw - 1 - sx;
                }
                let c = p.get(sx.clamp(0, pw - 1) as u32, sy.clamp(0, ph - 1) as u32);
                blend(img, x, y, [c[0], c[1], c[2]], u32::from(c[3]) * alpha / 255);
            }
        }
    }
}

/// The picture `p` with every colour `white` of 255 of the way to white,
/// each pixel as covered as it was.
fn whitened(p: &Rgba, white: u8) -> Rgba {
    let mut out = p.clone();
    let w = u32::from(white);
    for px in &mut out.pixels {
        for c in &mut px[..3] {
            *c = ((u32::from(*c) * (255 - w) + 255 * w + 127) / 255) as u8;
        }
    }
    out
}

/// A turned layer's lines painted level on a clear sheet as large as the
/// draw's box, for its transform to turn.
fn level_sheet(p: &Rgba, d: &ArtDraw, scale: i64, copies: &mut Copies) -> Rgba {
    let px = |v: i64| (v * scale).div_euclid(ART_SUB);
    let [w, h] = [d.w, d.h].map(|v| u32::try_from(px(v)).unwrap_or(0));
    let mut sheet = Rgba::new(w, h);
    for l in &d.slants {
        let top = l[0] * scale - px(d.y);
        let rows = [top.max(0), (top + scale).min(h.into())];
        let from = [0.0, top as f64];
        slant(
            &mut sheet,
            p,
            l,
            scale,
            from,
            [0, w.into()],
            rows,
            None,
            d.w,
            copies,
        );
    }
    sheet
}

/// One screen line of a per-line layer on an image: the rows of the image
/// it covers (`y0..y1`), the columns the picture's row reaches
/// (`x0..x1`), and the picture's row drawn. This is what "the same" means
/// for a per-line layer (GitHub issue 297): the page's painter draws the
/// same row of the picture over the same rows and columns, to within one
/// image pixel at either end. Both smooth it (GitHub issue 347): across, and
/// down from the row's top edge to its bottom one, so where a game pixel is
/// more than one of the image's it goes over into the rows beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineSpan {
    pub y0: i64,
    pub y1: i64,
    pub x0: i64,
    pub x1: i64,
    /// The picture's row.
    pub row: i64,
    /// The image column of the picture's left edge, and the width of one
    /// of its pixels, in image pixels.
    left: f64,
    wide: f64,
    pw: i64,
}

impl LineSpan {
    /// How far across the picture, in its pixels, image column `x` shows.
    #[must_use]
    pub fn across(&self, x: i64) -> f64 {
        (x as f64 + 0.5 - self.left) / self.wide
    }

    /// How far down the picture image row `y` shows.
    #[must_use]
    pub fn down(&self, y: i64) -> f64 {
        self.row as f64 + ((y - self.y0) as f64 + 0.5) / (self.y1 - self.y0) as f64
    }

    /// The picture's column at image column `x`.
    #[must_use]
    pub fn column(&self, x: i64) -> i64 {
        (self.across(x).floor() as i64).clamp(0, self.pw - 1)
    }
}

/// The span of a layer's line `[row, src, scale, shift]`
/// ([`gp_present::place::lines`]) on an image: the window's top left at
/// `at` and `width` wide in image pixels, `scale` image pixels to a game
/// pixel, the picture `pw` by `ph`. The picture's middle is at the
/// window's middle plus the shift; nothing is drawn past its edges.
#[must_use]
pub fn line_span(
    [row, src, wide, shift]: [i64; 4],
    at: [i64; 2],
    width: i64,
    scale: i64,
    [pw, ph]: [i64; 2],
) -> LineSpan {
    let one = gp_present::place::ONE as f64;
    let wide = wide as f64 / one * scale as f64;
    let mid = at[0] as f64 + width as f64 / 2.0 + shift as f64 / ART_SUB as f64 * scale as f64;
    let left = mid - pw as f64 * wide / 2.0;
    LineSpan {
        y0: at[1] + row * scale,
        y1: at[1] + (row + 1) * scale,
        x0: left.round() as i64,
        x1: (left + pw as f64 * wide).round() as i64,
        row: (src / ART_SUB).clamp(0, ph - 1),
        left,
        wide,
        pw,
    }
}

/// The pixels of one screen line of a turned layer ([`gp_present::place::Slant`];
/// GitHub issue 341), of the columns `x0..x1` and the rows `y0..y1`: the
/// line's top left is at `from` and `scale` of the image's pixels are a game
/// pixel. Each takes the picture's four nearest pixels as [`smooth`] weighs
/// them, the picture repeated past its edges, as the page's pattern does. A
/// line that says how far off the horizon is has the plane's own steps on
/// each of the image's rows (GitHub issue 362).
/// Laid `alpha` strong over what is there; with none it is put on a clear
/// sheet as it is.
#[allow(clippy::too_many_arguments)]
fn slant(
    img: &mut Rgba,
    p: &Rgba,
    &[_, x, y, dx, dy, ex, ey, off]: &gp_present::place::Slant,
    scale: i64,
    from: [f64; 2],
    [x0, x1]: [i64; 2],
    [y0, y1]: [i64; 2],
    over: Option<u32>,
    box_wide: i64,
    copies: &mut Copies,
) {
    // The two steps along one line: the page's matrix has no way back.
    if i128::from(dx) * i128::from(ey) == i128::from(dy) * i128::from(ex) || x0 >= x1 {
        return;
    }
    let part = 1.0 / gp_present::place::FINE as f64;
    let k = scale as f64;
    let off = off as f64 / gp_present::place::FINE as f64;
    // The step down at the box's middle: a line that knows its horizon has it
    // at the left end.
    let mid = if off == 0.0 {
        0.0
    } else {
        box_wide as f64 / (2 * ART_SUB) as f64 / off
    };
    let [mx, my] = [(ex, dx), (ey, dy)].map(|(e, d)| e as f64 - mid * d as f64);
    for row in y0..y1 {
        let down = (row as f64 + 0.5 - from[1]) / k - 0.5;
        let right = (x0 as f64 + 0.5 - from[0]) / k;
        // How much of the middle's step across this row has, and how much of
        // the step down is done: past the horizon it is the middle again.
        let (wide, down) = if off == 0.0 {
            (1.0, down)
        } else if (off + down) * off > 0.0 {
            let s = off / (off + down);
            (s, down * s)
        } else {
            (1.0, 0.0)
        };
        // How much of the picture one of the image's pixels goes over, each
        // way of the picture, says which copy of it is sampled.
        let one = gp_present::place::FINE as f64 * k;
        let over_it = [(dx, mx), (dy, my)]
            .map(|(d, m)| (d as f64 * wide).abs().max((m * wide * wide).abs()) / one);
        let sized = copies.of(
            p,
            [
                halvings(over_it[0], p.width),
                halvings(over_it[1], p.height),
            ],
        );
        let (pw, ph) = (i64::from(sized.width), i64::from(sized.height));
        let small = [
            pw as f64 / f64::from(p.width),
            ph as f64 / f64::from(p.height),
        ];
        let step = [(dx, small[0]), (dy, small[1])].map(|(v, by)| v as f64 * wide * part / k * by);
        let start = [(x, dx, ex, small[0]), (y, dy, ey, small[1])].map(|(at, across, e, by)| {
            (at as f64 + across as f64 * wide * right + e as f64 * down) * part * by
        });
        let first = (row * i64::from(img.width) + x0) as usize;
        let line = &mut img.pixels[first..first + (x1 - x0) as usize];
        for (i, under) in line.iter_mut().enumerate() {
            let [(u, fx), (v, fy)] = [0, 1].map(|n| between_pixels(start[n] + step[n] * i as f64));
            let (sx, sy) = (u.rem_euclid(pw), v.rem_euclid(ph));
            let right = if sx + 1 == pw { 0 } else { sx + 1 };
            let below = if sy + 1 == ph { 0 } else { sy + 1 };
            let four = four(sized, [sx, right], [sy, below], [fx, fy]);
            lay_four(under, four, over);
        }
    }
}

/// A draw's box under its transform, on an image. The box is where the
/// draw has it to a sixteenth of a game pixel, not to a whole image pixel.
/// Its edges are as on the page's canvas: a pixel it covers in part takes that
/// part of it.
struct Turned {
    /// The matrix in image pixels about the box's middle, and its
    /// inverse's four numbers.
    m: [f64; 6],
    inv: [f64; 4],
    mid: [f64; 2],
    half: [f64; 2],
    /// How far across the box, and down it, one image pixel is at most.
    step: [f64; 2],
}

impl Turned {
    /// None for a transform that flattens the box to nothing.
    fn new(t: [i64; 6], d: &ArtDraw, origin: [i64; 2], scale: i64) -> Option<Self> {
        let one = gp_present::place::ONE as f64;
        let k = scale as f64 / ART_SUB as f64;
        let m = [
            t[0] as f64 / one,
            t[1] as f64 / one,
            t[2] as f64 / one,
            t[3] as f64 / one,
            t[4] as f64 * k,
            t[5] as f64 * k,
        ];
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-9 {
            return None;
        }
        let half = [d.w as f64 * k / 2.0, d.h as f64 * k / 2.0];
        Some(Turned {
            m,
            inv: [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det],
            mid: [
                origin[0] as f64 + d.x as f64 * k + half[0],
                origin[1] as f64 + d.y as f64 * k + half[1],
            ],
            half,
            step: [m[3].hypot(m[2]) / det.abs(), m[1].hypot(m[0]) / det.abs()],
        })
    }

    /// The image's pixels the turned box can reach, `[x0, y0, x1, y1]`.
    fn bounds(&self) -> [i64; 4] {
        let [a, b, c, d, e, f] = self.m;
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let (x, y) = (sx * self.half[0], sy * self.half[1]);
            let p = [a * x + c * y + e, b * x + d * y + f];
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        [
            (self.mid[0] + lo[0]).floor() as i64,
            (self.mid[1] + lo[1]).floor() as i64,
            (self.mid[0] + hi[0]).ceil() as i64,
            (self.mid[1] + hi[1]).ceil() as i64,
        ]
    }

    /// The point of the box drawn at the image's pixel, in parts of its
    /// width and height from its top left, and how much of the pixel the
    /// box covers (0 to 1): of an upright box between two pixels too, as a
    /// canvas painted by the graphics card has it (GitHub issue 360).
    fn back(&self, x: i64, y: i64) -> ([f64; 2], f64) {
        let (px, py) = (
            x as f64 + 0.5 - self.mid[0] - self.m[4],
            y as f64 + 0.5 - self.mid[1] - self.m[5],
        );
        let at = [
            self.inv[0] * px + self.inv[2] * py + self.half[0],
            self.inv[1] * px + self.inv[3] * py + self.half[1],
        ];
        let part = |k: usize| {
            let wide = 2.0 * self.half[k];
            (at[k].min(wide - at[k]) / self.step[k] + 0.5).clamp(0.0, 1.0)
        };
        (
            [at[0] / (2.0 * self.half[0]), at[1] / (2.0 * self.half[1])],
            part(0) * part(1),
        )
    }
}

/// A screen as the board draws its tile layer, from its cells (each
/// cell's pixels in its tile's colours, mirrored as the board mirrors it),
/// `scale` of the picture's pixels to a game pixel.
#[must_use]
pub fn screen(cells: &Cells, scale: i64) -> Rgba {
    let cell = cells.size * scale.max(1);
    let mut img = Rgba::new(
        (cells.cols as i64 * cell) as u32,
        (cells.rows as i64 * cell) as u32,
    );
    for (i, c) in cells.cells.iter().enumerate() {
        // The tile's pixels, n by n.
        let n = (c.colors.len() as f64).sqrt() as i64;
        if n == 0 {
            continue;
        }
        let (cx, cy) = (
            (i % cells.cols) as i64 * cell,
            (i / cells.cols) as i64 * cell,
        );
        for y in 0..cell {
            for x in 0..cell {
                let (mut tx, mut ty) = (x * n / cell, y * n / cell);
                if c.flip[0] {
                    tx = n - 1 - tx;
                }
                if c.flip[1] {
                    ty = n - 1 - ty;
                }
                let [r, g, b] = c.colors[(ty * n + tx) as usize];
                img.set((cx + x) as u32, (cy + y) as u32, [r, g, b, 255]);
            }
        }
    }
    img
}

/// A room the theme built (`#+ room`), painted offline as the page shows
/// it on game frame `frame` with none of the game's bodies: the board's
/// own screen on the left, the room on the right, both at the room's
/// stage scale. The right is the room's stage ([`stage`], as `gp theme
/// look coverage --look` paints it), then its sliding pieces (`#+
/// room_scroll`) and its changing ones (`#+ room_react`) as that frame
/// shows them, a `room_react_when` test holding for no counter. None for a
/// screen the board shows no cells of, or a room not built.
pub fn room(
    board: &BoardArt,
    theme: &BoardTheme,
    built: &BuiltRoom,
    frame: u64,
    pics: &mut Pictures,
) -> Option<Rgba> {
    let cells = board.screen_cells(&built.screen)?;
    let st = theme.art.stage(built.pic)?;
    let (scale, size) = (st.scale.max(1), st.size);
    let own = screen(&cells, scale);
    let (w, h) = (own.width, own.height);
    let mut img = Rgba::new(w * 2, h);
    for y in 0..h {
        for x in 0..w {
            img.set(x, y, own.get(x, y));
            img.set(w + x, y, [0, 0, 0, 255]);
        }
    }
    let mut list = vec![ArtDraw {
        src: Src::Stage(built.pic),
        x: 0,
        y: 0,
        w: size[0] * ART_SUB,
        h: size[1] * ART_SUB,
        flip_x: false,
        flip_y: false,
        alpha: 255,
        cut: Vec::new(),
        clip: None,
        transform: None,
        white: 0,
        lines: Vec::new(),
        slants: Vec::new(),
        of: Of::Level,
        by: None,
    }];
    list.extend(theme.art.moving_draws(built.pic, frame, [0, 0], None));
    list.extend(
        theme
            .art
            .live_draws(built.pic, frame, [0, 0], None, |_, _, _| false),
    );
    draws(
        &mut img,
        [i64::from(w), 0],
        scale,
        &list,
        &theme.art,
        None,
        pics,
    );
    Some(img)
}

/// The pieces' numbers a stage's draws paint (its [`StageSrc::Piece`]s), each
/// once: what a caller loads before [`stage`].
#[must_use]
pub fn stage_pieces(st: &Stage) -> Vec<u32> {
    let mut out: Vec<u32> = st
        .draws
        .iter()
        .filter_map(|d| match d.src {
            StageSrc::Piece(p) => Some(p),
            StageSrc::Backdrop => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The backdrop's colour on row `y` of `h`: the gradient from `top` at the
/// top edge to `bottom` at the bottom edge, at the row's middle.
fn backdrop_row([top, bottom]: [[u8; 3]; 2], y: u32, h: u32) -> [u8; 4] {
    let t = (f64::from(y) + 0.5) / f64::from(h.max(1));
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
    [
        mix(top[0], bottom[0]),
        mix(top[1], bottom[1]),
        mix(top[2], bottom[2]),
        255,
    ]
}

/// Stage `st` painted at its own pixels (its size times its scale), each
/// piece's art by its number in `pieces` (a piece not there draws nothing).
#[must_use]
pub fn stage(st: &Stage, pieces: &BTreeMap<u32, Rgba>) -> Rgba {
    let s = st.scale.max(1);
    let (cw, ch) = (
        (st.size[0] * s).max(1) as u32,
        (st.size[1] * s).max(1) as u32,
    );
    let mut img = Rgba::new(cw, ch);
    for y in 0..ch {
        let c = backdrop_row(st.backdrop, y, ch);
        for x in 0..cw {
            img.set(x, y, c);
        }
    }
    for d in &st.draws {
        if d.w <= 0 || d.h <= 0 {
            continue;
        }
        // The box, cut to the clip and the canvas.
        let (mut x0, mut y0, mut x1, mut y1) = (d.x, d.y, d.x + d.w, d.y + d.h);
        if let Some([cx, cy, cw, ch]) = d.clip {
            x0 = x0.max(cx);
            y0 = y0.max(cy);
            x1 = x1.min(cx + cw);
            y1 = y1.min(cy + ch);
        }
        let (x0, y0) = (x0.max(0), y0.max(0));
        let (x1, y1) = (x1.min(i64::from(cw)), y1.min(i64::from(ch)));
        match d.src {
            StageSrc::Backdrop => {
                for y in y0..y1 {
                    let c = backdrop_row(st.backdrop, y as u32, ch);
                    for x in x0..x1 {
                        img.set(x as u32, y as u32, c);
                    }
                }
            }
            StageSrc::Piece(p) => {
                let Some(art) = pieces.get(&p) else { continue };
                let (iw, ih) = (f64::from(art.width), f64::from(art.height));
                let sx0 = d.part[0] as f64 * iw / 1000.0;
                let sw = d.part[1] as f64 * iw / 1000.0;
                for y in y0..y1 {
                    let sy = ((y - d.y) as f64 + 0.5) * ih / d.h as f64;
                    for x in x0..x1 {
                        // A flipped draw mirrors the box about its middle.
                        let lx = if d.flip_x {
                            d.w - 1 - (x - d.x)
                        } else {
                            x - d.x
                        };
                        let sx = sx0 + (lx as f64 + 0.5) * sw / d.w as f64;
                        let c = art.get(
                            (sx.floor().max(0.0) as u32).min(art.width.saturating_sub(1)),
                            (sy.floor().max(0.0) as u32).min(art.height.saturating_sub(1)),
                        );
                        if c[3] == 0 {
                            continue;
                        }
                        let shade = |v: u8| (i64::from(v) * d.shade / 1000).clamp(0, 255) as u32;
                        let a = u32::from(c[3]);
                        let under = img.get(x as u32, y as u32);
                        let mix =
                            |n: u8, o: u8| ((shade(n) * a + u32::from(o) * (255 - a)) / 255) as u8;
                        img.set(
                            x as u32,
                            y as u32,
                            [
                                mix(c[0], under[0]),
                                mix(c[1], under[1]),
                                mix(c[2], under[2]),
                                255,
                            ],
                        );
                    }
                }
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::art::stage::StageDraw;

    fn draw(src: StageSrc, x: i64, y: i64, w: i64, h: i64) -> StageDraw {
        StageDraw {
            src,
            part: [0, 1000],
            x,
            y,
            w,
            h,
            flip_x: false,
            shade: 1000,
            clip: None,
        }
    }

    /// A room painted offline as the page paints it: the backdrop's
    /// gradient, a piece scaled into its box, its right half alone where
    /// its part says so, mirrored where flipped, darker by its shade, cut
    /// to its clip, and the backdrop again over a backdrop draw (row
    /// coverage-rooms-and-text).
    #[test]
    fn a_stage_is_painted_as_the_page_paints_it() {
        // A 2 by 1 piece: red left, blue right.
        let mut piece = Rgba::new(2, 1);
        piece.set(0, 0, [255, 0, 0, 255]);
        piece.set(1, 0, [0, 0, 255, 255]);
        let pieces: BTreeMap<u32, Rgba> = [(3, piece)].into();
        let mut flipped = draw(StageSrc::Piece(3), 0, 2, 4, 2);
        flipped.flip_x = true;
        let mut half = draw(StageSrc::Piece(3), 4, 0, 4, 2);
        half.part = [500, 500];
        let mut dark = draw(StageSrc::Piece(3), 4, 2, 4, 2);
        dark.shade = 500;
        dark.clip = Some([4, 2, 2, 2]);
        let st = Stage {
            size: [4, 3],
            scale: 2,
            backdrop: [[0, 0, 0], [0, 240, 0]],
            draws: vec![
                draw(StageSrc::Piece(3), 0, 0, 4, 2),
                flipped,
                half,
                dark,
                draw(StageSrc::Backdrop, 0, 0, 1, 1),
                // A piece the caller has no art for draws nothing.
                draw(StageSrc::Piece(9), 0, 4, 8, 2),
            ],
            ..Stage::default()
        };
        assert_eq!(stage_pieces(&st), [3, 9]);
        let img = stage(&st, &pieces);
        assert_eq!((img.width, img.height), (8, 6));
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        // The piece scaled into its box, then flipped below it.
        assert_eq!(
            (img.get(1, 1), img.get(2, 1), img.get(1, 3), img.get(2, 3)),
            (red, blue, blue, red)
        );
        // Its right half alone over the whole box.
        assert_eq!((img.get(4, 0), img.get(7, 1)), (blue, blue));
        // Half as bright, cut to the clip: right of it the backdrop.
        assert_eq!(img.get(4, 3), [127, 0, 0, 255]);
        let row = |y: u32| backdrop_row(st.backdrop, y, 6);
        assert_eq!(img.get(6, 3), row(3));
        // The backdrop again over its draw's box, and under no piece.
        assert_eq!(img.get(0, 0), row(0));
        assert_eq!(img.get(3, 5), row(5));
        assert!(
            row(0)[1] < row(5)[1],
            "the gradient runs to the bottom colour"
        );
    }

    // --- The new format (GitHub issue 297) ---

    use gp_present::art::{ArtRules, Painter};
    use gp_present::view::{Framed, Window};
    use gp_present::{Draw, Picture, Present, Scene};

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const GREY: [u8; 4] = [90, 90, 90, 255];

    fn flat(w: u32, h: u32, c: [u8; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.set(x, y, c);
            }
        }
        img
    }

    /// A look in a folder: its rules and its pictures' files.
    fn look(dir: &Path, rules: &str, files: &[(&str, Rgba)]) -> (Art, Present) {
        for (name, img) in files {
            std::fs::write(dir.join(name), img.png()).unwrap();
        }
        let pic = |f: &str, w, h| Picture {
            file: f.into(),
            size: [w, h],
        };
        let p = Present {
            pictures: vec![
                pic("level.png", 128, 128),
                pic("hero.png", 16, 16),
                pic("foe.png", 16, 16),
            ],
            ..Present::default()
        };
        let art = Art::new(ArtRules::read(&format!("gp-art 1\n{rules}")).unwrap(), &p).unwrap();
        (art, p)
    }

    fn body(pic: u32, x: i64, y: i64) -> Option<Draw> {
        Some(Draw {
            pic,
            x,
            y,
            flip_x: false,
            flip_y: false,
        })
    }

    /// A frame of the look painted, one image pixel to a game pixel.
    fn painted(dir: &Path, art: &Art, p: &Present, bodies: Vec<Option<Draw>>) -> Rgba {
        let f = Framed {
            scene: Scene {
                level: Some(0),
                bodies,
                ..Scene::default()
            },
            window: Window {
                w: 128,
                h: 128,
                ..Default::default()
            },
            ..Framed::default()
        };
        let frame = Painter::new().frame(art, p, &f, 128);
        let mut img = flat(128, 128, GREY);
        draws(
            &mut img,
            [0, 0],
            1,
            &frame.draws,
            art,
            None,
            &mut Pictures::new(dir),
        );
        img
    }

    /// The case the planes spike found, painted: the mug before the door
    /// end is hidden by it, and the server past it is drawn over it,
    /// whichever body the game lists first.
    #[test]
    fn the_painter_draws_each_actor_on_its_side_of_a_piece() {
        let d = tempfile::tempdir().unwrap();
        let (art, p) = look(
            d.path(),
            "scale 1\npic hero.png server.png 16 16 0 0\npic foe.png mug.png 16 16 0 0\n\
             #+ view flat\n#+ lane 0 0 0 1 0 0 1 more\n\
             #+ place hero.png 0 x y\n#+ place foe.png 0 x y\n\
             #+ piece - door door.png 16 48 50 80 0 50 over\n",
            &[
                ("server.png", flat(16, 16, RED)),
                ("mug.png", flat(16, 16, BLUE)),
                ("door.png", flat(16, 48, GREEN)),
            ],
        );
        for bodies in [
            vec![body(1, 60, 100), body(2, 40, 100)],
            vec![body(2, 40, 100), body(1, 60, 100)],
        ] {
            let img = painted(d.path(), &art, &p, bodies);
            // The mug alone, the mug behind the door end, the server over
            // it, the server alone, and the door end alone.
            assert_eq!(img.get(42, 105), BLUE);
            assert_eq!(img.get(52, 105), GREEN);
            assert_eq!(img.get(62, 105), RED);
            assert_eq!(img.get(70, 105), RED);
            assert_eq!(img.get(55, 85), GREEN);
            assert_eq!(img.get(10, 10), GREY);
        }
    }

    fn art_draw(file: u32, x: i64, y: i64, w: i64, h: i64) -> ArtDraw {
        ArtDraw {
            src: Src::Art(file),
            x: x * ART_SUB,
            y: y * ART_SUB,
            w: w * ART_SUB,
            h: h * ART_SUB,
            flip_x: false,
            flip_y: false,
            alpha: 255,
            cut: Vec::new(),
            clip: None,
            transform: None,
            white: 0,
            lines: Vec::new(),
            slants: Vec::new(),
            of: Of::Other,
            by: None,
        }
    }

    /// A picture 2 by 1, red on the left and blue on the right, in a box
    /// 8 by 4 at (8, 6).
    fn two_tone(d: &Path) -> (Art, Present) {
        let mut pic = Rgba::new(2, 1);
        pic.set(0, 0, RED);
        pic.set(1, 0, BLUE);
        look(
            d,
            "scale 1\npic hero.png two.png 8 4 0 0\n",
            &[("two.png", pic)],
        )
    }

    fn paint_one(d: &Path, art: &Art, draw: ArtDraw) -> Rgba {
        let mut img = flat(24, 16, GREY);
        draws(
            &mut img,
            [0, 0],
            1,
            &[draw],
            art,
            None,
            &mut Pictures::new(d),
        );
        img
    }

    /// The same two colours at one picture pixel to a game pixel: a
    /// transform smooths, and here each pixel it takes is one colour.
    fn two_halves(d: &Path) -> (Art, Present) {
        let mut pic = Rgba::new(8, 4);
        for y in 0..4 {
            for x in 0..8 {
                pic.set(x, y, if x < 4 { RED } else { BLUE });
            }
        }
        look(
            d,
            "scale 1\npic hero.png two.png 8 4 0 0\n",
            &[("two.png", pic)],
        )
    }

    /// With the identity the picture is pixel for pixel what it is with
    /// no transform; a quarter turn stands the box on its end about its
    /// middle; a half scale shrinks it about its middle.
    #[test]
    fn the_painter_draws_a_transform_and_the_identity_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (art, _) = two_tone(d.path());
        let plain = paint_one(d.path(), &art, art_draw(0, 8, 6, 8, 4));
        assert_eq!(plain.get(8, 6), RED);
        assert_eq!(plain.get(15, 9), BLUE);
        assert_eq!(plain.get(16, 6), GREY);
        let mut same = art_draw(0, 8, 6, 8, 4);
        same.transform = Some(gp_present::place::IDENTITY);
        assert_eq!(paint_one(d.path(), &art, same).pixels, plain.pixels);

        let d = tempfile::tempdir().unwrap();
        let (art, _) = two_halves(d.path());
        // A quarter turn: (x, y) goes to (-y, x), so the left end is up.
        let mut turned = art_draw(0, 8, 6, 8, 4);
        turned.transform = Some([0, 1024, -1024, 0, 0, 0]);
        let img = paint_one(d.path(), &art, turned);
        // The box's middle is (12, 8): it now covers 10..14 by 4..12.
        assert_eq!(img.get(10, 4), RED);
        assert_eq!(img.get(13, 7), RED);
        assert_eq!(img.get(10, 8), BLUE);
        assert_eq!(img.get(13, 11), BLUE);
        assert_eq!(img.get(9, 8), GREY);
        assert_eq!(img.get(14, 8), GREY);
        assert_eq!(img.get(12, 3), GREY);
        assert_eq!(img.get(12, 12), GREY);

        // Half the size, and moved 2 game pixels right (32 sixteenths).
        let mut small = art_draw(0, 8, 6, 8, 4);
        small.transform = Some([512, 0, 0, 512, 32, 0]);
        let img = paint_one(d.path(), &art, small);
        // 4 by 2 about (14, 8): 12..16 by 7..9.
        assert_eq!(img.get(12, 7), RED);
        assert_eq!(img.get(13, 8), RED);
        assert_eq!(img.get(14, 7), BLUE);
        assert_eq!(img.get(15, 8), BLUE);
        assert_eq!(img.get(11, 7), GREY);
        assert_eq!(img.get(16, 8), GREY);
        assert_eq!(img.get(12, 6), GREY);
        assert_eq!(img.get(12, 9), GREY);

        // A transform that flattens the box draws nothing.
        let mut none = art_draw(0, 8, 6, 8, 4);
        none.transform = Some([0, 0, 0, 0, 0, 0]);
        assert_eq!(
            paint_one(d.path(), &art, none).pixels,
            flat(24, 16, GREY).pixels
        );
    }

    /// A picture halved one way is the average of what each pixel stands on,
    /// weighed by opacity, at a size that is no whole number of halves too.
    #[test]
    fn a_picture_is_halved_by_what_each_pixel_stands_on() {
        let mut p = Rgba::new(5, 1);
        for (x, v) in [0, 100, 200, 50, 250].into_iter().enumerate() {
            p.set(x as u32, 0, [v, v, v, if x == 4 { 0 } else { 255 }]);
        }
        let across = halved(&p, [true, false]);
        assert_eq!((across.width, across.height), (2, 1));
        // Two and a half pixels each: 0, 100 and half of 200; the other half,
        // 50 and one that is clear.
        assert_eq!(across.get(0, 0), [80, 80, 80, 255]);
        assert_eq!(across.get(1, 0), [100, 100, 100, 153]);
        assert_eq!([halvings(1.4, 64), halvings(1.5, 64)], [0, 1]);
        assert_eq!([halvings(1e9, 64), halvings(1e9, 1)], [6, 0]);
    }

    /// A point between two pixels is where it is, to a 512th of a pixel,
    /// under 0 as over it.
    #[test]
    fn a_point_is_weighed_where_it_is() {
        for n in -5000..5000i64 {
            let v = n as f64 / 1000.0;
            let (low, part) = between_pixels(v);
            assert!(part < 256, "{v}: {part}");
            let at = low as f64 + f64::from(part) / 256.0;
            assert!((at - (v - 0.5)).abs() <= 1.0 / 512.0, "{v}: {at}");
        }
    }

    /// An upright box that starts between two pixels has a part of each at
    /// its edges, as a turned one has.
    #[test]
    fn a_scaled_box_between_pixels_has_a_part_of_its_edge() {
        let d = tempfile::tempdir().unwrap();
        let (art, _) = look(
            d.path(),
            "scale 1\npic hero.png red.png 8 4 0 0\n",
            &[("red.png", flat(8, 4, RED))],
        );
        // 4 by 2 about (12.25, 8): 10.25 to 14.25, a quarter and 7 to 9.
        let mut one = art_draw(0, 8, 6, 8, 4);
        one.transform = Some([512, 0, 0, 512, 4, 0]);
        let img = paint_one(d.path(), &art, one);
        // Red over a grey of 90: 90 + 165 times the part.
        let red = |x| img.get(x, 7)[0];
        assert_eq!([red(9), red(11), red(13), red(15)], [90, 255, 255, 90]);
        assert_eq!([red(10), red(14)], [214, 131]);
        assert_eq!([img.get(11, 6), img.get(11, 9)], [GREY; 2]);
    }

    /// A per-line layer: each line takes its own row of the picture, at
    /// its own width, about the window's middle plus its shift.
    #[test]
    fn the_painter_draws_a_per_line_layer_line_by_line() {
        let d = tempfile::tempdir().unwrap();
        // 4 by 2: the top row red then green, the bottom row blue.
        let mut pic = Rgba::new(4, 2);
        for x in 0..4 {
            pic.set(x, 0, if x < 2 { RED } else { GREEN });
            pic.set(x, 1, BLUE);
        }
        let (art, _) = look(
            d.path(),
            "scale 1\npic hero.png floor.png 4 2 0 0\n",
            &[("floor.png", pic)],
        );
        // The window is 24 wide: its middle is at 12.
        let mut layer = art_draw(0, 0, 4, 24, 3);
        layer.lines = vec![
            // One picture pixel to a game pixel: 4 wide, at 10..14.
            [4, 0, 1024, 0],
            // Twice as wide, the bottom row: 8 wide, at 8..16.
            [5, 16, 2048, 0],
            // The top row again, 4 game pixels left: at 6..10.
            [6, 0, 1024, -64],
        ];
        let span = |l| line_span(l, [0, 0], 24, 1, [4, 2]);
        let s = span(layer.lines[0]);
        assert_eq!([s.y0, s.y1, s.x0, s.x1, s.row], [4, 5, 10, 14, 0]);
        let s = span(layer.lines[1]);
        assert_eq!([s.y0, s.y1, s.x0, s.x1, s.row], [5, 6, 8, 16, 1]);
        assert_eq!(
            [s.column(8), s.column(9), s.column(10), s.column(15)],
            [0, 0, 1, 3]
        );
        let s = span(layer.lines[2]);
        assert_eq!([s.y0, s.y1, s.x0, s.x1, s.row], [6, 7, 6, 10, 0]);

        let img = paint_one(d.path(), &art, layer);
        let row = |y: u32| -> Vec<[u8; 4]> { (0..24).map(|x| img.get(x, y)).collect() };
        let want = |at: usize, cells: &[[u8; 4]]| {
            let mut r = vec![GREY; 24];
            r[at..at + cells.len()].copy_from_slice(cells);
            r
        };
        assert_eq!(row(3), want(0, &[]));
        assert_eq!(row(4), want(10, &[RED, RED, GREEN, GREEN]));
        assert_eq!(row(5), want(8, &[BLUE; 8]));
        assert_eq!(row(6), want(6, &[RED, RED, GREEN, GREEN]));
        assert_eq!(row(7), want(0, &[]));
    }

    /// The painter's frame time for each kind of draw of the new format,
    /// printed (GitHub issue 297). Not a check: run it by name with
    /// `cargo test --release -p gp-look --lib -- --ignored --nocapture
    /// frame_time`. The window is 256 by 240 at four image pixels to a
    /// game pixel.
    #[test]
    #[ignore = "a measurement, run by name"]
    fn frame_time_of_each_kind_of_draw() {
        let d = tempfile::tempdir().unwrap();
        let (art, _) = look(
            d.path(),
            "scale 4\npic level.png room.png 256 240 0 0\npic hero.png sprite.png 16 16 0 0\n\
             pic foe.png plane.png 256 60 0 0\n",
            &[
                ("room.png", flat(1024, 960, GREY)),
                ("sprite.png", flat(64, 64, RED)),
                ("plane.png", flat(1024, 240, GREEN)),
            ],
        );
        let room = || art_draw(0, 0, 0, 256, 240);
        let sprites = |turn: Option<[i64; 6]>| -> Vec<ArtDraw> {
            (0..60)
                .map(|i| {
                    let mut s = art_draw(1, 8 + (i % 12) * 20, 20 + (i / 12) * 40, 16, 16);
                    s.transform = turn;
                    s
                })
                .collect()
        };
        let with = |more: Vec<ArtDraw>| -> Vec<ArtDraw> {
            let mut v = vec![room()];
            v.extend(more);
            v
        };
        let planes: Vec<ArtDraw> = (0..4).map(|i| art_draw(2, 0, i * 60, 256, 60)).collect();
        // A floor of 960 image rows: a line for each of the 240 game
        // rows, of the room's own picture.
        let mut floor = art_draw(0, 0, 0, 256, 240);
        floor.lines = (0..240)
            .map(|r| [r, r * 16, 512 + r * 8, (r - 120) * 4])
            .collect();
        let mut pictures = Pictures::new(d.path());
        let cases: [(&str, Vec<ArtDraw>); 5] = [
            ("the room alone", with(Vec::new())),
            ("the room and 60 sprites", with(sprites(None))),
            ("the room, 4 planes and 60 sprites", {
                let mut v = with(planes);
                v.extend(sprites(None));
                v
            }),
            (
                "the room and 60 sprites turned an eighth and scaled",
                with(sprites(Some([905, 905, -905, 905, 0, 0]))),
            ),
            ("the room and a floor of 960 strips", with(vec![floor])),
        ];
        for (name, list) in &cases {
            let mut img = Rgba::new(1024, 960);
            // Once to load the pictures, then timed.
            draws(&mut img, [0, 0], 4, list, &art, None, &mut pictures);
            let n = 20;
            let t = std::time::Instant::now();
            for _ in 0..n {
                draws(&mut img, [0, 0], 4, list, &art, None, &mut pictures);
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
            println!("{ms:8.2} ms a frame: {name}");
            if list.len() == 61 && list[1].transform.is_none() {
                assert_eq!(img.get(40, 90), RED, "the sprites are painted");
            }
        }
    }

    /// The painter's time for a full screen of turned lines (GitHub issue
    /// 341), beside the same screen of level ones, at one, four and six image
    /// pixels to a game pixel: printed, run as the test above is. The window
    /// is 256 by 240 and the picture 1024 a side, of two colours in checks.
    #[test]
    #[ignore = "a measurement, run by name"]
    fn frame_time_of_a_turned_ground() {
        let d = tempfile::tempdir().unwrap();
        let mut ground = Rgba::new(1024, 1024);
        for y in 0..1024 {
            for x in 0..1024 {
                ground.set(
                    x,
                    y,
                    if (x / 32 + y / 32) % 2 == 0 {
                        RED
                    } else {
                        BLUE
                    },
                );
            }
        }
        let (art, _) = look(
            d.path(),
            "scale 1\npic hero.png ground.png 256 240 0 0\n",
            &[("ground.png", ground)],
        );
        let mut level = art_draw(0, 0, 0, 256, 240);
        level.lines = (0..240)
            .map(|r| [r, r * 16, 512 + r * 8, (r - 120) * 4])
            .collect();
        let view = gp_present::place::Perspective {
            vanish: [128, 0],
            focal: 100,
            height: 60,
            eye: 0,
            less: true,
            tracks: Vec::new(),
            centre: 0,
        };
        let plane = gp_present::place::Plane {
            height: 0,
            along: 512,
            across: 512,
            size: [1024, 1024],
        };
        let mut pictures = Pictures::new(d.path());
        for scale in [1i64, 4, 6] {
            let (w, h) = (256 * scale as u32, 240 * scale as u32);
            let mut img = Rgba::new(w, h);
            let mut time = |name: &str, frame: &dyn Fn(i64) -> ArtDraw| {
                draws(
                    &mut img,
                    [0, 0],
                    scale,
                    &[frame(0)],
                    &art,
                    None,
                    &mut pictures,
                );
                let n = 72;
                let t = std::time::Instant::now();
                for i in 0..n {
                    let list = [frame(i)];
                    draws(&mut img, [0, 0], scale, &list, &art, None, &mut pictures);
                }
                let ms = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
                println!("{ms:8.2} ms a frame at {w} by {h}: {name}");
                assert_ne!(img.get(w / 2, h - 1), [0; 4]);
            };
            time("a floor of level lines", &|_| level.clone());
            time("a ground turned 5 degrees a frame", &|i| {
                let mut g = art_draw(0, 0, 0, 256, 240);
                g.slants = view.turned(&plane, gp_sim::Fx::from_raw(65536 * i / 72), [256, 240]);
                g
            });
        }
    }
}
