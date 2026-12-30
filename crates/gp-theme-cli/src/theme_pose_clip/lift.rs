//! A clip's figure lifted from its ground by subject (GitHub issue 411;
//! docs/moves.md, "Lifting the figure").
//!
//! A clip made on a plain studio ground is laid over a room that is not
//! that ground. A colour key can't cut it: fur in shade is the ground's
//! grey, and goes clear with it. So the figure is told by its shape. A
//! mask of each frame says what is subject ([`masks`]), and each frame is
//! then lifted with it ([`apply`]):
//!
//! 1. the mask is pulled in a little, so the edge lies on the figure and
//!    not outside it;
//! 2. the ground's colour is taken out of the edge's pixels, which hold
//!    some of it, so they take the colour of what is behind them later;
//! 3. the shadow the model drew on the floor is kept as its own
//!    darkening: black, as opaque as the frame is darker than the ground
//!    there. One on the wall behind the figure is not kept.
//!
//! The ground's colour is measured in each frame and at each place in
//! it ([`ground`]), never taken as known: the same words gave a flat
//! #7F7F7D on one model, and on another a wall of #5F and a floor of #9D
//! with dark corners.
//!
//! The mask comes from the machine's own subject lifting on a Mac (the
//! Vision framework, nothing to download), from BiRefNet's matting model
//! run by `uv`, or from PNGs made elsewhere.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use gp_theme::pix::Rgba;

use super::sized::Fit;

/// The mask's level that is the lifted figure's clear edge: a mask is
/// soft over a few pixels outside the figure, and what is under this is
/// ground.
const EDGE: f64 = 120.0;
/// The least share of a pixel that is figure for the ground's colour to
/// be taken out of it whole: under it the colour is too little to tell.
const LEAST: f64 = 110.0;
/// How far under the ground's grey a pixel is before it is shadow.
const SHADE: f64 = 5.0;
/// How far a pixel of the top and bottom rows is from the ground's
/// colour there, on its farthest channel, to be ground still, and the
/// share of them that must be.
const FLAT: f64 = 28.0;
const FLAT_SHARE: f64 = 0.8;
/// How many pixels at a row's end are its ground's colour there, and how
/// many rows above and below are taken with it.
const ENDS: u32 = 8;
const ROWS: usize = 6;
/// The shadow fades out over this share of the frame's short side at the
/// frame's edge, so it ends softly where the video does.
const FADE: f64 = 0.04;
/// The floor's shadow lies no higher than this share of the figure's
/// height above its lowest row, and fades out over the next share above
/// that. Higher is the wall, where a raised arm's shadow is not kept.
const FLOOR: f64 = 0.25;
const FLOOR_FADE: f64 = 0.08;
/// A strand is a light line no wider than twice this share of the
/// figure's height, and is followed this share of it out from the figure.
const THIN: f64 = 0.004;
const STRAND: f64 = 0.09;
/// How much lighter than what is on both sides of it a strand is at
/// least, and how much more makes it solid, in levels of grey.
const LIGHT: f64 = 8.0;
const LIGHT_FULL: f64 = 40.0;

/// The Mac's subject lifting: one mask a frame, white the subject.
const VISION: &str = r#"import Foundation
import Vision
import CoreImage

// lift OUT_DIR FILE... : each file's subject as a mask, OUT_DIR/NNNNN.png
let a = CommandLine.arguments
let ctx = CIContext()
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
for (i, file) in a.dropFirst(2).enumerated() {
    guard let ci = CIImage(contentsOf: URL(fileURLWithPath: file)) else {
        FileHandle.standardError.write("can't read \(file)\n".data(using: .utf8)!)
        exit(1)
    }
    let handler = VNImageRequestHandler(ciImage: ci)
    let req = VNGenerateForegroundInstanceMaskRequest()
    try handler.perform([req])
    guard let obs = req.results?.first else {
        FileHandle.standardError.write("no subject in \(file)\n".data(using: .utf8)!)
        exit(2)
    }
    let buf = try obs.generateScaledMaskForImage(forInstances: obs.allInstances, from: handler)
    let out = URL(fileURLWithPath: a[1]).appendingPathComponent(String(format: "%05d.png", i))
    try ctx.writePNGRepresentation(of: CIImage(cvPixelBuffer: buf), to: out, format: .RGBA8, colorSpace: cs)
}
"#;

