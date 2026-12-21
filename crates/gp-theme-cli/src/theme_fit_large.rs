//! `gp theme fit --large` (docs/theme-kit.md, "Fitting a large-art
//! theme"): the filled grids of `gp theme sheet`, fitted into a large-art
//! theme folder (the one `gp theme look new` writes, a finished theme's shape):
//! one picture for each game picture a cell stands for, at the theme's
//! `scale`, placed by the original's body in that frame from the kit's
//! local part, a `pic` line for each in theme/art.txt, and
//! theme/made-from.txt naming the cell each came from.
//!
//! The keying is fit's own ([`crate::theme_fit::clear_background`]: alpha,
//! the key color, or a flood from the edges) and so is the scaling: a pixel
//! of the picture is solid when half its area is figure, and takes the
//! figure's colour that covers most of it ([`main_colour`]), so no
//! backdrop colour reaches an edge and a picture drawn on the theme's
//! pixel grid isn't blurred. No glow or rim is added.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;
use crate::theme_fit::{clear_background, drop_lone, opaque_box};
use crate::theme_geometry::Body;
use crate::theme_kit::{ArtSlot, Kit, Local};
use crate::theme_sheet::{Manifest, SheetCell};

/// The record of where a theme's pictures came from, in its theme/ folder.
pub const MADE_FROM: &str = "made-from.txt";
/// Its first line.
pub const MADE_FROM_FORMAT: &str = "gp-made-from 1";

/// The note the fit writes under made-from.txt's first line.
const MADE_FROM_NOTE: &str = "# Where each picture of this theme came from (`gp theme look check` reads it): a cell of\n# the sheets `gp theme sheet` wrote, and the game pictures it was fitted to by\n# `gp theme fit --large`; `placed NAME...` for a picture made for those another way;\n# `fit model|outline NAME...` how fit fitted each (--fit).\n";

/// How `--letters` finishes a letter's cell (kit-letter-slots): each cell
/// of a counter slot (the kit's letters, a counter's digits or tile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Letters {
    /// The sheet's background cleared inside the letter too (an O's hole
    /// shows what is behind it, as round it does).
    Holes,
    /// The whole cell one colour behind the letter, so a line reads over
    /// any floor: the colour given, else the letter's darkest.
    Plate(Option<[u8; 3]>),
}

impl Letters {
    /// `holes`, `plate` or `plate=RRGGBB`.
    pub(crate) fn parse(s: &str) -> Result<Self> {
        match s.split_once('=') {
            None if s == "holes" => Ok(Self::Holes),
            None if s == "plate" => Ok(Self::Plate(None)),
            Some(("plate", hex)) => {
                let v = (hex.len() == 6)
                    .then(|| u32::from_str_radix(hex, 16).ok())
                    .flatten()
                    .ok_or_else(|| {
                        anyhow::anyhow!("--letters plate={hex}: a colour is six hex digits, RRGGBB")
                    })?;
                Ok(Self::Plate(Some([
                    (v >> 16) as u8,
                    (v >> 8) as u8,
                    v as u8,
                ])))
            }
            _ => bail!("--letters {s}: give holes, plate or plate=RRGGBB"),
        }
    }

    /// A letter cell's inside with the sheet's background cleared: with
    /// `Holes`, every pixel of the background's colour, those the letter
    /// closes round too.
    fn clear(self, src: &Rgba) -> Rgba {
        let mut out = clear_background(src);
        if self == Self::Holes
            && !src.pixels.iter().any(|p| p[3] < 128)
            && let Some(bg) = crate::theme_fit::edge_color(src)
        {
            for (o, p) in out.pixels.iter_mut().zip(&src.pixels) {
                if crate::theme_fit::near_color(*p, bg, 40) {
                    *o = [0; 4];
                }
            }
        }
        out
    }

    /// The fitted picture finished: with `Plate`, every clear pixel the
    /// plate's colour.
    fn finish(self, mut img: Rgba) -> Rgba {
        let Self::Plate(given) = self else {
            return img;
        };
        let darkest = img
            .pixels
            .iter()
            .filter(|p| p[3] >= 128)
            .min_by_key(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
            .map(|p| [p[0], p[1], p[2]]);
        let Some([r, g, b]) = given.or(darkest) else {
            return img;
        };
        for p in &mut img.pixels {
            if p[3] < 128 {
                *p = [r, g, b, 255];
            }
        }
        img
    }
}

/// One game picture's new picture: the art at the theme's scale, its size
/// in game pixels and its place from the game picture's (its `pic` line's
/// W H DX DY: more than the sprite, over it, for a part that keeps pixels
/// past its box, [`grow_part`]), and the picture before the theme's cut
/// for this name (`theme_cut`), which another entity drawing the same code
/// is given, cut by its own rules (row fit-bank-copies-to-scene-entity).
/// `uncut`: from a cell an enhance run pasted, so neither it nor its
/// copies are cut ([`enhanced`]).
struct Drawn {
    img: Rgba,
    size: [u32; 2],
    offset: [i64; 2],
    whole: Rgba,
    uncut: bool,
}

/// Whether an enhance run pasted the cell (its record beside it). Such a
/// cell is the model's own redraw of the figure in the original's place,
/// the prop the theme lays over it left out by its words: its pictures
/// are written as the model drew them, with no cut by the theme's
/// `#+ recolor` boxes ([`theme_cut`]) and no clearing where the board's
/// sprite is clear ([`keep_body`]). Those cuts are for the board's own
/// pixels; on a redraw they took what the model drew past the original's
/// outline (row fit-cuts-an-enhanced-picture-with-the-board-mugs-box,
/// owner 2026-11-30: the drinking guest's nose cut off where the
/// original's mug stood).
fn enhanced(sheets: &Path, cell: &str) -> bool {
    enhanced_record(sheets, cell).is_file() || pose_made(sheets, cell)
}

/// Whether the run these sheets are of keeps a pose's record for `cell`
/// with a picture picked or approved. A pose's picture is an enhance
/// call's by its record's kind, so the record says what the enhance
/// record beside the cell says; that file is in a home alone, and a run
/// read from a games checkout has the record without it (GitHub issue
/// 317).
fn pose_made(sheets: &Path, cell: &str) -> bool {
    sheets
        .parent()
        .and_then(|run| gp_mcp::pose::read(run, cell))
        .is_some_and(|r| r.approved || !r.picked.is_empty())
}

/// A cell cut from its sheet with its ground clear. A cell an enhance run
/// pasted holds its figure, cleared of its own ground by the paste, on the
/// sheet's key itself, so only that key is cleared
/// ([`crate::theme_fit::clear_pasted`]); any other cell is a model's
/// drawing on a key of its own shade ([`clear_background`]). The second
/// walked in from the cell's ground through the pink and purple of a
/// pasted figure (GitHub issue 237).
fn cell_cleared(sheets: &Path, cell: &str, cut: &Rgba) -> Rgba {
    if enhanced(sheets, cell) {
        crate::theme_fit::clear_pasted(cut)
    } else {
        clear_background(cut)
    }
}

/// How `gp theme fit --large` fits a picture (`--fit`), written for each
/// in made-from.txt as `fit WAY NAME...`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum FitWay {
    /// The figure as the image model drew it, its own edge pixels and
    /// proportions, placed by [`place`]; its match with the original's
    /// outline only measured (owner 2026-11-29: the outline cut gave black
    /// edges and stretching).
    #[default]
    Model,
    /// Brought to the original's outline by [`conform`].
    Outline,
}

impl FitWay {
    /// Its word, in made-from.txt and the JSON.
    pub(crate) fn word(self) -> &'static str {
        match self {
            FitWay::Model => "model",
            FitWay::Outline => "outline",
        }
    }
}

/// How a fit fits its pictures, and the least share of the original's
/// outline a picture must match not to be listed to make again.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FitBy {
    pub way: FitWay,
    pub least: f64,
}

impl Default for FitBy {
    fn default() -> Self {
        FitBy {
            way: FitWay::Model,
            least: 0.8,
        }
    }
}

/// A cell's figure placed for one frame: the picture `size` game pixels at
/// `scale`, the figure moved and scaled so its box is the original's
/// `body`'s height (game pixels, `[x0, y0, x1, y1]`) and stands on its
/// bottom, centered on its middle, at one scale both ways, so it keeps the
/// width to height the model drew (row fit-model-edge: an even scale at the
/// original's height). Without a body the figure keeps its place against
/// the cell's box. `src` is the cell's inside with its backdrop cleared;
/// `box_at` the box's top left in it and `sheet_scale` its pixels per game
/// pixel.
///
/// `above` game pixels of room are kept over the picture (it is that much
/// taller, the figure that much lower in it): a figure drawn up to that far
/// over the cell's box keeps that part over the body's top at its size,
/// the box's top to its feet the body's height (row
/// fit-keeps-pixels-past-sprite-boxes: a round head painted a pixel or two
/// over the original's flat one). With 0, the figure's whole height is the
/// body's.
pub(crate) fn place(
    src: &Rgba,
    box_at: [f64; 2],
    sheet_scale: f64,
    size: [u32; 2],
    scale: u32,
    body: Option<Body>,
    above: u32,
) -> Option<Rgba> {
    let fb = opaque_box(src)?;
    // The figure in game pixels, as the cell's box puts it.
    let g = [
        (f64::from(fb[0]) - box_at[0]) / sheet_scale,
        (f64::from(fb[1]) - box_at[1]) / sheet_scale,
        (f64::from(fb[2]) - box_at[0]) / sheet_scale,
        (f64::from(fb[3]) - box_at[1]) / sheet_scale,
    ];
    // Game pixel of the figure to game pixel of the picture: x' = ox + k x.
    let (k, ox, oy) = match body {
        Some(b) if b[2] > b[0] && b[3] > b[1] => {
            // How far the figure reaches over the box, up to `above`.
            let over = (-g[1]).clamp(0.0, f64::from(above));
            let gh = (g[3] - g[1] - over).max(1e-6);
            let k = (b[3] - b[1]) as f64 / gh;
            let cx = (b[0] + b[2]) as f64 / 2.0;
            (k, cx - k * (g[0] + g[2]) / 2.0, b[3] as f64 - k * g[3])
        }
        _ => (1.0, 0.0, 0.0),
    };
    let s = f64::from(scale);
    let (w, h) = (size[0] * scale, (size[1] + above) * scale);
    let mut out = Rgba::new(w, h);
    // An output pixel's footprint in the cell's pixels.
    let step = sheet_scale / (k * s);
    for y in 0..h {
        let gy0 = (f64::from(y) / s - f64::from(above) - oy) / k;
        let sy0 = box_at[1] + gy0 * sheet_scale;
        for x in 0..w {
            let gx0 = (f64::from(x) / s - ox) / k;
            let sx0 = box_at[0] + gx0 * sheet_scale;
            if let Some(p) = main_colour(src, sx0, sy0, step) {
                out.set(x, y, p);
            }
        }
    }
    drop_lone(&mut out);
    Some(out)
}

/// A picture brought to the original's outline by [`conform`], and how
/// well the figure matched the outline as it was fitted, before it was cut
/// to it: the solid pixels it shares with the outline over those in either
/// (1 is the outline exactly).
pub(crate) struct Conformed {
    pub img: Rgba,
    pub outline: f64,
}

/// How well a placed picture (`size` game pixels at `scale`) matches the
/// original's outline (`shape`) as it is, moved and cut nowhere: its solid
/// pixels shared with the outline over those in either, picture pixel by
/// picture pixel. None when the shape isn't the picture's size.
pub(crate) fn outline_match(
    pic: &Rgba,
    shape: &crate::theme_geometry::Shape,
    size: [u32; 2],
    scale: u32,
) -> Option<f64> {
    use crate::theme_geometry::shape_at;
    let scale = scale.max(1);
    if shape.len() != size[1] as usize
        || shape.iter().any(|r| r.len() != size[0] as usize)
        || (pic.width, pic.height) != (size[0] * scale, size[1] * scale)
    {
        return None;
    }
    let s = i64::from(scale);
    let (mut both, mut either) = (0u32, 0u32);
    for y in 0..pic.height {
        for x in 0..pic.width {
            let a = pic.get(x, y)[3] >= 128;
            let o = shape_at(shape, i64::from(x) / s, i64::from(y) / s);
            both += u32::from(a && o);
            either += u32::from(a || o);
        }
    }
    Some(if either == 0 {
        0.0
    } else {
        f64::from(both) / f64::from(either)
    })
}

/// The figure of a placed picture (`size` game pixels at `scale`) brought
/// to the original's outline (`shape`, its solid pixels in game pixels):
/// moved and scaled (with `search`) to sit best on it, about the bottom
/// middle of the outline's box, from 0.8 to 1.25 times and up to two game
/// pixels each way; then only its pixels inside the outline kept, and each
/// inside pixel it left empty filled from the nearest of its colors. An
/// image model takes the original as guidance, never as a mask; this is the
/// mask. None when the shape isn't the picture's size or the picture holds
/// nothing.
pub(crate) fn conform(
    pic: &Rgba,
    shape: &crate::theme_geometry::Shape,
    size: [u32; 2],
    scale: u32,
    search: bool,
) -> Option<Conformed> {
    use crate::theme_geometry::shape_at;
    let scale = scale.max(1);
    if shape.len() != size[1] as usize
        || shape.iter().any(|r| r.len() != size[0] as usize)
        || (pic.width, pic.height) != (size[0] * scale, size[1] * scale)
        || !pic.pixels.iter().any(|p| p[3] >= 128)
    {
        return None;
    }
    let s = i64::from(scale);
    let inside = |x: u32, y: u32| shape_at(shape, i64::from(x) / s, i64::from(y) / s);
    // The anchor: the bottom middle of the outline's box, picture pixels.
    let tones: Vec<u8> = shape
        .iter()
        .flat_map(|r| r.bytes().map(|c| u8::from(c == b'#')))
        .collect();
    let b = crate::theme_geometry::body_of(&tones, size[0])?;
    let (ax, ay) = (
        (b[0] + b[2]) as f64 / 2.0 * scale as f64,
        b[3] as f64 * scale as f64,
    );
    // The picture's pixel moved by (k, dx, dy) to (x, y): the one it came
    // from, when it is on the picture.
    // k packs the width scale and the height scale (kx, ky): a figure
    // drawn a little slimmer or squatter than the original covers its
    // outline before anything is filled (owner 2026-11-29: the gaps
    // filled were the stretching he saw).
    let from = |x: f64, y: f64, k: (f64, f64), dx: f64, dy: f64| -> Option<(u32, u32)> {
        let sx = ax + (x - ax - dx) / k.0;
        let sy = ay + (y - ay - dy) / k.1;
        if sx < 0.0 || sy < 0.0 || sx >= f64::from(pic.width) || sy >= f64::from(pic.height) {
            return None;
        }
        Some((sx as u32, sy as u32))
    };
    let solid_at = |x: f64, y: f64, k: (f64, f64), dx: f64, dy: f64| {
        from(x, y, k, dx, dy).is_some_and(|(sx, sy)| pic.get(sx, sy)[3] >= 128)
    };
    // The search, on each game pixel's middle: shared over either.
    let mut best = ((1.0, 1.0), 0.0, 0.0);
    if search {
        let score = |k: (f64, f64), dx: f64, dy: f64| {
            let (mut both, mut either) = (0u32, 0u32);
            for gy in 0..size[1] {
                for gx in 0..size[0] {
                    let (x, y) = (
                        (f64::from(gx) + 0.5) * s as f64,
                        (f64::from(gy) + 0.5) * s as f64,
                    );
                    let a = solid_at(x, y, k, dx, dy);
                    let o = shape_at(shape, i64::from(gx), i64::from(gy));
                    both += u32::from(a && o);
                    either += u32::from(a || o);
                }
            }
            if either == 0 {
                0.0
            } else {
                f64::from(both) / f64::from(either)
            }
        };
        let step = (scale / 2).max(1) as i64;
        let reach = 2 * s;
        // The best even scale and the best with width and height apart,
        // each by the sampled score, then the two measured on every pixel
        // of the outline: the sample can flatter an uneven one.
        let mut even = (score((1.0, 1.0), 0.0, 0.0), ((1.0, 1.0), 0.0, 0.0));
        let mut uneven = (-1.0, ((1.0, 1.0), 0.0, 0.0));
        for (ki, ri) in (0..10).flat_map(|ki| (0..5).map(move |ri| (ki, ri))) {
            let kx = 0.8 + 0.05 * f64::from(ki);
            let k = (
                kx,
                if ri == 2 {
                    kx
                } else {
                    kx * (0.9 + 0.05 * f64::from(ri))
                },
            );
            let mut dy = -reach;
            while dy <= reach {
                let mut dx = -reach;
                while dx <= reach {
                    let v = score(k, dx as f64, dy as f64);
                    let slot = if ri == 2 { &mut even } else { &mut uneven };
                    if v > slot.0 + 1e-9 {
                        *slot = (v, (k, dx as f64, dy as f64));
                    }
                    dx += step;
                }
                dy += step;
            }
        }
        let full = |(k, dx, dy): ((f64, f64), f64, f64)| {
            let (mut both, mut either) = (0u32, 0u32);
            for y in 0..pic.height {
                for x in 0..pic.width {
                    let a = solid_at(f64::from(x) + 0.5, f64::from(y) + 0.5, k, dx, dy);
                    let o = inside(x, y);
                    both += u32::from(a && o);
                    either += u32::from(a || o);
                }
            }
            if either == 0 {
                0.0
            } else {
                f64::from(both) / f64::from(either)
            }
        };
        best = if uneven.0 >= 0.0 && full(uneven.1) > full(even.1) + 1e-9 {
            uneven.1
        } else {
            even.1
        };
    }
    let (k, dx, dy) = best;
    let mut moved = Rgba::new(pic.width, pic.height);
    for y in 0..pic.height {
        for x in 0..pic.width {
            if let Some((sx, sy)) = from(f64::from(x) + 0.5, f64::from(y) + 0.5, k, dx, dy) {
                let p = pic.get(sx, sy);
                if p[3] >= 128 {
                    moved.set(x, y, p);
                }
            }
        }
    }
    let (mut both, mut either) = (0u32, 0u32);
    for y in 0..pic.height {
        for x in 0..pic.width {
            let a = moved.get(x, y)[3] >= 128;
            let o = inside(x, y);
            both += u32::from(a && o);
            either += u32::from(a || o);
        }
    }
    let outline = if either == 0 {
        0.0
    } else {
        f64::from(both) / f64::from(either)
    };
    // The nearest of the figure's colors for every pixel, from all of its
    // pixels (those the outline cuts off too), a step at a time.
    let (w, h) = (pic.width as usize, pic.height as usize);
    let mut near: Vec<Option<[u8; 4]>> = vec![None; w * h];
    let mut queue = std::collections::VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            let p = moved.get(x as u32, y as u32);
            if p[3] >= 128 {
                near[y * w + x] = Some(p);
                queue.push_back((x, y));
            }
        }
    }
    if queue.is_empty() {
        return None;
    }
    // A gap filled a ring at a time, each pixel the mean of its filled
    // neighbours (all eight), so no colour is dragged across it in streaks.
    drop(queue);
    loop {
        let mut ring: Vec<(usize, [u8; 4])> = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if near[y * w + x].is_some() {
                    continue;
                }
                let (mut n, mut sum) = (0u32, [0u32; 3]);
                for (ox, oy) in [
                    (-1i64, -1i64),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ] {
                    let (nx, ny) = (x as i64 + ox, y as i64 + oy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    if let Some(c) = near[ny as usize * w + nx as usize] {
                        n += 1;
                        for i in 0..3 {
                            sum[i] += u32::from(c[i]);
                        }
                    }
                }
                let mean = |s: u32| s.checked_div(n).map(|v| v as u8);
                if let (Some(r), Some(g), Some(b)) = (mean(sum[0]), mean(sum[1]), mean(sum[2])) {
                    ring.push((y * w + x, [r, g, b, 255]));
                }
            }
        }
        if ring.is_empty() {
            break;
        }
        for (i, c) in ring {
            near[i] = Some(c);
        }
    }
    let mut img = Rgba::new(pic.width, pic.height);
    for y in 0..pic.height {
        for x in 0..pic.width {
            if inside(x, y)
                && let Some(c) = near[y as usize * w + x as usize]
            {
                img.set(x, y, c);
            }
        }
    }
    // A crisp edge like the original's: a dark outline one picture pixel
    // wide along the outline, in a shade of the color beside it (the
    // owner, 2026-11-29: crummy edges).
    // Past the picture's sides counts as the figure: a part cut from a
    // whole figure meets the next part there, and a waist-up figure goes on
    // behind the counter, so the picture's edge is no outline (owner
    // 2026-11-29: dark lines drawn across the bartender where his parts meet).
    let solid = |img: &Rgba, x: i64, y: i64| {
        x < 0
            || y < 0
            || x >= i64::from(img.width)
            || y >= i64::from(img.height)
            || img.get(x as u32, y as u32)[3] >= 128
    };
    // The edge's own colors are the model's fringe (its light backdrop
    // blended in: white rims round a hat, owner 2026-11-29): every pixel
    // within FRINGE of the outside takes the color of the nearest pixel
    // deeper in, where the figure has one (a part thinner than that keeps
    // its own).
    const FRINGE: u32 = 3;
    let (iw, ih) = (img.width as usize, img.height as usize);
    let mut depth = vec![u32::MAX; iw * ih];
    let mut q = std::collections::VecDeque::new();
    for y in 0..ih {
        for x in 0..iw {
            if !solid(&img, x as i64, y as i64) {
                depth[y * iw + x] = 0;
                q.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = q.pop_front() {
        let d = depth[y * iw + x];
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < iw && ny < ih && depth[ny * iw + nx] == u32::MAX {
                depth[ny * iw + nx] = d + 1;
                q.push_back((nx, ny));
            }
        }
    }
    let mut from: Vec<Option<[u8; 4]>> = vec![None; iw * ih];
    let mut q = std::collections::VecDeque::new();
    for y in 0..ih {
        for x in 0..iw {
            let d = depth[y * iw + x];
            if d > FRINGE && d != u32::MAX {
                from[y * iw + x] = Some(img.get(x as u32, y as u32));
                q.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = q.pop_front() {
        let c = from[y * iw + x];
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < iw && ny < ih && from[ny * iw + nx].is_none() && depth[ny * iw + nx] >= 1 {
                from[ny * iw + nx] = c;
                q.push_back((nx, ny));
            }
        }
    }
    for y in 0..ih {
        for x in 0..iw {
            let d = depth[y * iw + x];
            if (1..=FRINGE).contains(&d)
                && let Some(c) = from[y * iw + x]
            {
                img.set(x as u32, y as u32, c);
            }
        }
    }
    let mut ring = Vec::new();
    for y in 0..img.height {
        for x in 0..img.width {
            let (xi, yi) = (i64::from(x), i64::from(y));
            if solid(&img, xi, yi)
                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(ox, oy)| !solid(&img, xi + ox, yi + oy))
            {
                ring.push((x, y));
            }
        }
    }
    for (x, y) in ring {
        let c = img.get(x, y);
        img.set(x, y, [c[0] / 3, c[1] / 3, c[2] / 3, 255]);
    }
    Some(Conformed { img, outline })
}

/// What starts a note in art.txt for a `#+ recolor` line a fit took off a
/// sprite it drew (`# fit-cut recolor NAME ...`): no page reads it, so the
/// page draws the fitted picture, and the next fit cuts its new picture
/// by it as it did the first (row fit-keeps-cut-rules).
const FIT_CUT: &str = "# fit-cut ";

/// The rules a fit works by: the theme's art.txt as the page reads it, and
/// each `recolor` an earlier fit kept as a note (`FIT_CUT`) that isn't a
/// line of its own there.
pub(crate) fn fit_rules(old: &str) -> Result<gp_present::art::ArtRules, String> {
    let mut rules = gp_present::art::ArtRules::read(old)?;
    let kept: String = old
        .lines()
        .filter_map(|l| l.trim().strip_prefix(FIT_CUT))
        .map(|rest| format!("{} {rest}\n", gp_present::art::ADDED))
        .collect();
    let kept =
        gp_present::art::ArtRules::read(&format!("{}\n{kept}", gp_present::art::ART_HEADER))?;
    for rc in kept.recolor {
        if !rules.recolor.contains(&rc) {
            rules.recolor.push(rc);
        }
    }
    Ok(rules)
}

/// A new picture for a sprite the theme cuts (`#+ recolor NAME box=...`
/// clearing every pen in a box: the original's glass cut out of a guest,
/// where the theme lays its own glass and the game draws the drink inside
/// it): the same box cleared in the new picture, so only the theme's own
/// glass shows there, at its own size (the owner, 2026-11-29). `at` is
/// where the sprite's own box starts in the picture, game pixels (more
/// than 0 for a picture grown past its box, [`grow_part`]).
fn theme_cut(
    rules: &gp_present::art::ArtRules,
    name: &str,
    mut img: Rgba,
    scale: u32,
    at: [u32; 2],
) -> Rgba {
    // A picture in one colour bank (`NAME@BANK`) is cut by its own
    // recolours where the theme gives any, else by its code's, as the
    // board recolours it.
    let name = match gp_look::board::split_banked(name) {
        Some((base, _)) if !rules.recolor.iter().any(|r| r.build == name) => base,
        _ => name,
    };
    for rc in rules.recolor.iter().filter(|r| r.build == name) {
        let Some([x0, y0, x1, y1]) = rc.area else {
            continue;
        };
        let cleared =
            (1..16u8).all(|pen| rc.colors.iter().any(|(n, to)| *n == pen && to.is_none()));
        if !cleared {
            continue;
        }
        let (x0, x1) = (u32::from(x0) + at[0], u32::from(x1) + at[0]);
        let (y0, y1) = (u32::from(y0) + at[1], u32::from(y1) + at[1]);
        for y in y0 * scale..(y1 + 1) * scale {
            for x in x0 * scale..(x1 + 1) * scale {
                if x < img.width && y < img.height {
                    img.set(x, y, [0; 4]);
                }
            }
        }
    }
    img
}

/// The box of a picture's solid pixels, `[x, y, w, h]`.
fn solid_box(img: &Rgba) -> Option<[u32; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] >= 128 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1 > x0 && y1 > y0).then(|| [x0, y0, x1 - x0, y1 - y0])
}

