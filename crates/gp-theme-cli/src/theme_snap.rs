//! The snap after every image call (GitHub issue 181): a picture a model
//! made is held to the theme's palette and pixel grid, and stray pixels are
//! taken out, before it is kept as a candidate.
//!
//! - The theme's `palette` and `pixel_scale` are in its settings
//!   (THEME-src/theme.toml, `gp_theme_records::theme`). An actor may hold
//!   its pictures to a narrower `palette` of its own
//!   (`gp_theme_records::actor::Actor::palette`).
//! - No palette: no palette snap. No `pixel_scale` (or 1): no grid snap.
//!   With neither, nothing snaps and the picture is kept as the model made
//!   it.
//! - The steps, in order: every solid pixel that is not the ground goes to
//!   the palette's nearest colour; each `pixel_scale` square of pixels
//!   becomes one colour (the ground when half of it or more is ground,
//!   else its commonest colour); a lone art pixel whose eight neighbours
//!   are all one other colour takes that colour.
//! - The model's own output is kept as the candidate's raw picture,
//!   `poses/CELL/raw/SHA.png` of the home's run (not committed), named by
//!   the candidate's `raw` setting, so an earlier candidate can be snapped
//!   again later and the stage can show raw and snapped. The step is the
//!   candidate's `snap` setting, which the approved recipe keeps.
//! - `GP_SNAP=off` turns it off for one call; the candidate's `snap`
//!   setting says so. `gp theme pose edit --no-snap` does the same for an
//!   edit, where only the region's pixels are snapped.
//! - Every call that returns a picture goes through it (GitHub issue 288):
//!   a pose's whole frame, a section or box of a frame (`CELL#...`, kept
//!   under its frame's raw folder before it is stitched or pasted), an
//!   element's call (raw kept as `elements/ID/raw/SHA.png` of the run), a
//!   region edit, and a run's sheet, game picture and free picture
//!   (`sheet:`, `picture:`, `free:`; raw kept as `raw/CALL/SHA.png` of the
//!   run). A `ref:` call is not snapped: it makes a reference (a style
//!   board, a turnaround) that later calls are sent, no picture the theme
//!   draws, and those later calls' pictures are snapped. When the theme sets nothing to snap to, the `snap`
//!   setting says so and the candidate's picture is the model's own.
//! - `gp theme picture snap` snaps an earlier candidate again from its kept
//!   raw output (or its own picture, when nothing snapped it), to the
//!   theme's palette and grid as they are now: a new candidate, origin
//!   `snapped`, with the candidate's recipe and no call (GitHub issue 276).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;

/// The setting naming the raw picture's sha256.
pub(crate) const RAW: &str = "raw";
/// The setting saying the step that ran, or that it was off.
pub(crate) const STEP: &str = "snap";
/// The origin of a candidate snapped again from its raw output, with no
/// call (`gp theme picture snap`).
pub(crate) const ORIGIN: &str = gp_mcp::pose_hand::ORIGIN_SNAPPED;
/// The switch that turns the snap off for one call.
pub(crate) const OFF_VAR: &str = "GP_SNAP";

/// What a picture is snapped to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snap {
    pub palette: Vec<[u8; 3]>,
    /// Where the palette is from: `theme` or `actor NAME`.
    pub palette_from: String,
    pub scale: u32,
    /// The ground a picture is made on, kept out of the palette.
    pub ground: [u8; 3],
}

impl Snap {
    /// Whether it changes anything at all.
    pub fn is_none(&self) -> bool {
        self.palette.is_empty() && self.scale <= 1
    }

    /// The step as one line, the candidate's `snap` setting.
    pub fn line(&self, done: &Done) -> String {
        let mut parts = Vec::new();
        if !self.palette.is_empty() {
            parts.push(format!(
                "palette {} colours ({}): {} pixels",
                self.palette.len(),
                self.palette_from,
                done.palette
            ));
        }
        if self.scale > 1 {
            parts.push(format!("grid {}: {} pixels", self.scale, done.grid));
        }
        parts.push(format!("strays: {}", done.strays));
        parts.join("; ")
    }
}

/// How many pixels each step changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Done {
    pub palette: usize,
    pub grid: usize,
    pub strays: usize,
}

/// Whether the switch turns the snap off.
pub(crate) fn off(var: Option<std::ffi::OsString>) -> bool {
    var.is_some_and(|v| {
        let v = v.to_string_lossy().trim().to_ascii_lowercase();
        matches!(v.as_str(), "off" | "0" | "no" | "false")
    })
}