/// BiRefNet's matting model, its code and weights pinned.
const BIREFNET_MODEL: &str = "ZhengPeng7/BiRefNet-matting";
const BIREFNET_REVISION: &str = "8f8a4ff740900da6d8115ebff754bb4daae2e4cd";
const BIREFNET: &str = r#"# /// script
# requires-python = ">=3.11,<3.13"
# dependencies = ["torch==2.16.0", "torchvision==0.29.2", "transformers==5.27.1", "pillow==13.0.0", "timm==1.0.32", "kornia==0.10.0", "einops==0.8.2"]
# ///
# lift.py MODEL REVISION OUT_DIR FILE... : each file's subject as a mask, OUT_DIR/NNNNN.png
import os, sys, torch
from PIL import Image
from torchvision import transforms
from transformers import AutoModelForImageSegmentation

model, revision, out = sys.argv[1:4]
dev = "mps" if torch.backends.mps.is_available() else "cuda" if torch.cuda.is_available() else "cpu"
net = AutoModelForImageSegmentation.from_pretrained(model, revision=revision, trust_remote_code=True).to(dev).eval()
tf = transforms.Compose([
    transforms.Resize((1024, 1024)),
    transforms.ToTensor(),
    transforms.Normalize([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]),
])
for i, file in enumerate(sys.argv[4:]):
    im = Image.open(file).convert("RGB")
    with torch.no_grad():
        p = net(tf(im).unsqueeze(0).to(dev))[-1].sigmoid().cpu()[0, 0]
    transforms.ToPILImage()(p).resize(im.size, Image.LANCZOS).convert("RGB").save(os.path.join(out, f"{i:05d}.png"))
"#;

/// Where a frame's mask comes from.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum By {
    /// The Mac's own subject lifting.
    Vision,
    /// BiRefNet's matting model, run by `uv`.
    Birefnet,
    /// PNGs made elsewhere, one for each frame of the video, in the order
    /// of their names.
    Masks(PathBuf),
}

impl By {
    /// `--lift BY` and `--lift-masks DIR` read: None for `none`. `auto`
    /// is the Mac's own where there is one.
    pub fn read(by: Option<&str>, masks: Option<&Path>) -> Result<Option<Self>> {
        Ok(Some(match (by, masks) {
            (_, Some(d)) => Self::Masks(d.to_owned()),
            (Some("none") | None, None) => return Ok(None),
            (Some("vision"), None) => Self::Vision,
            (Some("birefnet"), None) => Self::Birefnet,
            (Some("auto"), None) if cfg!(target_os = "macos") => Self::Vision,
            (Some("auto"), None) => bail!(
                "--lift auto: this machine has no subject lifting of its own (a Mac's): --lift birefnet runs BiRefNet's matting model with uv, and --lift-masks DIR takes masks made elsewhere, one PNG a frame of the video"
            ),
            (Some(x), None) => bail!("--lift {x}: auto, vision, birefnet or none"),
        }))
    }

    /// As a candidate's settings keep it, and [`By::kept`] read back.
    pub fn kept(&self) -> String {
        match self {
            Self::Vision => "vision".to_owned(),
            Self::Birefnet => format!("birefnet {BIREFNET_MODEL}@{BIREFNET_REVISION}"),
            Self::Masks(d) => format!("masks {}", d.display()),
        }
    }

    pub fn of_kept(kept: &str) -> Option<Self> {
        match kept.split_once(' ') {
            None if kept == "vision" => Some(Self::Vision),
            Some(("birefnet", _)) => Some(Self::Birefnet),
            Some(("masks", d)) => Some(Self::Masks(PathBuf::from(d))),
            _ => None,
        }
    }

