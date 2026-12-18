//! `gp theme pose edit`: change one region of a pose's picture and leave
//! the rest as it is (GitHub issue 265).
//!
//! A flaw in one place of a picture was mended by making the whole picture
//! again, and every remake moved everything else. Here the person names a
//! region of a candidate (boxes in the picture's pixels, or a mask file),
//! says in a sentence what the region should show, and a model that takes
//! a mask draws only there.
//!
//! 1. The source is one candidate of the pose: the one `--from` names, else
//!    its picked picture, else its newest.
//! 2. The mask is the boxes (or the file), less the ground the game draws
//!    through (the flat backdrop and any hole of it inside the figure),
//!    unless `--no-keep-ground`: a model that paints over a hole would
//!    cover what the game draws there.
//! 3. One call sends the source, the mask and the words, and asks for
//!    `--count` results.
//! 4. Each result is pasted back through the mask by gp: a pixel outside
//!    the mask is the source's, whatever the model returned. Only one
//!    provider documents that it keeps those pixels, and the model tried
//!    first changed up to 6.8% of them (issue 265's trial).
//! 5. Each pasted picture is a new candidate of the pose, with what made
//!    it in its line: the candidate it is an edit of, the mask by hash
//!    (kept as `kept/SHA.png`), the boxes, the model and the task. It
//!    waits on the pending page like any other round, and nothing is
//!    approved.
//!
//! `--result FILE` takes a picture a call already made (with `--task` and
//! `--credits`) through steps 4 and 5 with no call.

use std::collections::BTreeMap;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_generate::{Entry, Ledger};
use crate::theme_runway::{self as rw, Client};

/// The models that take a mask through the API gp calls: the rows of
/// [`crate::theme_models::MODELS`] with a mask, which a test holds this
/// list to (a command's choices are fixed when it is built).
pub(crate) const MODELS: [&str; 2] = ["ideogram_4_6", "ideogram_4_5"];

/// How far the ground kept out of a mask is grown, in pixels, so the soft
/// edge between the figure and the ground stays the source's.
const GROUND_GROW: u32 = 3;

/// What the command was asked.
#[derive(Debug, Clone)]
pub(crate) struct Edit<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub cell: &'a str,
    /// The start of the sha256 of the candidate to edit.
    pub from: Option<&'a str>,
    /// Each `X,Y,W,H` in the candidate picture's pixels.
    pub boxes: &'a [String],
    /// A mask file the size of the picture: white may change, black stays.
    pub mask: Option<&'a Path>,
    pub keep_ground: bool,
    pub words: &'a str,
    pub model: &'a str,
    pub quality: &'a str,
    pub count: u32,
    /// Colours the changed region is held to after the call: `RRGGBB`
    /// colours, or `source` or `source:N` for the commonest N colours of
    /// the picture edited (64 when N is left out).
    pub palette: Option<&'a str>,
    /// The owner said to make an approved pose again.
    pub redo: bool,
    /// Snap the region to the theme's palette and pixel grid after the
    /// call (GitHub issue 181); false is `--no-snap`.
    pub snap: bool,
    /// A picture a call already made, taken in with no call.
    pub result: Option<&'a Path>,
    pub task: Option<&'a str>,
    pub credits: Option<u32>,
    /// Where to write the source with the region tinted.
    pub preview: Option<&'a Path>,
    pub run: Option<&'a PathBuf>,
    pub api: &'a str,
    pub poll_ms: u64,
}

/// A box `X,Y,W,H`.
pub(crate) fn box_of(text: &str) -> Result<[u32; 4]> {
    let n: Vec<u32> = text
        .split(',')
        .map(|p| p.trim().parse::<u32>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("--box {text}: four whole numbers X,Y,W,H"))?;
    match n[..] {
        [x, y, w, h] if w > 0 && h > 0 => Ok([x, y, w, h]),
        _ => bail!("--box {text}: four whole numbers X,Y,W,H, the width and height above 0"),
    }
}