fn is_ground(p: [u8; 4], ground: [u8; 3]) -> bool {
    p[3] < 128 || (0..3).all(|i| p[i].abs_diff(ground[i]) <= 48)
}

/// `img` held to `s`: the palette, the grid, then the strays. A pixel
/// outside `mask` (when given) is left as it is.
pub(crate) fn snap(img: &Rgba, s: &Snap, mask: Option<&[bool]>) -> (Rgba, Done) {
    let mut out = img.clone();
    let mut done = Done::default();
    let inside = |k: usize| mask.is_none_or(|m| m.get(k).copied().unwrap_or(false));
    if !s.palette.is_empty() {
        let art: Vec<bool> = out
            .pixels
            .iter()
            .enumerate()
            .map(|(k, p)| inside(k) && !is_ground(*p, s.ground))
            .collect();
        done.palette = crate::theme_models::snap(&mut out, &s.palette, Some(&art));
    }
    let n = s.scale.max(1);
    if n > 1 {
        done.grid = grid(&mut out, n, s.ground, &inside);
    }
    done.strays = strays(&mut out, n, s.ground, &inside);
    (out, done)
}

/// Each `n` by `n` square one colour: the ground when half of it or more is
/// ground, else its commonest colour. How many pixels changed.
fn grid(img: &mut Rgba, n: u32, ground: [u8; 3], inside: &dyn Fn(usize) -> bool) -> usize {
    let (w, h) = (img.width, img.height);
    let mut changed = 0;
    for by in (0..h).step_by(n as usize) {
        for bx in (0..w).step_by(n as usize) {
            let ks: Vec<usize> = (by..(by + n).min(h))
                .flat_map(|y| (bx..(bx + n).min(w)).map(move |x| (y * w + x) as usize))
                .collect();
            if !ks.iter().all(|k| inside(*k)) {
                continue;
            }
            let (grounds, arts): (Vec<usize>, Vec<usize>) =
                ks.iter().partition(|k| is_ground(img.pixels[**k], ground));
            let pool = if grounds.len() * 2 >= ks.len() {
                grounds
            } else {
                arts
            };
            let mut count: HashMap<[u8; 4], usize> = HashMap::new();
            for k in &pool {
                *count.entry(img.pixels[*k]).or_default() += 1;
            }
            let Some(c) = count
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(c, _)| c)
            else {
                continue;
            };
            for k in ks {
                if img.pixels[k] != c {
                    img.pixels[k] = c;
                    changed += 1;
                }
            }
        }
    }
    changed
}

/// An art pixel of the grid (an `n` square) whose eight neighbours are all
/// one other colour takes that colour. How many pixels changed.
fn strays(img: &mut Rgba, n: u32, ground: [u8; 3], inside: &dyn Fn(usize) -> bool) -> usize {
    let (gw, gh) = (img.width / n, img.height / n);
    if gw < 3 || gh < 3 {
        return 0;
    }
    let at = |img: &Rgba, gx: u32, gy: u32| img.pixels[((gy * n) * img.width + gx * n) as usize];
    let mut fills = Vec::new();
    for gy in 1..gh - 1 {
        for gx in 1..gw - 1 {
            let me = at(img, gx, gy);
            if is_ground(me, ground) || !inside(((gy * n) * img.width + gx * n) as usize) {
                continue;
            }
            let first = at(img, gx - 1, gy - 1);
            if first == me {
                continue;
            }
            let all = (0..3u32).all(|dy| {
                (0..3u32)
                    .all(|dx| (dx == 1 && dy == 1) || at(img, gx + dx - 1, gy + dy - 1) == first)
            });
            if all {
                fills.push((gx, gy, first));
            }
        }
    }
    let mut changed = 0;
    for (gx, gy, c) in fills {
        for y in gy * n..(gy + 1) * n {
            for x in gx * n..(gx + 1) * n {
                let k = (y * img.width + x) as usize;
                if inside(k) && img.pixels[k] != c {
                    img.pixels[k] = c;
                    changed += 1;
                }
            }
        }
    }
    changed
}

