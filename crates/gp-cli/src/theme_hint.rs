//! A character's hint sheet (GitHub issue 222, from the research on issue
//! 220): one picture that shows him as already finished, sent as `@look`
//! in the raw candidate's place when the theme says so
//! (`prompts/theme.toml`'s `look_sheet = true`).
//!
//! What it is: the figure of the look pose's picked picture, cut from its
//! ground and set on the calling pose's own ground (magenta, or the
//! character's `ground`), large, over eight swatches of its main colours.
//! What the research found, in the order it shaped this:
//!
//! - A sheet on white darkened the returned ground in half the pictures;
//!   on the key colour in none of 36. So the ground is the call's own.
//! - The model copies the sheet's edge, colour and eyes alike, so the pose
//!   it is cut from is the owner's choice, his cleanest.
//! - A head cut flat across sent 5 of 16 pictures off the frame (a small
//!   whole body, a scene); the whole figure none of 18. So the whole
//!   figure goes, as the candidate frames it.
//! - The figure is cut by a flood from the border, so skin of the ground's
//!   own colour stays in it.
//!
//! The sheet is made from a generated picture, not from the ROM. It is
//! kept in the run folder (`RUN/hints/`) and named by what made it, so a
//! new pick or another ground makes another file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gp_theme::pix::Rgba;

/// The sheet's side, the size a model's reference is sent at.
const SIDE: u32 = 1024;
/// The room the figure fits, above the swatches.
const ROOM: (u32, u32) = (1000, 800);
/// How far a pixel's channels may be from the ground's, summed, and be
/// ground when the flood reaches it.
const NEAR: u32 = 110;

/// The picture's figure: what a flood from the border over pixels near the
/// border's own colour does not reach.
fn figure(img: &Rgba) -> Vec<bool> {
    let (w, h) = (img.width as usize, img.height as usize);
    // The ground: the median of a band inside the top edge (a returned
    // picture's outermost rows are not always its ground's colour).
    let mut band: Vec<[u8; 4]> = (4..12.min(h))
        .flat_map(|y| (4..w.saturating_sub(4)).map(move |x| (x, y)))
        .map(|(x, y)| img.pixels[y * w + x])
        .collect();
    if band.is_empty() {
        return vec![true; w * h];
    }
    let mut ground = [0u8; 3];
    for (i, g) in ground.iter_mut().enumerate() {
        band.sort_by_key(|p| p[i]);
        *g = band[band.len() / 2][i];
    }
    let near = |i: usize| {
        let p = img.pixels[i];
        let (x, y) = (i % w, i / w);
        x < 3
            || y < 3
            || x + 3 >= w
            || y + 3 >= h
            || (0..3)
                .map(|c| u32::from(p[c].abs_diff(ground[c])))
                .sum::<u32>()
                <= NEAR
    };
    let mut reached = vec![false; w * h];
    let mut todo: Vec<usize> = Vec::new();
    for x in 0..w {
        todo.push(x);
        todo.push((h - 1) * w + x);
    }
    for y in 0..h {
        todo.push(y * w);
        todo.push(y * w + w - 1);
    }
    while let Some(i) = todo.pop() {
        if reached[i] || !near(i) {
            continue;
        }
        reached[i] = true;
        let (x, y) = (i % w, i / w);
        if x > 0 {
            todo.push(i - 1);
        }
        if x + 1 < w {
            todo.push(i + 1);
        }
        if y > 0 {
            todo.push(i - w);
        }
        if y + 1 < h {
            todo.push(i + w);
        }
    }
    reached.iter().map(|r| !r).collect()
}

/// The hint sheet of a finished picture on `ground`. None for a picture
/// with no figure to show.
/// What a sheet shows above its swatches (`look_sheet_form`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    Figure,
    Head,
    Colours,
}

impl Form {
    pub(crate) fn of(name: &str) -> Form {
        match name.trim() {
            "head" => Form::Head,
            "colours" | "colors" => Form::Colours,
            _ => Form::Figure,
        }
    }
    fn tag(self) -> &'static str {
        match self {
            Form::Figure => "",
            Form::Head => "-head",
            Form::Colours => "-colours",
        }
    }
}

