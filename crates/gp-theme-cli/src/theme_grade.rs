//! `gp theme grade` (GitHub issue 123): the graded checks of a model-made
//! candidate (gp_theme::grade): pixel size against the approved picture
//! and the theme, parts added outside the approved picture's and the
//! original's silhouettes, and the distance from the approved colours.
//!
//! - `files CANDIDATE --approved FILE [--original FILE]`: one candidate's
//!   grade, from pictures named.
//! - `pose GAME THEME CELL [SHA...]`: the pose's candidates (or those
//!   named) against its approved picture and its original; with `--write`
//!   each check that refuses one is a verdict of `check:NAME` in the
//!   theme's verdicts.
//! - `report GAME THEME`: each check's agreement with the person's
//!   verdicts on candidates of poses, at its default threshold and at the
//!   one the verdicts set.
//!
//! A theme's candidates are graded at the thresholds the person's
//! verdicts set, the defaults while there is none (GitHub issue 289).
//!
//! It reads pictures only: no call, no picture written.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::Subcommand;
use gp_mcp::pose;
use gp_theme::grade::{self, Grade, Judged, Thresholds};
use gp_theme::pix::Rgba;
use gp_theme_records::verdict::{self, Kind, Verdict};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_verdict::Theme;

#[derive(Subcommand)]
pub enum GradeCmd {
    /// Grade one candidate from pictures named: against the approved
    /// picture and, when given, the original frame.
    Files {
        candidate: PathBuf,
        #[arg(long)]
        approved: PathBuf,
        #[arg(long)]
        original: Option<PathBuf>,
        /// The theme's art pixels a game pixel, for the pixel-size check
        /// against the theme.
        #[arg(long)]
        pixel_scale: Option<u32>,
    },
    /// Grade a pose's candidates (or those named by sha256 or a prefix)
    /// against its approved picture and its original. --write keeps each
    /// refusal as a verdict of the check (check:NAME).
    Pose {
        #[command(flatten)]
        at: Theme,
        cell: String,
        shas: Vec<String>,
        /// The run folder (default: the home's run of the theme).
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        #[arg(long)]
        write: bool,
    },
    /// Each check's agreement with the person's verdicts on the poses'
    /// candidates, at its default threshold and at the one they set.
    Report {
        #[command(flatten)]
        at: Theme,
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
}

/// The theme's source folder.
fn src_of(at: &Theme) -> Result<PathBuf> {
    let Some(games) = gp_cli_kit::games::games_dir(at.games.as_deref()) else {
        bail!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(at.games.as_deref())
        );
    };
    let src = games
        .join(&at.game)
        .join("themes")
        .join(format!("{}-src", at.theme));
    if !src.is_dir() {
        bail!("{} is not there", src.display());
    }
    Ok(src)
}

/// The theme's pixel as a share of the figure: one over the original
/// figure's height in game pixels (4 of the original's pixels each) times
/// the theme's scale.
fn theme_share(original: Option<&Rgba>, scale: Option<u32>) -> Option<f64> {
    let s = f64::from(scale.filter(|s| *s > 0)?);
    let h = grade::solid(original?).bbox()?[3];
    Some(4.0 / (f64::from(h) * s))
}