/// What the pictures of `cell` are snapped to: the theme's settings, the
/// palette of the actor whose pictures hold it when it has one. None when
/// the theme sets neither a palette nor a scale.
pub(crate) fn settings_for(
    src: &Path,
    cell: &str,
    ground: [u8; 3],
) -> Result<Option<Snap>, String> {
    let t = gp_theme_records::theme::read(src)?;
    let (actors, _) = gp_theme_records::actor::read_all(src);
    let own = actors
        .iter()
        .find(|a| !a.palette.is_empty() && a.pictures.iter().any(|p| p == cell));
    let (colours, from) = match own {
        Some(a) => (a.palette.clone(), format!("actor {}", a.name)),
        None => (t.palette.clone(), "theme".to_owned()),
    };
    let palette = if colours.is_empty() {
        Vec::new()
    } else {
        crate::theme_models::palette(&colours.join(","))
            .map_err(|e| format!("{}'s palette: {e}", from))?
    };
    let s = Snap {
        palette,
        palette_from: from,
        scale: t.pixel_scale.unwrap_or(1),
        ground,
    };
    Ok((!s.is_none()).then_some(s))
}

/// The theme's source folder of a home's run, when it is linked to one.
fn source_of(run: &Path) -> Option<PathBuf> {
    gp_mcp::pose::linked_source(run).and_then(|p| p.parent().map(Path::to_path_buf))
}

/// What a pose of a home's run is snapped to: None when the run is linked
/// to no theme source or the theme sets nothing.
pub(crate) fn for_run(run: &Path, cell: &str) -> Result<Option<Snap>, String> {
    let Some(src) = source_of(run) else {
        return Ok(None);
    };
    let ground = gp_mcp::layers::ground_of(run, cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1);
    settings_for(&src, cell, ground)
}

/// Keeps a picture's raw bytes in the home's run and gives their sha256.
pub(crate) fn keep_raw(run: &Path, cell: &str, png: &[u8]) -> Result<String, String> {
    keep_raw_in(&pose_raw_dir(run, cell), png)
}

/// Where a candidate's raw picture is kept in the home's run.
pub fn raw_path(run: &Path, cell: &str, sha: &str) -> PathBuf {
    pose_raw_dir(run, cell).join(format!("{sha}.png"))
}

/// Where an element's call keeps its raw pictures in the home's run.
pub(crate) fn element_raw_dir(run: &Path, id: &str) -> PathBuf {
    run.join("elements")
        .join(gp_mcp::pose::safe(id))
        .join("raw")
}

/// Where a pose's raw pictures are kept: a section or box of a frame
/// (`CELL#...`) under its frame's.
fn pose_raw_dir(run: &Path, cell: &str) -> PathBuf {
    let frame = cell.split('#').next().unwrap_or(cell);
    run.join("poses")
        .join(gp_mcp::pose::safe(frame))
        .join("raw")
}

/// The `snap` setting of a picture the theme snaps nothing of.
pub(crate) const NOTHING: &str =
    "none: the theme sets no palette or pixel_scale, so the picture is the model's own";

/// The step after an image call, run once on its downloaded output `out`
/// before it is kept as a candidate of `cell` (or pasted, for a section or
/// box of a frame): keeps the raw picture, writes the snapped one over
/// `out`, and records both in `settings`. Gives a line to say, or None
/// when the theme sets nothing to snap to (the `snap` setting says so). A
/// failure leaves the picture as the model made it and says why.
pub(crate) fn after_call(
    run: &Path,
    cell: &str,
    out: &Path,
    settings: &mut BTreeMap<String, String>,
) -> Option<String> {
    after_call_with(
        run,
        cell,
        out,
        settings,
        source_of(run),
        std::env::var_os(OFF_VAR),
    )
}

/// [`after_call`] for an element's call: its theme source is `src`, its
/// raw picture goes under [`element_raw_dir`] of `run`.
pub(crate) fn after_element_call(
    run: &Path,
    src: &Path,
    id: &str,
    out: &Path,
    settings: &mut BTreeMap<String, String>,
) -> Option<String> {
    let s = settings_for(src, id, gp_mcp::layers::GROUNDS[0].1);
    snap_out(
        &element_raw_dir(run, id),
        id,
        out,
        settings,
        s,
        std::env::var_os(OFF_VAR),
    )
}

/// The kinds of a run's call besides a pose's (`enhance:`) whose picture
/// is a theme's picture, so snapped: a sheet, a game picture, a free one.
/// A `ref:` is not among them (the module's doc).
pub(crate) const SNAPPED_CALLS: [&str; 3] = ["sheet:", "picture:", "free:"];

