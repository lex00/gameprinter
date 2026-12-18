//! `gp theme pose unapprove`: take the approval off poses, as the owner
//! said, and say what the theme still draws for them.
//!
//! The command decides nothing. The owner looked at an approved pose and
//! chose otherwise; this enters that, with their words (`--why`, required).
//!
//! 1. Every cell is checked before anything is written. Refused, each with
//!    why and all at once: a name that is no cell's, a cell named twice, a
//!    pose the run keeps no record of, a pose that is not approved, and a
//!    pose with a paid make in flight (`poses/CELL.making.json` saying
//!    `making`, started less than [`MAKING_FRESH_MS`] ago). With `--land`
//!    also: no games checkout or no pose run in the theme's source, a
//!    checkout with staged changes, and a source record that is not the
//!    same approval.
//! 2. The record in the home's run folder takes the approval off as the
//!    pose editor's UNLOCK and `gp theme pose make --redo` do (`approved =
//!    false`, nothing dropped: the picked picture, the approved prompt,
//!    references and recipe, `[kept]` and every candidate stay), and gets
//!    an `[unapproved]` table with who, when, why and the picture
//!    (gp_mcp::pose::unapprove).
//! 3. A line `kind: "unapproved"` goes to the run's verdicts.jsonl
//!    (crate::theme_verdicts), so the pending page shows the pose's
//!    picture sent back with the why and no APPROVE, and its judged strip
//!    lists the approval taken off (crate::theme_pending).
//! 4. With `--land` the same change is written into the record the
//!    theme's source keeps in the games checkout (`THEME-src/pose-run`),
//!    staged by its path, and with `--commit MESSAGE` committed by its
//!    path. Nothing is pushed. A pose taken off in the home before, whose
//!    source record still has the approval, is landed alone.
//!
//! The theme's pictures are not changed. An approval fits its picture into
//! the theme (art/NAME.png, named in frame-checks.txt) and its card's patch
//! for the games repo holds the theme's earlier approvals and the pose
//! records as well, so reversing a patch would undo more than this one
//! approval, and the theme may have been changed by hand since (W02 and W03
//! of a ported game's theme: their art.txt lines were put back by hand). So the command
//! only reads: for each pose, every `pic` line of the page's copy of the
//! theme and of the games checkout's that draws one of its pictures, the
//! file it draws, and whether that is the pose's fitted picture. A line
//! that still draws it is a warning, for a person or an agent to change.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_verdicts::{self, Kind, Picture, Verdict};

/// How long a `making` state counts as a paid make in flight: the time
/// `gp theme pose make` waits for one call (its patience).
pub(crate) const MAKING_FRESH_MS: u64 = 30 * 60 * 1000;

/// What the command was asked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Unapprove<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub cells: &'a [String],
    /// The owner's words: why the approval is taken off.
    pub why: &'a str,
    /// Write the change into the theme's source in the games checkout.
    pub land: bool,
    /// Commit it there with this message.
    pub commit: Option<&'a str>,
}

/// Where the command reads and writes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Places {
    /// The theme's run folder in the home.
    pub run: PathBuf,
    /// The pose run the theme's source keeps in the games checkout, when
    /// there is one.
    pub source: Option<PathBuf>,
    /// The games checkout's top folder, for git.
    pub root: Option<PathBuf>,
    /// The theme's art folders to read (the one with art.txt), each with
    /// the words that name it: the page's copy, the games checkout's.
    pub themes: Vec<(String, PathBuf)>,
}

/// One pose to take the approval off, or to land.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Plan {
    pub cell: String,
    /// The picture whose approval it is.
    pub sha256: String,
    /// Its round, when it is still among the candidates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    /// How many candidates the pose has (all kept).
    pub candidates: usize,
    pub approved_ms: u64,
    /// Taken off in the home before: only landed now.
    pub land_only: bool,
    /// With --land: the source's record has it taken off already.
    pub source_done: bool,
}

/// A `pic` line of a theme that draws one of a pose's pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Line {
    /// Its line number in art.txt, from 1.
    pub line: usize,
    pub text: String,
    /// The picture's name as the line says it (`NAME` or `NAME@K`).
    pub name: String,
    /// The file it draws, below the art folder.
    pub file: String,
    /// The file a fit writes for that name.
    pub fit_file: String,
    /// The line draws the pose's fitted picture: the fit's file, which
    /// frame-checks.txt names as this pose's fit with the file's sha256.
    pub draws_fitted: bool,
    /// The line draws the fit's file, but frame-checks.txt does not name
    /// it as this pose's (another pose's fit or a script wrote it last).
    pub fit_file_not_this_poses: bool,
}

/// What one theme draws for one pose.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Drawn {
    pub place: String,
    pub art: PathBuf,
    pub lines: Vec<Line>,
    /// The pose's fitted pictures (frame-checks.txt) that no line draws.
    pub fitted_not_drawn: Vec<String>,
    /// The pose's pictures no `pic` line names: the game draws its own.
    pub no_line: Vec<String>,
    /// The art.txt could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<String>,
}

