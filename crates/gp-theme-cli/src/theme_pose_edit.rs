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
//!    its picked picture, else its newest. With `--element` it is one of an
//!    element's candidates, and the result is a candidate of the element.
//! 2. The mask is the boxes, the figure's parts (`--part`, the board
//!    sprite's box at the part's place) and the file, cut to the colours of
//!    the original `--colour` names (or those colours alone), less the
//!    ground the game draws through (the flat backdrop and any hole of it
//!    inside the figure), unless `--no-keep-ground`: a model that paints
//!    over a hole would cover what the game draws there.
//! 3. One call sends the source, the pose's own references (`@orig`,
//!    `@outline` and `@look`, held to the reference rule before anything is
//!    paid; GitHub issue 180), the mask and the words with what each
//!    reference is and the owner's open Request changes note, and asks for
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
//!
//! A paid call's results are also kept as the model returned them, beside
//! the pose's raw pictures, and the output names the files (GitHub issue
//! 493): a thing the words added that runs past the region's edge is cut
//! there by step 4, and `--result` with that file, the task and a wider
//! region takes the whole of it in with no second call.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use gp_theme_records::element;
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
pub struct Edit<'a> {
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
    /// Parts of the pose's figure the region holds, by picture name or
    /// number (GitHub issue 180).
    pub parts: &'a [String],
    /// Colours of the original the region holds, each `RRGGBB[:NEAR]`:
    /// alone, or what of the boxes and parts shows them.
    pub colours: &'a [String],
    /// `cell` names an element of the theme's source, not a pose.
    pub element: bool,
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
pub(crate) fn mask_from(img: &Rgba) -> Vec<bool> {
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

/// An element edited in place of a pose (`--element`): its record and the
/// theme source that holds it.
struct ElementTarget {
    src: PathBuf,
    record: element::Record,
}

/// What every result of one edit shares.
struct Plan<'a> {
    run: &'a Path,
    cell: &'a str,
    src: &'a Rgba,
    /// The candidate edited, by sha256, and its figure box.
    of_sha: &'a str,
    of_box: Option<[u32; 4]>,
    mask: &'a [bool],
    mask_sha: &'a str,
    boxes: &'a [[u32; 4]],
    /// The parts and colours that named the region, as said.
    parts: &'a [String],
    colours: &'a [String],
    /// The pose's own references sent with the source: tag, file, sha256.
    refs: &'a [(String, PathBuf, String)],
    /// The prompt as sent: the words, what each reference is, and an open
    /// Request changes note.
    prompt: &'a str,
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
    element: Option<&'a ElementTarget>,
}