/// Where a run's other call (`sheet:ID`, `picture:ID`, `free:NAME`) keeps
/// its raw pictures.
pub(crate) fn call_raw_dir(run: &Path, call: &str) -> PathBuf {
    run.join("raw").join(gp_mcp::pose::safe(call))
}

/// [`after_call`] for a run's call that is no pose's ([`SNAPPED_CALLS`]):
/// snapped to the theme's palette and grid as a pose is, its raw picture
/// kept under [`call_raw_dir`]. None for a call of another kind.
pub(crate) fn after_run_call(
    run: &Path,
    call: &str,
    out: &Path,
    settings: &mut BTreeMap<String, String>,
) -> Option<String> {
    let name = SNAPPED_CALLS.iter().find_map(|k| call.strip_prefix(k))?;
    let s = match source_of(run) {
        Some(src) => settings_for(&src, name, gp_mcp::layers::GROUNDS[0].1),
        None => Ok(None),
    };
    snap_out(
        &call_raw_dir(run, call),
        call,
        out,
        settings,
        s,
        std::env::var_os(OFF_VAR),
    )
}

fn after_call_with(
    run: &Path,
    cell: &str,
    out: &Path,
    settings: &mut BTreeMap<String, String>,
    src: Option<PathBuf>,
    switch: Option<std::ffi::OsString>,
) -> Option<String> {
    let s = match src {
        Some(src) => {
            let frame = cell.split('#').next().unwrap_or(cell);
            let ground =
                gp_mcp::layers::ground_of(run, frame).unwrap_or(gp_mcp::layers::GROUNDS[0].1);
            settings_for(&src, frame, ground)
        }
        None => Ok(None),
    };
    snap_out(&pose_raw_dir(run, cell), cell, out, settings, s, switch)
}

/// The step on `out` with what the theme snaps to (`s`), the raw picture
/// kept in `raw_dir`.
fn snap_out(
    raw_dir: &Path,
    cell: &str,
    out: &Path,
    settings: &mut BTreeMap<String, String>,
    s: Result<Option<Snap>, String>,
    switch: Option<std::ffi::OsString>,
) -> Option<String> {
    let s = match s {
        Ok(Some(s)) => s,
        Ok(None) => {
            settings.insert(STEP.to_owned(), NOTHING.to_owned());
            return None;
        }
        Err(e) => return Some(format!("{cell}: not snapped: {e}")),
    };
    if off(switch) {
        settings.insert(STEP.to_owned(), format!("off ({OFF_VAR}=off)"));
        return Some(format!("{cell}: not snapped ({OFF_VAR}=off)"));
    }
    let snapped = (|| -> Result<String, String> {
        let bytes = fs::read(out).map_err(|e| format!("{}: {e}", out.display()))?;
        let img = Rgba::from_png(&bytes).map_err(|e| format!("{}: {e}", out.display()))?;
        let raw = keep_raw_in(raw_dir, &bytes)?;
        let (img, done) = snap(&img, &s, None);
        fs::write(out, img.png()).map_err(|e| format!("{}: {e}", out.display()))?;
        let line = s.line(&done);
        settings.insert(RAW.to_owned(), raw);
        settings.insert(STEP.to_owned(), line.clone());
        Ok(line)
    })();
    Some(match snapped {
        Ok(l) => format!(
            "{cell}: snapped ({l}); the raw output is kept, and gp theme picture snap snaps it again"
        ),
        Err(e) => format!("{cell}: not snapped: {e}"),
    })
}

/// Keeps a picture's raw bytes in `dir` and gives their sha256.
fn keep_raw_in(dir: &Path, png: &[u8]) -> Result<String, String> {
    let raw = gp_theme::format::sha256_hex(png);
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let keep = dir.join(format!("{raw}.png"));
    fs::write(&keep, png).map_err(|e| format!("{}: {e}", keep.display()))?;
    Ok(raw)
}

/// The raw output a candidate's call returned, and its sha256: the one
/// its `raw` setting names in `raw_dir`, or the candidate's own picture
/// (`own`) when the snap step found nothing to snap to. None when neither
/// is kept.
fn raw_of(
    settings: &BTreeMap<String, String>,
    raw_dir: &Path,
    own: &Path,
    own_sha: &str,
) -> Option<(Vec<u8>, String)> {
    if let Some(raw) = settings.get(RAW).filter(|r| !r.is_empty()) {
        return fs::read(raw_dir.join(format!("{raw}.png")))
            .ok()
            .map(|b| (b, raw.clone()));
    }
    if settings.get(STEP).map(String::as_str) == Some(NOTHING) {
        return fs::read(own).ok().map(|b| (b, own_sha.to_owned()));
    }
    None
}

