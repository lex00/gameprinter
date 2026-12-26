//! `gp theme fit` (docs/theme-kit.md, "Fitting"): art made elsewhere, by
//! slot id in a folder or as filled grids from `gp theme sheet`, fitted to
//! a game's slots.
//!
//! Each frame goes through the same steps, from the research note
//! `asset-generation.md`, 2(e):
//!
//! | Step | What |
//! |---|---|
//! | Background | Clear where the picture has alpha; else, on a key (magenta) ground, a flood from the edges over key-like pixels and the key itself (each channel within 24) wherever it is; or else a flood from the edges over the edge's most common color (within 40). A figure's own colors near the ground are kept inside its outline |
//! | Figure | The opaque pixels' box. One scale per slot (the largest any frame needs, never smaller than the sheet's box), so every frame keeps the same size |
//! | Place | By the anchor: a sheet cell's figure keeps its place against the cell's box and line; a loose picture's stands on the slot's bottom, centered |
//! | Downscale | Area averaging: a slot pixel is opaque when half its footprint is, colored by the mean of the opaque pixels in it |
//! | Clean | Lone opaque pixels dropped |
//! | Tones | One split by lightness for all the slot's frames (the 2nd and 98th percentiles of the slot's lightness in thirds), so a color keeps its tone from frame to frame |

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use gp_mcp::layers::{nearest_pen, pen_distance};
use gp_theme::color::Rgb;
use gp_theme::format::{SoundReplace, sha256_hex};
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;
use crate::theme_kit::{Banks, Kit, Local};
use crate::theme_paper::{
    few_colors, paper_tones, restyle, rgba_pix, scale_to, tone_rules, write_file,
};
use crate::theme_sheet::Manifest;

/// A picture scaled to `w` by `h` by area averaging: each target pixel
/// takes the mean of the source pixels it covers, alpha too.
pub fn area_scale(img: &Rgba, w: u32, h: u32) -> Rgba {
    let mut out = Rgba::new(w, h);
    if img.width == 0 || img.height == 0 || w == 0 || h == 0 {
        return out;
    }
    for ty in 0..h {
        let y0 = ty * img.height / h;
        let y1 = ((ty + 1) * img.height / h).max(y0 + 1);
        for tx in 0..w {
            let x0 = tx * img.width / w;
            let x1 = ((tx + 1) * img.width / w).max(x0 + 1);
            let (mut sum, mut n, mut a) = ([0u64; 3], 0u64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = img.get(x, y);
                    a += u64::from(p[3]);
                    n += 1;
                    for k in 0..3 {
                        sum[k] += u64::from(p[k]) * u64::from(p[3]);
                    }
                }
            }
            let alpha = a / n.max(1);
            let c = if a > 0 {
                [0, 1, 2].map(|k| (sum[k] / a) as u8)
            } else {
                [0, 0, 0]
            };
            out.set(tx, ty, [c[0], c[1], c[2], alpha as u8]);
        }
    }
    out
}

/// Whether a color reads as the key color: strong red and blue, little
/// green (the sheet's magenta, its box and line, and a model's drift).
/// Wide, so it clears only through the flood from the edges: a figure's
/// own pink or purple inside its outline is kept
/// (theme-fit-refuses-a-colour-distance-key).
pub fn is_key(p: [u8; 4]) -> bool {
    p[0] > 150 && p[2] > 150 && p[1] < 110 && p[0].abs_diff(p[2]) < 90
}

/// How far each channel of a pixel may be from the sheet's key and still be
/// the key wherever it is: a hole of plain ground the flood can't reach.
pub const KEY_EXACT: u8 = 24;

/// Whether a pixel is the sheet's key itself, each channel within
/// [`KEY_EXACT`] of it.
pub fn is_exact_key(p: [u8; 4]) -> bool {
    let k = crate::theme_sheet::KEY;
    (0..3).all(|i| p[i].abs_diff(k[i]) <= KEY_EXACT)
}

/// The picture with its background clear: alpha when it has any; else,
/// when its edge is mostly key, a flood from the edges over key-like
/// pixels and the key itself wherever it is; else a flood from the edges
/// over what is near the edge's most common color.
pub fn clear_background(img: &Rgba) -> Rgba {
    let mut out = img.clone();
    if img.pixels.iter().any(|p| p[3] < 128) {
        for p in &mut out.pixels {
            if p[3] < 128 {
                *p = [0; 4];
            } else {
                p[3] = 255;
            }
        }
        return out;
    }
    let edge = edge_of(img);
    let keyed = edge.iter().filter(|(x, y)| is_key(img.get(*x, *y))).count();
    if keyed * 2 > edge.len() {
        let mut out = flood_from_edges(img, is_key);
        for p in &mut out.pixels {
            if is_exact_key(*p) {
                *p = [0; 4];
            }
        }
        return out;
    }
    // The edge's most common color, and a flood over what is near it.
    let Some(bg) = edge_color(img) else {
        return out;
    };
    flood_from_edges(img, |p| near_color(p, bg, 40))
}

/// A cell a paste filled (`theme_generate::paste`), cut from its sheet,
/// with its ground clear. The paste wrote the sheet's key itself round a
/// figure whose own ground it had cleared already, so only the key itself
/// is ground here, wherever it is; a picture with alpha keeps it. No flood
/// over key-like pixels as [`clear_background`] makes for a sheet a model
/// drew: that one walks in from the cell's ground through a pink or purple
/// figure wherever its dark outline has a gap.
pub fn clear_pasted(img: &Rgba) -> Rgba {
    let mut out = img.clone();
    for p in &mut out.pixels {
        if p[3] < 128 || is_exact_key(*p) {
            *p = [0; 4];
        } else {
            p[3] = 255;
        }
    }
    out
}

/// How near the ground's colour (the distance in RGB) a pixel of a made
/// picture is ground to the flood from the edges.
pub const GROUND_NEAR: i32 = 40;
/// The flood also follows a ground that shades off (a model's lighter
/// corner): through a pixel this near the ground's colour that is within
/// [`GROUND_STEP`] of the ground pixel beside it.
const GROUND_FAR: i32 = 100;
const GROUND_STEP: i32 = 12;
/// A pocket is ground shut in by the figure, which a model paints flat
/// and in a shade a little off the ground round the figure: a patch of
/// [`POCKET_LEAST`] joined pixels or more within [`POCKET_NEAR`] of the
/// ground, whose middle pixel (by its distance) is within [`POCKET_MID`]
/// of it, half of which or more are within [`POCKET_FLAT`] of the patch's
/// own middle colour, and whose middle colour is as bright as the ground
/// (its strongest channel no more than [`POCKET_DIM`] under the
/// ground's). A patch that fails one of the three is the figure's: a
/// highlight that runs towards the ground's colour.
///
/// The numbers were set on 290 picked pictures of one theme
/// (2026-12-08). The grounds shut in a racket's strings, a safety pin and
/// between an arm and a ball had their middle 33 to 49 from the ground
/// round the figure, nine tenths of their pixels flat, and were at most 6
/// dimmer than it. The rim light on a purple hat on magenta had its
/// middle 46 to 55 away, and each patch of it was either further than 49,
/// uneven or 13 dimmer and more.
pub const POCKET_NEAR: i32 = 56;
const POCKET_MID: i32 = 50;
const POCKET_FLAT: i32 = 12;
const POCKET_DIM: u8 = 8;
const POCKET_LEAST: usize = 8;
/// How near the ground a pose was sent on an edge pixel is one of that
/// ground's, and the share of the edge that must be for the picture to be
/// on it.
const SENT_NEAR: i32 = 110;
/// A model also paints the ground it shuts in lit or shaded, well off the
/// ground round the figure (GitHub issue 237: redpin's safety pin on green
/// held 1,400 to 1,650 pixels in each of four pictures, 22 dimmer than the
/// ground and 32 to 56 from it). Such a patch is the ground's when its
/// pixels have the ground's hue: within [`HUE_NEAR`] degrees of the
/// ground's as the picture paints it, a strong colour (its spread, the
/// strongest channel less the weakest, at least [`HUE_SAT`] hundredths of
/// its strongest) and not dark (its strongest channel [`HUE_LIGHT`] or
/// more). That is by hue, so it is done only for a character whose own
/// colours are all far from the ground he was sent on: each at least
/// [`OWN_APART`] from it by the distance `--ground` picks a ground by
/// (`gp_mcp::layers::pen_distance`), no nearer than black or white is to
/// any of the grounds, and sent on a ground his layer names; and a pixel
/// goes only when it is nearer the ground's colour than any of his own.
/// Magenta is every character's ground unless his layer names another, so
/// it says nothing of his colours (a purple hat's rim light on it has the
/// hue of a pocket), and its pockets stay [`POCKET_NEAR`]'s.
const HUE_NEAR: i32 = 24;
const HUE_SAT: u32 = 35;
const HUE_LIGHT: u8 = 112;
pub const OWN_APART: u32 = 255;
/// A pixel of the figure within [`TINT_NEAR`] pixels of a pocket cleared by
/// hue, whose ground's channels lead its others by more than
/// [`TINT_LEAD`], has that lead taken off them: the ground's tint the model
/// blends into the figure round a pocket.
const TINT_NEAR: u32 = 2;
const TINT_LEAD: u8 = 12;
/// A model asked for soft shadows also casts the figure's shadow on the
/// ground, a darker shade of it beside the figure (the 2026-12-09 pick of a
/// blue guest sent on green: 3,140 pixels of green from 57 to 135 bright
/// under his legs, which the fit drew as a green strip under him). For a
/// figure with no colour near the ground ([`OWN_APART`]), a patch of the
/// ground's hue ([`HUE_NEAR`], [`HUE_SAT`]), at any brightness, joined to
/// the ground the flood cleared, goes when each of its pixels is nearer
/// the ground's colour darkened to its own brightness than any of the
/// figure's colours, and the patch is thick: it holds a square
/// [`SHADOW_CORE`] pixels each way from one of its pixels. The rim along the
/// outline, a pixel or three wide, stays the caller's.
const SHADOW_CORE: u32 = 3;

