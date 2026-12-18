//! `gp theme pose approve`: enter the approvals the owner gave for poses
//! they were shown, one after another, and land their patch.
//!
//! The command decides nothing. An approval is the owner's pick of one
//! candidate of a pose; they give it in the pose editor with APPROVE, or
//! in words to whoever showed them the poses. This command is for the
//! second case: it takes the cells the owner named and enters each
//! through the running gp serve's approve route, the one the editor's
//! button posts to, so the picture is pasted, fitted into the theme and
//! recorded exactly as the button does it.
//!
//! 1. Each `CELL` or `CELL=SHAPREFIX` is resolved in the run folder to
//!    one candidate: the newest whose picture is there, or the one the
//!    prefix names. A cell with no candidate, a prefix that names none or
//!    several, and a cell named twice refuse the whole call before
//!    anything is approved. With `--verdict CELL=SHAPREFIX` (the picture
//!    the owner was shown and approved, `--shown` where), every cell needs
//!    one, and a cell whose candidate is not that picture refuses the call
//!    too; each approval then keeps a verdict line with `shown` (GitHub
//!    issue 247).
//! 2. With `--land` the games checkout must have nothing staged, since
//!    the patch is applied to its index.
//! 3. Each pose is approved through gp serve. A pose already approved
//!    with that picture is left as it is. The first approval that fails
//!    stops the run.
//!    A picture of the pose its fit named and did not write (the theme
//!    draws it from a file of its own, or another pose owns it) is said
//!    under the pose's line with why, and counted at the end: the
//!    approval stands, as the fit's own report says (GitHub issue 239).
//! 4. Each approval's reply names a patch for the games checkout
//!    (`repo_card.patch`). A later card holds the earlier ones of the
//!    theme, so the last patch carries them; the command prints the
//!    patches that together carry every approval of the call, in order.
//! 5. `--land` applies them in the games checkout (`git apply --index`
//!    after `--check`), and `--commit MESSAGE` commits there. Nothing is
//!    pushed: the push command is printed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_pose_make::{Serve, serve_port};

/// What the command was asked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Approve<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    /// Each `CELL` or `CELL=SHAPREFIX`.
    pub targets: &'a [String],
    /// Apply the patch in the games checkout.
    pub land: bool,
    /// Commit it there with this message.
    pub commit: Option<&'a str>,
    /// The owner's verdicts in chat, each `CELL=SHAPREFIX`: the picture of
    /// the pose they were shown and approved. With any, every target needs
    /// one, it must name the candidate the target resolves to, and each
    /// approval entered keeps a verdict line with `shown` (GitHub issue
    /// 247).
    pub verdicts: &'a [String],
    /// Where the owner was shown the pictures (`--shown`); `chat` when not
    /// said.
    pub shown: Option<&'a str>,
    /// The owner's words, as they gave them.
    pub words: Option<&'a str>,
}

/// Each target's verdict, checked against the picks: the picture the
/// owner was shown must be the candidate the target resolves to now, so
/// an approval in chat is never entered on a picture they did not see.
/// None when no verdict was given.
fn verdicts_of(
    run: &Path,
    picks: &[Pick],
    verdicts: &[String],
) -> Result<Option<Vec<Pick>>, Vec<String>> {
    if verdicts.is_empty() {
        return Ok(None);
    }
    let shown = picks_named(run, verdicts)?;
    let mut problems = Vec::new();
    for s in &shown {
        if !picks.iter().any(|p| p.cell == s.cell) {
            problems.push(format!(
                "--verdict {}: {} is not among the poses to approve",
                s.cell, s.cell
            ));
        }
    }
    let mut out = Vec::new();
    for p in picks {
        match shown.iter().find(|s| s.cell == p.cell) {
            None => problems.push(format!(
                "{}: no --verdict says which picture the owner was shown; give --verdict {}=SHAPREFIX",
                p.cell, p.cell
            )),
            Some(s) if s.sha256 != p.sha256 => problems.push(format!(
                "{}: the owner was shown R{} ({}), and the candidate to approve is R{} ({}): the picture they approved is not the current one, so nothing was approved. Show them R{} or approve {}={}",
                p.cell,
                s.round,
                pose::sha12(&s.sha256),
                p.round,
                pose::sha12(&p.sha256),
                p.round,
                p.cell,
                pose::sha12(&s.sha256)
            )),
            Some(s) => out.push(s.clone()),
        }
    }
    if problems.is_empty() {
        Ok(Some(out))
    } else {
        Err(problems)
    }
}

/// [`picks`] for names that must each give a prefix.
fn picks_named(run: &Path, named: &[String]) -> Result<Vec<Pick>, Vec<String>> {
    let bare: Vec<String> = named
        .iter()
        .filter(|t| !t.contains('='))
        .map(|t| format!("--verdict {t}: say which picture with {t}=SHAPREFIX"))
        .collect();
    if !bare.is_empty() {
        return Err(bare);
    }
    picks(run, named)
}

/// Who enters an approval: the running gp serve, or a stand-in in a test.
pub(crate) trait Approver {
    /// Approves `sha` as `cell`'s picture. The reply is the pose as the
    /// editor shows it, with `repo_card`.
    fn approve(&self, cell: &str, sha: &str) -> Result<Value, String>;
}

impl Approver for Serve {
    fn approve(&self, cell: &str, sha: &str) -> Result<Value, String> {
        self.call(
            "POST",
            &format!("{cell}/approve"),
            Some(&json!({"sha256": sha})),
        )
    }
}

/// One pose to approve, resolved to a candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Pick {
    pub cell: String,
    pub sha256: String,
    pub round: u32,
    /// How many candidates the pose has.
    pub of: usize,
    /// The prefix that named it; none for the newest.
    pub named: Option<String>,
    /// The pose is approved with this picture already.
    pub already: bool,
}

/// The fewest characters of a sha256 a prefix may be.
const PREFIX_MIN: usize = 4;

