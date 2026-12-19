//! An item of a theme, a picture that is no character's pose, made on an
//! image model from its element record and approved into the theme, the
//! way a pose is (docs/theme-kit.md, "Elements"; docs/formats/element.md;
//! GitHub issue 101; gp_mcp::element).
//!
//! - [`generate`] composes a prompt record's prompt, sends it with the
//!   record's references through `gp theme generate`'s own paid path
//!   ([`crate::theme_generate::item_run`]), keeps each result as a
//!   candidate, runs the record's steps on it and measures the built
//!   output against the picture the theme has ([`measure`]).
//! - [`candidates`] lists them.
//! - [`approve`] writes one candidate's outputs into the theme and fills
//!   the record's source from it, so the record alone is the recipe.
//! - [`skeleton`] is what `gp theme element new --kind prompt` starts a
//!   record with: the steps that land an object drawn on a flat backdrop
//!   in one box of one canvas, whatever size and margin the model gave it.
//!
//! The steps are what make a new generation usable: `key`, `cut` by
//! object and `fit_box` take no number fitted to one sample, so a result
//! of another size, with its object elsewhere, comes out at the same size
//! in the same place.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::element::{self, Candidate, Fit, FitBy, Prompt, Record, Source, Stand, Step, UNKNOWN};
use gp_mcp::layers;
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;
use crate::theme_element::{Folders, diff_words, from_file, plural, short};
use crate::theme_element_original::{self as original, ORIG_FROM};
use crate::theme_fit::opaque_box;
use crate::theme_generate::{Call, ItemRun, Source as RefSource, enlarge, item_run, outline_of};
use crate::theme_ops::{self, Pictures};
use crate::theme_runway::{self as rw, Client};

/// The name a skeleton's last step gives its picture, which its output is.
pub(crate) const PLACED: &str = "placed";

/// The model a new prompt record names.
const MODEL: &str = "seedream5.5";

/// What a new prompt record's own words ask for: the thing alone on the
/// flat backdrop the `key` step clears.
const STUB: &str = "THE THING, in the theme's style, whole and alone, seen from the front. A flat pure magenta (#FF00FF) background fills the rest of the picture: no floor, no shadow, no border, no text, nothing else.";

/// What comes before a reference's `from` when the picture sent is the
/// silhouette gp draws of that file ([`item_outline`]), and the tag
/// `gp theme element new --outline` gives such a reference.
pub(crate) const OUTLINE_FROM: &str = "outline:";
pub const OUTLINE_TAG: &str = "outline";
/// The tag of a reference that sends the game's own picture of a file of
/// the theme (`from = "orig:FILE"`), as a pose's `@orig` is its
/// original's frame.
pub const ORIG_TAG: &str = "orig";

/// Rounds a black-on-white mask's stairs: three box blurs of half a
/// block each way, then black where the blur is half black or more.
fn smooth(img: &mut Rgba, block: usize) {
    let (w, h) = (img.width as usize, img.height as usize);
    let r = (block / 2).max(1);
    let mut v: Vec<f32> = img
        .pixels
        .iter()
        .map(|p| if p[0] < 128 { 1.0 } else { 0.0 })
        .collect();
    let pass = |v: &mut Vec<f32>, n: usize, stride: usize, lines: usize, step: usize| {
        let mut row = vec![0f32; n];
        for l in 0..lines {
            let at = |i: usize| l * step + i * stride;
            let mut sum = 0f32;
            for i in 0..n.min(r + 1) {
                sum += v[at(i)];
            }
            for i in 0..n {
                let lo = i.saturating_sub(r);
                let hi = (i + r).min(n - 1);
                row[i] = sum / (hi - lo + 1) as f32;
                if i + r + 1 < n {
                    sum += v[at(i + r + 1)];
                }
                if i >= r {
                    sum -= v[at(i - r)];
                }
            }
            for i in 0..n {
                v[at(i)] = row[i];
            }
        }
    };
    for _ in 0..3 {
        pass(&mut v, w, 1, h, w);
        pass(&mut v, h, w, w, 1);
    }
    for (p, m) in img.pixels.iter_mut().zip(&v) {
        *p = if *m >= 0.5 {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        };
    }
}

/// The silhouette of a picture's object for a model to fill, as a pose's
/// `@outline` is drawn and by the same code
/// ([`crate::theme_generate::outline_of`], [`enlarge`]): the solid pixels
/// (alpha 128 or more) in flat black on white, each pixel a block of whole
/// pixels with no smoothing. An item's is on a canvas of the call's own
/// size (`canvas`, the ratio's pixels), so the picture sent and the
/// picture made line up point for point: the object's box is cut out,
/// enlarged by the largest whole number at which it stays inside the
/// middle three quarters of the canvas each way (so an eighth of the
/// canvas at least is clear on every side), and centred. An object too
/// large for that margin at its own size goes as it is, and one larger
/// than the canvas is refused.
pub(crate) fn item_outline(img: &Rgba, canvas: [u32; 2]) -> Result<Rgba, String> {
    let b = opaque_box(img).ok_or("it has no solid pixel, so no silhouette to send")?;
    let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
    let [cw, ch] = canvas;
    if bw > cw || bh > ch {
        return Err(format!(
            "its object is {bw}x{bh}, larger than the call's {cw}x{ch} picture"
        ));
    }
    let mut object = Rgba::new(bw, bh);
    for y in 0..bh {
        for x in 0..bw {
            if img.get(b[0] + x, b[1] + y)[3] >= 128 {
                object.set(x, y, [0, 0, 0, 255]);
            }
        }
    }
    let k = (cw * 3 / 4 / bw).min(ch * 3 / 4 / bh).max(1);
    let big = enlarge(&outline_of(&object, false), k);
    let mut out = Rgba::new(cw, ch);
    out.pixels.fill([255, 255, 255, 255]);
    let (ox, oy) = ((cw - big.width) / 2, (ch - big.height) / 2);
    for y in 0..big.height {
        for x in 0..big.width {
            out.set(ox + x, oy + y, big.get(x, y));
        }
    }
    // A small picture enlarged many times has stairs a pixel block high,
    // and a model told to fill the shape exactly draws the stairs (a
    // round plate came back notched, 2026-12-03). From eight times up the
    // edge is rounded: the mask is blurred by about a block and cut at
    // half, which keeps the size and place and takes off the corners.
    if k >= 8 {
        smooth(&mut out, k as usize);
    }
    Ok(out)
}

/// What `gp theme element new --kind prompt` starts a record with.
pub(crate) struct Skeleton {
    pub source: Source,
    pub steps: Vec<Step>,
    /// The canvas, the output's size.
    pub size: [u32; 2],
    /// With `--like`: the picture's solid box, `[x, y, w, h]`, which the
    /// steps land the object in.
    pub like_box: Option<[u32; 4]>,
}

/// A prompt record's start: words that ask for a flat key-colour backdrop,
/// and the general steps for an object drawn on one: `key` (the backdrop
/// found and cleared, with its rim and, by `inside = true`, with what of
/// it the object encloses), `cut` (object 1), `fit_box` (the
/// object scaled into the box, standing on its bottom row) and `pad` (the
/// box at its place on the canvas). With `like`, a picture the theme
/// ships as art.txt names it, the canvas is that picture's size, the box
/// its solid pixels' box, and the ratio asked of the model the one
/// nearest the box's; without, a canvas of 32 by 32 that is all box. The
/// fit is by box, which keeps the object's proportions: what proportions a
/// model will draw is not known when the record is written, so whether
/// the box is to be filled by a stretch is a person's to say once a
/// candidate shows by how much ([`stretch_hint`]). With `outline`, which
/// goes with `like`, the record sends that picture's silhouette as
/// `@outline` (`from = "outline:theme:FILE"`), so the model fills the
/// shape the theme's picture has where words alone give it another.
pub(crate) fn skeleton(f: &Folders, like: Option<&str>, outline: bool) -> Result<Skeleton> {
    let (size, bx) = match like {
        None => ([32, 32], [0, 0, 32, 32]),
        Some(file) => {
            let p = f.theme.join(file);
            let img = Rgba::load(&p).map_err(|e| anyhow!("--like {file}: {}: {e}", p.display()))?;
            let b = opaque_box(&img).ok_or_else(|| {
                anyhow!("--like {file}: it has no solid pixel, so no box to land an object in")
            })?;
            ([img.width, img.height], b)
        }
    };
    let (bw, bh) = (bx[2] - bx[0], bx[3] - bx[1]);
    let step = |name: &str| (String::new(), name.to_owned());
    let (on, keyed) = step("keyed");
    let steps = vec![
        Step::Key {
            on,
            name: keyed,
            color: "auto".to_owned(),
            near: None,
            rim: true,
            inside: true,
            inside_within: None,
        },
        Step::Cut {
            on: String::new(),
            name: "object".to_owned(),
            rect: None,
            object: Some(1),
            objects: None,
        },
        Step::FitBox {
            on: String::new(),
            name: "boxed".to_owned(),
            size: [bw, bh],
            by: FitBy::Box,
            stand: Stand::Bottom,
        },
        Step::Pad {
            on: String::new(),
            name: PLACED.to_owned(),
            size,
            at: [bx[0] as i32, bx[1] as i32],
        },
    ];
    let source = Source::Prompt(Prompt {
        model_version: String::new(),
        seed: None,
        model: MODEL.to_owned(),
        ratio: rw::nearest_ratio(MODEL, bw, bh),
        quality: UNKNOWN.to_owned(),
        prompt: UNKNOWN.to_owned(),
        call: UNKNOWN.to_owned(),
        result: UNKNOWN.to_owned(),
        own: [(layers::ELEMENT.to_owned(), STUB.to_owned())]
            .into_iter()
            .collect(),
        layers: Vec::new(),
        references: like
            .filter(|_| outline)
            .map(|file| element::Reference {
                tag: OUTLINE_TAG.to_owned(),
                sha256: UNKNOWN.to_owned(),
                from: format!("{OUTLINE_FROM}theme:{file}"),
                source_sha256: String::new(),
            })
            .into_iter()
            .collect(),
        nudge: None,
    });
    Ok(Skeleton {
        source,
        steps,
        size,
        like_box: like.map(|_| [bx[0], bx[1], bw, bh]),
    })
}

/// The solid pixels' box as `[x, y, w, h]`, all 0 for a picture with none.
fn solid_box(img: &Rgba) -> [i64; 4] {
    opaque_box(img).map_or([0; 4], |b| {
        [
            i64::from(b[0]),
            i64::from(b[1]),
            i64::from(b[2] - b[0]),
            i64::from(b[3] - b[1]),
        ]
    })
}

/// How a built output sits against the picture the theme has for it
/// (GitHub issue 101; a pose's outline score, for an item): the solid
/// pixels' box of `built` less that of `shipped`, edge by edge and side by
/// side, and the share of the two silhouettes they have in common, over a
/// canvas that holds both from their top left (1 for two empty pictures).
/// `under` is filled against the record's `[fit]`, and names a size that
/// is not the theme's picture's, which the steps should have fixed.
pub(crate) fn measure(
    file: &str,
    built: &Rgba,
    shipped: &Rgba,
    rule: Option<&element::FitRule>,
) -> Fit {
    let (a, b) = (solid_box(built), solid_box(shipped));
    let (w, h) = (
        built.width.max(shipped.width),
        built.height.max(shipped.height),
    );
    let (mut both, mut either) = (0u64, 0u64);
    for y in 0..h {
        for x in 0..w {
            let p = x < built.width && y < built.height && built.get(x, y)[3] >= 128;
            let q = x < shipped.width && y < shipped.height && shipped.get(x, y)[3] >= 128;
            both += u64::from(p && q);
            either += u64::from(p || q);
        }
    }
    // To four places, so the line a candidate keeps reads the same on
    // every machine.
    let iou = if either == 0 {
        1.0
    } else {
        ((both * 20000 + either) / (2 * either)) as f64 / 10000.0
    };
    let d = |k: usize| (a[k] - b[k]) as i32;
    let mut under = Vec::new();
    if [built.width, built.height] != [shipped.width, shipped.height] {
        under.push(format!(
            "it is {}x{} and the theme's picture is {}x{}: the steps do not fix its size",
            built.width, built.height, shipped.width, shipped.height
        ));
    }
    if let Some(r) = rule {
        if let Some(min) = r.min_iou
            && iou * 1000.0 < f64::from(min)
        {
            under.push(format!(
                "iou {iou:.3} is under min_iou {:.3}",
                f64::from(min) / 1000.0
            ));
        }
        let shift = (0..4).map(|k| d(k).unsigned_abs()).max().unwrap_or(0);
        if let Some(max) = r.max_box_shift
            && shift > max
        {
            under.push(format!(
                "its box moved or changed by {shift} pixels, over max_box_shift {max}"
            ));
        }
    }
    Fit {
        file: file.to_owned(),
        box_dx: d(0),
        box_dy: d(1),
        box_dw: d(2),
        box_dh: d(3),
        iou,
        under,
    }
}

/// A fit in a line's words.
fn fit_words(f: &Fit) -> String {
    format!(
        "fit {}: box {:+},{:+} size {:+},{:+}, iou {:.3}{}",
        f.file,
        f.box_dx,
        f.box_dy,
        f.box_dw,
        f.box_dh,
        f.iou,
        if f.under.is_empty() {
            String::new()
        } else {
            format!("  UNDER: {}", f.under.join("; "))
        }
    )
}

/// What to say under a candidate that is under the record's `[fit]` with
/// its object as wide as the theme's picture's and shorter, or as tall and
/// narrower: its `fit_box` step keeps the object's proportions, the
/// picture it replaces was made with others, and `by = "stretch"` fills
/// the box. The ratio is what the stretch would be, for a person to judge
/// whether one that large is wanted. `built` is the built object's width
/// and height. None when both directions are off, when neither is short,
/// and for a record with no `fit_box` step or one that stretches already.
fn stretch_hint(r: &Record, fit: &Fit, built: [i64; 2]) -> Option<String> {
    if fit.under.is_empty() {
        return None;
    }
    let by = r.steps.iter().rev().find_map(|s| match s {
        Step::FitBox { by, .. } => Some(*by),
        _ => None,
    })?;
    let has = match by {
        FitBy::Height => "height",
        FitBy::Box => "box",
        FitBy::Stretch => return None,
    };
    let (way, have, want) = match (fit.box_dw, fit.box_dh) {
        (0, dh) if dh < 0 => ("height", built[1], built[1] - i64::from(dh)),
        (dw, 0) if dw < 0 => ("width", built[0], built[0] - i64::from(dw)),
        _ => return None,
    };
    if have <= 0 {
        return None;
    }
    let theirs = [
        built[0] - i64::from(fit.box_dw),
        built[1] - i64::from(fit.box_dh),
    ];
    Some(format!(
        "its object is {}x{} and the theme's picture's is {}x{}: `by = \"stretch\"` in the record's fit_box step (it has `by = \"{has}\"`, which keeps the object's proportions) fills the box by stretching the object {want}/{have} = {:.2} times in {way}",
        built[0],
        built[1],
        theirs[0],
        theirs[1],
        want as f64 / have as f64
    ))
}

/// Backdrop a candidate's built pictures still hold (GitHub issue 119).
struct Left {
    /// The solid pixels within `within` of `color`, over every output.
    pixels: usize,
    /// The distance in RGB: the key step's `inside_within`, or what it
    /// is when the step names none.
    within: u32,
    /// The backdrop's colour as the key step takes it from the result.
    color: [u8; 3],
    /// The line under the candidate.
    says: String,
}

impl Left {
    fn json(&self) -> serde_json::Value {
        json!({
            "pixels": self.pixels,
            "within": self.within,
            "color": format!("{:02x}{:02x}{:02x}", self.color[0], self.color[1], self.color[2]),
            "says": self.says,
        })
    }
}

/// What to say under a built candidate that still holds backdrop: solid
/// pixels of its built pictures within the key step's distance of the
/// backdrop's colour, which is read from `result`, the picture the model
/// sent, as the record's first `key` step with `auto` reads it
/// ([`theme_ops::backdrop_of`]). They are what the flood from the rim
/// did not reach, the backdrop the object encloses, so the fault is
/// named without the picture being looked at. None when there are none,
/// for a record with no such step, and for a result with alpha of its
/// own, which has no backdrop colour.
fn backdrop_left(r: &Record, result: &Rgba, built: &[&Rgba]) -> Option<Left> {
    let (inside, within) = r.steps.iter().find_map(|s| match s {
        Step::Key {
            color,
            inside,
            inside_within,
            ..
        } if color == "auto" => Some((*inside, inside_within.unwrap_or(element::KEY_INSIDE))),
        _ => None,
    })?;
    let color = theme_ops::backdrop_of(result)?;
    let pixels: usize = built
        .iter()
        .map(|p| theme_ops::backdrop_left(p, color, within))
        .sum();
    if pixels == 0 {
        return None;
    }
    let says = if inside {
        format!(
            "{} within {within} of the backdrop's colour {:02x}{:02x}{:02x} in what was built, though the key step has inside = true: `gp theme element candidates --rebuild` builds it again if the step was changed since; else a later step mixed them, or they are the object's own colour",
            plural(pixels, "solid pixel is", "solid pixels are"),
            color[0],
            color[1],
            color[2]
        )
    } else {
        format!(
            "{} left inside the object: the key step's inside = true clears {}",
            plural(pixels, "backdrop pixel", "backdrop pixels"),
            if pixels == 1 { "it" } else { "them" }
        )
    };
    Some(Left {
        pixels,
        within,
        color,
        says,
    })
}

/// [`backdrop_left`] for a candidate as it is kept: its picture from the
/// kept folder and its built outputs from beside it. None when either is
/// not there.
fn left_of(src: &Path, r: &Record, c: &Candidate) -> Option<Left> {
    if c.outputs.is_empty() {
        return None;
    }
    let dir = element::built_dir(src, &r.id, &c.sha256);
    let built: Vec<Rgba> = c
        .outputs
        .iter()
        .filter_map(|o| Rgba::load(&dir.join(&o.file)).ok())
        .collect();
    let result = Rgba::load(&element::kept_path(src, &c.sha256)).ok()?;
    backdrop_left(r, &result, &built.iter().collect::<Vec<_>>())
}

/// [`stretch_hint`] for a candidate as its line keeps it, the object's
/// size read from the built output beside it.
fn hint_of(src: &Path, r: &Record, c: &Candidate) -> Option<String> {
    let fit = c.fit.as_ref()?;
    let pic = Rgba::load(&element::built_dir(src, &r.id, &c.sha256).join(&fit.file)).ok()?;
    let b = solid_box(&pic);
    stretch_hint(r, fit, [b[2], b[3]])
}

/// The record's steps run on one result: each output's picture by file,
/// in the outputs' order. A script step is not run here.
pub(crate) fn build_from(
    r: &Record,
    result: &Rgba,
    nudge: Option<&element::Nudge>,
) -> Result<Vec<(String, Rgba)>, String> {
    if r.steps.iter().any(|s| matches!(s, Step::Script { .. })) {
        return Err(
            "it has a script step, and a candidate is built by the closed steps only".to_owned(),
        );
    }
    let pictures = theme_ops::run(&r.steps, Some(result), &Pictures::new())?;
    r.outputs
        .iter()
        .map(|o| {
            pictures
                .get(&o.from)
                .map(|p| {
                    let p = match nudge {
                        Some(n) => theme_ops::nudge(p, n.by, n.scale),
                        None => p.clone(),
                    };
                    (o.file.clone(), p)
                })
                .ok_or_else(|| {
                    format!(
                        "output {} is from {:?}, a picture its steps did not make",
                        o.file, o.from
                    )
                })
        })
        .collect()
}

/// The fit of a candidate's built outputs: each output the theme has a
/// picture for is measured, and the one with the least in common kept.
/// None for an item the theme has no picture of yet.
fn fit_of(f: &Folders, r: &Record, built: &[(String, Rgba)]) -> Option<Fit> {
    built
        .iter()
        .filter_map(|(file, pic)| {
            let shipped = Rgba::load(&crate::theme_element::output_file(f, file)).ok()?;
            Some(measure(file, pic, &shipped, r.fit.as_ref()))
        })
        .min_by(|a, b| a.iou.total_cmp(&b.iou))
}

/// A candidate snapped again from its call's raw output (GitHub issues
/// 181 and 276): `base`'s recipe with `bytes` as its picture, its outputs
/// built again by the record's steps, origin `snapped`, `from` the base,
/// no credits and the snap's `settings`. With no call.
pub(crate) fn add_snapped(
    f: &Folders,
    id: &str,
    base: &Candidate,
    bytes: &[u8],
    settings: BTreeMap<String, String>,
) -> Result<Candidate> {
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let img = Rgba::from_png(bytes).map_err(|e| anyhow!("{e}"))?;
    let sha = element::sha_of(bytes);
    let (mut outputs, mut not_built, mut fit) = (Vec::new(), String::new(), None);
    match build_from(&r, &img, base.nudge.as_ref()) {
        Ok(pics) => {
            let dir = element::built_dir(&f.src, id, &sha);
            for (file, pic) in &pics {
                let to = dir.join(file);
                if let Some(d) = to.parent() {
                    fs::create_dir_all(d).with_context(|| d.display().to_string())?;
                }
                let png = pic.png();
                fs::write(&to, &png).with_context(|| to.display().to_string())?;
                outputs.push(element::BuiltOutput {
                    file: file.clone(),
                    size: [pic.width, pic.height],
                    sha256: element::sha_of(&png),
                });
            }
            fit = fit_of(f, &r, &pics);
        }
        Err(e) => not_built = e,
    }
    let c = Candidate {
        credits: 0,
        made_ms: now_ms(),
        settings,
        gp: gp_mcp::pose::GP_VERSION.to_owned(),
        outputs,
        not_built,
        steps_sha: element::steps_sha(&r),
        fit,
        origin: crate::theme_snap::ORIGIN.to_owned(),
        from: base.sha256.clone(),
        file: String::new(),
        ..base.clone()
    };
    element::add_candidate(&f.src, id, bytes, c).map_err(|e| anyhow!("{e}"))
}