/// A made picture with its ground cleared ([`clear_ground`]), and what was
/// cleared.
#[derive(Debug, Clone)]
pub struct Grounded {
    pub img: Rgba,
    /// The ground's colour as the picture has it; None for a picture with
    /// alpha of its own, or with no edge.
    pub ground: Option<[u8; 3]>,
    /// The pixels left: the figure.
    pub figure: usize,
    /// The pixels cleared in pockets, ground the flood from the edges
    /// didn't reach.
    pub pockets: usize,
    /// The pixels of the figure within [`POCKET_NEAR`] of the ground, in
    /// patches large enough for a pocket that were kept as the figure's
    /// own: where to look when ground shows in a fitted picture.
    pub left: usize,
}

/// A made picture (a pose's candidate, as the model returned it) with its
/// ground clear. `sent` is the colour of the ground it was sent on, when
/// that is known, and `own` the character's own colours (his original's,
/// [`own_colours`]); the ground is found in the picture itself, since a
/// model paints the ground in a shade of its own:
///
/// 1. A picture with alpha of its own keeps it ([`clear_background`]).
/// 2. The ground's colour is the commonest colour of the picture's edge
///    among the edge pixels near `sent`, when a twentieth of the edge or
///    more is near it; else the commonest colour of the edge.
/// 3. A flood from the edges clears every pixel within [`GROUND_NEAR`] of
///    that colour, following a ground that shades off.
/// 4. Ground the figure shuts in is cleared wherever it is: each pocket
///    ([`POCKET_NEAR`]).
/// 5. When `own` is far from `sent` ([`OWN_APART`]), a pocket the model lit
///    or shaded is cleared too, by the ground's hue ([`HUE_NEAR`]), and the
///    pixels beside it lose the ground's tint ([`TINT_LEAD`]), and so is
///    the shadow the figure casts on the ground ([`SHADOW_CORE`]).
///
/// Only step 5 goes by hue, and only for a figure with no colour near the
/// ground, so a pink or purple figure on magenta keeps its pinks, a green
/// one on green keeps its greens, and one on green loses nothing to a rule
/// about magenta. The soft rim between the figure and the cleared ground
/// is the caller's (`theme_ops::strip_rim`, with [`Grounded::ground`]).
pub fn clear_ground(img: &Rgba, sent: Option<[u8; 3]>, own: &[[u8; 3]]) -> Grounded {
    let count = |g: &Rgba| g.pixels.iter().filter(|p| p[3] >= 128).count();
    if img.pixels.iter().any(|p| p[3] < 128) {
        let out = clear_background(img);
        return Grounded {
            figure: count(&out),
            img: out,
            ground: None,
            pockets: 0,
            left: 0,
        };
    }
    let Some(bg) = ground_color(img, sent) else {
        return Grounded {
            img: img.clone(),
            ground: None,
            figure: img.pixels.len(),
            pockets: 0,
            left: 0,
        };
    };
    let (w, h) = (img.width, img.height);
    let at = |x: u32, y: u32| (y * w + x) as usize;
    let near = |p: [u8; 4], tol: i32| near_color(p, bg, tol);
    let mut out = img.clone();
    // The flood: from each edge pixel that is ground, to a neighbour that
    // is ground, or nearly and close to the pixel it is reached from.
    let mut gone = vec![false; img.pixels.len()];
    let mut stack: Vec<(u32, u32)> = edge_of(img)
        .into_iter()
        .filter(|(x, y)| near(img.get(*x, *y), GROUND_NEAR))
        .collect();
    for (x, y) in &stack {
        gone[at(*x, *y)] = true;
    }
    while let Some((x, y)) = stack.pop() {
        let from = img.get(x, y);
        let mut to = |nx: u32, ny: u32| {
            let i = at(nx, ny);
            if gone[i] {
                return;
            }
            let p = img.get(nx, ny);
            if near(p, GROUND_NEAR)
                || (near(p, GROUND_FAR) && near_color(p, [from[0], from[1], from[2]], GROUND_STEP))
            {
                gone[i] = true;
                stack.push((nx, ny));
            }
        };
        if x > 0 {
            to(x - 1, y);
        }
        if y > 0 {
            to(x, y - 1);
        }
        if x + 1 < w {
            to(x + 1, y);
        }
        if y + 1 < h {
            to(x, y + 1);
        }
    }
    // The pockets: each joined patch near the ground's colour that the
    // flood didn't reach.
    let flooded = gone.clone();
    let mut pockets = 0;
    let mut kept: Vec<usize> = Vec::new();
    let take: Vec<bool> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| !gone[at(x, y)] && near(img.get(x, y), POCKET_NEAR))
        .collect();
    for patch in joined(w, h, &take) {
        if patch.len() < POCKET_LEAST {
            continue;
        }
        if is_pocket(img, &patch, bg) {
            pockets += patch.len();
            for (x, y) in patch {
                gone[at(x, y)] = true;
            }
        } else {
            kept.extend(patch.iter().map(|(x, y)| at(*x, *y)));
        }
    }
    // The pockets the model lit or shaded, by the ground's hue, for a
    // figure with no colour near the ground he was sent on.
    let by_hue = sent.filter(|s| {
        !own.is_empty()
            && *s != gp_mcp::layers::GROUNDS[0].1
            && near_color([bg[0], bg[1], bg[2], 255], *s, SENT_NEAR)
            && own.iter().all(|p| pen_distance(*p, *s) >= OWN_APART)
    });
    if let (Some(s), Some(hue)) = (by_hue, hue_of(bg)) {
        let take: Vec<bool> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let p = img.get(x, y);
                let c = [p[0], p[1], p[2]];
                !gone[at(x, y)]
                    && hue_of(c).is_some_and(|(h, sat, light)| {
                        hue_apart(h, hue.0) <= HUE_NEAR && sat >= HUE_SAT && light >= HUE_LIGHT
                    })
                    && pen_distance(c, bg) < nearest_pen(own, c)
            })
            .collect();
        // Only a patch the figure shuts in all round: one beside the
        // ground the flood cleared, or at the picture's edge, is the soft
        // rim along the figure's outline, the caller's to strip.
        let mut pocket = vec![false; gone.len()];
        for patch in joined(w, h, &take) {
            let open = patch.iter().any(|(x, y)| {
                let (x, y) = (*x, *y);
                x == 0
                    || y == 0
                    || x + 1 == w
                    || y + 1 == h
                    || flooded[at(x - 1, y)]
                    || flooded[at(x + 1, y)]
                    || flooded[at(x, y - 1)]
                    || flooded[at(x, y + 1)]
            });
            if patch.len() < POCKET_LEAST || open {
                continue;
            }
            pockets += patch.len();
            for (x, y) in patch {
                gone[at(x, y)] = true;
                pocket[at(x, y)] = true;
            }
        }
        // The figure's shadow cast on the ground: thick patches of the
        // ground's hue, darker, beside the cleared ground.
        let shade = |c: [u8; 3]| {
            let k = f64::from(c.iter().copied().max().unwrap_or(0))
                / f64::from(bg.iter().copied().max().unwrap_or(0).max(1));
            bg.map(|v| (f64::from(v) * k).round().min(255.0) as u8)
        };
        let cast: Vec<bool> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let p = img.get(x, y);
                let c = [p[0], p[1], p[2]];
                !gone[at(x, y)]
                    && hue_of(c).is_some_and(|(h, sat, _)| {
                        hue_apart(h, hue.0) <= HUE_NEAR && sat >= HUE_SAT
                    })
                    && pen_distance(c, shade(c)) < nearest_pen(own, c)
            })
            .collect();
        let core = |x: u32, y: u32| {
            x >= SHADOW_CORE
                && y >= SHADOW_CORE
                && x + SHADOW_CORE < w
                && y + SHADOW_CORE < h
                && (y - SHADOW_CORE..=y + SHADOW_CORE)
                    .all(|ny| (x - SHADOW_CORE..=x + SHADOW_CORE).all(|nx| cast[at(nx, ny)]))
        };
        for patch in joined(w, h, &cast) {
            let open = patch.iter().any(|(x, y)| {
                let (x, y) = (*x, *y);
                (x > 0 && flooded[at(x - 1, y)])
                    || (x + 1 < w && flooded[at(x + 1, y)])
                    || (y > 0 && flooded[at(x, y - 1)])
                    || (y + 1 < h && flooded[at(x, y + 1)])
            });
            if open && patch.iter().any(|(x, y)| core(*x, *y)) {
                for (x, y) in patch {
                    gone[at(x, y)] = true;
                }
            }
        }
        // The ground's tint off the figure round each pocket.
        let strong: Vec<usize> = (0..3).filter(|k| s[*k] >= 128).collect();
        let weak: Vec<usize> = (0..3).filter(|k| s[*k] < 128).collect();
        if !strong.is_empty() && !weak.is_empty() {
            for y in 0..h {
                for x in 0..w {
                    if gone[at(x, y)] {
                        continue;
                    }
                    let beside =
                        (y.saturating_sub(TINT_NEAR)..=(y + TINT_NEAR).min(h - 1)).any(|ny| {
                            (x.saturating_sub(TINT_NEAR)..=(x + TINT_NEAR).min(w - 1))
                                .any(|nx| pocket[at(nx, ny)])
                        });
                    if !beside {
                        continue;
                    }
                    let p = out.get(x, y);
                    let lo = strong.iter().map(|k| p[*k]).min().unwrap_or(0);
                    let hi = weak.iter().map(|k| p[*k]).max().unwrap_or(0);
                    if lo > hi.saturating_add(TINT_LEAD) {
                        let mut q = p;
                        for k in &strong {
                            q[*k] -= lo - hi;
                        }
                        out.set(x, y, q);
                    }
                }
            }
        }
    }
    for (p, g) in out.pixels.iter_mut().zip(&gone) {
        if *g {
            *p = [0; 4];
        } else {
            p[3] = 255;
        }
    }
    Grounded {
        figure: gone.iter().filter(|g| !**g).count(),
        img: out,
        ground: Some(bg),
        pockets,
        left: kept.iter().filter(|i| !gone[**i]).count(),
    }
}