/// The part of a figure's height a head sheet keeps, from its top.
const HEAD: f64 = 0.45;

pub(crate) fn sheet(img: &Rgba, ground: [u8; 3], form: Form) -> Option<Rgba> {
    let (w, h) = (img.width as usize, img.height as usize);
    let fig = figure(img);
    // The figure's box by rows and columns that hold more than a speck.
    let rows: Vec<usize> = (0..h)
        .filter(|y| (0..w).filter(|x| fig[y * w + x]).count() > 8)
        .collect();
    let cols: Vec<usize> = (0..w)
        .filter(|x| (0..h).filter(|y| fig[y * w + x]).count() > 8)
        .collect();
    let (&y0, &y1, &x0, &x1) = (rows.first()?, rows.last()?, cols.first()?, cols.last()?);
    // A head sheet keeps the top of the figure, at that part's own width.
    let (y1, x0, x1) = if form == Form::Head {
        let y1 = y0 + (((y1 - y0 + 1) as f64 * HEAD) as usize).max(1) - 1;
        let in_top: Vec<usize> = (x0..=x1)
            .filter(|x| (y0..=y1).filter(|y| fig[y * w + x]).count() > 8)
            .collect();
        (
            y1,
            in_top.first().copied().unwrap_or(x0),
            in_top.last().copied().unwrap_or(x1),
        )
    } else {
        (y1, x0, x1)
    };
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    let g = [ground[0], ground[1], ground[2], 255];
    let mut out = Rgba::new(SIDE, SIDE);
    out.pixels.fill(g);
    // The figure at one scale both ways, as large as its room, centred at
    // the top; each pixel of the sheet takes the nearest of the picture's.
    let k = (f64::from(ROOM.0) / bw as f64).min(f64::from(ROOM.1) / bh as f64);
    let (sw, sh) = (
        ((bw as f64 * k) as u32).max(1),
        ((bh as f64 * k) as u32).max(1),
    );
    let ox = (SIDE - sw) / 2;
    for y in 0..if form == Form::Colours { 0 } else { sh } {
        for x in 0..sw {
            let sx = x0 + ((f64::from(x) + 0.5) / k) as usize;
            let sy = y0 + ((f64::from(y) + 0.5) / k) as usize;
            let i = sy.min(h - 1) * w + sx.min(w - 1);
            if fig[i] {
                let p = img.pixels[i];
                out.set(ox + x, 12 + y, [p[0], p[1], p[2], 255]);
            }
        }
    }
    // Eight swatches: the figure's colours in bins of 32 a channel, the
    // eight fullest, each its bin's mean.
    let mut bins: BTreeMap<[u8; 3], (u64, [u64; 3])> = BTreeMap::new();
    for (i, p) in img.pixels.iter().enumerate() {
        if fig[i] {
            let e = bins.entry([p[0] / 32, p[1] / 32, p[2] / 32]).or_default();
            e.0 += 1;
            for (sum, v) in e.1.iter_mut().zip(p) {
                *sum += u64::from(*v);
            }
        }
    }
    let mut full: Vec<(u64, [u64; 3])> = bins.into_values().collect();
    full.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (n, (count, sum)) in full.iter().take(8).enumerate() {
        let c = [
            (sum[0] / count) as u8,
            (sum[1] / count) as u8,
            (sum[2] / count) as u8,
            255,
        ];
        // Swatches alone fill the sheet, four to a row; under a figure
        // they are one row at its foot.
        let (px, py, side_x, side_y) = if form == Form::Colours {
            (
                12 + (n as u32 % 4) * 252,
                12 + (n as u32 / 4) * 506,
                244,
                494,
            )
        } else {
            (12 + n as u32 * 126, 832, 116, 180)
        };
        for y in 0..side_y {
            for x in 0..side_x {
                out.set(px + x, py + y, c);
            }
        }
    }
    Some(out)
}