/// `img`'s solid pixels with each colour channel's mean and spread moved
/// to those of `reference`'s solid pixels in `region`: one set of colours
/// across frames made apart, each keeping its own shading (owner
/// 2026-11-29: the bartender's legs a different brown frame to frame).
fn match_colors(img: &Rgba, reference: &Rgba, region: [u32; 4]) -> Rgba {
    let stats = |pix: &mut dyn Iterator<Item = [u8; 4]>| {
        let (mut n, mut s, mut q) = (0f64, [0f64; 3], [0f64; 3]);
        for p in pix.filter(|p| p[3] >= 128) {
            n += 1.0;
            for c in 0..3 {
                let v = f64::from(p[c]);
                s[c] += v;
                q[c] += v * v;
            }
        }
        if n < 16.0 {
            return None;
        }
        let m = s.map(|v| v / n);
        let sd = [0, 1, 2].map(|c| (q[c] / n - m[c] * m[c]).max(1.0).sqrt());
        Some((m, sd))
    };
    let [rx, ry, rw, rh] = region;
    let mut refs = (ry..(ry + rh).min(reference.height))
        .flat_map(|y| (rx..(rx + rw).min(reference.width)).map(move |x| (x, y)))
        .map(|(x, y)| reference.get(x, y));
    let mut own = img.pixels.iter().copied();
    let (Some((rm, rs)), Some((m, sd))) = (stats(&mut refs), stats(&mut own)) else {
        return img.clone();
    };
    let mut out = img.clone();
    for p in &mut out.pixels {
        if p[3] < 128 {
            continue;
        }
        for c in 0..3 {
            let v = (f64::from(p[c]) - m[c]) / sd[c] * rs[c] + rm[c];
            p[c] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// A picture's name without its colour bank (`NAME@BANK` to `NAME`).
fn body_name(name: &str) -> &str {
    name.split_once('@').map_or(name, |(n, _)| n)
}

/// What a line of made-from.txt says of the game pictures it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MadeKind {
    /// `cell SHEET CELL NAME...`: fitted from a sheet's cell, a pose.
    Cell { sheet: String, cell: String },
    /// `picture ID NAME...`: a whole picture.
    Picture(String),
    /// `placed NAME...`: made for the game picture another way, or a
    /// fit's copy of a part under another entity's name.
    Placed,
    /// `placed NAME with FIGURE...`: a fit's copy of a part, held to the
    /// figure that shows those pictures.
    PlacedWith(Vec<String>),
    /// `hand NAME...`.
    Hand,
}

/// One line of made-from.txt that names game pictures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MadeLine {
    pub kind: MadeKind,
    pub names: Vec<String>,
}

/// The lines of a made-from.txt that say where game pictures came from,
/// in order: its `cell`, `picture`, `placed` and `hand` lines. Every other
/// line (the format, `sheets`, `fit`, `made-with`, `not placed`, notes) is
/// passed over.
pub(crate) fn made_lines(text: &str) -> Vec<MadeLine> {
    let own = |w: &[&str]| w.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            Some(match w.as_slice() {
                ["cell", sheet, cell, names @ ..] => MadeLine {
                    kind: MadeKind::Cell {
                        sheet: (*sheet).to_owned(),
                        cell: (*cell).to_owned(),
                    },
                    names: own(names),
                },
                ["picture", id, names @ ..] => MadeLine {
                    kind: MadeKind::Picture((*id).to_owned()),
                    names: own(names),
                },
                ["placed", name, "with", held @ ..] => MadeLine {
                    kind: MadeKind::PlacedWith(own(held)),
                    names: vec![(*name).to_owned()],
                },
                ["placed", names @ ..] => MadeLine {
                    kind: MadeKind::Placed,
                    names: own(names),
                },
                ["hand", names @ ..] => MadeLine {
                    kind: MadeKind::Hand,
                    names: own(names),
                },
                _ => return None,
            })
        })
        .collect()
}

/// The game pictures a fit drew, by a made-from.txt's `fit WAY NAME...`
/// lines: every picture of a fit, its copies of a part under another
/// entity's name among them. `gp theme look cut` takes a name off these
/// lines when it writes that picture, so a `placed` name still here was
/// placed by a fit and not by a cut.
pub(crate) fn fitted_names(text: &str) -> BTreeSet<String> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next() == Some("fit")).then(|| w.skip(1).map(str::to_owned).collect::<Vec<_>>())
        })
        .flatten()
        .collect()
}

/// A board sprite's name in its parts: its entity, its code and its
/// colour bank (`sprite-ENTITY-CODE@BANK`). None for any other name.
pub(crate) fn sprite_parts(name: &str) -> Option<(&str, &str, Option<&str>)> {
    let rest = name.strip_prefix("sprite-")?;
    let (body, bank) = rest
        .split_once('@')
        .map_or((rest, None), |(b, k)| (b, Some(k)));
    let (entity, code) = body.rsplit_once('-')?;
    Some((entity, code, bank))
}

/// The cell of each copy a fit made under another entity's name, by a
/// made-from.txt alone: a name on a `fit WAY NAME...` line that no `cell`
/// line names is the copy of the picture on that same line with its
/// sprite code and colour bank that a `cell` line does name (a sprite
/// code is the same picture whichever entity the board draws it as, and
/// a fit names every picture it drew on its `fit` line, its copies too),
/// so it is that cell's. A name with no such picture beside it is in no
/// entry: the record does not say whose it is.
pub(crate) fn copies_cells(text: &str) -> BTreeMap<String, String> {
    let mut of: BTreeMap<String, String> = BTreeMap::new();
    for l in made_lines(text) {
        if let MadeKind::Cell { cell, .. } = l.kind {
            for n in l.names {
                of.entry(n).or_insert_with(|| cell.clone());
            }
        }
    }
    let mut out = BTreeMap::new();
    for l in text.lines().skip(1) {
        let mut w = l.split_whitespace();
        if w.next() != Some("fit") {
            continue;
        }
        let names: Vec<&str> = w.skip(1).collect();
        for n in &names {
            if of.contains_key(*n) || out.contains_key(*n) {
                continue;
            }
            let Some((_, code, bank)) = sprite_parts(n) else {
                continue;
            };
            let from = names.iter().find_map(|m| {
                let (_, c, b) = sprite_parts(m)?;
                (c == code && b == bank).then(|| of.get(*m)).flatten()
            });
            if let Some(cell) = from {
                out.insert((*n).to_owned(), cell.clone());
            }
        }
    }
    out
}

/// The theme's pictures drawn for their own name, which a fit of another
/// entity's cell never draws over: those `made-from.txt` names under a
/// `cell`, `picture` or `hand` line. A `placed` one, or one with a `pic`
/// line and no record, is a copy. With no record at all every `pic` line
/// is the theme's own.
fn own_pictures(theme: &Path, rules: &gp_present::art::ArtRules) -> BTreeSet<String> {
    let Ok(t) = crate::theme_build::side_text(theme, MADE_FROM) else {
        return rules.pics.iter().map(|p| p.build.clone()).collect();
    };
    made_lines(&t)
        .into_iter()
        .filter(|l| !matches!(l.kind, MadeKind::Placed | MadeKind::PlacedWith(_)))
        .flat_map(|l| l.names)
        .collect()
}

/// Whether the theme draws a figure's part partly: a board sprite it has
/// `#+ recolor` rules for.
fn drawn_partly(rules: &gp_present::art::ArtRules, name: &str) -> bool {
    name.starts_with("sprite-") && rules.recolor.iter().any(|r| r.build == name)
}

/// A new picture for a figure's part the theme draws partly (`#+ recolor`
/// clearing some of its pens or a box of them, the theme's own glass, mug
/// or tap an `also` laid over it): the body as the model drew it wherever
/// the original sprite has a pixel, the prop's place too, so the theme's
/// prop goes on top of the body and nothing of the body is cut away under
/// it (body-under-prop, owner 2026-11-29: in the bartender's chug his torso
/// disappeared behind the glass). Only where the original is clear is the
/// picture cleared; with no pens to go by, the picture as it is.
fn keep_body(img: Rgba, pens: Option<&[u8]>, scale: u32) -> Rgba {
    let Some(pens) = pens else {
        return img;
    };
    let mut img = img;
    let side = gp_look::board::SPRITE_SIZE[0];
    for (i, pen) in pens.iter().enumerate() {
        let (x, y) = (i as u32 % side, i as u32 / side);
        if *pen == 0 {
            for py in y * scale..(y + 1) * scale {
                for px in x * scale..(x + 1) * scale {
                    if px < img.width && py < img.height {
                        img.set(px, py, [0; 4]);
                    }
                }
            }
        }
    }
    img
}

/// The make-again list a fit keeps in the sheets folder: each picture
/// whose figure matched the original's outline under the least as fitted,
/// with the sheet and cell it came from, so `gp theme generate --enhance
/// --again` makes those cells again (row enhance-reruns-from-fit).
pub(crate) const MAKE_AGAIN: &str = "make-again.json";
/// Its `format`.
pub(crate) const MAKE_AGAIN_FORMAT: &str = "gp-make-again 1";

/// A picture on the make-again list: the game picture, the sheet and cell
/// it was fitted from, how well it matched the outline (1 is exactly; none
/// when the local kit holds no outline for it), and the frame checks it
/// failed as `CHECK: WHAT IT SAW` (row enhanced-frame-checks; the outline
/// among them when under the least).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Again {
    pub picture: String,
    pub sheet: String,
    pub cell: String,
    #[serde(default)]
    pub outline: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub why: Vec<String>,
}

/// The make-again list in a sheets folder; empty when there is none.
pub(crate) fn read_make_again(sheets: &Path) -> Result<Vec<Again>> {
    let f = gp_mcp::pose::real(&sheets.join(MAKE_AGAIN));
    let Ok(t) = fs::read_to_string(&f) else {
        return Ok(Vec::new());
    };
    let v: serde_json::Value =
        serde_json::from_str(&t).with_context(|| format!("{}", f.display()))?;
    if v["format"].as_str() != Some(MAKE_AGAIN_FORMAT) {
        bail!(
            "{}: format `{}`, and this gp reads `{MAKE_AGAIN_FORMAT}`",
            f.display(),
            v["format"].as_str().unwrap_or("")
        );
    }
    serde_json::from_value(v["pictures"].clone()).with_context(|| format!("{}", f.display()))
}

/// The list after a fit: an entry of each picture measured now goes (one
/// that matches now is cleared, one that doesn't comes back with its new
/// match), and an entry of a picture this fit didn't measure stays.
fn merge_again(old: Vec<Again>, measured: &BTreeSet<String>, now: &[Again]) -> Vec<Again> {
    let mut out: Vec<Again> = old
        .into_iter()
        .filter(|a| !measured.contains(&a.picture))
        .collect();
    for a in now {
        if !out.iter().any(|o| o.picture == a.picture) {
            out.push(a.clone());
        }
    }
    out.sort_by(|a, b| (&a.sheet, &a.cell, &a.picture).cmp(&(&b.sheet, &b.cell, &b.picture)));
    out
}

/// Writes the list into the sheets folder, or removes the file when the
/// list is empty.
fn write_make_again(sheets: &Path, least: f64, list: &[Again]) -> Result<()> {
    let f = gp_mcp::pose::real(&sheets.join(MAKE_AGAIN));
    if list.is_empty() {
        if f.is_file() {
            fs::remove_file(&f).with_context(|| format!("removing {}", f.display()))?;
        }
        return Ok(());
    }
    let v = json!({ "format": MAKE_AGAIN_FORMAT, "least": least, "pictures": list });
    fs::write(&f, format!("{}\n", serde_json::to_string_pretty(&v)?))
        .with_context(|| format!("writing {}", f.display()))
}

/// What a fit did with the original's outlines: the pictures brought to
/// theirs (`--fit outline`), each picture's match with its outline (as
/// fitted, before any cut), those under the least match (to make again)
/// with their cell and match, and those whose outline the local kit
/// doesn't hold.
#[derive(Default)]
struct Fits {
    conformed: usize,
    scores: BTreeMap<String, f64>,
    again: Vec<Again>,
    unknown: Vec<String>,
    /// Each picture fitted from a cell, its cell, its outline match and
    /// the frame checks it fails (crate::theme_frame_checks).
    checked: Vec<Checked>,
}

/// A picture fitted from a cell: its name, its cell, its outline match
/// and the frame checks it fails.
type Checked = (
    String,
    String,
    Option<f64>,
    Vec<crate::theme_frame_checks::Finding>,
);

impl Fits {
    /// The picture fitted `by`'s way: with `--fit model` as it is, its
    /// outline match measured when the outline is known; with `--fit
    /// outline` brought to its outline when that is known, as it was
    /// otherwise. `from` is the sheet and cell it was fitted from.
    #[allow(clippy::too_many_arguments)]
    fn fit(
        &mut self,
        by: FitBy,
        pic: Rgba,
        shape: Option<&crate::theme_geometry::Shape>,
        name: &str,
        from: (&str, &str),
        size: [u32; 2],
        scale: u32,
        search: bool,
    ) -> Rgba {
        let (img, share) = match by.way {
            FitWay::Model => {
                let share = shape.and_then(|s| outline_match(&pic, s, size, scale));
                (pic, share)
            }
            FitWay::Outline => match shape.and_then(|s| conform(&pic, s, size, scale, search)) {
                Some(c) => {
                    self.conformed += 1;
                    (c.img, Some(c.outline))
                }
                None => (pic, None),
            },
        };
        match share {
            Some(v) => {
                self.scores.insert(name.to_owned(), v);
                if v < by.least {
                    self.again.push(Again {
                        picture: name.to_owned(),
                        sheet: from.0.to_owned(),
                        cell: from.1.to_owned(),
                        outline: Some(v),
                        why: Vec::new(),
                    });
                }
            }
            None => self.unknown.push(name.to_owned()),
        }
        img
    }

    /// The frame checks on `img`, fitted as `name` (the name [`Fits::fit`]
    /// measured it by) from sheet and cell `from`, before the theme's own
    /// cuts (a glass cut out is meant). A picture that fails one goes on
    /// the make-again list with what each check saw.
    #[allow(clippy::too_many_arguments)]
    fn check(
        &mut self,
        by: FitBy,
        name: &str,
        from: (&str, &str),
        img: &Rgba,
        size: [u32; 2],
        scale: u32,
        pens: Option<&[u8]>,
        reference: Option<&Rgba>,
    ) {
        let outline = self.scores.get(name).copied();
        let found = crate::theme_frame_checks::check(&crate::theme_frame_checks::Frame {
            img,
            size,
            scale,
            outline: outline.map(|v| (v, by.least)),
            // `--fit outline` drew a dark outline round what it conformed.
            outlined: matches!(by.way, FitWay::Outline) && outline.is_some(),
            pens,
            reference,
        });
        if !found.is_empty() {
            let why: Vec<String> = found
                .iter()
                .map(|f| format!("{}: {}", f.check, f.says))
                .collect();
            match self.again.iter_mut().find(|a| a.picture == name) {
                Some(a) => a.why = why,
                None => self.again.push(Again {
                    picture: name.to_owned(),
                    sheet: from.0.to_owned(),
                    cell: from.1.to_owned(),
                    outline,
                    why,
                }),
            }
        }
        self.checked
            .push((name.to_owned(), from.1.to_owned(), outline, found));
    }
}

/// A cell's enhance record (CELL.enhanced.json in the sheets' cells/),
/// which an enhance run writes beside the cell it pasted.
fn enhanced_record(sheets: &Path, cell: &str) -> PathBuf {
    sheets.join("cells").join(format!("{cell}.enhanced.json"))
}

/// The character reference a cell's enhanced frame was made with: the
/// first `--character` picture its record names that is still there.
fn reference_of(sheets: &Path, cell: &str) -> Option<Rgba> {
    let t = fs::read_to_string(enhanced_record(sheets, cell)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    v["character"]
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .find_map(|f| Rgba::load(Path::new(f)).ok())
}

/// A board sprite's pens by its picture's name (`sprite-ENTITY-CODE`),
/// from the board's art, read once; None for another picture or with no
/// ROM to read it from.
fn pens_for(
    name: &str,
    pens_of: &mut BTreeMap<String, Option<Vec<u8>>>,
    art: &mut Option<Option<gp_look::board::BoardArt>>,
    load: impl FnOnce() -> Option<gp_look::board::BoardArt>,
) -> Option<Vec<u8>> {
    if !name.starts_with("sprite-") {
        return None;
    }
    if let Some(p) = pens_of.get(name) {
        return p.clone();
    }
    let art = art.get_or_insert_with(load);
    let code = name
        .rsplit('-')
        .next()
        .and_then(|c| u16::from_str_radix(c, 16).ok());
    let p = code.and_then(|c| art.as_ref()?.sprite_pens(c));
    pens_of.insert(name.to_owned(), p.clone());
    p
}

/// The original's outline of a game picture in its frame.
fn shape_for<'a>(
    local: Option<&'a Local>,
    slot: &ArtSlot,
    name: &str,
    frame: usize,
) -> Option<&'a crate::theme_geometry::Shape> {
    let l = local?;
    if let Some(s) = by_name(&l.board_shapes, name) {
        return Some(s);
    }
    l.shapes.get(&slot.id)?.get(frame)?.as_ref()
}