/// The 4-joined patches of the pixels `take` holds for, a row at a time.
fn joined(w: u32, h: u32, take: &[bool]) -> Vec<Vec<(u32, u32)>> {
    let at = |x: u32, y: u32| (y * w + x) as usize;
    let mut seen = vec![false; take.len()];
    let mut out = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            if seen[at(x0, y0)] || !take[at(x0, y0)] {
                continue;
            }
            let mut patch = vec![(x0, y0)];
            seen[at(x0, y0)] = true;
            let mut k = 0;
            while k < patch.len() {
                let (x, y) = patch[k];
                k += 1;
                let mut to = |nx: u32, ny: u32| {
                    let i = at(nx, ny);
                    if !seen[i] && take[i] {
                        seen[i] = true;
                        patch.push((nx, ny));
                    }
                };
                if x > 0 {
                    to(x - 1, y);
                }
                if y > 0 {
                    to(x, y - 1);
                }
                if x + 1 < w {
                    to(x + 1, y);
                }
                if y + 1 < h {
                    to(x, y + 1);
                }
            }
            out.push(patch);
        }
    }
    out
}

/// A colour's hue in degrees, its spread (strongest channel less weakest)
/// in hundredths of its strongest, and its strongest channel; None for a
/// grey.
fn hue_of(c: [u8; 3]) -> Option<(i32, u32, u8)> {
    let [r, g, b] = c.map(i32::from);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    if d == 0 {
        return None;
    }
    let h = if hi == r {
        60 * (g - b) / d
    } else if hi == g {
        120 + 60 * (b - r) / d
    } else {
        240 + 60 * (r - g) / d
    };
    Some((h.rem_euclid(360), (d * 100 / hi) as u32, hi as u8))
}

/// How far apart two hues are, in degrees round the circle.
fn hue_apart(a: i32, b: i32) -> i32 {
    let d = (a - b).rem_euclid(360);
    d.min(360 - d)
}

/// A character's own colours, for [`clear_ground`]: those of the originals
/// (`poses/CELL/original.png`) of every pose of the run whose record
/// names him (its layers' character, as `gp_mcp::layers::ground_of` reads
/// it), the pose's own when it names none; their opaque pixels with the
/// key left out, as `gp theme pose make` reads them to propose a ground.
/// Every pose's: a model paints a pose in colours the original shows only
/// in another (a ported game theme's plummop, 2026-12-08: DR02's original has none
/// of the light blue his lids are painted in on a cyan ground).
pub fn own_colours(run: &Path, cell: &str) -> Vec<[u8; 3]> {
    let character = gp_mcp::pose::read(run, cell)
        .map(|r| match r.layers {
            Some(l) if !l.character.is_empty() => l.character,
            _ => r.character,
        })
        .unwrap_or_default();
    let mut cells = vec![cell.to_owned()];
    let names = format!("character = {:?}", character);
    if !character.is_empty()
        && let Some(dir) = gp_mcp::pose::record_path(run, cell).parent()
    {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let f = e.path();
            let Some(c) = f
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".toml"))
            else {
                continue;
            };
            if c != cell
                && fs::read_to_string(&f).is_ok_and(|t| t.lines().any(|l| l.trim() == names))
            {
                cells.push(c.to_owned());
            }
        }
    }
    let mut set: std::collections::BTreeSet<[u8; 3]> = std::collections::BTreeSet::new();
    for c in &cells {
        let Ok(img) = Rgba::load(&gp_mcp::pose::original_path(run, c)) else {
            continue;
        };
        set.extend(
            img.pixels
                .iter()
                .filter(|p| p[3] >= 128 && p[..3] != crate::theme_sheet::KEY[..3])
                .map(|p| [p[0], p[1], p[2]]),
        );
    }
    set.into_iter().collect()
}

/// Whether a patch of pixels near the ground's colour is a pocket of it
/// ([`POCKET_NEAR`]).
fn is_pocket(img: &Rgba, patch: &[(u32, u32)], bg: [u8; 3]) -> bool {
    let mid = patch.len() / 2;
    let mut far: Vec<i32> = patch
        .iter()
        .map(|(x, y)| {
            let p = img.get(*x, *y);
            (0..3)
                .map(|k| (i32::from(p[k]) - i32::from(bg[k])).pow(2))
                .sum()
        })
        .collect();
    far.sort_unstable();
    if far[mid] >= POCKET_MID * POCKET_MID {
        return false;
    }
    let mut own = [0u8; 3];
    for (k, o) in own.iter_mut().enumerate() {
        let mut c: Vec<u8> = patch.iter().map(|(x, y)| img.get(*x, *y)[k]).collect();
        c.sort_unstable();
        *o = c[mid];
    }
    let strongest = |c: [u8; 3]| c[0].max(c[1]).max(c[2]);
    if strongest(own).saturating_add(POCKET_DIM) < strongest(bg) {
        return false;
    }
    let flat = patch
        .iter()
        .filter(|(x, y)| near_color(img.get(*x, *y), own, POCKET_FLAT))
        .count();
    flat * 2 >= patch.len()
}

