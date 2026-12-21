//! `gp theme refit GAME THEME --scale N -o FOLDER`: a theme made again at
//! another scale into another folder, from what its run keeps, with its
//! approvals untouched (GitHub issue 228).
//!
//! `gp theme fit --large --scale N` fits at any scale, and leaves every
//! approved pose as it is, so on a theme whose poses are approved it has
//! nothing to fit. An approval fits its pose before it marks it approved.
//! This command does that fit again for each approved pose, at the new
//! scale, into a copy of the theme:
//!
//! 1. The theme's folder is copied whole into FOLDER.
//! 2. Each approved pose's picked picture is pasted into its cell of a
//!    sheet of the command's own (a temporary folder), as APPROVE pastes
//!    it into the run's, and fitted into FOLDER with `--only CELL` under
//!    the bank APPROVE would give it. The poses go in the order they were
//!    approved. A sheet drawn at fewer pixels a game pixel than the new
//!    scale is made larger in that temporary copy, so the picked picture
//!    keeps its detail.
//! 3. Each element record that is a prompt's kept result brought to a size
//!    by gp's own steps, and that feeds a sprite's line, is built again
//!    with its sizes times N over the theme's scale, when its kept result
//!    is large enough.
//! 4. Every other picture stays as it was copied. FOLDER/refit.txt lists
//!    each picture: fitted, built again, or stayed and why.
//! 5. `gp theme look check` is run on the theme as it was and on FOLDER,
//!    and what FOLDER's says that the theme's does not is printed.
//!
//! The run folder, the theme's folder and the source folder are only
//! read. No call to a model is made and no script is run.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::element::{self, Record, Source, Step};
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_fit_large::{MADE_FROM, MadeKind};

/// The list FOLDER keeps of what was made at the new scale and what
/// stayed.
pub(crate) const LIST_FILE: &str = "refit.txt";
const LIST_FORMAT: &str = "gp-refit 1";
/// The most a sheet is enlarged in the temporary copy.
const ENLARGE_MOST: u32 = 8;
/// The largest scale taken.
const SCALE_MOST: u32 = 16;

/// What the command was asked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Refit<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub scale: u32,
    pub out: &'a Path,
    /// The run folder, in place of the home's.
    pub run: Option<&'a Path>,
    /// The theme's folder (the one holding `theme/`), in place of the
    /// page's copy.
    pub theme_dir: Option<&'a Path>,
    /// The theme's source folder, in place of GAME/themes/THEME-src.
    pub src: Option<&'a Path>,
    /// The approved poses to fit, by cell; empty for every one. A pose not
    /// named keeps the pictures the theme has.
    pub only: &'a [String],
    pub dry_run: bool,
}

/// An approved pose to fit again.
#[derive(Debug, Clone)]
struct Pose {
    cell: String,
    sheet: String,
    sha: String,
    picture: PathBuf,
    /// The cell's first game picture, which says its bank when banked.
    first: String,
}

/// An approved pose that is not fitted: its cell and why.
type Left = (String, String);

/// The folders the command reads, each found once.
struct Places {
    run: PathBuf,
    theme: PathBuf,
    src: Option<PathBuf>,
    game: PathBuf,
    /// The folders an approval of this theme fits into.
    approvals: Vec<PathBuf>,
}