    /// In words, for what the cut says.
    pub fn said(&self) -> String {
        match self {
            Self::Vision => "the Mac's own subject lifting".to_owned(),
            Self::Birefnet => format!("BiRefNet's matting model ({BIREFNET_MODEL})"),
            Self::Masks(d) => format!("the masks in {}", d.display()),
        }
    }
}

/// What a cut is told of a lift: the source, and the home its helper is
/// kept in.
pub(super) struct Ask {
    pub by: By,
    pub home: PathBuf,
    /// Whether the floor's shadow stays in the pictures.
    pub shadow: bool,
    /// Whether fine light strands past the mask's edge are kept.
    pub strands: bool,
}

fn ran(mut c: Command, what: &str, hint: &str) -> Result<()> {
    let out = c
        .output()
        .map_err(|e| anyhow!("{what} can't be run ({e}): {hint}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last: Vec<&str> = err.lines().rev().take(6).collect();
        bail!(
            "{what} failed: {}",
            last.into_iter().rev().collect::<Vec<_>>().join(" | ")
        );
    }
    Ok(())
}

/// The Mac's helper, built once from [`VISION`] and kept in the home.
fn vision(home: &Path) -> Result<PathBuf> {
    if !cfg!(target_os = "macos") {
        bail!(
            "--lift vision: a Mac's own subject lifting, and this is not one: --lift birefnet, or --lift-masks DIR"
        );
    }
    let dir = home.join("work/lift");
    let name = format!("lift-{}", &super::sha_of(VISION.as_bytes())[..12]);
    let bin = dir.join(&name);
    if bin.is_file() {
        return Ok(bin);
    }
    fs::create_dir_all(&dir)?;
    let src = dir.join(format!("{name}.swift"));
    fs::write(&src, VISION)?;
    let mut c = Command::new("swiftc");
    c.arg("-O").arg(&src).arg("-o").arg(&bin);
    ran(
        c,
        "swiftc",
        "the Mac's subject lifting is built with it once (xcode-select --install); or --lift birefnet, or --lift-masks DIR",
    )?;
    Ok(bin)
}

/// The mask of each of `files`, white the subject, at the file's size.
/// `picked` are their places in the video's `all` frames, which masks
/// made elsewhere are found by.
pub(super) fn masks(
    ask: &Ask,
    files: &[PathBuf],
    picked: &[usize],
    all: usize,
) -> Result<Vec<Rgba>> {
    let load = |f: &Path| Rgba::load(f).map_err(|e| anyhow!("the mask {}: {e}", f.display()));
    if let By::Masks(dir) = &ask.by {
        let made = crate::theme_clip::Frames::of_dir(dir, 1.0)?.files;
        if made.len() != all {
            bail!(
                "--lift-masks {}: {} PNGs for the video's {all} frames: one a frame, in the order of their names",
                dir.display(),
                made.len()
            );
        }
        return picked.iter().map(|i| load(&made[*i])).collect();
    }
    let out = tempfile::tempdir()?;
    let mut c = match &ask.by {
        By::Vision => {
            let mut c = Command::new(vision(&ask.home)?);
            c.arg(out.path());
            c
        }
        _ => {
            let script = out.path().join("lift.py");
            fs::write(&script, BIREFNET)?;
            let mut c = Command::new("uv");
            c.args(["run", "--quiet"])
                .arg(&script)
                .args([BIREFNET_MODEL, BIREFNET_REVISION])
                .arg(out.path());
            c
        }
    };
    c.args(picked.iter().map(|i| &files[*i]));
    match &ask.by {
        By::Vision => ran(c, "the Mac's subject lifting", "")?,
        _ => ran(
            c,
            "uv",
            "BiRefNet runs in a Python that uv makes for it (https://docs.astral.sh/uv); its first run downloads PyTorch and the model, about 3 GB",
        )?,
    }
    (0..picked.len())
        .map(|k| {
            load(&out.path().join(format!("{k:05}.png")))
                .with_context(|| format!("frame {}", picked[k]))
        })
        .collect()
}

fn grey(c: [u8; 4]) -> f64 {
    (f64::from(c[0]) * 299.0 + f64::from(c[1]) * 587.0 + f64::from(c[2]) * 114.0) / 1000.0
}

/// A frame's plain ground: its colour at each row's two ends, and so at
/// every pixel between them. A studio's ground is seldom one colour: it
/// shades from a wall to a floor, and darkens toward the corners.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Ground {
    left: Vec<[f64; 3]>,
    right: Vec<[f64; 3]>,
    width: u32,
}