/// The ground's colour in a made picture: the mean of the edge pixels
/// within [`GROUND_NEAR`] of the edge's commonest colour, taken among the
/// edge pixels near `sent` when enough of the edge is.
pub(crate) fn ground_color(img: &Rgba, sent: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let edge: Vec<[u8; 4]> = edge_of(img)
        .into_iter()
        .map(|(x, y)| img.get(x, y))
        .collect();
    let mode = |of: &[[u8; 4]]| -> Option<[u8; 3]> {
        let mut count: BTreeMap<[u8; 3], usize> = BTreeMap::new();
        for p in of {
            *count
                .entry([p[0] & 0xF0, p[1] & 0xF0, p[2] & 0xF0])
                .or_default() += 1;
        }
        let (bg, _) = count.into_iter().max_by_key(|(_, n)| *n)?;
        Some(bg.map(|c| c + 8))
    };
    let on_sent: Vec<[u8; 4]> = sent.map_or_else(Vec::new, |s| {
        edge.iter()
            .copied()
            .filter(|p| near_color(*p, s, SENT_NEAR))
            .collect()
    });
    let rough = if on_sent.len() * 20 >= edge.len().max(1) {
        mode(&on_sent)?
    } else {
        mode(&edge)?
    };
    let mut sum = [0u64; 3];
    let mut n = 0u64;
    for p in edge.iter().filter(|p| near_color(**p, rough, GROUND_NEAR)) {
        for k in 0..3 {
            sum[k] += u64::from(p[k]);
        }
        n += 1;
    }
    if n == 0 {
        return Some(rough);
    }
    Some([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8])
}

/// The pixels on a picture's edge.
fn edge_of(img: &Rgba) -> Vec<(u32, u32)> {
    let (w, h) = (img.width, img.height);
    let mut edge = Vec::new();
    for x in 0..w {
        edge.push((x, 0));
        edge.push((x, h.saturating_sub(1)));
    }
    for y in 0..h {
        edge.push((0, y));
        edge.push((w.saturating_sub(1), y));
    }
    edge
}

/// The most common color of a picture's edge, each channel to 16 levels
/// and then to the middle of its level.
pub fn edge_color(img: &Rgba) -> Option<[u8; 3]> {
    let mut count: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    for (x, y) in edge_of(img) {
        let p = img.get(x, y);
        *count
            .entry([p[0] & 0xF0, p[1] & 0xF0, p[2] & 0xF0])
            .or_default() += 1;
    }
    let (bg, _) = count.into_iter().max_by_key(|(_, n)| *n)?;
    Some(bg.map(|c| c + 8))
}

/// Whether a pixel is within `tol` of a color (the distance in RGB).
pub fn near_color(p: [u8; 4], c: [u8; 3], tol: i32) -> bool {
    let d: i32 = (0..3)
        .map(|k| (i32::from(p[k]) - i32::from(c[k])).pow(2))
        .sum();
    d < tol * tol
}

/// The picture with every pixel `near` reaches from its edge, through
/// pixels `near` holds for, cleared.
pub fn flood_from_edges(img: &Rgba, near: impl Fn([u8; 4]) -> bool) -> Rgba {
    let mut out = img.clone();
    let (w, h) = (img.width, img.height);
    let mut seen = vec![false; (w * h) as usize];
    let mut stack: Vec<(u32, u32)> = edge_of(img)
        .into_iter()
        .filter(|(x, y)| near(img.get(*x, *y)))
        .collect();
    while let Some((x, y)) = stack.pop() {
        let i = (y * w + x) as usize;
        if seen[i] || !near(img.get(x, y)) {
            continue;
        }
        seen[i] = true;
        out.pixels[i] = [0; 4];
        if x > 0 {
            stack.push((x - 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if x + 1 < w {
            stack.push((x + 1, y));
        }
        if y + 1 < h {
            stack.push((x, y + 1));
        }
    }
    out
}

/// The box of a picture's opaque pixels, `[x0, y0, x1, y1)`.
pub fn opaque_box(img: &Rgba) -> Option<[u32; 4]> {
    let mut b: Option<[u32; 4]> = None;
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] >= 128 {
                b = Some(match b {
                    None => [x, y, x + 1, y + 1],
                    Some(b) => [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)],
                });
            }
        }
    }
    b
}

/// Drops opaque pixels with no opaque 8-neighbour.
pub fn drop_lone(img: &mut Rgba) {
    let src = img.clone();
    for y in 0..img.height {
        for x in 0..img.width {
            if src.get(x, y)[3] < 128 {
                continue;
            }
            let mut any = false;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if (dx, dy) == (0, 0) {
                        continue;
                    }
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && src.get(nx as u32, ny as u32)[3] >= 128 {
                        any = true;
                    }
                }
            }
            if !any {
                img.set(x, y, [0; 4]);
            }
        }
    }
}

/// One frame's source: the picture, cleared, with where the figure is
/// meant to stand: the center column and the line (a sheet cell's box),
/// and the scale the box was drawn at.
pub struct Source {
    pub img: Rgba,
    pub center_x: f64,
    pub baseline: f64,
    pub box_scale: f64,
    pub from_sheet: bool,
    /// For a loose picture, the box its figure fills in the slot,
    /// `[x0, y0, x1, y1]`: the original's body in that frame (the local
    /// kit's, docs/theme-kit.md, "Gameplay geometry"). Without it the
    /// figure fills the slot and stands on its bottom, centered.
    pub target: Option<[f64; 4]>,
}

/// A slot's frames fitted to `w` by `h`, all at one scale and placed by
/// the anchor (see the module's table).
pub fn fit_frames(sources: &[Option<Source>], w: u32, h: u32) -> Vec<Option<Rgba>> {
    // The scale: the largest any frame needs to fit, never less than the
    // sheet's own box.
    let mut f = 0.0f64;
    for s in sources.iter().flatten() {
        let Some(b) = opaque_box(&s.img) else {
            continue;
        };
        if s.from_sheet {
            let half = (s.center_x - f64::from(b[0])).max(f64::from(b[2]) - s.center_x);
            let up = (s.baseline - f64::from(b[1])).max(1.0);
            let down = (f64::from(b[3]) - s.baseline).max(0.0);
            f = f
                .max(s.box_scale)
                .max(2.0 * half / f64::from(w))
                .max((up + down) / f64::from(h));
        } else {
            let t = s.target.unwrap_or([0.0, 0.0, f64::from(w), f64::from(h)]);
            f = f
                .max(f64::from(b[2] - b[0]) / (t[2] - t[0]).max(1.0))
                .max(f64::from(b[3] - b[1]) / (t[3] - t[1]).max(1.0));
        }
    }
    let f = f.max(1.0);
    sources
        .iter()
        .map(|s| {
            let s = s.as_ref()?;
            let b = opaque_box(&s.img)?;
            let (cx, base) = if s.from_sheet {
                (s.center_x, s.baseline)
            } else {
                (f64::from(b[0] + b[2]) / 2.0, f64::from(b[3]))
            };
            // The source region the slot covers, at scale f, then averaged.
            let sw = (f64::from(w) * f).round() as u32;
            let sh = (f64::from(h) * f).round() as u32;
            // Where the figure's middle and feet go in the slot.
            let (tx, tb) = match (s.from_sheet, s.target) {
                (false, Some(t)) => ((t[0] + t[2]) / 2.0, t[3]),
                _ => (f64::from(w) / 2.0, f64::from(h)),
            };
            let x0 = cx - tx * f;
            let mut y0 = base - tb * f;
            if s.from_sheet {
                let down = (f64::from(b[3]) - base).max(0.0);
                y0 += down;
            }
            let mut region = Rgba::new(sw.max(1), sh.max(1));
            for y in 0..region.height {
                for x in 0..region.width {
                    let (sx, sy) = (x0 + f64::from(x), y0 + f64::from(y));
                    if sx >= 0.0 && sy >= 0.0 {
                        region.set(x, y, s.img.get(sx as u32, sy as u32));
                    }
                }
            }
            let mut small = area_scale(&region, w, h);
            for p in &mut small.pixels {
                if p[3] >= 128 {
                    p[3] = 255;
                } else {
                    *p = [0; 4];
                }
            }
            drop_lone(&mut small);
            Some(small)
        })
        .collect()
}

