//! A pose's glass tinted by gp, with no call (GitHub issue 431).
//!
//! A model asked for tinted see-through glass paints flat coloured panes.
//! Asked for clear glass it draws what is behind it, and the tint is then
//! a sum: each pixel of the glass is the picture's with the light the
//! glass takes out, its colour times the tint, by the strength.
//!
//! The region is what an edit changed: where the candidate differs from
//! an earlier one, traced as one filled shape, so the glass an edit made
//! see-through is found from the edit itself. Boxes narrow it, or name it
//! alone. The result is kept as an edit's is ([`crate::theme_pose_edit`]):
//! a new candidate that names what it is a tint of, its mask and the
//! words of the sum.

use std::fs;
use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;

use crate::Outcome;
use crate::theme_pose_edit as edit;

/// How far a channel differs before a pixel counts as changed.
pub const NEAR: u8 = 38;
/// How far the traced change is grown to join its pieces, then shrunk
/// back, in pixels.
const JOIN: i32 = 3;

/// What the command was asked.
pub struct Tint<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub cell: &'a str,
    /// The candidate to tint, by the start of its sha256.
    pub from: Option<&'a str>,
    /// The earlier candidate it is compared with: the region is where
    /// the two differ.
    pub changed_from: Option<&'a str>,
    pub near: u8,
    pub boxes: &'a [String],
    /// The glass's colour, `RRGGBB`.
    pub colour: &'a str,
    /// How much of the tint is taken, from 0 to 1.
    pub strength: f64,
    pub redo: bool,
    pub run: Option<&'a PathBuf>,
}

/// Whether most of the pixels within `r` of each are set.
fn most(m: &[bool], w: i32, h: i32, r: i32) -> Vec<bool> {
    spread(m, w, h, r, |n, all| 2 * n > all)
}

/// Each pixel by how many of those within `r` of it are set.
fn spread(m: &[bool], w: i32, h: i32, r: i32, keep: impl Fn(i32, i32) -> bool) -> Vec<bool> {
    let mut out = vec![false; m.len()];
    for y in 0..h {
        for x in 0..w {
            let (mut n, mut all) = (0, 0);
            for dy in -r..=r {
                for dx in -r..=r {
                    let (px, py) = (x + dx, y + dy);
                    if px >= 0 && py >= 0 && px < w && py < h {
                        all += 1;
                        n += i32::from(m[(py * w + px) as usize]);
                    }
                }
            }
            out[(y * w + x) as usize] = keep(n, all);
        }
    }
    out
}

/// What a shape encloses, set too: every clear pixel the picture's edge
/// can't reach.
fn filled(m: &[bool], w: i32, h: i32) -> Vec<bool> {
    let mut out = vec![true; m.len()];
    let mut todo: Vec<(i32, i32)> = Vec::new();
    for x in 0..w {
        todo.extend([(x, 0), (x, h - 1)]);
    }
    for y in 0..h {
        todo.extend([(0, y), (w - 1, y)]);
    }
    while let Some((x, y)) = todo.pop() {
        if x < 0 || y < 0 || x >= w || y >= h {
            continue;
        }
        let k = (y * w + x) as usize;
        if m[k] || !out[k] {
            continue;
        }
        out[k] = false;
        todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    out
}

/// Where `now` differs from `was` by more than `near` on a channel,
/// traced as filled shapes: specks dropped, pieces a few pixels apart
/// joined, and what they enclose taken with them.
pub(crate) fn changed(now: &Rgba, was: &Rgba, near: u8) -> Vec<bool> {
    let (w, h) = (now.width as i32, now.height as i32);
    let raw: Vec<bool> = (now.pixels.iter().zip(&was.pixels))
        .map(|(a, b)| (0..3).any(|e| a[e].abs_diff(b[e]) > near))
        .collect();
    let m = most(&raw, w, h, 2);
    let m = spread(&m, w, h, JOIN, |n, _| n > 0);
    let m = filled(&m, w, h);
    let m = spread(&m, w, h, JOIN, |n, all| n == all);
    most(&m, w, h, 2)
}

/// `src` with the region tinted as coloured glass: each pixel's colour
/// times the tint, by the strength, less at the region's edge.
pub(crate) fn tinted(src: &Rgba, mask: &[bool], tint: [u8; 3], strength: f64) -> Rgba {
    let (w, h) = (src.width as i32, src.height as i32);
    let mut out = src.clone();
    for y in 0..h {
        for x in 0..w {
            let k = (y * w + x) as usize;
            if !mask[k] {
                continue;
            }
            let (mut n, mut all) = (0.0, 0.0);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (px, py) = (x + dx, y + dy);
                    all += 1.0;
                    if px >= 0 && py >= 0 && px < w && py < h && mask[(py * w + px) as usize] {
                        n += 1.0;
                    }
                }
            }
            let by = strength * n / all;
            let c = src.pixels[k];
            let lit = |e: usize| {
                let t = f64::from(tint[e]) / 255.0;
                (f64::from(c[e]) * (1.0 - by * (1.0 - t))).round() as u8
            };
            out.pixels[k] = [lit(0), lit(1), lit(2), c[3]];
        }
    }
    out
}

/// The candidate of `cell` whose sha256 starts with `p`.
fn candidate(run: &std::path::Path, cell: &str, p: &str) -> Result<pose::Candidate> {
    let hits: Vec<pose::Candidate> = pose::candidates(run, cell)
        .into_iter()
        .filter(|c| c.sha256.starts_with(p) && pose::picture(run, cell, &c.sha256).is_file())
        .collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => bail!("{p}: no candidate of {cell} with a picture starts so"),
        n => bail!("{p}: {n} candidates of {cell} start so"),
    }
}