impl Ground {
    /// The ground's colour at a pixel.
    pub fn at(&self, x: u32, y: u32) -> [f64; 3] {
        let t = f64::from(x) / f64::from(self.width.max(2) - 1);
        let (l, r) = (self.left[y as usize], self.right[y as usize]);
        [0, 1, 2].map(|e| l[e] * (1.0 - t) + r[e] * t)
    }
}

/// The frame's ground when it is plain: each row's ends are the mean of
/// the few pixels at them, over the rows near, and the top and bottom
/// rows lie on the colours between. A row's end the figure of `mask`
/// reaches (an arm flung to the frame's side) is no ground: it takes the
/// colour between the nearest rows above and below whose end is clear, or
/// its colour would be read as the ground's along the whole row and the
/// true ground there kept as a shadow. None for a frame on a setting of
/// many colours, which has no ground to measure a shadow against, and for
/// one whose figure covers a whole side.
pub(super) fn ground(frame: &Rgba, mask: &Rgba) -> Option<Ground> {
    let (w, h) = (frame.width, frame.height);
    if w < 2 * ENDS || h < 2 {
        return None;
    }
    let end = |x0: u32, y: u32| {
        let mut sum = [0.0; 3];
        for x in x0..x0 + ENDS {
            let c = frame.get(x, y);
            for e in 0..3 {
                sum[e] += f64::from(c[e]);
            }
        }
        sum.map(|s| s / f64::from(ENDS))
    };
    let masked = [mask.width, mask.height] == [w, h];
    let side = |x0: u32| -> Option<Vec<[f64; 3]>> {
        let mut rows: Vec<[f64; 3]> = (0..h).map(|y| end(x0, y)).collect();
        // The rows whose end the figure is at, and the few beside them its
        // soft edge and its blur reach.
        let at: Vec<bool> = (0..h)
            .map(|y| masked && (x0..x0 + ENDS).any(|x| mask.get(x, y)[0] > 0))
            .collect();
        let taken: Vec<bool> = (0..h as usize)
            .map(|y| at[y.saturating_sub(ROWS)..(y + ROWS + 1).min(h as usize)].contains(&true))
            .collect();
        if taken.iter().all(|t| *t) {
            return None;
        }
        for y in (0..h as usize).filter(|y| taken[*y]) {
            let above = (0..y).rev().find(|j| !taken[*j]);
            let below = (y + 1..h as usize).find(|j| !taken[*j]);
            rows[y] = match (above, below) {
                (Some(a), Some(b)) => {
                    let t = (y - a) as f64 / (b - a) as f64;
                    [0, 1, 2].map(|e| rows[a][e] * (1.0 - t) + rows[b][e] * t)
                }
                (Some(j), None) | (None, Some(j)) => rows[j],
                (None, None) => rows[y],
            };
        }
        Some(
            (0..h as usize)
                .map(|y| {
                    let near = &rows[y.saturating_sub(ROWS)..(y + ROWS + 1).min(h as usize)];
                    [0, 1, 2].map(|e| near.iter().map(|c| c[e]).sum::<f64>() / near.len() as f64)
                })
                .collect(),
        )
    };
    let g = Ground {
        left: side(0)?,
        right: side(w - ENDS)?,
        width: w,
    };
    let on = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .filter(|(x, y)| {
            let (c, at) = (frame.get(*x, *y), g.at(*x, *y));
            (0..3).all(|e| (f64::from(c[e]) - at[e]).abs() <= FLAT)
        })
        .count();
    (on as f64 >= FLAT_SHARE * f64::from(2 * w)).then_some(g)
}