/// `p` with its links followed as far as it exists, and the rest as given.
fn whole(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut at = abs.as_path();
    loop {
        if let Ok(c) = at.canonicalize() {
            let mut out = c;
            for r in rest.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (at.parent(), at.components().next_back()) {
            (Some(parent), Some(Component::Normal(n))) => {
                rest.push(n.to_owned());
                at = parent;
            }
            _ => return abs,
        }
    }
}

/// Why FOLDER can't be written, or none.
fn refused(a: &Refit, p: &Places) -> Option<String> {
    if a.scale == 0 || a.scale > SCALE_MOST {
        return Some(format!(
            "--scale {}: a scale is 1 to {SCALE_MOST}, the pixels of a picture to a game pixel",
            a.scale
        ));
    }
    let out = whole(a.out);
    let run = whole(&p.run);
    let theme = whole(&p.theme);
    if p.approvals.iter().any(|d| whole(d) == out) || out == theme {
        return Some(format!(
            "{} is the folder approvals of {} write to: a refit goes into a folder of its own, and the theme stays as it is",
            a.out.display(),
            a.theme
        ));
    }
    if out.starts_with(&run) || run.starts_with(&out) {
        return Some(format!(
            "{} is inside the run folder {}, or holds it: the run is only read",
            a.out.display(),
            p.run.display()
        ));
    }
    if out.starts_with(&theme) || theme.starts_with(&out) {
        return Some(format!(
            "{} is inside the theme's folder {}, or holds it: the theme is only read",
            a.out.display(),
            p.theme.display()
        ));
    }
    if let Some(src) = &p.src {
        let src = whole(src);
        if out.starts_with(&src) || src.starts_with(&out) {
            return Some(format!(
                "{} is inside the theme's source folder {}, or holds it: the source is only read",
                a.out.display(),
                src.display()
            ));
        }
    }
    if fs::read_dir(&out).is_ok_and(|mut d| d.next().is_some()) {
        return Some(format!(
            "{} has files in it: give a folder that is empty or not there yet",
            a.out.display()
        ));
    }
    if out.is_file() {
        return Some(format!("{} is a file", a.out.display()));
    }
    None
}

/// The enhance record of a cell this command pastes, at `to` in the
/// sheets it fits from: the run's own (`from`) when the run keeps it, else
/// an empty one. The fit asks that file whether a cell holds a pasted
/// picture, and every cell here does: this command pasted it. The run's
/// file is in a home alone, so a run read from a games checkout has none,
/// and without one the fit cut each picture as a sheet's own drawing
/// (GitHub issue 317).
fn pasted_record(from: &Path, to: &Path) -> Result<()> {
    if from.is_file() {
        fs::copy(from, to).with_context(|| format!("copying {}", from.display()))?;
    } else {
        fs::write(to, "{}\n").with_context(|| format!("writing {}", to.display()))?;
    }
    Ok(())
}

/// The run, the theme, its source and the game's folder.
fn places(paths: &Paths, a: &Refit) -> Result<Places> {
    for (what, name) in [("game", a.game), ("theme", a.theme)] {
        if name.is_empty() || pose::safe(name) != name {
            bail!("{name:?} is no {what}'s name");
        }
    }
    let home_run = pose::run_dir(&paths.home, a.game, a.theme);
    // The pose run the theme's source keeps: what a checkout of the games
    // repo has when this home never ran the theme.
    let kept_run = a
        .src
        .map(Path::to_owned)
        .or_else(|| {
            crate::theme_template::games_root().map(|g| {
                g.join(a.game)
                    .join("themes")
                    .join(format!("{}-src", a.theme))
            })
        })
        .map(|s| pose::source_run(&s))
        .filter(|d| d.is_dir());
    let run = match a.run {
        Some(r) => r.to_owned(),
        None if home_run.is_dir() => home_run,
        None => kept_run.unwrap_or(home_run),
    };
    if !run.is_dir() {
        bail!(
            "{} is not there: no run of that theme in this home, and its source folder keeps none (pose-run)",
            run.display()
        );
    }
    let args = crate::theme_pose_editor::enhance_args(&run).ok();
    let (page, _) = crate::theme_pose_editor::approve_target(paths, a.game, a.theme);
    let approvals: Vec<PathBuf> = page
        .iter()
        .cloned()
        .chain(args.as_ref().and_then(|x| x.theme.clone()))
        .collect();
    let theme = match a.theme_dir {
        Some(d) => d.to_owned(),
        None => approvals.first().cloned().unwrap_or_else(|| {
            let home = gp_cli_kit::journeys::themes_root(&paths.home).join(a.theme);
            // With no copy in this home, the theme as the games checkout
            // has it.
            crate::theme_template::games_root()
                .map(|g| g.join(a.game).join("themes").join(a.theme))
                .filter(|d| !home.is_dir() && d.join("theme").join("art.txt").is_file())
                .unwrap_or(home)
        }),
    };
    if !theme.join("theme").join("art.txt").is_file() {
        bail!(
            "{} has no theme/art.txt: it is no large-art theme's folder (give it with --theme-dir)",
            theme.display()
        );
    }
    let games = crate::theme_template::games_root();
    let game = args
        .as_ref()
        .map(|x| x.game.clone())
        .filter(|g| g.is_dir())
        .or_else(|| games.as_ref().map(|g| g.join(a.game)).filter(|g| g.is_dir()))
        .ok_or_else(|| {
            anyhow!(
                "the game's folder was not found: the run keeps none (poses/enhance.json) and no games checkout holds {} (GP_GAMES_DIR)",
                a.game
            )
        })?;
    let src = a.src.map(Path::to_owned).or_else(|| {
        games
            .map(|g| {
                g.join(a.game)
                    .join("themes")
                    .join(format!("{}-src", a.theme))
            })
            .filter(|d| d.is_dir())
    });
    Ok(Places {
        run,
        theme,
        src,
        game,
        approvals,
    })
}

/// The approved poses of the run in the order they were approved, and
/// each approved pose that can't be fitted with why.
fn poses(run: &Path) -> Result<(Vec<Pose>, Vec<Left>)> {
    let manifest = crate::theme_sheet::Manifest::load(&run.join("sheets"))?;
    let mut found: Vec<(u64, usize, Pose)> = Vec::new();
    let mut left = Vec::new();
    let mut n = 0usize;
    for s in &manifest.sheets {
        for c in &s.cells {
            n += 1;
            let Some(r) = pose::read(run, &c.cell).filter(|r| r.approved) else {
                continue;
            };
            if !c.only.is_empty() {
                left.push((
                    c.cell.clone(),
                    "a part of its picture: no fit writes it, an element record builds the file the theme lays there".to_owned(),
                ));
                continue;
            }
            let picture = [
                pose::picture(run, &c.cell, &r.picked),
                run.join("kept")
                    .join(format!("{}.png", pose::safe(&r.picked))),
            ]
            .into_iter()
            .find(|f| f.is_file());
            let Some(picture) = picture else {
                left.push((
                    c.cell.clone(),
                    format!(
                        "its picked picture {} is not in the run folder",
                        pose::sha12(&r.picked)
                    ),
                ));
                continue;
            };
            if crate::theme_generate::paste_of(run, &c.cell).is_none() {
                left.push((
                    c.cell.clone(),
                    "its record keeps no place in a sheet (poses/CELL/frame.json)".to_owned(),
                ));
                continue;
            }
            let first = c
                .parts
                .first()
                .map(|p| p.picture.clone())
                .or_else(|| c.pictures.iter().flatten().next().cloned())
                .unwrap_or_default();
            found.push((
                r.approved_ms,
                n,
                Pose {
                    cell: c.cell.clone(),
                    sheet: s.id.clone(),
                    sha: r.picked.clone(),
                    picture,
                    first,
                },
            ));
        }
    }
    found.sort_by_key(|(ms, n, _)| (*ms, *n));
    Ok((found.into_iter().map(|(_, _, p)| p).collect(), left))
}

/// The sheets of the run as the temporary copy has them: each sheet that
/// holds a pose to fit and is drawn at fewer pixels a game pixel than
/// `scale` made larger by a whole number, its cells' places with it. The
/// text of sheets.json, and how many times larger each sheet is.
fn larger_sheets(
    run: &Path,
    poses: &[Pose],
    scale: u32,
) -> Result<(String, BTreeMap<String, u32>)> {
    let cells: BTreeSet<&str> = poses.iter().map(|p| p.cell.as_str()).collect();
    larger_sheets_of(run, &cells, scale)
}

/// [`larger_sheets`] for the cells named.
fn larger_sheets_of(
    run: &Path,
    cells: &BTreeSet<&str>,
    scale: u32,
) -> Result<(String, BTreeMap<String, u32>)> {
    let f = pose::real(&run.join("sheets").join(crate::theme_sheet::SHEETS_FILE));
    let mut v: Value = serde_json::from_str(
        &gp_theme_records::sheets::read_text(&f).map_err(|e| anyhow::anyhow!("reading {e}"))?,
    )
    .with_context(|| format!("{}", f.display()))?;
    let mut times = BTreeMap::new();
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    for s in v["sheets"].as_array_mut().into_iter().flatten() {
        // The fewest pixels a game pixel any of its poses to fit is drawn
        // at: a tall figure's cell is drawn smaller than the sheet's scale.
        let mut per = num(&s["scale"]);
        for c in s["cells"].as_array().into_iter().flatten() {
            if !c["cell"].as_str().is_some_and(|id| cells.contains(id)) {
                continue;
            }
            let (body, size) = (num(&c["body"][2]), num(&c["size"][0]));
            if body > 0.0 && size > 0.0 {
                per = per.min(body / size);
            }
        }
        let k = if per > 0.0 {
            ((f64::from(scale) / per).ceil() as u32).clamp(1, ENLARGE_MOST)
        } else {
            1
        };
        if let Some(id) = s["id"].as_str() {
            times.insert(id.to_owned(), k);
        }
        if k == 1 {
            continue;
        }
        let by = |v: &mut Value| {
            if let Some(n) = v.as_u64() {
                *v = json!(n * u64::from(k));
            }
        };
        let each = |v: &mut Value| {
            for n in v.as_array_mut().into_iter().flatten() {
                by(n);
            }
        };
        by(&mut s["scale"]);
        each(&mut s["size"]);
        for c in s["cells"].as_array_mut().into_iter().flatten() {
            for key in ["rect", "body", "keep"] {
                if c.get(key).is_some() {
                    each(&mut c[key]);
                }
            }
            if c.get("baseline").is_some() {
                by(&mut c["baseline"]);
            }
        }
    }
    Ok((v.to_string(), times))
}

/// The sheets folder an approval fits one pose from when the theme is drawn
/// at more pixels a game pixel than the pose's sheet (GitHub issue 228): a
/// temporary copy of the run's sheets plan with that sheet made larger by a
/// whole number, as [`larger_sheets`] makes it, the sheet empty but for
/// `picture` pasted into the pose's cell, the cell's enhance record and the
/// run's make-again list beside it. None when the sheet is drawn at the
/// theme's scale or over, or the pose keeps no frame: the fit then reads the
/// run's own sheets, as before. The run's sheets are not changed here.
pub fn sheets_at_scale(
    run: &Path,
    cell: &str,
    picture: &Path,
    scale: u32,
) -> Result<Option<tempfile::TempDir>> {
    let cells = BTreeSet::from([cell]);
    let (text, times) = larger_sheets_of(run, &cells, scale)?;
    let run_sheets = run.join("sheets");
    let manifest = crate::theme_sheet::Manifest::load(&run_sheets)?;
    let Some(s) = manifest
        .sheets
        .iter()
        .find(|s| s.cells.iter().any(|c| c.cell == cell))
    else {
        return Ok(None);
    };
    let k = times.get(&s.id).copied().unwrap_or(1);
    if k <= 1 {
        return Ok(None);
    }
    let Some(mut paste) = crate::theme_generate::paste_of(run, cell) else {
        return Ok(None);
    };
    let work = tempfile::tempdir().context("a temporary folder for the sheet")?;
    let sheets = work.path().join("sheets");
    fs::create_dir_all(sheets.join("cells"))?;
    fs::write(sheets.join(crate::theme_sheet::SHEETS_FILE), text)?;
    let record = format!("{cell}.enhanced.json");
    pasted_record(
        &run_sheets.join("cells").join(&record),
        &sheets.join("cells").join(&record),
    )?;
    let again = pose::real(&run_sheets.join(crate::theme_fit_large::MAKE_AGAIN));
    if again.is_file() {
        fs::copy(&again, sheets.join(crate::theme_fit_large::MAKE_AGAIN))?;
    }
    let sheet = sheets.join(&s.out);
    if let Some(d) = sheet.parent() {
        fs::create_dir_all(d)?;
    }
    let mut blank = Rgba::new(s.size[0] * k, s.size[1] * k);
    blank.pixels.fill([255, 0, 255, 255]);
    fs::write(&sheet, blank.png())?;
    paste.sheet.clone_from(&sheet);
    crate::theme_generate::paste(picture, &paste)
        .with_context(|| format!("pasting {cell}'s picture into the larger sheet"))?;
    Ok(Some(work))
}

/// After a fit from [`sheets_at_scale`]'s folder: the theme's record names
/// the run's sheets again (`was` is its `sheets` line before the fit, else
/// the run's own), and the run keeps the make-again list the fit wrote.
pub fn after_fit_at_scale(run: &Path, sheets: &Path, theme: &Path, was: Option<&str>) {
    let rec = theme.join(MADE_FROM);
    if let Ok(now) = crate::theme_build::side_text(theme, MADE_FROM) {
        let line = was.map_or_else(
            || {
                format!(
                    "sheets {}",
                    run.join("sheets")
                        .join(crate::theme_sheet::SHEETS_FILE)
                        .display()
                )
            },
            str::to_owned,
        );
        let mut out = String::new();
        for l in now.lines() {
            let _ = writeln!(out, "{}", if l.starts_with("sheets ") { &line } else { l });
        }
        let _ = fs::write(&rec, out);
    }
    let again = sheets.join(crate::theme_fit_large::MAKE_AGAIN);
    if again.is_file() {
        let _ = fs::copy(
            &again,
            pose::real(&run.join("sheets").join(crate::theme_fit_large::MAKE_AGAIN)),
        );
    }
}

/// The `scale` line of the theme in `theme` (THEME/theme/art.txt, or
/// THEME/art.txt).
pub fn theme_scale(theme: &Path) -> Option<u32> {
    let t = theme.join("theme").join("art.txt");
    let f = if t.is_file() {
        t
    } else {
        theme.join("art.txt")
    };
    scale_of(&fs::read_to_string(f).ok()?)
}

/// Every file below `dir`, by its path from it with `/` between.
fn files_below(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        let mut names: Vec<_> = fs::read_dir(dir.join(rel))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for n in names {
            let r = if rel.is_empty() {
                n
            } else {
                format!("{rel}/{n}")
            };
            if dir.join(&r).is_dir() {
                walk(dir, &r, out);
            } else {
                out.push(r);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out
}

/// Copies the folder `from` whole to `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<usize> {
    let files = files_below(from);
    for rel in &files {
        let dst = to.join(rel);
        if let Some(d) = dst.parent() {
            fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
        }
        fs::copy(from.join(rel), &dst)
            .with_context(|| format!("copying {rel} to {}", dst.display()))?;
    }
    Ok(files.len())
}

/// The picture files below a theme's `theme/` folder with each one's
/// sha256.
fn pictures(theme: &Path) -> BTreeMap<String, String> {
    files_below(theme)
        .into_iter()
        .filter(|f| f.ends_with(".png"))
        .filter_map(|f| {
            let bytes = fs::read(theme.join(&f)).ok()?;
            Some((f, element::sha_of(&bytes)))
        })
        .collect()
}

/// A PNG's size as `W by H`, read from its header.
fn size_of(f: &Path) -> String {
    let dims = fs::File::open(f).ok().and_then(|file| {
        let r = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .ok()?;
        let i = r.info();
        Some((i.width, i.height))
    });
    match dims {
        Some((w, h)) => format!("{w}x{h}"),
        None => "?".to_owned(),
    }
}

/// art.txt's `scale`, when it says one.
fn scale_of(art: &str) -> Option<u32> {
    art.lines()
        .find_map(|l| l.trim_start().strip_prefix("scale "))
        .and_then(|n| n.trim().parse().ok())
}

/// art.txt's `#+ draw_scale`, when it says one: the scale the page draws
/// the theme at when none is picked.
fn draw_scale_of(art: &str) -> Option<u32> {
    art.lines()
        .find_map(|l| l.trim_start().strip_prefix("#+ draw_scale "))
        .and_then(|n| n.trim().parse().ok())
}

/// What a refit to `scale` makes of the scale the theme is drawn at when
/// none is picked, so the page shows the theme as it did: a `#+
/// draw_scale` line no larger than `scale` stays; one larger goes, since
/// a theme is drawn no larger than it is made; and a theme with no line
/// made larger gets one saying the scale it had, so the larger scale is a
/// pick on the Scale line. None: nothing to say.
fn draw_scale_at(art: &str, scale: u32) -> Option<u32> {
    match (draw_scale_of(art), scale_of(art)) {
        (Some(d), _) => Some(d).filter(|d| *d <= scale),
        (None, Some(was)) if was < scale => Some(was),
        _ => None,
    }
}

/// art.txt with its `scale` line saying `scale`, and its `#+ draw_scale`
/// line as [`draw_scale_at`] has it, under the `scale` line when new.
fn with_scale(art: &str, scale: u32) -> String {
    let draw = draw_scale_at(art, scale);
    let new_draw = draw.filter(|_| draw_scale_of(art).is_none());
    let mut out = String::new();
    let mut said = false;
    let scale_line = |out: &mut String| {
        let _ = writeln!(out, "scale {scale}");
        if let Some(d) = new_draw {
            let _ = writeln!(out, "#+ draw_scale {d}");
        }
    };
    for l in art.lines() {
        if l.trim_start().starts_with("scale ") {
            scale_line(&mut out);
            said = true;
        } else if l.trim_start().starts_with("#+ draw_scale") {
            if draw.is_some() {
                let _ = writeln!(out, "{l}");
            }
        } else {
            let _ = writeln!(out, "{l}");
            if l.trim() == "gp-art 1" && scale_of(art).is_none() {
                scale_line(&mut out);
                said = true;
            }
        }
    }
    if !said {
        scale_line(&mut out);
    }
    out
}

/// Whether an art.txt line a record's output feeds is a sprite's: drawn
/// at the theme's `scale`, in game pixels. A room's piece is not.
fn sprite_line(feed: &str) -> bool {
    let w: Vec<&str> = feed.split_whitespace().collect();
    match w.first() {
        Some(&("pic" | "also" | "timed")) => true,
        Some(&"#+") => matches!(w.get(1), Some(&("with" | "also" | "on" | "when" | "timed"))),
        _ => false,
    }
}

/// An element record with its sizes times `to` over `from`, or why it is
/// not built again at another scale.
fn scaled(r: &Record, from: u32, to: u32) -> Result<Record, String> {
    if r.steps.iter().any(|s| matches!(s, Step::Script { .. })) {
        return Err(
            "a script step makes it at the script's own size, and a refit runs no script"
                .to_owned(),
        );
    }
    let Source::Prompt(_) = &r.source else {
        return Err(match &r.source {
            Source::Adopted(_) => "an adopted picture: gp can't make it again",
            Source::Drawn(_) => "drawn by gp from shapes counted in whole pixels at its own size",
            _ => "made from other pictures of the theme by steps that count in their pixels",
        }
        .to_owned());
    };
    if r.outputs.is_empty() {
        return Err("its record names no output".to_owned());
    }
    if r.outputs
        .iter()
        .flat_map(|o| &o.feeds)
        .any(|f| !sprite_line(f))
    {
        return Err(
            "it feeds a line that is not a sprite's, and a room's pieces keep the rooms' own scale"
                .to_owned(),
        );
    }
    if r.outputs.iter().all(|o| o.feeds.is_empty()) {
        return Err("it feeds no line of art.txt".to_owned());
    }
    if !r
        .steps
        .iter()
        .any(|s| matches!(s, Step::Scale { .. } | Step::FitBox { .. }))
    {
        return Err("none of its steps sets a size".to_owned());
    }
    let grow = |n: u32, what: &str| -> Result<u32, String> {
        let m = u64::from(n) * u64::from(to);
        if m % u64::from(from) == 0 {
            u32::try_from(m / u64::from(from)).map_err(|_| format!("{what} is too large"))
        } else {
            Err(format!(
                "{what} {n} times {to}/{from} is no whole number of pixels"
            ))
        }
    };
    let grow2 = |s: [u32; 2], what: &str| Ok::<_, String>([grow(s[0], what)?, grow(s[1], what)?]);
    let move2 = |s: [i32; 2], what: &str| -> Result<[i32; 2], String> {
        let one = |n: i32| -> Result<i32, String> {
            let m = i64::from(n) * i64::from(to);
            if m % i64::from(from) == 0 {
                i32::try_from(m / i64::from(from)).map_err(|_| format!("{what} is too large"))
            } else {
                Err(format!(
                    "{what} {n} times {to}/{from} is no whole number of pixels"
                ))
            }
        };
        Ok([one(s[0])?, one(s[1])?])
    };
    let mut out = r.clone();
    let mut sized = false;
    for (i, s) in out.steps.iter_mut().enumerate() {
        let n = i + 1;
        match s {
            Step::Scale { size, .. } | Step::FitBox { size, .. } => {
                *size = grow2(*size, &format!("step {n}'s size"))?;
                sized = true;
            }
            Step::Pad { size, at, .. } => {
                *size = grow2(*size, &format!("step {n}'s size"))?;
                *at = move2(*at, &format!("step {n}'s place"))?;
                sized = true;
            }
            // A box cut from the result as it came back holds at any
            // scale: one cut after a size was set does not.
            Step::Cut { rect: Some(_), .. } if sized => {
                return Err(format!(
                    "step {n} cuts a box counted in pixels after a step set a size"
                ));
            }
            Step::Key { .. }
            | Step::Cut { .. }
            | Step::Flip { .. }
            | Step::Recolor { .. }
            | Step::Palette { .. } => {}
            other => {
                return Err(format!(
                    "step {n} ({}) counts in pixels of its own",
                    other.op()
                ));
            }
        }
    }
    for o in &mut out.outputs {
        o.size = grow2(o.size, "an output's size")?;
    }
    if let Source::Prompt(p) = &mut out.source
        && let Some(nudge) = &mut p.nudge
    {
        nudge.by = move2(nudge.by, "its nudge")?;
    }
    Ok(out)
}

/// What became of the element records.
#[derive(Default)]
struct Elements {
    /// Each record built again: its id and its outputs' files.
    built: Vec<(String, Vec<String>)>,
    /// By an output's file: the record's id and why it stays.
    left: BTreeMap<String, (String, String)>,
    /// Records that could not be read.
    problems: Vec<String>,
}

/// Builds again each element record that can be at `to` over `from`. Its
/// inputs are read from `theme` (a `theme/` folder), and with `write` its
/// outputs are written there.
fn elements(src: Option<&Path>, theme: &Path, from: u32, to: u32, write: bool) -> Elements {
    let mut out = Elements::default();
    let Some(src) = src.filter(|s| element::dir(s).is_dir()) else {
        return out;
    };
    let (records, problems) = element::read_all(src);
    out.problems = problems;
    let folders = crate::theme_element::Folders {
        theme: theme.to_owned(),
        src: src.to_owned(),
    };
    for r in &records {
        let stays = |out: &mut Elements, why: String| {
            for o in &r.outputs {
                out.left.insert(o.file.clone(), (r.id.clone(), why.clone()));
            }
        };
        let big = match scaled(r, from, to) {
            Ok(b) => b,
            Err(why) => {
                stays(&mut out, why);
                continue;
            }
        };
        let built = match crate::theme_element::build_record(&folders, &big, false) {
            crate::theme_element::Build::Built(b) => b,
            crate::theme_element::Build::Failed(e) => {
                stays(&mut out, format!("it could not be built: {e}"));
                continue;
            }
            _ => {
                stays(&mut out, "it was not run".to_owned());
                continue;
            }
        };
        // The picture each sizing step takes is at least as large as what
        // it makes, one way or the other: else the step would only blow
        // the kept result up.
        let mut small = None;
        let mut before = element::SOURCE.to_owned();
        for s in &big.steps {
            let taken = if s.on().is_empty() {
                before.clone()
            } else {
                s.on().to_owned()
            };
            if let Step::Scale { size, .. } | Step::FitBox { size, .. } = s
                && let Some(p) = built.pictures.get(&taken)
                && p.width < size[0]
                && p.height < size[1]
            {
                small = Some(format!(
                    "its kept result gives {}x{} where the record makes {}x{} at scale {to}: not large enough",
                    p.width, p.height, size[0], size[1]
                ));
                break;
            }
            if !s.name().is_empty() {
                before = s.name().to_owned();
            }
        }
        if let Some(why) = small {
            stays(&mut out, why);
            continue;
        }
        if write {
            let mut failed = None;
            for o in &big.outputs {
                let f = theme.join(&o.file);
                if let Some(d) = f.parent() {
                    let _ = fs::create_dir_all(d);
                }
                if let Err(e) = fs::write(&f, built.pictures[&o.from].png()) {
                    failed = Some(format!("{}: {e}", f.display()));
                    break;
                }
            }
            if let Some(why) = failed {
                stays(&mut out, format!("it could not be written: {why}"));
                continue;
            }
        }
        out.built.push((
            r.id.clone(),
            big.outputs.iter().map(|o| o.file.clone()).collect(),
        ));
    }
    out
}

/// What the theme's own files say of its pictures, for why one stays.
struct Stays {
    /// By a file: the first words of each art.txt line that names it.
    kinds: BTreeMap<String, BTreeSet<String>>,
    /// By a file: the game pictures its `pic` lines draw with it.
    names: BTreeMap<String, Vec<String>>,
    /// By a game picture: the cell made-from.txt or the sheets give it.
    cells: BTreeMap<String, String>,
    /// The game pictures made-from.txt says were placed.
    placed: BTreeSet<String>,
    stage: Option<String>,
    /// The poses fitted now.
    fitted: BTreeSet<String>,
    /// The approved poses not fitted, with why.
    left: BTreeMap<String, String>,
    /// The approved poses `--only` left out.
    skipped: BTreeSet<String>,
    /// By an output's file: its element record and why it stays.
    records: BTreeMap<String, (String, String)>,
    /// By a game picture: the pose fitted now whose fit named it and did
    /// not write it, and the fit's why.
    not_written: BTreeMap<String, (String, String)>,
    /// By a file: the pose fitted now whose fit wrote it. One that stayed
    /// was written with the bytes it had.
    wrote: BTreeMap<String, String>,
}

impl Stays {
    fn read(theme: &Path, run: &Path) -> Self {
        let art = fs::read_to_string(theme.join("art.txt")).unwrap_or_default();
        let made = crate::theme_build::side_text(theme, MADE_FROM).unwrap_or_default();
        let mut kinds: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for l in art.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let Some(at) = w.iter().position(|x| x.ends_with(".png")) else {
                continue;
            };
            let kind = match w.first() {
                Some(&"#+") => format!("#+ {}", w.get(1).copied().unwrap_or_default()),
                Some(&"#") | None => continue,
                Some(k) => (*k).to_owned(),
            };
            kinds.entry(w[at].to_owned()).or_default().insert(kind);
            if let Some(i) = w.iter().position(|x| *x == "pic")
                && let Some(n) = w.get(i + 1)
            {
                names
                    .entry(w[at].to_owned())
                    .or_default()
                    .push((*n).to_owned());
            }
        }
        let mut cells: BTreeMap<String, String> = BTreeMap::new();
        let mut placed = BTreeSet::new();
        for l in crate::theme_fit_large::made_lines(&made) {
            for n in &l.names {
                match &l.kind {
                    MadeKind::Cell { cell, .. } => {
                        cells.entry(n.clone()).or_insert_with(|| cell.clone());
                    }
                    MadeKind::Picture(_) => {}
                    _ => {
                        placed.insert(n.clone());
                    }
                }
            }
        }
        // A picture the record says nothing of is its cell's in the
        // sheets: a pose being made again has no line until it is
        // approved.
        if let Ok(m) = crate::theme_sheet::Manifest::load(&run.join("sheets")) {
            for c in m.sheets.iter().flat_map(|s| &s.cells) {
                for n in c
                    .parts
                    .iter()
                    .map(|p| &p.picture)
                    .chain(c.pictures.iter().flatten())
                {
                    cells.entry(n.clone()).or_insert_with(|| c.cell.clone());
                }
            }
        }
        Stays {
            kinds,
            names,
            cells,
            placed,
            stage: art
                .lines()
                .find_map(|l| l.trim_start().strip_prefix("stage "))
                .and_then(|s| s.split_whitespace().next())
                .map(str::to_owned),
            fitted: BTreeSet::new(),
            skipped: BTreeSet::new(),
            left: BTreeMap::new(),
            records: BTreeMap::new(),
            not_written: BTreeMap::new(),
            wrote: BTreeMap::new(),
        }
    }

    /// Why `file` stays: the kind of reason, which the counts go by, and
    /// the whole of it.
    fn why(&self, file: &str) -> (String, String) {
        let same = |s: &str| (s.to_owned(), s.to_owned());
        if let Some(cell) = self.wrote.get(file) {
            let kind = "its pose was fitted and its fit wrote the same picture";
            return (kind.to_owned(), format!("pose {cell}: {kind}"));
        }
        let Some(k) = self.kinds.get(file) else {
            return same("no line of art.txt draws it");
        };
        if k.iter()
            .all(|k| k == "stage_piece" || k.starts_with("#+ room") || k == "stage")
        {
            return same(&format!(
                "a room's piece: the rooms keep their own scale{}",
                self.stage
                    .as_ref()
                    .map(|s| format!(" (stage {s})"))
                    .unwrap_or_default()
            ));
        }
        if let Some((id, why)) = self.records.get(file) {
            return (why.clone(), format!("element {id}: {why}"));
        }
        let drawn = self.names.get(file).map_or(&[][..], Vec::as_slice);
        // A pose fitted now that named the picture and left it: the fit's
        // own words for why.
        for n in drawn {
            if let Some((cell, why)) = self.not_written.get(n) {
                let kind = "its pose was fitted and its fit did not write this file";
                return (kind.to_owned(), format!("pose {cell}: {kind}: {why}"));
            }
        }
        for n in drawn {
            let Some(cell) = self.cells.get(n) else {
                continue;
            };
            let kind = if self.left.contains_key(cell) {
                "its pose is approved and could not be fitted"
            } else if self.skipped.contains(cell) {
                "its pose is approved and --only did not name it"
            } else if self.fitted.contains(cell) {
                "its pose was fitted and did not write this file: the theme draws the picture from a file of its own, or another pose owns it"
            } else {
                "its pose is not approved, so it has no picked picture to fit"
            };
            let more = self
                .left
                .get(cell)
                .map(|w| format!(": {w}"))
                .unwrap_or_default();
            return (kind.to_owned(), format!("pose {cell}: {kind}{more}"));
        }
        if drawn.iter().any(|n| self.placed.contains(n)) {
            return same(
                "placed for its game picture by hand, by a script, or as a fit's copy of a part of a pose not fitted now",
            );
        }
        same(
            "laid over a sprite, or drawn for one, with no cell and no record gp builds at another size",
        )
    }
}

/// The bank the theme's record has a pose's pictures under: `Some(None)`
/// for plain names or a cell that names its own bank, `Some(Some(k))` for
/// `NAME@K` where the sheets say `NAME`, and none when the record has no
/// line for the cell. The cell's last line says it: a pose approved again
/// is written after its earlier fit.
fn recorded_bank(made: &str, cell: &str, first: &str) -> Option<Option<u8>> {
    if gp_look::board::split_banked(first).is_some() {
        return Some(None);
    }
    crate::theme_fit_large::made_lines(made)
        .into_iter()
        .filter(|l| matches!(&l.kind, MadeKind::Cell { cell: c, .. } if c == cell))
        .flat_map(|l| l.names)
        .filter_map(|n| {
            if n == first {
                Some(None)
            } else {
                gp_look::board::split_banked(&n)
                    .filter(|(base, _)| *base == first)
                    .map(|(_, k)| Some(k))
            }
        })
        .next_back()
}

/// By a game picture: the file its plain `pic` line draws, and the line.
fn pic_lines(art: &str) -> BTreeMap<String, (String, String)> {
    art.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next() == Some("pic"))
                .then(|| Some((w.next()?.to_owned(), (w.next()?.to_owned(), l.to_owned()))))
                .flatten()
        })
        .collect()
}