/// The lightness split of a slot: its frames' 2nd and 98th percentiles.
pub fn slot_range(frames: &[&Rgba]) -> (f64, f64) {
    let mut l: Vec<f64> = frames
        .iter()
        .flat_map(|img| img.pixels.iter())
        .filter(|p| p[3] >= 128)
        .map(|p| Rgb([p[0], p[1], p[2]]).lab()[0])
        .collect();
    if l.is_empty() {
        return (0.0, 100.0);
    }
    l.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = |q: f64| l[((l.len() - 1) as f64 * q).round() as usize];
    (at(0.02), at(0.98))
}

/// A frame's tones (0 clear, 1 dark, 2 middle, 3 light) by a slot's range.
pub fn tones_in(img: &Rgba, (lo, hi): (f64, f64)) -> Vec<u8> {
    let span = (hi - lo).max(1.0);
    img.pixels
        .iter()
        .map(|p| {
            if p[3] < 128 {
                0
            } else {
                let v = Rgb([p[0], p[1], p[2]]).lab()[0];
                1 + (((v - lo) / span).clamp(0.0, 0.9999) * 3.0).floor() as u8
            }
        })
        .collect()
}

/// The frames of a slot from sheets: per frame index, its cell's picture.
fn sheet_sources(dir: &Path, m: &Manifest) -> Result<BTreeMap<(String, u32), Source>> {
    let mut out = BTreeMap::new();
    for s in &m.sheets {
        let Some(img) = crate::theme_sheet::filled(dir, s)? else {
            continue;
        };
        for c in &s.cells {
            let cell = crate::theme_sheet::crop(&img, c.rect);
            let cleared = clear_background(&cell);
            for &f in &c.frames {
                out.insert(
                    (c.slot.clone(), f),
                    Source {
                        img: cleared.clone(),
                        center_x: f64::from(c.body[0] + c.body[2] / 2 - c.rect[0]),
                        baseline: f64::from(c.baseline - c.rect[1]),
                        box_scale: f64::from(s.scale),
                        from_sheet: true,
                        target: None,
                    },
                );
            }
        }
    }
    Ok(out)
}

/// A side by side of each slot's fitted frames at 1x and 4x, for people.
fn contact(rows: &[(String, Vec<Option<Rgba>>)]) -> Rgba {
    let cell = 4 * 52;
    let w = rows.iter().map(|(_, f)| f.len()).max().unwrap_or(1).min(40) as u32 * (cell + 4) + 4;
    let row_h = rows
        .iter()
        .map(|(_, f)| f.iter().flatten().map(|i| i.height).max().unwrap_or(8))
        .collect::<Vec<_>>();
    let h: u32 = row_h.iter().map(|r| r * 4 + 8).sum::<u32>() + 4;
    let mut img = Rgba::new(w, h.max(8));
    img.pixels.fill([236, 232, 220, 255]);
    let mut y = 4;
    for ((_, frames), rh) in rows.iter().zip(&row_h) {
        for (k, f) in frames.iter().enumerate().take(40) {
            let Some(f) = f else { continue };
            let x = 4 + k as u32 * (cell + 4);
            for yy in 0..f.height {
                for xx in 0..f.width {
                    let p = f.get(xx, yy);
                    if p[3] == 0 {
                        continue;
                    }
                    img.set(x + xx, y + yy, p);
                    for dy in 0..4 {
                        for dx in 0..4 {
                            img.set(x + 52 + xx * 4 + dx, y + yy * 4 + dy, p);
                        }
                    }
                }
            }
        }
        y += rh * 4 + 8;
    }
    img
}