/// The frame's grey, each pixel the mean of the five by five round it.
fn smooth(frame: &Rgba) -> Vec<f64> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    // Sums of the grey over the box from the top left to each pixel.
    let mut sum = vec![0.0; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0.0;
        for x in 0..w {
            row += grey(frame.get(x as u32, y as u32));
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(2), (y + 3).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(2), (x + 3).min(w));
            let at = |x: usize, y: usize| sum[y * (w + 1) + x];
            out[y * w + x] = (at(x1, y1) - at(x0, y1) - at(x1, y0) + at(x0, y0))
                / ((x1 - x0) * (y1 - y0)) as f64;
        }
    }
    out
}

/// A frame lifted: the figure and its shadow on clear, and the figure's
/// own box, `[x0, y0, x1, y1)`, the shadow not in it.
pub(super) struct Lifted {
    pub img: Rgba,
    pub figure: Option<[u32; 4]>,
}

/// Lifts `frame` by its `mask` (white the subject). `ground` is the
/// frame's plain ground: with one the ground's colour is taken out of the
/// edge and the shadow is kept, and with none the mask alone cuts. With
/// `shadow` false no shadow is kept either way. With `strands` and a
/// ground, the fine light lines that reach out of the figure are kept
/// too ([`thin`]).
pub(super) fn apply(
    frame: &Rgba,
    mask: &Rgba,
    ground: Option<&Ground>,
    shadow: bool,
    strands: bool,
) -> Result<Lifted> {
    if [mask.width, mask.height] != [frame.width, frame.height] {
        bail!(
            "a mask is {} by {} and its frame {} by {}",
            mask.width,
            mask.height,
            frame.width,
            frame.height
        );
    }
    let (w, h) = (frame.width, frame.height);
    let lum = ground.filter(|_| shadow).map(|_| smooth(frame));
    let fade = (FADE * f64::from(w.min(h))).max(1.0);
    let mut img = Rgba::new(w, h);
    let mut b = [u32::MAX, u32::MAX, 0, 0];
    // The rows the figure stands in, for where the floor's shadow may lie.
    let rows: Vec<u32> = (0..h)
        .filter(|y| (0..w).any(|x| f64::from(mask.get(x, *y)[0]) > EDGE))
        .collect();
    let floor = |y: u32| match (rows.first(), rows.last()) {
        (Some(top), Some(foot)) => {
            let tall = f64::from(foot - top + 1);
            let line = f64::from(*foot) - FLOOR * tall;
            ((f64::from(y) - line) / (FLOOR_FADE * tall).max(1.0) + 1.0).clamp(0.0, 1.0)
        }
        _ => 1.0,
    };
    for y in 0..h {
        for x in 0..w {
            let c = frame.get(x, y);
            let t =
                ((f64::from(mask.get(x, y)[0]) - EDGE) * 255.0 / (255.0 - EDGE)).clamp(0.0, 255.0);
            let at = ground.map(|g| g.at(x, y));
            let shadow = at.zip(lum.as_ref()).map_or(0.0, |(g, lum)| {
                let g = (g[0] * 299.0 + g[1] * 587.0 + g[2] * 114.0) / 1000.0;
                let edge = f64::from(x.min(y).min(w - 1 - x).min(h - 1 - y));
                let dark = (g - SHADE - lum[(y * w + x) as usize]) * 510.0 / g.max(1.0);
                dark.clamp(0.0, 255.0) * (edge / fade).min(1.0) * floor(y)
            });
            if t > 0.0 {
                // The pixel is part figure and part ground: the figure's
                // colour is what is left with the ground's share out.
                let own = |e: usize| match at {
                    Some(g) => {
                        let g = g[e];
                        (g + (f64::from(c[e]) - g) * 255.0 / t.max(LEAST)).clamp(0.0, 255.0) as u8
                    }
                    None => c[e],
                };
                img.set(x, y, [own(0), own(1), own(2), t.max(shadow).round() as u8]);
                if t >= 128.0 {
                    b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                }
            } else if shadow >= 1.0 {
                img.set(x, y, [0, 0, 0, shadow.round() as u8]);
            }
        }
    }
    if let (true, Some(g)) = (strands, ground)
        && let (Some(top), Some(foot)) = (rows.first(), rows.last())
    {
        for (k, a) in thin(frame, mask, f64::from(foot - top + 1)) {
            let (x, y) = (k as u32 % w, k as u32 / w);
            let a8 = (a * 255.0).round() as u8;
            if a8 <= img.get(x, y)[3] {
                continue;
            }
            // Part strand and part ground, as the edge is: the ground's
            // share comes out of its colour.
            let (c, at) = (frame.get(x, y), g.at(x, y));
            let own = |e: usize| {
                (at[e] + (f64::from(c[e]) - at[e]) / a.max(0.45)).clamp(0.0, 255.0) as u8
            };
            img.set(x, y, [own(0), own(1), own(2), a8]);
        }
    }
    Ok(Lifted {
        img,
        figure: (b[2] > b[0]).then_some(b),
    })
}