/// The pictures a cell is drawn with, from the run's sheets: its
/// `pictures` and its parts' pictures, each once.
pub(crate) fn pictures_of(run: &Path, cell: &str) -> Vec<String> {
    let sheets: Value =
        gp_theme_records::sheets::read_text(&pose::real(&run.join("sheets/sheets.json")))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
    let mut out: Vec<String> = Vec::new();
    for c in sheets["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["cells"].as_array().into_iter().flatten())
        .filter(|c| c["cell"].as_str() == Some(cell))
    {
        let names = c["pictures"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|p| p.as_array().into_iter().flatten())
            .chain(
                c["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| &p["picture"]),
            )
            .filter_map(Value::as_str);
        for n in names {
            if !out.iter().any(|o| o == n) {
                out.push(n.to_owned());
            }
        }
    }
    out
}

/// The picture's name without its colour bank: `NAME@K` is `NAME`.
fn base(name: &str) -> &str {
    name.split('@').next().unwrap_or(name)
}

fn sha_of_file(f: &Path) -> Option<String> {
    use sha2::Digest as _;
    std::fs::read(f)
        .ok()
        .map(|b| hex::encode(sha2::Sha256::digest(&b)))
}

/// What the theme in `art` draws for pose `cell`, whose pictures are
/// `names`: each `pic` line naming one of them (also one under a `#+ with`
/// condition), and each picture the pose's fit wrote (frame-checks.txt)
/// that no line draws. Reads only.
pub(crate) fn drawn(place: &str, art: &Path, cell: &str, names: &[String]) -> Drawn {
    let mut d = Drawn {
        place: place.to_owned(),
        art: art.join("art.txt"),
        lines: Vec::new(),
        fitted_not_drawn: Vec::new(),
        no_line: Vec::new(),
        unread: None,
    };
    let text = match std::fs::read_to_string(art.join("art.txt")) {
        Ok(t) => t,
        Err(e) => {
            d.unread = Some(format!("{}: {e}", art.join("art.txt").display()));
            return d;
        }
    };
    // The pictures this pose's fit wrote: name and the sha256 of the file.
    let checks = crate::theme_build::side_text(art, crate::theme_frame_checks::CHECKS_FILE)
        .unwrap_or_default();
    let fitted: Vec<(String, String)> = checks
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            match w.as_slice() {
                [name, c, sha, ..] if *c == cell => Some(((*name).to_owned(), (*sha).to_owned())),
                _ => None,
            }
        })
        .collect();
    let mut bases: BTreeSet<&str> = names.iter().map(|n| base(n)).collect();
    bases.extend(fitted.iter().map(|(n, _)| base(n)));
    let fit_file = |n: &str| crate::theme_fit_large::art_file(&n.replace('@', "-bank"));
    for (i, l) in text.lines().enumerate() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let Some(k) = w.iter().position(|t| *t == "pic") else {
            continue;
        };
        let (Some(name), Some(file)) = (w.get(k + 1), w.get(k + 2)) else {
            continue;
        };
        if !bases.contains(base(name)) {
            continue;
        }
        let ff = fit_file(name);
        let is_fit = *file == ff;
        let this_poses = is_fit
            && fitted.iter().any(|(n, sha)| {
                n == name && sha_of_file(&art.join(file)).as_deref() == Some(sha.as_str())
            });
        d.lines.push(Line {
            line: i + 1,
            text: l.trim().to_owned(),
            name: (*name).to_owned(),
            file: (*file).to_owned(),
            fit_file: ff,
            draws_fitted: this_poses,
            fit_file_not_this_poses: is_fit && !this_poses,
        });
    }
    for (n, _) in &fitted {
        let f = fit_file(n);
        if art.join(&f).is_file() && !d.lines.iter().any(|l| l.file == f) {
            d.fitted_not_drawn.push(f);
        }
    }
    for b in &bases {
        if !d.lines.iter().any(|l| base(&l.name) == *b) {
            d.no_line.push((*b).to_owned());
        }
    }
    d
}

/// The record's file below the checkout's top folder, for git.
fn below(root: &Path, file: &Path) -> Option<String> {
    let root = std::fs::canonicalize(root).ok()?;
    let file = std::fs::canonicalize(file).ok()?;
    file.strip_prefix(&root)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Whether a paid make of the pose is in flight: its state file says
/// `making`, started less than [`MAKING_FRESH_MS`] before `now` (or at a
/// time not kept). The words say when it started.
fn making(run: &Path, cell: &str, now: u64) -> Option<String> {
    let f = run
        .join("poses")
        .join(format!("{}.making.json", pose::safe(cell)));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).ok()?).ok()?;
    if v["state"] != "making" {
        return None;
    }
    match v["at_ms"].as_u64() {
        Some(at) if now.saturating_sub(at) >= MAKING_FRESH_MS => None,
        Some(at) => Some(format!(
            "{cell} has a paid make in flight ({} says making since {}): take its approval off once the make has ended",
            f.display(),
            crate::theme_pending::when(at)
        )),
        None => Some(format!(
            "{cell} has a paid make in flight ({} says making): take its approval off once the make has ended",
            f.display()
        )),
    }
}