/// `gp theme fit`: art by slot id, or filled sheets, into a theme
/// directory.
#[allow(clippy::too_many_lines)]
pub fn fit_cmd(
    game: &Path,
    art: Option<&Path>,
    sheets: Option<&Path>,
    out: &Path,
    contact_file: Option<&Path>,
    paths: &Paths,
) -> Result<Outcome> {
    if art.is_none() && sheets.is_none() {
        bail!("give --art DIR, --sheets DIR or both");
    }
    let tdir = crate::theme_kit::template_dir(game)?;
    let kit_file = tdir
        .join("themes")
        .join("kit")
        .join(crate::theme_kit::KIT_FILE);
    let kit: Kit = toml::from_str(
        &fs::read_to_string(&kit_file)
            .with_context(|| format!("reading {}; run gp theme kit first", kit_file.display()))?,
    )?;
    let ldir = crate::theme_kit::local_dir(paths, &kit.game);
    let local: Local = serde_json::from_str(
        &fs::read_to_string(ldir.join("local.json")).with_context(|| {
            format!(
                "no local kit in {}; run gp theme kit {} --rom ROM",
                ldir.display(),
                tdir.display()
            )
        })?,
    )?;
    let manifest = match sheets {
        Some(d) => Some(Manifest::load(d)?),
        None => None,
    };
    let from_sheets = match (sheets, &manifest) {
        (Some(d), Some(m)) => sheet_sources(d, m)?,
        _ => BTreeMap::new(),
    };
    fs::create_dir_all(out)?;
    let generator = "gp theme fit";
    let mut banks = Banks::new(&local);
    let mut restyles = Vec::new();
    let mut used = Vec::new();
    let mut sums: BTreeMap<(String, u8), [u64; 4]> = BTreeMap::new();
    let mut missing = Vec::new();
    let mut rows = Vec::new();
    for a in &kit.art {
        if a.kind == "picture" {
            let mut f = art.map(|d| d.join(format!("{}.png", a.id)));
            if !f.as_ref().is_some_and(|f| f.is_file())
                && let (Some(d), Some(m)) = (sheets, &manifest)
                && let Some(p) = m.pictures.iter().find(|p| p.slot == a.id)
            {
                f = Some(d.join(&p.out));
            }
            let Some(f) = f.filter(|f| f.is_file()) else {
                missing.push(a.id.clone());
                continue;
            };
            let img = Rgba::load(&f).map_err(anyhow::Error::msg)?;
            let img = few_colors(&area_scale(&img, a.size[0], a.size[1]));
            let rest = a.id.trim_start_matches("picture.");
            let Some((slot, entry)) = rest.split_once('.') else {
                continue;
            };
            let file = format!("{}.pix", a.id.replace('.', "-"));
            let sha = write_file(
                out,
                &file,
                &rgba_pix(&img, &format!("{} fitted by {generator}", a.id))?,
            )?;
            restyles.push(restyle(
                Some(slot),
                Some(entry),
                &file,
                sha,
                generator,
                "uploaded",
            ));
            used.push(a.id.clone());
            continue;
        }
        let Some(cuts) = local.cuts.get(&a.id) else {
            continue;
        };
        // Each frame's source, then all of them fitted at one scale.
        let mut sources = Vec::new();
        let mut sizes = Vec::new();
        for (k, c) in cuts.iter().enumerate() {
            let w = c.places.iter().map(|p| p.col + 1).max().unwrap_or(1) * 8;
            let h = c.places.iter().map(|p| p.row + 1).max().unwrap_or(1) * 8;
            sizes.push((w, h));
            let name = a
                .frame_names
                .get(k)
                .cloned()
                .unwrap_or_else(|| k.to_string());
            let file = art.and_then(|d| {
                [
                    d.join(&a.id).join(format!("{name}.png")),
                    d.join(&a.id).join(format!("{k}.png")),
                    d.join(format!("{}.png", a.id)),
                ]
                .into_iter()
                .find(|f| f.is_file())
            });
            let src = match file {
                Some(f) => {
                    let img = Rgba::load(&f).map_err(anyhow::Error::msg)?;
                    Some(Source {
                        img: clear_background(&img),
                        center_x: 0.0,
                        baseline: 0.0,
                        box_scale: 1.0,
                        from_sheet: false,
                        target: local
                            .bodies
                            .get(&a.id)
                            .and_then(|b| b.get(k).copied().flatten())
                            .map(|b| b.map(|v| v as f64)),
                    })
                }
                None => from_sheets.get(&(a.id.clone(), k as u32)).map(|s| Source {
                    img: s.img.clone(),
                    center_x: s.center_x,
                    baseline: s.baseline,
                    box_scale: s.box_scale,
                    from_sheet: true,
                    target: None,
                }),
            };
            if src.is_none() {
                missing.push(format!("{} {name}", a.id));
            }
            sources.push(src);
        }
        // One fit a frame size (a slot's frames are almost always one).
        let (w, h) = sizes.first().copied().unwrap_or((a.size[0], a.size[1]));
        let fitted = fit_frames(&sources, w, h);
        let present: Vec<&Rgba> = fitted.iter().flatten().collect();
        let range = slot_range(&present);
        for (k, (c, img)) in cuts.iter().zip(&fitted).enumerate() {
            let Some(img) = img else { continue };
            let (fw, fh) = sizes[k];
            let img = if (img.width, img.height) == (fw, fh) {
                img.clone()
            } else {
                scale_to(img, fw, fh)
            };
            let tones = tones_in(&img, range);
            for (p, t) in img.pixels.iter().zip(&tones) {
                if *t > 0 {
                    let e = sums.entry((a.role.clone(), *t)).or_insert([0u64; 4]);
                    for q in 0..3 {
                        e[q] += u64::from(p[q]);
                    }
                    e[3] += 1;
                }
            }
            banks.put(&a.id, c, &tones, fw);
            used.push(format!(
                "{} {}",
                a.id,
                a.frame_names
                    .get(k)
                    .cloned()
                    .unwrap_or_else(|| k.to_string())
            ));
        }
        rows.push((a.id.clone(), fitted));
    }
    for (slot, text) in banks.pix(&format!("Fitted by {generator}")) {
        let file = format!("{slot}.pix");
        let sha = write_file(out, &file, &text)?;
        restyles.push(restyle(
            Some(&slot),
            None,
            &file,
            sha,
            generator,
            "uploaded",
        ));
    }
    let mean = |role: &str, t: u8| -> Option<[u8; 3]> {
        let e = sums.get(&(role.to_owned(), t))?;
        (e[3] > 0).then(|| [0, 1, 2].map(|k| (e[k] / e[3]) as u8))
    };
    let palette = tone_rules(&kit, &local, &|r| {
        let p = paper_tones(r);
        let role = if r == "*" { "effect" } else { r };
        [
            mean(role, 1).unwrap_or(p[0]),
            mean(role, 2).unwrap_or(p[1]),
            mean(role, 3).unwrap_or(p[2]),
        ]
    });
    let tfile = out.join(gp_theme::format::THEME_FILE);
    let mut theme = if tfile.is_file() {
        gp_theme::Theme::load(out).map_err(anyhow::Error::msg)?
    } else {
        let id = out
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or("mine".into());
        gp_theme::Theme {
            format: gp_theme::FORMAT_VERSION.into(),
            id,
            title: "My theme".into(),
            description: None,
            author: None,
            license: "CC0-1.0".into(),
            for_models: vec![kit.model.clone()],
            palette: Vec::new(),
            effect: Vec::new(),
            restyle: Vec::new(),
            style: None,
            audio: Vec::new(),
            sound: Vec::new(),
        }
    };
    theme.format = gp_theme::FORMAT_VERSION.into();
    theme.restyle.retain(|r| {
        !restyles
            .iter()
            .any(|n| n.slot == r.slot && n.entry == r.entry && n.target == r.target)
    });
    theme.restyle.extend(restyles);
    // Sounds: ART/sound/<role>.tune or .wav, copied and named.
    for snd in &kit.sound {
        for ext in ["tune", "wav", "ogg"] {
            let Some(f) = art.map(|d| d.join("sound").join(format!("{}.{ext}", snd.role))) else {
                continue;
            };
            if !f.is_file() {
                continue;
            }
            let bytes = fs::read(&f)?;
            let file = format!("{}.{ext}", snd.role);
            fs::write(out.join(&file), &bytes)?;
            theme.sound.retain(|x| x.role != snd.role);
            theme.sound.push(SoundReplace {
                role: snd.role.clone(),
                file,
                origin: "uploaded".into(),
                license: theme.license.clone(),
                sha256: sha256_hex(&bytes),
                generator: Some(generator.into()),
                author: None,
                note: None,
            });
            used.push(format!("sound {}", snd.role));
            break;
        }
        if !theme.sound.iter().any(|x| x.role == snd.role) {
            missing.push(format!("sound {}", snd.role));
        }
    }
    theme
        .palette
        .retain(|r| !palette.iter().any(|p| p.target == r.target));
    theme.palette.extend(palette);
    fs::write(&tfile, theme.to_text())?;
    let problems = theme.check(out);
    if !problems.is_empty() {
        bail!("the fitted theme doesn't check: {problems:?}");
    }
    if let Some(cf) = contact_file {
        fs::write(cf, contact(&rows).png())?;
    }
    Ok(Outcome::ok(
        json!({ "theme": out, "fitted": used.len(), "missing": missing, "conflicts": banks.conflicts.len() }),
        format!(
            "fitted {} frames and pictures into {}; {} slots or frames had no art (they stay blank){}",
            used.len(),
            out.display(),
            missing.len(),
            if missing.is_empty() {
                String::new()
            } else {
                format!(
                    ": {}",
                    missing
                        .iter()
                        .take(12)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(img: &mut Rgba, at: (u32, u32), size: (u32, u32), c: [u8; 4]) {
        for y in at.1..at.1 + size.1 {
            for x in at.0..at.0 + size.0 {
                img.set(x, y, c);
            }
        }
    }

    fn solid(img: &Rgba, at: (u32, u32), size: (u32, u32)) -> usize {
        let mut n = 0;
        for y in at.1..at.1 + size.1 {
            for x in at.0..at.0 + size.0 {
                n += usize::from(img.get(x, y)[3] >= 128);
            }
        }
        n
    }

    /// GitHub issue 237. A figure of strong red and blue over a weak green
    /// (what the paste cleared by hue until 2026-12-08) on a green ground:
    /// the ground goes by its own colour, from the edges and in the pocket
    /// the figure shuts in, and the figure keeps every pixel.
    #[test]
    fn a_made_pictures_ground_is_cleared_by_its_own_colour_and_in_its_pockets() {
        const GREEN: [u8; 4] = [56, 232, 40, 255];
        const PINK: [u8; 4] = [200, 90, 210, 255];
        let mut img = Rgba::new(64, 64);
        img.pixels.fill(GREEN);
        fill(&mut img, (10, 10), (40, 40), [20, 10, 30, 255]);
        fill(&mut img, (12, 12), (36, 36), PINK);
        // The pocket, in a shade a little off the ground's.
        fill(&mut img, (20, 20), (6, 6), [70, 225, 50, 255]);
        let got = clear_ground(&img, Some([0, 255, 0]), &[]);
        assert_eq!(got.ground, Some([56, 232, 40]));
        assert_eq!((got.pockets, got.left), (36, 0));
        assert_eq!(got.figure, 40 * 40 - 36);
        assert_eq!(solid(&got.img, (0, 0), (64, 10)), 0);
        assert_eq!(solid(&got.img, (20, 20), (6, 6)), 0);
        assert_eq!(got.img.get(12, 12), PINK);
        assert_eq!(got.img.get(30, 40), PINK);
        // The flood alone, as it was, leaves the pocket.
        assert_eq!(solid(&clear_background(&img), (20, 20), (6, 6)), 36);
        // With no ground said, or one the picture is not on, the ground is
        // the edge's commonest colour.
        for sent in [None, Some([255, 0, 255])] {
            let same = clear_ground(&img, sent, &[]);
            assert_eq!(same.img.png(), got.img.png(), "{sent:?}");
        }
        // A ground that shades off towards a corner is followed.
        let mut shaded = img.clone();
        for x in 0..30 {
            for y in 0..8 {
                let k = (30 - x) as u8;
                shaded.set(x, y, [56 + 2 * k, 232, 40 + 2 * k, 255]);
            }
        }
        assert!(!near_color(shaded.get(0, 0), [56, 232, 40], GROUND_NEAR));
        let got = clear_ground(&shaded, Some([0, 255, 0]), &[]);
        assert_eq!(solid(&got.img, (0, 0), (64, 10)), 0);
        assert_eq!(got.figure, 40 * 40 - 36);
        // A picture with alpha of its own keeps it, and nothing else goes.
        let mut cut = img.clone();
        fill(&mut cut, (0, 0), (64, 10), [0; 4]);
        let got = clear_ground(&cut, Some([0, 255, 0]), &[]);
        assert_eq!(got.ground, None);
        assert_eq!(solid(&got.img, (20, 20), (6, 6)), 36);
        assert_eq!(solid(&got.img, (0, 10), (10, 54)), 10 * 54);
    }

    /// On magenta, a pocket is a flat patch as bright as the ground and
    /// near it; the figure's own pinks stay: a purple of the key's hue, a
    /// patch too far from the ground, a dimmer one and an uneven one.
    #[test]
    fn a_pocket_is_flat_bright_and_near_the_ground_and_the_figures_pinks_stay() {
        const GROUND: [u8; 4] = [249, 47, 239, 255];
        const PURPLE: [u8; 4] = [192, 51, 149, 255];
        let mut img = Rgba::new(96, 64);
        img.pixels.fill(GROUND);
        fill(&mut img, (8, 8), (80, 48), [30, 10, 30, 255]);
        fill(&mut img, (10, 10), (76, 44), PURPLE);
        // A pocket in the shade a model paints one in.
        fill(&mut img, (14, 14), (8, 8), [247, 66, 208, 255]);
        // The figure's: too far, dimmer, uneven, and a speck.
        fill(&mut img, (30, 14), (8, 8), [238, 84, 205, 255]);
        fill(&mut img, (46, 14), (8, 8), [228, 60, 215, 255]);
        for y in 0..9 {
            for x in 0..9 {
                let c = [
                    [249, 80, 239, 255],
                    [249, 47, 200, 255],
                    [249, 60, 225, 255],
                ];
                img.set(62 + x, 14 + y, c[((x + y) % 3) as usize]);
            }
        }
        fill(&mut img, (14, 40), (2, 2), [247, 66, 208, 255]);
        let got = clear_ground(&img, Some([255, 0, 255]), &[]);
        assert_eq!(got.ground, Some([249, 47, 239]));
        assert_eq!(got.pockets, 64);
        assert_eq!(got.left, 64 + 64 + 81);
        assert_eq!(got.figure, 80 * 48 - 64);
        assert_eq!(solid(&got.img, (14, 14), (8, 8)), 0);
        assert_eq!(solid(&got.img, (30, 14), (41, 9)), 41 * 9);
        assert_eq!(solid(&got.img, (14, 40), (2, 2)), 4);
        assert_eq!(got.img.get(40, 40), PURPLE);
        // The rule by hue took the purple and each of the four.
        let hue = |p: [u8; 4]| {
            p[0] >= 170 && p[2] >= 140 && u16::from(p[1]) + 60 <= u16::from(p[0].min(p[2]))
        };
        assert!(hue(PURPLE) && hue([238, 84, 205, 255]) && hue([228, 60, 215, 255]));
    }

    /// GitHub issue 237's other half. On green, the model shades the
    /// ground shut inside redpin's safety pin 22 dimmer than the ground
    /// round him: no pocket by [`POCKET_NEAR`]. For a figure with no
    /// colour near the ground it goes by the ground's hue, and the pixel
    /// beside it loses the green tint; a patch of that shade beside the
    /// ground the flood cleared is the outline's rim and stays. A figure
    /// with a green of his own keeps every green, and one whose colours
    /// are not known keeps them too.
    #[test]
    fn a_shaded_pocket_goes_by_the_grounds_hue_and_a_figures_own_green_stays() {
        const GROUND: [u8; 4] = [63, 220, 33, 255];
        const SHADED: [u8; 4] = [87, 198, 60, 255];
        const BROWN: [u8; 4] = [140, 70, 30, 255];
        const TINTED: [u8; 4] = [100, 130, 40, 255];
        const CLOTHES: [u8; 4] = [40, 170, 40, 255];
        let mut img = Rgba::new(64, 64);
        img.pixels.fill(GROUND);
        fill(&mut img, (10, 10), (40, 40), [20, 10, 30, 255]);
        fill(&mut img, (12, 12), (36, 36), BROWN);
        fill(&mut img, (20, 20), (10, 6), SHADED);
        fill(&mut img, (20, 26), (10, 1), TINTED);
        fill(&mut img, (12, 40), (6, 6), CLOTHES);
        // The rim: the same shade along the outline, outside it.
        fill(&mut img, (10, 9), (40, 1), SHADED);
        let redpin = [[0, 0, 0], [109, 36, 0], [36, 146, 255], [255, 255, 255]];
        let got = clear_ground(&img, Some([0, 255, 0]), &redpin);
        assert_eq!(got.ground, Some([63, 220, 33]));
        assert_eq!(solid(&got.img, (20, 20), (10, 6)), 0);
        assert_eq!(got.img.get(20, 26), [100, 100, 40, 255]);
        assert_eq!(got.img.get(25, 30), BROWN);
        assert_eq!(got.img.get(12, 12), BROWN);
        assert_eq!(solid(&got.img, (10, 9), (40, 1)), 40);
        // A green patch on a figure whose colours hold no green is taken
        // for the ground too: why the rule goes by his colours.
        assert_eq!(got.pockets, 60 + 36);
        assert_eq!(got.img.get(14, 42)[3], 0);
        // Without it, as a figure of his colours is drawn.
        let mut plain = img.clone();
        fill(&mut plain, (12, 40), (6, 6), BROWN);
        let got = clear_ground(&plain, Some([0, 255, 0]), &redpin);
        assert_eq!(got.pockets, 60);
        assert_eq!(solid(&got.img, (10, 10), (40, 40)), 40 * 40 - 60);
        // A figure with a green of his own (109 from the ground): nothing
        // by hue, his clothes and the shade stay, and so with no colours.
        let green = [[0, 0, 0], [0, 146, 0], [36, 146, 255], [255, 255, 255]];
        for own in [&green[..], &[]] {
            let got = clear_ground(&img, Some([0, 255, 0]), own);
            assert_eq!(got.pockets, 0, "{own:?}");
            assert_eq!(solid(&got.img, (10, 10), (40, 40)), 40 * 40, "{own:?}");
            assert_eq!(got.img.get(14, 42), CLOTHES, "{own:?}");
            assert_eq!(got.img.get(20, 26), TINTED, "{own:?}");
        }
        // Nor on magenta, which every character is sent on unless his
        // layer names another, nor when the picture is not on the ground
        // he was sent on.
        let mut pink = img.clone();
        for p in &mut pink.pixels {
            if *p == GROUND {
                *p = [249, 47, 239, 255];
            } else if *p == SHADED {
                *p = [215, 60, 200, 255];
            }
        }
        let got = clear_ground(&pink, Some([255, 0, 255]), &redpin);
        assert_eq!(solid(&got.img, (20, 20), (10, 6)), 60);
        let far = [[0, 0, 0], [109, 36, 0], [255, 255, 255]];
        let got = clear_ground(&img, Some([0, 255, 255]), &far);
        assert_eq!(solid(&got.img, (20, 20), (10, 6)), 60);
        assert_eq!(clear_ground(&img, Some([0, 255, 0]), &far).pockets, 60 + 36);
    }

    /// The shadow a model casts under a figure on the ground it was sent
    /// on, darker than the ground and of its hue, joined to it: cleared
    /// for a figure with no colour near the ground, dark as it is, where
    /// the drawn picture kept it as a strip under his feet. The rim along
    /// his outline, one pixel of the ground's shade, stays the caller's; a
    /// figure with a green of his own keeps the shadow, as he keeps every
    /// green.
    #[test]
    fn the_figures_shadow_on_the_ground_goes_and_the_rim_stays() {
        const GROUND: [u8; 4] = [69, 216, 57, 255];
        const DARK: [u8; 4] = [20, 100, 30, 255];
        const SOFT: [u8; 4] = [40, 150, 45, 255];
        const RIM: [u8; 4] = [45, 130, 50, 255];
        const BLUE: [u8; 4] = [30, 50, 170, 255];
        let mut img = Rgba::new(64, 64);
        img.pixels.fill(GROUND);
        fill(&mut img, (10, 10), (30, 30), [10, 10, 40, 255]);
        fill(&mut img, (11, 11), (28, 28), BLUE);
        // The shadow under him, darker in its middle, and the rim.
        fill(&mut img, (16, 40), (36, 10), SOFT);
        fill(&mut img, (20, 41), (26, 6), DARK);
        fill(&mut img, (10, 9), (30, 1), RIM);
        let blue = [[0, 0, 0], [30, 50, 170], [255, 255, 255]];
        let got = clear_ground(&img, Some([0, 255, 0]), &blue);
        assert_eq!(got.ground, Some([69, 216, 57]));
        assert_eq!(solid(&got.img, (16, 40), (36, 10)), 0);
        assert_eq!(solid(&got.img, (10, 10), (30, 30)), 30 * 30);
        assert_eq!(solid(&got.img, (10, 9), (30, 1)), 30);
        assert_eq!(got.pockets, 0);
        // A figure with a green of his own, or of colours not known.
        let green = [[0, 0, 0], [0, 146, 0], [30, 50, 170]];
        for own in [&green[..], &[]] {
            let got = clear_ground(&img, Some([0, 255, 0]), own);
            assert_eq!(solid(&got.img, (16, 40), (36, 10)), 36 * 10, "{own:?}");
        }
        // A strip of the shade three pixels high is a rim, not a shadow.
        let mut thin = img.clone();
        fill(&mut thin, (16, 40), (36, 10), GROUND);
        fill(&mut thin, (16, 40), (36, 3), SOFT);
        let got = clear_ground(&thin, Some([0, 255, 0]), &blue);
        assert_eq!(solid(&got.img, (16, 40), (36, 3)), 36 * 3);
    }

    /// A character's own colours are those of every original of his
    /// poses, by the character his layers name; a pose of none has its
    /// own original's.
    #[test]
    fn a_characters_own_colours_are_those_of_all_his_originals() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path();
        let poses = run.join("poses");
        for (cell, who, c) in [
            ("A01", "punk", [200, 10, 10]),
            ("A02", "punk", [10, 10, 200]),
            ("B01", "other", [0, 200, 0]),
            ("C01", "", [50, 50, 50]),
        ] {
            fs::create_dir_all(poses.join(cell)).unwrap();
            let layers = if who.is_empty() {
                String::new()
            } else {
                format!("[layers]\ncharacter = {who:?}\n")
            };
            fs::write(
                poses.join(format!("{cell}.toml")),
                format!("cell = {cell:?}\n{layers}"),
            )
            .unwrap();
            let mut img = Rgba::new(4, 4);
            img.pixels.fill(crate::theme_sheet::KEY);
            img.set(1, 1, [c[0], c[1], c[2], 255]);
            fs::write(poses.join(cell).join("original.png"), img.png()).unwrap();
        }
        assert_eq!(own_colours(run, "A01"), vec![[10, 10, 200], [200, 10, 10]]);
        assert_eq!(own_colours(run, "A02"), own_colours(run, "A01"));
        assert_eq!(own_colours(run, "C01"), vec![[50, 50, 50]]);
        assert!(own_colours(run, "Z09").is_empty());
    }

    /// A cell a paste filled has the sheet's key itself round its figure:
    /// only that is cleared, where the flood over key-like pixels walks
    /// into a pink figure from the ground beside it.
    #[test]
    fn a_pasted_cell_loses_the_key_itself_and_no_pink_of_the_figure() {
        const KEY: [u8; 4] = [255, 0, 255, 255];
        const PINK: [u8; 4] = [230, 60, 220, 255];
        let mut img = Rgba::new(32, 32);
        img.pixels.fill(KEY);
        fill(&mut img, (8, 8), (16, 16), PINK);
        fill(&mut img, (14, 14), (4, 4), KEY);
        assert!(is_key(PINK) && !is_exact_key(PINK));
        let got = clear_pasted(&img);
        assert_eq!(solid(&got, (0, 0), (32, 32)), 16 * 16 - 16);
        assert_eq!(got.get(8, 8), PINK);
        assert_eq!(solid(&got, (14, 14), (4, 4)), 0);
        assert_eq!(solid(&clear_background(&img), (0, 0), (32, 32)), 0);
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
    fn a_key_or_a_plain_ground_is_cleared() {
        let k = figure(
            40,
            40,
            [255, 0, 255, 255],
            [20, 120, 60, 255],
            (10, 10),
            (20, 20),
        );
        let c = clear_background(&k);
        assert_eq!(opaque_box(&c), Some([10, 10, 30, 30]));
        let w = figure(
            40,
            40,
            [250, 250, 245, 255],
            [20, 120, 60, 255],
            (5, 8),
            (10, 30),
        );
        assert_eq!(opaque_box(&clear_background(&w)), Some([5, 8, 15, 38]));
    }

    #[test]
    fn a_near_backdrop_pixel_inside_a_figure_is_kept() {
        // theme-fit-refuses-a-colour-distance-key: on a magenta ground, a
        // pink pixel inside the figure (key-like, not the key) is kept, and
        // a hole of the key itself inside it is cleared.
        let mut k = figure(
            40,
            40,
            [255, 0, 255, 255],
            [20, 120, 60, 255],
            (10, 10),
            (20, 20),
        );
        let pink = [200, 60, 190, 255];
        assert!(is_key(pink) && !is_exact_key(pink));
        k.set(15, 15, pink);
        k.set(24, 24, [250, 8, 244, 255]);
        let c = clear_background(&k);
        assert_eq!(c.get(15, 15), pink);
        assert_eq!(c.get(24, 24)[3], 0);
        assert_eq!(c.get(0, 0)[3], 0);
        // A key-like drift on the ground that reaches the edge goes too.
        k.set(5, 5, pink);
        assert_eq!(clear_background(&k).get(5, 5)[3], 0);
        // On a pale blue ground, flooded from the edge: a near-blue pixel
        // inside the figure is kept.
        let mut b = figure(
            40,
            40,
            [180, 210, 240, 255],
            [20, 120, 60, 255],
            (10, 10),
            (20, 20),
        );
        let near = [190, 215, 235, 255];
        b.set(18, 18, near);
        let c = clear_background(&b);
        assert_eq!(c.get(18, 18), near);
        assert_eq!(opaque_box(&c), Some([10, 10, 30, 30]));
    }

    #[test]
    fn frames_keep_one_scale_and_stand_on_the_bottom() {
        // Two loose pictures, a figure 80 tall and one 40 tall, in a 16 by
        // 16 slot: one scale (5), both on the bottom row, the small one
        // half the height.
        let a = figure(100, 100, [0; 4], [200, 10, 10, 255], (40, 10), (20, 80));
        let b = figure(100, 100, [0; 4], [200, 10, 10, 255], (40, 50), (20, 40));
        let src = |img: Rgba| {
            Some(Source {
                img,
                center_x: 0.0,
                baseline: 0.0,
                box_scale: 1.0,
                from_sheet: false,
                target: None,
            })
        };
        let out = fit_frames(&[src(a), src(b)], 16, 16);
        let ba = opaque_box(out[0].as_ref().unwrap()).unwrap();
        let bb = opaque_box(out[1].as_ref().unwrap()).unwrap();
        assert_eq!(ba[3], 16);
        assert_eq!(bb[3], 16);
        assert_eq!(ba[3] - ba[1], 16);
        assert_eq!(bb[3] - bb[1], 8);
    }

    #[test]
    fn a_loose_picture_fills_the_originals_body() {
        // A made-up slot whose original body is 12 by 10, 2 px in from the
        // left and with its feet 3 px over the bottom: a loose figure is
        // scaled to fill that box and stands on its bottom, not the slot's.
        let a = figure(100, 100, [0; 4], [200, 10, 10, 255], (20, 20), (60, 50));
        let out = fit_frames(
            &[Some(Source {
                img: a,
                center_x: 0.0,
                baseline: 0.0,
                box_scale: 1.0,
                from_sheet: false,
                target: Some([2.0, 3.0, 14.0, 13.0]),
            })],
            16,
            16,
        );
        let b = opaque_box(out[0].as_ref().unwrap()).unwrap();
        assert_eq!(b, [2, 3, 14, 13]);
    }

    #[test]
    fn one_split_for_a_slot_keeps_a_color_in_one_tone() {
        // A mid gray that is the lightest of one frame and the darkest of
        // another gets one tone across both.
        let mid = [128, 128, 128, 255];
        let a = figure(4, 1, [0; 4], mid, (0, 0), (2, 1));
        let mut b = a.clone();
        b.set(2, 0, [255, 255, 255, 255]);
        b.set(3, 0, [0, 0, 0, 255]);
        let r = slot_range(&[&a, &b]);
        assert_eq!(tones_in(&a, r)[0], tones_in(&b, r)[0]);
    }

    #[test]
    fn area_averaging_keeps_a_thin_line() {
        // A 1 pixel line in 8x: nearest may miss it; averaging keeps its
        // color in the mix.
        let mut img = Rgba::new(16, 16);
        img.pixels.fill([255, 255, 255, 255]);
        for y in 0..16 {
            img.set(3, y, [0, 0, 0, 255]);
        }
        let s = area_scale(&img, 2, 2);
        assert!(s.get(0, 0)[0] < 255);
    }
}