/// The pixels of `src` that are its ground: what `gp theme fit` keys out
/// (flat magenta, or the ground the pose's character keeps), grown by
/// [`GROUND_GROW`].
fn ground_of(src: &Rgba, ground: [u8; 3]) -> Vec<bool> {
    let keyed = if ground == [255, 0, 255] {
        crate::theme_fit::clear_background(src)
    } else {
        crate::theme_fit::clear_ground(src, Some(ground), &[]).img
    };
    let (w, h) = (src.width as i64, src.height as i64);
    let clear: Vec<bool> = keyed.pixels.iter().map(|p| p[3] < 128).collect();
    let mut out = clear.clone();
    let g = i64::from(GROUND_GROW);
    for y in 0..h {
        for x in 0..w {
            if !clear[(y * w + x) as usize] {
                continue;
            }
            for dy in -g..=g {
                for dx in -g..=g {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < w && ny < h {
                        out[(ny * w + nx) as usize] = true;
                    }
                }
            }
        }
    }
    out
}

/// The mask of an edit, true where the model may draw: the boxes, less
/// the source's ground when `keep_ground`.
pub(crate) fn mask_of(
    src: &Rgba,
    boxes: &[[u32; 4]],
    ground: [u8; 3],
    keep_ground: bool,
) -> Vec<bool> {
    let mut m = vec![false; (src.width * src.height) as usize];
    for [x, y, w, h] in boxes {
        for py in *y..(y + h).min(src.height) {
            for px in *x..(x + w).min(src.width) {
                m[(py * src.width + px) as usize] = true;
            }
        }
    }
    if keep_ground {
        for (k, g) in ground_of(src, ground).into_iter().enumerate() {
            if g {
                m[k] = false;
            }
        }
    }
    m
}

/// A mask file's pixels: white (or any light pixel) may change.
fn mask_from(img: &Rgba) -> Vec<bool> {
    img.pixels
        .iter()
        .map(|p| p[3] >= 128 && u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) > 382)
        .collect()
}

/// The mask as gp keeps it: white may change, black stays.
pub(crate) fn mask_picture(mask: &[bool], width: u32, height: u32) -> Rgba {
    let mut img = Rgba::new(width, height);
    for (k, on) in mask.iter().enumerate() {
        let v = if *on { 255 } else { 0 };
        img.pixels[k] = [v, v, v, 255];
    }
    img
}

/// The mask as the model wants it. Ideogram edits black and keeps white,
/// the reverse of gp's file and of every other provider read for issue
/// 265, so it is flipped here and nowhere else.
fn mask_for(model: &str, mask: &[bool], width: u32, height: u32) -> Rgba {
    let flip = crate::theme_models::of(model)
        .is_some_and(|m| m.mask == crate::theme_models::Mask::BlackEdited);
    let sent: Vec<bool> = mask.iter().map(|on| *on != flip).collect();
    mask_picture(&sent, width, height)
}

/// `result` inside the mask and `src` outside it, and how many pixels the
/// model had changed outside (by more than 8 on a channel).
pub(crate) fn paste_back(src: &Rgba, result: &Rgba, mask: &[bool]) -> Result<(Rgba, usize)> {
    if (result.width, result.height) != (src.width, src.height) {
        bail!(
            "the result is {} by {} and the picture edited is {} by {}: an edit keeps the size",
            result.width,
            result.height,
            src.width,
            src.height
        );
    }
    let mut out = src.clone();
    let mut changed = 0;
    for (k, on) in mask.iter().enumerate() {
        let (a, b) = (src.pixels[k], result.pixels[k]);
        if *on {
            out.pixels[k] = [b[0], b[1], b[2], a[3].max(b[3])];
        } else if (0..3).any(|c| a[c].abs_diff(b[c]) > 8) {
            changed += 1;
        }
    }
    Ok((out, changed))
}

/// The source with the mask tinted yellow, for a person to check the
/// region before a call is paid for.
fn preview_of(src: &Rgba, mask: &[bool]) -> Rgba {
    let mut out = src.clone();
    for (k, on) in mask.iter().enumerate() {
        if *on {
            let p = out.pixels[k];
            out.pixels[k] = [
                ((u16::from(p[0]) + 255) / 2) as u8,
                ((u16::from(p[1]) + 255) / 2) as u8,
                p[2] / 2,
                255,
            ];
        }
    }
    out
}