/// `v` with what is light and narrower than `2 * r + 1` taken out: each
/// pixel the least of the square round it, then the most of those.
fn opened(v: &[f64], w: usize, h: usize, r: usize) -> Vec<f64> {
    let pass = |v: &[f64], most: bool, down: bool| -> Vec<f64> {
        let (n, m) = if down { (h, w) } else { (w, h) };
        let at = |i: usize, j: usize| if down { v[i * w + j] } else { v[j * w + i] };
        let mut out = vec![0.0; w * h];
        for j in 0..m {
            for i in 0..n {
                let run = (i.saturating_sub(r)..(i + r + 1).min(n)).map(|i| at(i, j));
                let x = if most {
                    run.fold(f64::MIN, f64::max)
                } else {
                    run.fold(f64::MAX, f64::min)
                };
                out[if down { i * w + j } else { j * w + i }] = x;
            }
        }
        out
    };
    let least = pass(&pass(v, false, false), false, true);
    pass(&pass(&least, true, false), true, true)
}

/// The fine light strands of `frame` that reach out of the figure of
/// `mask`, `tall` pixels high: each pixel's place and how much of it is
/// strand, to 1. A whisker or a wisp of hair is a pixel or two wide, and
/// a mask ends at the figure's solid edge: it keeps one in some frames
/// and drops it in the next. A strand is told by its shape, not by being
/// light: a thin line lighter than what is on both sides of it, that
/// runs out from the figure. A model's soft light round a figure and the
/// blur of a light edge are lighter than the ground too, but wide, and
/// are not kept; nor is the ground seen through a slit between two parts
/// of the figure, which is no lighter than the ground beside it.
fn thin(frame: &Rgba, mask: &Rgba, tall: f64) -> Vec<(usize, f64)> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let r = ((THIN * tall).round() as usize).max(2);
    let figure: Vec<bool> = (mask.pixels.iter())
        .map(|m| f64::from(m[0]) > EDGE)
        .collect();
    let v: Vec<f64> = frame.pixels.iter().map(|c| grey(*c)).collect();
    // The figure as light as can be: a slit in it is then no line.
    let lit: Vec<f64> = (0..w * h)
        .map(|k| if figure[k] { 255.0 } else { v[k] })
        .collect();
    let (open, open_lit) = (opened(&v, w, h, r), opened(&lit, w, h, r));
    let much = |k: usize| (v[k] - open[k]).min(lit[k] - open_lit[k]);
    // Out from the figure along what is thin and light, a step at a time.
    let reach = (STRAND * tall).max(2.0) as usize;
    let mut seen = figure.clone();
    let mut edge: Vec<usize> = (0..w * h).filter(|k| figure[*k]).collect();
    let mut out = Vec::new();
    for _ in 0..reach {
        let mut next = Vec::new();
        for k in edge {
            let (x, y) = (k % w, k / w);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = ny * w + nx;
                    if !seen[n] && much(n) > LIGHT {
                        seen[n] = true;
                        next.push(n);
                        out.push((n, ((much(n) - LIGHT) / (LIGHT_FULL - LIGHT)).min(1.0)));
                    }
                }
            }
        }
        if next.is_empty() {
            break;
        }
        edge = next;
    }
    out
}