/// Pastes a result back through the mask and keeps it as a candidate of
/// the pose, or of the element.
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
    let mut settings = BTreeMap::new();
    settings.insert("edit_of".to_owned(), p.of_sha.to_owned());
    settings.insert("mask".to_owned(), p.mask_sha.to_owned());
    settings.insert(
        "boxes".to_owned(),
        p.boxes
            .iter()
            .map(|b| format!("{},{},{},{}", b[0], b[1], b[2], b[3]))
            .collect::<Vec<_>>()
            .join(" "),
    );
    if !p.parts.is_empty() {
        settings.insert("parts".to_owned(), p.parts.join(" "));
    }
    if !p.colours.is_empty() {
        settings.insert("colours".to_owned(), p.colours.join(" "));
    }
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
        None => {
            settings.insert(
                crate::theme_snap::STEP.to_owned(),
                crate::theme_snap::NOTHING.to_owned(),
            );
        }
    }
    if let Some(t) = p.element {
        return keep_element(p, t, &pasted, settings, put_back, snapped);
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
    let mut references = vec![pose::SentRef {
        tag: "source".into(),
        sha256: p.of_sha.to_owned(),
        from: "own".into(),
        candidate: p.of_sha.to_owned(),
        ..Default::default()
    }];
    for (tag, file, sha) in p.refs {
        references.push(pose::sent_ref(p.run, p.cell, tag, file, sha, p.of_box));
    }
    references.push(pose::SentRef {
        tag: "mask".into(),
        sha256: p.mask_sha.to_owned(),
        from: "file".into(),
        file: format!("kept/{}.png", p.mask_sha),
        ..Default::default()
    });
    let tags: Vec<String> = references.iter().map(|r| r.tag.clone()).collect();
    let sent = pose::Sent {
        settings,
        references,
        call: p.key.to_owned(),
        task: p.task.to_owned(),
        figure_box: p.of_box,
        ..Default::default()
    };
    let made = pose::Made {
        model: p.model,
        credits: p.each,
        outline,
        prompt: p.prompt,
        refs: tags,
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

/// [`keep`] for an element: the pasted picture is a new candidate of the
/// element record, built by its steps as a paid call's result is.
fn keep_element(
    p: &Plan,
    t: &ElementTarget,
    pasted: &Rgba,
    settings: BTreeMap<String, String>,
    put_back: usize,
    snapped: Option<usize>,
) -> Result<Kept> {
    let bytes = pasted.png();
    let sha = element::sha_of(&bytes);
    let (mut outputs, mut not_built) = (Vec::new(), String::new());
    match crate::theme_element_item::build_from(&t.record, pasted, None) {
        Ok(pics) => {
            let dir = element::built_dir(&t.src, p.cell, &sha);
            for (file, pic) in pics {
                let to = dir.join(&file);
                if let Some(d) = to.parent() {
                    fs::create_dir_all(d)?;
                }
                let png = pic.png();
                fs::write(&to, &png)?;
                outputs.push(element::BuiltOutput {
                    file,
                    size: [pic.width, pic.height],
                    sha256: element::sha_of(&png),
                });
            }
        }
        Err(e) => not_built = e,
    }
    let c = element::add_candidate(
        &t.src,
        p.cell,
        &bytes,
        element::Candidate {
            model: p.model.to_owned(),
            credits: p.each,
            prompt: p.prompt.to_owned(),
            made_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            settings,
            references: vec![
                element::Reference {
                    tag: "source".into(),
                    sha256: p.of_sha.to_owned(),
                    from: format!("element:{}#kept/{}.png", p.cell, p.of_sha),
                    source_sha256: String::new(),
                },
                element::Reference {
                    tag: "mask".into(),
                    sha256: p.mask_sha.to_owned(),
                    from: format!("file:kept/{}.png", p.mask_sha),
                    source_sha256: String::new(),
                },
            ],
            call: p.key.to_owned(),
            task: p.task.to_owned(),
            gp: pose::GP_VERSION.to_owned(),
            outputs,
            not_built,
            steps_sha: element::steps_sha(&t.record),
            ..element::Candidate::default()
        },
    )
    .map_err(|e| anyhow!(e))?;
    Ok(Kept {
        sha256: c.sha256,
        round: c.round,
        outline: None,
        put_back,
        snapped,
    })
}

/// What one call sends besides its options: the prompt, the source, the
/// pose's own references (tag and bytes) and the mask.
struct Sending<'a> {
    prompt: &'a str,
    src_png: &'a [u8],
    refs: &'a [(String, Vec<u8>)],
    mask_png: &'a [u8],
}

/// The call's body: the source first (the picture the mask is of), then
/// the pose's own references in their order. The API takes no tag on a
/// reference of these models (GitHub issue 430): it refuses the call.
fn body_of(e: &Edit, s: &Sending) -> Value {
    let mut images = vec![json!({"uri": data_uri(s.src_png)})];
    for (_, png) in s.refs {
        images.push(json!({"uri": data_uri(png)}));
    }
    json!({
        "model": e.model,
        "promptText": s.prompt,
        "referenceImages": images,
        "maskUri": data_uri(s.mask_png),
        "quality": e.quality,
        "outputCount": e.count,
    })
}

/// Keeps each result of a paid edit as the model returned it, under its
/// sha256 beside the pose's raw pictures (an element's beside its own),
/// and gives the files (GitHub issue 493).
fn keep_whole(run: &Path, cell: &str, element: bool, outs: &[Vec<u8>]) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for bytes in outs {
        if element {
            let dir = crate::theme_snap::element_raw_dir(run, cell);
            fs::create_dir_all(&dir)?;
            let to = dir.join(format!("{}.png", sha_of(bytes)));
            fs::write(&to, bytes)?;
            files.push(to);
        } else {
            let sha = crate::theme_snap::keep_raw(run, cell, bytes).map_err(|e| anyhow!(e))?;
            files.push(crate::theme_snap::raw_path(run, cell, &sha));
        }
    }
    Ok(files)
}

/// What the output says of the whole pictures kept, and how one is taken
/// in again through a wider region.
fn whole_line(files: &[PathBuf], task: &str) -> String {
    let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    format!(
        "  the model's whole picture(s), kept: {}\n  one cut at the region's edge is taken in whole with no call: the same command with a wider region and --result FILE --task {task} --credits 0\n",
        names.join(", ")
    )
}