/// What an edit costs in credits for one result (Runway's pricing for an
/// Ideogram edit with a reference: medium 6 at 2K and 20 above, high 22
/// and 60; a source above 2048 by 2048 is billed at the higher size).
pub(crate) fn credits(model: &str, quality: &str, width: u32, height: u32) -> Result<u32> {
    if !MODELS.contains(&model) {
        bail!(
            "{model} takes no mask through the API gp calls: use {}",
            MODELS.join(" or ")
        );
    }
    let big = u64::from(width) * u64::from(height) > 2048 * 2048;
    Ok(match (model, quality, big) {
        ("ideogram_4_5", "medium", _) => 8,
        ("ideogram_4_5", "high", _) => 25,
        (_, "medium", false) => 6,
        (_, "medium", true) => 20,
        (_, "high", false) => 22,
        (_, "high", true) => 60,
        _ => bail!("--quality {quality}: medium or high"),
    })
}

fn sha_of(bytes: &[u8]) -> String {
    gp_theme::format::sha256_hex(bytes)
}

fn data_uri(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// The candidate an edit starts from, with its picture.
fn source(run: &Path, cell: &str, from: Option<&str>) -> Result<(pose::Candidate, PathBuf)> {
    let have: Vec<pose::Candidate> = pose::candidates(run, cell)
        .into_iter()
        .filter(|c| !c.pruned && pose::picture(run, cell, &c.sha256).is_file())
        .collect();
    if have.is_empty() {
        bail!(
            "{cell} has no candidate with a picture in {}",
            run.display()
        );
    }
    let c = match from {
        Some(p) => {
            let hits: Vec<&pose::Candidate> =
                have.iter().filter(|c| c.sha256.starts_with(p)).collect();
            match hits[..] {
                [one] => one.clone(),
                [] => bail!("--from {p}: no candidate of {cell} starts so"),
                _ => bail!("--from {p}: {} candidates of {cell} start so", hits.len()),
            }
        }
        None => {
            let picked = pose::read(run, cell).map(|r| r.picked).unwrap_or_default();
            have.iter()
                .find(|c| !picked.is_empty() && c.sha256 == picked)
                .or(have.last())
                .cloned()
                .expect("not empty")
        }
    };
    let pic = pose::picture(run, cell, &c.sha256);
    Ok((c, pic))
}

/// One result of an edit, kept as a candidate.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Kept {
    pub sha256: String,
    pub round: u32,
    pub outline: Option<f64>,
    /// Pixels the model changed outside the mask, put back.
    pub put_back: usize,
    /// Pixels of the region moved to a palette colour, when one was given.
    pub snapped: Option<usize>,
}

/// What every result of one edit shares.
struct Plan<'a> {
    run: &'a Path,
    cell: &'a str,
    src: &'a Rgba,
    of: &'a pose::Candidate,
    mask: &'a [bool],
    mask_sha: &'a str,
    boxes: &'a [[u32; 4]],
    words: &'a str,
    model: &'a str,
    quality: &'a str,
    each: u32,
    palette: Option<&'a [[u8; 3]]>,
    palette_said: &'a str,
    /// The theme's snap, and whether `--no-snap` turned it off.
    snap: Option<&'a crate::theme_snap::Snap>,
    snap_off: bool,
    key: &'a str,
    task: &'a str,
}