/// A figure's picture (its whole size at `scale`) cut at its parts' seams:
/// each part's picture, a sprite's 32 by 32 at `scale` from its place, by
/// its name, in order, a name once (the first); then the parts of the
/// poses drawn as it flipped, cut from it flipped left to right.
#[cfg(test)]
pub(crate) fn cut_figure(
    pic: &Rgba,
    scale: u32,
    parts: &[crate::theme_board_kit::FigurePart],
    mirrored: &[crate::theme_board_kit::FigurePart],
) -> Vec<(String, Rgba)> {
    cut_figure_past(pic, scale, 0, parts, mirrored)
        .into_iter()
        .map(|p| (p.name, p.core))
        .collect()
}

/// How far past its sprite's box a part's picture takes the figure's
/// pixels no part's box holds, game pixels, above or below it (row
/// fit-keeps-pixels-past-sprite-boxes): a round head painted a pixel or
/// two over a head sprite the original draws flat at its top.
pub(crate) const PAST: u32 = 4;

/// One part of a figure as [`cut_figure_past`] cuts it: its sprite's box
/// of the picture (`core`), and the figure's pixels in no part's box it
/// takes (`loose`: picture pixels from the box's top left, each a colour).
pub(crate) struct FigurePiece {
    pub name: String,
    pub core: Rgba,
    pub loose: Vec<(i64, i64, [u8; 4])>,
}

/// [`cut_figure`] of a picture with `above` game pixels of room over the
/// figure ([`place`]), keeping the figure's pixels that no part's box
/// holds: each goes with the part whose box is nearest it straight above
/// or below, in the box's columns, up to [`PAST`] game pixels away. A
/// pixel beside every box is still left out: a part drawn flipped would
/// take it to the wrong side.
pub(crate) fn cut_figure_past(
    pic: &Rgba,
    scale: u32,
    above: u32,
    parts: &[crate::theme_board_kit::FigurePart],
    mirrored: &[crate::theme_board_kit::FigurePart],
) -> Vec<FigurePiece> {
    let [sw, sh] = gp_look::board::SPRITE_SIZE.map(|v| v * scale);
    let mut flipped = Rgba::new(pic.width, pic.height);
    for y in 0..pic.height {
        for x in 0..pic.width {
            flipped.set(pic.width - 1 - x, y, pic.get(x, y));
        }
    }
    let reach = i64::from(PAST * scale);
    let mut out: Vec<FigurePiece> = Vec::new();
    for (from, list) in [(pic, parts), (&flipped, mirrored)] {
        // Each part's box, picture pixels: x0, y0.
        let boxes: Vec<(i64, i64)> = list
            .iter()
            .map(|p| {
                (
                    i64::from(p.at[0] * scale),
                    i64::from((p.at[1] + above) * scale),
                )
            })
            .collect();
        let (w, h) = (i64::from(sw), i64::from(sh));
        let in_box =
            |x: i64, y: i64, (bx, by): (i64, i64)| x >= bx && x < bx + w && y >= by && y < by + h;
        // The part each loose pixel goes with, by its index in `list`.
        let mut loose: Vec<Vec<(i64, i64, [u8; 4])>> = vec![Vec::new(); list.len()];
        for y in 0..from.height {
            for x in 0..from.width {
                let c = from.get(x, y);
                let (x, y) = (i64::from(x), i64::from(y));
                if c[3] < 128 || boxes.iter().any(|b| in_box(x, y, *b)) {
                    continue;
                }
                let near = boxes
                    .iter()
                    .enumerate()
                    .filter(|(_, (bx, _))| x >= *bx && x < bx + w)
                    .map(|(i, (_, by))| {
                        let d = if y < *by { by - y } else { y - (by + h) + 1 };
                        (d, i)
                    })
                    .filter(|(d, _)| *d <= reach)
                    .min();
                if let Some((_, i)) = near {
                    let (bx, by) = boxes[i];
                    loose[i].push((x - bx, y - by, c));
                }
            }
        }
        // A picture that is a part drawn flipped and a part drawn as it is
        // (a symmetric face: one sprite and the same flipped beside it) is
        // cut from the part drawn as it is (row figure-part-drawn-mirrored).
        let mut order: Vec<usize> = (0..list.len()).collect();
        order.sort_by_key(|&i| list[i].flip);
        for i in order {
            let p = &list[i];
            if out.iter().any(|q| q.name == p.picture) {
                continue;
            }
            let (x0, y0) = (boxes[i].0 as u32, boxes[i].1 as u32);
            let mut piece = Rgba::new(sw, sh);
            for y in 0..sh {
                for x in 0..sw {
                    if x0 + x < from.width && y0 + y < from.height {
                        // A part the board draws flipped is cut back flipped.
                        let tx = if p.flip { sw - 1 - x } else { x };
                        piece.set(tx, y, from.get(x0 + x, y0 + y));
                    }
                }
            }
            let mut loose = std::mem::take(&mut loose[i]);
            if p.flip {
                for l in &mut loose {
                    l.0 = i64::from(sw) - 1 - l.0;
                }
            }
            out.push(FigurePiece {
                name: p.picture.clone(),
                core: piece,
                loose,
            });
        }
    }
    out
}

/// A part's fitted picture (`core`, its sprite's box at `scale`) with the
/// loose pixels it takes ([`cut_figure_past`]): the picture grown by whole
/// game pixels over and under the box to hold them, and how many game
/// pixels it grew over and under. A loose pixel never lands in the box or
/// beside it; one that would is left out.
pub(crate) fn grow_part(
    core: &Rgba,
    loose: &[(i64, i64, [u8; 4])],
    scale: u32,
) -> (Rgba, u32, u32) {
    let (w, h) = (i64::from(core.width), i64::from(core.height));
    let at: Vec<(i64, i64, [u8; 4])> = loose
        .iter()
        .copied()
        .filter(|&(x, y, _)| x >= 0 && x < w && !(0..h).contains(&y))
        .collect();
    let s = scale.max(1);
    let past = |d: i64| u32::try_from(d.max(0)).unwrap_or(0);
    let top = past(at.iter().map(|&(_, y, _)| -y).max().unwrap_or(0));
    let bottom = past(at.iter().map(|&(_, y, _)| y - h + 1).max().unwrap_or(0));
    // Whole game pixels.
    let (top, bottom) = (top.div_ceil(s), bottom.div_ceil(s));
    let mut out = Rgba::new(core.width, core.height + (top + bottom) * s);
    let oy = top * s;
    for y in 0..core.height {
        for x in 0..core.width {
            out.set(x, y + oy, core.get(x, y));
        }
    }
    for (x, y, c) in at {
        out.set(x as u32, (y + i64::from(oy)) as u32, c);
    }
    (out, top, bottom)
}

/// The mean of a square of a picture `step` pixels wide from (x0, y0),
/// each source pixel weighted by the area of it the square covers: solid
/// when half the square is figure, colored by the figure's pixels only.
pub(crate) fn footprint(src: &Rgba, x0: f64, y0: f64, step: f64) -> Option<[u8; 4]> {
    let (x1, y1) = (x0 + step, y0 + step);
    if x1 <= 0.0 || y1 <= 0.0 || x0 >= f64::from(src.width) || y0 >= f64::from(src.height) {
        return None;
    }
    let (mut sum, mut cover, mut area) = ([0f64; 3], 0f64, 0f64);
    let ys = y0.floor().max(0.0) as u32..(y1.ceil() as u32).min(src.height);
    for sy in ys {
        let hy = (y1.min(f64::from(sy + 1)) - y0.max(f64::from(sy))).max(0.0);
        let xs = x0.floor().max(0.0) as u32..(x1.ceil() as u32).min(src.width);
        for sx in xs {
            let wx = (x1.min(f64::from(sx + 1)) - x0.max(f64::from(sx))).max(0.0);
            let a = wx * hy;
            area += a;
            let p = src.get(sx, sy);
            if p[3] >= 128 {
                cover += a;
                for c in 0..3 {
                    sum[c] += a * f64::from(p[c]);
                }
            }
        }
    }
    let full = step * step;
    if area <= 0.0 || cover * 2.0 < full {
        return None;
    }
    Some([
        (sum[0] / cover).round() as u8,
        (sum[1] / cover).round() as u8,
        (sum[2] / cover).round() as u8,
        255,
    ])
}

/// The main colour of a square of a picture `step` pixels wide from (x0,
/// y0): solid when half the square is figure, as [`footprint`], and
/// coloured by the figure's colour that covers most of it (colours in the
/// same step of 8 on every channel counted as one, their mean), so a
/// picture drawn on the theme's pixel grid comes back pixel for pixel, its
/// edges' neighbours not blended in (enhance-pixel-grid).
pub(crate) fn main_colour(src: &Rgba, x0: f64, y0: f64, step: f64) -> Option<[u8; 4]> {
    let (x1, y1) = (x0 + step, y0 + step);
    if x1 <= 0.0 || y1 <= 0.0 || x0 >= f64::from(src.width) || y0 >= f64::from(src.height) {
        return None;
    }
    let mut bins: BTreeMap<[u8; 3], (f64, [f64; 3])> = BTreeMap::new();
    let (mut cover, mut area) = (0f64, 0f64);
    let ys = y0.floor().max(0.0) as u32..(y1.ceil() as u32).min(src.height);
    for sy in ys {
        let hy = (y1.min(f64::from(sy + 1)) - y0.max(f64::from(sy))).max(0.0);
        let xs = x0.floor().max(0.0) as u32..(x1.ceil() as u32).min(src.width);
        for sx in xs {
            let wx = (x1.min(f64::from(sx + 1)) - x0.max(f64::from(sx))).max(0.0);
            let a = wx * hy;
            area += a;
            let p = src.get(sx, sy);
            if p[3] >= 128 && a > 0.0 {
                cover += a;
                let b = bins.entry([p[0] >> 3, p[1] >> 3, p[2] >> 3]).or_default();
                b.0 += a;
                for (s, v) in b.1.iter_mut().zip(p) {
                    *s += a * f64::from(v);
                }
            }
        }
    }
    if area <= 0.0 || cover * 2.0 < step * step {
        return None;
    }
    let (w, sum) = bins.values().max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some([
        (sum[0] / w).round() as u8,
        (sum[1] / w).round() as u8,
        (sum[2] / w).round() as u8,
        255,
    ])
}

/// Why a slot drawn as one picture is fitted as none, and the lines that
/// build it: a board's screen from the theme's pieces on its own cells
/// (`#+ room SCREEN`), which `gp theme look check` asks for; a stage, a
/// score display or a title from its own lines.
fn built_not_drawn(m: &gp_model::Model, slot: &ArtSlot) -> String {
    if slot.kind == crate::theme_board_kit::SCREEN {
        let name = crate::theme_board_kit::picture(m, slot, "base").unwrap_or_default();
        format!(
            "a board screen: build it from your pieces on its own cells with `#+ room {name}`, its `#+ room_cells` classes and the pieces they lay, never as one picture"
        )
    } else {
        "a stage or a screen of tiles: build it with `stage` lines".to_owned()
    }
}

/// A game picture's entry in the local part, by its name; a picture in
/// one colour bank (`NAME@BANK`) with none takes its code's, whose body
/// and outline are the same in every bank.
fn by_name<'a, T>(map: &'a BTreeMap<String, T>, name: &str) -> Option<&'a T> {
    map.get(name)
        .or_else(|| gp_look::board::split_banked(name).and_then(|(base, _)| map.get(base)))
}

/// Why a fit leaves game picture `out_name` (the name it would write,
/// banked) as the theme draws it, or None when it fits it: art.txt draws
/// it from a file of the theme's own, not the fit's `fit_file` (placed by
/// hand, or a script's picture, row
/// theme-fit-only-redraws-hand-placed-picture), or from `fit_file` with no
/// `cell` line of made-from.txt naming it (a script's recolour or cut
/// written under the fit's name, `placed`) in a fit of every pose
/// (`whole_fit`, no --only). A fit with --only, as APPROVE and `gp theme
/// refit` run it, fits the latter: an approval is the owner's word on the
/// pose's pictures and wins over a recolour (GitHub issue 239).
fn kept_as_own(
    rules: &gp_present::art::ArtRules,
    out_name: &str,
    fit_file: &str,
    whole_fit: bool,
    fitted_before: &BTreeSet<String>,
    cell: &str,
) -> Option<String> {
    let own = rules.pics.iter().find(|p| {
        p.build == out_name
            && (p.art.art != fit_file || (whole_fit && !fitted_before.contains(out_name)))
    })?;
    Some(if own.art.art == fit_file {
        format!(
            "art.txt draws it from {fit_file}, which no `cell` line of made-from.txt names (placed by hand or by a script): a fit with no --only keeps it; `--only {cell}` fits it"
        )
    } else {
        format!(
            "art.txt draws it from {}, a file of the theme's own, not the fit's {fit_file}, so the approved picture changes nothing the game draws there",
            own.art.art
        )
    })
}

/// A file name for a game picture's art: its name without `.png`, kept to
/// letters, digits, `-` and `_` (the fit writes a banked picture's `@` as
/// `-bank`: `sprite-cab-4d@2` is `art/sprite-cab-4d-bank2.png`).
pub fn art_file(name: &str) -> String {
    let stem = name.strip_suffix(".png").unwrap_or(name);
    let s: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("art/{s}.png")
}