/// The call: submitted, polled to its end and its outputs downloaded, with
/// a ledger line for each step. Gives the task and the outputs' bytes.
fn call(
    client: &Client,
    ledger: &mut Ledger,
    run: &Path,
    e: &Edit,
    key: &str,
    est: u32,
    s: &Sending,
) -> Result<(String, u32, Vec<Vec<u8>>)> {
    let entry = |event: &str| Entry {
        event: event.into(),
        call: format!("edit:{}", e.cell),
        key: key.into(),
        attempt: 0,
        model: e.model.into(),
        prompt_sha256: sha_of(s.prompt.as_bytes()),
        credits_est: est,
        ..Default::default()
    };
    let body = body_of(e, s);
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

/// The candidate of an element an edit starts from (`--element`): the one
/// `--from` names, else its newest with a kept picture. An element with no
/// candidate, and an adopted one (a picture gp took in as it was, whose
/// candidates are edits of it that the theme does not draw) with
/// `shipped_first`, starts from `shipped`, the file the theme draws
/// (GitHub issue 498): read as it is for a dry run, and with `keep` kept
/// first as a candidate, so the edit's line names a kept picture as any
/// other does.
fn element_source(
    src: &Path,
    id: &str,
    from: Option<&str>,
    shipped: Option<&Path>,
    shipped_first: bool,
    keep: bool,
) -> Result<(String, PathBuf)> {
    let have: Vec<element::Candidate> = element::candidates(src, id)
        .into_iter()
        .filter(|c| element::kept_path(src, &c.sha256).is_file())
        .collect();
    let none = || {
        anyhow!(
            "the element {id} has no candidate with a kept picture in {}",
            element::kept(src).display()
        )
    };
    let c = match from {
        Some(p) => {
            let hits: Vec<&element::Candidate> =
                have.iter().filter(|c| c.sha256.starts_with(p)).collect();
            match hits[..] {
                [one] => one,
                [] => bail!("--from {p}: no candidate of {id} starts so"),
                _ => bail!("--from {p}: {} candidates of {id} start so", hits.len()),
            }
        }
        None => match (have.last(), shipped.filter(|f| f.is_file())) {
            (Some(c), None) => c,
            (Some(c), Some(_)) if !shipped_first => c,
            (None, None) => return Err(none()),
            (_, Some(file)) => {
                let bytes = fs::read(file)?;
                if !keep {
                    return Ok((element::sha_of(&bytes), file.to_owned()));
                }
                let mut settings = BTreeMap::new();
                settings.insert("shipped".to_owned(), file.display().to_string());
                let c = element::add_candidate(
                    src,
                    id,
                    &bytes,
                    element::Candidate {
                        model: "shipped".into(),
                        settings,
                        gp: pose::GP_VERSION.to_owned(),
                        ..Default::default()
                    },
                )
                .map_err(|e| anyhow!(e))?;
                return Ok((c.sha256.clone(), element::kept_path(src, &c.sha256)));
            }
        },
    };
    Ok((c.sha256.clone(), element::kept_path(src, &c.sha256)))
}

/// Boxes of the named parts of a pose's figure (`--part`), in the
/// candidate's pixels: each part by its picture's name or its number in
/// the figure (from 1), a board sprite's size at its place, scaled from
/// the game's pixels to the candidate's.
pub(crate) fn part_boxes(
    parts: &Value,
    sprite: [u32; 2],
    names: &[String],
    game: [u32; 2],
    picture: [u32; 2],
) -> Result<Vec<[u32; 4]>> {
    let all = parts.as_array().cloned().unwrap_or_default();
    if all.is_empty() {
        bail!("--part: the pose's figure has no parts in the run's sheets");
    }
    let sx = f64::from(picture[0]) / f64::from(game[0].max(1));
    let sy = f64::from(picture[1]) / f64::from(game[1].max(1));
    let mut out = Vec::new();
    for n in names {
        let hit = match n.parse::<usize>() {
            Ok(k) if k >= 1 => all.get(k - 1),
            _ => all
                .iter()
                .find(|p| p["picture"].as_str() == Some(n.as_str())),
        };
        let Some(part) = hit else {
            bail!(
                "--part {n}: the figure's parts are {}",
                all.iter()
                    .enumerate()
                    .map(|(k, p)| format!("{} ({})", k + 1, p["picture"].as_str().unwrap_or("?")))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        let at = |k: usize| part["at"][k].as_i64().unwrap_or(0).max(0) as f64;
        out.push([
            (at(0) * sx).round() as u32,
            (at(1) * sy).round() as u32,
            (f64::from(sprite[0]) * sx).round().max(1.0) as u32,
            (f64::from(sprite[1]) * sy).round().max(1.0) as u32,
        ]);
    }
    Ok(out)
}

/// A colour of the original (`--colour RRGGBB[:NEAR]`): the colour and how
/// far a channel may be from it (24 when left out).
pub(crate) fn colour_of(text: &str) -> Result<([u8; 3], u8)> {
    let (c, near) = match text.split_once(':') {
        Some((c, n)) => (
            c,
            n.parse::<u8>()
                .map_err(|_| anyhow!("--colour {text}: RRGGBB:NEAR, NEAR 0 to 255"))?,
        ),
        None => (text, 24),
    };
    let pal = crate::theme_models::palette(c)?;
    match pal[..] {
        [one] => Ok((one, near)),
        _ => bail!("--colour {text}: one colour, RRGGBB"),
    }
}

/// True where the original (`orig`, any size) shows one of `colours`, at
/// the candidate's size `w` by `h`.
pub(crate) fn colour_mask(orig: &Rgba, colours: &[([u8; 3], u8)], w: u32, h: u32) -> Vec<bool> {
    let mut m = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let ox = (u64::from(x) * u64::from(orig.width) / u64::from(w.max(1))) as u32;
            let oy = (u64::from(y) * u64::from(orig.height) / u64::from(h.max(1))) as u32;
            let p = orig.pixels
                [(oy.min(orig.height - 1) * orig.width + ox.min(orig.width - 1)) as usize];
            if p[3] >= 128
                && colours
                    .iter()
                    .any(|(c, near)| (0..3).all(|i| p[i].abs_diff(c[i]) <= *near))
            {
                m[(y * w + x) as usize] = true;
            }
        }
    }
    m
}

/// The pose's own references an edit sends with the source (GitHub issue
/// 180), as its calls send them: `orig` (the original's piece), `outline`
/// and, for a pose that takes its look from another, `look` (that pose's
/// picked picture, or its hint sheet). Each that is there, by tag.
fn edit_refs(run: &Path, cell: &str) -> Vec<(String, PathBuf)> {
    let safe = pose::safe(cell);
    let mut out = Vec::new();
    for (tag, f) in [
        ("orig", run.join("pieces").join(format!("{safe}.png"))),
        (
            "outline",
            run.join("pieces").join(format!("{safe}.outline.png")),
        ),
    ] {
        if f.is_file() {
            out.push((tag.to_owned(), f));
        }
    }
    if let Some(look) = pose::look_of(run, cell) {
        let picked = pose::read(run, &look).map(|r| r.picked).unwrap_or_default();
        let pic = pose::picture(run, &look, &picked);
        if !picked.is_empty() && pic.is_file() {
            out.push((
                "look".to_owned(),
                crate::theme_hint::look_sent(run, cell, pic),
            ));
        }
    }
    out
}

/// The prompt an edit sends: the person's words, a sentence on what each
/// reference is, and the owner's open Request changes note (GitHub issue
/// 182).
pub(crate) fn prompt_of(words: &str, tags: &[String], note: Option<&str>) -> String {
    let mut p = words.trim().to_owned();
    if !tags.is_empty() {
        let says: Vec<&str> = tags
            .iter()
            .filter_map(|t| match t.as_str() {
                "orig" => Some("@orig is the original sprite of this pose"),
                "outline" => Some("@outline is its shape"),
                "look" => Some("@look is the character as finished, his colours and finish"),
                _ => None,
            })
            .collect();
        p.push_str("\n@source is the picture to change, only inside the mask");
        for s in says {
            p.push_str("; ");
            p.push_str(s);
        }
        p.push('.');
    }
    if let Some(n) = note.map(str::trim).filter(|n| !n.is_empty()) {
        p.push_str(&format!("\nChange this from the picture before: {n}."));
    }
    p
}

pub fn run(paths: &Paths, e: &Edit, dry_run: bool, yes: bool) -> Result<Outcome> {
    run_as(
        paths,
        e,
        dry_run,
        yes,
        crate::theme_generate::Person::here(),
    )
}

/// [`run`], asking `person` for the yes when `yes` is false.
pub(crate) fn run_as(
    paths: &Paths,
    e: &Edit,
    dry_run: bool,
    yes: bool,
    person: crate::theme_generate::Person,
) -> Result<Outcome> {
    let run = e
        .run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, e.game, e.theme));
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
    // An element (GitHub issue 180): its record in the theme's source, its
    // candidates' kept pictures, no pose of the run.
    let target = if e.element {
        if !e.parts.is_empty() || !e.colours.is_empty() {
            bail!("--part and --colour name a pose's region; an element's is --box or --mask");
        }
        let src = crate::theme_pose::src_of(e.game, e.theme, None).ok_or_else(|| {
            anyhow!("no games checkout: an element's record is in the theme's source there")
        })?;
        let record = element::read(&src, e.cell).map_err(|x| anyhow!(x))?;
        Some(ElementTarget { src, record })
    } else {
        if !run.is_dir() {
            bail!("{} is not there: no run of that theme", run.display());
        }
        if pose::approved(&run, e.cell) && !e.redo {
            bail!(
                "{} is approved: an approved pose is made again only on the owner's word, with --redo. Its approved picture stays in the theme until they approve another",
                e.cell
            );
        }
        None
    };
    let (of_sha, of_round, of_box, pic) = match &target {
        Some(t) => {
            // The file the theme draws, for a record with one output.
            let shipped = match &t.record.outputs[..] {
                [one] => t
                    .src
                    .parent()
                    .map(|themes| themes.join(e.theme).join("theme").join(&one.file)),
                _ => None,
            };
            let adopted = matches!(t.record.source, element::Source::Adopted(_));
            let (sha, pic) = element_source(
                &t.src,
                e.cell,
                e.from,
                shipped.as_deref(),
                adopted,
                !dry_run,
            )?;
            let round = element::candidates(&t.src, e.cell)
                .iter()
                .find(|c| c.sha256 == sha)
                .map_or(0, |c| c.round);
            (sha, round, None, pic)
        }
        None => {
            let (of, pic) = source(&run, e.cell, e.from)?;
            (of.sha256, of.round, of.figure_box, pic)
        }
    };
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
    let mut boxes: Vec<[u32; 4]> = e.boxes.iter().map(|b| box_of(b)).collect::<Result<_>>()?;
    let theme_snap = match &target {
        Some(t) => crate::theme_snap::settings_for(&t.src, e.cell, gp_mcp::layers::GROUNDS[0].1),
        None => crate::theme_snap::for_run(&run, e.cell),
    }
    .map_err(|x| anyhow!(x))?;
    let ground = match target {
        Some(_) => gp_mcp::layers::GROUNDS[0].1,
        None => gp_mcp::layers::ground_of(&run, e.cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1),
    };
    // Parts of the figure, by the run's sheets (GitHub issue 180).
    if !e.parts.is_empty() {
        let (parts, size) = crate::theme_pose_editor::pose_parts(&run, e.cell);
        let sprite = [
            size[0].as_u64().unwrap_or(32) as u32,
            size[1].as_u64().unwrap_or(32) as u32,
        ];
        let game = pose::original_size(&run, e.cell)
            .map(|[w, h]| [w / 4, h / 4])
            .ok_or_else(|| anyhow!("--part: {} has no frame size in the run", e.cell))?;
        boxes.extend(part_boxes(
            &parts,
            sprite,
            e.parts,
            game,
            [src.width, src.height],
        )?);
    }
    let mut region: Option<Vec<bool>> = match e.mask {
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
            for (k, on) in mask_of(&src, &boxes, ground, false).into_iter().enumerate() {
                m[k] |= on;
            }
            Some(m)
        }
        None if boxes.is_empty() => None,
        None => Some(mask_of(&src, &boxes, ground, false)),
    };
    // A colour region of the original: alone, or what of the boxes shows
    // it.
    if !e.colours.is_empty() {
        let colours: Vec<([u8; 3], u8)> = e
            .colours
            .iter()
            .map(|c| colour_of(c))
            .collect::<Result<_>>()?;
        let orig_file = pose::original_path(&run, e.cell);
        let orig = Rgba::load(&orig_file).map_err(|x| {
            anyhow!(
                "--colour: {} has no original ({}): {x}",
                e.cell,
                orig_file.display()
            )
        })?;
        let c = colour_mask(&orig, &colours, src.width, src.height);
        region = Some(match region {
            Some(r) => r.iter().zip(&c).map(|(a, b)| *a && *b).collect(),
            None => c,
        });
    }
    let Some(mut mask) = region else {
        bail!(
            "say the region: --box X,Y,W,H, --part NAME, --colour RRGGBB (each once or more) or --mask FILE"
        )
    };
    if e.keep_ground {
        for (k, g) in ground_of(&src, ground).into_iter().enumerate() {
            if g {
                mask[k] = false;
            }
        }
    }
    let on = mask.iter().filter(|m| **m).count();
    if on == 0 {
        bail!(
            "the region holds nothing to change: it is outside the picture ({} by {}) or all ground (--no-keep-ground lets the model draw on the ground)",
            src.width,
            src.height
        );
    }
    // The pose's own references go with the source, as every call of the
    // pose sends them (GitHub issue 180; the reference rule). An element
    // is sent its source alone.
    let refs: Vec<(String, PathBuf, Vec<u8>)> = match target {
        Some(_) => Vec::new(),
        None => edit_refs(&run, e.cell)
            .into_iter()
            .filter_map(|(t, f)| fs::read(&f).ok().map(|b| (t, f, b)))
            .collect(),
    };
    let tags: Vec<String> = refs.iter().map(|r| r.0.clone()).collect();
    let rule = match target {
        Some(_) => Ok(()),
        None => pose::check_pose_reference_rule(&run, e.cell, &tags),
    };
    let note = match target {
        Some(_) => None,
        None => pose::review_note(&run, e.cell),
    };
    let prompt = prompt_of(e.words, &tags, note.as_deref());
    let each = match e.result {
        Some(_) => e.credits.unwrap_or(0),
        None => credits(e.model, e.quality, src.width, src.height)?,
    };
    let est = each * if e.result.is_some() { 1 } else { e.count };
    let mut text = format!(
        "{}{}: an edit of candidate {} (round {}), {} by {}\n  region: {} pixels ({:.1}% of the picture){}\n  references: @source{}\n  model: {} at {}, {} result(s), {est} credits\n  prompt: {}\n",
        if target.is_some() { "element " } else { "" },
        e.cell,
        pose::sha12(&of_sha),
        of_round,
        src.width,
        src.height,
        on,
        on as f64 * 100.0 / mask.len() as f64,
        if e.keep_ground {
            ", the ground kept out"
        } else {
            ""
        },
        tags.iter().map(|t| format!(", @{t}")).collect::<String>(),
        e.model,
        e.quality,
        if e.result.is_some() { 1 } else { e.count },
        prompt.replace('\n', "\n    "),
    );
    if let Err(r) = &rule {
        text.push_str(&format!("  refused when paid: {r}\n"));
    }
    if let Some(f) = e.preview {
        fs::write(f, preview_of(&src, &mask).png())?;
        text.push_str(&format!(
            "  the region, tinted on the picture: {}\n",
            f.display()
        ));
    }
    let mut head = json!({
        "cell": e.cell, "edit_of": of_sha, "region_pixels": on,
        "model": e.model, "quality": e.quality, "credits": est,
        "references": tags, "prompt": prompt,
    });
    if e.element {
        head["element"] = json!(true);
    }
    if let Err(r) = &rule {
        head["refused"] = json!(r);
    }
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
                "{}|{}|{}|{}|{}|{}|{}",
                of_sha,
                mask_sha,
                e.model,
                e.quality,
                e.count,
                prompt,
                tags.join(",")
            )
            .as_bytes()
        )[..16]
    );
    let mut whole: Vec<PathBuf> = Vec::new();
    let (task, outs) = match e.result {
        Some(f) => {
            let task = e
                .task
                .ok_or_else(|| anyhow!("--result needs --task, the call that made the picture"))?;
            (task.to_owned(), vec![fs::read(f)?])
        }
        None => {
            // The reference rule before anything is paid for.
            rule.as_ref().map_err(|r| anyhow!("{r}"))?;
            // Without --yes the person at the terminal is asked, after the
            // plan and its cost; nothing is sent before their yes.
            crate::theme_generate::spend_gate(yes, person)?.confirm(
                &text,
                &format!(
                    "Spend about {est} credits ({})?",
                    crate::theme_generate::dollars(est)
                ),
            )?;
            let client = Client::new(e.api, rw::load_key(&paths.home)?);
            crate::theme_generate::lock(&run)?;
            let sent_mask = mask_for(e.model, &mask, src.width, src.height).png();
            let ref_pngs: Vec<(String, Vec<u8>)> = refs
                .iter()
                .map(|(t, _, b)| (t.clone(), b.clone()))
                .collect();
            let sending = Sending {
                prompt: &prompt,
                src_png: &src_png,
                refs: &ref_pngs,
                mask_png: &sent_mask,
            };
            let made = Ledger::open(&pose::ledger_file(&run))
                .and_then(|mut ledger| call(&client, &mut ledger, &run, e, &key, est, &sending));
            crate::theme_generate::unlock(&run);
            let (task, _paid, outs) =
                made.map_err(|x| anyhow!("{}", client.redact(&format!("{x:#}"))))?;
            whole = keep_whole(&run, e.cell, e.element, &outs)?;
            (task, outs)
        }
    };
    let sent_refs: Vec<(String, PathBuf, String)> = refs
        .iter()
        .map(|(t, f, b)| (t.clone(), f.clone(), sha_of(b)))
        .collect();
    let plan = Plan {
        run: &run,
        cell: e.cell,
        src: &src,
        of_sha: &of_sha,
        of_box,
        mask: &mask,
        mask_sha: &mask_sha,
        boxes: &boxes,
        parts: e.parts,
        colours: e.colours,
        refs: &sent_refs,
        prompt: &prompt,
        model: e.model,
        quality: e.quality,
        each,
        palette: palette.as_deref(),
        palette_said: e.palette.unwrap_or_default(),
        snap: theme_snap.as_ref(),
        snap_off: !e.snap,
        key: &key,
        task: &task,
        element: target.as_ref(),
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
    if !whole.is_empty() {
        text.push_str(&whole_line(&whole, &task));
    }
    if e.element {
        text.push_str(&format!(
            "task {task}. Nothing is approved: the candidate(s) wait in the element's candidates (gp theme element candidates {} {} {}), and the owner picks.\n",
            e.game, e.theme, e.cell
        ));
    } else {
        text.push_str(&format!(
            "task {task}. Nothing is approved: the round(s) wait on the pending page (gp theme pending {} {}), and the owner picks.\n",
            e.game, e.theme
        ));
    }
    let mut out: Value = head;
    out["task"] = json!(task);
    out["kept"] = json!(kept);
    out["whole"] = json!(whole);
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
            parts: &[],
            colours: &[],
            element: false,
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
        // GitHub issue 493: a paid call's result is also kept whole, as the
        // model returned it, and the output says how it is taken in again.
        let whole = keep_whole(&run, "R01", false, &[vec![1, 2, 3]]).unwrap();
        assert_eq!(fs::read(&whole[0]).unwrap(), vec![1, 2, 3]);
        let said = whole_line(&whole, "t-1");
        assert!(said.contains(&whole[0].display().to_string()), "{said}");
        assert!(
            said.contains("--result FILE --task t-1 --credits 0"),
            "{said}"
        );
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

    /// GitHub issue 279: without --yes, a person at a terminal is shown
    /// the cost and asked; an answer other than yes sends nothing.
    #[test]
    fn an_edit_asks_at_a_terminal_and_a_no_makes_no_call() {
        let home = tempfile::tempdir().unwrap();
        let run = home.path().join("run");
        fs::create_dir_all(run.join("poses")).unwrap();
        let first = run.join("first.png");
        fs::write(&first, figure().png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 4,
            outline: None,
            prompt: "whole",
            refs: vec![],
        };
        pose::add_candidate(&run, "R01", &first, &made).unwrap();
        let (client, heard, _) = crate::theme_element_item::tests::service_heard(vec![]);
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
            count: 1,
            palette: None,
            redo: false,
            snap: true,
            parts: &[],
            colours: &[],
            element: false,
            result: None,
            task: None,
            credits: None,
            preview: None,
            run: Some(&run),
            api: &client.api,
            poll_ms: 1,
        };
        let person = crate::theme_generate::Person {
            terminal: true,
            var: |_| None,
            answer: || Ok("no\n".to_owned()),
        };
        let err = run_as(&paths, &e, false, false, person)
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("not confirmed"), "{err}");
        assert!(heard.try_recv().is_err(), "the service was called");
        assert_eq!(pose::candidates(&run, "R01").len(), 1);
    }

    fn run_edit(paths: &Paths, e: &Edit, dry: bool) -> Outcome {
        super::run(paths, e, dry, true).unwrap()
    }

    /// GitHub issue 180: a part of the figure is the board sprite's box at
    /// its place, scaled from game pixels to the candidate's, by name or by
    /// number; an unknown part names the ones there are.
    #[test]
    fn a_part_is_the_sprites_box_at_its_place() {
        let parts = json!([
            {"picture": "head", "at": [0, 0]},
            {"picture": "legs", "at": [0, 16]},
        ]);
        let b = part_boxes(&parts, [16, 16], &["legs".into()], [16, 32], [64, 128]).unwrap();
        assert_eq!(b, vec![[0, 64, 64, 64]]);
        let b = part_boxes(&parts, [16, 16], &["1".into()], [16, 32], [64, 128]).unwrap();
        assert_eq!(b, vec![[0, 0, 64, 64]]);
        let e = part_boxes(&parts, [16, 16], &["tail".into()], [16, 32], [64, 128])
            .unwrap_err()
            .to_string();
        assert!(e.contains("1 (head), 2 (legs)"), "{e}");
        assert!(part_boxes(&Value::Null, [16, 16], &["1".into()], [16, 32], [64, 128]).is_err());
    }

    /// A colour of the original names its pixels, scaled to the
    /// candidate's size, within NEAR on each channel.
    #[test]
    fn a_colour_of_the_original_is_a_region() {
        assert_eq!(colour_of("ff0000").unwrap(), ([255, 0, 0], 24));
        assert_eq!(colour_of("00ff00:4").unwrap(), ([0, 255, 0], 4));
        assert!(colour_of("ff0000,00ff00").is_err());
        assert!(colour_of("ff0000:x").is_err());
        let mut orig = Rgba::new(2, 1);
        orig.set(0, 0, [250, 10, 0, 255]);
        orig.set(1, 0, [0, 0, 255, 255]);
        let m = colour_mask(&orig, &[([255, 0, 0], 24)], 4, 2);
        assert_eq!(m, vec![true, true, false, false, true, true, false, false]);
        assert!(
            colour_mask(&orig, &[([255, 0, 0], 2)], 4, 2)
                .iter()
                .all(|b| !b)
        );
    }

    /// The prompt says what each reference is and carries the owner's open
    /// note; the body sends the source first, then each reference by tag.
    #[test]
    fn the_call_sends_the_poses_own_references_after_the_source() {
        let tags = vec!["orig".to_owned(), "outline".to_owned(), "look".to_owned()];
        let p = prompt_of("the hand is open", &tags, Some("fewer fingers"));
        assert!(
            p.starts_with("the hand is open\n@source is the picture to change"),
            "{p}"
        );
        assert!(
            p.contains("@orig is the original sprite of this pose; @outline is its shape; @look"),
            "{p}"
        );
        assert!(
            p.ends_with("Change this from the picture before: fewer fingers."),
            "{p}"
        );
        assert_eq!(prompt_of("words", &[], None), "words");
        let boxes: Vec<String> = Vec::new();
        let e = Edit {
            game: "agame",
            theme: "alook",
            cell: "R01",
            from: None,
            boxes: &boxes,
            mask: None,
            keep_ground: true,
            words: "w",
            model: "ideogram_4_6",
            quality: "medium",
            count: 2,
            palette: None,
            redo: false,
            snap: true,
            parts: &[],
            colours: &[],
            element: false,
            result: None,
            task: None,
            credits: None,
            preview: None,
            run: None,
            api: "",
            poll_ms: 1,
        };
        let refs = vec![
            ("orig".to_owned(), vec![1u8]),
            ("outline".to_owned(), vec![2u8]),
        ];
        let b = body_of(
            &e,
            &Sending {
                prompt: &p,
                src_png: &[0],
                refs: &refs,
                mask_png: &[3],
            },
        );
        let sent = b["referenceImages"].as_array().unwrap();
        assert_eq!(sent.len(), 3, "the source, then the pose's two");
        assert!(
            sent.iter()
                .all(|r| r.get("tag").is_none() && r["uri"].is_string())
        );
        assert_eq!(b["promptText"], json!(p));
        assert!(
            b["maskUri"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }

    /// The references a pose's edit sends are the ones there: the piece,
    /// its outline, and the look pose's picked picture for a pose that
    /// takes its look from it.
    #[test]
    fn an_edit_finds_the_poses_own_references() {
        let run = tempfile::tempdir().unwrap();
        let run = run.path();
        fs::create_dir_all(run.join("pieces")).unwrap();
        assert!(edit_refs(run, "R01").is_empty());
        fs::write(run.join("pieces/R01.png"), figure().png()).unwrap();
        fs::write(run.join("pieces/R01.outline.png"), figure().png()).unwrap();
        let tags: Vec<String> = edit_refs(run, "R01").into_iter().map(|r| r.0).collect();
        assert_eq!(tags, ["orig", "outline"]);
    }

    /// GitHub issue 180: an element's edit starts from the candidate
    /// `--from` names, else its newest with a kept picture.
    #[test]
    fn an_elements_edit_starts_from_its_candidate() {
        let src = tempfile::tempdir().unwrap();
        let src = src.path();
        assert!(element_source(src, "lamp", None, None, false, true).is_err());
        // GitHub issue 498: with no candidate the edit starts from the file
        // the theme draws, which a paid edit keeps as the first candidate.
        let shipped = src.join("lamp.png");
        fs::write(&shipped, figure().png()).unwrap();
        let dry = element_source(src, "lamp", None, Some(&shipped), false, false).unwrap();
        assert_eq!(dry.1, shipped);
        assert!(element::candidates(src, "lamp").is_empty());
        let kept = element_source(src, "lamp", None, Some(&shipped), false, true).unwrap();
        assert_eq!((kept.0, kept.1.is_file()), (dry.0.clone(), true));
        let a = element::candidates(src, "lamp").remove(0);
        assert_eq!((a.round, a.model.as_str()), (1, "shipped"));
        let mut other = figure();
        other.set(0, 0, [0, 0, 0, 255]);
        let b = element::add_candidate(src, "lamp", &other.png(), element::Candidate::default())
            .unwrap();
        assert_eq!(
            element_source(src, "lamp", None, Some(&shipped), false, true)
                .unwrap()
                .0,
            b.sha256
        );
        // An adopted picture's edit starts from the file the theme draws.
        assert_eq!(
            element_source(src, "lamp", None, Some(&shipped), true, true)
                .unwrap()
                .0,
            dry.0
        );
        assert_eq!(
            element_source(src, "lamp", Some(&a.sha256[..8]), None, false, true)
                .unwrap()
                .0,
            a.sha256
        );
        assert!(element_source(src, "lamp", Some("zzzz"), None, false, true).is_err());
    }
}