/// A still lifted (`gp theme actor new --lift`): the figure of `raw`, the
/// picture at `file`, with its ground's colour out of its edge and no
/// shadow, cut to the figure's own box. None for `none`.
pub(crate) fn still(
    by: Option<&str>,
    home: &Path,
    file: &Path,
    raw: &Rgba,
) -> Result<Option<(Rgba, String)>> {
    let Some(by) = By::read(by, None)? else {
        return Ok(None);
    };
    let ask = Ask {
        by,
        home: home.to_owned(),
        shadow: true,
        strands: false,
    };
    let mask = masks(&ask, &[file.to_owned()], &[0], 1)?;
    let l = apply(raw, &mask[0], ground(raw, &mask[0]).as_ref(), true, false)?;
    let Some([x0, y0, x1, y1]) = l.figure else {
        bail!("no figure was found in {} to lift", file.display());
    };
    // A still keeps no shadow: one cut off at the figure's box is a hard
    // patch at its feet. A clip's frames keep theirs whole.
    let mut img = Rgba::new(x1 - x0, y1 - y0);
    for y in y0..y1 {
        for x in x0..x1 {
            if f64::from(mask[0].get(x, y)[0]) > EDGE {
                img.set(x - x0, y - y0, l.img.get(x, y));
            }
        }
    }
    Ok(Some((img, ask.by.said())))
}