/// Pastes a result back through the mask and keeps it as a candidate.
fn keep(p: &Plan, result: &Rgba) -> Result<Kept> {
    let (mut pasted, put_back) = paste_back(p.src, result, p.mask)?;
    // A model holds no palette: gp snaps the region's colours itself.
    let snapped = p
        .palette
        .map(|pal| crate::theme_models::snap(&mut pasted, pal, Some(p.mask)));
    // The theme's palette and grid, inside the region alone (GitHub issue
    // 181); the picture before it is kept as the candidate's raw one.
    let mut theme_snap = None;
    if let Some(s) = p.snap.filter(|_| !p.snap_off) {
        let raw =
            crate::theme_snap::keep_raw(p.run, p.cell, &pasted.png()).map_err(|e| anyhow!(e))?;
        let (img, done) = crate::theme_snap::snap(&pasted, s, Some(p.mask));
        pasted = img;
        theme_snap = Some((raw, s.line(&done)));
    }
    let tmp = p.run.join("poses").join(format!(
        ".edit-{}-{}.png",
        pose::safe(p.cell),
        std::process::id()
    ));
    if let Some(d) = tmp.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&tmp, pasted.png())?;
    let piece = p
        .run
        .join("pieces")
        .join(format!("{}.png", pose::safe(p.cell)));
    let outline = crate::theme_generate::outline_match(&piece, &tmp, 0.0, None).map(|m| m.0);
    let mut settings = BTreeMap::new();
    settings.insert("edit_of".to_owned(), p.of.sha256.clone());
    settings.insert("mask".to_owned(), p.mask_sha.to_owned());
    settings.insert(
        "boxes".to_owned(),
        p.boxes
            .iter()
            .map(|b| format!("{},{},{},{}", b[0], b[1], b[2], b[3]))
            .collect::<Vec<_>>()
            .join(" "),
    );
    settings.insert("quality".to_owned(), p.quality.to_owned());
    settings.insert(
        "size".to_owned(),
        format!("{}x{}", p.src.width, p.src.height),
    );
    settings.insert("put_back".to_owned(), put_back.to_string());
    if let (Some(n), Some(pal)) = (snapped, p.palette) {
        settings.insert("palette".to_owned(), p.palette_said.to_owned());
        settings.insert("palette_colours".to_owned(), pal.len().to_string());
        settings.insert("palette_snapped".to_owned(), n.to_string());
    }
    match theme_snap {
        Some((raw, line)) => {
            settings.insert(crate::theme_snap::RAW.to_owned(), raw);
            settings.insert(crate::theme_snap::STEP.to_owned(), line);
        }
        None if p.snap.is_some() => {
            settings.insert(
                crate::theme_snap::STEP.to_owned(),
                "off (--no-snap)".to_owned(),
            );
        }
        None => {}
    }
    let sent = pose::Sent {
        settings,
        references: vec![
            pose::SentRef {
                tag: "source".into(),
                sha256: p.of.sha256.clone(),
                from: "own".into(),
                candidate: p.of.sha256.clone(),
                ..Default::default()
            },
            pose::SentRef {
                tag: "mask".into(),
                sha256: p.mask_sha.to_owned(),
                from: "file".into(),
                file: format!("kept/{}.png", p.mask_sha),
                ..Default::default()
            },
        ],
        call: p.key.to_owned(),
        task: p.task.to_owned(),
        figure_box: p.of.figure_box,
        ..Default::default()
    };
    let made = pose::Made {
        model: p.model,
        credits: p.each,
        outline,
        prompt: p.words,
        refs: vec!["source".into(), "mask".into()],
    };
    let c = pose::add_candidate_sent(p.run, p.cell, &tmp, &made, Some(&sent));
    let _ = fs::remove_file(&tmp);
    let c = c.map_err(|e| anyhow!(e))?;
    Ok(Kept {
        sha256: c.sha256,
        round: c.round,
        outline: c.outline,
        put_back,
        snapped,
    })
}