/// Each target as a pose and one of its candidates, or every reason the
/// call is refused.
pub(crate) fn picks(run: &Path, targets: &[String]) -> Result<Vec<Pick>, Vec<String>> {
    let mut out: Vec<Pick> = Vec::new();
    let mut problems = Vec::new();
    for t in targets {
        let (cell, prefix) = match t.split_once('=') {
            Some((c, p)) => (c, Some(p.to_ascii_lowercase())),
            None => (t.as_str(), None),
        };
        if cell.is_empty() || pose::safe(cell) != cell {
            problems.push(format!("{t:?} names no cell"));
            continue;
        }
        if out.iter().any(|p| p.cell == cell) {
            problems.push(format!("{cell} is named twice"));
            continue;
        }
        let all = pose::candidates(run, cell);
        if all.is_empty() {
            problems.push(format!(
                "{cell} has no candidate in {}: there is nothing to approve",
                run.display()
            ));
            continue;
        }
        let found = match &prefix {
            None => match all.iter().rfind(|c| !c.pruned) {
                Some(c) => c,
                None => {
                    problems.push(format!(
                        "{cell}: every candidate was pruned, so no picture is left to approve"
                    ));
                    continue;
                }
            },
            Some(p) => {
                if p.len() < PREFIX_MIN || !p.bytes().all(|b| b.is_ascii_hexdigit()) {
                    problems.push(format!(
                        "{t}: {p:?} is no sha256 prefix: give its first {PREFIX_MIN} characters or more"
                    ));
                    continue;
                }
                let hits: Vec<_> = all.iter().filter(|c| c.sha256.starts_with(p)).collect();
                match hits.as_slice() {
                    [] => {
                        problems.push(format!(
                            "{cell} has no candidate whose sha256 starts with {p}: it has {}",
                            all.iter()
                                .map(|c| pose::sha12(&c.sha256))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                        continue;
                    }
                    [one] if one.pruned => {
                        problems.push(format!(
                            "{cell}: candidate {} was pruned, so its picture is gone and it can't be approved",
                            pose::sha12(&one.sha256)
                        ));
                        continue;
                    }
                    [one] => *one,
                    many => {
                        problems.push(format!(
                            "{cell}: {p} names {} candidates ({}): give more of the sha256",
                            many.len(),
                            many.iter()
                                .map(|c| pose::sha12(&c.sha256))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                        continue;
                    }
                }
            }
        };
        let already = pose::read(run, cell).is_some_and(|r| r.approved && r.picked == found.sha256);
        out.push(Pick {
            cell: cell.to_owned(),
            sha256: found.sha256.clone(),
            round: found.round,
            of: all.len(),
            named: prefix,
            already,
        });
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// Whether the checkout at `root` has changes staged.
fn staged(root: &Path) -> Result<Vec<String>> {
    Ok(crate::git::git(root, &["diff", "--cached", "--name-only"])?
        .lines()
        .map(str::to_owned)
        .collect())
}

/// The files staged in a checkout, for a refusal: each by path, the first
/// twenty and the count of the rest.
fn staged_list(files: &[String]) -> String {
    let mut s = files
        .iter()
        .take(20)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if files.len() > 20 {
        s.push_str(&format!(" and {} more", files.len() - 20));
    }
    s
}

/// An approval's card as the route replied it: its id, its patch and the
/// cards it holds.
struct Card {
    ask: Option<String>,
    patch: PathBuf,
    holds: Vec<String>,
}

/// The patches that together carry every card, in the order to apply
/// them: the last card's, and before it each earlier card's that no later
/// one holds.
fn carrying(cards: &[Card]) -> Vec<PathBuf> {
    let mut covered: BTreeSet<&str> = BTreeSet::new();
    let mut keep = Vec::new();
    for c in cards.iter().rev() {
        if !c.ask.as_deref().is_some_and(|a| covered.contains(a)) {
            keep.push(c.patch.clone());
        }
        covered.extend(c.holds.iter().map(String::as_str));
    }
    keep.reverse();
    keep
}

fn list(picks: &[Pick]) -> String {
    let mut t = String::new();
    for p in picks {
        t.push_str(&format!(
            "  {}  {}  round {} of {}, {}{}\n",
            p.cell,
            pose::sha12(&p.sha256),
            p.round,
            p.of,
            match &p.named {
                Some(n) => format!("named by {n}"),
                None => "the newest".to_owned(),
            },
            if p.already {
                "; approved with this picture already, so left as it is"
            } else {
                ""
            }
        ));
    }
    t
}

/// The command on a run folder. With no `approver` it is a dry run: it
/// lists what it would approve and writes nothing. `root` is the games
/// checkout, needed with `--land`.
pub(crate) fn run_on(
    run: &Path,
    a: &Approve,
    approver: Option<&dyn Approver>,
    root: Option<&Path>,
) -> Outcome {
    let refuse = |problems: Vec<String>| {
        let mut text = String::from("Nothing was approved and nothing was written:\n");
        for p in &problems {
            text.push_str(&format!("  {p}\n"));
        }
        Outcome {
            json: json!({"problems": problems, "approved": [], "written": false}),
            text,
            exit: 1,
        }
    };
    let picks = match picks(run, a.targets) {
        Ok(p) => p,
        Err(problems) => return refuse(problems),
    };
    let shown = match verdicts_of(run, &picks, a.verdicts) {
        Ok(s) => s,
        Err(problems) => return refuse(problems),
    };
    let place = a.shown.map_or("chat", str::trim);
    if a.land {
        let Some(root) = root else {
            return refuse(vec![
                "--land: no games checkout was found to apply the patch in (GP_GAMES_DIR)"
                    .to_owned(),
            ]);
        };
        match staged(root) {
            Ok(files) if files.is_empty() => {}
            Ok(files) => {
                return refuse(vec![format!(
                    "--land: {} has staged changes, and the patch is applied to its index. Staged there ({}): {}. They may be someone's own work, or the patch of an earlier landing whose commit was refused by a gp older than this one, which left it staged. Commit or unstage them first",
                    root.display(),
                    files.len(),
                    staged_list(&files)
                )]);
            }
            Err(e) => return refuse(vec![format!("--land: {}: {e:#}", root.display())]),
        }
    }
    let todo = picks.iter().filter(|p| !p.already).count();
    let mut text = format!(
        "{} {}: {} to approve, on the owner's word\n",
        a.game,
        a.theme,
        match todo {
            1 => "1 pose".to_owned(),
            n => format!("{n} poses"),
        }
    );
    let Some(approver) = approver else {
        text.push_str(&list(&picks));
        if shown.is_some() {
            text.push_str(&format!(
                "each approval would keep a verdict line saying the owner was shown that picture, in {place}\n"
            ));
        }
        if a.land {
            text.push_str(&format!(
                "would apply the patch in {}{}\n",
                root.map(|r| r.display().to_string()).unwrap_or_default(),
                if a.commit.is_some() {
                    " and commit it there"
                } else {
                    ""
                }
            ));
        }
        text.push_str("dry run: nothing approved, nothing written\n");
        return Outcome {
            json: json!({
                "game": a.game,
                "theme": a.theme,
                "picks": picks,
                "dry_run": true,
                "written": false,
            }),
            text,
            exit: 0,
        };
    };
    let mut rows = Vec::new();
    let mut cards = Vec::new();
    let mut failed = false;
    // The pictures of the poses approved now that their fits did not write.
    let mut not_written = 0usize;
    // The approvals entered whose verdict line was not written: the call
    // exits non-zero for them, the approvals standing.
    let mut verdicts_lost = 0usize;
    for p in &picks {
        let mut row = json!({"cell": p.cell, "sha256": p.sha256, "round": p.round});
        let sha = pose::sha12(&p.sha256);
        if failed {
            row["state"] = json!("not reached");
            text.push_str(&format!("  {}  {sha}  not reached\n", p.cell));
        } else if p.already {
            row["state"] = json!("already approved");
            text.push_str(&format!(
                "  {}  {sha}  approved with this picture already, left as it is\n",
                p.cell
            ));
            // A verdict given for it is not kept again: said, so the
            // owner's word is not taken as written (GitHub issue 247).
            if shown
                .as_ref()
                .is_some_and(|s| s.iter().any(|s| s.cell == p.cell))
            {
                row["verdict"] = json!("not written: approved already");
                text.push_str(&format!(
                    "  {}  {sha}  no verdict line was written: the approval it would keep was entered before\n",
                    p.cell
                ));
            }
        } else {
            match approver.approve(&p.cell, &p.sha256) {
                Err(e) => {
                    failed = true;
                    row["state"] = json!("failed");
                    row["why"] = json!(e);
                    text.push_str(&format!("  {}  {sha}  not approved: {e}\n", p.cell));
                }
                Ok(v) => {
                    row["state"] = json!("approved");
                    // The owner's verdict, with the picture they were
                    // shown and where (GitHub issue 247).
                    if let Some(s) = shown
                        .as_ref()
                        .and_then(|s| s.iter().find(|s| s.cell == p.cell))
                    {
                        let line = crate::theme_verdicts::Verdict {
                            patch: v["repo_card"]["patch"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned(),
                            ..crate::theme_verdicts::approved(
                                &p.cell,
                                "",
                                &p.sha256,
                                p.round,
                                a.words.unwrap_or_default(),
                                "chat",
                                v["not_written"].as_array().cloned().unwrap_or_default(),
                            )
                        };
                        let seen = crate::theme_verdicts::Shown {
                            sha256: s.sha256.clone(),
                            round: s.round,
                            place: place.to_owned(),
                        };
                        match crate::theme_verdicts::append_shown(run, &line, &seen) {
                            Ok(()) => row["shown"] = json!(seen),
                            Err(e) => {
                                verdicts_lost += 1;
                                row["verdict_error"] = json!(format!("{e:#}"));
                                text.push_str(&format!(
                                    "  {}  {sha}  the approval stands, but its verdict line was not written: {e:#}\n",
                                    p.cell
                                ));
                            }
                        }
                    }
                    let card = &v["repo_card"];
                    let said = if let Some(patch) = card["patch"].as_str() {
                        row["patch"] = json!(patch);
                        cards.push(Card {
                            ask: card["ask"].as_str().map(str::to_owned),
                            patch: PathBuf::from(patch),
                            holds: card["holds"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|h| h.as_str().map(str::to_owned))
                                .collect(),
                        });
                        format!("patch {patch}")
                    } else if let Some(e) = card["error"].as_str() {
                        failed = true;
                        row["card_error"] = json!(e);
                        format!("and its patch for the games checkout was not made: {e}")
                    } else if let Some(n) = card["note"].as_str() {
                        n.to_owned()
                    } else {
                        "nothing for the games checkout".to_owned()
                    };
                    // Pictures of the pose the fit left as they were: the
                    // approval stands, and each is said, so "approved" is
                    // never read as the theme drawing the pick everywhere
                    // (GitHub issue 239).
                    let left: Vec<&Value> = v["not_written"]
                        .as_array()
                        .map(|a| a.iter().collect())
                        .unwrap_or_default();
                    if left.is_empty() {
                        text.push_str(&format!("  {}  {sha}  approved  {said}\n", p.cell));
                    } else {
                        text.push_str(&format!(
                            "  {}  {sha}  approved, but the fit did not write {} of its pictures, which the theme still draws as before; {said}\n",
                            p.cell,
                            left.len()
                        ));
                        for l in &left {
                            text.push_str(&format!(
                                "      warning: {} not written: {}\n",
                                l["picture"].as_str().unwrap_or("?"),
                                l["why"].as_str().unwrap_or("")
                            ));
                        }
                        not_written += left.len();
                        row["not_written"] = json!(left);
                    }
                }
            }
        }
        rows.push(row);
    }
    let patches = carrying(&cards);
    // The loop's cards of these approvals, and the earlier cards they
    // hold: closed as landed once --commit lands them (settle_landed).
    let card_ids: BTreeSet<&str> = cards
        .iter()
        .flat_map(|c| c.ask.iter().chain(c.holds.iter()))
        .map(String::as_str)
        .collect();
    let mut json = json!({
        "cards": card_ids,
        "game": a.game,
        "theme": a.theme,
        "approved": rows,
        "patches": patches,
        "landed": false,
        "written": true,
        "not_written": not_written,
    });
    if not_written > 0 {
        text.push_str(&format!(
            "warning: {not_written} picture{} of the poses approved above {} not written by their fit, and the theme draws {} as before (each is named above with why)\n",
            if not_written == 1 { "" } else { "s" },
            if not_written == 1 { "was" } else { "were" },
            if not_written == 1 { "it" } else { "them" },
        ));
    }
    if verdicts_lost > 0 {
        json["verdicts_not_written"] = json!(verdicts_lost);
        text.push_str(&format!(
            "error: {verdicts_lost} approval{} above stand{}, but {} verdict line{} not written: write {} again with gp theme pending say --approved\n",
            if verdicts_lost == 1 { "" } else { "s" },
            if verdicts_lost == 1 { "s" } else { "" },
            if verdicts_lost == 1 { "its" } else { "their" },
            if verdicts_lost == 1 { " was" } else { "s were" },
            if verdicts_lost == 1 { "it" } else { "them" },
        ));
    }
    // Exit 1 when a verdict line was lost, whatever else went well.
    let done = u8::from(verdicts_lost > 0);
    match patches.as_slice() {
        [] => text.push_str("No patch for the games checkout came back.\n"),
        [one] => text.push_str(&format!(
            "The patch for the games checkout, with every approval above: {}\n",
            one.display()
        )),
        many => {
            text.push_str(
                "The patches for the games checkout, which carry every approval above when applied in this order:\n",
            );
            for p in many {
                text.push_str(&format!("  {}\n", p.display()));
            }
        }
    }
    if failed {
        text.push_str(
            "Stopped at the first that failed. Nothing was applied in the games checkout.\n",
        );
        return Outcome {
            json,
            text,
            exit: 1,
        };
    }
    let Some(root) = root.filter(|_| !patches.is_empty()) else {
        return Outcome {
            json,
            text,
            exit: done,
        };
    };
    let at = root.display().to_string();
    if !a.land {
        text.push_str("To land it in the games checkout (nothing there was changed):\n");
        for p in &patches {
            text.push_str(&format!(
                "  git -C {at} apply --index --binary {}\n",
                p.display()
            ));
        }
        text.push_str(&format!(
            "  git -C {at} commit -m \"MESSAGE\"\n  git -C {at} push origin {}\n",
            branch(root)
        ));
        return Outcome {
            json,
            text,
            exit: done,
        };
    }
    match land(root, &patches, a.commit) {
        Ok(l) => {
            text.push_str(&l.text);
            json["landed"] = json!(true);
            json["files"] = json!(l.files);
            json["commit"] = json!(l.commit);
            json["push"] = json!(l.push);
            Outcome {
                json,
                text,
                exit: done,
            }
        }
        Err(e) => {
            text.push_str(&format!(
                "The poses are approved in the home. In the games checkout: {e:#}\n"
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

/// The branch the checkout is on, for the push command.
fn branch(root: &Path) -> String {
    crate::git::git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .filter(|b| !b.is_empty() && b != "HEAD")
        .unwrap_or_else(|| "BRANCH".to_owned())
}

/// What landing did.
struct Landed {
    text: String,
    files: Vec<String>,
    commit: Option<String>,
    push: String,
}

/// Takes the patches applied so far off the checkout's index and files
/// again, the last first, and says what came of it: the checkout as it was
/// found, or what is left staged.
fn take_off(root: &Path, applied: &[&PathBuf]) -> String {
    for p in applied.iter().rev() {
        let ps = p.to_string_lossy().into_owned();
        if let Err(e) = crate::git::git(root, &["apply", "-R", "--index", "--binary", &ps]) {
            let left = staged(root).map(|f| staged_list(&f)).unwrap_or_default();
            return format!(
                "taking {} off again failed ({e:#}), so the checkout is not as it was: staged there now: {left}",
                p.display()
            );
        }
    }
    "the patch was taken off its index and files again, so the checkout is as it was found"
        .to_owned()
}

/// Applies the patches to the checkout's index and files, each after
/// git's own check of it, and commits with `message` when given. It
/// never pushes. When a patch does not apply or the commit is refused
/// (the games repo's pre-commit scan), what was applied is taken off
/// again, so the checkout's index and files are as they were and the next
/// landing is not stopped by a half-landed patch; the patches stay where
/// they are for a retry.
fn land(root: &Path, patches: &[PathBuf], message: Option<&str>) -> Result<Landed> {
    let at = root.display().to_string();
    let mut applied: Vec<&PathBuf> = Vec::new();
    for p in patches {
        let ps = p.to_string_lossy().into_owned();
        let tried = crate::git::git(root, &["apply", "--check", "--index", "--binary", &ps])
            .and_then(|_| crate::git::git(root, &["apply", "--index", "--binary", &ps]));
        if let Err(e) = tried {
            let back = if applied.is_empty() {
                "nothing was applied".to_owned()
            } else {
                take_off(root, &applied)
            };
            bail!("{} does not apply to {at}, and {back}: {e:#}", p.display());
        }
        applied.push(p);
    }
    let files: Vec<String> = crate::git::git(root, &["diff", "--cached", "--name-only"])?
        .lines()
        .map(str::to_owned)
        .collect();
    let mut text = format!(
        "Applied in {at}: {} staged\n",
        match files.len() {
            1 => "1 file".to_owned(),
            n => format!("{n} files"),
        }
    );
    let push = format!("git -C {at} push origin {}", branch(root));
    let commit = match message {
        Some(m) => {
            if let Err(e) = crate::git::git(root, &["commit", "-q", "-m", m]) {
                let back = take_off(root, &applied);
                let again = patches
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                bail!(
                    "the commit was refused, and {back}. The patch is kept for a retry once what refused it is fixed: {again} (gp theme pose approve --land again, or git -C {at} apply --index --binary with it, then commit). What git said: {e:#}"
                );
            }
            let sha = crate::git::git(root, &["rev-parse", "--short", "HEAD"])?;
            text.push_str(&format!(
                "Committed {sha} there. Nothing was pushed. To push: {push}\n"
            ));
            Some(sha)
        }
        None => {
            text.push_str(&format!(
                "Not committed. Next: git -C {at} commit -m \"MESSAGE\", then {push}\n"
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

/// `gp theme pose approve`.
pub(crate) fn run(paths: &Paths, a: &Approve, dry_run: bool) -> Result<Outcome> {
    for (what, name) in [("game", a.game), ("theme", a.theme)] {
        if name.is_empty() || pose::safe(name) != name {
            bail!("{name:?} is no {what}'s name");
        }
    }
    let run = pose::run_dir(&paths.home, a.game, a.theme);
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!(
            "{} is not there: no run of that theme in this home",
            run.display()
        );
    }
    // The games checkout the game's folder is in, where the patch lands.
    let root = crate::theme_template::games_root()
        .map(|r| r.join(a.game))
        .filter(|d| d.is_dir())
        .and_then(|d| crate::git::git(&d, &["rev-parse", "--show-toplevel"]).ok())
        .map(PathBuf::from);
    let port = serve_port(&paths.home);
    if dry_run {
        let mut o = run_on(&run, a, None, root.as_deref());
        if port.is_none() {
            o.text.push_str(&format!(
                "No gp serve runs for this home ({}): the approvals need one.\n",
                paths.home.display()
            ));
        }
        return Ok(o);
    }
    let Some(port) = port else {
        bail!(
            "no gp serve runs for this home ({}), and an approval is entered by the running gp serve: it fits the picture into the theme and makes the patch for the games checkout. Start gp serve and run this again. Nothing was approved",
            paths.home.display()
        );
    };
    let serve = Serve {
        port,
        game: a.game.to_owned(),
        theme: a.theme.to_owned(),
    };
    let mut o = run_on(&run, a, Some(&serve), root.as_deref());
    settle_landed(&paths.home, &mut o);
    Ok(o)
}

/// Once `--land --commit` has committed the approvals, closes their cards
/// with the loop as landed by that commit (gp_mcp::asks::settle_on_main),
/// so the runner doesn't run them. A pose approval's card is answered by
/// the loop as it is made and held a while for the approvals after it;
/// run after the command's commit, its patch met the same change on main
/// and failed as a three-way merge, and gp loop health said a landing had
/// failed for an hour (card 1796710633572-be40af4b, GitHub issue 235). A
/// card the runner took already, or one closed, is left as it is.
fn settle_landed(home: &Path, o: &mut Outcome) {
    let Some(commit) = o.json["commit"].as_str().map(str::to_owned) else {
        return;
    };
    let why = format!("landed by gp theme pose approve --land --commit, as {commit}");
    let closed: Vec<String> = o.json["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| gp_mcp::asks::settle_on_main(home, id, &why, Some(&commit), "").is_ok())
        .map(str::to_owned)
        .collect();
    if !closed.is_empty() {
        o.text.push_str(&format!(
            "Closed as landed by {commit}, so the loop doesn't run them: card{} {}\n",
            if closed.len() == 1 { "" } else { "s" },
            closed.join(", ")
        ));
    }
    o.json["cards_closed"] = json!(closed);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::theme_pose_editor::tests::figure;

    const GAME: &str = "agame";
    const THEME: &str = "alook";

    /// A made-up run under `d`: Y01 with three candidates (the second
    /// pruned), Y02 with one, and Y03 with none. The candidates' sha256s
    /// come back, Y01's then Y02's.
    fn made_up(d: &Path) -> (PathBuf, Vec<String>) {
        let run = pose::run_dir(&crate::test_paths(d).home, GAME, THEME);
        std::fs::create_dir_all(run.join("poses")).unwrap();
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
        (run, shas)
    }

    /// The file of a pose's candidates, one JSON line each.
    fn lines_of(run: &Path, cell: &str) -> PathBuf {
        run.join("poses").join(format!("{cell}.candidates.jsonl"))
    }

    /// The pose open again, as the editor's UNLOCK leaves it.
    fn unlock(run: &Path, cell: &str) {
        let mut r = pose::read(run, cell).unwrap();
        r.approved = false;
        pose::write(run, &r).unwrap();
    }

    fn targets(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_owned()).collect()
    }

    fn ask<'a>(targets: &'a [String]) -> Approve<'a> {
        Approve {
            game: GAME,
            theme: THEME,
            targets,
            land: false,
            commit: None,
            verdicts: &[],
            shown: None,
            words: None,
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

    /// A stand-in for gp serve: it approves in the run folder as the
    /// route's last step does, says what it was asked, and replies each
    /// cell's card from `cards`. A cell in `fails` is refused.
    struct StandIn<'a> {
        run: &'a Path,
        asked: RefCell<Vec<(String, String)>>,
        cards: Vec<(&'a str, Value)>,
        fails: Vec<&'a str>,
        /// By a cell: the pictures its fit named and did not write.
        left: Vec<(&'a str, Value)>,
    }

    impl<'a> StandIn<'a> {
        fn new(run: &'a Path) -> Self {
            StandIn {
                run,
                asked: RefCell::new(Vec::new()),
                cards: Vec::new(),
                fails: Vec::new(),
                left: Vec::new(),
            }
        }
    }

    impl Approver for StandIn<'_> {
        fn approve(&self, cell: &str, sha: &str) -> Result<Value, String> {
            self.asked
                .borrow_mut()
                .push((cell.to_owned(), sha.to_owned()));
            if self.fails.contains(&cell) {
                return Err(format!(
                    "{cell}: gp theme fit --large didn't fit it (HTTP 409)"
                ));
            }
            pose::approve(self.run, cell, Some(sha))?;
            let card = self
                .cards
                .iter()
                .find(|(c, _)| *c == cell)
                .map_or(Value::Null, |(_, v)| v.clone());
            let left = self
                .left
                .iter()
                .find(|(c, _)| *c == cell)
                .map_or_else(|| json!([]), |(_, v)| v.clone());
            Ok(json!({"cell": cell, "repo_card": card, "not_written": left}))
        }
    }

    /// A target is a cell, for its newest candidate whose picture is
    /// there, or CELL=PREFIX for the one candidate whose sha256 starts so.
    /// Refused, each with its reason and all at once: a cell with no
    /// candidate, a prefix no candidate has, one that several have, one
    /// too short or not hex, a pruned candidate named, a cell named
    /// twice, and a name that is no cell's.
    #[test]
    fn a_target_is_the_newest_candidate_or_the_one_its_prefix_names() {
        let d = tempfile::tempdir().unwrap();
        let (run, shas) = made_up(d.path());
        let p = picks(&run, &targets(&["Y01", "Y02"])).unwrap();
        assert_eq!(
            p.iter()
                .map(|p| (p.cell.as_str(), p.sha256.as_str(), p.round, p.of))
                .collect::<Vec<_>>(),
            [
                ("Y01", shas[2].as_str(), 3, 3),
                ("Y02", shas[3].as_str(), 1, 1)
            ]
        );
        assert!(p.iter().all(|p| p.named.is_none() && !p.already));

        // By prefix, in either case: an older candidate.
        let first = format!("Y01={}", shas[0][..12].to_ascii_uppercase());
        let p = picks(&run, &targets(&[&first])).unwrap();
        assert_eq!((p[0].sha256.as_str(), p[0].round), (shas[0].as_str(), 1));
        assert_eq!(p[0].named.as_deref(), Some(&shas[0][..12]));

        // The newest candidate pruned: the newest whose picture is there.
        let mut all = pose::candidates(&run, "Y01");
        all[2].pruned = true;
        all[1].pruned = true;
        let lines: Vec<String> = all
            .iter()
            .map(|c| serde_json::to_string(c).unwrap())
            .collect();
        std::fs::write(lines_of(&run, "Y01"), lines.join("\n") + "\n").unwrap();
        assert_eq!(pose::candidates(&run, "Y01").len(), 3);
        let p = picks(&run, &targets(&["Y01"])).unwrap();
        assert_eq!(p[0].sha256, shas[0]);

        let pruned = format!("Y01={}", &shas[1][..12]);
        let problems = picks(
            &run,
            &targets(&[
                "Y03",
                "Y02=0000aaaa",
                "Y02=abc",
                "Y02=wxyz12",
                &pruned,
                "Y02",
                "Y02",
                "a/b",
            ]),
        )
        .unwrap_err();
        for (i, why) in [
            "Y03 has no candidate in ",
            "Y02 has no candidate whose sha256 starts with 0000aaaa: it has ",
            "Y02=abc: \"abc\" is no sha256 prefix: give its first 4 characters or more",
            "Y02=wxyz12: \"wxyz12\" is no sha256 prefix",
            "was pruned, so its picture is gone and it can't be approved",
            "Y02 is named twice",
            "\"a/b\" names no cell",
        ]
        .into_iter()
        .enumerate()
        {
            assert!(problems[i].contains(why), "{why}\n{problems:?}");
        }
        assert_eq!(problems.len(), 7, "{problems:?}");
    }

    /// A prefix that two candidates share is refused with both named.
    #[test]
    fn a_prefix_two_candidates_share_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let (run, _) = made_up(d.path());
        // Two candidates whose sha256s start alike, written by hand.
        let mut all = pose::candidates(&run, "Y01");
        all[0].sha256 = format!("abcd1{}", &all[0].sha256[5..]);
        all[2].sha256 = format!("abcd2{}", &all[2].sha256[5..]);
        let lines: Vec<String> = all
            .iter()
            .map(|c| serde_json::to_string(c).unwrap())
            .collect();
        std::fs::write(lines_of(&run, "Y01"), lines.join("\n") + "\n").unwrap();
        let problems = picks(&run, &targets(&["Y01=abcd"])).unwrap_err();
        assert!(
            problems[0].contains("Y01: abcd names 2 candidates (abcd1")
                && problems[0].ends_with("): give more of the sha256"),
            "{problems:?}"
        );
        assert_eq!(
            picks(&run, &targets(&["Y01=abcd2"])).unwrap()[0].sha256,
            all[2].sha256
        );
    }

    /// GitHub issue 239: an approval whose fit left a picture of the pose
    /// as it was is entered, and is not reported as a clean approval: its
    /// line says how many of its pictures were not written, a warning names
    /// each with why, the JSON row lists them, and a last warning counts
    /// them. A pose whose fit wrote everything reads as before.
    #[test]
    fn an_approval_whose_fit_left_a_picture_says_so() {
        let d = tempfile::tempdir().unwrap();
        let (run, shas) = made_up(d.path());
        let mut serve = StandIn::new(&run);
        serve.left = vec![(
            "Y01",
            json!([{"cell": "Y01", "picture": "sprite-hero-02@1", "why": "art.txt draws it from art/obj/lamp.png, a file of the theme's own, not the fit's art/sprite-hero-02-bank1.png"}]),
        )];
        let t = targets(&["Y01", "Y02"]);
        let o = run_on(&run, &ask(&t), Some(&serve), None);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(pose::approved(&run, "Y01"));
        let picked = pose::read(&run, "Y01").unwrap().picked;
        let y01 = pose::sha12(&picked);
        assert!(
            o.text.contains(&format!(
                "  Y01  {y01}  approved, but the fit did not write 1 of its pictures, which the theme still draws as before; nothing for the games checkout
      warning: sprite-hero-02@1 not written: art.txt draws it from art/obj/lamp.png"
            )),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(&format!(
                "  Y02  {}  approved  nothing for the games checkout
",
                pose::sha12(&shas[3])
            )),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("warning: 1 picture of the poses approved above was not written by their fit, and the theme draws it as before"),
            "{}",
            o.text
        );
        assert_eq!(o.json["not_written"], 1);
        assert_eq!(o.json["approved"][0]["state"], "approved");
        assert_eq!(
            o.json["approved"][0]["not_written"][0]["picture"],
            "sprite-hero-02@1"
        );
        assert!(o.json["approved"][1].get("not_written").is_none());
    }

    /// A dry run lists each pose with the candidate it would approve and
    /// writes nothing. A refusal approves nothing: the stand-in is never
    /// asked. The run approves each pose in the order given with its full
    /// sha256, leaves a pose approved with that picture as it is, and
    /// stops at the first approval that fails.
    /// An approval given in chat with --verdict keeps a verdict line that
    /// says which picture the owner was shown and where, read back by
    /// shown_of and passed over by the old reader's fields; a verdict on
    /// a candidate other than the one the target resolves to now refuses
    /// the call with nothing asked or written, and so does a target with
    /// no verdict when others have one (GitHub issue 247).
    #[test]
    fn a_chat_approval_keeps_what_the_owner_was_shown() {
        let d = tempfile::tempdir().unwrap();
        let (run, shas) = made_up(d.path());
        let serve = StandIn::new(&run);
        let t = targets(&["Y01"]);
        let before = walk(d.path());

        // Shown R2; R3 is the newest, the current one.
        let old = targets(&[&format!("Y01={}", &shas[1][..8])]);
        let a = Approve {
            verdicts: &old,
            ..ask(&t)
        };
        let o = run_on(&run, &a, Some(&serve), None);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains("the owner was shown R2")
                && o.text.contains("the candidate to approve is R3"),
            "{}",
            o.text
        );
        assert!(serve.asked.borrow().is_empty());
        assert_eq!(walk(d.path()), before, "a refusal wrote something");

        // Two targets, a verdict for one only.
        let two = targets(&["Y01", "Y02"]);
        let now = targets(&[&format!("Y01={}", &shas[2][..8])]);
        let o = run_on(
            &run,
            &Approve {
                verdicts: &now,
                ..ask(&two)
            },
            Some(&serve),
            None,
        );
        assert_eq!(o.exit, 1);
        assert!(o.text.contains("Y02: no --verdict"), "{}", o.text);
        assert!(serve.asked.borrow().is_empty());

        // Shown R3, the current one: approved, and the line says so.
        let a = Approve {
            verdicts: &now,
            shown: Some("the pending page"),
            words: Some("that one"),
            ..ask(&t)
        };
        let o = run_on(&run, &a, Some(&serve), None);
        assert_eq!(o.exit, 0, "{}", o.text);
        let kept = crate::theme_verdicts::shown_of(&run);
        assert_eq!(kept.len(), 1);
        let (v, s) = &kept[0];
        assert_eq!(
            (v.cell.as_str(), v.kind, v.by.as_str(), v.words.as_str()),
            (
                "Y01",
                crate::theme_verdicts::Kind::Approved,
                "chat",
                "that one"
            )
        );
        assert_eq!(v.pictures[0].sha256, shas[2]);
        assert_eq!(
            s,
            &crate::theme_verdicts::Shown {
                sha256: shas[2].clone(),
                round: 3,
                place: "the pending page".into(),
            }
        );
        let line: Value = serde_json::from_str(
            std::fs::read_to_string(crate::theme_verdicts::path(&run))
                .unwrap()
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(line["shown"]["sha256"], json!(shas[2]));
        assert_eq!(line["shown"]["place"], "the pending page");
        // A reader that knows no `shown` reads the line all the same.
        assert_eq!(crate::theme_verdicts::read(&run), vec![v.clone()]);
        assert_eq!(o.json["approved"][0]["shown"]["round"], 3);
    }

    /// GitHub issue 247: a verdict for a pose approved with that picture
    /// already writes no line, and says so; a verdict line that can't be
    /// written leaves the approval standing, says so, and exits non-zero.
    #[test]
    fn a_verdict_not_written_is_said_and_a_lost_one_exits_non_zero() {
        let d = tempfile::tempdir().unwrap();
        let (run, shas) = made_up(d.path());
        let serve = StandIn::new(&run);
        let t = targets(&["Y01"]);
        let now = targets(&[&format!("Y01={}", &shas[2][..8])]);
        let a = Approve {
            verdicts: &now,
            ..ask(&t)
        };
        // The verdicts file can't be written: a folder in its place.
        let file = crate::theme_verdicts::path(&run);
        std::fs::create_dir_all(&file).unwrap();
        let o = run_on(&run, &a, Some(&serve), None);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text
                .contains("the approval stands, but its verdict line was not written"),
            "{}",
            o.text
        );
        assert_eq!(o.json["approved"][0]["state"], "approved");
        assert_eq!(o.json["verdicts_not_written"], 1);
        assert_eq!(serve.asked.borrow().len(), 1, "approved all the same");
        // Approved already: no line, said.
        std::fs::remove_dir_all(&file).unwrap();
        let o = run_on(&run, &a, Some(&serve), None);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text.contains(
                "no verdict line was written: the approval it would keep was entered before"
            ),
            "{}",
            o.text
        );
        assert!(!file.exists());
    }

    #[test]
    fn approvals_are_entered_in_order_and_a_dry_run_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (run, shas) = made_up(d.path());
        let before = walk(d.path());
        let first = format!("Y01={}", &shas[0][..8]);
        let t = targets(&["Y02", &first]);
        let a = ask(&t);

        let o = run_on(&run, &a, None, None);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(
            o.text,
            format!(
                "agame alook: 2 poses to approve, on the owner's word\n  Y02  {}  round 1 of 1, the newest\n  Y01  {}  round 1 of 3, named by {}\ndry run: nothing approved, nothing written\n",
                pose::sha12(&shas[3]),
                pose::sha12(&shas[0]),
                &shas[0][..8]
            )
        );
        assert_eq!(o.json["picks"][1]["sha256"], json!(shas[0]));
        assert_eq!(walk(d.path()), before, "a dry run wrote something");

        // A refusal: nothing is asked of gp serve.
        let serve = StandIn::new(&run);
        let bad = targets(&["Y02", "Y03"]);
        let o = run_on(&run, &ask(&bad), Some(&serve), None);
        assert_eq!(o.exit, 1);
        assert!(
            o.text.starts_with(
                "Nothing was approved and nothing was written:\n  Y03 has no candidate"
            ),
            "{}",
            o.text
        );
        assert!(serve.asked.borrow().is_empty());
        assert_eq!(walk(d.path()), before);

        // The run.
        let o = run_on(&run, &a, Some(&serve), None);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(
            *serve.asked.borrow(),
            [
                ("Y02".to_owned(), shas[3].clone()),
                ("Y01".to_owned(), shas[0].clone())
            ]
        );
        for (cell, sha) in [("Y02", &shas[3]), ("Y01", &shas[0])] {
            let r = pose::read(&run, cell).unwrap();
            assert!(r.approved && r.picked == *sha, "{cell}");
            assert!(
                o.text.contains(&format!(
                    "  {cell}  {}  approved  nothing for the games checkout\n",
                    pose::sha12(sha)
                )),
                "{}",
                o.text
            );
        }
        assert!(
            o.text
                .ends_with("No patch for the games checkout came back.\n")
        );

        // Again: Y01's first candidate is approved already, and its
        // newest is not.
        let serve = StandIn::new(&run);
        let o = run_on(&run, &a, Some(&serve), None);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(serve.asked.borrow().is_empty());
        assert!(
            o.text
                .contains("approved with this picture already, left as it is"),
            "{}",
            o.text
        );
        assert_eq!(o.json["approved"][0]["state"], "already approved");

        // The first failure stops the run.
        let mut serve = StandIn::new(&run);
        serve.fails = vec!["Y01"];
        let t = targets(&["Y01", "Y02"]);
        unlock(&run, "Y02");
        let o = run_on(&run, &ask(&t), Some(&serve), None);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert_eq!(serve.asked.borrow().len(), 1);
        assert!(
            o.text
                .contains("not approved: Y01: gp theme fit --large didn't fit it (HTTP 409)"),
            "{}",
            o.text
        );
        assert!(o.text.contains("  Y02  "), "{}", o.text);
        assert_eq!(o.json["approved"][1]["state"], "not reached");
        assert!(!pose::read(&run, "Y02").unwrap().approved);
    }

    /// A games checkout in `root` with one commit, and a patch for it
    /// that adds `name` with `text`.
    fn checkout(root: &Path) {
        std::fs::create_dir_all(root).unwrap();
        let git = |args: &[&str]| crate::git::git(root, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "commit.gpgsign", "false"]);
        std::fs::write(root.join("page.toml"), "game = \"agame\"\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "first"]);
    }

    /// A patch, kept at `at`, of the checkout's files as they are now
    /// against its HEAD; the files are then put back.
    fn patch_of(root: &Path, at: &Path) {
        let git = |args: &[&str]| crate::git::git(root, args).unwrap();
        git(&["add", "-A"]);
        let diff =
            gp_cli_kit::git::git_bytes(root, &["diff", "--cached", "--binary", "HEAD"]).unwrap();
        std::fs::write(at, diff).unwrap();
        git(&["reset", "-q", "--hard", "HEAD"]);
    }

    /// The patches gp serve's cards name. The last card holds the first,
    /// so its patch alone carries both and is the one printed. Without
    /// --land the games checkout is not touched and the commands are
    /// printed. With --land a checkout with staged changes refuses the
    /// call before any approval; a clean one has the patch applied and
    /// staged; with --commit it is committed there and the push command
    /// is printed, with nothing pushed. A card no later one holds is
    /// applied before it.
    #[test]
    fn the_patch_lands_in_a_clean_games_checkout_and_is_never_pushed() {
        let d = tempfile::tempdir().unwrap();
        let (run, shas) = made_up(d.path());
        let root = d.path().join("games");
        checkout(&root);
        let git = |args: &[&str]| crate::git::git(&root, args).unwrap();
        // Three patches: Y01's file, both files, and Y02's file alone.
        let (one, both, two) = (
            d.path().join("one.patch"),
            d.path().join("both.patch"),
            d.path().join("two.patch"),
        );
        std::fs::write(root.join("y01.txt"), "pic Y01\n").unwrap();
        patch_of(&root, &one);
        std::fs::write(root.join("y01.txt"), "pic Y01\n").unwrap();
        std::fs::write(root.join("y02.txt"), "pic Y02\n").unwrap();
        patch_of(&root, &both);
        std::fs::write(root.join("y02.txt"), "pic Y02\n").unwrap();
        patch_of(&root, &two);
        let held = || {
            let mut s = StandIn::new(&run);
            s.cards = vec![
                ("Y01", json!({"ask": "a1", "patch": one, "holds": []})),
                ("Y02", json!({"ask": "a2", "patch": both, "holds": ["a1"]})),
            ];
            s
        };
        let t = targets(&["Y01", "Y02"]);
        let mut a = ask(&t);

        // No --land: the patch and the commands, and the checkout as it was.
        let serve = held();
        let o = run_on(&run, &a, Some(&serve), Some(&root));
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["patches"], json!([both]));
        for line in [
            format!(
                "The patch for the games checkout, with every approval above: {}\n",
                both.display()
            ),
            format!(
                "  git -C {} apply --index --binary {}\n",
                root.display(),
                both.display()
            ),
            format!("  git -C {} push origin main\n", root.display()),
        ] {
            assert!(o.text.contains(&line), "{line}\n{}", o.text);
        }
        assert_eq!(git(&["status", "--porcelain"]), "");
        assert_eq!(o.json["landed"], false);

        // --land with something staged: refused before any approval.
        for cell in ["Y01", "Y02"] {
            unlock(&run, cell);
        }
        std::fs::write(root.join("mine.txt"), "mine\n").unwrap();
        git(&["add", "mine.txt"]);
        a.land = true;
        let serve = held();
        for approver in [None, Some(&serve as &dyn Approver)] {
            let o = run_on(&run, &a, approver, Some(&root));
            assert_eq!(o.exit, 1, "{}", o.text);
            assert!(
                o.text.contains(
                    "has staged changes, and the patch is applied to its index. Staged there (1): mine.txt."
                ),
                "{}",
                o.text
            );
        }
        assert!(serve.asked.borrow().is_empty());
        assert!(!pose::read(&run, "Y01").unwrap().approved);
        let o = run_on(&run, &a, Some(&serve), None);
        assert!(o.text.contains("--land: no games checkout was found"));
        git(&["reset", "-q", "HEAD", "mine.txt"]);
        std::fs::remove_file(root.join("mine.txt")).unwrap();

        // The dry run with --land says where, and changes nothing.
        let o = run_on(&run, &a, None, Some(&root));
        assert!(
            o.text
                .contains(&format!("would apply the patch in {}\n", root.display())),
            "{}",
            o.text
        );
        assert_eq!(git(&["status", "--porcelain"]), "");

        // --land: applied and staged, not committed.
        let o = run_on(&run, &a, Some(&serve), Some(&root));
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(git(&["status", "--porcelain"]), "A  y01.txt\nA  y02.txt");
        assert!(
            o.text.contains(&format!(
                "Applied in {}: 2 files staged\nNot committed.",
                root.display()
            )),
            "{}",
            o.text
        );
        assert_eq!(o.json["files"], json!(["y01.txt", "y02.txt"]));
        assert!(o.json["commit"].is_null());
        git(&["reset", "-q", "--hard", "HEAD"]);

        // --land --commit, with cards of which the last holds no other:
        // both patches, in order, in one commit; no push.
        for cell in ["Y01", "Y02"] {
            unlock(&run, cell);
        }
        let mut serve = StandIn::new(&run);
        serve.cards = vec![
            ("Y01", json!({"ask": "b1", "patch": one, "holds": []})),
            ("Y02", json!({"ask": "b2", "patch": two, "holds": []})),
        ];
        a.commit = Some("Approve two poses of aguest");
        let o = run_on(&run, &a, Some(&serve), Some(&root));
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["patches"], json!([one, two]));
        assert_eq!(git(&["status", "--porcelain"]), "");
        assert_eq!(
            git(&["log", "-1", "--format=%s"]),
            "Approve two poses of aguest"
        );
        assert_eq!(
            git(&["show", "--name-only", "--format=", "HEAD"]),
            "y01.txt\ny02.txt"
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
        assert_eq!(
            o.json["push"],
            json!(format!("git -C {} push origin main", root.display()))
        );

        // A patch that no longer applies: the approvals stand, the
        // checkout is as it was, and the run says so.
        for cell in ["Y01", "Y02"] {
            unlock(&run, cell);
        }
        let o = run_on(&run, &a, Some(&serve), Some(&root));
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text
                .contains("The poses are approved in the home. In the games checkout: ")
                && o.text.contains("does not apply to"),
            "{}",
            o.text
        );
        assert_eq!(git(&["status", "--porcelain"]), "");
        assert!(pose::read(&run, "Y01").unwrap().approved);
        let _ = shas;
    }

    /// A commit the games checkout's pre-commit refuses (its package scan,
    /// GitHub issue 242) leaves the checkout as it was found, index and
    /// files, and says so with the patch kept for a retry; the next landing
    /// is not stopped by a half-landed patch. A second patch that does not
    /// apply after a first did takes the first off again too.
    #[test]
    fn a_refused_commit_leaves_the_checkout_as_it_was() {
        let d = tempfile::tempdir().unwrap();
        let (run, _) = made_up(d.path());
        let root = d.path().join("games");
        checkout(&root);
        let git = |args: &[&str]| crate::git::git(&root, args).unwrap();
        let (one, both) = (d.path().join("one.patch"), d.path().join("both.patch"));
        std::fs::write(root.join("y01.txt"), "pic Y01\n").unwrap();
        patch_of(&root, &one);
        std::fs::write(root.join("y01.txt"), "pic Y01\n").unwrap();
        std::fs::write(root.join("y02.txt"), "pic Y02\n").unwrap();
        patch_of(&root, &both);
        let hooks = d.path().join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("pre-commit");
        std::fs::write(&hook, "#!/bin/sh\necho 'needs rewrite (1)' >&2\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        git(&["config", "core.hooksPath", &hooks.to_string_lossy()]);
        let t = targets(&["Y01", "Y02"]);
        let mut a = ask(&t);
        a.land = true;
        a.commit = Some("Approve two poses of aguest");
        let mut serve = StandIn::new(&run);
        serve.cards = vec![
            ("Y01", json!({"ask": "c1", "patch": one, "holds": []})),
            ("Y02", json!({"ask": "c2", "patch": both, "holds": ["c1"]})),
        ];
        let o = run_on(&run, &a, Some(&serve), Some(&root));
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains("the commit was refused, and the patch was taken off its index and files again, so the checkout is as it was found. The patch is kept for a retry")
                && o.text.contains(&both.display().to_string())
                && o.text.contains("needs rewrite (1)"),
            "{}",
            o.text
        );
        assert_eq!(git(&["status", "--porcelain"]), "");
        assert_eq!(git(&["log", "-1", "--format=%s"]), "first");
        assert!(both.is_file());

        // Fixed, the next landing of the same patch commits it.
        git(&["config", "--unset", "core.hooksPath"]);
        for cell in ["Y01", "Y02"] {
            unlock(&run, cell);
        }
        let o = run_on(&run, &a, Some(&serve), Some(&root));
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(git(&["status", "--porcelain"]), "");
        assert_eq!(
            git(&["show", "--name-only", "--format=", "HEAD"]),
            "y01.txt\ny02.txt"
        );

        // Two patches, the second not applying after the first: the first
        // is taken off again.
        git(&["reset", "-q", "--hard", "HEAD~1"]);
        let mut patches = vec![one.clone(), both.clone()];
        let e = land(&root, &patches, None).err().unwrap();
        assert!(
            format!("{e:#}").contains("does not apply to")
                && format!("{e:#}").contains("so the checkout is as it was found"),
            "{e:#}"
        );
        assert_eq!(git(&["status", "--porcelain"]), "");
        patches.truncate(1);
        land(&root, &patches, None).unwrap();
        assert_eq!(git(&["status", "--porcelain"]), "A  y01.txt");
    }

    /// With no gp serve for the home the command refuses before it
    /// approves, and its dry run still lists and says one is needed. A
    /// home with no run of the theme is refused either way.
    #[test]
    fn the_command_needs_a_running_gp_serve() {
        let d = tempfile::tempdir().unwrap();
        let (run, _) = made_up(d.path());
        let paths = crate::test_paths(d.path());
        let before = walk(d.path());
        let t = targets(&["Y01"]);
        let e = format!("{}", run_cmd(&paths, &ask(&t), false).err().unwrap());
        assert!(
            e.contains("no gp serve runs for this home")
                && e.contains("Start gp serve and run this again. Nothing was approved"),
            "{e}"
        );
        assert!(!pose::read(&run, "Y01").is_some_and(|r| r.approved));
        let o = run_cmd(&paths, &ask(&t), true).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(o.text.contains("  Y01  "), "{}", o.text);
        assert!(
            o.text.contains("No gp serve runs for this home"),
            "{}",
            o.text
        );
        assert_eq!(walk(d.path()), before);

        let other = tempfile::tempdir().unwrap();
        let e = run_cmd(&crate::test_paths(other.path()), &ask(&t), true)
            .err()
            .unwrap();
        assert!(
            format!("{e}").contains("no run of that theme in this home"),
            "{e}"
        );
    }

    /// GitHub issue 235: an approval's card, answered by the loop and held
    /// while `--land --commit` committed its change, was run after it and
    /// failed. Committed, the command closes its cards and the ones they
    /// hold as landed; a card the runner took already stays as it is, and
    /// nothing is closed when nothing was committed.
    #[test]
    fn a_commit_closes_the_cards_it_landed() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        std::fs::create_dir_all(gp_mcp::asks::dir(home)).unwrap();
        let now = gp_mcp::asks::now_ms();
        for (id, state) in [("c-1", "yes"), ("c-0", "yes"), ("c-2", "running")] {
            std::fs::write(
                gp_mcp::asks::dir(home).join(format!("{id}.json")),
                json!({"id": id, "made_ms": now, "answered_ms": now, "settles_ms": now + 60_000,
                    "game": GAME, "command": "model gate", "state": state})
                .to_string(),
            )
            .unwrap();
        }
        let outcome = |commit: Value| Outcome {
            json: json!({"cards": ["c-0", "c-1", "c-2"], "commit": commit}),
            text: String::new(),
            exit: 0,
        };
        let mut o = outcome(Value::Null);
        settle_landed(home, &mut o);
        assert_eq!(gp_mcp::asks::read(home, "c-1").unwrap()["state"], "yes");
        let mut o = outcome(json!("abc1234"));
        settle_landed(home, &mut o);
        assert_eq!(o.json["cards_closed"], json!(["c-0", "c-1"]));
        for id in ["c-0", "c-1"] {
            let a = gp_mcp::asks::read(home, id).unwrap();
            assert_eq!(a["state"], "used");
            assert_eq!(a["ran"]["state"], "landed");
            assert_eq!(a["landed"], "abc1234");
        }
        assert_eq!(gp_mcp::asks::read(home, "c-2").unwrap()["state"], "running");
        assert!(
            o.text.contains(
                "Closed as landed by abc1234, so the loop doesn't run them: cards c-0, c-1"
            ),
            "{}",
            o.text
        );
    }

    use super::run as run_cmd;
}