/// Why a candidate cannot be snapped again.
fn no_raw(id: &str, round: u32, sha: &str) -> anyhow::Error {
    anyhow!(
        "{id}'s candidate r{round} {} keeps no raw output: it was made before gp kept one, or by hand, or with the snap off, so there is nothing to snap again",
        &sha[..sha.len().min(12)]
    )
}

/// `gp theme picture snap` of a pose (GitHub issues 181 and 276): the
/// candidate's kept raw output snapped to `s`, today's palette and grid,
/// kept as a new candidate (origin `snapped`, `from` the candidate) with
/// the candidate's recipe, and no call. An edit's is snapped inside its
/// kept mask alone. Without `write`, what it would do.
pub(crate) fn again_pose(
    run: &Path,
    cell: &str,
    candidate: Option<&str>,
    s: &Snap,
    write: bool,
) -> Result<Outcome> {
    let c = gp_mcp::pose_hand::named(run, cell, candidate).map_err(|e| anyhow!("{e}"))?;
    let own = gp_mcp::pose::picture(run, cell, &c.sha256);
    let (bytes, raw) = raw_of(&c.settings, &pose_raw_dir(run, cell), &own, &c.sha256)
        .ok_or_else(|| no_raw(cell, c.round, &c.sha256))?;
    let img = Rgba::from_png(&bytes).map_err(|e| anyhow!("{cell}'s raw output: {e}"))?;
    let mask = c
        .settings
        .get("mask")
        .filter(|_| c.settings.contains_key("edit_of"))
        .map(|m| {
            Rgba::load(&run.join("kept").join(format!("{m}.png")))
                .map(|k| crate::theme_pose_edit::mask_from(&k))
                .map_err(|_| anyhow!("{cell}: the edit's mask {m} is not kept in the run"))
        })
        .transpose()?;
    let (snapped, done) = snap(&img, s, mask.as_deref());
    let line = s.line(&done);
    let mut text = format!(
        "{cell}: candidate r{} {} snapped again from its raw output {} ({line}), with no call\n",
        c.round,
        &c.sha256[..c.sha256.len().min(12)],
        &raw[..raw.len().min(12)],
    );
    if !write {
        text.push_str("nothing was written: give --write\n");
        return Ok(Outcome::ok(
            json!({"cell": cell, "from": c.sha256, "raw": raw, "snap": line, "written": false}),
            text,
        ));
    }
    keep_raw(run, cell, &bytes).map_err(|e| anyhow!(e))?;
    let mut base = c.clone();
    base.settings.insert(RAW.to_owned(), raw.clone());
    base.settings.insert(STEP.to_owned(), line.clone());
    let hand = gp_mcp::pose_hand::Hand {
        origin: ORIGIN.to_owned(),
        from: Some(base),
        steps: Vec::new(),
        file: String::new(),
    };
    let n = gp_mcp::pose_hand::add(run, cell, &snapped.png(), &hand).map_err(|e| anyhow!("{e}"))?;
    text.push_str(&format!(
        "written: candidate r{} {}, origin {}; APPROVE takes it\n",
        n.round,
        &n.sha256[..12],
        n.origin
    ));
    Ok(Outcome::ok(
        json!({"cell": cell, "from": c.sha256, "raw": raw, "snap": line, "candidate": n.sha256, "round": n.round, "written": true}),
        text,
    ))
}