/// The call: submitted, polled to its end and its outputs downloaded, with
/// a ledger line for each step. Gives the task and the outputs' bytes.
#[allow(clippy::too_many_arguments)]
fn call(
    client: &Client,
    ledger: &mut Ledger,
    run: &Path,
    e: &Edit,
    key: &str,
    est: u32,
    src_png: &[u8],
    mask_png: &[u8],
) -> Result<(String, u32, Vec<Vec<u8>>)> {
    let entry = |event: &str| Entry {
        event: event.into(),
        call: format!("edit:{}", e.cell),
        key: key.into(),
        attempt: 0,
        model: e.model.into(),
        prompt_sha256: sha_of(e.words.as_bytes()),
        credits_est: est,
        ..Default::default()
    };
    let body = json!({
        "model": e.model,
        "promptText": e.words,
        "referenceImages": [{"uri": data_uri(src_png)}],
        "maskUri": data_uri(mask_png),
        "quality": e.quality,
        "outputCount": e.count,
    });
    let file = run.join(format!(".edit-body-{}.json", std::process::id()));
    fs::write(&file, body.to_string())?;
    ledger.record(entry("submitting"))?;
    let r = client.request("POST", "/v1/text_to_image", Some(&file));
    let _ = fs::remove_file(&file);
    let r = r?;
    if r.status != 200 {
        let mut x = entry("rejected");
        x.note = Some(rw::refusal(r.status, &r.body));
        ledger.record(x)?;
        bail!("the edit was refused: {}", rw::refusal(r.status, &r.body));
    }
    let task = r.json()["id"]
        .as_str()
        .ok_or_else(|| anyhow!("the service gave no task: {}", r.body))?
        .to_owned();
    let mut x = entry("submitted");
    x.task = Some(task.clone());
    ledger.record(x)?;
    let end = Instant::now() + Duration::from_secs(900);
    let v = loop {
        std::thread::sleep(Duration::from_millis(e.poll_ms));
        let r = client.request("GET", &format!("/v1/tasks/{task}"), None)?;
        let v = r.json();
        match v["status"].as_str() {
            Some("SUCCEEDED" | "FAILED" | "CANCELLED") => break v,
            _ if Instant::now() > end => bail!(
                "task {task} had not ended after 15 minutes; it is in the ledger and nothing was kept"
            ),
            _ => {}
        }
    };
    let status = v["status"].as_str().unwrap_or("").to_owned();
    let code = v["failureCode"].as_str().map(str::to_owned);
    let cost = v["cost"]["credits"].as_u64().map(|c| c as u32);
    let paid = match (status.as_str(), cost) {
        (_, Some(c)) => c,
        ("SUCCEEDED", None) => est,
        (_, None) if rw::failure_charged(code.as_deref()) => est,
        _ => 0,
    };
    let mut x = entry("ended");
    x.task = Some(task.clone());
    x.status = Some(status.clone());
    x.failure_code.clone_from(&code);
    x.credits = Some(paid);
    ledger.record(x)?;
    if status != "SUCCEEDED" {
        bail!(
            "the edit {}: {}",
            status.to_lowercase(),
            v["failure"]
                .as_str()
                .or(code.as_deref())
                .unwrap_or("no reason given")
        );
    }
    let mut outs = Vec::new();
    for (n, u) in v["output"].as_array().into_iter().flatten().enumerate() {
        let Some(u) = u.as_str() else { continue };
        let to = run.join(format!(".edit-out-{}-{n}.png", std::process::id()));
        rw::download(u, &to)?;
        let bytes = fs::read(&to)?;
        let _ = fs::remove_file(&to);
        let mut x = entry("downloaded");
        x.task = Some(task.clone());
        x.note = Some(sha_of(&bytes));
        x.result = Some(format!("poses/{}/ (pasted back through the mask)", e.cell));
        ledger.record(x)?;
        outs.push(bytes);
    }
    if outs.is_empty() {
        bail!("task {task} succeeded with no output");
    }
    Ok((task, paid, outs))
}