/// Every cell checked, as plans, or every reason the call is refused.
fn plans(p: &Places, u: &Unapprove, now: u64) -> Result<Vec<Plan>, Vec<String>> {
    let mut out: Vec<Plan> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    if u.why.trim().is_empty() {
        problems.push(
            "--why is empty: say why the approval is taken off, in the owner's words".to_owned(),
        );
    }
    let mut seen: Vec<&str> = Vec::new();
    for cell in u.cells {
        let cell = cell.as_str();
        if cell.is_empty() || pose::safe(cell) != cell {
            problems.push(format!("{cell:?} names no cell"));
            continue;
        }
        if seen.contains(&cell) {
            problems.push(format!("{cell} is named twice"));
            continue;
        }
        seen.push(cell);
        let Some(r) = pose::read(&p.run, cell) else {
            problems.push(if pose::candidates(&p.run, cell).is_empty() {
                format!(
                    "{cell} is no pose of this run: {} is not there",
                    pose::record_path(&p.run, cell).display()
                )
            } else {
                format!(
                    "{cell} is not approved (the run keeps its candidates and no record), so there is no approval to take off"
                )
            });
            continue;
        };
        if let Some(m) = making(&p.run, cell, now) {
            problems.push(m);
            continue;
        }
        let source = p.source.as_deref().filter(|_| u.land);
        let src_rec = source.and_then(|s| pose::read(s, cell));
        // The source's record is the home's own file in a linked run.
        let linked =
            source.is_some_and(|s| pose::record_path(s, cell) == pose::record_path(&p.run, cell));
        let cands = pose::candidates(&p.run, cell);
        let plan = |land_only: bool, sha: &str, approved_ms: u64, source_done: bool| Plan {
            cell: cell.to_owned(),
            sha256: sha.to_owned(),
            round: cands.iter().find(|c| c.sha256 == sha).map(|c| c.round),
            candidates: cands.len(),
            approved_ms,
            land_only,
            source_done,
        };
        if r.approved {
            let approved_ms = match r.approved_ms {
                0 => r.approved_recipe.as_ref().map_or(0, |a| a.approved_ms),
                n => n,
            };
            if r.picked.is_empty() {
                problems.push(format!(
                    "{cell} is approved with no picked picture, so there is no picture to take the approval off"
                ));
                continue;
            }
            let mut source_done = false;
            if u.land && !linked {
                match &src_rec {
                    Some(s) if s.approved && s.picked == r.picked => {}
                    Some(s)
                        if !s.approved
                            && s.unapproved.as_ref().is_some_and(|x| x.picture == r.picked) =>
                    {
                        source_done = true;
                    }
                    Some(s) if s.approved => {
                        problems.push(format!(
                            "--land: the source's record of {cell} is approved with another picture ({}), not {}: the source decided otherwise, so nothing is landed",
                            pose::sha12(&s.picked),
                            pose::sha12(&r.picked)
                        ));
                        continue;
                    }
                    Some(_) => {
                        problems.push(format!(
                            "--land: the source's record of {cell} is not approved, so there is no approval of {} there to take off",
                            pose::sha12(&r.picked)
                        ));
                        continue;
                    }
                    None => {
                        problems.push(format!(
                            "--land: the theme's source keeps no record of {cell}, so its approval never landed there"
                        ));
                        continue;
                    }
                }
            }
            out.push(plan(false, &r.picked, approved_ms, source_done));
            continue;
        }
        // Not approved: taken off before, and landed now when the source
        // still has that approval.
        match (&r.unapproved, &src_rec) {
            (Some(t), Some(s)) if u.land && !linked && s.approved && s.picked == t.picture => {
                out.push(plan(true, &t.picture, t.approved_ms, false));
            }
            (Some(t), _) => problems.push(format!(
                "{cell} is not approved: its approval was taken off by {} on {}: \"{}\"{}",
                t.by,
                t.at,
                t.why,
                if u.land {
                    ", and the source's record has no approval of that picture to take off"
                } else {
                    "; --land carries that into the theme's source when it still has the approval"
                }
            )),
            (None, _) => problems.push(format!(
                "{cell} is not approved, so there is no approval to take off"
            )),
        }
    }
    if u.land {
        match (&p.source, &p.root) {
            (Some(s), Some(root)) => {
                if !s.is_dir() {
                    problems.push(format!(
                        "--land: the theme's source keeps no pose run ({} is not there)",
                        s.display()
                    ));
                }
                match crate::git::git(root, &["diff", "--cached", "--name-only"]) {
                    Ok(staged) if staged.is_empty() => {}
                    Ok(_) => problems.push(format!(
                        "--land: {} has staged changes, and the commit is made by path. Commit or unstage them first",
                        root.display()
                    )),
                    Err(e) => problems.push(format!("--land: {}: {e:#}", root.display())),
                }
            }
            _ => problems.push(
                "--land: no games checkout was found with the theme's source in it (GP_GAMES_DIR)"
                    .to_owned(),
            ),
        }
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// The theme's lines for each pose, in words, and whether any line still
/// draws a pose's fitted picture.
fn theme_text(p: &Places, draws: &[(String, Vec<Drawn>)]) -> (String, usize) {
    let mut t = String::from(
        "What the theme draws for them. This command changes no file of the theme: an approval's patch for the games repo holds the theme's earlier approvals and the pose records too, so it can't be reversed for one pose, and the theme may have been changed by hand since.\n",
    );
    let mut still = 0usize;
    if p.themes.is_empty() {
        t.push_str("  warning: no copy of the theme was found to read (neither the page's nor the games checkout's), so nothing here says which lines still draw these poses' pictures: look in the theme's art.txt by hand.\n");
        return (t, 0);
    }
    for (cell, ds) in draws {
        let names = pictures_of(&p.run, cell);
        t.push_str(&format!(
            "  {cell}{}\n",
            if names.is_empty() {
                " (the run's sheets name no picture for it)".to_owned()
            } else {
                format!(", picture {}", names.join(", "))
            }
        ));
        for d in ds {
            t.push_str(&format!("    {}, {}\n", d.place, d.art.display()));
            if let Some(e) = &d.unread {
                t.push_str(&format!("      can't be read: {e}\n"));
                continue;
            }
            for l in &d.lines {
                t.push_str(&format!("      line {}: {}\n", l.line, l.text));
                let said = if l.draws_fitted {
                    still += 1;
                    format!(
                        "warning: draws {}, the picture {cell}'s fit wrote (frame-checks.txt names it), whose approval is taken off",
                        l.file
                    )
                } else if l.fit_file_not_this_poses {
                    format!(
                        "draws {}, the fit's file, which frame-checks.txt does not name as {cell}'s fit as it is now (another pose's fit or a script wrote it)",
                        l.file
                    )
                } else {
                    format!(
                        "draws {}, a file of the theme's own, not {cell}'s fitted picture {}",
                        l.file, l.fit_file
                    )
                };
                t.push_str(&format!("        {said}\n"));
            }
            for f in &d.fitted_not_drawn {
                t.push_str(&format!(
                    "      {f}, the picture {cell}'s fit wrote, is drawn by no line\n"
                ));
            }
            for n in &d.no_line {
                t.push_str(&format!(
                    "      no pic line draws {n}: the game draws its own picture there\n"
                ));
            }
        }
    }
    if still > 0 {
        t.push_str(&format!(
            "warning: {still} line{} above still draw{} a picture whose approval is taken off. Change {} by hand to what the owner chose, in each art.txt named.\n",
            if still == 1 { "" } else { "s" },
            if still == 1 { "s" } else { "" },
            if still == 1 { "it" } else { "them" },
        ));
    } else {
        t.push_str("No line above draws a picture whose approval is taken off.\n");
    }
    (t, still)
}

/// The command on a run folder. With `dry_run` it says what it would
/// change and writes nothing. `now` is the time, in ms since the epoch.
pub(crate) fn run_on(p: &Places, u: &Unapprove, dry_run: bool, now: u64) -> Outcome {
    let plans = match plans(p, u, now) {
        Ok(x) => x,
        Err(problems) => {
            let mut text = String::from("Nothing was taken off and nothing was written:\n");
            for x in &problems {
                text.push_str(&format!("  {x}\n"));
            }
            return Outcome {
                json: json!({"problems": problems, "unapproved": [], "written": false}),
                text,
                exit: 1,
            };
        }
    };
    let why = u.why.trim();
    let mut text = format!(
        "{} {}: {} to take the approval off, on the owner's word: \"{why}\"\n",
        u.game,
        u.theme,
        match plans.len() {
            1 => "1 pose".to_owned(),
            n => format!("{n} poses"),
        }
    );
    for x in &plans {
        text.push_str(&format!(
            "  {}  {}  {}, approved {}{}\n",
            x.cell,
            pose::sha12(&x.sha256),
            match x.round {
                Some(r) => format!("round {r} of {}", x.candidates),
                None => format!("no longer among its {} candidates", x.candidates),
            },
            crate::theme_pending::when(x.approved_ms),
            if x.land_only {
                "; taken off in the home already, landed now"
            } else if x.source_done {
                "; the source's record has it taken off already"
            } else {
                ""
            }
        ));
    }
    text.push_str("Each record: approved = false and an [unapproved] table with the owner's why and the picture. The picked picture, the approved prompt, references and recipe, [kept] and every candidate stay as they are.\n");
    let draws: Vec<(String, Vec<Drawn>)> = plans
        .iter()
        .map(|x| {
            let names = pictures_of(&p.run, &x.cell);
            (
                x.cell.clone(),
                p.themes
                    .iter()
                    .map(|(place, art)| drawn(place, art, &x.cell, &names))
                    .collect(),
            )
        })
        .collect();
    let (theme_words, still) = theme_text(p, &draws);
    text.push_str(&theme_words);
    let mut json = json!({
        "game": u.game,
        "theme": u.theme,
        "why": why,
        "plans": plans,
        "theme_lines": draws.iter().map(|(c, d)| json!({"cell": c, "themes": d})).collect::<Vec<_>>(),
        "still_drawn": still,
        "dry_run": dry_run,
        "written": false,
        "landed": false,
    });
    let source_files = |plans: &[Plan]| -> Vec<String> {
        plans
            .iter()
            .filter(|x| !x.source_done)
            .filter_map(|x| {
                let (Some(s), Some(root)) = (&p.source, &p.root) else {
                    return None;
                };
                below(root, &pose::record_path(s, &x.cell))
            })
            .collect()
    };
    if dry_run {
        if u.land {
            text.push_str(&format!(
                "would write the same into the source's records in {} ({}){}\n",
                p.root
                    .as_deref()
                    .map(|r| r.display().to_string())
                    .unwrap_or_default(),
                source_files(&plans).join(", "),
                if u.commit.is_some() {
                    " and commit them there by path"
                } else {
                    " and stage them by path"
                }
            ));
        }
        text.push_str("dry run: nothing taken off, nothing written\n");
        return Outcome {
            json,
            text,
            exit: 0,
        };
    }
    // The home's records and the verdict lines.
    let day = gp_cli_kit::dates::date_of_days((now / 86_400_000) as i64);
    let taken = TakenOffArgs {
        why,
        day: &day,
        now,
    };
    let mut rows = Vec::new();
    for x in plans.iter().filter(|x| !x.land_only) {
        match pose::unapprove(&p.run, &x.cell, taken.of(), true) {
            Ok(_) => {}
            Err(e) => {
                text.push_str(&format!("  {}  not taken off: {e}\n", x.cell));
                json["error"] = json!(e);
                return Outcome {
                    json,
                    text,
                    exit: 1,
                };
            }
        }
        let line = Verdict {
            at_ms: now,
            kind: Kind::Unapproved,
            cell: x.cell.clone(),
            element: String::new(),
            pictures: vec![Picture {
                sha256: x.sha256.clone(),
                round: x.round.unwrap_or(0),
            }],
            words: why.to_owned(),
            by: "chat".to_owned(),
            not_written: Vec::new(),
            patch: String::new(),
            kept: None,
        };
        let kept = theme_verdicts::append(&p.run, &line);
        text.push_str(&format!(
            "  {}  {}  approval taken off in the home{}\n",
            x.cell,
            pose::sha12(&x.sha256),
            match &kept {
                Ok(()) => String::new(),
                Err(e) => format!("; the verdict line was not kept: {e:#}"),
            }
        ));
        rows.push(json!({"cell": x.cell, "sha256": x.sha256, "verdict": kept.is_ok()}));
    }
    if !rows.is_empty() {
        text.push_str(&format!(
            "the verdicts kept in {}\n",
            theme_verdicts::path(&p.run).display()
        ));
    }
    json["unapproved"] = json!(rows);
    json["written"] = json!(true);
    if !u.land {
        // The poses the source in the games checkout still has approved
        // with the picture taken off.
        let there: Vec<&str> = p
            .source
            .as_deref()
            .map(|s| {
                plans
                    .iter()
                    .filter(|x| {
                        pose::record_path(s, &x.cell) != pose::record_path(&p.run, &x.cell)
                            && pose::read(s, &x.cell)
                                .is_some_and(|r| r.approved && r.picked == x.sha256)
                    })
                    .map(|x| x.cell.as_str())
                    .collect()
            })
            .unwrap_or_default();
        if !there.is_empty() {
            text.push_str(&format!(
                "The theme's source in the games checkout ({}) still has {} approved: run this again with --land --commit MESSAGE to take {} off there.\n",
                p.source.as_deref().map(|s| s.display().to_string()).unwrap_or_default(),
                there.join(", "),
                if there.len() == 1 { "it" } else { "them" }
            ));
        }
        return Outcome {
            json,
            text,
            exit: 0,
        };
    }
    let (Some(source), Some(root)) = (&p.source, &p.root) else {
        return Outcome {
            json,
            text,
            exit: 1,
        };
    };
    match land(&p.run, source, root, &plans, u.commit) {
        Ok(l) => {
            text.push_str(&l.text);
            json["landed"] = json!(true);
            json["files"] = json!(l.files);
            json["commit"] = json!(l.commit);
            json["push"] = json!(l.push);
            Outcome {
                json,
                text,
                exit: 0,
            }
        }
        Err(e) => {
            text.push_str(&format!(
                "The approvals are taken off in the home. In the games checkout: {e:#}\n"
            ));
            json["land_error"] = json!(format!("{e:#}"));
            Outcome {
                json,
                text,
                exit: 1,
            }
        }
    }
}

/// The parts of the `[unapproved]` table the command fills.
struct TakenOffArgs<'a> {
    why: &'a str,
    day: &'a str,
    now: u64,
}

impl TakenOffArgs<'_> {
    fn of(&self) -> pose::TakenOff {
        pose::TakenOff {
            by: "owner".to_owned(),
            given: "chat".to_owned(),
            at: self.day.to_owned(),
            at_ms: self.now,
            why: self.why.to_owned(),
            ..pose::TakenOff::default()
        }
    }
}