/// Puts back each `pic` line of `was` whose game picture `theme/art.txt`
/// now draws from another file: a picture the theme draws from a file of
/// its own (placed by hand or built by a record after its pose was
/// approved) stays the theme's. The fit's file goes when the theme never
/// had it and no line names it. The game pictures put back.
fn keep_own_lines(theme: &Path, was: &str, had: &BTreeMap<String, String>) -> Result<Vec<String>> {
    let path = theme.join("art.txt");
    let now = fs::read_to_string(&path)?;
    let old = pic_lines(was);
    let mut back = Vec::new();
    let mut files = Vec::new();
    let mut text = String::new();
    for l in now.lines() {
        let mut w = l.split_whitespace();
        let own = (w.next() == Some("pic"))
            .then(|| Some((w.next()?, w.next()?)))
            .flatten()
            .and_then(|(name, file)| {
                let (old_file, old_line) = old.get(name)?;
                (old_file != file).then(|| (name.to_owned(), file.to_owned(), old_line.clone()))
            });
        match own {
            Some((name, file, line)) => {
                let _ = writeln!(text, "{line}");
                back.push(name);
                files.push(file);
            }
            None => {
                let _ = writeln!(text, "{l}");
            }
        }
    }
    if back.is_empty() {
        return Ok(back);
    }
    fs::write(&path, &text)?;
    for f in files {
        if !had.contains_key(&f) && !text.split_whitespace().any(|w| w == f) {
            let _ = fs::remove_file(theme.join(&f));
        }
    }
    Ok(back)
}