/// The tint made and kept as a candidate, or with `dry_run` said only.
pub fn run(paths: &Paths, t: &Tint, dry_run: bool) -> Result<Outcome> {
    let run = (t.run.cloned()).unwrap_or_else(|| pose::run_dir(&paths.home, t.game, t.theme));
    if !(0.0..=1.0).contains(&t.strength) {
        bail!("--strength {}: from 0 to 1", t.strength);
    }
    let (rgb, _) = edit::colour_of(t.colour)?;
    let have = pose::candidates(&run, t.cell);
    let of = match t.from {
        Some(p) => candidate(&run, t.cell, p)?,
        None => (have.iter().rev())
            .find(|c| !c.pruned && pose::picture(&run, t.cell, &c.sha256).is_file())
            .cloned()
            .ok_or_else(|| anyhow!("{} has no candidate with a picture", t.cell))?,
    };
    let load = |sha: &str| {
        let f = pose::picture(&run, t.cell, sha);
        Rgba::load(&f).map_err(|x| anyhow!("{}: {x}", f.display()))
    };
    let src = load(&of.sha256)?;
    let boxes: Vec<[u32; 4]> = (t.boxes.iter())
        .map(|b| edit::box_of(b))
        .collect::<Result<_>>()?;
    let inside = (!boxes.is_empty()).then(|| edit::mask_of(&src, &boxes, [0; 3], false));
    let (mask, region) = match t.changed_from {
        Some(p) => {
            let was = candidate(&run, t.cell, p)?;
            let old = load(&was.sha256)?;
            if (old.width, old.height) != (src.width, src.height) {
                bail!(
                    "--changed-from {p}: it is {} by {} and the picture {} by {}",
                    old.width,
                    old.height,
                    src.width,
                    src.height
                );
            }
            let mut m = changed(&src, &old, t.near);
            if let Some(b) = &inside {
                m.iter_mut().zip(b).for_each(|(m, b)| *m &= *b);
            }
            (
                m,
                format!(
                    "where it differs from candidate {} by more than {} on a channel, traced as filled shapes{}",
                    pose::sha12(&was.sha256),
                    t.near,
                    if inside.is_some() {
                        ", inside the boxes"
                    } else {
                        ""
                    }
                ),
            )
        }
        None => match inside {
            Some(b) => (b, "the boxes".to_owned()),
            None => bail!(
                "say the region: --changed-from SHAPREFIX (what an edit changed), --box X,Y,W,H, or both"
            ),
        },
    };
    let on = mask.iter().filter(|m| **m).count();
    if on == 0 {
        bail!("the region holds nothing: {region}");
    }
    let words = format!(
        "gp theme pose tint: the region is {region}; each pixel of it is its own colour times #{} by {}, less at the region's edge. No call.",
        t.colour.trim_start_matches('#').to_uppercase(),
        t.strength
    );
    if dry_run {
        return Ok(Outcome::ok(
            serde_json::json!({ "cell": t.cell, "tint_of": of.sha256, "region_pixels": on, "dry_run": true }),
            format!(
                "{}: a tint of candidate {} (round {}), {on} pixels ({:.1}% of the picture)\n  {words}\ndry run: nothing was written\n",
                t.cell,
                pose::sha12(&of.sha256),
                of.round,
                on as f64 * 100.0 / mask.len() as f64
            ),
        ));
    }
    let tmp = tempfile::tempdir()?;
    let (result, mask_file) = (tmp.path().join("tinted.png"), tmp.path().join("mask.png"));
    fs::write(&result, tinted(&src, &mask, rgb, t.strength).png())?;
    fs::write(
        &mask_file,
        edit::mask_picture(&mask, src.width, src.height).png(),
    )?;
    edit::run(
        paths,
        &edit::Edit {
            game: t.game,
            theme: t.theme,
            cell: t.cell,
            from: Some(&of.sha256),
            boxes: &[],
            mask: Some(&mask_file),
            keep_ground: false,
            words: &words,
            model: "gp tint",
            quality: "none",
            count: 1,
            palette: None,
            redo: t.redo,
            snap: false,
            parts: &[],
            colours: &[],
            element: false,
            result: Some(&result),
            task: Some("gp-tint"),
            credits: Some(0),
            preview: None,
            run: Some(&run),
            api: crate::theme_runway::API,
            poll_ms: 0,
        },
        false,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring an edit changed is traced with what it encloses, a speck
    /// elsewhere is dropped, and the tint darkens the shape alone.
    #[test]
    fn what_an_edit_changed_is_traced_filled_and_tinted_as_glass() {
        let mut was = Rgba::new(40, 30);
        was.pixels.fill([200, 100, 50, 255]);
        let mut now = was.clone();
        for y in 6..22 {
            for x in 8..30 {
                let rim = !(9..19).contains(&y) || !(11..27).contains(&x);
                if rim {
                    now.set(x, y, [90, 100, 50, 255]);
                }
            }
        }
        now.set(36, 3, [0, 0, 0, 255]);
        let m = changed(&now, &was, NEAR);
        let at = |x: u32, y: u32| m[(y * 40 + x) as usize];
        assert!(at(9, 8) && at(18, 14), "the rim and what it encloses");
        assert!(!at(36, 3) && !at(2, 2), "no speck, nothing outside");
        let t = tinted(&now, &m, [0, 0, 255], 0.5);
        assert_eq!(
            t.get(18, 14),
            [100, 50, 50, 255],
            "half the red and green out"
        );
        assert_eq!(t.get(2, 2), now.get(2, 2));
    }
}