/// The record of a prompt element, or why `id` has none to generate.
fn prompt_record(f: &Folders, id: &str) -> Result<(Record, Prompt)> {
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let Source::Prompt(p) = r.source.clone() else {
        bail!(
            "element {id} is a {} record: only a prompt record's picture is made on a model (gp theme element build makes the others)",
            r.source.kind()
        );
    };
    let wrong = element::problems(&r);
    if !wrong.is_empty() {
        bail!(
            "element {id}'s record has something wrong:\n  {}",
            wrong.join("\n  ")
        );
    }
    Ok((r, p))
}

/// The cells of a pose run that keep candidates or a record.
fn pose_cells(run: &Path) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for e in fs::read_dir(gp_mcp::pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
    {
        let n = e.file_name().to_string_lossy().into_owned();
        if let Some(c) = n
            .strip_suffix(".candidates.jsonl")
            .or_else(|| n.strip_suffix(".toml"))
        {
            out.insert(c.to_owned());
        }
    }
    out.into_iter().collect()
}

/// Why a picture is the original game's own art, when a pose's run marks
/// it so: its bytes are ones a pose's call sent as its original's frame,
/// the outline cut from it or another pose's original
/// ([`gp_mcp::pose::SentRef::of_the_original`], the rule that keeps such a
/// picture out of every repo, named by its hash only), or it is a pose's
/// own `original.png`. `runs` are the pose runs to read: the theme's run
/// folder and the source folder's copy of it.
fn original_art(runs: &[PathBuf], file: &Path, sha: &str) -> Option<String> {
    if file.file_name().is_some_and(|n| n == "original.png") {
        return Some("it is a pose's original.png, the original's own frame".to_owned());
    }
    for run in runs {
        for cell in pose_cells(run) {
            let approved = gp_mcp::pose::read(run, &cell)
                .and_then(|r| r.approved_recipe)
                .and_then(|a| a.references.get().cloned())
                .unwrap_or_default();
            let sent = gp_mcp::pose::candidates(run, &cell)
                .into_iter()
                .flat_map(|c| c.references)
                .chain(approved);
            for x in sent {
                if x.sha256 == sha && x.of_the_original() {
                    return Some(format!(
                        "pose {cell} sent these bytes as @{} ({})",
                        x.tag,
                        match x.from.as_str() {
                            "orig" => "the original's frame",
                            "outline" => "the outline cut from the original",
                            "pose" => "another pose's original",
                            _ => "a file made from the original",
                        }
                    ));
                }
            }
        }
    }
    None
}

/// One reference of a record, found: the file sent and its bytes' sha256
/// now. For an outline reference the file is the silhouette gp drew, in
/// the run folder.
struct Found {
    tag: String,
    from: String,
    file: PathBuf,
    sha256: String,
    outline: Option<Outline>,
    orig: Option<SentOrig>,
}

/// What an `orig:FILE` reference sends: the game's own picture of a file
/// of the theme ([`original`]), enlarged by a whole number for a model to
/// read, as a pose's `@orig` is.
struct SentOrig {
    /// The theme's file it is the original of.
    of: String,
    /// The original's bytes' sha256, at the game's own size.
    source_sha256: String,
    /// The original's size, and how many times larger it is sent.
    size: [u32; 2],
    scale: u32,
    /// Where it was cut, in words.
    says: String,
}

/// What an outline reference's silhouette was drawn from.
struct Outline {
    /// The file, as the `from` names it after `outline:`.
    of: String,
    /// That file's bytes' sha256 now.
    source_sha256: String,
    /// The silhouette's size, the call's.
    size: [u32; 2],
    /// Why the file is the original game's own art, when a pose's run
    /// marks it so ([`original_art`]): the silhouette is then sent, as a
    /// pose's `@outline` is, and kept in the run folder alone.
    original: Option<String>,
}