pub(crate) fn run(paths: &Paths, e: &Edit, dry_run: bool, yes: bool) -> Result<Outcome> {
    let run = e
        .run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, e.game, e.theme));
    if !run.is_dir() {
        bail!("{} is not there: no run of that theme", run.display());
    }
    if e.words.trim().is_empty() {
        bail!("--words: say what the region should show");
    }
    let most = crate::theme_models::of(e.model).map_or(1, |m| m.results);
    if !(1..=most).contains(&e.count) {
        bail!(
            "--count {}: {} gives 1 to {most} results a call",
            e.count,
            e.model
        );
    }
    if pose::approved(&run, e.cell) && !e.redo {
        bail!(
            "{} is approved: an approved pose is made again only on the owner's word, with --redo. Its approved picture stays in the theme until they approve another",
            e.cell
        );
    }
    let (of, pic) = source(&run, e.cell, e.from)?;
    let src_png = fs::read(&pic)?;
    let src = Rgba::from_png(&src_png).map_err(|x| anyhow!("{}: {x}", pic.display()))?;
    let palette: Option<Vec<[u8; 3]>> = match e.palette.map(str::trim) {
        None => None,
        Some(p) if p == "source" || p.starts_with("source:") => {
            let n = match p.strip_prefix("source:") {
                Some(n) => n
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| anyhow!("--palette {p}: source:N with N above 0"))?,
                None => 64,
            };
            Some(crate::theme_models::palette_of(&src, n))
        }
        Some(p) => Some(crate::theme_models::palette(p)?),
    };
    let boxes: Vec<[u32; 4]> = e.boxes.iter().map(|b| box_of(b)).collect::<Result<_>>()?;
    let theme_snap = crate::theme_snap::for_run(&run, e.cell).map_err(|x| anyhow!(x))?;
    let ground = gp_mcp::layers::ground_of(&run, e.cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1);
    let mask = match e.mask {
        Some(f) => {
            let m = Rgba::load(f).map_err(|x| anyhow!("{}: {x}", f.display()))?;
            if (m.width, m.height) != (src.width, src.height) {
                bail!(
                    "{} is {} by {} and the picture is {} by {}: a mask is the picture's size",
                    f.display(),
                    m.width,
                    m.height,
                    src.width,
                    src.height
                );
            }
            let mut m = mask_from(&m);
            if e.keep_ground {
                for (k, g) in ground_of(&src, ground).into_iter().enumerate() {
                    if g {
                        m[k] = false;
                    }
                }
            }
            m
        }
        None if boxes.is_empty() => {
            bail!("say the region: --box X,Y,W,H (once or more) or --mask FILE")
        }
        None => mask_of(&src, &boxes, ground, e.keep_ground),
    };
    let on = mask.iter().filter(|m| **m).count();
    if on == 0 {
        bail!(
            "the region holds nothing to change: it is outside the picture ({} by {}) or all ground (--no-keep-ground lets the model draw on the ground)",
            src.width,
            src.height
        );
    }
    let each = match e.result {
        Some(_) => e.credits.unwrap_or(0),
        None => credits(e.model, e.quality, src.width, src.height)?,
    };
    let est = each * if e.result.is_some() { 1 } else { e.count };
    let mut text = format!(
        "{}: an edit of candidate {} (round {}), {} by {}\n  region: {} pixels ({:.1}% of the picture){}\n  model: {} at {}, {} result(s), {est} credits\n  words: {}\n",
        e.cell,
        pose::sha12(&of.sha256),
        of.round,
        src.width,
        src.height,
        on,
        on as f64 * 100.0 / mask.len() as f64,
        if e.keep_ground {
            ", the ground kept out"
        } else {
            ""
        },
        e.model,
        e.quality,
        if e.result.is_some() { 1 } else { e.count },
        e.words.trim(),
    );
    if let Some(f) = e.preview {
        fs::write(f, preview_of(&src, &mask).png())?;
        text.push_str(&format!(
            "  the region, tinted on the picture: {}\n",
            f.display()
        ));
    }
    let head = json!({
        "cell": e.cell, "edit_of": of.sha256, "region_pixels": on,
        "model": e.model, "quality": e.quality, "credits": est,
    });
    if dry_run {
        text.push_str("dry run: nothing was sent and nothing was written\n");
        return Ok(Outcome::ok(head, text));
    }
    let mask_png = mask_picture(&mask, src.width, src.height).png();
    let mask_sha = sha_of(&mask_png);
    let kept_mask = run.join("kept").join(format!("{mask_sha}.png"));
    if let Some(d) = kept_mask.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&kept_mask, &mask_png)?;
    let key = format!(
        "edit:{}@{}",
        e.cell,
        &sha_of(
            format!(
                "{}|{}|{}|{}|{}|{}",
                of.sha256, mask_sha, e.model, e.quality, e.count, e.words
            )
            .as_bytes()
        )[..16]
    );
    let (task, outs) = match e.result {
        Some(f) => {
            let task = e
                .task
                .ok_or_else(|| anyhow!("--result needs --task, the call that made the picture"))?;
            (task.to_owned(), vec![fs::read(f)?])
        }
        None => {
            crate::theme_generate::may_ask(yes, std::io::stdin().is_terminal(), &|k| {
                std::env::var_os(k)
            })?;
            let client = Client::new(e.api, rw::load_key(&paths.home)?);
            crate::theme_generate::lock(&run)?;
            let sent = mask_for(e.model, &mask, src.width, src.height).png();
            let made = Ledger::open(&pose::ledger_file(&run)).and_then(|mut ledger| {
                call(&client, &mut ledger, &run, e, &key, est, &src_png, &sent)
            });
            crate::theme_generate::unlock(&run);
            let (task, _paid, outs) =
                made.map_err(|x| anyhow!("{}", client.redact(&format!("{x:#}"))))?;
            (task, outs)
        }
    };
    let plan = Plan {
        run: &run,
        cell: e.cell,
        src: &src,
        of: &of,
        mask: &mask,
        mask_sha: &mask_sha,
        boxes: &boxes,
        words: e.words.trim(),
        model: e.model,
        quality: e.quality,
        each,
        palette: palette.as_deref(),
        palette_said: e.palette.unwrap_or_default(),
        snap: theme_snap.as_ref(),
        snap_off: !e.snap,
        key: &key,
        task: &task,
    };
    let mut kept = Vec::new();
    for bytes in &outs {
        let result = Rgba::from_png(bytes).map_err(|x| anyhow!("a result of task {task}: {x}"))?;
        kept.push(keep(&plan, &result)?);
    }
    for k in &kept {
        text.push_str(&format!(
            "  round {}: {}{}; {} pixel(s) the model changed outside the region put back{}\n",
            k.round,
            pose::sha12(&k.sha256),
            k.outline
                .map(|o| format!(", outline {o:.2}"))
                .unwrap_or_default(),
            k.put_back,
            k.snapped
                .map(|n| format!("; {n} of the region's pixels moved to the palette"))
                .unwrap_or_default(),
        ));
    }
    text.push_str(&format!(
        "task {task}. Nothing is approved: the round(s) wait on the pending page (gp theme pending {} {}), and the owner picks.\n",
        e.game, e.theme
    ));
    let mut out: Value = head;
    out["task"] = json!(task);
    out["kept"] = json!(kept);
    Ok(Outcome::ok(out, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command's choices are the table's masked models.
    #[test]
    fn the_models_offered_are_the_tables_masked_ones() {
        assert_eq!(MODELS.to_vec(), crate::theme_models::masked());
    }

    /// A picture of magenta ground with a grey figure in the middle and a
    /// hole of ground inside the figure.
    fn figure() -> Rgba {
        let mut img = Rgba::new(40, 40);
        for y in 0..40 {
            for x in 0..40 {
                let inside = (8..32).contains(&x) && (8..32).contains(&y);
                let hole = (16..24).contains(&x) && (16..24).contains(&y);
                img.set(
                    x,
                    y,
                    if inside && !hole {
                        [120, 120, 120, 255]
                    } else {
                        [255, 0, 255, 255]
                    },
                );
            }
        }
        img
    }

    #[test]
    fn a_box_is_four_numbers_with_a_size() {
        assert_eq!(box_of("1, 2,3,4").unwrap(), [1, 2, 3, 4]);
        assert!(box_of("1,2,3").is_err());
        assert!(box_of("1,2,0,4").is_err());
        assert!(box_of("a,2,3,4").is_err());
    }

    #[test]
    fn a_mask_is_its_boxes_less_the_ground_the_game_draws_through() {
        let src = figure();
        let m = mask_of(&src, &[[0, 10, 40, 20]], [255, 0, 255], true);
        let at = |x: u32, y: u32| m[(y * 40 + x) as usize];
        // The figure inside the box may change.
        assert!(at(12, 12));
        // The backdrop, the hole, and the figure's edge beside each stay.
        assert!(!at(2, 12));
        assert!(!at(20, 20));
        assert!(!at(8, 12));
        assert!(!at(15, 20));
        // Outside the box nothing may change.
        assert!(!at(12, 5));
        // With the ground let in, the whole box may change.
        let all = mask_of(&src, &[[0, 10, 40, 20]], [255, 0, 255], false);
        assert_eq!(all.iter().filter(|x| **x).count(), 40 * 20);
    }

    #[test]
    fn a_result_is_pasted_back_so_every_pixel_outside_the_mask_is_the_sources() {
        let src = figure();
        let mask = mask_of(&src, &[[10, 10, 5, 5]], [255, 0, 255], false);
        // A model that repainted the whole picture green.
        let mut result = Rgba::new(40, 40);
        result.pixels.fill([0, 200, 0, 255]);
        let (out, changed) = paste_back(&src, &result, &mask).unwrap();
        for y in 0..40 {
            for x in 0..40 {
                let inside = (10..15).contains(&x) && (10..15).contains(&y);
                let want = if inside {
                    [0, 200, 0, 255]
                } else {
                    src.get(x, y)
                };
                assert_eq!(out.get(x, y), want, "at {x},{y}");
            }
        }
        assert_eq!(changed, 40 * 40 - 25);
        // A result of another size is refused, never stretched.
        assert!(paste_back(&src, &Rgba::new(20, 20), &mask).is_err());
    }

    #[test]
    fn the_mask_is_flipped_for_the_one_model_that_edits_black() {
        let mask = vec![true, false];
        assert_eq!(mask_picture(&mask, 2, 1).pixels[0][0], 255);
        assert_eq!(mask_for("ideogram_4_6", &mask, 2, 1).pixels[0][0], 0);
        assert_eq!(mask_for("ideogram_4_6", &mask, 2, 1).pixels[1][0], 255);
        assert_eq!(mask_for("another", &mask, 2, 1).pixels[0][0], 255);
    }

    #[test]
    fn an_edit_costs_what_the_pricing_says_and_only_a_model_that_takes_a_mask_is_let() {
        assert_eq!(credits("ideogram_4_6", "medium", 1024, 1024).unwrap(), 6);
        assert_eq!(credits("ideogram_4_6", "high", 1024, 1024).unwrap(), 22);
        assert_eq!(credits("ideogram_4_6", "medium", 4096, 4096).unwrap(), 20);
        assert!(credits("ideogram_4_6", "low", 1024, 1024).is_err());
        let e = credits("seedream5.5", "medium", 1024, 1024).unwrap_err();
        assert!(e.to_string().contains("takes no mask"), "{e}");
    }

    /// A result taken in with --result is pasted back and kept as the
    /// pose's next round, with what it is an edit of in its line, and the
    /// mask kept by hash. An approved pose is refused without --redo.
    #[test]
    fn a_result_taken_in_is_a_candidate_that_names_the_candidate_and_mask_it_came_from() {
        let home = tempfile::tempdir().unwrap();
        let run = home.path().join("run");
        fs::create_dir_all(run.join("poses")).unwrap();
        let src = figure();
        let first = run.join("first.png");
        fs::write(&first, src.png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 4,
            outline: None,
            prompt: "whole",
            refs: vec![],
        };
        let of = pose::add_candidate(&run, "R01", &first, &made).unwrap();
        let mut green = Rgba::new(40, 40);
        green.pixels.fill([0, 200, 0, 255]);
        let result = run.join("result.png");
        fs::write(&result, green.png()).unwrap();
        let boxes = vec!["10,10,5,5".to_owned()];
        let paths = Paths::resolve(Some(home.path().to_owned()), None, None).unwrap();
        let e = Edit {
            game: "agame",
            theme: "alook",
            cell: "R01",
            from: None,
            boxes: &boxes,
            mask: None,
            keep_ground: true,
            words: "a green square",
            model: "ideogram_4_6",
            quality: "medium",
            count: 2,
            palette: None,
            redo: false,
            snap: true,
            result: Some(&result),
            task: Some("t-1"),
            credits: Some(6),
            preview: None,
            run: Some(&run),
            api: "http://127.0.0.1:1",
            poll_ms: 1,
        };
        // A dry run writes nothing.
        let dry = run_edit(&paths, &e, true);
        assert!(dry.text.contains("dry run"), "{}", dry.text);
        assert_eq!(pose::candidates(&run, "R01").len(), 1);
        let o = run_edit(&paths, &e, false);
        let all = pose::candidates(&run, "R01");
        assert_eq!(all.len(), 2, "{}", o.text);
        let c = &all[1];
        assert_eq!(c.round, 2);
        assert_eq!(c.model, "ideogram_4_6");
        assert_eq!(c.credits, 6);
        assert_eq!(c.task, "t-1");
        assert_eq!(c.settings["edit_of"], of.sha256);
        assert_eq!(c.settings["boxes"], "10,10,5,5");
        assert!(
            run.join("kept")
                .join(format!("{}.png", c.settings["mask"]))
                .is_file()
        );
        // Its picture is the source with the box alone changed.
        let pic = Rgba::load(&pose::picture(&run, "R01", &c.sha256)).unwrap();
        assert_eq!(pic.get(12, 12), [0, 200, 0, 255]);
        assert_eq!(pic.get(20, 12), src.get(20, 12));
        assert_eq!(pic.get(2, 2), src.get(2, 2));
        // With a palette the region's pixels go to its nearest colour, and
        // nothing outside the region does.
        let snapped = Edit {
            palette: Some("00ff00,ff0000"),
            ..e.clone()
        };
        let o = run_edit(&paths, &snapped, false);
        let all = pose::candidates(&run, "R01");
        let c = &all[2];
        assert_eq!(c.settings["palette"], "00ff00,ff0000", "{}", o.text);
        assert!(c.settings["palette_snapped"].parse::<usize>().unwrap() > 0);
        let pic = Rgba::load(&pose::picture(&run, "R01", &c.sha256)).unwrap();
        assert_eq!(pic.get(12, 12), [0, 255, 0, 255]);
        assert_eq!(pic.get(20, 12), src.get(20, 12));
        // Approved: refused without the owner's word.
        pose::approve(&run, "R01", Some(&of.sha256)).unwrap();
        let err = super::run(&paths, &e, false, true)
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("--redo"), "{err}");
    }

    fn run_edit(paths: &Paths, e: &Edit, dry: bool) -> Outcome {
        super::run(paths, e, dry, true).unwrap()
    }
}