/// `$GP_HOME/...` for a path under the home, so the record names no one's
/// folders; the path as it is otherwise.
fn home_form(p: &Path, home: &Path) -> String {
    match p.strip_prefix(home) {
        Ok(rest) => format!("$GP_HOME/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

/// A `sheets` line's path, with `$GP_HOME` put back.
pub(crate) fn sheets_path(s: &str, home: &Path) -> PathBuf {
    match s.strip_prefix("$GP_HOME/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(s),
    }
}

/// A cell's game pictures with each one's frame index in its slot: the
/// cell's own list (`gp theme sheet` writes it), else the board's names,
/// else the game's pictures from its build.
#[allow(clippy::too_many_arguments)]
fn cell_pictures(
    m: &gp_model::Model,
    slot: &ArtSlot,
    c: &SheetCell,
    built: &mut Option<Result<crate::theme_look::GamePictures, String>>,
    game_dir: &Path,
    kit: &Kit,
    rom: Option<&Path>,
    paths: &Paths,
) -> Result<Vec<(String, usize)>, String> {
    let mut out = Vec::new();
    for (i, &f) in c.frames.iter().enumerate() {
        let f = f as usize;
        if let Some(list) = c.pictures.get(i).filter(|l| !l.is_empty()) {
            out.extend(list.iter().map(|p| (p.clone(), f)));
            continue;
        }
        if crate::theme_board_kit::is_board(slot) {
            if let Some(p) = slot
                .frame_names
                .get(f)
                .and_then(|n| crate::theme_board_kit::picture(m, slot, n))
            {
                out.push((p, f));
            }
            continue;
        }
        let g = built
            .get_or_insert_with(|| crate::theme_look::game_pictures(game_dir, kit, rom, paths));
        let g = g.as_ref().map_err(Clone::clone)?;
        if let Some(list) = g.frames.get(&slot.id).and_then(|v| v.get(f)) {
            out.extend(list.iter().map(|p| (p.clone(), f)));
        }
    }
    Ok(out)
}

/// The original's body of a game picture in its frame, game pixels.
fn body_of(local: Option<&Local>, slot: &ArtSlot, name: &str, frame: usize) -> Option<Body> {
    let l = local?;
    if let Some(b) = by_name(&l.board_bodies, name) {
        return Some(*b);
    }
    l.bodies.get(&slot.id)?.get(frame).copied().flatten()
}

/// Each game picture two or more figure poses draw as a part, with those
/// poses in the sheets' order: the first is its owner, the only pose whose
/// fit writes it (row shared-picture-has-one-pose: a pour picture shared by
/// five poses was the last approved pose's). The pose editor shows it.
pub fn picture_owners(cells: &[&crate::theme_sheet::SheetCell]) -> BTreeMap<String, Vec<String>> {
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in cells {
        for p in &c.parts {
            let v = by.entry(p.picture.clone()).or_default();
            if !v.contains(&c.cell) {
                v.push(c.cell.clone());
            }
        }
    }
    by.retain(|_, v| v.len() > 1);
    by
}

/// A cast member: its slot and its place in the slot's `cast`.
pub(crate) type Member = Option<(String, usize)>;

/// A figure a cell draws: the cell's slot and its cast member there.
pub(crate) type FigureKey = (String, Member);

/// What a figure part is keyed by among the figures: a board sprite's
/// code (`sprite-ENTITY-CODE[@BANK]`'s CODE, the same picture whichever
/// entity the board draws it as), any other picture by its name.
pub(crate) fn part_key(picture: &str) -> &str {
    let body = picture.split_once('@').map_or(picture, |(b, _)| b);
    match body.strip_prefix("sprite-") {
        Some(rest) => rest.rsplit_once('-').map_or(body, |(_, code)| code),
        None => body,
    }
}

/// The figure parts several figures draw (a hand every guest draws beside
/// his own body; a mug's half one drinker's slot draws and another's):
/// by the part's key ([`part_key`], so the same sprite code under two
/// entities' names is one part), by the figure of the cells listing it
/// (the cell's slot and `member`, the kit's cast member its pose words are
/// of), the figure's other parts in those cells, less any part shared too.
/// Those are the pictures a `#+ with` line names, so the part's picture one
/// figure's cell gives holds only in that figure, and every other figure
/// keeps its own (rows pic-for-a-shared-part-by-its-figure and
/// drinkers-share-the-mug-half-picture). A part of one figure's cells
/// alone isn't listed.
pub(crate) fn shared_parts(
    cells: &[&SheetCell],
    member: &dyn Fn(&SheetCell) -> Member,
) -> BTreeMap<String, BTreeMap<FigureKey, BTreeSet<String>>> {
    let mut by: BTreeMap<String, BTreeMap<FigureKey, BTreeSet<String>>> = BTreeMap::new();
    for c in cells {
        let m = (c.slot.clone(), member(c));
        for p in &c.parts {
            let key = part_key(&p.picture);
            let beside = by
                .entry(key.to_owned())
                .or_default()
                .entry(m.clone())
                .or_default();
            beside.extend(
                c.parts
                    .iter()
                    .filter(|o| part_key(&o.picture) != key)
                    .map(|o| o.picture.clone()),
            );
        }
    }
    by.retain(|_, m| m.len() > 1);
    let shared: BTreeSet<String> = by.keys().cloned().collect();
    for m in by.values_mut() {
        for beside in m.values_mut() {
            beside.retain(|n| !shared.contains(part_key(n)));
        }
    }
    by
}

/// The pictures a `#+ with` line holds `c`'s picture of `part` to when
/// another pose, `owner_cell`, owns that part: `c`'s other parts that the
/// owner's cell doesn't list (by [`part_key`]), so the line holds where
/// `c`'s figure is drawn and never where the owner's is. None when `c`
/// has no such part, and then the owner's picture is drawn for `c` too.
/// It is by the two cells alone: guests of one slot with no cast member
/// are one figure to [`shared_parts`], whose set for them is every
/// guest's parts.
pub(crate) fn held_beside(
    c: &SheetCell,
    owner_cell: &str,
    cells: &[&SheetCell],
    part: &str,
) -> Vec<String> {
    let Some(o) = cells.iter().find(|x| x.cell == owner_cell) else {
        return Vec::new();
    };
    let theirs: BTreeSet<&str> = o.parts.iter().map(|p| part_key(&p.picture)).collect();
    let mut out: Vec<String> = c
        .parts
        .iter()
        .filter(|p| {
            part_key(&p.picture) != part_key(part) && !theirs.contains(part_key(&p.picture))
        })
        .map(|p| p.picture.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Where a fitted part's picture goes for another entity whose frames show
/// its code ([`copy_for`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CopyTo {
    /// Under the other entity's name, held to the figure by `#+ with`
    /// these pictures when it has any.
    Name(String, Vec<String>),
    /// Beside another figure's own picture of that name: a `#+ with` line
    /// of this figure's pictures, so each figure draws its own.
    Beside(String, Vec<String>),
    /// Not copied: the figure isn't drawn there, or another figure's
    /// cell fits that name and this part holds to no figure.
    Not,
}

/// Where the picture of a part fitted from `from`'s cell goes for another
/// entity's name of its code, `to` (banked as the part is) and `plain` (its
/// board name): `with`, the pictures the part's `#+ with` line names (none
/// for a part of one figure); `to_slot`'s name of a code its frames show
/// (`in_slot`); `owners`, by plain picture name, the figures whose cells
/// list it; `named`, whether the theme's rules draw a name. A name another
/// figure's cell fits is that figure's: this part's picture goes beside it
/// under the name that figure's line has, held by this figure's pictures,
/// and with none it isn't copied (row drinkers-share-the-mug-half-picture:
/// approving the cowboy's drink put his mug's half under the bartender's
/// name, beside every drinker of that bank). Elsewhere a held part's copy
/// names this figure's pictures and their copies in that entity, and isn't
/// made where that entity shows none of them. The fit itself still makes
/// such a copy again where an earlier fit placed it, and where no copy is
/// made a plain line the theme has for the name stays (GitHub issue 105).
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_for(
    to: &str,
    plain: &str,
    from: &FigureKey,
    with: &[String],
    owners: &BTreeMap<String, BTreeSet<FigureKey>>,
    in_slot: &dyn Fn(&str) -> Option<String>,
    named: &dyn Fn(&str) -> bool,
) -> CopyTo {
    let others = owners
        .get(plain)
        .is_some_and(|f| f.iter().any(|k| k != from));
    if others {
        if with.is_empty() {
            return CopyTo::Not;
        }
        // The other figure's line's name: the banked one where the theme
        // draws it (it would hide a plain one in that bank), else plain.
        let name = if named(to) { to } else { plain };
        return CopyTo::Beside(name.to_owned(), with.to_vec());
    }
    if with.is_empty() {
        return CopyTo::Name(to.to_owned(), Vec::new());
    }
    let bank = to.split_once('@').map(|(_, b)| b);
    let mapped: Vec<String> = with
        .iter()
        .filter_map(|w| in_slot(part_key(w)))
        .map(|n| match bank {
            Some(b) => format!("{n}@{b}"),
            None => n,
        })
        .filter(|n| !with.contains(n))
        .collect();
    if mapped.is_empty() {
        return CopyTo::Not;
    }
    CopyTo::Name(to.to_owned(), with.iter().cloned().chain(mapped).collect())
}

/// A fitted part's copy beside another figure's own picture of its name
/// ([`CopyTo::Beside`]): the name, the pictures its `#+ with` line names,
/// its size and offset and its art file.
pub(crate) type BesideLine = (String, Vec<String>, ([u32; 2], [i64; 2]), String);

/// The theme's rules after a fit: `old`'s lines with each drawn picture's
/// `pic` line written again in its place, its `#+ recolor` lines left out
/// (but the plain `pic` line of a picture written held to its figure, which
/// stays as what draws where the figure isn't) and the scale set. A drawn
/// picture (`drawn`, its size and offset; `files`, its art) is written
/// under its own name: a picture in one colour bank under its banked name
/// (`sprite-ENTITY-CODE@BANK`), so its code's picture in the other banks
/// keeps its lines (row board-picture-by-colour-bank). A part several cast
/// members share (`with_of`, the pictures of its own member's figure) gets
/// its `#+ with` line, in place of any an earlier fit wrote for the same
/// figure; each copy `beside` another figure's picture gets one of its own.
///
/// A line is written again where the line it replaces was, so a fit of one
/// pose changes that pose's lines and moves no other (GitHub issue 238: a
/// refit moved every `pic` line to the end, away from its `#+ when` and
/// hand-placed neighbours, and added the `# Fitted by` note again each
/// time). Only a picture no line drew before goes at the end, under the
/// note, which is written once at most.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn fitted_rules(
    old: &str,
    has_scale: bool,
    scale: u32,
    drawn: &BTreeMap<String, ([u32; 2], [i64; 2])>,
    files: &BTreeMap<String, String>,
    with_of: &BTreeMap<String, Vec<String>>,
    beside: &[BesideLine],
    from_cells: bool,
) -> Result<String> {
    // A drawn picture's lines: its `pic` line (under its `#+ with` line
    // when shared) and, for a banked part, what the theme lays over the
    // plain one (its own mug on a hand): the plain name's `also` lines, by
    // this name. One the old rules keep as it is is not written twice.
    let lines_of = |name: &str, text: &str| -> String {
        let (size, offset) = drawn[name];
        let with = with_of
            .get(name)
            .map_or_else(String::new, |w| format!("#+ with {} ", w.join(" ")));
        let mut out = format!(
            "{with}pic {name} {} {} {} {} {}\n",
            files[name], size[0], size[1], offset[0], offset[1]
        );
        if let Some((plain, _)) = name.split_once('@') {
            for l in old.lines() {
                let t = l.trim_start();
                if let Some(rest) = t.strip_prefix("also ")
                    && let Some((b, more)) = rest.split_once(char::is_whitespace)
                    && b == plain
                {
                    let line = format!("{with}also {name} {more}");
                    let kept = with.is_empty() && old.lines().any(|o| o.trim() == line);
                    if !kept && !text.contains(&line) && !out.contains(&line) {
                        out.push_str(&line);
                        out.push('\n');
                    }
                }
            }
        }
        out
    };
    let beside_line = |(name, held, (size, offset), f): &BesideLine| {
        format!(
            "#+ with {} pic {name} {f} {} {} {} {}\n",
            held.join(" "),
            size[0],
            size[1],
            offset[0],
            offset[1]
        )
    };
    let mut done: BTreeSet<&str> = BTreeSet::new();
    let mut done_beside: BTreeSet<usize> = BTreeSet::new();
    let mut text = String::new();
    let mut wrote_scale = false;
    for l in old.lines() {
        let t = l.trim_start();
        if let Some(rest) = t.strip_prefix("pic ") {
            let mut w = rest.split_whitespace();
            if let Some(b) = w.next()
                && let Some((b, (size, offset))) = drawn.get_key_value(b)
            {
                // A picture written below held to its figure (`#+ with`)
                // draws only where that figure is: the plain line the theme
                // has for its name is what draws everywhere else, and stays
                // (GitHub issue 105: without it the game drew the original's
                // sprite there). One naming the file this fit writes takes
                // this fit's size and offset with the picture.
                if with_of.contains_key(b) {
                    if w.next() == Some(files[b].as_str()) {
                        let _ = writeln!(
                            text,
                            "pic {b} {} {} {} {} {}",
                            files[b], size[0], size[1], offset[0], offset[1]
                        );
                    } else {
                        let _ = writeln!(text, "{l}");
                    }
                } else if done.insert(b.as_str()) {
                    let more = lines_of(b, &text);
                    text.push_str(&more);
                }
                continue;
            }
        }
        // A shared part's `#+ with` lines an earlier fit wrote for the same
        // figure (naming one of the pictures it names now): written again
        // here for a part fitted now. Another figure's line for the name
        // stays (row drinkers-share-the-mug-half-picture).
        if let Some(rest) = t.strip_prefix("#+ with ") {
            let w: Vec<&str> = rest.split_whitespace().collect();
            let rule = w.iter().position(|x| matches!(*x, "pic" | "also"));
            let k = rule.unwrap_or(0);
            let same = |b: &str, now: &[String]| {
                w.get(k + 1).is_some_and(|n| *n == b)
                    && w[..k].iter().any(|p| now.iter().any(|x| x.as_str() == *p))
            };
            // Only the part's own `pic` line and the `also` lines this fit
            // writes again: another `also` line of the same part (a guest's
            // beer in the glass, by hand) stays (owner 2026-12-04: a fit of
            // one guest took another's beer lines off).
            // An `also` line this fit copies from the plain name's (the
            // theme's glass, below) is its own too.
            let copied = |b: &str| {
                w.get(k) == Some(&"also")
                    && b.split_once('@').is_some_and(|(plain, _)| {
                        let more = w[k + 2..].join(" ");
                        old.lines().any(|o| {
                            o.trim_start()
                                .strip_prefix("also ")
                                .and_then(|r| r.split_once(char::is_whitespace))
                                .is_some_and(|(n, m)| {
                                    n == plain
                                        && m.split_whitespace().collect::<Vec<_>>().join(" ")
                                            == more
                                })
                        })
                    })
            };
            let pic = w.get(k) == Some(&"pic");
            if rule.is_some() {
                if let Some((b, _)) = with_of
                    .iter()
                    .find(|(b, now)| same(b, now) && (pic || copied(b)))
                {
                    if pic && done.insert(b.as_str()) {
                        let more = lines_of(b, &text);
                        text.push_str(&more);
                    }
                    continue;
                }
                if let Some(i) = beside.iter().position(|(b, now, _, _)| same(b, now) && pic) {
                    if done_beside.insert(i) {
                        text.push_str(&beside_line(&beside[i]));
                    }
                    continue;
                }
            }
        }
        // A recolored sprite is drawn as the board draws it, so the page
        // would show the original in place of our picture: its recolor
        // lines go (our picture already holds the same cut, theme_cut),
        // each kept as a note the next fit reads its cut from again (row
        // fit-keeps-cut-rules: a refit lost the glass and tap cuts).
        // A picture this fit writes only under `#+ with` lines draws only
        // beside those figures: everywhere else the board's sprite is still
        // drawn, so its recolor stays a line (a bank's clear-all on the
        // guests' glass: as a note, every other guest of the bank showed the
        // board's glass, owner 2026-12-04).
        if let Some(rest) = t.strip_prefix("#+ recolor ")
            && rest
                .split_whitespace()
                .next()
                .is_some_and(|b| drawn.contains_key(b) && !with_of.contains_key(b))
        {
            let note = format!("{FIT_CUT}recolor {}", rest.trim_end());
            if !old.lines().any(|o| o.trim() == note) && !text.lines().any(|o| o == note) {
                let _ = writeln!(text, "{note}");
            }
            continue;
        }
        if t.starts_with("scale ") {
            let _ = writeln!(text, "scale {scale}");
            wrote_scale = true;
            continue;
        }
        let _ = writeln!(text, "{l}");
        if t == "gp-art 1" && !has_scale {
            let _ = writeln!(text, "scale {scale}");
            wrote_scale = true;
        }
    }
    if !wrote_scale {
        bail!("it doesn't start with `gp-art 1`");
    }
    // The pictures no line drew before, at the end under the note.
    let mut rest = String::new();
    for name in drawn.keys() {
        if !done.contains(name.as_str()) {
            let more = lines_of(name, &format!("{text}{rest}"));
            rest.push_str(&more);
        }
    }
    for (i, b) in beside.iter().enumerate() {
        if !done_beside.contains(&i) {
            rest.push_str(&beside_line(b));
        }
    }
    if !rest.is_empty() {
        let note = format!(
            "# Fitted by `gp theme fit --large` from {}: one line per game picture, placed by the original's body.",
            if from_cells {
                "the sheets' cells"
            } else {
                "the sheets"
            }
        );
        if !old.lines().any(|l| l.trim_end() == note) {
            let _ = write!(text, "\n{note}\n");
        }
        text.push_str(&rest);
    }
    gp_present::art::ArtRules::read(&text)
        .map_err(|e| anyhow::anyhow!("the rules fit wrote don't read: {e}"))?;
    Ok(text)
}

/// How many of a fit's pictures not written its report lists by name.
const NOT_WRITTEN_SHOWN: usize = 20;

/// `gp theme fit GAME --sheets DIR -o THEME --large`.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) fn fit_large(
    game: &Path,
    sheets: &Path,
    out: &Path,
    scale_arg: Option<u32>,
    rom: Option<&Path>,
    by: FitBy,
    bank: Option<u8>,
    only: &[String],
    colors_from: Option<&Path>,
    character: Option<&str>,
    letters: Option<Letters>,
    paths: &Paths,
) -> Result<Outcome> {
    // Fits into one theme run one at a time: each reads art.txt and
    // made-from.txt, adds its cells and writes them back, so two at once
    // (two agents' characters, approvals in the editor beside a fit) lost
    // one's lines (2026-12-04: four approved poses of the second room in
    // no line of the theme). One lock file a theme, beside its folder, held
    // to the fit's end.
    let _lock = lock_theme(out)?;
    fit_large_locked(
        game,
        sheets,
        out,
        scale_arg,
        rom,
        by,
        bank,
        only,
        colors_from,
        character,
        letters,
        paths,
    )
}

/// The lock [`fit_large`] holds on the theme `out`: `.NAME.fit.lock` in
/// its parent folder, so the theme's own folder gains no file.
fn lock_theme(out: &Path) -> Result<fs::File> {
    let name = out
        .file_name()
        .map_or_else(|| "theme".into(), |n| n.to_string_lossy().into_owned());
    let dir = out
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(format!(".{name}.fit.lock"));
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    f.lock()
        .with_context(|| format!("locking {}", path.display()))?;
    Ok(f)
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn fit_large_locked(
    game: &Path,
    sheets: &Path,
    out: &Path,
    scale_arg: Option<u32>,
    rom: Option<&Path>,
    by: FitBy,
    bank: Option<u8>,
    only: &[String],
    colors_from: Option<&Path>,
    character: Option<&str>,
    letters: Option<Letters>,
    paths: &Paths,
) -> Result<Outcome> {
    if let Some(b) = bank.filter(|b| *b > 3) {
        bail!(
            "--bank {b}: a colour bank is 0 to 3, the low two bits of the sprite's flags (names.toml's flags)"
        );
    }
    // The reference's figure: its solid pixels' box, for each part's
    // region of it.
    let colors_ref: Option<(Rgba, [u32; 4])> = match colors_from {
        Some(f) => {
            let img = clear_background(
                &Rgba::load(f).map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))?,
            );
            let b = solid_box(&img)
                .ok_or_else(|| anyhow::anyhow!("{}: no figure in it", f.display()))?;
            Some((img, b))
        }
        None => None,
    };
    let tdir = crate::theme_kit::template_dir(game)?;
    // A board sprite's name in --bank's colour bank; other names as given.
    // A frame of the kit already in one colour bank (`NAME@BANK`) keeps it.
    let banked = |n: &str| match bank {
        Some(b) if n.starts_with("sprite-") && gp_look::board::split_banked(n).is_none() => {
            format!("{n}@{b}")
        }
        _ => n.to_owned(),
    };
    let mut pens_of: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::new();
    let mut board_art: Option<gp_look::board::BoardArt> = None;
    let (m, _) = crate::theme::read_model(&tdir)?;
    let (id, _, _) = crate::theme_kit::manifest(&tdir);
    let ldir = crate::theme_kit::local_dir(paths, &id);
    let local: Option<Local> = fs::read_to_string(ldir.join("local.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let board = gp_look::board::names_board(&m);
    if board && local.as_ref().is_none_or(|l| l.board_bodies.is_empty()) {
        bail!(
            "no local kit with the original's bodies in {}: run `gp theme look sheet --game {}`, then `gp theme kit {}`, so each picture is placed where the original's stands",
            ldir.display(),
            tdir.display(),
            tdir.display()
        );
    }
    let (kit, problems) = crate::theme_kit::kit_with_local(&m, &id, &tdir, local.as_ref())?;
    if !problems.is_empty() {
        bail!(
            "the words file doesn't fit the kit:\n  {}",
            problems.join("\n  ")
        );
    }
    // --character: only that cast member's cells, in its colour bank
    // (row bank-from-the-character).
    let chosen = character
        .map(|name| {
            crate::theme_board_kit::CharacterFit::find(&m, &kit, local.as_ref(), name, bank)
        })
        .transpose()?;
    // A board sprite's name in the character's colour bank (--bank already
    // in it); a name already banked, and every name without a character,
    // as above.
    let chosen_bank = chosen.as_ref().map(|c| c.bank);
    let banked = |n: &str| match chosen_bank {
        Some(b) if n.starts_with("sprite-") && !n.contains('@') => format!("{n}@{b}"),
        _ => banked(n),
    };
    let mut others = 0usize;
    let manifest = Manifest::load(sheets)?;
    let theme = out.join("theme");
    let look = theme.join(gp_present::looks::LOOK_FILE);
    if !look.is_file() {
        bail!(
            "{} has no theme/look.txt: start the theme with `gp theme look new {} --game {} --name NS/NAME --title \"...\"`, then fit into it",
            out.display(),
            out.display(),
            tdir.display()
        );
    }
    let art_path = theme.join("art.txt");
    let old = fs::read_to_string(&art_path).unwrap_or_else(|_| "gp-art 1\n".into());
    let rules = fit_rules(&old).map_err(|e| anyhow::anyhow!("{}: {e}", art_path.display()))?;
    let has_scale = old.lines().any(|l| l.trim_start().starts_with("scale "));
    let scale = scale_arg
        .or_else(|| has_scale.then_some(rules.scale))
        .unwrap_or(if kit.screen[0] >= 512 { 2 } else { 6 })
        .max(1);

    // The pictures an earlier fit made from a cell (made-from.txt's `cell`
    // lines): fitted again, not kept as the theme's own (owner 2026-11-29:
    // a refit over its own output silently changed nothing).
    let fitted_before: std::collections::BTreeSet<String> =
        crate::theme_build::side_text(&theme, MADE_FROM)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with("cell "))
            .flat_map(|l| {
                l.split_whitespace()
                    .skip(3)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect();
    // The names an earlier fit copied a part to under no figure's hold
    // (made-from.txt's `placed NAME...` lines, less a `placed NAME with ...`
    // one): a later fit of the part makes each again (GitHub issue 105).
    let placed_before: BTreeSet<String> = crate::theme_build::side_text(&theme, MADE_FROM)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("placed "))
        .flat_map(|l| {
            l.split_whitespace()
                .skip(1)
                .take_while(|w| *w != "with")
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    // A game picture several poses share (a figure's standing legs under
    // five tops) is its first pose's, in the sheets' order: only that pose's
    // fit writes it, so fitting another never changes it (owner 2026-11-29:
    // approving other poses rewrote the pour's legs). With --character,
    // among its own cells only: another character drawn with the same codes
    // is written under its own bank.
    let holds = |c: &SheetCell| chosen.as_ref().is_none_or(|ch| ch.holds(&kit, c));
    let owner: BTreeMap<String, String> = picture_owners(
        &manifest
            .sheets
            .iter()
            .flat_map(|s| &s.cells)
            .filter(|c| holds(c))
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .map(|(name, poses)| (name, poses[0].clone()))
    .collect();
    // A pose whose every picture another pose owns fits nothing, and is
    // still approved (row shared-picture-has-one-pose).
    let mut kept_shared = 0usize;
    // A pose's pictures the theme draws itself are left as they are: a pose
    // of only those fits nothing, and is still approved.
    let mut kept_own = 0usize;
    // Each picture a pose fitted now names that this fit did not write,
    // with why: the cell, the picture, the reason. Said in the report and
    // the JSON (`not_written`), so an approval or a refit that leaves a
    // picture of its pose as it was says so (GitHub issue 239).
    let mut not_written: Vec<(String, String, String)> = Vec::new();
    // A pose's fitted part the theme draws through another picture (a
    // record composes the pose's parts into one picture, and art.txt
    // hangs that on one part and draws the others as nothing): the fit's
    // own file of the part, which an earlier fit left in the theme and no
    // line of art.txt draws, is written again from this pick, by its
    // path below theme/. So a record that reads it (`theme:FILE`) is
    // named changed by `gp theme element check`, and is never built from
    // the parts of an earlier pick (GitHub issue 124).
    let mut pieces: BTreeMap<String, Rgba> = BTreeMap::new();
    let drawn_files = rules.files();
    // The record as it was: what it says of each name.
    let made_before = crate::theme_build::side_text(&theme, MADE_FROM).unwrap_or_default();
    // The cells this fit reads (--only's): an earlier record line naming
    // one of them is written again by this fit, or goes.
    let mut cells_now: BTreeSet<String> = BTreeSet::new();
    // Figures fit by scaling to the original's body box (owner 2026-11-30:
    // that suits a flat object or a sign, and cut a character's head once
    // the model left a prop out): named in the report.
    let mut scaled: Vec<String> = Vec::new();
    let member_of = |c: &SheetCell| -> Member {
        let slot = kit.art.iter().find(|a| a.id == c.slot)?;
        Some((slot.id.clone(), slot.member_of(&c.pose)?))
    };
    let all_cells: Vec<&SheetCell> = manifest.sheets.iter().flat_map(|s| &s.cells).collect();
    let shared = shared_parts(&all_cells, &member_of);
    // By a fitted picture of a part several cast members share: the
    // pictures its `#+ with` line names, the cell's member's own parts.
    let mut with_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // By a part picture fitted now: the figure of the cell it came from.
    let mut figure_of: BTreeMap<String, FigureKey> = BTreeMap::new();
    // By a part's plain picture name: the figures whose cells list it.
    let mut owners: BTreeMap<String, BTreeSet<FigureKey>> = BTreeMap::new();
    for c in manifest.sheets.iter().flat_map(|s| &s.cells) {
        for p in &c.parts {
            owners
                .entry(p.picture.clone())
                .or_default()
                .insert((c.slot.clone(), member_of(c)));
        }
    }
    let mut drawn: BTreeMap<String, Drawn> = BTreeMap::new();
    // A non-owner pose's picture of a shared part, held to its own other
    // parts ([`held_beside`]): written as a copy beside the owner's.
    let mut held_copies: Vec<(String, Vec<String>, Drawn)> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    let mut built = None;
    let mut fits = Fits::default();
    // The board's art for the frame checks' pens, read once when a board
    // sprite is fitted; None with no ROM to read it from.
    let mut checks_art: Option<Option<gp_look::board::BoardArt>> = None;
    for s in &manifest.sheets {
        let Some(img) = crate::theme_sheet::filled(sheets, s)? else {
            missing.extend(
                s.cells
                    .iter()
                    .filter(|c| holds(c))
                    .map(|c| format!("{} {}", s.id, c.cell)),
            );
            continue;
        };
        for c in &s.cells {
            if !only.is_empty() && !only.iter().any(|o| o == &c.cell) {
                continue;
            }
            if !holds(c) {
                others += 1;
                continue;
            }
            // A part of a picture (`gp theme pose part`) is fitted by no
            // fit: its pic line would draw the part as the whole picture.
            if !c.only.is_empty() {
                record.push(format!(
                    "left {} (a part of its picture: an element record builds the file the theme lays there)",
                    c.cell
                ));
                continue;
            }
            cells_now.insert(c.cell.clone());
            // A pose approved in the pose editor (its record in the run
            // folder the sheets are in, gp_mcp::pose) is locked: its
            // pictures stay as they are.
            if sheets
                .parent()
                .is_some_and(|run| gp_mcp::pose::approved(run, &c.cell))
            {
                record.push(format!("locked {} (approved pose)", c.cell));
                continue;
            }
            let reference = reference_of(sheets, &c.cell);
            // A figure's pose drawn whole: placed by its parts' bodies,
            // then cut at their seams, each picture once.
            if !c.parts.is_empty() {
                let src = cell_cleared(sheets, &c.cell, &crate::theme_sheet::crop(&img, c.rect));
                let box_at = [
                    f64::from(c.body[0]) - f64::from(c.rect[0]),
                    f64::from(c.body[1]) - f64::from(c.rect[1]),
                ];
                // A cell an enhance run pasted (its record beside it) holds
                // its figure where the original's stands, frame for frame:
                // it keeps that place. Filling the original's body box, the
                // tap and glass included, blew a figure drawn without those
                // props up past its sprites (owner 2026-11-29: the pour's
                // head and back were cut).
                let enhanced = enhanced(sheets, &c.cell);
                let body = if enhanced {
                    None
                } else {
                    crate::theme_sheet::parts_body(local.as_ref(), &c.parts)
                };
                // The cell's own pixels to a game pixel: its body box over
                // the figure's size (a tall figure's cell is drawn smaller
                // than the sheet's scale).
                let per = if enhanced && c.size[0] > 0 && c.body[2] > 0 {
                    f64::from(c.body[2]) / f64::from(c.size[0])
                } else {
                    f64::from(s.scale)
                };
                if body.is_some() {
                    scaled.push(c.cell.clone());
                }
                let Some(pic) = place(&src, box_at, per, c.size, scale, body, PAST) else {
                    missing.push(format!("{} {} (nothing drawn in it)", s.id, c.cell));
                    continue;
                };
                let mut line = format!("cell {} {}", s.id, c.cell);
                let fig_size = c.size;
                // Each picture's place: the part it is cut from, the one the
                // board draws unflipped first.
                let mut part_at: BTreeMap<String, [u32; 2]> = BTreeMap::new();
                for p in c
                    .parts
                    .iter()
                    .filter(|p| !p.flip)
                    .chain(c.parts.iter().filter(|p| p.flip))
                {
                    part_at.entry(p.picture.clone()).or_insert(p.at);
                }
                for FigurePiece {
                    name,
                    core: img,
                    loose,
                } in cut_figure_past(&pic, scale, PAST, &c.parts, &c.mirrored)
                {
                    // A part another pose owns, which this pose draws beside
                    // parts of its own the owner's cell doesn't list (Q03's
                    // e6@3 beside the e2@3 Q02 owns; Q01's e3@3 beside the
                    // hand 24@3 B01 owns): its picture of the part is held
                    // to those by a `#+ with` line of its own, so the game
                    // draws each pose's part beside that pose's other parts
                    // and not the owner's half (GitHub issue 218: Q03 was
                    // drawn as Q02's left half and its own right half).
                    let mut held: Vec<String> = match owner.get(&name) {
                        Some(o) if *o != c.cell => held_beside(c, o, &all_cells, &name)
                            .into_iter()
                            .map(|b| banked(&b))
                            .collect(),
                        _ => Vec::new(),
                    };
                    // Another line of art.txt holds the part's picture to
                    // these pictures and to others too (the owner's line,
                    // held to every guest's body): a line of this pose's
                    // would stand beside it, and which of the two the game
                    // draws is not this fit's to say. The part stays the
                    // owner's, as before, and the reason is said.
                    let held_too = (!held.is_empty())
                        .then(|| {
                            rules.with_figure.iter().find(|w| {
                                matches!(w.rule, gp_present::art::OnRule::Pic(_))
                                    && w.rule.build() == banked(&name)
                                    && w.pictures.iter().any(|p| held.contains(p))
                                    && !w.pictures.iter().all(|p| held.contains(p))
                            })
                        })
                        .flatten();
                    let held_by_other = held_too.map(|w| {
                        format!(
                            "art.txt holds {}'s picture to {} by a line that names other pictures too ({} in all), so a line of this pose's would stand beside it",
                            banked(&name),
                            held.join(" "),
                            w.pictures.len()
                        )
                    });
                    if held_by_other.is_some() {
                        held.clear();
                    }
                    if held.is_empty() && owner.get(&name).is_some_and(|o| *o != c.cell) {
                        kept_shared += 1;
                        record.push(format!(
                            "kept {name} ({}'s; {} shares it)",
                            owner[&name], c.cell
                        ));
                        not_written.push((
                            c.cell.clone(),
                            banked(&name),
                            format!(
                                "pose {} owns it (the first of the sheets' poses that show it), so only that pose's fit writes it{}",
                                owner[&name],
                                held_by_other.map(|w| format!("; {w}")).unwrap_or_default()
                            ),
                        ));
                        continue;
                    }
                    let img = match (&colors_ref, part_at.get(&name)) {
                        (Some((r, rb)), Some(at)) => {
                            let fw = f64::from(fig_size[0].max(1));
                            let fh = f64::from(fig_size[1].max(1));
                            let side = f64::from(gp_look::board::SPRITE_SIZE[0]);
                            let region = [
                                rb[0] + (f64::from(at[0]) / fw * f64::from(rb[2])) as u32,
                                rb[1] + (f64::from(at[1]) / fh * f64::from(rb[3])) as u32,
                                ((side / fw) * f64::from(rb[2])) as u32,
                                ((side / fh) * f64::from(rb[3])) as u32,
                            ];
                            match_colors(&img, r, region)
                        }
                        (Some((r, rb)), None) => match_colors(&img, r, *rb),
                        _ => img,
                    };
                    // A part the theme already draws (its own glass or
                    // hand) keeps its picture: the cell was made without it.
                    // In a bank, only a banked picture the theme draws is
                    // its own; the plain name's is the other characters'.
                    let out_name = banked(&name);
                    // A part the theme draws partly (it clears some pens and
                    // lays its own glass or tap over the rest) gets the new
                    // picture, the theme's also over it, banked or not
                    // (owner 2026-11-29: the bartender's drinking and
                    // pouring poses kept the old arm).
                    let partial = drawn_partly(&rules, &name);
                    // A picture the theme draws from a file of its own (one
                    // placed by hand, art/obj/NAME.png) stays, even when an
                    // earlier fit made it from this cell: only the fit's own
                    // file is fitted again (row
                    // theme-fit-only-redraws-hand-placed-picture). A line
                    // drawing the fit's own file that no `cell` line of
                    // made-from.txt names (a script's recolour or a cut
                    // written under the fit's file name, `placed`) stays
                    // in a whole fit, and is fitted when the cell is named
                    // with --only, as APPROVE and `gp theme refit` name the
                    // pose they fit: an approval is the owner's word on the
                    // pose's pictures and wins over a recolour (GitHub
                    // issue 239: six approved poses' pictures stayed a
                    // script's recolours, and nothing said so).
                    let fit_file = art_file(&out_name.replace('@', "-bank"));
                    let mut piece_only = false;
                    if held.is_empty()
                        && let Some(why) = kept_as_own(
                            &rules,
                            &out_name,
                            &fit_file,
                            only.is_empty(),
                            &fitted_before,
                            &c.cell,
                        )
                    {
                        if !drawn.contains_key(&out_name) {
                            kept_own += 1;
                        }
                        // The fit's own file of the part, left by an
                        // earlier fit and drawn by no line now, is still
                        // this pose's fitted part: written again below,
                        // with no line of art.txt or of the record.
                        piece_only = !drawn_files.contains(&fit_file)
                            && theme.join(&fit_file).is_file()
                            && !pieces.contains_key(&fit_file);
                        if !piece_only {
                            if !drawn.contains_key(&out_name) {
                                not_written.push((c.cell.clone(), out_name.clone(), why));
                            }
                            continue;
                        }
                    }
                    if held.is_empty() && !piece_only && drawn.contains_key(&out_name) {
                        continue;
                    }
                    if !partial
                        && rules.pics.iter().all(|p| p.build != name)
                        && rules.also.iter().any(|p| p.build == name)
                    {
                        if piece_only {
                            continue;
                        }
                        not_written.push((
                            c.cell.clone(),
                            out_name.clone(),
                            format!(
                                "art.txt has no `pic` line for {name}, only `also` lines laid over the game's own picture"
                            ),
                        ));
                        continue;
                    }
                    // A part stays where the figure put it, beside the
                    // others: with --fit outline cut to its outline, never
                    // moved.
                    let shape = local.as_ref().and_then(|l| by_name(&l.board_shapes, &name));
                    // A part written as a file only is in no report and no
                    // frame check: the theme draws another picture there.
                    let mut quiet = Fits::default();
                    let fits = if piece_only { &mut quiet } else { &mut fits };
                    let img = fits.fit(
                        by,
                        img,
                        shape,
                        &out_name,
                        (&s.id, &c.cell),
                        gp_look::board::SPRITE_SIZE,
                        scale,
                        false,
                    );
                    let pens = pens_for(&name, &mut pens_of, &mut checks_art, || {
                        crate::theme_board::board_art(&tdir, rom, paths).ok()
                    });
                    fits.check(
                        by,
                        &out_name,
                        (&s.id, &c.cell),
                        &img,
                        gp_look::board::SPRITE_SIZE,
                        scale,
                        pens.as_deref(),
                        reference.as_ref(),
                    );
                    // The theme's prop is laid over the part, so the part
                    // keeps its body under it, uncut (body-under-prop). A
                    // model's redraw is never cut ([`enhanced`]).
                    let (img, whole) = if enhanced {
                        (img.clone(), img)
                    } else if partial {
                        if board_art.is_none() {
                            board_art = Some(crate::theme_board::board_art(&tdir, rom, paths)?);
                        }
                        let pens = pens_of.entry(name.clone()).or_insert_with(|| {
                            let code = name
                                .rsplit('-')
                                .next()
                                .and_then(|c| u16::from_str_radix(c, 16).ok())?;
                            board_art.as_ref()?.sprite_pens(code)
                        });
                        let kept = keep_body(img, pens.as_deref(), scale);
                        (kept.clone(), kept)
                    } else {
                        (theme_cut(&rules, &name, img.clone(), scale, [0, 0]), img)
                    };
                    // The figure's pixels past every part's box that this
                    // part takes: its picture grown over and under its
                    // sprite to hold them (row
                    // fit-keeps-pixels-past-sprite-boxes). With --fit
                    // outline the part is the original's outline, nothing
                    // past it.
                    let loose = if by.way == FitWay::Outline {
                        Vec::new()
                    } else {
                        loose
                    };
                    let (img, top, bottom) = grow_part(&img, &loose, scale);
                    if piece_only {
                        pieces.insert(fit_file, img);
                        continue;
                    }
                    let (whole, _, _) = grow_part(&whole, &loose, scale);
                    let [sw, sh] = gp_look::board::SPRITE_SIZE;
                    if !held.is_empty() {
                        record.push(format!("placed {out_name} with {}", held.join(" ")));
                        held_copies.push((
                            out_name.clone(),
                            held,
                            Drawn {
                                img,
                                size: [sw, sh + top + bottom],
                                offset: [0, -i64::from(top)],
                                whole,
                                uncut: enhanced,
                            },
                        ));
                        continue;
                    }
                    figure_of.insert(out_name.clone(), (c.slot.clone(), member_of(c)));
                    if let Some(beside) = shared
                        .get(part_key(&name))
                        .and_then(|m| m.get(&(c.slot.clone(), member_of(c))))
                        && !beside.is_empty()
                    {
                        with_of
                            .insert(out_name.clone(), beside.iter().map(|b| banked(b)).collect());
                    }
                    drawn.insert(
                        out_name.clone(),
                        Drawn {
                            img,
                            size: [sw, sh + top + bottom],
                            offset: [0, -i64::from(top)],
                            whole,
                            uncut: enhanced,
                        },
                    );
                    let _ = write!(line, " {out_name}");
                }
                // A cell line names what it gave; one that gave nothing
                // isn't a line the look check reads.
                if line.split_whitespace().count() > 3 {
                    record.push(line);
                }
                continue;
            }
            let Some(slot) = kit.art.iter().find(|a| a.id == c.slot) else {
                missing.push(format!("{} {} (no slot {})", s.id, c.cell, c.slot));
                continue;
            };
            if slot.kind == crate::theme_board_kit::SCREEN {
                missing.push(format!(
                    "{} {} ({})",
                    s.id,
                    c.cell,
                    built_not_drawn(&m, slot)
                ));
                continue;
            }
            let names = cell_pictures(&m, slot, c, &mut built, &tdir, &kit, rom, paths)
                .map_err(|e| {
                    anyhow::anyhow!(
                        "{e}: without the game's pictures, fit can't tell which of them cell {} stands for. Put your ROM in $GP_ROM_DIR or give it with --rom",
                        c.cell
                    )
                })?;
            if names.is_empty() {
                continue;
            }
            // A letter's cell (a counter slot's: the letters, a counter's
            // digits or tile) finished as --letters says.
            let letter = letters.filter(|_| slot.kind == crate::theme_board_kit::COUNTER);
            let cut = crate::theme_sheet::crop(&img, c.rect);
            let src = match letter {
                Some(l) => l.clear(&cut),
                None => cell_cleared(sheets, &c.cell, &cut),
            };
            let box_at = [
                f64::from(c.body[0]) - f64::from(c.rect[0]),
                f64::from(c.body[1]) - f64::from(c.rect[1]),
            ];
            let size = c.size;
            let mut line = format!("cell {} {}", s.id, c.cell);
            for (name, frame) in &names {
                // A picture the theme draws from a file of its own stays,
                // as a part's does above: a ported game's theme draws its tap from
                // art/obj/tap-09.png, a script's picture that goes with
                // the pulled frames tap-06 and tap-03, and an approval of
                // AV02 (sprite-tap-09) put the fit's `pic` line in the
                // page's copy while the landed patch kept the theme's, so
                // the page drew the new tap standing and the old one
                // pulled (GitHub issue 231). The fit's own file, left by
                // an earlier fit and drawn by no line, is written again,
                // as a part's is, for a record that may read it.
                let out_name = banked(name);
                let fit_file = art_file(&out_name.replace('@', "-bank"));
                let mut piece_only = false;
                if let Some(why) = kept_as_own(
                    &rules,
                    &out_name,
                    &fit_file,
                    only.is_empty(),
                    &fitted_before,
                    &c.cell,
                ) {
                    if !drawn.contains_key(&out_name) {
                        kept_own += 1;
                    }
                    // Said either way: what the game draws there is the
                    // theme's own file, so the approval changes nothing
                    // on screen (the approve command warns of it).
                    if !drawn.contains_key(&out_name) {
                        not_written.push((c.cell.clone(), out_name.clone(), why));
                    }
                    piece_only = !drawn_files.contains(&fit_file)
                        && theme.join(&fit_file).is_file()
                        && !pieces.contains_key(&fit_file);
                    if !piece_only {
                        continue;
                    }
                }
                let body = body_of(local.as_ref(), slot, name, *frame);
                let Some(pic) = place(&src, box_at, f64::from(s.scale), size, scale, body, 0)
                else {
                    missing.push(format!("{} {} (nothing drawn in it)", s.id, c.cell));
                    break;
                };
                let shape = shape_for(local.as_ref(), slot, name, *frame);
                let pic = match &colors_ref {
                    Some((r, rb)) => match_colors(&pic, r, *rb),
                    None => pic,
                };
                // A file only is in no report and no frame check.
                let mut quiet = Fits::default();
                let fits = if piece_only { &mut quiet } else { &mut fits };
                let pic = fits.fit(
                    by,
                    pic,
                    shape,
                    &banked(name),
                    (&s.id, &c.cell),
                    size,
                    scale,
                    true,
                );
                let pens = if board {
                    pens_for(name, &mut pens_of, &mut checks_art, || {
                        crate::theme_board::board_art(&tdir, rom, paths).ok()
                    })
                } else {
                    None
                };
                fits.check(
                    by,
                    &banked(name),
                    (&s.id, &c.cell),
                    &pic,
                    size,
                    scale,
                    pens.as_deref(),
                    reference.as_ref(),
                );
                let whole = pic.clone();
                let uncut = enhanced(sheets, &c.cell);
                let pic = if uncut {
                    pic
                } else {
                    theme_cut(&rules, name, pic, scale, [0, 0])
                };
                let pic = match letter {
                    Some(l) => l.finish(pic),
                    None => pic,
                };
                if piece_only {
                    pieces.insert(fit_file, pic);
                    continue;
                }
                drawn.insert(
                    banked(name),
                    Drawn {
                        img: pic,
                        size,
                        offset: [0, 0],
                        whole,
                        uncut,
                    },
                );
                let _ = write!(line, " {}", banked(name));
            }
            // A cell line names what it gave, as a figure's does.
            if line.split_whitespace().count() > 3 {
                record.push(line);
            }
        }
    }
    // A whole picture is never fitted: a stage is built from pieces by
    // `stage` lines, a board's screen by `#+ room` (row
    // kit-screen-slot-asks-for-one-picture), a score display or title by
    // its own lines. A character's fit is its sprites alone: no whole
    // picture is its.
    for p in manifest
        .pictures
        .iter()
        .filter(|_| only.is_empty() && chosen.is_none())
    {
        let Some(slot) = kit.art.iter().find(|a| a.id == p.slot) else {
            continue;
        };
        missing.push(format!("{} ({})", p.id, built_not_drawn(&m, slot)));
    }
    // A pose whose every part another pose owns, each held beside its
    // other parts by a `#+ with` line of its own, fits only those copies:
    // that is a fit too (GitHub issue 261's whole figures, a head and legs
    // each owned by another pose, were refused as nothing to fit).
    let fitted_any = !drawn.is_empty() || !held_copies.is_empty();
    if !fitted_any
        && kept_shared + kept_own == 0
        && let Some(ch) = &chosen
    {
        bail!(
            "nothing to fit for `{}`: no filled cell of {} in {} has pose words starting with its name",
            ch.name,
            ch.slot,
            sheets.display()
        );
    }
    if !fitted_any && kept_shared + kept_own == 0 {
        bail!(
            "nothing to fit: no filled grid in {} (each sheet's `out`){}",
            sheets.display(),
            if missing.is_empty() {
                String::new()
            } else {
                format!(":\n  {}", missing.join("\n  "))
            }
        );
    }

    // A sprite code is the same picture whichever entity the board draws
    // it as (a guest is drawn as another entity while he slides back,
    // drinks and throws: owner 2026-11-29, his body still the old sprite
    // there): each sprite picture drawn now is drawn under every other
    // entity whose frames show its code, unless the theme draws that name.
    // A held part's copy beside another figure's own picture of that name:
    // its name, the pictures its `#+ with` line names, its picture.
    let mut beside: Vec<(String, Vec<String>, Drawn)> = std::mem::take(&mut held_copies);
    // The names this fit decided are not a drawn part's figure's.
    let mut not_placed: BTreeSet<String> = BTreeSet::new();
    if let Some(l) = local.as_ref() {
        let own = own_pictures(&theme, &rules);
        let named = |n: &str| {
            rules.pics.iter().any(|p| p.build == n)
                || rules.with_figure.iter().any(|w| w.rule.build() == n)
        };
        let mut more: Vec<(String, Drawn, Vec<String>)> = Vec::new();
        for (name, d) in &drawn {
            let Some(rest) = name.strip_prefix("sprite-") else {
                continue;
            };
            let (body, at) = rest
                .split_once('@')
                .map_or((rest, None), |(b, k)| (b, Some(k)));
            let Some((_, code)) = body.rsplit_once('-') else {
                continue;
            };
            for (slot_id, codes) in &l.board_frames {
                // A code shown in several colour banks is a frame a bank
                // there (`1e@0`): its code is what is shown.
                if !codes
                    .iter()
                    .any(|c| c.split_once('@').map_or(c.as_str(), |(c, _)| c) == code)
                {
                    continue;
                }
                // The board's name of the slot's sprite at this code.
                let Some(slot) = kit.art.iter().find(|a| a.id == *slot_id) else {
                    continue;
                };
                let Some(plain) = crate::theme_board_kit::picture(&m, slot, code) else {
                    continue;
                };
                if plain == body_name(name) {
                    continue;
                }
                // The picture before this name's cut, cut by the other
                // entity's own rules: a glass box the theme clears out of
                // one guest stays in another that has no glass laid over
                // it, and the copy goes in every bank and whatever the
                // theme cuts (row fit-bank-copies-to-scene-entity: a guest's
                // poses with a glass never reached the scenes' guest).
                let n = match at {
                    Some(k) => format!("{plain}@{k}"),
                    None => plain.clone(),
                };
                // A copy made before (placed by an earlier fit, or by hand
                // with no record) is drawn again from this fit, so the
                // other entity never keeps an old pose (row
                // fit-bank-copies-to-scene-entity: after a second approval
                // the scenes' guest still drew the first).
                if drawn.contains_key(&n) || own.contains(&n) {
                    continue;
                }
                // A part of a figure goes where that figure is drawn, and
                // never in place of another figure's own picture.
                let to = match figure_of.get(name) {
                    Some(from) => copy_for(
                        &n,
                        &plain,
                        from,
                        with_of.get(name).map_or(&[][..], Vec::as_slice),
                        &owners,
                        &|c: &str| {
                            codes
                                .iter()
                                .any(|k| k == c)
                                .then(|| crate::theme_board_kit::picture(&m, slot, c))
                                .flatten()
                        },
                        &named,
                    ),
                    None => CopyTo::Name(n.clone(), Vec::new()),
                };
                // A copy an earlier fit of this part placed under this name,
                // which the theme still draws from it, is made again: the
                // board may draw the figure's part as an entity that shows
                // none of the figure's other pictures, and a fit never takes
                // a line it wrote away with nothing in its place (GitHub
                // issue 105: a pose approved again lost its part's copy, and
                // the game drew the original's there). A name another
                // figure's cell fits stays that figure's.
                let others_fit_it = figure_of.get(name).is_some_and(|from| {
                    owners
                        .get(&plain)
                        .is_some_and(|f| f.iter().any(|k| k != from))
                });
                let to = if to == CopyTo::Not
                    && !others_fit_it
                    && placed_before.contains(&n)
                    && rules.pics.iter().any(|p| p.build == n)
                {
                    CopyTo::Name(n.clone(), Vec::new())
                } else {
                    to
                };
                let (n, held, by_other) = match to {
                    CopyTo::Name(to, held) => (to, held, false),
                    CopyTo::Beside(to, held) => (to, held, true),
                    // No copy under this name: a plain line the theme has
                    // for it stays as it is, its file too, whoever wrote it
                    // (GitHub issue 105: a line put back by hand, with no
                    // record, went at the next fit).
                    CopyTo::Not => {
                        record.push(format!("not placed {n} (not {name}'s figure)"));
                        not_placed.insert(n);
                        continue;
                    }
                };
                let img = if d.uncut {
                    d.whole.clone()
                } else {
                    theme_cut(
                        &rules,
                        &plain,
                        d.whole.clone(),
                        scale,
                        [(-d.offset[0]) as u32, (-d.offset[1]) as u32],
                    )
                };
                let copy = Drawn {
                    img,
                    size: d.size,
                    offset: d.offset,
                    whole: d.whole.clone(),
                    uncut: d.uncut,
                };
                if by_other {
                    record.push(format!("placed {n} with {}", held.join(" ")));
                    beside.push((n, held, copy));
                } else {
                    more.push((n, copy, held));
                }
            }
        }
        // A copy the theme already draws that the local kit's frames
        // don't lead to: art.txt has a plain `pic` line for the same
        // sprite code in the same colour bank under another entity's
        // name, drawing the fit's own file for that name, and the record
        // says nothing of the name or says a fit drew it. An earlier fit
        // made that picture from this pose, and the kit's frames of that
        // entity no longer show the code (or never did), so the loop
        // above passes it by and the copy kept the pose's earlier
        // picture when the pose was approved again (GitHub issue 124:
        // five scene pictures stayed an older fit of five poses). It is
        // made again here, with a `placed` line and its name on the
        // `fit` line, which also makes it the pose's picture for `gp
        // theme element check` and the catalogue. A name the record
        // gives to a cell, a whole picture, a hand or a cut (`placed`
        // with no `fit` line holding it) is the theme's own and stays,
        // as does a line drawing any other file.
        let said: BTreeSet<String> = made_lines(&made_before)
            .into_iter()
            .flat_map(|l| l.names)
            .collect();
        let by_fit = fitted_names(&made_before);
        let taken: BTreeSet<String> = more
            .iter()
            .map(|(n, ..)| n.clone())
            .chain(beside.iter().map(|(n, ..)| n.clone()))
            .collect();
        let mut orphans: Vec<(String, Drawn)> = Vec::new();
        for (name, d) in &drawn {
            let Some((entity, code, bank)) = sprite_parts(name) else {
                continue;
            };
            for p in &rules.pics {
                let n = &p.build;
                let Some((e2, c2, b2)) = sprite_parts(n) else {
                    continue;
                };
                if e2 == entity || c2 != code || b2 != bank {
                    continue;
                }
                // A plain line of a name the theme also draws in a bank
                // (`pic NAME@K`) is the picture of the banks it has no
                // line for, other figures of that code: a copy of this
                // pose there would draw it in their place (GitHub issue
                // 217: AR04's legend fit wrote sprite-customer-89 plain
                // beside the guest's sprite-customer-89@3).
                if b2.is_none()
                    && rules
                        .pics
                        .iter()
                        .any(|q| q.build.starts_with(&format!("{n}@")))
                {
                    continue;
                }
                if drawn.contains_key(n)
                    || own.contains(n)
                    || taken.contains(n)
                    || not_placed.contains(n)
                    || orphans.iter().any(|(o, _)| o == n)
                    || p.art.art != art_file(&n.replace('@', "-bank"))
                    || (said.contains(n) && !by_fit.contains(n))
                {
                    continue;
                }
                // A name another figure's cell fits stays that figure's.
                let plain = body_name(n);
                let from = figure_of.get(name);
                if owners
                    .get(plain)
                    .is_some_and(|f| f.iter().any(|k| Some(k) != from))
                {
                    continue;
                }
                let img = if d.uncut {
                    d.whole.clone()
                } else {
                    theme_cut(
                        &rules,
                        plain,
                        d.whole.clone(),
                        scale,
                        [(-d.offset[0]) as u32, (-d.offset[1]) as u32],
                    )
                };
                orphans.push((
                    n.clone(),
                    Drawn {
                        img,
                        size: d.size,
                        offset: d.offset,
                        whole: d.whole.clone(),
                        uncut: d.uncut,
                    },
                ));
            }
        }
        for (n, d, held) in more {
            record.push(format!("placed {n}"));
            if !held.is_empty() {
                with_of.entry(n.clone()).or_insert(held);
            }
            drawn.entry(n).or_insert(d);
        }
        for (n, d) in orphans {
            record.push(format!("placed {n}"));
            drawn.entry(n).or_insert(d);
        }
    }

    // The pictures, then the rules: each game picture drawn now gets its
    // `pic` line, in place of any it had; every other line stays.
    fs::create_dir_all(theme.join("art"))?;
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    for (name, d) in &drawn {
        let f = art_file(&name.replace('@', "-bank"));
        let png = d.img.png();
        hashes.insert(name.clone(), crate::theme_frame_checks::hash(&png));
        fs::write(theme.join(&f), png).with_context(|| format!("writing {f}"))?;
        files.insert(name.clone(), f);
    }
    write_checks(&theme, &fits.checked, &hashes)?;
    // The parts the theme draws through another picture: their files only.
    for (f, img) in &pieces {
        fs::write(theme.join(f), img.png()).with_context(|| format!("writing {f}"))?;
    }
    // A copy beside another figure's picture: its own file, named by the
    // figure's first picture.
    let mut beside_files: Vec<String> = Vec::new();
    for (name, held, d) in &beside {
        let f = art_file(
            &format!("{name}-with-{}", held[0].trim_start_matches("sprite-")).replace('@', "-bank"),
        );
        fs::write(theme.join(&f), d.img.png()).with_context(|| format!("writing {f}"))?;
        beside_files.push(f);
    }
    // Every file this fit wrote, whether or not its bytes changed.
    let written: Vec<String> = files
        .values()
        .chain(pieces.keys())
        .chain(&beside_files)
        .cloned()
        .collect();
    let placed: BTreeMap<String, ([u32; 2], [i64; 2])> = drawn
        .iter()
        .map(|(n, d)| (n.clone(), (d.size, d.offset)))
        .collect();
    let beside: Vec<BesideLine> = beside
        .into_iter()
        .zip(beside_files)
        .map(|((n, held, d), f)| (n, held, (d.size, d.offset), f))
        .collect();
    let text = fitted_rules(
        &old,
        has_scale,
        scale,
        &placed,
        &files,
        &with_of,
        &beside,
        !manifest.sheets.is_empty(),
    )
    .map_err(|e| anyhow::anyhow!("{}: {e}", art_path.display()))?;
    fs::write(&art_path, &text)?;

    // The record: each cell or picture and the game pictures it gave,
    // merged over the one there (a placed line or a cell fitted before
    // keeps its names that weren't drawn now). Each old line stays where it
    // is, without the names drawn now, and the names it lost are kept with
    // it, so that the line this fit writes for them goes in its place
    // (GitHub issue 238: a refit moved them all to the end).
    let rec_path = theme.join(MADE_FROM);
    // Each old line as it stays (None when it goes), its kind (its first
    // word: a line written for its names goes only where a line of its own
    // kind was) and the names it lost.
    let mut kept: Vec<(Option<String>, String, BTreeSet<String>)> = Vec::new();
    if let Ok(t) = fs::read_to_string(&rec_path) {
        for l in t.lines().skip(1) {
            let w: Vec<&str> = l.split_whitespace().collect();
            let kind_now = w.first().copied().unwrap_or_default().to_owned();
            // The tools that made the theme stay as they are.
            if w.first() == Some(&crate::theme_look::ship::MADE_WITH) {
                kept.push((Some(w.join(" ")), kind_now.clone(), BTreeSet::new()));
                continue;
            }
            let at = match w.first() {
                Some(&"cell") => 3,
                Some(&"picture" | &"fit") => 2,
                // `placed NAME with HELD...`: only NAME is placed, the
                // others are the pictures it is held to, which stay. It
                // goes when this fit writes NAME's copy held to one of
                // those pictures again; another pose's copy of a part this
                // fit owns stays with its line of art.txt (GitHub issue 218).
                Some(&"placed") if w.get(2) == Some(&"with") => {
                    if beside.iter().any(|(n, held, ..)| {
                        n == w[1] && held.iter().any(|h| w[3..].contains(&h.as_str()))
                    }) {
                        kept.push((None, kind_now.clone(), BTreeSet::from([w[1].to_owned()])));
                    } else {
                        kept.push((Some(w.join(" ")), kind_now.clone(), BTreeSet::new()));
                    }
                    continue;
                }
                Some(&"placed" | &"hand") => 1,
                // The sheets line and the note on top are written again.
                None | Some(&"sheets") => continue,
                _ if MADE_FROM_NOTE.lines().any(|n| n == l.trim_end()) => continue,
                // Any other line (the theme's own notes, a pose's `kept`
                // or `locked` line) stays as it was, unless it names a
                // cell read now, which says it again (row
                // theme-fit-only-redraws-hand-placed-picture).
                _ => {
                    if l.starts_with('#') || !w.iter().any(|x| cells_now.contains(*x)) {
                        kept.push((
                            Some(l.trim_end().to_owned()),
                            kind_now.clone(),
                            BTreeSet::new(),
                        ));
                    } else {
                        kept.push((
                            None,
                            kind_now.clone(),
                            w.iter().map(|x| (*x).to_owned()).collect(),
                        ));
                    }
                    continue;
                }
            };
            let rest: Vec<&str> = w
                .iter()
                .skip(at)
                .copied()
                .filter(|n| !drawn.contains_key(*n))
                .collect();
            let lost: BTreeSet<String> = w
                .iter()
                .skip(at)
                .filter(|n| drawn.contains_key(**n))
                .map(|n| (*n).to_owned())
                .collect();
            let line =
                (!rest.is_empty()).then(|| format!("{} {}", w[..at].join(" "), rest.join(" ")));
            kept.push((line, kind_now, lost));
        }
    }
    let sheets_abs = fs::canonicalize(gp_mcp::pose::real(
        &sheets.join(crate::theme_sheet::SHEETS_FILE),
    ))
    .unwrap_or_else(|_| gp_mcp::pose::real(&sheets.join(crate::theme_sheet::SHEETS_FILE)));
    // How each picture drawn now was fitted (the way chosen per pose, with
    // --only for some cells).
    // A fit that drew no game picture (every part the theme's own, or
    // another pose's) has no such line: an empty one named nothing.
    if !drawn.is_empty() {
        record.push(format!(
            "fit {} {}",
            by.way.word(),
            drawn.keys().cloned().collect::<Vec<_>>().join(" ")
        ));
    }
    let mut rec = format!(
        "{MADE_FROM_FORMAT}\n{MADE_FROM_NOTE}sheets {}\n",
        home_form(&sheets_abs, &paths.home)
    );
    // Each line this fit writes goes where an old line of its kind lost
    // one of its pictures; the rest at the end. A cell's line is matched by
    // its pictures, not its cell: a cell fitted before under another bank
    // has a line of its own that keeps its names.
    let names = |l: &str| -> BTreeSet<String> {
        let w: Vec<&str> = l.split_whitespace().collect();
        let skip = match w.first() {
            Some(&"cell") => 3,
            Some(&"fit") => 2,
            _ => 1,
        };
        let mut n: BTreeSet<String> = w.iter().skip(skip).map(|x| (*x).to_owned()).collect();
        if w.first() == Some(&"placed") && w.get(2) == Some(&"with") {
            n = BTreeSet::from([w[1].to_owned()]);
        }
        n
    };
    let kind = |l: &str| l.split_whitespace().next().unwrap_or_default().to_owned();
    let mut placed_new = vec![false; record.len()];
    let mut lines: Vec<&String> = Vec::new();
    for (line, k, lost) in &kept {
        if let Some(l) = line {
            lines.push(l);
        }
        if lost.is_empty() {
            continue;
        }
        for (i, r) in record.iter().enumerate() {
            if !placed_new[i] && kind(r) == *k && !names(r).is_disjoint(lost) {
                placed_new[i] = true;
                lines.push(r);
            }
        }
    }
    for (i, r) in record.iter().enumerate() {
        if !placed_new[i] {
            lines.push(r);
        }
    }
    let mut seen_lines = BTreeSet::new();
    for l in lines {
        // A note's lines are kept whole, repeats and all.
        if l.starts_with('#') || seen_lines.insert(l.clone()) {
            let _ = writeln!(rec, "{l}");
        }
    }
    fs::write(&rec_path, rec)?;

    let n = drawn.len();
    let mut msg = format!(
        "fitted {n} game pictures into {} at scale {scale}: theme/art/, a `pic` line each in theme/art.txt, and theme/{MADE_FROM} naming the cell each came from",
        out.display()
    );
    if !beside.is_empty() {
        let _ = write!(
            msg,
            "\n{} fitted part{} held beside other pictures by `#+ with` lines: {}",
            beside.len(),
            if beside.len() == 1 { "" } else { "s" },
            beside
                .iter()
                .map(|(n, held, ..)| format!("{n} with {}", held.join(" ")))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !pieces.is_empty() {
        let _ = write!(
            msg,
            "\n{} fitted part{} the theme draws through another picture written again as a file only, with no line of art.txt changed: {}. A record that reads one is named changed by `gp theme element check`, and the game draws the new pose once that record is built again",
            pieces.len(),
            if pieces.len() == 1 { "" } else { "s" },
            pieces.keys().cloned().collect::<Vec<_>>().join(", ")
        );
    }
    if !not_written.is_empty() {
        let _ = write!(
            msg,
            "\nwarning: {} picture{} of the poses fitted now not written, the theme's own picture left as it was:",
            not_written.len(),
            if not_written.len() == 1 { "" } else { "s" }
        );
        for (cell, name, why) in not_written.iter().take(NOT_WRITTEN_SHOWN) {
            let _ = write!(msg, "\n  {cell} {name}: {why}");
        }
        if not_written.len() > NOT_WRITTEN_SHOWN {
            let _ = write!(
                msg,
                "\n  ... and {} more (`not_written` in the JSON)",
                not_written.len() - NOT_WRITTEN_SHOWN
            );
        }
    }
    if let Some(ch) = &chosen {
        let _ = write!(
            msg,
            "\nonly {}'s cells, under colour bank {} ({}), each sprite written as sprite-ENTITY-CODE@{}; {others} cells of the others left as they were",
            ch.name,
            ch.bank,
            ch.from.words(),
            ch.bank
        );
    }
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(12).map(String::as_str).collect();
        let _ = write!(
            msg,
            "\n{} cells or pictures not fitted: {}{}",
            missing.len(),
            shown.join(", "),
            if missing.len() > shown.len() {
                ", ..."
            } else {
                ""
            }
        );
    }
    match by.way {
        FitWay::Model => {
            let _ = write!(
                msg,
                "\nfitted as the model drew them (--fit model), {} measured against the original's outline",
                fits.scores.len()
            );
        }
        FitWay::Outline => {
            let _ = write!(
                msg,
                "\n{} pictures brought to the original's outline (--fit outline)",
                fits.conformed
            );
        }
    }
    if !fits.unknown.is_empty() {
        let _ = write!(
            msg,
            "; {} kept as fitted, with no outline in the local kit for them (run `gp theme kit {}` again): {}",
            fits.unknown.len(),
            tdir.display(),
            fits.unknown.join(", ")
        );
    }
    let under: Vec<String> = fits
        .again
        .iter()
        .filter_map(|a| {
            a.outline
                .filter(|v| *v < by.least)
                .map(|v| format!("{} {:.0}%", a.picture, v * 100.0))
        })
        .collect();
    if !under.is_empty() {
        let _ = write!(
            msg,
            "\n{} matched the outline under {:.0}% as fitted; make them again: {}",
            under.len(),
            by.least * 100.0,
            under.join(", ")
        );
    }
    // The frame checks: each picture fitted from a cell, and what each
    // check saw in those that fail one (on the make-again list below).
    let failing: Vec<&Checked> = fits.checked.iter().filter(|c| !c.3.is_empty()).collect();
    let _ = write!(
        msg,
        "\nframe checks (outline, key colour, light rim, colours against the character's reference, the original's pens) on {} pictures: {} pass",
        fits.checked.len(),
        fits.checked.len() - failing.len()
    );
    for (name, cell, _, found) in &failing {
        let says: Vec<String> = found
            .iter()
            .map(|f| format!("{}: {}", f.check, f.says))
            .collect();
        let _ = write!(msg, "\n  {name} (cell {cell}): {}", says.join("; "));
    }
    if !scaled.is_empty() {
        let _ = write!(
            msg,
            "\nwarning: {} figure{} scaled to fill the original's box, props included ({}). That suits a flat object or a sign. A character drawn without a prop the original holds comes out too big and is cut at its sprites' edges: make a character's poses with `gp theme generate --enhance` (the pose editor), which fit keeps where the model drew them.",
            scaled.len(),
            if scaled.len() == 1 { "" } else { "s" },
            scaled.join(", ")
        );
    }
    // The make-again list in the sheets folder: what this fit measured or
    // checked over what an earlier one listed.
    let measured: BTreeSet<String> = fits
        .scores
        .keys()
        .cloned()
        .chain(fits.checked.iter().map(|c| c.0.clone()))
        .collect();
    let list = merge_again(read_make_again(sheets)?, &measured, &fits.again);
    write_make_again(sheets, by.least, &list)?;
    if !list.is_empty() {
        let mut cells: Vec<&str> = list.iter().map(|a| a.cell.as_str()).collect();
        cells.dedup();
        let _ = write!(
            msg,
            "\n{} pictures to make again ({} cells: {}) listed in {}; `gp theme generate {} --style STYLE --sheets {} --enhance --again` makes those cells",
            list.len(),
            cells.len(),
            cells.join(", "),
            gp_mcp::pose::real(&sheets.join(MAKE_AGAIN)).display(),
            tdir.display(),
            sheets.display()
        );
    }
    let _ = write!(
        msg,
        "\nNext: `gp theme look check {} --game {}`",
        out.display(),
        tdir.display()
    );
    Ok(Outcome::ok(
        json!({
            "theme": out, "scale": scale, "fitted": n, "missing": missing,
            "fit": by.way.word(), "outline": fits.scores,
            "conformed": fits.conformed, "make_again": fits.again, "no_outline": fits.unknown,
            "scaled_to_box": scaled,
            "written": written,
            "not_written": not_written
                .iter()
                .map(|(cell, picture, why)| json!({"cell": cell, "picture": picture, "why": why}))
                .collect::<Vec<_>>(),
            "character": chosen.as_ref().map(|c| json!({
                "name": c.name, "slot": c.slot, "bank": c.bank, "bank_from": c.from.words(),
                "others_left": others,
            })),
        }),
        msg,
    ))
}

/// The frame checks of this fit written to the theme's record
/// (crate::theme_frame_checks::CHECKS_FILE), each picture with the hash of
/// the file it was written as, merged over the record there: a picture not
/// fitted now keeps its line.
fn write_checks(
    theme: &Path,
    checked: &[Checked],
    hashes: &BTreeMap<String, String>,
) -> Result<()> {
    use crate::theme_frame_checks::{CHECKS_FILE, CHECKS_FORMAT, line, read_line};
    let path = theme.join(CHECKS_FILE);
    let mut lines: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(t) = crate::theme_build::side_text(theme, CHECKS_FILE) {
        for l in t.lines().skip(1).filter(|l| !l.starts_with('#')) {
            if let Some((name, ..)) = read_line(l) {
                lines.insert(name, l.to_owned());
            }
        }
    }
    for (name, cell, _, found) in checked {
        if let Some(sha) = hashes.get(name) {
            lines.insert(name.clone(), line(name, cell, sha, found));
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    let mut text = format!(
        "{CHECKS_FORMAT}\n# The frame checks `gp theme fit --large` ran on each picture it fitted from a cell\n# (`gp theme look check` reads it): PICTURE CELL SHA256 then `ok` or what each failed check saw.\n"
    );
    for l in lines.values() {
        let _ = writeln!(text, "{l}");
    }
    fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two fits into one theme take turns (2026-12-04: two agents' fits at
    /// once lost one's lines); the lock is beside the theme's folder.
    #[test]
    fn fits_into_one_theme_take_turns() {
        let t = tempfile::tempdir().unwrap();
        let theme = t.path().join("look");
        let held = lock_theme(&theme).unwrap();
        assert!(t.path().join(".look.fit.lock").is_file());
        assert!(!theme.exists());
        let other = fs::OpenOptions::new()
            .write(true)
            .open(t.path().join(".look.fit.lock"))
            .unwrap();
        assert!(other.try_lock().is_err(), "a second fit must wait");
        // Unlocked, not dropped: a child another test started in this moment
        // has a copy of the open file, and a dropped lock stays held by it.
        held.unlock().unwrap();
        assert!(other.try_lock().is_ok());
    }

    /// GitHub issue 124: a made-from.txt alone says whose a fit's copy
    /// under another entity's name is. A name on a `fit` line that no
    /// `cell` line names is the cell's whose picture, on that same line,
    /// has its sprite code and colour bank; the `fit` line may come long
    /// after the copy's `placed` line and under another cell's lines, as
    /// a record merged over many fits has it. A name with no such
    /// picture beside it, a bank that differs, and a name a `cell` line
    /// names itself are in no entry.
    #[test]
    fn a_fits_copy_is_the_cell_its_fit_line_names_beside_it() {
        let rec = "gp-made-from 1\n\
             sheets sheets.json\n\
             cell sheet-01 R14 sprite-cook-41 sprite-cook_part-24\n\
             placed sprite-table-24\n\
             placed sprite-rail-4e\n\
             cell sheet-02 A03 sprite-prop-6c\n\
             fit model sprite-prop-6c\n\
             kept sprite-prop-4e (A01's; A03 shares it)\n\
             cell sheet-02 A01 sprite-prop-4e\n\
             fit model sprite-rail-4e sprite-prop-4e\n\
             cell sheet-03 X01 sprite-guest-1a@3\n\
             placed sprite-seat-1a@3\n\
             placed sprite-seat-1a\n\
             fit model sprite-guest-1a@3 sprite-seat-1a@3 sprite-seat-1a sprite-lone-77\n";
        let cells = copies_cells(rec);
        let of = |n: &str| cells.get(n).map(String::as_str);
        assert_eq!(of("sprite-rail-4e"), Some("A01"));
        assert_eq!(of("sprite-seat-1a@3"), Some("X01"));
        // Another bank's picture is not on the line, and neither is any
        // picture of the lone one's code.
        assert_eq!(of("sprite-seat-1a"), None);
        assert_eq!(of("sprite-lone-77"), None);
        // On no `fit` line at all.
        assert_eq!(of("sprite-table-24"), None);
        // A cell's own names are the `cell` lines' to say.
        assert_eq!(of("sprite-prop-4e"), None);
        assert_eq!(cells.len(), 2, "{cells:?}");
        assert_eq!(
            sprite_parts("sprite-scene_guest-1a@3"),
            Some(("scene_guest", "1a", Some("3")))
        );
        assert_eq!(sprite_parts("letter-A"), None);
    }

    /// A part two cast members' figures share (a hand, 22, beside the
    /// rider's bodies 1a and 1b and the miner's 30) is listed with each
    /// member's own parts beside it, another shared part (a second hand,
    /// 23) left out; a part of one member's figures alone (1a), and one of
    /// cells of no member only, isn't (row
    /// pic-for-a-shared-part-by-its-figure).
    #[test]
    fn a_part_two_cast_members_share_is_named_with_each_ones_own_parts() {
        let cell = |id: &str, pose: &str, parts: &[&str]| SheetCell {
            cell: id.into(),
            slot: "entity.guest".into(),
            label: "a pose".into(),
            frames: Vec::new(),
            frame_names: Vec::new(),
            rect: [0, 0, 32, 32],
            body: [0, 0, 32, 32],
            size: [32, 32],
            anchor: String::new(),
            baseline: 32,
            pose: pose.into(),
            keep: None,
            pictures: Vec::new(),
            parts: parts
                .iter()
                .map(|p| crate::theme_board_kit::FigurePart {
                    picture: format!("sprite-guest-{p}"),
                    at: [0, 0],
                    flip: false,
                })
                .collect(),
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let cells = [
            cell("A01", "rider standing", &["1a", "22", "23"]),
            cell("A02", "rider drinking", &["1b", "22"]),
            cell("A03", "miner standing", &["30", "22", "23"]),
            cell("A04", "a door", &["40", "41"]),
            cell("A05", "a door open", &["40", "42"]),
        ];
        let member = |c: &SheetCell| -> Member {
            ["rider", "miner"]
                .iter()
                .position(|m| c.pose.starts_with(m))
                .map(|k| (c.slot.clone(), k))
        };
        let shared = shared_parts(&cells.iter().collect::<Vec<_>>(), &member);
        assert_eq!(shared.keys().collect::<Vec<_>>(), ["22", "23"]);
        let beside = |part: &str, k: usize| -> Vec<String> {
            shared[part][&(
                "entity.guest".to_owned(),
                Some(("entity.guest".to_owned(), k)),
            )]
                .iter()
                .cloned()
                .collect()
        };
        assert_eq!(beside("22", 0), ["sprite-guest-1a", "sprite-guest-1b"]);
        assert_eq!(beside("22", 1), ["sprite-guest-30"]);
        assert_eq!(beside("23", 0), ["sprite-guest-1a"]);
    }

    /// Two drinkers' poses list one sprite code, 24 (a mug's right half),
    /// under two entities' names: the rider's cell as guest-24 beside his
    /// body 1f, the server's as server_part-24 beside his 41 and his legs
    /// 0f. Each is held to its own figure by a `#+ with` line, and the
    /// rider's picture, copied for the server_part entity whose frames show
    /// 24 too, goes beside the server's own line under the server's name,
    /// held by the rider's body, never in its place; for the scenes' guest
    /// it goes under that entity's name with the rider's body there too,
    /// and the server's isn't copied where no part of the server is drawn
    /// (row drinkers-share-the-mug-half-picture).
    #[test]
    fn two_poses_sharing_a_code_keyed_by_their_bodies_fit_to_two_pictures() {
        let cell = |id: &str, slot: &str, pose: &str, parts: &[&str]| SheetCell {
            cell: id.into(),
            slot: slot.into(),
            label: "a pose".into(),
            frames: Vec::new(),
            frame_names: Vec::new(),
            rect: [0, 0, 64, 32],
            body: [0, 0, 64, 32],
            size: [64, 32],
            anchor: String::new(),
            baseline: 32,
            pose: pose.into(),
            keep: None,
            pictures: Vec::new(),
            parts: parts
                .iter()
                .map(|p| crate::theme_board_kit::FigurePart {
                    picture: format!("sprite-{p}"),
                    at: [0, 0],
                    flip: false,
                })
                .collect(),
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let cells = [
            cell(
                "B01",
                "entity.guest",
                "rider drinking",
                &["guest-1f", "guest-24"],
            ),
            cell(
                "R14",
                "entity.server",
                "drinking",
                &["server-41", "server_part-24", "server_part-0f"],
            ),
            cell(
                "R15",
                "entity.server",
                "pouring",
                &["server-42", "server_part-0f"],
            ),
        ];
        let member =
            |c: &SheetCell| -> Member { c.pose.starts_with("rider").then(|| (c.slot.clone(), 0)) };
        let shared = shared_parts(&cells.iter().collect::<Vec<_>>(), &member);
        assert_eq!(
            shared.keys().collect::<Vec<_>>(),
            ["24"],
            "the legs are the server's alone"
        );
        let rider: FigureKey = ("entity.guest".into(), Some(("entity.guest".into(), 0)));
        let server: FigureKey = ("entity.server".into(), None);
        let held = |k: &FigureKey| -> Vec<String> { shared["24"][k].iter().cloned().collect() };
        assert_eq!(held(&rider), ["sprite-guest-1f"]);
        assert_eq!(held(&server), ["sprite-server-41", "sprite-server_part-0f"]);

        let mut owners: BTreeMap<String, BTreeSet<FigureKey>> = BTreeMap::new();
        for c in &cells {
            for p in &c.parts {
                owners
                    .entry(p.picture.clone())
                    .or_default()
                    .insert((c.slot.clone(), member(c)));
            }
        }
        // The theme draws the server's half by its plain name.
        let named = |n: &str| n == "sprite-server_part-24";
        let rider_with = ["sprite-guest-1f@3".to_owned()];
        // The server_part entity's frames show 24 and 0f; the scenes'
        // guest's 1f and 24.
        let part_slot = |c: &str| {
            ["24", "0f"]
                .contains(&c)
                .then(|| format!("sprite-server_part-{c}"))
        };
        let scene_slot = |c: &str| {
            ["1f", "24"]
                .contains(&c)
                .then(|| format!("sprite-scene_guest-{c}"))
        };
        assert_eq!(
            copy_for(
                "sprite-server_part-24@3",
                "sprite-server_part-24",
                &rider,
                &rider_with,
                &owners,
                &part_slot,
                &named,
            ),
            CopyTo::Beside("sprite-server_part-24".into(), rider_with.to_vec()),
            "the rider's half is held beside the server's own, under its name"
        );
        assert_eq!(
            copy_for(
                "sprite-server_part-24@3",
                "sprite-server_part-24",
                &rider,
                &[],
                &owners,
                &part_slot,
                &named,
            ),
            CopyTo::Not,
            "a part held to no figure never takes another figure's name"
        );
        assert_eq!(
            copy_for(
                "sprite-scene_guest-24@3",
                "sprite-scene_guest-24",
                &rider,
                &rider_with,
                &owners,
                &scene_slot,
                &named,
            ),
            CopyTo::Name(
                "sprite-scene_guest-24@3".into(),
                vec!["sprite-guest-1f@3".into(), "sprite-scene_guest-1f@3".into()]
            ),
            "the scenes' guest draws the rider's half beside the rider's body there"
        );
        assert_eq!(
            copy_for(
                "sprite-scene_guest-24",
                "sprite-scene_guest-24",
                &server,
                &["sprite-server-41".into(), "sprite-server_part-0f".into()],
                &owners,
                &scene_slot,
                &named,
            ),
            CopyTo::Not,
            "the server is never drawn as the scenes' guest"
        );
    }

    /// kit-letter-slots: `--letters holes` clears the background inside a
    /// letter too (the hole of an O), where the edge flood leaves it;
    /// `--letters plate` fills the whole cell behind the letter, in the
    /// colour given or the letter's darkest. Anything else is refused.
    #[test]
    fn a_letters_cell_is_finished_with_holes_or_a_plate() {
        // A ring on grey: the grey inside it is the O's hole.
        let (bg, ink, dark) = (
            [128, 128, 128, 255],
            [250, 240, 200, 255],
            [40, 20, 10, 255],
        );
        let mut o = Rgba::new(12, 12);
        o.pixels.fill(bg);
        for y in 2..10 {
            for x in 2..10 {
                if !(4..8).contains(&x) || !(4..8).contains(&y) {
                    o.set(x, y, ink);
                }
            }
        }
        o.set(2, 2, dark);
        let plain = clear_background(&o);
        assert_eq!(plain.get(5, 5), bg, "the edge flood leaves the hole");
        let holes = Letters::parse("holes").unwrap().clear(&o);
        assert_eq!(holes.get(5, 5)[3], 0);
        assert_eq!(holes.get(0, 0)[3], 0);
        assert_eq!(holes.get(3, 3), ink);
        let plate = Letters::parse("plate").unwrap();
        let done = plate.finish(holes.clone());
        assert_eq!(done.get(0, 0), dark);
        assert_eq!(done.get(5, 5), dark);
        assert_eq!(done.get(3, 3), ink);
        let given = Letters::parse("plate=16203a").unwrap().finish(holes);
        assert_eq!(given.get(0, 0), [0x16, 0x20, 0x3a, 255]);
        assert_eq!(Letters::parse("holes").unwrap().finish(o.clone()), o);
        for bad in ["hole", "plate=12", "plate=zzzzzz", "holes=1"] {
            assert!(Letters::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_fits_frame_checks_are_recorded_over_the_last() {
        use crate::theme_frame_checks::{Finding, read_line};
        let t = tempfile::tempdir().unwrap();
        let key = Finding {
            check: "key",
            says: "20 key-colour pixels left".into(),
        };
        let first = vec![
            (
                "sprite-rooftop-01".to_owned(),
                "A".to_owned(),
                Some(0.9),
                vec![key.clone()],
            ),
            (
                "sprite-rooftop-02".to_owned(),
                "B".to_owned(),
                None,
                Vec::new(),
            ),
        ];
        let hashes: BTreeMap<String, String> = [
            ("sprite-rooftop-01".to_owned(), "aa".to_owned()),
            ("sprite-rooftop-02".to_owned(), "bb".to_owned()),
        ]
        .into();
        write_checks(t.path(), &first, &hashes).unwrap();
        // A second fit of one cell: its line replaced, the other kept.
        let again = vec![(
            "sprite-rooftop-01".to_owned(),
            "A".to_owned(),
            Some(0.95),
            Vec::new(),
        )];
        write_checks(
            t.path(),
            &again,
            &[("sprite-rooftop-01".to_owned(), "cc".to_owned())].into(),
        )
        .unwrap();
        let text =
            fs::read_to_string(t.path().join(crate::theme_frame_checks::CHECKS_FILE)).unwrap();
        assert!(
            text.starts_with(crate::theme_frame_checks::CHECKS_FORMAT),
            "{text}"
        );
        let read: Vec<_> = text
            .lines()
            .skip(1)
            .filter(|l| !l.starts_with('#'))
            .filter_map(read_line)
            .collect();
        assert_eq!(read.len(), 2, "{text}");
        assert_eq!((read[0].2.as_str(), read[0].3.len()), ("cc", 0), "{text}");
        assert_eq!(read[1].2, "bb", "{text}");
    }

    /// A fit's frame checks take its outline match against `--outline`'s
    /// least, and look for a light rim inside the dark outline only when
    /// `--fit outline` drew one. A picture that fails one goes on the
    /// make-again list with its sheet, cell and what the check saw; one
    /// that passes doesn't (row enhanced-frame-checks).
    #[test]
    fn a_fits_frame_checks_take_its_outline_match() {
        let img = figure(32, 32, [0; 4], [200, 150, 120, 255], (4, 4), (24, 24));
        let mut fits = Fits::default();
        fits.scores.insert("sprite-rooftop-01@3".into(), 0.6);
        let by = FitBy {
            way: FitWay::Model,
            least: 0.8,
        };
        fits.check(
            by,
            "sprite-rooftop-01@3",
            ("sheet-01", "A"),
            &img,
            [8, 8],
            4,
            None,
            None,
        );
        fits.check(
            by,
            "sprite-rooftop-02",
            ("sheet-01", "B"),
            &img,
            [8, 8],
            4,
            None,
            None,
        );
        assert_eq!(fits.again.len(), 1, "{:?}", fits.again);
        let a = &fits.again[0];
        assert_eq!(
            (a.picture.as_str(), a.sheet.as_str(), a.cell.as_str()),
            ("sprite-rooftop-01@3", "sheet-01", "A")
        );
        assert_eq!(a.outline, Some(0.6));
        assert!(
            a.why.len() == 1 && a.why[0].starts_with("outline: "),
            "{:?}",
            a.why
        );
        let c = &fits.checked;
        assert_eq!(
            (c[0].0.as_str(), c[0].1.as_str()),
            ("sprite-rooftop-01@3", "A")
        );
        assert_eq!(c[0].2, Some(0.6));
        assert_eq!(
            c[0].3.iter().map(|f| f.check).collect::<Vec<_>>(),
            ["outline"]
        );
        assert!(c[1].2.is_none() && c[1].3.is_empty(), "{:?}", c[1]);

        // The list keeps what each check saw, and a picture with no outline
        // in the local kit that fails another check.
        let d = tempfile::tempdir().unwrap();
        let mut list = fits.again.clone();
        list.push(Again {
            picture: "sprite-rooftop-03".into(),
            sheet: "sheet-01".into(),
            cell: "C".into(),
            outline: None,
            why: vec!["key: 20 key-colour pixels left".into()],
        });
        write_make_again(d.path(), 0.8, &list).unwrap();
        assert_eq!(read_make_again(d.path()).unwrap(), list);
    }

    fn figure(w: u32, h: u32, bg: [u8; 4], fig: [u8; 4], at: (u32, u32), size: (u32, u32)) -> Rgba {
        let mut img = Rgba::new(w, h);
        img.pixels.fill(bg);
        for y in at.1..at.1 + size.1 {
            for x in at.0..at.0 + size.0 {
                img.set(x, y, fig);
            }
        }
        img
    }

    #[test]
    fn a_figure_fills_the_originals_body_at_the_themes_scale() {
        // A made-up 32 by 32 picture whose original body is 10 by 20 at
        // (11, 8): a cell drawn at 8 pixels a game pixel, the figure 120
        // by 200 cell pixels off its box, fitted at scale 2.
        let cell = clear_background(&figure(
            300,
            300,
            [255, 0, 255, 255],
            [30, 140, 60, 255],
            (40, 60),
            (120, 200),
        ));
        let out = place(
            &cell,
            [10.0, 10.0],
            8.0,
            [32, 32],
            2,
            Some([11, 8, 21, 28]),
            0,
        )
        .unwrap();
        assert_eq!((out.width, out.height), (64, 64));
        let b = opaque_box(&out).unwrap();
        // The figure (15 by 25 game pixels as drawn) at one scale both
        // ways: its height is the body's 20 (40 at scale 2), it stands on
        // the body's bottom (row 28, 56), and is 12 wide (24 at scale 2)
        // about the body's middle (16, 32).
        assert_eq!(b[3], 56, "{b:?}");
        assert!(b[0].abs_diff(20) <= 1 && b[2].abs_diff(44) <= 1, "{b:?}");
        assert!(b[1].abs_diff(16) <= 1, "{b:?}");
        // No key color and no backdrop mixed into an edge.
        for p in out.pixels.iter().filter(|p| p[3] > 0) {
            assert_eq!(*p, [30, 140, 60, 255]);
        }
    }

    #[test]
    fn a_figure_fitted_model_first_keeps_its_edge_and_proportions() {
        // A made-up 32 by 32 picture whose original body is 10 by 20 at
        // (11, 8); the model drew the figure 15 by 15 game pixels (120 by
        // 120 cell pixels at 8 a game pixel), green with a blue edge one
        // game pixel wide: wider for its height than the original (row
        // fit-model-edge).
        let (green, blue) = ([30, 140, 60, 255], [20, 30, 200, 255]);
        let mut cell = figure(300, 300, [255, 0, 255, 255], blue, (40, 60), (120, 120));
        for y in 68..172 {
            for x in 48..152 {
                cell.set(x, y, green);
            }
        }
        let cell = clear_background(&cell);
        let out = place(
            &cell,
            [10.0, 10.0],
            8.0,
            [32, 32],
            2,
            Some([11, 8, 21, 28]),
            0,
        )
        .unwrap();
        let b = opaque_box(&out).unwrap();
        // It stands on the original's feet row (28, 56 at scale 2) at the
        // original's height (20 game pixels, 40), centered on its middle.
        assert_eq!(b[3], 56, "{b:?}");
        assert!((b[3] - b[1]).abs_diff(40) <= 1, "{b:?}");
        assert!((b[0] + b[2]).abs_diff(64) <= 1, "{b:?}");
        // At one scale both ways: as wide as it is tall, as the model drew it.
        assert!((b[2] - b[0]).abs_diff(b[3] - b[1]) <= 1, "{b:?}");
        // Its own edge: the outermost pixels are the model's blue, inside it
        // its green, and nothing darkened or repainted.
        let mid = (b[1] + b[3]) / 2;
        assert_eq!(out.get(b[0], mid), blue);
        assert_eq!(out.get(b[2] - 1, mid), blue);
        assert_eq!(out.get((b[0] + b[2]) / 2, b[1]), blue);
        assert_eq!(out.get((b[0] + b[2]) / 2, mid), green);
        // A pixel across the two is their mean, never darker than both.
        for p in out.pixels.iter().filter(|p| p[3] > 0) {
            assert!(
                (0..3).all(|c| p[c] >= green[c].min(blue[c]) && p[c] <= green[c].max(blue[c])),
                "{p:?}"
            );
        }
        // Fitted model-first (the default), the picture is the one placed,
        // pixel for pixel, and its match with the original's outline (the
        // body as a box) is measured only, under the least listed to make
        // again.
        let mut tones = vec![0u8; 32 * 32];
        for y in 8..28 {
            for x in 11..21 {
                tones[y * 32 + x] = 1;
            }
        }
        let shape = crate::theme_geometry::shape_of(&tones, 32).unwrap();
        let mut fits = Fits::default();
        let kept = fits.fit(
            FitBy::default(),
            out.clone(),
            Some(&shape),
            "sprite-rooftop-01",
            ("sheet-01", "A"),
            [32, 32],
            2,
            true,
        );
        assert_eq!(kept.pixels, out.pixels);
        let share = fits.scores["sprite-rooftop-01"];
        assert!((share - 0.5).abs() < 0.05, "{share}");
        assert_eq!(fits.again.len(), 1);
        assert_eq!(fits.conformed, 0);
    }

    #[test]
    fn a_part_with_a_prop_box_keeps_its_body_under_the_prop() {
        // body-under-prop: a made-up hiker's part whose original holds a
        // lantern in front of its chest. The theme clears the lantern's pens
        // (9) in a box over the chest, clears every pen in a box at the
        // handle, and lays its own lantern over the part (`also`).
        let rules = gp_present::art::ArtRules::read(
            "gp-art 1\n\
             #+ recolor sprite-hiker-07 box=8,10,20,24 9=-\n\
             #+ recolor sprite-hiker-07 box=14,4,24,9 1=- 2=- 3=- 4=- 5=- 6=- 7=- 8=- 9=- 10=- 11=- 12=- 13=- 14=- 15=-\n\
             also sprite-hiker-07 art/obj/lantern.png 32 32 0 0\n",
        )
        .unwrap();
        assert!(drawn_partly(&rules, "sprite-hiker-07"));
        assert!(!drawn_partly(&rules, "sprite-hiker-08"));
        // The original: a body of pen 1 in columns 6 to 25, rows 2 to 31;
        // the lantern of pen 9 over its chest, columns 10 to 17, rows 12
        // to 21. Clear everywhere else.
        let side = gp_look::board::SPRITE_SIZE[0];
        let mut pens = vec![0u8; (side * side) as usize];
        for y in 2..32u32 {
            for x in 6..26u32 {
                let lantern = (10..18).contains(&x) && (12..22).contains(&y);
                pens[(y * side + x) as usize] = if lantern { 9 } else { 1 };
            }
        }
        // The new picture at scale 2: the body drawn solid over the whole
        // sprite, as the model drew it without the lantern.
        let scale = 2;
        let body = [120, 80, 40, 255];
        let mut pic = Rgba::new(side * scale, side * scale);
        pic.pixels.fill(body);
        let out = keep_body(pic, Some(&pens), scale);
        let at = |x: u32, y: u32| out.get(x * scale, y * scale);
        // Outside every box, the body stays.
        assert_eq!(at(7, 28), body);
        assert_eq!(at(24, 3), body);
        // Inside the box of some pens, the body stays at the pens kept and
        // where the original held the lantern: no hole in the chest.
        assert_eq!(at(9, 11), body);
        assert_eq!(at(13, 16), body);
        assert_eq!(at(17, 21), body);
        // Inside the box of every pen, the body stays too: the theme's
        // lantern goes over it.
        assert_eq!(at(18, 6), body);
        // Where the original is clear, the picture is too.
        assert_eq!(at(2, 16)[3], 0);
        assert_eq!(at(28, 6)[3], 0);
        assert_eq!(at(10, 0)[3], 0);
        // Every pixel of the original's outline is the body, and only those.
        for y in 0..side {
            for x in 0..side {
                let solid = pens[(y * side + x) as usize] != 0;
                assert_eq!(at(x, y)[3] == 255, solid, "({x}, {y})");
            }
        }
        // With no pens to go by, the picture as it was.
        let mut pic = Rgba::new(side * scale, side * scale);
        pic.pixels.fill(body);
        let kept = keep_body(pic, None, scale);
        assert!(kept.pixels.iter().all(|p| *p == body));
    }

    #[test]
    fn a_figure_is_brought_to_the_originals_outline() {
        // A made-up 16 by 16 original (theme-fit-conforms-to-the-original-
        // outline): a head of 4 by 3 on a body of 6 by 10, at scale 2.
        let mut tones = vec![0u8; 16 * 16];
        let solid = |x: u32, y: u32| {
            (6..10).contains(&x) && (1..4).contains(&y)
                || (5..11).contains(&x) && (4..14).contains(&y)
        };
        for y in 0..16 {
            for x in 0..16 {
                tones[(y * 16 + x) as usize] = u8::from(solid(x, y));
            }
        }
        let shape = crate::theme_geometry::shape_of(&tones, 16).unwrap();
        assert_eq!(shape[1], "......####......");
        let (red, green, blue) = ([200, 30, 30, 255], [30, 160, 60, 255], [20, 20, 220, 255]);
        // The new figure: the same shape two game pixels right, a hole in
        // its middle, and a blot outside it.
        let mut pic = Rgba::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                if x >= 4 && solid((x - 4) / 2, y / 2) {
                    pic.set(x, y, if y < 8 { red } else { green });
                }
            }
        }
        for (x, y) in [(20, 16), (21, 16), (20, 17), (21, 17)] {
            pic.set(x, y, [0, 0, 0, 0]);
        }
        for y in 28..30 {
            for x in 0..3 {
                pic.set(x, y, blue);
            }
        }
        let c = conform(&pic, &shape, [16, 16], 2, true).unwrap();
        // Moved onto the outline, it holds just the outline's pixels, in
        // the figure's colors, the hole filled from its nearest; its edge
        // is a dark line in a shade of the color inside it.
        let dark = |c: [u8; 4]| [c[0] / 3, c[1] / 3, c[2] / 3, 255];
        let inside = |x: u32, y: u32| x < 32 && y < 32 && solid(x / 2, y / 2);
        for y in 0..32 {
            for x in 0..32 {
                let p = c.img.get(x, y);
                if solid(x / 2, y / 2) {
                    let edge = x == 0
                        || y == 0
                        || !inside(x - 1, y)
                        || !inside(x + 1, y)
                        || !inside(x, y - 1)
                        || !inside(x, y + 1);
                    if edge {
                        assert!(p == dark(red) || p == dark(green), "({x}, {y}) {p:?}");
                    } else {
                        assert!(p == red || p == green, "({x}, {y}) {p:?}");
                    }
                } else {
                    assert_eq!(p[3], 0, "({x}, {y}) is outside the outline");
                }
            }
        }
        assert!(c.outline > 0.95, "{}", c.outline);
        // Left where it was fitted, it matched less; and a figure of
        // another shape (a thin pole) is under the least match.
        let still = conform(&pic, &shape, [16, 16], 2, false).unwrap();
        assert!(still.outline < 0.7, "{}", still.outline);
        let mut pole = Rgba::new(32, 32);
        for y in 2..28 {
            for x in 15..17 {
                pole.set(x, y, green);
            }
        }
        let p = conform(&pole, &shape, [16, 16], 2, true).unwrap();
        assert!(p.outline < 0.8, "{}", p.outline);
        let mut fits = Fits::default();
        let _ = fits.fit(
            FitBy {
                way: FitWay::Outline,
                least: 0.8,
            },
            pole,
            Some(&shape),
            "sprite-hilltop-01",
            ("sheet-01", "C"),
            [16, 16],
            2,
            true,
        );
        assert_eq!(
            fits.again.len(),
            1,
            "a picture under --outline is listed to make again"
        );
        assert_eq!(
            (fits.again[0].sheet.as_str(), fits.again[0].cell.as_str()),
            ("sheet-01", "C")
        );
        // A shape of another size is no outline for the picture.
        assert!(conform(&pic, &shape, [8, 8], 4, true).is_none());
    }

    #[test]
    fn the_make_again_list_is_kept_in_the_sheets_folder() {
        // Row enhance-reruns-from-fit: a fit under the least lists each
        // picture with its cell; a later fit clears a picture that matches,
        // gives one that still doesn't its new match, and keeps one it
        // didn't fit.
        let d = tempfile::tempdir().unwrap();
        let again = |p: &str, cell: &str, v: f64| Again {
            picture: p.into(),
            sheet: "sheet-01".into(),
            cell: cell.into(),
            outline: Some(v),
            why: Vec::new(),
        };
        assert!(read_make_again(d.path()).unwrap().is_empty());
        let first = vec![
            again("sprite-rooftop-24", "B", 0.34),
            again("sprite-rooftop-22", "A", 0.68),
            again("sprite-rooftop-30", "D", 0.5),
        ];
        let seen: BTreeSet<String> = first.iter().map(|a| a.picture.clone()).collect();
        write_make_again(d.path(), 0.8, &merge_again(Vec::new(), &seen, &first)).unwrap();
        let read = read_make_again(d.path()).unwrap();
        let cells: Vec<&str> = read.iter().map(|a| a.cell.as_str()).collect();
        assert_eq!(
            cells,
            ["A", "B", "D"],
            "the list is in sheet and cell order"
        );

        // B made again matches now; A made again is still under; D wasn't
        // fitted this time.
        let seen: BTreeSet<String> = ["sprite-rooftop-24", "sprite-rooftop-22"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let now = vec![again("sprite-rooftop-22", "A", 0.75)];
        let list = merge_again(read, &seen, &now);
        write_make_again(d.path(), 0.8, &list).unwrap();
        assert_eq!(
            read_make_again(d.path()).unwrap(),
            vec![
                again("sprite-rooftop-22", "A", 0.75),
                again("sprite-rooftop-30", "D", 0.5)
            ]
        );

        // Everything matches: the file goes.
        let seen: BTreeSet<String> = list.iter().map(|a| a.picture.clone()).collect();
        write_make_again(d.path(), 0.8, &merge_again(list, &seen, &[])).unwrap();
        assert!(!d.path().join(MAKE_AGAIN).exists());

        // A list of another format is refused, not read as empty.
        fs::write(
            d.path().join(MAKE_AGAIN),
            r#"{"format": "gp-make-again 9", "pictures": []}"#,
        )
        .unwrap();
        assert!(read_make_again(d.path()).is_err());
    }

    #[test]
    fn a_pixel_is_solid_when_half_its_area_is_figure() {
        // A figure 3 cell pixels wide at 4 cell pixels a picture pixel:
        // the picture pixel it covers three quarters of is solid, and one
        // a quarter covered is clear.
        let mut src = Rgba::new(8, 4);
        for y in 0..4 {
            for x in 1..4 {
                src.set(x, y, [200, 0, 0, 255]);
            }
            src.set(4, y, [200, 0, 0, 255]);
        }
        assert_eq!(footprint(&src, 0.0, 0.0, 4.0), Some([200, 0, 0, 255]));
        assert_eq!(footprint(&src, 4.0, 0.0, 4.0), None);
    }

    #[test]
    fn a_picture_drawn_on_the_enhance_grid_comes_back_from_fit_pixel_for_pixel() {
        use crate::theme_generate::{pixel_grid, theme_scale};
        // A theme of scale 2, a piece of 30 by 45 game pixels sent at 4
        // pixels each, made into 1024 by 1536.
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("theme")).unwrap();
        fs::write(
            t.path().join("theme").join("art.txt"),
            "gp-art 1\nscale 2\n",
        )
        .unwrap();
        let scale = theme_scale(Some(t.path()));
        assert_eq!(scale, 2);
        assert_eq!(theme_scale(None), 1);
        let grid = pixel_grid((120, 180), 4, (1024, 1536), scale);
        assert_eq!(grid.cells, [60, 90]);
        let prompt = "@orig is rooftop's art. {grid}".replace("{grid}", &grid.words());
        assert!(
            prompt.contains("60 by 90 art pixels")
                && prompt.contains("17.07 by 17.07 output pixels")
                && prompt.contains("2 by 2 art pixels"),
            "{prompt}"
        );
        // The art: 3 by 3 blocks of colours far apart, some clear.
        let colour = |x: u32, y: u32| {
            let (bx, by) = (x / 3, y / 3);
            if (bx + by) % 5 == 0 {
                [0, 0, 0, 0]
            } else {
                [
                    (bx * 40 % 256) as u8,
                    (by * 25 % 256) as u8,
                    ((bx + by) * 60 % 256) as u8,
                    255,
                ]
            }
        };
        // Drawn exactly on the grid, each art pixel 17.07 output pixels, so
        // its edges fall inside output pixels.
        let mut pic = Rgba::new(1024, 1536);
        for y in 0..pic.height {
            for x in 0..pic.width {
                let (cx, cy) = (
                    (f64::from(x) / grid.px) as u32,
                    (f64::from(y) / grid.px) as u32,
                );
                pic.set(x, y, colour(cx.min(59), cy.min(89)));
            }
        }
        let got = place(
            &pic,
            [0.0, 0.0],
            grid.px * f64::from(scale),
            [30, 45],
            scale,
            None,
            0,
        )
        .unwrap();
        assert_eq!((got.width, got.height), (60, 90));
        let wrong: Vec<_> = (0..90)
            .flat_map(|y| (0..60).map(move |x| (x, y)))
            .filter(|&(x, y)| got.get(x, y) != colour(x, y))
            .collect();
        assert!(
            wrong.is_empty(),
            "{} of 5400 pixels differ, first {:?}: {:?} for {:?}",
            wrong.len(),
            wrong[0],
            got.get(wrong[0].0, wrong[0].1),
            colour(wrong[0].0, wrong[0].1)
        );
    }

    #[test]
    fn the_record_names_the_home_not_its_folder() {
        let home = Path::new("/home/someone/.gameprinter");
        let p = home.join("work/themes/x/sheets/sheets.json");
        let s = home_form(&p, home);
        assert_eq!(s, "$GP_HOME/work/themes/x/sheets/sheets.json");
        assert_eq!(sheets_path(&s, home), p);
        assert_eq!(art_file("frame-1-0.png"), "art/frame-1-0.png");
        assert_eq!(art_file("sprite-cab-4d"), "art/sprite-cab-4d.png");
    }

    /// A part fitted only under `#+ with` lines (a guest's fist on the
    /// glass sprite) keeps its bank's clear-all recolor as a line: every
    /// other guest of the bank still shows the board's sprite there, and the
    /// note let the board's glass show (owner 2026-12-04).
    #[test]
    fn a_part_fitted_under_with_lines_keeps_its_recolor_line() {
        let clear = "#+ recolor sprite-guest-24@1 1=- 2=- 3=- 4=- 5=- 6=- 7=- 8=- 9=- 10=- 11=- 12=- 13=- 14=- 15=-";
        let old = format!("gp-art 1\nscale 2\n{clear}\n");
        let drawn: BTreeMap<String, ([u32; 2], [i64; 2])> =
            [("sprite-guest-24@1".to_owned(), ([32, 32], [0, 0]))]
                .into_iter()
                .collect();
        let files: BTreeMap<String, String> = drawn
            .keys()
            .map(|n| (n.clone(), art_file(&n.replace('@', "-bank"))))
            .collect();
        let with_of: BTreeMap<String, Vec<String>> = [(
            "sprite-guest-24@1".to_owned(),
            vec!["sprite-guest-3d@1".to_owned()],
        )]
        .into_iter()
        .collect();
        let fitted = fitted_rules(&old, true, 2, &drawn, &files, &with_of, &[], true).unwrap();
        assert!(fitted.lines().any(|l| l == clear), "{fitted}");
        assert!(!fitted.contains(FIT_CUT), "{fitted}");
        assert!(
            fitted
                .lines()
                .any(|l| l.starts_with("#+ with sprite-guest-3d@1 pic sprite-guest-24@1 ")),
            "{fitted}"
        );
    }

    /// A refit of a guest whose `#+ with` list names another guest's body
    /// writes its own lines again (its part's picture, the glass copied from
    /// the plain `also` line) and leaves the other guest's lines that draw
    /// other pictures in the same part (his beer, written by hand) as they
    /// are (owner 2026-12-04: a fit took a guest's beer lines off).
    #[test]
    fn a_refit_keeps_another_guests_lines_on_the_same_part() {
        let beer = "#+ with sprite-guest-31@0 also sprite-guest-24@0 art/drink/beer-6.png 48 32 -32 0 from=0 to=7";
        let old = format!(
            "gp-art 1\nscale 2\nalso sprite-guest-24 art/drink/glass.png 48 32 -32 0\n#+ with sprite-guest-31@0 sprite-guest-7e@0 pic sprite-guest-24@0 art/sprite-guest-24-bank0.png 32 32 0 0\n#+ with sprite-guest-31@0 sprite-guest-7e@0 also sprite-guest-24@0 art/drink/glass.png 48 32 -32 0\n{beer}\n"
        );
        let drawn: BTreeMap<String, ([u32; 2], [i64; 2])> =
            [("sprite-guest-24@0".to_owned(), ([32, 32], [0, 0]))]
                .into_iter()
                .collect();
        let files: BTreeMap<String, String> = drawn
            .keys()
            .map(|n| (n.clone(), art_file(&n.replace('@', "-bank"))))
            .collect();
        let with_of: BTreeMap<String, Vec<String>> = [(
            "sprite-guest-24@0".to_owned(),
            vec![
                "sprite-guest-31@0".to_owned(),
                "sprite-guest-7e@0".to_owned(),
            ],
        )]
        .into_iter()
        .collect();
        let fitted = fitted_rules(&old, true, 2, &drawn, &files, &with_of, &[], true).unwrap();
        assert!(fitted.lines().any(|l| l == beer), "{fitted}");
        let count = |needle: &str| fitted.lines().filter(|l| l.contains(needle)).count();
        assert_eq!(count("pic sprite-guest-24@0 "), 1, "{fitted}");
        assert_eq!(
            count("also sprite-guest-24@0 art/drink/glass.png"),
            1,
            "{fitted}"
        );
    }

    /// GitHub issue 137: a fit under a colour bank leaves the code's own
    /// `pic` line and every `#+ recolor` line of the code as they are,
    /// since they are the other banks' use of it, and writes no cut note.
    /// A plain fit of the same code takes its recolor lines off and keeps
    /// each as a note, as before: the new picture already holds the cut.
    #[test]
    fn a_banked_fit_cuts_no_recolor_line_of_its_code() {
        let old = "gp-art 1\nscale 2\npic sprite-guest-1a art/old.png 32 32 0 0\n#+ recolor sprite-guest-1a box=1,1,4,4 9=-\n#+ recolor sprite-guest-1a box=8,8,12,12 9=-\npic sprite-barrel-07 art/barrel.png 32 32 0 0\n";
        let fit = |name: &str| {
            let drawn: BTreeMap<String, ([u32; 2], [i64; 2])> =
                [(name.to_owned(), ([32, 32], [0, 0]))]
                    .into_iter()
                    .collect();
            let files: BTreeMap<String, String> = drawn
                .keys()
                .map(|n| (n.clone(), art_file(&n.replace('@', "-bank"))))
                .collect();
            fitted_rules(old, true, 2, &drawn, &files, &BTreeMap::new(), &[], true).unwrap()
        };
        let banked = fit("sprite-guest-1a@3");
        for kept in old.lines() {
            assert!(banked.lines().any(|l| l == kept), "{kept}: {banked}");
        }
        assert!(!banked.contains(FIT_CUT), "{banked}");
        let new: Vec<&str> = banked
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with("# ") && !old.lines().any(|o| o == *l))
            .collect();
        assert_eq!(
            new,
            ["pic sprite-guest-1a@3 art/sprite-guest-1a-bank3.png 32 32 0 0"]
        );

        // A second character with the same code in another bank: its fit
        // adds its own line and leaves the first's as it is.
        let drawn: BTreeMap<String, ([u32; 2], [i64; 2])> =
            [("sprite-guest-1a@0".to_owned(), ([32, 32], [0, 0]))]
                .into_iter()
                .collect();
        let files: BTreeMap<String, String> = drawn
            .keys()
            .map(|n| (n.clone(), art_file(&n.replace('@', "-bank"))))
            .collect();
        let both = fitted_rules(
            &banked,
            true,
            2,
            &drawn,
            &files,
            &BTreeMap::new(),
            &[],
            true,
        )
        .unwrap();
        for kept in old.lines().chain([
            "pic sprite-guest-1a@3 art/sprite-guest-1a-bank3.png 32 32 0 0",
            "pic sprite-guest-1a@0 art/sprite-guest-1a-bank0.png 32 32 0 0",
        ]) {
            assert!(both.lines().any(|l| l == kept), "{kept}: {both}");
        }
        assert!(!both.contains(FIT_CUT), "{both}");

        let plain = fit("sprite-guest-1a");
        assert!(!plain.contains("#+ recolor"), "{plain}");
        for note in [
            "# fit-cut recolor sprite-guest-1a box=1,1,4,4 9=-",
            "# fit-cut recolor sprite-guest-1a box=8,8,12,12 9=-",
        ] {
            assert!(plain.lines().any(|l| l == note), "{note}: {plain}");
        }
        assert!(!plain.contains("art/old.png"), "{plain}");
    }

    /// A frame of a code in one colour bank is fitted under its banked
    /// name, its code's own picture in the other banks kept, and a plain
    /// frame under the code's name as before (row
    /// board-picture-by-colour-bank).
    #[test]
    fn a_banked_frame_is_fitted_under_its_banked_name() {
        let old = "gp-art 1\nscale 2\npic sprite-player-1e art/old.png 32 32 0 0\n#+ recolor sprite-player-1e 3=-\npic sprite-player-1f art/old-1f.png 32 32 0 0\n";
        let drawn: BTreeMap<String, ([u32; 2], [i64; 2])> = [
            ("sprite-player-1e@0".to_owned(), ([32, 32], [0, 0])),
            ("sprite-player-1f".to_owned(), ([32, 40], [0, -8])),
        ]
        .into_iter()
        .collect();
        let files: BTreeMap<String, String> = drawn
            .keys()
            .map(|n| (n.clone(), art_file(&n.replace('@', "-bank"))))
            .collect();
        assert_eq!(
            files["sprite-player-1e@0"],
            "art/sprite-player-1e-bank0.png"
        );
        let text = fitted_rules(old, true, 2, &drawn, &files, &BTreeMap::new(), &[], true).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines.contains(&"pic sprite-player-1e@0 art/sprite-player-1e-bank0.png 32 32 0 0"),
            "{text}"
        );
        assert!(
            lines.contains(&"pic sprite-player-1f art/sprite-player-1f.png 32 40 0 -8"),
            "{text}"
        );
        // The code's own picture and recolour hold in its other banks.
        assert!(
            lines.contains(&"pic sprite-player-1e art/old.png 32 32 0 0"),
            "{text}"
        );
        assert!(lines.contains(&"#+ recolor sprite-player-1e 3=-"), "{text}");
        assert!(!text.contains("old-1f.png"), "{text}");
        // The banked picture's body and outline are its code's.
        let bodies: BTreeMap<String, u8> =
            [("sprite-player-1e".to_owned(), 7)].into_iter().collect();
        assert_eq!(by_name(&bodies, "sprite-player-1e@0"), Some(&7));
        assert_eq!(by_name(&bodies, "sprite-player-1f@0"), None);
    }

    /// A banked part several cast members share is written with its `#+
    /// with` line, in place of the one an earlier fit wrote, and its
    /// banked `also` copies hold in the same figure (rows
    /// board-picture-by-colour-bank and pic-for-a-shared-part-by-its-figure).
    #[test]
    fn a_shared_banked_part_is_fitted_with_its_figures_with_line() {
        let old = "gp-art 1\nscale 2\nalso sprite-guest-22 art/mug.png 8 8 0 0\n#+ with sprite-guest-1e@3 pic sprite-guest-22@3 art/old.png 16 16 0 0\n";
        let drawn: BTreeMap<String, ([u32; 2], [i64; 2])> =
            [("sprite-guest-22@3".to_owned(), ([16, 16], [0, 0]))]
                .into_iter()
                .collect();
        let files: BTreeMap<String, String> = drawn
            .keys()
            .map(|n| (n.clone(), art_file(&n.replace('@', "-bank"))))
            .collect();
        let with_of: BTreeMap<String, Vec<String>> = [(
            "sprite-guest-22@3".to_owned(),
            vec![
                "sprite-guest-1e@3".to_owned(),
                "sprite-guest-1f@3".to_owned(),
            ],
        )]
        .into_iter()
        .collect();
        let text = fitted_rules(old, true, 2, &drawn, &files, &with_of, &[], true).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(!text.contains("art/old.png"), "{text}");
        assert!(
            lines.contains(&"#+ with sprite-guest-1e@3 sprite-guest-1f@3 pic sprite-guest-22@3 art/sprite-guest-22-bank3.png 16 16 0 0"),
            "{text}"
        );
        assert!(
            lines.contains(&"#+ with sprite-guest-1e@3 sprite-guest-1f@3 also sprite-guest-22@3 art/mug.png 8 8 0 0"),
            "{text}"
        );
    }
}