/// The `@names` in a text.
fn tags_named(text: &str) -> BTreeSet<String> {
    text.split('@')
        .skip(1)
        .map(|t| {
            t.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// What `gp theme element generate` is asked.
pub struct Generate<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub id: &'a str,
    pub models: &'a [String],
    pub count: u32,
    pub dry_run: bool,
    pub yes: bool,
    pub budget: Option<u32>,
    pub run: Option<&'a Path>,
    pub api: &'a str,
    pub poll_ms: u64,
    /// The seed to send on a model that takes one: a regenerate's, from
    /// the record (GitHub issue 179).
    pub seed: Option<u64>,
}

/// The version of a model a call goes to, as a record keeps it: the
/// service, its API version and the model (GitHub issue 179).
pub(crate) fn model_version(model: &str) -> String {
    format!("runway {} {model}", rw::VERSION)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// `l` with each layer `want` names holding the words of that version:
/// today's when they are the same, else the words the layers' history in
/// `from` kept under that sha256. Err names each version that is no
/// longer there.
fn at_versions(
    mut l: layers::Layers,
    from: Option<&Path>,
    want: &[layers::LayerVersion],
) -> Result<layers::Layers, String> {
    let mut gone: Vec<String> = Vec::new();
    for v in want {
        let now = layers::text_of(&l, &v.layer);
        if now
            .as_deref()
            .is_some_and(|t| gp_mcp::pose::sha_of(t.trim()) == v.sha256)
        {
            continue;
        }
        let kept = from.and_then(|run| {
            layers::history(run, Some(&v.layer))
                .into_iter()
                .rev()
                .find(|h| h.sha256 == v.sha256 || gp_mcp::pose::sha_of(h.text.trim()) == v.sha256)
        });
        match kept {
            Some(h) => l = layers::with_text(&l, &v.layer, &h.text)?,
            None => gone.push(format!("{} at {}", v.layer, short(&v.sha256))),
        }
    }
    if gone.is_empty() {
        return Ok(l);
    }
    Err(format!(
        "its record was made with layer {} {}, and {} no longer there: neither the layers nor their history ({}) {} those words, so nothing was sent. Restore {} in the prompt editor, or make a first again with gp theme element generate",
        if gone.len() == 1 {
            "version"
        } else {
            "versions"
        },
        gone.join(", "),
        if gone.len() == 1 { "it is" } else { "they are" },
        from.map_or_else(
            || "the run keeps no layers".to_owned(),
            |r| r
                .join("prompts")
                .join("history.jsonl")
                .display()
                .to_string()
        ),
        if gone.len() == 1 { "holds" } else { "hold" },
        if gone.len() == 1 { "it" } else { "them" },
    ))
}

/// The ratio to ask `model` for: the record's when the model has it, the
/// model's nearest to it when it is `W:H`, else the model's square.
fn ratio_for(model: &str, want: &str) -> String {
    if rw::ratios(model).contains(&want) {
        return want.to_owned();
    }
    let wh: Vec<u32> = want
        .split(':')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match wh[..] {
        [w, h] if w > 0 && h > 0 => rw::nearest_ratio(model, w, h),
        _ => rw::nearest_ratio(model, 1, 1),
    }
}

/// `gp theme element generate`: a prompt record's picture made on a model,
/// each result a candidate with what its call sent, built by the record's
/// steps and measured. `service` stands in for the image service (a test's,
/// on this machine). Neither the record nor the theme is written.
pub fn generate(
    f: &Folders,
    g: &Generate,
    paths: &Paths,
    service: Option<&Client>,
) -> Result<Outcome> {
    generate_pinned(f, g, paths, service, None)
}

/// [`generate`], with the shared layers' words taken at the versions
/// `pinned` names (a regenerate's: the record's own, GitHub issue 276)
/// in place of today's. A version the run's layers neither hold nor keep
/// in their history stops it, named.
pub(crate) fn generate_pinned(
    f: &Folders,
    g: &Generate,
    paths: &Paths,
    service: Option<&Client>,
    pinned: Option<&[layers::LayerVersion]>,
) -> Result<Outcome> {
    let id = g.id;
    let (r, p) = prompt_record(f, id)?;
    let run = g.run.map_or_else(
        || gp_mcp::pose::run_dir(&paths.home, g.game, g.theme),
        Path::to_owned,
    );
    let repo_run = gp_mcp::pose::source_run(&f.src);
    // The layers as the run keeps them, else the source folder's copy.
    let (l, layers_from) = match (layers::read(&run), layers::read(&repo_run)) {
        (Some(l), _) => (l, Some(run.clone())),
        (None, Some(l)) => (l, Some(repo_run.clone())),
        (None, None) => (layers::Layers::default(), None),
    };
    let l = match pinned {
        Some(want) => at_versions(l, layers_from.as_deref(), want)
            .map_err(|gone| anyhow!("element {id}: {gone}"))?,
        None => l,
    };
    // The references, each from where its `from` says.
    let mut problems: Vec<String> = Vec::new();
    let mut found: Vec<Found> = Vec::new();
    let runs = [run.clone(), repo_run];
    // An outline reference's silhouette is drawn at the size of the first
    // model's picture, which is the record's ratio when that model has it.
    let canvas_ratio = ratio_for(g.models.first().unwrap_or(&p.model), &p.ratio);
    for x in &p.references {
        let of = x.from.strip_prefix(OUTLINE_FROM);
        // The game's own picture of a file of the theme (`orig:FILE`): cut
        // from the game and kept in the run folder alone.
        let cut = match of.unwrap_or(&x.from).strip_prefix(ORIG_FROM) {
            None => None,
            Some(piece) => match original::find_for(paths, f, g.game, &run, piece, None) {
                Ok(k) => Some((piece, k)),
                Err(why) => {
                    problems.push(format!(
                        "@{} ({}): gp has no original of {piece}: {why}",
                        x.tag, x.from
                    ));
                    continue;
                }
            },
        };
        let found_file = match &cut {
            Some((_, k)) => Ok(k.file.clone()),
            None => from_file(f, of.unwrap_or(&x.from)),
        };
        let file = match found_file {
            Ok(file) if file.is_file() => file,
            Ok(file) => {
                problems.push(format!(
                    "@{} ({}): {} is not there",
                    x.tag,
                    x.from,
                    file.display()
                ));
                continue;
            }
            Err(e) => {
                problems.push(format!("@{}: {e}", x.tag));
                continue;
            }
        };
        let sha256 = element::sha_of(&fs::read(&file).with_context(|| file.display().to_string())?);
        let original = match &cut {
            Some((_, k)) => Some(format!("gp cut it from the game: {}", k.made.says)),
            None => original_art(&runs, &file, &sha256),
        };
        let Some(of) = of else {
            if let Some((piece, k)) = &cut {
                // Sent as a pose's @orig is: the game's pixels, each a
                // block of whole pixels, at most a small piece a side.
                let small = crate::theme_generate::SMALL_PIECE;
                let [w, h] = k.made.size;
                let sent = (|| -> Result<(PathBuf, Vec<u8>, u32), String> {
                    if w.max(h) > small {
                        return Err(format!(
                            "its original is {w} by {h} pixels, and a piece of the game that goes to a model is at most {small} a side, never a screen"
                        ));
                    }
                    let img = Rgba::load(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                    // On flat magenta where the room's ground was, as a
                    // pose's @orig is on its key colour: the theme's
                    // global words speak of @orig's flat magenta
                    // background, and a wall is no part of the piece.
                    let (mut img, _) = crate::theme_element_original::keyed(&img, &k.made.ground);
                    for y in 0..img.height {
                        for x in 0..img.width {
                            if img.get(x, y)[3] < 128 {
                                img.set(x, y, [255, 0, 255, 255]);
                            }
                        }
                    }
                    let scale = (small / w.max(h).max(1)).max(1);
                    let png = enlarge(&img, scale).png();
                    let dir = run.join("elements").join(id);
                    let to = dir.join(format!("orig-{}.png", x.tag));
                    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                    fs::write(&to, &png).map_err(|e| format!("{}: {e}", to.display()))?;
                    Ok((to, png, scale))
                })();
                match sent {
                    Ok((to, png, scale)) => found.push(Found {
                        tag: x.tag.clone(),
                        from: x.from.clone(),
                        file: to,
                        sha256: element::sha_of(&png),
                        outline: None,
                        orig: Some(SentOrig {
                            of: (*piece).to_owned(),
                            source_sha256: sha256,
                            size: [w, h],
                            scale,
                            says: k.made.says.clone(),
                        }),
                    }),
                    Err(e) => problems.push(format!("@{} ({}): {e}", x.tag, x.from)),
                }
                continue;
            }
            if let Some(why) = original {
                problems.push(format!(
                    "won't send @{} ({}): it is the original game's own art ({why}), and such a picture is named by its hash only: it goes into no element's call and no repo",
                    x.tag, x.from
                ));
                continue;
            }
            found.push(Found {
                tag: x.tag.clone(),
                from: x.from.clone(),
                file,
                sha256,
                outline: None,
                orig: None,
            });
            continue;
        };
        // The silhouette, drawn now from the file as it is and written to
        // the run folder, where a person can look at it and the call
        // sends it from. A dry run writes it too.
        // Said under an original's silhouette that is its whole box.
        let mut whole: Option<String> = None;
        let drawn = (|| -> Result<(PathBuf, Vec<u8>, [u32; 2]), String> {
            if !rw::valid_tag(&x.tag) {
                return Err("its tag isn't one the API takes (a letter, then letters, digits or _, 3 to 16)".to_owned());
            }
            let size: Vec<u32> = canvas_ratio
                .split(':')
                .filter_map(|n| n.parse().ok())
                .collect();
            let [w, h] = size[..] else {
                return Err(format!(
                    "a silhouette is drawn at the size of the call's picture, and the ratio {canvas_ratio} is not W:H"
                ));
            };
            let img = Rgba::load(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            // An original has its ground round it: the silhouette is of
            // what a flood from its edge leaves.
            let img = if cut.is_some() {
                let ground = cut.as_ref().map_or("", |(_, k)| k.made.ground.as_str());
                let (keyed, none) = original::keyed(&img, ground);
                // With no solid pixel the outline's own words refuse it.
                if let Some(why) = none.filter(|_| ground.is_empty()) {
                    whole = Some(why);
                }
                keyed
            } else {
                img
            };
            let png = item_outline(&img, [w, h])?.png();
            let dir = run.join("elements").join(id);
            let to = dir.join(format!("outline-{}.png", x.tag));
            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            fs::write(&to, &png).map_err(|e| format!("{}: {e}", to.display()))?;
            Ok((to, png, [w, h]))
        })();
        match drawn {
            Ok((to, png, size)) => found.push(Found {
                tag: x.tag.clone(),
                from: x.from.clone(),
                file: to,
                sha256: element::sha_of(&png),
                outline: Some(Outline {
                    of: of.to_owned(),
                    source_sha256: sha256,
                    size,
                    original: original.map(|why| match &whole {
                        Some(w) => format!("{why}; {w}"),
                        None => why,
                    }),
                }),
                orig: None,
            }),
            Err(e) => problems.push(format!("@{} ({}): {e}", x.tag, x.from)),
        }
    }
    let sent: Vec<String> = found.iter().map(|x| x.tag.clone()).collect();
    let outlines: Vec<String> = found
        .iter()
        .filter(|x| x.outline.is_some())
        .map(|x| x.tag.clone())
        .collect();
    // The prompt: composed from the record's own words (and the shared
    // layers, with a scene), or the record's whole prompt where it keeps
    // no words of its own.
    let has_own = p
        .own
        .get(layers::ELEMENT)
        .is_some_and(|t| !t.trim().is_empty());
    let composed =
        has_own.then(|| layers::compose_element_outlined(&l, &r.scene, &p.own, &sent, &outlines));
    let (prompt, versions) = match &composed {
        Some(c) => (c.text.clone(), layers::element_versions(c, &l)),
        None if p.prompt != UNKNOWN => (p.prompt.clone(), p.layers.clone()),
        None => bail!(
            "element {id} has no words to send: write what the thing is under [source.own] as `element`"
        ),
    };
    // A reference the words name and the call does not send: a sentence
    // left behind when its reference was taken off asks the model for a
    // picture it never gets (as `gp theme pose make` refuses a pose's).
    let dangling = gp_mcp::pose::dangling(&prompt, &sent);
    if !dangling.is_empty() {
        let one = dangling.len() == 1;
        problems.push(format!(
            "its prompt names {} and the call does not send {}: take {} out of the record's words, or send {}",
            dangling
                .iter()
                .map(|t| format!("@{t}"))
                .collect::<Vec<_>>()
                .join(", "),
            if one { "it" } else { "them" },
            if one { "its sentence" } else { "their sentences" },
            if one { "it" } else { "them" },
        ));
    }
    let models: Vec<String> = if g.models.is_empty() {
        if p.model == UNKNOWN {
            bail!("element {id}'s record names no model: give --models MODEL");
        }
        vec![p.model.clone()]
    } else {
        g.models.to_vec()
    };
    let had = element::candidates(&f.src, id);
    let mut round = had.iter().map(|c| c.round).max().unwrap_or(0);
    let mut calls: Vec<Call> = Vec::new();
    for model in &models {
        let ratio = ratio_for(model, &p.ratio);
        let quality = match (model.as_str(), p.quality.as_str()) {
            ("gpt_image_2", UNKNOWN | "none") => Some("high".to_owned()),
            (_, UNKNOWN | "none") => None,
            (_, q) => Some(q.to_owned()),
        };
        let credits = match rw::credits(model, &ratio, quality.as_deref(), 1) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!("{e}"));
                0
            }
        };
        for _ in 0..g.count.max(1) {
            round += 1;
            calls.push(Call {
                id: format!("element:{id}#r{round}"),
                kind: "element".into(),
                model: model.clone(),
                ratio: ratio.clone(),
                quality: quality.clone(),
                background: (model == "gpt_image_2").then(|| "opaque".into()),
                prompt: prompt.clone(),
                // A regenerate's recorded seed, else a new one on a model
                // that takes a seed, kept on the candidate (GitHub issue
                // 287).
                seed: crate::theme_generate::seed_for(model, g.seed),
                refs: found
                    .iter()
                    .map(|x| (x.tag.clone(), RefSource::File(x.file.clone())))
                    .collect(),
                out: run.join("elements").join(id).join(format!("r{round}.png")),
                paste: None,
                // Each reference a call sends is charged too, as a pose's
                // call is priced (seedream5.5: on 2026-12-15 two items'
                // dry runs said 2 credits and their calls were charged 4
                // and 3, with two references and one).
                credits: credits + rw::reference_credits(model, found.len()),
                slots: Vec::new(),
                cells: Vec::new(),
            });
        }
    }
    // The game's folder, when the theme is in a games checkout: whether
    // it is played from a ROM, and an original game's denied words.
    let tdir = crate::theme_template::games_root()
        .map(|d| d.join(g.game))
        .filter(|d| d.is_dir());
    let rom_game = tdir.as_ref().is_some_and(|d| d.join("roms.toml").is_file());
    let deny = match (&tdir, rom_game) {
        (Some(d), false) => crate::theme_words::load(d)
            .ok()
            .flatten()
            .map(|w| w.deny)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    // What the dry run and the paid run both say first.
    let mut head = format!(
        "{id}: a prompt record{}{}\n",
        if r.scene.is_empty() {
            ", no scene".to_owned()
        } else {
            format!(", scene {}", r.scene)
        },
        if r.approved.is_some() {
            ", approved (new candidates are added; the record and the theme stay as they are)"
        } else {
            ""
        }
    );
    match &composed {
        Some(c) => {
            head.push_str(&format!(
                "prompt ({}, {} characters):\n",
                plural(c.parts.len(), "part", "parts"),
                c.text.chars().count()
            ));
            for part in &c.parts {
                head.push_str(&format!(
                    "  [{}] {}\n",
                    if part.own { &part.slot } else { &part.layer },
                    part.text
                ));
                // The theme's text for a tag is a pose's where the poses
                // send that tag too, and may speak of a picture an item
                // does not send.
                let tag = part.slot.strip_prefix("ref.").unwrap_or("");
                let unsent: Vec<String> = tags_named(&part.text)
                    .into_iter()
                    .filter(|t| !sent.contains(t))
                    .collect();
                if !part.own && outlines.iter().any(|t| t == tag) && !unsent.is_empty() {
                    head.push_str(&format!(
                        "    (these are the theme's words for @{tag}, and they name @{}, which this call does not send: the item's own words for it go under [source.own] as `ref.{tag}`)\n",
                        unsent.join(", @")
                    ));
                }
            }
            for x in found.iter().filter(|x| x.orig.is_some()) {
                if !c.parts.iter().any(|p| p.slot == format!("ref.{}", x.tag)) {
                    head.push_str(&format!(
                        "  (@{0} is sent with no words about it: the theme keeps no text for that tag here, and the record's own go under [source.own] as `ref.{0}`)\n",
                        x.tag
                    ));
                }
            }
            if !r.scene.is_empty() && layers_from.is_none() {
                head.push_str(
                    "  (the theme keeps no prompt layers, so its own words are all it sends)\n",
                );
            }
            if r.approved.is_some() && layers::plain(&c.text) != layers::plain(&p.prompt) {
                head.push_str(
                    "  (these are not the words its approved picture was made with: its own words or a layer changed since)\n",
                );
            }
        }
        None => head.push_str(&format!(
            "prompt (the record's whole prompt, {} characters):\n  {}\n",
            prompt.chars().count(),
            prompt.replace('\n', "\n  ")
        )),
    }
    if found.is_empty() {
        head.push_str("references: none\n");
    } else {
        head.push_str("references:\n");
        for x in &found {
            let was = p.references.iter().find(|y| y.tag == x.tag);
            if let Some(o) = &x.orig {
                head.push_str(&format!(
                    "  @{}  {}  sha256 {}  the game's own picture of {} (sha256 {}), {} its {}x{}: {}{}\n    {}: it is sent as a pose's @orig is, and is kept in the run folder alone, named by its hash and never written to elements/kept or the theme\n",
                    x.tag,
                    x.from,
                    short(&x.sha256),
                    o.of,
                    short(&o.source_sha256),
                    if o.scale == 1 {
                        "at".to_owned()
                    } else {
                        format!("{} times", o.scale)
                    },
                    o.size[0],
                    o.size[1],
                    x.file.display(),
                    match was {
                        Some(y) if y.sha256 != UNKNOWN && y.sha256 != x.sha256 => format!(
                            "  (the record has {}: the original or the size it is sent at changed since)",
                            short(&y.sha256)
                        ),
                        _ => String::new(),
                    },
                    o.says
                ));
                continue;
            }
            let Some(o) = &x.outline else {
                head.push_str(&format!(
                    "  @{}  {}  sha256 {}{}\n",
                    x.tag,
                    x.from,
                    short(&x.sha256),
                    match was {
                        Some(y) if y.sha256 != UNKNOWN && y.sha256 != x.sha256 => format!(
                            "  (the record has {}: the file changed since)",
                            short(&y.sha256)
                        ),
                        _ => String::new(),
                    }
                ));
                continue;
            };
            let known = |h: &str| !h.is_empty() && h != UNKNOWN;
            let (file_changed, picture_changed) = was.map_or((false, false), |y| {
                (
                    known(&y.source_sha256) && y.source_sha256 != o.source_sha256,
                    known(&y.sha256) && y.sha256 != x.sha256,
                )
            });
            head.push_str(&format!(
                "  @{}  {}  sha256 {}  the silhouette gp drew of {} (sha256 {}), {}x{}: {}{}\n",
                x.tag,
                x.from,
                short(&x.sha256),
                o.of,
                short(&o.source_sha256),
                o.size[0],
                o.size[1],
                x.file.display(),
                match (was, file_changed, picture_changed) {
                    (Some(y), true, true) => format!(
                        "  (the record has the silhouette {} of the file {}: the file changed since, and its silhouette with it)",
                        short(&y.sha256),
                        short(&y.source_sha256)
                    ),
                    (Some(y), true, false) => format!(
                        "  (the record has the file {}: the file changed since, and its silhouette is the same)",
                        short(&y.source_sha256)
                    ),
                    (Some(y), false, true) => format!(
                        "  (the record has the silhouette {} of the same file: the picture's size or gp's drawing changed since)",
                        short(&y.sha256)
                    ),
                    _ => String::new(),
                }
            ));
            if let Some(why) = &o.original {
                head.push_str(&format!(
                    "    {} is the original game's own art ({why}): its silhouette is sent, as a pose's @outline is, and is kept in the run folder alone, named by its hash and never written to elements/kept\n",
                    o.of
                ));
            }
        }
    }
    head.push_str(&format!(
        "steps: {} -> {}\n\n",
        if r.steps.is_empty() {
            "none".to_owned()
        } else {
            r.steps.iter().map(Step::op).collect::<Vec<_>>().join(", ")
        },
        r.outputs
            .iter()
            .map(|o| o.file.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let ran = item_run(
        ItemRun {
            run: &run,
            calls: calls.clone(),
            allowed: vec![&f.src, &f.theme],
            rom_game,
            deny: &deny,
            problems,
            budget: g.budget,
            yes: g.yes,
            dry_run: g.dry_run,
            api: g.api,
            poll_ms: g.poll_ms,
        },
        paths,
        service,
    )?;
    let references: Vec<element::Reference> = found
        .iter()
        .map(|x| element::Reference {
            tag: x.tag.clone(),
            sha256: x.sha256.clone(),
            from: x.from.clone(),
            source_sha256: x
                .outline
                .as_ref()
                .map(|o| o.source_sha256.clone())
                .unwrap_or_default(),
        })
        .collect();
    let drawn: Vec<serde_json::Value> = found
        .iter()
        .filter_map(|x| {
            let o = x.outline.as_ref()?;
            Some(json!({
                "tag": x.tag, "from": x.from, "of": o.of,
                "source_sha256": o.source_sha256, "sha256": x.sha256,
                "size": o.size, "picture": x.file,
                "of_the_original": o.original,
                "kept_in": if o.original.is_some() { "run" } else { "elements/kept" },
            }))
        })
        .collect();
    let originals: Vec<serde_json::Value> = found
        .iter()
        .filter_map(|x| {
            let o = x.orig.as_ref()?;
            Some(json!({
                "tag": x.tag, "from": x.from, "of": o.of,
                "source_sha256": o.source_sha256, "sha256": x.sha256,
                "size": o.size, "scale": o.scale, "picture": x.file,
                "cut": o.says, "kept_in": "run",
            }))
        })
        .collect();
    let plan = json!({
        "element": id,
        "src": f.src,
        "run": run,
        "prompt": prompt,
        "parts": composed.as_ref().map(|c| &c.parts),
        "layers": versions,
        "references": references,
        "outlines": drawn,
        "originals": originals,
        "dangling": dangling,
        "calls": ran.calls,
        "credits": ran.credits,
        "cap": ran.cap,
        "problems": ran.problems,
    });
    let Some(pass) = &ran.pass else {
        if g.dry_run {
            let mut json = plan;
            json["dry_run"] = json!(true);
            return Ok(Outcome {
                json,
                text: format!("{head}{}\ndry run: no call made\n", ran.text),
                exit: u8::from(!ran.problems.is_empty()),
            });
        }
        bail!(
            "the plan has problems ({}), and nothing was sent:\n  {}",
            ran.problems.len(),
            ran.problems.join("\n  ")
        );
    };
    // Each result this run made: a candidate, built and measured.
    let mut text = format!("{head}{}\n", ran.text);
    for l in &ran.log {
        text.push_str(l);
        text.push('\n');
    }
    // A silhouette a call sent is kept by its hash beside the results, so
    // the recipe names bytes that are there. One drawn from the original
    // game's own art is not: it stays in the run folder.
    if calls.iter().any(|c| pass.done.contains(&c.id)) {
        for x in found.iter().filter(|x| x.outline.is_some()) {
            if x.outline.as_ref().is_some_and(|o| o.original.is_some()) {
                text.push_str(&format!(
                    "@{}'s silhouette {} is not kept in elements/kept: it is cut from the original game's own art, and stays at {}\n",
                    x.tag,
                    short(&x.sha256),
                    x.file.display()
                ));
                continue;
            }
            let to = element::kept_path(&f.src, &x.sha256);
            if !to.is_file() {
                fs::create_dir_all(element::kept(&f.src))
                    .with_context(|| element::kept(&f.src).display().to_string())?;
                fs::copy(&x.file, &to).with_context(|| to.display().to_string())?;
            }
        }
    }
    let mut made: Vec<Candidate> = Vec::new();
    for c in calls.iter().filter(|c| pass.done.contains(&c.id)) {
        // The snap to the theme's palette and grid, the model's own output
        // kept in the run (GitHub issue 288).
        let mut settings = BTreeMap::new();
        if let Some(l) =
            crate::theme_snap::after_element_call(&run, &f.src, id, &c.out, &mut settings)
        {
            text.push_str(&l);
            text.push('\n');
        }
        let bytes = fs::read(&c.out).with_context(|| c.out.display().to_string())?;
        let sha = element::sha_of(&bytes);
        let (key, task, _) = pass.made.get(&c.id).cloned().unwrap_or_default();
        settings.insert("ratio".to_owned(), c.ratio.clone());
        if let Some(q) = &c.quality {
            settings.insert("quality".to_owned(), q.clone());
        }
        if let Some(b) = &c.background {
            settings.insert("background".to_owned(), b.clone());
        }
        // What a regenerate needs to say the model moved on, and the seed
        // it sends again (GitHub issue 179).
        settings.insert("model_version".to_owned(), model_version(&c.model));
        if let Some(seed) = c.seed.filter(|_| crate::theme_generate::seeded(&c.model)) {
            settings.insert("seed".to_owned(), seed.to_string());
        }
        let result = Rgba::from_png(&bytes);
        if let Ok(img) = &result {
            settings.insert("size".to_owned(), format!("{}x{}", img.width, img.height));
        }
        let built = result
            .map_err(|e| format!("the result is no PNG gp reads: {e}"))
            .and_then(|img| build_from(&r, &img, None));
        let (mut outputs, mut not_built, mut fit) = (Vec::new(), String::new(), None);
        match &built {
            Ok(pics) => {
                let dir = element::built_dir(&f.src, id, &sha);
                for (file, pic) in pics {
                    let to = dir.join(file);
                    if let Some(d) = to.parent() {
                        fs::create_dir_all(d).with_context(|| d.display().to_string())?;
                    }
                    let png = pic.png();
                    fs::write(&to, &png).with_context(|| to.display().to_string())?;
                    outputs.push(element::BuiltOutput {
                        file: file.clone(),
                        size: [pic.width, pic.height],
                        sha256: element::sha_of(&png),
                    });
                }
                fit = fit_of(f, &r, pics);
            }
            Err(e) => not_built.clone_from(e),
        }
        let kept = element::add_candidate(
            &f.src,
            id,
            &bytes,
            Candidate {
                model: c.model.clone(),
                credits: c.credits,
                prompt: c.prompt.clone(),
                made_ms: now_ms(),
                settings,
                references: references.clone(),
                layers: versions.clone(),
                own: if composed.is_some() {
                    p.own.clone()
                } else {
                    BTreeMap::new()
                },
                call: key,
                task,
                gp: gp_mcp::pose::GP_VERSION.to_owned(),
                outputs,
                not_built,
                steps_sha: element::steps_sha(&r),
                fit,
                ..Candidate::default()
            },
        )
        .map_err(|e| anyhow!("{e}"))?;
        text.push_str(&candidate_line(&f.src, &r, &kept));
        made.push(kept);
    }
    let spent: u32 = made.iter().map(|c| c.credits).sum();
    text.push_str(&format!(
        "{} kept, {} failed{}\n{}",
        plural(made.len(), "candidate", "candidates"),
        pass.failed.len(),
        pass.stopped
            .as_ref()
            .map(|s| format!("; stopped: {s}; run the same command again to continue"))
            .unwrap_or_default(),
        if made.is_empty() {
            String::new()
        } else {
            format!(
                "candidates: {}\nkept pictures: {}\nbuilt outputs: {}\nledger: {}\nneither the record nor the theme was changed: `gp theme element approve` takes one\n",
                element::candidates_path(&f.src, id).display(),
                element::kept(&f.src).display(),
                element::dir(&f.src).join("built").join(id).display(),
                gp_mcp::pose::real(&run.join("ledger.jsonl")).display()
            )
        }
    ));
    for (call, why) in &pass.failed {
        text.push_str(&format!("{call}: {why}\n"));
    }
    let mut json = plan;
    json["dry_run"] = json!(false);
    json["candidates"] = made
        .iter()
        .map(|c| {
            let mut v = json!(c);
            v["backdrop_left"] = json!(left_of(&f.src, &r, c).as_ref().map(Left::json));
            // What its nudge cuts off at the output's border, by side in
            // screen pixels: what EXTEND THE BORDER grows (issue 142).
            if c.nudge.is_some() {
                let file = r
                    .outputs
                    .first()
                    .map(|o| o.file.clone())
                    .unwrap_or_default();
                v["nudge_cut"] = json!(crate::theme_element_grow::cut_of(f, &r, c, &file));
            }
            v
        })
        .collect();
    json["failed"] = json!(pass.failed);
    json["stopped"] = json!(pass.stopped);
    json["credits_spent"] = json!(spent);
    Ok(Outcome {
        json,
        text,
        exit: u8::from(pass.stopped.is_some() || !pass.failed.is_empty()),
    })
}

/// A candidate in one line of a list, and under it, where its fit is
/// short one way only, the stretch that would fill the box
/// ([`stretch_hint`]), and where its built picture still holds backdrop,
/// how much ([`backdrop_left`]).
fn candidate_line(src: &Path, r: &Record, c: &Candidate) -> String {
    let kept = element::kept_path(src, &c.sha256).is_file();
    format!(
        "  r{}  {}  {}  {}  {}  {}{}\n{}{}",
        c.round,
        c.model,
        plural(c.credits as usize, "credit", "credits"),
        short(&c.sha256),
        if kept { "picture kept" } else { "PICTURE GONE" },
        built_words(c),
        c.nudge
            .map(|n| format!("  nudged {},{} at {}%", n.by[0], n.by[1], n.scale))
            .unwrap_or_default(),
        hint_of(src, r, c)
            .map(|h| format!("      {h}\n"))
            .unwrap_or_default(),
        left_of(src, r, c)
            .map(|l| format!("      {}\n", l.says))
            .unwrap_or_default()
    )
}

/// What the record's steps built of a candidate and its fit, in a line's
/// words.
fn built_words(c: &Candidate) -> String {
    format!(
        "{}{}",
        if c.not_built.is_empty() {
            format!(
                "built {}",
                c.outputs
                    .iter()
                    .map(|o| format!("{} {}x{}", o.file, o.size[0], o.size[1]))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            format!("not built: {}", c.not_built)
        },
        match &c.fit {
            Some(f) => format!("  {}", fit_words(f)),
            None if c.not_built.is_empty() =>
                "  fit: the theme has no picture to hold it against".to_owned(),
            None => String::new(),
        }
    )
}

/// `gp theme element candidates --rebuild`: the record's steps as they
/// are now run again on each candidate's kept picture, and the fit
/// measured again against the theme's picture as it is now, so a changed
/// step is judged on results already paid for. It lists what each line
/// says against what the steps give now. With `write` the built outputs
/// beside each changed candidate are replaced (one the steps no longer
/// write is removed) and its line's `outputs`, `not_built` and `fit` set;
/// nothing else of a line, no kept picture, and neither the record nor
/// the theme is written. A candidate whose picture is not kept is left as
/// it is and named. No call is made and no script run.
fn rebuild(f: &Folders, id: &str, write: bool) -> Result<Outcome> {
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let all = element::candidates(&f.src, id);
    let mut text = format!(
        "{id}: {} built again from the kept picture by the record's steps as they are now ({})\n",
        plural(all.len(), "candidate", "candidates"),
        if r.steps.is_empty() {
            "none".to_owned()
        } else {
            r.steps.iter().map(Step::op).collect::<Vec<_>>().join(", ")
        }
    );
    let (mut changed, mut unchanged, mut left) = (0usize, 0usize, 0usize);
    let mut new: Vec<Candidate> = Vec::new();
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for c in &all {
        let head = format!("  r{}  {}", c.round, short(&c.sha256));
        let kept = element::kept_path(&f.src, &c.sha256);
        let bytes = match fs::read(&kept) {
            Err(_) => Err(format!("PICTURE GONE: {} is not there", kept.display())),
            Ok(b) if element::sha_of(&b) != c.sha256 => Err(format!(
                "{} is not the picture its name says: its sha256 is {}",
                kept.display(),
                short(&element::sha_of(&b))
            )),
            Ok(b) => Ok(b),
        };
        let bytes = match bytes {
            Ok(b) => b,
            Err(why) => {
                left += 1;
                text.push_str(&format!("{head}  left as it is: {why}\n"));
                rows.push(json!({
                    "sha256": c.sha256, "round": c.round, "state": "left", "why": why,
                }));
                continue;
            }
        };
        let result =
            Rgba::from_png(&bytes).map_err(|e| format!("the result is no PNG gp reads: {e}"));
        let built = result
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|img| build_from(&r, img, c.nudge.as_ref()));
        let mut n = c.clone();
        (n.outputs, n.not_built, n.fit) = (Vec::new(), String::new(), None);
        n.steps_sha = element::steps_sha(&r);
        let mut pngs: Vec<(String, Vec<u8>)> = Vec::new();
        let mut hint = None;
        let mut backdrop = None;
        match &built {
            Ok(pics) => {
                for (file, pic) in pics {
                    let png = pic.png();
                    n.outputs.push(element::BuiltOutput {
                        file: file.clone(),
                        size: [pic.width, pic.height],
                        sha256: element::sha_of(&png),
                    });
                    pngs.push((file.clone(), png));
                }
                n.fit = fit_of(f, &r, pics);
                hint = n.fit.as_ref().and_then(|fit| {
                    let b = solid_box(&pics.iter().find(|p| p.0 == fit.file)?.1);
                    stretch_hint(&r, fit, [b[2], b[3]])
                });
                backdrop = result.as_ref().ok().and_then(|img| {
                    backdrop_left(&r, img, &pics.iter().map(|p| &p.1).collect::<Vec<_>>())
                });
            }
            Err(e) => n.not_built.clone_from(e),
        }
        let dir = element::built_dir(&f.src, id, &c.sha256);
        // What is beside the candidate that the steps no longer give: a
        // file of other bytes or none, and an output they no longer write.
        let files_differ = pngs
            .iter()
            .any(|(file, png)| fs::read(dir.join(file)).ok().as_ref() != Some(png));
        let stale: Vec<&str> = c
            .outputs
            .iter()
            .map(|o| o.file.as_str())
            .filter(|file| !pngs.iter().any(|p| p.0 == *file) && dir.join(file).is_file())
            .collect();
        // The stamp of the steps is not what was built: a line whose
        // stamp alone is new is unchanged, and its stamp is written.
        let stamped = n.steps_sha != c.steps_sha;
        let line_same = Candidate {
            steps_sha: c.steps_sha.clone(),
            ..n.clone()
        } == *c;
        let same = line_same && !files_differ && stale.is_empty();
        if same {
            unchanged += 1;
            text.push_str(&format!("{head}  unchanged: {}\n", built_words(c)));
        } else {
            changed += 1;
            text.push_str(&format!(
                "{head}  was {}\n      now {}\n",
                built_words(c),
                built_words(&n)
            ));
            if line_same {
                text.push_str(
                    "      (its line says so already; the built files beside it are others)\n",
                );
            }
        }
        if let Some(h) = &hint {
            text.push_str(&format!("      {h}\n"));
        }
        if let Some(l) = &backdrop {
            text.push_str(&format!("      {}\n", l.says));
        }
        rows.push(json!({
            "sha256": c.sha256, "round": c.round,
            "state": if same { "unchanged" } else { "changed" },
            "was": {"outputs": c.outputs, "not_built": c.not_built, "fit": c.fit},
            "now": {"outputs": n.outputs, "not_built": n.not_built, "fit": n.fit},
            "hint": hint,
            "backdrop_left": backdrop.as_ref().map(Left::json),
        }));
        // Only a line that says it can't be built needs its stamp: it is
        // what tells that reason from one of an older record.
        if write && same && stamped && !n.not_built.is_empty() {
            new.push(n);
        } else if write && !same {
            for (file, png) in &pngs {
                let to = dir.join(file);
                if let Some(d) = to.parent() {
                    fs::create_dir_all(d).with_context(|| d.display().to_string())?;
                }
                fs::write(&to, png).with_context(|| to.display().to_string())?;
            }
            for file in stale {
                let gone = dir.join(file);
                fs::remove_file(&gone).with_context(|| gone.display().to_string())?;
            }
            new.push(n);
        }
    }
    text.push_str(&format!(
        "{changed} changed, {unchanged} unchanged, {left} left\n"
    ));
    if write {
        let lines = element::set_built(&f.src, id, &new).map_err(|e| anyhow!("{e}"))?;
        text.push_str(&format!(
            "written: {} of {} and the built outputs under {}; no kept picture, and neither the record nor the theme\n",
            plural(lines, "line", "lines"),
            element::candidates_path(&f.src, id).display(),
            element::dir(&f.src).join("built").join(id).display()
        ));
    } else if changed > 0 {
        text.push_str("nothing was written: give --write\n");
    }
    Ok(Outcome::ok(
        json!({
            "element": id, "rebuild": true, "written": write, "candidates": rows,
            "changed": changed, "unchanged": unchanged, "left": left,
        }),
        text,
    ))
}

/// `gp theme element candidates`: what was made for a prompt record; with
/// `rebuild_them`, each built again by the record's steps as they are
/// ([`rebuild`]), written only with `write`.
pub fn candidates(f: &Folders, id: &str, rebuild_them: bool, write: bool) -> Result<Outcome> {
    if rebuild_them {
        return rebuild(f, id, write);
    }
    if write {
        bail!("--write is --rebuild's: without it the candidates are only listed");
    }
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let all = element::candidates(&f.src, id);
    let approved = match &r.source {
        Source::Prompt(p) if r.approved.is_some() => Some(p.result.clone()),
        _ => None,
    };
    let mut text = format!("{id}: {}\n", plural(all.len(), "candidate", "candidates"));
    for c in &all {
        text.push_str(&candidate_line(&f.src, &r, c));
    }
    match &approved {
        Some(sha) => text.push_str(&match all.iter().find(|c| &c.sha256 == sha) {
            Some(c) => format!("approved: r{} {}\n", c.round, short(sha)),
            None => format!(
                "approved: {}, a picture that is no candidate listed here\n",
                short(sha)
            ),
        }),
        None if all.is_empty() => {
            text.push_str("none made yet: `gp theme element generate` makes them\n");
        }
        None => text.push_str("approved: none\n"),
    }
    let list: Vec<serde_json::Value> = all
        .iter()
        .map(|c| {
            let mut v = json!(c);
            v["kept"] = json!(element::kept_path(&f.src, &c.sha256).is_file());
            // The approved one is the record's picture with the record's
            // nudge: one nudged since is a change APPROVE can take.
            v["approved"] = json!(
                approved.as_deref() == Some(c.sha256.as_str())
                    && matches!(&r.source, Source::Prompt(p) if p.nudge == c.nudge)
            );
            v["hint"] = json!(hint_of(&f.src, &r, c));
            v["backdrop_left"] = json!(left_of(&f.src, &r, c).as_ref().map(Left::json));
            // What its nudge cuts off at the output's border, by side in
            // screen pixels: what EXTEND THE BORDER grows (issue 142).
            if c.nudge.is_some() {
                let file = r
                    .outputs
                    .first()
                    .map(|o| o.file.clone())
                    .unwrap_or_default();
                v["nudge_cut"] = json!(crate::theme_element_grow::cut_of(f, &r, c, &file));
            }
            v
        })
        .collect();
    Ok(Outcome::ok(
        json!({"element": id, "candidates": list, "approved": approved}),
        text,
    ))
}

/// The candidate of element `id` that `want` names: its sha256 or the
/// start of it, or `rN` for its round.
pub(crate) fn candidate_named<'a>(
    all: &'a [Candidate],
    id: &str,
    want: &str,
) -> Result<&'a Candidate> {
    let hits: Vec<&Candidate> = all
        .iter()
        .filter(|c| c.sha256.starts_with(want) || format!("r{}", c.round) == want)
        .collect();
    match hits[..] {
        [one] => Ok(one),
        [] => {
            bail!("element {id} has no candidate {want} (gp theme element candidates lists them)")
        }
        _ => bail!(
            "{want} is the start of {} candidates' sha256: give more of it",
            hits.len()
        ),
    }
}

/// `gp theme element approve`: one candidate's outputs into the theme and
/// its call into the record's source. The outputs are built now, from the
/// kept picture by the record's steps as they are, so what is written is
/// what `gp theme element check` will build.
/// Gives one candidate of a prompt record a move and a scale by hand
/// (GitHub issue 142): its outputs are built again from its kept picture by
/// the record's steps and then the nudge, and with `write` its line in the
/// candidates file and its built pictures are written. `nudge` is the whole
/// nudge, not a step from the one it has: a move of 0,0 at 100% takes it
/// away. No call is made, and the record and the theme stay as they are:
/// APPROVE takes the candidate with its nudge.
pub fn nudge(
    f: &Folders,
    id: &str,
    candidate: &str,
    nudge: element::Nudge,
    write: bool,
) -> Result<Outcome> {
    let (r, _) = prompt_record(f, id)?;
    if let Some(why) = nudge.problem() {
        bail!("the nudge: {why}");
    }
    let all = element::candidates(&f.src, id);
    let c = candidate_named(&all, id, candidate)?;
    let kept = element::kept_path(&f.src, &c.sha256);
    let img = Rgba::load(&kept).map_err(|_| {
        anyhow!(
            "candidate r{}'s picture is gone: {} is not there",
            c.round,
            kept.display()
        )
    })?;
    let n = nudge.some();
    let built =
        build_from(&r, &img, n.as_ref()).map_err(|e| anyhow!("candidate r{}: {e}", c.round))?;
    let mut now = c.clone();
    now.outputs.clear();
    now.not_built.clear();
    let dir = element::built_dir(&f.src, id, &c.sha256);
    for (file, pic) in &built {
        let png = pic.png();
        if write {
            let to = dir.join(file);
            if let Some(d) = to.parent() {
                fs::create_dir_all(d).with_context(|| d.display().to_string())?;
            }
            fs::write(&to, &png).with_context(|| to.display().to_string())?;
        }
        now.outputs.push(element::BuiltOutput {
            file: file.clone(),
            size: [pic.width, pic.height],
            sha256: element::sha_of(&png),
        });
    }
    now.fit = fit_of(f, &r, &built);
    let says = match &n {
        Some(x) => format!("moved {},{} and scaled {}%", x.by[0], x.by[1], x.scale),
        None => "no nudge".to_owned(),
    };
    let mut text = format!(
        "{id}: candidate r{} {}: {says}\n",
        c.round,
        short(&c.sha256)
    );
    for o in &now.outputs {
        text.push_str(&format!(
            "  {}: {}x{} {}\n",
            o.file,
            o.size[0],
            o.size[1],
            short(&o.sha256)
        ));
    }
    if write {
        now = element::set_nudge(&f.src, id, &c.sha256, n, &now).map_err(|e| anyhow!("{e}"))?;
        text.push_str(
            "written: its line and its built pictures; APPROVE takes it with the nudge\n",
        );
    } else {
        text.push_str("nothing was written: give --write\n");
    }
    Ok(Outcome::ok(
        json!({
            "element": id,
            "candidate": c.sha256,
            "round": c.round,
            "nudge": n,
            "outputs": now.outputs,
            "fit": now.fit,
            "written": write,
        }),
        text,
    ))
}

/// Keeps a picture a person gave (`origin` `uploaded`) or brought back from
/// a pixel editor (`edited`, `from` the candidate it was opened from) as a
/// candidate of a prompt record, as a call's result is kept (GitHub issues
/// 142 and 157): its bytes in `elements/kept`, its outputs built by the
/// record's steps beside it, and a line with no call and no cost. With
/// `write` false it says what it would keep and writes nothing. No call is
/// made, and the record and the theme stay as they are.
pub fn add_by_hand(
    f: &Folders,
    id: &str,
    bytes: &[u8],
    origin: &str,
    from: &str,
    file: &str,
    write: bool,
) -> Result<Outcome> {
    let (r, _) = prompt_record(f, id)?;
    let img = Rgba::from_png(bytes).map_err(|e| anyhow!("that is no PNG gp reads: {e}"))?;
    let sha = element::sha_of(bytes);
    let all = element::candidates(&f.src, id);
    if let Some(c) = all.iter().find(|c| c.sha256 == sha) {
        return Ok(Outcome::ok(
            json!({"element": id, "candidate": c.sha256, "round": c.round, "written": false, "same": true}),
            format!(
                "{id}: that picture is candidate r{} {} already\n",
                c.round,
                short(&c.sha256)
            ),
        ));
    }
    let mut settings = BTreeMap::new();
    settings.insert("size".to_owned(), format!("{}x{}", img.width, img.height));
    let (mut outputs, mut not_built, mut fit) = (Vec::new(), String::new(), None);
    match build_from(&r, &img, None) {
        Ok(pics) => {
            let dir = element::built_dir(&f.src, id, &sha);
            for (out, pic) in &pics {
                let png = pic.png();
                if write {
                    let to = dir.join(out);
                    if let Some(d) = to.parent() {
                        fs::create_dir_all(d).with_context(|| d.display().to_string())?;
                    }
                    fs::write(&to, &png).with_context(|| to.display().to_string())?;
                }
                outputs.push(element::BuiltOutput {
                    file: out.clone(),
                    size: [pic.width, pic.height],
                    sha256: element::sha_of(&png),
                });
            }
            fit = fit_of(f, &r, &pics);
        }
        Err(e) => not_built = e,
    }
    let c = Candidate {
        made_ms: now_ms(),
        settings,
        gp: gp_mcp::pose::GP_VERSION.to_owned(),
        outputs,
        not_built,
        steps_sha: element::steps_sha(&r),
        fit,
        origin: origin.to_owned(),
        from: from.to_owned(),
        file: file.to_owned(),
        ..Candidate::default()
    };
    let mut text = format!(
        "{id}: a picture {} by {}, {origin}{}\n",
        img.width,
        img.height,
        if file.is_empty() {
            String::new()
        } else {
            format!(" ({file})")
        }
    );
    for o in &c.outputs {
        text.push_str(&format!(
            "  {}: {}x{} {}\n",
            o.file,
            o.size[0],
            o.size[1],
            short(&o.sha256)
        ));
    }
    if !c.not_built.is_empty() {
        text.push_str(&format!(
            "  its steps made nothing of it: {}\n",
            c.not_built
        ));
    }
    let c = if write {
        let kept = element::add_candidate(&f.src, id, bytes, c).map_err(|e| anyhow!("{e}"))?;
        text.push_str(&format!(
            "written: candidate r{} {}, with no call; APPROVE takes it\n",
            kept.round,
            short(&kept.sha256)
        ));
        kept
    } else {
        text.push_str("nothing was written: give --write\n");
        Candidate { sha256: sha, ..c }
    };
    Ok(Outcome::ok(
        json!({
            "element": id,
            "candidate": c.sha256,
            "round": c.round,
            "origin": origin,
            "outputs": c.outputs,
            "not_built": c.not_built,
            "fit": c.fit,
            "written": write,
        }),
        text,
    ))
}

/// The candidate whose call made `c`'s picture: `c` itself, or for one
/// edited by hand, the candidate it was edited from (and that one's, for
/// an edit of an edit).
fn recipe_of<'a>(c: &'a Candidate, all: &'a [Candidate]) -> &'a Candidate {
    let mut at = c;
    for _ in 0..all.len() {
        if !at.call.is_empty() || at.from.is_empty() {
            break;
        }
        match all.iter().find(|x| x.sha256 == at.from) {
            Some(x) => at = x,
            None => break,
        }
    }
    at
}

pub fn approve(f: &Folders, id: &str, candidate: Option<&str>, write: bool) -> Result<Outcome> {
    let (r, p) = prompt_record(f, id)?;
    let all = element::candidates(&f.src, id);
    if all.is_empty() {
        bail!("element {id} has no candidate: `gp theme element generate` makes them");
    }
    let c = match candidate {
        Some(want) => candidate_named(&all, id, want)?,
        None => all
            .iter()
            .rev()
            .find(|c| c.not_built.is_empty())
            .ok_or_else(|| anyhow!("none of element {id}'s candidates was built by its steps: name one with --candidate"))?,
    };
    let kept = element::kept_path(&f.src, &c.sha256);
    let bytes = fs::read(&kept).map_err(|_| {
        anyhow!(
            "candidate r{}'s picture is gone: {} is not there, so it can't be approved",
            c.round,
            kept.display()
        )
    })?;
    if element::sha_of(&bytes) != c.sha256 {
        bail!(
            "{} is not the picture its name says: its sha256 is {}",
            kept.display(),
            short(&element::sha_of(&bytes))
        );
    }
    let img = Rgba::from_png(&bytes).map_err(|e| anyhow!("{}: {e}", kept.display()))?;
    let built = build_from(&r, &img, c.nudge.as_ref())
        .map_err(|e| anyhow!("candidate r{}: {e}", c.round))?;
    if let Some(o) = r.outputs.iter().find(|o| !o.file.ends_with(".png")) {
        bail!(
            "output {} is not a PNG, and an approval writes PNGs",
            o.file
        );
    }
    let mut new = r.clone();
    let mut text = format!(
        "{id}: candidate r{} {} ({}, {})\n",
        c.round,
        short(&c.sha256),
        c.model,
        plural(c.credits as usize, "credit", "credits")
    );
    let mut outs = Vec::new();
    let mut approved_outputs = Vec::new();
    let used = crate::theme_element::used_files(f);
    for ((file, pic), new_o) in built.iter().zip(&mut new.outputs) {
        // An output nothing draws or reads is kept under the source, not
        // shipped in the theme folder (GitHub issue 241).
        let in_theme = crate::theme_element::ships(new_o, &used);
        let path = crate::theme_element::output_dest(f, file, in_theme);
        let shipped = Rgba::load(&path).ok();
        let d = theme_ops::diff(pic, shipped.as_ref().unwrap_or(&Rgba::new(0, 0)));
        let same = shipped.is_some() && d.pixels == 0;
        // An equal file keeps its own bytes, as a build leaves it.
        let png = (!same).then(|| pic.png());
        let sha256 = match &png {
            Some(b) => element::sha_of(b),
            None => element::sha_of(&fs::read(&path).with_context(|| file.clone())?),
        };
        let fit = shipped
            .as_ref()
            .map(|s| measure(file, pic, s, r.fit.as_ref()));
        let whose = if in_theme {
            "the theme"
        } else {
            "the source's unshipped copy"
        };
        text.push_str(&format!(
            "  {file}: {}x{} {}, {}{}{}\n",
            pic.width,
            pic.height,
            short(&sha256),
            match (&shipped, same) {
                (None, _) if in_theme => "the theme has no such file yet".to_owned(),
                (None, _) => "the source keeps no copy yet".to_owned(),
                (Some(_), true) => format!("equal to {whose}'s file"),
                (Some(_), false) => format!("{whose}'s file differs: {}", diff_words(&d)),
            },
            match (&fit, same) {
                (Some(x), false) => format!("; {}", fit_words(x)),
                _ => String::new(),
            },
            if in_theme {
                String::new()
            } else {
                format!(
                    "; it feeds no line of art.txt and nothing draws or reads it, so it is kept under the source ({}), not in the theme folder",
                    path.display()
                )
            }
        ));
        if let (true, Some(b)) = (write, &png) {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
            }
            fs::write(&path, b).with_context(|| format!("writing {}", path.display()))?;
        }
        new_o.sha256.clone_from(&sha256);
        new_o.size = [pic.width, pic.height];
        approved_outputs.push(element::ApprovedOutput {
            file: file.clone(),
            sha256: sha256.clone(),
        });
        outs.push(json!({
            "file": file, "size": [pic.width, pic.height], "sha256": sha256,
            "equal": same, "diff": (!same).then_some(d), "fit": fit, "wrote": write && !same,
            "unshipped": !in_theme,
        }));
    }
    // The source as the candidate's call sent it: the recipe. A picture no
    // call made (uploaded, or edited by hand) has none of its own: an
    // edited one takes the call of the candidate it was edited from, and
    // one with no such call says unknown, never an empty call (GitHub
    // issue 276).
    let made = recipe_of(c, &all);
    if !c.origin.is_empty() && made.sha256 != c.sha256 {
        text.push_str(&format!(
            "  {} from candidate r{} {}: the record keeps that candidate's call\n",
            c.origin,
            made.round,
            short(&made.sha256)
        ));
    } else if c.call.is_empty() && c.model.is_empty() {
        text.push_str(&format!(
            "  {} with no call: the record's call, model and prompt say {UNKNOWN}\n",
            if c.origin.is_empty() {
                "made"
            } else {
                c.origin.as_str()
            }
        ));
    }
    let setting = |k: &str| made.settings.get(k).cloned();
    let or_unknown = |v: &str| {
        if v.is_empty() {
            UNKNOWN.to_owned()
        } else {
            v.to_owned()
        }
    };
    new.source = Source::Prompt(Prompt {
        model: or_unknown(&made.model),
        model_version: setting("model_version").unwrap_or_default(),
        seed: setting("seed").and_then(|v| v.parse().ok()),
        ratio: setting("ratio").unwrap_or_else(|| UNKNOWN.to_owned()),
        quality: setting("quality").unwrap_or_else(|| "none".to_owned()),
        prompt: or_unknown(&made.prompt),
        call: or_unknown(&made.call),
        result: c.sha256.clone(),
        own: if made.own.is_empty() {
            p.own.clone()
        } else {
            made.own.clone()
        },
        layers: made.layers.clone(),
        references: made.references.clone(),
        nudge: c.nudge,
    });
    // A picture a person made by hand after the call says so on the
    // record: the call above is the candidate's it came from, and this is
    // the step that made the picture approved (GitHub issue 298). A
    // call's own candidate has none.
    new.hand = gp_theme_records::picture::HandStep::of_origin(&c.origin)
        .map(|step| gp_theme_records::picture::Hand {
            step,
            sha256: c.sha256.clone(),
            from: if made.sha256 == c.sha256 {
                String::new()
            } else {
                made.sha256.clone()
            },
            at_ms: c.made_ms,
            by: gp_theme_records::verdict::OWNER.to_owned(),
            note: String::new(),
        })
        .into_iter()
        .collect();
    new.approved = Some(element::Approved {
        at_ms: now_ms(),
        gp: gp_mcp::pose::GP_VERSION.to_owned(),
        outputs: approved_outputs,
    });
    let wrong = element::problems(&new);
    if !wrong.is_empty() {
        bail!(
            "{id}: the approved record would have something wrong: {}",
            wrong.join("; ")
        );
    }
    let Source::Prompt(kept) = &new.source else {
        unreachable!("written as a prompt just above")
    };
    let said = [
        ("model", p.model != kept.model),
        ("prompt", p.prompt != kept.prompt),
        ("call", p.call != kept.call),
        ("result", p.result != c.sha256),
        ("nudge", p.nudge != c.nudge),
    ];
    let changed: Vec<&str> = said.iter().filter(|x| x.1).map(|x| x.0).collect();
    text.push_str(&format!(
        "  record: [approved], {} sha256{}{}\n",
        plural(new.outputs.len(), "output's", "outputs'"),
        if changed.is_empty() {
            String::new()
        } else {
            format!(", source's {} from the candidate", changed.join(", "))
        },
        match &r.approved {
            Some(_) if p.result != c.sha256 =>
                format!(" (in place of the approved {})", short(&p.result)),
            _ => String::new(),
        }
    ));
    if let Some(x) = c.fit.as_ref().filter(|x| !x.under.is_empty()) {
        text.push_str(&format!(
            "  this candidate is marked under the record's fit: {}\n",
            x.under.join("; ")
        ));
    }
    let path = element::record_path(&f.src, id);
    if write {
        element::write(&f.src, &new).map_err(|e| anyhow!("{e}"))?;
        text.push_str(&format!(
            "approved: the outputs and {} are written\n",
            path.display()
        ));
    } else {
        text.push_str("nothing was written: give --write\n");
    }
    Ok(Outcome::ok(
        json!({
            "element": id,
            "candidate": c.sha256,
            "round": c.round,
            "outputs": outs,
            "record": new,
            "path": path,
            "written": write,
        }),
        text,
    ))
}

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use std::io::{Read as _, Write as _};
    use std::sync::mpsc::Receiver;

    use super::*;
    use crate::theme_element::{ElementCmd, KindArg};

    pub(crate) const BROWN: [u8; 4] = [120, 70, 30, 255];
    const MAGENTA: [u8; 4] = [255, 0, 255, 255];
    pub(crate) const LOOK: &str = "Chalk on slate, flat colours.";
    const SETTING: &str = "A yard at noon.";
    const STYLE: &str = "Match @style's planks.";
    const WORDS: &str = "A water barrel, whole and alone, on a flat pure magenta background.";

    pub(crate) fn paths(d: &Path) -> Paths {
        let home = d.join("home");
        Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        }
    }

    /// A picture `w` by `h` of one colour with a box `[x, y, w, h]` of
    /// another.
    fn boxed(w: u32, h: u32, ground: [u8; 4], b: [u32; 4], c: [u8; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        img.pixels.fill(ground);
        for y in b[1]..b[1] + b[3] {
            for x in b[0]..b[0] + b[2] {
                img.set(x, y, c);
            }
        }
        img
    }

    /// What a model might send back: an object on flat magenta, at a size
    /// and place of its own choosing.
    pub(crate) fn result(w: u32, h: u32, object: [u32; 4], c: [u8; 4]) -> Vec<u8> {
        boxed(w, h, MAGENTA, object, c).png()
    }

    /// A stand-in for the image service on this machine: each
    /// text_to_image is a task that has succeeded at once, task N's output
    /// the N-th of `pictures` (round again past the last). Every request
    /// is said on the channel as `METHOD PATH`.
    pub fn service(pictures: Vec<Vec<u8>>) -> (Client, Receiver<String>) {
        let (client, said, _) = service_heard(pictures);
        (client, said)
    }

    /// [`service`], with each POST's body said on a second channel: what a
    /// call sent, its references among it.
    pub(crate) fn service_heard(
        pictures: Vec<Vec<u8>>,
    ) -> (Client, Receiver<String>, Receiver<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let (tx_body, rx_body) = std::sync::mpsc::channel();
        let me = base.clone();
        std::thread::spawn(move || {
            let mut tasks = 0usize;
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break None;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(i) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                };
                let Some(head_end) = head_end else { continue };
                let head = String::from_utf8_lossy(&req[..head_end]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                while req.len() < head_end + len {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                }
                let mut words = head.split_whitespace();
                let (method, path) = (
                    words.next().unwrap_or("").to_owned(),
                    words.next().unwrap_or("").to_owned(),
                );
                let _ = tx.send(format!("{method} {path}"));
                if method == "POST" {
                    let _ = tx_body.send(String::from_utf8_lossy(&req[head_end..]).into_owned());
                }
                let (kind, body): (&str, Vec<u8>) = if method == "POST" {
                    tasks += 1;
                    (
                        "application/json",
                        json!({"id": format!("t{tasks}")}).to_string().into(),
                    )
                } else if path == "/v1/organization" {
                    (
                        "application/json",
                        json!({"creditBalance": 100000}).to_string().into(),
                    )
                } else if let Some(t) = path.strip_prefix("/v1/tasks/") {
                    let v = json!({"status": "SUCCEEDED", "output": [format!("{me}/out/{t}.png")]});
                    ("application/json", v.to_string().into())
                } else {
                    let n: usize = path
                        .trim_start_matches("/out/t")
                        .trim_end_matches(".png")
                        .parse()
                        .unwrap_or(1);
                    ("image/png", pictures[(n - 1) % pictures.len()].clone())
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        let key = rw::Key::new("test-key-12345", "the test").unwrap();
        (Client::new(&base, key), rx, rx_body)
    }

    /// A made-up theme under `d` and its barrel's record, written by `gp
    /// theme element new --kind prompt --like`: `theme/` draws a barrel
    /// (32 by 32, its solid box 16 by 24 at 8,8) and a wall, the run
    /// folder keeps a look, the yard's setting and a text for `@style`,
    /// and the record is of the yard, sends the wall as `@style` and asks
    /// a fit of 0.8 and 2 pixels.
    pub(crate) fn made_up(d: &Path) -> (Folders, PathBuf) {
        let f = Folders {
            theme: d.join("theme"),
            src: d.join("src"),
        };
        let run = d.join("run");
        fs::create_dir_all(f.theme.join("art")).unwrap();
        fs::write(
            f.theme.join("art.txt"),
            "gp-art 1\nscale 4\npic frame-0-0.png art/barrel.png 32 32 0 0\npic frame-1-0.png art/wall.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(
            f.theme.join("art/barrel.png"),
            boxed(32, 32, [0; 4], [8, 8, 16, 24], [90, 90, 90, 255]).png(),
        )
        .unwrap();
        fs::write(
            f.theme.join("art/wall.png"),
            boxed(16, 16, [40, 40, 60, 255], [0, 0, 16, 8], [60, 60, 80, 255]).png(),
        )
        .unwrap();
        for (key, text) in [
            ("look", LOOK),
            ("scene:yard:setting", SETTING),
            ("ref:style", STYLE),
        ] {
            layers::save(&run, key, text, "person").unwrap();
        }
        let o = crate::theme_element::run(
            &ElementCmd::New {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                id: "barrel".into(),
                kind: KindArg::Prompt,
                out: Vec::new(),
                like: Some("art/barrel.png".into()),
                outline: false,
                shown_with: Vec::new(),
                write: true,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &paths(d),
        )
        .unwrap();
        assert!(o.text.contains("generate --dry-run"), "{}", o.text);
        // The picture it is like, by its solid box, and what the fit keeps.
        assert!(
            o.text.contains(
                "\nart/barrel.png's solid box is 16x24 at 8,8 of its 32x32 canvas, and the fit_box step lands the object in it with `by = \"box\"`, which keeps the object's proportions: "
            ),
            "{}",
            o.text
        );
        assert_eq!(o.json["like_box"], json!([8, 8, 16, 24]));
        let mut r = element::read(&f.src, "barrel").unwrap();
        r.scene = "yard".into();
        r.fit = Some(element::FitRule {
            min_iou: Some(800),
            max_box_shift: Some(2),
        });
        let Source::Prompt(p) = &mut r.source else {
            panic!("a prompt record")
        };
        p.own.insert(layers::ELEMENT.into(), WORDS.into());
        p.references.push(element::Reference {
            tag: "style".into(),
            sha256: UNKNOWN.into(),
            from: "theme:art/wall.png".into(),
            source_sha256: String::new(),
        });
        assert_eq!(element::problems(&r), Vec::<String>::new());
        element::write(&f.src, &r).unwrap();
        (f, run)
    }

    fn ask(run: &Path, count: u32, dry_run: bool) -> Generate<'_> {
        Generate {
            game: "mosshop",
            theme: "hilltop",
            id: "barrel",
            models: &[],
            count,
            dry_run,
            yes: true,
            budget: None,
            run: Some(run),
            api: "http://127.0.0.1:9",
            poll_ms: 1,
            seed: None,
        }
    }

    /// Every file under a folder with its bytes' sha256.
    fn snapshot(d: &Path) -> BTreeMap<String, String> {
        crate::theme_look::files_under(d)
            .into_iter()
            .map(|p| {
                let sha = element::sha_of(&fs::read(d.join(&p)).unwrap());
                (p, sha)
            })
            .collect()
    }

    fn posts(said: &Receiver<String>) -> usize {
        said.try_iter().filter(|r| r.starts_with("POST")).count()
    }

    fn prompt() -> String {
        format!("{LOOK}\n{SETTING}\n{STYLE}\n{WORDS}")
    }

    /// GitHub issue 101: `new --kind prompt --like FILE` writes the
    /// general steps for an object on a flat backdrop, the canvas and the
    /// box taken from the shipped picture.
    #[test]
    fn a_new_prompt_record_has_the_steps_for_an_object_and_the_box_of_the_picture_it_is_like() {
        let d = tempfile::tempdir().unwrap();
        let (f, _) = made_up(d.path());
        let text = fs::read_to_string(element::record_path(&f.src, "barrel")).unwrap();
        for want in [
            "kind = \"prompt\"\nmodel = \"seedream5.5\"\n",
            "prompt = \"unknown\"\ncall = \"unknown\"\nresult = \"unknown\"\n",
            "[[step]]\nop = \"key\"\nas = \"keyed\"\ncolor = \"auto\"\nrim = true\ninside = true\n\n",
            "[[step]]\nop = \"cut\"\nas = \"object\"\nobject = 1\n",
            "[[step]]\nop = \"fit_box\"\nas = \"boxed\"\nsize = [16, 24]\nby = \"box\"\nstand = \"bottom\"\n",
            "[[step]]\nop = \"pad\"\nas = \"placed\"\nsize = [32, 32]\nat = [8, 8]\n",
            "[[output]]\nfile = \"art/barrel.png\"\nfrom = \"placed\"\nsize = [32, 32]\n",
            "feeds = [\"pic frame-0-0.png\"]",
            "[fit]\nmin_iou = 800\nmax_box_shift = 2\n",
        ] {
            assert!(text.contains(want), "{want}\nin\n{text}");
        }
        // The stub asks for the backdrop the key step clears.
        let s = skeleton(&f, None, false).unwrap();
        let Source::Prompt(p) = &s.source else {
            panic!("a prompt source")
        };
        assert!(p.own[layers::ELEMENT].contains("flat pure magenta"));
        assert_eq!(s.size, [32, 32]);
        // --like is the prompt kind's.
        let e = crate::theme_element::run(
            &ElementCmd::New {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                id: "sky".into(),
                kind: KindArg::Drawn,
                out: Vec::new(),
                like: Some("art/barrel.png".into()),
                outline: false,
                shown_with: Vec::new(),
                write: false,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &paths(d.path()),
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("--like is for --kind prompt"), "{e}");
    }

    /// `generate --dry-run` prints the composed prompt part by part, the
    /// references, the call and its credits, and makes no call: nothing
    /// reaches the service and no candidate, picture or ledger is written.
    #[test]
    fn a_dry_run_prints_the_prompt_and_the_references_and_makes_no_call() {
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        let (client, said) = service(vec![result(64, 64, [8, 8, 16, 24], BROWN)]);
        let before = (snapshot(&f.src), snapshot(&f.theme));
        let o = generate(&f, &ask(&run, 1, true), &paths(d.path()), Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        for want in [
            "barrel: a prompt record, scene yard\n",
            "prompt (4 parts, ",
            &format!("  [look] {LOOK}\n"),
            &format!("  [scene:yard:setting] {SETTING}\n"),
            &format!("  [ref:style] {STYLE}\n"),
            &format!("  [element] {WORDS}\n"),
            "references:\n  @style  theme:art/wall.png  sha256 ",
            "steps: key, cut, fit_box, pad -> art/barrel.png\n",
            "element:barrel#r1 ",
            "seedream5.5",
            "1 call to make, 3 credits ($0.03).",
            "dry run: no call made\n",
        ] {
            assert!(o.text.contains(want), "{want}\nin\n{}", o.text);
        }
        assert_eq!(o.json["prompt"], prompt());
        assert_eq!(o.json["dry_run"], true);
        assert_eq!(o.json["calls"][0]["references"][0]["tag"], "style");
        // No outline reference: no silhouette is drawn or written.
        assert_eq!(o.json["outlines"], json!([]));
        assert!(!run.join("elements").exists());
        assert_eq!(said.try_iter().count(), 0, "nothing reached the service");
        assert_eq!((snapshot(&f.src), snapshot(&f.theme)), before);
        assert!(!run.join("ledger.jsonl").exists());
        assert!(element::candidates(&f.src, "barrel").is_empty());
    }

    /// `generate` against the stand-in keeps the result as a candidate
    /// with every field of the recipe, the picture by its hash and the
    /// outputs its steps built beside it; the record and the theme are as
    /// they were.
    /// GitHub issue 288: an element's call goes through the snap step:
    /// the model's own output is kept in the run, the candidate's picture
    /// is snapped to the theme's palette, and its settings name both. A
    /// theme that sets nothing to snap to says so on the candidate.
    #[test]
    fn an_elements_call_is_snapped_and_its_raw_kept() {
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        fs::write(
            f.src.join("theme.toml"),
            "format = \"gp-theme 1\"\npalette = [\"ff0000\"]\n",
        )
        .unwrap();
        let sent = result(200, 200, [20, 30, 60, 90], BROWN);
        let (client, said) = service(vec![sent.clone()]);
        let o = generate(&f, &ask(&run, 1, false), &paths(d.path()), Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(posts(&said), 1);
        assert!(
            o.text
                .contains("barrel: snapped (palette 1 colours (theme)"),
            "{}",
            o.text
        );
        let c = &element::candidates(&f.src, "barrel")[0];
        let raw = element::sha_of(&sent);
        assert_eq!(c.settings[crate::theme_snap::RAW], raw);
        assert!(c.settings[crate::theme_snap::STEP].starts_with("palette 1 colours"));
        let kept = crate::theme_snap::element_raw_dir(&run, "barrel").join(format!("{raw}.png"));
        assert_eq!(fs::read(&kept).unwrap(), sent, "the raw output is kept");
        assert_ne!(c.sha256, raw, "the candidate is the snapped picture");
        let pic =
            Rgba::from_png(&fs::read(element::kept_path(&f.src, &c.sha256)).unwrap()).unwrap();
        assert_eq!(pic.get(30, 50), [255, 0, 0, 255]);
        // No palette and no grid: the candidate is the model's own, and
        // its setting says why.
        fs::remove_file(f.src.join("theme.toml")).unwrap();
        let o = generate(&f, &ask(&run, 1, false), &paths(d.path()), Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let c = element::candidates(&f.src, "barrel").pop().unwrap();
        assert_eq!(
            c.settings[crate::theme_snap::STEP],
            crate::theme_snap::NOTHING
        );
        assert_eq!(c.sha256, raw);
    }

    /// GitHub issue 276: `gp theme picture snap` takes a candidate whose
    /// raw output was kept and writes it snapped to today's palette as a
    /// new candidate, with the candidate's recipe and no call.
    #[test]
    fn a_candidate_is_snapped_again_from_its_kept_raw_output_with_no_call() {
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        let theme_toml = |c: &str| {
            fs::write(
                f.src.join("theme.toml"),
                format!("format = \"gp-theme 1\"\npalette = [\"{c}\"]\n"),
            )
            .unwrap();
        };
        theme_toml("ff0000");
        let sent = result(200, 200, [20, 30, 60, 90], BROWN);
        let (client, said) = service(vec![sent.clone()]);
        let o = generate(&f, &ask(&run, 1, false), &paths(d.path()), Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(posts(&said), 1);
        let first = element::candidates(&f.src, "barrel")[0].clone();
        let ledger = fs::read(run.join("ledger.jsonl")).unwrap();
        // The palette changes to one green.
        theme_toml("00ff00");
        let s = crate::theme_snap::needed(crate::theme_snap::settings_for(
            &f.src,
            "barrel",
            layers::GROUNDS[0].1,
        ))
        .unwrap();
        let dry =
            crate::theme_snap::again_element(&f, &run, "barrel", Some("r1"), &s, false).unwrap();
        assert!(dry.text.contains("nothing was written"), "{}", dry.text);
        assert_eq!(element::candidates(&f.src, "barrel").len(), 1);
        let o = crate::theme_snap::again_element(&f, &run, "barrel", Some("r1"), &s, true).unwrap();
        let all = element::candidates(&f.src, "barrel");
        assert_eq!(all.len(), 2, "{}", o.text);
        let c = &all[1];
        assert_eq!(
            (c.origin.as_str(), c.from.as_str()),
            ("snapped", first.sha256.as_str())
        );
        assert_eq!(c.credits, 0);
        assert_eq!(
            (c.model.as_str(), c.prompt.as_str()),
            (first.model.as_str(), first.prompt.as_str())
        );
        assert_eq!(c.settings[crate::theme_snap::RAW], element::sha_of(&sent));
        assert!(c.settings[crate::theme_snap::STEP].starts_with("palette 1 colours"));
        let pic =
            Rgba::from_png(&fs::read(element::kept_path(&f.src, &c.sha256)).unwrap()).unwrap();
        assert_eq!(pic.get(30, 50), [0, 255, 0, 255], "today's palette");
        assert_eq!(pic.get(0, 0), [255, 0, 255, 255], "the ground stays");
        assert!(!c.outputs.is_empty(), "built by the record's steps");
        // No service was called and the ledger is as it was.
        assert_eq!(said.try_iter().count(), 0);
        assert_eq!(fs::read(run.join("ledger.jsonl")).unwrap(), ledger);
        // A picture given by hand keeps no raw output, and is refused.
        let up = result(200, 200, [10, 10, 50, 50], BROWN);
        add_by_hand(&f, "barrel", &up, "uploaded", "", "up.png", true).unwrap();
        let e = crate::theme_snap::again_element(&f, &run, "barrel", Some("r3"), &s, true)
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("keeps no raw output"), "{e}");
    }

    #[test]
    fn generate_keeps_a_candidate_with_what_its_call_sent_and_builds_it_beside() {
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        let sent = result(200, 200, [20, 30, 60, 90], BROWN);
        let (client, said) = service(vec![sent.clone()]);
        let record = fs::read(element::record_path(&f.src, "barrel")).unwrap();
        let theme = snapshot(&f.theme);
        let o = generate(&f, &ask(&run, 1, false), &paths(d.path()), Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(posts(&said), 1);
        let all = element::candidates(&f.src, "barrel");
        assert_eq!(all.len(), 1, "{}", o.text);
        let c = &all[0];
        let sha = element::sha_of(&sent);
        assert_eq!((c.sha256.as_str(), c.round), (sha.as_str(), 1));
        assert_eq!((c.model.as_str(), c.credits), ("seedream5.5", 3));
        assert_eq!(c.prompt, prompt());
        assert_eq!(c.settings["size"], "200x200");
        assert!(rw::ratios("seedream5.5").contains(&c.settings["ratio"].as_str()));
        assert_eq!(c.gp, gp_mcp::pose::GP_VERSION);
        assert_eq!(c.task, "t1");
        assert!(c.call.starts_with("element:barrel#r1@"), "{}", c.call);
        let ledger = fs::read_to_string(run.join("ledger.jsonl")).unwrap();
        assert!(ledger.contains(&format!("\"{}\"", c.call)), "{ledger}");
        assert!(c.made_ms > 0);
        let wall = element::sha_of(&fs::read(f.theme.join("art/wall.png")).unwrap());
        assert_eq!(
            c.references,
            [element::Reference {
                tag: "style".into(),
                sha256: wall,
                from: "theme:art/wall.png".into(),
                source_sha256: String::new(),
            }]
        );
        let layer_keys: Vec<&str> = c.layers.iter().map(|l| l.layer.as_str()).collect();
        assert_eq!(layer_keys, ["look", "scene:yard:setting", "ref:style"]);
        assert_eq!(c.layers[0].sha256, gp_mcp::pose::sha_of(LOOK));
        assert_eq!(c.own[layers::ELEMENT], WORDS);
        // The picture by its hash, and the outputs built beside it.
        assert_eq!(fs::read(element::kept_path(&f.src, &sha)).unwrap(), sent);
        assert_eq!(c.outputs.len(), 1);
        assert_eq!(c.outputs[0].file, "art/barrel.png");
        assert_eq!(c.outputs[0].size, [32, 32]);
        let built = element::built_dir(&f.src, "barrel", &sha).join("art/barrel.png");
        assert_eq!(
            element::sha_of(&fs::read(&built).unwrap()),
            c.outputs[0].sha256
        );
        assert!(c.not_built.is_empty());
        assert!(c.fit.is_some());
        // Neither the record nor the theme changed.
        assert_eq!(
            fs::read(element::record_path(&f.src, "barrel")).unwrap(),
            record
        );
        assert_eq!(snapshot(&f.theme), theme);
        assert!(o.text.contains("1 candidate kept, 0 failed"), "{}", o.text);
        // The list.
        let l = candidates(&f, "barrel", false, false).unwrap();
        assert!(
            l.text
                .starts_with("barrel: 1 candidate\n  r1  seedream5.5  3 credits  "),
            "{}",
            l.text
        );
        assert!(
            l.text.contains(
                "picture kept  built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000\n"
            ),
            "{}",
            l.text
        );
        assert!(l.text.ends_with("approved: none\n"), "{}", l.text);
        assert_eq!(l.json["candidates"][0]["kept"], true);
    }

    /// The point of the landing: two results whose objects the service
    /// drew at other sizes and other places both come out of the record's
    /// steps at the output's size with the object in the same box, and are
    /// measured against the theme's picture. A third, of another shape,
    /// lands on the box's bottom row and is marked under the record's
    /// min_iou and max_box_shift, and kept all the same.
    #[test]
    fn results_of_other_sizes_and_places_land_in_one_box_and_one_under_min_iou_is_marked() {
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        let (client, _said) = service(vec![
            result(200, 200, [20, 30, 60, 90], BROWN),
            result(300, 260, [150, 40, 120, 180], BROWN),
            result(240, 200, [30, 60, 180, 90], BROWN),
        ]);
        let o = generate(&f, &ask(&run, 3, false), &paths(d.path()), Some(&client)).unwrap();
        let all = element::candidates(&f.src, "barrel");
        assert_eq!(all.len(), 3, "{}", o.text);
        let built = |c: &Candidate| {
            Rgba::load(&element::built_dir(&f.src, "barrel", &c.sha256).join("art/barrel.png"))
                .unwrap()
        };
        let by_size = |size: &str| {
            all.iter()
                .find(|c| c.settings["size"] == size)
                .unwrap_or_else(|| panic!("{size} in {all:?}"))
        };
        let (a, b, wide) = (by_size("200x200"), by_size("300x260"), by_size("240x200"));
        for c in [a, b] {
            let pic = built(c);
            assert_eq!((pic.width, pic.height), (32, 32));
            assert_eq!(opaque_box(&pic), Some([8, 8, 24, 32]), "r{}", c.round);
            let fit = c.fit.as_ref().unwrap();
            assert_eq!(
                (fit.box_dx, fit.box_dy, fit.box_dw, fit.box_dh),
                (0, 0, 0, 0)
            );
            assert!((fit.iou - 1.0).abs() < 1e-9, "{fit:?}");
            assert!(fit.under.is_empty(), "{fit:?}");
            assert_eq!(fit.file, "art/barrel.png");
        }
        assert_eq!(built(a).pixels, built(b).pixels, "the same pixels");
        // The wide one: 16 by 8 on the box's bottom row.
        let pic = built(wide);
        assert_eq!((pic.width, pic.height), (32, 32));
        assert_eq!(opaque_box(&pic), Some([8, 24, 24, 32]));
        let fit = wide.fit.as_ref().unwrap();
        assert_eq!(
            (fit.box_dx, fit.box_dy, fit.box_dw, fit.box_dh),
            (0, 16, 0, -16)
        );
        assert!((fit.iou - 0.3333).abs() < 1e-9, "{fit:?}");
        assert_eq!(
            fit.under,
            [
                "iou 0.333 is under min_iou 0.800",
                "its box moved or changed by 16 pixels, over max_box_shift 2"
            ]
        );
        assert!(wide.not_built.is_empty() && !wide.outputs.is_empty());
        let l = candidates(&f, "barrel", false, false).unwrap();
        assert!(
            l.text
                .contains("iou 0.333  UNDER: iou 0.333 is under min_iou 0.800; "),
            "{}",
            l.text
        );
        assert_eq!(l.text.matches("UNDER").count(), 1, "{}", l.text);
    }

    /// `approve` without --write changes nothing. With it the theme's
    /// file is the built output, the record has the outputs' hashes,
    /// `[approved]` and the source as the candidate's call sent it, and
    /// `check` says recipe. A later `generate` adds a candidate and leaves
    /// the approved record as it is. With the kept picture deleted, check
    /// names the approved candidate's picture as gone.
    /// GitHub issue 241: an output that feeds no line of art.txt and that
    /// nothing draws or reads (a large sample other pictures are cut from
    /// by a script) is approved and built under the source, not into the
    /// theme folder; once art.txt draws it, a build writes it into the
    /// theme.
    #[test]
    fn an_output_nothing_draws_is_kept_under_the_source_not_in_the_theme() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let mut r = element::read(&f.src, "barrel").unwrap();
        r.outputs[0].file = "art/barrel-sample.png".into();
        r.outputs[0].feeds = Vec::new();
        element::write(&f.src, &r).unwrap();
        let (client, _said) = service(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
        generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        let theme_before = snapshot(&f.theme);
        let o = approve(&f, "barrel", None, true).unwrap();
        let kept = crate::theme_element::unshipped_path(&f, "art/barrel-sample.png");
        assert_eq!(snapshot(&f.theme), theme_before, "{}", o.text);
        assert!(kept.is_file(), "{}", o.text);
        assert!(
            o.text.contains(&format!(
                "; it feeds no line of art.txt and nothing draws or reads it, so it is kept under the source ({}), not in the theme folder\n",
                kept.display()
            )),
            "{}",
            o.text
        );
        assert_eq!(o.json["outputs"][0]["unshipped"], true);
        let r = element::read(&f.src, "barrel").unwrap();
        assert_eq!(
            r.outputs[0].sha256,
            element::sha_of(&fs::read(&kept).unwrap())
        );
        assert_eq!(
            crate::theme_element::output_file(&f, "art/barrel-sample.png"),
            kept
        );
        let build = |write: bool| {
            crate::theme_element::run(
                &ElementCmd::Build {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    ids: vec!["barrel".into()],
                    write,
                    run_scripts: false,
                    src: Some(f.src.clone()),
                    theme_dir: Some(f.theme.clone()),
                },
                &p,
            )
            .unwrap()
        };
        // Built again: equal to the kept copy, and the theme as it was.
        let b = build(true);
        assert!(
            b.text
                .contains("barrel: art/barrel-sample.png equal; its file is under the source"),
            "{}",
            b.text
        );
        assert_eq!(snapshot(&f.theme), theme_before);
        // Once art.txt draws it, a build writes it into the theme.
        let art = f.theme.join("art.txt");
        let mut text = fs::read_to_string(&art).unwrap();
        text.push_str("pic frame-2-0.png art/barrel-sample.png 32 32 0 0\n");
        fs::write(&art, text).unwrap();
        let b = build(true);
        assert!(
            b.text.contains("barrel: art/barrel-sample.png differs: ")
                && b.text.contains("; wrote it, 32x32 "),
            "{}",
            b.text
        );
        assert_eq!(
            fs::read(f.theme.join("art/barrel-sample.png")).unwrap(),
            fs::read(&kept).unwrap()
        );
    }

    #[test]
    fn approve_writes_the_theme_and_the_recipe_and_check_names_a_kept_picture_gone() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let (client, _said) = service(vec![
            result(200, 200, [20, 30, 60, 90], BROWN),
            result(120, 160, [10, 10, 80, 120], [30, 90, 150, 255]),
        ]);
        generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        let before = (snapshot(&f.src), snapshot(&f.theme));
        let o = approve(&f, "barrel", None, false).unwrap();
        assert_eq!((snapshot(&f.src), snapshot(&f.theme)), before);
        assert!(o.text.contains("barrel: candidate r1 "), "{}", o.text);
        assert!(
            o.text
                .contains("the theme's file differs: 384 pixels differ"),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("source's prompt, call, result from the candidate"),
            "{}",
            o.text
        );
        assert!(
            o.text.ends_with("nothing was written: give --write\n"),
            "{}",
            o.text
        );
        assert_eq!(o.json["written"], false);
        // Not approved yet: check can't build it.
        let check = |strict: bool| {
            crate::theme_element::run(
                &ElementCmd::Check {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    only: Some("barrel".into()),
                    strict,
                    records: false,
                    no_build: false,
                    run_scripts: false,
                    src: Some(f.src.clone()),
                    theme_dir: Some(f.theme.clone()),
                },
                &p,
            )
            .unwrap()
        };
        let c = check(true);
        assert_eq!(c.exit, 1);
        assert!(
            c.text.contains("it has no approved candidate yet"),
            "{}",
            c.text
        );

        let o = approve(&f, "barrel", None, true).unwrap();
        assert!(o.text.contains("approved: the outputs and "), "{}", o.text);
        let cand = element::candidates(&f.src, "barrel").remove(0);
        let shipped = Rgba::load(&f.theme.join("art/barrel.png")).unwrap();
        assert_eq!(opaque_box(&shipped), Some([8, 8, 24, 32]));
        assert_eq!(shipped.get(10, 10), BROWN);
        let r = element::read(&f.src, "barrel").unwrap();
        let file_sha = element::sha_of(&fs::read(f.theme.join("art/barrel.png")).unwrap());
        assert_eq!(r.outputs[0].sha256, file_sha);
        assert_eq!(r.outputs[0].size, [32, 32]);
        let a = r.approved.as_ref().unwrap();
        assert!(a.at_ms > 0);
        assert_eq!(
            a.outputs,
            [element::ApprovedOutput {
                file: "art/barrel.png".into(),
                sha256: file_sha,
            }]
        );
        let Source::Prompt(s) = &r.source else {
            panic!("a prompt source")
        };
        assert_eq!(s.model, "seedream5.5");
        assert_eq!(s.ratio, cand.settings["ratio"]);
        assert_eq!(s.quality, "none");
        assert_eq!(s.prompt, prompt());
        assert_eq!(s.call, cand.call);
        assert_eq!(s.result, cand.sha256);
        assert_eq!(s.references, cand.references);
        assert_ne!(s.references[0].sha256, UNKNOWN);
        assert_eq!(s.layers, cand.layers);
        assert_eq!(s.layers.len(), 3);
        assert_eq!(s.own[layers::ELEMENT], WORDS);
        assert_eq!(element::problems(&r), Vec::<String>::new());
        // The record alone is the recipe.
        let c = check(true);
        assert_eq!(c.exit, 0, "{}", c.text);
        assert_eq!(c.json["counts"]["recipe"], 1, "{}", c.text);
        assert!(
            c.text.contains("  art/barrel.png  element barrel\n"),
            "{}",
            c.text
        );
        let l = candidates(&f, "barrel", false, false).unwrap();
        assert!(
            l.text
                .ends_with(&format!("approved: r1 {}\n", short(&cand.sha256))),
            "{}",
            l.text
        );

        // An approved record is locked: generate adds a candidate and
        // writes neither the record nor the theme.
        let locked = (
            fs::read(element::record_path(&f.src, "barrel")).unwrap(),
            snapshot(&f.theme),
        );
        let o = generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        assert!(
            o.text.contains(", approved (new candidates are added"),
            "{}",
            o.text
        );
        assert_eq!(element::candidates(&f.src, "barrel").len(), 2);
        assert_eq!(
            (
                fs::read(element::record_path(&f.src, "barrel")).unwrap(),
                snapshot(&f.theme)
            ),
            locked
        );
        assert_eq!(check(true).exit, 0);
        // The new one by its round, listed without --write.
        let o = approve(&f, "barrel", Some("r2"), false).unwrap();
        assert!(o.text.contains("candidate r2 "), "{}", o.text);
        assert!(o.text.contains("in place of the approved "), "{}", o.text);
        assert!(approve(&f, "barrel", Some("r9"), false).is_err());

        // The approved candidate's picture deleted: check names it, and
        // the list says so.
        fs::remove_file(element::kept_path(&f.src, &cand.sha256)).unwrap();
        let c = check(true);
        assert_eq!(c.exit, 1);
        assert!(
            c.text
                .contains("barrel: can't be built: its approved candidate's picture is gone: "),
            "{}",
            c.text
        );
        assert!(
            c.text
                .contains(&format!("{}.png is not there", cand.sha256)),
            "{}",
            c.text
        );
        assert_eq!(c.json["counts"]["recorded"], 1, "{}", c.text);
        let l = candidates(&f, "barrel", false, false).unwrap();
        assert!(l.text.contains("PICTURE GONE"), "{}", l.text);
        let e = approve(&f, "barrel", Some("r1"), true)
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("candidate r1's picture is gone"), "{e}");
    }

    /// A reference whose bytes a pose's run marks as the original game's
    /// own art (its call sent them as the original's frame) is refused by
    /// the rule that keeps such a picture out of every repo: the dry run
    /// names it and exits 1, and a paid run sends nothing.
    #[test]
    fn a_reference_that_is_the_originals_own_art_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let shape = boxed(24, 24, MAGENTA, [4, 4, 16, 16], [10, 200, 10, 255]).png();
        fs::create_dir_all(f.src.join("refs")).unwrap();
        fs::write(f.src.join("refs/shape.png"), &shape).unwrap();
        // The pose run's copy in the source folder: R01's call sent those
        // bytes as @orig.
        fs::create_dir_all(f.src.join("pose-run/poses")).unwrap();
        fs::write(
            f.src.join("pose-run/poses/R01.candidates.jsonl"),
            format!(
                "{}\n",
                json!({
                    "sha256": "a".repeat(64), "round": 1, "model": "seedream5.5", "credits": 2,
                    "references": [
                        {"tag": "orig", "sha256": element::sha_of(&shape), "from": "orig"},
                        {"tag": "face", "sha256": "b".repeat(64), "from": "file", "file": "refs/face.png"},
                    ],
                })
            ),
        )
        .unwrap();
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        s.references.push(element::Reference {
            tag: "shape".into(),
            sha256: UNKNOWN.into(),
            from: "file:refs/shape.png".into(),
            source_sha256: String::new(),
        });
        element::write(&f.src, &r).unwrap();
        let (client, said) = service(vec![result(64, 64, [8, 8, 16, 24], BROWN)]);
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        let want = "won't send @shape (file:refs/shape.png): it is the original game's own art (pose R01 sent these bytes as @orig (the original's frame)), and such a picture is named by its hash only";
        assert!(o.text.contains(want), "{}", o.text);
        // The wall, the theme's own, still goes; the refused one is in no
        // call.
        assert!(
            o.text.contains("  @style  theme:art/wall.png"),
            "{}",
            o.text
        );
        assert!(!o.text.contains("  @shape  "), "{}", o.text);
        let e = generate(&f, &ask(&run, 1, false), &p, Some(&client))
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("nothing was sent") && e.contains(want), "{e}");
        assert_eq!(said.try_iter().count(), 0);
        assert!(element::candidates(&f.src, "barrel").is_empty());
        // A pose's original.png is refused by its name too, and a picture
        // a pose sent from its refs folder is not the original's.
        assert!(original_art(&[], Path::new("poses/R01/original.png"), "").is_some());
        assert!(
            original_art(
                &[f.src.join("pose-run")],
                Path::new("refs/face.png"),
                &"b".repeat(64)
            )
            .is_none()
        );
    }

    /// The fit lifted out of `gp theme generate`'s paste gives the paste's
    /// own bytes: a result pasted into a pose's figure box is, pixel for
    /// pixel, the lifted fit's figure laid where the paste lays it, and
    /// for a figure no wider than the box that is the `key` and `fit_box`
    /// steps' picture at the box. (A wider figure the paste lets run past
    /// the box's sides; the step trims it to its box.)
    #[test]
    fn the_lifted_fit_box_gives_pastes_bytes() {
        use crate::theme_generate::{Paste, paste};
        let d = tempfile::tempdir().unwrap();
        let sheet = d.path().join("sheet-01.out.png");
        let mut grid = Rgba::new(64, 64);
        grid.pixels.fill(MAGENTA);
        for (n, (w, h, object, wider)) in [
            (120, 100, [30, 10, 41, 70], false),
            (90, 150, [5, 20, 77, 33], true),
            (64, 64, [1, 1, 9, 62], false),
        ]
        .into_iter()
        .enumerate()
        {
            // An object of two colours, so a flip or a shift would show.
            let mut raw = boxed(w, h, MAGENTA, object, BROWN);
            for y in object[1]..object[1] + object[3] / 2 {
                for x in object[0]..=object[0] + object[2] / 3 {
                    raw.set(x, y, [20, 40, 160, 255]);
                }
            }
            let cell = d.path().join(format!("cell{n}.png"));
            fs::write(&cell, raw.png()).unwrap();
            fs::write(&sheet, grid.png()).unwrap();
            let fit_to = [16, 12, 18, 30];
            paste(
                &cell,
                &Paste {
                    sheet: sheet.clone(),
                    rect: [8, 8, 40, 48],
                    grid: [64, 64],
                    clear: None,
                    fit_to: Some(fit_to),
                    figure: true,
                    ground: None,
                    own: Vec::new(),
                },
            )
            .unwrap();
            let got = Rgba::load(&sheet).unwrap();
            let keyed = theme_ops::key(&raw, None, theme_ops::KEY_NEAR, true, None);
            // The lifted fit, laid as the paste lays it: from the box's
            // left less the overhang, never left of the sheet.
            let (small, dx, dy) =
                theme_ops::fit_figure(&keyed, fit_to[2], fit_to[3], FitBy::Height, Stand::Bottom)
                    .unwrap();
            assert_eq!(small.height, fit_to[3], "result {n}");
            assert_eq!(small.width > fit_to[2], wider, "result {n}");
            let left = (i64::from(fit_to[0]) + dx).max(0) as u32;
            let mut want = grid.clone();
            for y in 0..small.height {
                for x in 0..small.width {
                    let c = small.get(x, y);
                    if c[3] >= 128 && left + x < 64 {
                        want.set(left + x, fit_to[1] + dy + y, [c[0], c[1], c[2], 255]);
                    }
                }
            }
            assert_eq!(got.pixels, want.pixels, "result {n}");
            // The step: the same picture on a canvas of the box.
            let fitted =
                theme_ops::fit_box(&keyed, [fit_to[2], fit_to[3]], FitBy::Height, Stand::Bottom);
            let b = opaque_box(&fitted).unwrap();
            assert_eq!((b[1], b[3]), (0, fit_to[3]), "result {n}");
            if !wider {
                let mut want = grid.clone();
                for y in 0..fitted.height {
                    for x in 0..fitted.width {
                        let c = fitted.get(x, y);
                        if c[3] >= 128 {
                            want.set(fit_to[0] + x, fit_to[1] + y, c);
                        }
                    }
                }
                assert_eq!(got.pixels, want.pixels, "result {n}, by the step");
            }
        }
        // The step's other ways: inside the box, and centred.
        let wide = boxed(100, 60, [0; 4], [10, 10, 80, 20], BROWN);
        let inside = theme_ops::fit_box(&wide, [16, 24], FitBy::Box, Stand::Bottom);
        assert_eq!(opaque_box(&inside), Some([0, 20, 16, 24]));
        let centred = theme_ops::fit_box(&wide, [16, 24], FitBy::Box, Stand::Centre);
        assert_eq!(opaque_box(&centred), Some([0, 10, 16, 14]));
        let trimmed = theme_ops::fit_box(&wide, [16, 24], FitBy::Height, Stand::Bottom);
        assert_eq!(opaque_box(&trimmed), Some([0, 0, 16, 24]));
        assert_eq!(
            opaque_box(&theme_ops::fit_box(
                &Rgba::new(4, 4),
                [8, 8],
                FitBy::Box,
                Stand::Bottom
            )),
            None
        );
    }

    /// The fit measure: the box's offset and size and the silhouettes'
    /// share, against a rule or none.
    #[test]
    fn measure_gives_the_boxs_offset_and_the_silhouettes_share() {
        let shipped = boxed(32, 32, [0; 4], [8, 8, 16, 24], BROWN);
        let same = measure("a.png", &shipped, &shipped, None);
        assert_eq!(
            (same.box_dx, same.box_dy, same.box_dw, same.box_dh),
            (0, 0, 0, 0)
        );
        assert!((same.iou - 1.0).abs() < 1e-9 && same.under.is_empty());
        // Two pixels right and one narrower: 14 of 16 columns shared, of
        // 17 in either.
        let moved = boxed(32, 32, [0; 4], [10, 8, 15, 24], BROWN);
        let rule = element::FitRule {
            min_iou: Some(900),
            max_box_shift: Some(2),
        };
        let m = measure("a.png", &moved, &shipped, Some(&rule));
        assert_eq!((m.box_dx, m.box_dy, m.box_dw, m.box_dh), (2, 0, -1, 0));
        assert!((m.iou - 0.8235).abs() < 1e-9, "{m:?}");
        assert_eq!(m.under, ["iou 0.824 is under min_iou 0.900"]);
        // Another size is named whatever the rule.
        let big = boxed(40, 32, [0; 4], [8, 8, 16, 24], BROWN);
        let m = measure("a.png", &big, &shipped, None);
        assert!(
            m.under[0].contains("it is 40x32 and the theme's picture is 32x32"),
            "{m:?}"
        );
        // Nothing solid in either: all in common.
        let m = measure("a.png", &Rgba::new(4, 4), &Rgba::new(4, 4), None);
        assert!((m.iou - 1.0).abs() < 1e-9);
    }

    /// GitHub issue 101, found on the first item made from a recipe: a
    /// `fit_box` step by stretch scales the object to the box's width and
    /// to its height each by its own number, so a wide and short object
    /// fills a tall box exactly, where by box it keeps its proportions and
    /// stands short. Each pixel is the mean of the source pixels it
    /// covers (`gp theme fit`'s area averaging, as the other forms). The
    /// other forms give the bytes they gave.
    #[test]
    fn fit_box_by_stretch_fills_the_box_exactly_and_the_other_forms_are_as_they_were() {
        // An object 4 by 2 at 2,1 of a clear 8 by 6 picture, every pixel
        // its own colour.
        let rows: [[[u8; 3]; 4]; 2] = [
            [[10, 0, 0], [30, 0, 0], [0, 10, 0], [0, 30, 0]],
            [[0, 0, 10], [0, 0, 30], [10, 10, 0], [30, 30, 0]],
        ];
        let mut img = Rgba::new(8, 6);
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.iter().enumerate() {
                img.set(2 + x as u32, 1 + y as u32, [c[0], c[1], c[2], 255]);
            }
        }
        // A canvas 2 by 6 from its rows, None a clear pixel.
        let canvas = |want: [[Option<[u8; 3]>; 2]; 6]| {
            let mut out = Rgba::new(2, 6);
            for (y, row) in want.iter().enumerate() {
                for (x, c) in row.iter().enumerate() {
                    if let Some(c) = c {
                        out.set(x as u32, y as u32, [c[0], c[1], c[2], 255]);
                    }
                }
            }
            out
        };
        // Stretched: 4 columns into 2 (each the mean of two), 2 rows into
        // 6 (each three times), the whole box solid.
        let (top, bottom) = (
            [Some([20, 0, 0]), Some([0, 20, 0])],
            [Some([0, 0, 20]), Some([20, 20, 0])],
        );
        let want = canvas([top, top, top, bottom, bottom, bottom]);
        for stand in [Stand::Bottom, Stand::Centre] {
            let got = theme_ops::fit_box(&img, [2, 6], FitBy::Stretch, stand);
            assert_eq!((got.width, got.height), (2, 6));
            assert_eq!(got.pixels, want.pixels, "{stand:?}");
            assert_eq!(opaque_box(&got), Some([0, 0, 2, 6]));
        }
        let (fig, dx, dy) =
            theme_ops::fit_figure(&img, 2, 6, FitBy::Stretch, Stand::Bottom).unwrap();
        assert_eq!((fig.width, fig.height, dx, dy), (2, 6, 0, 0));
        // The step, as a record's steps run it.
        let step = Step::FitBox {
            on: String::new(),
            name: "boxed".into(),
            size: [2, 6],
            by: FitBy::Stretch,
            stand: Stand::Bottom,
        };
        let made = theme_ops::run(&[step], Some(&img), &Pictures::new()).unwrap();
        assert_eq!(made["boxed"].pixels, want.pixels);
        // An object as wide as the box and shorter keeps its columns.
        let wide = boxed(20, 20, [0; 4], [3, 5, 6, 2], BROWN);
        let filled = theme_ops::fit_box(&wide, [6, 5], FitBy::Stretch, Stand::Bottom);
        assert_eq!(
            filled.pixels,
            boxed(6, 5, BROWN, [0, 0, 0, 0], BROWN).pixels
        );
        // By box, as before: half the size, one row on the bottom.
        let none = [None, None];
        assert_eq!(
            theme_ops::fit_box(&img, [2, 6], FitBy::Box, Stand::Bottom).pixels,
            canvas([
                none,
                none,
                none,
                none,
                none,
                [Some([10, 0, 10]), Some([10, 20, 0])]
            ])
            .pixels
        );
        // By height, as before: three times the size, the two middle
        // columns of twelve kept.
        let (top, bottom) = (
            [Some([30, 0, 0]), Some([0, 10, 0])],
            [Some([0, 0, 30]), Some([10, 10, 0])],
        );
        assert_eq!(
            theme_ops::fit_box(&img, [2, 6], FitBy::Height, Stand::Bottom).pixels,
            canvas([top, top, top, bottom, bottom, bottom]).pixels
        );
        // No solid pixel: a clear canvas, stretched or not.
        assert_eq!(
            opaque_box(&theme_ops::fit_box(
                &Rgba::new(4, 4),
                [8, 8],
                FitBy::Stretch,
                Stand::Bottom
            )),
            None
        );
    }

    /// The made-up theme's barrel with three candidates: two of the
    /// theme's picture's proportions and a wide one, which by box lands
    /// 16 by 8 on the bottom row of the 16 by 24 box.
    fn three(d: &Path) -> (Folders, String, Candidate) {
        let (f, run) = made_up(d);
        let (client, _said) = service(vec![
            result(200, 200, [20, 30, 60, 90], BROWN),
            result(300, 260, [150, 40, 120, 180], BROWN),
            result(240, 200, [30, 60, 180, 90], BROWN),
        ]);
        let o = generate(&f, &ask(&run, 3, false), &paths(d), Some(&client)).unwrap();
        let wide = element::candidates(&f.src, "barrel")
            .into_iter()
            .find(|c| c.settings["size"] == "240x200")
            .unwrap();
        (f, o.text, wide)
    }

    /// The record's `fit_box` step changed by `change`.
    fn set_fit_box(f: &Folders, change: impl Fn(&mut [u32; 2], &mut FitBy)) {
        let mut r = element::read(&f.src, "barrel").unwrap();
        for s in &mut r.steps {
            if let Step::FitBox { size, by, .. } = s {
                change(size, by);
            }
        }
        element::write(&f.src, &r).unwrap();
    }

    const HINT: &str = "      its object is 16x8 and the theme's picture's is 16x24: `by = \"stretch\"` in the record's fit_box step (it has `by = \"box\"`, which keeps the object's proportions) fills the box by stretching the object 24/8 = 3.00 times in height\n";

    /// A candidate under the record's `[fit]` whose object is as wide as
    /// the theme's picture's and shorter has one line under it, in
    /// generate's report and in the list, that names the stretch form and
    /// the ratio it would stretch by. One that passes has none, nor one
    /// off in both directions, nor a record that stretches already.
    #[test]
    fn a_candidate_short_one_way_is_told_the_stretch_that_would_fill_the_box() {
        let d = tempfile::tempdir().unwrap();
        let (f, report, wide) = three(d.path());
        let line = format!(
            "  r{}  seedream5.5  3 credits  {}  picture kept  built art/barrel.png 32x32  fit art/barrel.png: box +0,+16 size +0,-16, iou 0.333  UNDER: iou 0.333 is under min_iou 0.800; its box moved or changed by 16 pixels, over max_box_shift 2\n{HINT}",
            wide.round,
            short(&wide.sha256)
        );
        let l = candidates(&f, "barrel", false, false).unwrap();
        for text in [&report, &l.text] {
            assert!(text.contains(&line), "{text}");
            assert_eq!(text.matches("stretching").count(), 1, "{text}");
        }
        let listed = l.json["candidates"].as_array().unwrap();
        let hints: Vec<&serde_json::Value> =
            listed.iter().filter(|c| !c["hint"].is_null()).collect();
        assert_eq!(hints.len(), 1, "{}", l.json);
        assert_eq!(hints[0]["sha256"], wide.sha256.as_str());
        assert_eq!(hints[0]["hint"], HINT.trim());
        // The rule itself: one direction short and the other equal.
        let r = element::read(&f.src, "barrel").unwrap();
        let fit = |dw: i32, dh: i32, under: bool| Fit {
            file: "art/barrel.png".into(),
            box_dx: 0,
            box_dy: -dh,
            box_dw: dw,
            box_dh: dh,
            iou: 0.5,
            under: if under {
                vec!["iou 0.500 is under min_iou 0.800".into()]
            } else {
                Vec::new()
            },
        };
        assert_eq!(
            stretch_hint(&r, &fit(0, -16, true), [16, 8]).as_deref(),
            Some(HINT.trim())
        );
        let narrow = stretch_hint(&r, &fit(-6, 0, true), [10, 24]).unwrap();
        assert!(
            narrow.contains("its object is 10x24 and the theme's picture's is 16x24")
                && narrow.ends_with("stretching the object 16/10 = 1.60 times in width"),
            "{narrow}"
        );
        // Both directions off, larger one way, or not under: no line.
        for (dw, dh, under, built) in [
            (-4, -18, true, [12, 6]),
            (-8, -12, true, [8, 12]),
            (0, 4, true, [16, 28]),
            (2, -16, true, [18, 8]),
            (0, 0, true, [16, 24]),
            (0, -16, false, [16, 8]),
        ] {
            assert_eq!(
                stretch_hint(&r, &fit(dw, dh, under), built),
                None,
                "{dw} {dh} {under}"
            );
        }
        // A record that stretches already, and one with no fit_box step.
        let mut stretched = r.clone();
        for s in &mut stretched.steps {
            if let Step::FitBox { by, .. } = s {
                *by = FitBy::Stretch;
            }
        }
        assert_eq!(stretch_hint(&stretched, &fit(0, -16, true), [16, 8]), None);
        let mut bare = r.clone();
        bare.steps.retain(|s| !matches!(s, Step::FitBox { .. }));
        assert_eq!(stretch_hint(&bare, &fit(0, -16, true), [16, 8]), None);
        // A step size off both ways from the theme's picture's box: every
        // candidate is under, and none is told to stretch.
        set_fit_box(&f, |size, _| *size = [12, 12]);
        let o = candidates(&f, "barrel", true, false).unwrap();
        assert!(
            o.text.contains("3 changed, 0 unchanged, 0 left\n"),
            "{}",
            o.text
        );
        assert_eq!(o.text.matches("UNDER").count(), 4, "{}", o.text);
        assert!(
            o.text.contains(
                "now built art/barrel.png 32x32  fit art/barrel.png: box +0,+6 size -4,-18, iou "
            ),
            "{}",
            o.text
        );
        assert_eq!(o.text.matches("stretch").count(), 0, "{}", o.text);
    }

    /// The record's `key` step with `inside` set to `on`.
    fn set_inside(f: &Folders, on: bool) {
        let mut r = element::read(&f.src, "barrel").unwrap();
        for s in &mut r.steps {
            if let Step::Key { inside, .. } = s {
                *inside = on;
            }
        }
        element::write(&f.src, &r).unwrap();
    }

    const LEFT: &str = "      64 backdrop pixels left inside the object: the key step's inside = true clears them\n";

    /// GitHub issue 119: a result whose object encloses backdrop (a 30
    /// by 30 hole in a 60 by 90 object, on a model's magenta that is off
    /// the sheet's key) built by a record whose key step has no `inside`
    /// keeps the hole solid, 8 by 8 of the built 16 by 24, and the
    /// candidate's line says how many pixels and what clears them, in
    /// generate's report and in the list, text and JSON. A result with no
    /// hole has no such line. With `inside = true` in the record a
    /// rebuild clears the hole, the fit is measured on what is left, and
    /// the line is gone. The record `new` writes has `inside = true`, and
    /// the same result built by it has no such line from the start.
    #[test]
    fn a_candidate_that_still_holds_backdrop_is_told_so_and_inside_clears_it() {
        let ground = [255, 30, 255, 255];
        let holed = || {
            let mut img = boxed(200, 200, ground, [20, 30, 60, 90], BROWN);
            for y in 60..90 {
                for x in 35..65 {
                    img.set(x, y, ground);
                }
            }
            img.png()
        };
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        set_inside(&f, false);
        let text = fs::read_to_string(element::record_path(&f.src, "barrel")).unwrap();
        assert!(!text.contains("inside"), "{text}");
        let (client, _said) = service(vec![holed(), result(200, 200, [20, 30, 60, 90], BROWN)]);
        let o = generate(&f, &ask(&run, 2, false), &paths(d.path()), Some(&client)).unwrap();
        let all = element::candidates(&f.src, "barrel");
        assert_eq!(all.len(), 2);
        let sha = element::sha_of(&holed());
        let with_hole = all.iter().find(|c| c.sha256 == sha).unwrap();
        let line = format!(
            "  r{}  seedream5.5  3 credits  {}  picture kept  built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000\n{LEFT}",
            with_hole.round,
            short(&sha)
        );
        let l = candidates(&f, "barrel", false, false).unwrap();
        for text in [&o.text, &l.text] {
            assert!(text.contains(&line), "{text}");
            assert_eq!(text.matches("backdrop").count(), 1, "{text}");
        }
        for json in [&o.json, &l.json] {
            let listed = json["candidates"].as_array().unwrap();
            assert_eq!(listed.len(), 2);
            for c in listed {
                if c["sha256"] == sha.as_str() {
                    assert_eq!(
                        c["backdrop_left"],
                        json!({"pixels": 64, "within": 48, "color": "f818f8", "says": LEFT.trim()})
                    );
                } else {
                    assert!(c["backdrop_left"].is_null(), "{c}");
                }
            }
        }
        // The built picture: the box whole and solid, the hole in it the
        // backdrop's colour.
        let built = element::built_dir(&f.src, "barrel", &sha).join("art/barrel.png");
        let before = Rgba::load(&built).unwrap();
        assert_eq!(solid_box(&before), [8, 8, 16, 24]);
        assert_eq!(before.get(8 + 4, 8 + 8), ground);
        assert_eq!(before.get(8 + 11, 8 + 15), ground);
        assert_eq!(before.get(8 + 3, 8 + 8), BROWN);
        // The record changed to clear inside: until a rebuild the built
        // picture is the old one, and the line says so in other words.
        set_inside(&f, true);
        let stale = candidates(&f, "barrel", false, false).unwrap();
        assert!(!stale.text.contains(LEFT), "{}", stale.text);
        assert!(
            stale.text.contains("      64 solid pixels are within 48 of the backdrop's colour f818f8 in what was built, though the key step has inside = true: `gp theme element candidates --rebuild` builds it again if the step was changed since; "),
            "{}",
            stale.text
        );
        // A rebuild: the hole clear, the fit measured without it, no line.
        let dry = candidates(&f, "barrel", true, false).unwrap();
        assert!(
            dry.text.contains(&format!(
                "  r{}  {}  was built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000\n      now built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 0.833\n",
                with_hole.round,
                short(&sha)
            )),
            "{}",
            dry.text
        );
        assert!(
            dry.text.contains("1 changed, 1 unchanged, 0 left\n"),
            "{}",
            dry.text
        );
        assert_eq!(dry.text.matches("backdrop").count(), 0, "{}", dry.text);
        for row in dry.json["candidates"].as_array().unwrap() {
            assert!(row["backdrop_left"].is_null(), "{row}");
        }
        assert_eq!(Rgba::load(&built).unwrap().pixels, before.pixels);
        candidates(&f, "barrel", true, true).unwrap();
        let after = Rgba::load(&built).unwrap();
        assert_eq!(solid_box(&after), [8, 8, 16, 24]);
        for y in 0..32u32 {
            for x in 0..32u32 {
                let hole = (12..20).contains(&x) && (16..24).contains(&y);
                let want = if hole { [0; 4] } else { before.get(x, y) };
                assert_eq!(after.get(x, y), want, "{x},{y}");
            }
        }
        let l = candidates(&f, "barrel", false, false).unwrap();
        assert_eq!(l.text.matches("backdrop").count(), 0, "{}", l.text);
        assert!(l.text.contains("iou 0.833"), "{}", l.text);
        // The record as `new` writes it clears the hole from the start.
        let d = tempfile::tempdir().unwrap();
        let (f, run) = made_up(d.path());
        let (client, _said) = service(vec![holed()]);
        let o = generate(&f, &ask(&run, 1, false), &paths(d.path()), Some(&client)).unwrap();
        assert_eq!(o.text.matches("backdrop").count(), 0, "{}", o.text);
        assert!(o.text.contains("iou 0.833"), "{}", o.text);
        assert!(o.json["candidates"][0]["backdrop_left"].is_null());
        assert_eq!(
            Rgba::load(&element::built_dir(&f.src, "barrel", &sha).join("art/barrel.png"))
                .unwrap()
                .pixels,
            after.pixels
        );
    }

    /// `candidates --rebuild` runs the record's steps as they are now on
    /// each kept picture again. With nothing changed it says so. With the
    /// fit_box step changed to stretch it lists the old fit against the
    /// new and writes nothing; with --write the wide candidate's built
    /// output and the outputs and fit of its line change and nothing else
    /// does: no other line, no other field, no kept picture, the record
    /// or the theme. A candidate whose picture is gone is left and named.
    #[test]
    fn a_rebuild_changes_the_built_outputs_and_the_fit_only_and_only_with_write() {
        let d = tempfile::tempdir().unwrap();
        let (f, _, wide) = three(d.path());
        let start = (snapshot(&f.src), snapshot(&f.theme));
        let o = candidates(&f, "barrel", true, false).unwrap();
        assert!(
            o.text.starts_with("barrel: 3 candidates built again from the kept picture by the record's steps as they are now (key, cut, fit_box, pad)\n"),
            "{}",
            o.text
        );
        assert!(
            o.text.ends_with("0 changed, 3 unchanged, 0 left\n"),
            "{}",
            o.text
        );
        // The wide one is still told of the stretch.
        assert!(o.text.contains(HINT), "{}", o.text);
        let o = candidates(&f, "barrel", true, true).unwrap();
        assert!(o.text.contains("written: 0 lines of "), "{}", o.text);
        assert_eq!((snapshot(&f.src), snapshot(&f.theme)), start);
        // --write is the rebuild's.
        let e = candidates(&f, "barrel", false, true).err().unwrap();
        assert!(e.to_string().contains("--write is --rebuild's"), "{e}");

        // The step changed: the record is the person's edit.
        set_fit_box(&f, |_, by| *by = FitBy::Stretch);
        let before = (snapshot(&f.src), snapshot(&f.theme));
        let lines_before = fs::read_to_string(element::candidates_path(&f.src, "barrel")).unwrap();
        let o = candidates(&f, "barrel", true, false).unwrap();
        let want = format!(
            "  r{}  {}  was built art/barrel.png 32x32  fit art/barrel.png: box +0,+16 size +0,-16, iou 0.333  UNDER: iou 0.333 is under min_iou 0.800; its box moved or changed by 16 pixels, over max_box_shift 2\n      now built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000\n",
            wide.round,
            short(&wide.sha256)
        );
        assert!(o.text.contains(&want), "{}", o.text);
        assert!(
            o.text
                .ends_with("1 changed, 2 unchanged, 0 left\nnothing was written: give --write\n"),
            "{}",
            o.text
        );
        assert_eq!(o.text.matches("  unchanged: built art/barrel.png 32x32  fit art/barrel.png: box +0,+0 size +0,+0, iou 1.000\n").count(), 2, "{}", o.text);
        assert!(!o.text.contains("stretching"), "{}", o.text);
        assert_eq!(o.json["written"], false);
        assert_eq!(o.json["changed"], 1);
        assert_eq!((snapshot(&f.src), snapshot(&f.theme)), before, "no --write");

        let o = candidates(&f, "barrel", true, true).unwrap();
        assert!(o.text.contains(&want), "{}", o.text);
        assert!(o.text.contains("\nwritten: 1 line of "), "{}", o.text);
        let after = (snapshot(&f.src), snapshot(&f.theme));
        assert_eq!(after.1, before.1, "the theme");
        let built = format!("elements/built/barrel/{}/art/barrel.png", wide.sha256);
        let differ: Vec<&String> = before
            .0
            .keys()
            .chain(after.0.keys())
            .filter(|k| before.0.get(*k) != after.0.get(*k))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(
            differ,
            [&"elements/barrel.candidates.jsonl".to_owned(), &built]
        );
        // The lines: the two others byte for byte, the wide one's
        // outputs and fit only.
        let lines_after = fs::read_to_string(element::candidates_path(&f.src, "barrel")).unwrap();
        let mut changed = 0;
        for (was, now) in lines_before.lines().zip(lines_after.lines()) {
            if was.contains(&wide.sha256) {
                changed += 1;
                assert_ne!(was, now);
            } else {
                assert_eq!(was, now);
            }
        }
        assert_eq!((changed, lines_after.lines().count()), (1, 3));
        let now = element::candidates(&f.src, "barrel")
            .into_iter()
            .find(|c| c.sha256 == wide.sha256)
            .unwrap();
        assert_eq!(
            Candidate {
                outputs: wide.outputs.clone(),
                fit: wide.fit.clone(),
                steps_sha: wide.steps_sha.clone(),
                ..now.clone()
            },
            wide,
            "every other field as it was"
        );
        // Stamped with the steps it was built with now (GitHub issue 244).
        assert_eq!(
            now.steps_sha,
            element::steps_sha(&element::read(&f.src, "barrel").unwrap())
        );
        let fit = now.fit.as_ref().unwrap();
        assert_eq!(
            (fit.box_dx, fit.box_dy, fit.box_dw, fit.box_dh),
            (0, 0, 0, 0)
        );
        assert!(
            (fit.iou - 1.0).abs() < 1e-9 && fit.under.is_empty(),
            "{fit:?}"
        );
        assert_ne!(now.outputs[0].sha256, wide.outputs[0].sha256);
        let png = fs::read(f.src.join(&built)).unwrap();
        assert_eq!(element::sha_of(&png), now.outputs[0].sha256);
        // The whole box, where it stood on the bottom row.
        assert_eq!(
            opaque_box(&Rgba::from_png(&png).unwrap()),
            Some([8, 8, 24, 32])
        );
        // Again: nothing left to change, and the list has no hint.
        let o = candidates(&f, "barrel", true, true).unwrap();
        assert!(
            o.text.contains("0 changed, 3 unchanged, 0 left\n"),
            "{}",
            o.text
        );
        assert_eq!(snapshot(&f.src), after.0);
        let l = candidates(&f, "barrel", false, false).unwrap();
        assert!(
            !l.text.contains("UNDER") && !l.text.contains("stretch"),
            "{}",
            l.text
        );

        // A candidate whose picture is not kept is left and named, with
        // its line and its built output as they were.
        set_fit_box(&f, |size, by| (*size, *by) = ([12, 12], FitBy::Box));
        fs::remove_file(element::kept_path(&f.src, &wide.sha256)).unwrap();
        let before = snapshot(&f.src);
        let o = candidates(&f, "barrel", true, true).unwrap();
        assert!(
            o.text.contains(&format!(
                "  r{}  {}  left as it is: PICTURE GONE: ",
                wide.round,
                short(&wide.sha256)
            )),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("2 changed, 0 unchanged, 1 left\n"),
            "{}",
            o.text
        );
        assert!(o.text.contains("\nwritten: 2 lines of "), "{}", o.text);
        let after = snapshot(&f.src);
        assert_eq!(after[&built], before[&built]);
        assert_ne!(
            after["elements/barrel.candidates.jsonl"],
            before["elements/barrel.candidates.jsonl"]
        );
        assert_eq!(
            element::candidates(&f.src, "barrel")
                .into_iter()
                .find(|c| c.sha256 == wide.sha256)
                .unwrap(),
            now
        );
    }

    /// A picture's rows, `#` for black and `.` for white, and nothing
    /// else in it.
    fn rows(img: &Rgba) -> Vec<String> {
        (0..img.height)
            .map(|y| {
                (0..img.width)
                    .map(|x| match img.get(x, y) {
                        [0, 0, 0, 255] => '#',
                        [255, 255, 255, 255] => '.',
                        p => panic!("{p:?} at {x},{y}"),
                    })
                    .collect()
            })
            .collect()
    }

    /// An item's silhouette is its picture's solid pixels (alpha 128 or
    /// more, whatever their colour) in black on white, as a pose's
    /// `@outline` is drawn, cut to their box, enlarged by a whole number
    /// with an eighth of the canvas clear on each side, and centred on a
    /// canvas of the call's size.
    #[test]
    fn an_items_outline_is_its_solid_pixels_in_black_on_white_enlarged_and_centred() {
        let mut img = Rgba::new(5, 4);
        img.set(1, 1, BROWN);
        img.set(2, 1, MAGENTA);
        img.set(3, 1, [120, 70, 30, 127]);
        img.set(1, 2, [120, 70, 30, 128]);
        img.set(3, 2, BROWN);
        // The object is 3 by 2: on 16 by 12 it is 4 times as large, at 2,2.
        let o = item_outline(&img, [16, 12]).unwrap();
        assert_eq!(
            rows(&o),
            [
                "................",
                "................",
                "..########......",
                "..########......",
                "..########......",
                "..########......",
                "..####....####..",
                "..####....####..",
                "..####....####..",
                "..####....####..",
                "................",
                "................",
            ]
        );
        // It is the pose's own drawing of the object, enlarged.
        let mut object = Rgba::new(3, 2);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (2, 1)] {
            object.set(x, y, [9, 9, 9, 255]);
        }
        let pose = enlarge(&outline_of(&object, false), 4);
        for y in 0..8 {
            for x in 0..12 {
                assert_eq!(o.get(2 + x, 2 + y), pose.get(x, y), "{x},{y}");
            }
        }
        // Where the picture is drawn, in what colours, does not matter.
        let mut moved = Rgba::new(9, 9);
        for (x, y) in [(5, 6), (6, 6), (5, 7), (7, 7)] {
            moved.set(x, y, [1, 2, 3, 200]);
        }
        assert_eq!(item_outline(&moved, [16, 12]).unwrap().pixels, o.pixels);
        // A canvas with no room for the margin takes the object as it is.
        assert_eq!(
            rows(&item_outline(&img, [4, 3]).unwrap()),
            ["##..", "#.#.", "...."]
        );
        let e = item_outline(&img, [2, 2]).unwrap_err();
        assert!(e.contains("its object is 3x2, larger than"), "{e}");
        let e = item_outline(&Rgba::new(4, 4), [16, 12]).unwrap_err();
        assert!(e.contains("no solid pixel"), "{e}");
    }

    /// [`made_up`]'s record with the reference `new --like --outline`
    /// writes: the silhouette as gp draws it now, its sha256 and the
    /// barrel's file's.
    fn outlined(f: &Folders) -> (Vec<u8>, String, String) {
        let s = skeleton(f, Some("art/barrel.png"), true).unwrap();
        let Source::Prompt(new) = s.source else {
            panic!("a prompt source")
        };
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(p) = &mut r.source else {
            panic!("a prompt source")
        };
        assert_eq!(p.ratio, "832:1248");
        p.references.extend(new.references);
        assert_eq!(element::problems(&r), Vec::<String>::new());
        element::write(&f.src, &r).unwrap();
        let file = f.theme.join("art/barrel.png");
        let png = item_outline(&Rgba::load(&file).unwrap(), [832, 1248])
            .unwrap()
            .png();
        let sha = element::sha_of(&png);
        (png, sha, element::sha_of(&fs::read(file).unwrap()))
    }

    /// `new --like FILE --outline` writes the skeleton with one reference
    /// more, `outline` from `outline:theme:FILE`, and is otherwise what
    /// it writes without; `--outline` with no `--like` is refused.
    #[test]
    fn new_with_outline_writes_the_reference_and_needs_like() {
        let d = tempfile::tempdir().unwrap();
        let (f, _) = made_up(d.path());
        let new = |like: Option<&str>, outline: bool| {
            crate::theme_element::run(
                &ElementCmd::New {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    id: "cask".into(),
                    kind: KindArg::Prompt,
                    out: Vec::new(),
                    like: like.map(str::to_owned),
                    outline,
                    shown_with: Vec::new(),
                    write: false,
                    src: Some(f.src.clone()),
                    theme_dir: Some(f.theme.clone()),
                },
                &paths(d.path()),
            )
        };
        let with = new(Some("art/barrel.png"), true).unwrap();
        let without = new(Some("art/barrel.png"), false).unwrap();
        let block = "[[source.reference]]\ntag = \"outline\"\nsha256 = \"unknown\"\nfrom = \"outline:theme:art/barrel.png\"\n\n";
        assert_eq!(with.text.matches(block).count(), 1, "{}", with.text);
        assert!(!without.text.contains("source.reference"));
        assert_eq!(with.text.replace(block, ""), without.text);
        for want in [
            "ratio = \"832:1248\"\n",
            "[[step]]\nop = \"fit_box\"\nas = \"boxed\"\nsize = [16, 24]\nby = \"box\"\nstand = \"bottom\"\n",
        ] {
            assert!(with.text.contains(want), "{want}\nin\n{}", with.text);
        }
        let e = new(None, true).err().unwrap().to_string();
        assert!(e.contains("--outline goes with --like FILE"), "{e}");
        assert!(!element::record_path(&f.src, "cask").exists());
    }

    /// The owner on 2026-12-02: every picture of a theme has a silhouette
    /// an item can be made from. A reference from `outline:theme:FILE`
    /// sends the silhouette gp draws of FILE: the dry run lists it with
    /// both hashes and writes it to the run folder, with no call;
    /// generate sends those bytes under the tag, records both hashes and
    /// keeps the picture by its hash; the prompt holds gp's sentence, or
    /// the theme's text for the tag, or the record's own; approve writes
    /// both hashes into the record and check says recipe; and a FILE
    /// changed since is named by the dry run.
    #[test]
    fn an_outline_reference_sends_the_files_silhouette_and_the_recipe_names_both_hashes() {
        use base64::Engine as _;
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let (png, sha, file_sha) = outlined(&f);
        let ours = layers::item_outline_text("outline");
        let at = run.join("elements/barrel/outline-outline.png");
        let (client, said, bodies) = service_heard(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);

        // The dry run.
        let before = (snapshot(&f.src), snapshot(&f.theme));
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let line = format!(
            "  @outline  outline:theme:art/barrel.png  sha256 {}  the silhouette gp drew of theme:art/barrel.png (sha256 {}), 832x1248: {}\n",
            short(&sha),
            short(&file_sha),
            at.display()
        );
        for want in [
            "prompt (5 parts, ",
            &format!("  [ref:style] {STYLE}\n  [gp:outline] {ours}\n  [element] {WORDS}\n"),
            "references:\n  @style  theme:art/wall.png  sha256 ",
            &line,
            "dry run: no call made\n",
        ] {
            assert!(o.text.contains(want), "{want}\nin\n{}", o.text);
        }
        assert!(!o.text.contains("original game's own art"), "{}", o.text);
        let with_ours = format!("{LOOK}\n{SETTING}\n{STYLE}\n{ours}\n{WORDS}");
        assert_eq!(o.json["prompt"], with_ours);
        assert_eq!(
            o.json["outlines"],
            json!([{
                "tag": "outline", "from": "outline:theme:art/barrel.png",
                "of": "theme:art/barrel.png", "source_sha256": file_sha, "sha256": sha,
                "size": [832, 1248], "picture": at, "of_the_original": null,
                "kept_in": "elements/kept",
            }])
        );
        assert_eq!(o.json["calls"][0]["references"][1]["tag"], "outline");
        // The picture is in the run folder to look at: the barrel's 16 by
        // 24 box 39 times as large, centred.
        assert_eq!(fs::read(&at).unwrap(), png);
        let pic = Rgba::load(&at).unwrap();
        assert_eq!((pic.width, pic.height), (832, 1248));
        for (x, y, black) in [
            // The box's edges are where they were, and its corners are
            // rounded: at 39 times the stairs are taken off.
            (104, 624, true),
            (103, 624, false),
            (416, 156, true),
            (416, 155, false),
            (727, 624, true),
            (728, 624, false),
            (416, 1091, true),
            (416, 1092, false),
            (104, 156, false),
            (727, 1091, false),
        ] {
            assert_eq!(pic.get(x, y) == [0, 0, 0, 255], black, "{x},{y}");
        }
        assert_eq!(said.try_iter().count(), 0, "nothing reached the service");
        assert_eq!((snapshot(&f.src), snapshot(&f.theme)), before);
        assert!(!run.join("ledger.jsonl").exists());

        // The paid run sends the silhouette's bytes as @outline.
        let o = generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(posts(&said), 1);
        let body: serde_json::Value =
            serde_json::from_str(&bodies.try_iter().next().unwrap()).unwrap();
        // This model takes its references by their place, so the call's
        // words name the second where the prompt names @outline.
        let words = body["promptText"].as_str().unwrap();
        assert!(
            words.contains("\nreference image 2 is the exact silhouette of the object, "),
            "{words}"
        );
        let refs = body["referenceImages"].as_array().unwrap();
        assert_eq!(refs.len(), 2);
        let uri = refs[1]["uri"].as_str().unwrap();
        let got = base64::engine::general_purpose::STANDARD
            .decode(uri.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert_eq!(got, png, "the bytes sent are the silhouette's");
        let cand = element::candidates(&f.src, "barrel").remove(0);
        assert_eq!(cand.prompt, with_ours);
        assert_eq!(cand.references.len(), 2);
        assert_eq!(cand.references[0].source_sha256, "");
        assert_eq!(
            cand.references[1],
            element::Reference {
                tag: "outline".into(),
                sha256: sha.clone(),
                from: "outline:theme:art/barrel.png".into(),
                source_sha256: file_sha.clone(),
            }
        );
        let jsonl = fs::read_to_string(element::candidates_path(&f.src, "barrel")).unwrap();
        assert_eq!(jsonl.matches("source_sha256").count(), 1, "{jsonl}");
        // Kept by its hash beside the result, so the recipe names bytes
        // that are there.
        assert_eq!(fs::read(element::kept_path(&f.src, &sha)).unwrap(), png);
        assert!(
            !o.text.contains("is not kept in elements/kept"),
            "{}",
            o.text
        );

        // Approved: the record's reference has both hashes, reads back
        // the same bytes, and check says recipe.
        approve(&f, "barrel", None, true).unwrap();
        let text = fs::read_to_string(element::record_path(&f.src, "barrel")).unwrap();
        let block = format!(
            "[[source.reference]]\ntag = \"outline\"\nsha256 = \"{sha}\"\nfrom = \"outline:theme:art/barrel.png\"\nsource_sha256 = \"{file_sha}\"\n"
        );
        assert!(text.contains(&block), "{text}");
        assert_eq!(text.matches("source_sha256").count(), 1, "{text}");
        let r = element::read(&f.src, "barrel").unwrap();
        assert_eq!(element::to_text(&r).unwrap(), text);
        assert_eq!(element::problems(&r), Vec::<String>::new());
        let mut bad = r.clone();
        let Source::Prompt(s) = &mut bad.source else {
            panic!("a prompt source")
        };
        assert_eq!(s.references, cand.references);
        s.references[1].source_sha256 = "abc".into();
        assert!(
            element::problems(&bad)
                .join("\n")
                .contains("source.reference 2's source_sha256 is not a sha256"),
            "{:?}",
            element::problems(&bad)
        );
        let c = crate::theme_element::run(
            &ElementCmd::Check {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                only: Some("barrel".into()),
                strict: true,
                records: false,
                no_build: false,
                run_scripts: false,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &p,
        )
        .unwrap();
        assert_eq!(c.exit, 0, "{}", c.text);
        assert_eq!(c.json["counts"]["recipe"], 1, "{}", c.text);

        // The approval wrote the theme's file, the one the silhouette is
        // drawn from: other bytes, the same shape. The dry run says so.
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        let now = element::sha_of(&fs::read(f.theme.join("art/barrel.png")).unwrap());
        assert_ne!(now, file_sha);
        let want = format!(
            "(sha256 {}), 832x1248: {}  (the record has the file {}: the file changed since, and its silhouette is the same)\n",
            short(&now),
            at.display(),
            short(&file_sha)
        );
        assert!(o.text.contains(&want), "{want}\nin\n{}", o.text);
        // A file of another shape is named with its silhouette.
        fs::write(
            f.theme.join("art/barrel.png"),
            boxed(32, 32, [0; 4], [8, 8, 8, 24], [90, 90, 90, 255]).png(),
        )
        .unwrap();
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        let want = format!(
            "  (the record has the silhouette {} of the file {}: the file changed since, and its silhouette with it)\n",
            short(&sha),
            short(&file_sha)
        );
        assert!(o.text.contains(&want), "{want}\nin\n{}", o.text);
        assert_ne!(
            fs::read(&at).unwrap(),
            png,
            "drawn again from the file as it is"
        );
        // What the record names is still there.
        assert_eq!(fs::read(element::kept_path(&f.src, &sha)).unwrap(), png);

        // The theme's text for the tag stands in place of gp's sentence,
        // and words in it for a picture an item does not send are named.
        layers::save(
            &run,
            "ref:outline",
            "Fill @outline as @orig is filled.",
            "person",
        )
        .unwrap();
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        let want = "  [ref:outline] Fill @outline as @orig is filled.\n    (these are the theme's words for @outline, and they name @orig, which this call does not send: the item's own words for it go under [source.own] as `ref.outline`)\n";
        assert!(o.text.contains(want), "{want}\nin\n{}", o.text);
        assert!(!o.text.contains(&ours), "{}", o.text);
        // The record's own words stand in place of both.
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        s.own.insert(
            "ref.outline".into(),
            "@outline is the barrel's shape.".into(),
        );
        element::write(&f.src, &r).unwrap();
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert!(
            o.text
                .contains("  [ref.outline] @outline is the barrel's shape.\n  [element] "),
            "{}",
            o.text
        );
        assert!(
            !o.text.contains(&ours) && !o.text.contains("as @orig is filled"),
            "{}",
            o.text
        );
        assert_eq!(posts(&said), 0, "no dry run made a call");
    }

    /// A pose's `@outline` is cut from the original's frame, sent, named
    /// by its hash and never put in a repo
    /// (`gp_mcp::pose::SentRef::of_the_original`). An item's is held to
    /// the same: a file a pose's run marks as the original game's own art
    /// is still refused as a plain reference, its silhouette is sent, and
    /// that silhouette is kept in the run folder alone, with a line in
    /// the dry run that says so.
    #[test]
    fn the_silhouette_of_the_originals_own_art_is_sent_and_never_kept_in_the_source_folder() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let (png, sha, file_sha) = outlined(&f);
        // A pose's call sent the barrel's bytes as its original's frame.
        fs::create_dir_all(f.src.join("pose-run/poses")).unwrap();
        fs::write(
            f.src.join("pose-run/poses/R01.candidates.jsonl"),
            format!(
                "{}\n",
                json!({
                    "sha256": "a".repeat(64), "round": 1, "model": "seedream5.5", "credits": 2,
                    "references": [{"tag": "orig", "sha256": file_sha, "from": "orig"}],
                })
            ),
        )
        .unwrap();
        // The same file as a plain reference too.
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        s.references.push(element::Reference {
            tag: "shape".into(),
            sha256: UNKNOWN.into(),
            from: "theme:art/barrel.png".into(),
            source_sha256: String::new(),
        });
        element::write(&f.src, &r).unwrap();
        let (client, said) = service(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        let why = "pose R01 sent these bytes as @orig (the original's frame)";
        for want in [
            format!(
                "won't send @shape (theme:art/barrel.png): it is the original game's own art ({why}), and such a picture is named by its hash only"
            ),
            format!(
                "  @outline  outline:theme:art/barrel.png  sha256 {}  ",
                short(&sha)
            ),
            format!(
                "    theme:art/barrel.png is the original game's own art ({why}): its silhouette is sent, as a pose's @outline is, and is kept in the run folder alone, named by its hash and never written to elements/kept\n"
            ),
        ] {
            assert!(o.text.contains(&want), "{want}\nin\n{}", o.text);
        }
        assert!(!o.text.contains("  @shape  "), "{}", o.text);
        assert_eq!(o.json["outlines"][0]["kept_in"], "run");
        assert_eq!(o.json["outlines"][0]["of_the_original"], why);
        // With the plain reference gone, the call goes.
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        s.references.pop();
        element::write(&f.src, &r).unwrap();
        let o = generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(posts(&said), 1);
        let cand = element::candidates(&f.src, "barrel").remove(0);
        assert_eq!(
            (
                cand.references[1].sha256.as_str(),
                cand.references[1].source_sha256.as_str()
            ),
            (sha.as_str(), file_sha.as_str()),
            "named by its hash"
        );
        // The result is kept; the silhouette is in no file of the source
        // folder or the theme, and is in the run folder.
        assert!(element::kept_path(&f.src, &cand.sha256).is_file());
        assert!(!element::kept_path(&f.src, &sha).exists());
        for dir in [&f.src, &f.theme] {
            assert!(!snapshot(dir).values().any(|h| *h == sha));
        }
        let at = run.join("elements/barrel/outline-outline.png");
        assert_eq!(fs::read(&at).unwrap(), png);
        let want = format!(
            "@outline's silhouette {} is not kept in elements/kept: it is cut from the original game's own art, and stays at {}\n",
            short(&sha),
            at.display()
        );
        assert!(o.text.contains(&want), "{want}\nin\n{}", o.text);
    }

    /// The made-up theme's barrel as a room piece, 32 by 16 of the
    /// screen's pixels where a room rule places it, its record sending
    /// the game's own picture of it as `@orig` and that picture's
    /// silhouette as `@outline`.
    fn with_orig_references(f: &Folders) {
        let art = crate::theme_element_original::tests::ART
            .replace("pieces/barrel.png", "art/barrel.png");
        fs::write(f.theme.join("art.txt"), art).unwrap();
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        for (tag, from) in [
            (ORIG_TAG, "orig:art/barrel.png"),
            (OUTLINE_TAG, "outline:orig:art/barrel.png"),
        ] {
            s.references.push(element::Reference {
                tag: tag.into(),
                sha256: UNKNOWN.into(),
                from: from.into(),
                source_sha256: String::new(),
            });
        }
        assert_eq!(element::problems(&r), Vec::<String>::new());
        element::write(&f.src, &r).unwrap();
    }

    /// A reference from `orig:FILE` sends the game's own picture of a
    /// room piece as a pose's `@orig` is sent, and one from
    /// `outline:orig:FILE` its silhouette. Both are kept in the run
    /// folder alone and named by hash: no file of the source folder or
    /// the theme holds them, through a paid call and an approval. With
    /// no original the dry run says why and nothing is sent.
    #[test]
    fn an_orig_reference_sends_the_games_own_picture_and_its_silhouette_from_the_run_folder_alone()
    {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        with_orig_references(&f);
        let (client, said) = service(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
        // No original in the run folder, and no such game to lift: the
        // dry run names each reference with why, and exits 1.
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        for tag in [
            "@orig (orig:art/barrel.png)",
            "@outline (outline:orig:art/barrel.png)",
        ] {
            let want = format!(
                "{tag}: gp has no original of art/barrel.png: the game's screens can't be read from a lift of mosshop: "
            );
            assert!(o.text.contains(&want), "{want}\nin\n{}", o.text);
        }
        let none = generate(&f, &ask(&run, 1, false), &p, Some(&client));
        assert!(none.is_err());
        assert_eq!(posts(&said), 0);

        // The original as a lift of a made-up screen gives it, kept in
        // the run folder.
        let asked = std::cell::Cell::new(0);
        let kept = original::find(
            &run,
            &f.theme,
            "art/barrel.png",
            &mut crate::theme_element_original::tests::game(
                crate::theme_element_original::tests::screen(false),
                &asked,
            ),
        )
        .unwrap();
        let cut_sha = kept.made.sha256.clone();
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let sent_at = run.join("elements/barrel/orig-orig.png");
        let sent = fs::read(&sent_at).unwrap();
        let sent_sha = element::sha_of(&sent);
        // 32 by 16 of the game's pixels, eight times as large: 256 wide.
        let big = Rgba::from_png(&sent).unwrap();
        assert_eq!([big.width, big.height], [256, 128]);
        let small = Rgba::load(&kept.file).unwrap();
        assert_eq!(big.get(8 * 9 + 3, 8 * 2 + 5), small.get(9, 2));
        let outline_at = run.join("elements/barrel/outline-outline.png");
        let outline_sha = element::sha_of(&fs::read(&outline_at).unwrap());
        for want in [
            format!(
                "  @orig  orig:art/barrel.png  sha256 {}  the game's own picture of art/barrel.png (sha256 {}), 8 times its 32x16: {}\n    32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel: it is sent as a pose's @orig is, and is kept in the run folder alone, named by its hash and never written to elements/kept or the theme\n",
                short(&sent_sha),
                short(&cut_sha),
                sent_at.display()
            ),
            format!(
                "  @outline  outline:orig:art/barrel.png  sha256 {}  the silhouette gp drew of orig:art/barrel.png (sha256 {}), 832x1248: {}\n",
                short(&outline_sha),
                short(&cut_sha),
                outline_at.display()
            ),
            "    orig:art/barrel.png is the original game's own art (gp cut it from the game: 32 by 16 pixels of room at 16,16".to_owned(),
            // The theme keeps no text for @orig, and the dry run says so;
            // the outline has gp's own sentence.
            "  (@orig is sent with no words about it: the theme keeps no text for that tag here, and the record's own go under [source.own] as `ref.orig`)\n".to_owned(),
            format!("  [gp:outline] {}\n", layers::item_outline_text("outline")),
        ] {
            assert!(o.text.contains(&want), "{want}\nin\n{}", o.text);
        }
        assert_eq!(
            o.json["originals"],
            json!([{
                "tag": "orig", "from": "orig:art/barrel.png", "of": "art/barrel.png",
                "source_sha256": cut_sha, "sha256": sent_sha, "size": [32, 16], "scale": 8,
                "picture": sent_at, "kept_in": "run",
                "cut": "32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel",
            }])
        );
        assert_eq!(o.json["outlines"][0]["kept_in"], "run");
        assert_eq!(o.json["outlines"][0]["source_sha256"], json!(cut_sha));
        // The silhouette is the barrel's, not its whole box: the wall's
        // corner of the cut is white, the wood black.
        let sil = Rgba::load(&outline_at).unwrap();
        assert_eq!([sil.width, sil.height], [832, 1248]);
        assert_eq!(sil.get(416, 624), [0, 0, 0, 255]);
        assert_eq!(sil.get(2, 2), [255, 255, 255, 255]);

        // With the theme's own words for @orig, the prompt has them, as
        // a pose's has.
        layers::save(&run, "ref:orig", "Redraw the thing in @orig.", "person").unwrap();
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert!(
            o.text.contains("  [ref:orig] Redraw the thing in @orig.\n")
                && !o.text.contains("is sent with no words about it"),
            "{}",
            o.text
        );

        // A paid call sends both; the candidate and then the approved
        // record name them by hash, and no copy leaves the run folder.
        let o = generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(posts(&said), 1);
        let cand = element::candidates(&f.src, "barrel").remove(0);
        let named: Vec<(&str, &str, &str, &str)> = cand
            .references
            .iter()
            .map(|x| {
                (
                    x.tag.as_str(),
                    x.from.as_str(),
                    x.sha256.as_str(),
                    x.source_sha256.as_str(),
                )
            })
            .collect();
        assert_eq!(
            named[1..],
            [
                ("orig", "orig:art/barrel.png", sent_sha.as_str(), ""),
                (
                    "outline",
                    "outline:orig:art/barrel.png",
                    outline_sha.as_str(),
                    cut_sha.as_str()
                ),
            ]
        );
        approve(&f, "barrel", None, true).unwrap();
        let text = fs::read_to_string(element::record_path(&f.src, "barrel")).unwrap();
        for want in [
            format!(
                "[[source.reference]]\ntag = \"orig\"\nsha256 = \"{sent_sha}\"\nfrom = \"orig:art/barrel.png\"\n"
            ),
            format!(
                "[[source.reference]]\ntag = \"outline\"\nsha256 = \"{outline_sha}\"\nfrom = \"outline:orig:art/barrel.png\"\nsource_sha256 = \"{cut_sha}\"\n"
            ),
        ] {
            assert!(text.contains(&want), "{want}\nin\n{text}");
        }
        for dir in [&f.src, &f.theme] {
            for (file, h) in snapshot(dir) {
                assert!(
                    ![&cut_sha, &sent_sha, &outline_sha].contains(&&h),
                    "{file} holds a picture of the original"
                );
            }
        }
        assert!(kept.file.starts_with(&run));
    }

    /// Words that name a reference the call does not send are refused by
    /// the dry run and by a paid run, with nothing sent: the sentence
    /// left behind when its reference was taken off.
    #[test]
    fn a_prompt_that_names_a_reference_the_call_does_not_send_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let (client, said) = service(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
        let mut r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        s.own.insert(
            layers::ELEMENT.into(),
            format!("{WORDS} Its hoops as @style and @plate have them."),
        );
        element::write(&f.src, &r).unwrap();
        // @style is sent: only @plate is named and not sent.
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        assert_eq!(o.json["dangling"], json!(["plate"]));
        assert!(
            o.json["problems"].as_array().unwrap().contains(&json!(
                "its prompt names @plate and the call does not send it: take its sentence out of the record's words, or send it"
            )),
            "{}",
            o.json["problems"]
        );
        // With @style's reference taken off, both.
        let Source::Prompt(s) = &mut r.source else {
            panic!("a prompt source")
        };
        s.references.clear();
        element::write(&f.src, &r).unwrap();
        let o = generate(&f, &ask(&run, 1, true), &p, Some(&client)).unwrap();
        assert_eq!(o.json["dangling"], json!(["style", "plate"]));
        assert!(
            o.text.contains(
                "its prompt names @style, @plate and the call does not send them: take their sentences out of the record's words, or send them"
            ),
            "{}",
            o.text
        );
        assert!(generate(&f, &ask(&run, 1, false), &p, Some(&client)).is_err());
        assert_eq!(posts(&said), 0);
    }

    /// GitHub issue 276: an uploaded candidate is approved with no empty
    /// field in the record's recipe: the call, model and prompt no call
    /// made say unknown. An edited one keeps the call of the candidate it
    /// was edited from.
    #[test]
    fn approving_an_uploaded_or_edited_candidate_writes_no_empty_call() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let up = result(200, 200, [10, 10, 50, 50], BROWN);
        add_by_hand(&f, "barrel", &up, "uploaded", "", "up.png", true).unwrap();
        let o = approve(&f, "barrel", None, true).unwrap();
        assert!(
            o.text
                .contains("uploaded with no call: the record's call, model and prompt say unknown"),
            "{}",
            o.text
        );
        let r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(kept) = &r.source else {
            panic!("a prompt record")
        };
        assert_eq!(
            (
                kept.call.as_str(),
                kept.model.as_str(),
                kept.prompt.as_str()
            ),
            (UNKNOWN, UNKNOWN, UNKNOWN)
        );
        assert_eq!(kept.result, element::sha_of(&up));
        assert!(
            element::problems(&r).is_empty(),
            "{:?}",
            element::problems(&r)
        );
        assert_eq!(kept.own[layers::ELEMENT], WORDS);

        // A call's candidate, then the same edited by hand.
        let (client, _said) = service(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
        let mut a = ask(&run, 1, false);
        let models = ["seedream5.5".to_owned()];
        a.models = &models;
        generate(&f, &a, &p, Some(&client)).unwrap();
        let first = element::candidates(&f.src, "barrel")
            .into_iter()
            .find(|c| !c.call.is_empty())
            .unwrap();
        let ed = result(200, 200, [24, 30, 60, 90], BROWN);
        add_by_hand(
            &f,
            "barrel",
            &ed,
            "edited",
            &first.sha256,
            "pixelorama",
            true,
        )
        .unwrap();
        let o = approve(&f, "barrel", None, true).unwrap();
        assert!(
            o.text.contains(&format!(
                "edited from candidate r{} {}: the record keeps that candidate's call",
                first.round,
                short(&first.sha256)
            )),
            "{}",
            o.text
        );
        let r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(kept) = &r.source else {
            panic!("a prompt record")
        };
        assert_eq!(kept.call, first.call);
        assert_eq!(
            (kept.model.as_str(), kept.prompt.as_str()),
            ("seedream5.5", first.prompt.as_str())
        );
        assert_eq!(kept.layers, first.layers);
        assert_eq!(kept.result, element::sha_of(&ed));
        assert!(element::problems(&r).is_empty());
        // The record says the hand step after that call (GitHub issue
        // 298): edited, from the call's picture to this one.
        assert_eq!(r.hand.len(), 1);
        assert_eq!(r.hand[0].step, gp_theme_records::picture::HandStep::Edited);
        assert_eq!(r.hand[0].sha256, element::sha_of(&ed));
        assert_eq!(r.hand[0].from, first.sha256);
        // A call's own candidate approved after it has none.
        approve(&f, "barrel", Some(&first.sha256), true).unwrap();
        assert!(element::read(&f.src, "barrel").unwrap().hand.is_empty());
    }

    /// GitHub issue 276: what survives means here. APPROVE builds the
    /// outputs by the record's steps (their crop to the output's box
    /// among them) and then the candidate's nudge, so the approved picture
    /// is the cropped one moved and scaled by it, and the record keeps the
    /// nudge, so a build from the record makes the same pixels again.
    #[test]
    fn a_nudge_set_before_approve_is_on_the_approved_picture_after_the_crop() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (f, run) = made_up(d.path());
        let (client, _said) = service(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
        generate(&f, &ask(&run, 1, false), &p, Some(&client)).unwrap();
        let c = element::candidates(&f.src, "barrel").remove(0);
        let plain = Rgba::from_png(
            &fs::read(element::built_dir(&f.src, "barrel", &c.sha256).join("art/barrel.png"))
                .unwrap(),
        )
        .unwrap();
        let n = element::Nudge {
            by: [2, -1],
            scale: 100,
        };
        nudge(&f, "barrel", "r1", n, true).unwrap();
        approve(&f, "barrel", None, true).unwrap();
        let approved = Rgba::load(&f.theme.join("art/barrel.png")).unwrap();
        assert_eq!(approved, theme_ops::nudge(&plain, n.by, n.scale));
        assert_ne!(approved, plain);
        let r = element::read(&f.src, "barrel").unwrap();
        let Source::Prompt(kept) = &r.source else {
            panic!("a prompt record")
        };
        assert_eq!(kept.nudge, Some(n));
        // Built again from the record: the same pixels.
        let built = crate::theme_element::build_record(&f, &r, false);
        let crate::theme_element::Build::Built(b) = built else {
            panic!("built")
        };
        assert_eq!(b.pictures.get(&r.outputs[0].from), Some(&approved));
    }
}