/// `gp theme look check` of a theme folder, as its counts and its
/// findings that are problems, warnings or passes: `(problems, warnings,
/// each as "level: message")`.
fn checked(dir: &Path, game: &Path, paths: &Paths) -> Result<(u64, u64, Vec<String>), String> {
    let o = crate::theme_look::check_quiet(dir, game, paths).map_err(|e| format!("{e:#}"))?;
    let shown = whole(dir).display().to_string();
    let lines = o.json["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| matches!(f["level"].as_str(), Some("problem" | "warning" | "ok")))
        .map(|f| {
            format!(
                "{}: {}{}",
                f["level"].as_str().unwrap_or_default(),
                f["file"]
                    .as_str()
                    .map(|x| format!("{x}: "))
                    .unwrap_or_default(),
                f["message"]
                    .as_str()
                    .unwrap_or_default()
                    .replace(&shown, "THEME")
            )
        })
        .collect();
    Ok((
        o.json["problems"].as_u64().unwrap_or(0),
        o.json["warnings"].as_u64().unwrap_or(0),
        lines,
    ))
}

/// A theme's frame-checks.txt: each picture it checked, and whether it
/// fails a check.
fn frame_checks(theme: &Path) -> BTreeMap<String, bool> {
    crate::theme_build::side_text(theme, crate::theme_frame_checks::CHECKS_FILE)
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter(|l| !l.starts_with('#'))
        .filter_map(crate::theme_frame_checks::read_line)
        .map(|(name, _, _, found)| (name, !found.is_empty()))
        .collect()
}

/// How a pose's bank reads in the list.
fn bank_words(bank: Option<u8>, first: &str) -> String {
    match (bank, gp_look::board::split_banked(first)) {
        (Some(b), _) => format!("under colour bank {b}"),
        (None, Some((_, k))) => format!("its cell is colour bank {k}'s"),
        (None, None) => "plain".to_owned(),
    }
}

/// The command.
pub(crate) fn run(paths: &Paths, a: &Refit) -> Result<Outcome> {
    let p = places(paths, a)?;
    if let Some(why) = refused(a, &p) {
        return Ok(Outcome {
            json: json!({"refused": why, "written": false}),
            text: format!("Nothing was written: {why}\n"),
            exit: 1,
        });
    }
    let src_theme = p.theme.join("theme");
    let art = fs::read_to_string(src_theme.join("art.txt"))
        .with_context(|| format!("reading {}", src_theme.join("art.txt").display()))?;
    let old = scale_of(&art);
    let (mut todo, mut left) = poses(&p.run)?;
    // With --only, the poses named and no other; a name that is no
    // approved pose is refused before anything is written.
    let mut skipped: BTreeSet<String> = BTreeSet::new();
    if !a.only.is_empty() {
        for c in a.only {
            if !todo.iter().any(|t| &t.cell == c) && !left.iter().any(|(l, _)| l == c) {
                bail!("--only {c}: the run has no approved pose of that name. Nothing was written");
            }
        }
        skipped = todo
            .iter()
            .map(|t| t.cell.clone())
            .chain(left.iter().map(|(c, _)| c.clone()))
            .filter(|c| !a.only.contains(c))
            .collect();
        todo.retain(|t| a.only.contains(&t.cell));
        left.retain(|(c, _)| a.only.contains(c));
    }
    let (_, banks) = crate::theme_pose_editor::approve_target(paths, a.game, a.theme);
    // The bank the theme's record has the pose under, so its file names
    // and lines are the theme's. A pose the record says nothing of takes
    // the bank APPROVE would give it (a pose approved before with no bank
    // said is fitted plain); the flag says the bank is the record's.
    let made_was = crate::theme_build::side_text(&src_theme, MADE_FROM).unwrap_or_default();
    let bank_in = |theme: &Path, t: &Pose| -> (Option<u8>, bool) {
        match recorded_bank(&made_was, &t.cell, &t.first) {
            Some(b) => (b, true),
            None => (
                crate::theme_pose_editor::pose_bank(&p.run, theme, &t.cell, banks.as_ref())
                    .ok()
                    .flatten(),
                false,
            ),
        }
    };
    let mut text = format!(
        "{} {}: scale {} to {} into {}\n",
        a.game,
        a.theme,
        old.map_or_else(|| "(none said)".to_owned(), |s| s.to_string()),
        a.scale,
        a.out.display()
    );
    let _ = writeln!(
        text,
        "the run {} and the theme {} are only read",
        p.run.display(),
        p.theme.display()
    );
    let before = pictures(&src_theme);

    if a.dry_run {
        let _ = writeln!(
            text,
            "{} approved pose{} to fit at scale {}, in the order approved:",
            todo.len(),
            if todo.len() == 1 { "" } else { "s" },
            a.scale
        );
        let mut rows = Vec::new();
        for t in &todo {
            let (bank, _) = bank_in(&p.theme, t);
            let _ = writeln!(
                text,
                "  {}  {}  {}",
                t.cell,
                pose::sha12(&t.sha),
                bank_words(bank, &t.first)
            );
            rows.push(json!({"cell": t.cell, "sha256": t.sha, "bank": bank}));
        }
        for (cell, why) in &left {
            let _ = writeln!(text, "  {cell}  not fitted: {why}");
        }
        let e = match old {
            Some(o) if o != a.scale => elements(p.src.as_deref(), &src_theme, o, a.scale, false),
            _ => Elements::default(),
        };
        let _ = writeln!(
            text,
            "{} element record{} would be built again at scale {}{}; {} output{} of the other records stay",
            e.built.len(),
            if e.built.len() == 1 { "" } else { "s" },
            a.scale,
            if e.built.is_empty() {
                String::new()
            } else {
                format!(
                    " ({})",
                    e.built
                        .iter()
                        .map(|(id, _)| id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            e.left.len(),
            if e.left.len() == 1 { "" } else { "s" }
        );
        let _ = writeln!(
            text,
            "{} pictures in the theme now; every one no pose or record makes again is copied as it is",
            before.len()
        );
        text.push_str("dry run: nothing written\n");
        return Ok(Outcome {
            json: json!({
                "game": a.game, "theme": a.theme, "scale": a.scale, "from_scale": old,
                "out": a.out, "poses": rows, "poses_left": left,
                "elements": e.built.iter().map(|(id, _)| id).collect::<Vec<_>>(),
                "pictures": before.len(), "dry_run": true, "written": false,
            }),
            text,
            exit: 0,
        });
    }

    // 1. The theme, whole.
    fs::create_dir_all(a.out).with_context(|| format!("creating {}", a.out.display()))?;
    let copied = copy_tree(&p.theme, a.out)?;
    let out_theme = a.out.join("theme");
    fs::write(out_theme.join("art.txt"), with_scale(&art, a.scale))?;
    let after_copy = pictures(&out_theme);

    // 2. The approved poses, each as its approval fitted it.
    let work = tempfile::tempdir().context("a temporary folder for the sheets")?;
    let sheets = work.path().join("sheets");
    fs::create_dir_all(sheets.join("cells"))?;
    let (manifest_text, times) = larger_sheets(&p.run, &todo, a.scale)?;
    fs::write(sheets.join(crate::theme_sheet::SHEETS_FILE), &manifest_text)?;
    let manifest = crate::theme_sheet::Manifest::load(&sheets)?;
    let run_cells = p.run.join("sheets").join("cells");
    let mut fitted_poses: Vec<(String, u64)> = Vec::new();
    // Each fitted pose's pictures its fit named and did not write: the
    // cell, the picture, why (GitHub issue 239).
    let mut not_written: Vec<(String, String, String)> = Vec::new();
    // Each file a fitted pose's fit wrote, by the pose.
    let mut wrote: BTreeMap<String, String> = BTreeMap::new();
    let mut enlarged: BTreeSet<String> = BTreeSet::new();
    for (i, t) in todo.iter().enumerate() {
        if i > 0 && i % 25 == 0 {
            eprintln!("gp theme refit: {i} of {} poses fitted", todo.len());
        }
        let Some(s) = manifest.sheets.iter().find(|s| s.id == t.sheet) else {
            continue;
        };
        let Some(mut paste) = crate::theme_generate::paste_of(&p.run, &t.cell) else {
            continue;
        };
        // The cell's enhance record, which says the cell is a model's
        // redraw and names its character's reference.
        let record = format!("{}.enhanced.json", t.cell);
        pasted_record(
            &run_cells.join(&record),
            &sheets.join("cells").join(&record),
        )?;
        let sheet = sheets.join(&s.out);
        if let Some(d) = sheet.parent() {
            fs::create_dir_all(d)?;
        }
        let mut blank = Rgba::new(s.size[0], s.size[1]);
        blank.pixels.fill([255, 0, 255, 255]);
        fs::write(&sheet, blank.png())?;
        paste.sheet.clone_from(&sheet);
        if times.get(&t.sheet).is_some_and(|k| *k > 1) {
            enlarged.insert(t.sheet.clone());
        }
        let done = crate::theme_generate::paste(&t.picture, &paste)
            .map_err(|e| format!("pasting its picked picture: {e:#}"))
            .and_then(|()| {
                let (bank, recorded) = bank_in(a.out, t);
                let o = crate::theme_fit_large::fit_large(
                    &p.game,
                    &sheets,
                    a.out,
                    Some(a.scale),
                    None,
                    crate::theme_fit_large::FitBy::default(),
                    bank,
                    std::slice::from_ref(&t.cell),
                    None,
                    None,
                    None,
                    paths,
                )
                .map_err(|e| format!("{e:#}"))?;
                if bank.is_none()
                    && !recorded
                    && let Some(b) = &banks
                {
                    crate::theme_pose_editor::drop_stale_banks(&p.run, a.out, &t.cell, b)?;
                }
                for f in o.json["written"].as_array().into_iter().flatten() {
                    if let Some(f) = f.as_str() {
                        wrote.entry(f.to_owned()).or_insert_with(|| t.cell.clone());
                    }
                }
                // The pictures of the pose the fit named and did not write.
                for l in o.json["not_written"].as_array().into_iter().flatten() {
                    if let (Some(pic), Some(why)) = (l["picture"].as_str(), l["why"].as_str()) {
                        not_written.push((t.cell.clone(), pic.to_owned(), why.to_owned()));
                    }
                }
                Ok(o.json["fitted"].as_u64().unwrap_or(0))
            });
        let _ = fs::remove_file(&sheet);
        let _ = fs::remove_file(sheet.with_extension("png.lock"));
        match done {
            Ok(n) => fitted_poses.push((t.cell.clone(), n)),
            Err(why) => left.push((t.cell.clone(), why.lines().next().unwrap_or("").to_owned())),
        }
    }
    // The record names the run's sheets, as the theme's does: the
    // temporary folder is gone after this.
    let rec = out_theme.join(MADE_FROM);
    if let Ok(now) = crate::theme_build::side_text(&out_theme, MADE_FROM) {
        let was = crate::theme_build::side_text(&src_theme, MADE_FROM).unwrap_or_default();
        let line = was
            .lines()
            .find(|l| l.starts_with("sheets "))
            .map(str::to_owned)
            .unwrap_or_else(|| {
                format!(
                    "sheets {}",
                    p.run
                        .join("sheets")
                        .join(crate::theme_sheet::SHEETS_FILE)
                        .display()
                )
            });
        let mut out = String::new();
        for l in now.lines() {
            let _ = writeln!(out, "{}", if l.starts_with("sheets ") { &line } else { l });
        }
        fs::write(&rec, out)?;
    }
    drop(work);
    // A picture the theme draws from a file of its own stays the theme's.
    let own = keep_own_lines(&out_theme, &art, &before)?;

    // 3. The element records that can be built at the new scale.
    let e = match old {
        Some(o) if o != a.scale => elements(p.src.as_deref(), &out_theme, o, a.scale, true),
        _ => Elements::default(),
    };

    // 4. The list.
    let after = pictures(&out_theme);
    let built_files: BTreeSet<&str> = e
        .built
        .iter()
        .flat_map(|(_, f)| f.iter().map(String::as_str))
        .collect();
    let mut stays = Stays::read(&out_theme, &p.run);
    stays.fitted = fitted_poses.iter().map(|(c, _)| c.clone()).collect();
    stays.left = left.iter().cloned().collect();
    stays.skipped.clone_from(&skipped);
    stays.records.clone_from(&e.left);
    stays.wrote = wrote;
    for (cell, pic, why) in &not_written {
        stays
            .not_written
            .entry(pic.clone())
            .or_insert_with(|| (cell.clone(), why.clone()));
    }
    let mut list = format!(
        "{LIST_FORMAT}\n# gp theme refit {} {} --scale {}: each picture of this theme, fitted from an approved\n# pose's picked picture at scale {}, built again from its element record at that scale, or\n# stayed as the theme had it, with why. Sizes are the files' own, in pixels.\nscale {} to {}\n",
        a.game,
        a.theme,
        a.scale,
        a.scale,
        old.map_or_else(|| "none".to_owned(), |s| s.to_string()),
        a.scale
    );
    let (mut n_fit, mut n_built, mut n_stayed) = (0usize, 0usize, 0usize);
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for (f, sha) in &after {
        let size = size_of(&out_theme.join(f));
        if built_files.contains(f.as_str()) {
            n_built += 1;
            let id = e
                .built
                .iter()
                .find(|(_, fs)| fs.contains(f))
                .map_or("", |(id, _)| id.as_str());
            let _ = writeln!(list, "built {f} {size} element {id}");
        } else if after_copy.get(f) != Some(sha) {
            n_fit += 1;
            let _ = writeln!(list, "fitted {f} {size}");
        } else {
            n_stayed += 1;
            let (kind, reason) = stays.why(f);
            *reasons.entry(kind).or_default() += 1;
            let _ = writeln!(list, "stayed {f} {size} {reason}");
        }
    }
    let removed: Vec<&String> = after_copy
        .keys()
        .filter(|f| !after.contains_key(*f))
        .collect();
    for f in &removed {
        let _ = writeln!(
            list,
            "removed {f} a banked picture of a pose the board shows in one bank, fitted plain"
        );
    }
    for (cell, w) in &left {
        let _ = writeln!(list, "pose {cell} not fitted: {w}");
    }
    fs::write(a.out.join(LIST_FILE), &list)?;

    let _ = writeln!(text, "{copied} files of the theme copied");
    // The scale the page draws at when none is picked, as the theme's
    // rules and the copy's have it.
    match (draw_scale_of(&art), draw_scale_at(&art, a.scale)) {
        (None, Some(d)) => {
            let _ = writeln!(
                text,
                "art.txt gets `#+ draw_scale {d}`, the scale the theme had: the page draws it at {d} when no scale is picked, as it did, and {} is a pick on the Scale line. Take the line out to draw it at {} with no pick",
                a.scale, a.scale
            );
        }
        (Some(was), None) => {
            let _ = writeln!(
                text,
                "art.txt loses `#+ draw_scale {was}`, which is over scale {}: the page draws the theme at {}",
                a.scale, a.scale
            );
        }
        _ => {}
    }
    let _ = writeln!(
        text,
        "{} of {} approved poses fitted at scale {}{}",
        fitted_poses.len(),
        fitted_poses.len() + left.len(),
        a.scale,
        if enlarged.is_empty() {
            String::new()
        } else {
            format!(
                "; {} sheet{} drawn under {} pixels a game pixel made larger in the command's own copy, so their picked pictures kept their detail",
                enlarged.len(),
                if enlarged.len() == 1 { "" } else { "s" },
                a.scale
            )
        }
    );
    for (cell, w) in &left {
        let _ = writeln!(text, "  {cell} not fitted: {w}");
    }
    if !not_written.is_empty() {
        let _ = writeln!(
            text,
            "warning: {} picture{} of the poses fitted not written by their fit, the theme's picture copied as it was:",
            not_written.len(),
            if not_written.len() == 1 { "" } else { "s" }
        );
        for (cell, pic, why) in &not_written {
            let _ = writeln!(text, "  {cell} {pic}: {why}");
        }
    }
    if !skipped.is_empty() {
        let _ = writeln!(
            text,
            "{} approved pose{} --only did not name: the theme's pictures of them stayed",
            skipped.len(),
            if skipped.len() == 1 { "" } else { "s" }
        );
    }
    let _ = writeln!(
        text,
        "{} picture{} in {}: {n_fit} fitted at scale {}, {n_built} built again from {} element record{}, {n_stayed} stayed as they were{}",
        after.len(),
        if after.len() == 1 { "" } else { "s" },
        a.out.display(),
        a.scale,
        e.built.len(),
        if e.built.len() == 1 { "" } else { "s" },
        if removed.is_empty() {
            String::new()
        } else {
            format!("; {} removed", removed.len())
        }
    );
    let mut by_count: Vec<(&String, &usize)> = reasons.iter().collect();
    by_count.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
    for (reason, n) in &by_count {
        let _ = writeln!(text, "  {n} stayed: {reason}");
    }
    for w in &e.problems {
        let _ = writeln!(text, "  an element record could not be read: {w}");
    }
    if !own.is_empty() {
        let _ = writeln!(
            text,
            "{} picture{} the theme draws from a file of its own kept that file and line: {}",
            own.len(),
            if own.len() == 1 { "" } else { "s" },
            own.join(", ")
        );
    }
    let lines_now = pic_lines(&fs::read_to_string(out_theme.join("art.txt")).unwrap_or_default());
    let lines_was = pic_lines(&art);
    let gained: Vec<&String> = lines_now
        .keys()
        .filter(|n| !lines_was.contains_key(*n))
        .collect();
    let lost: Vec<&String> = lines_was
        .keys()
        .filter(|n| !lines_now.contains_key(*n))
        .collect();
    let other_file = lines_now
        .iter()
        .filter(|(n, (f, _))| lines_was.get(*n).is_some_and(|(w, _)| w != f))
        .count();
    let _ = writeln!(
        text,
        "art.txt: {} `pic` lines; {} game picture{} the theme had no line for{}; {} it had a line for and has none now{}; {} drawn from another file than the theme's",
        lines_now.len(),
        gained.len(),
        if gained.len() == 1 { "" } else { "s" },
        if gained.is_empty() {
            String::new()
        } else {
            format!(
                " ({})",
                gained
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
        lost.len(),
        if lost.is_empty() {
            String::new()
        } else {
            format!(
                " ({})",
                lost.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
        other_file
    );
    let _ = writeln!(
        text,
        "the list, a line a picture: {}",
        a.out.join(LIST_FILE).display()
    );

    // 5. The checks.
    let (now, was) = (frame_checks(&out_theme), frame_checks(&src_theme));
    let count = |m: &BTreeMap<String, bool>| m.values().filter(|f| **f).count();
    let (bad, all, bad_was, all_was) = (count(&now), now.len(), count(&was), was.len());
    let newly: Vec<&String> = now
        .iter()
        .filter(|(n, f)| **f && was.get(*n) != Some(&true))
        .map(|(n, _)| n)
        .collect();
    let cleared = was
        .iter()
        .filter(|(n, f)| **f && now.get(*n) == Some(&false))
        .count();
    let _ = writeln!(
        text,
        "frame checks: {bad} of {all} pictures fail one (the theme as it was: {bad_was} of {all_was}); {} fail{} now that did not{}; {cleared} that failed pass now",
        newly.len(),
        if newly.len() == 1 { "s" } else { "" },
        if newly.is_empty() {
            String::new()
        } else {
            format!(
                " ({})",
                newly
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    );
    let mut check = json!(null);
    match (
        checked(&p.theme, &p.game, paths),
        checked(a.out, &p.game, paths),
    ) {
        (Ok((p0, w0, was)), Ok((p1, w1, now))) => {
            // A finding is the same kind as another when the start of its
            // words is, the numbers aside: the counts and the lines' numbers
            // move with every fit.
            let kind = |l: &str| -> String {
                l.chars().filter(|c| !c.is_ascii_digit()).take(70).collect()
            };
            let bad = |l: &&String| !l.starts_with("ok: ");
            let kinds: BTreeSet<String> = was.iter().map(|l| kind(l)).collect();
            let whole: BTreeSet<&String> = was.iter().collect();
            let new: Vec<&String> = now
                .iter()
                .filter(bad)
                .filter(|l| !kinds.contains(&kind(l)))
                .collect();
            let moved: Vec<&String> = now
                .iter()
                .filter(bad)
                .filter(|l| kinds.contains(&kind(l)) && !whole.contains(l))
                .collect();
            let _ = writeln!(
                text,
                "gp theme look check: {p1} problem{}, {w1} warning{} (the theme as it was: {p0} and {w0})",
                if p1 == 1 { "" } else { "s" },
                if w1 == 1 { "" } else { "s" },
            );
            let drawn = |all: &[String]| {
                all.iter()
                    .find(|l| l.contains("board pictures the game showed"))
                    .map(|l| l.trim_start_matches("ok: ").to_owned())
            };
            if let Some(d) = drawn(&now) {
                let _ = writeln!(
                    text,
                    "  {d}{}",
                    drawn(&was)
                        .map(|w| format!(" (the theme as it was: {w})"))
                        .unwrap_or_default()
                );
            }
            let _ = writeln!(
                text,
                "  {} finding{} of a kind the theme as it was does not have{}",
                new.len(),
                if new.len() == 1 { "" } else { "s" },
                if new.is_empty() { "" } else { ":" }
            );
            for l in &new {
                let short: String = l.chars().take(600).collect();
                let _ = writeln!(text, "    {short}");
            }
            if !moved.is_empty() {
                let _ = writeln!(
                    text,
                    "  {} of the theme's own kinds said with other counts or names:",
                    moved.len()
                );
                for l in &moved {
                    let short: String = l.chars().take(260).collect();
                    let _ = writeln!(text, "    {short}");
                }
            }
            check = json!({
                "problems": p1, "warnings": w1,
                "problems_before": p0, "warnings_before": w0,
                "new": new, "changed": moved,
            });
        }
        (_, Err(e)) | (Err(e), _) => {
            let _ = writeln!(text, "gp theme look check could not be run: {e}");
        }
    }
    let _ = writeln!(
        text,
        "Next: `gp theme look check {} --game {}` says the whole of it",
        a.out.display(),
        p.game.display()
    );
    Ok(Outcome {
        json: json!({
            "game": a.game, "theme": a.theme, "scale": a.scale, "from_scale": old,
            "out": a.out, "copied": copied,
            "poses_fitted": fitted_poses.iter().map(|(c, _)| c).collect::<Vec<_>>(),
            "poses_left": left,
            "not_written": not_written
                .iter()
                .map(|(cell, picture, why)| json!({"cell": cell, "picture": picture, "why": why}))
                .collect::<Vec<_>>(),
            "fitted": n_fit, "built": n_built, "stayed": n_stayed,
            "removed": removed,
            "own_lines_kept": own,
            "pic_lines": {"now": lines_now.len(), "gained": gained, "lost": lost, "other_file": other_file},
            "elements": e.built.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            "stayed_why": reasons,
            "frame_checks": {"failed": bad, "of": all, "failed_before": bad_was, "of_before": all_was, "newly": newly, "cleared": cleared},
            "look_check": check,
            "list": a.out.join(LIST_FILE),
            "dry_run": false, "written": true,
        }),
        text,
        exit: 0,
    })
}

#[cfg(test)]
mod tests;