/// A candidate's picture by its sha256: the source's kept pictures, then
/// the run's pose folder and kept pictures.
fn picture(src: &Path, run: &Path, cell: &str, sha: &str) -> Option<PathBuf> {
    [
        pose::source_run(src)
            .join("kept")
            .join(format!("{sha}.png")),
        run.join("poses")
            .join(pose::safe(cell))
            .join(format!("{sha}.png")),
        run.join("kept").join(format!("{sha}.png")),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

fn grade_json(g: &Grade) -> Value {
    json!({
        "pixel_size": {"candidate_block": g.candidate.block, "candidate_strength": g.candidate.strength,
            "candidate_share": g.candidate.share, "approved_block": g.approved.block,
            "approved_share": g.approved.share, "theme_share": g.theme_share, "coarser": g.coarser},
        "added": {"largest": g.added.largest, "outside": g.added.outside,
            "parts": g.added.parts.iter().take(5).map(|p| json!({"area": p.area, "box": p.bbox})).collect::<Vec<_>>()},
        "palette": g.palette,
        "refused": g.refused.iter().map(|(c, w)| json!({"check": c, "why": w})).collect::<Vec<_>>(),
    })
}

/// The part-region score in a line (GitHub issue 203): how well the
/// candidate's parts land in the original's parts' regions. A number, not
/// a check yet: no verdict has set a threshold for it.
fn part_words(part: Option<f64>) -> String {
    part.map_or(String::new(), |p| {
        format!("  parts: {p:.3} of each part's colour in its own region\n")
    })
}

fn grade_words(g: &Grade) -> String {
    let mut t = format!(
        "  pixel size: blocks of {} ({:.4} of the figure, grid strength {:.2}); the approved picture's {} ({:.4}){}: {:.2} times\n  added parts: the largest {:.2}% of the figure, {:.2}% outside in all, {} parts\n  palette: {:.3} from the approved colours\n",
        g.candidate.block,
        g.candidate.share,
        g.candidate.strength,
        g.approved.block,
        g.approved.share,
        g.theme_share
            .map_or(String::new(), |s| format!("; the theme's pixel {s:.4}")),
        g.coarser,
        g.added.largest * 100.0,
        g.added.outside * 100.0,
        g.added.parts.len(),
        g.palette
    );
    if g.refused.is_empty() {
        t.push_str("  passes every check\n");
    }
    for (c, w) in &g.refused {
        let _ = writeln!(t, "  REFUSED by {c}: {w}");
    }
    t
}

pub fn run(cmd: &GradeCmd, paths: &gp_evidence::Paths) -> Result<Outcome> {
    match cmd {
        GradeCmd::Files {
            candidate,
            approved,
            original,
            pixel_scale,
        } => {
            let c = Rgba::load(candidate).map_err(anyhow::Error::msg)?;
            let a = Rgba::load(approved).map_err(anyhow::Error::msg)?;
            let o = original
                .as_ref()
                .map(|o| Rgba::load(o).map_err(anyhow::Error::msg))
                .transpose()?;
            let g = grade::grade(
                &c,
                &a,
                o.as_ref(),
                theme_share(o.as_ref(), *pixel_scale),
                // Pictures named, of no theme: no verdict sets a threshold.
                &Thresholds::default(),
            );
            let part = o.as_ref().and_then(|o| gp_theme::guide::part_score(&c, o));
            let mut j = grade_json(&g);
            j["part_score"] = json!(part);
            Ok(Outcome::ok(
                j,
                format!(
                    "{}\n{}{}",
                    candidate.display(),
                    grade_words(&g),
                    part_words(part)
                )
                .trim_end()
                .to_owned(),
            ))
        }
        GradeCmd::Pose {
            at,
            cell,
            shas,
            run,
            write,
        } => {
            let src = src_of(at)?;
            let run = run
                .clone()
                .unwrap_or_else(|| pose::run_dir(&paths.home, &at.game, &at.theme));
            pose_grades(&src, &run, cell, shas, *write)
        }
        GradeCmd::Report { at, run } => {
            let src = src_of(at)?;
            let run = run
                .clone()
                .unwrap_or_else(|| pose::run_dir(&paths.home, &at.game, &at.theme));
            report(&src, &run)
        }
    }
}

/// The pose's approved picture now, by its sha256, from the source's
/// records.
fn approved_of(src: &Path, cell: &str) -> Option<String> {
    let text = std::fs::read_to_string(
        pose::source_run(src)
            .join("poses")
            .join(format!("{}.toml", pose::safe(cell))),
    )
    .ok()?;
    let p = gp_theme_records::picture::read_pose_text(&text).ok()?;
    verdict::approved_version(&p)
}

/// What a pose's grades are measured against: its approved picture, its
/// original and the theme's pixel.
struct Against {
    approved_sha: String,
    approved: Rgba,
    original: Option<Rgba>,
    share: Option<f64>,
}

fn against(src: &Path, run: &Path, cell: &str) -> Result<Against, String> {
    let sha = approved_of(src, cell).ok_or_else(|| {
        format!("{cell} has no approved picture in the theme's source to grade against")
    })?;
    let file = picture(src, run, cell, &sha).ok_or_else(|| {
        format!(
            "{cell}: its approved picture {} is not on this machine",
            &sha[..12]
        )
    })?;
    let approved = Rgba::load(&file)?;
    let original = Rgba::load(&pose::original_path(run, cell)).ok();
    let scale = gp_theme_records::theme::read(src)
        .ok()
        .and_then(|s| s.pixel_scale);
    let share = theme_share(original.as_ref(), scale);
    Ok(Against {
        approved_sha: sha,
        approved,
        original,
        share,
    })
}

fn pose_grades(
    src: &Path,
    run: &Path,
    cell: &str,
    shas: &[String],
    write: bool,
) -> Result<Outcome> {
    let a = against(src, run, cell).map_err(anyhow::Error::msg)?;
    let (t, set) = thresholds(src, run)?;
    let mut cands: Vec<(String, Option<u32>)> = pose::candidates(run, cell)
        .into_iter()
        .map(|c| (c.sha256, Some(c.round)))
        .collect();
    if cands.is_empty() {
        // The source keeps the candidates' lines when the home has none.
        cands = pose::candidates(&pose::source_run(src), cell)
            .into_iter()
            .map(|c| (c.sha256, Some(c.round)))
            .collect();
    }
    let mut want: Vec<(String, Option<u32>)> = Vec::new();
    for s in shas {
        match cands
            .iter()
            .filter(|(c, _)| c.starts_with(s.as_str()))
            .count()
        {
            1 => want.push(
                cands
                    .iter()
                    .find(|(c, _)| c.starts_with(s.as_str()))
                    .cloned()
                    .unwrap_or_default(),
            ),
            0 if s.len() == 64 => want.push((s.clone(), None)),
            0 => bail!("{cell} has no candidate {s}"),
            n => bail!("{s} names {n} candidates of {cell}: give more of it"),
        }
    }
    if shas.is_empty() {
        want = cands
            .into_iter()
            .filter(|(c, _)| *c != a.approved_sha)
            .collect();
    }
    let mut text = format!(
        "{cell}: graded against its approved picture {}{}, {}\n",
        &a.approved_sha[..12],
        if a.original.is_some() {
            " and its original"
        } else {
            " (no original on this machine)"
        },
        thresholds_words(&t, set)
    );
    let mut out = Vec::new();
    let mut kept = Vec::new();
    for (sha, round) in &want {
        let Some(f) = picture(src, run, cell, sha) else {
            let _ = writeln!(
                text,
                "{} not on this machine, not graded",
                &sha[..12.min(sha.len())]
            );
            continue;
        };
        let c = Rgba::load(&f).map_err(anyhow::Error::msg)?;
        let g = grade::grade(&c, &a.approved, a.original.as_ref(), a.share, &t);
        let part = a
            .original
            .as_ref()
            .and_then(|o| gp_theme::guide::part_score(&c, o));
        let _ = writeln!(
            text,
            "{}{}:\n{}{}",
            &sha[..12],
            round.map_or(String::new(), |r| format!(" R{r}")),
            grade_words(&g),
            part_words(part).trim_end()
        );
        for (check, why) in &g.refused {
            let mut v = Verdict::new(
                &verdict::pose(cell),
                sha,
                Kind::Refuse,
                why,
                &format!("check:{check}"),
                gp_mcp::asks::now_ms(),
            )
            .given("grade");
            v.round = *round;
            kept.push(v);
        }
        out.push(
            json!({"sha256": sha, "round": round, "grade": grade_json(&g), "part_score": part}),
        );
    }
    if write && !kept.is_empty() {
        verdict::append(src, &kept).map_err(anyhow::Error::msg)?;
        let _ = writeln!(
            text,
            "{} refusals kept as the checks' verdicts in {}",
            kept.len(),
            verdict::path(src).display()
        );
    }
    Ok(Outcome::ok(
        json!({"cell": cell, "approved": a.approved_sha, "graded": out, "written": write && !kept.is_empty(),
            "set_by_verdicts": set,
            "thresholds": {"pixel_size": t.coarser, "added_part": t.added, "palette": t.palette}}),
        text.trim_end().to_owned(),
    ))
}

/// The person's verdicts on poses' candidates, each the last they gave
/// on that candidate: accepted (approve, keep) or refused (refuse,
/// request_changes), by cell and sha256.
pub(crate) fn judged_by_person(vs: &[Verdict]) -> Vec<(String, String, bool, String)> {
    let mut last: std::collections::BTreeMap<(String, String), &Verdict> = Default::default();
    for v in vs.iter().filter(|v| v.by_person()) {
        let Some(cell) = v.what.asset.strip_prefix("pose/") else {
            continue;
        };
        if !(v.kind.approves() || v.kind.refuses()) {
            continue;
        }
        let k = (cell.to_owned(), v.what.sha256.clone());
        if last.get(&k).is_none_or(|w| w.at_ms <= v.at_ms) {
            last.insert(k, v);
        }
    }
    last.into_iter()
        .map(|((c, s), v)| (c, s, v.kind.refuses(), v.reason.clone()))
        .collect()
}

/// A candidate the person judged, graded at the defaults: its cell,
/// sha256, whether they refused it, their reason, and its grade.
type Row = (String, String, bool, String, Grade);

/// The candidates of poses the person judged, each graded against its
/// pose's approved picture at the default thresholds (a grade's numbers
/// don't depend on them), and those that could not be graded, with why.
fn judged_grades(src: &Path, run: &Path) -> Result<(Vec<Row>, Vec<String>)> {
    let vs = verdict::read(src).map_err(anyhow::Error::msg)?;
    let judged = judged_by_person(&vs);
    let mut rows = Vec::new();
    let mut skipped = Vec::new();
    let mut cache: std::collections::BTreeMap<String, Option<Against>> = Default::default();
    for (cell, sha, refused, reason) in &judged {
        let a = cache
            .entry(cell.clone())
            .or_insert_with(|| against(src, run, cell).ok());
        let Some(a) = a.as_ref() else {
            skipped.push(format!("{cell}: no approved picture on this machine"));
            continue;
        };
        if *sha == a.approved_sha {
            continue;
        }
        let Some(f) = picture(src, run, cell, sha) else {
            skipped.push(format!("{cell} {}: not on this machine", &sha[..12]));
            continue;
        };
        let Ok(c) = Rgba::load(&f) else {
            skipped.push(format!("{cell} {}: can't be read", &sha[..12]));
            continue;
        };
        let g = grade::grade(
            &c,
            &a.approved,
            a.original.as_ref(),
            a.share,
            &Thresholds::default(),
        );
        rows.push((cell.clone(), sha.clone(), *refused, reason.clone(), g));
    }
    Ok((rows, skipped))
}

fn judged_of(rows: &[Row]) -> Vec<Judged> {
    rows.iter()
        .map(|(_, _, r, _, g)| Judged {
            numbers: grade::numbers(g),
            refused: *r,
        })
        .collect()
}

/// The thresholds a theme's candidates are graded at (GitHub issue 289):
/// those the person's verdicts set, or the defaults while they judged
/// nothing that can be graded here. True when the verdicts set them.
fn thresholds(src: &Path, run: &Path) -> Result<(Thresholds, bool)> {
    let (rows, _) = judged_grades(src, run)?;
    Ok(grade::fitted(&judged_of(&rows)).map_or((Thresholds::default(), false), |t| (t, true)))
}

fn thresholds_words(t: &Thresholds, set: bool) -> String {
    format!(
        "at the thresholds {} (pixel size {:.3}, added part {:.4}, palette {:.3})",
        if set {
            "the person's verdicts set"
        } else {
            "by default: no verdict of the person's can be graded"
        },
        t.coarser,
        t.added,
        t.palette
    )
}

fn report(src: &Path, run: &Path) -> Result<Outcome> {
    let (rows, skipped) = judged_grades(src, run)?;
    let js = judged_of(&rows);
    let d = Thresholds::default();
    let fitted = grade::fit(&js, &d);
    let set = grade::fitted(&js);
    let t = set.unwrap_or_default();
    let defaults = [d.coarser, d.added, d.palette];
    let refused_n = js.iter().filter(|j| j.refused).count();
    let mut text = format!(
        "{} candidates of poses the person judged ({} refused, {} accepted), each against its pose's approved picture\n",
        js.len(),
        refused_n,
        js.len() - refused_n
    );
    let mut checks = Vec::new();
    for (k, name) in grade::CHECKS.iter().enumerate() {
        let at_default = js
            .iter()
            .filter(|j| (j.numbers[k] > defaults[k]) == j.refused)
            .count();
        let f = fitted[k];
        let _ = writeln!(
            text,
            "  {name}: agrees on {at_default} of {} at {:.3} (default); {} of {} at {:.3} (set by the verdicts)",
            js.len(),
            defaults[k],
            f.agree,
            f.of,
            f.threshold
        );
        checks.push(
            json!({"check": name, "default": defaults[k], "agree_at_default": at_default,
            "threshold": f.threshold, "agree": f.agree, "of": f.of}),
        );
    }
    let together = rows
        .iter()
        .filter(|r| r.4.refused.is_empty() != r.2)
        .count();
    // The grades held to the thresholds the verdicts set: what `grade
    // pose` refuses now.
    let rows: Vec<Row> = rows
        .into_iter()
        .map(|(c, s, r, w, g)| (c, s, r, w, grade::held_to(g, &t)))
        .collect();
    let together_set = rows
        .iter()
        .filter(|r| r.4.refused.is_empty() != r.2)
        .count();
    let _ = writeln!(
        text,
        "  all checks together: agree on {together} of {} at the defaults, {together_set} {}",
        rows.len(),
        thresholds_words(&t, set.is_some())
    );
    for (cell, sha, _, reason, g) in rows.iter().filter(|r| r.2) {
        let _ = writeln!(
            text,
            "  refused {cell} {}: \"{reason}\": {}",
            &sha[..12],
            if g.refused.is_empty() {
                "no check refuses it".to_owned()
            } else {
                g.refused
                    .iter()
                    .map(|(c, _)| *c)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
    }
    if !skipped.is_empty() {
        let _ = writeln!(
            text,
            "  {} judged candidates not graded (the first: {})",
            skipped.len(),
            skipped[0]
        );
    }
    Ok(Outcome::ok(
        json!({"judged": js.len(), "refused": refused_n, "checks": checks, "together": together,
            "together_set": together_set, "set_by_verdicts": set.is_some(),
            "thresholds": {"pixel_size": t.coarser, "added_part": t.added, "palette": t.palette},
            "rows": rows.iter().map(|(c, s, r, w, g)| json!({"cell": c, "sha256": s, "refused": r, "reason": w, "grade": grade_json(g)})).collect::<Vec<_>>(),
            "skipped": skipped}),
        text.trim_end().to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_last_word_on_each_candidate_is_what_is_graded_against() {
        let a = verdict::pose("Y01");
        let h = |c: char| c.to_string().repeat(64);
        let vs = vec![
            Verdict::new(&a, &h('a'), Kind::Approve, "", verdict::OWNER, 1),
            Verdict::new(
                &a,
                &h('a'),
                Kind::RequestChanges,
                "his hat",
                verdict::OWNER,
                2,
            ),
            Verdict::new(&a, &h('b'), Kind::Refuse, "a hook", "check:added-part", 3),
            Verdict::new(&a, &h('c'), Kind::Keep, "", verdict::OWNER, 4),
            Verdict::new(&a, &h('d'), Kind::Unlock, "", verdict::OWNER, 5),
            Verdict::new("theme", &h('e'), Kind::Approve, "", verdict::OWNER, 6),
        ];
        let j = judged_by_person(&vs);
        assert_eq!(
            j,
            vec![
                ("Y01".to_owned(), h('a'), true, "his hat".to_owned()),
                ("Y01".to_owned(), h('c'), false, String::new()),
            ]
        );
    }

    /// A made-up figure on a magenta key: a box in smooth colour steps,
    /// or flat in blocks of `block`.
    fn figure(block: u32) -> Rgba {
        let (w, h) = (240, 360);
        let mut img = Rgba::new(w, h);
        img.pixels.fill([255, 0, 255, 255]);
        for y in h / 6..5 * h / 6 {
            for x in w / 3..2 * w / 3 {
                let (bx, by) = (x / block * block, y / block * block);
                let (r, g) = ((bx.max(w / 3) - w / 3) * 2, by.max(h / 6) - h / 6);
                img.set(x, y, [r as u8, g as u8, 120, 255]);
            }
        }
        img
    }

    /// GitHub issue 289: `grade pose` holds a candidate to the thresholds
    /// the person's verdicts set. With no verdict a coarse candidate is
    /// refused at the default; once the person kept one as coarse, the
    /// fit moves the threshold and the same candidate passes.
    #[test]
    fn a_pose_is_graded_at_the_thresholds_the_verdicts_set_else_the_defaults() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        let run = pose::source_run(&src);
        let approved =
            crate::theme_catalogue::tests::approved_pose(&run, "R01", "hero", 200, &|_| {});
        std::fs::write(pose::picture(&run, "R01", &approved), figure(1).png()).unwrap();
        let coarse = |n: u32| {
            let sha = format!("{n}").repeat(64);
            std::fs::write(pose::picture(&run, "R01", &sha), figure(n).png()).unwrap();
            sha
        };
        let (kept, other) = (coarse(8), coarse(6));
        let graded = |sha: &str| {
            let o = pose_grades(&src, &run, "R01", &[sha.to_owned()], false).unwrap();
            let refused: Vec<String> = o.json["graded"][0]["grade"]["refused"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["check"].as_str().unwrap().to_owned())
                .collect();
            (o, refused)
        };
        let (o, refused) = graded(&other);
        assert_eq!(refused, ["pixel-size"], "{}", o.text);
        assert_eq!(o.json["set_by_verdicts"], false);
        assert_eq!(
            o.json["thresholds"]["pixel_size"],
            Thresholds::default().coarser
        );
        assert!(
            o.text.contains("at the thresholds by default"),
            "{}",
            o.text
        );

        // The person keeps the coarser one.
        verdict::append(
            &src,
            &[Verdict::new(
                &verdict::pose("R01"),
                &kept,
                Kind::Keep,
                "",
                verdict::OWNER,
                1,
            )],
        )
        .unwrap();
        let (o, refused) = graded(&other);
        assert_eq!(refused, Vec::<String>::new(), "{}", o.text);
        assert_eq!(o.json["set_by_verdicts"], true);
        assert!(
            o.json["thresholds"]["pixel_size"].as_f64().unwrap() > Thresholds::default().coarser,
            "{}",
            o.json
        );
        assert!(
            o.text
                .contains("at the thresholds the person's verdicts set"),
            "{}",
            o.text
        );
        let rep = report(&src, &run).unwrap();
        assert_eq!(rep.json["set_by_verdicts"], true);
        assert_eq!(
            (&rep.json["together"], &rep.json["together_set"]),
            (&json!(0), &json!(1)),
            "{}",
            rep.text
        );
    }

    #[test]
    fn the_themes_pixel_is_one_game_pixel_at_its_scale() {
        let mut o = Rgba::new(8, 40);
        for y in 0..40 {
            o.set(2, y, [0, 0, 0, 255]);
        }
        // 40 pixels of the original are 10 game pixels; at scale 4, 40 art
        // pixels: one is 1/40 of the figure.
        assert_eq!(theme_share(Some(&o), Some(4)), Some(1.0 / 40.0));
        assert_eq!(theme_share(Some(&o), None), None);
    }
}