/// What landing did.
struct Landed {
    text: String,
    files: Vec<String>,
    commit: Option<String>,
    push: String,
}

/// Writes the home's `[unapproved]` table and `approved = false` into each
/// source record, leaving the rest of it as the source has it, stages the
/// records by path, and commits them by path with `message` when given. It
/// never pushes.
fn land(
    run: &Path,
    source: &Path,
    root: &Path,
    plans: &[Plan],
    message: Option<&str>,
) -> Result<Landed> {
    let at = root.display().to_string();
    let mut files: Vec<String> = Vec::new();
    for x in plans.iter().filter(|x| !x.source_done) {
        let home = pose::read(run, &x.cell)
            .ok_or_else(|| anyhow::anyhow!("{}: the home's record is gone", x.cell))?;
        let f = pose::record_path(source, &x.cell);
        if f != pose::record_path(run, &x.cell) {
            let mut s = pose::read(source, &x.cell)
                .ok_or_else(|| anyhow::anyhow!("{}: the source keeps no record of it", x.cell))?;
            s.approved = false;
            s.unapproved.clone_from(&home.unapproved);
            pose::write(source, &s).map_err(|e| anyhow::anyhow!(e))?;
        }
        files.push(
            below(root, &f).ok_or_else(|| anyhow::anyhow!("{} is not in {at}", f.display()))?,
        );
    }
    let push = format!("git -C {at} push origin {}", branch(root));
    if files.is_empty() {
        return Ok(Landed {
            text: format!("Nothing to land in {at}: the source's records have it already.\n"),
            files,
            commit: None,
            push,
        });
    }
    let mut add = vec!["add", "--"];
    add.extend(files.iter().map(String::as_str));
    crate::git::git(root, &add)?;
    let mut text = format!(
        "Written in the source's records in {at} and staged by path: {}\n",
        files.join(", ")
    );
    let commit = match message {
        Some(m) => {
            let mut args = vec!["commit", "-q", "-m", m, "--"];
            args.extend(files.iter().map(String::as_str));
            crate::git::git(root, &args).map_err(|e| {
                anyhow::anyhow!("the records are written and staged, and the commit failed: {e:#}")
            })?;
            let sha = crate::git::git(root, &["rev-parse", "--short", "HEAD"])?;
            text.push_str(&format!(
                "Committed {sha} there. Nothing was pushed. To push: {push}\n"
            ));
            Some(sha)
        }
        None => {
            text.push_str(&format!(
                "Not committed. Next: git -C {at} commit -m \"MESSAGE\" -- {}, then {push}\n",
                files.join(" ")
            ));
            None
        }
    };
    Ok(Landed {
        text,
        files,
        commit,
        push,
    })
}