/// The sheet of `picture` (a look pose's picked candidate) for a call of
/// `cell`, written under `RUN/hints` and named by the picture's hash and
/// the ground. None when the picture can't be read or has no figure: the
/// call then sends the picture itself, as before.
pub(crate) fn sheet_file(run: &Path, cell: &str, picture: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(picture).ok()?;
    let ground = gp_mcp::layers::ground_of(run, cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1);
    let sha = crate::theme_pose_refs::sha_of(&bytes);
    let form = Form::of(
        &gp_mcp::layers::read(run)
            .map(|l| l.theme.look_sheet_form)
            .unwrap_or_default(),
    );
    let f = run.join("hints").join(format!(
        "{}-{:02x}{:02x}{:02x}{}.png",
        &sha[..12],
        ground[0],
        ground[1],
        ground[2],
        form.tag()
    ));
    if !f.is_file() {
        let made = sheet(&Rgba::from_png(&bytes).ok()?, ground, form)?;
        std::fs::create_dir_all(f.parent()?).ok()?;
        std::fs::write(&f, made.png()).ok()?;
    }
    Some(f)
}

/// The picture a pose's `@look` sends: the look pose's picked candidate,
/// or its hint sheet when the theme's `look_sheet` is on.
pub(crate) fn look_sent(run: &Path, cell: &str, picture: PathBuf) -> PathBuf {
    if gp_mcp::layers::read(run).is_some_and(|l| l.theme.look_sheet) {
        sheet_file(run, cell, &picture).unwrap_or(picture)
    } else {
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A figure on a noisy magenta ground, with a patch of the ground's own
    /// colour inside it: the sheet has the whole figure, patch and all, on
    /// the asked ground, large, and its commonest colour as the first
    /// swatch.
    #[test]
    fn a_sheet_is_the_whole_figure_on_the_ground_over_its_colours() {
        let mut img = Rgba::new(200, 200);
        for (i, p) in img.pixels.iter_mut().enumerate() {
            *p = [240 + (i % 7) as u8, 50, 230 + (i % 5) as u8, 255];
        }
        for y in 60..160 {
            for x in 80..130 {
                let edge = !(84..126).contains(&x) || !(64..156).contains(&y);
                img.set(
                    x,
                    y,
                    if edge {
                        [20, 10, 20, 255]
                    } else {
                        [120, 30, 140, 255]
                    },
                );
            }
        }
        // Skin of the ground's colour, enclosed by the outline.
        for y in 100..110 {
            for x in 100..110 {
                img.set(x, y, [242, 50, 232, 255]);
            }
        }
        let s = sheet(&img, [0, 255, 0], Form::Figure).unwrap();
        assert_eq!((s.width, s.height), (1024, 1024));
        assert_eq!(s.get(2, 2), [0, 255, 0, 255], "the ground asked for");
        // The figure is 50 by 100 and fills the room's height: 8 a pixel.
        assert_eq!(s.get(512, 12 + 400)[..3], [120, 30, 140], "his body");
        assert_eq!(s.get(512 - 190, 12 + 400)[..3], [20, 10, 20], "his outline");
        let patch = s.get(512 + 4 * 8 - 200 + 200, 12 + 45 * 8);
        assert_eq!(patch[..3], [242, 50, 232], "the enclosed patch stays");
        assert_eq!(s.get(20, 900)[..3], [120, 30, 140], "the first swatch");
        assert_eq!(s.get(1010, 500), [0, 255, 0, 255], "ground beside him");
        // No figure, no sheet.
        let mut flat = Rgba::new(64, 64);
        flat.pixels.fill([255, 0, 255, 255]);
        assert!(sheet(&flat, [255, 0, 255], Form::Figure).is_none());
        // A head sheet keeps the top 45 of his 100 rows, so he is drawn
        // larger: body where the whole figure's sheet has ground.
        let head = sheet(&img, [0, 255, 0], Form::Head).unwrap();
        assert_eq!(s.get(512 - 300, 12 + 300), [0, 255, 0, 255]);
        assert_eq!(head.get(512 - 300, 12 + 300)[..3], [120, 30, 140]);
        // Swatches alone: no figure, the first swatch large.
        let colours = sheet(&img, [0, 255, 0], Form::Colours).unwrap();
        assert_eq!(colours.get(130, 250)[..3], [120, 30, 140]);
        assert_eq!(colours.get(130, 760)[..3], [0, 255, 0], "no fifth colour");
    }
}