/// [`again_pose`] for an element's candidate: its raw output is kept in
/// `run` ([`element_raw_dir`]), and the new candidate is built by the
/// record's steps.
pub(crate) fn again_element(
    f: &crate::theme_element::Folders,
    run: &Path,
    id: &str,
    candidate: Option<&str>,
    s: &Snap,
    write: bool,
) -> Result<Outcome> {
    let all = gp_mcp::element::candidates(&f.src, id);
    let c = match candidate.map(str::trim).filter(|w| !w.is_empty()) {
        None => all.last(),
        Some(w) => match w.strip_prefix('r').and_then(|n| n.parse::<u32>().ok()) {
            Some(n) => all.iter().find(|c| c.round == n),
            None => all.iter().find(|c| c.sha256.starts_with(w)),
        },
    }
    .cloned()
    .ok_or_else(|| anyhow!("element {id} has no such candidate"))?;
    let own = gp_mcp::element::kept_path(&f.src, &c.sha256);
    let (bytes, raw) = raw_of(&c.settings, &element_raw_dir(run, id), &own, &c.sha256)
        .ok_or_else(|| no_raw(id, c.round, &c.sha256))?;
    let img = Rgba::from_png(&bytes).map_err(|e| anyhow!("{id}'s raw output: {e}"))?;
    let (snapped, done) = snap(&img, s, None);
    let line = s.line(&done);
    let mut text = format!(
        "{id}: candidate r{} {} snapped again from its raw output {} ({line}), with no call\n",
        c.round,
        &c.sha256[..c.sha256.len().min(12)],
        &raw[..raw.len().min(12)],
    );
    if !write {
        text.push_str("nothing was written: give --write\n");
        return Ok(Outcome::ok(
            json!({"element": id, "from": c.sha256, "raw": raw, "snap": line, "written": false}),
            text,
        ));
    }
    keep_raw_in(&element_raw_dir(run, id), &bytes).map_err(|e| anyhow!(e))?;
    let mut settings = c.settings.clone();
    settings.insert(RAW.to_owned(), raw.clone());
    settings.insert(STEP.to_owned(), line.clone());
    let n = crate::theme_element_item::add_snapped(f, id, &c, &snapped.png(), settings)?;
    text.push_str(&format!(
        "written: candidate r{} {}, origin {}; gp theme element approve takes it\n",
        n.round,
        &n.sha256[..12],
        n.origin
    ));
    Ok(Outcome::ok(
        json!({"element": id, "from": c.sha256, "raw": raw, "snap": line, "candidate": n.sha256, "round": n.round, "written": true}),
        text,
    ))
}