/// The branch the checkout is on, for the push command.
fn branch(root: &Path) -> String {
    crate::git::git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .filter(|b| !b.is_empty() && b != "HEAD")
        .unwrap_or_else(|| "BRANCH".to_owned())
}

/// The folder of a theme's art.txt: THEME/theme, or THEME itself.
fn art_dir(theme: &Path) -> PathBuf {
    let t = theme.join("theme");
    if t.join("art.txt").is_file() {
        t
    } else {
        theme.to_owned()
    }
}

/// `gp theme pose unapprove`.
pub(crate) fn run(paths: &Paths, u: &Unapprove, dry_run: bool) -> Result<Outcome> {
    for (what, name) in [("game", u.game), ("theme", u.theme)] {
        if name.is_empty() || pose::safe(name) != name {
            bail!("{name:?} is no {what}'s name");
        }
    }
    let run = pose::run_dir(&paths.home, u.game, u.theme);
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!(
            "{} is not there: no run of that theme in this home",
            run.display()
        );
    }
    let src = crate::theme_pose::src_of(u.game, u.theme, None);
    let source = src
        .as_ref()
        .filter(|s| pose::has_source_run(s))
        .map(|s| pose::source_run(s));
    let root = src
        .as_ref()
        .and_then(|s| s.parent())
        .filter(|d| d.is_dir())
        .and_then(|d| crate::git::git(d, &["rev-parse", "--show-toplevel"]).ok())
        .map(PathBuf::from);
    let mut themes: Vec<(String, PathBuf)> = Vec::new();
    if let Some((_, d)) = crate::cli::cli()
        .own_themes(paths, u.game)
        .into_iter()
        .find(|(id, _)| id == u.theme)
    {
        let d = if d.join("art.txt").is_file() {
            d
        } else {
            art_dir(&d)
        };
        themes.push(("the page's copy of the theme".to_owned(), d));
    }
    if let Some(games) = crate::theme_template::games_root() {
        let d = art_dir(
            &games
                .join(pose::safe(u.game))
                .join("themes")
                .join(pose::safe(u.theme)),
        );
        if d.join("art.txt").is_file() {
            match themes.iter_mut().find(|(_, t)| *t == d) {
                // The page draws the games checkout's own theme.
                Some((label, _)) => label.push_str(", which is the games checkout's"),
                None => themes.push(("the games checkout's theme".to_owned(), d)),
            }
        }
    }
    let places = Places {
        run,
        source,
        root,
        themes,
    };
    Ok(run_on(&places, u, dry_run, gp_mcp::asks::now_ms()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_pose_editor::tests::figure;

    const GAME: &str = "agame";
    const THEME: &str = "alook";
    /// A time on 2026-12-08, in ms since the epoch.
    const NOW: u64 = 1_796_770_000_000;

    /// A made-up run under `d`: Y01 approved with its second of three
    /// candidates at NOW less an hour, Y02 open with one, and sheets that
    /// draw Y01 as sprite-guest-5a and Y02 as sprite-guest-5b; a theme
    /// whose art.txt draws sprite-guest-5a from Y01's fitted file and
    /// 5b from a file of its own, with frame-checks.txt naming the fit.
    struct Made {
        run: PathBuf,
        art: PathBuf,
        shas: Vec<String>,
    }

    fn made_up(d: &Path) -> Made {
        let run = pose::run_dir(&crate::test_paths(d).home, GAME, THEME);
        std::fs::create_dir_all(run.join("poses")).unwrap();
        std::fs::create_dir_all(run.join("sheets")).unwrap();
        std::fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [{"id": "sheet-1", "cells": [
                {"cell": "Y01", "pictures": [["sprite-guest-5a"]], "size": [32, 32]},
                {"cell": "Y02", "parts": [{"picture": "sprite-guest-5b", "at": [0, 0]}], "size": [32, 32]}
            ]}]})
            .to_string(),
        )
        .unwrap();
        let mut shas = Vec::new();
        for (i, cell) in ["Y01", "Y01", "Y01", "Y02"].into_iter().enumerate() {
            let f = d.join(format!("made-{i}.png"));
            std::fs::write(&f, figure([10 + 40 * i as u8, 200, 10, 255]).png()).unwrap();
            let made = pose::Made {
                model: "seedream5.5",
                credits: 4,
                outline: Some(0.9),
                prompt: "Draw him.",
                refs: vec!["orig".into()],
            };
            shas.push(pose::add_candidate(&run, cell, &f, &made).unwrap().sha256);
        }
        let mut r = pose::approve(&run, "Y01", Some(&shas[1])).unwrap();
        r.approved_ms = NOW - 3_600_000;
        r.kept = Some(pose::Decision {
            by: "owner".into(),
            at: "2026-12-03".into(),
            why: "it stays".into(),
            picture: shas[1].clone(),
            ..Default::default()
        });
        pose::write(&run, &r).unwrap();
        let art = d.join("themes/alook/theme");
        std::fs::create_dir_all(art.join("art/obj")).unwrap();
        std::fs::write(art.join("art/sprite-guest-5a.png"), b"fitted 5a").unwrap();
        std::fs::write(art.join("art/obj/mine.png"), b"mine").unwrap();
        let fitted = sha_of_file(&art.join("art/sprite-guest-5a.png")).unwrap();
        std::fs::write(
            art.join("art.txt"),
            "gp-art 1\nscale 8\n# a note\npic sprite-guest-5a art/sprite-guest-5a.png 32 32 0 0\npic sprite-guest-5b art/obj/mine.png 32 32 0 0\npic sprite-other-01 art/sprite-other-01.png 32 32 0 0\n",
        )
        .unwrap();
        std::fs::write(
            art.join("frame-checks.txt"),
            format!("gp-frame-checks 1\n# about\nsprite-guest-5a Y01 {fitted} ok\n"),
        )
        .unwrap();
        Made { run, art, shas }
    }

    fn places(m: &Made) -> Places {
        Places {
            run: m.run.clone(),
            source: None,
            root: None,
            themes: vec![("the page's copy of the theme".into(), m.art.clone())],
        }
    }

    fn cells(c: &[&str]) -> Vec<String> {
        c.iter().map(|s| (*s).to_owned()).collect()
    }

    fn ask<'a>(cells: &'a [String], why: &'a str) -> Unapprove<'a> {
        Unapprove {
            game: GAME,
            theme: THEME,
            cells,
            why,
            land: false,
            commit: None,
        }
    }

    /// Every file under `d` with its bytes, but git's own.
    fn walk(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut todo = vec![d.to_owned()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n != ".git") {
                        todo.push(p);
                    }
                } else {
                    out.push((p.clone(), std::fs::read(&p).unwrap_or_default()));
                }
            }
        }
        out.sort();
        out
    }

    /// The approval comes off the record and nothing else of it does: the
    /// picked picture, the approved prompt, references and recipe, the
    /// [kept] table and every candidate stay, and [unapproved] says who,
    /// when, why and of which picture. A verdict line `unapproved` is kept
    /// with the why. A dry run says the same and writes nothing.
    #[test]
    fn the_approval_comes_off_and_nothing_else_does() {
        let d = tempfile::tempdir().unwrap();
        let m = made_up(d.path());
        let before = pose::read(&m.run, "Y01").unwrap();
        let cands = pose::candidates(&m.run, "Y01");
        let files = walk(d.path());
        let c = cells(&["Y01"]);
        let u = ask(&c, "  the earlier picture reads better ");

        let o = run_on(&places(&m), &u, true, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text.starts_with(&format!(
                "agame alook: 1 pose to take the approval off, on the owner's word: \"the earlier picture reads better\"\n  Y01  {}  round 2 of 3, approved 2026-12-08 ",
                pose::sha12(&m.shas[1])
            )),
            "{}",
            o.text
        );
        assert!(
            o.text
                .ends_with("dry run: nothing taken off, nothing written\n"),
            "{}",
            o.text
        );
        assert_eq!(walk(d.path()), files, "a dry run wrote something");

        let o = run_on(&places(&m), &u, false, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        let after = pose::read(&m.run, "Y01").unwrap();
        assert!(!after.approved);
        let t = after.unapproved.clone().unwrap();
        assert_eq!(
            t,
            pose::TakenOff {
                by: "owner".into(),
                given: "chat".into(),
                at: "2026-12-08".into(),
                at_ms: NOW,
                why: "the earlier picture reads better".into(),
                picture: m.shas[1].clone(),
                approved_ms: NOW - 3_600_000,
            }
        );
        // Everything else as it was.
        assert_eq!(
            pose::Record {
                approved: true,
                unapproved: None,
                ..after.clone()
            },
            before
        );
        assert!(after.approved_recipe.is_some() && !after.approved_prompt.is_empty());
        assert_eq!(pose::candidates(&m.run, "Y01"), cands);
        let text = std::fs::read_to_string(pose::record_path(&m.run, "Y01")).unwrap();
        assert!(
            !text.contains("[approved]") && text.contains("[unapproved]"),
            "{text}"
        );
        let v = theme_verdicts::read(&m.run);
        assert_eq!(v.len(), 1);
        assert_eq!(
            (
                v[0].kind,
                v[0].cell.as_str(),
                v[0].words.as_str(),
                v[0].by.as_str()
            ),
            (
                Kind::Unapproved,
                "Y01",
                "the earlier picture reads better",
                "chat"
            )
        );
        assert_eq!(
            v[0].pictures,
            [Picture {
                sha256: m.shas[1].clone(),
                round: 2
            }]
        );
        assert!(o.text.contains("  Y01  "), "{}", o.text);
        assert!(
            o.text.contains("approval taken off in the home"),
            "{}",
            o.text
        );

        // A later approval clears the table.
        let r = pose::approve(&m.run, "Y01", Some(&m.shas[0])).unwrap();
        assert!(r.approved && r.unapproved.is_none());
    }

    /// Refused, all at once and with nothing written: a pose that is not
    /// approved, one taken off already (saying when and why), a cell that
    /// is no pose's, a name that is no cell's, a cell named twice, a pose
    /// with a paid make in flight, and an empty why. A make that ended,
    /// or one that started more than half an hour ago, does not refuse.
    #[test]
    fn refusals_write_nothing() {
        let d = tempfile::tempdir().unwrap();
        let m = made_up(d.path());
        let making = m.run.join("poses/Y01.making.json");
        std::fs::write(
            &making,
            json!({"state": "making", "at_ms": NOW - 60_000}).to_string(),
        )
        .unwrap();
        let files = walk(d.path());
        let c = cells(&["Y02", "Y09", "a/b", "Y01", "Y01"]);
        for dry in [true, false] {
            let o = run_on(&places(&m), &ask(&c, " "), dry, NOW);
            assert_eq!(o.exit, 1, "{}", o.text);
            for why in [
                "Nothing was taken off and nothing was written:\n",
                "--why is empty",
                "Y02 is not approved (the run keeps its candidates and no record), so there is no approval to take off",
                "Y09 is no pose of this run: ",
                "\"a/b\" names no cell",
                "Y01 has a paid make in flight (",
                "says making since 2026-12-08 ",
                "Y01 is named twice",
            ] {
                assert!(o.text.contains(why), "{why}\n{}", o.text);
            }
            assert_eq!(walk(d.path()), files);
        }
        // Ended, or too old to be in flight: taken off.
        for state in [
            json!({"state": "done", "at_ms": NOW - 60_000}),
            json!({"state": "making", "at_ms": NOW - MAKING_FRESH_MS - 1}),
        ] {
            std::fs::write(&making, state.to_string()).unwrap();
            let c = cells(&["Y01"]);
            let o = run_on(&places(&m), &ask(&c, "no"), true, NOW);
            assert_eq!(o.exit, 0, "{}", o.text);
        }
        let c = cells(&["Y01"]);
        let o = run_on(&places(&m), &ask(&c, "the old one"), false, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        let o = run_on(&places(&m), &ask(&c, "again"), false, NOW);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains(
                "Y01 is not approved: its approval was taken off by owner on 2026-12-08: \"the old one\"; --land carries that"
            ),
            "{}",
            o.text
        );
        assert_eq!(theme_verdicts::read(&m.run).len(), 1);
    }

    /// The theme's lines: one that draws the pose's fitted picture (the
    /// fit's file, named in frame-checks.txt with its sha256) is a warning
    /// with its line; a line that draws a file of the theme's own is said
    /// as that; the fit's file drawn by no line is said; and no file of
    /// the theme is changed. With the line put back by hand, nothing still
    /// draws it. A fit's file whose bytes are no longer the fit's is not
    /// taken for the pose's picture.
    #[test]
    fn the_theme_is_read_and_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let m = made_up(d.path());
        let theme_files = walk(&m.art);
        let c = cells(&["Y01"]);
        let o = run_on(&places(&m), &ask(&c, "no"), true, NOW);
        assert!(
            o.text.contains(&format!(
                "  Y01, picture sprite-guest-5a\n    the page's copy of the theme, {}\n      line 4: pic sprite-guest-5a art/sprite-guest-5a.png 32 32 0 0\n        warning: draws art/sprite-guest-5a.png, the picture Y01's fit wrote (frame-checks.txt names it), whose approval is taken off\n",
                m.art.join("art.txt").display()
            )),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("warning: 1 line above still draws a picture whose approval is taken off. Change it by hand"),
            "{}",
            o.text
        );
        assert_eq!(o.json["still_drawn"], 1);
        assert_eq!(
            o.json["theme_lines"][0]["themes"][0]["lines"][0]["draws_fitted"],
            true
        );
        let o = run_on(&places(&m), &ask(&c, "no"), false, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(walk(&m.art), theme_files, "the theme was changed");

        // Put back by hand: a file of the theme's own.
        let art = std::fs::read_to_string(m.art.join("art.txt"))
            .unwrap()
            .replace(
                "pic sprite-guest-5a art/sprite-guest-5a.png",
                "pic sprite-guest-5a art/obj/mine.png",
            );
        std::fs::write(m.art.join("art.txt"), art).unwrap();
        let names = pictures_of(&m.run, "Y01");
        let dr = drawn("here", &m.art, "Y01", &names);
        assert_eq!(dr.lines.len(), 1);
        assert!(!dr.lines[0].draws_fitted && !dr.lines[0].fit_file_not_this_poses);
        assert_eq!(dr.fitted_not_drawn, ["art/sprite-guest-5a.png"]);
        let (t, still) = theme_text(&places(&m), &[("Y01".into(), vec![dr])]);
        assert_eq!(still, 0);
        assert!(
            t.contains("        draws art/obj/mine.png, a file of the theme's own, not Y01's fitted picture art/sprite-guest-5a.png\n      art/sprite-guest-5a.png, the picture Y01's fit wrote, is drawn by no line\n"),
            "{t}"
        );
        assert!(t.contains("No line above draws a picture whose approval is taken off."));

        // The fit's file drawn again, its bytes another's: not the pose's.
        let art = std::fs::read_to_string(m.art.join("art.txt"))
            .unwrap()
            .replace(
                "art/obj/mine.png 32 32 0 0\npic sprite-guest-5b",
                "art/sprite-guest-5a.png 32 32 0 0\npic sprite-guest-5b",
            );
        std::fs::write(m.art.join("art.txt"), art).unwrap();
        std::fs::write(m.art.join("art/sprite-guest-5a.png"), b"a script's").unwrap();
        let dr = drawn("here", &m.art, "Y01", &names);
        assert!(!dr.lines[0].draws_fitted && dr.lines[0].fit_file_not_this_poses);
        // A pose's picture no line names.
        let dr = drawn("here", &m.art, "Y01", &["sprite-guest-77".to_owned()]);
        assert!(dr.no_line.contains(&"sprite-guest-77".to_owned()), "{dr:?}");
    }

    /// A games checkout in `root` whose theme source keeps the run's Y01
    /// record as it is now, committed.
    fn checkout(root: &Path, run: &Path) -> PathBuf {
        let git = |args: &[&str]| crate::git::git(root, args).unwrap();
        let source = root.join("agame/themes/alook-src/pose-run");
        std::fs::create_dir_all(source.join("poses")).unwrap();
        std::fs::copy(
            pose::record_path(run, "Y01"),
            pose::record_path(&source, "Y01"),
        )
        .unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "first"]);
        source
    }

    /// --land writes approved = false and the [unapproved] table into the
    /// source's record, leaving the rest as the source has it, and stages
    /// it by path; --commit commits it by path, and nothing is pushed. A
    /// checkout with staged changes, and a source record approved with
    /// another picture, refuse before anything is written. A pose taken
    /// off in the home before is landed alone.
    #[test]
    fn land_carries_the_record_and_commits_it_by_path() {
        let d = tempfile::tempdir().unwrap();
        let m = made_up(d.path());
        let root = d.path().join("games");
        std::fs::create_dir_all(&root).unwrap();
        let source = checkout(&root, &m.run);
        let git = |args: &[&str]| crate::git::git(&root, args).unwrap();
        let mut p = places(&m);
        p.source = Some(source.clone());
        p.root = Some(root.clone());
        let c = cells(&["Y01"]);
        let mut u = ask(&c, "the earlier picture reads better");
        u.land = true;
        u.commit = Some("agame: Y01's approval taken off, the owner's word");

        // Staged changes: refused, nothing written.
        std::fs::write(root.join("mine.txt"), "mine\n").unwrap();
        git(&["add", "mine.txt"]);
        let files = walk(d.path());
        let o = run_on(&p, &u, false, NOW);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(o.text.contains("has staged changes"), "{}", o.text);
        assert_eq!(walk(d.path()), files);
        git(&["reset", "-q", "HEAD", "mine.txt"]);
        std::fs::remove_file(root.join("mine.txt")).unwrap();

        // The source decided otherwise: refused.
        let mut other = pose::read(&source, "Y01").unwrap();
        other.picked.clone_from(&m.shas[0]);
        pose::write(&source, &other).unwrap();
        let o = run_on(&p, &u, false, NOW);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text
                .contains("the source's record of Y01 is approved with another picture"),
            "{}",
            o.text
        );
        assert!(pose::approved(&m.run, "Y01"));
        git(&["checkout", "--", "."]);

        // The dry run says where.
        let o = run_on(&p, &u, true, NOW);
        assert!(
            o.text.contains(&format!(
                "would write the same into the source's records in {} (agame/themes/alook-src/pose-run/poses/Y01.toml) and commit them there by path\n",
                root.display()
            )),
            "{}",
            o.text
        );

        // The source's record has a word of its own the home lacks.
        let mut own = pose::read(&source, "Y01").unwrap();
        own.copied_from = "the source's own words".into();
        pose::write(&source, &own).unwrap();
        git(&["commit", "-q", "-am", "source words"]);
        let o = run_on(&p, &u, false, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        let s = pose::read(&source, "Y01").unwrap();
        assert!(!s.approved);
        assert_eq!(s.unapproved, pose::read(&m.run, "Y01").unwrap().unapproved);
        assert_eq!(s.copied_from, "the source's own words");
        assert_eq!(s.picked, m.shas[1]);
        assert_eq!(git(&["status", "--porcelain"]), "");
        assert_eq!(
            git(&["log", "-1", "--format=%s"]),
            "agame: Y01's approval taken off, the owner's word"
        );
        assert_eq!(
            git(&["show", "--name-only", "--format=", "HEAD"]),
            "agame/themes/alook-src/pose-run/poses/Y01.toml"
        );
        let sha = git(&["rev-parse", "--short", "HEAD"]);
        assert!(
            o.text.contains(&format!(
                "Committed {sha} there. Nothing was pushed. To push: git -C {} push origin main\n",
                root.display()
            )),
            "{}",
            o.text
        );
        assert_eq!(o.json["landed"], true);

        // Taken off in the home alone first, then landed alone.
        let o = run_on(&p, &ask(&cells(&["Y01"]), "x"), false, NOW);
        assert_eq!(o.exit, 1, "{}", o.text);
        git(&["reset", "-q", "--hard", "HEAD~1"]);
        let mut back = pose::read(&m.run, "Y01").unwrap();
        back.approved = true;
        back.unapproved = None;
        pose::write(&m.run, &back).unwrap();
        let c1 = cells(&["Y01"]);
        let o = run_on(&p, &ask(&c1, "the earlier one"), false, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text
                .contains("still has Y01 approved: run this again with --land --commit MESSAGE to take it off there."),
            "{}",
            o.text
        );
        assert!(pose::approved(&source, "Y01"));
        let mut l = ask(&c1, "the earlier one");
        l.land = true;
        let o = run_on(&p, &l, false, NOW);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text.contains("taken off in the home already, landed now"),
            "{}",
            o.text
        );
        assert!(!pose::approved(&source, "Y01"));
        assert_eq!(
            git(&["status", "--porcelain"]),
            "M  agame/themes/alook-src/pose-run/poses/Y01.toml"
        );
        assert!(
            o.text.contains("Not committed. Next: git -C "),
            "{}",
            o.text
        );
        // One verdict line for each taking off in the home, none for the
        // landing alone.
        assert_eq!(theme_verdicts::read(&m.run).len(), 2);
    }
}