/// The figure of a lifted clip: how tall it stands is the median of its
/// frames' heights and its foot line the median of their lowest rows, so
/// a jump or a raised arm changes neither; its middle is the mean of
/// theirs. `holds` are the boxes of all that is not clear in each frame,
/// the shadow too: the clip's pictures are the one box that holds them.
pub(super) fn fit(figures: &[[u32; 4]], holds: &[[u32; 4]]) -> Fit {
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let of = |f: fn(&[u32; 4]) -> f64| figures.iter().map(f).collect::<Vec<f64>>();
    let mid = of(|b| f64::from(b[0] + b[2]) / 2.0);
    Fit {
        crop: holds.iter().fold([u32::MAX, u32::MAX, 0, 0], |u, b| {
            [
                u[0].min(b[0]),
                u[1].min(b[1]),
                u[2].max(b[2]),
                u[3].max(b[3]),
            ]
        }),
        height: median(of(|b| f64::from(b[3] - b[1]))) as u32,
        foot: [
            mid.iter().sum::<f64>() / mid.len() as f64,
            median(of(|b| f64::from(b[3]))),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A figure on a flat grey ground with a shadow beside it: the lift
    /// keeps the figure whole though its middle is the ground's grey,
    /// takes the ground out of its edge, and keeps the shadow as black
    /// that is part clear.
    #[test]
    fn a_figure_the_grounds_grey_is_kept_and_its_shadow_darkens() {
        let g = [128u8, 128, 128];
        let mut frame = Rgba::new(40, 40);
        let mut mask = Rgba::new(40, 40);
        for y in 0..40 {
            for x in 0..40 {
                frame.set(x, y, [g[0], g[1], g[2], 255]);
                mask.set(x, y, [0, 0, 0, 255]);
            }
        }
        for y in 8..24 {
            for x in 10..20 {
                // Orange, but for a patch as grey as the ground.
                let grey = (12..16).contains(&x) && (12..16).contains(&y);
                frame.set(
                    x,
                    y,
                    if grey {
                        [128, 128, 128, 255]
                    } else {
                        [220, 120, 40, 255]
                    },
                );
                mask.set(x, y, [255, 255, 255, 255]);
            }
        }
        // The edge's column: half figure in the frame, and soft in the mask.
        for y in 8..24 {
            frame.set(20, y, [174, 124, 84, 255]);
            mask.set(20, y, [188, 188, 188, 255]);
        }
        for y in 26..32 {
            for x in 8..30 {
                frame.set(x, y, [64, 64, 64, 255]);
            }
        }
        // An arm's shadow on the wall, beside the figure's middle.
        for y in 9..15 {
            for x in 23..30 {
                frame.set(x, y, [64, 64, 64, 255]);
            }
        }
        let plain = ground(&frame, &mask).expect("a flat ground is plain");
        assert_eq!(plain.at(3, 30), [128.0; 3]);
        let l = apply(&frame, &mask, Some(&plain), true, false).unwrap();
        assert_eq!(l.figure, Some([10, 8, 21, 24]));
        assert_eq!(l.img.get(13, 13), [128, 128, 128, 255], "grey fur stays");
        assert_eq!(l.img.get(2, 2)[3], 0, "the ground is clear");
        // (188 - 120) * 255 / 135 = 128: half figure, its own colour back.
        let edge = l.img.get(20, 12);
        assert_eq!(edge[3], 128);
        assert!(
            edge[0] > 210 && edge[2] < 50,
            "the ground is out of the edge: {edge:?}"
        );
        let shadow = l.img.get(18, 29);
        assert_eq!(&shadow[..3], &[0, 0, 0]);
        assert!(shadow[3] > 200, "the shadow darkens: {shadow:?}");
        assert_eq!(l.img.get(26, 12)[3], 0, "no shadow on the wall");
        // An arm flung to the frame's side: its rows' ground is the rows'
        // beside them, not the arm's white, and no shadow runs along them.
        for y in 2..6 {
            for x in 0..12 {
                frame.set(x, y, [250, 250, 250, 255]);
                mask.set(x, y, [255, 255, 255, 255]);
            }
        }
        let plain = ground(&frame, &mask).expect("the ground is still plain");
        assert_eq!(plain.at(3, 4), [128.0; 3]);
        let l = apply(&frame, &mask, Some(&plain), true, false).unwrap();
        assert_eq!(l.img.get(30, 4)[3], 0, "no shadow beside the arm");
        // No flat ground: the mask alone cuts, and no shadow is kept.
        let l = apply(&frame, &mask, None, true, false).unwrap();
        assert_eq!(l.img.get(18, 29)[3], 0);
        assert_eq!(l.img.get(20, 12), [174, 124, 84, 128]);
        // Asked to leave the shadow out: the floor is clear, the edge the same.
        let l = apply(&frame, &mask, Some(&plain), false, false).unwrap();
        assert_eq!(l.img.get(18, 29)[3], 0);
        assert_eq!(l.img.get(20, 12)[3], 128);
        // A whisker past the mask's edge, a line one pixel wide: kept only
        // when strands are.
        frame.set(21, 16, [230, 230, 230, 255]);
        frame.set(22, 16, [230, 230, 230, 255]);
        // A soft light beside the figure, lighter than the ground and wide.
        for y in 19..24 {
            for x in 21..29 {
                frame.set(x, y, [150, 150, 150, 255]);
            }
        }
        // Two dark parts of the figure, and the ground in a slit between.
        for y in [1, 2, 4, 5] {
            for x in 24..30 {
                frame.set(x, y, [30, 30, 30, 255]);
                mask.set(x, y, [255, 255, 255, 255]);
            }
        }
        let l = apply(&frame, &mask, Some(&plain), false, false).unwrap();
        assert_eq!(l.img.get(22, 16)[3], 0);
        let l = apply(&frame, &mask, Some(&plain), false, true).unwrap();
        assert_eq!(l.img.get(22, 16), [230, 230, 230, 255], "the whisker");
        assert_eq!(l.img.get(22, 21)[3], 0, "a wide light is no strand");
        assert_eq!(l.img.get(21, 19)[3], 0, "nor is its corner");
        assert_eq!(l.img.get(26, 3)[3], 0, "nor the ground in a slit");
        assert_eq!(l.img.get(26, 12)[3], 0, "nor a shadow");
    }
}