/// What the theme snaps a picture to, or why there is nothing.
pub(crate) fn needed(s: Result<Option<Snap>, String>) -> Result<Snap> {
    match s {
        Ok(Some(s)) => Ok(s),
        Ok(None) => bail!(
            "the theme sets no palette or pixel_scale (its theme.toml), so there is nothing to snap to"
        ),
        Err(e) => bail!("{e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: [u8; 3] = [255, 0, 255];

    fn pic(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.pixels[(y * w + x) as usize] = f(x, y);
            }
        }
        img
    }

    fn snap_of(palette: &[[u8; 3]], scale: u32) -> Snap {
        Snap {
            palette: palette.to_vec(),
            palette_from: "theme".into(),
            scale,
            ground: G,
        }
    }

    /// GitHub issue 181: every art pixel goes to the palette's nearest
    /// colour and the ground stays the ground.
    #[test]
    fn the_palette_holds_the_art_and_leaves_the_ground() {
        let img = pic(4, 1, |x, _| match x {
            0 => [250, 5, 250, 255],
            1 => [200, 10, 10, 255],
            2 => [20, 20, 190, 255],
            _ => [0, 0, 0, 0],
        });
        let (out, done) = snap(&img, &snap_of(&[[255, 0, 0], [0, 0, 255]], 1), None);
        assert_eq!(out.pixels[0], [250, 5, 250, 255]);
        assert_eq!(out.pixels[1], [255, 0, 0, 255]);
        assert_eq!(out.pixels[2], [0, 0, 255, 255]);
        assert_eq!(out.pixels[3], [0, 0, 0, 0]);
        assert_eq!(done.palette, 2);
    }

    /// Each square of the scale is one colour: its commonest, or the
    /// ground when half of it is ground.
    #[test]
    fn the_grid_makes_each_square_one_colour() {
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let mag = [255, 0, 255, 255];
        // Left square: three red, one blue. Right square: two ground.
        let img = pic(4, 2, |x, y| match (x, y) {
            (1, 1) => blue,
            (0..=1, _) => red,
            (2, 0) | (3, 1) => mag,
            _ => blue,
        });
        let (out, done) = snap(&img, &snap_of(&[], 2), None);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(out.pixels[y * 4 + x], red, "{x},{y}");
        }
        for (x, y) in [(2, 0), (3, 0), (2, 1), (3, 1)] {
            assert_eq!(out.pixels[y * 4 + x], mag, "{x},{y}");
        }
        assert_eq!(done.grid, 3);
    }

    /// A lone pixel in a field of one colour takes that colour; one at the
    /// figure's edge stays.
    #[test]
    fn a_stray_pixel_takes_its_neighbours_colour() {
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let img = pic(5, 5, |x, y| {
            if (x, y) == (2, 2) || (x, y) == (0, 0) {
                blue
            } else {
                red
            }
        });
        let (out, done) = snap(&img, &snap_of(&[], 1), None);
        assert_eq!(out.pixels[12], red);
        assert_eq!(out.pixels[0], blue);
        assert_eq!(done.strays, 1);
    }

    /// Only the mask's pixels change.
    #[test]
    fn a_mask_keeps_the_rest_as_it_is() {
        let img = pic(2, 1, |_, _| [200, 10, 10, 255]);
        let mask = [true, false];
        let (out, _) = snap(&img, &snap_of(&[[255, 0, 0]], 1), Some(&mask));
        assert_eq!(out.pixels[0], [255, 0, 0, 255]);
        assert_eq!(out.pixels[1], [200, 10, 10, 255]);
    }

    fn theme_src(toml: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join("theme.toml"),
            format!("format = \"gp-theme 1\"\n{toml}"),
        )
        .unwrap();
        d
    }

    /// No palette, no palette snap; no scale, no grid; neither, nothing.
    /// An actor's own palette is used for its pictures.
    #[test]
    fn the_settings_say_what_snaps() {
        let none = theme_src("");
        assert_eq!(settings_for(none.path(), "Y01", G).unwrap(), None);
        let scale = theme_src("pixel_scale = 4\n");
        let s = settings_for(scale.path(), "Y01", G).unwrap().unwrap();
        assert!(s.palette.is_empty());
        assert_eq!(s.scale, 4);
        let both = theme_src("palette = [\"ff0000\", \"0000ff\"]\npixel_scale = 2\n");
        let a = both.path().join("actors");
        fs::create_dir_all(&a).unwrap();
        fs::write(
            a.join("aguest.toml"),
            "format = \"gp-actor 1\"\nname = \"aguest\"\npictures = [\"Y02\"]\npalette = [\"00ff00\"]\n",
        )
        .unwrap();
        let t = settings_for(both.path(), "Y01", G).unwrap().unwrap();
        assert_eq!((t.palette.len(), t.palette_from.as_str()), (2, "theme"));
        let own = settings_for(both.path(), "Y02", G).unwrap().unwrap();
        assert_eq!(own.palette, vec![[0, 255, 0]]);
        assert_eq!(own.palette_from, "actor aguest");
    }

    /// After a call the raw output is kept, the snapped picture replaces
    /// it, and both are named in the candidate's settings; the switch
    /// turns it off and says so; an unlinked run snaps nothing.
    #[test]
    fn after_a_call_the_raw_is_kept_and_the_step_recorded() {
        let src = theme_src("palette = [\"ff0000\"]\n");
        let run = tempfile::tempdir().unwrap();
        let out = run.path().join("out.png");
        let raw_png = pic(2, 1, |_, _| [200, 10, 10, 255]).png();
        fs::write(&out, &raw_png).unwrap();
        let mut set = BTreeMap::new();
        let said = after_call_with(
            run.path(),
            "Y01",
            &out,
            &mut set,
            Some(src.path().into()),
            None,
        );
        assert!(said.unwrap().contains("snapped"));
        let raw = gp_theme::format::sha256_hex(&raw_png);
        assert_eq!(set[RAW], raw);
        assert!(
            set[STEP].contains("palette 1 colours (theme): 2 pixels"),
            "{}",
            set[STEP]
        );
        assert_eq!(
            fs::read(raw_path(run.path(), "Y01", &raw)).unwrap(),
            raw_png
        );
        let now = Rgba::from_png(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(now.pixels[0], [255, 0, 0, 255]);

        fs::write(&out, &raw_png).unwrap();
        let mut set = BTreeMap::new();
        let said = after_call_with(
            run.path(),
            "Y01",
            &out,
            &mut set,
            Some(src.path().into()),
            Some("off".into()),
        );
        assert!(said.unwrap().contains("GP_SNAP=off"));
        assert!(set[STEP].starts_with("off"));
        assert_eq!(fs::read(&out).unwrap(), raw_png);

        // Unlinked, nothing snaps, and the setting says the picture is the
        // model's own.
        let mut set = BTreeMap::new();
        assert_eq!(
            after_call_with(run.path(), "Y01", &out, &mut set, None, None),
            None
        );
        assert_eq!(set[STEP], NOTHING);
        assert!(!set.contains_key(RAW));
    }

    /// GitHub issue 276: a pose's candidate whose raw output was kept is
    /// snapped again to the palette given, as a new candidate with no
    /// call; one whose raw output was not kept is refused.
    #[test]
    fn a_poses_candidate_is_snapped_again_from_its_raw_output() {
        let run = tempfile::tempdir().unwrap();
        let run = run.path();
        fs::create_dir_all(run.join("poses")).unwrap();
        let raw_png = pic(4, 4, |x, _| {
            if x < 2 {
                [200, 10, 10, 255]
            } else {
                [255, 0, 255, 255]
            }
        })
        .png();
        let raw = keep_raw(run, "Y01", &raw_png).unwrap();
        let first = run.join("first.png");
        fs::write(&first, &raw_png).unwrap();
        let made = gp_mcp::pose::Made {
            model: "seedream5.5",
            credits: 4,
            outline: None,
            prompt: "a frog",
            refs: vec![],
        };
        let mut sent = gp_mcp::pose::Sent::default();
        sent.settings.insert(RAW.into(), raw.clone());
        sent.settings
            .insert(STEP.into(), "palette 1 colours (theme): 8 pixels".into());
        let c = gp_mcp::pose::add_candidate_sent(run, "Y01", &first, &made, Some(&sent)).unwrap();
        let o = again_pose(run, "Y01", None, &snap_of(&[[0, 0, 255]], 1), true).unwrap();
        let all = gp_mcp::pose::candidates(run, "Y01");
        assert_eq!(all.len(), 2, "{}", o.text);
        let n = &all[1];
        assert_eq!(
            (n.origin.as_str(), n.from.as_str()),
            (ORIGIN, c.sha256.as_str())
        );
        assert_eq!(
            (n.model.as_str(), n.prompt.as_str(), n.credits),
            ("seedream5.5", "a frog", 0)
        );
        assert_eq!(n.settings[RAW], raw);
        let p = Rgba::load(&gp_mcp::pose::picture(run, "Y01", &n.sha256)).unwrap();
        assert_eq!(p.get(0, 0), [0, 0, 255, 255]);
        assert_eq!(p.get(3, 0), [255, 0, 255, 255]);
        // An upload keeps no raw output.
        let up = gp_mcp::pose_hand::Hand {
            origin: gp_mcp::pose_hand::ORIGIN_UPLOADED.into(),
            ..Default::default()
        };
        let u = gp_mcp::pose_hand::add(run, "Y01", &pic(4, 4, |_, _| [1, 2, 3, 255]).png(), &up)
            .unwrap();
        let e = again_pose(
            run,
            "Y01",
            Some(&u.sha256),
            &snap_of(&[[0, 0, 255]], 1),
            true,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("keeps no raw output"), "{e}");
    }

    /// GitHub issue 276: a snap is by hand, so it doesn't answer the
    /// owner's open "request changes": the next call still carries their
    /// words.
    #[test]
    fn a_snap_leaves_the_owners_request_open() {
        let run = tempfile::tempdir().unwrap();
        let run = run.path();
        fs::create_dir_all(run.join("poses")).unwrap();
        let raw_png = pic(4, 4, |_, _| [200, 10, 10, 255]).png();
        let raw = keep_raw(run, "Y01", &raw_png).unwrap();
        let first = run.join("first.png");
        fs::write(&first, &raw_png).unwrap();
        let made = gp_mcp::pose::Made {
            model: "seedream5.5",
            credits: 4,
            outline: None,
            prompt: "a frog",
            refs: vec![],
        };
        let mut sent = gp_mcp::pose::Sent::default();
        sent.settings.insert(RAW.into(), raw);
        let c = gp_mcp::pose::add_candidate_sent(run, "Y01", &first, &made, Some(&sent)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let r = gp_mcp::pose_hand::request("Y01", &c, Some([4, 4]), Vec::new(), "Greener.", "page");
        gp_mcp::pose_hand::add_request(run, &r).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        again_pose(run, "Y01", None, &snap_of(&[[0, 0, 255]], 1), true).unwrap();
        let all = gp_mcp::pose::candidates(run, "Y01");
        assert_eq!(all.len(), 2);
        assert!(gp_mcp::pose_hand::by_hand(&all[1]), "{:?}", all[1].origin);
        assert!(all[1].made_ms > r.at_ms);
        let w = gp_mcp::pose_hand::open_words(run, "Y01").expect("the request is open");
        assert!(w.contains("Greener."), "{w}");
    }
}
